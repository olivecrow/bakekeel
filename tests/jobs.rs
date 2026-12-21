use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
    sync::atomic::AtomicBool,
};
use tempfile::TempDir;
const LOW: &str = include_str!("../examples/low.obj");
const HIGH: &str = include_str!("../examples/high.obj");
const SLOPE: &str = "v -0.05 -0.025 0.05\nv 0.05 0.005 0.05\nv 0.05 0.025 -0.05\nv -0.05 -0.005 -0.05\nf 1 2 3\nf 1 3 4";
fn setup() -> (TempDir, Value, Value) {
    let d = tempfile::tempdir().unwrap();
    let asset: Value = serde_json::from_str(include_str!("../examples/bake_input.json")).unwrap();
    let mut q: Value = serde_json::from_str(include_str!("../examples/job.json")).unwrap();
    q["params"]["resolution_px"] = json!([32, 32]);
    q["params"]["padding_px"] = json!(3);
    q["output_dir"] = json!("out");
    for (path, data) in [
        ("low.obj", LOW),
        ("high.obj", HIGH),
        ("bake_input.json", &asset.to_string()),
    ] {
        fs::write(d.path().join(path), data).unwrap()
    }
    (d, asset, q)
}
fn command(d: &Path, args: &[&str], input: &str, status: i32) -> Value {
    let mut proc = Command::new(env!("CARGO_BIN_EXE_bakekeel"))
        .args(args)
        .current_dir(d)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    proc.stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let out = proc.wait_with_output().unwrap();
    let s = String::from_utf8(out.stdout).unwrap();
    assert_eq!(s.lines().count(), 1);
    assert_eq!(out.status.code(), Some(status), "{s}");
    serde_json::from_str(&s).unwrap()
}
fn cli(d: &TempDir, op: &str, q: &Value, status: i32) -> Value {
    let r = command(
        d.path(),
        &[op, "--request", "-", "--json"],
        &q.to_string(),
        status,
    );
    assert_eq!(r["request_id"], q["request_id"]);
    assert_eq!(r["ok"], matches!(status, 0 | 3));
    assert_eq!(
        r["passed"],
        if status == 0 {
            json!(true)
        } else if status == 3 {
            json!(false)
        } else {
            Value::Null
        }
    );
    r
}
fn verify(path: &str) -> Value {
    json!({"interface_version":1,"request_id":"verify","inputs":{"result":format!("{path}/bake_result.json")},"params":{}})
}
fn bake(d: &TempDir, q: &mut Value, dir: &str) {
    q["output_dir"] = json!(dir);
    cli(d, "run", q, 0);
    cli(d, "check", &verify(dir), 0);
}
fn read(d: &TempDir, path: &str) -> Vec<u8> {
    let mut r = png::Decoder::new(std::io::BufReader::new(
        fs::File::open(d.path().join(path)).unwrap(),
    ))
    .read_info()
    .unwrap();
    let mut buf = vec![0; r.output_buffer_size().unwrap()];
    r.next_frame(&mut buf).unwrap();
    buf
}
fn asset(d: &TempDir, a: &Value) {
    fs::write(d.path().join("bake_input.json"), a.to_string()).unwrap()
}
fn basic(q: &mut Value, maps: Value) {
    q["params"]["maps"] = maps;
    q["params"].as_object_mut().unwrap().remove("outputs");
}
#[test]
fn discovery_and_recovery() {
    let (d, _, mut q) = setup();
    let r = command(d.path(), &["describe", "--json"], "", 0);
    assert_eq!(r["operations"], json!(["plan", "run", "check"]));
    let maps = json!([
        "normal_ts",
        "normal_os",
        "ao",
        "curvature",
        "thickness",
        "normal_ws",
        "id",
        "position",
        "height",
        "bent_normal",
        "opacity"
    ]);
    assert_eq!(r["maps"], maps);
    assert_eq!(
        r["map_options"]["source_attributes"],
        json!(["id", "opacity"])
    );
    assert_eq!(
        r["map_options"]["id_source"],
        json!(["material", "pair", "mesh", "group", "vertex_color"])
    );
    assert_eq!(r["modes"], json!(["high_to_low", "lod0", "mixed"]));
    assert_eq!(r["release_tag"], json!(option_env!("KEEL_RELEASE_TAG")));
    for op in ["plan", "run", "check"] {
        let r = command(d.path(), &["describe", op, "--schema", "--json"], "", 0);
        let defs = &r["request_schema"]["$defs"];
        assert_eq!(defs["Map"]["enum"], maps);
        assert_eq!(defs["Params"]["properties"]["maps"]["maxItems"], 11);
        for channel in ["normal_os.r", "normal_os.g", "normal_os.b"] {
            assert!(
                defs["Source"]["enum"]
                    .as_array()
                    .unwrap()
                    .contains(&json!(channel))
            );
        }
        for k in ["request_schema", "result_schema"] {
            assert_eq!(
                r[k]["$schema"],
                "https://json-schema.org/draft/2020-12/schema"
            )
        }
    }
    assert!(command(d.path(), &["nope", "--json"], "", 2)["operation"].is_null());
    assert_eq!(
        cli(
            &d,
            "run",
            &json!({"interface_version":7,"request_id":"bad"}),
            2
        )["error"]["code"],
        "UNSUPPORTED_VERSION"
    );
    for key in ["region", "reuse", "parts", "dirty_rect", "padding_pz"] {
        let mut bad = q.clone();
        bad["params"][key] = json!(true);
        cli(&d, "run", &bad, 2);
    }
    let mut bad = q.clone();
    bad["inputs"]["asset"] = json!("absent.json");
    assert_eq!(
        cli(&d, "check", &bad, 2)["error"]["code"],
        "INPUT_NOT_FOUND"
    );
    cli(&d, "check", &q, 0);
    cli(&d, "plan", &q, 0);
    q["dry_run"] = json!(true);
    cli(&d, "run", &q, 0);
    assert!(!d.path().join("out").exists());
    q["dry_run"] = json!(false);
    let (code, r) = bakekeel::job(
        "run",
        q.to_string().as_bytes(),
        d.path(),
        &AtomicBool::new(true),
    );
    assert_eq!(code, 1);
    assert_eq!(r["error"]["code"], "CANCELLED");
    assert!(!d.path().join("out").exists());
    fs::write(d.path().join("job.json"), q.to_string()).unwrap();
    let a = command(d.path(), &["run", "--request", "job.json", "--json"], "", 0);
    cli(&d, "check", &verify("out"), 0);
    let hash = fs::read(d.path().join("out/bake_result.json")).unwrap();
    cli(&d, "run", &q, 2);
    cli(&d, "plan", &q, 3);
    assert_eq!(
        hash,
        fs::read(d.path().join("out/bake_result.json")).unwrap()
    );
    q["output_dir"] = json!("stdin");
    let b = cli(&d, "run", &q, 0);
    assert_eq!(a["request_id"], b["request_id"]);
    assert_eq!(a["result"]["coverage"], b["result"]["coverage"]);
    assert_eq!(a["artifacts"][0], b["artifacts"][0]);
    cli(&d, "check", &verify("stdin"), 0);
    fs::write(d.path().join("high.obj"), format!("{HIGH}\n")).unwrap();
    assert_eq!(
        cli(&d, "check", &verify("out"), 3)["diagnostics"][0]["code"],
        "INPUT_DRIFT"
    );
    fs::write(d.path().join("high.obj"), HIGH).unwrap();
    fs::write(d.path().join("out/metal/mask.png"), "broken").unwrap();
    assert_eq!(
        cli(&d, "check", &verify("out"), 3)["diagnostics"][0]["code"],
        "CORRUPT_OUTPUT"
    );
    fs::remove_file(d.path().join("out/metal/mask.png")).unwrap();
    assert_eq!(
        cli(&d, "check", &verify("out"), 1)["error"]["code"],
        "CHECK_INCOMPLETE"
    );
}
#[test]
fn packed_channels_and_metric_slab() {
    let (d, _, mut q) = setup();
    bake(&d, &mut q, "packed");
    for name in ["normal_ts", "ao", "curvature", "thickness"] {
        basic(&mut q, json!([name]));
        bake(&d, &mut q, name);
    }
    basic(&mut q, json!(["normal_ts", "ao"]));
    bake(&d, &mut q, "both");
    let n = read(&d, "normal_ts/metal/normal_ts.png");
    let ao = read(&d, "ao/metal/ao.png");
    let c = read(&d, "curvature/metal/curvature.png");
    let t = read(&d, "thickness/metal/thickness.png");
    assert_eq!(n, read(&d, "packed/metal/normal.png"));
    assert_eq!(n, read(&d, "both/metal/normal_ts.png"));
    assert_eq!(ao, read(&d, "both/metal/ao.png"));
    let mask = read(&d, "packed/metal/mask.png");
    for i in 0..1024 {
        assert_eq!(mask[i * 4..i * 4 + 4], [ao[i], c[i], t[i], 255])
    }
    let center = 16 * 32 + 16;
    assert_eq!(ao[center], 255);
    assert_eq!(c[center], 128);
    assert!(t[center].abs_diff(128) <= 1);
    assert_eq!(n[center * 3 + 2], 255);
    assert_eq!(ao[0], 0);
    assert_eq!(ao[16 * 32 + 1], 255);
    q["params"]["outputs"] = json!([{"file":"mix.png","channels":[{"source":"ao","invert":true},"normal_ts.b",0,"normal_ts.r"]}]);
    bake(&d, &mut q, "mix");
    let mix = read(&d, "mix/metal/mix.png");
    for i in 0..1024 {
        assert_eq!(
            mix[i * 4..i * 4 + 4],
            [255 - ao[i], n[i * 3 + 2], 0, n[i * 3]]
        )
    }
}
#[test]
fn validation() {
    let (d, mut a, mut q) = setup();
    for layout in [
        json!([]),
        json!([{"file":"a.png","channels":[0,1]}]),
        json!([{"file":"../file.png","channels":["ao"]}]),
        json!([{"file":"a.png","channels":["ao"]},{"file":"A.png","channels":["ao"]}]),
        json!([{"file":"a.png","channels":["ao",2,1]}]),
        json!([{"file":"a.png","channels":["ao",{"source":"normal_ts.g","invert":true},1]}]),
    ] {
        q["params"]["outputs"] = layout;
        cli(&d, "plan", &q, 2);
    }
    basic(&mut q, json!([]));
    cli(&d, "run", &q, 2);
    basic(&mut q, json!(["thickness"]));
    fs::write(d.path().join("high.obj"), LOW).unwrap();
    assert_eq!(
        cli(&d, "run", &q, 3)["diagnostics"][0]["code"],
        "OPEN_SHELL"
    );
    basic(&mut q, json!(["normal_ts"]));
    for low in [
        LOW.replace("0.125", "-0.01"),
        LOW.replace("0.125", "0.01"),
        LOW.replace("0.125", "0.875"),
        LOW.replace("4/4/1", "4/2/1"),
    ] {
        fs::write(d.path().join("low.obj"), low).unwrap();
        cli(&d, "run", &q, 3);
    }
    fs::write(d.path().join("low.obj"), LOW).unwrap();
    a["pairs"][0]["uv_channel"] = json!("bake_uv");
    asset(&d, &a);
    cli(&d, "plan", &q, 3);
    a["pairs"][0]["uv_channel"] = json!("uv0");
    a["pairs"][0]["cage"] = json!("cage.obj");
    asset(&d, &a);
    fs::write(
        d.path().join("cage.obj"),
        LOW.replace(" 0 0.05", " 0.01 0.05")
            .replace(" 0 -0.05", " 0.01 -0.05")
            .replace("1/1/1 2/2/1 3/3/1", "2/2/1 3/3/1 1/1/1"),
    )
    .unwrap();
    cli(&d, "plan", &q, 3);
    fs::write(
        d.path().join("cage.obj"),
        LOW.replace(" 0 0.05", " 0.01 0.05")
            .replace(" 0 -0.05", " 0.01 -0.05"),
    )
    .unwrap();
    bake(&d, &mut q, "cage");
    a["pairs"][0]["low_sha256"] = json!("stale");
    asset(&d, &a);
    cli(&d, "plan", &q, 3);
}

