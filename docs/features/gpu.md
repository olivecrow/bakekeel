# Windows GPU selection

Use GPU acceleration and identify the API chosen for the job on the default hardware adapter.

Choose `params.backend` as `"cpu"` (default) or `"gpu"`. Both support 8- and 16-bit PNGs and multiple texture sets. GPU jobs support `normal_ts`, `normal_os`, `ao`, `curvature` and `thickness` in `high_to_low` and `lod0`. The six new [CPU maps](../usage.md#maps) return `GPU_MAP_UNSUPPORTED` (exit 2) if requested on GPU, including jobs combining CPU-only and GPU maps. For GPU omit the new visibility controls. Use the original metric thickness and four curvature probes. [Mixed pairs](mixed.md), custom visibility, hemisphere thickness and other probe counts return `GPU_QUALITY_UNSUPPORTED` for GPU map selections. Select `cpu` for the whole job or split requests into new directories. The Windows v0.1.0-beta.2 package includes both GPU paths.

A Windows GPU run uses the default hardware adapter. Jobs with AO try Direct3D 12, DXR tier 1.1 and shader model 6.5. Other maps share the paired projection code. Jobs without AO use Direct3D 11 directly. If the DXR probe or pipeline setup fails, the job automatically selects hardware Direct3D 11 feature level 11.0 before uploading the scene. This choice applies to every set in that job.

`describe --json` lists build support under `features` (`gpu`, optionally `dxr`) and `platform.gpu_apis` in preference order. `platform.gpu_api` is the first entry. Discovery, planning, previews and checks never open a GPU. Read the actual choice in successful `run` and result `check` replies, `keel_result.json` under `result`, or the top level of `bake_result.json`.

| Field | Meaning |
| --- | --- |
| `gpu_device` | Hardware adapter name. The backend remains `gpu` on either path. |
| `gpu_api` | `d3d12_dxr` for hardware AO queries or `d3d11` for compute tracing. |
| `gpu_fallback` | Present only when AO used D3D11. `dxr_unavailable` means the runtime, device or required features were unavailable. `dxr_init_failed` identifies a setup error. `dxr_not_built` means this binary has no DXR shader. |

With `auto_relief`, [normal adjustments](auto_relief.md) select CPU or GPU per source. This does not change the bake API.

Earlier GPU records omit the API and fallback fields. A missing backend in old records means CPU. CPU-only builds can verify either result format. If hardware tracing cannot start or fails during a bake, inspect `GPU_UNAVAILABLE`, `GPU_LIMIT` or `GPU_ERROR` and exit 1. GPU runs never switch to CPU or retry a partial bake. Use `"cpu"` explicitly for a CPU reference.

Try the [three-set job](texture_sets.md), [DXR selection](dxr.md) or [Windows build options](windows_build.md). See [Direct3D 11 measurements](../gpu.md) for the fallback path.

[All features](../usage.md)
