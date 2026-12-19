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

See [time, accuracy and memory](performance.md) for the current source. Both PNG depths passed channel packing, inversion, header checks and chart filtering across tile and band boundaries. Twelve additional cases matched legacy 8-bit pixels. Both depths produced identical pixels with one and twelve workers for each case. The new checker also accepts older results without a recorded bit depth.

## Actual mesh exchange

The [door walkthrough](polykeel.md) with PolyKeel v0.1.0-beta.1 produced two sets and four verified PNGs. A second test unwrapped and packed both parts with UVKeel v1.0.0-beta.1, then rebound their attachments. All 72 corners matched at float32 precision after re-export. With 3 mm cages and 8 mm rear reach, both runs reported zero misses, wrong hits and backfaces. Reducing the rear reach to 5 mm on the repacked input missed 126 handle samples. That job exited 3 with `COVERAGE` and left no output.

## Reproduce the checks

Run the [example commands](../README.md#bake-the-example) with a fresh destination. From a source checkout run `cargo test --locked --release`, `cargo fmt --check` and `cargo clippy --locked --release --all-targets -- -D warnings`.

The current agent guide used 237 tokens. Local discovery returned 108 tokens (387 UTF-8 bytes) and the source check returned 81 (255 bytes). Measurements used tiktoken 0.14.0, o200k_base and the final newline. Version strings and timings can change these sizes.

## Earlier performance comparison

One 512×512 relief tile used tangent normals, AO, 2×2 sampling and 64 AO rays per sample. The earlier full bake through PNG writes was faster in five paired rounds against both TextureCraft 0.7.3 and Steam Substance 3D Painter 7.4.3 on one shared desktop. Average errors were lower, but the joint accuracy threshold was missed against both tools. The interface update reproduced both PNGs byte for byte. The timing comparison was not repeated for this build.
