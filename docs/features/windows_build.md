# Build for Windows

Build the CPU, Direct3D 11 or DXR variant from source with the locked dependency set.

Run `cargo build --release --locked`. For a source checkout, use `.\target\release\bakekeel.exe` in the examples. The build looks for `BAKEKEEL_DXC` (path to `dxc.exe`), then `PATH`, then versioned Windows SDK folders. With no compiler found, a warning identifies a D3D11-only build. If the selected compiler fails, use a newer SDK or select D3D11 explicitly. No shader compiler is needed to run the executable.

| Cargo flags | Windows build |
| --- | --- |
| Defaults | DXR when DXC is present, always includes D3D11 |
| `--no-default-features --features gpu` | D3D11 only |
| `--no-default-features` | CPU only |

See [DXR precision, memory and timings](../dxr.md) and [reusing a Rust device](rust.md#run-a-batch-on-one-gpu-device).

[All features](../usage.md)
