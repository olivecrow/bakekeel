use super::*;

// Ground truth: eight 12.5 mm periods across a 100 mm surface, 1 mm
// peak to trough. Separate UV and physical scales deliberately.
const RIBS: &str = include_str!("../../examples/ribs.obj");
fn relief_setup(direct: bool) -> (TempDir, Value, Value) {
    let (d, a, mut q) = if direct { direct_setup() } else { setup() };
    let source = if direct { "low.obj" } else { "high.obj" };
    fs::write(d.path().join(source), RIBS).unwrap();
    basic(&mut q, json!(["normal_ts", "normal_os"]));
    q["params"]["bit_depth"] = json!(16);
    q["params"]["resolution_px"] = json!([256, 32]);
    q["params"]["samples_per_axis"] = json!(1);
    (d, a, q)
}
fn relief_band(strength: f64) -> Value {
    json!({"min_width_m":0.004,"max_width_m":0.025,"min_height_m":0.0005,"max_height_m":0.0015,"strength":strength})
}
fn local(d: &TempDir, op: &str, q: &Value, status: u8) -> Value {
    let (code, value) = bakekeel::job(
        op,
        &serde_json::to_vec(q).unwrap(),
        d.path(),
        &AtomicBool::new(false),
    );
    assert_eq!(code, status, "{value}");
    value
}
fn relief_run(d: &TempDir, q: &mut Value, dir: &str, bands: Value) -> Value {
    q["output_dir"] = json!(dir);
    q["params"]["relief_bands"] = bands;
    let v = local(d, "run", q, 0);
    let mut check = verify(dir);
    check["inputs"]["result"] = json!(format!("{dir}/keel_result.json"));
    let checked = local(d, "check", &check, 0);
    assert_eq!(
        v["result"]["relief_bands"],
        checked["result"]["relief_bands"]
    );
    assert_eq!(
        v["result"]["relief_analysis"],
        checked["result"]["relief_analysis"]
    );
    v["result"].clone()
}
fn normal_samples(bytes: &[u8]) -> Vec<[f64; 3]> {
    bytes
        .chunks_exact(6)
        .map(|p| [0, 2, 4].map(|i| u16::from_be_bytes([p[i], p[i + 1]]) as f64 / 32767.5 - 1.))
        .collect()
}
fn slope(d: &TempDir, dir: &str, space: &str, width: usize) -> f64 {
    let image = normal_samples(&read(d, &format!("{dir}/metal/normal_{space}.png")));
    let k = if space == "os" { 1 } else { 2 };
    let x0 = image.len() / 2 + width / 4;
    let row = &image[x0..x0 + width / 2];
    assert!(row.iter().all(|p| p[k] > 0.5));
    (row.iter().map(|p| (p[0] / p[k]).powi(2)).sum::<f64>() / row.len() as f64).sqrt()
}

#[test]
fn relief_validates_both_ranges_and_manifests() {
    let (d, _, mut q) = relief_setup(false);
    let b = relief_band(1.8);
    for bad in [
        json!([{"max_width_m":0,"strength":1}]),
        json!([{"min_width_m":0.05,"max_width_m":0.05,"strength":1}]),
        json!([{"min_height_m":0.004,"max_height_m":0.002,"max_width_m":0.03,"strength":1}]),
        json!([{"max_height_m":-1,"max_width_m":0.03,"strength":1}]),
        json!([{"max_width_m":0.03,"strength":-1}]),
        json!([{"max_width_m":0.03,"strength":17}]),
        json!([b, b]),
        json!([b,{"min_width_m":0.02,"max_width_m":0.05,"max_height_m":0.0007,"strength":3}]),
        json!(
            (1..=17)
                .map(|i| json!({"min_width_m":i-1,"max_width_m":i,"strength":1}))
                .collect::<Vec<_>>()
        ),
    ] {
        q["params"]["relief_bands"] = bad;
        let r = local(&d, "run", &q, 2);
        assert_eq!(r["error"]["code"], "INVALID_RELIEF");
        assert_eq!(r["error"]["field"], "params.relief_bands");
    }
    q["params"]["relief_bands"] = json!([b]);
    q["params"]["relief_bands"][0]["depth"] = json!(1);
    assert_eq!(
        local(&d, "plan", &q, 2)["error"]["field"],
        "params.relief_bands[0].depth"
    );
    q["params"]["relief_bands"] = json!([b]);
    basic(&mut q, json!(["ao"]));
    assert_eq!(local(&d, "check", &q, 2)["error"]["code"], "INVALID_RELIEF");
    basic(&mut q, json!(["normal_ts"]));
    for op in ["plan", "check"] {
        assert_eq!(local(&d, op, &q, 0)["result"]["relief_bands"], json!([b]));
    }
    assert!(!d.path().join("out").exists());
    let r = relief_run(
        &d,
        &mut q,
        "bands",
        json!([b,{"max_width_m":0.004,"strength":0}]),
    );
    assert_eq!(r["relief_bands"][0], b);
    let path = d.path().join("bands/keel_result.json");
    let mut raw: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    raw["result"]["relief_bands"][0]["strength"] = json!(2.4);
    fs::write(path, raw.to_string()).unwrap();
    let mut check = verify("bands");
    check["inputs"]["result"] = json!("bands/keel_result.json");
    assert_eq!(
        local(&d, "check", &check, 3)["diagnostics"][0]["code"],
        "INVALID_RESULT"
    );
}

