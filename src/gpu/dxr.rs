//! Inline DXR 1.1 AO queries. Primary projections, curvature and thickness
//! use the same paired hierarchy as D3D11. One BLAS and one TLAS cover all
//! High meshes for the lifetime of a single job, across all texture sets.
pub(super) mod relief;
use super::{Block, Constants, Triangle, capacity};
use crate::{Failure, Result, cancelled, fail};
use bytemuck::Pod;
use std::{
    mem::ManuallyDrop as MD,
    ptr,
    sync::{Mutex, atomic::AtomicBool},
};
use windows::{
    Win32::{
        Foundation::{FARPROC, HANDLE, HMODULE},
        Graphics::{
            Direct3D::D3D_FEATURE_LEVEL_12_0,
            Direct3D12::*,
            Dxgi::{
                Common::*, CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, IDXGIAdapter1,
                IDXGIFactory1,
            },
        },
        System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW},
    },
    core::{Error, IUnknown, Interface, Owned, s, w},
};

fn runtime(e: Error) -> Failure {
    fail(1, "GPU_ERROR", format!("D3D12: {e}"))
}
fn unavailable(detail: impl std::fmt::Display) -> Failure {
    fail(1, "GPU_UNAVAILABLE", format!("DXR: {detail}"))
}
fn limit() -> Failure {
    fail(1, "GPU_LIMIT", "Invalid or oversized DXR buffer")
}

// Loading D3D12 at process startup would prevent fallback on systems
// without the runtime, even for CPU jobs. Only search the system directory.
struct Runtime(Owned<HMODULE>);
// SAFETY: LoadLibrary handles are process-wide and can be freed from any
// thread. The module reference outlives all COM objects created through it.
unsafe impl Send for Runtime {}

