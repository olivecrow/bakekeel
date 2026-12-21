//! Select once per connected source pair, before any filter passes.
//! CPU work and GPU retries use the same, unmodified Surface.
use super::*;
use crate::{
    Backend, Failure, Map,
    gpu::{
        Compute,
        relief::{Graph, Program, memory},
    },
    ms,
};
use std::{collections::BTreeMap, time::Instant};

const MIN_NODES: usize = 12_288;

// Preconditioned iteration counts grow with wavelength in edge lengths.
// Count a shared width once even when several height windows use it.
// This is only a scheduling estimate. Both solvers use the same residual
// tolerance and 2048 iteration limit, independent of the estimate.
fn work(nodes: usize, inverse_spacing: f64, bands: &[&ReliefBand]) -> f64 {
    let cost = |width: f64| (2. + 11.5 * width / TAU * inverse_spacing).clamp(3., 2048.);
    let mut passes = 0.;
    for group in bands.chunk_by(same_width) {
        let b = group[0];
        let outer = cost(b.max_width_m);
        let inner = if b.min_width_m > 0. {
            cost(b.min_width_m)
        } else {
            0.
        };
        let detail = 3. * (outer + inner);
        passes += detail;
        if measure_height(group) {
            passes += detail + 2. * outer;
        }
    }
    nodes as f64 * passes
}

fn worthwhile(nodes: usize, operations: f64, shared: bool) -> bool {
    // Conservative launch floors from cold and batched full bakes. Do
    // not dispatch a small island just because the target texture is 4K.
    nodes >= MIN_NODES
        && (operations >= 32_000_000.
            || (nodes >= 131_072 && operations >= 14_000_000.)
            || (shared && operations >= 2_000_000.))
}

pub(super) struct Auto<'a> {
    cached: &'a mut Option<Compute>,
    timings: &'a mut BTreeMap<String, f64>,
    program: Option<Program>,
    disabled: Option<Fallback>,
    batch: bool,
}

impl<'a> Auto<'a> {
    pub(super) fn new(
        scene: &Scene,
        params: &Params,
        cached: &'a mut Option<Compute>,
        timings: &'a mut BTreeMap<String, f64>,
    ) -> Self {
        // Estimate the other pairs without building or retaining their
        // adjacency. Use actual smooth-corner counts for the current pair.
        let mut count = 0;
        let mut nodes = 0;
        if params.backend == Backend::Gpu {
            for mesh in &scene.sources {
                let n = mesh.vertices.len().min(mesh.faces.len().saturating_mul(3));
                if n >= MIN_NODES {
                    nodes += n;
                    count += 1;
                }
            }
        }
        let batch = cached.is_some() || (count >= 4 && nodes >= 196_608);
        Self {
            cached,
            timings,
            program: None,
            disabled: None,
            batch,
        }
    }

    pub(super) fn filter(
        &mut self,
        mesh: &IndexedMesh,
        params: &Params,
        cancel: &AtomicBool,
        report: &mut Analysis,
    ) -> Result<Vec<[Vec3; 3]>> {
        let mut surface = Surface::new(mesh, cancel)?;
        let bands = &params.relief_bands;
        if params.backend == Backend::Gpu
            && surface.eligible(bands, self.batch || self.program.is_some())
        {
            if self.cached.is_none() {
                // The requested GPU rasterizer also needs this device. A
                // failure to open it is a raster error, not a solver retry.
                let t = Instant::now();
                *self.cached = Some(Compute::new(params.maps.contains(&Map::Ao))?);
                self.timings.insert("gpu_init".into(), ms(t));
            }
            let device = self.cached.as_ref().unwrap();
            if self.disabled.is_none() && self.program.is_none() {
                match Program::new(device) {
                    Ok(program) => self.program = Some(program),
                    Err(e) => self.disabled = Some(reason(&e)),
                }
            }
            let failure = if let Some(program) = &self.program {
                let result = surface.accelerated(device, program, bands, cancel);
                // Drop the graph and all GPU work buffers before trying CPU,
                // starting the next pair, or building the raster hierarchy.
                surface.solver = None;
                match result {
                    Ok(adjusted) => {
                        report.gpu_pairs += 1;
                        return Ok(adjusted);
                    }
                    Err(e) if e.code == "CANCELLED" => return Err(e),
                    Err(e) => reason(&e),
                }
            } else {
                self.disabled.unwrap()
            };
            cancelled(cancel)?;
            report.fallback_pairs += 1;
            report.first_fallback.get_or_insert(failure);
        }
        report.cpu_pairs += 1;
        surface.apply(bands, cancel)
    }
}

