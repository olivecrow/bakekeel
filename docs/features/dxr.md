# DXR and Direct3D 11 fallback

Accelerate GPU ambient occlusion with hardware ray queries when available.

Set `params.backend` to `"gpu"` and include [AO](ao.md) in `params.maps`. DXR requires Direct3D 12, DXR tier 1.1 and shader model 6.5. Check for `dxr` in `describe --json` before relying on build support. The job uses one API for all sets.

Look for `result.gpu_api` equal to `d3d12_dxr`. If the device, runtime or initialization is unsuitable, BakeKeel automatically uses hardware `d3d11` before scene upload. GPU jobs without AO use D3D11 directly. A failure during baking ends the job. See [fallback codes](gpu.md) and [DXR measurements](../dxr.md).

[All features](../usage.md)
