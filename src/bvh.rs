use crate::mesh::IndexedMesh;
use glam::Vec3;
use glam::Vec3A as V;
use rayon::prelude::*;

#[derive(Clone, Copy)]
struct Tri {
    a: V,
    e: V,
    f: V,
    index: usize,
    group: usize,
}
impl Tri {
    fn new(index: usize, mesh: &IndexedMesh) -> Self {
        let face = &mesh.faces[index];
        let [a, b, c] = mesh.points(face).map(V::from);
        let (e, f) = (b - a, c - a);
        Self {
            a,
            e,
            f,
            index,
            group: face.group as usize,
        }
    }
}
#[derive(Clone, Copy)]
struct Node {
    lo: V,
    hi: V,
    start: u32,
    end: u32,
    skip: u32,
    normals: Cone,
}
pub struct Tree<'a> {
    mesh: &'a IndexedMesh,
    tri: Vec<Tri>,
    nodes: Vec<Node>,
    patches: Vec<Patch>,
}
#[derive(Clone, Copy)]
pub struct Hit {
    pub attributes: crate::mesh::Attributes,
    pub index: usize,
    pub uv: glam::Vec2,
    pub distance: f32,
    pub point: Vec3,
    pub normal: Vec3,
    pub mapped: Vec3,
    pub group: usize,
    pub back: bool,
    patch: usize,
}
impl Hit {
    pub fn on_surface(point: Vec3, normal: Vec3, group: u32) -> Self {
        Self {
            point,
            normal,
            attributes: Default::default(),
            index: 0,
            uv: glam::Vec2::ZERO,
            mapped: normal,
            group: group as usize,
            distance: 0.,
            back: false,
            patch: usize::MAX,
        }
    }
}

#[derive(Clone, Copy)]
pub enum Mode {
    Primary,
    Secondary,
    Exit(usize),
    Inward,
}

// Conservative normal bounds for backface rejection. Summarize every
// subtree at build time, including disconnected surfaces and opposing faces.
#[derive(Clone, Copy, Default)]
pub struct Cone {
    axis: Vec3,
    sine: f32,
}
impl Cone {
    fn from_box(lo: V, hi: V) -> Self {
        let axis = (lo + hi).normalize_or_zero();
        let c = (axis * lo).min(axis * hi).element_sum().clamp(0., 1.);
        Self {
            axis: axis.into(),
            sine: (1. - c * c).max(0.).sqrt() + 0.001,
        }
    }
    #[inline]
    pub fn clear(self, dir: Vec3) -> bool {
        self.axis.dot(dir) > self.sine
    }
    // Upper bound for the elevation that can still hit a front face.
    pub fn occluding_fraction(self, n: Vec3) -> f32 {
        let a = self.axis.dot(n).min(1.);
        if a <= self.sine {
            return 1.;
        }
        let bound = a * self.sine + ((1. - a * a) * (1. - self.sine * self.sine)).max(0.).sqrt();
        ((bound + 0.001).powi(2)).min(1.)
    }
}
fn split(nodes: &mut Vec<Node>, tris: &mut [Tri], start: usize) -> (V, V) {
    let mut lo = V::splat(f32::INFINITY);
    let mut hi = -lo;
    for t in tris.iter() {
        lo = lo.min(t.a).min(t.a + t.e).min(t.a + t.f);
        hi = hi.max(t.a).max(t.a + t.e).max(t.a + t.f);
    }
    let id = nodes.len();
    let eps = lo.abs().max(hi.abs()) * 3e-7 + V::splat(1e-9);
    nodes.push(Node {
        lo: lo - eps,
        hi: hi + eps,
        start: start as u32,
        end: (start + tris.len()) as u32,
        skip: 0,
        normals: Cone::default(),
    });
    let (nl, nh) = if tris.len() > 6 {
        let d = hi - lo;
        let axis = if d.x >= d.y && d.x >= d.z {
            0
        } else if d.y >= d.z {
            1
        } else {
            2
        };
        let mid = tris.len() / 2;
        let key = |t: &Tri| 3. * t.a[axis] + t.e[axis] + t.f[axis];
        tris.select_nth_unstable_by(mid, |a, b| {
            key(a).total_cmp(&key(b)).then(a.index.cmp(&b.index))
        });
        let (left, right) = tris.split_at_mut(mid);
        nodes[id].end = start as u32;
        let (a, b) = split(nodes, left, start);
        let (c, d) = split(nodes, right, start + mid);
        (a.min(c), b.max(d))
    } else {
        let mut min = V::ONE;
        let mut max = -V::ONE;
        for t in tris {
            let v = t.e.cross(t.f).normalize_or_zero();
            min = min.min(v);
            max = max.max(v);
        }
        (min, max)
    };
    nodes[id].normals = Cone::from_box(nl, nh);
    nodes[id].skip = nodes.len() as u32;
    (nl, nh)
}
impl<'a> Tree<'a> {
    pub fn new(mesh: &'a IndexedMesh, ao_reach: Option<f32>) -> Self {
        let mut tri: Vec<_> = mesh
            .faces
            .iter()
            .enumerate()
            .map(|(i, _)| Tri::new(i, mesh))
            .collect();
        let mut nodes = Vec::with_capacity(tri.len() / 2 + 1);
        split(&mut nodes, &mut tri, 0);
        let patches = match ao_reach {
            Some(reach) if tri.len() >= 128 && nodes[0].normals.sine < 1. => tri
                .par_chunks(PATCH)
                .map(|chunk| Patch::new(chunk, &nodes, reach))
                .collect(),
            _ => Vec::new(),
        };
        Self {
            mesh,
            tri,
            nodes,
            patches,
        }
    }
    pub fn local_cone(&self, h: Hit) -> Cone {
        let mut cone = self.cone();
        if let Some(p) = self.patches.get(h.patch) {
            let v = V::from(h.point);
            if (p.lo - v).max(v - p.hi).max_element() <= 0. {
                cone.sine = p.sine;
            }
        }
        cone
    }
    pub fn cone(&self) -> Cone {
        self.nodes[0].normals
    }
    pub fn bounds(&self) -> (V, V) {
        (self.nodes[0].lo, self.nodes[0].hi)
    }

