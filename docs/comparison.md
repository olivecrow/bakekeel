# Full bake comparison

## Development comparison

20 December 2026 UTC · Windows 11 x64, Ryzen 5 5600X, 12 logical processors and RTX 3070 8 GB. Locked development build `971320d` used 12 CPU workers and Direct3D 12 DXR. TextureCraft 0.7.3 used GPU ray tracing and default core reservations. Substance 3D Painter 7.4.3 used Embree for normals and DXR for AO.

### Time through both files

Median milliseconds after one warm-up, three measured rounds per size and mode. Start order rotated each round through 2048². At 4096², BakeKeel and Painter rotated in one series and TextureCraft ran separately on the same PC. Each run wrote new files. BakeKeel reports `through_files_ms`, which includes initialization when creating a device. The reused column keeps a Rust baker alive. The other tools use a resident TextureCraft service and an initialized Painter project. Time includes their respective bake and export calls. These measurements exclude process launch and separate result verification.

| Tile | CPU | DXR new | DXR reused | TextureCraft | Painter |
| --- | ---: | ---: | ---: | ---: | ---: |
| 512² | 66.3 | 417.4 | 42.7 | 272.4 | 1,265.8 |
| 1024² | 241.1 | 495.4 | 78.2 | 1,078.7 | 1,527.8 |
| 2048² | 836.2 | 596.4 | 206.8 | 4,430.5 | 2,282.7 |
| 4096² | 4,245.2 | 1,332.6 | 895.2 | 17,874.4 | 5,495.8 |