#[test]
fn relief_metric_width_height_and_gain() {
    let (d, mut a, mut q) = relief_setup(false);
    let mut small = relief_band(1.8);
    small["min_height_m"] = json!(0.002);
    small["max_height_m"] = json!(0.004);
    for (dir, bands) in [
        ("original", json!([])),
        ("unity", json!([relief_band(1.)])),
        ("strong", json!([relief_band(1.8)])),
        ("weak", json!([relief_band(0.)])),
        ("height_miss", json!([small])),
        ("width_miss", json!([{"max_width_m":0.003,"strength":1.8}])),
        (
            "two",
            json!([relief_band(1.8),{"min_width_m":0.004,"max_width_m":0.025,"min_height_m":0.0015,"strength":0.0}]),
        ),
    ] {
        relief_run(&d, &mut q, dir, bands);
    }
    for space in ["ts", "os"] {
        let file = |dir: &str| read(&d, &format!("{dir}/metal/normal_{space}.png"));
        let original = file("original");
        assert_eq!(file("unity"), original);
        assert_eq!(file("height_miss"), original);
        assert_eq!(file("two"), file("strong"));
        let measure = |dir: &str| slope(&d, dir, space, 256);
        let base = measure("original");
        assert!((0.17..0.18).contains(&base));
        assert!(measure("strong") > base * 1.6);
        assert!(measure("weak") < base * 0.2);
        assert!((measure("width_miss") / base - 1.).abs() < 0.02);
    }
    // A different pixel density must select the same interval.
    q["params"]["resolution_px"] = json!([512, 32]);
    relief_run(&d, &mut q, "dense", json!([relief_band(1.8)]));
    assert!((slope(&d, "dense", "ts", 512) - slope(&d, "strong", "ts", 256)).abs() < 0.001);
    // The same object rotated, translated and scaled by three now has
    // a 37.5 mm period and 3 mm peak-to-trough height.
    a["pairs"][0]["transform"] = json!([
        [0, -3, 0, 0.2],
        [3, 0, 0, -0.1],
        [0, 0, 3, 0.1],
        [0, 0, 0, 1]
    ]);
    asset(&d, &a);
    q["params"]["resolution_px"] = json!([256, 32]);
    relief_run(&d, &mut q, "placed", json!([]));
    let wide = json!({"min_width_m":0.012,"max_width_m":0.075,"min_height_m":0.0015,"max_height_m":0.0045,"strength":1.8});
    let mut low = wide.clone();
    low["min_height_m"] = json!(0.0);
    low["max_height_m"] = json!(0.0015);
    relief_run(&d, &mut q, "placed_low", json!([low]));
    relief_run(&d, &mut q, "placed_boost", json!([wide]));
    for space in ["ts", "os"] {
        assert!(
            (slope(&d, "placed_low", space, 256) - slope(&d, "placed", space, 256)).abs() < 0.001
        );
        assert!(
            (slope(&d, "placed_boost", space, 256) - slope(&d, "strong", space, 256)).abs() < 0.001
        );
    }
}