impl Runtime {
    fn load() -> Result<Self> {
        // SAFETY: LoadLibraryExW gives us a new owned reference.
        unsafe {
            let module = LoadLibraryExW(w!("d3d12.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32)
                .map_err(unavailable)?;
            Ok(Self(Owned::new(module)))
        }
    }

    fn device(&self, adapter: &IDXGIAdapter1) -> Result<ID3D12Device5> {
        let adapter: IUnknown = adapter.cast().map_err(unavailable)?;
        let mut out: Option<ID3D12Device5> = None;
        // SAFETY: The SDK signature matches this named export. The adapter
        // and the output slot stay alive for the duration of the call.
        unsafe {
            let symbol = GetProcAddress(*self.0, s!("D3D12CreateDevice"));
            let create = std::mem::transmute::<FARPROC, PFN_D3D12_CREATE_DEVICE>(symbol)
                .ok_or_else(|| unavailable("D3D12CreateDevice missing"))?;
            create(
                (&adapter).into(),
                D3D_FEATURE_LEVEL_12_0,
                &ID3D12Device5::IID,
                ptr::from_mut(&mut out).cast(),
            )
            .ok()
            .map_err(unavailable)?;
        }
        out.ok_or_else(|| unavailable("Missing D3D12 device"))
    }
}

pub(super) fn required_features(
    tier: D3D12_RAYTRACING_TIER,
    model: D3D_SHADER_MODEL,
) -> Result<()> {
    if tier.0 < D3D12_RAYTRACING_TIER_1_1.0 || model.0 < D3D_SHADER_MODEL_6_5.0 {
        return Err(unavailable("DXR tier 1.1 and shader model 6.5 required"));
    }
    Ok(())
}

fn check_features(device: &ID3D12Device5) -> Result<()> {
    let mut options = D3D12_FEATURE_DATA_D3D12_OPTIONS5::default();
    let mut shader = D3D12_FEATURE_DATA_SHADER_MODEL {
        HighestShaderModel: D3D_SHADER_MODEL_6_5,
    };
    // SAFETY: The feature IDs, buffer types and sizes match the SDK.
    unsafe {
        device
            .CheckFeatureSupport(
                D3D12_FEATURE_D3D12_OPTIONS5,
                ptr::from_mut(&mut options).cast(),
                size_of_val(&options) as u32,
            )
            .map_err(unavailable)?;
        device
            .CheckFeatureSupport(
                D3D12_FEATURE_SHADER_MODEL,
                ptr::from_mut(&mut shader).cast(),
                size_of_val(&shader) as u32,
            )
            .map_err(unavailable)?;
    }
    required_features(options.RaytracingTier, shader.HighestShaderModel)
}

struct Hardware {
    device: ID3D12Device5,
    allocator: ID3D12CommandAllocator,
    queue: ID3D12CommandQueue,
    cmd: ID3D12GraphicsCommandList4,
    fence: ID3D12Fence,
    stamp: u64,
    root: ID3D12RootSignature,
    pipe: ID3D12PipelineState,
    inputs: [Option<ID3D12Resource>; 12],
    bottom: Option<ID3D12Resource>,
    // Rust drops fields in declaration order. Unload D3D12 last.
    _runtime: Runtime,
}
pub(crate) struct Compute {
    pub(super) name: String,
    adapter: IDXGIAdapter1,
    hw: Mutex<Hardware>,
}
type Res = ID3D12Resource;
const UAV: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_UNORDERED_ACCESS;
const RAY: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_RAYTRACING_ACCELERATION_STRUCTURE;
const SHADER: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE;
fn address(r: &Res) -> u64 {
    // SAFETY: All resources created here are live buffer resources.
    unsafe { r.GetGPUVirtualAddress() }
}
fn transition(
    cmd: &ID3D12GraphicsCommandList4,
    r: &Res,
    before: D3D12_RESOURCE_STATES,
    after: D3D12_RESOURCE_STATES,
) {
    let mut b = D3D12_RESOURCE_BARRIER {
        Type: D3D12_RESOURCE_BARRIER_TYPE_TRANSITION,
        Anonymous: D3D12_RESOURCE_BARRIER_0 {
            Transition: MD::new(D3D12_RESOURCE_TRANSITION_BARRIER {
                pResource: MD::new(Some(r.clone())),
                Subresource: D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES,
                StateBefore: before,
                StateAfter: after,
            }),
        },
        ..Default::default()
    };
    // SAFETY: The active union member is Transition. Drop the cloned
    // reference once the command list has copied the barrier.
    unsafe {
        cmd.ResourceBarrier(std::slice::from_ref(&b));
        MD::drop(&mut (*b.Anonymous.Transition).pResource);
    }
}
struct Mapping<'a> {
    resource: &'a Res,
    data: *mut u8,
    written: D3D12_RANGE,
}
impl<'a> Mapping<'a> {
    fn new(resource: &'a Res, len: usize, write: bool) -> Result<Self> {
        let range = D3D12_RANGE { Begin: 0, End: len };
        let empty = D3D12_RANGE::default();
        let read = if write { empty } else { range };
        let mut data = ptr::null_mut();
        // SAFETY: One buffer subresource. Callers bound len by its allocation.
        unsafe {
            resource
                .Map(0, Some(&read), Some(&mut data))
                .map_err(runtime)?
        };
        let mapped = Self {
            resource,
            data: data.cast(),
            written: if write { range } else { empty },
        };
        if data.is_null() {
            return Err(fail(1, "GPU_ERROR", "Invalid D3D12 mapping"));
        }
        Ok(mapped)
    }
}
impl Drop for Mapping<'_> {
    fn drop(&mut self) {
        // SAFETY: Each successful Map gets exactly one Unmap, even on unwind.
        unsafe { self.resource.Unmap(0, Some(&self.written)) };
    }
}

fn write_upload(upload: &Res, bytes: &[u8]) -> Result<()> {
    let mapped = Mapping::new(upload, bytes.len(), true)?;
    // SAFETY: A separate allocation mapped for this byte range. Any
    // preceding use by the GPU was fenced before this call.
    unsafe { ptr::copy_nonoverlapping(bytes.as_ptr(), mapped.data, bytes.len()) };
    Ok(())
}

