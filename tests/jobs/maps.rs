//! Pixel and failure contracts through the public CLI, with neutral OBJ files.
use super::*;

const NEW: [&str; 6] = [
    "normal_ws",
    "id",
    "position",
    "height",
    "bent_normal",
    "opacity",
];
const CENTER: usize = 16 * 32 + 16;

fn words(d: &TempDir, name: &str) -> Vec<u16> {
    read(d, name)
        .chunks_exact(2)
        .map(|b| u16::from_be_bytes([b[0], b[1]]))
        .collect()
}

#[test]
fn complete_transfer_and_signed_height() {
    let (d, mut a, mut q) = setup();
    a["pairs"][0]["source_attributes"] = json!({"steel":{"id":[24,96,208],"opacity":0.25}});
    asset(&d, &a);
    let desc = command(d.path(), &["describe", "--json"], "", 0);
    assert_eq!(desc["maps"], desc["platform"]["cpu_maps"]);
    basic(&mut q, desc["maps"].clone());
    q["params"]["height_range_m"] = json!(0.004);
    q["params"]["bit_depth"] = json!(16);
    let plan = cli(&d, "plan", &q, 0);
    assert_eq!(plan["result"]["files"].as_array().unwrap().len(), 13);
    assert_eq!(plan["result"]["bent_space"], "world");
    assert_eq!(plan["result"]["opacity_source"], "material");
    assert_eq!(
        plan["result"]["height_range_m"].as_f64().unwrap() as f32,
        0.004
    );
    assert_eq!(
        serde_json::from_value::<[[f32; 3]; 2]>(plan["result"]["position_bounds_m"].clone())
            .unwrap(),
        [[-0.05, 0., -0.05], [0.05, 0., 0.05]]
    );
    bake(&d, &mut q, "all");
    let file = |map: &str| words(&d, &format!("all/metal/{map}.png"));
    assert_eq!(
        &file("normal_ws")[CENTER * 3..CENTER * 3 + 3],
        &[32768, 65535, 32768]
    );
    assert_eq!(
        &file("normal_ts")[CENTER * 3..CENTER * 3 + 3],
        &[32768, 32768, 65535]
    );
    assert_eq!(
        &file("id")[CENTER * 3..CENTER * 3 + 3],
        &[24 * 257, 96 * 257, 208 * 257]
    );
    assert_eq!(file("opacity")[CENTER], 16384);
    assert_eq!(file("height")[CENTER], 40959);
    assert_eq!(file("ao")[CENTER], 65535);
    assert_eq!(file("curvature")[CENTER], 32768);
    assert!(file("thickness")[CENTER].abs_diff(32768) <= 1);
    let pos = file("position");
    assert!(pos[CENTER * 3].abs_diff(34133) <= 1);
    assert_eq!(pos[CENTER * 3 + 1], 32768);
    assert!(pos[CENTER * 3 + 2].abs_diff(34133) <= 1);
    for key in NEW {
        let pixels = file(key);
        let size = pixels.len() / 1024;
        let at = |x: usize| &pixels[(16 * 32 + x) * size..(16 * 32 + x + 1) * size];
        assert!(at(0).iter().all(|&v| v == 0));
        assert_eq!(at(1), at(4), "{key} padding");
    }
    let mut check = verify("all");
    check["inputs"]["result"] = json!("all/keel_result.json");
    assert_eq!(cli(&d, "check", &check, 0)["result"]["files_checked"], 11);
    let wrapper = d.path().join("all/keel_result.json");
    let mut common: Value = serde_json::from_slice(&fs::read(&wrapper).unwrap()).unwrap();
    common["result"]["bent_space"] = json!("tangent");
    fs::write(wrapper, common.to_string()).unwrap();
    assert_eq!(
        cli(&d, "check", &check, 3)["diagnostics"][0]["code"],
        "INVALID_RESULT"
    );
    let native = d.path().join("all/bake_result.json");
    let mut record: Value = serde_json::from_slice(&fs::read(&native).unwrap()).unwrap();
    record["position_bounds_m"][0][0] = json!(-100.);
    fs::write(&native, record.to_string()).unwrap();
    assert_eq!(
        cli(&d, "check", &verify("all"), 3)["diagnostics"][0]["code"],
        "INVALID_RESULT"
    );

    fs::write(
        d.path().join("high.obj"),
        HIGH.replace(" 0.001 ", " -0.001 "),
    )
    .unwrap();
    basic(&mut q, json!(["height"]));
    q["params"]["outputs"] =
        json!([{"file":"range.png","channels":["height",{"source":"height","invert":true},1]}]);
    bake(&d, &mut q, "below");
    assert_eq!(
        &words(&d, "below/metal/range.png")[CENTER * 3..CENTER * 3 + 3],
        &[24576, 40959, 65535]
    );
    q["params"]["height_range_m"] = json!(0.0005);
    bake(&d, &mut q, "clipped");
    assert_eq!(words(&d, "clipped/metal/range.png")[CENTER * 3], 0);
}

