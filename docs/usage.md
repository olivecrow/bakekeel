# BakeKeel jobs

[Agent quick start](../AGENT.md) · [Slab request](../examples/job.json) · [Verification](verification.md)

Use `bakekeel <op> --request job.json --json`. With `--request -`, send one UTF-8 JSON document and close stdin. The 8 MiB request limit applies to both forms. Paths start at the request directory or the working directory for stdin. Each referenced manifest owns its relative paths. Put large inputs in files.

| Operation | Input | Effect |
| --- | --- | --- |
| `plan` | `inputs.asset` and bake parameters | Read geometry and report maps, paths and blockers. No writes. |
| `run` | Same job plus `output_dir` | Publish a full bake. With `dry_run:true`, preview without writing. |
| `check` | Same source job | Audit geometry, UVs, digests and map settings. |
| `check` | `inputs.result` with `params:{}` | Verify the original inputs, coverage counts and every decoded file. |

Use `describe --json` once per build. The `file_jobs` and `stdin` features advertise both request forms. `describe run --schema --json` includes the job, result and input descriptor schemas. The agent interface version and the asset schema version are separate. BakeKeel rejects duplicate keys, unknown settings, part filters, reuse and `if_revision`. Jobs use files and digests.

## Minimal request

Save this file beside the [example asset](../examples/bake_input.json) for two separate images.

```json
{
  "interface_version": 1,
  "request_id": "pair-1",
  "inputs": {"asset": "bake_input.json"},
  "output_dir": "out/pair-1",
  "params": {
    "maps": ["normal_ts", "ao"],
    "resolution_px": [512, 512],
    "normal_y": "+Y",
    "padding_px": 8,
    "samples_per_axis": 2,
    "front_m": 0.004,
    "rear_m": 0.004,
    "ao_distance_m": 0.02,
    "ao_rays": 64
  }
}
```

Choose 1–4096 pixels per axis, 0–64 pixels of padding and 1–8 samples per axis. Use nonnegative front and rear ranges with at least one positive distance. AO requires 1–4096 rays and a distance above 0.00001 m. Curvature and thickness each require their own positive distance. All distances are capped at 10,000 m.

## Geometry

Follow [bake_input.json](../examples/bake_input.json). Each pair has an ID, set, High, Low, materials and UV name. Supply relative triangulated OBJ paths below the manifest, meters, right-handed axes, +Y up and +Z forward. Apply one optional row-major affine 4×4 `transform` to column vectors in all three meshes. The default is identity. Explicit corner normals must be unit length. Missing normals use geometric face normals. Use one material or assign every face with `usemtl`. Optional `high_sha256`, `low_sha256` and `cage_sha256` are lowercase file digests.

Use a single unstacked 0–1 layout per set. Leave at least the padding radius at the border and twice the radius between charts. A chart connects through shared position indices and equal UVs. A bare OBJ exposes `uv0`. Any other name requires `uv_proof` containing `channel`, `low_sha256` and `corners`, an ordered array of float32 UV pairs matching the OBJ face indices. The optional `cage` must share Low vertex count, ordered indices and outward offsets.

A second form consumes PolyKeel BakeHandoff v1 directly. Keep its files in place. List every pair and preserve the original IDs, local coordinates, pivot and TRS placement. The adapter verifies topology, geometry and supplied payload digests. Use the following form only for a verified `uv0` stream. For PolyKeel's sample door, follow the [named `bake_uv` walkthrough](polykeel.md) instead.

```json
{"schema_version":1,"handoff":"bake_handoff.json","pairs":[
  {"id":"door_pair","set":"wood","uv_channel":"uv0"},
  {"id":"handle_pair","set":"metal","uv_channel":"uv0"}
]}
```

## CPU or GPU

Choose `params.backend` as `"cpu"` (default) or `"gpu"`. Both support 8- and 16-bit PNGs, all five maps and multiple texture sets. The v0.1.0-beta.1 package predates these GPU options.

