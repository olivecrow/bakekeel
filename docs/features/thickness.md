# Thickness

Measure the distance to an exit on the same closed source component and normalize it to a chosen range.

Select `thickness` and provide `thickness_range_m` above zero and at most 10,000 meters. The [slab](../../examples/job.json) uses 0.02 m. Omit `outputs` for `thickness.png` or [pack](channel_packing.md) the scalar.

The ray travels inward along the original High or [LOD0](self_bake.md) shading normal to the exit of the same oriented, closed component. BakeKeel divides the distance by the selected range and clamps the result. Inspect missing exits and saturation. An unrelated part cannot supply the exit. Verify source orientation before the [run](run.md).

[All features](../usage.md)
