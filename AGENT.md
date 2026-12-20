# BakeKeel

Run `.\bakekeel.exe describe --json`. See the [feature index](docs/usage.md).

```powershell
.\bakekeel.exe describe --features --json
.\bakekeel.exe describe --feature relief_bands --json
.\bakekeel.exe describe run --schema --json
```

Select `normal_ts`, `normal_os` or both in `params.maps`. Refine from baked tangents. Match MikkTSpace, mirrored signs and `normal_y`. Keep scalar maps separate. Record sets, UVs, ranges and coverage. Never infer normals from color or height. For Low alone require `self_bake` and set `params.mode` to `lod0`. Use `relief_bands` for width and height in meters.

Use a fresh destination.

```powershell
.\bakekeel.exe plan --request examples/job.json --json
.\bakekeel.exe run --request examples/job.json --json
.\bakekeel.exe check --request examples/verify.json --json
```

Require exit 0 and `passed:true`. Exit 3 means rejected, 2 invalid, 1 incomplete.