#[test]
fn paired_occlusion_and_failures() {
    let (d, mut a, mut q) = setup();
    basic(&mut q, json!(["ao"]));
    let mut lid = a["pairs"][0].clone();
    lid["id"] = json!("lid");
    lid["set"] = json!("top");
    lid["transform"] = json!([[1, 0, 0, 0], [0, -1, 0, 0.008], [0, 0, 1, 0], [0, 0, 0, 1]]);
    a["pairs"].as_array_mut().unwrap().push(lid);
    asset(&d, &a);
    bake(&d, &mut q, "closed");
    for name in ["metal", "top"] {
        let value = read(&d, &format!("closed/{name}/ao.png"))[16 * 32 + 16];
        assert!(value > 50 && value < 200, "{value}")
    }
    let wrong = LOW.replace("f 1/1/1 3/3/1 4/4/1", "");
    fs::write(d.path().join("offset.obj"), wrong).unwrap();
    a["pairs"][0]["high"] = json!("offset.obj");
    a["pairs"][1]["transform"] = Value::Null;
    asset(&d, &a);
    q["output_dir"] = json!("failure");
    let r = cli(&d, "run", &q, 3);
    assert!(
        r["result"]["coverage"]["metal"]["wrong_hits"]
            .as_u64()
            .unwrap()
            > 0
    );
    assert!(!d.path().join("failure").exists());
    a["pairs"].as_array_mut().unwrap().pop();
    a["pairs"][0]["high"] = json!("back.obj");
    asset(&d, &a);
    fs::write(
        d.path().join("back.obj"),
        LOW.replace("vn 0 1 0", "vn 0 -1 0")
            .replace("2/2/1 3/3/1", "3/3/1 2/2/1")
            .replace("3/3/1 4/4/1", "4/4/1 3/3/1"),
    )
    .unwrap();
    let r = cli(&d, "run", &q, 3);
    assert!(
        r["result"]["coverage"]["metal"]["backfaces"]
            .as_u64()
            .unwrap()
            > 0
    );
    fs::write(
        d.path().join("back.obj"),
        LOW.replace("f 1/1/1 3/3/1 4/4/1", ""),
    )
    .unwrap();
    let r = cli(&d, "run", &q, 3);
    assert!(r["result"]["coverage"]["metal"]["misses"].as_u64().unwrap() > 0);
}
#[test]
fn normal_map_selection_and_channel_packing() {
    let (d, mut a, mut q) = setup();
    // Local slope y = 0.3x - 0.2z. Rotate, mirror, translate and apply
    // non-uniform scale. Its object normal still points along (-0.3, 1, 0.2).
    fs::write(d.path().join("high.obj"), SLOPE).unwrap();
    a["pairs"][0]["transform"] = json!([
        [0, 0, 2, 0.25],
        [0, -0.5, 0, 0.125],
        [-3, 0, 0, -0.5],
        [0, 0, 0, 1]
    ]);
    asset(&d, &a);
    q["params"]["front_m"] = json!(0.05);
    q["params"]["rear_m"] = json!(0.05);
    q["params"]["normal_y"] = json!("-Y");
    let expected = glam::Vec3::new(-0.3, 1., 0.2).normalize();
    for bits in [8, 16] {
        q["params"]["bit_depth"] = json!(bits);
        let name = |k: &str| format!("{k}-{bits}");
        let image = |dir: &str, file: &str| read(&d, &format!("{}/metal/{file}.png", name(dir)));
        for kind in ["normal_ts", "normal_os"] {
            basic(&mut q, json!([kind]));
            q["output_dir"] = json!(name(kind));
            let plan = cli(&d, "plan", &q, 0);
            assert_eq!(
                plan["result"]["files"],
                json!([
                    format!("metal/{kind}.png"),
                    "bake_result.json",
                    "keel_result.json"
                ])
            );
            bake(&d, &mut q, &name(kind));
            assert_eq!(
                fs::read_dir(d.path().join(name(kind)).join("metal"))
                    .unwrap()
                    .count(),
                1
            );
        }
        basic(&mut q, json!(["normal_os", "normal_ts"]));
        bake(&d, &mut q, &name("joint"));
        let ts = image("joint", "normal_ts");
        let os = image("joint", "normal_os");
        assert_eq!(ts, image("normal_ts", "normal_ts"));
        assert_eq!(os, image("normal_os", "normal_os"));
        let step = bits / 8;
        let code = |buf: &[u8], i: usize| -> u16 {
            if step == 1 {
                buf[i] as u16 * 257
            } else {
                u16::from_be_bytes([buf[2 * i], buf[2 * i + 1]])
            }
        };
        let rgb = |i: usize| {
            glam::Vec3::from_array([0, 1, 2].map(|c| code(&os, 3 * i + c) as f32 / 32767.5 - 1.))
        };
        let center = rgb(16 * 32 + 16);
        assert!((center.length() - 1.).abs() < 0.02);
        assert!(center.normalize().distance(expected) < if bits == 8 { 0.01 } else { 0.00004 });
        assert_eq!(rgb(0), glam::Vec3::NEG_ONE); // Beyond dilation.
        assert_eq!(rgb(16 * 32 + 1), center); // Within dilation.
        q["params"]["outputs"] = json!([{"file":"mix.png","channels":[
            "normal_os.b","normal_ts.g","normal_os.r","normal_os.g"
        ]}]);
        bake(&d, &mut q, &name("packed"));
        let packed = image("packed", "mix");
        for i in 0..32 * 32 {
            assert_eq!(
                [0, 1, 2, 3].map(|c| code(&packed, 4 * i + c)),
                [
                    code(&os, 3 * i + 2),
                    code(&ts, 3 * i + 1),
                    code(&os, 3 * i),
                    code(&os, 3 * i + 1)
                ]
            );
        }
    }
}

