# BakeKeel repository instructions

## Quick start

Bake linear mesh maps from prepared OBJ files. Check capabilities in the [feature index](docs/usage.md) and on the selected build.

```powershell
.\bakekeel.exe describe --json
.\bakekeel.exe describe --features --json
.\bakekeel.exe describe --feature mixed --json
.\bakekeel.exe describe run --schema --json
```

Start with an approved triangulated receiver and UV revision. Match the target tangent basis and Y sign. Use a fresh destination.

```powershell
.\bakekeel.exe plan --request examples/job.json --json
.\bakekeel.exe run --request examples/job.json --json
.\bakekeel.exe check --request examples/verify.json --json
```

For [verification](docs/features/check.md) require exit 0, `ok:true` and `passed:true`. Exit 3 means rejected, 2 invalid, 1 incomplete. Check the saved result before painting. Inspect coverage across all sets, including tiny islands and borders. Compare seams and intended relief under moving light. A self-bake cannot add missing geometry.

Check `platform.cpu_maps`, `platform.gpu_maps` and `platform.cpu_only_options`. See [eleven outputs](examples/job-maps.json), [LOD0](docs/features/self_bake.md) and [mixed sources](docs/features/mixed.md). Investigate `INWARD_EMPTY` before using hemisphere thickness.

## Shared rules for WorldYard and the Keel tools

1. **Develop on `development`. Release from `main`.** Apply this by default, including documentation, tests and commits. Check the branch and working tree before editing and again before committing. Track `origin/development` if available. If neither exists, create `development` from the intended base, normally `main`. Preserve staged, unstaged and untracked work. Never force a switch. Reserve promotion to `main`, release builds for distribution, tagging and publishing for an explicit release request.
2. **Use Rust and Keel v1.** PolyKeel, UVKeel and BakeKeel implement their core and CLI in Rust. Keep `describe --json`, operation schemas, `<op> --request FILE|- --json`, read-only `check`, UTF-8 responses, request IDs and exits 0 (success), 1 (execution or incomplete check), 2 (invalid request), 3 (completed rejection) consistent. Extend discovery additively. Keep optional bindings compatible.
3. **Target Windows, macOS and Linux.** Keep the CLI and core portable. Isolate platform-specific code and optional acceleration, provide a usable baseline and document prerequisites. Report build, execution and hardware evidence per target. List untested targets explicitly.
4. **Keep Keel headless.** Provide no GUI, hidden window or interactive prompt. Offscreen renders and file previews are valid outputs.
5. **Use the terminal directly.** None of the four products ships or requires an MCP server. Keep commands local and noninteractive. An optional caller-owned stdio session may supplement one-shot jobs. WorldYard is a portable skill and may use an existing external bridge when available.
6. **Document each feature.** Give each operation or capability its own task guide, a short example, prerequisites, expected result and checks. Maintain a separate categorized index, links to related features and a path back. Keep discovery, embedded guides, examples and packaged files in sync. Check links and examples after changes.
7. **Distribute without an installer.** Document a terminal download, verification and first use from a clean directory. Publish portable Keel archives with checksums per supported target. Keep WorldYard installable by copying the skill from an authorized checkout. Require no project-specific path or global installation.
8. **Keep all four independent.** No sibling checkout, binary, private guide, engine or running service is a required dependency. Test standalone jobs with neutral inputs. Keep file exchange optional. Without PolyKeel, WorldYard can model with Blender (including external Blender MCP), Three.js or another modeler. Without BakeKeel use a capable baker such as TextureCraft or Substance Painter. Without UVKeel use Blender, Three.js with suitable UV tooling or another UV author. Verify the same deliverables and disclose missing coverage.
9. **Use current development builds.** For WorldYard and Keel development, examples and integration tests, use each selected tool’s latest local `development` tree, including pending edits, additions and removals. Rebuild changed inputs and verify the binary, matching SDK where applicable and `describe --json`. Honor explicit pins and preserve active jobs. Report unavailable builds instead of silently using a release. Keep WorldYard guidance in sync and release evidence separate. Never publish private material.

## Product boundary

WorldYard supplies production guidance. PolyKeel creates and inspects geometry. UVKeel authors and validates UVs. BakeKeel bakes and verifies mesh maps for subsequent texturing. Keep each independently usable with neutral files.

Accept finished triangulated meshes, existing Low UVs, optional High and cage, placement, source labels, vertex RGB, material IDs and opacity, sampling and output settings. Write only linear mesh-map PNGs and job records. Keep relief processing tied to measured geometry and normal outputs. Pack only selected bake channels and binary constants. No mesh or UV editing, painting, materials, texture transfer, layers, procedural texturing, smart masks or engine import. Decline extensions outside this boundary at validation, including requests disguised as packing or filters.

Compare discovery, schemas, examples, guides, package contents and decoded file pixels after changes. Exercise LOD0 and High transfer, local versus placed normals, closed and open sources, occlusion, missing attributes, set boundaries, padding and precision. Check failure exits and no partial publication. Compare the default metric exit against the inward signal, identify empty samples, verify mixed source counts and compare scene and pair visibility. Retain earlier v1 requests and verify both result manifests. Record exact capability changes for the WorldYard maintainer when integration is handled separately.

## Working in BakeKeel

See the [feature index](docs/usage.md). Build with `cargo build --locked --release`. Run `cargo test --locked --release --workspace` and check the CLI from a fresh directory. Verify CPU jobs first. Report the actual GPU backend when used. Keep the full bake and manifest checks working without any external modeler.
