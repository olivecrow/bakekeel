# Triangulated OBJ pairs

Bind Low and optional High geometry, materials, orientation and optional source digests.

Follow [bake_input.json](../../examples/bake_input.json). Each pair has an ID, set, Low and UV name. Include High for [projection](full_bake.md) and omit it for [LOD0](self_bake.md). Supply relative triangulated OBJ paths below the manifest, meters, right-handed axes, +Y up and +Z forward. Explicit corner normals must be unit length. Missing normals use geometric face normals. For unassigned faces with no material attribute maps omit `materials`. Otherwise declare matching material names and use one slot or assign every face with `usemtl`. See [OBJ labels and vertex RGB](id_sources.md) and the [material-free example](../../examples/colors.json). Optional `high_sha256`, `low_sha256` and `cage_sha256` are lowercase file digests.

For [material ID](id.md) or [material opacity](opacity.md) supply a `source_attributes` table on each pair, keyed by the exact declared source material name. Example for the slab in [maps.json](../../examples/maps.json)

```json
{"source_attributes":{"steel":{"id":[24,96,208],"opacity":0.25}}}
```

A material ID uses three linear bytes. Opacity is a scalar in [0,1]. Include each selected attribute on every used High slot for projection or Low slot for LOD0. `mtllib` is ignored. The asset digest protects the supplied data.

For each pair set `uv_channel` to `uv0` or supply a [named UV proof](uv_proof.md). See [placement](transform.md), [cages](cage.md) and [PolyKeel input](polykeel.md). Validate the descriptor against `asset_schema` from `describe run --schema --json` and [check the sources](check.md).

[All features](../usage.md)
