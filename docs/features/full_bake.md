# Full High to Low transfer

Select one or more maps for all pairs in a single request. Start with a complete JSON example.

Save this file beside the [example asset](../../examples/bake_input.json) for two separate images.

```json
{
  "interface_version": 1,
  "request_id": "pair-1",
  "inputs": {"asset": "bake_input.json"},
  "output_dir": "out/pair-1",
  "params": {
    "maps": ["normal_ts", "ao"],
    "resolution_px": [512, 512],
    "normal_y": "+Y",
    "padding_px": 8,
    "samples_per_axis": 2,
    "front_m": 0.004,
    "rear_m": 0.004,
    "ao_distance_m": 0.02,
    "ao_rays": 64
  }
}
```

Choose 1–4096 pixels per axis, 0–64 pixels of padding and 1–8 samples per axis. Use nonnegative front and rear ranges with at least one positive distance. AO requires 1–4096 rays and a distance above the [minimum](visibility.md), which defaults to 0.00001 m. Curvature and thickness each require their own positive distance. All distances are capped at 10,000 m.

Specify `normal_y` as `"+Y"` or `"-Y"` for `normal_ts` or tangent-space `bent_normal`. Other jobs may omit the field. Supplied values are always validated. Omit unused map settings. Each map appears once in `params.maps`. Omit `outputs` for one file per map or specify [channel packing](channel_packing.md). Use [plan](plan.md), [run](run.md) and [check](check.md).

All pairs and [texture sets](texture_sets.md) are recomputed. The default `high_to_low` mode requires High and Low inputs. For Low alone choose [LOD0 self-baking](self_bake.md). For both kinds in one scene, use [mixed pairs](mixed.md). All modes reject part filters, regions, reuse and `if_revision`.

The [complete CPU example](../../examples/job-maps.json) adds [placed normals](normal_ws.md), [ID](id.md), [position](position.md), [signed height](height.md), [bent normals](bent_normal.md) and [opacity](opacity.md). Run its [check](../../examples/verify-maps.json) to verify all eleven files.

[All features](../usage.md)