A Windows GPU run uses the default hardware adapter. Jobs with AO try Direct3D 12, DXR tier 1.1 and shader model 6.5. Other maps share the paired projection code. Jobs without AO use Direct3D 11 directly. If the DXR probe or pipeline setup fails, the job automatically selects hardware Direct3D 11 feature level 11.0 before uploading the scene. This choice applies to every set in that job.

`describe --json` lists build support under `features` (`gpu`, optionally `dxr`) and `platform.gpu_apis` in preference order. `platform.gpu_api` is the first entry. Discovery, planning, previews and checks never open a GPU. Read the actual choice in successful `run` and result `check` replies, `keel_result.json` under `result`, or the top level of `bake_result.json`.

| Field | Meaning |
| --- | --- |
| `gpu_device` | Hardware adapter name. The backend remains `gpu` on either path. |
| `gpu_api` | `d3d12_dxr` for hardware AO queries or `d3d11` for compute tracing. |
| `gpu_fallback` | Present only when AO used D3D11. `dxr_unavailable` means the runtime, device or required features were unavailable. `dxr_init_failed` identifies a setup error. `dxr_not_built` means this binary has no DXR shader. |

Earlier GPU records omit the API and fallback fields. A missing backend in old records means CPU. CPU-only builds can verify either result format. If hardware tracing cannot start or fails during a bake, inspect `GPU_UNAVAILABLE`, `GPU_LIMIT` or `GPU_ERROR` and exit 1. GPU runs never switch to CPU or retry a partial bake. Use `"cpu"` explicitly for a CPU reference.

### Three texture sets in one job

From a source checkout with a fresh destination, run the [GPU example](../examples/job-gpu-sets.json) in PowerShell.

```powershell
.\target\release\bakekeel.exe describe --json
.\target\release\bakekeel.exe run --request examples/job-gpu-sets.json --json
'{"interface_version":1,"request_id":"verify","inputs":{"result":"examples/out/gpu-sets/keel_result.json"},"params":{}}' | .\target\release\bakekeel.exe check --request - --json
```

Expect three sets, six verified 16-bit files and `passed:true`. The [lid and base](../examples/sets.json) occlude each other. The spare slab stays clear. Each set gets its own `normal.png` and `mask.png`, even though the basenames repeat. Replies sample two sets. Both manifests preserve all three.

### Windows builds

Run `cargo build --release --locked`. The build looks for `BAKEKEEL_DXC` (path to `dxc.exe`), then `PATH`, then versioned Windows SDK folders. With no compiler found, a warning identifies a D3D11-only build. If the selected compiler fails, use a newer SDK or select D3D11 explicitly. No shader compiler is needed to run the executable.

| Cargo flags | Windows build |
| --- | --- |
| Defaults | DXR when DXC is present, always includes D3D11 |
| `--no-default-features --features gpu` | D3D11 only |
| `--no-default-features` | CPU only |

