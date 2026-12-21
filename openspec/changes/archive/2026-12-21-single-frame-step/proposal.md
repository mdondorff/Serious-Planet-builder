## Why
- 2026-12-20: a harness passed while the flown window loop differed (the field rebuild ran only in the window's own copy of the frame sequence).
- Four copies of one frame sequence existed: the window (`window.rs`), `pipelined::run_script`, `streamperf::Driver::tick`, `editperf::Harness::step`.
- Owner, 2026-12-21: the window and the tests run the same per-frame code.
- Design study: lead's review `2026-12-21-test252-feasibility.md`, section "Single frame step" (core split; the lit-plan merge is next sprint).

## What changes
- New `crates/app/src/framestep.rs`: one frame step `framestep::step` (begin the managed frame with a refusal policy, the `between` hook, the frames-in-flight wait, the `lit` hook, the preview, the `before_submit` hook, the submit, the frame counted in flight).
- The refusal policy is a value: `Refusal::Strict` (`begin_frame_strict`, harnesses) or `Refusal::Degrade` (`begin_frame`, the window; the refusal goes to `between`).
- The window's coarse fallback (VIEW-014) runs inside the step (`Request::Coarse`).
- The window, `run_script`, `Driver::tick` and `editperf::Harness::step` call the step; their own work stays in their hooks; pacing, settling and lockstep stay with the caller.
- `framestep::begin` is the one place the app begins a managed frame (`Driver::terrain_gpu_samples` uses it).
- The window checks that the field it draws with has the item revision its edit republish told the plan cache (STRM-034).
- VIEW-038: text names the one frame step; new scenario "One frame step" (tier A source check).

## Out of scope
- Merging the lit-plan assembly (`window.rs` lit hook vs `litperf::LitSetup::plan`): next sprint, behind TEST-252's caller table.
- Any change of refusal policy, lit path, pacing or draw order.

## Expected golden changes:
- none: a refactor; the draw sequence and its inputs are unchanged.

## Impact
- Specs: viewer (VIEW-038).
- Code: `crates/app/src/{framestep,window,pipelined,streamperf,editperf,lib}.rs`.
- Numerics: none (no generator, core or shader code).
