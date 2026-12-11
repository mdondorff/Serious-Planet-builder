## Why
D2 (S-GroundTex-5) switches the surface material function on by default with a ground pack bound. The golden suite does not draw that path: every lit golden is a render-crate test with a hand-built plan and no material part, so a dry run with the material on by default and the CI pack bound moved no golden (spikes, 2026-12-11, `lanes/digest/sprints/S-GroundTex-5/d2-far/golden-dry-list.md`). The default must be pinned by goldens before it switches (lead, 2026-12-11).

## What Changes
- **TEST-235** lit goldens with a surface material part and the CI pack bound, per adapter: the pad at eye height, a hill flank from 30 m (rock and grass by slope), the shore (a sea level over the pad), and the site from 3 km.
- One tier-C test, `crates/render/tests/gpu_material_lit.rs`; no renderer or format change.
- The first goldens of their class: golden-review escalates them to the owner's `/bless` (ADR 0017); the change merges only after that bless.

## Impact
- `crates/render/tests/` (one test file, the tier-C aggregator), `tests/goldens/` (four goldens per adapter after the owner's bless).
