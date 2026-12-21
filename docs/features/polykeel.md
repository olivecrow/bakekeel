# PolyKeel handoff

Load a BakeHandoff v1 export and associate every pair with its set and verified UVs.

Keep the exported files in place. List every pair and preserve the original IDs, local coordinates, pivot and TRS placement. The adapter verifies topology, geometry and supplied payload digests. Use the following form only for a verified `uv0` stream. For PolyKeel's sample door, follow the [named `bake_uv` walkthrough](../polykeel.md) instead.

```json
{"schema_version":1,"handoff":"bake_handoff.json","pairs":[
  {"id":"door_pair","set":"wood","uv_channel":"uv0"},
  {"id":"handle_pair","set":"metal","uv_channel":"uv0"}
]}
```

In [LOD0 mode](self_bake.md) BakeKeel verifies the Low payloads only. Keep the handoff and selected UV proofs available for result checks.

For [material ID](id.md) and [material opacity](opacity.md), add the [source attribute table](triangulated_obj.md) to each selection in the BakeKeel descriptor. Keys must match exported `material_slots`. Leave the handoff and digests intact. [Mixed](mixed.md) descriptors put a mode on every selection. A direct selection reads the Low payload even when the original handoff also describes a High.

[UV evidence](uv_proof.md) · [Transforms](transform.md) · [Texture sets](texture_sets.md) · [All features](../usage.md)