impl Hardware {
    fn buffer(
        &self,
        bytes: u64,
        heap: D3D12_HEAP_TYPE,
        state: D3D12_RESOURCE_STATES,
    ) -> Result<Res> {
        if bytes == 0 || bytes > u32::MAX as u64 {
            return Err(limit());
        }
        let props = D3D12_HEAP_PROPERTIES {
            Type: heap,
            CreationNodeMask: 1,
            VisibleNodeMask: 1,
            ..Default::default()
        };
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
            Width: bytes.max(256),
            Height: 1,
            DepthOrArraySize: 1,
            MipLevels: 1,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
            Flags: if state == UAV || state == RAY {
                D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS
            } else {
                D3D12_RESOURCE_FLAG_NONE
            },
            ..Default::default()
        };
        let mut out = None;
        // SAFETY: All descriptors are live for this call. The device
        // validates heap type, resource state and allocation size.
        unsafe {
            self.device.CreateCommittedResource(
                &props,
                D3D12_HEAP_FLAG_NONE,
                &desc,
                state,
                None,
                &mut out,
            )
        }
        .map_err(runtime)?;
        out.ok_or_else(|| fail(1, "GPU_ERROR", "Missing D3D12 resource"))
    }
    fn upload(&self, bytes: usize) -> Result<Res> {
        self.buffer(
            bytes as u64,
            D3D12_HEAP_TYPE_UPLOAD,
            D3D12_RESOURCE_STATE_GENERIC_READ,
        )
    }
    fn stage(&self, bytes: &[u8]) -> Result<Res> {
        let upload = self.upload(bytes.len())?;
        write_upload(&upload, bytes)?;
        Ok(upload)
    }
    fn finish(&mut self) -> Result<()> {
        self.launch()?;
        self.complete()
    }
    fn launch(&mut self) -> Result<()> {
        // SAFETY: One list, allocator and queue. Callers keep every resource
        // referenced by the recording alive until the fence has completed.
        unsafe {
            self.cmd.Close().map_err(runtime)?;
            self.queue
                .ExecuteCommandLists(&[Some(self.cmd.cast().map_err(runtime)?)]);
            self.stamp += 1;
            self.queue
                .Signal(&self.fence, self.stamp)
                .map_err(runtime)?;
        }
        Ok(())
    }
    fn complete(&mut self) -> Result<()> {
        // SAFETY: Wait for the latest signal before resetting the allocator.
        unsafe {
            // A null event blocks on the fence and needs no polling thread.
            if self
                .fence
                .SetEventOnCompletion(self.stamp, HANDLE::default())
                .is_err()
            {
                // Event allocation can fail even though the command list is
                // executing. Do not release resources while still in use.
                while self.fence.GetCompletedValue() < self.stamp {
                    self.device.GetDeviceRemovedReason().map_err(runtime)?;
                    std::thread::sleep(std::time::Duration::from_millis(1));
                }
            }
            self.device.GetDeviceRemovedReason().map_err(runtime)?;
            self.allocator.Reset().map_err(runtime)?;
            self.cmd
                .Reset(&self.allocator, &self.pipe)
                .map_err(runtime)?;
        }
        Ok(())
    }
    fn copy_to_local(&mut self, bytes: &[u8]) -> Result<Res> {
        let upload = self.upload(bytes.len())?;
        self.copy_via(&upload, bytes)
    }

    fn copy_via(&mut self, upload: &Res, bytes: &[u8]) -> Result<Res> {
        let local = self.buffer(
            bytes.len() as u64,
            D3D12_HEAP_TYPE_DEFAULT,
            D3D12_RESOURCE_STATE_COPY_DEST,
        )?;
        // SAFETY: This device created both buffers. Each part fits the
        // upload and a disjoint destination range. Fence before reusing.
        let capacity = unsafe { upload.GetDesc() }.Width as usize;
        let mut offset = 0;
        for part in bytes.chunks(capacity) {
            write_upload(upload, part)?;
            unsafe {
                self.cmd
                    .CopyBufferRegion(&local, offset, upload, 0, part.len() as u64)
            };
            offset += part.len() as u64;
            if offset == bytes.len() as u64 {
                transition(&self.cmd, &local, D3D12_RESOURCE_STATE_COPY_DEST, SHADER);
            }
            self.finish()?;
        }
        Ok(local)
    }

    fn make_bvh(
        &mut self,
        input: D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS,
    ) -> Result<Res> {
        let mut sizes = D3D12_RAYTRACING_ACCELERATION_STRUCTURE_PREBUILD_INFO::default();
        // SAFETY: The geometry descriptor or instance buffer supplied by
        // scene() stays alive through the build and fence.
        unsafe {
            self.device
                .GetRaytracingAccelerationStructurePrebuildInfo(&input, &mut sizes)
        };
        let out = self.buffer(sizes.ResultDataMaxSizeInBytes, D3D12_HEAP_TYPE_DEFAULT, RAY)?;
        let scratch = self.buffer(sizes.ScratchDataSizeInBytes, D3D12_HEAP_TYPE_DEFAULT, UAV)?;
        let build = D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_DESC {
            DestAccelerationStructureData: address(&out),
            Inputs: input,
            SourceAccelerationStructureData: 0,
            ScratchAccelerationStructureData: address(&scratch),
        };
        // SAFETY: The two committed buffers use the sizes above and the
        // required states. Order all subsequent traversals after this build.
        unsafe {
            self.cmd.BuildRaytracingAccelerationStructure(&build, None);
            self.cmd.ResourceBarrier(&[D3D12_RESOURCE_BARRIER {
                Type: D3D12_RESOURCE_BARRIER_TYPE_UAV,
                Anonymous: D3D12_RESOURCE_BARRIER_0 {
                    UAV: MD::new(D3D12_RESOURCE_UAV_BARRIER {
                        pResource: MD::new(None),
                    }),
                },
                ..Default::default()
            }]);
        }
        self.finish()?;
        Ok(out)
    }
    fn scene(&mut self, triangles: &[Triangle], cancel: &AtomicBool) -> Result<()> {
        type Vertices = [[f32; 3]; 3];
        // Write directly into upload memory. No additional full mesh copy.
        let bytes = triangles
            .len()
            .checked_mul(size_of::<Vertices>())
            .ok_or_else(limit)?;
        let vertex = self.upload(bytes)?;
        let count = (triangles.len() * 3) as u32;
        {
            let mapped = Mapping::new(&vertex, bytes, true)?;
            for (i, t) in triangles.iter().enumerate() {
                if i.is_multiple_of(16384) {
                    cancelled(cancel)?;
                }
                let vertices: Vertices = [
                    t.a,
                    std::array::from_fn(|j| t.a[j] + t.e[j]),
                    std::array::from_fn(|j| t.a[j] + t.f[j]),
                ];
                // SAFETY: The allocation has one triple per triangle. No
                // reads or references into write-combined memory are needed.
                unsafe {
                    mapped
                        .data
                        .cast::<Vertices>()
                        .add(i)
                        .write_unaligned(vertices)
                };
            }
        }
        let geometry = D3D12_RAYTRACING_GEOMETRY_DESC {
            Type: D3D12_RAYTRACING_GEOMETRY_TYPE_TRIANGLES,
            Flags: D3D12_RAYTRACING_GEOMETRY_FLAG_OPAQUE,
            Anonymous: D3D12_RAYTRACING_GEOMETRY_DESC_0 {
                Triangles: D3D12_RAYTRACING_GEOMETRY_TRIANGLES_DESC {
                    VertexFormat: DXGI_FORMAT_R32G32B32_FLOAT,
                    VertexBuffer: D3D12_GPU_VIRTUAL_ADDRESS_AND_STRIDE {
                        StartAddress: address(&vertex),
                        StrideInBytes: 12,
                    },
                    VertexCount: count,
                    ..Default::default()
                },
            },
        };
        let bottom = self.make_bvh(D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS {
            Type: D3D12_RAYTRACING_ACCELERATION_STRUCTURE_TYPE_BOTTOM_LEVEL,
            Flags: D3D12_RAYTRACING_ACCELERATION_STRUCTURE_BUILD_FLAG_PREFER_FAST_TRACE,
            NumDescs: 1,
            DescsLayout: D3D12_ELEMENTS_LAYOUT_ARRAY,
            Anonymous: D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS_0 {
                pGeometryDescs: &geometry,
            },
        })?;
        drop(vertex);
        cancelled(cancel)?;
        #[repr(C)]
        #[derive(Clone, Copy, bytemuck::Zeroable, bytemuck::Pod)]
        struct Instance {
            transform: [f32; 12],
            mask: u32,
            flags: u32,
            accel: u64,
        }
        const _: () = assert!(size_of::<Instance>() == size_of::<D3D12_RAYTRACING_INSTANCE_DESC>());
        let inst = Instance {
            transform: [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0.],
            mask: 0xff000000,
            // The default DXR winding matches the front faces used in the software triangle test.
            flags: 0,
            accel: address(&bottom),
        };
        let instance = self.stage(bytemuck::bytes_of(&inst))?;
        let top = self.make_bvh(D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS {
            Type: D3D12_RAYTRACING_ACCELERATION_STRUCTURE_TYPE_TOP_LEVEL,
            Flags: D3D12_RAYTRACING_ACCELERATION_STRUCTURE_BUILD_FLAG_PREFER_FAST_TRACE,
            NumDescs: 1,
            DescsLayout: D3D12_ELEMENTS_LAYOUT_ARRAY,
            Anonymous: D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS_0 {
                InstanceDescs: address(&instance),
            },
        })?;
        self.inputs[9] = Some(top);
        self.bottom = Some(bottom);
        Ok(())
    }
}

