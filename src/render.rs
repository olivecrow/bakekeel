use crate::image::{Format, Image};
use crate::{
    bvh::{Hit, Mode, Tree},
    mesh::{Face, FaceData, Mesh},
    world::{Neighbours, World},
    *,
};
use glam::{Mat3, Vec2, Vec3};
use rayon::prelude::*;

#[derive(Clone, Copy, Default)]
struct Pixel {
    chart: u32,
    pair: usize,
    normal_ts: Vec3,
    normal_os: Vec3,
    normal_ws: Vec3,
    vertex_rgb: Vec3,
    inward_misses: u32,
    inward_empty: u32,
    bent: Vec3,
    id: Option<(usize, [u8; 3])>,
    position: Vec3,
    height: f32,
    opacity: f32,
    opacity_misses: u32,
    ao: f32,
    curvature: f32,
    thickness: f32,
    covered: u32,
    miss: u32,
    wrong: u32,
    back: u32,
    missing_exit: u32,
}
#[derive(Serialize, Deserialize, Clone, Default, PartialEq, Debug, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Coverage {
    pub covered_pixels: u64,
    pub uncovered_pixels: u64,
    pub covered_samples: u64,
    pub misses: u64,
    /// Intentional empty High samples in an opacity-only projection.
    #[serde(default, skip_serializing_if = "zero")]
    pub opacity_misses: u64,
    pub wrong_hits: u64,
    pub backfaces: u64,
    pub missing_exits: u64,
    #[serde(default, skip_serializing_if = "zero")]
    pub inward_rays: u64,
    #[serde(default, skip_serializing_if = "zero")]
    pub inward_misses: u64,
    #[serde(default, skip_serializing_if = "zero")]
    pub inward_empty_samples: u64,
    /// First sample with no inward hit, in top-left PNG coordinates [x,y].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_inward_empty: Option<[usize; 2]>,
    /// First failed pixel in scan order. Pair index addresses pair_ids.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_failure: Option<FailurePixel>,
}
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(inline)]
pub struct FailurePixel {
    pub x: usize,
    pub y: usize,
    pub pair_index: usize,
    pub reason: String,
}
fn zero(n: &u64) -> bool {
    *n == 0
}
impl Coverage {
    pub fn valid_inward(&self, rays: u32, w: u32, h: u32) -> bool {
        let rays = u64::from(rays);
        self.inward_rays == self.covered_samples * rays
            && self.inward_misses <= self.inward_rays
            && self.inward_empty_samples <= self.covered_samples
            && self.inward_empty_samples * rays <= self.inward_misses
            && self.inward_rays - self.inward_misses
                >= (self.covered_samples - self.inward_empty_samples) * u64::from(rays > 0)
            && (rays > 0 || self.inward_empty_samples == 0)
            && self.first_inward_empty.is_some() == (self.inward_empty_samples > 0)
            && self
                .first_inward_empty
                .is_none_or(|[x, y]| x < w as usize && y < h as usize)
    }
    pub fn passed(&self) -> bool {
        self.covered_pixels > 0
            && self.misses == 0
            && self.wrong_hits == 0
            && self.backfaces == 0
            && self.missing_exits == 0
            && self.first_failure.is_none()
    }
}
// Quantize the vector jointly. Select the closest direction among nearby
// RGB8 triples, keeping decoded length within two percent of unity.
fn encode(n: Vec3) -> Vec3 {
    let scale = Vec3::splat(127.5);
    let base = (n * 127.5 + scale).round();
    let mut best = base;
    let mut score = 0.;
    let axis = if n.x.abs() >= n.y.abs().max(n.z.abs()) {
        0
    } else if n.y.abs() >= n.z.abs() {
        1
    } else {
        2
    };
    for delta in [0., -1., 1., -2., 2.] {
        let v = base[axis] + delta;
        if !(0.0..=255.).contains(&v) {
            continue;
        }
        let b = (n * ((v - 127.5) / n[axis]) + scale)
            .round()
            .clamp(Vec3::ZERO, Vec3::splat(255.));
        let q = b - scale;
        let len = q.length_squared();
        if !(15613.9..=16910.0).contains(&len) {
            continue;
        }
        let dot = q.dot(n);
        let s = dot * dot / len;
        if s > score {
            score = s;
            best = b
        }
    }
    best / 255.
}
fn interpolate([a, b, c]: [Vec3; 3], uv: Vec2) -> Vec3 {
    a + (b - a) * uv.x + (c - a) * uv.y
}
pub(crate) fn directions(p: &Params) -> impl Iterator<Item = Vec3> {
    let count = if p.visibility() {
        p.samples_per_axis.pow(2) * p.ao_rays.unwrap()
    } else {
        0
    };
    cone_samples(count, p.ao_spread_deg, p.ao_distribution)
}

