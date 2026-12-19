use crate::{
    bvh::{Hit, Mode, Tree},
    mesh::{Face, Mesh, Scene},
    *,
};
use glam::{Vec2, Vec3};
use rayon::prelude::*;

#[derive(Clone, Copy, Default)]
struct Pixel {
    chart: (usize, usize),
    n: Vec3,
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
    pub wrong_hits: u64,
    pub backfaces: u64,
    pub missing_exits: u64,
}
impl Coverage {
    pub fn passed(&self) -> bool {
        self.covered_pixels > 0
            && self.misses == 0
            && self.wrong_hits == 0
            && self.backfaces == 0
            && self.missing_exits == 0
    }
}
pub struct Image {
    pixels: Vec<Pixel>,
    pub coverage: Coverage,
}
impl Image {
    pub fn pack(&self, layout: &Layout) -> Vec<u8> {
        let mut data = Vec::with_capacity(self.pixels.len() * layout.channels.len());
        for p in &self.pixels {
            for c in &layout.channels {
                let value = match c {
                    Channel::Constant(v) => *v as f32,
                    Channel::Plain(s) | Channel::Modified { source: s, .. } => match s {
                        Source::R => p.n.x,
                        Source::G => p.n.y,
                        Source::B => p.n.z,
                        Source::Ao => p.ao,
                        Source::Curvature => p.curvature,
                        Source::Thickness => p.thickness,
                    },
                };
                let b = (value.clamp(0., 1.) * 255.).round() as u8;
                data.push(if matches!(c, Channel::Modified { invert: true, .. }) {
                    255 - b
                } else {
                    b
                })
            }
        }
        data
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
fn directions(p: &Params) -> Vec<Vec3> {
    if !p.maps.contains(&Map::Ao) {
        return vec![];
    }
    let count = p.samples_per_axis.pow(2) * p.ao_rays.unwrap();
    (0..count)
        .map(|i| {
            let h2 = (i as f32 + 0.5) / count as f32;
            let (s, c) = (i as f64 * 2.399963229728653).sin_cos();
            let r = (1. - h2).sqrt();
            Vec3::new(c as f32 * r, s as f32 * r, h2.sqrt())
        })
        .collect()
}
fn ao(
    trees: &[Tree],
    h: Hit,
    dirs: &[Vec3],
    max: f32,
    sub: usize,
    stride: usize,
    rotation: usize,
) -> f32 {
    let (u, v) = h.normal.any_orthonormal_pair();
    let (u, v) = match rotation {
        0 => (u, v),
        1 => (-u, -v),
        2 => (v, -u),
        _ => (-v, u),
    };
    let mut sum = 0.;
    let fraction = trees
        .iter()
        .map(|t| t.occluding_fraction(h.normal))
        .fold(0., f32::max);
    let count = ((dirs.len() as f32 * fraction).ceil() as usize).min(dirs.len());
    for &local in dirs[..count].iter().skip(sub).step_by(stride) {
        let d = u * local.x + v * local.y + h.normal * local.z;
        let mut nearest = max;
        for tree in trees {
            if tree.visible_direction(d) {
                continue;
            }
            if let Some(o) = tree.trace(h.point, d, BIAS, nearest, Mode::Secondary) {
                nearest = o.distance
            }
        }
        sum += max - nearest;
    }
    1. - sum / ((max - BIAS) * (dirs.len() / stride) as f32)
}
fn curvature(tree: &Tree, h: Hit, r: f32) -> f32 {
    let (u, v) = h.normal.any_orthonormal_pair();
    let mut sum = 0.;
    for dir in [u, v, -u, -v] {
        let origin = h.point + (h.normal + dir) * r;
        if let Some(x) = tree.trace(origin, -h.normal, 0., 2. * r, Mode::Secondary) {
            sum += (x.normal - h.normal).dot(dir)
        }
    }
    0.5 + sum * 0.125
}
struct RasterFace {
    face: Face,
    pair: usize,
    origin: Vec2,
    du: Vec2,
    dv: Vec2,
}
struct Context<'a> {
    trees: &'a [Tree<'a>],
    params: &'a Params,
    dirs: Vec<Vec3>,
    normal: bool,
    curvature: bool,
    thickness: bool,
}
impl Context<'_> {
    fn shade(&self, pixel: &mut Pixel, r: &RasterFace, b: Vec2, sub: usize, rotation: usize) {
        let f = &r.face;
        let p = self.params;
        let pos = interpolate(f.p, b);
        let n = interpolate(f.n, b).normalize();
        let (start, d, len) = if let Some(c) = f.cage {
            let a = interpolate(c, b);
            let ray = pos - a;
            (a, ray.normalize(), ray.length() + p.rear_m)
        } else {
            (pos + n * p.front_m, -n, p.front_m + p.rear_m)
        };
        pixel.covered += 1;
        pixel.chart = (r.pair, f.group);
        let tree = &self.trees[r.pair];
        let Some(h) = tree.trace(start, d, 0., len, Mode::Primary) else {
            if self
                .trees
                .iter()
                .enumerate()
                .any(|(i, t)| i != r.pair && t.trace(start, d, 0., len, Mode::Secondary).is_some())
            {
                pixel.wrong += 1
            } else {
                pixel.miss += 1
            }
            return;
        };
        if h.back {
            pixel.back += 1;
            return;
        }
        if self.normal {
            let t = interpolate(f.tangent.map(|v| v.truncate()), b);
            let t = (t - n * t.dot(n)).normalize();
            let bitangent = n.cross(t) * f.tangent[0].w;
            pixel.n += Vec3::new(t.dot(h.normal), bitangent.dot(h.normal), n.dot(h.normal));
        }
        if !self.dirs.is_empty() {
            pixel.ao += ao(
                self.trees,
                h,
                &self.dirs,
                p.ao_distance_m.unwrap(),
                sub,
                p.samples_per_axis.pow(2) as usize,
                rotation,
            );
        }
        if self.curvature {
            pixel.curvature += curvature(tree, h, p.curvature_radius_m.unwrap())
        }
        if self.thickness {
            match tree.trace(h.point, -h.normal, 0., f32::INFINITY, Mode::Exit(h.group)) {
                Some(x) => pixel.thickness += (x.distance / p.thickness_range_m.unwrap()).min(1.),
                None => pixel.missing_exit += 1,
            }
        }
    }
}
// Interleave four rotations so adjacent pixels cover different azimuths.
// Combine only samples from the same surface within a narrow AO range.
fn filter_ao(pixels: &mut [Pixel], w: usize, h: usize, rays: u32) {
    if rays < 8 {
        return;
    }
    let scale = (64. / rays as f32).sqrt().min(2.) * 0.012;
    let values: Vec<_> = pixels
        .par_iter()
        .enumerate()
        .map(|(i, p)| {
            if p.covered == 0 {
                return 0.;
            }
            let (x, y) = (i % w, i / w);
            let mut sum = 0.;
            let mut weight = 0.;
            for v in y.saturating_sub(1)..=(y + 1).min(h - 1) {
                for u in x.saturating_sub(1)..=(x + 1).min(w - 1) {
                    let q = &pixels[v * w + u];
                    if q.covered == 0 || p.chart != q.chart {
                        continue;
                    }
                    let d = (p.ao - q.ao) / scale;
                    let k = if u == x && y == v {
                        3.
                    } else if u == x || v == y {
                        1.5
                    } else {
                        1.
                    };
                    let a = k / (1. + d * d);
                    sum += a * q.ao;
                    weight += a;
                }
            }
            sum / weight
        })
        .collect();
    for (p, value) in pixels.iter_mut().zip(values) {
        p.ao = value
    }
}
fn dilate(px: &mut [Pixel], w: usize, h: usize, r: usize) {
    if r == 0 {
        return;
    }
    // Only boundary texels can win the Euclidean nearest-source search.
    let mut distances = vec![u32::MAX; w * h];
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            if px[i].covered == 0 {
                continue;
            }
            if (x == 0 || px[i - 1].covered > 0)
                && (x + 1 == w || px[i + 1].covered > 0)
                && (y == 0 || px[i - w].covered > 0)
                && (y + 1 == h || px[i + w].covered > 0)
            {
                continue;
            }
            for v in y.saturating_sub(r)..=(y + r).min(h - 1) {
                for u in x.saturating_sub(r)..=(x + r).min(w - 1) {
                    let j = v * w + u;
                    let d = (x.abs_diff(u).pow(2) + y.abs_diff(v).pow(2)) as u32;
                    if d <= (r * r) as u32 && px[j].covered == 0 && d < distances[j] {
                        px[j] = Pixel {
                            covered: 0,
                            ..px[i]
                        };
                        distances[j] = d;
                    }
                }
            }
        }
    }
}
pub fn build(scene: &Scene) -> Vec<Tree<'_>> {
    scene.high.par_iter().map(Tree::new).collect()
}
pub fn render(
    faces: &[(usize, Face)],
    trees: &[Tree],
    params: &Params,
    cancel: &AtomicBool,
) -> Result<Image> {
    let ctx = Context {
        trees,
        params,
        dirs: directions(params),
        normal: params.maps.contains(&Map::NormalTs),
        curvature: params.maps.contains(&Map::Curvature),
        thickness: params.maps.contains(&Map::Thickness),
    };
    let [w, h] = params.resolution_px.map(|v| v as usize);
    let mut raster = Vec::new();
    let mut rows = vec![vec![]; h];
    for (pair, _) in trees.iter().enumerate() {
        let mut m = Mesh {
            faces: faces
                .iter()
                .filter(|(id, _)| *id == pair)
                .map(|(_, f)| *f)
                .collect(),
            vertices: 0,
        };
        if m.faces.is_empty() {
            continue;
        }
        if ctx.normal {
            bevy_mikktspace::generate_tangents(&mut m)
                .map_err(|_| reject("TANGENTS", "MikkTSpace failed"))?;
            if m.faces
                .iter()
                .flat_map(|f| f.tangent)
                .any(|t| !t.is_finite() || t.w.abs() != 1.)
            {
                return Err(reject("TANGENTS", "Undefined MikkTSpace tangent"));
            }
        }
        for face in m.faces {
            let [a, b, c] = face.uv.map(|v| v * Vec2::new(w as f32, h as f32));
            let det = (b - a).perp_dot(c - a);
            let min = a.min(b).min(c);
            let max = a.max(b).max(c);
            for row in &mut rows[min.y as usize..max.y.ceil() as usize] {
                row.push((min.x as usize, max.x.ceil() as usize, raster.len()));
            }
            raster.push(RasterFace {
                face,
                pair,
                origin: a,
                du: -(c - a).perp() / det,
                dv: (b - a).perp() / det,
            });
        }
    }
    let mut pixels = vec![Pixel::default(); w * h];
    let s = params.samples_per_axis as usize;
    pixels
        .par_chunks_mut(w)
        .enumerate()
        .try_for_each(|(y, row)| -> Result<()> {
            cancelled(cancel)?;
            let mut masks = vec![0u64; w];
            for &(left, right, j) in &rows[h - 1 - y] {
                let r = &raster[j];
                for x in left..right {
                    for k in 0..s * s {
                        let bit = 1u64 << k;
                        if masks[x] & bit != 0 {
                            continue;
                        }
                        let q = Vec2::new(x as f32, (h - 1 - y) as f32)
                            + (Vec2::new((k % s) as f32, (k / s) as f32) + 0.5) / s as f32
                            - r.origin;
                        let b = Vec2::new(q.dot(r.du), q.dot(r.dv));
                        if b.min_element() >= -1e-7 && b.x + b.y <= 1.0000001 {
                            masks[x] |= bit;
                            ctx.shade(&mut row[x], r, b, k, (x % 2) + 2 * (y % 2));
                        }
                    }
                }
            }
            for p in row {
                if p.covered == 0 {
                    continue;
                }
                let n = p.covered as f32;
                p.ao /= n;
                p.curvature /= n;
                p.thickness /= n;
                if ctx.normal {
                    let mut v = p.n.normalize_or_zero();
                    if v == Vec3::ZERO && p.miss + p.wrong + p.back == 0 {
                        return Err(reject("NORMAL", "Undefined filtered normal"));
                    }
                    if params.normal_y == "-Y" {
                        v.y = -v.y
                    }
                    p.n = encode(v);
                }
            }
            Ok(())
        })?;
    let mut coverage = Coverage::default();
    let mut seen = vec![false; trees.len()];
    for p in &pixels {
        if p.covered == 0 {
            coverage.uncovered_pixels += 1
        } else {
            coverage.covered_pixels += 1;
            seen[p.chart.0] = true
        }
        coverage.covered_samples += p.covered as u64;
        coverage.misses += p.miss as u64;
        coverage.wrong_hits += p.wrong as u64;
        coverage.backfaces += p.back as u64;
        coverage.missing_exits += p.missing_exit as u64;
    }
    if faces.iter().any(|(id, _)| !seen[*id]) {
        return Err(reject("NO_SAMPLES", "A pair covers no texel samples"));
    }
    if coverage.passed() {
        if !ctx.dirs.is_empty() {
            filter_ao(&mut pixels, w, h, params.ao_rays.unwrap())
        }
        dilate(&mut pixels, w, h, params.padding_px as usize)
    }
    Ok(Image { pixels, coverage })
}
