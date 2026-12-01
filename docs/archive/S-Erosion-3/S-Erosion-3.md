# S-Erosion-3: 814 m de-faceting from r3b, attributed per stage
Status: closed (owner, 2026-12-01)
Opened: 2026-11-30   Closes by: 2026-12-07   Owner look: 2026-12-04   R&D lane: explorer
Objective: starting from S-Erosion-2's r3b, the region bake's K5 stage leaves no 814 m terraces or pyramids (S0 and the final surface) and no extra pass lakes, with 10 km relief within 10 %, judged on look-compare sheets.
Out of scope:
- any K7 change (O3), also where a stage crop shows a K7 component;
- the runtime B read and the renderer; belt variance (O4); lakes beyond K5's own sills (O5, O6);
- deleting river code; the global store bake.
## Exit items (at most 5)
| # | Item | Mode | Done when | Gate | Park | Lane | State | Result |
|---|---|---|---|---|---|---|---|---|
| E1 | [landform-erosion O2] Stage attribution at the owner's spot (frame 3555) | R | S0 against B + L crops (main, r3b) at spot 3555 and the E4 pyramid places name each visible rib family as K5 or K7, with X8 on S0 and on B + L; a research package with a Decision line | func: the package's Decision line (2026-11-30) | lane-days 0.5 -> E3 gates on S0 only | spikes | done 2026-12-01 | #1776 |
| E2 | [landform-erosion O2] X8 convex calibrated (TEST-155) | M | `X8_convex` (ridges and terraces, d_xx < 0, apart from 1-cell valley floors) passes TEST-155's cases with a band, before any E3 row | func: TEST-179 (2026-11-30) | lane-days 1 -> E3 judged on X8 and the look | spikes | done 2026-12-01 | #1775 |
| E3 | [landform-erosion O2] K5 round from r3b (SPIKE-146) | P | on `spike/k5-defacet` from r3b: no sill lifting after step 15 without a breach, mass-conserving channel fill inside closed M1 pits, a headwater ramp A / (A + A_crit) in K5's stream power, all catchment-local and compatible with `solve_rounds_memo`; M1, R1h, R3a, R3b, F1 and the bench; look-compare sheets, the close pose and spot 3555 per round | dom: X8 <= 0.10 on M1 and R1h (TEST-177, 2026-11-29); dom: X8_convex in its band (TEST-179); num: 10 km relief p50 and p95 within 10 % on all five, M1 basins <= 25.2 %, p95 <= 600 m, bench lakes <= 2 x main per region (2026-11-30); look: sheets, spot 3555 and flight, 2026-12-04 | rounds 2 -> park, keep today's | explorer | parked E3-record.md | r4e, `spike/k5-defacet` |
| E4 | [landform-erosion O2] Promote E3's pick to main | X | an OpenSpec change lands the picked levers switched on in the round solver (GEN-200..202, TEST-178), `BAKE_KERNEL_VERSION` bumped, pins updated; numerics-reviewer | func: spec-lint, determinism on Windows and Linux (2026-11-30) | lane-days 1.5 -> carry to the next sprint | explorer | parked E3-record.md | not run (E3 parked) |
| E5 | F9 bundles record the sun (VIEW-084) | X | a repro bundle and its path file carry the sun (local time, declination, offset), and `capture-stills` takes them, so an owner frame re-renders under its own light | func: TEST-180 (2026-11-30) | lane-days 0.5 -> park | crusader | done 2026-12-01 | #1777 |
## Decisions (at most 3 open)
| # | Decision | Lead's recommendation | Default | By | State |
|---|---|---|---|---|---|
| D1 | E3's bars, plus a lake bar: bench lakes at most 2 x main per region | accept | pauses E3 | 2026-12-01 | decided 2026-11-30 (owner) |
| D2 | Promote E3's pick (E4) | the variant passing E3's gate and look | keep-off on main | 2026-12-07 | decided 2026-12-01: keep-off, E3 parked (owner) |
## Changes
- 2026-11-30 | Status | draft -> active; D1 accepted | owner
- 2026-11-30 | E3 Gate | + bench lakes <= 2 x main (D1) | owner
## Close
- report: docs/milestones/S-Erosion-3-report.md; signed off: owner, 2026-12-01
