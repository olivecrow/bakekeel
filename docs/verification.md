# Verification

## Historical beta 2 checks

Tested on Windows x86-64 MSVC with Rust 1.94.1. The binary reports `bakekeel 0.1.0-beta.2` with `--version`. The packaged build identifies `v0.1.0-beta.2` in `describe --json`. Other platforms are unverified.

| Keel v1 check | Observed result |
| --- | --- |
| Discovery | Passed. The [feature index](usage.md) covers every advertised operation, map, format and feature. Tests compare each embedded guide with its package file and check build availability. All operation schemas load from a clean directory. |
| Round trip | Passed. File and stdin jobs agreed in a Unicode path with spaces. The slab produced two identical PNGs with one and multiple CPU workers. |
| Failure | Passed. Malformed JSON, duplicate keys, excessive requests, unknown fields, unsupported versions and missing files returned structured errors. |
| Verdicts | Passed. Success, rejection, corrupt files and incomplete checks returned the expected exit, `ok` and `passed` values. |
| Safe writes | Passed. Preview, cancellation during staging, collision and input drift preserved existing files. A Windows console break returned `CANCELLED` and left no published or staged directory. |
| Many sets | Passed. Replies sampled two of 20 sets and totaled all counters. Both manifests kept all 20 records. Both checks detected corruption in an unsampled file. A rejected final set appeared in the failure sample. |
| Independent example | Full slab passed via both manifests. Local moving-handle baking is outside this build and remains unverified. |

The [slab](../examples/job.json) covers 147,456 texels and 589,824 spatial samples. The CLI tests also cover single maps, packed channels, inversion, constants, mirrored seams, signed curvature, thickness, two sets and scene occlusion.

## Sampling and source selection

Run `cargo test --locked --release --test jobs quality::`. The CLI cases in `tests/jobs/quality.rs` read PNGs and check both source modes, visibility across sets, back-facing inward exits, empty samples, signed curvature after rotation, discrete and continuous IDs, rejected settings, coverage locations and record tampering. Run [mixed](features/mixed.md) and [vertex color](features/id_sources.md) in separate fresh destinations.

## Development mesh maps

Run `cargo test --locked --release --test jobs maps::` from a source checkout. The CLI tests in `tests/jobs/maps.rs` decode PNG bytes from neutral inputs. They check the full 16-bit transfer, packed LOD0 maps, placement and inverse-transpose normals, signed height clipping, unblended IDs, transparent edges, shared Low bounds and occlusion across sets. Rejections cover missing attributes, unsupported GPU selections, absent visible directions, mixed-map projection misses and modified records. Run the hardware tests separately on a suitable Windows adapter.

## Development features

Use `describe --json` to check for `self_bake` and `relief_bands`. Beta 2 predates both features.

- [LOD0](features/self_bake.md) accepts a UV-mapped Low on its own. A six-chart 10 mm closed plate tests exit rays across seams, occlusion across two sets and both bit depths. An open sheet must fail [metric thickness](features/thickness.md) validation. [Inward sampling](features/inward_thickness.md) can evaluate it and report missing evidence.
- The [ribbed panel](features/relief_bands.md) has a 12.5 mm period and 1 mm peak-to-trough height. The center responds to a 0.9–1.1 mm selection across five width ranges and stays unchanged for 0.5–0.9 mm. Tests cover rotation, scale, resolution, split UVs, tangent Y, a broad curve under finer relief and independent normal outputs.
- On the closed ribbed fixture, compare all three original scalar PNGs byte for byte with the adjusted job on the same backend. Check both modes, both sets and agreement of both normal directions with the CPU reference.

## CPU update

See [time, accuracy and memory](performance.md) for CPU commit `ec6e916`. Both PNG depths passed channel packing, inversion, header checks and chart filtering across tile and band boundaries. Twelve additional cases matched legacy 8-bit pixels. Both depths produced identical pixels with one and twelve workers for each case. The new checker also accepts older results without a recorded bit depth.

## Normal spaces

The [normal example](../examples/job-normals.json) verifies two RGB outputs. Tests cover either map alone, both together, mixed channels, invalid layouts, a mirrored UV seam, both tangent Y signs and a rotated, reflected, non-uniformly scaled slope. The three-set hardware test combines both normals and all three scalars in one job. Two parts on a shared atlas face different directions in the assembly and retain their own local axes.

