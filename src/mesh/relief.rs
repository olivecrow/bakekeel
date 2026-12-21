//! Metric filtering on the placed source surface. UVs, texture size and
//! projection distance do not participate in scale selection.
use super::{Groups, IndexedMesh, Scene};
use crate::{AtomicBool, Params, ReliefBand, Result, cancelled, fail};
use glam::{DVec3 as V, Vec3};
use rayon::prelude::*;
use std::collections::HashMap;
use std::f64::consts::TAU;

#[cfg(bake_gpu)]
mod accel;

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(inline)]
enum Fallback {
    Fp64Unavailable,
    MemoryBudget,
    GpuLimit,
    GpuError,
    Convergence,
}

/// A bounded record even for jobs with many independent sets. Fallbacks
/// are a subset of the CPU count. An unadjusted job has no such record.
#[derive(Debug, Default, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct Analysis {
    cpu_pairs: usize,
    gpu_pairs: usize,
    fallback_pairs: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    first_fallback: Option<Fallback>,
}

impl Analysis {
    pub(crate) fn valid(&self, count: usize, params: &Params) -> bool {
        params.adjusts_normals()
            && self.cpu_pairs.checked_add(self.gpu_pairs) == Some(count)
            && self.fallback_pairs <= self.cpu_pairs
            && (self.fallback_pairs > 0) == self.first_fallback.is_some()
            && (params.backend == crate::Backend::Gpu
                || (self.gpu_pairs == 0 && self.fallback_pairs == 0))
    }
}

pub(crate) fn prepare(
    scene: &mut Scene,
    params: &Params,
    cancel: &AtomicBool,
    #[cfg(bake_gpu)] cached: &mut Option<crate::gpu::Compute>,
    #[cfg(bake_gpu)] timings: &mut std::collections::BTreeMap<String, f64>,
) -> Result<Analysis> {
    let mut report = Analysis::default();
    #[cfg(bake_gpu)]
    let mut auto = accel::Auto::new(scene, params, cached, timings);
    // One pair's workspace at a time, including when many sets share a job.
    for faces in scene.sets.values_mut() {
        for part in faces.chunk_by_mut(|a, b| a.0 == b.0) {
            cancelled(cancel)?;
            let source = &mut scene.sources[part[0].0];
            #[cfg(bake_gpu)]
            let adjusted = auto.filter(source, params, cancel, &mut report)?;
            #[cfg(not(bake_gpu))]
            let adjusted = {
                report.cpu_pairs += 1;
                Surface::new(source, cancel)?.apply(&params.relief_bands, cancel)?
            };
            if part[0].1.direct {
                // The direct sample uses the receiver's own barycentrics.
                debug_assert_eq!(part.len(), adjusted.len());
                for ((_, face), normals) in part.iter_mut().zip(adjusted) {
                    face.aux = super::FaceData::Relief(normals);
                }
            } else {
                source.adjusted = adjusted;
            }
        }
    }
    #[cfg(bake_gpu)]
    if report.gpu_pairs + report.fallback_pairs > 0 {
        drop(auto);
        if let Some(device) = cached {
            device.trim();
        }
    }
    Ok(report)
}

fn active_bands(bands: &[ReliefBand]) -> Vec<&ReliefBand> {
    let mut active: Vec<_> = bands.iter().filter(|b| b.strength != 1.).collect();
    active.sort_by(|a, b| {
        a.max_width_m
            .total_cmp(&b.max_width_m)
            .then(a.min_width_m.total_cmp(&b.min_width_m))
            .then(a.min_height_m.total_cmp(&b.min_height_m))
    });
    active
}

fn same_width(a: &&ReliefBand, b: &&ReliefBand) -> bool {
    a.min_width_m == b.min_width_m && a.max_width_m == b.max_width_m
}
fn measure_height(group: &[&ReliefBand]) -> bool {
    group.len() > 1 || group[0].min_height_m > 0. || group[0].max_height_m.is_some()
}

struct Cell {
    nodes: [u32; 3],
    // Half-cotangent of each corner, weighting the opposite edge.
    weights: [f64; 3],
}

// Each block owns disjoint output vertices. Only cells that straddle a
// block boundary are visited by multiple blocks. Fixed blocks also fix
// reduction order, including when only a single Rayon worker is active.
const BLOCK: usize = 8192;

