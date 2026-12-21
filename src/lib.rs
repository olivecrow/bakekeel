//! BakeKeel v1. All operations use local files and return one structured verdict.
mod agent;
mod json_input;
pub use agent::{cli, cli_error, job};
mod bvh;
mod catalog;
#[cfg(bake_gpu)]
mod gpu;
mod image;
mod mesh;
mod model;
mod provider;
mod quality;
pub use quality::*;
mod render;
mod schema;
mod world;
pub use model::*;
use rayon::prelude::*;
use render::Coverage;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::Instant,
};

/// An optional library lifetime for a series of full jobs. The first GPU
/// bake opens a device. Drop the baker to release it. No mesh, samples,
/// texture or result data carry over between calls.
#[derive(Default)]
pub struct Baker {
    #[cfg(bake_gpu)]
    device: Option<gpu::Compute>,
}

struct Run<'a> {
    cancel: &'a AtomicBool,
    #[cfg(bake_gpu)]
    baker: Option<&'a mut Baker>,
}

const VERSION: &str = env!("CARGO_PKG_VERSION");
const BIAS: f32 = 0.00001;
const OPS: [&str; 3] = ["plan", "run", "check"];
type Result<T> = std::result::Result<T, Failure>;
#[derive(Debug)]
pub struct Failure {
    pub exit: u8,
    pub code: &'static str,
    pub message: String,
    data: Option<Value>,
    field: Option<String>,
}
impl Failure {
    fn at(mut self, field: &str) -> Self {
        if !field.is_empty() {
            self.field = Some(field.chars().take(240).collect())
        }
        self
    }
}
fn fail(exit: u8, code: &'static str, msg: impl ToString) -> Failure {
    let mut message = msg.to_string();
    if message.chars().count() > 240 {
        message = message.chars().take(239).collect();
        message.push('…')
    }
    Failure {
        field: None,
        exit,
        code,
        message,
        data: None,
    }
}
fn invalid(code: &'static str, msg: impl ToString) -> Failure {
    fail(2, code, msg)
}
fn reject(code: &'static str, msg: impl ToString) -> Failure {
    fail(3, code, msg)
}
fn io(e: impl ToString) -> Failure {
    fail(1, "IO_ERROR", e)
}
fn input_error(e: std::io::Error) -> Failure {
    if e.kind() == std::io::ErrorKind::NotFound {
        invalid("INPUT_NOT_FOUND", e)
    } else {
        io(e)
    }
}
fn cancelled(flag: &AtomicBool) -> Result<()> {
    if flag.load(Ordering::Relaxed) {
        return Err(fail(1, "CANCELLED", "Job cancelled"));
    }
    Ok(())
}
fn sha(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn ms(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1e3
}

#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
struct FileRecord {
    path: String,
    bytes: u64,
    sha256: String,
    channels: Vec<Channel>,
}
// These enums are available to the result checker even in CPU-only builds.
#[derive(Clone, Copy, Serialize, Deserialize, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum GpuApi {
    D3d11,
    D3d12Dxr,
}

#[derive(Clone, Copy, Serialize, Deserialize, Debug, PartialEq, Eq)]
enum DxrFallback {
    #[serde(rename = "dxr_not_built")]
    NotBuilt,
    #[serde(rename = "dxr_unavailable")]
    Unavailable,
    #[serde(rename = "dxr_init_failed")]
    InitFailed,
}