#[test]
fn relief_lod0_residual_and_separate_outputs() {
    let (d, _, mut q) = relief_setup(true);
    relief_run(&d, &mut q, "original", json!([]));
    relief_run(&d, &mut q, "strong", json!([relief_band(1.8)]));
    let base = slope(&d, "original", "os", 256);
    assert!(slope(&d, "strong", "os", 256) > base * 1.6);
    assert!(slope(&d, "original", "ts", 256) < 0.0001);
    assert!(slope(&d, "strong", "ts", 256) > 0.09);
    let samples =
        |dir: &str, map: &str| normal_samples(&read(&d, &format!("{dir}/metal/{map}.png")));
    let orig = samples("original", "normal_os");
    let ts = samples("strong", "normal_ts");
    let os = samples("strong", "normal_os");
    // Reconstruct the local X,Y from the unmodified Low tangent frame.
    for i in 256 * 16 + 64..256 * 16 + 192 {
        let [x, y, _] = orig[i];
        assert!((ts[i][0] * y + ts[i][2] * x - os[i][0]).abs() < 0.0001);
        assert!((-ts[i][0] * x + ts[i][2] * y - os[i][1]).abs() < 0.0001);
    }
    for map in ["normal_ts", "normal_os"] {
        basic(&mut q, json!([map]));
        relief_run(&d, &mut q, map, json!([relief_band(1.8)]));
        assert_eq!(
            read(&d, &format!("{map}/metal/{map}.png")),
            read(&d, &format!("strong/metal/{map}.png"))
        );
    }
}

// Close the same ribbed panel at -10 mm. Six charts share positions
// along each edge and split their shading normals at the right angles.
fn closed_ribs() -> String {
    let positions: Vec<_> = RIBS.lines().filter(|s| s.starts_with("v ")).collect();
    let end = positions.len();
    let steps = end / 2 - 1;
    let mut data = String::new();
    for &p in &positions {
        data.push_str(&format!("{p}\n"));
    }
    for &p in &positions {
        let fields: Vec<_> = p.split_whitespace().collect();
        data.push_str(&format!("v {} -0.01 {}\n", fields[1], fields[3]));
    }
    for line in RIBS.lines().filter(|s| s.starts_with("vn ")) {
        data.push_str(&format!("{line}\n"));
    }
    let mut vt = 1;
    let mut quad = |chart: usize, idx: [usize; 4], u0: f64, u1: f64, reverse: bool| {
        for (u, v) in [(u0, 0.), (u1, 0.), (u1, 1.), (u0, 1.)] {
            let x = ((chart % 3) as f64 * 64. + 4. + 56. * u) / 192.;
            let y = ((chart / 3) as f64 * 32. + 4. + 24. * v) / 64.;
            data.push_str(&format!("vt {x} {y}\n"));
        }
        for mut tri in [[0, 1, 2], [0, 2, 3]] {
            if reverse {
                tri.swap(1, 2);
            }
            data.push('f');
            for j in tri {
                data.push_str(&format!(" {}/{}", idx[j], vt + j));
                if chart == 0 {
                    data.push_str(&format!("/{}", idx[j].div_ceil(2)));
                }
            }
            data.push('\n');
        }
        vt += 4;
    };
    for i in 0..steps {
        let (a, b, c, d) = (2 * i + 1, 2 * i + 3, 2 * i + 4, 2 * i + 2);
        let x = i as f64 / steps as f64;
        let y = (i + 1) as f64 / steps as f64;
        quad(0, [a, b, c, d], x, y, false);
        quad(1, [a + end, b + end, c + end, d + end], x, y, true);
        quad(2, [a, b, b + end, a + end], x, y, true);
        quad(3, [d, c, c + end, d + end], x, y, false);
    }
    quad(4, [1, 2, end + 2, end + 1], 0., 1., false);
    quad(5, [end - 1, end, end * 2, end * 2 - 1], 0., 1., true);
    data
}

