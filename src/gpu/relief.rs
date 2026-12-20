//! Sparse double-precision PCG on the same device that will bake the maps.
//! Pipelines live for one job. Graph, vectors and staging live for one pair.
#[cfg(bake_dxr)]
use super::dxr;
use super::{Compute, d3d};
use crate::{Failure, Result, cancelled, fail};
use glam::DVec3;
use std::sync::atomic::AtomicBool;
use windows::Win32::Graphics::Dxgi::{
    DXGI_MEMORY_SEGMENT_GROUP_LOCAL, DXGI_QUERY_VIDEO_MEMORY_INFO, IDXGIAdapter3,
};

pub(crate) struct Graph {
    pub rows: Vec<[u32; 2]>,
    // Column and the two words of an IEEE 754 f64. No padding per link.
    pub edges: Vec<[u32; 3]>,
    pub diagonal: Vec<[f64; 2]>,
}

pub(crate) struct Program {
    adapter: IDXGIAdapter3,
    kernels: Kernels,
}
enum Kernels {
    D3d11(d3d::relief::Kernels),
    #[cfg(bake_dxr)]
    Dxr(dxr::relief::Kernels),
}

pub(crate) enum Solver<'a> {
    D3d11(d3d::relief::Solve<'a>),
    #[cfg(bake_dxr)]
    Dxr(dxr::relief::Solve<'a>),
}

pub(super) fn precision() -> Failure {
    fail(1, "RELIEF_FP64", "Double precision unavailable")
}
pub(crate) fn memory() -> Failure {
    fail(1, "RELIEF_MEMORY", "Insufficient relief workspace")
}

pub(super) const GROUP: usize = 256;
pub(super) const STATUS_BYTES: usize = 5 * size_of::<f64>();

fn workspace(nodes: usize, faces: usize) -> Result<u64> {
    // One group per 256 nodes. Reserve space for all six directed
    // edge contributions before merging shared edges. Also account for
    // the right-hand side, staging and alignment on small allocations.
    if nodes == 0 || nodes.div_ceil(GROUP) > 65535 || faces > (1 << 27) / 6 {
        return Err(fail(
            1,
            "GPU_LIMIT",
            "Relief graph exceeds dispatch or buffer limits",
        ));
    }
    Ok(nodes as u64 * (8 + 16 + 24 + 4 * 24 + 8 + 24)
        + faces as u64 * 6 * 12
        + nodes.div_ceil(GROUP) as u64 * 8
        + (2 << 20))
}

fn fits(needed: u64, budget: u64, used: u64) -> bool {
    // Budget is a moving ceiling. Keep headroom for the driver and for
    // other work submitted between querying and allocating.
    let free = budget.saturating_sub(used);
    needed <= free.saturating_sub((free / 5).max(16 << 20))
}

impl Program {
    pub(crate) fn new(device: &Compute) -> Result<Self> {
        let (adapter, kernels) = match device {
            Compute::D3d11(d, _) => {
                let (a, k) = d3d::relief::Kernels::new(d)?;
                (a, Kernels::D3d11(k))
            }
            #[cfg(bake_dxr)]
            Compute::Dxr(d) => {
                let (a, k) = dxr::relief::Kernels::new(d)?;
                (a, Kernels::Dxr(k))
            }
        };
        Ok(Self { adapter, kernels })
    }

    pub(crate) fn check_space(&self, nodes: usize, faces: usize) -> Result<()> {
        let bytes = workspace(nodes, faces)?;
        let mut info = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
        // SAFETY: The same physical adapter as the bake, with a live output record.
        unsafe {
            self.adapter
                .QueryVideoMemoryInfo(0, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, &mut info)
        }
        .map_err(|_| memory())?;
        if !fits(bytes, info.Budget, info.CurrentUsage) {
            return Err(memory());
        }
        Ok(())
    }

    pub(crate) fn bind<'a>(&'a self, device: &'a Compute, graph: Graph) -> Result<Solver<'a>> {
        match (&self.kernels, device) {
            (Kernels::D3d11(k), Compute::D3d11(d, _)) => k.bind(d, graph).map(Solver::D3d11),
            #[cfg(bake_dxr)]
            (Kernels::Dxr(k), Compute::Dxr(d)) => k.bind(d, graph).map(Solver::Dxr),
            #[cfg(bake_dxr)]
            _ => Err(fail(1, "GPU_ERROR", "Relief device changed")),
        }
    }
}
impl Solver<'_> {
    pub(crate) fn solve(
        &self,
        t: f64,
        mut rhs: Vec<DVec3>,
        cancel: &AtomicBool,
    ) -> Result<Vec<DVec3>> {
        const _: () = assert!(size_of::<DVec3>() == 24);
        match self {
            Self::D3d11(k) => k.solve(t, &mut rhs, cancel)?,
            #[cfg(bake_dxr)]
            Self::Dxr(k) => k.solve(t, &mut rhs, cancel)?,
        }
        cancelled(cancel)?;
        if !rhs.iter().all(|x| x.is_finite()) {
            return Err(unstable());
        }
        Ok(rhs)
    }
}

