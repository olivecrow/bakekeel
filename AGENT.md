# BakeKeel · agent quick start

Run `.\bakekeel.exe describe --json` first. Choose advertised `params.maps` including `normal_ts`, `normal_os` or both. With `linear_png16`, set `params.bit_depth` to 8 or 16. With `gpu`, set `params.backend` to `gpu` for automatic DXR or D3D11. Defaults are 8 and CPU.

For texture refinement request `normal_ts` from the first bake. Match Low MikkTSpace, mirrored signs and `normal_y`. Use `normal_os` only as extra orientation data. Keep every requested map separate, including AO, curvature and valid thickness. Return set IDs, UV revision, ranges and coverage. Never derive normals from color or height. For LOD0 alone require an advertised self-bake mode. Report unsupported modes without duplicating the Low.

In PowerShell at the package root, use a fresh destination.

```powershell
.\bakekeel.exe plan --request examples/job.json --json
.\bakekeel.exe run --request examples/job.json --json
.\bakekeel.exe check --request examples/verify.json --json
```

Require exit 0 and `passed:true`. Exit 3 means failed checks, 2 invalid input, 1 incomplete execution. Read `diagnostics` or `error.code`.

[Full bake and channel mapping](docs/usage.md)