struct Surface<'a> {
    mesh: &'a IndexedMesh,
    #[cfg(bake_gpu)]
    solver: Option<crate::gpu::relief::Solver<'a>>,
    block_size: usize,
    blocks: Vec<Vec<u32>>,
    cells: Vec<Cell>,
    mass: Vec<f64>,
    diagonal: Vec<f64>,
    position: Vec<V>,
    normal: Vec<V>,
}

// Follow indexed, smooth surface edges across chart boundaries. Sharing
// only a point, a UV coordinate or a spatial location cannot join sheets.
fn corners(mesh: &IndexedMesh, cancel: &AtomicBool) -> Result<Groups> {
    let mut ids = Groups((0..mesh.faces.len() * 3).collect());
    let mut edges: HashMap<(u32, u32), usize> = HashMap::with_capacity(mesh.faces.len() * 3 / 2);
    for (i, face) in mesh.faces.iter().enumerate() {
        if i % 8192 == 0 {
            cancelled(cancel)?;
        }
        for a in 0..3 {
            let b = (a + 1) % 3;
            let edge = (face.indices[a], face.indices[b]);
            if let Some(&j) = edges.get(&(edge.1, edge.0)) {
                let other = &mesh.faces[j / 3];
                let c = j % 3;
                let d = (c + 1) % 3;
                if face.n[a].dot(other.n[d]) >= 0.5 && face.n[b].dot(other.n[c]) >= 0.5 {
                    ids.join(3 * i + a, 3 * (j / 3) + d);
                    ids.join(3 * i + b, j);
                }
            } else {
                edges.insert(edge, 3 * i + a);
            }
        }
    }
    Ok(ids)
}

impl<'a> Surface<'a> {
    fn new(mesh: &'a IndexedMesh, cancel: &AtomicBool) -> Result<Self> {
        let mut groups = corners(mesh, cancel)?;
        let mut indices = vec![u32::MAX; groups.0.len()];
        let count = groups
            .0
            .iter()
            .enumerate()
            .filter(|(i, root)| *i == **root)
            .count();
        // Keep small meshes in one block to avoid thread scheduling at
        // every iteration. Each joined corner group contributes one node.
        let block_size = if count < 3 * BLOCK { count } else { BLOCK };
        let mut surface = Self {
            mesh,
            #[cfg(bake_gpu)]
            solver: None,
            block_size,
            blocks: Vec::with_capacity(count.div_ceil(block_size)),
            cells: Vec::with_capacity(mesh.faces.len()),
            mass: Vec::with_capacity(count),
            diagonal: Vec::with_capacity(count),
            normal: Vec::with_capacity(count),
            position: Vec::with_capacity(count),
        };
        for (i, face) in mesh.faces.iter().enumerate() {
            if i % 8192 == 0 {
                cancelled(cancel)?;
            }
            let p = mesh.points(face).map(|point| point.as_dvec3());
            let area2 = (p[1] - p[0]).cross(p[2] - p[0]).length();
            let mut nodes = [0; 3];
            let mut weights = [0.; 3];
            for j in 0..3 {
                let id = &mut indices[groups.root(i * 3 + j)];
                if *id == u32::MAX {
                    *id = u32::try_from(surface.position.len())
                        .map_err(|_| fail(1, "RELIEF_LIMIT", "Too many surface vertices"))?;
                    surface.position.push(p[j]);
                    surface.normal.push(V::ZERO);
                    surface.mass.push(0.);
                    surface.diagonal.push(0.);
                }
                let index = *id as usize;
                nodes[j] = *id;
                surface.normal[index] += area2 * face.n[j].as_dvec3();
                surface.mass[index] += area2 / 6.;
                let a = p[(j + 1) % 3] - p[j];
                let b = p[(j + 2) % 3] - p[j];
                weights[j] = 0.5 * a.dot(b) / area2;
                surface.diagonal[index] += 0.5 * (b - a).length_squared() / area2;
            }
            let owners = nodes.map(|n| n as usize / block_size);
            for (slot, &block) in owners.iter().enumerate() {
                if !owners[..slot].contains(&block) {
                    if block == surface.blocks.len() {
                        surface.blocks.push(Vec::new());
                    }
                    surface.blocks[block].push(i as u32);
                }
            }
            surface.cells.push(Cell { nodes, weights });
        }
        for n in &mut surface.normal {
            *n = n.normalize_or_zero();
        }
        Ok(surface)
    }