#[test]
fn object_normals_filter_high_shading_directions_in_local_space() {
    let (d, mut a, mut q) = setup();
    // A flat face with distinct, non-geometric shading normals on each side.
    let smooth = HIGH.replace(
        "f 1 2 3\nf 1 3 4",
        "vn -0.6 0.8 0\nvn 0.6 0.8 0\nf 1//1 2//2 3//2\nf 1//1 3//2 4//1",
    );
    fs::write(d.path().join("high.obj"), smooth).unwrap();
    a["pairs"][0]["transform"] = json!([[2, 0, 0, 0], [0, 0.5, 0, 0], [0, 0, 1, 0], [0, 0, 0, 1]]);
    asset(&d, &a);
    basic(&mut q, json!(["normal_os"]));
    q["params"]["bit_depth"] = json!(16);
    q["params"]["resolution_px"] = json!([8, 8]);
    q["params"]["padding_px"] = json!(0);
    q["params"]["samples_per_axis"] = json!(2);
    bake(&d, &mut q, "smooth");
    let os = read(&d, "smooth/metal/normal_os.png");
    // UVs span [1,7]. Both corner normals have identical transformed length.
    for x in 1..7 {
        let at = |offset: f32| {
            let u = (x as f32 + offset - 1.) / 6.;
            glam::Vec3::new(1.2 * u - 0.6, 0.8, 0.).normalize()
        };
        let expected = (at(0.25) + at(0.75)).normalize();
        let i = (4 * 8 + x) * 6;
        let actual = glam::Vec3::from_array(
            [0, 2, 4].map(|j| u16::from_be_bytes([os[i + j], os[i + j + 1]]) as f32 / 32767.5 - 1.),
        );
        assert!(
            actual.distance(expected) < 0.00004,
            "{x}: {actual} vs {expected}"
        );
    }
}

#[test]
fn object_normal_layout_rejections() {
    let (d, _, mut q) = setup();
    for (maps, sources, error) in [
        (json!(["normal_os"]), json!(["normal_ts.r"]), "MAP_MISMATCH"),
        (json!(["normal_ts"]), json!(["normal_os.b"]), "MAP_MISMATCH"),
        (
            json!(["normal_ts", "normal_os"]),
            json!(["normal_os.g"]),
            "MAP_MISMATCH",
        ),
        (
            json!(["normal_os"]),
            json!([{"source":"normal_os.g","invert":true}]),
            "NORMAL_INVERT",
        ),
        (
            json!(["normal_os", "normal_os"]),
            json!(["normal_os.r"]),
            "INVALID_PARAMS",
        ),
    ] {
        q["params"]["maps"] = maps;
        q["params"]["outputs"] = json!([{"file":"n.png","channels":sources}]);
        for op in ["plan", "check", "run"] {
            assert_eq!(cli(&d, op, &q, 2)["error"]["code"], error);
        }
        assert!(!d.path().join("out").exists());
    }
}

#[test]
fn mirrored_slope_and_green_flip() {
    let (d, _, mut q) = setup();
    basic(&mut q, json!(["normal_ts", "normal_os", "ao"]));
    q["params"]["front_m"] = json!(0.05);
    q["params"]["rear_m"] = json!(0.05);
    q["params"]["padding_px"] = json!(1);
    fs::write(d.path().join("high.obj"), SLOPE).unwrap();
    let low = "v -0.05 0 0.05\nv 0 0 0.05\nv 0 0 -0.05\nv -0.05 0 -0.05\nv 0.05 0 0.05\nv 0.05 0 -0.05\nvt 0.125 0.125\nvt 0.4375 0.125\nvt 0.4375 0.875\nvt 0.125 0.875\nvt 0.875 0.125\nvt 0.5625 0.125\nvt 0.5625 0.875\nvt 0.875 0.875\nf 1/1 2/2 3/3\nf 1/1 3/3 4/4\nf 2/5 5/6 6/7\nf 2/5 6/7 3/8";
    fs::write(d.path().join("low.obj"), low).unwrap();
    for (name, sign) in [("+Y", 1.), ("-Y", -1.)] {
        q["params"]["normal_y"] = json!(name);
        bake(&d, &mut q, name);
        let n = read(&d, &format!("{name}/metal/normal_ts.png"));
        let os = read(&d, &format!("{name}/metal/normal_os.png"));
        assert_eq!(os, read(&d, "+Y/metal/normal_os.png"));
        let ao = read(&d, &format!("{name}/metal/ao.png"));
        for x in [8, 22] {
            let i = 16 * 32 + x;
            assert_eq!(ao[i], 255);
            let local =
                glam::Vec3::from_array([0, 1, 2].map(|j| os[3 * i + j] as f32 / 127.5 - 1.))
                    .normalize();
            assert!(local.distance(glam::Vec3::new(-0.3, 1., 0.2).normalize()) < 0.01);
            let actual =
                glam::Vec3::from_array([0, 1, 2].map(|j| n[3 * i + j] as f32 / 127.5 - 1.))
                    .normalize();
            let expected =
                glam::Vec3::new(if x == 8 { -0.3 } else { 0.3 }, -0.2 * sign, 1.).normalize();
            assert!(actual.dot(expected) > 1f32.to_radians().cos(), "{actual}");
        }
    }
}

