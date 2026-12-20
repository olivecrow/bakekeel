# Check sources and results

Audit the original inputs or verify every output using either manifest.

```powershell
.\bakekeel.exe check --request examples/job.json --json
.\bakekeel.exe check --request examples/verify.json --json
'{"interface_version":1,"request_id":"verify","inputs":{"result":"examples/out/slab-1/keel_result.json"},"params":{}}' | .\bakekeel.exe check --request - --json
```

The first form validates geometry, stored UVs, digests and settings without a bake. Use the other forms after [running the example](run.md). Pass only `inputs.result` with `params:{}` and keep original files available. Both [manifest formats](manifests.md) verify all sets, coverage and decoded textures without retracing rays. A source check cannot confirm the output.

Match `request_id`, exit 0, `ok:true` and `passed:true`. Exit 3 means rejection. For incomplete checks, see [exit codes](cancellation.md).

[All features](../usage.md)
