# LOD0 self-bake

Bake a UV-mapped LOD0 directly, with no High mesh, cage or projection rays.

Set `params.mode` to `"lod0"` and omit `front_m` and `rear_m`. Provide one `low` OBJ for each part in the [asset](../../examples/lod0.json). Omit High, cage and their digests. A PolyKeel handoff uses its Low payloads only. Use a fresh destination.

```powershell
.\bakekeel.exe plan --request examples/job-lod0.json --json
.\bakekeel.exe run --request examples/job-lod0.json --json
'{"interface_version":1,"request_id":"verify","inputs":{"result":"examples/out/lod0/keel_result.json"},"params":{}}' | .\bakekeel.exe check --request - --json
```

Each UV sample takes the exact Low position and interpolated shading normal. With unmodified normals the tangent map is neutral (+Z), even on a curved mesh. The object map stores the original local direction. [AO scope](visibility.md) defaults to all loaded parts, including other texture sets. Curvature samples the part itself. Metric thickness needs a closed, outward-facing component and may cross UV seams. On open sources choose the separate [inward signal](inward_thickness.md) or omit thickness. Use [mixed pairs](mixed.md) to include projected neighbors.

Every set is evaluated. The default [High to Low mode](full_bake.md) still requires High and projection distances.

To modify normal strength without moving the mesh, apply [width and height ranges](relief_bands.md). The tangent map then represents the difference from the original Low frame. Try the [two-height example](relief_bands.md#two-heights-in-one-lod0-job) with one Low mesh and two sets.

Use the [packed CPU example](../../examples/job-maps-lod0.json) with [verify-maps-lod0.json](../../examples/verify-maps-lod0.json). It includes [world normals](normal_ws.md), [position](position.md), [bent normals](bent_normal.md), [ID](id.md) and [material opacity](opacity.md). Height and projection opacity require a separate High mesh.

[All features](../usage.md)