#[test]
fn world_and_local_frames_after_affine_placement() {
    for lod in [true, false] {
        let (d, mut a, mut q) = if lod { direct_setup() } else { setup() };
        let slope = LOW.replace("vn 0 1 0", "vn 0.6 0.8 0");
        if lod {
            fs::write(d.path().join("low.obj"), slope).unwrap();
        } else {
            fs::write(d.path().join("high.obj"), slope).unwrap();
        }
        basic(&mut q, json!(["normal_ws", "normal_os"]));
        a["pairs"][0]["transform"] =
            json!([[0, -1, 0, 1], [2, 0, 0, 2], [0, 0, 0.5, 3], [0, 0, 0, 1]]);
        asset(&d, &a);
        bake(&d, &mut q, "placed");
        let direction = |map: &str| {
            let rgb = read(&d, &format!("placed/metal/{map}.png"));
            glam::Vec3::from_slice(
                &rgb[CENTER * 3..CENTER * 3 + 3]
                    .iter()
                    .map(|x| *x as f32 - 127.5)
                    .collect::<Vec<_>>(),
            )
            .normalize()
        };
        assert!(direction("normal_os").distance(glam::Vec3::new(0.6, 0.8, 0.)) < 0.01);
        assert!(direction("normal_ws").distance(glam::Vec3::new(-0.8, 0.3, 0.).normalize()) < 0.01);
    }
}

#[test]
fn source_slots_drive_discrete_labels_and_filtered_alpha() {
    for lod in [true, false] {
        let (d, mut a, mut q) = if lod { direct_setup() } else { setup() };
        a["pairs"][0]["materials"] = json!(["steel", "glass"]);
        a["pairs"][0]["source_attributes"] =
            json!({"steel":{"id":[255,0,0],"opacity":1},"glass":{"id":[0,0,255],"opacity":0}});
        asset(&d, &a);
        let (name, data) = if lod {
            (
                "low.obj",
                LOW.replace("f 1/1/1 3/3/1", "usemtl glass\nf 1/1/1 3/3/1"),
            )
        } else {
            ("high.obj", HIGH.replace("f 1 3 4", "usemtl glass\nf 1 3 4"))
        };
        fs::write(d.path().join(name), data).unwrap();
        basic(&mut q, json!(["id", "opacity"]));
        q["params"]["samples_per_axis"] = json!(4);
        q["params"]["outputs"] =
            json!([{"file":"rgba.png","channels":["id.r","id.g","id.b","opacity"]}]);
        bake(&d, &mut q, "labels");
        let labels = read(&d, "labels/metal/rgba.png");
        let pixel = |x: usize, y: usize| &labels[(y * 32 + x) * 4..(y * 32 + x + 1) * 4];
        assert_eq!(pixel(8, 8), [0, 0, 255, 0]);
        assert_eq!(pixel(23, 23), [255, 0, 0, 255]);
        assert!((1..255).contains(&pixel(15, 16)[3]));
        for i in 4..28 {
            assert!(matches!(pixel(i, 31 - i)[..3], [255, 0, 0] | [0, 0, 255]));
        }
        a["pairs"][0]["source_attributes"]["glass"]["opacity"] = json!(0.5);
        asset(&d, &a);
        assert_eq!(
            cli(&d, "check", &verify("labels"), 3)["diagnostics"][0]["code"],
            "INPUT_DRIFT"
        );
    }
}

