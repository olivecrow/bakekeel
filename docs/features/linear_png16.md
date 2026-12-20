# Linear 16-bit PNGs

Preserve gradients in normals, scalar maps and packed textures with 16 bits per channel.

Set `params.bit_depth` to the integer `8` (default) or `16`. One setting applies to all files, including grayscale and packed channels. Check for `linear_png16` in `describe --json` before requesting 16-bit.

Both paths filter in floating point. The 8-bit encoder searches nearby RGB triples for the closest normal direction. The 16-bit encoder rounds each normalized component directly to UNORM16. Scalar inversion complements the stored code. Disable sRGB conversion for data maps. Check that the importer preserves the chosen precision.

From the package root, run this PowerShell example once with a fresh destination. The input path is relative to the current directory because the job uses stdin.

```powershell
$job = Get-Content -Raw examples/job.json | ConvertFrom-Json
$job.params | Add-Member -NotePropertyName bit_depth -NotePropertyValue 16
$job.inputs.asset = "examples/bake_input.json"
$job.output_dir = "out/slab-16"
$job | ConvertTo-Json -Depth 10 | .\bakekeel.exe run --request - --json
'{"interface_version":1,"request_id":"verify","inputs":{"result":"out/slab-16/keel_result.json"},"params":{}}' | .\bakekeel.exe check --request - --json
```

The native manifest stores the effective depth in `params.bit_depth`. A missing depth in an older manifest means 8. Both result checks compare the recorded depth with each PNG header.

[8-bit output](linear_png8.md) · [Channel packing](channel_packing.md) · [Check a result](check.md) · [All features](../usage.md)