fn reason(e: &Failure) -> Fallback {
    match e.code {
        "RELIEF_FP64" => Fallback::Fp64Unavailable,
        "RELIEF_MEMORY" => Fallback::MemoryBudget,
        "GPU_LIMIT" => Fallback::GpuLimit,
        "RELIEF_SOLVE" => Fallback::Convergence,
        _ => Fallback::GpuError,
    }
}

impl<'a> Surface<'a> {
    fn eligible(&self, bands: &[ReliefBand], shared: bool) -> bool {
        let nodes = self.mass.len();
        if nodes < MIN_NODES {
            return false;
        }
        let inverse_spacing =
            (self.diagonal.iter().sum::<f64>() / self.mass.iter().sum::<f64>()).sqrt();
        worthwhile(
            nodes,
            work(nodes, inverse_spacing, &active_bands(bands)),
            shared,
        )
    }

    fn accelerated(
        &mut self,
        device: &'a Compute,
        program: &'a Program,
        bands: &[ReliefBand],
        cancel: &AtomicBool,
    ) -> Result<Vec<[Vec3; 3]>> {
        program.check_space(self.mass.len(), self.cells.len())?;
        let graph = self.graph(cancel)?;
        cancelled(cancel)?;
        self.solver = Some(program.bind(device, graph)?);
        self.apply(bands, cancel)
    }

    // Build row offsets without a per-node allocation. Each entry in
    // corners is a triangle/corner index. Recycling the offsets for the
    // final rows keeps the second copy of the topology compact.
    fn graph(&self, cancel: &AtomicBool) -> Result<Graph> {
        let n = self.mass.len();
        let mut rows = Vec::new();
        rows.try_reserve_exact(n).map_err(|_| memory())?;
        rows.resize(n, [0u32; 2]);
        for (i, c) in self.cells.iter().enumerate() {
            if i % 8192 == 0 {
                cancelled(cancel)?;
            }
            for j in c.nodes {
                rows[j as usize][1] += 1;
            }
        }
        let mut end = 0;
        for row in &mut rows {
            let next = end + row[1];
            *row = [end, end];
            end = next;
        }
        let mut corners = Vec::new();
        corners
            .try_reserve_exact(end as usize)
            .map_err(|_| memory())?;
        corners.resize(end as usize, 0u32);
        for (i, c) in self.cells.iter().enumerate() {
            if i % 8192 == 0 {
                cancelled(cancel)?;
            }
            for (j, &node) in c.nodes.iter().enumerate() {
                let next = &mut rows[node as usize][1];
                corners[*next as usize] = (3 * i + j) as u32;
                *next += 1;
            }
        }
        let mut edges: Vec<[u32; 3]> = Vec::new();
        edges
            .try_reserve_exact(corners.len() + n / 8)
            .map_err(|_| memory())?;
        for (i, row) in rows.iter_mut().enumerate() {
            if i % 8192 == 0 {
                cancelled(cancel)?;
            }
            let start = edges.len();
            for &corner in &corners[row[0] as usize..row[1] as usize] {
                let tri = &self.cells[corner as usize / 3];
                let j = corner as usize % 3;
                for (a, b) in [(1, 2), (2, 1)] {
                    let id = tri.nodes[(j + a) % 3];
                    let w = tri.weights[(j + b) % 3];
                    if w == 0. {
                        continue;
                    }
                    // Bound duplicate searches even for a very large fan.
                    // Separate entries contribute the identical linear sum.
                    if edges.len() - start <= 24
                        && let Some(e) = edges[start..].iter_mut().find(|e| e[0] == id)
                    {
                        let previous = f64::from_bits(e[1] as u64 | ((e[2] as u64) << 32));
                        *e = edge(id, previous + w);
                    } else {
                        edges.try_reserve(1).map_err(|_| memory())?;
                        edges.push(edge(id, w));
                    }
                }
            }
            *row = [start as u32, edges.len() as u32];
        }
        drop(corners);
        let mut diagonal = Vec::new();
        diagonal.try_reserve_exact(n).map_err(|_| memory())?;
        diagonal.extend(self.mass.iter().zip(&self.diagonal).map(|(&m, &d)| [m, d]));
        Ok(Graph {
            rows,
            edges,
            diagonal,
        })
    }
}

