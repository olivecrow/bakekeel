//! Public CLI only. No sibling checkout or installed application is required.
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

fn call(dir: &Path, args: &[&str], body: &[u8], code: i32) -> Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_bakekeel"))
        .current_dir(dir)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(body).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.stdout.ends_with(b"\n") && !out.stdout.contains(&b'\r'));
    assert_eq!(out.stdout.iter().filter(|&&b| b == b'\n').count(), 1);
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(out.status.code(), Some(code), "{v}");
    assert_eq!(v["interface_version"], 1);
    assert_eq!(v["tool"], "bakekeel");
    if args[0] != "describe" || code != 0 {
        assert!(
            v["result"].is_object() && v["artifacts"].is_array() && v["diagnostics"].is_array()
        );
        assert_eq!(v["ok"], matches!(code, 0 | 3));
        assert_eq!(
            v["passed"],
            match code {
                0 => json!(true),
                3 => json!(false),
                _ => Value::Null,
            }
        );
        assert_eq!(v.get("error").is_some(), matches!(code, 1 | 2));
        if matches!(code, 0 | 3) {
            assert!(v["elapsed_ms"].is_u64())
        } else {
            assert!(v["error"]["retryable"].is_boolean())
        }
    }
    v
}
fn job(dir: &Path, op: &str, q: &Value, code: i32) -> Value {
    let reply = call(
        dir,
        &[op, "--request", "-", "--json"],
        q.to_string().as_bytes(),
        code,
    );
    assert_eq!(reply["request_id"], q["request_id"]);
    reply
}
#[test]
fn self_contained_discovery_and_errors() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    let desc = call(d, &["describe", "--json"], b"", 0);
    assert_eq!(desc["limits"]["request_bytes"], 8388608);
    assert_eq!(desc["modes"], json!(["high_to_low", "lod0", "mixed"]));
    for name in ["file_jobs", "stdin", "self_bake", "relief_bands"] {
        assert!(desc["features"].as_array().unwrap().contains(&json!(name)))
    }
    for op in ["plan", "run", "check"] {
        let s = call(d, &["describe", op, "--schema", "--json"], b"", 0);
        assert_eq!(s["operation"], op);
        assert!(s["effects"]["reads"].is_array());
        assert_eq!(
            s["effects"]["writes"].as_array().unwrap().is_empty(),
            op != "run"
        );
        assert_eq!(s["effects"]["replaces_files"], false);
        let defs = &s["request_schema"]["$defs"];
        assert_eq!(defs["Params"]["properties"]["relief_bands"]["maxItems"], 16);
        assert_eq!(
            defs["ReliefBand"]["properties"]["max_width_m"]["exclusiveMinimum"],
            0
        );
        assert_eq!(
            s["result_schema"]["properties"]["relief_bands"]["maxItems"],
            16
        );
        for k in ["request_schema", "result_schema"] {
            assert_eq!(
                s[k]["$schema"],
                "https://json-schema.org/draft/2020-12/schema"
            )
        }
    }
    let args = ["check", "--request", "-", "--json"];
    for bad in [
        "{",
        "{} {}",
        "{\"request_id\":1,\"request_id\":2}",
        "{\"params\":{\"a\":1,\"a\":2}}",
    ] {
        let v = call(d, &args, bad.as_bytes(), 2);
        assert_eq!(v["error"]["code"], "INVALID_JSON");
        assert!(v["request_id"].is_null());
    }
    let bytes = vec![b' '; 8388609];
    assert_eq!(
        call(d, &args, &bytes, 2)["error"]["code"],
        "REQUEST_TOO_LARGE"
    );
    let mut q: Value = serde_json::from_str(include_str!("../examples/job.json")).unwrap();
    let unknown = job(d, "unknown", &q, 2);
    assert_eq!(unknown["error"]["code"], "UNKNOWN_OPERATION");
    assert!(unknown["operation"].is_null());
    assert_eq!(job(d, "check", &q, 2)["error"]["field"], "inputs.asset");
    q["params"]["typo"] = json!(true);
    let e = job(d, "check", &q, 2);
    assert_eq!(e["error"]["field"], "params.typo");
    assert_eq!(e["error"]["code"], "UNKNOWN_FIELD");
    q["if_revision"] = json!(0);
    assert_eq!(
        job(d, "check", &q, 2)["error"]["code"],
        "UNSUPPORTED_REVISION"
    );
    q.as_object_mut().unwrap().remove("if_revision");
    q["dry_run"] = json!(true);
    assert_eq!(
        job(d, "check", &q, 2)["error"]["code"],
        "UNSUPPORTED_PREVIEW"
    );
    q["dry_run"] = json!(false);
    q.as_object_mut().unwrap().remove("output_dir");
    assert_eq!(job(d, "run", &q, 2)["error"]["field"], "output_dir");
    assert_eq!(fs::read_dir(d).unwrap().count(), 0);
}
#[test]
fn packaged_slab_from_unicode_directory() {
    let tmp = tempfile::tempdir().unwrap();
    let base = tmp.path().join("공백 경로 β");
    fs::create_dir(&base).unwrap();
    let sample = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");
    let names = [
        "bake_input.json",
        "job.json",
        "verify.json",
        "low.obj",
        "high.obj",
    ];
    for name in names {
        fs::copy(sample.join(name), base.join(name)).unwrap();
    }
    let file = |op: &str, code: i32| {
        call(
            tmp.path(),
            &[op, "--request", "공백 경로 β/job.json", "--json"],
            b"",
            code,
        )
    };
    let mut q: Value = serde_json::from_str(include_str!("../examples/job.json")).unwrap();
    let plan = file("plan", 0);
    assert_eq!(plan["result"], job(&base, "plan", &q, 0)["result"]);
    assert!(!base.join("out").exists());
    let bake = file("run", 0);
    let target = base.join("out/slab-1");
    let completion = target.join("keel_result.json");
    let data = fs::read(&completion).unwrap();
    let mut record: Value = serde_json::from_slice(&data).unwrap();
    assert_eq!(record["result"], bake["result"]);
    assert_eq!(record["request_id"], q["request_id"]);
    assert_eq!(record["artifacts"].as_array().unwrap().len(), 3);
    assert_eq!(record["complete"], true);
    for f in record["artifacts"].as_array().unwrap() {
        let p = Path::new(f["path"].as_str().unwrap());
        assert!(p.is_relative());
        assert_eq!(f["bytes"], target.join(p).metadata().unwrap().len());
    }
    assert_eq!(file("run", 2)["error"]["code"], "OUTPUT_EXISTS");
    q["dry_run"] = json!(true);
    assert_eq!(job(&base, "run", &q, 2)["error"]["code"], "OUTPUT_EXISTS");
    assert_eq!(fs::read(&completion).unwrap(), data);
    call(
        &base,
        &["check", "--request", "verify.json", "--json"],
        b"",
        0,
    );
    let verify = json!({"interface_version":1,"request_id":"재검증","inputs":{"result":"out/slab-1/keel_result.json"},"params":{}});
    let r = job(&base, "check", &verify, 0);
    assert_eq!(r["result"]["files_checked"], 2);
    record["complete"] = json!(false);
    fs::write(&completion, record.to_string()).unwrap();
    assert_eq!(
        job(&base, "check", &verify, 3)["diagnostics"][0]["code"],
        "INVALID_RESULT"
    );
    fs::write(&completion, data).unwrap();
    fs::remove_file(target.join("bake_result.json")).unwrap();
    assert_eq!(
        job(&base, "check", &verify, 1)["error"]["code"],
        "CHECK_INCOMPLETE"
    );
    for name in names {
        assert_eq!(
            fs::read(sample.join(name)).unwrap(),
            fs::read(base.join(name)).unwrap()
        )
    }
}

