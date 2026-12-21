# Thickness

Measure the distance to an exit on the same closed source component and normalize it to a chosen range.

Select `thickness`. The default `thickness_mode` is `metric`. Provide `thickness_range_m` above zero and at most 10,000 meters. The [slab](../../examples/job.json) uses 0.02 m. Omit `outputs` for `thickness.png` or [pack](channel_packing.md) the scalar.

The ray travels inward along the original High or [LOD0](self_bake.md) shading normal to the exit of the same oriented, closed component. BakeKeel divides the distance by the selected range and clamps the result. Only back-facing exits on the connected component count, with no search cutoff. `thickness_range_m` sets the white point in meters. An open shell returns `OPEN_SHELL`. Missing exits reject coverage. An unrelated part cannot supply the exit. Verify source orientation before the [run](run.md) and inspect saturation.

For a unitless signal on open or closed surfaces, choose [inward hemisphere sampling](inward_thickness.md) on CPU. Its range limits the search. Empty samples are reported explicitly.

[All features](../usage.md)