    #[inline]
    pub fn vertex_color(&self, h: Hit) -> Vec3 {
        self.mesh.vertex_color(h.index, h.uv)
    }
    pub fn inward_distance(&self, origin: Vec3, dir: Vec3, min: f32, max: f32) -> Option<f32> {
        self.intersection(origin, dir, min, max, Mode::Inward)
            .map(|x| x.3)
    }
    pub fn distance(&self, origin: Vec3, dir: Vec3, min: f32, limit: f32) -> f32 {
        self.intersection(origin, dir, min, limit, Mode::Secondary)
            .map_or(limit, |x| x.3)
    }

    #[inline(always)]
    fn intersection(
        &self,
        origin: Vec3,
        dir: Vec3,
        min: f32,
        limit: f32,
        mode: Mode,
    ) -> Option<(usize, f32, f32, f32, bool)> {
        let o = V::from(origin);
        let d = V::from(dir);
        let inv = d.recip().clamp(V::splat(-1e28), V::splat(1e28));
        let mut best = limit;
        let mut found = None;
        let mut i = 0;
        while i < self.nodes.len() {
            let n = &self.nodes[i];
            let a = (n.lo - o) * inv;
            let b = (n.hi - o) * inv;
            if a.min(b).max_element().max(min) > a.max(b).min_element().min(best)
                || (matches!(mode, Mode::Secondary) && n.normals.clear(dir))
            {
                i = n.skip as usize;
                continue;
            }
            i += 1;
            for id in n.start as usize..n.end as usize {
                let t = &self.tri[id];
                let q = d.cross(t.f);
                let det = t.e.dot(q);
                if det == 0.
                    || match mode {
                        Mode::Secondary => det < 0.,
                        Mode::Inward => det > 0.,
                        Mode::Exit(g) => g != t.group || det > 0.,
                        _ => false,
                    }
                {
                    continue;
                }
                let r = o - t.a;
                let u = r.dot(q) / det;
                if !(-1e-6..=1.000001).contains(&u) {
                    continue;
                }
                let s = r.cross(t.e);
                let v = d.dot(s) / det;
                if v < -1e-6 || u + v > 1.000001 {
                    continue;
                }
                let distance = t.f.dot(s) / det;
                if distance >= min && distance <= best {
                    if det < 0. && matches!(mode, Mode::Primary) {
                        if found.is_none() {
                            found = Some((id, u, v, distance, true))
                        }
                        continue;
                    }
                    best = distance;
                    found = Some((id, u, v, distance, det < 0.));
                }
            }
        }
        found
    }
    #[inline]
    pub fn trace(&self, origin: Vec3, dir: Vec3, min: f32, limit: f32, mode: Mode) -> Option<Hit> {
        self.intersection(origin, dir, min, limit, mode)
            .map(|(j, u, v, distance, back)| {
                let id = self.tri[j].index;
                let f = &self.mesh.faces[id];
                let interpolate =
                    |[a, b, c]: [Vec3; 3]| (a + (b - a) * u + (c - a) * v).normalize();
                let normal = interpolate(f.n);
                let mapped = if matches!(mode, Mode::Primary) && !self.mesh.adjusted.is_empty() {
                    interpolate(self.mesh.adjusted[id])
                } else {
                    normal
                };
                Hit {
                    attributes: f.attributes,
                    index: id,
                    uv: glam::Vec2::new(u, v),
                    point: origin + dir * distance,
                    distance,
                    back,
                    group: f.group as usize,
                    patch: j / PATCH,
                    normal,
                    mapped,
                }
            })
    }
}

