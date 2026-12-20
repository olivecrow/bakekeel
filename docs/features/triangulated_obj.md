# Triangulated OBJ pairs

Bind Low and optional High geometry, materials, orientation and optional source digests.

Follow [bake_input.json](../../examples/bake_input.json). Each pair has an ID, set, Low, materials and UV name. Include High for [projection](full_bake.md) and omit it for [LOD0](self_bake.md). Supply relative triangulated OBJ paths below the manifest, meters, right-handed axes, +Y up and +Z forward. Explicit corner normals must be unit length. Missing normals use geometric face normals. Use one material or assign every face with `usemtl`. Optional `high_sha256`, `low_sha256` and `cage_sha256` are lowercase file digests.

For each pair set `uv_channel` to `uv0` or supply a [named UV proof](uv_proof.md). See [placement](transform.md), [cages](cage.md) and [PolyKeel input](polykeel.md). Validate the descriptor against `asset_schema` from `describe run --schema --json` and [check the sources](check.md).

[All features](../usage.md)
