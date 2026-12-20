use crate::*;
use schemars::JsonSchema;

#[derive(
    Serialize, Deserialize, JsonSchema, Clone, Debug, PartialEq, Eq, Copy, Hash, PartialOrd, Ord,
)]
#[serde(rename_all = "snake_case")]
pub enum Map {
    NormalTs,
    NormalOs,
    Ao,
    Curvature,
    Thickness,
}
#[derive(Serialize, Deserialize, JsonSchema, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    #[serde(rename = "normal_ts.r")]
    R,
    #[serde(rename = "normal_ts.g")]
    G,
    #[serde(rename = "normal_ts.b")]
    B,
    #[serde(rename = "normal_os.r")]
    OsR,
    #[serde(rename = "normal_os.g")]
    OsG,
    #[serde(rename = "normal_os.b")]
    OsB,
    #[serde(rename = "ao")]
    Ao,
    #[serde(rename = "curvature")]
    Curvature,
    #[serde(rename = "thickness")]
    Thickness,
}
#[derive(Serialize, Deserialize, JsonSchema, Clone, Debug, PartialEq, Eq)]
#[serde(untagged, deny_unknown_fields)]
pub enum Channel {
    Plain(Source),
    Modified { source: Source, invert: bool },
    Constant(#[schemars(range(max = 1))] u8),
}
#[derive(Clone, Serialize, Deserialize, JsonSchema, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Layout {
    /// Portable PNG basename, unique within each set.
    pub file: String,
    /// L, RGB or RGBA. Invert scalar sources only.
    pub channels: Vec<Channel>,
}
/// The default requires a distinct High input. LOD0 samples the receiver itself.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum BakeMode {
    #[default]
    HighToLow,
    Lod0,
}

/// Explicit execution choice. A requested GPU run never falls back to CPU.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Backend {
    #[default]
    Cpu,
    Gpu,
}

/// Shape a range of physical surface wavelengths, optionally gated by
/// local peak-to-trough height. Both lengths use meters after placement.
#[derive(Clone, Copy, Serialize, Deserialize, JsonSchema, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ReliefBand {
    /// Lower wavelength cutoff. Zero includes all finer detail.
    #[serde(default)]
    #[schemars(range(min = 0, max = 10000))]
    pub min_width_m: f64,
    /// Upper wavelength cutoff, strictly greater than min_width_m.
    #[schemars(range(min = 0, max = 10000))]
    pub max_width_m: f64,
    /// Inclusive lower relief height.
    #[serde(default)]
    #[schemars(range(min = 0, max = 10000))]
    pub min_height_m: f64,
    /// Exclusive upper relief height. Omit for no upper bound.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 0, max = 10000))]
    pub max_height_m: Option<f64>,
    /// 0 suppresses the band, 1 preserves it and larger values amplify it.
    #[schemars(range(min = 0, max = 16))]
    pub strength: f64,
}

impl ReliefBand {
    fn valid(&self) -> bool {
        (0.0..self.max_width_m).contains(&self.min_width_m)
            && self.max_width_m <= 10000.
            && (0.0..=10000.).contains(&self.min_height_m)
            && self
                .max_height_m
                .is_none_or(|h| self.min_height_m < h && h <= 10000.)
            && (0.0..=16.0).contains(&self.strength)
    }

    fn overlaps(&self, other: &Self) -> bool {
        self.min_width_m < other.max_width_m
            && other.min_width_m < self.max_width_m
            && self.min_height_m < other.max_height_m.unwrap_or(f64::INFINITY)
            && other.min_height_m < self.max_height_m.unwrap_or(f64::INFINITY)
    }
}

