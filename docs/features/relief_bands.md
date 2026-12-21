# Normal strength by physical size

Adjust tangent, object and world shading normals by physical width and height while retaining the original AO, curvature and thickness.

Select at least one [normal map](normals.md). Use a triangulated source that resolves the relief and has consistent shading normals. Use the following option in `params`, or try the [ribbed panel](../../examples/job-relief.json) in a fresh output directory.

```json
{
  "relief_bands": [
    {"min_width_m":0.004, "max_width_m":0.025, "min_height_m":0.0005, "max_height_m":0.0015, "strength":1.8}
  ]
}
```

```powershell
.\bakekeel.exe plan --request examples/job-relief.json --json
.\bakekeel.exe run --request examples/job-relief.json --json
'{"interface_version":1,"request_id":"verify","inputs":{"result":"examples/out/ribs/keel_result.json"},"params":{}}' | .\bakekeel.exe check --request - --json
```

The example has eight ridges across 100 mm with a 1 mm peak-to-trough height. Compare it with a run in a different directory at strength 1. The normal maps gain slope on the ridges. AO and curvature should match exactly with the same backend. The check reports the selected bands.

## Two heights in one LOD0 job

The [combined example](../../examples/job-lod0-relief.json) uses one [UV-mapped mesh](../../examples/ribs.obj) as Low in [two placements](../../examples/lod0-ribs.json). Both have 12.5 mm spacing. Vertical scaling changes the second height from 1 mm to 3 mm. Run the same commands with `examples/job-lod0-relief.json` and check `examples/out/lod0-ribs/keel_result.json`. No High is needed.

Compare with an empty band list in a fresh output directory. The object normals flatten on `shallow` and steepen on `deep`. Both tangent maps now encode a correction from neutral +Z. Verify that AO and curvature stay unchanged in both sets.

## Range rules

Use up to 16 bands. All lengths are meters after [placement](transform.md). A millimeter is 0.001 m. Omitted minima are zero. Each maximum must exceed its minimum. Values must be finite and lengths must be in 0–10000 m.

- `max_width_m` is required. Together with `min_width_m` it sets the surface wavelength range. Width has a smooth transition with half response at each isolated cutoff. Zero minimum includes all finer scales.
- `min_height_m` is inclusive. `max_height_m` is exclusive and defaults to unbounded. Omit both height limits for width alone. Use adjacent height ranges to set different strengths at the same width. Ranges overlapping on both axes are rejected.
- `strength` ranges from 0 to 16. Zero suppresses the selected component, 1 leaves it unchanged and 2 adds the component once. Other scales retain their original weight. An omitted or empty list has no effect.

## Measurement and limits

Filtering follows connected mesh edges on High or on [LOD0 itself](self_bake.md). Shared position indices cross UV seams. Disconnected sheets and normal discontinuities over 60 degrees separate neighborhoods. UV resolution and ray length do not set the scale.

Width is the period of surface detail. Height estimates the local peak-to-trough displacement in the selected width range. It measures the local energy of displacements perpendicular to the smoothed mesh and uses their slope to correct for width filtering, calibrated to a sinusoid. A constant High-to-Low offset adds no relief. A shading-only detail on flat geometry has no geometric height. Omit height limits to tune such detail by width. Edges, short ridges, sparse triangulation and mixed frequencies affect the estimate. Check representative areas before choosing tight thresholds.

BakeKeel filters the source once per part before rasterization. CPU jobs use the CPU solver. GPU jobs with [automatic analysis](auto_relief.md) can use double-precision GPU compute for expensive pairs. Only normal directions change. All three spaces use the same adjusted direction, normalized within the original hemisphere. [World normals](normal_ws.md) require CPU. Bent directions, position, signed height, material attributes and projected coverage stay unchanged. In LOD0 mode tangent normals encode the change relative to the original Low. [Manifests](manifests.md) record the ranges and active filter time under `timings_ms.relief`.

[All features](../usage.md)