#[test]
fn many_sets_limit_only_the_reply() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    let low = include_str!("../examples/low.obj");
    fs::write(d.join("low.obj"), low).unwrap();
    fs::write(d.join("high.obj"), include_bytes!("../examples/high.obj")).unwrap();
    let mut asset: Value =
        serde_json::from_str(include_str!("../examples/bake_input.json")).unwrap();
    let pairs: Vec<_> = (0..20)
        .map(|i| {
            let mut p = asset["pairs"][0].clone();
            p["id"] = json!(format!("part{i:02}"));
            p["set"] = json!(format!("set{i:02}"));
            p
        })
        .collect();
    asset["pairs"] = json!(pairs);
    fs::write(d.join("bake_input.json"), asset.to_string()).unwrap();
    let q = json!({"interface_version":1,"request_id":"many","output_dir":"bake","inputs":{"asset":"bake_input.json"},
        "params":{"maps":["normal_ts"],"resolution_px":[32,32],"padding_px":2,"samples_per_axis":2,
            "normal_y":"+Y","front_m":0.004,"rear_m":0.004}});
    let plan = job(d, "plan", &q, 0);
    assert_eq!(plan["result"]["files_total"], 22);
    assert_eq!(plan["result"]["files"].as_array().unwrap().len(), 16);
    let run = job(d, "run", &q, 0);
    let verify = |name: &str, status: i32| {
        job(
            d,
            "check",
            &json!({"interface_version":1,"request_id":"many",
        "inputs":{"result":format!("bake/{name}.json")},"params":{}}),
            status,
        )
    };
    for v in [run, verify("keel_result", 0), verify("bake_result", 0)] {
        let r = &v["result"];
        assert_eq!(r["truncated"], true);
        assert_eq!(r["coverage"].as_object().unwrap().len(), 2);
        assert_eq!(r["coverage_sets_total"], 20);
        assert_eq!(r["coverage_totals"]["covered_pixels"], 20 * 24 * 24);
        assert_eq!(r["coverage_totals"]["covered_samples"], 20 * 24 * 24 * 4);
        assert_eq!(
            r["coverage_totals"]["uncovered_pixels"],
            20 * (32 * 32 - 24 * 24)
        );
        assert!(r["coverage"].get("set19").is_none());
    }
    let manifest = |name: &str| {
        serde_json::from_slice::<Value>(&fs::read(d.join(format!("bake/{name}.json"))).unwrap())
            .unwrap()
    };
    let full = manifest("bake_result");
    assert_eq!(full["coverage"].as_object().unwrap().len(), 20);
    assert_eq!(
        full["coverage"],
        manifest("keel_result")["result"]["coverage"]
    );
    assert_eq!(full["outputs"].as_array().unwrap().len(), 20);
    fs::write(d.join("bake/set19/normal_ts.png"), "corrupt").unwrap();
    for name in ["keel_result", "bake_result"] {
        assert_eq!(verify(name, 3)["diagnostics"][0]["code"], "CORRUPT_OUTPUT");
    }
    // A failed projection outside the usual sample must remain visible.
    fs::write(d.join("half.obj"), low.replace("f 1/1/1 3/3/1 4/4/1", "")).unwrap();
    asset["pairs"][19]["high"] = json!("half.obj");
    fs::write(d.join("bake_input.json"), asset.to_string()).unwrap();
    let mut rejected = q;
    rejected["output_dir"] = json!("rejected");
    let failed = job(d, "run", &rejected, 3);
    let r = &failed["result"];
    assert_eq!(r["coverage_sets_total"], 20);
    assert!(r["coverage_totals"]["wrong_hits"].as_u64().unwrap() > 0);
    assert_eq!(
        r["coverage"]["set19"]["wrong_hits"],
        r["coverage_totals"]["wrong_hits"]
    );
    assert!(!d.join("rejected").exists());
}