// Preserve the CPU's traversal and triangle tie order when flattening the
// separate mesh trees into common GPU buffers.
#[cfg(bake_gpu)]
impl Tree<'_> {
    pub(crate) fn gpu_nodes(
        &self,
        root: u32,
        base: u32,
    ) -> impl ExactSizeIterator<Item = crate::gpu::Node> {
        self.nodes.iter().map(move |n| crate::gpu::Node {
            lo: n.lo.to_array(),
            skip: root + n.skip,
            hi: n.hi.to_array(),
            first: base + n.start,
            end: base + n.end,
            axis: n.normals.axis.to_array(),
            sine: n.normals.sine,
        })
    }
    pub(crate) fn gpu_triangles(&self) -> impl ExactSizeIterator<Item = crate::gpu::Triangle> {
        self.tri.iter().map(|t| crate::gpu::Triangle {
            a: t.a.to_array(),
            group: t.group as u32,
            e: t.e.to_array(),
            f: t.f.to_array(),
        })
    }
    pub(crate) fn gpu_normals(&self, adjusted: bool) -> impl Iterator<Item = [[f32; 3]; 3]> {
        self.tri.iter().map(move |t| {
            let values = if adjusted {
                self.mesh.adjusted[t.index]
            } else {
                self.mesh.faces[t.index].n
            };
            values.map(|n| n.to_array())
        })
    }
    pub(crate) fn gpu_patches(&self) -> impl ExactSizeIterator<Item = crate::gpu::Patch> {
        self.patches.iter().map(|p| crate::gpu::Patch {
            lo: p.lo.to_array(),
            hi: p.hi.to_array(),
            sine: p.sine,
        })
    }
}
#[cfg(bake_gpu)]
pub(crate) const PATCH_SIZE: u32 = PATCH as u32;

// Traversal order groups spatial neighbours. For each block, bound the
// elevation of any reachable front-facing AO hit along the mesh cone axis.
// Every bound is an upper bound. On budget exhaustion use the global cone.
const PATCH: usize = 8;
struct Patch {
    lo: V,
    hi: V,
    sine: f32,
}
impl Patch {
    fn new(chunk: &[Tri], nodes: &[Node], reach: f32) -> Self {
        let root = nodes[0].normals;
        let axis = V::from(root.axis);
        let mut lo = V::splat(f32::INFINITY);
        let mut hi = -lo;
        for t in chunk {
            lo = lo.min(t.a).min(t.a + t.e).min(t.a + t.f);
            hi = hi.max(t.a).max(t.a + t.e).max(t.a + t.f);
        }
        let eps = lo.abs().max(hi.abs()) * 2e-6 + V::splat(1e-7);
        lo -= eps;
        hi += eps;
        let mut sine = 0f32;
        let mut i = 0;
        let mut visits = 0;
        let r2 = (reach * 1.001).powi(2);
        while i < nodes.len() {
            visits += 1;
            if visits > 512 {
                sine = root.sine;
                break;
            }
            let n = &nodes[i];
            let gap = (n.lo - hi).max(lo - n.hi).max(V::ZERO).length_squared();
            if gap > r2 {
                i = n.skip as usize;
                continue;
            }
            // Positive axial height divided by a lower bound on distance.
            let rise = ((n.hi - lo) * axis)
                .max((n.lo - hi) * axis)
                .element_sum()
                .max(0.);
            let sky = if gap > 0. {
                rise / gap.sqrt() + 0.001
            } else {
                1.
            };
            let bound = sky.min(n.normals.occluding_fraction(root.axis).sqrt());
            if bound <= sine {
                i = n.skip as usize;
                continue;
            }
            if n.end == n.start && bound > sine + 0.008 {
                i += 1;
            } else {
                sine = bound;
                if sine >= root.sine {
                    sine = root.sine;
                    break;
                }
                i = n.skip as usize;
            }
        }
        Self { lo, hi, sine }
    }
}
