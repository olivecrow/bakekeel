# Ambient occlusion

Measure accessibility across all High meshes and texture sets with a configurable radius and ray count.

Select `ao`. Set `ao_distance_m` above 0.00001 and at most 10,000 meters and `ao_rays` to 1–4096. The [slab](../../examples/job.json) uses 0.02 m and 64 rays. Omit `outputs` for `ao.png` or [pack](channel_packing.md) the scalar.

White means open. Rays sample the cosine hemisphere, ignore backfaces and use linear falloff from a 10 µm minimum to the selected distance. Directions interleave by pixel and sample. A narrow 3×3 range filter stays inside the chart at eight or more rays. Nearby parts can occlude across [sets](texture_sets.md). GPU jobs with AO prefer [DXR](dxr.md).

[All features](../usage.md)
