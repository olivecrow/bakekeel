# BakeKeel design

**Current milestone** — Full High → Low and [LOD0 self-baking](docs/features/self_bake.md) of every pair and set. Tune [normal strength by width and height](docs/features/relief_bands.md) in meters. Use the [automatic relief solver](docs/features/auto_relief.md) on supported GPU builds. Check each capability in development discovery. Select any supported [mesh maps](docs/usage.md#maps). The CPU adds world normals, ID, position, height, bent normals and opacity to the five GPU maps. See [mixed inputs and sampling](README.md#development-sampling) for CPU options. Pack linear 8- or 16-bit PNGs. CPU is the default. Windows GPU jobs for `normal_ts`, `normal_os`, `ao`, `curvature` and `thickness` prefer Direct3D 12 with inline DXR queries for AO and automatically use Direct3D 11 when unavailable. Jobs without AO use Direct3D 11. See [DXR verification](docs/dxr.md). A Rust batch can keep its device open while rebuilding the entire scene on each call. See [CPU vs GPU](docs/gpu.md) and [CPU optimizations](docs/performance.md). The CPU and a reused GPU met the [full bake speed goal](docs/comparison.md) against both tools from 512² through 4096². Accuracy gains fell short of the joint threshold.

Use `development` for implementation and tests. Publish releases only from `main`.

## Later work

The broader design below is deferred. No region filters, reuse, incremental writes or streaming in this milestone.

### Scope and ownership

One baker handles a complete set, selected assets or a region. Reuse is an independent choice. For example, a complete city request may reuse all unchanged maps, and a single selected door may be baked from scratch. Initially the smallest writable unit is a part or independent texture set.

| Participant | Responsibility |
| --- | --- |
| BakeKeel | Map requirements, write scope, projection, sampling, reuse, validation, outputs and temporary memory |
| Geometry provider | Geometry and placement at the requested revision, dependencies, conservative bounds, high-resolution resource lifetime |
| UV provider | Author and validate the chosen low-resolution UVs before baking |
| Host or agent | Choose the provider, prepare files, import maps and verify the result in the target renderer |

Allow prepared files without a modeling tool. PolyKeel is an optional geometry provider. BakeKeel consumes a completed handoff. Compiling geometry does not launch a bake. Keep the geometry selection graph separate from the spatial search for occluders.

### Agent interface

Keep the [Keel v1 commands](docs/usage.md) stable. Extend requests only with explicit capabilities and preserve complete manifests, source integrity and cancellation. Evaluate any future local bake against a clean full run.

### File contract

The [current file contract](docs/usage.md#geometry) accepts triangulated OBJ or a PolyKeel BakeHandoff v1 descriptor. The extensions below are proposals. Preserve the original files and completion metadata.

- **`bake_input.json`** — Schema version, stable source and placement IDs, revision, High/Low pairs, optional cages, relative paths and digests. Include units, axes, transform, pivot, triangle order, corner normals, tangent convention, selected UV channel, provenance and corner digest. Describe available neighbors, the search radius and whether coverage is complete.
- **Request** — Scope, target maps, output profile, resolution, samples, reuse policy, affected-output policy, memory budget and destination. Default to all selected outputs with valid reuse. A plan view identifies reads, writes, stale maps, estimated costs, failures and missing inputs before committing changes.
- **`bake_result.json`** — Revision and input digests, each map’s actual dependencies, projection distances, settings, paths and hashes, reuse decisions, failure masks and coverage counts. Record geometry preparation and bake completion separately. Publish the final manifest only after verifying the entire output set.

Check the selected channel against actual face corners. The external binding flag alone tells little about authored UVs. A local OBJ may contain only the first channel. Decline ambiguous, preview-only or stale mappings. Reject non-finite values, incorrect axes or scale, lost corners, unrelated cage topology, unintended overlap, zero-area UV triangles and missing margin. Report which samples failed. Stacked islands can share a result only if their required values agree.

### Projection and maps

Use a deterministic CPU reference. Rasterize final Low triangles into tiles, reconstruct positions and the tangent frame, then cast from the cage or configured front and rear distances. Restrict the primary hit to matching High geometry. Respect negative and nonuniform scale. Keep hit IDs, distance and barycentric coordinates for reuse. Classify misses, backfaces and wrong-surface hits before filtering or padding. Preserve a validity mask through dilation and mip checks.

| Map | Design and reference sample |
| --- | --- |
| Tangent normal | MikkTSpace-compatible Low basis, +Y convention and one output conversion. Check slopes, mirrored UVs, hard edges and seams. |
| Object normal | Reuse the High hit in the original pair-local XYZ frame. Check transformed pairs, mirrored UVs, and agreement with independent bakes. |
| Ambient occlusion | White for open surfaces. Compare self-only with nearby occluders within a stated distance in meters. Use shared sample directions. |
| Thickness | Distance inward to the same closed thickness group. Report open shells and missing backs. Use the separate inward hemisphere setting for a unitless signal, with explicit miss counts. |
| Curvature | Signed variation of normals over a physical radius. Neutral on a plane, darker in cavities and brighter on convex edges. |
| World normal and position | Preserve placed source normals and a common Low bounding box across sets. |
| ID and opacity | Read bound source data, discrete labels or supplied vertex RGB. Allow explicit hit masks for projected opacity. |
| Height | Measure signed displacement along the Low normal in meters. |
| Bent normal | Sum visible hemisphere directions. Reject undefined directions. |

Keep output processing limited to mesh-map encoding, scalar inversion, geometry-based normal strength and packing. Material transfer, painting, procedural texturing and layer authoring are outside BakeKeel.

### Selection and invalidation

For the door example, move the handle at fixed scale. Include both its old and new bounds when identifying receivers. Read nearby geometry without granting permission to overwrite it. Default `include_affected` to false and list stale neighboring outputs. When enabled, show the expanded write set before the bake.

| Change | Recompute | Reuse when inputs match |
| --- | --- | --- |
| Rigid handle translation | Surrounding AO at both positions | Handle-local normal and self AO |
| Neighbor added, removed or moved | Nearby receivers’ ambient terms | Primary hits and self-only maps |
| Low UV layout changed | Rasterization, projection and maps for the affected set | High acceleration structures |
| Thickness range changed | Thickness | Other maps and compatible hit data |
| Output convention changed | Channel or axis conversion | Stored linear masters |

Search from conservative receiver and cage bounds expanded by the map radius and numerical tolerance. Preserve whole neighboring meshes. With missing old bounds, unbounded distance or incomplete coverage, expand conservatively or report that the bake is incomplete. Store placement-specific AO separately when instances share UVs. Avoid multiplying two AO maps to approximate combined visibility.

Hash the actual inputs, including UVs, normals, source IDs, opacity and transforms where relevant. Derive random samples from stable output identity, pixel and sample index. Tile order and worker count must not change the result. Consider partial atlas writes only with reliable pixel ownership, old and new footprints, filter margins and mip invalidation. Otherwise replace the entire affected set.

### Resource and failure policy

Keep a small spatial index. Load detailed geometry only for each active dependency set and its relevant neighbors. Share immutable local meshes among repeated placements. Measure live, shared and peak allocations across both processes. Check remaining owners in snapshots, caches and acceleration structures after release. Separate index growth from high-resolution work memory.

Validate revisions again before writing. Preserve previous outputs on cancellation, corrupt caches, missing files, invalid input, budget exhaustion or excess projection failures. Mark incomplete work explicitly. One indivisible oversized mesh or a genuinely unbounded search may require a different budget.

### Proposed acceptance evidence

1. **Known geometry.** A plane, slope, mirrored edge, closed slab and open shell test direction, leakage and failure classification. Proposed interior limits are 1° maximum angular error for an 8-bit normal and the greater of 0.01 mm or 0.1% for slab thickness. Expect zero unintended misses on a valid plane, open AO of 1 and neutral flat curvature.
2. **Door and handle.** Compare decoded pixels and validity masks for common outputs against a clean full bake at the same revision. Repeat after movement, deletion, changed neighbors, cancellation and resume. Record map reuse and false shadows at the former location.
3. **Host review.** Compare High, bare Low and mapped Low with matching light and camera. Inspect tangent direction, UVs, seams, linear import, compression and mip leakage. A Unity URP example may use the normal slot and green occlusion channel. Host-specific packing stays outside the reference result.
4. **Scale.** Isolate one object among 1,000 independent parts. Count unrelated High evaluations and reads, with a target of zero. Distinguish cold indexing, first bake, reuse and recomputation at 1K, 2K and 4K. Separate unique geometry from placements. Measure p50, p95, peak memory, live High owners, transferred bytes, rays and cache hits on explicit benchmark runs only.

Use the moving handle as the first test for future incremental work. Validate each reused result against the full baker.