fn relief_scalar_jobs(gpu: bool) {
    for direct in [false, true] {
        let (d, mut a, mut q) = relief_setup(direct);
        fs::write(
            d.path().join(if direct { "low.obj" } else { "high.obj" }),
            closed_ribs(),
        )
        .unwrap();
        let mut pair = a["pairs"][0].clone();
        pair["id"] = json!("upper");
        pair["set"] = json!("cover");
        pair["transform"] = json!([[-1, 0, 0, 0], [0, 1, 0, 0.016], [0, 0, 1, 0], [0, 0, 0, 1]]);
        a["pairs"].as_array_mut().unwrap().push(pair);
        asset(&d, &a);
        q["params"]["resolution_px"] = json!([192, 64]);
        q["params"]["ao_rays"] = json!(8);
        basic(
            &mut q,
            json!(["normal_ts", "normal_os", "ao", "curvature", "thickness"]),
        );
        for backend in if gpu {
            &["cpu", "gpu"][..]
        } else {
            &["cpu"][..]
        } {
            q["params"]["backend"] = json!(backend);
            let raw = format!("{backend}_original");
            relief_run(&d, &mut q, &raw, json!([]));
            let r = relief_run(&d, &mut q, backend, json!([relief_band(1.8)]));
            if *backend == "gpu" {
                eprintln!("Hardware backend {}", r["gpu_api"]);
            }
            for set in ["metal", "cover"] {
                let file = |dir: &str, map: &str| d.path().join(format!("{dir}/{set}/{map}.png"));
                for map in ["ao", "curvature", "thickness"] {
                    assert_eq!(
                        fs::read(file(&raw, map)).unwrap(),
                        fs::read(file(backend, map)).unwrap(),
                        "{direct} {backend} {set} {map}"
                    );
                }
                for map in ["normal_ts", "normal_os"] {
                    assert_ne!(
                        fs::read(file(&raw, map)).unwrap(),
                        fs::read(file(backend, map)).unwrap()
                    );
                    if *backend == "gpu" {
                        let samples = |dir: &str| {
                            normal_samples(&read(&d, &format!("{dir}/{set}/{map}.png")))
                        };
                        let err = samples("cpu")
                            .iter()
                            .flatten()
                            .zip(samples("gpu").iter().flatten())
                            .map(|(a, b)| (a - b).abs())
                            .fold(0., f64::max);
                        assert!(err < 0.0002, "{direct} {set} {map} {err}");
                    }
                }
            }
        }
        if gpu {
            // On the DXR build this also exercises a D3D11 job without AO.
            basic(&mut q, json!(["normal_ts", "normal_os"]));
            let info = relief_run(&d, &mut q, "direct11", json!([relief_band(1.8)]));
            assert_eq!(info["gpu_api"], "d3d11");
            for map in ["normal_ts", "normal_os"] {
                let samples =
                    |dir: &str| normal_samples(&read(&d, &format!("{dir}/metal/{map}.png")));
                let max = samples("cpu")
                    .iter()
                    .flatten()
                    .zip(samples("direct11").iter().flatten())
                    .map(|(a, b)| (a - b).abs())
                    .fold(0., f64::max);
                assert!(max < 0.0002, "{direct} {map} {max}");
            }
        }
    }
}
#[test]
fn relief_preserves_all_scalar_pngs() {
    relief_scalar_jobs(false)
}
#[cfg(bake_gpu)]
#[test]
#[ignore = "requires hardware D3D11 or DXR"]
fn relief_gpu_matches_cpu_and_preserves_scalars() {
    relief_scalar_jobs(true)
}

#[test]
fn relief_height_estimate_is_independent_of_width_attenuation() {
    let (d, _, mut q) = relief_setup(false);
    let run = |q: &mut Value, dir: &str, b: Value| {
        relief_run(&d, q, dir, json!([b]));
        slope(&d, dir, "ts", 256)
    };
    relief_run(&d, &mut q, "base", json!([]));
    let base = slope(&d, "base", "ts", 256);
    for (i, (lo, hi)) in [
        (0.004, 0.025),
        (0.002, 0.016),
        (0.009, 0.016),
        (0.010, 0.015),
        (0.0001, 0.04),
    ]
    .into_iter()
    .enumerate()
    {
        let width = json!({"min_width_m":lo,"max_width_m":hi,"strength":1.8});
        let selected = run(&mut q, &format!("width{i}"), width.clone());
        assert!(selected > 1.15 * base);
        let mut band = width;
        band["min_height_m"] = json!(0.0009);
        band["max_height_m"] = json!(0.0011);
        let matched = run(&mut q, &format!("match{i}"), band.clone());
        band["min_height_m"] = json!(0.0005);
        band["max_height_m"] = json!(0.0009);
        let missed = run(&mut q, &format!("miss{i}"), band);
        assert!(
            (matched - selected).abs() < 0.001,
            "{i}: {matched}, {selected}"
        );
        assert!((missed - base).abs() < 0.001, "{i}: {missed}, {base}");
    }
}

