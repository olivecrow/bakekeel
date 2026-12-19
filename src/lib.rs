//! BakeKeel v1. All operations use local files and return one structured verdict.
mod agent;
mod json_input;
pub use agent::{cli, cli_error, job};
mod bvh;
mod mesh;
mod model;
mod provider;
mod render;
mod schema;
pub use model::*;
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
    sets: BTreeMap<String, Vec<String>>,
    params: Params,
    coverage: BTreeMap<String, Coverage>,
    outputs: Vec<FileRecord>,
    timings_ms: BTreeMap<String, f64>,
}
fn set_ids(scene: &mesh::Scene) -> BTreeMap<String, Vec<String>> {
    scene
        .sets
        .iter()
        .map(|(set, faces)| {
            let mut names: Vec<_> = faces.iter().map(|(i, _)| scene.ids[*i].clone()).collect();
            names.dedup();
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
fn png_bytes(size: [u32; 2], layout: &Layout, data: &[u8]) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    let mut e = png::Encoder::new(&mut bytes, size[0], size[1]);
    e.set_color(color(layout.channels.len()));
    e.set_depth(png::BitDepth::Eight);
    e.set_compression(png::Compression::Fastest);
    let mut w = e.write_header().map_err(io)?;
    w.write_image_data(data).map_err(io)?;
    w.finish().map_err(io)?;
    Ok(bytes)
}
fn verify_png(bytes: &[u8], size: [u32; 2], channels: usize) -> Result<()> {
    let bad = || reject("CORRUPT_OUTPUT", "Unexpected PNG format or data");
    let mut r = png::Decoder::new(std::io::Cursor::new(bytes))
        .read_info()
        .map_err(|_| bad())?;
    let i = r.info();
    if [i.width, i.height] != size
        || i.color_type != color(channels)
        || i.bit_depth != png::BitDepth::Eight
        || i.animation_control.is_some()
    {
        return Err(bad());
    }
    let mut buf = vec![0; size[0] as usize * size[1] as usize * channels];
    r.next_frame(&mut buf).map_err(|_| bad())?;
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
fn verify_inputs(inputs: &BTreeMap<PathBuf, String>) -> Result<()> {
    for (path, hash) in inputs {
        let bytes = fs::read(path).map_err(|e| fail(1, "CHECK_INCOMPLETE", e))?;
        if sha(&bytes) != *hash {
            return Err(reject("INPUT_DRIFT", "Source digest changed"));
        }
    }
    Ok(())
}
const BAKE_MANIFEST: &str = "bake_result.json";
const KEEL_MANIFEST: &str = "keel_result.json";
fn complete_record(m: &Manifest, bytes: &[u8], result: &Value) -> Value {
    let mut artifacts = Vec::with_capacity(m.outputs.len() + 1);
    for f in &m.outputs {
        artifacts.push(json!({"kind":"texture","path":f.path,"bytes":f.bytes,"sha256":f.sha256}));
    }
    artifacts.push(
        json!({"kind":"bake_result","path":BAKE_MANIFEST,"bytes":bytes.len(),"sha256":sha(bytes)}),
    );
    json!({"interface_version":1,"tool":"bakekeel","version":m.version,"operation":"run",
        "request_id":m.request_id,"complete":true,"passed":true,"diagnostics":[],"artifacts":artifacts,"result":result})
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
        sum.wrong_hits += c.wrong_hits;
        sum.backfaces += c.backfaces;
        sum.missing_exits += c.missing_exits;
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
            || report["coverage"] != json!(m.coverage)
        {
            return Err(bad());
        }
    }
    if m.schema_version != 1
        || m.tool != "bakekeel"
        || m.request_id.is_empty()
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
        || m.sets != set_ids(&scene)
        || m.coverage.len() != m.sets.len()
        || m.outputs.len() != m.sets.len() * layouts.len()
    {
        return Err(bad());
    }
    let [w, h] = m.params.resolution_px;
    let mut records = m.outputs.iter();
    for set in m.sets.keys() {
        cancelled(cancel)?;
        let c = m.coverage.get(set).ok_or_else(bad)?;
        if !c.passed()
            || c.covered_pixels.checked_add(c.uncovered_pixels) != Some(w as u64 * h as u64)
            || c.covered_samples < c.covered_pixels
            || c.covered_samples > c.covered_pixels * (m.params.samples_per_axis as u64).pow(2)
        {
            return Err(bad());
        }
        for layout in &layouts {
            let f = records.next().ok_or_else(bad)?;
            if f.path != format!("{set}/{}", layout.file) || layout.channels != f.channels {
                return Err(bad());
            }
            let data = fs::read(base.join(&f.path)).map_err(|e| fail(1, "CHECK_INCOMPLETE", e))?;
            if f.bytes != data.len() as u64 || f.sha256 != sha(&data) {
                return Err(reject("CORRUPT_OUTPUT", &f.path));
            }
            verify_png(&data, [w, h], layout.channels.len())?;
        }
    }
    Ok(coverage_reply(
        json!({"files_checked":m.outputs.len(),"sets":m.sets.len(),"pairs":m.pair_ids.len()}),
        &m.coverage,
    ))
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
    scene: &mesh::Scene,
    asset: &Path,
    dir: &Path,
    params: &Params,
    layouts: &[Layout],
    id: &str,
    cancel: &AtomicBool,
) -> Result<(Value, Vec<Value>)> {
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
        sets: set_ids(scene),
        params: params.clone(),
        coverage: BTreeMap::new(),
        outputs: vec![],
        timings_ms: BTreeMap::new(),
    };
    let trees = render::build(scene);
    m.timings_ms.insert("prepare".into(), ms(start));

    for (set, faces) in &scene.sets {
        let t = Instant::now();
        let image = render::render(faces, &trees, params, cancel)?;
        m.timings_ms.insert(format!("{set}/render"), ms(t));
        m.coverage.insert(set.clone(), image.coverage.clone());
        if !image.coverage.passed() {
            let mut e = reject("COVERAGE", format!("Incomplete projection in {set}"));
            e.data = Some(coverage_reply(json!({}), &m.coverage));
            return Err(e);
        }
        fs::create_dir(dir.join(set)).map_err(io)?;
        for layout in layouts {
            cancelled(cancel)?;
            let path = format!("{set}/{}", layout.file);
            let data = png_bytes(params.resolution_px, layout, &image.pack(layout))?;
            let digest = sha(&data);
            let tmp = dir.join(format!("{path}.part"));
            fs::write(&tmp, &data).map_err(io)?;
            fs::rename(tmp, dir.join(&path)).map_err(io)?;
            m.outputs.push(FileRecord {
                path: path.clone(),
                bytes: data.len() as u64,
                sha256: digest.clone(),
                channels: layout.channels.clone(),
            });
        }
    }
    let files_ms = ms(start);
    m.timings_ms.insert("through_files".into(), files_ms);
    verify_inputs(&scene.inputs)?;
    for f in &m.outputs {
        let bytes = fs::read(dir.join(&f.path)).map_err(io)?;
        if sha(&bytes) != f.sha256 {
            return Err(fail(1, "CHECK_INCOMPLETE", "Output changed"));
        }
        verify_png(&bytes, params.resolution_px, f.channels.len())?;
    }
    m.timings_ms.insert("verified".into(), ms(start));
    let bytes = serde_json::to_vec_pretty(&m).map_err(io)?;
    let result = json!({"pairs":scene.ids.len(),"sets":scene.sets.len(),"coverage":m.coverage,"through_files_ms":files_ms,"elapsed_ms":ms(start)});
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

fn execute(op: &str, raw: Value, base: &Path, cancel: &AtomicBool) -> Result<(Value, Vec<Value>)> {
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
    let layouts = params.layouts().map_err(|e| e.at("params"))?;
    let writing = op == "run" && !req.dry_run;
    let out = req.output_dir.map(|v| base.join(v));
    if writing {
        destination(
            out.as_deref()
                .ok_or_else(|| invalid("OUTPUT_DIR", "Missing output_dir"))?,
        )?;
    }
    let scene = mesh::load(&asset, &params, cancel)?;
    cancelled(cancel)?;
    if writing {
        return publish(
            &scene,
            &asset,
            &out.unwrap(),
            &params,
            &layouts,
            &req.request_id,
            cancel,
        );
    }
    if op == "check" {
        return Ok((
            json!({"pairs":scene.ids.len(),"sets":scene.sets.len(),
            "high_triangles":scene.high.iter().map(|m|m.faces.len()).sum::<usize>(),
            "low_triangles":scene.sets.values().map(Vec::len).sum::<usize>()}),
            vec![],
        ));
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
    let mut data = json!({"pairs":scene.ids.len(),"sets":scene.sets.len(),"maps":params.maps,"files":files,
        "high_triangles":scene.high.iter().map(|m|m.faces.len()).sum::<usize>(),
        "low_triangles":scene.sets.values().map(Vec::len).sum::<usize>(),
        "inputs":scene.inputs.keys().filter_map(|p|pathdiff::diff_paths(p,&input_base)).take(16).collect::<Vec<_>>(),"blockers":[]});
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