    // Matrix-free stiffness action. Coordinates only occur as differences,
    // so changing the pivot cannot introduce a constant height offset.
    fn laplace(&self, x: &[V], y: &mut [V], block: usize) {
        let start = block * self.block_size;
        y.fill(V::ZERO);
        for &index in &self.blocks[block] {
            let cell = &self.cells[index as usize];
            let [a, b, c] = cell.nodes.map(|n| n as usize);
            let [wa, wb, wc] = cell.weights;
            let ab = (x[a] - x[b]) * wc;
            let bc = (x[b] - x[c]) * wa;
            let ca = (x[c] - x[a]) * wb;
            if let Some(v) = y.get_mut(a.wrapping_sub(start)) {
                *v += ab - ca;
            }
            if let Some(v) = y.get_mut(b.wrapping_sub(start)) {
                *v += bc - ab;
            }
            if let Some(v) = y.get_mut(c.wrapping_sub(start)) {
                *v += ca - bc;
            }
        }
    }

    // Solve (M + t L) x = rhs by diagonally preconditioned conjugate
    // gradients. Use the same solve for each vector component so rotating
    // a part does not change stopping criteria. A failed solve aborts the
    // staged bake instead of silently skipping the adjustment.
    fn solve(&self, t: f64, mut r: Vec<V>, cancel: &AtomicBool) -> Result<Vec<V>> {
        cancelled(cancel)?;
        #[cfg(bake_gpu)]
        if let Some(gpu) = &self.solver {
            return gpu.solve(t, r, cancel);
        }
        let inv: Vec<_> = self
            .mass
            .iter()
            .zip(&self.diagonal)
            .map(|(&m, &d)| (m + t * d).recip())
            .collect();
        let mut p: Vec<_> = r.iter().zip(&inv).map(|(&v, &i)| v * i).collect();
        let mut rr: f64 = r.iter().zip(&p).map(|(v, &d)| v.dot(d)).sum();
        if rr == 0. {
            r.fill(V::ZERO);
            return Ok(r);
        }
        let mut x = vec![V::ZERO; r.len()];
        let mut ap = vec![V::ZERO; r.len()];
        let tolerance = rr * 1e-14;
        let mut terms = vec![0.; self.blocks.len()];
        for _ in 0..2048 {
            cancelled(cancel)?;
            ap.par_chunks_mut(self.block_size)
                .zip(&mut terms)
                .enumerate()
                .for_each(|(block, (y, term))| {
                    self.laplace(&p, y, block);
                    let start = block * self.block_size;
                    let mut sum = 0.;
                    for (j, v) in y.iter_mut().enumerate() {
                        let i = start + j;
                        *v = p[i] * self.mass[i] + *v * t;
                        sum += p[i].dot(*v);
                    }
                    *term = sum;
                });
            let denom: f64 = terms.iter().sum();
            if denom <= 0. || !denom.is_finite() {
                break;
            }
            let alpha = rr / denom;
            x.par_chunks_mut(self.block_size)
                .zip(r.par_chunks_mut(self.block_size))
                .zip(&mut terms)
                .enumerate()
                .for_each(|(block, ((x, r), term))| {
                    let start = block * self.block_size;
                    let mut sum = 0.;
                    for (j, (x, r)) in x.iter_mut().zip(r).enumerate() {
                        let i = start + j;
                        *x += p[i] * alpha;
                        *r -= ap[i] * alpha;
                        sum += r.length_squared() * inv[i];
                    }
                    *term = sum;
                });
            let next: f64 = terms.iter().sum();
            if next <= tolerance {
                return Ok(x);
            }
            let beta = next / rr;
            p.par_chunks_mut(self.block_size)
                .enumerate()
                .for_each(|(block, values)| {
                    for (j, v) in values.iter_mut().enumerate() {
                        let i = block * self.block_size + j;
                        *v = r[i] * inv[i] + *v * beta;
                    }
                });
            rr = next;
        }
        Err(fail(
            1,
            "RELIEF_SOLVE",
            "Surface filtering did not converge. Check thin triangles or use a smaller width.",
        ))
    }

