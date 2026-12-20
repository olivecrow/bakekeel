//! D3D11 bindings for the per-pair surface solver.
use super::*;
use crate::gpu::relief::{GROUP, Graph, STATUS_BYTES, iterate, precision, shaders};
use glam::DVec3;
use std::sync::atomic::AtomicBool;
use windows::Win32::Graphics::Dxgi::IDXGIAdapter3;

pub(crate) struct Kernels {
    code: Vec<ID3D11ComputeShader>,
    constants: ID3D11Buffer,
}

// The immediate context retains views even when their local handles drop.
// Clear on partial initialization, cancellation, a CPU retry and success.
struct Bindings<'a>(&'a Compute);
impl Drop for Bindings<'_> {
    fn drop(&mut self) {
        self.0.clear();
    }
}

pub(crate) struct Solve<'a> {
    nodes: usize,
    bindings: Bindings<'a>,
    kernels: &'a Kernels,
    input: ID3D11Buffer,
    solution: ID3D11Buffer,
    result: ID3D11Buffer,
    status: ID3D11Buffer,
    state: ID3D11Buffer,
}

impl Kernels {
    pub(crate) fn new(gpu: &Compute) -> Result<(IDXGIAdapter3, Self)> {
        let mut caps = D3D11_FEATURE_DATA_DOUBLES::default();
        // SAFETY: The structure matches the feature and is a live output slot.
        unsafe {
            gpu.device.CheckFeatureSupport(
                D3D11_FEATURE_DOUBLES,
                std::ptr::from_mut(&mut caps).cast(),
                size_of_val(&caps) as u32,
            )
        }
        .map_err(|_| precision())?;
        if !caps.DoublePrecisionFloatShaderOps.as_bool() {
            return Err(precision());
        }
        let dxgi: IDXGIDevice = gpu.device.cast().map_err(runtime)?;
        // SAFETY: GetAdapter returns an owned reference to this device's adapter.
        let adapter = unsafe { dxgi.GetAdapter() }
            .map_err(runtime)?
            .cast()
            .map_err(runtime)?;
        let mut code = Vec::new();
        for bytecode in shaders!(".cso") {
            let mut shader = None;
            // SAFETY: The embedded CS 5 bytecode lives throughout the call.
            unsafe {
                gpu.device
                    .CreateComputeShader(bytecode, None, Some(&mut shader))
            }
            .map_err(runtime)?;
            code.push(shader.ok_or_else(precision)?);
        }
        let constants = buffer(
            &gpu.device,
            D3D11_BUFFER_DESC {
                ByteWidth: 16,
                BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
                ..Default::default()
            },
            None,
        )?;
        Ok((adapter, Self { code, constants }))
    }

    pub(crate) fn bind<'a>(&'a self, gpu: &'a Compute, graph: Graph) -> Result<Solve<'a>> {
        let bindings = Bindings(gpu);
        let n = graph.rows.len();
        gpu.input(0, &graph.rows)?;
        gpu.input(1, &graph.edges)?;
        gpu.input(2, &graph.diagonal)?;
        drop(graph);
        let work = |slot: u32, count: usize, stride: usize| -> Result<ID3D11Buffer> {
            let buf = buffer(
                &gpu.device,
                D3D11_BUFFER_DESC {
                    ByteWidth: (count * stride) as u32,
                    StructureByteStride: stride as u32,
                    BindFlags: D3D11_BIND_UNORDERED_ACCESS.0 as u32,
                    MiscFlags: D3D11_RESOURCE_MISC_BUFFER_STRUCTURED.0 as u32,
                    ..Default::default()
                },
                None,
            )?;
            let mut view = None;
            // SAFETY: The workspace bound limits every byte length to u32.
            // Each distinct slot receives one view over its whole buffer.
            unsafe {
                gpu.device
                    .CreateUnorderedAccessView(&buf, None, Some(&mut view))
                    .map_err(runtime)?;
                gpu.context
                    .CSSetUnorderedAccessViews(slot, 1, Some(&view), None);
            }
            Ok(buf)
        };
        let staging = |bytes: usize| {
            buffer(
                &gpu.device,
                D3D11_BUFFER_DESC {
                    ByteWidth: bytes as u32,
                    Usage: D3D11_USAGE_STAGING,
                    CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                    ..Default::default()
                },
                None,
            )
        };
        let input = buffer(
            &gpu.device,
            D3D11_BUFFER_DESC {
                ByteWidth: (n * 24) as u32,
                StructureByteStride: 24,
                BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
                MiscFlags: D3D11_RESOURCE_MISC_BUFFER_STRUCTURED.0 as u32,
                ..Default::default()
            },
            None,
        )?;
        let mut view = None;
        // SAFETY: A default view spans the entire input vector at t3.
        unsafe {
            gpu.device
                .CreateShaderResourceView(&input, None, Some(&mut view))
                .map_err(runtime)?;
            gpu.context.CSSetShaderResources(3, Some(&[view]));
        }
        let solution = work(0, n, 24)?;
        for slot in 1..=3 {
            work(slot, n, 24)?;
        }
        work(4, n.div_ceil(GROUP), 8)?;
        let status = work(5, 5, 8)?;
        work(6, n, 8)?;
        // SAFETY: b0 matches the kernel's four 32-bit constants.
        unsafe {
            gpu.context
                .CSSetConstantBuffers(0, Some(&[Some(self.constants.clone())]));
        }
        Ok(Solve {
            nodes: n,
            bindings,
            kernels: self,
            input,
            solution,
            status,
            result: staging(n * 24)?,
            state: staging(STATUS_BYTES)?,
        })
    }
}

