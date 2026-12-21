//! Source selection, sampling and color semantics through the v1 executable.
use super::*;
const C: usize = 16 * 32 + 16;
const COLORS: &str = include_str!("../../examples/colors.obj");
fn mix() -> (TempDir, Value, Value) {
    let (d, _, _) = setup();
    let a: Value = serde_json::from_str(include_str!("../../examples/mixed.json")).unwrap();
    asset(&d, &a);
    let mut q: Value = serde_json::from_str(include_str!("../../examples/job-mixed.json")).unwrap();
    q["inputs"]["asset"] = json!("bake_input.json");
    q["params"]["resolution_px"] = json!([32, 32]);
    q["params"]["bit_depth"] = json!(8);
    q["output_dir"] = json!("out");
    (d, a, q)
}

#[test]
fn mixed_visibility_and_sampling() {
    let (d, _, mut q) = mix();
    let plan = cli(&d, "plan", &q, 0);
    assert_eq!(
        plan["result"]["mode_counts"],
        json!({"high_to_low":1,"lod0":1})
    );
    assert_eq!(plan["result"]["high_triangles"], 12);
    assert_eq!(plan["result"]["low_triangles"], 4);
    assert_eq!(plan["result"]["files"].as_array().unwrap().len(), 14);
    let mut dry = q.clone();
    dry["dry_run"] = json!(true);
    assert_eq!(cli(&d, "run", &dry, 0)["result"], plan["result"]);
    assert!(!d.path().join("out").exists());
    bake(&d, &mut q, "scene");
    let report = cli(&d, "check", &verify("scene"), 0);
    assert_eq!(report["result"]["quality"], plan["result"]["quality"]);
    let roof = &report["result"]["coverage"]["roof"];
    assert_eq!(roof["inward_misses"], roof["inward_rays"]);
    assert_eq!(roof["inward_empty_samples"], roof["covered_samples"]);
    assert_eq!(report["diagnostics"][0]["code"], "INWARD_EMPTY");
    assert_eq!(roof["first_inward_empty"], json!([4, 4]));
    let native: Value =
        serde_json::from_slice(&fs::read(d.path().join("scene/bake_result.json")).unwrap())
            .unwrap();
    assert_eq!(
        native["pair_modes"],
        json!({"plate":"high_to_low","canopy":"lod0"})
    );
    assert_eq!(native["id_palette"].as_object().unwrap().len(), 2);
    let file = |dir: &str, set: &str, map: &str| read(&d, &format!("{dir}/{set}/{map}.png"));
    assert!(file("scene", "roof", "thickness").iter().all(|v| *v == 0));
    assert!(file("scene", "base", "thickness")[C] > 75);
    let mut alone = q.clone();
    alone["params"]["ao_scope"] = json!("pair");
    bake(&d, &mut alone, "pair");
    for set in ["base", "roof"] {
        let scene = file("scene", set, "ao");
        assert!(
            scene
                .iter()
                .zip(file("pair", set, "ao"))
                .any(|(a, b)| b == 255 && *a < 230)
        );
        assert_ne!(
            file("scene", set, "bent_normal"),
            file("pair", set, "bent_normal")
        );
        for m in ["id", "normal_ws", "curvature", "thickness"] {
            assert_eq!(file("scene", set, m), file("pair", set, m));
        }
    }
    assert!(file("scene", "base", "bent_normal")[C * 3] < 115);
    assert!(file("pair", "base", "bent_normal")[C * 3].abs_diff(128) < 3);
    for (key, value, dir) in [
        ("ao_distribution", json!("cosine"), "cos"),
        ("ao_attenuation", json!("linear"), "linear"),
        ("ao_attenuation", json!("none"), "binary"),
        ("ao_spread_deg", json!(160), "narrow"),
        ("ao_min_m", json!(0.018), "bias"),
        ("ao_distance_m", json!(0.009), "short"),
    ] {
        let mut r = q.clone();
        r["params"][key] = value;
        bake(&d, &mut r, dir);
        assert_ne!(
            file(dir, "base", "ao"),
            file("scene", "base", "ao"),
            "{key}"
        );
        assert_eq!(
            file(dir, "base", "bent_normal") == file("scene", "base", "bent_normal"),
            key == "ao_attenuation",
            "{key}"
        );
    }
    let mut blocked = q.clone();
    blocked["params"]["ao_spread_deg"] = json!(90);
    blocked["output_dir"] = json!("blocked");
    let failed = cli(&d, "run", &blocked, 3);
    assert_eq!(failed["diagnostics"][0]["code"], "NO_VISIBLE_DIRECTION");
    assert!(!d.path().join("blocked").exists());
    let ao = |dir| file(dir, "base", "ao")[C];
    assert!(ao("binary") < ao("linear") && ao("linear") < ao("scene") && ao("short") == 255);
    assert_eq!(file("short", "base", "ao"), file("pair", "base", "ao"));
}