See [DXR precision, memory and timings](dxr.md) and [reusing a Rust device](#run-a-batch-on-one-gpu-device).

## PNG precision

Set `params.bit_depth` to the integer `8` (default) or `16`. One setting applies to all files, including grayscale and packed channels. The released v0.1.0-beta.1 package supports 8-bit only. Check for `linear_png16` in `describe --json` before requesting 16-bit.

Both paths filter in floating point. The 8-bit encoder searches nearby RGB triples for the closest normal direction. The 16-bit encoder rounds each normalized component directly to UNORM16. Scalar inversion complements the stored code. Disable sRGB conversion for data maps. Check that the importer preserves the chosen precision.

From a source checkout after a release build, run this PowerShell example once with a fresh destination. The input path is relative to the current directory because the job uses stdin.

```powershell
$job = Get-Content -Raw examples/job.json | ConvertFrom-Json
$job.params | Add-Member -NotePropertyName bit_depth -NotePropertyValue 16
$job.inputs.asset = "examples/bake_input.json"
$job.output_dir = "out/slab-16"
$job | ConvertTo-Json -Depth 10 | .\target\release\bakekeel.exe run --request - --json
'{"interface_version":1,"request_id":"verify","inputs":{"result":"out/slab-16/keel_result.json"},"params":{}}' | .\target\release\bakekeel.exe check --request - --json
```

The native manifest stores the effective depth in `params.bit_depth`. A missing depth in an older manifest means 8. Both result checks compare the recorded depth with each PNG header.

## Choose normal maps

Check that `describe --json` lists `normal_os` under `maps`. The published v0.1.0-beta.1 predates object normals. Run the [two-normal example](../examples/job-normals.json) with a current source build.

```powershell
.\target\release\bakekeel.exe run --request examples/job-normals.json --json
'{"interface_version":1,"request_id":"verify","inputs":{"result":"examples/out/both-normals/keel_result.json"},"params":{}}' | .\target\release\bakekeel.exe check --request - --json
```

Set `params.maps` and omit `outputs` for these filenames in each set.

| `maps` | Default outputs |
| --- | --- |
| `["normal_ts"]` | `normal_ts.png` |
| `["normal_os"]` | `normal_os.png` |
| `["normal_ts", "normal_os"]` | Both PNGs from one projection per sample |

The two maps share the same High shading normal at each hit. BakeKeel averages unit vectors separately in each space and normalizes the sums before encoding. Decode linear RGB with `normalize(2 * rgb - 1)`. On the sample slab, the tangent map points along +Z and the object map along +Y.

- **Tangent space** uses the Low MikkTSpace frame, including mirrored UV signs. The required `normal_y` field controls only this map's green sign.
- **Object space** uses the original local XYZ axes of each pair, even on a shared atlas. To undo placement, BakeKeel multiplies the sampled normal by the transpose of the linear part of `transform` and renormalizes. Translation has no effect. Mirrored UVs do not invert local components. An object-only job skips tangent generation.

Use one or both with any scalar maps. If you specify `outputs`, include a source from each selected map. For example, pack object RGB and AO with `["normal_os.r","normal_os.g","normal_os.b","ao"]`. Only scalar channels can use `invert:true`.

## Maps

Start with [job.json](../examples/job.json). Use positive meter distances for the selected maps. Omit unused map settings. The Low UV raster uses a regular subpixel grid. Matching High geometry receives primary rays from the front offset or interpolated cage through the Low plus rear distance.

| Source | Meaning |
| --- | --- |
| `normal_ts.r`, `.g`, `.b` | MikkTSpace, mirrored sign, vector averaging and renormalization. Choose `normal_y` once. Normalize decoded RGB in the shader. |
| `normal_os.r`, `.g`, `.b` | Pair-local High shading normal. RGB encodes XYZ with +Y up and +Z forward. See [normal spaces](#choose-normal-maps). |
| `ao` | White when open. Cosine hemisphere, 10 µm minimum, linear falloff to `ao_distance_m`, all High meshes, backfaces ignored. Directions interleave by pixel and sample. A narrow 3×3 range filter stays inside the chart at 8 or more rays. |
| `curvature` | Four finite differences of surface normals at `curvature_radius_m`. Flat is 0.5, convex is brighter. Unsupported offsets contribute zero. |
| `thickness` | Inward distance along the High shading normal to the exit of the same oriented closed High component. Divide by `thickness_range_m` and clamp. |

Choose 1, 3 or 4 channels per file. Use scalar sources, encoded components, 0, 1 or `{"source":"ao","invert":true}`. Each selected map must appear. Set IDs and PNG basenames use portable ASCII letters, digits, periods, hyphens and underscores. Names are case-insensitively unique per set. Images are linear UNORM8 or UNORM16 with the top row at V=1. Dilation uses the nearest covered texel in a pixel-radius disk.

To create an inverted AO channel next to thickness and a constant, select `ao` and `thickness` with their required settings and add this `outputs` array to `params`.

```json
[{"file":"packed.png","channels":[{"source":"ao","invert":true},"thickness",0]}]
```

## Results and recovery

Choose a new directory on the source volume. BakeKeel verifies staged PNGs and input digests, writes the two manifests and publishes the directory in one rename. A rejected projection leaves no published destination. Each run recomputes all selected maps. Use `RAYON_NUM_THREADS` to limit CPU workers. Sets run one at a time. Tiled execution still evaluates the full job. See [performance and memory](performance.md).

- `keel_result.json` records completion, the job ID and the complete artifact list with relative paths, sizes and SHA-256 digests. Standard output lists up to two files and this manifest. Plan path lists show up to 16 entries each, with totals when truncated.
- `bake_result.json` records input digests, effective settings, per-set coverage, timings and channel layouts. [verify.json](../examples/verify.json) checks this format. Set `inputs.result` to `out/slab-1/keel_result.json` to check the common completion record as well. Keep the original sources available. A result check does not retrace rays.

When more than two sets have been evaluated, the `run` and result `check` replies show two entries in `result.coverage`. A failed set is included. `coverage_totals` sums the counters for all evaluated sets, `coverage_sets_total` gives their count and `truncated:true` marks the sample. Both manifests retain all per-set counters. A result check verifies every output, including files outside the sample.

Each JSON invocation returns one object and a newline. `request_id` correlates replies. A different destination is required even if you repeat an ID.

| Exit | ok | passed | Action |
| --- | --- | --- | --- |
| 0 | true | true | Continue with the checked inputs or outputs. |
| 1 | false | null | Inspect `error.code` for runtime, cancellation or incomplete verification. |
| 2 | false | null | Correct the request or file path. Read `error.field` when present. |
| 3 | true | false | Review `diagnostics` for geometry, projection or integrity failures. |

`plan` reports an existing destination as a blocker. A write or a `run` preview with that path returns `OUTPUT_EXISTS`. On Ctrl+C the CLI requests cooperative cancellation. A handled cancellation returns `CANCELLED`. If the response is missing or contradicts the exit code, inspect the destination and check the manifest before retrying.

## Rust

Call `bakekeel::job(op, bytes, base, cancel)` with an operation name, UTF-8 request bytes, a base directory and an `&AtomicBool`. It returns the exit code and JSON response. Use a fresh flag per call and set it to true to request cancellation. Rust callers constructing `Params` directly must supply `bit_depth` as `8` or `16` and `backend` as `Backend::Cpu` or `Backend::Gpu`.

For consecutive jobs, create `let mut baker = bakekeel::Baker::default();` and call `baker.job(op, bytes, base, cancel)` for each request. A successful GPU run keeps at most one compatible device and its shader alive until `drop(baker)` or the end of the scope. Changing between DXR and D3D11 opens a new device. Every job reloads inputs, rebuilds geometry, recomputes all samples and releases its buffers. Use `bakekeel::job` for a single call that releases its device on return.

### Run a batch on one GPU device

Use a single `Baker` for all requests. This example takes local job files, resolves inputs relative to each job, prints one reply per job and stops on the first failed job. Set `params.backend` to `"gpu"` in each request and give each a new output directory.

```rust
use std::{env, fs, io, process::ExitCode, sync::atomic::AtomicBool};

fn main() -> io::Result<ExitCode> {
    let mut baker = bakekeel::Baker::default();
    for path in env::args_os().skip(1) {
        let path = fs::canonicalize(path)?;
        let request = fs::read(&path)?;
        let cancel = AtomicBool::new(false);
        let (code, reply) = baker.job("run", &request, path.parent().unwrap(), &cancel);
        println!("{reply}");
        if code != 0 {
            return Ok(ExitCode::from(code));
        }
    }
    Ok(ExitCode::SUCCESS)
}
```