#[derive(Clone, Serialize, Deserialize, JsonSchema, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Params {
    /// high_to_low projects a High mesh. lod0 uses the UV-mapped Low directly.
    #[serde(default)]
    pub mode: BakeMode,
    /// Defaults to CPU. GPU jobs prefer DXR for AO and use D3D11 otherwise.
    #[serde(default)]
    pub backend: Backend,
    /// Select normal_ts (Low MikkTSpace), normal_os (pair-local XYZ), or both alongside scalar maps.
    #[schemars(length(min = 1, max = 5))]
    pub maps: Vec<Map>,
    /// Disjoint width and height ranges for normal_ts and normal_os only.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(length(max = 16))]
    pub relief_bands: Vec<ReliefBand>,
    /// Unsigned linear PNG bits per channel for all selected maps. Defaults to 8.
    #[serde(default = "default_bit_depth")]
    pub bit_depth: u8,
    /// Width and height, 1..4096 each.
    pub resolution_px: [u32; 2],
    /// +Y or -Y for tangent-space normals only.
    pub normal_y: String,
    #[schemars(range(max = 64))]
    pub padding_px: u32,
    #[schemars(range(min = 1, max = 8))]
    pub samples_per_axis: u32,
    /// Projection distances in meters. Omit both for lod0.
    #[serde(default)]
    #[schemars(range(min = 0, max = 10000))]
    pub front_m: f32,
    #[serde(default)]
    #[schemars(range(min = 0, max = 10000))]
    pub rear_m: f32,
    /// Required for AO, in meters, greater than 0.00001.
    #[schemars(range(max = 10000))]
    pub ao_distance_m: Option<f32>,
    #[schemars(range(min = 1, max = 4096))]
    pub ao_rays: Option<u32>,
    /// Positive radius in meters for curvature.
    #[schemars(range(max = 10000))]
    pub curvature_radius_m: Option<f32>,
    /// Positive normalization distance in meters for thickness.
    #[schemars(range(max = 10000))]
    pub thickness_range_m: Option<f32>,
    /// Defaults to a separate PNG for every selected map.
    pub outputs: Option<Vec<Layout>>,
}

fn default_bit_depth() -> u8 {
    8
}

pub fn portable(s: &str) -> bool {
    let base = s.split('.').next().unwrap().to_ascii_uppercase();
    !s.is_empty()
        && s.len() <= 120
        && !s.starts_with('.')
        && !s.ends_with('.')
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_-.".contains(&c))
        && !matches!(base.as_str(), "CON" | "AUX" | "NUL" | "PRN")
        && !((base.starts_with("COM") || base.starts_with("LPT"))
            && base.len() == 4
            && base.as_bytes()[3].is_ascii_digit())
}
impl Params {
    // Missing distances are meaningful only for LOD0. Check the raw
    // fields before deserialization can supply either distance as zero.
    pub(crate) fn require_projection(raw: &Value) -> Result<()> {
        if raw["mode"] != "lod0" {
            for key in ["front_m", "rear_m"] {
                if raw.get(key).is_none() {
                    return Err(
                        invalid("INVALID_PARAMS", "Projection needs front_m and rear_m")
                            .at(&format!("params.{key}")),
                    );
                }
            }
        }
        Ok(())
    }

    pub(crate) fn adjusts_normals(&self) -> bool {
        self.relief_bands.iter().any(|band| band.strength != 1.)
    }

    pub(crate) fn report_bands(&self, result: &mut Value) {
        if !self.relief_bands.is_empty() {
            result["relief_bands"] = json!(self.relief_bands);
        }
    }

