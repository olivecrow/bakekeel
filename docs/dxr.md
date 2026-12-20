# DXR and multiple texture sets

[Run the three-set example](usage.md#three-texture-sets-in-one-job) or read the [Direct3D 11 baseline](gpu.md). These measurements used Windows source builds. The v0.1.0-beta.2 Windows package includes DXR and Direct3D 11.

## Device selection

GPU requests containing AO probe the default hardware adapter for [raytracing tier 1.1](https://learn.microsoft.com/en-us/windows/win32/api/d3d12/ne-d3d12-d3d12_raytracing_tier) and [shader model 6.5](https://learn.microsoft.com/en-us/windows/win32/api/d3d12/ns-d3d12-d3d12_feature_data_shader_model). BakeKeel loads D3D12 on demand. It selects one path before uploading the job and records that choice for all sets. A failed probe or pipeline initialization goes to D3D11. CPU requests and read-only checks never probe a device.

The shader projects onto the designated High mesh. Only AO uses inline ray queries. One acceleration structure covers every High triangle, allowing a part in another set to cast a shadow. DXR identifies the closest triangle. A second calculation on that triangle uses the same distance formula as the compute tracer to reduce 16-bit rounding differences. Both paths share the normal encoder, AO filter, padding and channel packing.

A job uploads the High scene and AO directions once. Each set gets its own Low mesh and image. The GPU can trace the next band while the CPU processes the previous band. A fence protects readback, cancellation and buffer reuse. A Rust `Baker` can retain the device and pipeline. It rebuilds the full scene on every request.

## Full 4K jobs

Windows x86-64, Ryzen 5 5600X, 12 worker threads, GeForce RTX 3070 8 GB, driver 621.40. Release builds used the same Rust source and locked dependencies. The default build reported `d3d12_dxr`. The build with `--no-default-features --features gpu` reported `d3d11` and `dxr_not_built`.

The main test projects a 257-part, 362,304-triangle assembly onto a 64-triangle sleeve. The three-set job adds two detailed sleeves with 32,768 and 131,072 High triangles. They sit beyond AO reach of each other. Each set writes 4096×4096 OpenGL +Y normals and linear AO with 2×2 spatial samples, 64 rays per sample, 20 mm reach, 25 mm front and rear and 8 px padding.

Each host retained one device. After a warm-up for each configuration, five rounds alternated execution order. Bake time runs from scene preparation through both PNG writes per set. Request time also includes reading inputs, integrity checks and publication. Both columns exclude process startup. All values below are medians in seconds on a shared desktop.

| Sets | Bits | D3D11 bake | DXR bake | Speedup | D3D11 request | DXR request |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 8 | 11.592 | 1.373 | 8.44× | 11.995 | 1.763 |
| 1 | 16 | 11.623 | 1.505 | 7.72× | 12.232 | 2.104 |
| 3 | 8 | 19.202 | 3.437 | 5.59× | 19.896 | 4.149 |
| 3 | 16 | 19.428 | 3.668 | 5.30× | 20.725 | 4.800 |

DXR finished first in all 20 timed pairs. The three sets cover 44,236,800 interior pixels and 176,947,200 spatial samples per job. No projections missed, hit the wrong mesh or landed on a backface. Every output digest and coverage count repeated across all six calls for each configuration. The CPU-only, D3D11 and DXR builds verified both manifest formats.

## Precision

For each surface, an independent double-precision ray tracer integrated 4,096 stratified interior texels, including 128 near the seam. Two independent shifts used 16,384 samples per texel for the assembly and ribbed sleeve, and 32,768 for the vented sleeve. These sample means describe the selected texels. Normal error uses decoded, normalized vectors in degrees. AO uses mean absolute error in the linear 0–1 range.

| DXR set | 8-bit normal | 16-bit normal | 8-bit AO | 16-bit AO |
| --- | ---: | ---: | ---: | ---: |
| Assembly | 0.224940° | 0.074384° | 0.00150649 | 0.00113530 |
| Ribbed | 0.148424° | 0.000880° | 0.00122909 | 0.00081224 |
| Vents | 0.157230° | 0.001582° | 0.00131100 | 0.00094666 |

Across all three sets the two GPU paths produced identical normal files at each depth. AO differed at 2,558 interior pixels by one code at 8 bits. At 16 bits, 26,786 pixels differed and 7 exceeded the equivalent of one 8-bit step. The largest difference was 283/65,535. These differences measure agreement between paths. The reference errors above measure accuracy. All six 16-bit outputs contained values outside the expanded 8-bit grid.

The largest sampled normal error on the assembly was about 37° at a thin fin boundary at both depths. More bits reduce quantization. They cannot resolve subpixel coverage missed by the 2×2 sampling grid.

## Memory

MiB per process. Each column summarizes five sampled peaks and five idle windows about 1.5 seconds after the reply, with the device still open. Values are medians. RAM is Windows working set. GPU memory is WDDM local allocation. Sampling every 5.5 ms can miss short peaks.

| Sets | Bits | D3D11 RAM peak → idle | DXR RAM peak → idle | D3D11 GPU peak → idle | DXR GPU peak → idle |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 8 | 149.3 → 68.5 | 291.3 → 210.9 | 76.7 → 76.7 | 118.1 → 58.8 |
| 1 | 16 | 214.1 → 68.8 | 331.9 → 180.6 | 76.7 → 76.7 | 118.1 → 58.8 |
| 3 | 8 | 176.9 → 81.1 | 273.5 → 177.6 | 147.9 → 147.9 | 145.0 → 58.8 |
| 3 | 16 | 229.1 → 81.7 | 325.4 → 177.7 | 115.0 → 115.0 | 145.0 → 58.8 |

Each host performed 24 full bakes. The DXR host retained 159.1 MiB of RAM and 58.8 MiB of local GPU memory after the last request. Dropping the baker returned local allocations to 0.0 MiB within 1.5 seconds. With the process still open 15 seconds later, RAM was 24.2 MiB. DXR used more peak RAM than D3D11 in these runs.

## Additional checks

- The [three-set example](../examples/job-gpu-sets.json) writes separate RGB normals and RGBA masks in 16-bit PNGs. The overlapping lid and base cast shadows. The isolated spare remains open.
- A separate regression test uses four pairs across three sets. Two pairs share an atlas. The current test checks both normal spaces, all three scalar maps, scalar inversion, 16-bit values between 8-bit codes, per-set coverage and invalid GPU records.
- A simulated DXR 1.0 capability report exercised D3D11 on real hardware. A test-only copy looked for an absent D3D12 runtime. The resulting CLI chose D3D11 without changing the job. The regular build has no static dependency on D3D12 or DXC.
- A Windows build-script test without DXC retained the D3D11 shader. Explicit, PATH and SDK discovery each embedded the same DXR shader.
- All 84 PNGs across 12 smaller test cases at both depths matched the CPU byte for byte. A two-set PolyKeel input also matched on all six 16-bit PNGs.
- A 20-set test produced 40 identical 16-bit PNGs across CPU, DXR, D3D11 and runtime fallback. Both manifests caught corruption in the last set. A projection failure in that set left no partial output.
- Each GPU path produced the same six 4K 16-bit files when baking the three separated sets together or independently. Cancelling after the first set was staged left no published or temporary files on either path.

The non-DXR hardware case used a simulated capability report and a real D3D11 device. A second physical adapter was not tested. Driver behavior, timing and near-edge rounding can differ on other machines.
