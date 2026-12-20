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
    NormalWs,
    Id,
    Position,
    Height,
    BentNormal,
    Opacity,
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
    #[serde(rename = "normal_ws.r")]
    WsR,
    #[serde(rename = "normal_ws.g")]
    WsG,
    #[serde(rename = "normal_ws.b")]
    WsB,
    #[serde(rename = "id.r")]
    IdR,
    #[serde(rename = "id.g")]
    IdG,
    #[serde(rename = "id.b")]
    IdB,
    #[serde(rename = "position.r")]
    PositionR,
    #[serde(rename = "position.g")]
    PositionG,
    #[serde(rename = "position.b")]
    PositionB,
    #[serde(rename = "height")]
    Height,
    #[serde(rename = "bent_normal.r")]
    BentR,
    #[serde(rename = "bent_normal.g")]
    BentG,
    #[serde(rename = "bent_normal.b")]
    BentB,
    #[serde(rename = "opacity")]
    Opacity,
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
    Mixed,
}

impl Map {
    pub(crate) const GPU: [Self; 5] = [
        Self::NormalTs,
        Self::NormalOs,
        Self::Ao,
        Self::Curvature,
        Self::Thickness,
    ];
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum OpacitySource {
    Material,
    Projection,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum BentSpace {
    World,
    Tangent,
}

/// Supplied data for a source material slot. No MTL or texture evaluation.
#[derive(Clone, Copy, Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SourceAttributes {
    /// Linear categorical RGB bytes.
    pub id: Option<[u8; 3]>,
    /// Linear opacity. Zero is fully transparent.
    #[schemars(range(min = 0, max = 1))]
    pub opacity: Option<f32>,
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
    /// high_to_low projects a High mesh. lod0 uses the UV-mapped Low directly. mixed requires both pair modes.
    #[serde(default)]
    pub mode: BakeMode,
    /// Defaults to CPU. GPU jobs prefer DXR for AO and use D3D11 otherwise.
    #[serde(default)]
    pub backend: Backend,
    /// CPU supports every map. GPU supports normal_ts, normal_os, ao, curvature and thickness.
    #[schemars(length(min = 1, max = 11))]
    pub maps: Vec<Map>,
    /// Occluders for both AO and bent normals. Default scene.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ao_scope: Option<AoScope>,
    /// Minimum visibility distance in meters, above zero and below ao_distance_m.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(max = 10000))]
    pub ao_min_m: Option<f32>,
    /// Full cone angle in degrees. Default 180.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(max = 180))]
    pub ao_spread_deg: Option<f32>,
    /// Cosine (default) or uniform solid angle.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ao_distribution: Option<Distribution>,
    /// Linear (default), quadratic or none. AO only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ao_attenuation: Option<Attenuation>,
    /// Metric exit (default) or inward hemisphere signal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thickness_mode: Option<ThicknessMode>,
    /// Hemisphere only. Positive bias in meters below thickness_range_m.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(max = 10000))]
    pub thickness_min_m: Option<f32>,
    /// Required for hemisphere. Rays per sample.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 2, max = 4096))]
    pub thickness_rays: Option<u32>,
    /// Hemisphere only. Full cone angle in degrees. Default 180.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(max = 180))]
    pub thickness_spread_deg: Option<f32>,
    /// Hemisphere only. Default cosine.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thickness_distribution: Option<Distribution>,
    /// Evenly spaced ring probes. Default 4.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 4, max = 256))]
    pub curvature_rays: Option<u32>,
    /// Material (default), pair, OBJ object, OBJ group or linear vertex RGB.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id_source: Option<IdSource>,
    /// Symmetric signed distance in meters for height, positive along the Low normal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(max = 10000))]
    pub height_range_m: Option<f32>,
    /// Material uses the source slot opacity (default). Projection uses High hit coverage.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opacity_source: Option<OpacitySource>,
    /// World (default) or Low tangent space for bent_normal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bent_space: Option<BentSpace>,
    /// Disjoint width and height ranges for normal_ts, normal_os and normal_ws.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(length(max = 16))]
    pub relief_bands: Vec<ReliefBand>,
    /// Unsigned linear PNG bits per channel for all selected maps. Defaults to 8.
    #[serde(default = "default_bit_depth")]
    pub bit_depth: u8,
    /// Width and height, 1..4096 each.
    pub resolution_px: [u32; 2],
    /// +Y or -Y for tangent-space normals only.
    #[serde(default = "default_y")]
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
    /// Required for ao or bent_normal, in meters, greater than ao_min_m (default 0.00001).
    #[schemars(range(max = 10000))]
    pub ao_distance_m: Option<f32>,
    #[schemars(range(min = 1, max = 4096))]
    pub ao_rays: Option<u32>,
    /// Positive radius in meters for curvature.
    #[schemars(range(max = 10000))]
    pub curvature_radius_m: Option<f32>,
    /// White point for metric thickness or maximum search distance for hemisphere, in meters.
    #[schemars(range(max = 10000))]
    pub thickness_range_m: Option<f32>,
    /// Defaults to a separate PNG for every selected map.
    pub outputs: Option<Vec<Layout>>,
}

fn default_y() -> String {
    "+Y".into()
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
        if raw.get("normal_y").is_none()
            && (raw["bent_space"] == "tangent"
                || raw["maps"]
                    .as_array()
                    .is_some_and(|a| a.iter().any(|m| m == "normal_ts")))
        {
            return Err(invalid(
                "MISSING_FIELD",
                "Tangent outputs require an explicit +Y or -Y",
            )
            .at("params.normal_y"));
        }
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

    pub(crate) fn effective_bent_space(&self) -> Option<BentSpace> {
        self.maps
            .contains(&Map::BentNormal)
            .then_some(self.bent_space.unwrap_or(BentSpace::World))
    }

    pub(crate) fn effective_opacity(&self) -> Option<OpacitySource> {
        self.maps
            .contains(&Map::Opacity)
            .then_some(self.opacity_source.unwrap_or(OpacitySource::Material))
    }

    pub(crate) fn report_settings(&self, result: &mut Value) {
        if let Some(q) = self.quality_report() {
            result["quality"] = q;
        }
        if let Some(range) = self.height_range_m {
            result["height_range_m"] = json!(range);
        }
        if let Some(space) = self.effective_bent_space() {
            result["bent_space"] = json!(space);
        }
        if let Some(source) = self.effective_opacity() {
            result["opacity_source"] = json!(source);
        }
        if !self.relief_bands.is_empty() {
            result["relief_bands"] = json!(self.relief_bands);
        }
    }

    pub(crate) fn projection_mask(&self) -> bool {
        self.opacity_source == Some(OpacitySource::Projection)
    }

    pub(crate) fn visibility(&self) -> bool {
        self.maps.contains(&Map::Ao) || self.maps.contains(&Map::BentNormal)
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
        if self.backend == Backend::Gpu && selected.iter().any(|m| !Map::GPU.contains(m)) {
            return Err(invalid(
                "GPU_MAP_UNSUPPORTED",
                "Use backend cpu for normal_ws, id, position, height, bent_normal or opacity",
            )
            .at("params.backend"));
        }
        self.validate_quality()?;
        if self.mode != BakeMode::HighToLow && selected.contains(&Map::Height) {
            return Err(invalid(
                "HEIGHT_REQUIRES_HIGH",
                "Signed displacement requires high_to_low for the entire job",
            )
            .at("params.maps"));
        }
        if selected.contains(&Map::Height) != self.height_range_m.is_some()
            || self
                .height_range_m
                .is_some_and(|r| !(r > 0. && r <= 10000.))
        {
            return Err(invalid(
                "HEIGHT_RANGE",
                "For height supply height_range_m in (0,10000]",
            )
            .at("params.height_range_m"));
        }
        if self.opacity_source.is_some() && !selected.contains(&Map::Opacity)
            || self.projection_mask() && self.mode != BakeMode::HighToLow
        {
            return Err(invalid("OPACITY_SOURCE", "Select opacity. Projection requires high_to_low. For lod0 or mixed provide material opacity").at("params.opacity_source"));
        }
        if self.bent_space.is_some() && !selected.contains(&Map::BentNormal) {
            return Err(
                invalid("BENT_SPACE", "Select bent_normal to specify bent_space")
                    .at("params.bent_space"),
            );
        }
        if selected.contains(&Map::BentNormal)
            && (self.ao_rays.is_none() || self.ao_distance_m.is_none())
        {
            return Err(invalid(
                "BENT_SAMPLING",
                "Bent normals require ao_rays and ao_distance_m",
            )
            .at("params"));
        }
        if !self.relief_bands.is_empty()
            && (self.relief_bands.len() > 16
                || !(selected.contains(&Map::NormalTs)
                    || selected.contains(&Map::NormalOs)
                    || selected.contains(&Map::NormalWs))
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
            || (self.front_m + self.rear_m > 0.) != (self.mode != BakeMode::Lod0)
            || [self.front_m, self.rear_m]
                .iter()
                .any(|v| !(0.0..=10000.).contains(v))
            || self.ao_rays.is_some_and(|v| !(1..=4096).contains(&v))
            || self
                .ao_distance_m
                .is_some_and(|v| !valid(v) || v <= self.ao_min_m.unwrap_or(BIAS))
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
                        Map::NormalWs => ("normal_ws", vec![WsR, WsG, WsB]),
                        Map::Id => ("id", vec![IdR, IdG, IdB]),
                        Map::Position => ("position", vec![PositionR, PositionG, PositionB]),
                        Map::Height => ("height", vec![Height]),
                        Map::BentNormal => ("bent_normal", vec![BentR, BentG, BentB]),
                        Map::Opacity => ("opacity", vec![Opacity]),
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
                        source:
                            R | G | B | OsR | OsG | OsB | WsR | WsG | WsB | BentR | BentG | BentB,
                        invert: true,
                    } => {
                        return Err(invalid(
                            "NORMAL_INVERT",
                            "Normal components cannot be inverted. normal_y affects tangent space only.",
                        ));
                    }
                    Channel::Modified {
                        source: IdR | IdG | IdB | PositionR | PositionG | PositionB,
                        invert: true,
                    } => {
                        return Err(invalid("VECTOR_INVERT", "Invert scalar maps only"));
                    }
                    Channel::Plain(s) | Channel::Modified { source: s, .. } => match s {
                        R | G | B => Map::NormalTs,
                        OsR | OsG | OsB => Map::NormalOs,
                        WsR | WsG | WsB => Map::NormalWs,
                        IdR | IdG | IdB => Map::Id,
                        PositionR | PositionG | PositionB => Map::Position,
                        Height => Map::Height,
                        BentR | BentG | BentB => Map::BentNormal,
                        Opacity => Map::Opacity,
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
    /// Required only for mixed jobs. Each pair chooses a concrete mode.
    pub mode: Option<PairMode>,
    /// Omit for unassigned OBJ faces when no material data is sampled.
    #[serde(default)]
    pub materials: Vec<String>,
    /// Optional source data keyed by exact OBJ material name.
    #[serde(default)]
    pub source_attributes: BTreeMap<String, SourceAttributes>,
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