#[derive(Serialize, Deserialize, Debug)]
#[serde(deny_unknown_fields)]
struct Manifest {
    schema_version: u32,
    tool: String,
    version: String,
    request_id: String,
    asset: PathBuf,
    input_sha256: BTreeMap<PathBuf, String>,
    pair_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pair_modes: BTreeMap<String, PairMode>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    id_palette: mesh::Palette,
    sets: BTreeMap<String, Vec<String>>,
    params: Params,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    position_bounds_m: Option<[[f32; 3]; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    gpu_device: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    gpu_api: Option<GpuApi>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    gpu_fallback: Option<DxrFallback>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    relief_analysis: Option<mesh::relief::Analysis>,
    coverage: BTreeMap<String, Coverage>,
    outputs: Vec<FileRecord>,
    timings_ms: BTreeMap<String, f64>,
}
fn mode_counts(modes: &BTreeMap<String, PairMode>) -> Value {
    if modes.is_empty() {
        return Value::Null;
    }
    let lod0 = modes.values().filter(|m| **m == PairMode::Lod0).count();
    json!({"lod0":lod0,"high_to_low":modes.len()-lod0})
}
fn report_modes(result: &mut Value, modes: &BTreeMap<String, PairMode>) {
    if !modes.is_empty() {
        result["mode_counts"] = mode_counts(modes);
    }
}
impl Manifest {
    fn execution_report(&self, result: &mut Value) {
        report_modes(result, &self.pair_modes);
        if let Some(bounds) = self.position_bounds_m {
            result["position_bounds_m"] = json!(bounds);
        }
        if let Some(analysis) = &self.relief_analysis {
            result["relief_analysis"] = json!(analysis);
        }
        if let Some(name) = &self.gpu_device {
            result["gpu_device"] = json!(name);
        }
        if let Some(api) = self.gpu_api {
            result["gpu_api"] = json!(api);
        }
        if let Some(reason) = self.gpu_fallback {
            result["gpu_fallback"] = json!(reason);
        }
    }