#[test]
fn cancellation_after_staging() {
    use std::{
        sync::atomic::Ordering,
        thread,
        time::{Duration, Instant},
    };
    let (d, _, mut q) = setup();
    q["params"]["resolution_px"] = json!([512, 512]);
    q["params"]["samples_per_axis"] = json!(4);
    let flag = AtomicBool::new(false);
    let bytes = q.to_string();
    thread::scope(|scope| {
        let worker = scope.spawn(|| bakekeel::job("run", bytes.as_bytes(), d.path(), &flag));
        let limit = Instant::now() + Duration::from_secs(10);
        while !fs::read_dir(d.path()).unwrap().any(|entry| {
            entry
                .unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with(".bakekeel-")
        }) {
            assert!(Instant::now() < limit && !worker.is_finished());
            thread::yield_now();
        }
        flag.store(true, Ordering::SeqCst);
        let (code, reply) = worker.join().unwrap();
        assert_eq!(code, 1);
        assert_eq!(reply["error"]["code"], "CANCELLED");
    });
    assert_eq!(fs::read_dir(d.path()).unwrap().count(), 3);
}

#[test]
fn signed_bend_and_named_uv() {
    use sha2::{Digest, Sha256};
    let (d, mut a, mut q) = setup();
    basic(&mut q, json!(["curvature"]));
    q["params"]["curvature_radius_m"] = json!(0.01);
    let digest = format!("{:x}", Sha256::digest(LOW.as_bytes()));
    let coords = json!([
        [0.125, 0.125],
        [0.875, 0.125],
        [0.875, 0.875],
        [0.125, 0.125],
        [0.875, 0.875],
        [0.125, 0.875]
    ]);
    a["pairs"][0]["uv_channel"] = json!("bake_uv");
    a["pairs"][0]["uv_proof"] = json!({"channel":"bake_uv","low_sha256":digest,"corners":coords});
    asset(&d, &a);
    for (name, height) in [("convex", 0.003), ("concave", -0.003)] {
        let high = format!(
            "v -0.05 0 0.05\nv 0 {height} 0.05\nv 0 {height} -0.05\nv -0.05 0 -0.05\nv 0.05 0 0.05\nv 0.05 0 -0.05\nf 1 2 3\nf 1 3 4\nf 2 5 6\nf 2 6 3"
        );
        fs::write(d.path().join("high.obj"), high).unwrap();
        bake(&d, &mut q, name);
        let value = read(&d, &format!("{name}/metal/curvature.png"))[16 * 32 + 16];
        assert!(
            if height > 0. {
                value > 128
            } else {
                value < 127
            },
            "{value}"
        );
    }
    a["pairs"][0]["uv_proof"]["corners"][1][1] = json!(0.2);
    asset(&d, &a);
    assert_eq!(
        cli(&d, "check", &q, 3)["diagnostics"][0]["code"],
        "UV_PROOF"
    );
}

#[test]
fn bit_depth_controls_storage_validation_and_packing() {
    let (d, _, mut q) = setup();
    let desc = command(d.path(), &["describe", "--json"], "", 0);
    assert!(
        desc["formats"]
            .as_array()
            .unwrap()
            .contains(&json!("linear_png16"))
    );
    for op in ["check", "plan", "run"] {
        let doc = command(d.path(), &["describe", op, "--schema", "--json"], "", 0);
        let schema = &doc["request_schema"]["$defs"]["Params"]["properties"]["bit_depth"];
        assert_eq!(schema["enum"], json!([8, 16]));
        assert_eq!(schema["default"], 8);
    }
    for v in [json!(0), json!(12), json!(256), json!("16"), Value::Null] {
        q["params"]["bit_depth"] = v;
        cli(&d, "run", &q, 2);
        assert!(!d.path().join("out").exists());
    }
    q["params"]["bit_depth"] = json!(16);
    assert_eq!(cli(&d, "plan", &q, 0)["result"]["bit_depth"], 16);
    bake(&d, &mut q, "wide");
    let check = verify("wide");
    assert_eq!(cli(&d, "check", &check, 0)["result"]["bit_depth"], 16);
    let mut common = check.clone();
    common["inputs"]["result"] = json!("wide/keel_result.json");
    assert_eq!(cli(&d, "check", &common, 0)["result"]["bit_depth"], 16);
    let wide = |name: &str| -> Vec<u16> {
        let bytes = read(&d, name);
        bytes
            .chunks_exact(2)
            .map(|v| u16::from_be_bytes([v[0], v[1]]))
            .collect()
    };
    let n = wide("wide/metal/normal.png");
    let mask = wide("wide/metal/mask.png");
    let i = 16 * 32 + 16;
    assert_eq!(n.len(), 32 * 32 * 3);
    assert_eq!(mask.len(), 32 * 32 * 4);
    assert_eq!(&n[3 * i..3 * i + 3], &[32768, 32768, 65535]);
    assert_eq!(mask[4 * i], 65535);
    assert_eq!(mask[4 * i + 1], 32768);
    assert!(mask[4 * i + 2].abs_diff(32768) <= 1);
    assert_eq!(mask[4 * i + 3], 65535);
    // A genuine midpoint in UNORM16 cannot come from replicating an 8-bit channel.
    assert_ne!(n[i * 3] % 257, 0);
    basic(&mut q, json!(["ao"]));
    bake(&d, &mut q, "scalar");
    let ao = wide("scalar/metal/ao.png");
    q["params"]["outputs"] =
        json!([{"file":"inverse.png","channels":[1,{"source":"ao","invert":true},0]}]);
    bake(&d, &mut q, "inverted");
    let inv = wide("inverted/metal/inverse.png");
    for j in 0..1024 {
        assert_eq!(mask[4 * j], ao[j]);
        assert_eq!(&inv[3 * j..3 * j + 3], &[u16::MAX, u16::MAX - ao[j], 0]);
    }
    // Matching file hashes cannot make a PNG with a different bit depth pass.
    let path = d.path().join("wide/bake_result.json");
    let mut m: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    m["params"]["bit_depth"] = json!(8);
    fs::write(path, m.to_string()).unwrap();
    assert_eq!(
        cli(&d, "check", &check, 3)["diagnostics"][0]["code"],
        "CORRUPT_OUTPUT"
    );
}

