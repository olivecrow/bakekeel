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
        "description":"Green convention for normal_ts only. normal_os uses the original object XYZ axes."});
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
        "then":{"properties":{"maps":{"contains":{"enum":["normal_ts","normal_os"]}}}}
    }]);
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
        "properties":{"invert":{"const":true},"source":{"enum":["normal_ts.r","normal_ts.g","normal_ts.b","normal_os.r","normal_os.g","normal_os.b"]}}});
    let path = json!({"type":"string","minLength":1,"pattern":"\\S","not":{"pattern":"\\u0000"}});
    req["properties"]["request_id"] = path.clone();
    req["properties"]["output_dir"] = path.clone();
    for k in ["asset", "result"] {
        req["$defs"]["Inputs"]["properties"][k] = path.clone()
    }
    req["properties"]["params"] = json!({"type":"object"});
    for distance in ["ao_distance_m", "curvature_radius_m", "thickness_range_m"] {
        params["properties"][distance]["exclusiveMinimum"] =
            json!(if distance == "ao_distance_m" {
                0.00001
            } else {
                0.0
            });
    }
    for (name, required) in [
        ("ao", vec!["ao_distance_m", "ao_rays"]),
        ("curvature", vec!["curvature_radius_m"]),
        ("thickness", vec!["thickness_range_m"]),
    ] {
        let mut constraints = json!({});
        for &key in &required {
            constraints[key] =
                json!({"type":"number","exclusiveMinimum":if key=="ao_distance_m"{BIAS}else{0.}})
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
    properties["mode"] = json!({"enum":["high_to_low","lod0"]});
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
        "ao":{"minimum_m":0.00001,"distribution":"cosine","attenuation":"linear","backfaces":"ignore","spread_deg":180}})
}
