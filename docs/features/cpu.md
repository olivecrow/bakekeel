# CPU backend

Run on the default tiled CPU path and control the worker count.

Omit `params.backend` or use `"cpu"`. The CPU supports all eleven [maps](../usage.md#maps) on development and both [PNG depths](linear_png16.md). It is a useful reference for GPU output and often faster on small one-shot jobs. Use `RAYON_NUM_THREADS` to cap workers for a process. Each texture set finishes before the next. A tiled job still recomputes every selected map.

See the [slab job](../../examples/job.json), [CPU memory measurements](../performance.md) and [GPU selection](gpu.md).

[All features](../usage.md)