    // Reuse the signal allocation as the right-hand side.
    fn smooth(&self, t: f64, mut signal: Vec<V>, cancel: &AtomicBool) -> Result<Vec<V>> {
        for (v, &m) in signal.iter_mut().zip(&self.mass) {
            *v *= m;
        }
        self.solve(t, signal, cancel)
    }

    // H = I - (M + t L)^-1 M. Solve for the small residual directly,
    // then use smoothstep(H) to separate close surface scales. The half
    // response is a sinusoid of period 'width' on a flat, dense mesh.
    fn detail(&self, width: f64, signal: &[V], cancel: &AtomicBool) -> Result<Vec<V>> {
        let t = (width / TAU).powi(2);
        let mut rhs = vec![V::ZERO; signal.len()];
        rhs.par_chunks_mut(self.block_size)
            .enumerate()
            .for_each(|(block, y)| {
                self.laplace(signal, y, block);
                for v in y {
                    *v *= t;
                }
            });
        let mut fine = self.solve(t, rhs, cancel)?;
        if fine.iter().all(|v| *v == V::ZERO) {
            return Ok(fine);
        }
        let first = self.smooth(t, fine.clone(), cancel)?;
        for (x, a) in fine.iter_mut().zip(&first) {
            *x += *a;
        }
        let second = self.smooth(t, first, cancel)?;
        for (x, b) in fine.iter_mut().zip(second) {
            *x -= 2. * b;
        }
        Ok(fine)
    }

    fn subtract_finer(
        &self,
        width: f64,
        signal: &[V],
        detail: &mut [V],
        cancel: &AtomicBool,
    ) -> Result<()> {
        if width > 0. {
            let finer = self.detail(width, signal, cancel)?;
            for (d, f) in detail.iter_mut().zip(finer) {
                *d -= f;
            }
        }
        Ok(())
    }

    fn heights(&self, band: &ReliefBand, cancel: &AtomicBool) -> Result<Vec<f64>> {
        let mut field = {
            let fine = (band.min_width_m > 0.)
                .then(|| self.detail(band.min_width_m, &self.position, cancel))
                .transpose()?;
            let mut outer = self.detail(band.max_width_m, &self.position, cancel)?;
            // Measure height perpendicular to the smoothed geometric
            // surface. Artist-supplied normals may tilt on a flat sheet
            // and must never turn motion along the sheet into height.
            let mut base = vec![V::ZERO; self.position.len()];
            for (j, cell) in self.cells.iter().enumerate() {
                if j % 8192 == 0 {
                    cancelled(cancel)?;
                }
                let nodes = cell.nodes.map(|n| n as usize);
                let [a, b, c] = nodes.map(|i| self.position[i] - outer[i]);
                let n = (b - a).cross(c - a);
                for i in nodes {
                    base[i] += n;
                }
            }
            for (i, (v, normal)) in outer.iter_mut().zip(base).enumerate() {
                let delta = *v - fine.as_ref().map_or(V::ZERO, |f| f[i]);
                *v = V::new(delta.dot(normal.normalize_or_zero()), 0., 0.);
            }
            outer
        };

        // Accumulate squared surface gradient per triangle, with a third
        // of its integrated energy at each node. This also handles obtuse
        // triangles whose individual cotangent weights can be negative.
        let t = (band.max_width_m / TAU).powi(2);
        for cell in &self.cells {
            let [a, b, c] = cell.nodes.map(|i| i as usize);
            let [wa, wb, wc] = cell.weights;
            let energy = (wa * (field[b].x - field[c].x).powi(2)
                + wb * (field[c].x - field[a].x).powi(2)
                + wc * (field[a].x - field[b].x).powi(2))
            .max(0.)
                / 3.;
            for id in [a, b, c] {
                field[id].y += energy;
            }
        }
        for (v, &m) in field.iter_mut().zip(&self.mass) {
            v.x *= v.x;
            v.y *= t / m;
        }
        // Local mean square includes steep zero crossings. For a sinusoid
        // the slope-to-height energy ratio is its squared wavenumber. Undo
        // the width filter's attenuation in the height estimate only,
        // limiting the correction to the nominal passband at either end.
        field = self.smooth(t, field, cancel)?;
        field = self.smooth(t, field, cancel)?;
        let ratio = (band.min_width_m / band.max_width_m).powi(2);
        let response = |q: f64| {
            let h = 1. - (1. + q).recip();
            h * h * (3. - 2. * h)
        };
        Ok(field
            .into_iter()
            .map(|v| {
                if v.x <= 0. {
                    return 0.;
                }
                let q = (v.y / v.x).clamp(1., ratio.recip());
                let gain = response(q) - response(if ratio > 0. { q * ratio } else { 0. });
                (8. * v.x).sqrt() / gain.max(1e-9)
            })
            .collect())
    }

