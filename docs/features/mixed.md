# Mixed source pairs

Combine High transfers and direct Low samples in one placed scene.

Use `"mode":"mixed"` in `params` and assign `"mode":"high_to_low"` or `"mode":"lod0"` on **every** [pair](../../examples/mixed.json). The same selection field works in a [handoff descriptor](polykeel.md). Include at least one of each. Omit pair modes in ordinary jobs. An absent High never selects a self-bake implicitly.

Set `front_m` and `rear_m` for projected pairs. Only they may bind a cage. A direct OBJ pair must omit High, cage and both digests. A direct handoff selection reads just the Low payload. Height and projection opacity require a globally projected job. Material opacity still uses the chosen source for each pair. [Relief bands](relief_bands.md) operate on each chosen source. Metric thickness requires **every** source to be closed. Use [inward sampling](inward_thickness.md) for a unitless signal on open sources.

Both modes contribute to the same [scene AO](visibility.md) and position bounds. Primary projection stays within a pair. Expect `mode_counts` with one of each, 12 High triangles and four Low triangles in the example plan. The native manifest records `pair_modes` keyed by ID. Check the base under the upper sheet. Changing scope to `pair` removes its shadow.

Use a CPU build with the advertised feature and a fresh destination for the [example](../../examples/job-mixed.json).

```powershell
.\bakekeel.exe plan --request examples/job-mixed.json --json
.\bakekeel.exe run --request examples/job-mixed.json --json
.\bakekeel.exe check --request examples/verify-mixed.json --json
```

[Results](manifests.md) · [All features](../usage.md)
