# Manifests and coverage

Locate every output, check file digests and interpret sampled coverage for large jobs.

- `keel_result.json` records completion, the job ID and the complete artifact list with relative paths, sizes and SHA-256 digests. Standard output lists up to two files and this manifest. Plan path lists show up to 16 entries each, with totals when truncated.
- `bake_result.json` records input digests, effective settings, per-set coverage, timings and channel layouts. [verify.json](../../examples/verify.json) checks this format. Set `inputs.result` to `out/slab-1/keel_result.json` to check the common completion record as well. Keep the original sources available. A result check does not retrace rays.

When more than two sets have been evaluated, the `run` and result `check` replies show two entries in `result.coverage`. A failed set is included. `coverage_totals` sums the counters for all evaluated sets, `coverage_sets_total` gives their count and `truncated:true` marks the sample. Both manifests retain all per-set counters. A result check verifies every output, including files outside the sample.

Use [check](check.md) before import.

Both manifests report the bake mode and any configured [relief bands](relief_bands.md). A legacy result without these settings uses High to Low and unchanged normals. For active bands see [analysis counts and CPU retries](auto_relief.md#read-the-decision) in `relief_analysis`. The wrapper and native record must agree.

When [position](position.md) is selected, both records and the CLI report the same `position_bounds_m`. Result checking recomputes these bounds. For selected maps the CLI and wrapper report `height_range_m`, `bent_space` and `opacity_source`, including the default space and source. The native record keeps the requested [height](height.md), [bent normal](bent_normal.md) and [opacity](opacity.md) options in `params`. Source attributes belong to the digested input descriptor. Only a standalone projection opacity job may report nonzero `opacity_misses`. These count empty covered samples separately from projection errors. The field is omitted at zero.

[All features](../usage.md)