#[test]
fn silhouette_is_explicit_and_does_not_hide_bad_projections() {
    let (d, _, mut q) = setup();
    fs::write(
        d.path().join("high.obj"),
        include_bytes!("../../examples/cutout.obj"),
    )
    .unwrap();
    basic(&mut q, json!(["opacity"]));
    q["params"]["opacity_source"] = json!("projection");
    let r = cli(&d, "run", &q, 0);
    let coverage = &r["result"]["coverage"]["metal"];
    assert!(coverage["opacity_misses"].as_u64().unwrap() > 0);
    assert_eq!(coverage["misses"], 0);
    let mask = read(&d, "out/metal/opacity.png");
    assert_eq!(mask[8 * 32 + 8], 0);
    assert_eq!(mask[23 * 32 + 23], 255);
    assert!((1..255).contains(&mask[16 * 32 + 15]));
    cli(&d, "check", &verify("out"), 0);
    q["output_dir"] = json!("bad");
    basic(&mut q, json!(["opacity", "normal_ws"]));
    assert_eq!(cli(&d, "run", &q, 3)["diagnostics"][0]["code"], "COVERAGE");
    assert!(!d.path().join("bad").exists());
}

#[test]
fn bent_normals_follow_visibility_across_sets_and_keep_ao() {
    let (d, mut a, mut q) = direct_setup();
    basic(&mut q, json!(["bent_normal", "position", "ao"]));
    q["params"]["ao_rays"] = json!(128);
    q["params"]["ao_distance_m"] = json!(0.04);
    bake(&d, &mut q, "open");
    let center = |name: &str| {
        let file = read(&d, &format!("{name}/metal/bent_normal.png"));
        [file[CENTER * 3], file[CENTER * 3 + 1], file[CENTER * 3 + 2]]
    };
    let [x, y, z] = center("open");
    assert!(x.abs_diff(128) < 3 && y > 252 && z.abs_diff(128) < 3);
    let mut cover = a["pairs"][0].clone();
    cover["id"] = json!("cover");
    cover["set"] = json!("roof");
    cover["transform"] = json!([
        [1, 0, 0, 0.05],
        [0, -1, 0, 0.01],
        [0, 0, -1, 0],
        [0, 0, 0, 1]
    ]);
    a["pairs"].as_array_mut().unwrap().push(cover);
    asset(&d, &a);
    bake(&d, &mut q, "shadow");
    let [x, y, z] = center("shadow");
    assert!(x < 95 && y > 200 && z.abs_diff(128) < 4, "{x} {y} {z}");
    assert_eq!(read(&d, "shadow/metal/position.png")[CENTER * 3 + 1], 0);
    assert_eq!(read(&d, "shadow/roof/position.png")[CENTER * 3 + 1], 255);
    basic(&mut q, json!(["ao"]));
    bake(&d, &mut q, "solo");
    assert_eq!(
        read(&d, "shadow/metal/ao.png"),
        read(&d, "solo/metal/ao.png")
    );
    basic(&mut q, json!(["bent_normal"]));
    q["params"]["bent_space"] = json!("tangent");
    bake(&d, &mut q, "ts");
    assert!(center("ts")[0] < 95 && center("ts")[2] > 200);
    a["pairs"][1]["transform"][0][3] = json!(0.);
    a["pairs"][1]["transform"][1][3] = json!(0.00025);
    asset(&d, &a);
    q["output_dir"] = json!("sealed");
    assert_eq!(
        cli(&d, "run", &q, 3)["diagnostics"][0]["code"],
        "NO_VISIBLE_DIRECTION"
    );
    assert!(!d.path().join("sealed").exists());
}