fn unstable() -> Failure {
    fail(1, "RELIEF_SOLVE", "Retry surface filtering on CPU")
}

// Each batch is a bounded sequence of dependent GPU dispatches. Only
// the small convergence record crosses to the host between batches.
pub(super) struct Batch {
    pub(super) constants: [u32; 4],
    pub(super) first: bool,
    count: u32,
}
impl Batch {
    pub(super) fn passes(&self, mut dispatch: impl FnMut(usize, u32)) {
        let groups = self.constants[1];
        if self.first {
            dispatch(0, groups);
            dispatch(1, 1);
        }
        for _ in 0..self.count {
            dispatch(2, groups);
            dispatch(3, 1);
            dispatch(4, groups);
            dispatch(5, 1);
            dispatch(6, groups);
        }
    }
}

pub(super) fn iterate(
    t: f64,
    n: usize,
    cancel: &AtomicBool,
    mut submit: impl FnMut(&Batch) -> Result<[f64; 5]>,
) -> Result<()> {
    let constants = [
        n as u32,
        n.div_ceil(GROUP) as u32,
        t.to_bits() as u32,
        (t.to_bits() >> 32) as u32,
    ];
    let mut completed = 0;
    while completed < 2048 {
        cancelled(cancel)?;
        let count = if completed < 16 || n > 1_000_000 {
            8
        } else {
            16
        };
        let state = submit(&Batch {
            constants,
            first: completed == 0,
            count,
        })?;
        cancelled(cancel)?;
        if state[4] < 0. || !state.iter().all(|v| v.is_finite()) {
            break;
        }
        if state[4] == 1. {
            return Ok(());
        }
        completed += count;
    }
    Err(unstable())
}

// The first two entries initialize PCG. Each subsequent iteration uses
// the five remaining kernels in order on both APIs.
macro_rules! shaders {
    ($ext:literal) => {{
        macro_rules! shader {
            ($entry:literal) => {
                include_bytes!(concat!(env!("OUT_DIR"), "/relief_", $entry, $ext)).as_slice()
            };
        }
        [
            shader!("begin"),
            shader!("seed"),
            shader!("product"),
            shader!("alpha"),
            shader!("residual"),
            shader!("beta"),
            shader!("direction"),
        ]
    }};
}
pub(super) use shaders;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn memory_limits_include_graph_and_room_for_the_driver() {
        let bytes = workspace(262656, 524288).unwrap();
        assert!(fits(bytes, 512 << 20, 32 << 20));
        assert!(!fits(bytes, 512 << 20, 440 << 20));
        assert!(!fits(bytes, 0, 0));
        assert!(!fits(bytes, 1, u64::MAX));
        assert!(workspace(65535 * GROUP + 1, 1).is_err());
        assert!(workspace(20000, usize::MAX).is_err());
    }
    #[test]
    fn cancellation_and_numeric_failure_stop_at_a_batch_boundary() {
        let c = AtomicBool::new(false);
        let err = iterate(1., 20000, &c, |_| Ok([f64::NAN; 5])).unwrap_err();
        assert_eq!(err.code, "RELIEF_SOLVE");
        let err = iterate(1., 20000, &c, |_| {
            c.store(true, std::sync::atomic::Ordering::Relaxed);
            Ok([1.; 5])
        })
        .unwrap_err();
        assert_eq!(err.code, "CANCELLED");
    }
}