    fn valid_gpu(&self) -> bool {
        let gpu = self.params.backend == Backend::Gpu;
        let ao = self.params.maps.contains(&Map::Ao);
        if gpu != self.gpu_device.is_some()
            || self
                .gpu_device
                .as_ref()
                .is_some_and(|s| s.trim().is_empty() || s.len() > 512)
        {
            return false;
        }
        match self.gpu_api {
            // Older CPU and D3D11 manifests had no API or fallback fields.
            None => self.gpu_fallback.is_none(),
            Some(GpuApi::D3d11) => gpu && ao == self.gpu_fallback.is_some(),
            Some(GpuApi::D3d12Dxr) => gpu && ao && self.gpu_fallback.is_none(),
        }
    }
}

fn set_ids(scene: &mesh::Scene) -> BTreeMap<String, Vec<String>> {
    scene
        .sets
        .iter()
        .map(|(set, faces)| {
            let names = faces
                .chunk_by(|a, b| a.0 == b.0)
                .map(|part| scene.ids[part[0].0].clone())
                .collect();
            (set.clone(), names)
        })
        .collect()
}
fn color(n: usize) -> png::ColorType {
    match n {
        1 => png::ColorType::Grayscale,
        3 => png::ColorType::Rgb,
        _ => png::ColorType::Rgba,
    }
}
fn file_digest(file: &mut fs::File, cancel: &AtomicBool) -> Result<(u64, String)> {
    use std::io::Read;
    let mut hash = Sha256::new();
    let mut size = 0;
    let mut buf = [0u8; 64 * 1024];
    loop {
        cancelled(cancel)?;
        let n = file.read(&mut buf).map_err(incomplete)?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
        size += n as u64;
    }
    Ok((size, format!("{:x}", hash.finalize())))
}
fn incomplete(e: std::io::Error) -> Failure {
    fail(1, "CHECK_INCOMPLETE", e)
}
fn verify_png(
    dir: &Path,
    record: &FileRecord,
    p: &Params,
    staged: bool,
    cancel: &AtomicBool,
) -> Result<()> {
    use std::io::{BufReader, Seek};
    let mut file = fs::File::open(dir.join(&record.path)).map_err(incomplete)?;
    let (size, sha) = file_digest(&mut file, cancel)?;
    if record.bytes != size || record.sha256 != sha {
        return Err(if staged {
            fail(1, "CHECK_INCOMPLETE", "Output changed")
        } else {
            reject("CORRUPT_OUTPUT", &record.path)
        });
    }
    file.rewind().map_err(incomplete)?;
    let size = p.resolution_px;
    let depth = p.bit_depth;
    let channels = record.channels.len();
    let bad = || reject("CORRUPT_OUTPUT", "Unexpected PNG format or data");
    let mut r = png::Decoder::new(BufReader::new(file))
        .read_info()
        .map_err(|_| bad())?;
    let i = r.info();
    if [i.width, i.height] != size
        || i.color_type != color(channels)
        || i.bit_depth as u8 != depth
        || i.animation_control.is_some()
    {
        return Err(bad());
    }
    if i.interlaced {
        return Err(bad());
    }
    let expected = size[0] as usize * channels * (depth as usize / 8);
    for _ in 0..size[1] {
        cancelled(cancel)?;
        if r.next_row()
            .map_err(|_| bad())?
            .is_none_or(|row| row.data().len() != expected)
        {
            return Err(bad());
        }
    }
    if r.next_row().map_err(|_| bad())?.is_some() {
        return Err(bad());
    }
    r.finish().map_err(|_| bad())?;
    Ok(())
}
fn destination(dir: &Path) -> Result<()> {
    if dir.file_name().is_none() {
        return Err(invalid("INVALID_OUTPUT", "Expected a new directory").at("output_dir"));
    }
    if dir.try_exists().map_err(io)? || dir.symlink_metadata().is_ok() {
        return Err(invalid("OUTPUT_EXISTS", "Use a fresh output_dir").at("output_dir"));
    }
    Ok(())
}
fn verify_inputs(inputs: &BTreeMap<PathBuf, String>, cancel: &AtomicBool) -> Result<()> {
    for (path, hash) in inputs {
        let mut file = fs::File::open(path).map_err(incomplete)?;
        if file_digest(&mut file, cancel)?.1 != *hash {
            return Err(reject("INPUT_DRIFT", "Source digest changed"));
        }
    }
    Ok(())
}
const BAKE_MANIFEST: &str = "bake_result.json";
const KEEL_MANIFEST: &str = "keel_result.json";
fn sampling_diagnostics(result: &Value) -> Value {
    let empty = result["coverage_totals"]["inward_empty_samples"]
        .as_u64()
        .unwrap_or_else(|| {
            result["coverage"]
                .as_object()
                .into_iter()
                .flat_map(|sets| sets.values())
                .filter_map(|c| c["inward_empty_samples"].as_u64())
                .fold(0, u64::saturating_add)
        });
    if empty > 0 {
        json!([{"severity":"warning","code":"INWARD_EMPTY","message":format!("{empty} covered samples had no inward hit. Zero is not a measured thickness. See first_inward_empty in each set.")}])
    } else {
        json!([])
    }
}
fn complete_record(m: &Manifest, bytes: &[u8], result: &Value) -> Value {
    let mut artifacts = Vec::with_capacity(m.outputs.len() + 1);
    for f in &m.outputs {
        artifacts.push(json!({"kind":"texture","path":f.path,"bytes":f.bytes,"sha256":f.sha256}));
    }
    artifacts.push(
        json!({"kind":"bake_result","path":BAKE_MANIFEST,"bytes":bytes.len(),"sha256":sha(bytes)}),
    );
    json!({"interface_version":1,"tool":"bakekeel","version":m.version,"operation":"run",
        "request_id":m.request_id,"complete":true,"passed":true,"diagnostics":sampling_diagnostics(result),"artifacts":artifacts,"result":result})
}
fn write_record(dir: &Path, name: &str, bytes: &[u8]) -> Result<()> {
    use std::io::Write;
    let path = dir.join(name);
    let mut f = fs::File::create_new(&path).map_err(io)?;
    f.write_all(bytes).map_err(io)?;
    f.sync_all().map_err(io)?;
    drop(f);
    if fs::read(path).map_err(io)? != bytes {
        return Err(fail(1, "CHECK_INCOMPLETE", "Manifest readback mismatch"));
    }
    Ok(())
}
// Limit only the reply. Keep the complete records for validation and publication.
fn coverage_reply(mut result: Value, all: &BTreeMap<String, Coverage>) -> Value {
    if all.len() <= 2 {
        result["coverage"] = json!(all);
        return result;
    }
    let mut sum = Coverage::default();
    for c in all.values() {
        sum.covered_pixels += c.covered_pixels;
        sum.uncovered_pixels += c.uncovered_pixels;
        sum.covered_samples += c.covered_samples;
        sum.misses += c.misses;
        sum.opacity_misses += c.opacity_misses;
        sum.wrong_hits += c.wrong_hits;
        sum.backfaces += c.backfaces;
        sum.missing_exits += c.missing_exits;
        sum.inward_misses += c.inward_misses;
        sum.inward_empty_samples += c.inward_empty_samples;
        sum.inward_rays += c.inward_rays;
    }
    // If projection stopped on a later set, keep that set in the sample.
    let failed = all.iter().find(|(_, c)| !c.passed());
    let sample: BTreeMap<_, _> = failed
        .into_iter()
        .chain(all.iter().filter(|(_, c)| c.passed()))
        .take(2)
        .collect();
    result["coverage"] = json!(sample);
    result["coverage_sets_total"] = json!(all.len());
    result["coverage_totals"] = json!(sum);
    result["truncated"] = json!(true);
    result
}
fn check_result(path: &Path, cancel: &AtomicBool) -> Result<Value> {
    let base = path
        .parent()
        .ok_or_else(|| invalid("INPUT_PATH", "Invalid result path"))?;
    let raw = fs::read(path).map_err(input_error)?;
    let bad = || {
        reject(
            "INVALID_RESULT",
            "Inconsistent or incomplete result manifest",
        )
    };
    let document = json_input::parse(&raw, "inputs.result").map_err(|_| bad())?;
    let common = document.get("interface_version").is_some()
        || path.file_name().is_some_and(|s| s == KEEL_MANIFEST);
    let (record, bytes, wrapper) = if common {
        if document["operation"] != "run"
            || document["tool"] != "bakekeel"
            || document["complete"] != true
            || document["passed"] != true
        {
            return Err(bad());
        }
        let bytes =
            fs::read(base.join(BAKE_MANIFEST)).map_err(|e| fail(1, "CHECK_INCOMPLETE", e))?;
        let record = json_input::parse(&bytes, "bake_result").map_err(|_| bad())?;
        (record, bytes, Some(document))
    } else {
        (document, raw, None)
    };
    Params::require_projection(&record["params"]).map_err(|_| bad())?;
    let m: Manifest = serde_json::from_value(record).map_err(|_| bad())?;
    if let Some(doc) = wrapper {
        let report = &doc["result"];
        let expected = complete_record(&m, &bytes, report);
        if expected
            .as_object()
            .unwrap()
            .iter()
            .any(|(k, v)| doc.get(k) != Some(v))
            || report["pairs"] != m.pair_ids.len()
            || report["sets"] != m.sets.len()
            || report
                .get("bit_depth")
                .map_or(m.params.bit_depth != 8, |v| *v != m.params.bit_depth)
            || report
                .get("backend")
                .map_or(m.params.backend != Backend::Cpu, |v| {
                    *v != json!(m.params.backend)
                })
            || report
                .get("mode")
                .map_or(m.params.mode != BakeMode::HighToLow, |v| {
                    *v != json!(m.params.mode)
                })
            || report
                .get("relief_bands")
                .map_or(!m.params.relief_bands.is_empty(), |v| {
                    m.params.relief_bands.is_empty() || *v != json!(m.params.relief_bands)
                })
            || serde_json::from_value::<Option<[[f32; 3]; 2]>>(report["position_bounds_m"].clone())
                .map_err(|_| bad())?
                != m.position_bounds_m
            || report["mode_counts"] != mode_counts(&m.pair_modes)
            || !m.params.matches_quality(&report["quality"])
            || report["bent_space"] != json!(m.params.effective_bent_space())
            || report["opacity_source"] != json!(m.params.effective_opacity())
            || serde_json::from_value::<Option<f32>>(report["height_range_m"].clone())
                .map_err(|_| bad())?
                != m.params.height_range_m
            || report["gpu_device"] != json!(m.gpu_device)
            || report["gpu_api"] != json!(m.gpu_api)
            || report["gpu_fallback"] != json!(m.gpu_fallback)
            || report["relief_analysis"] != json!(m.relief_analysis)
            || report["coverage"] != json!(m.coverage)
        {
            return Err(bad());
        }
    }
    if m.schema_version != 1
        || m.tool != "bakekeel"
        || m.request_id.is_empty()
        || !m.valid_gpu()
        || m.relief_analysis.as_ref().is_some_and(|a| {
            !a.valid(m.pair_ids.len(), &m.params) || !m.timings_ms.contains_key("relief")
        })
        || m.asset.is_absolute()
        || m.timings_ms.is_empty()
        || m.timings_ms.values().any(|t| *t < 0.)
    {
        return Err(bad());
    }
    let layouts = m.params.layouts().map_err(|_| bad())?;
    let source = base.join(&m.asset);
    let asset_bytes = fs::read(&source).map_err(|e| fail(1, "CHECK_INCOMPLETE", e))?;
    if m.input_sha256.get(&m.asset) != Some(&sha(&asset_bytes)) {
        return Err(reject("INPUT_DRIFT", "Asset changed"));
    }
    let scene = mesh::load(&source, &m.params, cancel).map_err(|e| {
        if e.exit == 2 {
            fail(1, "CHECK_INCOMPLETE", e.message)
        } else {
            e
        }
    })?;
    let root = base.canonicalize().map_err(io)?;
    if relative(&scene.inputs, &root)? != m.input_sha256 {
        return Err(reject("INPUT_DRIFT", "Source list or digest changed"));
    }
    if m.pair_ids != scene.ids
        || m.position_bounds_m != scene.position_bounds(&m.params)
        || m.pair_modes != scene.pair_modes
        || m.id_palette != scene.palette
        || m.sets != set_ids(&scene)
        || m.coverage.len() != m.sets.len()
        || m.outputs.len() != m.sets.len() * layouts.len()
    {
        return Err(bad());
    }
    drop(scene);
    let [w, h] = m.params.resolution_px;
    let mut records = m.outputs.iter();
    for set in m.sets.keys() {
        cancelled(cancel)?;
        let c = m.coverage.get(set).ok_or_else(bad)?;
        if !c.passed()
            || c.opacity_misses >= c.covered_samples
            || c.opacity_misses > 0 && (!m.params.projection_mask() || m.params.maps.len() != 1)
            || c.covered_pixels.checked_add(c.uncovered_pixels) != Some(w as u64 * h as u64)
            || c.covered_samples < c.covered_pixels
            || c.covered_samples > c.covered_pixels * (m.params.samples_per_axis as u64).pow(2)
            || !c.valid_inward(m.params.thickness_rays.unwrap_or(0), w, h)
        {
            return Err(bad());
        }
        for layout in &layouts {
            let f = records.next().ok_or_else(bad)?;
            if f.path != format!("{set}/{}", layout.file) || layout.channels != f.channels {
                return Err(bad());
            }
            verify_png(base, f, &m.params, false, cancel)?;
        }
    }
    let mut result = json!({"mode":m.params.mode,"backend":m.params.backend, "bit_depth":m.params.bit_depth,"files_checked":m.outputs.len(),"sets":m.sets.len(),"pairs":m.pair_ids.len()});
    m.params.report_settings(&mut result);
    m.execution_report(&mut result);
    Ok(coverage_reply(result, &m.coverage))
}
fn relative(inputs: &BTreeMap<PathBuf, String>, root: &Path) -> Result<BTreeMap<PathBuf, String>> {
    inputs
        .iter()
        .map(|(p, h)| {
            let path = pathdiff::diff_paths(p, root)
                .filter(|v| v.is_relative())
                .ok_or_else(|| invalid("OUTPUT_DIR", "Use same volume for portable paths"))?;
            Ok((path, h.clone()))
        })
        .collect()
}
fn publish(
    scene: &mut mesh::Scene,
    asset: &Path,
    dir: &Path,
    params: &Params,
    layouts: &[Layout],
    id: &str,
    run: Run<'_>,
) -> Result<(Value, Vec<Value>)> {
    let cancel = run.cancel;
    let start = Instant::now();
    cancelled(cancel)?;
    destination(dir)?;
    if let Some(parent) = dir.parent() {
        fs::create_dir_all(parent).map_err(io)?
    }
    let target = dir;
    let parent = target
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let stage = tempfile::Builder::new()
        .prefix(".bakekeel-")
        .tempdir_in(parent)
        .map_err(io)?;
    let dir = stage.path();
    let root = dir.canonicalize().map_err(io)?;
    let mut m = Manifest {
        schema_version: 1,
        tool: "bakekeel".into(),
        version: VERSION.into(),
        request_id: id.into(),
        asset: pathdiff::diff_paths(asset.canonicalize().map_err(io)?, &root)
            .ok_or_else(|| invalid("OUTPUT_DIR", "Invalid root"))?,
        input_sha256: relative(&scene.inputs, &root)?,
        pair_ids: scene.ids.clone(),
        pair_modes: scene.pair_modes.clone(),
        id_palette: scene.palette.clone(),
        sets: set_ids(scene),
        params: params.clone(),
        position_bounds_m: scene.position_bounds(params),
        gpu_device: None,
        gpu_api: None,
        gpu_fallback: None,
        relief_analysis: None,
        coverage: BTreeMap::new(),
        outputs: vec![],
        timings_ms: BTreeMap::new(),
    };
    #[cfg(bake_gpu)]
    let mut baker = run.baker;
    #[cfg(bake_gpu)]
    let ao = params.maps.contains(&Map::Ao);
    #[cfg(bake_gpu)]
    let mut cached = if params.backend == Backend::Gpu {
        baker
            .as_mut()
            .and_then(|b| b.device.take())
            .filter(|d| d.supports(ao))
    } else {
        None
    };
    if params.adjusts_normals() {
        let t = Instant::now();
        m.relief_analysis = Some(mesh::relief::prepare(
            scene,
            params,
            cancel,
            #[cfg(bake_gpu)]
            &mut cached,
            #[cfg(bake_gpu)]
            &mut m.timings_ms,
        )?);
        // Account for device startup separately even when the filter was
        // the first consumer of the shared bake device.
        let init = m.timings_ms.get("gpu_init").copied().unwrap_or_default();
        m.timings_ms.insert("relief".into(), (ms(t) - init).max(0.));
    }
    // Skip acceleration structures for direct LOD0 attributes.
    if params.mode == BakeMode::Lod0
        && params.id_source != Some(IdSource::VertexColor)
        && params.maps.iter().all(|m| {
            matches!(
                m,
                Map::NormalTs
                    | Map::NormalOs
                    | Map::NormalWs
                    | Map::Id
                    | Map::Position
                    | Map::Opacity
            )
        })
    {
        scene.sources.clear();
    }
    let build = || {
        world::World::new(
            &scene.sources,
            params
                .ao_distance_m
                .filter(|_| params.mode != BakeMode::Lod0 && params.maps.contains(&Map::Ao)),
        )
    };
    #[cfg(bake_gpu)]
    let tracer = if params.backend == Backend::Gpu {
        // If analysis did not open a device, overlap startup and hierarchy construction.
        let (trees, compute) = if let Some(device) = cached {
            (build(), device)
        } else {
            let (trees, (device, init)) = rayon::join(build, || {
                let t = Instant::now();
                (gpu::Compute::new(ao), ms(t))
            });
            m.timings_ms.insert("gpu_init".into(), init);
            (trees, device?)
        };
        let upload = Instant::now();
        let session = gpu::Session::new(compute, &trees, &scene.normal_to_object, params, cancel)?;
        m.gpu_device = Some(session.name().to_owned());
        m.gpu_api = Some(session.api());
        m.gpu_fallback = session.fallback();
        m.timings_ms.insert("gpu_upload".into(), ms(upload));
        // The device now owns the packed hierarchy. Release its host copies
        // before allocating the full texture or any staging buffers.
        drop(trees);
        drop(std::mem::take(&mut scene.sources));
        render::Tracer::Gpu(session)
    } else {
        render::Tracer::Cpu(build())
    };
    #[cfg(not(bake_gpu))]
    let tracer = render::Tracer::Cpu(build());
    m.timings_ms.insert("prepare".into(), ms(start));

    for (set, mut faces) in std::mem::take(&mut scene.sets) {
        let t = Instant::now();
        let image = render::render(
            &mut faces,
            &tracer,
            &scene.normal_to_object,
            m.position_bounds_m,
            params,
            cancel,
        )
        .map_err(|mut e| {
            if e.exit == 3 {
                e.message = format!("Set {set}: {}", e.message);
            }
            e
        })?;
        drop(faces);
        m.timings_ms.insert(format!("{set}/render"), ms(t));
        m.coverage.insert(set.clone(), image.coverage.clone());
        if !image.coverage.passed() {
            let detail = match &image.coverage.first_failure {
                Some(f) => format!(
                    "{} in {set}, pair {}, pixel ({},{})",
                    f.reason, m.pair_ids[f.pair_index], f.x, f.y
                ),
                None => format!("Incomplete projection in {set}"),
            };
            let mut e = reject("COVERAGE", detail);
            e.data = Some(coverage_reply(json!({}), &m.coverage));
            return Err(e);
        }
        fs::create_dir(dir.join(&set)).map_err(io)?;
        // Keep at most two encoders alive, and preserve layout order in both manifests.
        for pair in layouts.chunks(2) {
            let records = pair
                .par_iter()
                .map(|layout| {
                    cancelled(cancel)?;
                    let path = format!("{set}/{}", layout.file);
                    let tmp = dir.join(format!("{path}.part"));
                    let (bytes, sha256) = image.save(&tmp, layout, cancel)?;
                    fs::rename(tmp, dir.join(&path)).map_err(io)?;
                    Ok(FileRecord {
                        path,
                        bytes,
                        sha256,
                        channels: layout.channels.clone(),
                    })
                })
                .collect::<Result<Vec<_>>>()?;
            m.outputs.extend(records);
        }
    }
    #[cfg(bake_gpu)]
    if let (render::Tracer::Gpu(session), Some(host)) = (tracer, baker) {
        host.device = Some(session.finish());
    }
    #[cfg(not(bake_gpu))]
    drop(tracer);
    drop(std::mem::take(&mut scene.sources));
    let files_ms = ms(start);
    m.timings_ms.insert("through_files".into(), files_ms);
    verify_inputs(&scene.inputs, cancel)?;
    for f in &m.outputs {
        verify_png(dir, f, params, true, cancel)?;
    }
    m.timings_ms.insert("verified".into(), ms(start));
    let bytes = serde_json::to_vec_pretty(&m).map_err(io)?;
    let mut result = json!({"mode":params.mode,"backend":params.backend, "bit_depth":params.bit_depth,"pairs":m.pair_ids.len(),"sets":m.sets.len(),"coverage":m.coverage,"through_files_ms":files_ms,"elapsed_ms":ms(start)});
    m.params.report_settings(&mut result);
    m.execution_report(&mut result);
    let wrapper = complete_record(&m, &bytes, &result);
    cancelled(cancel)?;
    write_record(dir, BAKE_MANIFEST, &bytes)?;
    write_record(
        dir,
        KEEL_MANIFEST,
        &serde_json::to_vec(&wrapper).map_err(io)?,
    )?;
    destination(target)?;
    cancelled(cancel)?;
    fs::rename(dir, target).map_err(io)?;
    let _ = stage.keep();
    let mut artifacts: Vec<_> = wrapper["artifacts"]
        .as_array()
        .unwrap()
        .iter()
        .take(2)
        .map(|a| json!({"kind":a["kind"],"path":a["path"]}))
        .collect();
    artifacts.push(json!({"kind":"manifest","path":KEEL_MANIFEST}));
    Ok((coverage_reply(result, &m.coverage), artifacts))
}

fn execute(op: &str, raw: Value, base: &Path, run: Run<'_>) -> Result<(Value, Vec<Value>)> {
    let cancel = run.cancel;
    let req = agent::request(op, raw, base)?;
    cancelled(cancel)?;
    if let Some(result) = req.inputs.result {
        let value = check_result(&base.join(result), cancel)?;
        cancelled(cancel)?;
        return Ok((value, vec![]));
    }
    let asset = base.join(req.inputs.asset.unwrap());
    let params: Params = serde_json::from_value(req.params)
        .map_err(|e| invalid("INVALID_PARAMS", e).at("params"))?;
    let layouts = params
        .layouts()
        .map_err(|e| if e.field.is_some() { e } else { e.at("params") })?;
    let writing = op == "run" && !req.dry_run;
    if writing && params.backend == Backend::Gpu && !cfg!(bake_gpu) {
        return Err(fail(
            1,
            "GPU_UNAVAILABLE",
            "This build lacks GPU support. Use a Windows GPU build or params.backend=cpu.",
        )
        .at("params.backend"));
    }
    let out = req.output_dir.map(|v| base.join(v));
    if writing {
        destination(
            out.as_deref()
                .ok_or_else(|| invalid("OUTPUT_DIR", "Missing output_dir"))?,
        )?;
    }
    let mut scene = mesh::load(&asset, &params, cancel)?;
    let high_triangles = scene
        .sources
        .iter()
        .zip(&scene.ids)
        .filter(|(_, id)| {
            params.mode == BakeMode::HighToLow
                || scene.pair_modes.get(*id) == Some(&PairMode::HighToLow)
        })
        .map(|(m, _)| m.faces.len())
        .sum::<usize>();
    cancelled(cancel)?;
    if writing {
        return publish(
            &mut scene,
            &asset,
            &out.unwrap(),
            &params,
            &layouts,
            &req.request_id,
            run,
        );
    }
    if op == "check" {
        let mut result = json!({"mode":params.mode,"backend":params.backend, "bit_depth":params.bit_depth,"pairs":scene.ids.len(),"sets":scene.sets.len(),
            "high_triangles":high_triangles,
            "low_triangles":scene.sets.values().map(Vec::len).sum::<usize>()});
        if let Some(bounds) = scene.position_bounds(&params) {
            result["position_bounds_m"] = json!(bounds);
        }
        report_modes(&mut result, &scene.pair_modes);
        params.report_settings(&mut result);
        return Ok((result, vec![]));
    }
    let file_count = scene.sets.len() * layouts.len() + 2;
    let files: Vec<_> = scene
        .sets
        .keys()
        .flat_map(|set| {
            layouts
                .iter()
                .map(move |layout| format!("{set}/{}", layout.file))
        })
        .chain([BAKE_MANIFEST.to_string(), KEEL_MANIFEST.to_string()])
        .take(16)
        .collect();
    let input_base = base.canonicalize().map_err(io)?;
    let mut data = json!({"mode":params.mode,"backend":params.backend, "bit_depth":params.bit_depth,"pairs":scene.ids.len(),"sets":scene.sets.len(),"maps":params.maps,"files":files,
        "high_triangles":high_triangles,
        "low_triangles":scene.sets.values().map(Vec::len).sum::<usize>(),
        "inputs":scene.inputs.keys().filter_map(|p|pathdiff::diff_paths(p,&input_base)).take(16).collect::<Vec<_>>(),"blockers":[]});
    if let Some(bounds) = scene.position_bounds(&params) {
        data["position_bounds_m"] = json!(bounds);
    }
    report_modes(&mut data, &scene.pair_modes);
    params.report_settings(&mut data);
    if scene.inputs.len() > 16 {
        data["inputs_total"] = json!(scene.inputs.len());
        data["truncated"] = json!(true)
    }
    if file_count > files.len() {
        data["files_total"] = json!(file_count);
        data["truncated"] = json!(true);
    }
    if let Some(dir) = out
        && let Err(mut e) = destination(&dir)
    {
        if e.code == "OUTPUT_EXISTS" && op == "plan" {
            e.exit = 3;
            data["blockers"] = json!([e.code]);
            e.data = Some(data)
        }
        return Err(e);
    }
    Ok((data, vec![]))
}
