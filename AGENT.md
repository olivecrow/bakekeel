# BakeKeel · agent quick start

Run `.\bakekeel.exe describe --json` once per build. With `linear_png16`, set `params.bit_depth` to 8 (default) or 16. With `gpu`, select `params.backend` as `cpu` (default) or `gpu`. GPU AO prefers DXR, then D3D11. Read `result.gpu_api`.

In PowerShell at the package root run `.\bakekeel.exe plan --request examples/job.json --json`, then `.\bakekeel.exe run --request examples/job.json --json`. Use a fresh destination.

Save this as `check.json` at the package root.

```json
{"interface_version":1,"request_id":"verify","inputs":{"result":"examples/out/slab-1/keel_result.json"},"params":{}}
```

Run `.\bakekeel.exe check --request check.json --json`. Require exit 0 and `passed:true`. Exit 3 means failed checks, 2 means invalid input, 1 means incomplete execution. Read `diagnostics` or `error.code`.

[Full bake and channel mapping](docs/usage.md)
