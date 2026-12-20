# Shading normals in one pass

Write tangent and object normals from shared surface samples with separate vector averaging.

Check that `describe --json` lists `normal_os` under `maps`. Run the [two-normal example](../../examples/job-normals.json) from the package root.

```powershell
.\bakekeel.exe run --request examples/job-normals.json --json
'{"interface_version":1,"request_id":"verify","inputs":{"result":"examples/out/both-normals/keel_result.json"},"params":{}}' | .\bakekeel.exe check --request - --json
```

Set `params.maps` and omit `outputs` for these filenames in each set.

| `maps` | Default outputs |
| --- | --- |
| `["normal_ts"]` | `normal_ts.png` |
| `["normal_os"]` | `normal_os.png` |
| `["normal_ws"]` | `normal_ws.png` on CPU in placed XYZ |
| `["normal_ts", "normal_os"]` | Both PNGs from the same surface sample |

All three maps share the shading normal on High or [LOD0](self_bake.md), including any [strength adjustment](relief_bands.md). BakeKeel averages unit vectors separately in each space and normalizes the sums before encoding. Decode linear RGB with `normalize(2 * rgb - 1)`. On the sample slab, the tangent map points along +Z and the object map along +Y.

See [tangent space](normal_ts.md) for handedness and [object space](normal_os.md) for the local frame. Add [world space](normal_ws.md) for placed axes. [Bent normals](bent_normal.md) measure visibility separately. If you specify `outputs`, include a source from each selected map. For example, pack object RGB and AO with `["normal_os.r","normal_os.g","normal_os.b","ao"]`. Only scalar channels can use `invert:true`.

[All features](../usage.md)
