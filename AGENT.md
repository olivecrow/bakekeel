# BakeKeel

Run `.\bakekeel.exe describe --json` once. See the [feature index](docs/usage.md) or query the executable.

```powershell
.\bakekeel.exe describe --features --json
.\bakekeel.exe describe --feature normal_os --json
.\bakekeel.exe describe run --schema --json
```

Select `params.maps` including `normal_ts`, `normal_os` or both. For refinement include tangent normals from the first bake. Match Low MikkTSpace, mirrored signs and `normal_y`. Keep maps separate, including AO, curvature and valid thickness. Record sets, UV revision, ranges and coverage. Never derive normals from color or height. For Low alone require advertised self-baking. Never duplicate Low.

Use a fresh destination.

```powershell
.\bakekeel.exe plan --request examples/job.json --json
.\bakekeel.exe run --request examples/job.json --json
.\bakekeel.exe check --request examples/verify.json --json
```

Require exit 0 and `passed:true`. Exit 3 means rejected, 2 invalid, 1 incomplete.