The [relief tile and sampling settings](#method) match the original comparison. A four-triangle receiver and 32,768-triangle source produce two 8-bit PNGs with OpenGL tangent normals, AO at 64 rays, 2 × 2 spatial samples and 8 px padding. The current run uses DXR and the installed TextureCraft defaults. See the archived study below for the earlier Direct3D 11 and zero-reserved-core configuration.

<details>
<summary>Three measured rounds per configuration, in milliseconds</summary>

| Tile | CPU | DXR new | DXR reused | TextureCraft | Painter |
| --- | ---: | ---: | ---: | ---: | ---: |
| 512² | 67.5 / 65.8 / 66.3 | 417.4 / 470.4 / 411.8 | 39.1 / 43.9 / 42.7 | 272.4 / 287.5 / 266.4 | 1264.5 / 1265.8 / 1277.2 |
| 1024² | 210.5 / 241.1 / 248.4 | 445.2 / 495.4 / 529.4 | 78.2 / 82.0 / 76.6 | 956.3 / 1205.1 / 1078.7 | 1527.8 / 1485.1 / 1552.3 |
| 2048² | 836.2 / 833.9 / 885.8 | 593.5 / 614.4 / 596.4 | 206.8 / 207.2 / 191.7 | 4553.4 / 4430.5 / 3983.5 | 2220.9 / 2421.8 / 2282.7 |
| 4096² | 4016.9 / 4245.2 / 4347.2 | 1293.1 / 1361.1 / 1332.6 | 814.4 / 1489.7 / 895.2 | 20813.7 / 17874.4 / 17415.3 | 5800.2 / 5254.1 / 5495.8 |

</details>

### Output verification

All 80 jobs in the completed series, including warm-ups, produced two decodable images at the requested size. All 48 BakeKeel jobs passed both manifest checks. Their coverage records had zero misses, wrong hits, backfaces or missing exits. Repeated hashes agreed within each BakeKeel backend. The normal PNGs matched across CPU and DXR at every size. AO matched through 2048². At 4096² just two pixels differed by one 8-bit level, at zero-based coordinates (2691, 2239) and (2690, 2240).

For 512², the [original reference procedure](#output-quality) gave mean normal error and mean absolute AO error of 0.28911° and 0.0002528 for BakeKeel, 0.29520° and 0.0005139 for TextureCraft and 0.29588° and 0.0003950 for Painter. The original joint quality target remains unmet. Larger sizes were checked for output integrity and repeatability without rerunning the full independent error reference.

Three initial 4096² warm-up attempts stopped before scoring. TextureCraft first exceeded the 60 s call timeout. After the limit increased to 240 s, the original Direct3D 11 byte-equality check caught the CPU/DXR difference above. A third attempt lost the TextureCraft reply at the longer limit. Its separate run succeeded on the first try. The final series checked repeatability within each backend and verified those exact two differences on every CPU comparison. No scored trial was removed. Executable SHA-256 `406695698b495618ee35ce330254c2a81a9aa974857853a816ad4e3add8096d4`.

### Python height bake

A separate CPU benchmark used the same High and Low OBJ files to produce one linear 8-bit [height map](features/height.md). Use one sample per axis, no padding, a 4 mm signed range and 4 mm front and rear distances. Neither workflow calculated normals or AO as output maps. The Python code is a small reference implementation for this planar receiver with +Y normals. Trimesh supplies mesh loading and ray intersections. It does not provide this comparison as a single bake command.

| Size | Workflow | Three times through PNG in ms | Median ms | Median launch to exit in ms |
| --- | --- | ---: | ---: | ---: |
| 512² | BakeKeel CPU | 23.9 / 26.1 / 25.8 | 25.8 | 129.3 |
| 512² | Python | 332.7 / 319.4 / 305.7 | 319.4 | 2,407.7 |
| 1024² | BakeKeel CPU | 41.5 / 41.5 / 38.3 | 41.5 | 126.5 |
| 1024² | Python | 502.2 / 636.5 / 640.4 | 636.5 | 2,609.9 |

Use one warm-up per size and workflow, then three fresh processes each with alternating start order. The chart uses BakeKeel’s `through_files_ms` and the Python interval from reading the request after imports through the PNG save. The last column includes interpreter and process startup. The reference used Python 3.11.9, NumPy 2.4.6, Trimesh 5.2.5, embreex 4.4.0.post1 and Pillow 13.0.0. Set `RAYON_NUM_THREADS=12` and `OPENBLAS_NUM_THREADS=1`.

1. Load both OBJs with `trimesh.load_mesh(process=False, skip_materials=True)`. Visit Low triangles in order. Compute barycentric coordinates at pixel centers in 128-row batches, taking the first owner at shared edges.
2. For each covered position, start 4 mm above it and trace along −Y with `RayMeshIntersector.intersects_first` from `trimesh.ray.ray_pyembree`. Intersect the selected face plane, check the signed distance range and encode `floor(255 × clamp(0.5 + distance / 0.008, 0, 1) + 0.5)` in metres. Write a grayscale PNG.
3. Check both BakeKeel manifests. Decode both workflows’ PNGs and compare every pixel. Of 200,704 covered pixels at 512², 9,478 differed by one code value. At 1024², 37,655 of 802,816 differed by one. All remaining values matched, including uncovered pixels. The same counts held across all rounds.

## Direct3D 11 archive

The GPU columns in this archive refer to the original Direct3D 11 implementation. See the [DXR measurements](dxr.md) for the current Windows path.

On the tested relief, the default CPU and a reused GPU device each finished before TextureCraft and Painter in all 20 paired rounds per competitor. A fresh GPU process won every pair from 1024² through 4096². At 512² it beat TextureCraft in two of five bakes. Use the CPU for small one-off jobs. For this scene, use a fresh GPU at 2048² or above, or keep one [Rust baker](usage.md#rust) open for a batch.

## Bake through file writes

Median milliseconds from five rounds. Each column uses the same Low and High meshes, two PNGs and the settings below. Each product used its own encoding and export path.

| Size | BakeKeel CPU | GPU, new device | GPU, reused | TextureCraft | Painter |
|---|---:|---:|---:|---:|---:|
| 512² | 62.9 | 232.9 | 27.5 | 240.5 | 1,224.6 |
| 1024² | 203.9 | 261.1 | 66.6 | 946.9 | 1,380.1 |
| 2048² | 775.4 | 375.5 | 220.1 | 3,733.3 | 2,063.8 |
| 4096² | 3,054.9 | 778.6 | 665.6 | 17,445.7 | 5,044.0 |

At 4096² reused GPU times ranged from 629 to 777 ms. The fresh GPU path took 751–2,890 ms, CPU 2,903–3,245 ms, TextureCraft 14,558–31,216 ms and Painter 4,952–12,193 ms. All completed times count, including slow rounds on the shared desktop.

The timer starts with inputs available and includes acceleration setup, projection, AO, filtering, padding and both PNG writes. BakeKeel reports `through_files_ms` before its final integrity checks and publication. TextureCraft uses two calls over local stdio. Painter uses in-process scripting and synchronous raw export. The tools may perform different amounts of import, preparation and verification within these calls.

## BakeKeel request to completion

Median wall time in milliseconds, including parsing, input and output verification and publication. The CLI columns include launching and exiting a new process each time. The host calls `Baker::job` and waits for the reply. It opens a device in the warm-up and retains the device, shader and constant buffer. Every call rebuilds the scene, uploads geometry and writes a fresh result.

| Size | CPU CLI | GPU CLI | GPU host |
|---|---:|---:|---:|
| 512² | 118.2 | 290.6 | 68.6 |
| 1024² | 256.3 | 323.2 | 100.7 |
| 2048² | 841.7 | 437.3 | 259.0 |
| 4096² | 3,133.9 | 855.7 | 714.4 |

### Fresh processes at 512²

A separate CLI test started a new process for each bake and timed launch, mesh loading, baking, output and process exit. The median of five successful rounds was 140.2 ms for BakeKeel CPU, 301.4 ms for BakeKeel GPU and 994.2 ms for TextureCraft GPU batch. Each BakeKeel mode beat TextureCraft in all five completed pairs. Every output matched its product's earlier PNGs. 6 additional TextureCraft launches timed out after 20 seconds, including 1 during warm-up. Failed attempts count separately. The OS caches were left in place. Painter was timed only as an initialized editor.

## Output quality

BakeKeel produced byte-identical PNGs on CPU, a fresh GPU and a reused GPU for each size. All 120 runs including warm-ups passed the image checks. No missing coverage or straight-edge padding was detected. Commercial outputs were checked by decoding every covered texel. These checks cannot expose every internal ray miss.

| Size | BakeKeel normal | TextureCraft normal | Painter normal | BakeKeel AO | TextureCraft AO | Painter AO |
|---|---:|---:|---:|---:|---:|---:|
| 512² | 0.28911° | 0.29520° | 0.29588° | 0.0002528 | 0.0005139 | 0.0003950 |
| 1024² | 0.28848° | 0.29447° | 0.29508° | 0.0002553 | 0.0004661 | 0.0003922 |
| 2048² | 0.28864° | 0.29508° | 0.29569° | 0.0002520 | 0.0004876 | 0.0003956 |
| 4096² | 0.28903° | 0.29558° | 0.29611° | 0.0002543 | 0.0005033 | 0.0003925 |

Normal values are mean angular error after normalization. AO values are mean absolute error on a linear 0–1 scale. Lower is better. A separate double-precision triangle traversal used 4,096 stratified interior texels per size, including 128 near the seam. Two seeds used 16,384 samples per texel at 512² and 4096², 131,072 at 1024² and 65,536 at 2048². The two larger budgets stabilized seam AO p95.

Both mean errors were lower for BakeKeel at each size. A quality win requires improvements exceeding 0.01° and 0.00025 AO, with no meaningful p95 or seam regression. No mean normal improvement reached 0.01°. Only the 512² AO gain over TextureCraft exceeded 0.00025. Neither competitor comparison passed the joint quality test.

## Working memory

MiB for an initialized process. Three separate memory trials followed a warm-up at each size. Columns show medians. The increase is the median of each peak minus its own pre-call baseline. The last reading is a short window centered 1.55 seconds after the reply, with the process, project or device still open.

| Size and process | RAM before | RAM peak | Increase | RAM after | Local GPU peak | Local GPU after |
|---|---:|---:|---:|---:|---:|---:|
| 512² CPU host | 9.3 | 16.7 | 7.4 | 9.4 | 0 | 0 |
| 512² GPU host | 50.1 | 55.2 | 5.1 | 50.3 | 18.4 | 18.4 |
| 512² TextureCraft CLI | 146.7 | 229.6 | 83.4 | 149.8 | 64.2 | 48.2 |
| 512² Painter | 2,836.2 | 2,847.1 | 9.6 | 2,835.7 | 443.5 | 415.8 |
| 4096² CPU host | 9.9 | 100.4 | 90.5 | 9.8 | 0 | 0 |
| 4096² GPU host | 50.6 | 131.8 | 81.5 | 50.6 | 17.3 | 17.3 |
| 4096² TextureCraft CLI | 1,224.5 | 1,830.0 | 609.2 | 1,485.0 | 104.5 | 88.5 |
| 4096² Painter | 2,979.2 | 4,107.4 | 1,128.2 | 2,995.8 | 1,043.3 | 701.3 |

Windows process working set and local WDDM allocations were sampled about every 2.5 ms. Short peaks can be missed. Painter includes the editor and a loaded project. Its 512² trials followed the 4096² trials. TextureCraft and BakeKeel started new hosts for each size. TextureCraft's 4096² idle readings rose from 1,224 to 1,743 MiB over the three calls. Cache policy and application scope differ. These totals cannot identify a leak. [Separate tests](gpu.md#memory-and-repeated-calls) track device release after dropping the BakeKeel host.

## Method

- Windows x86-64, Ryzen 5 5600X, 12 logical processors, RTX 3070 8 GB and driver 621.40. BakeKeel used the GPU-capable source build, Rust 1.94.1 release and 12 Rayon workers. Its GPU path uses Direct3D 11.
- TextureCraft CLI 0.7.3 (`ba45386`) used a local session with defaults, zero reserved cores and GPU ray tracing. Its reports identified the RTX 3070. Steam Substance 3D Painter 2021 7.4.3 (build 8506323) logged Embree for normals and DXR for AO.
- A 24 cm tile has two UV charts, four Low triangles and 32,768 High triangles, with a raised rib and a circular groove. Each product used the same OBJ files. Plane and slope controls checked direction and open AO. At 512² the charts cover 200,704 texels. Coverage scales with pixel count.
- One set, OpenGL +Y tangent normals and linear AO, raw 8-bit PNG, 2×2 sampling, 8 px dilation, 4 mm front and rear, no cage, separate High meshes. AO used 64 rays, cosine sampling, 180° spread, 10 µm minimum, 20 mm maximum, linear falloff and backface rejection. Effective settings and output sizes were checked. Proprietary sampling implementations can differ.
- One warm-up per mode per size followed by five rounds, rotating start order. Every job recomputed both maps to a new directory. TextureCraft needed two additional warm-up attempts at 1024² and one each at 2048² and 4096². Timed-out attempts produced no scored files. All four completed series retained every measured round.
- A speed pass needs a lower median and at least four of five paired wins exceeding the 0.0001 ms timer tick. The original target is the 512² tile. Larger sizes test scaling on this same scene. Results apply to these inputs, versions and hardware.
