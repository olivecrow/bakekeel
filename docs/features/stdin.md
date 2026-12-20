# Standard input

Pipe a single UTF-8 JSON object with paths resolved from the current directory.

Use `--request -` and close stdin after one document, at most 8 MiB. Run this PowerShell example from the package root.

```powershell
$job = Get-Content -Raw examples/job.json | ConvertFrom-Json
$job.inputs.asset = "examples/bake_input.json"
$job.output_dir = "out/slab-stdin"
$job | ConvertTo-Json -Depth 10 | .\bakekeel.exe plan --request - --json
```

The input manifest still resolves mesh paths from its own directory. See [file jobs](file_jobs.md) for the base directory rule. The CLI returns a single JSON object and a newline. Check [exit codes](cancellation.md) as well.

[All features](../usage.md)
