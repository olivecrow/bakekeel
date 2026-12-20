# File requests

Send a UTF-8 job file with paths resolved from its directory.

```powershell
.\bakekeel.exe plan --request examples/job.json --json
```

Use `<op> --request job.json --json` for [plan](plan.md), [run](run.md) or [check](check.md). In [job.json](../../examples/job.json), `bake_input.json` and `out/slab-1` are relative to `examples`. Each referenced manifest owns its relative paths. Use one UTF-8 JSON object up to 8 MiB. Put large arrays and geometry in referenced files. Unknown fields and duplicate keys fail validation. Match the reply's `request_id` to the job.

When changing to [stdin](stdin.md), rebase the job paths.

[All features](../usage.md)
