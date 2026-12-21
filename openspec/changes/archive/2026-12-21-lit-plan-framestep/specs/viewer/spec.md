## MODIFIED Requirements

### Requirement: VIEW-038 A refused plan makes a measured run invalid
A run that measures or checks (the perf scenes of editperf, streamperf and litperf, the pipelined loop of test-render, the scheduler ablation) SHALL begin its frames with `ManagedLoop::begin_frame_strict`: from the first frame after the plan worker refused a plan for the frame's own request it returns the error `run invalid: the plan was refused N time(s); first refusal: <message>`, which ends the scene with a non-zero exit. The window's loop keeps `begin_frame` and degrades (VIEW-032). Every frame loop over the real renderer SHALL run the one frame step `framestep::step`, the refusal policy a value (`Refusal::Strict`, `Refusal::Degrade` for the window); no other app code begins a managed frame. The lit plan of a frame (the look's lit plan, then the water, rivers, fine-channel atlas and surface material part) SHALL be assembled by the one `framestep::assemble_lit`, called by the window and by the lit perf harness; the field's cold build per revision is logged as a timing line.

Verify: A
Status: active
Source: opus-planner (2026-10-20), VIEW-032, VIEW-037; owner (2026-12-21): the window and the tests run the same per-frame code

#### Scenario: A refusal in a measured run
- **WHEN** the plan of a frame's own request is refused by the worker and the next frame is begun strictly
- **THEN** the call returns the error naming the count and the refusal, while `begin_frame` of the same loop returns the frame

#### Scenario: One frame step
- **WHEN** the app's sources are scanned for managed frame begins, frames-in-flight waits, preview calls and submits counted in flight
- **THEN** they occur only in `framestep.rs`, and the window, the pipelined loop, the perf driver and the edit harness each call `framestep::step`

#### Scenario: One lit-plan assembly
- **WHEN** the app's sources are scanned for the water plan, the atlas and the material tile ranges of a frame
- **THEN** they are made only in `framestep.rs`, and `window.rs` and `litperf.rs` each call `framestep::assemble_lit`
