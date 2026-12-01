# S-Erosion-4: 814 m de-faceting from r4e, gates corrected, lowland gated
Status: closed (owner, 2026-12-01)
Opened: 2026-12-01   Closes by: 2026-12-08   Owner look: 2026-12-05   R&D lane: explorer
Objective: starting from S-Erosion-3's r4e, K5 leaves no 814 m terraces, knob lines or grid-registered valley floors on the mountain and lowland windows (M1, R1h, R3b), with relief within 10 % and no basin deeper than main's, judged on look-compare sheets with a lowland pose.
Out of scope:
- any K7 change (O3), the comb ribs included;
- the runtime B read and the renderer; belt variance (O4); lakes beyond K5's own (O5, O6);
- deleting river code; the global store bake.
## Exit items (at most 5)
| # | Item | Mode | Done when | Gate | Park | Lane | State | Result |
|---|---|---|---|---|---|---|---|---|
| E1 | [landform-erosion O2] Gate corrections: basin reads and the X8 valley-floor case | M | the basin reads over all land (mean fill depth, basins deeper than 500 m, the deepened-basin check) in the spike's measure, with a synthetic case that removing a basin never worsens them; a TEST-155 case of a smooth valley field registered to the 814 m lattice; X8 split by sign if that case reads above 0.10 | func: TEST-181 (2026-12-01) | lane-days 1 -> E3 on the corrected basin reads only | spikes | done 2026-12-01 | #1785 |
| E2 | [landform-erosion O2] S0's window dependence | R | in 30 minutes: whether GEN-172's window cut (`region_bake.rs` `window_cut`) is the sole cause of S0 differing between solve windows at p3 (516 m) and p1 (96 m); a package with a Decision line and a status Tracked item | func: the package's Decision line (2026-12-01) | 30 minutes -> a Tracked item | spikes | done 2026-12-01 | #1783 |
| E3 | [landform-erosion O2] K5 round from r4e (SPIKE-147) | P | on `spike/k5-defacet` from r4e: first r4e on R3b with and without `local.labels` (`defacet.rs`); then the two culprits each on a switch: (a) high-A trunks cutting a 1-cell groove (with step 19) against a 2-2.5 cell valley bevel, (b) `local.labels`' wall at catchment divides against a halo exchange; M1, R1h, R3a, R3b, F1 and the bench; look-compare sheets with a lowland pose and an M1 view, the close pose and spot 3555 per round | dom: X8 by sign on M1, R1h, R3b: convex <= 0.30 (TEST-179), concave <= 0.19 (TEST-181); num: 10 km relief p50 and p95 within 10 % on all five, M1 basins <= 25.2 %, mean fill depth over land <= 64.5 m, basins deeper than 500 m <= 152, none deepened beyond main's by more than 500 m, bench lakes <= 2 x main (2026-12-01); look: sheets and flight, 2026-12-05 | rounds 2 -> park, keep today's | explorer | parked E3-record.md | 2 rounds; r5c passes M1, R1h, relief, basins, lakes; R3b fails every row (0.508 / 0.599) |
| E4 | [landform-erosion O2] Promote E3's pick to main | X | an OpenSpec change ports the pick into `catchment_round` and `solve_rounds_memo` (GEN-200..202, TEST-178) with a bit-exact serial against partitioned test (CON-30), `BAKE_KERNEL_VERSION` bumped, pins updated; numerics-reviewer | func: spec-lint, determinism on Windows and Linux (2026-12-01) | lane-days 2 -> carry to the next sprint | explorer | parked E3-record.md | not run (owner, 2026-12-01) |
## Decisions (at most 3 open)
| # | Decision | Lead's recommendation | Default | By | State |
|---|---|---|---|---|---|
| D1 | E3's bars (main-anchored basin reads, X8 on R3b, the lowland pose) | accept | pauses E3 | 2026-12-01 | decided 2026-12-01 (owner) |
| D2 | Promote E3's pick (E4) | the variant passing E3's gate and look | keep-off on main | 2026-12-08 | decided 2026-12-01 (owner): keep-off, E3 parked |
## Changes
- 2026-12-01 | Status | draft -> active; D1 accepted | owner
- 2026-12-01 | E3 Gate | X8 -> X8 by sign (E1's lattice case read 0.93-1.88) | owner (D1)
## Close
- report: docs/milestones/S-Erosion-4-report.md; signed off: owner, 2026-12-01
