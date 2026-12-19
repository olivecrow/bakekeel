use crate::mesh::{Face, Mesh};
use glam::Vec3;
use glam::Vec3A as V;

#[derive(Clone, Copy)]
struct Tri {
    a: V,
    e: V,
    f: V,
    normal: V,
    index: usize,
    group: usize,
}
impl Tri {
    fn new(index: usize, face: &Face) -> Self {
        let [a, b, c] = face.p.map(V::from);
        let (e, f) = (b - a, c - a);
        Self {
            a,
            e,
            f,
            normal: e.cross(f).normalize(),
            index,
            group: face.group,
        }
    }
}
#[derive(Clone, Copy)]
struct Node {
    lo: V,
    hi: V,
    start: usize,
    end: usize,
    skip: usize,
}
pub struct Tree<'a> {
    mesh: &'a Mesh,
    tri: Vec<Tri>,
    nodes: Vec<Node>,
    axis: Vec3,
    sine: f32,
}
#[derive(Clone, Copy)]
pub struct Hit {
    pub distance: f32,
    pub point: Vec3,
    pub normal: Vec3,
    pub group: usize,
    pub back: bool,
}
#[derive(Clone, Copy)]
pub enum Mode {
    Primary,
    Secondary,
    Exit(usize),
}
fn split(nodes: &mut Vec<Node>, tris: &mut [Tri], start: usize) {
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
        start,
        end: start + tris.len(),
        skip: 0,
    });
    if tris.len() > 6 {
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
        nodes[id].end = start;
        split(nodes, left, start);
        split(nodes, right, start + mid);
    }
    nodes[id].skip = nodes.len();
}
impl<'a> Tree<'a> {
    pub fn new(mesh: &'a Mesh) -> Self {
        let mut tri: Vec<_> = mesh
            .faces
            .iter()
            .enumerate()
            .map(|(i, f)| Tri::new(i, f))
            .collect();
        let mut nodes = Vec::with_capacity(tri.len());
        split(&mut nodes, &mut tri, 0);
        // A ray pointing outside the entire front-facing cone cannot occlude.
        let axis = tri.iter().map(|t| t.normal).sum::<V>().normalize_or_zero();
        let cos = tri
            .iter()
            .map(|t| axis.dot(t.normal))
            .fold(1., f32::min)
            .max(0.);
        let sine = (1. - cos * cos).max(0.).sqrt() + 1e-4;
        Self {
            mesh,
            tri,
            nodes,
            axis: axis.into(),
            sine,
        }
    }
    // Upper bound on the cosine with the shading normal for rays that
    // can reach a front face. This culls only provably empty strata.
    pub fn occluding_fraction(&self, n: Vec3) -> f32 {
        let a = self.axis.dot(n).min(1.);
        if a <= self.sine {
            return 1.;
        }
        let bound = a * self.sine + ((1. - a * a) * (1. - self.sine * self.sine)).max(0.).sqrt();
        ((bound + 0.001).powi(2)).min(1.)
    }
    #[inline]
    pub fn visible_direction(&self, d: Vec3) -> bool {
        self.axis.dot(d) > self.sine
    }
    #[inline]
    pub fn trace(&self, origin: Vec3, dir: Vec3, min: f32, limit: f32, mode: Mode) -> Option<Hit> {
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
            if a.min(b).max_element().max(min) > a.max(b).min_element().min(best) {
                i = n.skip;
                continue;
            }
            i += 1;
            for t in &self.tri[n.start..n.end] {
                let q = d.cross(t.f);
                let det = t.e.dot(q);
                if det == 0.
                    || match mode {
                        Mode::Secondary => det < 0.,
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
                            found = Some((t.index, u, v, distance, true))
                        }
                        continue;
                    }
                    best = distance;
                    found = Some((t.index, u, v, distance, det < 0.));
                }
            }
        }
        found.map(|(j, u, v, distance, back)| {
            let f = &self.mesh.faces[j];
            let [a, b, c] = f.n;
            Hit {
                point: origin + dir * distance,
                distance,
                back,
                group: f.group,
                normal: (a + (b - a) * u + (c - a) * v).normalize(),
            }
        })
    }
}
