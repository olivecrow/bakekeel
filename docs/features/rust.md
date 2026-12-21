# Rust jobs and device lifetime

Call the library once or reuse one GPU device across independent full bakes.

Call `bakekeel::job(op, bytes, base, cancel)` with an operation name, UTF-8 request bytes, a base directory and an `&AtomicBool`. It returns the exit code and JSON response. Use a fresh flag per call and set it to true to request cancellation. Rust callers constructing `Params` directly must supply `bit_depth` as `8` or `16` and `backend` as `Backend::Cpu` or `Backend::Gpu`.

Existing JSON jobs and both `job` entry points remain valid. For Rust struct literals add `height_range_m: None`, `opacity_source: None` and `bent_space: None` to `Params`, plus `source_attributes: Default::default()` to `Pair`. For sampling extensions initialize the optional `Params` fields `ao_scope`, `ao_min_m`, `ao_spread_deg`, `ao_distribution`, `ao_attenuation`, `curvature_rays`, `thickness_mode`, `thickness_rays`, `thickness_min_m`, `thickness_spread_deg`, `thickness_distribution` and `id_source` with `None` for legacy behavior. Use `Pair.mode: None` outside `BakeMode::Mixed`. Extend exhaustive `BakeMode`, `Map` and `Source` matches for the [additional maps](../usage.md#maps). See [the full example](../../examples/job-maps.json) for JSON configuration.

For consecutive jobs, create `let mut baker = bakekeel::Baker::default();` and call `baker.job(op, bytes, base, cancel)` for each request. A successful GPU run keeps at most one compatible device and its shader alive until `drop(baker)` or the end of the scope. Changing between DXR and D3D11 opens a new device. Every job reloads inputs, rebuilds geometry, recomputes all samples and releases its buffers. [Automatic analysis](auto_relief.md) can use the cached device. It releases each pair’s temporary graph and solver buffers before rasterization. Use `bakekeel::job` for a single call that releases its device on return.

### Run a batch on one GPU device

Use a single `Baker` for all requests. This example takes local job files, resolves inputs relative to each job, prints one reply per job and stops on the first failed job. Set `params.backend` to `"gpu"` in each request and give each a new output directory.

```rust
use std::{env, fs, io, process::ExitCode, sync::atomic::AtomicBool};

fn main() -> io::Result<ExitCode> {
    let mut baker = bakekeel::Baker::default();
    for path in env::args_os().skip(1) {
        let path = fs::canonicalize(path)?;
        let request = fs::read(&path)?;
        let cancel = AtomicBool::new(false);
        let (code, reply) = baker.job("run", &request, path.parent().unwrap(), &cancel);
        println!("{reply}");
        if code != 0 {
            return Ok(ExitCode::from(code));
        }
    }
    Ok(ExitCode::SUCCESS)
}
```

[File jobs](file_jobs.md) · [Exit codes and cancellation](cancellation.md) · [Check a result](check.md) · [All features](../usage.md)