    pub fn layouts(&self) -> Result<Vec<Layout>> {
        use Source::*;
        if !matches!(self.bit_depth, 8 | 16) {
            return Err(
                invalid("INVALID_BIT_DEPTH", "Use 8 or 16 bits per PNG channel")
                    .at("params.bit_depth"),
            );
        }
        let selected: BTreeSet<_> = self.maps.iter().copied().collect();
        if !self.relief_bands.is_empty()
            && (self.relief_bands.len() > 16
                || !(selected.contains(&Map::NormalTs) || selected.contains(&Map::NormalOs))
                || self.relief_bands.iter().enumerate().any(|(i, b)| {
                    !b.valid() || self.relief_bands[..i].iter().any(|a| b.overlaps(a))
                }))
        {
            return Err(invalid("INVALID_RELIEF",
                "Select a normal map and at most 16 disjoint width/height ranges with increasing nonnegative bounds in meters and strength 0..16")
                .at("params.relief_bands"));
        }
        let valid = |v: f32| v > 0. && v <= 10000.;
        if selected.len() != self.maps.len()
            || selected.is_empty()
            || self.resolution_px.iter().any(|n| !(1..=4096).contains(n))
            || !matches!(self.normal_y.as_str(), "+Y" | "-Y")
            || self.padding_px > 64
            || !(1..=8).contains(&self.samples_per_axis)
            || (self.front_m + self.rear_m > 0.) != (self.mode == BakeMode::HighToLow)
            || [self.front_m, self.rear_m]
                .iter()
                .any(|v| !(0.0..=10000.).contains(v))
            || self.ao_rays.is_some_and(|v| !(1..=4096).contains(&v))
            || self.ao_distance_m.is_some_and(|v| !valid(v) || v <= BIAS)
            || [self.curvature_radius_m, self.thickness_range_m]
                .iter()
                .flatten()
                .any(|&v| !valid(v))
            || (selected.contains(&Map::Ao)
                && (self.ao_distance_m.is_none() || self.ao_rays.is_none()))
            || (selected.contains(&Map::Thickness) && self.thickness_range_m.is_none())
            || (selected.contains(&Map::Curvature) && self.curvature_radius_m.is_none())
        {
            return Err(invalid(
                "INVALID_PARAMS",
                "Check maps, distances, convention and limits",
            ));
        }
        let layouts = self.outputs.clone().unwrap_or_else(|| {
            self.maps
                .iter()
                .map(|m| {
                    let (name, src) = match m {
                        Map::NormalTs => ("normal_ts", vec![R, G, B]),
                        Map::NormalOs => ("normal_os", vec![OsR, OsG, OsB]),
                        Map::Ao => ("ao", vec![Ao]),
                        Map::Curvature => ("curvature", vec![Curvature]),
                        Map::Thickness => ("thickness", vec![Thickness]),
                    };
                    Layout {
                        file: format!("{name}.png"),
                        channels: src.into_iter().map(Channel::Plain).collect(),
                    }
                })
                .collect()
        });
        let mut names = BTreeSet::new();
        let mut used = BTreeSet::new();
        for out in &layouts {
            if !portable(&out.file)
                || !out.file.ends_with(".png")
                || !names.insert(out.file.to_ascii_lowercase())
                || !matches!(out.channels.len(), 1 | 3 | 4)
            {
                return Err(invalid(
                    "INVALID_LAYOUT",
                    "Use distinct PNG names and 1, 3 or 4 channels",
                ));
            }
            for c in &out.channels {
                let m = match c {
                    Channel::Constant(0 | 1) => continue,
                    Channel::Constant(_) => {
                        return Err(invalid("INVALID_CONSTANT", "Only 0 and 1 are supported"));
                    }
                    Channel::Modified {
                        source: R | G | B | OsR | OsG | OsB,
                        invert: true,
                    } => {
                        return Err(invalid(
                            "NORMAL_INVERT",
                            "Normal components cannot be inverted. normal_y affects normal_ts only.",
                        ));
                    }
                    Channel::Plain(s) | Channel::Modified { source: s, .. } => match s {
                        R | G | B => Map::NormalTs,
                        OsR | OsG | OsB => Map::NormalOs,
                        Ao => Map::Ao,
                        Curvature => Map::Curvature,
                        Thickness => Map::Thickness,
                    },
                };
                used.insert(m);
            }
        }
        if used != selected {
            return Err(invalid(
                "MAP_MISMATCH",
                "Represent all and only selected maps",
            ));
        }
        Ok(layouts)
    }
}
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Inputs {
    pub asset: Option<PathBuf>,
    pub result: Option<PathBuf>,
}
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub interface_version: u32,
    #[schemars(length(min = 1))]
    pub request_id: String,
    pub inputs: Inputs,
    pub params: Value,
    pub output_dir: Option<PathBuf>,
    #[serde(default)]
    pub dry_run: bool,
}
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Asset {
    pub schema_version: u32,
    pub unit: String,
    pub up: String,
    pub forward: String,
    pub handedness: String,
    pub pairs: Vec<Pair>,
}
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Pair {
    pub id: String,
    pub set: String,
    /// Required in high_to_low mode. Omit High and cage fields for lod0.
    pub high: Option<String>,
    pub low: String,
    pub materials: Vec<String>,
    pub uv_channel: String,
    pub cage: Option<String>,
    pub transform: Option<[[f32; 4]; 4]>,
    pub high_sha256: Option<String>,
    pub low_sha256: Option<String>,
    pub cage_sha256: Option<String>,
    pub uv_proof: Option<Proof>,
}
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Proof {
    pub channel: String,
    pub low_sha256: String,
    pub corners: Vec<[f32; 2]>,
}
