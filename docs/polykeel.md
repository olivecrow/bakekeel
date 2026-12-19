# Bake the PolyKeel door

Use the [PolyKeel door fixture](https://github.com/olivecrow/polykeel/tree/v0.1.0-beta.1/examples/door) to exercise the named UV channel and the 3 mm cages. This optional walkthrough uses Python's standard library to write two small input files. The baker itself runs independently.

From the PolyKeel package root with both executables on PATH, run once with a fresh `out/door-bound`.

```sh
polykeel compile --request examples/door/export.json --json
```

If UVKeel is available, check the exported door with `uvkeel check --request examples/door/check-uv.json --json`. In the same directory run the following Python code. It associates each Low file's SHA-256 with the expected UVs from its original attachment. Each part occupies its own texture set.

```python
from pathlib import Path
import hashlib, json

def read(file):
    return json.loads(file.read_bytes())

def save(file, data):
    with file.open("x", encoding="utf-8") as stream:
        json.dump(data, stream)

out = Path("out/door-bound")
handoff = out / "bake/bake_handoff.json"
pairs = []
for row in read(handoff)["pairs"]:
    part, low = row["part_id"], row["low_poly"]
    uv = read(Path("examples/door") / (part + ".uv.json"))
    assert (uv["part_id"], uv["variant"], uv["channel"]) == (part, "low", "bake_uv")
    for key in ("geometry_hash", "topology_hash"):
        assert uv["source_" + key] == low[key]
    corners = [None] * len(uv["data"])
    for i, index in enumerate(uv["corner_map"]):
        assert corners[index] is None
        corners[index] = uv["data"][i]
    assert None not in corners
    digest = hashlib.sha256((handoff.parent / low["path"]).read_bytes()).hexdigest()
    proof = dict(channel="bake_uv", low_sha256=digest, corners=corners)
    pairs.append(dict(id=row["pair_id"], set=part, uv_channel="bake_uv", uv_proof=proof))

save(out / "sets.json", dict(schema_version=1, handoff="bake/bake_handoff.json", pairs=pairs))
bake = dict(interface_version=1, request_id="door-1", inputs={"asset":"sets.json"},
            output_dir="maps", params=dict(maps=["normal_ts","ao"], resolution_px=[512,512],
            normal_y="+Y", padding_px=2, samples_per_axis=1, front_m=0.003,
            rear_m=0.008, ao_distance_m=0.05, ao_rays=16))
save(out / "job.json", bake)
```

```sh
bakekeel plan --request out/door-bound/job.json --json
bakekeel run --request out/door-bound/job.json --json
```

Save this check request as `out/door-bound/verify.json`.

```json
{"interface_version":1,"request_id":"verify-1","inputs":{"result":"maps/keel_result.json"},"params":{}}
```

Run `bakekeel check --request out/door-bound/verify.json --json`. Expect `passed:true`, two sets and four verified files. In `out/door-bound/maps` each set contains `normal_ts.png` and `ao.png`.

The rear distance here fits these chamfers. Choose the distance for the actual High and Low surfaces. If `COVERAGE` fails, inspect the failing set, cage fit and per-sample counts before trying a new destination. A successful plan only verifies the inputs. Projection happens during `run`.

[Job reference](usage.md) · [Verification](verification.md)
