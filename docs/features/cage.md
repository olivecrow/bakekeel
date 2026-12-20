# Cage and ray distances

Fit projection rays to the matching High mesh with a cage or front and rear distances.

Primary rays start at the front offset or interpolated cage and extend through the Low plus the rear distance. They target the matching High. Set `front_m` and `rear_m` in meters from 0 to 10,000 with at least one positive. Choose distances for the actual relief. Inspect [coverage](manifests.md), especially seams and neighboring geometry.

An optional `cage` path on an OBJ pair must match the Low vertex count and ordered indices and provide outward offsets. Use `cage_sha256` for a lowercase file digest. See the [door and handle](../polykeel.md) for a tested cage and reach.

[All features](../usage.md)
