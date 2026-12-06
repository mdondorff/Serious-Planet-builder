# S-Erosion-8: drivers in the one bake path, bowl holes, halo cost: the last sprint before O8
Status: active (owner, 2026-12-05)
Opened: 2026-12-05   Closes by: 2026-12-12   Owner look: 2026-12-11   R&D lane: spikes
Objective: the region bake runs K5 with calibrated climate and rock drivers and writes the tiles' driver channels from one canonical path, lake bowls have no holes under the level, and the halo's streaming cost is cut; then only O8's bake is left.
Out of scope:
- O8 itself (store schema final, the 12 GB bake, the 20-minute flight); K7 drivers;
- ground-material shading (the next epic); lake authoring and the edited-cells-only flood (parked); rivers.
## Exit items (at most 5)
| # | Item | Mode | Done when | Gate | Park | Lane | State | Result |
|---|---|---|---|---|---|---|---|---|
| E1 | [landform-erosion O9] Calibrated K5 drivers | X | `solve_region` passes lithology K, uplift U and the Budyko runoff weight (SPIKE-153) with one global or preset calibration constant (no per-region normalisation: CON-30); hills' -41 % attributed first; tier-A/B: arid erodes materially less than humid | num: D1; look: flight, arid against humid | lane-days 3 -> carried | spikes | look-pending | #1865: q = 0.25, M1 24.48 % / 533 m |
| E2 | [landform-erosion O9] Driver channels from the one bake path | X | the region bake writes D2's channels at fixed physical scales (today only the legacy chain writes them); validated against E1's calibrated bake; bytes per cell reported against O8's 40 GB store budget; then ADR 0135's fill plane (b) with its three guards in a follow-up PR | func: D2's channels on the bench, regional planes equal across L tilings and threads, deposit bit-exact across threads on one L layout (GEN-182, CON-14) | lane-days 3 -> carried | explorer | done 2026-12-06 | #1862, #1872 |
| E3 | [landform-erosion O9] One bake path | X | after E2: `bake_pass1`, `bake_layer` and unused `layer_store` paths removed or quarantined, dead switches gone, no production entrypoint with a silent `Drivers::default()` | func: a K1-K8 wiring audit against terrain-target section 2 finds no silent default | lane-days 2 -> carried | explorer after E2 | done 2026-12-06 | #1866, #1877; audit clean |
| E4 | [landform-erosion O6] Bowls without holes | X | every cell under the level inside a basin is bowl (frame 23074's 3 x 3 hole, 34611's straight edges); dry inland `z <= 0` cells from S-Erosion-7's count; fixed at the bake's lake stage | num: holes under the level 0 on the bench; look: replay of 23074, 34611 | lane-days 2 -> carried | crusader | running | #1863; 34611: B (owner) |
| E5 | E1's halo cost | M | a profile at main, then same-bits runtime cuts (cached base read, dense arrays, batched probes, a persistent memo); no store field | num: ready-to-stable at the owner's pose <= +7.5 s (1.5 x 554944c1c), n >= 3 | lane-days 2 -> carried | crusader after E4 | parked docs/milestones/S-Erosion-8/E5-record.md | #1869: 10.8 s |
## Decisions (at most 3 open)
| # | Decision | Lead's recommendation | Default | By | State |
|---|---|---|---|---|---|
| D1 | E1's bars | hard: M1 closed basins <= 25.0 % (with q = 0.25), p95 depth <= 600 m, rims under the level 0; 10 km relief per region within 25 % of main reported, not gated, once hills' drop is attributed | pauses E1 | 2026-12-06 | decided 2026-12-05 (owner) |
| D2 | The store's driver channels | `erosion_depth`, `deposit`, `drainage_area`, `moisture`; curvature none (derived at fixed scales later); lithology analytic at tile pack | pauses E2 | 2026-12-07 | decided 2026-12-05 (owner) |
## Changes
- 2026-12-05 | Status | draft -> active; D1, D2 decided with the owner's guardrails | owner
- 2026-12-06 | E2 Gate | equal across tilings -> as now | owner
- 2026-12-06 | E2 Done when | + fill plane (b) follow-up | owner
- 2026-12-06 | D1 | M1 basins <= 23.97 % -> <= 25.0 % (q = 0.25) | owner
- 2026-12-06 | E5 | gate 1.5 x plain read (7.1 s); parked at 10.8 s | owner
- 2026-12-06 | R&D | + SPIKE-154: valleys graded to the sea | owner
## Close
- report: docs/milestones/S-Erosion-8-report.md; signed off: -
