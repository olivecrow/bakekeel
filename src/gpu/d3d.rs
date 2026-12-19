//! One owner drives a D3D11 immediate context. No window or software device.
//! A batch can retain the device and shader without retaining job bindings.
use super::{Constants, Output};
use crate::{Failure, Result, fail};
use bytemuck::Pod;
use windows::{
    Win32::Graphics::{
        Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_FEATURE_LEVEL_11_0},
        Direct3D11::*,
        Dxgi::IDXGIDevice,
    },
    core::{Error, Interface},
};

fn runtime(e: Error) -> Failure {
    fail(1, "GPU_ERROR", format!("Direct3D 11: {e}"))
}

pub(super) fn capacity<T>(count: usize) -> Result<()> {
    // A structured buffer has an element limit and a 32-bit byte width.
    // Let the device validate its own allocation budget at CreateBuffer.
    if count > 1usize << D3D11_REQ_BUFFER_RESOURCE_TEXEL_COUNT_2_TO_EXP
        || count > u32::MAX as usize / size_of::<T>()
    {
        return Err(fail(
            1,
            "GPU_LIMIT",
            "Scene exceeds the D3D11 buffer limits. Use params.backend=cpu.",
        ));
    }
    Ok(())
}

pub(crate) struct Compute {
    pub(super) name: String,
    shader: ID3D11ComputeShader,
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    constants: ID3D11Buffer,
}

fn buffer(
    device: &ID3D11Device,
    desc: D3D11_BUFFER_DESC,
    bytes: Option<&[u8]>,
) -> Result<ID3D11Buffer> {
    let initial = bytes.map(|b| {
        assert_eq!(b.len(), desc.ByteWidth as usize);
        D3D11_SUBRESOURCE_DATA {
            pSysMem: b.as_ptr().cast(),
            ..Default::default()
        }
    });
    let mut out = None;
    // SAFETY: Buffer data is copied synchronously and is exactly ByteWidth bytes.
    unsafe {
        device.CreateBuffer(
            &desc,
            initial.as_ref().map(std::ptr::from_ref),
            Some(&mut out),
        )
    }
    .map_err(runtime)?;
    out.ok_or_else(|| fail(1, "GPU_ERROR", "Missing Direct3D buffer"))
}

impl Compute {
    pub fn new() -> Result<Self> {
        let (mut device, mut context) = (None, None);
        // SAFETY: Valid output slots and a single requested feature level.
        // D3D_DRIVER_TYPE_HARDWARE disallows WARP and the reference rasterizer.
        unsafe {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                Default::default(),
                D3D11_CREATE_DEVICE_FLAG(0),
                Some(&[D3D_FEATURE_LEVEL_11_0]),
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )
        }
        .map_err(|e| {
            fail(
                1,
                "GPU_UNAVAILABLE",
                format!("D3D11 hardware required: {e}"),
            )
        })?;
        let (Some(device), Some(context)) = (device, context) else {
            return Err(fail(
                1,
                "GPU_UNAVAILABLE",
                "Missing D3D11 device or context",
            ));
        };
        let dxgi: IDXGIDevice = device.cast().map_err(runtime)?;
        // SAFETY: The adapter and description are returned by value with owned lifetimes.
        let desc = unsafe { dxgi.GetAdapter().and_then(|a| a.GetDesc()) }.map_err(runtime)?;
        let n = desc
            .Description
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(desc.Description.len());
        let name = String::from_utf16_lossy(&desc.Description[..n]);
        let code = include_bytes!(concat!(env!("OUT_DIR"), "/bake.cso"));
        let mut shader = None;
        let constants = buffer(
            &device,
            D3D11_BUFFER_DESC {
                ByteWidth: size_of::<Constants>() as u32,
                BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
                ..Default::default()
            },
            None,
        )?;
        // SAFETY: Embedded compute bytecode has a fixed lifetime and valid length.
        unsafe { device.CreateComputeShader(code, None, Some(&mut shader)) }.map_err(runtime)?;
        let shader = shader.ok_or_else(|| fail(1, "GPU_ERROR", "Missing compute shader"))?;
        Ok(Self {
            device,
            context,
            constants,
            shader,
            name,
        })
    }

    pub fn bind(&mut self) {
        // SAFETY: Both objects were created on this device, with the same constant slots.
        unsafe {
            self.context.CSSetShader(&self.shader, None);
            self.context
                .CSSetConstantBuffers(0, Some(&[Some(self.constants.clone())]));
        }
    }

    pub fn clear(&mut self) {
        // SAFETY: Exclusive access to the immediate context. Release the references
        // it holds to High, Low, directions, bins and all output buffers.
        unsafe {
            self.context.ClearState();
            self.context.Flush();
        }
    }

    pub fn input<T: Pod>(&self, slot: u32, data: &[T]) -> Result<()> {
        capacity::<T>(data.len())?;
        let bytes = bytemuck::cast_slice(data);
        let desc = D3D11_BUFFER_DESC {
            ByteWidth: bytes.len() as u32,
            StructureByteStride: size_of::<T>() as u32,
            Usage: D3D11_USAGE_IMMUTABLE,
            BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
            MiscFlags: D3D11_RESOURCE_MISC_BUFFER_STRUCTURED.0 as u32,
            ..Default::default()
        };
        let buf = buffer(&self.device, desc, Some(bytes))?;
        let mut view = None;
        // SAFETY: A default view spans this entire structured resource.
        unsafe {
            self.device
                .CreateShaderResourceView(&buf, None, Some(&mut view))
                .map_err(runtime)?;
            self.context.CSSetShaderResources(slot, Some(&[view]));
        }
        Ok(())
    }

    pub(super) fn output(&self, pixels: usize) -> Result<Readback<'_>> {
        capacity::<Output>(pixels)?;
        let bytes = (pixels * size_of::<Output>()) as u32;
        let target = buffer(
            &self.device,
            D3D11_BUFFER_DESC {
                ByteWidth: bytes,
                StructureByteStride: size_of::<Output>() as u32,
                BindFlags: D3D11_BIND_UNORDERED_ACCESS.0 as u32,
                MiscFlags: D3D11_RESOURCE_MISC_BUFFER_STRUCTURED.0 as u32,
                ..Default::default()
            },
            None,
        )?;
        let staging = buffer(
            &self.device,
            D3D11_BUFFER_DESC {
                ByteWidth: bytes,
                Usage: D3D11_USAGE_STAGING,
                CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                ..Default::default()
            },
            None,
        )?;
        let mut view = None;
        // SAFETY: One valid UAV slot, with lifetime retained by the context.
        unsafe {
            self.device
                .CreateUnorderedAccessView(&target, None, Some(&mut view))
                .map_err(runtime)?;
            self.context
                .CSSetUnorderedAccessViews(0, 1, Some(&view), None);
        }
        Ok(Readback {
            gpu: self,
            target,
            staging,
            pixels,
        })
    }
}
impl Drop for Compute {
    fn drop(&mut self) {
        self.clear();
    }
}

