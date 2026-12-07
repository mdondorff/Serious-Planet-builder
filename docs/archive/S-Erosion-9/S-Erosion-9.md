# S-Erosion-9: bake-side grid and valley causes before O8
Status: closed (owner, 2026-12-07)
Opened: 2026-12-06   Closes by: 2026-12-13   Owner look: 2026-12-12   R&D lane: spikes
Objective: the base has no pits or flat shelves on land, inland valley floors keep a gradient above the sea, lake levels agree with the fine sills, regions meet without seams, and K7's east-west ribs are prototyped, so O8's bake carries no known grid or valley fault.
Out of scope:
- O8 itself (store schema, the planet bake, the 20-minute flight); the LOD-aware halo;
- ground textures; rivers.
## Exit items (at most 5)
| # | Item | Mode | Done when | Gate | Park | Lane | State | Result |
|---|---|---|---|---|---|---|---|---|
| E1 | [landform-erosion O10] The base's read and land floor | X | the base's C1 read no longer overshoots at steps: a tangent cap (C1, today's value away from steps; no clamp, which steps at cell lines), prototyped on the probe fixture (main -14.5 m, must be >= 1.0 m); the 52 alpine pits are this overshoot; the land floor of `elevation_m_with` per D1; one bench re-bake with E2 | num: on the bench, land cells with B <= 0 outside GEN-022's kept seas 0, flat ground (9 x 9 range < 0.1 m) per D1, bent-floor 9 x 9 / 33 x 33 relief >= 0.9 / 0.75 of pre-E1 (TEST-212); look: global before/after, alpine floors | lane-days 2 -> carried | explorer | done 2026-12-07 | PR 1887, 1897; look ok |
| E2 | [landform-erosion O10] Valleys keep a gradient | X | with E1, one bench re-bake for both: K5's taper from the matrix (60/20/10/5 m); reported: K5's read overshoot (s0 < -0.25 m), the H1-aligned valley steps | num: S-Erosion-8's D1 bars and D2; look: alpine valley floors | lane-days 2 -> carried | explorer after E1 | done 2026-12-07 | PR 1888; look ok |
| E3 | [landform-erosion O10] Lake levels against fine sills | X | the 6 spill squares and 10 coast lake-pair steps merged or contoured at the fine sill, no H1-aligned walls; the spill guard goes; the compact grid's spill id fixed (j = high % n) | num: spill squares 0, lake-step cells 0, E5's seam count unchanged; look: replay 34611, coast 26 | lane-days 2 -> carried | crusader after E2 and E5 | done 2026-12-07 | PR 1891; look ok |
| E4 | [landform-erosion O10] K7's east-west ribs | P | a prototype removes the comb ribs in L's rows at K7's source; a promotion or park record | dom: TEST-182 lattice share <= 0.30 at the hills slit (L 23600, 78800), bench medians <= main + 0.02; num: 2, 5 km relief p50/p95 within 15 % of main, rims 0; look: hills slits, p24 peninsula | rounds 2 -> park, keep today's | spikes | parked docs/milestones/S-Erosion-9/E4-record.md | - |
| E5 | [landform-erosion O10] Regions meet without seams | X | ADR 0136 rewritten with the seam measured under B (a bed crossing a cut edge between two baked regions); stretch: a set-wide pass across regions for beds and fill; a seam not stitched here goes into O8's scope | func: seam cells between two adjoining bench halves under B reported, 0 if the stitch lands | lane-days 2 -> carried | crusader first | done 2026-12-07 | PR 1885 |
## Decisions (at most 3 open)
| # | Decision | Lead's recommendation | Default | By | State |
|---|---|---|---|---|---|
| D1 | The land floor (E1): `e.max(e0.min(1.0))` flattens whole valley floors to exactly 1.0 m | a smooth floor above the sea; GEN-022 kept | pauses E1 | 2026-12-07 | decided (owner, 2026-12-06) |
| D2 | E2's floor bar; K5's read overshoot | alpine K5 floor cells (s0 <= 0.25 m, outside bowls) <= 25 % of main's 63,826; overshoot reported | pauses E2 | 2026-12-08 | decided (owner, 2026-12-06) |
| D3 | E4's rib-share value | from TEST-182's calibrated Comb floor | pauses E4 | 2026-12-07 | decided (owner, 2026-12-06), relief and rims kept |
## Side track (at most 3 open; outside the 4 KB)
Stage versions: GLOBAL_VERSION, READER_C1_VERSION, BAKE_KERNEL_VERSION, REGION_FRONT_VERSION, RIM_FLOORS_VERSION
Sprint views: water_class_lake_mask_stripes
| # | Item | Source | Affects the sprint's work | State |
|---|---|---|---|---|
| S1 | GEN-101 (3072 tile, 128 halo) reconciled with RegionLayout::PRODUCTION (768, 64), spec text (explorer) | ADR A3 audit (ag2, 2026-12-06) | no, because spec text only; no stage changes | done (PR 1889) |
| S3 | The alpine halo re-measure (S-Erosion-8 E5) on the combined E1 + E2 bench: is a LOD-aware halo still needed (crusader, a perf window) | owner, 2026-12-06 | no, because a measurement after E2; no code | done (record) |
## Changes
- 2026-12-06 | Status | draft -> active; O10 added; D1-D3 decided | owner
- 2026-12-07 | E4 Gate | D3's value set before round 1 | lead (owner's D3)
- 2026-12-07 | E1 Gate | + bent-floor relief bar | owner's look
- 2026-12-07 | E1 Gate | 0.9 -> 0.9 / 0.75 | owner
## Close
- report: docs/milestones/S-Erosion-9-report.md; signed off: owner, 2026-12-07