// Stratify the CDF of elevation in the requested solid angle. Keep the
// exact original f32 arithmetic at 180 degrees with cosine sampling.
fn cone_samples(
    count: u32,
    spread: Option<f32>,
    distribution: Option<Distribution>,
) -> impl Iterator<Item = Vec3> {
    let spread = spread.unwrap_or(180.);
    let z_min = if spread == 180. {
        0.
    } else {
        (spread.to_radians() * 0.5).cos()
    };
    (0..count).map(move |i| {
        let h2 = (i as f32 + 0.5) / count as f32;
        let (s, c) = (i as f64 * 2.399963229728653).sin_cos();
        let (z, r) = if distribution == Some(Distribution::Uniform) {
            let z = z_min + (1. - z_min) * h2;
            (z, (1. - z * z).max(0.).sqrt())
        } else {
            let z2 = z_min * z_min + (1. - z_min * z_min) * h2;
            (z2.sqrt(), (1. - z2).max(0.).sqrt())
        };
        Vec3::new(c as f32 * r, s as f32 * r, z)
    })
}
fn visibility(
    ctx: &Context,
    pair: usize,
    h: Hit,
    near: &mut Neighbours,
    sub: usize,
    rotation: usize,
) -> (f32, Vec3) {
    let max = ctx.params.ao_distance_m.unwrap();
    let stride = ctx.params.samples_per_axis.pow(2) as usize;
    let dirs = &ctx.dirs;
    let world = ctx.tracer.cpu();
    let trees = &world.trees;
    let candidates = if ctx.params.ao_scope == Some(AoScope::Pair) {
        std::slice::from_ref(&pair)
    } else {
        near.query(world, h.point, max)
    };
    let single = (candidates == [pair]).then(|| trees[pair].local_cone(h));
    let fraction = match single {
        Some(cone) => cone.occluding_fraction(h.normal),
        None => candidates
            .iter()
            .map(|&i| trees[i].cone().occluding_fraction(h.normal))
            .fold(0., f32::max),
    };
    let count = if ctx.custom_visibility {
        dirs.len()
    } else {
        ((dirs.len() as f32 * fraction).ceil() as usize).min(dirs.len())
    };
    if !ctx.bent && count <= sub {
        return (1., Vec3::ZERO);
    }
    let (u, v) = h.normal.any_orthonormal_pair();
    let (u, v) = match rotation {
        0 => (u, v),
        1 => (-u, -v),
        2 => (v, -u),
        _ => (-v, u),
    };
    let mut sum = 0.;
    if ctx.bent || ctx.custom_visibility {
        let min = ctx.params.ao_min_m.unwrap_or(BIAS);
        let falloff = ctx.params.ao_attenuation.unwrap_or(Attenuation::Linear);
        // Rays beyond the conservative cone are also visible. Count those
        // directions even though AO can skip their zero occlusion term.
        let mut visible = Vec3::ZERO;
        for i in (sub..dirs.len()).step_by(stride) {
            let local = dirs[i];
            let d = u * local.x + v * local.y + h.normal * local.z;
            let mut nearest = max;
            if i < count {
                for &id in candidates {
                    let tree = &trees[id];
                    if !single.unwrap_or_else(|| tree.cone()).clear(d) {
                        nearest = tree.distance(h.point, d, min, nearest);
                    }
                }
            }
            if nearest == max {
                visible += d;
            } else {
                let weight = max - nearest;
                sum += match falloff {
                    Attenuation::Linear => weight,
                    Attenuation::None => max - min,
                    Attenuation::Quadratic => weight * (weight / (max - min)),
                };
            }
        }
        return (
            1. - sum / ((max - min) * (dirs.len() / stride) as f32),
            visible,
        );
    }
    if let Some(cone) = single {
        let tree = &trees[pair];
        for &local in dirs[..count].iter().skip(sub).step_by(stride) {
            let d = u * local.x + v * local.y + h.normal * local.z;
            if !cone.clear(d) {
                sum += max - tree.distance(h.point, d, BIAS, max);
            }
        }
        return (
            1. - sum / ((max - BIAS) * (dirs.len() / stride) as f32),
            Vec3::ZERO,
        );
    }
    for &local in dirs[..count].iter().skip(sub).step_by(stride) {
        let d = u * local.x + v * local.y + h.normal * local.z;
        let mut nearest = max;
        for &i in candidates {
            let tree = &trees[i];
            if !tree.cone().clear(d) {
                nearest = tree.distance(h.point, d, BIAS, nearest);
            }
        }
        sum += max - nearest;
    }
    (
        1. - sum / ((max - BIAS) * (dirs.len() / stride) as f32),
        Vec3::ZERO,
    )
}
fn curvature(tree: &Tree, h: Hit, r: f32, ring: &[Vec2]) -> f32 {
    let (u, v) = h.normal.any_orthonormal_pair();
    let mut sum = 0.;
    if !ring.is_empty() {
        for q in ring {
            let dir = u * q.x + v * q.y;
            if let Some(x) = tree.trace(
                h.point + (h.normal + dir) * r,
                -h.normal,
                0.,
                2. * r,
                Mode::Secondary,
            ) {
                sum += (x.normal - h.normal).dot(dir);
            }
        }
        return 0.5 + sum * (0.5 / ring.len() as f32);
    }
    for dir in [u, v, -u, -v] {
        let origin = h.point + (h.normal + dir) * r;
        if let Some(x) = tree.trace(origin, -h.normal, 0., 2. * r, Mode::Secondary) {
            sum += (x.normal - h.normal).dot(dir)
        }
    }
    0.5 + sum * 0.125
}
struct RasterFace<'a> {
    face: &'a Face,
    chart: u32,
    bounds: [usize; 4],
    pair: usize,
    origin: Vec2,
    du: Vec2,
    dv: Vec2,
}
impl RasterFace<'_> {
    // Bound the same three barycentric tests used by the rasterizer over
    // an entire tile. Leave extra slack for single-precision edge roundoff.
    fn intersects_tile(&self, tx: usize, ty: usize, height: usize) -> bool {
        let from =
            Vec2::new((tx * TILE) as f32, height as f32 - ((ty + 1) * TILE) as f32) - self.origin;
        let to = from + Vec2::splat(TILE as f32);
        let range = |d: Vec2| {
            let a = d * from;
            let b = d * to;
            let slack = (a.abs() + b.abs()).element_sum() * 2e-6 + 1e-5;
            (
                a.min(b).element_sum() - slack,
                a.max(b).element_sum() + slack,
            )
        };
        let (u0, u1) = range(self.du);
        let (v0, v1) = range(self.dv);
        u1 >= 0. && v1 >= 0. && u0 + v0 <= 1.
    }
}
pub(crate) enum Tracer<'a> {
    Cpu(World<'a>),
    #[cfg(bake_gpu)]
    Gpu(gpu::Session),
}

