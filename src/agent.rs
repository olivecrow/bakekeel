//! One-shot Keel v1 adapter.
use crate::*;
use std::io::Read;
const MAX_JOB_BYTES: u64 = 8 * 1024 * 1024;
fn regular(path: &Path, field: &str) -> Result<()> {
    match fs::metadata(path) {
        Ok(m) if m.is_file() => Ok(()),
        Ok(_) => Err(invalid("INVALID_INPUT", "Expected a regular file").at(field)),
        Err(e) => Err(input_error(e).at(field)),
    }
}
fn fields(v: &Value, rule: &Value, prefix: &str) -> Result<()> {
    let object = v
        .as_object()
        .ok_or_else(|| invalid("INVALID_REQUEST", "Expected an object").at(prefix))?;
    let field = |key: &str| {
        if prefix.is_empty() {
            key.to_owned()
        } else {
            format!("{prefix}.{key}")
        }
    };
    if let Some(keys) = rule["required"].as_array() {
        for key in keys.iter().filter_map(Value::as_str) {
            if !object.contains_key(key) {
                return Err(invalid("MISSING_FIELD", "Required field missing").at(&field(key)));
            }
        }
    }
    for key in object.keys() {
        if rule["properties"].get(key).is_none() {
            return Err(invalid("UNKNOWN_FIELD", "Unrecognized field").at(&field(key)));
        }
    }
    Ok(())
}
fn text(v: &Value) -> bool {
    v.as_str()
        .is_some_and(|s| !s.trim().is_empty() && !s.contains('\0'))
}
pub(crate) fn request(op: &str, raw: Value, base: &Path) -> Result<Request> {
    if !OPS.contains(&op) {
        return Err(invalid("UNKNOWN_OPERATION", "See describe --json"));
    }
    if raw.get("interface_version").is_some_and(|v| v != 1) {
        return Err(
            invalid("UNSUPPORTED_VERSION", "Expected interface_version 1").at("interface_version"),
        );
    }
    if raw.get("if_revision").is_some() {
        return Err(invalid(
            "UNSUPPORTED_REVISION",
            "File jobs do not have a live revision",
        )
        .at("if_revision"));
    }
    if op == "check" && raw["dry_run"] == true {
        return Err(invalid("UNSUPPORTED_PREVIEW", "Check is read-only").at("dry_run"));
    }
    fields(&raw, schemars::schema_for!(Request).as_value(), "")?;
    if !text(&raw["request_id"]) {
        return Err(invalid("INVALID_REQUEST", "Expected a nonempty ID").at("request_id"));
    }
    if op == "run" && raw["dry_run"] != true && raw.get("output_dir").is_none() {
        return Err(invalid("MISSING_FIELD", "A write needs a new destination").at("output_dir"));
    }
    if raw.get("output_dir").is_some_and(|v| !text(v)) {
        return Err(invalid("INVALID_REQUEST", "Expected a nonempty path").at("output_dir"));
    }
    let inputs = &raw["inputs"];
    fields(inputs, schemars::schema_for!(Inputs).as_value(), "inputs")?;
    let role = if op == "check" && inputs.get("result").is_some() {
        "result"
    } else {
        "asset"
    };
    if inputs.as_object().is_none_or(|o| o.len() != 1) || !text(&inputs[role]) {
        return Err(invalid(
            "INVALID_REQUEST",
            "Expected one input file for this operation",
        )
        .at("inputs"));
    }
    if role == "result" {
        fields(&raw["params"], &json!({"properties":{}}), "params")?;
    } else {
        let spec = schemars::schema_for!(Params);
        fields(&raw["params"], spec.as_value(), "params")?;
        Params::require_projection(&raw["params"])?;
        if let Some(bands) = raw["params"]["relief_bands"].as_array() {
            for (i, band) in bands.iter().enumerate() {
                fields(
                    band,
                    &spec.as_value()["$defs"]["ReliefBand"],
                    &format!("params.relief_bands[{i}]"),
                )?;
            }
        }
        if let Some(outputs) = raw["params"]["outputs"].as_array() {
            for (i, layout) in outputs.iter().enumerate() {
                fields(
                    layout,
                    &spec.as_value()["$defs"]["Layout"],
                    &format!("params.outputs[{i}]"),
                )?;
            }
        }
    }
    let req: Request = serde_json::from_value(raw).map_err(|e| invalid("INVALID_REQUEST", e))?;
    let input = req
        .inputs
        .asset
        .as_ref()
        .or(req.inputs.result.as_ref())
        .ok_or_else(|| invalid("INVALID_REQUEST", "Missing input"))?;
    regular(&base.join(input), &format!("inputs.{role}"))?;
    Ok(req)
}
fn response(op: &str, id: Value, r: Result<(Value, Vec<Value>)>) -> (u8, Value) {
    let mut obj = json!({"interface_version":1,"tool":"bakekeel","version":VERSION,"operation":OPS.contains(&op).then_some(op),"request_id":id,"ok":true,"passed":true,"result":{},"diagnostics":[],"artifacts":[]});
    let exit = match r {
        Ok((data, artifacts)) => {
            obj["diagnostics"] = sampling_diagnostics(&data);
            obj["result"] = data;
            obj["artifacts"] = Value::Array(artifacts);
            0
        }
        Err(e) => {
            if e.exit == 3 {
                obj["passed"] = json!(false);
                obj["diagnostics"] =
                    json!([{"severity":"error","code":e.code,"message":e.message}]);
                obj["result"] = e.data.unwrap_or_else(|| json!({"blockers":[e.code]}));
            } else {
                obj["ok"] = json!(false);
                obj["passed"] = Value::Null;
                obj["error"] = json!({"code":e.code,"message":e.message,"retryable":false});
                if let Some(field) = e.field {
                    obj["error"]["field"] = Value::String(field)
                }
            }
            e.exit
        }
    };
    (exit, obj)
}
/// Execute a local UTF-8 JSON job, relative to its request directory.
pub fn job(op: &str, bytes: &[u8], base: &Path, cancel: &AtomicBool) -> (u8, Value) {
    invoke(
        op,
        bytes,
        base,
        Run {
            cancel,
            #[cfg(bake_gpu)]
            baker: None,
        },
    )
}

