# Ambient occlusion

Measure accessibility across all source meshes and texture sets with a configurable radius and ray count.

Select `ao`. By default set `ao_distance_m` above 0.00001 and at most 10,000 meters and `ao_rays` to 1–4096. The [slab](../../examples/job.json) uses 0.02 m and 64 rays. Omit `outputs` for `ao.png` or [pack](channel_packing.md) the scalar.

White means open. The source is High for projection and Low for [LOD0](self_bake.md). By default rays sample the cosine hemisphere, ignore backfaces and use linear falloff from a 10 µm minimum to the selected distance. Directions interleave by pixel and sample. A narrow 3×3 range filter stays inside the chart at eight or more rays. Nearby parts can occlude across [sets](texture_sets.md). Use CPU [visibility options](visibility.md) to restrict scope, choose a cone and control distances, distribution and attenuation. On CPU, [bent normals](bent_normal.md) use these same rays for the unblocked direction. GPU jobs with AO prefer [DXR](dxr.md).

[All features](../usage.md)
