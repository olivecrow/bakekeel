# Discover the interface

Find capabilities, read one guide or get the exact schema for a job.

Run these commands from the package root. Discovery never opens a GPU, reads a project, writes files or requires a network connection.

```powershell
.\bakekeel.exe describe --json
.\bakekeel.exe describe --features --json
.\bakekeel.exe describe --feature channel_packing --json
.\bakekeel.exe describe check --schema --json
```

Cache discovery per build. Check `interface_version`, `version`, `release_tag` and the required operations, maps and formats. A source build can have a null tag. The catalog marks build support in `available`. Resolve each `doc` from the package root. A single guide returns `feature` and `markdown`. An unknown ID returns `UNKNOWN_FEATURE` and exit 2.

Check `platform.cpu_maps` and, for a GPU build, `platform.gpu_maps` before preparing a job. Use `platform.cpu_only_options` for the development CPU extensions. `map_options` lists supported spaces, visibility mask choices and source requirements. Development builds and older releases can share a version string.

Choose `plan`, `run` or `check` for the schema command. The job and input descriptor use separate versions. Read the request, result and asset schemas before supplying unfamiliar fields. Use [file jobs](file_jobs.md) or [stdin](stdin.md) for work.

[All features](../usage.md)
