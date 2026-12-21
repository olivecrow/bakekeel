# CPU and Direct3D 11 measurements

These measurements predate the automatic DXR path. See [DXR and multi-set results](dxr.md) for the integrated build. The example at the end uses the current selection rules.

Use the default CPU for small, one-off bakes. Try [`params.backend` set to `"gpu"`](usage.md#cpu-or-gpu) for expensive shading or a batch that can keep a device open. These results cover one Windows x86-64 desktop with a Ryzen 5 5600X, 12 Rayon workers, GeForce RTX 3070 8 GB, driver 621.40, Rust 1.94.1 and locked release builds. The measured GPU path used Direct3D 11 compute on the default hardware adapter.

See [TextureCraft and Painter](comparison.md#direct3d-11-archive) for an additional four-size comparison with the same source build.

## A fresh CLI process per bake

Medians in milliseconds. The baseline is [the CPU optimization](performance.md) at `ec6e916`. The CPU and GPU columns use the same new executable. One warm-up per configuration preceded the measured rounds. The order rotated each round. Bake time starts after input loading and covers hierarchy construction, device setup, tracing, readback, filtering, encoding and writing all PNGs. CLI time also includes process startup, parsing, integrity checks, publication and exit.

| Relief | Rounds | Baseline | CPU | GPU | Baseline CLI | CPU CLI | GPU CLI |
|---|---:|---:|---:|---:|---:|---:|---:|
| 512², 8-bit | 9 | 58.1 | 57.2 | 207.6 | 108.3 | 109.7 | 263.2 |
| 512², 16-bit | 9 | 58.9 | 57.3 | 206.4 | 106.4 | 109.9 | 263.4 |
| 1024², 8-bit | 5 | 191.9 | 198.0 | 235.7 | 240.4 | 250.8 | 293.1 |
| 1536², 8-bit | 5 | 415.0 | 407.0 | 276.5 | 466.7 | 463.2 | 337.5 |
| 2048², 8-bit | 5 | 716.4 | 704.9 | 330.1 | 767.4 | 762.0 | 388.3 |
| 4096², 8-bit | 5 | 3117.4 | 2952.9 | 781.0 | 3201.6 | 3024.6 | 852.2 |
| 4096², 16-bit | 5 | 2973.5 | 2917.9 | 737.5 | 3084.0 | 3031.2 | 858.0 |

The relief has 32,768 High triangles, four Low triangles and two UV charts. Settings were tangent normals, AO, 2×2 samples, 64 AO rays per sample, 20 mm reach, 4 mm front and rear and 8 px padding. GPU initialization took 174–187 ms across these medians. It can overlap the CPU hierarchy build. Each 4K relief GPU bake finished faster than both CPU runs in its round. GPU times spanned 701–896 ms at 8 bits and 678–1034 ms at 16 bits. The ranges overlap.

## How scene and sampling change the result

Bake medians in milliseconds. All 512² cases here use 8 bits. The two narrow images use 16 bits.

| Workload | Rounds | Baseline | CPU | GPU |
|---|---:|---:|---:|---:|
| 512² ribbed surface, 1,922 High triangles | 5 | 415.6 | 425.0 | 237.4 |
| 512² overlapping slabs, two sets | 5 | 266.1 | 262.4 | 230.7 |
| 512² [example slab](../examples/job.json), four original maps | 5 | 67.1 | 68.4 | 212.1 |
| 512² dense relief, 524,288 High triangles | 5 | 179.7 | 180.9 | 314.7 |
| 512² grid of 64 isolated slabs | 5 | 15.2 | 14.6 | 204.0 |
| 259×29 fold, 8×8 samples, 512 rays | 3 | 465.8 | 478.2 | 318.8 |
| 271×2 fold, 8×8 samples, 4096 rays | 3 | 230.2 | 251.6 | 494.0 |

The ribbed surface and fold use normals and AO. The overlapping slabs include curvature and thickness. The grid uses one sample and 32 AO rays. Simple geometry can leave too little tracing to amortize device setup. Dense meshes add CPU preparation and upload costs. A narrow strip can leave the device underused even at high sample counts.

The [PolyKeel door](polykeel.md) uses a separate 512² texture set for each part. With one spatial sample, 16 AO rays and tangent normals, the baseline, CPU and GPU medians were 54.0, 55.1 and 215.7 ms at 8 bits. At 16 bits they were 56.3, 59.5 and 215.4 ms. With 3×3 samples, 16-bit output, negative green and curvature at a 2 mm radius they were 599.4, 553.5 and 224.0 ms. Each setting used five rounds. Both manifests verified all outputs.

At 4096² the packed [slab](../examples/job.json) ran five rounds per depth. The 8-bit medians were 4863.2 ms on the baseline, 5141.9 ms on the current CPU and 950.8 ms on GPU. The corresponding 16-bit medians were 4400.9, 5162.4 and 720.0 ms. The test enabled tangent normals, AO, curvature and thickness. The GPU won every paired comparison. This desktop had variable load. The 16-bit slab GPU times ranged from 657 to 1334 ms and the two CPU ranges overlapped.

## Output checks

Across 19 configurations, all three modes produced identical per-set coverage and PNG hashes within each configuration. The comparison checked 354 runs and 888 PNGs including warm-ups. The [512² reference test](performance.md#error) scored the same errors for the baseline, CPU and GPU. It uses 4,096 interior texels and two independent double-precision references at 16,384 samples per texel.

| Depth | Mean normal angle | p95 normal angle | Mean absolute AO | p95 absolute AO |
|---|---:|---:|---:|---:|
| 8-bit | 0.289113° | 0.317755° | 0.00025279 | 0.00159791 |
| 16-bit | 0.001753° | 0.001237° | 0.00008494 | 0.00048183 |

These comparisons test the listed inputs and driver. Rounding near triangle edges or quantization thresholds can vary on other devices. Keep a CPU reference when validating a new configuration.

## Memory and repeated calls

Memory values are MiB, medians of three fresh processes per cell. RAM is Windows working set for the entire process including native libraries and workers. Peak RAM uses the OS high-water mark. GPU columns use per-process WDDM local and nonlocal allocations sampled about every 2–3 ms. Shorter peaks may be missed. Keep these counters separate from working set.

| One-shot CLI | Baseline peak RAM | CPU peak RAM | GPU peak RAM | Local GPU peak | Shared GPU peak |
|---|---:|---:|---:|---:|---:|
| 512², 8-bit | 13.95 | 16.47 | 52.16 | 15.07 | 8.62 |
| 512², 16-bit | 14.97 | 17.25 | 53.49 | 15.07 | 8.62 |
| 4096², 8-bit | 99.85 | 102.35 | 131.13 | 13.86 | 7.00 |
| 4096², 16-bit | 163.86 | 166.32 | 195.12 | 13.86 | 7.00 |

The Rust hosts called [`Baker::job`](usage.md#rust) in the current build and `bakekeel::job` in the baseline. Each host ran 100 calls at 512² or three at 4096² and discarded every response. Warm bake times exclude the first call and report the median of the three per-host medians. Every call loaded the meshes and wrote a complete bake to a new location.

| Repeated calls | CPU bake ms | GPU bake ms | CPU peak RAM | GPU peak RAM | CPU idle RAM | GPU idle RAM |
|---|---:|---:|---:|---:|---:|---:|
| 512², 8-bit | 57.04 | 28.78 | 18.90 | 60.06 | 10.37 | 32.47 |
| 512², 16-bit | 57.52 | 27.23 | 19.71 | 59.30 | 10.14 | 32.59 |
| 4096², 8-bit | 3162.21 | 552.22 | 102.99 | 132.18 | 9.78 | 30.07 |
| 4096², 16-bit | 2918.26 | 540.38 | 166.79 | 196.11 | 9.70 | 30.00 |

The baseline host used the same process counters and call counts. The older CPU-only executable supplied no per-process GPU readings.

| Baseline host | Warm bake ms | Peak RAM | Idle RAM |
|---|---:|---:|---:|
| 512², 8-bit | 64.78 | 16.72 | 8.08 |
| 512², 16-bit | 63.89 | 16.59 | 7.77 |
| 4096², 8-bit | 2931.60 | 100.44 | 7.30 |
| 4096², 16-bit | 2960.11 | 164.34 | 7.22 |

Immediately after the last GPU call the hosts held 50.44–51.93 MiB of RAM across the four medians. The open device still accounted for 18.53 MiB local and 9.25 MiB shared at 512², or 17.28 and 7.25 MiB at 4096². The host dropped the baker after 250 ms and recorded idle RAM 1.5 s later while still alive. Both GPU counters returned to zero in every host. Runtime libraries, the driver and the allocator can keep pages resident.

In a separate 100-call run with the 512² 8-bit relief, the Rust allocator reported 93,313 live bytes on CPU and 93,337 on GPU after each call, including the harness. After dropping the baker both reported 93,313. This counter excludes native driver memory.

In one more host per backend, using the one-shot `bakekeel::job` 100 times left 10.50 MiB on CPU and 61.24 MiB on GPU after the final idle period. GPU memory returned to zero. Use a single scoped `Baker` when submitting consecutive GPU jobs.

## Implementation

The CPU builds the scene hierarchy, MikkTSpace tangents and 16×16 tile lists. A compute shader rasterizes Low samples, projects onto the paired High mesh and traces AO across the scene, signed curvature and thickness. It combines samples in face and sample order. The CPU and GPU paths share final normal encoding, AO filtering, padding, PNG packing and verification.

Each job uploads its own scene. The host releases its High hierarchy after upload. GPU dispatches split long rows by ray budget. Bands of up to 256 rows limit GPU buffers and allow tracing the next band during CPU processing. The CLI releases the device in the same job. A Rust `Baker` can retain the device, shader and constant buffer across calls. It clears job bindings on completion. Dropping the baker releases the device.

## Compare on your computer

After a Windows release build, run this PowerShell block from the checkout. It compares the included slab using the current executable, writes fresh destinations and checks the output digests. For the larger slab, set `$job.params.resolution_px = @(4096,4096)` before the loop. For timing, warm up both paths and alternate their order for several rounds. Compare the same maps, dimensions and precision.

```powershell
$job = Get-Content -Raw examples/job.json | ConvertFrom-Json
$job.inputs.asset = "examples/bake_input.json"
$id = [guid]::NewGuid().ToString("N")
foreach ($mode in "cpu", "gpu") {
    $job.params | Add-Member -NotePropertyName backend -NotePropertyValue $mode -Force
    $job.output_dir = "out/$id-$mode"
    $json = $job | ConvertTo-Json -Depth 10
    $timer = [Diagnostics.Stopwatch]::StartNew()
    $raw = $json | .\target\release\bakekeel.exe run --request - --json
    $timer.Stop()
    if ($LASTEXITCODE -ne 0) { throw $raw }
    $result = ($raw | ConvertFrom-Json).result
    $manifest = Get-Content -Raw "$($job.output_dir)/bake_result.json" | ConvertFrom-Json
    $hashes = $manifest.outputs.sha256 -join ","
    if ($mode -eq "cpu") { $reference = $hashes }
    [pscustomobject]@{ Backend=$result.backend; Device=$result.gpu_device
        Api=$result.gpu_api; MatchCPU=($hashes -eq $reference)
        BakeMs=$result.through_files_ms; CliMs=$timer.Elapsed.TotalMilliseconds }
}
```