impl Tracer<'_> {
    fn cpu(&self) -> &World<'_> {
        match self {
            Self::Cpu(world) => world,
            #[cfg(bake_gpu)]
            Self::Gpu(_) => unreachable!("only CPU tiles trace through the host hierarchy"),
        }
    }
}

struct Context<'a> {
    tracer: &'a Tracer<'a>,
    params: &'a Params,
    dirs: Vec<Vec3>,
    custom_visibility: bool,
    inward: Vec<Vec3>,
    ring: Vec<Vec2>,
    tangent: bool,
    bent: bool,
    id: bool,
    position: Option<[Vec3; 2]>,
    projection_mask: bool,
    normal_to_object: &'a [Mat3],
    curvature: bool,
    thickness: bool,
}
impl Context<'_> {
    fn shade(
        &self,
        pixel: &mut Pixel,
        r: &RasterFace,
        b: Vec2,
        sub: usize,
        rotation: usize,
        near: &mut Neighbours,
    ) {
        let f = r.face;
        let p = self.params;
        let pos = interpolate(f.p, b);
        let n = interpolate(f.n, b).normalize();
        pixel.covered += 1;
        pixel.chart = r.chart;
        pixel.pair = r.pair;
        let world = self.tracer.cpu();
        let h = if f.direct {
            let mut h = Hit::on_surface(pos, n, f.component);
            h.attributes = f.attributes;
            h.index = f.index as usize;
            h.uv = b;
            if let FaceData::Relief(normals) = f.aux {
                h.mapped = interpolate(normals, b).normalize();
            }
            h
        } else {
            let (start, d, len) = if let FaceData::Cage(c) = f.aux {
                let a = interpolate(c, b);
                let ray = pos - a;
                (a, ray.normalize(), ray.length() + p.rear_m)
            } else {
                (pos + n * p.front_m, -n, p.front_m + p.rear_m)
            };
            let Some(h) = world.trees[r.pair].trace(start, d, 0., len, Mode::Primary) else {
                if world.trees.iter().enumerate().any(|(i, t)| {
                    i != r.pair && t.trace(start, d, 0., len, Mode::Secondary).is_some()
                }) {
                    pixel.wrong += 1
                } else if self.projection_mask && p.maps.len() == 1 {
                    pixel.opacity_misses += 1
                } else {
                    pixel.miss += 1
                }
                return;
            };
            if h.back {
                pixel.back += 1;
                return;
            }
            h
        };
        let tangent = |v: Vec3| {
            let t = interpolate(f.tangent.map(|v| v.truncate()), b);
            let t = (t - n * t.dot(n)).normalize();
            let bitangent = n.cross(t) * f.tangent[0].w;
            Vec3::new(t.dot(v), bitangent.dot(v), n.dot(v))
        };
        if self.tangent {
            pixel.normal_ts += if f.direct && h.mapped == n {
                Vec3::Z
            } else {
                tangent(h.mapped)
            };
        }
        pixel.normal_ws += h.mapped;
        if let Some([lo, hi]) = self.position {
            let extent = hi - lo;
            let flat = extent.cmpeq(Vec3::ZERO);
            let normalized = (pos - lo) / Vec3::select(flat, Vec3::ONE, extent);
            pixel.position += Vec3::select(flat, Vec3::splat(0.5), normalized);
        }
        if let Some(range) = p.height_range_m {
            let signed = (h.point - pos).dot(n);
            pixel.height += 0.5 + 0.5 * (signed / range).clamp(-1., 1.);
        }
        if p.id_source == Some(IdSource::VertexColor) {
            pixel.vertex_rgb += world.trees[r.pair].vertex_color(h);
        } else if self.id {
            // Choose the closest covered subpixel to the center. Break ties
            // in sample order so categorical colors never mix at boundaries.
            let s = p.samples_per_axis as usize;
            let delta = |x: usize| (2 * x + 1).abs_diff(s).pow(2);
            let rank = (delta(sub % s) + delta(sub / s)) * s * s + sub;
            if pixel.id.is_none_or(|(best, _)| rank < best) {
                pixel.id = Some((rank, h.attributes.id));
            }
        }
        pixel.opacity += if self.projection_mask {
            1.
        } else {
            h.attributes.opacity
        };
        // Convert each hit before averaging. Non-uniform transforms change
        // vector length, so normalize each sample in its own object frame.
        if let Some(&m) = self.normal_to_object.get(r.pair) {
            pixel.normal_os += if m == Mat3::IDENTITY {
                h.mapped
            } else {
                (m * h.mapped).normalize()
            };
        }
        if !self.dirs.is_empty() {
            let (ao, visible) = visibility(self, r.pair, h, near, sub, rotation);
            pixel.ao += ao;
            if self.bent {
                pixel.bent += if p.bent_space == Some(BentSpace::Tangent) {
                    tangent(visible)
                } else {
                    visible
                };
            }
        }
        if self.curvature {
            pixel.curvature += curvature(
                &world.trees[r.pair],
                h,
                p.curvature_radius_m.unwrap(),
                &self.ring,
            )
        }
        if !self.inward.is_empty() {
            // Only back-facing exits in this pair contribute. Zero evidence
            // on a sheet stays distinguishable from a measured distance.
            let tree = &world.trees[r.pair];
            let min = p.thickness_min_m.unwrap_or(BIAS);
            let max = p.thickness_range_m.unwrap();
            let (u, v) = (-h.normal).any_orthonormal_pair();
            let mut hits = 0;
            let mut sum = 0.;
            for local in self
                .inward
                .iter()
                .skip(sub)
                .step_by(p.samples_per_axis.pow(2) as usize)
            {
                let d = u * local.x + v * local.y - h.normal * local.z;
                if let Some(t) = tree.inward_distance(h.point, d, min, max) {
                    hits += 1;
                    sum += (t - min) / (max - min);
                }
            }
            let rays = p.thickness_rays.unwrap();
            pixel.inward_misses += rays - hits;
            pixel.inward_empty += u32::from(hits == 0);
            pixel.thickness += sum / rays as f32;
        } else if self.thickness {
            match world.trees[r.pair].trace(
                h.point,
                -h.normal,
                0.,
                f32::INFINITY,
                Mode::Exit(h.group),
            ) {
                Some(x) => pixel.thickness += (x.distance / p.thickness_range_m.unwrap()).min(1.),
                None => pixel.missing_exit += 1,
            }
        }
    }
}

