# Raster sampling and padding

Choose output dimensions, subpixel sampling and the dilation radius for UV charts.

Set `resolution_px` to [width, height] with 1–4096 pixels per axis. The top PNG row is V=1. Set `samples_per_axis` to 1–8 for a regular grid in each pixel. A value of 2 traces four spatial samples before filtering. More [PNG precision](linear_png16.md) preserves smaller gradients. Resolve undersampled edges by increasing spatial sampling or resolution.

Set `padding_px` to 0–64. Dilation takes the nearest covered texel inside the pixel-radius disk. Reserve that radius at the border and twice that distance between [UV charts](uv_proof.md).

[All features](../usage.md)
