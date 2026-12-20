# LOD0 self-bake

Bake a UV-mapped LOD0 directly, with no High mesh, cage or projection rays.

Set `params.mode` to `"lod0"` and omit `front_m` and `rear_m`. Provide one `low` OBJ for each part in the [asset](../../examples/lod0.json). Omit High, cage and their digests. A PolyKeel handoff uses its Low payloads only. Use a fresh destination.

```powershell
.\bakekeel.exe plan --request examples/job-lod0.json --json
.\bakekeel.exe run --request examples/job-lod0.json --json
'{"interface_version":1,"request_id":"verify","inputs":{"result":"examples/out/lod0/keel_result.json"},"params":{}}' | .\bakekeel.exe check --request - --json
```

Each UV sample takes the exact Low position and interpolated shading normal. With unmodified normals the tangent map is neutral (+Z), even on a curved mesh. The object map stores the original local direction. AO sees all loaded parts, including other texture sets. Curvature samples the part itself. Thickness needs a closed, outward-facing component and may cross UV seams. Omit thickness on open surfaces.

Every set is evaluated. The default [High to Low mode](full_bake.md) still requires High and projection distances.

To modify normal strength without moving the mesh, apply [width and height ranges](relief_bands.md). The tangent map then represents the difference from the original Low frame. Try the [two-height example](relief_bands.md#two-heights-in-one-lod0-job) with one Low mesh and two sets.

[All features](../usage.md)
