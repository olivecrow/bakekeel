# ID and vertex color sources

Select material labels, stable pair or OBJ labels, or interpolated vertex RGB.

Select `"maps":["id"]` and choose `id_source`. The source is High for transfers or Low for self-bakes, chosen per pair in [mixed jobs](mixed.md).

- `material` (default) reads the [declared slot colors](id.md).
- `pair` labels the pair. `mesh` reads the active OBJ `o` name. `group` reads a single active OBJ `g` token. Every source face must have its requested label (1–256 UTF-8 bytes). Multiple group memberships are ambiguous. Matching names within a pair share colors.
- Generated RGB bytes are the first three SHA-256 bytes of the UTF-8 key `pairID/kind/name`. For `pair`, name repeats the pair ID. Reordering inputs preserves colors. A collision or reserved black rejects the job. Inspect `id_palette` in `bake_result.json`. Categorical edges use the closest covered sample to the pixel center.
- `vertex_color` requires `v x y z r g b` on every source vertex. Supply finite linear RGB in [0,1]. Colors interpolate by source triangle barycentrics and average over covered samples. No alpha, color conversion or material texture transfer is performed. The [color fixture](../../examples/colors.obj) needs no material slots.

Expect a smooth 16-bit gradient in `tile/id.png`. Switch to `group` or `mesh` in a fresh destination to see two discrete regions. Compare [Adobe color sources](https://experienceleague.adobe.com/en/docs/substance-3d/bakers/bakers-settings/color-map-from-mesh).

Use a CPU build with the advertised feature and a fresh destination for the [example](../../examples/job-colors.json).

```powershell
.\bakekeel.exe plan --request examples/job-colors.json --json
.\bakekeel.exe run --request examples/job-colors.json --json
.\bakekeel.exe check --request examples/verify-colors.json --json
```

[Results](manifests.md) · [All features](../usage.md)
