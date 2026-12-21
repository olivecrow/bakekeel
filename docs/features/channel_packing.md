# Channel packing

Write grayscale, RGB or RGBA PNGs with selected components, scalar inversion and constants.

Omit `params.outputs` for one PNG per selected map or supply an array of layouts. Use `normal_ts.r`, `normal_ts.g`, `normal_ts.b` and the equivalent `.r`, `.g`, `.b` components of `normal_os`, [normal_ws](normal_ws.md), [id](id.md), [position](position.md) and [bent_normal](bent_normal.md). Scalar names are `ao`, `curvature`, `thickness`, [height](height.md) and [opacity](opacity.md). Only scalars support inversion.

See [packed LOD0](../../examples/job-maps-lod0.json) for ID and transparency in one file. Channel sources are limited to the current bake. External textures, material operations and layer mixing are unsupported.

Choose 1, 3 or 4 channels per file. Use scalar sources, encoded components, 0, 1 or `{"source":"ao","invert":true}`. Include every selected map and no others. Set IDs and PNG basenames use portable ASCII letters, digits, periods, hyphens and underscores. Names are case-insensitively unique per set. Images are linear UNORM8 or UNORM16 with the top row at V=1. Dilation uses the nearest covered texel in a pixel-radius disk.

To create an inverted AO channel next to thickness and a constant, select `ao` and `thickness` with their required settings and add this `outputs` array to `params`.

```json
[{"file":"packed.png","channels":[{"source":"ao","invert":true},"thickness",0]}]
```

[Ambient occlusion](ao.md) · [Thickness](thickness.md) · [16-bit output](linear_png16.md) · [All features](../usage.md)
