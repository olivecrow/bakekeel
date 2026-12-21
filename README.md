# BakeKeel

**Windows x86-64 · JSON CLI and Rust library · MIT**

[Agent quick start](AGENTS.md#quick-start) · [All features](docs/usage.md) · [PolyKeel example](docs/polykeel.md) · [Verification](docs/verification.md) · [Benchmarks](#benchmarks)

BakeKeel projects detail from high-resolution meshes onto UV-mapped game meshes. Bake [tangent and object normals](docs/features/normals.md) separately or together. Add ambient occlusion, curvature and thickness. Write separate PNGs or pack channels into a mask. Each job bakes every pair and texture set. The default is CPU. The Windows x64 beta offers [GPU acceleration](docs/features/gpu.md) with automatic DXR and Direct3D 11 selection.

On `development`, [bake LOD0 alone](docs/features/self_bake.md) or [adjust normal strength by physical width and height](docs/features/relief_bands.md). Windows GPU jobs can [choose CPU or GPU analysis per pair](docs/features/auto_relief.md). Check `describe --json` for `self_bake`, `relief_bands` and `auto_relief`. These options are absent from the published beta 2.

## Development mesh maps

The development CPU CLI covers the ten [Painter mesh map categories](https://experienceleague.adobe.com/en/docs/substance-3d/bakers/getting-started/software-interface/substance-3d-painter) plus [pair-local normals](docs/features/normal_os.md). It produces linear data for later texturing. Modeling, UV edits, painting and material authoring stay outside the tool. Use prepared OBJ files independently of other tools. These additions require a source build. Discover them by map ID before use.

| Sample | Expected files per set | Source |
| --- | --- | --- |
| [All maps](examples/job-maps.json) | 11 separate 16-bit PNGs | Closed High, Low and [source attributes](examples/maps.json) |
| [LOD0](examples/job-maps-lod0.json) | 5 packed 8-bit PNGs | Open Low and [source attributes](examples/maps-lod0.json) |
| [Silhouette](examples/job-mask.json) | 1 grayscale PNG | A High triangle over the Low slab |
| [Mixed pairs](examples/job-mixed.json) | 6 × 2 sets, 16-bit | A projected plate and a direct canopy |
| [Vertex RGB](examples/job-colors.json) | 1 RGB PNG, 16-bit | Low with colors and no material assignment |

From the development checkout with a fresh output directory, run

```powershell
cargo build --locked --release
.\target\release\bakekeel.exe plan --request examples/job-maps.json --json
.\target\release\bakekeel.exe run --request examples/job-maps.json --json
.\target\release\bakekeel.exe check --request examples/verify-maps.json --json
```

Replace `maps` in both filenames with `maps-lod0`, `mask`, `mixed` or `colors` to try the other examples. Check [map prerequisites and limits](docs/usage.md#maps). BakeKeel uses its own algorithms, including metric [thickness](docs/features/thickness.md). The GPU paths retain their original five maps.

### Development sampling

Check `describe --json` for these CPU capabilities. [Mixed pairs](docs/features/mixed.md) share [visibility](docs/features/visibility.md) across sets. Select [curvature probe count](docs/features/curvature_sampling.md) for angular detail. Metric thickness remains the default and rejects open shells. The [inward hemisphere signal](docs/features/inward_thickness.md) supports open sources and warns about empty samples. The mixed example deliberately has an open canopy. Inspect `INWARD_EMPTY` even when `passed` is true. [ID sources](docs/features/id_sources.md) include categorical labels and continuous vertex RGB. These are mesh measurements for subsequent authoring. Painter has additional source formats and filters. No pixel equivalence is implied.

## Get the Windows CLI from a terminal

The published Windows x64 archive needs no installer. In PowerShell from an empty folder, use GitHub CLI to download this beta and verify the exact archive before extraction.

```powershell
$ErrorActionPreference = 'Stop'
$zip = 'BakeKeel-v0.1.0-beta.2-windows-x86_64.zip'
gh release download v0.1.0-beta.2 --repo olivecrow/bakekeel --pattern $zip --pattern SHA256SUMS.txt
if ($LASTEXITCODE) { throw 'Download failed' }
$rows = @(Get-Content SHA256SUMS.txt | Where-Object { $_ -cmatch ('^[a-fA-F0-9]{64}\s+\*?' + [regex]::Escape($zip) + '$') })
if ($rows.Count -ne 1 -or (Get-FileHash -Algorithm SHA256 -LiteralPath $zip).Hash -ne $rows[0].Substring(0,64)) { throw 'Checksum mismatch' }
if (Test-Path -LiteralPath 'BakeKeel') { throw 'Choose a fresh folder' }
Expand-Archive -LiteralPath $zip -DestinationPath 'BakeKeel'
Set-Location -LiteralPath 'BakeKeel'
.\bakekeel.exe describe --json
```

Confirm `tool` is `bakekeel`, `release_tag` is `v0.1.0-beta.2` and `interface_version` is 1. Use the guides shipped with that build. Check discovery before using features in this checkout.

### Platform targets

Windows, macOS and Linux are development targets. Only Windows x64 has a verified binary package here. Native macOS and Linux runs are unverified. Use the locked Cargo build below on a source checkout. On macOS and Linux, run `./target/release/bakekeel describe --json` from the root. The CPU backend is the baseline on all three targets. D3D11 and DXR are optional Windows acceleration paths.

## Bake the example

Download the [v0.1.0-beta.2 Windows x64 ZIP](https://github.com/olivecrow/bakekeel/releases/download/v0.1.0-beta.2/BakeKeel-v0.1.0-beta.2-windows-x86_64.zip) and compare its SHA-256 with [SHA256SUMS.txt](https://github.com/olivecrow/bakekeel/releases/download/v0.1.0-beta.2/SHA256SUMS.txt). Extract into a new folder. In PowerShell from that folder, run

```powershell
.\bakekeel.exe describe --json
.\bakekeel.exe plan --request examples/job.json --json
.\bakekeel.exe run --request examples/job.json --json
.\bakekeel.exe check --request examples/verify.json --json
```

Expect exit 0, `passed:true` and two verified 512×512 textures under `examples/out/slab-1/metal`.

| File | Channels |
| --- | --- |
| `normal.png` | Tangent-space XYZ encoded in RGB, +Y green |
| `mask.png` | Red AO, green curvature, blue thickness, opaque alpha |

Edit [job.json](examples/job.json) to select maps or change packing. Choose a fresh `output_dir` and update [verify.json](examples/verify.json) for each run.

## Find a feature

Use the [feature index](docs/usage.md) or query the executable offline. These commands return the complete list with descriptions, a single guide and an operation schema, respectively.

```powershell
.\bakekeel.exe describe --features --json
.\bakekeel.exe describe --feature normal_os --json
.\bakekeel.exe describe run --schema --json
```

## More examples

For [tangent and object normals](examples/job-normals.json), run `.\bakekeel.exe run --request examples/job-normals.json --json`. Keep only `normal_ts` or `normal_os` in `params.maps` for a single map.

Try [three 16-bit texture sets](examples/job-gpu-sets.json) with `.\bakekeel.exe run --request examples/job-gpu-sets.json --json`. A GPU job with AO prefers DXR. It switches to Direct3D 11 if DXR is unavailable. Check `result.gpu_api` for the selected path. Small one-shot jobs can finish sooner on the CPU.

## Benchmarks

**Development `971320d` · Windows DXR.** BakeKeel wrote 4096² tangent normals and AO in **895.2 ms** on a reused GPU device, **1,332.6 ms** with a new device and **4,245.2 ms** on CPU. Substance 3D Painter took **5,495.8 ms** and TextureCraft took **17,874.4 ms**. Compare bars within each panel.

![Three-run median times across four tile sizes. BakeKeel CPU and reused DXR finished ahead of TextureCraft and Painter. TextureCraft was faster than a new DXR device at 512 squared. Height timings compare CPU workflows.](docs/benchmarks.svg)

[Timings, retries and pixel checks](docs/comparison.md#development-comparison) · Ryzen 5 5600X and RTX 3070. The timer covers baking through two 8-bit PNG writes with inputs ready. Each tool used its own export path. TextureCraft beat a fresh DXR device at 512². At 4096² the CPU and DXR normal files matched and two AO pixels differed by one level.

[Python height bake](docs/comparison.md#python-height-bake) · For a single 1024² height map on CPU, BakeKeel took **41.5 ms** and a Python implementation using Trimesh and Embree took **636.5 ms**. The maximum difference was one 8-bit level. This separate task excludes startup and imports.

## Input limits

Use triangulated OBJ files and a unique, unstacked 0–1 UV layout per set. A PolyKeel handoff can supply the High, Low and optional cage. Named channels need verified corner UVs. Choose [8-bit or 16-bit output](docs/features/linear_png16.md) on either backend. Both paths recompute full sets up to 4096×4096. The [roadmap](PLAN.md) separates future regional baking from the shipped operations.

## Build from source

Development happens on `development`. Releases are built from `main` only.

Use Rust 1.94.1 or later and a native C toolchain. Run `cargo build --release --locked`. Substitute `.\target\release\bakekeel.exe` in the commands above. Native Windows builds embed the Direct3D 11 shader. A recent Windows SDK with `dxc.exe` enables DXR in the same binary. See [build options and fallback](docs/features/gpu.md).

[DXR measurements](docs/dxr.md) · [CPU vs Direct3D 11](docs/gpu.md) · [TextureCraft and Painter](docs/comparison.md) · [CPU optimizations](docs/performance.md)

[MIT license](LICENSE) · [Third-party notices](THIRD-PARTY-NOTICES.txt)
