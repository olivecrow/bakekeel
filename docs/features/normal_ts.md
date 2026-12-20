# Tangent-space normals

Bake High shading into the Low MikkTSpace frame with mirrored UV signs and a selectable Y convention.

Select `"maps":["normal_ts"]` in `params`. Omit `outputs` to write `normal_ts.png` for each set. Match the target's `normal_y` (`"+Y"` or `"-Y"`), smoothing, triangulation and tangent basis. Decode linear RGB with `normalize(2 * rgb - 1)`. The sample slab points along tangent +Z.

For [channel packing](channel_packing.md) use `normal_ts.r`, `normal_ts.g` and `normal_ts.b`. For both spaces, select [both normals](normals.md) together. If only `normal_ts` is needed, remove `normal_os` from [job-normals.json](../../examples/job-normals.json).

[All features](../usage.md)
