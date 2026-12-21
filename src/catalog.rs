//! Offline feature discovery. Guides are compiled in so a standalone executable
//! never needs to read a path supplied by a caller.
use crate::{VERSION, invalid};
use serde_json::{Value, json};

struct Guide {
    name: &'static str,
    doc: &'static str,
    markdown: &'static str,
    available: bool,
}

impl Guide {
    fn entry(&self) -> Value {
        // Each guide starts with a heading, a blank line and a one-line summary.
        json!({
            "name": self.name,
            "description": self.markdown.lines().nth(2).unwrap_or_default(),
            "doc": self.doc,
            "available": self.available,
        })
    }
}

macro_rules! guide {
    ($name:literal) => {
        guide!($name, true)
    };
    ($name:literal, $available:expr) => {
        Guide {
            name: $name,
            doc: concat!("docs/features/", $name, ".md"),
            markdown: include_str!(concat!("../docs/features/", $name, ".md")),
            available: $available,
        }
    };
}

const GUIDES: &[Guide] = &[
    guide!("describe"),
    guide!("plan"),
    guide!("run"),
    guide!("check"),
    guide!("dry_run"),
    guide!("full_bake"),
    guide!("self_bake"),
    guide!("mixed"),
    guide!("visibility"),
    guide!("inward_thickness"),
    guide!("curvature_sampling"),
    guide!("id_sources"),
    guide!("file_jobs"),
    guide!("stdin"),
    guide!("triangulated_obj"),
    guide!("uv_proof"),
    guide!("transform"),
    guide!("cage"),
    guide!("polykeel"),
    guide!("sampling"),
    guide!("cpu"),
    guide!("gpu", cfg!(bake_gpu)),
    guide!("dxr", cfg!(bake_dxr)),
    guide!("texture_sets"),
    guide!("windows_build"),
    guide!("linear_png8"),
    guide!("linear_png16"),
    guide!("normal_ts"),
    guide!("normal_os"),
    guide!("normal_ws"),
    guide!("id"),
    guide!("position"),
    guide!("height"),
    guide!("bent_normal"),
    guide!("opacity"),
    guide!("normals"),
    guide!("relief_bands"),
    guide!("auto_relief", cfg!(bake_gpu)),
    guide!("ao"),
    guide!("curvature"),
    guide!("thickness"),
    guide!("channel_packing"),
    guide!("manifests"),
    guide!("cancellation"),
    guide!("rust"),
];

pub(super) const INDEX: &str = "docs/usage.md";

pub(super) fn describe(name: Option<&str>) -> crate::Result<Value> {
    let mut reply = json!({
        "tool": "bakekeel",
        "interface_version": 1,
        "version": VERSION,
        "release_tag": option_env!("KEEL_RELEASE_TAG"),
        "index": INDEX,
    });
    if let Some(name) = name {
        let guide = GUIDES.iter().find(|g| g.name == name).ok_or_else(|| {
            invalid("UNKNOWN_FEATURE", "See describe --features --json").at("feature")
        })?;
        reply["feature"] = guide.entry();
        reply["markdown"] = Value::from(guide.markdown);
    } else {
        reply["features"] = Value::Array(GUIDES.iter().map(Guide::entry).collect());
    }
    Ok(reply)
}
