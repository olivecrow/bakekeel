# Plan a bake

Inspect inputs, planned files, triangle counts and destination conflicts without writing.

```powershell
.\bakekeel.exe plan --request examples/job.json --json
```

Pass a [source job](full_bake.md) with `inputs.asset`. Include `output_dir` to test its availability. Each path list shows at most 16 entries. Check `truncated`, `inputs_total` and `files_total` for larger jobs. An occupied destination reports `OUTPUT_EXISTS` in `blockers` and exits 3. Choose a fresh path before [running](run.md).

Planning loads and validates the meshes. It does not trace rays or test GPU availability. Inspect actual [coverage](manifests.md) after the bake.

[All features](../usage.md)
