# Full bake comparison

The GPU columns here refer to the original Direct3D 11 implementation. See the [DXR measurements](dxr.md) for the current Windows path.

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
