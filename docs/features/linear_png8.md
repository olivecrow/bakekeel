# Linear 8-bit PNGs

Write compact 8-bit data maps with directional quantization for RGB normals.

Omit `params.bit_depth` or set it to the integer `8`. The setting applies to every texture in the job. BakeKeel filters in floating point and searches nearby RGB triples for the closest normal direction. Scalar inversion complements the stored code. Keep sRGB conversion disabled for data maps.

The [slab example](../../examples/job.json) writes an 8-bit tangent normal and an RGBA mask. Check dimensions and precision after import. See [16-bit output](linear_png16.md) for extra precision and [channel packing](channel_packing.md) for custom layouts.

[All features](../usage.md)
