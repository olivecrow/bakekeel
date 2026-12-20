# Object-space normals

Encode each pair’s local source shading normal in XYZ, even when placed parts share an atlas.

Select `"maps":["normal_os"]` in `params`. Omit `outputs` for `normal_os.png` in each set. This job skips tangent generation. BakeKeel undoes placement with the transpose of the linear part of the [pair transform](transform.md) and renormalizes. Translation and mirrored UVs do not flip local axes. The required `normal_y` field affects tangent-space output only. Use [normal_ws](normal_ws.md) for placed axes.

Decode linear RGB with `normalize(2 * rgb - 1)` in the original local coordinates, +Y up and +Z forward. On the example slab the object normal points along +Y. Keep the pair identity if consumers transform these vectors into assembly coordinates.

Pack `normal_os.r`, `normal_os.g` and `normal_os.b` or request [both normals](normals.md). To try object-only output, remove `normal_ts` from [job-normals.json](../../examples/job-normals.json).

In [LOD0 mode](self_bake.md), Low supplies the source normal. Optional [relief bands](relief_bands.md) apply before conversion to local XYZ.

[All features](../usage.md)
