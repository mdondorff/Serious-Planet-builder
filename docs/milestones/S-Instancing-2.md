# S-Instancing-2: the cover placement field in production, drawn on one real region
Status: draft (lead, 2026-12-22)
Opened: <date>   Closes by: <date, at most Opened + 7>   Owner look: <date> (region flight)   R&D lane: lead subagents
Objective: Rocks and grass placed by the production cover field (ADR 0145, 0146) are drawn through the instancing path on one real region, off by default, bit-exact on 1 and N threads, with the carried costs measured.
Out of scope:
- shrubs; cover on all regions (rest of O3); LOD ladders and handover (O4); shadows (O5); trees.
- world-authoring O4-O6; landform-erosion O8; ground-textures O5.
## Exit items (at most 5)
| # | Item | Mode | Done when | Gate | Park | Lane | State | Result |
|---|---|---|---|---|---|---|---|---|
| R1 | Relief-aware material term (carried): material follows ADR 0144 relief without facet specks | P | prototype on `spike/*`: recipe-carried material bias first, else patch-scale relief curvature; (a), (e), (e)+term on alpine 1.8/30 m and piedmont crop-3 | look: relief features keep a distinct material, no single-facet flips, no grid form; dom: speck metric (threshold 12, owner 2026-12-22) | days 1.5 -> park, keep (e) | lead (opus) | open | |
| X1 | [instancing O1] Production placement field: `place(cell)` for rocks and grass per ADR 0145, kind table, class rank, schema step | X | ADR 0145/0146 accepted (D1); `place(cell)` bit-exact on 1 and N threads; census tests from X2 as tier A; `cover_density(d)` parity; WorldDefinition schema step with migration | func: IC2, IC9, D2 rule (grass in rock footprint 0); func: no-grid bounds; num: build ms per cell recorded | days 2.5 -> carried | explorer (sonnet, high) | open | |
| X2 | [instancing O3] Placed cells drawn through the bench's draw path on one region (piedmont), off by default | X | X1's cells resident per the plan (CON-03), drawn indirect; base gap per class measured on the real LOD path | func: switch off = 0 golden moves; num: base gap p95 per class and level recorded; look: region flight at 1.8, 30, 300 m | days 1.5 -> carried | explorer (sonnet, high) | open | |
| P1 | Carried perf: X1 cost table, X0 cold field ms, R1 (e) fragment cost | M | one window on Rasierklinge: REND-095 cost table; framestep cold field ms; REND-077 alpine-30m (e) vs off | num: cost table recorded; num: fragment <= +0.1 ms | preflight refused twice -> carried, numbers from a flight readout | explorer | open | |
## Decisions (at most 3 open)
| # | Decision | Lead's recommendation | Default | By | State |
|---|---|---|---|---|---|
| D1 | Accept ADR 0145 and ADR 0146 | accept both; 0146 moves to `docs/adr/` | keep-off: X1 pauses (waiting-owner) | day 1 | open |
| D2 | ADR 0145 point 5: candidate slope cutoff reads pre-relief only or the full surface | B: the full surface (the seat surface), reject-only | keep-off: pre-relief (A) | day 2 | open |
## Side track (at most 3 open; outside the 4 KB)
Stage versions: none
Sprint views: none
| # | Item | Source | Affects the sprint's work | State |
|---|---|---|---|---|
| S1 | Material-only swap guard: also compare the regions' surface types and mode-0 points and the relief table, with a test (today the hash guard misses them; callers keep them by construction) | spec-guardian on #2127, 2026-12-22 | no, because it changes crates/app only, no stage or golden | open |
## Changes
## Close
