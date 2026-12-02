# S-Erosion-5: K5 and K7 coupled on B + L, flown before any port
Status: active (owner, 2026-12-01)
Opened: 2026-12-01   Closes by: 2026-12-08   Owner look: 2026-12-05   R&D lane: explorer
Objective: on a spike branch from r4e, K5 band-limited to what 814 m resolves and K7 owning 250 m to 2.5 km leave B + L without 814 m lattice, 102 m one-cell trenches or comb ribs, relief and lakes kept, judged in the owner's flight.
Out of scope:
- r5c's tail and bevel; any production port (next sprint, on D2);
- the runtime B read, CreaseBand (GEN-109), the renderer;
- belt variance (O4), live lake shores (O5), bowls and rims (O6); the global store bake.
## Exit items (at most 5)
| # | Item | Mode | Done when | Gate | Park | Lane | State | Result |
|---|---|---|---|---|---|---|---|---|
| E1 | [landform-erosion O3] B + L reads | M | on B + L dumps of 1,401 cells or more for the five windows and the bench: X8 by sign calibrated on a B + L background, a 102 m one-cell trench read calibrated in TEST-155, the fine band of #1776, 10 km and 1-2 km relief, a GLO-30 plains relief read; main's values reported | func: TEST-182 (2026-12-02) | lane-days 1 -> E3 on X8 and relief only | spikes | done 2026-12-02 | #1790; X8 by sign and the trench read do not calibrate on B + L (reported) |
| E2 | [landform-erosion O2] Lake rims against their levels | M | a read that `min(B + L)` on each lake's rim stays at or above its `level_m`, an overflowing lake's spill cells (`spill_id`, `overflows`) excepted; main passes it; it runs in E3's measure | func: TEST-183 (2026-12-02) | lane-days 1 -> E3 reads the lake bench only | crusader | open | - |
| E3 | [landform-erosion O2] Coupled K5-K7 round (SPIKE-148) | P | on `spike/k5k7-coupled` from r4e (its D-infinity kept, K5's flood and breach unchanged): K5 with b121 on `zs` before H1 and `lakes_from_hydro`, then r4e's guard on its final routing, the 1,401-cell solve window; K7 with 2-receiver D-infinity and a 2.5-3 cell V stencil on all its 1-cell D8 stages (the incision `carve_fixed`, the deposition `deposit_on_own_route_fixed`, the 500 m pre-breach `k7.rs:745`), `local_area_cells` 96, 600, 1,000 inside the tile halo with a `k_dt` switch; each on a switch; sheets with frame 24270, the close, lowland and spot 3555 poses | dom: D1's bars on E1's reads; num: D1's relief and basin bars, E2's rim read, the bench lakes <= 2 x main, BUILD-052's tile seams in band (2026-12-03); look: sheets | rounds 2 -> park, keep today's | explorer | open | - |
| E4 | [landform-erosion O3] The owner's flight, spike build | P | bench bakes of E3's pick from the pinned spike build beside main, labelled "spike build, port pending" | look: flight, 2026-12-05 | look no -> keep today's | lead | open | - |
## Decisions (at most 3 open)
| # | Decision | Lead's recommendation | Default | By | State |
|---|---|---|---|---|---|
| D1 | E3's bars, from E1's reads before any row | as E1 reports, each with a case that passes it | pauses E3 | 2026-12-03 | open |
| D2 | Port the flown pick (the next sprint) | the flight's pick | keep-off | 2026-12-05 | open |
## Changes
- 2026-12-01 | Status | draft -> active | owner
- 2026-12-01 | E2 Done when | + an overflowing lake's spill cells excepted | owner
- 2026-12-01 | E3 Done when | + r4e's D-infinity kept, the guard after b121, K7's D8 stages (incision, deposition, pre-breach), a `k_dt` switch | owner
## Close
- report: docs/milestones/S-Erosion-5-report.md; signed off: -
