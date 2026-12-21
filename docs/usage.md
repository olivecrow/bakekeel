# BakeKeel feature index

Use this page to find a task. Open only its linked guide. Each ID also works offline with the executable alone.

```powershell
.\bakekeel.exe describe --json
.\bakekeel.exe describe --features --json
.\bakekeel.exe describe --feature normal_os --json
.\bakekeel.exe describe run --schema --json
```

The first command lists build capabilities. The second returns every feature ID, description, package path and build availability. The third adds the requested Markdown guide. The last gives exact fields, limits, defaults and effects for one operation. GPU availability here refers to compiled support. Only a bake tests the device.

[Quick start](../AGENTS.md#quick-start) · [Examples](../README.md#bake-the-example) · [Verification](verification.md)

## Job operations

- [`describe`](features/describe.md) — Find capabilities, read one guide or get the exact schema for a job.
- [`plan`](features/plan.md) — Inspect inputs, planned files, triangle counts and destination conflicts without writing.
- [`run`](features/run.md) — Bake every pair and set into a new directory with verified textures and two manifests.
- [`check`](features/check.md) — Audit the original inputs or verify every output using either manifest.
- [`dry_run`](features/dry_run.md) — Validate a run and preview output paths without allocating a GPU device or writing files.

## Minimal request

- [`mixed`](features/mixed.md) — Combine High transfers and direct Low samples in one placed scene.
- [`self_bake`](features/self_bake.md) — Bake a UV-mapped LOD0 directly, with no High mesh, cage or projection rays.
- [`full_bake`](features/full_bake.md) — Select one or more maps for all pairs in a single request. Start with a complete JSON example.
- [`file_jobs`](features/file_jobs.md) — Send a UTF-8 job file with paths resolved from its directory.
- [`stdin`](features/stdin.md) — Pipe a single UTF-8 JSON object with paths resolved from the current directory.

## Geometry

- [`triangulated_obj`](features/triangulated_obj.md) — Bind Low and optional High geometry, materials, orientation and optional source digests.
- [`uv_proof`](features/uv_proof.md) — Validate atlas spacing and prove that a named UV channel matches the exported Low mesh.
- [`transform`](features/transform.md) — Place each High, Low and cage together while retaining the original local normal axes.
- [`cage`](features/cage.md) — Fit projection rays to the matching High mesh with a cage or front and rear distances.
- [`polykeel`](features/polykeel.md) — Load a BakeHandoff v1 export and associate every pair with its set and verified UVs.
- [`sampling`](features/sampling.md) — Choose output dimensions, subpixel sampling and the dilation radius for UV charts.

## CPU or GPU

- [`cpu`](features/cpu.md) — Run on the default tiled CPU path and control the worker count.
- [`gpu`](features/gpu.md) — Use GPU acceleration and identify the API chosen for the job on the default hardware adapter.
- [`dxr`](features/dxr.md) — Accelerate GPU ambient occlusion with hardware ray queries when available.
- [`auto_relief`](features/auto_relief.md) — Let BakeKeel choose CPU or GPU filtering for each source pair and inspect the actual choice.

### Three texture sets in one job

- [`texture_sets`](features/texture_sets.md) — Assign pairs to sets and bake separate textures with shared ambient occlusion in one run.

### Windows builds

- [`windows_build`](features/windows_build.md) — Build the CPU, Direct3D 11 or DXR variant from source with the locked dependency set.

## PNG precision

- [`linear_png8`](features/linear_png8.md) — Write compact 8-bit data maps with directional quantization for RGB normals.
- [`linear_png16`](features/linear_png16.md) — Preserve gradients in normals, scalar maps and packed textures with 16 bits per channel.

## Choose normal maps

- [`normal_ts`](features/normal_ts.md) — Bake source shading into the Low MikkTSpace frame with mirrored UV signs and a selectable Y convention.
- [`normal_os`](features/normal_os.md) — Encode each pair’s local source shading normal in XYZ, even when placed parts share an atlas.
- [`normals`](features/normals.md) — Write tangent and object normals from shared surface samples with separate vector averaging.
- [`relief_bands`](features/relief_bands.md) — Adjust tangent, object and world shading normals by physical width and height while retaining the original AO, curvature and thickness.

## Maps

The [CPU example](../examples/job-maps.json) combines all ten [Painter mesh map categories](https://experienceleague.adobe.com/en/docs/substance-3d/bakers/getting-started/software-interface/substance-3d-painter) and the separate pair-local normal. BakeKeel has its own sampling, normalization and input rules. Check the guide for each map. The following six maps require the development CPU path.

- [`normal_ws`](features/normal_ws.md) — Store the placed source shading normal along world X, Y and Z.
- [`id`](features/id.md) — Copy categorical RGB bytes from the source face material without blending labels.
- [`position`](features/position.md) — Normalize placed Low XYZ against one bounding box across all texture sets.
- [`height`](features/height.md) — Measure High displacement along the placed Low normal with a symmetric range in meters.
- [`bent_normal`](features/bent_normal.md) — Average unblocked hemisphere directions in world or Low tangent space.
- [`opacity`](features/opacity.md) — Read source material opacity or measure the projected High silhouette.

### Shared CPU and GPU outputs

- [`ao`](features/ao.md) — Measure accessibility across all source meshes and texture sets with a configurable radius and ray count.
- [`curvature`](features/curvature.md) — Estimate signed surface variation around each hit with a radius in meters.
- [`thickness`](features/thickness.md) — Measure the distance to an exit on the same closed source component and normalize it to a chosen range.
- [`channel_packing`](features/channel_packing.md) — Write grayscale, RGB or RGBA PNGs with selected components, scalar inversion and constants.

### CPU sampling and ID options

- [`id_sources`](features/id_sources.md) — Select material labels, stable pair or OBJ labels, or interpolated vertex RGB.
- [`visibility`](features/visibility.md) — Choose which parts cast ambient shadows and shape the rays shared by AO and bent normals.
- [`curvature_sampling`](features/curvature_sampling.md) — Increase angular resolution around each hit with a deterministic ring of probes.
- [`inward_thickness`](features/inward_thickness.md) — Evaluate inward visibility on open or closed sources and count unsupported samples.

## Results and recovery

- [`manifests`](features/manifests.md) — Locate every output, check file digests and interpret sampled coverage for large jobs.
- [`cancellation`](features/cancellation.md) — Distinguish invalid input, failed checks, interruption and incomplete work before retrying.

## Rust

Use the library for in-process jobs with cooperative cancellation.

### Run a batch on one GPU device

- [`rust`](features/rust.md) — Call the library once or reuse one GPU device across independent full bakes.