#[test]
fn legacy_depth_and_partial_tiles() {
    let (d, _, mut q) = setup();
    q["params"]["resolution_px"] = json!([67, 257]);
    q["params"]["samples_per_axis"] = json!(1);
    q["params"]["ao_rays"] = json!(8);
    bake(&d, &mut q, "default");
    q["params"]["bit_depth"] = json!(8);
    bake(&d, &mut q, "explicit");
    for name in ["normal.png", "mask.png"] {
        let raw = read(&d, &format!("default/metal/{name}"));
        assert_eq!(raw, read(&d, &format!("explicit/metal/{name}")));
    }
    let path = d.path().join("default/bake_result.json");
    let mut m: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    m["params"].as_object_mut().unwrap().remove("bit_depth");
    m["params"].as_object_mut().unwrap().remove("backend");
    fs::write(path, m.to_string()).unwrap();
    assert_eq!(
        cli(&d, "check", &verify("default"), 0)["result"]["bit_depth"],
        8
    );
}

#[test]
fn ao_across_tile_and_band_boundaries() {
    let (d, mut a, mut q) = setup();
    basic(&mut q, json!(["ao"]));
    let mut lid = a["pairs"][0].clone();
    lid["id"] = json!("lid");
    lid["set"] = json!("roof");
    lid["transform"] = json!([
        [1, 0, 0, 0.05],
        [0, -1, 0, 0.008],
        [0, 0, 1, 0.05],
        [0, 0, 0, 1]
    ]);
    a["pairs"].as_array_mut().unwrap().push(lid);
    asset(&d, &a);
    q["params"]["resolution_px"] = json!([128, 512]);
    q["params"]["samples_per_axis"] = json!(1);
    q["params"]["ao_rays"] = json!(24);
    q["params"]["padding_px"] = json!(6);
    // Move both charts by an even number of texels so sample rotations
    // agree. The shadow edge crosses the 256-row boundary in the first job.
    let shifted = LOW.replace("0.125", "0.1875").replace("0.875", "0.9375");
    for bits in [8, 16] {
        q["params"]["bit_depth"] = json!(bits);
        let mut outputs = vec![];
        for (name, obj) in [("first", LOW), ("shifted", &shifted)] {
            fs::write(d.path().join("low.obj"), obj).unwrap();
            let name = format!("{name}-{bits}");
            bake(&d, &mut q, &name);
            outputs.push(read(&d, &format!("{name}/metal/ao.png")));
        }
        let [first, second] = outputs.as_slice() else {
            unreachable!()
        };
        let step = bits / 8;
        assert!(first[(320 * 128 + 96) * step] < 230);
        assert_eq!(first[(180 * 128 + 32) * step], 255);
        for y in 32..512 {
            let i = y * 128 * step;
            let j = ((y - 32) * 128 + 8) * step;
            assert_eq!(
                &first[i..i + 120 * step],
                &second[j..j + 120 * step],
                "row {y}"
            );
        }
    }
}

#[test]
fn backend_contract_and_previews() {
    let (d, _, mut q) = setup();
    let info = command(d.path(), &["describe", "--json"], "", 0);
    assert_eq!(info["platform"]["backend"], "cpu");
    assert_eq!(
        info["features"].as_array().unwrap().contains(&json!("gpu")),
        cfg!(bake_gpu)
    );
    let advertised = info["features"].as_array().unwrap();
    assert_eq!(advertised.contains(&json!("dxr")), cfg!(bake_dxr));
    let apis = &info["platform"]["gpu_apis"];
    if cfg!(bake_dxr) {
        assert_eq!(apis, &json!(["d3d12_dxr", "d3d11"]));
    } else if cfg!(bake_gpu) {
        assert_eq!(apis, &json!(["d3d11"]));
    } else {
        assert!(apis.is_null());
    }
    assert_eq!(info["platform"]["gpu_api"], apis[0]);
    assert_eq!(cli(&d, "plan", &q, 0)["result"]["backend"], "cpu");
    for op in ["plan", "run", "check"] {
        let schema = command(d.path(), &["describe", op, "--schema", "--json"], "", 0);
        let defs = &schema["request_schema"]["$defs"];
        assert_eq!(defs["Backend"]["enum"], json!(["cpu", "gpu"]));
        assert_eq!(defs["Params"]["properties"]["backend"]["default"], "cpu");
        let props = &schema["result_schema"]["properties"];
        if op != "plan" {
            assert_eq!(props["gpu_api"]["enum"], json!(["d3d12_dxr", "d3d11"]));
            assert_eq!(
                props["gpu_fallback"]["enum"],
                json!(["dxr_unavailable", "dxr_init_failed", "dxr_not_built"])
            );
        }
    }
    for value in [json!("auto"), json!(false), json!(null), json!("cuda")] {
        q["params"]["backend"] = value;
        assert_eq!(cli(&d, "plan", &q, 2)["error"]["code"], "INVALID_PARAMS");
    }
    q["params"]["backend"] = json!("gpu");
    for op in ["plan", "check"] {
        assert_eq!(cli(&d, op, &q, 0)["result"]["backend"], "gpu");
    }
    q["dry_run"] = json!(true);
    let preview = cli(&d, "run", &q, 0);
    assert_eq!(preview["result"]["backend"], "gpu");
    for field in ["gpu_api", "gpu_fallback", "gpu_device"] {
        assert!(preview["result"].get(field).is_none());
    }
    #[cfg(not(bake_gpu))]
    {
        q["dry_run"] = json!(false);
        assert_eq!(cli(&d, "run", &q, 1)["error"]["code"], "GPU_UNAVAILABLE");
    }
    assert!(!d.path().join("out").exists());
}

#[test]
fn backend_manifest_integrity() {
    let (d, _, mut q) = setup();
    bake(&d, &mut q, "out");
    let path = d.path().join("out/keel_result.json");
    let mut v: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    v["result"]["backend"] = json!("gpu");
    fs::write(&path, v.to_string()).unwrap();
    let mut verify_common = verify("out");
    verify_common["inputs"]["result"] = json!("out/keel_result.json");
    assert_eq!(
        cli(&d, "check", &verify_common, 3)["diagnostics"][0]["code"],
        "INVALID_RESULT"
    );
    let native = d.path().join("out/bake_result.json");
    let mut m: Value = serde_json::from_slice(&fs::read(&native).unwrap()).unwrap();
    for api in ["unknown", "d3d12_dxr", "d3d11"] {
        m["gpu_api"] = json!(api);
        fs::write(&native, m.to_string()).unwrap();
        assert_eq!(
            cli(&d, "check", &verify("out"), 3)["diagnostics"][0]["code"],
            "INVALID_RESULT"
        );
    }
    m.as_object_mut().unwrap().remove("gpu_api");
    m["params"]["backend"] = json!("gpu");
    fs::write(&native, m.to_string()).unwrap();
    assert_eq!(
        cli(&d, "check", &verify("out"), 3)["diagnostics"][0]["code"],
        "INVALID_RESULT"
    );
}

