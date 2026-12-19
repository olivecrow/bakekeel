# BakeKeel · agent quick start

Run `.\bakekeel.exe describe --json` once per build. If `formats` includes `linear_png16`, use `params.bit_depth` 8 (default) or 16. For new options use `.\bakekeel.exe describe run --schema --json`.

In PowerShell at the package root run `.\bakekeel.exe plan --request examples/job.json --json`, then `.\bakekeel.exe run --request examples/job.json --json`. Use a fresh output directory each time.

Save this as `check.json` at the package root.

```json
{"interface_version":1,"request_id":"verify","inputs":{"result":"examples/out/slab-1/keel_result.json"},"params":{}}
```

Run `.\bakekeel.exe check --request check.json --json`. Require exit 0 and `passed:true`. Exit 3 means failed checks, 2 means fix the request, 1 means execution or validation could not finish. Read `diagnostics` or `error.code`.

[Full bake and channel mapping](docs/usage.md)
