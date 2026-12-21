//! Adapt PolyKeel's local OBJ handoff and verify its v1 identities before
//! any floating-point conversion or placement. The original handoff stays intact.
use crate::*;
use glam::{Mat4, Quat, Vec3};
use schemars::JsonSchema;
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HandoffInput {
    pub schema_version: u32,
    pub handoff: String,
    pub pairs: Vec<Selection>,
}
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Selection {
    pub mode: Option<PairMode>,
    pub id: String,
    pub set: String,
    pub uv_channel: String,
    pub uv_proof: Option<Proof>,
    #[serde(default)]
    pub source_attributes: BTreeMap<String, SourceAttributes>,
}
#[derive(Deserialize)]
struct Placement {
    translation: [f32; 3],
    rotation: [f32; 4],
    scale: [f32; 3],
}
fn bad() -> Failure {
    reject("HANDOFF", "Invalid, stale or incomplete BakeHandoff v1")
}
fn text(v: &Value) -> Result<&str> {
    v.as_str().filter(|x| !x.is_empty()).ok_or_else(bad)
}
fn resolve(root: &Path, name: &str) -> Result<PathBuf> {
    if !Path::new(name).components().all(|c| {
        matches!(
            c,
            std::path::Component::Normal(_) | std::path::Component::CurDir
        )
    }) {
        return Err(bad());
    }
    let p = root.join(name).canonicalize().map_err(input_error)?;
    if !p.starts_with(root) {
        return Err(bad());
    }
    Ok(p)
}
pub fn parse(
    root: &Path,
    bytes: &[u8],
    inputs: &mut BTreeMap<PathBuf, String>,
    mode: BakeMode,
) -> Result<Asset> {
    let doc: Value = json_input::parse(bytes, "inputs.asset")?;
    if doc.get("handoff").is_none() {
        return serde_json::from_value(doc).map_err(|e| invalid("INVALID_ASSET", e));
    }
    let spec: HandoffInput =
        serde_json::from_value(doc).map_err(|e| invalid("INVALID_ASSET", e))?;
    let path = resolve(root, &spec.handoff)?;
    let bytes = fs::read(&path).map_err(input_error)?;
    inputs.insert(path.clone(), sha(&bytes));
    let base = path.parent().ok_or_else(bad)?;
    let h: Value = json_input::parse(&bytes, "handoff").map_err(|_| bad())?;
    let records = h["pairs"].as_array().ok_or_else(bad)?;
    if spec.schema_version != 1
        || h["kind"] != "bake_handoff"
        || h["schema_version"] != 1
        || records.len() != spec.pairs.len()
        || h["coordinates"] != json!({"unit":"m","up":"+Y","forward":"+Z","handedness":"RH"})
    {
        return Err(bad());
    }
    text(&h["asset_id"])?;
    let mut selections: BTreeMap<_, _> =
        spec.pairs.into_iter().map(|s| (s.id.clone(), s)).collect();
    let mut pairs = vec![];
    for r in records {
        let s = selections.remove(text(&r["pair_id"])?).ok_or_else(bad)?;
        text(&r["part_id"])?;
        if r["pivot"] != "preserve"
            || !r["id_mapping"].is_object()
            || !matches!(
                text(&r["low_poly"]["uv_binding_status"])?,
                "attached" | "none" | "derived"
            )
        {
            return Err(bad());
        }
        let mut file = |key: &str| -> Result<(String, String)> {
            let obj = &r[key];
            let name = text(&obj["path"])?;
            let path = resolve(base, name)?;
            let bytes = fs::read(&path).map_err(input_error)?;
            if let Some(list) = h["extensions"].get("outputs") {
                let mut matches = list
                    .as_array()
                    .ok_or_else(bad)?
                    .iter()
                    .filter(|o| o["path"] == name);
                let out = matches.next().ok_or_else(bad)?;
                if matches.next().is_some()
                    || out["bytes"] != bytes.len()
                    || (out.get("blake3").is_none() && out.get("sha256").is_none())
                    || out
                        .get("blake3")
                        .is_some_and(|d| *d != blake3::hash(&bytes).to_hex().as_str())
                    || out.get("sha256").is_some_and(|d| *d != sha(&bytes))
                {
                    return Err(bad());
                }
            }
            let digest = sha(&bytes);
            inputs.insert(path.clone(), digest.clone());
            let relative = path
                .strip_prefix(root)
                .map_err(|_| bad())?
                .to_str()
                .ok_or_else(bad)?
                .to_string();
            Ok((relative, digest))
        };
        let (low, low_sha) = file("low_poly")?;
        // For a self-bake, even a paired handoff needs only its Low payloads.
        let project = mode.resolve(s.mode)? == PairMode::HighToLow;
        let (high, high_sha) = project.then(|| file("high_poly")).transpose()?.unzip();
        let (cage, cage_sha) = if project && r.get("cage").is_some() {
            if r["cage"]["source"] != "low_poly"
                || r["cage"]["topology_hash"] != r["low_poly"]["topology_hash"]
            {
                return Err(bad());
            }
            let (p, h) = file("cage")?;
            (Some(p), Some(h))
        } else {
            (None, None)
        };
        let transform = if let Some(m) = r["extensions"].get("transform") {
            let tr: Placement = serde_json::from_value(m.clone()).map_err(|_| bad())?;
            let rot = Quat::from_array(tr.rotation);
            if !rot.is_normalized() {
                return Err(bad());
            }
            Some(
                Mat4::from_scale_rotation_translation(
                    Vec3::from(tr.scale),
                    rot,
                    Vec3::from(tr.translation),
                )
                .transpose()
                .to_cols_array_2d(),
            )
        } else {
            None
        };
        for (name, key) in high
            .iter()
            .map(|h| (h, "high_poly"))
            .chain([(&low, "low_poly")])
        {
            let bytes = fs::read(root.join(name)).map_err(input_error)?;
            if sha(&bytes) != inputs[&root.join(name)] {
                return Err(bad());
            }
            let (top, geo) = identities(&bytes)?;
            if r[key]["topology_hash"] != top || r[key]["geometry_hash"] != geo {
                return Err(bad());
            }
        }
        pairs.push(Pair {
            mode: s.mode,
            id: s.id,
            set: s.set,
            uv_channel: s.uv_channel,
            uv_proof: s.uv_proof,
            source_attributes: s.source_attributes,
            high,
            low,
            cage,
            transform,
            high_sha256: high_sha,
            low_sha256: Some(low_sha),
            cage_sha256: cage_sha,
            materials: serde_json::from_value(r["material_slots"].clone()).map_err(|_| bad())?,
        });
    }
    Ok(Asset {
        schema_version: 1,
        unit: "m".into(),
        up: "+Y".into(),
        forward: "+Z".into(),
        handedness: "RH".into(),
        pairs,
    })
}
fn identities(bytes: &[u8]) -> Result<(String, String)> {
    let mut positions = vec![];
    let mut indices = vec![];
    for s in std::str::from_utf8(bytes).map_err(|_| bad())?.lines() {
        let mut fields = s.split('#').next().unwrap().split_whitespace();
        match fields.next() {
            Some("v") => {
                // RGB extensions are attributes. Geometry identity covers XYZ only.
                for c in fields.take(3) {
                    let x = c.parse::<f64>().map_err(|_| bad())?;
                    if !x.is_finite() {
                        return Err(bad());
                    }
                    positions.push(if x == 0. { 0. } else { x });
                }
            }
            Some("f") => {
                for c in fields {
                    indices.push(
                        c.split('/')
                            .next()
                            .unwrap()
                            .parse::<u32>()
                            .map_err(|_| bad())?
                            .checked_sub(1)
                            .ok_or_else(bad)?,
                    )
                }
            }
            _ => (),
        }
    }
    let hash = |kind: &str| {
        let mut h = blake3::Hasher::new();
        h.update(format!("TriMesh/{kind}/v1").as_bytes());
        for n in [positions.len(), indices.len()] {
            h.update(&((n / 3) as u64).to_le_bytes());
        }
        for i in &indices {
            h.update(&i.to_le_bytes());
        }
        if kind == "geometry" {
            for x in &positions {
                h.update(&x.to_le_bytes());
            }
        }
        format!("blake3:{}", h.finalize().to_hex())
    };
    Ok((hash("topology"), hash("geometry")))
}
#[test]
fn verified_handoff() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path().canonicalize().unwrap();
    let mut h = json!({"schema_version":1,"kind":"bake_handoff","asset_id":"slab","coordinates":{"unit":"m","up":"+Y","forward":"+Z","handedness":"RH"},
        "pairs":[{"part_id":"slab","pair_id":"p","pivot":"preserve","id_mapping":{"steel":"steel"},"material_slots":["steel"],"extensions":{"transform":{"translation":[0,0,0],"scale":[1,1,1],"rotation":[0,0,0,1]}}}],"extensions":{"outputs":[]}});
    for (name, key, bytes) in [
        (
            "low.obj",
            "low_poly",
            include_bytes!("../examples/low.obj").as_slice(),
        ),
        (
            "high.obj",
            "high_poly",
            include_bytes!("../examples/high.obj").as_slice(),
        ),
    ] {
        fs::write(root.join(name), bytes).unwrap();
        let (top, geo) = identities(bytes).unwrap();
        h["pairs"][0][key] = json!({"path":name,"geometry_hash":geo,"topology_hash":top});
        h["extensions"]["outputs"].as_array_mut().unwrap().push(
            json!({"path":name,"bytes":bytes.len(),"blake3":blake3::hash(bytes).to_hex().as_str()}),
        );
    }
    h["pairs"][0]["low_poly"]["uv_binding_status"] = json!("none");
    let input = json!({"schema_version":1,"handoff":"provider.json","pairs":[{"id":"p","set":"metal","uv_channel":"uv0"}]});
    fs::write(root.join("provider.json"), h.to_string()).unwrap();
    fs::write(root.join("bake_input.json"), input.to_string()).unwrap();
    let q = include_bytes!("../examples/job.json");
    let flag = AtomicBool::new(false);
    let r = job("plan", q, &root, &flag);
    assert_eq!(r.0, 0, "{}", r.1);
    let mut stale = h.clone();
    stale["pairs"][0]["low_poly"]["geometry_hash"] = "stale".into();
    fs::write(root.join("provider.json"), stale.to_string()).unwrap();
    assert_eq!(job("plan", q, &root, &flag).0, 3);
    fs::write(root.join("provider.json"), h.to_string()).unwrap();
    let mut bound = input.clone();
    bound["pairs"][0]["source_attributes"] = json!({"steel":{"id":[42,77,99],"opacity":0.5}});
    fs::write(root.join("bake_input.json"), bound.to_string()).unwrap();
    let mut transfer: Value = serde_json::from_slice(q).unwrap();
    transfer["output_dir"] = json!("out/bound");
    transfer["params"]["maps"] = json!(["normal_ws", "id", "opacity", "position"]);
    transfer["params"]
        .as_object_mut()
        .unwrap()
        .remove("outputs");
    let r = job("run", &serde_json::to_vec(&transfer).unwrap(), &root, &flag);
    assert_eq!(r.0, 0, "{}", r.1);
    let check = json!({"interface_version":1,"request_id":"bound","inputs":{"result":"out/bound/keel_result.json"},"params":{}});
    let r = job("check", &serde_json::to_vec(&check).unwrap(), &root, &flag);
    assert_eq!(r.1["result"]["files_checked"], 4, "{}", r.1);
    // In a mixed handoff, match by pair ID and validate just the selected payloads.
    let mut mixed = h.clone();
    let mut second = h["pairs"][0].clone();
    second["pair_id"] = json!("direct");
    second["high_poly"]["path"] = json!("deliberately-absent.obj");
    second["extensions"]["transform"]["translation"] = json!([0, 0.01, 0]);
    mixed["pairs"].as_array_mut().unwrap().push(second);
    let mut selection = bound.clone();
    selection["pairs"][0]["mode"] = json!("high_to_low");
    let mut direct = selection["pairs"][0].clone();
    direct["id"] = json!("direct");
    direct["mode"] = json!("lod0");
    direct["set"] = json!("sheet");
    selection["pairs"].as_array_mut().unwrap().insert(0, direct);
    fs::write(root.join("provider.json"), mixed.to_string()).unwrap();
    fs::write(root.join("bake_input.json"), selection.to_string()).unwrap();
    transfer["params"]["mode"] = json!("mixed");
    transfer["params"]["resolution_px"] = json!([64, 64]);
    transfer["params"]["padding_px"] = json!(3);
    transfer["output_dir"] = json!("out/mixed");
    let r = job("run", &serde_json::to_vec(&transfer).unwrap(), &root, &flag);
    assert_eq!(r.0, 0, "{}", r.1);
    assert_eq!(
        r.1["result"]["mode_counts"],
        json!({"lod0":1,"high_to_low":1})
    );
    let mut audit = check.clone();
    audit["inputs"]["result"] = json!("out/mixed/keel_result.json");
    let r = job("check", &serde_json::to_vec(&audit).unwrap(), &root, &flag);
    assert_eq!(r.1["result"]["files_checked"], 8, "{}", r.1);
    fs::write(root.join("bake_input.json"), bound.to_string()).unwrap();
    fs::write(root.join("provider.json"), h.to_string()).unwrap();
    // A self-bake must not open or validate the optional High or cage payload.
    fs::remove_file(root.join("high.obj")).unwrap();
    let mut low_job: Value = serde_json::from_slice(q).unwrap();
    let p = &mut low_job["params"];
    p["mode"] = json!("lod0");
    p["maps"] = json!(["normal_os"]);
    for key in ["front_m", "rear_m", "outputs"] {
        p.as_object_mut().unwrap().remove(key);
    }
    let low_job = serde_json::to_vec(&low_job).unwrap();
    let r = job("plan", &low_job, &root, &flag);
    assert_eq!(r.0, 0, "{}", r.1);
    assert_eq!(r.1["result"]["inputs"].as_array().unwrap().len(), 3);
    assert_eq!(r.1["result"]["high_triangles"], 0);
    h["pairs"][0]["low_poly"]["geometry_hash"] = "stale".into();
    fs::write(root.join("provider.json"), h.to_string()).unwrap();
    assert_eq!(job("plan", &low_job, &root, &flag).0, 3);
}
