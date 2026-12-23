## ADDED Requirements

### Requirement: TEST-255 Cover draw oracles: the part, the pass, the feed and the base gap
Tests SHALL verify `REND-096`: the cover part's text round trip and key (tier A), the feed's cells near the camera and the drawn height (tier A), the cover pass in the lit frame on the software adapter (tier C), and, with the switch off, zero golden moves (`cargo xtask test gpu` gives no candidate).

Verify: A, C
Status: active
Source: S-Instancing-2 X2, REND-096, TEST-253, CON-03
Detail:
- tier A: `crates/frame/src/cover.rs` (round trip, key), `crates/app/src/coverfeed.rs` (the X2 table, the nearest-first cells within the range, the drawn height at a vertex), the single-assembly scan of `framestep.rs` (`plan.cover` is set only there);
- tier C: `crates/render/tests/gpu_cover.rs` (resident cell drawn and counted, a repeat frame identical, stale and missing and evicted cells counted and not drawn, a rock in the air drawn as the control, a rock 100 km under the ground hidden by the depth test);
- the stills of piedmont at 1.8, 30 and 300 m with the switch off and on (`cargo xtask look-compare`, `PLANET_COVER=1` for the variant): the counts line and the base gap lines of the run are the recorded numbers of the row.

#### Scenario: Switch off moves no golden
- **WHEN** `cargo xtask test gpu` runs on a build with the cover pass
- **THEN** no golden candidate is made by the change, and the plan text of every recorded plan is what it was
