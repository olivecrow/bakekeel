# BakeKeel

Bake linear mesh maps from prepared OBJ files. Check capabilities in the [feature index](docs/usage.md) and on the selected build.

```powershell
.\bakekeel.exe describe --json
.\bakekeel.exe describe --features --json
.\bakekeel.exe describe --feature mixed --json
.\bakekeel.exe describe run --schema --json
```

Use a fresh destination. Verify inputs, UVs, normal convention, set coverage and diagnostics.

```powershell
.\bakekeel.exe plan --request examples/job.json --json
.\bakekeel.exe run --request examples/job.json --json
.\bakekeel.exe check --request examples/verify.json --json
```

Require exit 0 and `passed:true`. Exit 3 means rejected, 2 invalid, 1 incomplete.

Check `platform.cpu_maps`, `platform.gpu_maps` and `platform.cpu_only_options`. See [eleven outputs](examples/job-maps.json), [LOD0](docs/features/self_bake.md) and [mixed sources](docs/features/mixed.md). Investigate `INWARD_EMPTY` before using hemisphere thickness.