impl Baker {
    /// Same request and verdict as [job]. The caller controls the lifetime of
    /// the GPU device. CPU jobs and previews never initialize one.
    pub fn job(&mut self, op: &str, bytes: &[u8], base: &Path, cancel: &AtomicBool) -> (u8, Value) {
        invoke(
            op,
            bytes,
            base,
            Run {
                cancel,
                #[cfg(bake_gpu)]
                baker: Some(self),
            },
        )
    }
}

fn invoke(op: &str, bytes: &[u8], base: &Path, run: Run<'_>) -> (u8, Value) {
    if bytes.len() as u64 > MAX_JOB_BYTES {
        return response(
            op,
            Value::Null,
            Err(invalid("REQUEST_TOO_LARGE", "Move large data to input files").at("request")),
        );
    }
    let value = match crate::json_input::parse(bytes, "request") {
        Ok(v) => v,
        Err(e) => return response(op, Value::Null, Err(e)),
    };
    let id = if text(&value["request_id"]) {
        value["request_id"].clone()
    } else {
        Value::Null
    };
    let started = Instant::now();
    // An in-use device is moved out of the host and drops on unwind. Only
    // a cleared context can be returned to the caller's Baker.
    let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        execute(op, value, base, run)
    }))
    .unwrap_or_else(|_| Err(fail(1, "INTERNAL_ERROR", "Unexpected failure during job")));
    let (code, mut out) = response(op, id, run);
    if code == 0 || code == 3 {
        out["elapsed_ms"] = json!(started.elapsed().as_millis())
    }
    (code, out)
}
fn read_job(source: &str) -> Result<(PathBuf, Vec<u8>)> {
    let mut base = std::env::current_dir().map_err(io)?;
    let mut data = vec![];
    let read = |input: &mut dyn Read, data: &mut Vec<u8>| {
        input.take(MAX_JOB_BYTES + 1).read_to_end(data).map_err(io)
    };
    if source == "-" {
        read(&mut std::io::stdin().lock(), &mut data)?;
    } else {
        let path = base.join(source);
        regular(&path, "request")?;
        read(&mut fs::File::open(&path).map_err(input_error)?, &mut data)?;
        base = path
            .parent()
            .ok_or_else(|| invalid("INVALID_INPUT", "Expected request file"))?
            .to_owned();
    }
    Ok((base, data))
}