impl Solve<'_> {
    fn read<T: Pod>(
        &self,
        source: &ID3D11Buffer,
        staging: &ID3D11Buffer,
        out: &mut [T],
    ) -> Result<()> {
        let gpu = self.bindings.0;
        let mut map = D3D11_MAPPED_SUBRESOURCE::default();
        let mut desc = D3D11_BUFFER_DESC::default();
        // SAFETY: Paired buffers are created at identical sizes. Map waits
        // for the copy. The guard unmaps before any further context access.
        unsafe {
            staging.GetDesc(&mut desc);
            if desc.ByteWidth as usize != size_of_val(out) {
                return Err(fail(1, "GPU_ERROR", "Relief readback size"));
            }
            gpu.context.CopyResource(staging, source);
            gpu.context
                .Map(staging, 0, D3D11_MAP_READ, 0, Some(&mut map))
                .map_err(runtime)?;
            let _mapped = Mapped {
                context: &gpu.context,
                staging,
            };
            if map.pData.is_null() {
                return Err(fail(1, "GPU_ERROR", "Missing relief readback"));
            }
            std::ptr::copy_nonoverlapping(
                map.pData.cast::<u8>(),
                out.as_mut_ptr().cast::<u8>(),
                size_of_val(out),
            );
        }
        // SAFETY: This device owns the completed dispatch.
        unsafe { gpu.device.GetDeviceRemovedReason() }.map_err(runtime)
    }

    pub(crate) fn solve(&self, t: f64, rhs: &mut [DVec3], cancel: &AtomicBool) -> Result<()> {
        assert_eq!(rhs.len(), self.nodes);
        let gpu = self.bindings.0;
        // SAFETY: The preceding solve completed its readback before
        // this vector can be overwritten. It has the same node count.
        unsafe {
            gpu.context.UpdateSubresource(
                &self.input,
                0,
                None,
                bytemuck::cast_slice::<_, u8>(rhs).as_ptr().cast(),
                0,
                0,
            );
        }
        iterate(t, rhs.len(), cancel, |batch| {
            // SAFETY: All dispatches use the same bound graph and workspace.
            // The immediate context orders dependent UAV accesses.
            unsafe {
                if batch.first {
                    gpu.context.UpdateSubresource(
                        &self.kernels.constants,
                        0,
                        None,
                        bytemuck::bytes_of(&batch.constants).as_ptr().cast(),
                        0,
                        0,
                    );
                }
                batch.passes(|i, n| {
                    gpu.context.CSSetShader(&self.kernels.code[i], None);
                    gpu.context.Dispatch(n, 1, 1);
                });
            }
            let mut status = [0.; 5];
            self.read(&self.status, &self.state, &mut status)?;
            Ok(status)
        })?;
        self.read(&self.solution, &self.result, rhs)
    }
}
