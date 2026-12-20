# Preview a write

Validate a run and preview output paths without allocating a GPU device or writing files.

Add `"dry_run":true` at the top level of a [run request](full_bake.md). Use a new destination if you specify one. The CLI returns the planned maps, inputs, files and counts. The real run still computes the entire job.

```powershell
$job = Get-Content -Raw examples/job.json | ConvertFrom-Json
$job.inputs.asset = "examples/bake_input.json"
$job.output_dir = "out/preview"
$job | Add-Member -NotePropertyName dry_run -NotePropertyValue $true
$job | ConvertTo-Json -Depth 10 | .\bakekeel.exe run --request - --json
```

An occupied path returns `OUTPUT_EXISTS` with exit 2. Use [plan](plan.md) to get a blocker list. [Check](check.md) is always read-only and rejects `dry_run:true`.

[All features](../usage.md)