pub fn cli_error(op: &str, code: &'static str, message: impl ToString) -> (u8, Value) {
    let status = if code == "INVALID_ARGUMENTS" { 2 } else { 1 };
    response(op, Value::Null, Err(fail(status, code, message)))
}

fn describe_features(name: Option<&str>) -> (u8, Value) {
    match catalog::describe(name) {
        Ok(info) => (0, info),
        Err(err) => response("", Value::Null, Err(err)),
    }
}

pub fn cli(args: &[String], cancel: &AtomicBool) -> (u8, Value) {
    let op = args.first().map(String::as_str).unwrap_or("");
    let strs: Vec<_> = args.iter().map(String::as_str).collect();
    match strs.as_slice() {
        ["describe", "--json"] => {
            let mut info = json!({"tool":"bakekeel","interface_version":1,"version":VERSION,
            "release_tag":option_env!("KEEL_RELEASE_TAG"),"operations":OPS,"limits":{"request_bytes":MAX_JOB_BYTES},
            "features":["mixed","visibility","inward_thickness","curvature_sampling","id_sources","file_jobs","stdin","cpu","full_bake","self_bake","relief_bands","channel_packing","dry_run"],"formats":["triangulated_obj","linear_png8","linear_png16"],
            "modes":["high_to_low","lod0","mixed"],"maps":schemars::schema_for!(Map).as_value()["enum"],"platform":{"backend":"cpu","backends":["cpu"],"max_axis_px":4096}});
            info["platform"]["cpu_maps"] = info["maps"].clone();
            info["platform"]["cpu_only_options"] = json!([
                "mixed",
                "visibility",
                "inward_thickness",
                "curvature_sampling",
                "id_sources"
            ]);
            info["map_options"] = json!({
                "high_to_low_only":["height"],
                "projection_opacity_requires_high":true,
                "source_attributes":["id","opacity"],
                "source_attributes_for":["material id","material opacity"],
                "id_source":["material","pair","mesh","group","vertex_color"],
                "thickness_mode":["metric","hemisphere"],
                "ao_scope":["scene","pair"],
                "distribution":["cosine","uniform"],
                "ao_attenuation":["linear","quadratic","none"],
                "curvature_rays":[4,256],
                "opacity_source":["material","projection"],
                "bent_space":["world","tangent"],
                "position":"low_world_scene_bbox"
            });
            info["documentation"] = json!({
                "index":catalog::INDEX, "list":"describe --features --json",
                "read":"describe --feature <name> --json"
            });
            if cfg!(bake_gpu) {
                info["features"]
                    .as_array_mut()
                    .unwrap()
                    .extend([json!("gpu"), json!("auto_relief")]);
                info["platform"]["gpu_maps"] = json!(Map::GPU);
                info["platform"]["backends"] = json!(["cpu", "gpu"]);
                let apis = if cfg!(bake_dxr) {
                    info["features"].as_array_mut().unwrap().push(json!("dxr"));
                    json!([GpuApi::D3d12Dxr, GpuApi::D3d11])
                } else {
                    json!([GpuApi::D3d11])
                };
                info["platform"]["gpu_api"] = apis[0].clone();
                info["platform"]["gpu_apis"] = apis;
            }
            (0, info)
        }
        ["describe", "--features", "--json"] => describe_features(None),
        ["describe", "--feature", name, "--json"] => describe_features(Some(name)),
        ["describe", name, "--schema", "--json"] if OPS.contains(name) => {
            (0, schema::describe(name))
        }
        [name, "--request", source, "--json"] => match read_job(source) {
            Ok((base, data)) => job(name, &data, &base, cancel),
            Err(e) => response(name, Value::Null, Err(e)),
        },
        _ => {
            let selected = if op == "describe" {
                strs.get(1).copied().unwrap_or("")
            } else {
                op
            };
            let e = if !op.is_empty()
                && !OPS.contains(&selected)
                && (op != "describe" || strs.len() == 4)
            {
                invalid("UNKNOWN_OPERATION", "See describe --json")
            } else {
                invalid(
                    "INVALID_ARGUMENTS",
                    "Expected <op> --request job.json|- --json or a describe command. See --help",
                )
            };
            response(selected, Value::Null, Err(e))
        }
    }
}
