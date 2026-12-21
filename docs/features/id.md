# Material ID

Copy categorical RGB bytes from the source face material without blending labels.

Select `"maps":["id"]`. In each input pair supply `"source_attributes":{"steel":{"id":[24,96,208]}}` for the declared `steel` slot. Supply each used source slot. [OBJ](triangulated_obj.md) `usemtl` selects the slot on High for projection or Low for LOD0. With a single declared slot that binding is implicit. The optional [handoff descriptor](polykeel.md) accepts the same table on each selection. This default `material` mode reads only supplied slot values. For pair IDs, OBJ labels and continuous vertex RGB use [alternative ID sources](id_sources.md).

The covered area of `id.png` in the example reads (24,96,208) in linear bytes or those integers times 257 in 16-bit output. The covered subpixel nearest the center wins, with ties resolved by increasing V then U. Missing colors reject the job with `MISSING_ID`. Supply three integers in 0–255. Pack `id.r`, `id.g` and `id.b` with [opacity](opacity.md).

Run `.\bakekeel.exe run --request examples/job-maps.json --json` on a fresh destination using the [CPU example](../../examples/job-maps.json). Use the [verification request](../../examples/verify-maps.json) with `.\bakekeel.exe check --request examples/verify-maps.json --json`. This map requires the development CPU path.

[Adobe baker reference](https://experienceleague.adobe.com/en/docs/substance-3d/bakers/bakers-settings/color-map-from-mesh) · [Packing](channel_packing.md) · [All features](../usage.md)