Across 12 smaller cases at both depths, adding `normal_os` preserved all 84 original PNGs. The 32 additional object normal files matched across CPU, D3D11 and the DXR path.

On the [4K fixtures](dxr.md#full-4k-jobs), 8- and 16-bit normal files matched byte for byte across CPU, D3D11 and the DXR path with AO. Separate D3D11 passes reproduced the joint output. Adding object normals preserved the previous DXR tangent and AO files in all three sets.

With only normals selected, the RTX 3070 used D3D11. The following medians cover the same three 4K sets over three rounds with rotating execution order. Each CLI call used a fresh device. Times include scene preparation and PNG writes. The separate column sums the two single-map times in each round before taking the median.

| Bits | Separate | Together | Time saved |
| ---: | ---: | ---: | ---: |
| 8 | 3.127 s | 2.516 s | 19.6% |
| 16 | 2.940 s | 1.673 s | 43.1% |

A separate double-precision tracer sampled 4,096 interior texels per set, including 128 near the seam. At the same 2×2 sample positions, mean object-normal error ranged from 0.116° to 0.120° at 8 bits and 0.00070° to 0.00075° at 16 bits. Against a denser 32×32 grid, one thin assembly edge differed by about 38° at both depths. Extra precision cannot recover detail missed between samples.

## Windows GPU selection

See [DXR verification](dxr.md) for the integrated GPU path, availability checks, cross-set AO, memory and 16-bit results. The earlier D3D11 comparisons below remain useful for the fallback path.

## Direct3D 11 baseline

See [CPU and GPU measurements](gpu.md) for timings, reference errors and memory. The Windows source build exercised both PNG depths, the original four maps, packing, projection failures and device reuse with changing inputs. Across 12 additional scenes and sampling configurations, both depths matched CPU coverage and all 84 PNGs. The hardware tests cover grids from 1×1 through 8×8, split rows with 4096 AO rays and empty bands. A Windows console break during a 4K GPU bake returned `CANCELLED` and left no output or staging directory. A CPU-only build verified completed GPU results from both manifest formats. Planning and dry runs do not require hardware.

## Actual mesh exchange

The [door walkthrough](polykeel.md) with PolyKeel v0.1.0-beta.1 produced two sets and four verified PNGs. A second test unwrapped and packed both parts with UVKeel v1.0.0-beta.1, then rebound their attachments. All 72 corners matched at float32 precision after re-export. With 3 mm cages and 8 mm rear reach, both runs reported zero misses, wrong hits and backfaces. Reducing the rear reach to 5 mm on the repacked input missed 126 handle samples. That job exited 3 with `COVERAGE` and left no output.

The GPU comparison repeated the door export with its original UV attachments. Both the standard bake and a 16-bit version with 3×3 sampling and curvature matched the CPU files and coverage for the door and handle.

## Reproduce the checks

Run the [example commands](../README.md#bake-the-example) with a fresh destination. From a source checkout run `cargo test --locked --release`, `cargo fmt --check` and `cargo clippy --locked --release --all-targets -- -D warnings`.

Use `cargo test --locked --release -- --include-ignored --test-threads=1` on Windows with hardware D3D11 to include device tests. On a DXR adapter, confirm the [three-set example](usage.md#three-texture-sets-in-one-job) reports `d3d12_dxr`. Repeat the tests with `--no-default-features --features gpu` before the `--` separator for D3D11 only. Run `cargo test --locked --release --no-default-features` for CPU only. Rebuild with `cargo build --locked --release` to restore the default binary.

The body of the [quick start](../AGENTS.md#quick-start) used 241 tokens under `o200k_base`, including its final LF. This count excludes the heading and repository rules.

## Performance against other tools

The [development comparison](comparison.md#development-comparison) covers TextureCraft 0.7.3 and Substance 3D Painter 7.4.3. BakeKeel CPU and reused DXR both finished ahead of TextureCraft and Painter on median time at every size. Reused DXR had the lowest median throughout. A new DXR device took longer than TextureCraft at 512². Normal files matched between CPU and DXR. At 4096² two AO pixels differed by one level. The joint accuracy target remains unmet. See the [Direct3D 11 archive](comparison.md#direct3d-11-archive) for the earlier five-round test and the [Python height comparison](comparison.md#python-height-bake) for a single-map CPU workload.