#[test]
fn inward_thickness_is_directional_and_counts_no_evidence() {
    let (d, _, mut q) = setup();
    basic(&mut q, json!(["thickness"]));
    bake(&d, &mut q, "default");
    q["params"]["thickness_mode"] = json!("metric");
    bake(&d, &mut q, "metric");
    let get = |name: &str| read(&d, &format!("{name}/metal/thickness.png"));
    assert_eq!(get("default"), get("metric"));
    let sheet = HIGH.split_once("f 1 5 6").unwrap().0;
    fs::write(d.path().join("high.obj"), sheet).unwrap();
    q["output_dir"] = json!("reject");
    assert_eq!(
        cli(&d, "plan", &q, 3)["diagnostics"][0]["code"],
        "OPEN_SHELL"
    );
    q["params"]["thickness_mode"] = json!("hemisphere");
    q["params"]["thickness_rays"] = json!(64);
    q["params"]["thickness_spread_deg"] = json!(30);
    bake(&d, &mut q, "open");
    assert!((127..=133).contains(&get("open")[C]));
    for (field, value, dir) in [
        ("thickness_spread_deg", json!(100), "wide"),
        ("thickness_min_m", json!(0.005), "minimum"),
        ("thickness_range_m", json!(0.008), "limited"),
    ] {
        let mut x = q.clone();
        x["params"][field] = value;
        bake(&d, &mut x, dir);
        assert_ne!(get("open"), get(dir));
    }
    assert_eq!(get("limited")[C], 0);
    assert!(get("minimum")[C] < get("open")[C]);
    q["params"]["thickness_distribution"] = json!("uniform");
    q["params"]["thickness_spread_deg"] = json!(100);
    bake(&d, &mut q, "uniform");
    assert_ne!(get("uniform"), get("wide"));
    fs::write(
        d.path().join("high.obj"),
        sheet
            .replace("f 5 7 6", "f 5 6 7")
            .replace("f 5 8 7", "f 5 7 8"),
    )
    .unwrap();
    bake(&d, &mut q, "wrong_side");
    assert!(get("wrong_side").iter().all(|v| *v == 0));
    let r = cli(&d, "check", &verify("wrong_side"), 0);
    let c = &r["result"]["coverage"]["metal"];
    assert_eq!(c["inward_misses"], c["inward_rays"]);
}

#[test]
fn curvature_ring_is_deterministic_across_placement() {
    let (d, mut a, mut q) = setup();
    basic(&mut q, json!(["curvature"]));
    q["params"]["curvature_radius_m"] = json!(0.01);
    q["params"]["bit_depth"] = json!(16);
    let file = |dir: &str| read(&d, &format!("{dir}/metal/curvature.png"));
    let mid = |dir: &str| u16::from_be_bytes(file(dir)[2 * C..2 * C + 2].try_into().unwrap());
    q["params"]["curvature_rays"] = json!(64);
    bake(&d, &mut q, "plane");
    assert_eq!(mid("plane"), 32768);
    for (name, y) in [("convex", 0.003), ("concave", -0.003)] {
        let surface = format!(
            "v -0.05 0 0.05\nv 0 {y} 0.05\nv 0 {y} -0.05\nv -0.05 0 -0.05\nv 0.05 0 0.05\nv 0.05 0 -0.05\nf 1 2 3\nf 1 3 4\nf 2 5 6\nf 2 6 3"
        );
        fs::write(d.path().join("high.obj"), surface).unwrap();
        a["pairs"][0]["transform"] = Value::Null;
        asset(&d, &a);
        bake(&d, &mut q, name);
        let before = mid(name);
        if y > 0. {
            assert!(before > 32768);
        } else {
            assert!(before < 32768);
        }
        let repeat = format!("{name}-again");
        bake(&d, &mut q, &repeat);
        assert_eq!(file(name), file(&repeat));
        let mut four = q.clone();
        four["params"]["curvature_rays"] = json!(4);
        let axes = format!("{name}-axes");
        bake(&d, &mut four, &axes);
        assert_ne!(file(name), file(&axes));
        let (s, c) = 0.43f32.sin_cos();
        a["pairs"][0]["transform"] =
            json!([[c, 0, -s, 0], [0, 1, 0, 0], [s, 0, c, 0], [0, 0, 0, 1]]);
        asset(&d, &a);
        let rotated = format!("{name}-rotated");
        bake(&d, &mut q, &rotated);
        assert!(before.abs_diff(mid(&rotated)) < 100);
    }
}

