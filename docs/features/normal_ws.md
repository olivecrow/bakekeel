# World space normals

Store the placed source shading normal along world X, Y and Z.

Select `"maps":["normal_ws"]`. Expect `normal_ws.png` per set. Decode with `normalize(2 * rgb - 1)`. The source is the High hit or the direct Low sample. Input normals use the inverse transpose of the [placement](transform.md), are normalized per corner and interpolated at the sample. Face normals follow the transformed winding. [Relief bands](relief_bands.md) apply before encoding. Translation and `normal_y` have no effect.

The example slab points along +Y. A 90° turn about +Z sends it to −X while [normal_os](normal_os.md) stays +Y. Pack `normal_ws.r`, `normal_ws.g` and `normal_ws.b`. Compare [tangent normals](normal_ts.md).

Run `.\bakekeel.exe run --request examples/job-maps.json --json` on a fresh destination using the [CPU example](../../examples/job-maps.json). Use the [verification request](../../examples/verify-maps.json) with `.\bakekeel.exe check --request examples/verify-maps.json --json`. This map requires the development CPU path.

[Adobe baker reference](https://experienceleague.adobe.com/en/docs/substance-3d/bakers/bakers-settings/world-space-normals) · [Packing](channel_packing.md) · [All features](../usage.md)
