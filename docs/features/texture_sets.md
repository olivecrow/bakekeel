# Multiple texture sets

Assign pairs to sets and bake separate textures with shared ambient occlusion in one run.

Use each pair's `set` for its output subdirectory. Pairs sharing a set must occupy a common unstacked UV atlas. All sets use the job's map selection, dimensions, packing and bit depth. Keep separate sets for incompatible layouts. [AO](ao.md) and [bent normals](bent_normal.md) see High or LOD0 source geometry across sets by default, including in [mixed jobs](mixed.md). Choose [pair scope](visibility.md) on CPU to isolate each source. [Position](position.md) shares one placed Low bounding box. Primary rays stay within a pair.

From the package root with a fresh destination, run the [GPU example](../../examples/job-gpu-sets.json) in PowerShell.

```powershell
.\bakekeel.exe describe --json
.\bakekeel.exe run --request examples/job-gpu-sets.json --json
'{"interface_version":1,"request_id":"verify","inputs":{"result":"examples/out/gpu-sets/keel_result.json"},"params":{}}' | .\bakekeel.exe check --request - --json
```

Expect three sets, six verified 16-bit files and `passed:true`. The [lid and base](../../examples/sets.json) occlude each other. The spare slab stays clear. Each set gets its own `normal.png` and `mask.png`, even though the basenames repeat. Replies sample two sets. Both manifests preserve all three.

[All features](../usage.md)
