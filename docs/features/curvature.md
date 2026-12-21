# Curvature

Estimate signed surface variation around each hit with a radius in meters.

Select `curvature` and supply `curvature_radius_m` above zero and at most 10,000 meters. The [slab](../../examples/job.json) uses 0.002 m. Omit `outputs` to write `curvature.png` or [pack](channel_packing.md) the scalar.

By default four finite differences of the original surface normals, independent of [normal strength](relief_bands.md), estimate curvature at the selected radius. Flat is 0.5, convex is brighter and concave is darker. Unsupported offsets contribute zero. Compare the radius against the relief scale and check edges and flat surfaces before using the mask.

For finer angular sampling, see [4–256 deterministic probes](curvature_sampling.md).

[All features](../usage.md)
