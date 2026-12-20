# Run a full bake

Bake every pair and set into a new directory with verified textures and two manifests.

```powershell
.\bakekeel.exe run --request examples/job.json --json
.\bakekeel.exe check --request examples/verify.json --json
```

Choose a fresh `output_dir` on the source volume in a [full job](full_bake.md). Repeating a request ID still requires a new destination. BakeKeel checks staged PNGs and input digests, writes [both manifests](manifests.md) and publishes the directory in one rename. A rejected projection leaves no published destination. Keep sources and results together for [verification](check.md).

Use [dry_run](dry_run.md) to preview. See [cancellation and recovery](cancellation.md) if interrupted.

[All features](../usage.md)
