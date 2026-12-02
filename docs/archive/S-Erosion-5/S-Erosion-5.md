# S-Erosion-5: K5 and K7 coupled on B + L, flown before any port
Status: closed (owner, 2026-12-02)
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
| E2 | [landform-erosion O2] Lake rims against their levels | M | a read that `min(B + L)` on each lake's rim stays at or above its `level_m`, an overflowing lake's spill cells (`spill_id`, `overflows`) excepted; main's rim numbers recorded as the baseline; it runs in E3's measure | func: TEST-183 (2026-12-02) | lane-days 1 -> E3 reads the lake bench only | crusader | done 2026-12-02 | #1792, #1793; main fails the read on all four regions (Tracked) |
| E3 | [landform-erosion O2] Coupled K5-K7 round (SPIKE-148) | P | on `spike/k5k7-coupled` from r4e (its D-infinity kept, K5's flood and breach unchanged): K5 with b121 on K5's change (mode 2; mode 1 reported) before H1 and `lakes_from_hydro`, then r4e's guard on its final routing, the 1,401-cell solve window; K7 with 2-receiver D-infinity and a 2.5-3 cell V stencil on all its 1-cell D8 stages (the incision `carve_fixed`, the deposition `deposit_on_own_route_fixed`, the 500 m pre-breach `k7.rs:745`), `local_area_cells` 96, 600, 1,000 inside the tile halo with a `k_dt` switch; each on a switch; before round 1 K7's bank bevel tests `area[n] >= area[c]` (`defacet.rs:396`) and the deposition spreads its settled mass (`deposit.rs:168`); sheets with frame 24270, the close, lowland and spot 3555 poses | dom: D1-bars.md 1, 8; num: 2-7, 9-11; func: 12-13 (2026-12-02); look: sheets | rounds 2 -> park, keep today's | explorer | open | - |
| E4 | [landform-erosion O3] The owner's flight, spike build | P | bench bakes of E3's pick from the pinned spike build beside main, labelled "spike build, port pending" | look: flight, 2026-12-05 | look no -> keep today's | lead | parked E3-record.md | not run |
## Decisions (at most 3 open)
| # | Decision | Lead's recommendation | Default | By | State |
|---|---|---|---|---|---|
| D1 | E3's bars, from E1's reads before any row | as E1 reports, each with a case that passes it | pauses E3 | 2026-12-03 | decided 2026-12-02 (owner) |
| D2 | Port the flown pick (the next sprint) | the flight's pick | keep-off | 2026-12-05 | keep-off (owner, 12-02) |
| D3 | Grid-relative core (D-infinity, cell-scaled widths) to main, off | decide at the close | pauses the next open | 2026-12-08 | no (owner, 12-02) |
## Changes
- 2026-12-01 | Status | draft -> active | owner
- 2026-12-01 | E2 Done when | + spill cells excepted | owner
- 2026-12-01 | E3 Done when | + r4e's D-infinity, the guard after b121, K7's D8 stages, `k_dt` | owner
- 2026-12-02 | E2 Done when | main passes -> main's numbers the baseline | owner (D1)
- 2026-12-02 | E3 Done when | b121 mode 2; + two K7 fixes | owner (D1)
- 2026-12-02 | E3 Gate | -> D1's bars (`S-Erosion-5/D1-bars.md`) | owner (D1)
- 2026-12-02 | D3 | added: flag at the close | owner (in chat)
## Close
- report: docs/milestones/S-Erosion-5-report.md; signed off: owner, 2026-12-02
