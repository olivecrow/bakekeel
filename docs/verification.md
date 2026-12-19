# Verification

Tested on Windows x86-64 MSVC with Rust 1.94.1. The binary reports `bakekeel 0.1.0` with `--version`. The packaged build identifies `v0.1.0-beta.1` in `describe --json`. Other platforms are unverified.

| Keel v1 check | Observed result |
| --- | --- |
| Discovery | Passed. Version, operations and self-contained JSON Schema 2020-12 documents loaded from a clean directory. |
| Round trip | Passed. File and stdin jobs agreed in a Unicode path with spaces. The slab produced two identical PNGs with one and multiple CPU workers. |
| Failure | Passed. Malformed JSON, duplicate keys, excessive requests, unknown fields, unsupported versions and missing files returned structured errors. |
| Verdicts | Passed. Success, rejection, corrupt files and incomplete checks returned the expected exit, `ok` and `passed` values. |
| Safe writes | Passed. Preview, cancellation during staging, collision and input drift preserved existing files. A Windows console break returned `CANCELLED` and left no published or staged directory. |
| Many sets | Passed. Replies sampled two of 20 sets and totaled all counters. Both manifests kept all 20 records. Both checks detected corruption in an unsampled file. A rejected final set appeared in the failure sample. |
| Independent example | Full slab passed via both manifests. Local moving-handle baking is outside this build and remains unverified. |

The [slab](../examples/job.json) covers 147,456 texels and 589,824 spatial samples. The CLI tests also cover single maps, packed channels, inversion, constants, mirrored seams, signed curvature, thickness, two sets and scene occlusion.

## CPU update

See [time, accuracy and memory](performance.md) for CPU commit `ec6e916`. Both PNG depths passed channel packing, inversion, header checks and chart filtering across tile and band boundaries. Twelve additional cases matched legacy 8-bit pixels. Both depths produced identical pixels with one and twelve workers for each case. The new checker also accepts older results without a recorded bit depth.

## GPU update

See [CPU and GPU measurements](gpu.md) for timings, reference errors and memory. The Windows source build exercised both PNG depths, all four maps, packing, projection failures and device reuse with changing inputs. Across 12 additional scenes and sampling configurations, both depths matched CPU coverage and all 84 PNGs. The hardware tests cover grids from 1×1 through 8×8, split rows with 4096 AO rays and empty bands. A Windows console break during a 4K GPU bake returned `CANCELLED` and left no output or staging directory. A CPU-only build verified completed GPU results from both manifest formats. Planning and dry runs do not require hardware.

## Actual mesh exchange

The [door walkthrough](polykeel.md) with PolyKeel v0.1.0-beta.1 produced two sets and four verified PNGs. A second test unwrapped and packed both parts with UVKeel v1.0.0-beta.1, then rebound their attachments. All 72 corners matched at float32 precision after re-export. With 3 mm cages and 8 mm rear reach, both runs reported zero misses, wrong hits and backfaces. Reducing the rear reach to 5 mm on the repacked input missed 126 handle samples. That job exited 3 with `COVERAGE` and left no output.

The GPU comparison repeated the door export with its original UV attachments. Both the standard bake and a 16-bit version with 3×3 sampling and curvature matched the CPU files and coverage for the door and handle.

## Reproduce the checks

Run the [example commands](../README.md#bake-the-example) with a fresh destination. From a source checkout run `cargo test --locked --release`, `cargo fmt --check` and `cargo clippy --locked --release --all-targets -- -D warnings`.

Use `cargo test --locked --release -- --include-ignored` on a machine with a hardware D3D11 adapter to include the two GPU tests. Run `cargo test --locked --release --no-default-features` to test a CPU-only build. Rebuild with `cargo build --locked --release` for the GPU-capable executable.

The current agent guide used 231 tokens with tiktoken 0.14.0, o200k_base and the final newline.

## Performance against other tools

The [full bake comparison](comparison.md) covers TextureCraft 0.7.3 and Steam Substance 3D Painter 7.4.3. The current CPU and a reused GPU each beat both tools in all five rounds at every tested size. At 512² a fresh GPU missed the paired speed target against TextureCraft. The joint accuracy target remains unmet. The source build matched CPU and GPU files in every round.