#[test]
fn feature_catalog_matches_build_and_packaged_guides() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    let desc = call(d, &["describe", "--json"], b"", 0);
    let list = call(d, &["describe", "--features", "--json"], b"", 0);
    assert_eq!(list["version"], desc["version"]);
    assert_eq!(list["release_tag"], desc["release_tag"]);
    assert_eq!(list["index"], desc["documentation"]["index"]);
    assert_eq!(desc["documentation"]["list"], "describe --features --json");
    assert_eq!(
        desc["documentation"]["read"],
        "describe --feature <name> --json"
    );
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let index = fs::read_to_string(root.join(list["index"].as_str().unwrap())).unwrap();
    let mut names = std::collections::BTreeSet::new();
    for entry in list["features"].as_array().unwrap() {
        let name = entry["name"].as_str().unwrap();
        assert!(names.insert(name), "duplicate feature {name}");
        let included = match name {
            "gpu" | "dxr" | "auto_relief" => desc["features"]
                .as_array()
                .unwrap()
                .contains(&entry["name"]),
            _ => true,
        };
        assert_eq!(entry["available"], included, "{name}");
        let summary = entry["description"].as_str().unwrap();
        assert!(!summary.is_empty());
        let relative = format!("features/{name}.md");
        assert!(index.contains(&format!("[`{name}`]({relative}) — {summary}")));
        assert_eq!(entry["doc"], format!("docs/{relative}"));
        let detail = call(d, &["describe", "--feature", name, "--json"], b"", 0);
        assert_eq!(detail["feature"], *entry);
        assert_eq!(detail["index"], list["index"]);
        let markdown = fs::read_to_string(root.join(entry["doc"].as_str().unwrap())).unwrap();
        assert_eq!(detail["markdown"], markdown);
        assert!(markdown.contains("[All features](../usage.md)"));
    }
    for group in ["operations", "maps", "formats", "features"] {
        for item in desc[group].as_array().unwrap() {
            assert!(names.contains(item.as_str().unwrap()), "{item} missing");
        }
    }
    let files = fs::read_dir(root.join("docs/features")).unwrap();
    for path in files.map(|p| p.unwrap().path()) {
        if path.extension().is_some_and(|e| e == "md") {
            assert!(names.contains(path.file_stem().unwrap().to_str().unwrap()));
        }
    }
    for invalid in ["unknown", "../Cargo.toml", "", "NORMAL_OS"] {
        let err = call(d, &["describe", "--feature", invalid, "--json"], b"", 2);
        assert_eq!(err["error"]["code"], "UNKNOWN_FEATURE");
        assert_eq!(err["error"]["field"], "feature");
    }
    assert_eq!(fs::read_dir(d).unwrap().count(), 0);
}