#[test]
fn relief_retains_broad_shape_under_fine_ridges() {
    use std::f64::consts::TAU;
    let (d, _, mut q) = relief_setup(false);
    // Superimpose a smaller displacement on the same curved surface.
    // Periods are 50 and 6.25 mm. The filter selects the fine scale.
    let mut obj = String::new();
    for i in 0..=256 {
        let t = i as f64 / 256.;
        let x = (t - 0.5) * 0.1;
        let a = 2. * TAU * t;
        let b = 16. * TAU * t;
        let y = 0.0015 * a.cos() + 0.00012 * b.cos();
        let slope = TAU * (0.0015 * a.sin() / 0.05 + 0.00012 * b.sin() / 0.00625);
        let norm = (1. + slope * slope).sqrt();
        obj.push_str(&format!(
            "v {x} {y} 0.05\nv {x} {y} -0.05\nvn {} {} 0\n",
            slope / norm,
            1. / norm
        ));
    }
    for i in 0usize..256 {
        let j = 1 + 2 * i;
        for tri in [[j, j + 2, j + 3], [j, j + 3, j + 1]] {
            obj.push('f');
            for v in tri {
                obj.push_str(&format!(" {v}//{}", v.div_ceil(2)));
            }
            obj.push('\n');
        }
    }
    fs::write(d.path().join("high.obj"), obj).unwrap();
    q["params"]["resolution_px"] = json!([768, 32]);
    relief_run(&d, &mut q, "original", json!([]));
    relief_run(
        &d,
        &mut q,
        "boost",
        json!([{"max_width_m":0.014,"strength":2.0}]),
    );
    for space in ["ts", "os"] {
        let project = |dir: &str, cycles: f64| {
            let img = normal_samples(&read(&d, &format!("{dir}/metal/normal_{space}.png")));
            let k = if space == "ts" { 2 } else { 1 };
            (240..528)
                .map(|i| {
                    let v = img[768 * 16 + i];
                    (v[0] / v[k]) * (TAU * cycles * (i as f64 + 0.5 - 96.) / 576.).sin()
                })
                .sum::<f64>()
                / 144.
        };
        let broad = project("boost", 2.) / project("original", 2.);
        let fine = project("boost", 16.) / project("original", 16.);
        assert!((broad - 1.).abs() < 0.05, "broad={broad}");
        assert!(fine > 1.75 && fine < 2.1, "fine={fine}");
    }
}