// Bands bound the lifetime of full-precision AO and chart IDs. Smaller tiles
// within each band are independent work units, even for a single large chart.
const TILE: usize = 16;
const BAND: usize = 256;

#[derive(Clone, Copy, Default)]
struct AoSample {
    value: f32,
    chart: u32,
}

struct Tile<'a> {
    x: usize,
    y: usize,
    rows: [&'a mut [u8]; TILE],
    samples: [&'a mut [AoSample]; TILE],
    faces: &'a [usize],
}

impl Coverage {
    fn add(&mut self, partial: Self) {
        self.covered_pixels += partial.covered_pixels;
        self.covered_samples += partial.covered_samples;
        self.misses += partial.misses;
        self.opacity_misses += partial.opacity_misses;
        self.wrong_hits += partial.wrong_hits;
        self.backfaces += partial.backfaces;
        self.missing_exits += partial.missing_exits;
        self.inward_rays += partial.inward_rays;
        self.inward_misses += partial.inward_misses;
        self.inward_empty_samples += partial.inward_empty_samples;
        if let Some([x, y]) = partial.first_inward_empty
            && self.first_inward_empty.is_none_or(|[a, b]| (y, x) < (b, a))
        {
            self.first_inward_empty = Some([x, y]);
        }
        if let Some(f) = partial.first_failure
            && self
                .first_failure
                .as_ref()
                .is_none_or(|a| (f.y, f.x) < (a.y, a.x))
        {
            self.first_failure = Some(f);
        }
    }
}

impl Context<'_> {
    // Both backends use the same normal quantizer, chart filter and coverage accounting.
    fn store_row(
        &self,
        (row, x0, y): (&mut [u8], usize, usize),
        samples: &mut [AoSample],
        pixels: impl Iterator<Item = Pixel>,
        fmt: Format,
        seen: &[AtomicBool],
        counts: &mut Coverage,
    ) -> Result<()> {
        for (dx, (dst, p)) in row.chunks_exact_mut(fmt.stride).zip(pixels).enumerate() {
            if p.covered == 0 {
                continue;
            }
            dst[0] = 1;
            counts.covered_pixels += 1;
            counts.covered_samples += p.covered as u64;
            counts.misses += p.miss as u64;
            counts.opacity_misses += p.opacity_misses as u64;
            counts.wrong_hits += p.wrong as u64;
            counts.backfaces += p.back as u64;
            counts.missing_exits += p.missing_exit as u64;
            let x = x0 + dx;
            if let Some(rays) = self.params.thickness_rays {
                counts.inward_rays += rays as u64 * p.covered as u64;
                counts.inward_misses += p.inward_misses as u64;
                counts.inward_empty_samples += p.inward_empty as u64;
                if p.inward_empty > 0 {
                    counts.first_inward_empty.get_or_insert([x, y]);
                }
            }
            if counts.first_failure.is_none() && p.miss + p.wrong + p.back + p.missing_exit > 0 {
                let reason = if p.miss > 0 {
                    "miss"
                } else if p.wrong > 0 {
                    "wrong_hit"
                } else if p.back > 0 {
                    "backface"
                } else {
                    "missing_exit"
                };
                counts.first_failure = Some(FailurePixel {
                    x,
                    y,
                    pair_index: p.pair,
                    reason: reason.into(),
                });
            }
            if p.opacity_misses < p.covered && !seen[p.pair].load(Ordering::Relaxed) {
                seen[p.pair].store(true, Ordering::Relaxed);
            }
            let n = p.covered as f32;
            let mut store_normal = |sum: Vec3, offset, flip_y| -> Result<()> {
                let Some(mut v) = sum.try_normalize() else {
                    if p.miss + p.wrong + p.back != 0 {
                        return Ok(()); // Report the projection failure through coverage.
                    }
                    return Err(reject("NORMAL", "Undefined filtered normal"));
                };
                if flip_y {
                    v.y = -v.y;
                }
                let v = if fmt.step == 1 {
                    encode(v)
                } else {
                    v * 0.5 + Vec3::splat(0.5)
                };
                for (i, c) in v.to_array().into_iter().enumerate() {
                    fmt.write(dst, offset + i * fmt.step, c);
                }
                Ok(())
            };
            if fmt.normal_ts != 0 {
                store_normal(p.normal_ts, fmt.normal_ts, self.params.normal_y == "-Y")?;
            }
            if fmt.normal_os != 0 {
                store_normal(p.normal_os, fmt.normal_os, false)?;
            }
            if fmt.normal_ws != 0 {
                store_normal(p.normal_ws, fmt.normal_ws, false)?;
            }
            if fmt.bent_normal != 0 {
                if p.bent == Vec3::ZERO && p.miss + p.wrong + p.back == 0 {
                    return Err(reject(
                        "NO_VISIBLE_DIRECTION",
                        format!(
                            "Pair index {} pixel ({x},{y}) has no visible direction. Check bent_normal radius and rays",
                            p.pair
                        ),
                    ));
                }
                store_normal(
                    p.bent,
                    fmt.bent_normal,
                    self.params.bent_space == Some(BentSpace::Tangent)
                        && self.params.normal_y == "-Y",
                )?;
            }
            if self.params.id_source == Some(IdSource::VertexColor) {
                for (i, c) in (p.vertex_rgb / n).to_array().into_iter().enumerate() {
                    fmt.write(dst, fmt.id + i * fmt.step, c);
                }
            } else if let Some((_, id)) = p.id {
                for (i, x) in id.into_iter().enumerate() {
                    fmt.write(dst, fmt.id + i * fmt.step, x as f32 / 255.);
                }
            }
            if fmt.position != 0 {
                for (i, x) in (p.position / n).to_array().into_iter().enumerate() {
                    fmt.write(dst, fmt.position + i * fmt.step, x);
                }
            }
            if fmt.height != 0 {
                fmt.write(dst, fmt.height, p.height / n);
            }
            if fmt.opacity != 0 {
                fmt.write(dst, fmt.opacity, p.opacity / n);
            }
            if fmt.ao != 0 {
                if samples.is_empty() {
                    fmt.write(dst, fmt.ao, p.ao / n);
                } else {
                    samples[dx] = AoSample {
                        value: p.ao / n,
                        chart: p.chart,
                    };
                }
            }
            if self.curvature {
                fmt.write(dst, fmt.curvature, p.curvature / n);
            }
            if self.thickness {
                fmt.write(dst, fmt.thickness, p.thickness / n);
            }
        }
        Ok(())
    }

    #[cfg(bake_gpu)]
    fn download(
        &self,
        tile: &mut Tile<'_>,
        raster: &[RasterFace<'_>],
        fmt: Format,
        seen: &[AtomicBool],
        band: gpu::Band<'_>,
        y0: usize,
    ) -> Result<Coverage> {
        let mut counts = Coverage::default();
        let w = self.params.resolution_px[0] as usize;
        let max = self.params.samples_per_axis.pow(2);
        for (dy, row) in tile.rows.iter_mut().enumerate() {
            if row.is_empty() {
                break;
            }
            let from = (tile.y + dy - y0) * w + tile.x;
            let mut pixels = [Pixel::default(); TILE];
            for (dx, p) in pixels[..row.len() / fmt.stride].iter_mut().enumerate() {
                let i = from + dx;
                let [id, count, errors] = band.coverage[i];
                let vector = |plane: &[[f32; 3]]| {
                    Vec3::from_array(plane.get(i).copied().unwrap_or_default())
                };
                let normal_ts = vector(band.normal_ts);
                let normal_os = vector(band.normal_os);
                let scalars = vector(band.scalars);
                if count > max
                    || id as usize >= raster.len()
                    || !normal_ts.is_finite()
                    || !normal_os.is_finite()
                    || !scalars.is_finite()
                {
                    return Err(fail(1, "GPU_ERROR", "Invalid GPU pixel"));
                }
                if count == 0 {
                    continue;
                }
                let face = &raster[id as usize];
                *p = Pixel {
                    chart: face.chart,
                    pair: face.pair,
                    normal_ts,
                    normal_os,
                    ao: scalars.x,
                    curvature: scalars.y,
                    thickness: scalars.z,
                    covered: count,
                    miss: errors & 255,
                    wrong: (errors >> 8) & 255,
                    back: (errors >> 16) & 255,
                    missing_exit: errors >> 24,
                    ..Pixel::default()
                };
            }
            self.store_row(
                (row, tile.x, tile.y + dy),
                tile.samples[dy],
                pixels.into_iter(),
                fmt,
                seen,
                &mut counts,
            )?;
        }
        Ok(counts)
    }

    fn tile(
        &self,
        tile: &mut Tile<'_>,
        raster: &[RasterFace],
        fmt: Format,
        seen: &[AtomicBool],
        cancel: &AtomicBool,
    ) -> Result<Coverage> {
        let s = self.params.samples_per_axis as usize;
        let h = self.params.resolution_px[1] as usize;
        let mut counts = Coverage::default();
        let mut near = Neighbours::default();
        for (dy, row) in tile.rows.iter_mut().enumerate() {
            if row.is_empty() {
                break;
            }
            cancelled(cancel)?;
            let y = tile.y + dy;
            let mut pixels = [Pixel::default(); TILE];
            let mut masks = [0u64; TILE];
            for &j in tile.faces {
                let r = &raster[j];
                let [left, top, right, bottom] = r.bounds;
                if y < top || y >= bottom {
                    continue;
                }
                for x in left.max(tile.x)..right.min(tile.x + TILE) {
                    let i = x - tile.x;
                    for k in 0..s * s {
                        let bit = 1u64 << k;
                        if masks[i] & bit != 0 {
                            continue;
                        }
                        let q = Vec2::new(x as f32, (h - 1 - y) as f32)
                            + (Vec2::new((k % s) as f32, (k / s) as f32) + 0.5) / s as f32
                            - r.origin;
                        let b = Vec2::new(q.dot(r.du), q.dot(r.dv));
                        if b.min_element() >= -1e-7 && b.x + b.y <= 1.0000001 {
                            masks[i] |= bit;
                            self.shade(&mut pixels[i], r, b, k, (x % 2) + 2 * (y % 2), &mut near);
                        }
                    }
                }
            }
            self.store_row(
                (row, tile.x, tile.y + dy),
                tile.samples[dy],
                pixels.into_iter(),
                fmt,
                seen,
                &mut counts,
            )?;
        }
        Ok(counts)
    }
}

// Keep the original summation order, including at tile and band boundaries.
// Uncovered pixels and the one-pixel halo have chart zero.
fn filter_ao(
    image: &mut Image,
    raw: &[AoSample],
    start: usize,
    stop: usize,
    first: usize,
    rays: u32,
) {
    let fmt = image.format;
    let pitch = image.width + 2;
    let stride = image.width * fmt.stride;
    let scale = (64. / rays as f32).sqrt().min(2.) * 0.012;
    image.data[start * stride..stop * stride]
        .par_chunks_mut(stride)
        .enumerate()
        .for_each(|(dy, row)| {
            let y = dy + first;
            for (x, dst) in row.chunks_exact_mut(fmt.stride).enumerate() {
                let p = raw[y * pitch + x + 1];
                if p.chart == 0 {
                    continue;
                }
                let mut sum = 0.;
                let mut weight = 0.;
                for v in y - 1..=y + 1 {
                    for u in x..=x + 2 {
                        let q = raw[v * pitch + u];
                        if p.chart != q.chart {
                            continue;
                        }
                        let d = (p.value - q.value) / scale;
                        let k = if u == x + 1 && y == v {
                            3.
                        } else if u == x + 1 || v == y {
                            1.5
                        } else {
                            1.
                        };
                        let a = k / (1. + d * d);
                        sum += a * q.value;
                        weight += a;
                    }
                }
                fmt.write(dst, fmt.ao, sum / weight);
            }
        });
}

pub fn render(
    faces: &mut [(usize, Face)],
    tracer: &Tracer,
    normal_to_object: &[Mat3],
    position_bounds: Option<[[f32; 3]; 2]>,
    params: &Params,
    cancel: &AtomicBool,
) -> Result<Image> {
    let ctx = Context {
        tracer,
        params,
        dirs: match tracer {
            Tracer::Cpu(_) => directions(params).collect(),
            #[cfg(bake_gpu)]
            Tracer::Gpu(_) => Vec::new(), // uploaded once per job
        },
        custom_visibility: params.custom_visibility(),
        inward: cone_samples(
            params.thickness_rays.unwrap_or(0) * params.samples_per_axis.pow(2),
            params.thickness_spread_deg,
            params.thickness_distribution,
        )
        .collect(),
        ring: match params.curvature_rays {
            None | Some(4) => vec![],
            Some(k) => (0..k)
                .map(|i| Vec2::from_angle(std::f32::consts::TAU * i as f32 / k as f32))
                .collect(),
        },
        tangent: params.maps.contains(&Map::NormalTs),
        bent: params.maps.contains(&Map::BentNormal),
        id: params.maps.contains(&Map::Id),
        position: position_bounds.map(|bounds| bounds.map(Vec3::from_array)),
        projection_mask: params.projection_mask(),
        normal_to_object,
        curvature: params.maps.contains(&Map::Curvature),
        thickness: params.maps.contains(&Map::Thickness),
    };
    let [w, h] = params.resolution_px.map(|v| v as usize);
    let columns = w.div_ceil(TILE);
    let mut raster = Vec::with_capacity(faces.len());

    let relief = params.adjusts_normals();
    for part in faces.chunk_by_mut(|a, b| a.0 == b.0) {
        cancelled(cancel)?;
        let pair = part[0].0;
        let chart_base = raster.len() + 1;
        let mut m = Mesh { faces: part };
        if ctx.tangent && (!m.faces[0].1.direct || relief)
            || params.bent_space == Some(BentSpace::Tangent)
        {
            bevy_mikktspace::generate_tangents(&mut m)
                .map_err(|_| reject("TANGENTS", "MikkTSpace failed"))?;
            if m.faces
                .iter()
                .flat_map(|(_, f)| f.tangent)
                .any(|t| !t.is_finite() || t.w.abs() != 1.)
            {
                return Err(reject("TANGENTS", "Undefined MikkTSpace tangent"));
            }
        }
        for (_, face) in m.faces {
            let [a, b, c] = face.uv.map(|v| v * Vec2::new(w as f32, h as f32));
            let det = (b - a).perp_dot(c - a);
            let min = a.min(b).min(c);
            let max = a.max(b).max(c);
            let bounds = [
                min.x as usize,
                h - max.y.ceil() as usize,
                max.x.ceil() as usize,
                h - min.y as usize,
            ];

            raster.push(RasterFace {
                face,
                pair,
                origin: a,
                du: -(c - a).perp() / det,
                dv: (b - a).perp() / det,
                bounds,
                chart: u32::try_from(chart_base + face.group as usize)
                    .map_err(|_| invalid("INVALID_ASSET", "Too many Low faces"))?,
            });
        }
    }
    #[cfg(bake_gpu)]
    let mut device = match tracer {
        Tracer::Cpu(_) => None,
        Tracer::Gpu(session) => {
            let low = raster.iter().map(|r| {
                let f = r.face;
                gpu::Low {
                    p: f.p.map(|v| v.to_array()),
                    n: f.n.map(|v| v.to_array()),
                    t: f.tangent.map(|v| v.truncate().to_array()),
                    aux: match f.aux {
                        FaceData::None => [[0.; 3]; 3],
                        FaceData::Cage(v) | FaceData::Relief(v) => v.map(|x| x.to_array()),
                    },
                    sign: f.tangent[0].w,
                    root: session.root(r.pair),
                    object: match normal_to_object.get(r.pair) {
                        Some(m) if *m != Mat3::IDENTITY => r.pair as u32,
                        _ => u32::MAX,
                    },
                    flags: u32::from(matches!(f.aux, FaceData::Cage(_)))
                        | (u32::from(params.mode == BakeMode::Lod0) << 1)
                        | (u32::from(relief) << 2),
                    component: f.component,
                    origin: r.origin.to_array(),
                    du: r.du.to_array(),
                    dv: r.dv.to_array(),
                    bounds: r.bounds.map(|x| x as u32),
                }
            });
            Some(session.begin_set(raster.len(), low)?)
        }
    };
    let band_height = BAND;
    #[cfg(bake_gpu)]
    let band_height = device.as_ref().map_or(band_height, |d| d.rows);

    let fmt = Format::new(params);
    let stride = fmt.stride * w;
    let mut image = Image {
        data: vec![0; stride * h],
        width: w,
        height: h,
        format: fmt,
        coverage: Coverage::default(),
    };
    let pair_count = raster.iter().map(|r| r.pair + 1).max().unwrap_or_default();
    let seen: Vec<_> = (0..pair_count).map(|_| AtomicBool::new(false)).collect();
    let rays = params.ao_rays.unwrap_or(0);
    let filter = fmt.ao != 0 && rays >= 8;
    let pitch = w + 2;
    let mut ao = if filter {
        vec![AoSample::default(); (band_height.min(h) + 3) * pitch]
    } else {
        vec![]
    };

    let mut bands = (0..h)
        .step_by(band_height)
        .map(|y0| {
            let end = (y0 + band_height).min(h);
            let rows = end - y0;
            let mut bins = vec![vec![]; rows.div_ceil(TILE) * columns];
            for (id, r) in raster.iter().enumerate() {
                let [left, top, right, bottom] = r.bounds;
                if bottom <= y0 || top >= end {
                    continue;
                }
                for ty in top.max(y0) / TILE..bottom.min(end).div_ceil(TILE) {
                    for tx in left / TILE..right.div_ceil(TILE) {
                        if r.intersects_tile(tx, ty, h) {
                            bins[(ty - y0 / TILE) * columns + tx].push(id);
                        }
                    }
                }
            }
            (y0, rows, bins)
        })
        .peekable();
    #[cfg_attr(
        not(bake_gpu),
        expect(
            clippy::while_let_on_iterator,
            reason = "GPU builds look ahead by one band"
        )
    )]
    while let Some((y0, rows, bins)) = bands.next() {
        cancelled(cancel)?;
        let end = y0 + rows;
        #[cfg(bake_gpu)]
        if let Some(gpu) = device.as_mut() {
            // Copy before reusing the output buffer. While the CPU consumes
            // this staging buffer the GPU can trace the following band.
            if y0 == 0 {
                gpu.submit(y0, rows, &bins, cancel)?;
            }
            if bins.iter().any(|b| !b.is_empty()) {
                gpu.copy()?;
            }
            if let Some((start, len, next)) = bands.peek() {
                gpu.submit(*start, *len, next, cancel)?;
            }
        }
        let mut tiles: Vec<_> = bins
            .iter()
            .enumerate()
            .map(|(i, faces)| Tile {
                x: i % columns * TILE,
                y: y0 + i / columns * TILE,
                rows: Default::default(),
                samples: Default::default(),
                faces,
            })
            .collect();
        // Split the destination into disjoint spans, without copying pixel buffers.
        for (dy, row) in image.data[y0 * stride..end * stride]
            .chunks_exact_mut(stride)
            .enumerate()
        {
            let line = &mut tiles[dy / TILE * columns..][..columns];
            for (t, out) in line.iter_mut().zip(row.chunks_mut(fmt.stride * TILE)) {
                if !t.faces.is_empty() {
                    t.rows[dy % TILE] = out;
                }
            }
        }
        if filter {
            ao[2 * pitch..(rows + 3) * pitch].fill(AoSample::default());
            for (dy, row) in ao[2 * pitch..(rows + 2) * pitch]
                .chunks_exact_mut(pitch)
                .enumerate()
            {
                let line = &mut tiles[dy / TILE * columns..][..columns];
                for (t, out) in line.iter_mut().zip(row[1..=w].chunks_mut(TILE)) {
                    if !t.faces.is_empty() {
                        t.samples[dy % TILE] = out;
                    }
                }
            }
        }
        let mut shade = |#[cfg(bake_gpu)] values: Option<gpu::Band<'_>>| {
            tiles
                .par_iter_mut()
                .filter(|t| !t.faces.is_empty())
                .map(|t| {
                    #[cfg(bake_gpu)]
                    if let Some(raw) = values {
                        cancelled(cancel)?;
                        return ctx.download(t, &raster, fmt, &seen, raw, y0);
                    }
                    ctx.tile(t, &raster, fmt, &seen, cancel)
                })
                .try_reduce(Coverage::default, |mut a, b| {
                    a.add(b);
                    Ok(a)
                })
        };
        #[cfg(bake_gpu)]
        let partial = match &mut device {
            Some(gpu) if bins.iter().any(|bin| !bin.is_empty()) => {
                gpu.read(w * rows, |raw| shade(Some(raw)))?
            }
            Some(_) => Coverage::default(),
            None => shade(None)?,
        };
        #[cfg(not(bake_gpu))]
        let partial = shade()?;
        image.coverage.add(partial);
        if filter {
            // Defer the last row until its lower neighbour is available.
            let from = y0.saturating_sub(1);
            let stop = if end == h { end } else { end - 1 };
            filter_ao(
                &mut image,
                &ao,
                from,
                stop,
                if y0 == 0 { 2 } else { 1 },
                rays,
            );
            if end < h {
                ao.copy_within(rows * pitch..(rows + 2) * pitch, 0);
            }
        }
    }
    if let Some((id, _)) = faces
        .iter()
        .find(|(id, _)| !seen[*id].load(Ordering::Relaxed))
    {
        return Err(reject(
            "NO_SAMPLES",
            format!(
                "Pair index {id} covers no texel samples or has no High hits for the projection mask"
            ),
        ));
    }
    image.coverage.uncovered_pixels = (w * h) as u64 - image.coverage.covered_pixels;
    if image.coverage.passed() {
        image.dilate(params.padding_px as usize, cancel)?;
    }
    Ok(image)
}
