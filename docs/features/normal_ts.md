# Tangent-space normals

Bake source shading into the Low MikkTSpace frame with mirrored UV signs and a selectable Y convention.

Select `"maps":["normal_ts"]` in `params`. Omit `outputs` to write `normal_ts.png` for each set. Provide `normal_y` for this map and for [tangent bent normals](bent_normal.md). Other jobs can omit it. Match the target's `normal_y` (`"+Y"` or `"-Y"`), smoothing, triangulation and tangent basis. Decode linear RGB with `normalize(2 * rgb - 1)`. The sample slab points along tangent +Z.

For [channel packing](channel_packing.md) use `normal_ts.r`, `normal_ts.g` and `normal_ts.b`. Select [multiple shading normals](normals.md) together to include local or world axes. If only `normal_ts` is needed, remove `normal_os` from [job-normals.json](../../examples/job-normals.json).

For [LOD0](self_bake.md) the original Low defines the tangent frame. A matching unmodified surface yields neutral +Z. [Relief bands](relief_bands.md) can change this direction.

[All features](../usage.md)