#[test]
fn ids_use_the_actual_source_and_preserve_boundaries() {
    for direct in [true, false] {
        let (d, mut a, mut q) = if direct { direct_setup() } else { setup() };
        basic(&mut q, json!(["id"]));
        q["params"].as_object_mut().unwrap().remove("normal_y");
        let pair = &mut a["pairs"][0];
        if direct {
            pair.as_object_mut().unwrap().remove("materials");
        }
        let path = d.path().join(if direct { "low.obj" } else { "high.obj" });
        fs::write(&path, COLORS).unwrap();
        asset(&d, &a);
        for kind in ["pair", "group", "mesh", "vertex_color"] {
            q["params"]["id_source"] = json!(kind);
            bake(&d, &mut q, kind);
            let pixels = read(&d, &format!("{kind}/metal/id.png"));
            let pixel = |x: usize, y: usize| &pixels[(y * 32 + x) * 3..(y * 32 + x + 1) * 3];
            let native: Value = serde_json::from_slice(
                &fs::read(d.path().join(format!("{kind}/bake_result.json"))).unwrap(),
            )
            .unwrap();
            if kind == "vertex_color" {
                // Point with sample center (u,v)=(.6875,.3125) on triangle 123.
                assert_eq!(pixel(20, 20), [80, 96, 80]);
                assert!(native.get("id_palette").is_none());
                assert_ne!(pixel(20, 20), pixel(21, 20));
                continue;
            }
            let labels = native["id_palette"].as_object().unwrap();
            assert_eq!(labels.len(), if kind == "pair" { 1 } else { 2 });
            assert_eq!(pixel(8, 8) == pixel(23, 23), kind == "pair");
            for k in 4..28 {
                assert!(
                    labels
                        .values()
                        .any(|color| *color == json!(pixel(k, 31 - k)))
                );
            }
            if kind == "group" {
                assert_eq!(labels["slab/group/first"], json!(pixel(23, 23)));
                assert_eq!(labels["slab/group/second"], json!(pixel(8, 8)));
            }
        }
        q["output_dir"] = json!("invalid");
        for (kind, broken, code) in [
            ("group", COLORS.replace("g first", ""), "ID_BINDING"),
            ("mesh", COLORS.replace("o front", ""), "ID_BINDING"),
            (
                "group",
                COLORS.replace("g first", "g first second"),
                "ID_BINDING",
            ),
            (
                "vertex_color",
                COLORS.replace("0.05 1 0 0", "0.05"),
                "VERTEX_COLOR",
            ),
            (
                "vertex_color",
                COLORS.replace("0.05 1 0 0", "0.05 1.1 0 0"),
                "VERTEX_COLOR",
            ),
        ] {
            fs::write(&path, broken).unwrap();
            q["params"]["id_source"] = json!(kind);
            assert_eq!(cli(&d, "plan", &q, 3)["diagnostics"][0]["code"], code);
        }
        assert!(!d.path().join("invalid").exists());
    }
}

