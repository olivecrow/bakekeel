# UV layouts and named channels

Validate atlas spacing and prove that a named UV channel matches the exported Low mesh.

Use a single unstacked 0–1 layout per set. Leave at least the padding radius at the border and twice the radius between charts. A chart connects through shared position indices and equal UVs. A bare OBJ exposes `uv0`. Any other name requires `uv_proof` containing `channel`, `low_sha256` and `corners`, an ordered array of float32 UV pairs matching the OBJ face indices.

The proof binds the Low file contents and triangle corner order. Rebuild it after any export that changes either. See the [door walkthrough](../polykeel.md) for a complete proof. Verify [padding](sampling.md) at the intended output resolution.

[All features](../usage.md)