#[test]
fn relief_crosses_uv_splits_and_respects_the_green_sign() {
    let (d, _, mut q) = relief_setup(true);
    let bands = json!([relief_band(1.8)]);
    relief_run(&d, &mut q, "continuous", bands.clone());
    // Separate the two halves by 16 texels. They keep the same vertex
    // indices at the seam but different vt indices.
    let mut mesh = String::new();
    let mut vt = Vec::new();
    for line in RIBS.lines() {
        if let Some(x) = line.strip_prefix("vt ") {
            let (u, v) = x.split_once(' ').unwrap();
            vt.push((u.parse::<f64>().unwrap(), v));
        } else if !line.starts_with("f ") {
            mesh.push_str(&format!("{line}\n"));
        }
    }
    for offset in [-0.03125, 0.03125] {
        for &(u, v) in &vt {
            mesh.push_str(&format!("vt {} {v}\n", u + offset));
        }
    }
    for (i, f) in RIBS
        .lines()
        .filter_map(|l| l.strip_prefix("f "))
        .enumerate()
    {
        let shift = if i < 128 { 0 } else { vt.len() };
        mesh.push('f');
        for c in f.split_whitespace() {
            let mut a = c.split('/');
            let index = a.next().unwrap();
            let tc = a.next().unwrap().parse::<usize>().unwrap() + shift;
            mesh.push_str(&format!(" {index}/{tc}/{}", a.next().unwrap()));
        }
        mesh.push('\n');
    }
    fs::write(d.path().join("low.obj"), mesh).unwrap();
    relief_run(&d, &mut q, "split", bands.clone());
    for map in ["normal_ts", "normal_os"] {
        let image = |dir: &str| normal_samples(&read(&d, &format!("{dir}/metal/{map}.png")));
        let a = image("continuous");
        let b = image("split");
        for x in 96..160 {
            let i = 16 * 256 + x;
            let j = if x < 128 { i - 8 } else { i + 8 };
            for k in 0..3 {
                assert!((a[i][k] - b[j][k]).abs() < 0.0001);
            }
        }
    }
    let rotated = LOW
        .lines()
        .map(|s| {
            if let Some(t) = s.strip_prefix("vt ") {
                let (u, v) = t.split_once(' ').unwrap();
                format!("vt {v} {u}\n")
            } else {
                format!("{s}\n")
            }
        })
        .collect::<String>();
    let (other, _, mut job) = relief_setup(false);
    fs::write(other.path().join("low.obj"), rotated).unwrap();
    job["params"]["resolution_px"] = json!([32, 256]);
    relief_run(&other, &mut job, "plus", bands.clone());
    job["params"]["normal_y"] = json!("-Y");
    relief_run(&other, &mut job, "minus", bands);
    let file = |dir: &str, map: &str| read(&other, &format!("{dir}/metal/{map}.png"));
    assert_eq!(file("plus", "normal_os"), file("minus", "normal_os"));
    let plus = normal_samples(&file("plus", "normal_ts"));
    let minus = normal_samples(&file("minus", "normal_ts"));
    assert!(plus[32 * 64..32 * 192].iter().any(|p| p[1] > 0.25));
    for y in 32..224 {
        let i = y * 32 + 16;
        assert!((plus[i][1] + minus[i][1]).abs() < 0.0001);
    }
}

#[test]
fn malformed_projection_record_needs_both_distances() {
    let (d, _, mut q) = relief_setup(false);
    relief_run(&d, &mut q, "single", json!([]));
    let file = d.path().join("single/bake_result.json");
    let mut record: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    record["params"].as_object_mut().unwrap().remove("front_m");
    fs::write(&file, record.to_string()).unwrap();
    assert_eq!(
        local(&d, "check", &verify("single"), 3)["diagnostics"][0]["code"],
        "INVALID_RESULT"
    );
}

#[test]
fn relief_custom_shading_cannot_invent_physical_height() {
    // Keep the same tilted corner normals, flatten positions, and place
    // the sheet above Low. Neither a tilt nor an offset is relief.
    let (d, _, mut q) = relief_setup(false);
    let flat = RIBS
        .lines()
        .map(|line| {
            if let Some(rest) = line.strip_prefix("v ") {
                let v: Vec<_> = rest.split_whitespace().collect();
                format!("v {} 0.001 {}\n", v[0], v[2])
            } else {
                format!("{line}\n")
            }
        })
        .collect::<String>();
    fs::write(d.path().join("high.obj"), flat).unwrap();
    relief_run(&d, &mut q, "raw", json!([]));
    relief_run(
        &d,
        &mut q,
        "gated",
        json!([{
            "min_width_m":0.004,"max_width_m":0.025,"min_height_m":0.000001,"strength":2.
        }]),
    );
    relief_run(
        &d,
        &mut q,
        "width",
        json!([{
            "min_width_m":0.004,"max_width_m":0.025,"strength":2.
        }]),
    );
    for map in ["normal_ts", "normal_os"] {
        let file = |dir: &str| read(&d, &format!("{dir}/metal/{map}.png"));
        assert_eq!(file("raw"), file("gated"));
        assert_ne!(file("raw"), file("width"));
    }
}

