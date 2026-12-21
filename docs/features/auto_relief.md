# Automatic relief analysis

Let BakeKeel choose CPU or GPU filtering for each source pair and inspect the actual choice.

Use a Windows build with `gpu` and `auto_relief` in `describe --json`. Set [backend](gpu.md) to `gpu` and supply active [relief bands](relief_bands.md) with either or both normal maps. A CPU job always stays on CPU. Plans, previews and checks never open a device.

## Try a small job

From a fresh directory containing the executable and examples, run

```powershell
$job = Get-Content -Raw examples/job-relief.json | ConvertFrom-Json
$job.params | Add-Member -Force -NotePropertyName backend -NotePropertyValue gpu
$job.output_dir = 'examples/out/auto-relief'
$job.inputs.asset = 'examples/' + $job.inputs.asset
$job | ConvertTo-Json -Depth 16 -Compress | .\bakekeel.exe run --request - --json
'{"interface_version":1,"request_id":"verify","inputs":{"result":"examples/out/auto-relief/keel_result.json"},"params":{}}' | .\bakekeel.exe check --request - --json
```

Expect exit 0 and `passed:true`. The small panel uses CPU filtering and GPU baking. Try a dense source with several resolved widths to exercise the GPU solver. Confirm the choice from the result.

## Read the decision

Both [manifests](manifests.md), `run` and result `check` report `relief_analysis` when at least one strength differs from 1. Older results may omit it.

- `cpu_pairs` and `gpu_pairs` count completed filters and sum to the pair count. Mixed jobs are supported.
- `fallback_pairs` counts CPU retries within `cpu_pairs`. A small job normally has zero retries. The optional `first_fallback` reports `fp64_unavailable`, `memory_budget`, `gpu_limit`, `gpu_error` or `convergence`.
- In `bake_result.json`, `timings_ms.relief` includes analysis, transfers and retries. Device startup is separate under `gpu_init`. The bake path is reported independently by `gpu_api`.

The estimate uses smooth surface node count, spacing, width cutoffs, height measurements and device reuse across pairs or [Rust jobs](rust.md). Texture dimensions do not set the threshold. The GPU handles repeated double-precision solves on the bake device. Topology, height interpretation and final normals stay on CPU. Hardware ray tracing is only used for AO.

BakeKeel checks double precision and local memory headroom before dispatch. A failed filter retries the pair on CPU from the original geometry. Cancellation stops the job. The selected GPU backend still requires a working device for baking. Pair buffers are released before the next source, and the raster phase can reuse the device. For strict repeat comparisons use the same device, settings and build. Rounding near a height cutoff can change membership.

[All features](../usage.md)
