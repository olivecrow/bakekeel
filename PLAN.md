# BakeKeel design

**Status** — Proposal. No implementation or measured performance claims.

## Scope and ownership

One baker handles a complete set, selected assets or a region. Reuse is an independent choice. For example, a complete city request may reuse all unchanged maps, and a single selected door may be baked from scratch. Initially the smallest writable unit is a part or independent texture set.

| Participant | Responsibility |
| --- | --- |
| BakeKeel | Map requirements, write scope, projection, sampling, reuse, validation, outputs and temporary memory |
| Geometry provider | Geometry and placement at the requested revision, dependencies, conservative bounds, high-resolution resource lifetime |
| UV provider | Author and validate the chosen low-resolution UVs before baking |
| Host or agent | Choose the provider, prepare files, import maps and verify the result in the target renderer |

Allow prepared files without a modeling tool. PolyKeel is an optional geometry provider. BakeKeel consumes a completed handoff. Compiling geometry does not launch a bake. Keep the geometry selection graph separate from the spatial search for occluders.

## Agent interface target

Adopt the [Keel agent interface v1](https://github.com/olivecrow/worldyard/blob/main/docs/Keel-Agent-Spec.md) when implementation begins. Keep a headless Rust core with a thin `bakekeel` executable. Start with Rust 2024 and a minimum compiler of 1.94.1. A single job runs directly from local files. No editor, SDK, network or MCP registration is required by the design.

- Advertise `plan`, `run` and `check` through `describe --json`. Publish each operation's schemas, side effects, units and resource limits through `describe <op> --schema --json`.
- Accept the same bounded job through `<op> --request job.json --json` or `--request -`. Validate the request version, paths and revision before writing. Keep `plan` and `check` read-only. Preview changes before a write and reject collisions.
- Echo the request ID. Return one JSON response on stdout. Keep `ok` for execution and `passed` for validation. Use exit 0 for completion, 1 for runtime failure, 2 for an invalid request and 3 for completed checks with violations. A missing required test cannot pass.
- Keep images and dense diagnostics in referenced files. A session over stdio is optional. Verify discovery, file and stdin parity, failures, safe writes and the moved-handle comparison before a release. This is a design target only.

## File contract

Start with triangulated OBJ and explicit metadata or a [PolyKeel v1 exchange](https://github.com/olivecrow/polykeel/blob/9338482deadb54751ea0fef5cd33657d4f3e230a/docs/exchange.md). The [door example](https://github.com/olivecrow/polykeel/tree/9338482deadb54751ea0fef5cd33657d4f3e230a/examples/door) provides actual High, Low and cage inputs through the existing SDK. Preserve the original files and any completion manifests. The proposed sidecars below are distinct from the existing v1 records.

- **`bake_input.json`** — Schema version, stable source and placement IDs, revision, High/Low pairs, optional cages, relative paths and digests. Include units, axes, transform, pivot, triangle order, corner normals, tangent convention, selected UV channel, provenance and corner digest. Describe available neighbors, the search radius and whether coverage is complete.
- **Request** — Scope, target maps, output profile, resolution, samples, reuse policy, affected-output policy, memory budget and destination. Default to all selected outputs with valid reuse. A plan view identifies reads, writes, stale maps, estimated costs, failures and missing inputs before committing changes.
- **`bake_result.json`** — Revision and input digests, each map’s actual dependencies, projection distances, settings, paths and hashes, reuse decisions, failure masks and coverage counts. Record geometry preparation and bake completion separately. Publish the final manifest only after verifying the entire output set.

Check the selected channel against actual face corners. The external binding flag alone tells little about authored UVs. A local OBJ may contain only the first channel. Decline ambiguous, preview-only or stale mappings. Reject non-finite values, incorrect axes or scale, lost corners, unrelated cage topology, unintended overlap, zero-area UV triangles and missing margin. Report which samples failed. Stacked islands can share a result only if their required values agree.

## Projection and maps

Use a deterministic CPU reference. Rasterize final Low triangles into tiles, reconstruct positions and the tangent frame, then cast from the cage or configured front and rear distances. Restrict the primary hit to matching High geometry. Respect negative and nonuniform scale. Keep hit IDs, distance and barycentric coordinates for reuse. Classify misses, backfaces and wrong-surface hits before filtering or padding. Preserve a validity mask through dilation and mip checks.

| Map | Design and reference sample |
| --- | --- |
| Tangent normal | MikkTSpace-compatible Low basis, +Y convention and one output conversion. Check slopes, mirrored UVs, hard edges and seams. |
| Ambient occlusion | White for open surfaces. Compare self-only with nearby occluders within a stated distance in meters. Use shared sample directions. |
| Thickness | Distance inward to the same closed thickness group. Report open shells and missing backs. Keep hemisphere occlusion separate from metric thickness. |
| Curvature | Signed variation of normals over a physical radius. Neutral on a plane, darker in cavities and brighter on convex edges. |
| Later map options | Signed height, material IDs and bent normals. Preserve distance units, group IDs and handling of fully occluded directions. |
| Material transfer | Sample source base color, roughness and metallic where UVs and material bindings are available. Separate color conversion from linear data. Declare unsupported shading graphs and missing textures. |

A High material channel is needed only by maps that read it. Keep the master normal and linear masks separate. Treat channel packing, Y orientation and engine presets as output conversions.

## Selection and invalidation

For the door example, move the handle at fixed scale. Include both its old and new bounds when identifying receivers. Read nearby geometry without granting permission to overwrite it. Default `include_affected` to false and list stale neighboring outputs. When enabled, show the expanded write set before the bake.

| Change | Recompute | Reuse when inputs match |
| --- | --- | --- |
| Rigid handle translation | Surrounding AO at both positions | Handle-local normal and self AO |
| Neighbor added, removed or moved | Nearby receivers’ ambient terms | Primary hits and self-only maps |
| Low UV layout changed | Rasterization, projection and maps for the affected set | High acceleration structures |
| Thickness range changed | Thickness | Other maps and compatible hit data |
| Output convention changed | Channel or axis conversion | Stored linear masters |

Search from conservative receiver and cage bounds expanded by the map radius and numerical tolerance. Preserve whole neighboring meshes. With missing old bounds, unbounded distance or incomplete coverage, expand conservatively or report that the bake is incomplete. Store placement-specific AO separately when instances share UVs. Avoid multiplying two AO maps to approximate combined visibility.

Hash the actual inputs, including UVs, normals, materials and transforms where relevant. Derive random samples from stable output identity, pixel and sample index. Tile order and worker count must not change the result. Consider partial atlas writes only with reliable pixel ownership, old and new footprints, filter margins and mip invalidation. Otherwise replace the entire affected set.

## Resource and failure policy

Keep a small spatial index. Load detailed geometry only for each active dependency set and its relevant neighbors. Share immutable local meshes among repeated placements. Measure live, shared and peak allocations across both processes. Check remaining owners in snapshots, caches and acceleration structures after release. Separate index growth from high-resolution work memory.

Validate revisions again before writing. Preserve previous outputs on cancellation, corrupt caches, missing files, invalid input, budget exhaustion or excess projection failures. Mark incomplete work explicitly. One indivisible oversized mesh or a genuinely unbounded search may require a different budget.

## Proposed acceptance evidence

1. **Known geometry.** A plane, slope, mirrored edge, closed slab and open shell test direction, leakage and failure classification. Proposed interior limits are 1° maximum angular error for an 8-bit normal and the greater of 0.01 mm or 0.1% for slab thickness. Expect zero unintended misses on a valid plane, open AO of 1 and neutral flat curvature.
2. **Door and handle.** Compare decoded pixels and validity masks for common outputs against a clean full bake at the same revision. Repeat after movement, deletion, changed neighbors, cancellation and resume. Record map reuse and false shadows at the former location.
3. **Host review.** Compare High, bare Low and mapped Low with matching light and camera. Inspect tangent direction, UVs, seams, linear import, compression and mip leakage. A Unity URP example may use the normal slot and green occlusion channel. Host-specific packing stays outside the reference result.
4. **Scale.** Isolate one object among 1,000 independent parts. Count unrelated High evaluations and reads, with a target of zero. Distinguish cold indexing, first bake, reuse and recomputation at 1K, 2K and 4K. Separate unique geometry from placements. Measure p50, p95, peak memory, live High owners, transferred bytes, rays and cache hits on explicit benchmark runs only.

The first review should cover the file contract, tangent normals and AO on the moving handle. Thickness, curvature, material transfer and scale studies can be assessed independently. These are design criteria for a future product.
