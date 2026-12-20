# BakeKeel

**Windows x86-64 · JSON CLI and Rust library · MIT**

[Agent quick start](AGENT.md) · [All features](docs/usage.md) · [PolyKeel example](docs/polykeel.md) · [Verification](docs/verification.md)

BakeKeel projects detail from high-resolution meshes onto UV-mapped game meshes. Bake [tangent and object normals](docs/features/normals.md) separately or together. Add ambient occlusion, curvature and thickness. Write separate PNGs or pack channels into a mask. Each job bakes every pair and texture set. The default is CPU. The Windows x64 beta offers [GPU acceleration](docs/features/gpu.md) with automatic DXR and Direct3D 11 selection.

On `development`, [bake LOD0 alone](docs/features/self_bake.md) or [adjust normal strength by physical width and height](docs/features/relief_bands.md). Check `describe --json` for `self_bake` and `relief_bands`. These options are absent from the published beta 2.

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

For [both normal maps](examples/job-normals.json), run `.\bakekeel.exe run --request examples/job-normals.json --json`. Keep only `normal_ts` or `normal_os` in `params.maps` for a single map.

Try [three 16-bit texture sets](examples/job-gpu-sets.json) with `.\bakekeel.exe run --request examples/job-gpu-sets.json --json`. A GPU job with AO prefers DXR. It switches to Direct3D 11 if DXR is unavailable. Check `result.gpu_api` for the selected path. Small one-shot jobs can finish sooner on the CPU.

## Input limits

Use triangulated OBJ files and a unique, unstacked 0–1 UV layout per set. A PolyKeel handoff can supply the High, Low and optional cage. Named channels need verified corner UVs. Choose [8-bit or 16-bit output](docs/features/linear_png16.md) on either backend. Both paths recompute full sets up to 4096×4096. The [roadmap](PLAN.md) separates future regional baking from the shipped operations.

## Build from source

Development happens on `development`. Releases are built from `main` only.

Use Rust 1.94.1 or later and a native C toolchain. Run `cargo build --release --locked`. Substitute `.\target\release\bakekeel.exe` in the commands above. Native Windows builds embed the Direct3D 11 shader. A recent Windows SDK with `dxc.exe` enables DXR in the same binary. See [build options and fallback](docs/features/gpu.md).

[DXR measurements](docs/dxr.md) · [CPU vs Direct3D 11](docs/gpu.md) · [TextureCraft and Painter](docs/comparison.md) · [CPU optimizations](docs/performance.md)

[MIT license](LICENSE) · [Third-party notices](THIRD-PARTY-NOTICES.txt)
