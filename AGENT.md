# BakeKeel

Run `.\bakekeel.exe describe --json`. See the [feature index](docs/usage.md).

```powershell
.\bakekeel.exe describe --features --json
.\bakekeel.exe describe --feature relief_bands --json
.\bakekeel.exe describe run --schema --json
```

Use prepared OBJ or an optional handoff. BakeKeel stops at linear mesh maps and verification. For Low alone require `self_bake` and set `params.mode` to `lod0`. Match MikkTSpace, mirrored signs and `normal_y`. Use `relief_bands` only to adjust measured geometric detail in shading normals.

Check `maps` and `platform.cpu_maps` before using the [eleven-output development example](examples/job-maps.json). [GPU](docs/features/gpu.md) jobs support only `platform.gpu_maps`. [World normals](docs/features/normal_ws.md) retain placement. `normal_os` retains pair-local axes. [Height](docs/features/height.md) requires High. [ID](docs/features/id.md) and [material opacity](docs/features/opacity.md) require source slot data. Use separate projection opacity jobs for cutouts. Record sets, UVs, ranges and coverage.

Use a fresh destination.

```powershell
.\bakekeel.exe plan --request examples/job.json --json
.\bakekeel.exe run --request examples/job.json --json
.\bakekeel.exe check --request examples/verify.json --json
```

Require exit 0 and `passed:true`. Exit 3 means rejected, 2 invalid, 1 incomplete.
