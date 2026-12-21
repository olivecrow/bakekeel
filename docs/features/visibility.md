# Ambient visibility

Choose which parts cast ambient shadows and shape the rays shared by AO and bent normals.

Choose [AO](ao.md), [bent normals](bent_normal.md) or both. Keep `ao_rays` in 1–4096 per sample. Use `0 < ao_min_m < ao_distance_m <= 10000` after placement. Minimum defaults to 0.00001 m. Rays ignore back-facing hits. The maximum is the search radius. An intersection exactly at the radius counts as open.

- `ao_scope` defaults to `scene` across sets. `pair` restricts rays to the current source, including its disconnected parts.
- `ao_spread_deg` is the full cone angle in (0,180], default 180. Sample around the original source shading normal. `ao_distribution` is `cosine` (default) or `uniform` in solid angle, truncated to that cone.
- For AO, let `u = (max - hitDistance) / (max - min)`. `ao_attenuation` sets the obstruction weight to `u` for `linear` (default), `u²` for `quadratic` or 1 for `none`. Misses have zero weight. AO is one minus the mean, followed by the existing chart filter. Only select attenuation with AO.
- Bent normals sum directions reaching the radius. They share the ray policy and retain binary visibility regardless of attenuation.

In the [two-set fixture](../../examples/mixed.json), compare `scene` with `pair` in fresh destinations. The base darkens and the direction bends away from the canopy only under scene scope. Compare the available controls with [Adobe AO](https://experienceleague.adobe.com/en/docs/substance-3d/bakers/bakers-settings/ambient-occlusion-from-mesh).

Use a CPU build with the advertised feature and a fresh destination for the [example](../../examples/job-mixed.json).

```powershell
.\bakekeel.exe plan --request examples/job-mixed.json --json
.\bakekeel.exe run --request examples/job-mixed.json --json
.\bakekeel.exe check --request examples/verify-mixed.json --json
```

[Results](manifests.md) · [All features](../usage.md)