    fn apply(&self, bands: &[ReliefBand], cancel: &AtomicBool) -> Result<Vec<[Vec3; 3]>> {
        let mesh = self.mesh;
        let mut delta = vec![V::ZERO; self.normal.len()];
        let active = active_bands(bands);
        for group in active.chunk_by(same_width) {
            let band = group[0];
            let heights = if measure_height(group) {
                Some(self.heights(band, cancel)?)
            } else {
                None
            };
            let mut normals = self.detail(band.max_width_m, &self.normal, cancel)?;
            self.subtract_finer(band.min_width_m, &self.normal, &mut normals, cancel)?;
            for (i, n) in normals.into_iter().enumerate() {
                let height = heights.as_ref().map_or(0., |h| h[i]);
                if let Some(b) = group.iter().find(|b| {
                    height >= b.min_height_m && b.max_height_m.is_none_or(|max| height < max)
                }) {
                    delta[i] += (b.strength - 1.) * n;
                }
            }
        }
        let mut result = Vec::with_capacity(mesh.faces.len());
        for (i, (cell, face)) in self.cells.iter().zip(&mesh.faces).enumerate() {
            if i % 8192 == 0 {
                cancelled(cancel)?;
            }
            let mut adjusted = face.n;
            for (n, id) in adjusted.iter_mut().zip(cell.nodes) {
                let offset = delta[id as usize];
                if offset.length_squared() > 1e-24 {
                    let base = n.as_dvec3();
                    let v = base + offset;
                    // Limit extreme gains to the original normal hemisphere.
                    let safe = v + base * (1e-5 - v.dot(base)).max(0.);
                    *n = safe.normalize().as_vec3();
                }
            }
            result.push(adjusted);
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::Triangle;

    #[test]
    fn block_boundaries_keep_shared_edges_and_deterministic_sums() {
        let mut mesh = IndexedMesh {
            colors: vec![],
            faces: vec![],
            vertices: vec![],
            uvs: vec![],
            adjusted: vec![],
        };
        // One continuous strip crosses each partition, including the
        // partial final block. The input need not have any High UVs.
        for i in 0..=3 * BLOCK / 2 {
            for z in [0., -0.01] {
                mesh.vertices.push(Vec3::new(i as f32 * 0.001, 0., z));
            }
            if i == 0 {
                continue;
            }
            let a = 2 * (i as u32 - 1);
            for indices in [[a, a + 2, a + 3], [a, a + 3, a + 1]] {
                mesh.faces.push(Triangle {
                    indices,
                    n: [Vec3::Y; 3],
                    ..Default::default()
                });
            }
        }
        let cancel = AtomicBool::new(false);
        let surface = Surface::new(&mesh, &cancel).unwrap();
        assert_eq!(surface.blocks.len(), 4);
        let signal = surface
            .position
            .iter()
            .map(|p| V::new(p.x, (p.x * 1800.).sin(), p.z))
            .collect::<Vec<_>>();
        let run = |workers| {
            rayon::ThreadPoolBuilder::new()
                .num_threads(workers)
                .build()
                .unwrap()
                .install(|| surface.detail(0.005, &signal, &cancel).unwrap())
        };
        let serial = run(1);
        assert_eq!(serial, run(4));
        let mut single = surface;
        single.block_size = signal.len();
        single.blocks = vec![(0..single.cells.len() as u32).collect()];
        let reference = single.detail(0.005, &signal, &cancel).unwrap();
        let error = serial
            .iter()
            .zip(reference)
            .map(|(x, y)| x.distance(y))
            .fold(0., f64::max);
        assert!(error < 1e-8, "block boundary error {error}");
        cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        assert_eq!(
            single.detail(0.005, &signal, &cancel).unwrap_err().code,
            "CANCELLED"
        );
    }
}
