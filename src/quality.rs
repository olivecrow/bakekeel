//! Optional sampling policies. Unconfigured jobs keep the original kernels.
use crate::*;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PairMode {
    HighToLow,
    Lod0,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AoScope {
    Scene,
    Pair,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Distribution {
    Cosine,
    Uniform,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Attenuation {
    Linear,
    Quadratic,
    None,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ThicknessMode {
    Metric,
    Hemisphere,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum IdSource {
    Material,
    Pair,
    Mesh,
    Group,
    VertexColor,
}

impl BakeMode {
    pub(crate) fn resolve(self, choice: Option<PairMode>) -> Result<PairMode> {
        match (self, choice) {
            (Self::Mixed, Some(mode)) => Ok(mode),
            (Self::HighToLow, None) => Ok(PairMode::HighToLow),
            (Self::Lod0, None) => Ok(PairMode::Lod0),
            _ => Err(invalid(
                "PAIR_MODE",
                "Only mixed jobs require an explicit high_to_low or lod0 on every pair",
            )
            .at("pairs.mode")),
        }
    }
}

impl Params {
    pub(crate) fn hemisphere(&self) -> bool {
        self.thickness_mode == Some(ThicknessMode::Hemisphere)
    }
    pub(crate) fn custom_visibility(&self) -> bool {
        self.ao_scope.is_some()
            || self.ao_min_m.is_some()
            || self.ao_spread_deg.is_some()
            || self.ao_distribution.is_some()
            || self.ao_attenuation.is_some()
    }
    pub(crate) fn validate_quality(&self) -> Result<()> {
        let bad = |field: &str, msg: &str| invalid("INVALID_QUALITY", msg).at(field);
        let inward = self.thickness_rays.is_some()
            || self.thickness_distribution.is_some()
            || self.thickness_min_m.is_some()
            || self.thickness_spread_deg.is_some();
        if self.backend == Backend::Gpu
            && (self.mode == BakeMode::Mixed
                || self.hemisphere()
                || self.custom_visibility()
                || self.curvature_rays.is_some_and(|n| n != 4))
        {
            return Err(invalid("GPU_QUALITY_UNSUPPORTED","Use CPU for mixed pairs, hemisphere thickness, visibility options or more than four curvature rays").at("params.backend"));
        }
        if self.id_source.is_some() && !self.maps.contains(&Map::Id) {
            return Err(bad("params.id_source", "Select id to specify its source"));
        }
        if self.custom_visibility() && !self.visibility() {
            return Err(bad(
                "params",
                "Visibility options require ao or bent_normal",
            ));
        }
        if self.ao_attenuation.is_some() && !self.maps.contains(&Map::Ao) {
            return Err(bad(
                "params.ao_attenuation",
                "Attenuation is only defined for ao",
            ));
        }
        if self.thickness_mode.is_some() && !self.maps.contains(&Map::Thickness) {
            return Err(bad(
                "params.thickness_mode",
                "Select thickness to specify its mode",
            ));
        }
        if inward && !self.hemisphere() {
            return Err(bad(
                "params.thickness_mode",
                "Set thickness_mode to hemisphere for inward sampling options",
            ));
        }
        if self.hemisphere() && !matches!(self.thickness_rays, Some(2..=4096)) {
            return Err(bad(
                "params.thickness_rays",
                "Hemisphere thickness requires 2..4096 rays",
            ));
        }
        if self
            .curvature_rays
            .is_some_and(|n| !(4..=256).contains(&n) || !self.maps.contains(&Map::Curvature))
        {
            return Err(bad(
                "params.curvature_rays",
                "Select curvature and 4..256 probes",
            ));
        }
        for (field, spread) in [
            ("params.ao_spread_deg", self.ao_spread_deg),
            ("params.thickness_spread_deg", self.thickness_spread_deg),
        ] {
            if spread.is_some_and(|v| !(v > 0. && v <= 180.)) {
                return Err(bad(field, "Full spread must be in (0,180] degrees"));
            }
        }
        for (active, field, min, max) in [
            (
                self.custom_visibility(),
                "params.ao_min_m",
                self.ao_min_m,
                self.ao_distance_m,
            ),
            (
                self.hemisphere(),
                "params.thickness_min_m",
                self.thickness_min_m,
                self.thickness_range_m,
            ),
        ] {
            let min = min.unwrap_or(BIAS);
            if active && !(min > 0. && max.is_some_and(|m| m > min && m <= 10000.)) {
                return Err(bad(field, "Use 0 < minimum < maximum <= 10000 meters"));
            }
        }
        Ok(())
    }

    // JSON may format the same binary32 range with different decimal precision.
    pub(crate) fn matches_quality(&self, actual: &Value) -> bool {
        let Some(expected) = self.quality_report() else {
            return actual.is_null();
        };
        let Some(fields) = actual.as_object() else {
            return false;
        };
        let expected = expected.as_object().unwrap();
        expected.len() == fields.len()
            && expected.iter().all(|(key, v)| {
                let Some(other) = fields.get(key) else {
                    return false;
                };
                if key.ends_with("_m") || key.ends_with("_deg") {
                    v.as_f64().map(|x| x as f32) == other.as_f64().map(|x| x as f32)
                } else {
                    v == other
                }
            })
    }
    pub(crate) fn quality_report(&self) -> Option<Value> {
        let mut q = json!({});
        if self.custom_visibility() {
            q["ao_scope"] = json!(self.ao_scope.unwrap_or(AoScope::Scene));
            q["ao_min_m"] = json!(self.ao_min_m.unwrap_or(BIAS));
            q["ao_spread_deg"] = json!(self.ao_spread_deg.unwrap_or(180.));
            q["ao_distribution"] = json!(self.ao_distribution.unwrap_or(Distribution::Cosine));
            if self.maps.contains(&Map::Ao) {
                q["ao_attenuation"] = json!(self.ao_attenuation.unwrap_or(Attenuation::Linear));
            }
        }
        if let Some(mode) = self.thickness_mode {
            q["thickness_mode"] = json!(mode);
            if self.hemisphere() {
                q["thickness_min_m"] = json!(self.thickness_min_m.unwrap_or(BIAS));
                q["thickness_spread_deg"] = json!(self.thickness_spread_deg.unwrap_or(180.));
                q["thickness_distribution"] =
                    json!(self.thickness_distribution.unwrap_or(Distribution::Cosine));
                q["thickness_rays"] = json!(self.thickness_rays);
            }
        }
        if let Some(n) = self.curvature_rays {
            q["curvature_rays"] = json!(n);
        }
        if let Some(id) = self.id_source {
            q["id_source"] = json!(id);
        }
        if q == json!({}) { None } else { Some(q) }
    }
}
