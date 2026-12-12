## Why
D2 of S-GroundTex-5 (material on by default, one /bless of the lit goldens) is the owner's decision, due Saturday evening (2026-12-13). The lead's order (2026-12-12): prepare the switch so it can merge minutes after the /bless of TEST-235's lit candidates. Merged only on the owner's D2 decision.

## What Changes
- LOOK-015 (modified): `surface_material.on` defaults to true; a look file that writes `on` keeps its value (the canonical text always writes it).
- REND-080 (modified): the function is on by default.
- REND-091 (modified): without `--ground-pack` the viewer window binds the folder `ground-<N>` of the largest `N` under the first `SeriousPlanetData/library/packs/` above the working directory or the executable, and logs the pack bound and the ones skipped or ignored; none binds no pack. every other app run (`planet test-render`, the editor's offscreen, no-window, smoke and repro runs) keeps binding none without the option; `cargo xtask perf` passes the pack explicitly for the runs that judge REND-044 or BUDG-002, so no scene's pixels depend on the data a machine holds.
- `cargo xtask perf`: a run that judges REND-044 or BUDG-002 passes the discovered pack explicitly and logs it; none found refuses (the lead, 2026-12-12).
- Code: `SurfaceMaterialLook::default().on = true`; `planet::discover_ground_pack`; `ground_pack` discovers in the viewer window only (`discovers_ground_pack`).
- Tests: the look file's default switch (on); the viewer's discovery on a temporary data root (nearest wins, the largest `ground-<N>`, the others logged); test-render binds none without the option.

Expected golden changes: the lit goldens drawn with the default look move with the function on; they are blessed once through TEST-235 (spikes, change/material-goldens) before this merges, and this branch rebases onto that bless.