#[test]
fn missing_attributes_limits_and_backends_fail_before_writes() {
    for lod in [false, true] {
        let (d, mut a, mut q) = if lod { direct_setup() } else { setup() };
        for (name, code) in [("id", "MISSING_ID"), ("opacity", "MISSING_OPACITY")] {
            basic(&mut q, json!([name]));
            for op in ["plan", "check", "run"] {
                assert_eq!(cli(&d, op, &q, 3)["diagnostics"][0]["code"], code);
            }
        }
        basic(&mut q, json!(["opacity"]));
        for value in [-0.1, 1.1] {
            a["pairs"][0]["source_attributes"] = json!({"steel":{"opacity":value}});
            asset(&d, &a);
            assert_eq!(cli(&d, "plan", &q, 2)["error"]["code"], "SOURCE_ATTRIBUTES");
        }
        a["pairs"][0]["source_attributes"] = json!({"steel":{"id":[0,255,256]}});
        asset(&d, &a);
        assert_eq!(cli(&d, "check", &q, 2)["error"]["code"], "INVALID_ASSET");
        a["pairs"][0]
            .as_object_mut()
            .unwrap()
            .remove("source_attributes");
        asset(&d, &a);
        if lod {
            let mut bad = q.clone();
            bad["params"]["opacity_source"] = json!("projection");
            assert_eq!(cli(&d, "plan", &bad, 2)["error"]["code"], "OPACITY_SOURCE");
        }
        basic(&mut q, json!(["height"]));
        for value in [Value::Null, json!(0), json!(-1), json!(10001)] {
            q["params"]["height_range_m"] = value;
            assert_eq!(
                cli(&d, "plan", &q, 2)["error"]["code"],
                if lod {
                    "HEIGHT_REQUIRES_HIGH"
                } else {
                    "HEIGHT_RANGE"
                }
            );
        }
        q["params"]
            .as_object_mut()
            .unwrap()
            .remove("height_range_m");
        basic(&mut q, json!(["bent_normal"]));
        q["params"].as_object_mut().unwrap().remove("ao_rays");
        assert_eq!(cli(&d, "plan", &q, 2)["error"]["code"], "BENT_SAMPLING");
        for key in ["normal_ws", "id", "position", "bent_normal"] {
            basic(&mut q, json!([key]));
            q["params"]["ao_rays"] = json!(8);
            q["params"]["outputs"] =
                json!([{"file":"x.png","channels":[{"source":format!("{key}.g"),"invert":true}]}]);
            assert!(matches!(
                cli(&d, "run", &q, 2)["error"]["code"].as_str(),
                Some("NORMAL_INVERT" | "VECTOR_INVERT")
            ));
        }
        q["params"]["backend"] = json!("gpu");
        for key in NEW {
            basic(&mut q, json!([key]));
            for op in ["plan", "check", "run"] {
                assert_eq!(cli(&d, op, &q, 2)["error"]["code"], "GPU_MAP_UNSUPPORTED");
            }
        }
        assert!(!d.path().join("out").exists());
    }
}

