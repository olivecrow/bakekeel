# Manifests and coverage

Locate every output, check file digests and interpret sampled coverage for large jobs.

- `keel_result.json` records completion, the job ID and the complete artifact list with relative paths, sizes and SHA-256 digests. Standard output lists up to two files and this manifest. Plan path lists show up to 16 entries each, with totals when truncated.
- `bake_result.json` records input digests, effective settings, per-set coverage, timings and channel layouts. [verify.json](../../examples/verify.json) checks this format. Set `inputs.result` to `out/slab-1/keel_result.json` to check the common completion record as well. Keep the original sources available. A result check does not retrace rays.

When more than two sets have been evaluated, the `run` and result `check` replies show two entries in `result.coverage`. A failed set is included. `coverage_totals` sums the counters for all evaluated sets, `coverage_sets_total` gives their count and `truncated:true` marks the sample. Both manifests retain all per-set counters. A result check verifies every output, including files outside the sample.

When configured, `result.quality` records effective [visibility](visibility.md), [inward sampling](inward_thickness.md), [curvature](curvature_sampling.md) and [ID](id_sources.md) settings. For [mixed jobs](mixed.md), `mode_counts` reports pairs by source and the native record includes the exact `pair_modes` mapping. Generated labels include a native `id_palette`. Checking recomputes the mappings from the input files.

A rejected projection reports `first_failure` per affected set. Its `x`, `y` are zero-based PNG coordinates from the top left. `pair_index` addresses the input order. `reason` distinguishes `miss`, `wrong_hit`, `backface` and `missing_exit`. No output directory is published. The independent `INWARD_EMPTY` warning describes uncovered inward directions on a valid primary sample. Inspect each set’s counters and `first_inward_empty`.

Use [check](check.md) before import.

Both manifests report the bake mode and any configured [relief bands](relief_bands.md). A legacy result without these settings uses High to Low and unchanged normals. For active bands see [analysis counts and CPU retries](auto_relief.md#read-the-decision) in `relief_analysis`. The wrapper and native record must agree.

When [position](position.md) is selected, both records and the CLI report the same `position_bounds_m`. Result checking recomputes these bounds. For selected maps the CLI and wrapper report `height_range_m`, `bent_space` and `opacity_source`, including the default space and source. The native record keeps the requested [height](height.md), [bent normal](bent_normal.md) and [opacity](opacity.md) options in `params`. Source attributes belong to the digested input descriptor. Only a standalone projection opacity job may report nonzero `opacity_misses`. These count empty covered samples separately from projection errors. The field is omitted at zero.

[All features](../usage.md)