#[cfg(bake_gpu)]
#[test]
#[ignore = "requires a hardware D3D11 device"]
fn hardware_matches_cpu_across_jobs() {
    let (d, mut a, mut q) = setup();
    let mut baker = bakekeel::Baker::default();
    let flag = AtomicBool::new(false);
    let mut previous_api = Value::Null;
    let mut compare = |q: &mut Value, label: &str| {
        let cpu = format!("cpu-{label}");
        let gpu = format!("gpu-{label}");
        q["params"]["backend"] = json!("cpu");
        q["output_dir"] = json!(cpu);
        let reference = cli(&d, "run", q, 0);
        q["params"]["backend"] = json!("gpu");
        q["output_dir"] = json!(gpu);
        let (code, r) = baker.job("run", q.to_string().as_bytes(), d.path(), &flag);
        assert_eq!(code, 0, "{r}");
        assert_eq!(r["result"]["backend"], "gpu");
        let name = &r["result"]["gpu_device"];
        assert!(!name.as_str().unwrap().is_empty());
        assert_eq!(r["result"]["coverage"], reference["result"]["coverage"]);
        let get = |dir: &str| -> Value {
            serde_json::from_slice(&fs::read(d.path().join(dir).join("bake_result.json")).unwrap())
                .unwrap()
        };
        let m = get(&gpu);
        assert_eq!(m["outputs"], get(&cpu)["outputs"], "{label}");
        assert_eq!(m["gpu_device"], *name);
        let api = &r["result"]["gpu_api"];
        let reason = &r["result"]["gpu_fallback"];
        assert_eq!(&m["gpu_api"], api);
        assert_eq!(&m["gpu_fallback"], reason);
        let ao = q["params"]["maps"]
            .as_array()
            .unwrap()
            .contains(&json!("ao"));
        if !ao {
            assert_eq!(api, "d3d11");
            assert!(reason.is_null());
        } else if !cfg!(bake_dxr) {
            assert_eq!(api, "d3d11");
            assert_eq!(reason, "dxr_not_built");
        } else if api == "d3d12_dxr" {
            assert!(reason.is_null());
        } else {
            assert_eq!(api, "d3d11");
            assert_eq!(reason, "dxr_unavailable");
        }
        // Only a change in the actual path should reopen the device here.
        assert_eq!(
            m["timings_ms"]["gpu_init"].is_number(),
            *api != previous_api,
            "{label}"
        );
        previous_api = api.clone();
        let mut check = verify(&gpu);
        for file in ["bake_result", "keel_result"] {
            check["inputs"]["result"] = json!(format!("{gpu}/{file}.json"));
            let report = cli(&d, "check", &check, 0);
            assert_eq!(report["result"]["gpu_device"], *name);
            assert_eq!(report["result"]["gpu_api"], *api);
            assert_eq!(report["result"]["gpu_fallback"], *reason);
        }
    };
    // Four maps, packed outputs, odd dimensions and a partial last band.
    q["params"]["resolution_px"] = json!([75, 257]);
    compare(&mut q, "first");
    let cage = LOW
        .replace(" 0 0.05", " 0.01 0.05")
        .replace(" 0 -0.05", " 0.01 -0.05");
    fs::write(d.path().join("cage.obj"), cage).unwrap();
    a["pairs"][0]["cage"] = json!("cage.obj");
    q["params"]["bit_depth"] = json!(16);
    q["params"]["normal_y"] = json!("-Y");
    asset(&d, &a);
    compare(&mut q, "cage");
    // A fresh scene on the same device must include cross-set occluders.
    a["pairs"][0].as_object_mut().unwrap().remove("cage");
    let mut roof = a["pairs"][0].clone();
    roof["id"] = json!("lid");
    roof["set"] = json!("roof");
    roof["transform"] = json!([
        [1, 0, 0, 0.05],
        [0, -1, 0, 0.008],
        [0, 0, 1, 0.05],
        [0, 0, 0, 1]
    ]);
    a["pairs"].as_array_mut().unwrap().push(roof);
    asset(&d, &a);
    basic(&mut q, json!(["ao"]));
    q["params"]["samples_per_axis"] = json!(1);
    q["params"]["resolution_px"] = json!([128, 512]);
    compare(&mut q, "shadow");
    let ao = read(&d, "gpu-shadow/metal/ao.png");
    assert!(ao[(320 * 128 + 96) * 2] < 230);
    // Exercise all 64 lanes, unused lanes and partial tiles.
    a["pairs"].as_array_mut().unwrap().pop();
    asset(&d, &a);
    q["params"]["samples_per_axis"] = json!(8);
    q["params"]["ao_rays"] = json!(7);
    q["params"]["resolution_px"] = json!([31, 33]);
    compare(&mut q, "last");
    for s in [3, 4, 5, 6, 7] {
        q["params"]["samples_per_axis"] = json!(s);
        compare(&mut q, &format!("grid-{s}"));
    }
    // With the largest ray budget even one row needs multiple fenced dispatches.
    q["params"]["samples_per_axis"] = json!(8);
    q["params"]["ao_rays"] = json!(4096);
    q["params"]["padding_px"] = json!(0);
    q["params"]["resolution_px"] = json!([271, 2]);
    compare(&mut q, "split-row");
    // Empty first and last bands, with no AO directions on the new job.
    basic(&mut q, json!(["thickness"]));
    q["params"]["samples_per_axis"] = json!(1);
    q["params"]["resolution_px"] = json!([31, 2049]);
    compare(&mut q, "thin");
    basic(&mut q, json!(["normal_ts", "ao"]));
    q["params"]["ao_rays"] = json!(16);
    compare(&mut q, "resume-ao");
    // Alternate the two independent normal planes on the same device. A
    // non-axis-aligned slope exposes transpose and per-channel mistakes.
    fs::write(d.path().join("high.obj"), SLOPE).unwrap();
    a["pairs"][0]["transform"] = json!([
        [0, 0, 2, 0.25],
        [0, -0.5, 0, 0.125],
        [-3, 0, 0, -0.5],
        [0, 0, 0, 1]
    ]);
    asset(&d, &a);
    q["params"]["front_m"] = json!(0.05);
    q["params"]["rear_m"] = json!(0.05);
    q["params"]["samples_per_axis"] = json!(3);
    q["params"]["resolution_px"] = json!([73, 259]);
    for bits in [8, 16] {
        q["params"]["bit_depth"] = json!(bits);
        for (label, maps) in [
            ("object", json!(["normal_os"])),
            ("tangent", json!(["normal_ts"])),
            ("pair", json!(["normal_os", "normal_ts"])),
            ("object-ao", json!(["normal_os", "ao"])),
            ("pair-ao", json!(["normal_ts", "ao", "normal_os"])),
        ] {
            basic(&mut q, maps);
            compare(&mut q, &format!("{label}-{bits}"));
        }
    }
}

#[cfg(bake_gpu)]
#[test]
#[ignore = "requires a hardware D3D11 device"]
fn hardware_rejects_bad_projections_without_publication() {
    let (d, mut a, mut q) = setup();
    basic(&mut q, json!(["normal_ts"]));
    let mut lid = a["pairs"][0].clone();
    lid["id"] = json!("lid");
    lid["set"] = json!("roof");
    a["pairs"].as_array_mut().unwrap().push(lid);
    a["pairs"][0]["high"] = json!("partial.obj");
    fs::write(
        d.path().join("partial.obj"),
        LOW.replace("f 1/1/1 3/3/1 4/4/1", ""),
    )
    .unwrap();
    for counter in ["wrong_hits", "misses", "backfaces"] {
        asset(&d, &a);
        q["params"]["backend"] = json!("cpu");
        let cpu = cli(&d, "run", &q, 3);
        q["params"]["backend"] = json!("gpu");
        let gpu = cli(&d, "run", &q, 3);
        let counts = &gpu["result"]["coverage"];
        assert_eq!(*counts, cpu["result"]["coverage"]);
        assert!(counts["metal"][counter].as_u64().unwrap() > 0);
        assert!(!d.path().join("out").exists());
        if counter == "wrong_hits" {
            a["pairs"].as_array_mut().unwrap().pop();
        } else {
            let back = LOW
                .replace("vn 0 1 0", "vn 0 -1 0")
                .replace("2/2/1 3/3/1", "3/3/1 2/2/1")
                .replace("3/3/1 4/4/1", "4/4/1 3/3/1");
            fs::write(d.path().join("partial.obj"), back).unwrap();
        }
    }
}