#[test]
fn independent_examples_and_both_manifests() {
    let d = tempfile::tempdir().unwrap();
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");
    for file in [
        "low.obj",
        "high.obj",
        "cutout.obj",
        "maps.json",
        "maps-lod0.json",
        "mask.json",
        "mixed.json",
        "colors.obj",
        "colors.json",
    ] {
        fs::copy(src.join(file), d.path().join(file)).unwrap();
    }
    for (name, count) in [
        ("maps", 11),
        ("maps-lod0", 5),
        ("mask", 1),
        ("mixed", 12),
        ("colors", 1),
    ] {
        let load = |prefix: &str| -> Value {
            serde_json::from_slice(&fs::read(src.join(format!("{prefix}-{name}.json"))).unwrap())
                .unwrap()
        };
        let mut q = load("job");
        cli(&d, "check", &q, 0);
        let plan = cli(&d, "plan", &q, 0);
        q["dry_run"] = json!(true);
        assert_eq!(cli(&d, "run", &q, 0)["result"], plan["result"]);
        assert!(!d.path().join(format!("out/{name}")).exists());
        q["dry_run"] = json!(false);
        cli(&d, "run", &q, 0);
        let v = load("verify");
        cli(&d, "check", &v, 0);
        let native = verify(&format!("out/{name}"));
        assert_eq!(
            cli(&d, "check", &native, 0)["result"]["files_checked"],
            count
        );
        if name == "colors" {
            let bytes = read(&d, "out/colors/tile/id.png");
            let i = (40 * 64 + 40) * 6;
            // Linear barycentric RGB at UV (65/96, 31/96), including both sample axes.
            for (word, n) in bytes[i..i + 6].chunks_exact(2).zip([31u32, 34, 31]) {
                let value = u16::from_be_bytes(word.try_into().unwrap());
                assert!(value.abs_diff(((n * 65535 + 48) / 96) as u16) <= 1);
            }
        }
        if name == "maps-lod0" {
            let labels = read(&d, "out/maps-lod0/metal/labels.png");
            let i = (64 * 128 + 64) * 4;
            assert_eq!(labels[i..i + 4], [24, 96, 208, 64]);
        }
        if name == "maps" {
            fs::write(d.path().join("out/maps/metal/height.png"), b"damaged").unwrap();
            for req in [&v, &native] {
                assert_eq!(
                    cli(&d, "check", req, 3)["diagnostics"][0]["code"],
                    "CORRUPT_OUTPUT"
                );
            }
        }
    }
}

#[test]
fn reject_material_authoring_and_external_packing_sources() {
    let (d, _, mut q) = setup();
    for key in ["layers", "paint", "material", "uv_edit", "mesh_edit"] {
        let mut invalid = q.clone();
        invalid["params"][key] = json!([]);
        assert_eq!(
            cli(&d, "run", &invalid, 2)["error"]["code"],
            "UNKNOWN_FIELD"
        );
    }
    for name in ["base_color", "roughness", "metallic", "texture.png"] {
        basic(&mut q, json!([name]));
        assert_eq!(cli(&d, "plan", &q, 2)["error"]["code"], "INVALID_PARAMS");
        basic(&mut q, json!(["ao"]));
        q["params"]["outputs"] = json!([{"file":"external.png","channels":["ao",name,0]}]);
        assert_eq!(cli(&d, "run", &q, 2)["error"]["code"], "INVALID_PARAMS");
    }
    assert!(!d.path().join("out").exists());
}

#[test]
fn world_relief_changes_only_shading_and_cage_height_uses_low_normal() {
    let (d, mut a, mut q) = setup();
    let tilted = LOW
        .replace("v -0.05 0 ", "v -0.049 0.003 ")
        .replace("v 0.05 0 ", "v 0.051 0.003 ");
    fs::write(d.path().join("cage.obj"), tilted).unwrap();
    a["pairs"][0]["cage"] = json!("cage.obj");
    asset(&d, &a);
    basic(&mut q, json!(["height"]));
    q["params"]["height_range_m"] = json!(0.004);
    bake(&d, &mut q, "cage");
    assert_eq!(read(&d, "cage/metal/height.png")[CENTER], 159);

    let (d, _, mut q) = direct_setup();
    fs::write(
        d.path().join("low.obj"),
        include_bytes!("../../examples/ribs.obj"),
    )
    .unwrap();
    basic(
        &mut q,
        json!(["normal_ws", "normal_os", "bent_normal", "position"]),
    );
    q["params"]["resolution_px"] = json!([128, 128]);
    bake(&d, &mut q, "flat");
    q["params"]["relief_bands"] = json!([{"max_width_m":0.025,"strength":2}]);
    bake(&d, &mut q, "adjusted");
    let file = |dir: &str, name: &str| read(&d, &format!("{dir}/metal/{name}.png"));
    assert_ne!(file("flat", "normal_ws"), file("adjusted", "normal_ws"));
    assert_eq!(file("adjusted", "normal_ws"), file("adjusted", "normal_os"));
    for name in ["position", "bent_normal"] {
        assert_eq!(file("flat", name), file("adjusted", name));
    }
    basic(&mut q, json!(["normal_ws"]));
    bake(&d, &mut q, "single");
    assert_eq!(file("single", "normal_ws"), file("adjusted", "normal_ws"));
}
