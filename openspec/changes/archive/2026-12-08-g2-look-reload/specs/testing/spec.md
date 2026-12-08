## ADDED Requirements

### Requirement: TEST-222 The look reload is tested at tiers A and C
Tier-A tests of the watcher and of the plans (`crates/app/src/lookload.rs`) SHALL cover LOOK-014's watching, reading, refusing and equality to a fresh start without a GPU. Tier-C tests SHALL draw a frame after a look change against a fresh start (`gpu_lit.rs`) and run the window with a scripted good and a scripted bad edit (`gpu_window.rs`). The 1,000 ms bound SHALL be asserted on the discrete GPU only.

Verify: A, C
Status: active
Source: Lead 2026-12-08 (S-GroundTex-2 E5), owner 2026-12-07 (P1, P4), LOOK-014
Detail:
- tier A, a fake clock and a temporary directory: 100 polls of an unchanged file read it 0 times and stat it at most once per 250 ms of the clock; polls closer than 250 ms apart do not stat;
- tier A: a rewritten file (another length, or the same length with a later modification time) is read once and answers the new `LookSet`, which equals the `LookSet` that `lookload::load` makes of the same file;
- tier A: a file that was absent and appears is loaded; a file that is removed keeps the look and answers nothing;
- tier A: a bad file keeps the look and answers one message naming the path, the key and the value, not again for the same stamp; the next good edit is read;
- tier A: for a look file with every table off its default, `viewer_lit_plan` of the reloaded look equals that of the fresh load for `reset = true` (the plan's `PartialEq`, every field), and the atmosphere flag of a body too small for the atmosphere is decided as at the start;
- tier C (`crates/render/tests/gpu_lit.rs`, software adapter): a renderer that drew a ground pose for four frames on look A and then draws it on look B with `reset = true` (the plan a reload makes) equals a fresh renderer drawing look B in every pixel of the 8-bit picture and of the scene colours, and in the exposure it snapped to (difference 0); without the reset the pictures differ;
- tier C (`crates/app/tests/gpu_window.rs`): a smoke run on a look file with `PLANET_SMOKE_LOOK_EDIT` set to a good edit prints `look reloads: 1 (worst edit to frame <ms> ms)` and no refusal, and its counts verdict holds; on the discrete GPU the worst edit to frame is under 1,000 ms; a run with a bad edit prints `look refusals: 1`, no reload line, and passes;
- the scope of a reload (no tile, bake or store change) holds by construction: the reload step takes the look and the atmosphere flag of the running state and nothing of the world; no test counts tiles;
- the goldens of every view are unchanged: no golden candidate.

#### Scenario: The watcher
- **WHEN** `cargo xtask test fast` runs
- **THEN** the watcher and the plan equality hold

#### Scenario: The window
- **WHEN** `cargo xtask test gpu` and `cargo xtask test gpu --real` run
- **THEN** the frame after a look change equals a fresh start on the software adapter, and the scripted edit is reloaded in the window (a bad one refused), under 1,000 ms on the discrete GPU