#[test]
fn two_height_lod0_example_runs_without_high() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    fs::write(d.join("ribs.obj"), RIBS).unwrap();
    fs::write(
        d.join("lod0-ribs.json"),
        include_bytes!("../../examples/lod0-ribs.json"),
    )
    .unwrap();
    let mut job: Value =
        serde_json::from_str(include_str!("../../examples/job-lod0-relief.json")).unwrap();
    let plan = local(&dir, "plan", &job, 0);
    assert_eq!(plan["result"]["high_triangles"], 0);
    assert_eq!(plan["result"]["inputs"].as_array().unwrap().len(), 2);
    let bands = job["params"]["relief_bands"].clone();
    relief_run(&dir, &mut job, "original", json!([]));
    let r = relief_run(&dir, &mut job, "out/lod0-ribs", bands);
    assert_eq!(r["sets"], 2);
    for set in ["shallow", "deep"] {
        let file = |path: &str, map: &str| format!("{path}/{set}/{map}.png");
        let metric = |path: &str| {
            let img = normal_samples(&read(&dir, &file(path, "normal_os")));
            let first = 32 * 512 + 112;
            (img[first..first + 288]
                .iter()
                .map(|p| (p[0] / p[1]).powi(2))
                .sum::<f64>()
                / 288.)
                .sqrt()
        };
        let adjusted = "out/lod0-ribs";
        let ratio = metric(adjusted) / metric("original");
        if set == "shallow" {
            assert!(ratio < 0.2);
        } else {
            assert!(ratio > 1.6);
        }
        for map in ["ao", "curvature"] {
            assert_eq!(
                fs::read(d.join(file("original", map))).unwrap(),
                fs::read(d.join(file(adjusted, map))).unwrap()
            );
        }
        assert_ne!(
            read(&dir, &file("original", "normal_ts")),
            read(&dir, &file(adjusted, "normal_ts"))
        );
    }
}

#[test]
fn analysis_report_is_checked_and_old_bakes_remain_readable() {
    let (d, _, mut q) = relief_setup(false);
    q["params"]["relief_bands"] = json!([relief_band(1.8)]);
    for op in ["plan", "check"] {
        assert!(
            local(&d, op, &q, 0)["result"]
                .get("relief_analysis")
                .is_none()
        );
    }
    let inactive = relief_run(&d, &mut q, "unchanged", json!([relief_band(1.)]));
    assert!(inactive.get("relief_analysis").is_none());
    let result = relief_run(&d, &mut q, "active", json!([relief_band(1.8)]));
    let report = json!({"cpu_pairs":1,"gpu_pairs":0,"fallback_pairs":0});
    assert_eq!(result["relief_analysis"], report);
    let mut check = verify("active");
    assert_eq!(
        local(&d, "check", &check, 0)["result"]["relief_analysis"],
        report
    );
    let common = d.path().join("active/keel_result.json");
    let mut wrapper: Value = serde_json::from_slice(&fs::read(&common).unwrap()).unwrap();
    wrapper["result"]["relief_analysis"]["cpu_pairs"] = json!(0);
    fs::write(&common, wrapper.to_string()).unwrap();
    check["inputs"]["result"] = json!("active/keel_result.json");
    assert_eq!(
        local(&d, "check", &check, 3)["diagnostics"][0]["code"],
        "INVALID_RESULT"
    );
    let path = d.path().join("active/bake_result.json");
    let mut native: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(native["relief_analysis"], report);
    for invalid in [
        json!({"cpu_pairs":0,"gpu_pairs":1,"fallback_pairs":0}),
        json!({"cpu_pairs":2,"gpu_pairs":0,"fallback_pairs":0}),
        json!({"cpu_pairs":1,"gpu_pairs":0,"fallback_pairs":1}),
        json!({"cpu_pairs":1,"gpu_pairs":0,"fallback_pairs":0,"first_fallback":"memory_budget"}),
        json!({"cpu_pairs":1,"gpu_pairs":0,"fallback_pairs":1,"first_fallback":"gpu_error"}),
        json!({"cpu_pairs":u64::MAX,"gpu_pairs":2,"fallback_pairs":0}),
    ] {
        native["relief_analysis"] = invalid;
        fs::write(&path, native.to_string()).unwrap();
        assert_eq!(
            local(&d, "check", &verify("active"), 3)["diagnostics"][0]["code"],
            "INVALID_RESULT"
        );
    }
    native.as_object_mut().unwrap().remove("relief_analysis");
    fs::write(path, native.to_string()).unwrap();
    assert!(
        local(&d, "check", &verify("active"), 0)["result"]
            .get("relief_analysis")
            .is_none()
    );
}