pub(super) struct Readback<'a> {
    gpu: &'a Compute,
    target: ID3D11Buffer,
    staging: ID3D11Buffer,
    pixels: usize,
}

struct Mapped<'a> {
    context: &'a ID3D11DeviceContext,
    staging: &'a ID3D11Buffer,
}
impl Drop for Mapped<'_> {
    fn drop(&mut self) {
        // SAFETY: Constructed once per successful Map, after all submitted work.
        unsafe { self.context.Unmap(self.staging, 0) };
    }
}

impl Readback<'_> {
    pub fn dispatch(&mut self, settings: &Constants, groups: u32) {
        // SAFETY: The entire constant buffer is initialized, with verified Pod layout.
        unsafe {
            self.gpu.context.UpdateSubresource(
                &self.gpu.constants,
                0,
                None,
                bytemuck::bytes_of(settings).as_ptr().cast(),
                0,
                0,
            );
            self.gpu.context.Dispatch(groups, 1, 1);
        }
    }

    // Even one row can take dozens of dispatches at 8x8 AA and 4096 rays.
    // Fence long rows so cancellation cannot leave a long queue on the GPU.
    pub fn wait(&self, cancel: &std::sync::atomic::AtomicBool) -> Result<()> {
        let desc = D3D11_QUERY_DESC {
            Query: D3D11_QUERY_EVENT,
            MiscFlags: 0,
        };
        let mut query = None;
        let ctx = &self.gpu.context;
        // SAFETY: The event owns no borrowed resources. Its result is a 32-bit BOOL.
        unsafe {
            self.gpu
                .device
                .CreateQuery(&desc, Some(&mut query))
                .map_err(runtime)?;
            let query = query.ok_or_else(|| fail(1, "GPU_ERROR", "Missing GPU event"))?;
            ctx.End(&query);
            ctx.Flush();
            let mut ready = 0u32;
            while ready == 0 {
                crate::cancelled(cancel)?;
                ctx.GetData(
                    &query,
                    Some((&raw mut ready).cast()),
                    4,
                    D3D11_ASYNC_GETDATA_DONOTFLUSH.0 as u32,
                )
                .map_err(runtime)?;
                if ready == 0 {
                    std::thread::sleep(std::time::Duration::from_millis(1));
                }
            }
        }
        Ok(())
    }

    pub fn copy(&mut self) {
        // SAFETY: The staging and output resources have equal byte widths.
        unsafe {
            self.gpu.context.CopyResource(&self.staging, &self.target);
        }
    }

    pub fn read<R>(
        &mut self,
        pixels: usize,
        process: impl FnOnce(&[Output]) -> Result<R>,
    ) -> Result<R> {
        assert!(pixels <= self.pixels);
        let ctx = &self.gpu.context;
        let mut region = D3D11_MAPPED_SUBRESOURCE::default();
        // SAFETY: Blocking Map waits for the preceding copy of this band.
        // A following dispatch can write to the separate output buffer.
        unsafe {
            ctx.Map(&self.staging, 0, D3D11_MAP_READ, 0, Some(&mut region))
                .map_err(runtime)?;
            let _guard = Mapped {
                context: ctx,
                staging: &self.staging,
            };
            self.gpu.device.GetDeviceRemovedReason().map_err(runtime)?;
            if region.pData.is_null() || !region.pData.cast::<Output>().is_aligned() {
                return Err(fail(1, "GPU_ERROR", "Invalid GPU readback"));
            }
            // The callback cannot return a reference into the mapped memory.
            let pixels = std::slice::from_raw_parts(region.pData.cast::<Output>(), pixels);
            process(pixels)
        }
    }
}