#[test]
fn mixed_cage_relief_palette_order_and_result_checks() {
    let (d, mut a, mut q) = mix();
    a["pairs"][0]["cage"] = json!("cage.obj");
    fs::write(
        d.path().join("cage.obj"),
        LOW.replace(" 0 0.05", " 0.003 0.05")
            .replace(" 0 -0.05", " 0.003 -0.05"),
    )
    .unwrap();
    asset(&d, &a);
    q["params"]["relief_bands"] = json!([{"max_width_m":0.02,"strength":1.3}]);
    bake(&d, &mut q, "both");
    a["pairs"].as_array_mut().unwrap().reverse();
    asset(&d, &a);
    bake(&d, &mut q, "reverse");
    for set in ["base", "roof"] {
        for map in ["ao", "normal_ws", "id", "thickness"] {
            let get = |dir: &str| read(&d, &format!("{dir}/{set}/{map}.png"));
            assert_eq!(get("both"), get("reverse"));
        }
    }
    let mut check = verify("reverse");
    check["inputs"]["result"] = json!("reverse/keel_result.json");
    let r = cli(&d, "check", &check, 0);
    assert_eq!(r["result"]["relief_analysis"]["cpu_pairs"], 2);
    let wrapper = d.path().join("reverse/keel_result.json");
    let mut record: Value = serde_json::from_slice(&fs::read(&wrapper).unwrap()).unwrap();
    record["result"]["quality"]["ao_scope"] = json!("pair");
    fs::write(&wrapper, record.to_string()).unwrap();
    assert_eq!(
        cli(&d, "check", &check, 3)["diagnostics"][0]["code"],
        "INVALID_RESULT"
    );
    let native = d.path().join("reverse/bake_result.json");
    let record: Value = serde_json::from_slice(&fs::read(&native).unwrap()).unwrap();
    for key in ["/id_palette", "/pair_modes", "/coverage/roof/inward_misses"] {
        let mut bad = record.clone();
        *bad.pointer_mut(key).unwrap() = if key.ends_with("misses") {
            json!(0)
        } else {
            json!({})
        };
        fs::write(&native, bad.to_string()).unwrap();
        assert_eq!(
            cli(&d, "check", &verify("reverse"), 3)["diagnostics"][0]["code"],
            "INVALID_RESULT"
        );
    }
}

#[test]
fn invalid_combinations_are_blocked_during_validation() {
    let (d, a, q) = mix();
    for (key, value, code) in [
        ("backend", json!("gpu"), "GPU_MAP_UNSUPPORTED"),
        ("normal_y", json!("+X"), "INVALID_PARAMS"),
        ("ao_min_m", json!(0.04), "INVALID_QUALITY"),
        ("ao_spread_deg", json!(181), "INVALID_QUALITY"),
        ("ao_distribution", json!("unknown"), "INVALID_PARAMS"),
        ("thickness_rays", json!(1), "INVALID_QUALITY"),
        ("thickness_spread_deg", json!(0), "INVALID_QUALITY"),
        ("thickness_min_m", json!(0.04), "INVALID_QUALITY"),
        ("thickness_mode", json!("metric"), "INVALID_QUALITY"),
        ("curvature_rays", json!(257), "INVALID_QUALITY"),
    ] {
        let mut r = q.clone();
        r["params"][key] = value;
        assert_eq!(cli(&d, "plan", &r, 2)["error"]["code"], code);
    }
    for (key, code) in [
        ("height", "HEIGHT_REQUIRES_HIGH"),
        ("opacity", "OPACITY_SOURCE"),
        ("normal_ts", "MISSING_FIELD"),
    ] {
        let mut r = q.clone();
        r["params"]["maps"].as_array_mut().unwrap().push(json!(key));
        if key == "opacity" {
            r["params"]["opacity_source"] = json!("projection");
        }
        assert_eq!(cli(&d, "run", &r, 2)["error"]["code"], code);
    }
    let mut bent = q.clone();
    bent["params"]["bent_space"] = json!("tangent");
    assert_eq!(cli(&d, "check", &bent, 2)["error"]["code"], "MISSING_FIELD");
    let mut gpu = q.clone();
    gpu["params"] = json!({"backend":"gpu","mode":"mixed","front_m":0.004,"rear_m":0.004,"maps":["ao"],"ao_distance_m":0.01,"ao_rays":32,"resolution_px":[32,32],"samples_per_axis":1,"padding_px":2});
    assert_eq!(
        cli(&d, "plan", &gpu, 2)["error"]["code"],
        "GPU_QUALITY_UNSUPPORTED"
    );
    gpu["params"]["mode"] = json!("high_to_low");
    for options in [
        json!({"ao_scope":"scene"}),
        json!({"maps":["curvature"],"curvature_radius_m":0.01,"curvature_rays":18}),
        json!({"maps":["thickness"],"thickness_range_m":0.02,"thickness_mode":"hemisphere","thickness_rays":8}),
    ] {
        let mut bad = gpu.clone();
        bad["params"]
            .as_object_mut()
            .unwrap()
            .extend(options.as_object().unwrap().clone());
        assert_eq!(
            cli(&d, "check", &bad, 2)["error"]["code"],
            "GPU_QUALITY_UNSUPPORTED"
        );
    }
    for (idx, key, value, code) in [
        (0, "mode", Value::Null, "PAIR_MODE"),
        (0, "high", Value::Null, "MISSING_HIGH"),
        (1, "cage", json!("cage.obj"), "LOD0_INPUT"),
        (1, "high", json!("high.obj"), "LOD0_INPUT"),
    ] {
        let mut bad = a.clone();
        bad["pairs"][idx][key] = value;
        asset(&d, &bad);
        assert_eq!(cli(&d, "check", &q, 2)["error"]["code"], code);
    }
    assert!(!d.path().join("out").exists());
}