#[cfg(bake_gpu)]
#[test]
#[ignore = "requires hardware D3D11 or DXR"]
fn gpu_full_16_bit_packed_job_across_sets() {
    let (d, mut a, mut q) = setup();
    let base = d.path();
    let slab = a["pairs"][0].clone();
    let mut lid = slab.clone();
    lid["id"] = json!("lid");
    lid["set"] = json!("roof");
    lid["transform"] = json!([
        [1, 0, 0, 0.05],
        [0, -1, 0, 0.008],
        [0, 0, 1, 0.05],
        [0, 0, 0, 1]
    ]);
    let mut pairs = vec![slab.clone(), lid];
    // Two more meshes share a third texture set, away from the occluder.
    for (name, from, to, x) in [
        ("left", "vt 0.875 ", "vt 0.4375 ", 0.3),
        ("right", "vt 0.125 ", "vt 0.5625 ", 0.5),
    ] {
        let mut pair = slab.clone();
        pair["id"] = json!(name);
        pair["set"] = json!("trim");
        pair["low"] = json!(format!("{name}.obj"));
        // The second island faces -X in the assembly. Both still face +Y locally.
        pair["transform"] = if name == "right" {
            json!([[0, -1, 0, x], [1, 0, 0, 0], [0, 0, 1, 0], [0, 0, 0, 1]])
        } else {
            json!([[1, 0, 0, x], [0, 1, 0, 0], [0, 0, 1, 0], [0, 0, 0, 1]])
        };
        fs::write(base.join(format!("{name}.obj")), LOW.replace(from, to)).unwrap();
        pairs.push(pair);
    }
    a["pairs"] = json!(pairs);
    asset(&d, &a);
    q["params"]["bit_depth"] = json!(16);
    q["params"]["resolution_px"] = json!([128, 128]);
    q["params"]["maps"]
        .as_array_mut()
        .unwrap()
        .push(json!("normal_os"));
    q["params"]["outputs"].as_array_mut().unwrap().push(json!({
        "file":"object.png","channels":["normal_os.r","normal_os.g","normal_os.b"]
    }));
    q["params"]["outputs"].as_array_mut().unwrap().push(json!({
        "file":"inverse.png","channels":[{"source":"ao","invert":true}]
    }));
    bake(&d, &mut q, "cpu");
    q["params"]["backend"] = json!("gpu");
    q["output_dir"] = json!("gpu");
    let run = cli(&d, "run", &q, 0);
    let r = &run["result"];
    assert_eq!(r["pairs"], 4);
    assert_eq!(r["sets"], 3);
    assert_eq!(r["bit_depth"], 16);
    assert_eq!(r["coverage_sets_total"], 3);
    assert!(r["coverage"].get("trim").is_none());
    assert_eq!(r["coverage_totals"]["covered_pixels"], 96 * (96 + 96 + 80));
    let manifest = |file: &str| -> Value {
        serde_json::from_slice(&fs::read(base.join(file)).unwrap()).unwrap()
    };
    let m = manifest("gpu/bake_result.json");
    let cpu = manifest("cpu/bake_result.json");
    assert_eq!(m["coverage"], cpu["coverage"]);
    assert_eq!(m["outputs"], cpu["outputs"]);
    assert_eq!(m["sets"]["trim"], json!(["left", "right"]));
    assert_eq!(m["outputs"].as_array().unwrap().len(), 12);
    let mut common = manifest("gpu/keel_result.json");
    assert_eq!(common["result"]["coverage"], m["coverage"]);
    for name in ["bake", "keel"] {
        let mut check = verify("gpu");
        check["inputs"]["result"] = json!(format!("gpu/{name}_result.json"));
        let reply = cli(&d, "check", &check, 0);
        assert_eq!(reply["result"]["files_checked"], 12);
        assert_eq!(reply["result"]["gpu_api"], r["gpu_api"]);
    }
    let mut saw_fractional = false;
    for set in ["metal", "roof", "trim"] {
        let local = read(&d, &format!("gpu/{set}/object.png"));
        for x in [32, 96] {
            let mid = (64 * 128 + x) * 6;
            assert_eq!(&local[mid..mid + 6], &[128, 0, 255, 255, 128, 0], "{set}");
        }
        let path = format!("gpu/{set}/mask.png");
        assert_eq!(fs::read(base.join(&path)).unwrap()[24], 16);
        let mask = read(&d, &path);
        let inverse = read(&d, &format!("gpu/{set}/inverse.png"));
        let code = |v: &[u8]| u16::from_be_bytes([v[0], v[1]]);
        for (rgba, inv) in mask.chunks_exact(8).zip(inverse.chunks_exact(2)) {
            let ao = code(rgba);
            assert_eq!(!ao, code(inv));
            saw_fractional |= ao % 257 != 0;
        }
        let at = |x: usize, y: usize| code(&mask[(y * 128 + x) * 8..]);
        if set == "metal" {
            assert!(at(96, 80) < 60000);
        }
        if set == "trim" {
            assert_eq!((at(32, 64), at(96, 64)), (65535, 65535));
        }
    }
    assert!(saw_fractional, "16-bit AO must not be expanded 8-bit codes");
    // Integrity checks cover the actual device path as well as the textures.
    let mut check = verify("gpu");
    check["inputs"]["result"] = json!("gpu/keel_result.json");
    common["result"]["gpu_api"] = json!(if r["gpu_api"] == "d3d11" {
        "d3d12_dxr"
    } else {
        "d3d11"
    });
    fs::write(base.join("gpu/keel_result.json"), common.to_string()).unwrap();
    assert_eq!(
        cli(&d, "check", &check, 3)["diagnostics"][0]["code"],
        "INVALID_RESULT"
    );
    let mut native = m;
    native["gpu_api"] = json!("d3d12_dxr");
    native["gpu_fallback"] = json!("dxr_unavailable");
    fs::write(base.join("gpu/bake_result.json"), native.to_string()).unwrap();
    assert_eq!(
        cli(&d, "check", &verify("gpu"), 3)["diagnostics"][0]["code"],
        "INVALID_RESULT"
    );
    // A legacy D3D11 record has only gpu_device.
    for field in ["gpu_api", "gpu_fallback"] {
        native.as_object_mut().unwrap().remove(field);
    }
    fs::write(base.join("gpu/bake_result.json"), native.to_string()).unwrap();
    let old = cli(&d, "check", &verify("gpu"), 0);
    assert!(old["result"].get("gpu_api").is_none());
}

// A 100 x 100 x 10 mm plate. Six disjoint UV charts share one closed shell.
fn charted_plate() -> String {
    let mut data = HIGH.split_once("f 1 2 3").unwrap().0.to_string();
    for (i, side) in [
        [1, 2, 3, 4],
        [5, 8, 7, 6],
        [1, 5, 6, 2],
        [2, 6, 7, 3],
        [3, 7, 8, 4],
        [4, 8, 5, 1],
    ]
    .iter()
    .enumerate()
    {
        for (u, v) in [(4, 4), (28, 4), (28, 28), (4, 28)] {
            let x = (32 * (i % 3) + u) as f32 / 96.;
            let y = (32 * (i / 3) + v) as f32 / 64.;
            data.push_str(&format!("vt {x} {y}\n"));
        }
        for idx in [[0, 1, 2], [0, 2, 3]] {
            data.push('f');
            for j in idx {
                data.push_str(&format!(" {}/{}", side[j], i * 4 + j + 1));
            }
            data.push('\n');
        }
    }
    data
}

