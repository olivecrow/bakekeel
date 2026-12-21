# Curvature sampling

Increase angular resolution around each hit with a deterministic ring of probes.

Select [curvature](curvature.md), `"curvature_radius_m":0.003` and `"curvature_rays":32`. Use 4–256 directions, default 4. Four retains the original axis order and arithmetic. Larger counts evenly span a full circle in a deterministic tangent frame. Each ray starts one radius along the source shading normal and one radius sideways, then traces twice the radius back along the negative normal. Only front faces of the same source pair count.

Project the normal change onto the radial direction. A miss contributes zero. Store 0.5 plus half the mean. More rays reduce orientation bias at higher cost. This single-radius estimate has no automatic contrast scaling. In the example the plane interior stays near 0.5. Check a convex bend above neutral and a concave bend below. See [Adobe curvature](https://experienceleague.adobe.com/en/docs/substance-3d/bakers/bakers-settings/curvature-from-mesh).

Use a CPU build with the advertised feature and a fresh destination for the [example](../../examples/job-mixed.json).

```powershell
.\bakekeel.exe plan --request examples/job-mixed.json --json
.\bakekeel.exe run --request examples/job-mixed.json --json
.\bakekeel.exe check --request examples/verify-mixed.json --json
```

[Results](manifests.md) · [All features](../usage.md)