#[test]
fn coverage_failure_is_located_before_publication() {
    let (d, _, mut q) = setup();
    basic(&mut q, json!(["normal_ws"]));
    fs::write(
        d.path().join("high.obj"),
        include_bytes!("../../examples/cutout.obj"),
    )
    .unwrap();
    let r = cli(&d, "run", &q, 3);
    assert_eq!(r["diagnostics"][0]["code"], "COVERAGE");
    assert_eq!(
        r["result"]["coverage"]["metal"]["first_failure"],
        json!({"pair_index":0,"x":4,"y":4,"reason":"miss"})
    );
    assert!(
        r["diagnostics"][0]["message"]
            .as_str()
            .unwrap()
            .contains("slab")
    );
    assert!(!d.path().join("out").exists());
}

#[test]
fn contact_bias_and_unassigned_obj_without_slots() {
    let (d, mut a, mut q) = mix();
    let clean = |s: &str| s.replace("usemtl steel", "");
    fs::write(d.path().join("low.obj"), clean(LOW)).unwrap();
    fs::write(d.path().join("high.obj"), clean(HIGH)).unwrap();
    for p in a["pairs"].as_array_mut().unwrap() {
        p.as_object_mut().unwrap().remove("materials");
    }
    // The top face of the slab is at 1 mm. The canopy is 0.1 mm above it.
    a["pairs"][1]["transform"][1][3] = json!(0.0011);
    asset(&d, &a);
    q["params"] = json!({"mode":"mixed","front_m":0.004,"rear_m":0.004,"maps":["ao"],"ao_distance_m":0.01,"ao_rays":32,"resolution_px":[32,32],"samples_per_axis":2,"padding_px":2,"ao_spread_deg":60});
    bake(&d, &mut q, "close");
    let pixel = |dir: &str| read(&d, &format!("{dir}/base/ao.png"))[16 * 32 + 21];
    assert!(pixel("close") < 8);
    q["params"]["ao_min_m"] = json!(0.0002);
    bake(&d, &mut q, "biased");
    assert_eq!(pixel("biased"), 255);
    q["output_dir"] = json!("fail");
    for m in ["id", "opacity"] {
        q["params"]["maps"] = json!(["ao", m]);
        assert_eq!(cli(&d, "plan", &q, 3)["diagnostics"][0]["code"], "MATERIAL");
    }
    q["params"]["maps"] = json!(["ao"]);
    fs::write(d.path().join("low.obj"), LOW).unwrap();
    assert_eq!(cli(&d, "run", &q, 3)["diagnostics"][0]["code"], "MATERIAL");
    assert!(!d.path().join("fail").exists());
}