fn pipeline(
    device: &ID3D12Device5,
    root: &ID3D12RootSignature,
    shader: &[u8],
) -> Result<ID3D12PipelineState> {
    // SAFETY: The embedded shader and its root remain live during the
    // synchronous call. Drop the temporary COM reference exactly once.
    unsafe {
        let mut p = D3D12_COMPUTE_PIPELINE_STATE_DESC {
            pRootSignature: MD::new(Some(root.clone())),
            CS: D3D12_SHADER_BYTECODE {
                pShaderBytecode: shader.as_ptr().cast(),
                BytecodeLength: shader.len(),
            },
            ..Default::default()
        };
        let pipe = device.CreateComputePipelineState::<ID3D12PipelineState>(&p);
        MD::drop(&mut p.pRootSignature);
        pipe.map_err(runtime)
    }
}

impl Compute {
    pub fn new() -> Result<Self> {
        let module = Runtime::load()?;
        // SAFETY: Only the default hardware adapter is used. Descriptors
        // and shader bytes live through each call. Keep all COM objects
        // within the module lifetime, including on failed initialization.
        unsafe {
            let f: IDXGIFactory1 = CreateDXGIFactory1().map_err(unavailable)?;
            let adapter = f.EnumAdapters1(0).map_err(unavailable)?;
            let desc = adapter.GetDesc1().map_err(unavailable)?;
            if desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 {
                return Err(unavailable("Default adapter is software"));
            }
            let end = desc
                .Description
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(desc.Description.len());
            let name = String::from_utf16_lossy(&desc.Description[..end]);
            let device = module.device(&adapter)?;
            check_features(&device)?;
            let shader = include_bytes!(concat!(env!("OUT_DIR"), "/bake.dxil"));
            let root: ID3D12RootSignature =
                device.CreateRootSignature(0, shader).map_err(runtime)?;
            let pipe = pipeline(&device, &root, shader)?;
            let ty = D3D12_COMMAND_LIST_TYPE_DIRECT;
            let allocator: ID3D12CommandAllocator =
                device.CreateCommandAllocator(ty).map_err(runtime)?;
            let queue: ID3D12CommandQueue = device
                .CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC {
                    Type: ty,
                    ..Default::default()
                })
                .map_err(runtime)?;
            let cmd: ID3D12GraphicsCommandList4 = device
                .CreateCommandList(0, ty, &allocator, &pipe)
                .map_err(runtime)?;
            let fence = device
                .CreateFence(0, D3D12_FENCE_FLAG_NONE)
                .map_err(runtime)?;
            Ok(Self {
                name,
                adapter,
                hw: Mutex::new(Hardware {
                    device,
                    allocator,
                    queue,
                    cmd,
                    fence,
                    stamp: 0,
                    root,
                    pipe,
                    inputs: Default::default(),
                    bottom: None,
                    _runtime: module,
                }),
            })
        }
    }
    pub fn scene(&self, triangles: &[Triangle], cancel: &AtomicBool) -> Result<()> {
        self.hw.lock().unwrap().scene(triangles, cancel)
    }
    pub fn clear(&mut self) {
        if let Ok(hw) = self.hw.get_mut() {
            hw.inputs = Default::default();
            hw.bottom = None;
        }
    }
    pub fn input<T: Pod>(&self, slot: u32, data: &[T]) -> Result<()> {
        capacity::<T>(data.len())?;
        let mut hw = self.hw.lock().unwrap();
        let bytes: &[u8] = bytemuck::cast_slice(data);
        let res = if slot >= 7 {
            hw.stage(bytes)?
        } else {
            hw.copy_to_local(bytes)?
        };
        hw.inputs[slot as usize] = Some(res);
        Ok(())
    }
    pub(super) fn output(&self, blocks: usize) -> Result<Readback<'_>> {
        capacity::<Block>(blocks)?;
        let bytes = (blocks * size_of::<Block>()) as u64;
        let hw = self.hw.lock().unwrap();
        let target = hw.buffer(bytes, D3D12_HEAP_TYPE_DEFAULT, UAV)?;
        let staging = hw.buffer(
            bytes,
            D3D12_HEAP_TYPE_READBACK,
            D3D12_RESOURCE_STATE_COPY_DEST,
        )?;
        Ok(Readback {
            gpu: self,
            target,
            staging,
            blocks,
            in_flight: false,
        })
    }
}
pub(super) struct Readback<'a> {
    gpu: &'a Compute,
    target: Res,
    staging: Res,
    blocks: usize,
    in_flight: bool,
}
impl Readback<'_> {
    pub fn dispatch(&mut self, s: &Constants, count: u32) {
        let h = self.gpu.hw.lock().unwrap();
        let base = address(h.inputs[0].as_ref().unwrap());
        const _: () = assert!(size_of::<Constants>() == 16 * 4);
        // SAFETY: The embedded root signature has 16 constants, SRVs t0..t11
        // and UAV u0. Only unused optional SRVs receive a placeholder address.
        // Inputs live through the band fence. Dispatch ranges never overlap.
        unsafe {
            h.cmd.SetComputeRootSignature(&h.root);
            for (i, r) in h.inputs.iter().enumerate() {
                h.cmd.SetComputeRootShaderResourceView(
                    1 + i as u32,
                    r.as_ref().map(address).unwrap_or(base),
                );
            }
            h.cmd.SetComputeRootUnorderedAccessView(
                1 + h.inputs.len() as u32,
                address(&self.target),
            );
            h.cmd
                .SetComputeRoot32BitConstants(0, 16, ptr::from_ref(s).cast(), 0);
            h.cmd.Dispatch(count, 1, 1);
        }
    }
    pub fn wait(&mut self, cancel: &AtomicBool) -> Result<()> {
        self.gpu.hw.lock().unwrap().finish()?;
        cancelled(cancel)
    }
    // The next dispatch only writes target. The host may simultaneously
    // read the previous copy from staging, with no second full-sized buffer.
    pub fn launch(&mut self) -> Result<()> {
        self.gpu.hw.lock().unwrap().launch()?;
        self.in_flight = true;
        Ok(())
    }
    pub fn copy(&mut self) -> Result<()> {
        let mut hw = self.gpu.hw.lock().unwrap();
        debug_assert!(self.in_flight);
        hw.complete()?;
        self.in_flight = false;
        transition(&hw.cmd, &self.target, UAV, D3D12_RESOURCE_STATE_COPY_SOURCE);
        // SAFETY: Equal buffer sizes and both resources live through finish().
        unsafe { hw.cmd.CopyResource(&self.staging, &self.target) };
        transition(&hw.cmd, &self.target, D3D12_RESOURCE_STATE_COPY_SOURCE, UAV);
        hw.finish()
    }
    pub fn read<R>(
        &mut self,
        blocks: usize,
        process: impl FnOnce(&[Block]) -> Result<R>,
    ) -> Result<R> {
        assert!(blocks <= self.blocks);
        let mapped = Mapping::new(&self.staging, blocks * size_of::<Block>(), false)?;
        let data = mapped.data.cast::<Block>();
        if !data.is_aligned() {
            return Err(fail(1, "GPU_ERROR", "Unaligned D3D12 readback"));
        }
        // SAFETY: copy() fenced this many shader-written records. The
        // callback cannot retain a borrow beyond the read-only mapping.
        process(unsafe { std::slice::from_raw_parts(data, blocks) })
    }
}

impl Drop for Readback<'_> {
    fn drop(&mut self) {
        // Cancellation or CPU errors may skip the next copy. Fence the last
        // submitted dispatch before any set or scene resources can drop.
        if self.in_flight {
            let mut hw = self.gpu.hw.lock().unwrap_or_else(|e| e.into_inner());
            let _ = hw.complete();
        }
    }
}
