# Object-space normals

Encode each pair’s local High shading normal in XYZ, even when placed parts share an atlas.

Select `"maps":["normal_os"]` in `params`. Omit `outputs` for `normal_os.png` in each set. This job skips tangent generation. BakeKeel undoes placement with the transpose of the linear part of the [pair transform](transform.md) and renormalizes. Translation and mirrored UVs do not flip local axes. The required `normal_y` field affects only [tangent normals](normal_ts.md).

Decode linear RGB with `normalize(2 * rgb - 1)` in the original local coordinates, +Y up and +Z forward. On the example slab the object normal points along +Y. Keep the pair identity if consumers transform these vectors into assembly coordinates.

Pack `normal_os.r`, `normal_os.g` and `normal_os.b` or request [both normals](normals.md). To try object-only output, remove `normal_ts` from [job-normals.json](../../examples/job-normals.json).

[All features](../usage.md)
