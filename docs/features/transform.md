# Pair placement

Place each High, Low and cage together while retaining the original local normal axes.

Apply one optional row-major affine 4×4 `transform` to column vectors in all three meshes of a pair. The default is identity. A translation of 1 meter along X uses

```json
{"transform":[[1,0,0,1],[0,1,0,0],[0,0,1,0],[0,0,0,1]]}
```

Use the same meter scale and orientation for every pair. Assembly placement affects [AO](ao.md) between parts. Each [object normal](normal_os.md) still uses the original pair-local axes. For a [PolyKeel handoff](polykeel.md), keep the exported placement.

[World normals](normal_ws.md), [position](position.md) and world [bent normals](bent_normal.md) use placed axes. [Height](height.md) uses the placed Low shading normal and distances in meters.

[All features](../usage.md)