#[cfg(bake_gpu)]
fn dense_panel() -> String {
    use std::fmt::Write;
    let n = 192u32;
    let mut text = String::new();
    for j in 0..=n {
        for i in 0..=n {
            let u = i as f64 / n as f64;
            let v = j as f64 / n as f64;
            let phase = std::f64::consts::TAU * 8. * u;
            let slope = 0.04 * std::f64::consts::TAU * phase.cos();
            let scale = (1. + slope * slope).sqrt().recip();
            writeln!(
                text,
                "v {} {} {}",
                0.1 * u - 0.05,
                0.0005 * phase.sin(),
                0.05 - 0.1 * v
            )
            .unwrap();
            writeln!(text, "vn {} {} 0", -slope * scale, scale).unwrap();
            writeln!(text, "vt {} {}", 0.125 + 0.75 * u, 0.125 + 0.75 * v).unwrap();
        }
    }
    for j in 0..n {
        for i in 0..n {
            let a = j * (n + 1) + i + 1;
            let (b, c, d) = (a + 1, a + n + 2, a + n + 1);
            for [x, y, z] in [[a, b, c], [a, c, d]] {
                writeln!(text, "f {x}/{x}/{x} {y}/{y}/{y} {z}/{z}/{z}").unwrap();
            }
        }
    }
    text
}

#[cfg(bake_gpu)]
#[test]
#[ignore = "requires hardware GPU with FP64 support and enough free memory"]
fn automatic_relief_mixes_pairs_in_projection_and_lod0() {
    for direct in [false, true] {
        let (d, mut a, mut q) = relief_setup(direct);
        fs::write(d.path().join("dense.obj"), dense_panel()).unwrap();
        let mut dense = a["pairs"][0].clone();
        dense[if direct { "low" } else { "high" }] = json!("dense.obj");
        dense["id"] = json!("dense");
        dense["set"] = json!("panel");
        dense["transform"] = json!([[1, 0, 0, 0.2], [0, 1, 0, 0], [0, 0, 1, 0], [0, 0, 0, 1]]);
        a["pairs"].as_array_mut().unwrap().push(dense);
        asset(&d, &a);
        q["params"]["resolution_px"] = json!([128, 128]);
        q["params"]["ao_rays"] = json!(4);
        basic(&mut q, json!(["normal_ts", "normal_os", "ao", "curvature"]));
        let bands = json!([relief_band(1.8)]);
        let cpu = relief_run(&d, &mut q, "cpu", bands.clone());
        assert_eq!(cpu["relief_analysis"]["cpu_pairs"], 2);
        q["params"]["backend"] = json!("gpu");
        let original = relief_run(&d, &mut q, "original", json!([]));
        assert!(original.get("relief_analysis").is_none());
        for dir in ["gpu", "normals"] {
            if dir == "normals" {
                basic(&mut q, json!(["normal_ts", "normal_os"]));
            }
            let result = relief_run(&d, &mut q, dir, bands.clone());
            assert_eq!(
                result["relief_analysis"],
                json!({"cpu_pairs":1,"gpu_pairs":1,"fallback_pairs":0})
            );
            if dir == "normals" {
                assert_eq!(result["gpu_api"], "d3d11");
            }
            eprintln!(
                "mixed LOD0={direct}, {}: {}",
                result["gpu_api"], result["relief_analysis"]
            );
            for map in ["normal_ts", "normal_os"] {
                let file = |folder: &str| read(&d, &format!("{folder}/panel/{map}.png"));
                let baked = file(dir);
                assert_ne!(baked, file("original"));
                let reference = normal_samples(&file("cpu"));
                let error = normal_samples(&baked)
                    .iter()
                    .flatten()
                    .zip(reference.iter().flatten())
                    .map(|(a, b)| (a - b).abs())
                    .fold(0., f64::max);
                assert!(error < 0.0002, "{dir} {map} error {error}");
            }
        }
        for set in ["panel", "metal"] {
            for map in ["ao", "curvature"] {
                let file = |folder: &str| read(&d, &format!("{folder}/{set}/{map}.png"));
                assert_eq!(file("original"), file("gpu"));
            }
        }
    }
}
