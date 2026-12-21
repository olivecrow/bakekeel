# Bent normals

Average unblocked hemisphere directions in world or Low tangent space.

Select `"maps":["bent_normal"],"ao_distance_m":0.02,"ao_rays":64,"bent_space":"world"`. By default use 1–4096 cosine rays per sample, a radius above 0.00001 m and at most 10,000 m. Like [AO](ao.md), rays start at the High or LOD0 sample, ignore backfaces and see all sets by default. Choose [visibility options](visibility.md) for pair-only occlusion, minimum distance, spread and distribution. Sum directions reaching the radius without a front hit, then normalize across the texel. AO retains its distance falloff and independent smoothing. A covered texel with no visible direction fails with `NO_VISIBLE_DIRECTION`. Check enclosing faces, radius and sample count.

Decode `bent_normal.png` with `normalize(2 * rgb - 1)`. The exposed example points near world +Y (default). A blocker on one side bends it away. With `"bent_space":"tangent"` expect near +Z on the slab. This setting uses the [Low frame](normal_ts.md) and `normal_y`. Pack `bent_normal.r`, `bent_normal.g` and `bent_normal.b`.

Run `.\bakekeel.exe run --request examples/job-maps.json --json` on a fresh destination using the [CPU example](../../examples/job-maps.json). Use the [verification request](../../examples/verify-maps.json) with `.\bakekeel.exe check --request examples/verify-maps.json --json`. This map requires the development CPU path.

[Adobe baker reference](https://experienceleague.adobe.com/en/docs/substance-3d/bakers/bakers-settings/bent-normals-from-mesh) · [Packing](channel_packing.md) · [All features](../usage.md)
