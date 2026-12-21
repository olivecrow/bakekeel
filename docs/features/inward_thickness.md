# Inward hemisphere thickness

Evaluate inward visibility on open or closed sources and count unsupported samples.

Select `thickness`, `"thickness_mode":"hemisphere"` and `thickness_rays` in 2–4096 per covered subpixel. Set `0 < thickness_min_m < thickness_range_m <= 10000` in placed meters. The minimum defaults to 0.00001. `thickness_distribution` uses `cosine` (default) or `uniform` solid angle. `thickness_spread_deg` is the full cone angle in (0,180], default 180.

Cast about the negative source shading normal. Use the closest back-facing intersection inside the interval, ignoring front faces. Only the current source pair contributes, including disconnected sheets. For each hit use `(distance - min) / (max - min)`. Misses contribute zero. Average over **all** rays. This unitless, range-dependent signal combines exit distance and coverage. It can drop when an exit moves beyond the radius. Never infer a distance from this map. Use [metric thickness](thickness.md) for closed-shell measurements.

Inspect `inward_rays`, `inward_misses`, `inward_empty_samples` and `first_inward_empty` in [coverage](manifests.md). Zero counts may be omitted. An `INWARD_EMPTY` warning on run and result check reports the total number of samples without evidence. In the example the open canopy has no exits, so its map is black and every sample is reported empty. The slab has a positive interior response. Primary failures still reject the entire job. Compare [Adobe thickness](https://experienceleague.adobe.com/en/docs/substance-3d/bakers/bakers-settings/thickness-map-from-mesh).

Use a CPU build with the advertised feature and a fresh destination for the [example](../../examples/job-mixed.json).

```powershell
.\bakekeel.exe plan --request examples/job-mixed.json --json
.\bakekeel.exe run --request examples/job-mixed.json --json
.\bakekeel.exe check --request examples/verify-mixed.json --json
```

[Results](manifests.md) · [All features](../usage.md)
