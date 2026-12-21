use crate::*;
use schemars::schema_for;
pub fn describe(op: &str) -> Value {
    let mut req = json!(schema_for!(Request));
    let mut params = json!(schema_for!(Params));
    for (k, v) in params["$defs"].take().as_object().unwrap() {
        req["$defs"][k] = v.clone()
    }
    params.as_object_mut().unwrap().remove("$defs");
    params["properties"]["bit_depth"] = json!({"type":"integer","enum":[8,16],"default":8,
        "description":"Linear PNG bits per channel across all selected maps."});
    params["properties"]["normal_y"] = json!({"enum":["+Y","-Y"],
        "description":"Green convention for normal_ts and tangent bent_normal. normal_os uses pair-local XYZ. normal_ws uses placed XYZ."});
    params["properties"]["resolution_px"]["items"] =
        json!({"type":"integer","minimum":1,"maximum":4096});
    params["properties"]["maps"]["uniqueItems"] = json!(true);
    params["properties"]["outputs"]["minItems"] = json!(1);
    params["allOf"] = json!([{
        "if":{"required":["mode"],"properties":{"mode":{"const":"lod0"}}},
        "then":{"properties":{"front_m":{"const":0},"rear_m":{"const":0}}},
        "else":{"required":["front_m","rear_m"], "anyOf":[
            {"properties":{"front_m":{"exclusiveMinimum":0}}},
            {"properties":{"rear_m":{"exclusiveMinimum":0}}}
        ]}
    },{
        "if":{"required":["relief_bands"],"properties":{"relief_bands":{"minItems":1}}},
        "then":{"properties":{"maps":{"contains":{"enum":["normal_ts","normal_os","normal_ws"]}}}}
    },{
        "if":{"properties":{"maps":{"contains":{"const":"height"}}}},
        "then":{"required":["height_range_m"],"properties":{"mode":{"const":"high_to_low"},"height_range_m":{"type":"number","exclusiveMinimum":0}}},
        "else":{"properties":{"height_range_m":{"type":"null"}}}
    },{
        "if":{"properties":{"maps":{"not":{"contains":{"const":"opacity"}}}}},
        "then":{"properties":{"opacity_source":{"type":"null"}}}
    },{
        "if":{"properties":{"maps":{"not":{"contains":{"const":"bent_normal"}}}}},
        "then":{"properties":{"bent_space":{"type":"null"}}}
    },{
        "if":{"required":["opacity_source"],"properties":{"opacity_source":{"const":"projection"}}},
        "then":{"properties":{"mode":{"const":"high_to_low"}}}
    },{
        "if":{"required":["backend"],"properties":{"backend":{"const":"gpu"}}},
        "then":{"properties":{"maps":{"items":{"enum":Map::GPU}}}}
    }]);
    configure_sampling(&mut params);
    for key in ["max_width_m", "max_height_m"] {
        req["$defs"]["ReliefBand"]["properties"][key]["exclusiveMinimum"] = json!(0);
    }
    req["$defs"]["Layout"]["properties"]["channels"]["oneOf"] = json!([
        {"minItems":1,"maxItems":1},{"minItems":3,"maxItems":4}
    ]);
    req["$defs"]["Layout"]["properties"]["file"]["pattern"] =
        json!("^[A-Za-z0-9_-][A-Za-z0-9_.-]*\\.png$");
    req["$defs"]["Layout"]["properties"]["file"]["maxLength"] = json!(120);
    req["$defs"]["Channel"]["not"] = json!({"type":"object","required":["source","invert"],
        "properties":{"invert":{"const":true},"source":{"pattern":"\\.[rgb]$"}}});
    let path = json!({"type":"string","minLength":1,"pattern":"\\S","not":{"pattern":"\\u0000"}});
    req["properties"]["request_id"] = path.clone();
    req["properties"]["output_dir"] = path.clone();
    for k in ["asset", "result"] {
        req["$defs"]["Inputs"]["properties"][k] = path.clone()
    }
    req["properties"]["params"] = json!({"type":"object"});
    for distance in ["ao_distance_m", "curvature_radius_m", "thickness_range_m"] {
        params["properties"][distance]["exclusiveMinimum"] = json!(0.0);
    }
    for (name, required) in [
        ("ao", vec!["ao_distance_m", "ao_rays"]),
        ("bent_normal", vec!["ao_distance_m", "ao_rays"]),
        ("curvature", vec!["curvature_radius_m"]),
        ("thickness", vec!["thickness_range_m"]),
    ] {
        let mut constraints = json!({});
        for &key in &required {
            constraints[key] = json!({"type":"number","exclusiveMinimum":0.})
        }
        params["allOf"].as_array_mut().unwrap().push(json!({"if":{"properties":{"maps":{"contains":{"const":name}}}},"then":{"required":required,"properties":constraints}}));
    }
    req["$defs"]["Params"] = params;
    req["properties"]["interface_version"] = json!({"type":"integer","const":1});
    let source = json!({"properties":{"inputs":{"required":["asset"],"properties":{"asset":{"type":"string","minLength":1}},"not":{"required":["result"]}},"params":{"$ref":"#/$defs/Params"}}});
    req["allOf"] = match op {
        "check" => {
            json!([{"properties":{"dry_run":{"const":false}}},{"oneOf":[source,{"properties":{"inputs":{"required":["result"],"properties":{"result":{"type":"string","minLength":1}},"not":{"required":["asset"]}},"params":{"const":{}}}}]}])
        }
        "run" => {
            json!([source,{"if":{"properties":{"dry_run":{"const":true}},"required":["dry_run"]},"else":{"required":["output_dir"],"properties":{"output_dir":{"type":"string","minLength":1}}}}])
        }
        _ => json!([source]),
    };
    let mut result = json!({"$schema":"https://json-schema.org/draft/2020-12/schema",
        "type":"object","additionalProperties":false,
        "properties":{"blockers":{"type":"array","items":{"type":"string"}}},
        "anyOf":[{"required":["pairs","sets"]},{"required":["blockers"]}]});
    let properties = &mut result["properties"];
    let count = json!({"type":"integer","minimum":0});
    for key in ["sets", "pairs", "high_triangles", "low_triangles"] {
        properties[key] = count.clone()
    }
    if op != "check" {
        for key in ["maps", "files", "inputs"] {
            properties[key] = json!({"type":"array","items":{"type":"string"}});
        }
        properties["files_total"] = count.clone();
        properties["inputs_total"] = count.clone();
    }
    properties["relief_bands"] =
        json!({"type":"array", "minItems":1, "maxItems":16, "items":req["$defs"]["ReliefBand"]});
    properties["height_range_m"] = json!({"type":"number","exclusiveMinimum":0,"maximum":10000});
    properties["bent_space"] = json!(schema_for!(BentSpace));
    properties["opacity_source"] = json!(schema_for!(OpacitySource));
    properties["position_bounds_m"] = json!(schema_for!([[f32; 3]; 2]));
    properties["mode"] = json!(schema_for!(BakeMode));
    properties["mode_counts"] = json!({"type":"object","additionalProperties":false,"required":["high_to_low","lod0"],
        "properties":{"high_to_low":{"type":"integer","minimum":1},"lod0":{"type":"integer","minimum":1}}});
    properties["quality"] = json!({"type":"object","additionalProperties":false,"properties":{
        "ao_scope":schema_for!(AoScope),"ao_distribution":schema_for!(Distribution),
        "ao_attenuation":schema_for!(Attenuation),"id_source":schema_for!(IdSource),
        "thickness_mode":schema_for!(ThicknessMode),"thickness_distribution":schema_for!(Distribution)
    }});
    for key in [
        "ao_min_m",
        "ao_spread_deg",
        "thickness_min_m",
        "thickness_spread_deg",
        "curvature_rays",
        "thickness_rays",
    ] {
        properties["quality"]["properties"][key] =
            req["$defs"]["Params"]["properties"][key].clone();
    }
    properties["backend"] = json!({"enum":["cpu","gpu"]});
    properties["gpu_device"] = json!({"type":"string","minLength":1});
    properties["bit_depth"] = json!({"type":"integer","enum":[8,16]});
    properties["truncated"] = json!({"type":"boolean"});
    if op != "plan" {
        properties["relief_analysis"] = json!(schema_for!(mesh::relief::Analysis));
        properties["gpu_api"] = json!({"enum":["d3d12_dxr","d3d11"],
            "description":"Actual GPU path. DXR traces AO only. Omitted for previews, CPU and legacy records."});
        properties["gpu_fallback"] = json!({"enum":["dxr_unavailable","dxr_init_failed","dxr_not_built"],
            "description":"Why a GPU job with AO used D3D11."});
        properties["coverage"] = json!({"type":"object","maxProperties":2,"additionalProperties":schema_for!(Coverage),
                "description":"Up to two evaluated sets. Detailed manifests retain all sets."});
        properties["coverage_sets_total"] = json!({"type":"integer","minimum":3});
        properties["coverage_totals"] = json!(schema_for!(Coverage));
        result["dependentRequired"] = json!({
            "coverage_totals":["coverage_sets_total","coverage","truncated"],
            "coverage_sets_total":["coverage_totals"],
            "gpu_api":["gpu_device","backend"],
            "gpu_fallback":["gpu_api"],
            "relief_analysis":["relief_bands","backend","pairs"]
        });
        result["anyOf"]
            .as_array_mut()
            .unwrap()
            .push(json!({"required":["coverage"]}));
    }
    if op == "check" {
        result["properties"]["files_checked"] = count
    }
    if op == "run" {
        for key in ["elapsed_ms", "through_files_ms"] {
            result["properties"][key] = json!({"type":"number","minimum":0})
        }
    }
    let reads = if op == "check" {
        vec!["asset", "result"]
    } else {
        vec!["asset"]
    };
    let writes = if op == "run" {
        vec!["<set>/*.png", BAKE_MANIFEST, KEEL_MANIFEST]
    } else {
        vec![]
    };
    json!({"tool":"bakekeel","interface_version":1,"version":VERSION,"operation":op,
        "request_schema":req,"result_schema":result,"asset_schema":schema_for!(Asset),
        "handoff_input_schema":schema_for!(provider::HandoffInput),
        "effects":{"reads":reads,"writes":writes,"dry_run":op!="check","replaces_files":false},
        "units":{"distances":"meters","resolution":"pixels","channels":"linear unorm8 or unorm16"},
        "source_attributes":{"location":"pairs[].source_attributes[material]","source":"Per pair, High in high_to_low, Low in lod0","required_for":["material id","material opacity"]},
        "position":"Low world XYZ normalized to scene bounds. Constant axes encode 0.5.",
        "height":"clamp(0.5 + dot(High - Low, LowNormal) / (2 * height_range_m), 0, 1)",
        "mixed":{"pair_field":"mode","requires_both":true,"cage":"High pairs only","backend":"cpu"},
        "thickness":{"default":"metric","hemisphere":"Same pair, back-facing exits in [thickness_min_m,thickness_range_m]. Miss contributes zero. Unitless."},
        "id":{"default":"material","generated_palette":"bake_result.id_palette","vertex_color":"OBJ v x y z r g b in [0,1]"},
        "bent_normal":{"distribution":"same as ao","visibility":"unblocked to ao_distance_m","default_space":"world"},
        "opacity":{"default":"material","projection":"High hit mask. Only an opacity-only job permits misses."},
        "ao":{"minimum_m":0.00001,"distribution":"cosine","attenuation":"linear","spread_deg":180,"defaults":{"minimum_m":0.00001,"distribution":"cosine","attenuation":"linear","spread_deg":180,"scope":"scene"},"backfaces":"ignore","range":"0 < ao_min_m < ao_distance_m <= 10000"}})
}

