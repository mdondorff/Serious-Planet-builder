## Why
- The lit frame plan was assembled twice: the window's lit hook (`window.rs`) and `litperf::LitSetup::plan` (the lit perf scenes, stills, material bench).
- Two copies can drift: a REND-077 frame time can describe a frame the window never draws (S-Erosion-10's relief timing passed while the viewer rebuilt the field per call).
- Sprint S-Instancing-1, row X0 (lead, 2026-12-21).

## What changes
- `framestep::assemble_lit`: the lit plan on the plan as decided, then the water, the rivers, the fine-channel atlas and the surface material part, in that order. The window and `LitSetup::plan` call it; viewer-only tuning (coupled lens, sun offset, editing light) stays with the window before the call.
- Caches (water plan cache, river coverage, atlas, material rules) stay with the caller and are passed in; the window's tile ranges come from the renderer, the harness's from the field.
- The harness water plan now reads the live surface (`with_water_over`), as the window does (REND-065).
- `framestep::timed_field`: the one timed read of the world's field; a build logs `field: revision R cold build N ms` (timing line, no gate).
- VIEW-038: text names the one lit-plan assembly; new scenario (tier A source check).

## Out of scope
- Any change of look, lit path, shaders, pacing or draw order.

## Expected golden changes:
- none: a refactor; the one input that moves is the harness water plan reading the live surface, which differs from the baked mask only in a world with edited lakes.

## Impact
- Specs: viewer (VIEW-038); testing (TEST-252 callers detail names the `framestep.rs` entry).
- Code: `crates/app/src/{framestep,window,litperf,stills,materialbench}.rs`, `crates/app/tests/oracle_test252.rs` (`FIELD_CALLERS`).
- Numerics: none (no generator, core or shader code).
