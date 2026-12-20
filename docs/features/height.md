# Signed height

Measure High displacement along the placed Low normal with a symmetric range in meters.

Select `"maps":["height"],"height_range_m":0.004` with [High and Low](full_bake.md). Use a positive range R up to 10,000 m. The signed distance is `dot(HighHit - LowPoint, unitLowNormal)`. It measures the normal component even for an oblique [cage](cage.md). Each sample stores `clamp(0.5 + distance / (2 * R), 0, 1)` before averaging. Outward is brighter. For unclipped values decode `(2 * value - 1) * R`. Use [16 bits](linear_png16.md) for fine differences.

In the example, +1 mm gives 0.625 in `height.png`. At −1 mm expect 0.375. A missing range fails with `HEIGHT_RANGE`. LOD0 and [mixed](mixed.md) jobs lack an independent High on some or all pairs and return `HEIGHT_REQUIRES_HIGH`. Scalar channel name is `height`.

Run `.\bakekeel.exe run --request examples/job-maps.json --json` on a fresh destination using the [CPU example](../../examples/job-maps.json). Use the [verification request](../../examples/verify-maps.json) with `.\bakekeel.exe check --request examples/verify-maps.json --json`. This map requires the development CPU path.

[Adobe baker reference](https://experienceleague.adobe.com/en/docs/substance-3d/bakers/bakers-settings/height-map-from-mesh) · [Packing](channel_packing.md) · [All features](../usage.md)