fn configure_sampling(params: &mut Value) {
    let visibility = [
        "ao_scope",
        "ao_min_m",
        "ao_distribution",
        "ao_spread_deg",
        "ao_attenuation",
    ];
    let inward = [
        "thickness_min_m",
        "thickness_distribution",
        "thickness_spread_deg",
        "thickness_rays",
    ];
    for key in [
        "ao_min_m",
        "ao_spread_deg",
        "thickness_min_m",
        "thickness_spread_deg",
    ] {
        params["properties"][key]["exclusiveMinimum"] = json!(0);
    }
    let rules = params["allOf"].as_array_mut().unwrap();
    rules.push(json!({"if":{"anyOf":[
        {"properties":{"maps":{"contains":{"const":"normal_ts"}}}},
        {"required":["bent_space"],"properties":{"bent_space":{"const":"tangent"}}}
    ]},"then":{"required":["normal_y"]}}));
    for (fields, maps) in [
        (&visibility[..], vec!["ao", "bent_normal"]),
        (&["ao_attenuation"][..], vec!["ao"]),
        (&["id_source"][..], vec!["id"]),
        (&["thickness_mode"][..], vec!["thickness"]),
        (&["curvature_rays"][..], vec!["curvature"]),
    ] {
        let disabled: Value = fields
            .iter()
            .map(|k| (k.to_string(), json!({"type":"null"})))
            .collect();
        rules.push(json!({"if":{"properties":{"maps":{"not":{"contains":{"enum":maps}}}}},"then":{"properties":disabled}}));
    }
    let no_inward: Value = inward
        .iter()
        .map(|k| (k.to_string(), json!({"type":"null"})))
        .collect();
    rules.push(json!({"if":{"required":["thickness_mode"],"properties":{"thickness_mode":{"const":"hemisphere"}}},
        "then":{"required":["thickness_rays"],"properties":{"thickness_rays":{"type":"integer"}}},
        "else":{"properties":no_inward}}));
    for (min, max) in [
        ("ao_min_m", "ao_distance_m"),
        ("thickness_min_m", "thickness_range_m"),
    ] {
        let mut rule = json!({"if":{"properties":{min:{"type":"null"}}},"then":{"properties":{max:{"exclusiveMinimum":0.00001}}}});
        if min == "thickness_min_m" {
            rule["if"]["required"] = json!(["thickness_mode"]);
            rule["if"]["properties"]["thickness_mode"] = json!({"const":"hemisphere"});
        }
        rules.push(rule);
    }
    let mut limits: Value = visibility
        .iter()
        .map(|k| (k.to_string(), json!({"type":"null"})))
        .collect();
    limits["mode"] = json!({"enum":["lod0","high_to_low"]});
    limits["thickness_mode"] = json!({"enum":["metric",null]});
    limits["curvature_rays"] = json!({"enum":[4,null]});
    rules.push(json!({"if":{"required":["backend"],"properties":{"backend":{"const":"gpu"}}},"then":{"properties":limits}}));
}
