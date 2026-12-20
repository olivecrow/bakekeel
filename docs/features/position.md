# Position

Normalize placed Low XYZ against one bounding box across all texture sets.

Select `"maps":["position"]`. Expect `position.png` with linear RGB in 0–1. For each axis, decode `min + value * (max - min)` in meters using `result.position_bounds_m` (two XYZ arrays, lower then upper). A flat axis stores 0.5. Only referenced Low vertices after [placement](transform.md) contribute bounds. The same bounds apply to each [set](texture_sets.md), independent of High relief and cage size.

Check the example for a left-to-right red ramp, neutral green and blue increasing toward the bottom. Extract one axis with a one-channel layout such as `{"file":"x.png","channels":["position.r"]}`. Green and blue use `position.g` and `position.b`.

Run `.\bakekeel.exe run --request examples/job-maps.json --json` on a fresh destination using the [CPU example](../../examples/job-maps.json). Use the [verification request](../../examples/verify-maps.json) with `.\bakekeel.exe check --request examples/verify-maps.json --json`. This map requires the development CPU path.

[Adobe baker reference](https://experienceleague.adobe.com/en/docs/substance-3d/bakers/bakers-settings/position) · [Packing](channel_packing.md) · [All features](../usage.md)