fn edge(id: u32, weight: f64) -> [u32; 3] {
    let bits = weight.to_bits();
    [id, bits as u32, (bits >> 32) as u32]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn band(min: f64, max: f64, height: bool) -> ReliefBand {
        ReliefBand {
            min_width_m: min,
            max_width_m: max,
            min_height_m: 0.,
            max_height_m: height.then_some(0.003),
            strength: 1.5,
        }
    }

    #[test]
    fn schedule_tracks_cost_and_shared_widths_without_uv_size() {
        let mut bands = [band(0.002, 0.025, true), band(0.002, 0.025, true)];
        bands[1].min_height_m = 0.003;
        bands[1].max_height_m = None;
        let cost = |steps: usize, bs: &[ReliefBand]| {
            let n = steps * (steps + 1);
            work(n, 2. * steps as f64 / 0.628, &active_bands(bs))
        };
        assert_eq!(cost(128, &bands), cost(128, &bands[..1]));
        assert!(!worthwhile(16512, cost(128, &bands), false));
        assert!(!worthwhile(65792, cost(256, &bands), false));
        assert!(worthwhile(262656, cost(512, &bands), false));
        assert!(worthwhile(16512, cost(128, &bands), true));
        assert!(!worthwhile(258, 1e10, true));
        let width_only = [band(0., 0.025, false)];
        assert!(cost(512, &width_only) < cost(512, &bands));
        assert!(worthwhile(262656, cost(512, &width_only), false));
        assert!(!worthwhile(
            262656,
            cost(512, &[band(0., 0.0001, false)]),
            false
        ));
    }

    #[test]
    fn graph_matches_cpu_with_obtuse_cells_and_a_large_fan() {
        use crate::mesh::Triangle;
        let mut mesh = IndexedMesh {
            colors: vec![],
            faces: vec![],
            vertices: vec![Vec3::ZERO],
            uvs: vec![],
            adjusted: vec![],
        };
        for i in 0..128 {
            let (s, c) = (std::f32::consts::TAU * i as f32 / 128.).sin_cos();
            let radius = if i % 2 == 0 { 1. } else { 0.7 };
            mesh.vertices.push(Vec3::new(radius * c, 0., -radius * s));
            mesh.faces.push(Triangle {
                indices: [0, i + 1, (i + 1) % 128 + 1],
                n: [Vec3::Y; 3],
                ..Default::default()
            });
        }
        let cancel = AtomicBool::new(false);
        let s = Surface::new(&mesh, &cancel).unwrap();
        let g = s.graph(&cancel).unwrap();
        let x: Vec<_> = s.position.iter().map(|&p| p * p * 0.5 + p).collect();
        let mut expected = vec![V::ZERO; x.len()];
        s.laplace(&x, &mut expected, 0);
        for (i, row) in g.rows.iter().enumerate() {
            let mut actual = V::ZERO;
            for &[j, lo, hi] in &g.edges[row[0] as usize..row[1] as usize] {
                actual += (x[i] - x[j as usize]) * f64::from_bits(lo as u64 | ((hi as u64) << 32));
            }
            assert!(actual.distance(expected[i]) < 1e-10);
        }
        cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        assert!(matches!(s.graph(&cancel),Err(e) if e.code=="CANCELLED"));
    }
}
