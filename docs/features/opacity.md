# Opacity

Read source material opacity or measure the projected High silhouette.

Select `"maps":["opacity"]`. Default `"opacity_source":"material"` reads `"source_attributes":{"steel":{"opacity":0.25}}` per input pair. Use the same source slots as [material ID](id.md), High in a transfer or Low in a self-bake. A missing value gives `MISSING_OPACITY`. Values must be linear 0 (transparent) through 1 (opaque). This data does not change ray intersections. Expect about 0.25 in the example’s `opacity.png`.

For the [projection example](../../examples/job-mask.json), select `"opacity_source":"projection"` with High. A matching front hit contributes 1 and empty space contributes 0. The triangle covers half the receiver. Only an opacity-only job accepts empty samples, counted as `opacity_misses`. Each pair must still have a hit. Wrong-pair hits and backfaces fail. When other maps are selected a miss fails [coverage](manifests.md) for the entire job. Use a separate projection job for cutouts. Projection masks require a globally projected job. [Mixed jobs](mixed.md) support material opacity on each selected source.

Both modes average covered subpixels and apply chart [padding](sampling.md). Use the scalar `opacity` for packing or inversion.

Run `.\bakekeel.exe run --request examples/job-maps.json --json` on a fresh destination using the [CPU example](../../examples/job-maps.json). Use the [verification request](../../examples/verify-maps.json) with `.\bakekeel.exe check --request examples/verify-maps.json --json`. This map requires the development CPU path.

[Adobe baker reference](https://experienceleague.adobe.com/en/docs/substance-3d/bakers/bakers-settings/opacity-mask-from-mesh) · [Packing](channel_packing.md) · [All features](../usage.md)
