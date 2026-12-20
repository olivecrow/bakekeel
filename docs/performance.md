# CPU baking measurements

This compares CPU optimization commit `ec6e916` with the source at `v0.1.0-beta.1` (`b0d4075`). Both used Rust 1.94.1, the locked dependencies and a release build on Windows x86-64 MSVC. The CPU was a Ryzen 5 5600X with 12 Rayon workers. No GPU was used. This local comparison on a shared desktop covers the fixtures below. It does not predict every scene.

See [CPU vs GPU](gpu.md) for the subsequent Direct3D 11 implementation and new CPU measurements.

## Time

Medians in milliseconds. Bake time starts after input parsing and includes the spatial index, rasterization, shading, padding, encoding and writes of both staged PNGs. CLI time also includes process startup, input checks, readback, publication and exit. One warm-up per configuration preceded fresh outputs in rotating order. Both versions checked their files. The optimized 8-bit run was quicker in every measured pair on the two relief resolutions and the slab grid.

| Workload | Rounds | Bake before | Bake 8-bit | Bake 16-bit | CLI before | CLI 8-bit | CLI 16-bit |
|---|---:|---:|---:|---:|---:|---:|---:|
| Relief 512² | 9 | 86.80 | 58.66 | 58.46 | 139.82 | 106.98 | 106.57 |
| Relief 4096² | 5 | 5194.13 | 2846.04 | 2831.61 | 5296.22 | 2908.24 | 2962.32 |
| Dense relief 512² | 3 | 223.40 | 177.00 | — | 672.86 | 516.37 | — |
| 64 slabs 512² | 9 | 165.06 | 14.34 | — | 209.59 | 61.01 | — |

The 512² bake ranges were 84.61–96.18 ms before, 56.79–60.20 ms at 8 bits and 56.65–69.23 ms at 16 bits. At 4096² the corresponding ranges were 4.94–5.45 s, 2.82–3.05 s and 2.83–2.94 s. The 8- and 16-bit ranges overlap.

The relief has two UV charts, 32,768 High triangles and four Low triangles. The dense variant has 524,288 High triangles. Settings were tangent normals, AO, 2×2 spatial samples, 64 cosine-weighted AO rays per spatial sample, 20 mm reach, 4 mm front and rear and 8 px padding. The slab grid places 64 separate [slabs](../examples/bake_input.json) 150 mm apart in a single atlas with one spatial sample per pixel, 32 AO rays and 4 px padding. Its unusually large gain comes from excluding distant meshes. Close, overlapping objects offer less opportunity for that shortcut.

## Error

The original 512² relief comparison uses 4,096 fixed stratified interior texels and two independent double-precision references at 16,384 samples per texel. The table averages the two scores. Normal error is angular distance after decoding and renormalization. AO error is absolute linear intensity error on [0, 1].

| Output | Normal mean | Normal p95 | AO mean | AO p95 | Seam normal mean | Seam AO mean |
|---|---:|---:|---:|---:|---:|---:|
| Before, 8-bit | 0.289113° | 0.317755° | 0.00025279 | 0.00159791 | 0.274822° | 0.00028229 |
| Optimized, 8-bit | 0.289113° | 0.317755° | 0.00025279 | 0.00159791 | 0.274822° | 0.00028229 |
| Optimized, 16-bit | 0.001753° | 0.001237° | 0.00008494 | 0.00048183 | 0.001284° | 0.00011379 |

Every decoded 8-bit pixel matched the original on all four workloads. PNG compression can differ when streaming large files. Coverage was unchanged. The high-precision output uses the same sample count. The earlier third-party comparison in [verification](verification.md) remains an 8-bit comparison. There was no 16-bit baseline or new third-party timing run.

## Memory

Values are Windows process working set in MiB, including the host, runtime and workers. Each cell is the median of three fresh Rust hosts. Each host called `bakekeel::job` repeatedly, dropped each reply and stayed alive. Peak is the OS high-water mark. Idle is measured 1.75 seconds after the last return. The operating system and allocator can retain pages after live data is released.

| Workload | Calls per host | Peak before | Peak 8-bit | Peak 16-bit | Idle before | Idle 8-bit | Idle 16-bit |
|---|---:|---:|---:|---:|---:|---:|---:|
| Relief 512² | 100 | 36.55 | 16.27 | 17.21 | 8.83 | 8.00 | 7.59 |
| Relief 4096² | 2 | 1105.87 | 100.31 | 164.20 | 6.85 | 7.09 | 7.17 |

At 512², idle working set ranged from 8.36–9.04 MiB before, 7.96–10.41 MiB at 8 bits and 7.48–7.66 MiB at 16 bits. At 4096² the optimized host retained about 0.24–0.32 MiB more resident memory. In a separate 100-call test, a counting Rust allocator measured the same live bytes after every reply was dropped within each configuration, about 91 KiB including the harness. The dense relief peaked at 215.62 MiB before and 90.31 MiB after in a single two-call host per build.

### One-shot CLI

The separate executable test queried Windows process counters at roughly 3 ms intervals during each invocation. All 18 invocations returned success with the same PNG hashes as their corresponding timing runs. Each value below is the median peak working set across three new processes.

| Workload | Before | 8-bit | 16-bit |
|---|---:|---:|---:|
| Relief 512² | 34.07 MiB | 13.97 MiB | 14.94 MiB |
| Relief 4096² | 1105.54 MiB | 99.88 MiB | 163.89 MiB |

After exit, while the measurement harness still held the process handle, Windows reported 28–32 KiB of working set. The baker had exited. Use the live library measurements above to assess memory retained between jobs.

## How it works

The CPU distributes 16×16 tiles inside 256-row bands. Empty tiles skip shading. A small overlap between bands preserves chart-local AO filtering. A ring of distances handles padding in stable source order. Only selected channels and a coverage flag remain in the full image. Up to two files encode concurrently. Large files stream through row buffers. The verifier checks the file digest, precision and decoded rows.

A scene index bounds which meshes can affect AO. Per-mesh bounds reject directions that cannot hit a front face. Primary projection stays restricted to its matching High mesh. Each run processes all sets and releases its geometry before final file verification.