fn direct_setup() -> (TempDir, Value, Value) {
    let (d, mut a, mut q) = setup();
    a["pairs"][0].as_object_mut().unwrap().remove("high");
    asset(&d, &a);
    fs::remove_file(d.path().join("high.obj")).unwrap();
    q["params"]["mode"] = json!("lod0");
    q["params"].as_object_mut().unwrap().remove("front_m");
    q["params"].as_object_mut().unwrap().remove("rear_m");
    (d, a, q)
}

#[test]
fn lod0_is_explicit_and_requires_only_low() {
    let (d, a, mut q) = direct_setup();
    assert_eq!(
        cli(&d, "check", &q, 3)["diagnostics"][0]["code"],
        "OPEN_SHELL"
    );
    basic(&mut q, json!(["normal_ts", "normal_os", "ao", "curvature"]));
    let original = cli(&d, "plan", &q, 0);
    let r = &original["result"];
    assert_eq!(r["high_triangles"], 0);
    assert_eq!(r["low_triangles"], 2);
    assert_eq!(r["mode"], "lod0");
    assert_eq!(r["inputs"].as_array().unwrap().len(), 2);
    assert_eq!(cli(&d, "check", &q, 0)["result"]["mode"], "lod0");
    let mut preview = q.clone();
    preview["dry_run"] = json!(true);
    assert_eq!(cli(&d, "run", &preview, 0)["result"]["mode"], "lod0");
    assert!(!d.path().join("out").exists());
    for name in ["high", "high_sha256", "cage", "cage_sha256"] {
        let mut conflicting = a.clone();
        conflicting["pairs"][0][name] = json!("stale.obj");
        asset(&d, &conflicting);
        assert_eq!(
            cli(&d, "run", &q, 2)["error"]["code"],
            if name == "cage_sha256" {
                "PAIR"
            } else {
                "LOD0_INPUT"
            }
        );
    }
    asset(&d, &a);
    q["params"]["front_m"] = json!(0.1);
    assert_eq!(cli(&d, "run", &q, 2)["error"]["code"], "INVALID_PARAMS");
    q["params"]["rear_m"] = json!(0.1);
    q["params"].as_object_mut().unwrap().remove("mode");
    assert_eq!(cli(&d, "plan", &q, 2)["error"]["code"], "MISSING_HIGH");
    assert!(!d.path().join("out").exists());
}

fn lod0_plate_jobs(gpu: bool) {
    // The direct normal path has neither primary nor secondary rays.
    let (flat, _, mut normals) = direct_setup();
    basic(&mut normals, json!(["normal_ts", "normal_os"]));
    if gpu {
        normals["params"]["backend"] = json!("gpu");
    }
    bake(&flat, &mut normals, "direct");
    for (name, rgb) in [
        ("normal_ts", [128, 128, 255]),
        ("normal_os", [128, 255, 128]),
    ] {
        assert!(
            read(&flat, &format!("direct/metal/{name}.png"))
                .chunks_exact(3)
                .any(|p| p == rgb)
        );
    }

    let (d, mut a, mut q) = direct_setup();
    fs::write(d.path().join("low.obj"), charted_plate()).unwrap();
    let mut second = a["pairs"][0].clone();
    second["set"] = json!("cover");
    second["id"] = json!("other");
    second["transform"] = json!([[-1, 0, 0, 0], [0, 1, 0, 0.013], [0, 0, 1, 0], [0, 0, 0, 1]]);
    a["pairs"].as_array_mut().unwrap().push(second);
    asset(&d, &a);
    q["params"]["resolution_px"] = json!([96, 64]);
    q["params"]["ao_rays"] = json!(16);
    basic(
        &mut q,
        json!(["normal_ts", "normal_os", "ao", "curvature", "thickness"]),
    );
    for bits in [8, 16] {
        q["params"]["bit_depth"] = json!(bits);
        let dir = format!("cpu{bits}");
        q["params"]["backend"] = json!("cpu");
        bake(&d, &mut q, &dir);
        let manifest: Value = serde_json::from_slice(
            &fs::read(d.path().join(format!("{dir}/bake_result.json"))).unwrap(),
        )
        .unwrap();
        assert_eq!(manifest["params"]["mode"], "lod0");
        assert_eq!(manifest["input_sha256"].as_object().unwrap().len(), 2);
        let file = |set: &str, name: &str| read(&d, &format!("{dir}/{set}/{name}.png"));
        let sample = |data: &[u8], n: usize| -> f32 {
            if bits == 8 {
                data[n] as f32 / 255.
            } else {
                u16::from_be_bytes([data[n * 2], data[n * 2 + 1]]) as f32 / 65535.
            }
        };
        let top = 47 * 96 + 16;
        let bottom = top + 32;
        for set in ["cover", "metal"] {
            let thickness = file(set, "thickness");
            let ts = file(set, "normal_ts");
            let os = file(set, "normal_os");
            for i in [top, bottom] {
                assert!((sample(&thickness, i) - 0.5).abs() < 0.003);
                assert!(
                    (sample(&ts, 3 * i) - 0.5).abs() < 0.003
                        && (sample(&ts, 3 * i + 1) - 0.5).abs() < 0.003
                );
                assert!(sample(&ts, 3 * i + 2) > 0.99);
            }
            assert!(sample(&os, 3 * top + 1) > 0.99 && sample(&os, 3 * bottom + 1) < 0.01);
        }
        assert!(sample(&file("metal", "ao"), top) < 0.8);
        assert!(sample(&file("cover", "ao"), top) > 0.99);
        let mut verify = verify(&dir);
        verify["inputs"]["result"] = json!(format!("{dir}/keel_result.json"));
        assert_eq!(cli(&d, "check", &verify, 0)["result"]["files_checked"], 10);
        if gpu {
            let other = format!("gpu{bits}");
            q["params"]["backend"] = json!("gpu");
            bake(&d, &mut q, &other);
            for f in manifest["outputs"].as_array().unwrap() {
                let path = f["path"].as_str().unwrap();
                assert_eq!(
                    read(&d, &format!("{other}/{path}")),
                    read(&d, &format!("{dir}/{path}")),
                    "{bits} {path}"
                );
            }
        }
        let path = d.path().join(format!("{dir}/keel_result.json"));
        let mut doc: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        doc["result"]["mode"] = json!("high_to_low");
        fs::write(path, doc.to_string()).unwrap();
        assert_eq!(
            cli(&d, "check", &verify, 3)["diagnostics"][0]["code"],
            "INVALID_RESULT"
        );
    }
}
#[test]
fn lod0_closed_shells_cross_uv_seams_and_sets() {
    lod0_plate_jobs(false)
}
#[cfg(bake_gpu)]
#[test]
#[ignore = "requires hardware D3D11 or DXR"]
fn lod0_gpu_matches_cpu() {
    lod0_plate_jobs(true)
}

#[path = "jobs/quality.rs"]
mod quality;

#[path = "jobs/maps.rs"]
mod maps;

#[path = "jobs/relief.rs"]
mod relief;
