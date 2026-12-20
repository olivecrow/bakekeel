//! Use the bake device's command list and fence for FP64 compute.
//! No raytracing resources are needed during this phase.
use super::*;
use crate::gpu::relief::{GROUP, Graph, STATUS_BYTES, iterate, precision, shaders};
use glam::DVec3;
use windows::Win32::Graphics::Dxgi::IDXGIAdapter3;

pub(crate) struct Kernels {
    root: ID3D12RootSignature,
    code: Vec<ID3D12PipelineState>,
}
pub(crate) struct Solve<'a> {
    nodes: usize,
    gpu: &'a Compute,
    kernels: &'a Kernels,
    graph: [Res; 3],
    work: [Res; 7],
    input: Res,
    result: Res,
    state: Res,
}

impl Kernels {
    pub(crate) fn new(gpu: &Compute) -> Result<(IDXGIAdapter3, Self)> {
        let hw = gpu.hw.lock().unwrap();
        let mut flags = D3D12_FEATURE_DATA_D3D12_OPTIONS::default();
        // SAFETY: OPTIONS uses this SDK structure and byte size.
        unsafe {
            hw.device.CheckFeatureSupport(
                D3D12_FEATURE_D3D12_OPTIONS,
                ptr::from_mut(&mut flags).cast(),
                size_of_val(&flags) as u32,
            )
        }
        .map_err(|_| precision())?;
        if !flags.DoublePrecisionFloatShaderOps.as_bool() {
            return Err(precision());
        }
        let shaders = shaders!(".dxil");
        // SAFETY: Each entry point embeds the same root signature.
        let root = unsafe { hw.device.CreateRootSignature(0, shaders[0]) }.map_err(runtime)?;
        let code = shaders
            .into_iter()
            .map(|shader| pipeline(&hw.device, &root, shader))
            .collect::<Result<_>>()?;
        Ok((gpu.adapter.cast().map_err(runtime)?, Self { root, code }))
    }
    pub(crate) fn bind<'a>(&'a self, gpu: &'a Compute, graph: Graph) -> Result<Solve<'a>> {
        let mut h = gpu.hw.lock().unwrap();
        let n = graph.rows.len();
        // Reuse the per-solve vector upload while streaming the graph.
        let input = h.upload(n * 24)?;
        let inputs = [
            h.copy_via(&input, bytemuck::cast_slice(&graph.rows))?,
            h.copy_via(&input, bytemuck::cast_slice(&graph.edges))?,
            h.copy_via(&input, bytemuck::cast_slice(&graph.diagonal))?,
        ];
        drop(graph);
        let alloc = |bytes: usize| h.buffer(bytes as u64, D3D12_HEAP_TYPE_DEFAULT, UAV);
        let read = |bytes: usize| {
            h.buffer(
                bytes as u64,
                D3D12_HEAP_TYPE_READBACK,
                D3D12_RESOURCE_STATE_COPY_DEST,
            )
        };
        Ok(Solve {
            nodes: n,
            gpu,
            kernels: self,
            graph: inputs,
            work: [
                alloc(n * 24)?,
                alloc(n * 24)?,
                alloc(n * 24)?,
                alloc(n * 24)?,
                alloc(n.div_ceil(GROUP) * 8)?,
                alloc(STATUS_BYTES)?,
                alloc(n * 8)?,
            ],
            input,
            result: read(n * 24)?,
            state: read(STATUS_BYTES)?,
        })
    }
}

fn read<T: Pod>(h: &mut Hardware, source: &Res, dest: &Res, out: &mut [T]) -> Result<()> {
    transition(&h.cmd, source, UAV, D3D12_RESOURCE_STATE_COPY_SOURCE);
    // SAFETY: Both resources span the exact output byte range. Fencing
    // the copy also completes all preceding dispatches in this batch.
    unsafe {
        h.cmd
            .CopyBufferRegion(dest, 0, source, 0, size_of_val(out) as u64)
    };
    transition(&h.cmd, source, D3D12_RESOURCE_STATE_COPY_SOURCE, UAV);
    h.finish()?;
    let data = Mapping::new(dest, size_of_val(out), false)?;
    // SAFETY: Nonoverlapping mapped bytes and an equally sized Pod slice.
    unsafe {
        ptr::copy_nonoverlapping(data.data, out.as_mut_ptr().cast::<u8>(), size_of_val(out));
    }
    Ok(())
}

impl Solve<'_> {
    pub(crate) fn solve(&self, t: f64, rhs: &mut [DVec3], cancel: &AtomicBool) -> Result<()> {
        assert_eq!(rhs.len(), self.nodes);
        let mut h = self.gpu.hw.lock().unwrap();
        // Only the first pass reads the RHS. Keep its upload alive through
        // the batch fences instead of making another local-memory copy.
        write_upload(&self.input, bytemuck::cast_slice(rhs))?;
        iterate(t, rhs.len(), cancel, |batch| {
            // SAFETY: The root signature matches b0, t0..3 and u0..6.
            // No recording escapes this batch. The UAV barrier orders all
            // writes before any subsequent pass, including reductions.
            unsafe {
                h.cmd.SetComputeRootSignature(&self.kernels.root);
                h.cmd
                    .SetComputeRoot32BitConstants(0, 4, batch.constants.as_ptr().cast(), 0);
                for (i, res) in self.graph.iter().chain([&self.input]).enumerate() {
                    h.cmd
                        .SetComputeRootShaderResourceView(i as u32 + 1, address(res));
                }
                for (i, res) in self.work.iter().enumerate() {
                    h.cmd
                        .SetComputeRootUnorderedAccessView(i as u32 + 5, address(res));
                }
                let barrier = D3D12_RESOURCE_BARRIER {
                    Type: D3D12_RESOURCE_BARRIER_TYPE_UAV,
                    Anonymous: D3D12_RESOURCE_BARRIER_0 {
                        UAV: MD::new(D3D12_RESOURCE_UAV_BARRIER {
                            pResource: MD::new(None),
                        }),
                    },
                    ..Default::default()
                };
                batch.passes(|i, groups| {
                    h.cmd.SetPipelineState(&self.kernels.code[i]);
                    h.cmd.Dispatch(groups, 1, 1);
                    h.cmd.ResourceBarrier(std::slice::from_ref(&barrier));
                });
            }
            let mut status = [0.; 5];
            read(&mut h, &self.work[5], &self.state, &mut status)?;
            Ok(status)
        })?;
        read(&mut h, &self.work[0], &self.result, rhs)
    }
}
