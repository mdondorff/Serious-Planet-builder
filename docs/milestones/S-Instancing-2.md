# S-Instancing-2: the cover placement field in production, drawn on one real region
Status: closed (owner, 2026-12-23)
Opened: 2026-12-22   Closes by: 2026-12-24   Owner look: 2026-12-23   R&D lane: lead subagents
Objective: Rocks and grass placed by the production cover field (ADR 0145, distribution terms per the cover-distribution ADR) are drawn through the instancing path on one real region, off by default, bit-exact on 1 and N threads, with the carried costs measured.
Out of scope:
- shrubs; cover on all regions (rest of O3); LOD ladders and handover (O4); shadows (O5); trees.
- world-authoring O4-O6; landform-erosion O8; ground-textures O5.
## Exit items (at most 5)
| # | Item | Mode | Done when | Gate | Park | Lane | State | Result |
|---|---|---|---|---|---|---|---|---|
| R1 | Relief-aware material term (carried): material follows ADR 0144 relief without facet specks | P | prototype on `spike/*`: recipe-carried material bias first, else patch-scale relief curvature; today's slope with and without the term on alpine 1.8/30 m and piedmont crop-3 ((e) rejected: loses rock, owner 2026-12-22) | look: relief features keep a distinct material, no single-facet flips, no grid form; dom: speck metric (threshold 12, owner 2026-12-22) | days 1.5 -> park, keep today's | lead (opus), after P2 | parked R1-record.md | not promoted; rest to ground-textures O6 (owner, 12-23) |
| P2 | [instancing O1] Cover distribution: clump mask, affinity ring, marks, blue-noise table (`lanes/digest/review/2026-12-22-instancing-clustering-proposal.md`) | P | on `spike/instancing-patch`: neutral = X2 bit for bit; full model on X2's places; ADR draft challenged | look: against refs 01, 02 at 1.8/30/300 m and top-down maps; func: window mean within bound of neutral, `g(r)` > 1 below `L` | days 1.5 -> park, neutral terms | lead (opus) | promoted P2-record.md | ADR 0147; look: "much better compared to x2" (owner, 12-23) |
| X1 | [instancing O1] Production placement field: `place(cell)` for rocks and grass per ADR 0145, kind table with P2's fields, class rank, schema step | X | ADR 0145 accepted (D1); schema step after D2; `place(cell)` bit-exact on 1 and N threads; census tests from X2 as tier A; `cover_density(d)` parity; WorldDefinition schema step with migration | func: IC2, IC9, D2 rule (grass in rock footprint 0); func: no-grid bounds; num: build ms per cell recorded | days 2.5 -> carried | explorer (sonnet, high) | done 2026-12-23 | PR 2136, 2144 |
| X2 | [instancing O3] Placed cells drawn through the bench's draw path on one region (piedmont), off by default | X | X1's cells resident per the plan (CON-03), drawn indirect; base gap per class measured on the real LOD path | func: switch off = 0 golden moves; num: base gap p95 per class and level recorded; look: region flight at 1.8, 30, 300 m | days 1.5 -> carried | explorer (sonnet, high) | done 2026-12-23 | #2139; look: pass (owner, 12-23); density, variety to O7 |
| P1 | Carried perf: X1 cost table, X0 cold field ms | M | one window on Rasierklinge: REND-095 cost table; framestep cold field ms | num: cost table and cold field ms recorded | preflight refused twice -> carried, numbers from a flight readout | explorer | carried (status queue) | no window; development pause |
## Decisions (at most 3 open)
| # | Decision | Lead's recommendation | Default | By | State |
|---|---|---|---|---|---|
| D1 | Accept ADR 0145 revised: the distribution hook; point 5 and 13 bound to the drawn material's slope, no ADR 0146 dependency (F6 moot) | accept after a challenge pass | keep-off: X1 pauses (waiting-owner) | 2026-12-23 | answered (owner, 12-22): accepted, slope option (d) |
| D2 | Accept the cover-distribution ADR (P2) | accept at P2's sheet | keep-off: X1 lands without the schema step | 2026-12-23 | answered (owner, 12-23): accepted |
## Side track (at most 3 open; outside the 4 KB)
Stage versions: none
Sprint views: none
| # | Item | Source | Affects the sprint's work | State |
|---|---|---|---|---|
| S1 | Material-only swap guard: also compare the regions' surface types and mode-0 points and the relief table, with a test (today the hash guard misses them; callers keep them by construction) | spec-guardian on #2127, 2026-12-22 | no, because it changes crates/app only, no stage or golden | open |
| S2 | X1 low notes (`cover_density` on an empty table: radius and table checks, liquid before height; GEN-241/242 clauses: radius, largest-cell cap, finite height) and a test that the kind-table hash reaches the repro bundle | status.md Tracked; instancing O1 | no, because cover is off by default: no stage, golden or look | done (PR 2146) |
## Changes
## Close
Closed 2026-12-23 (owner, `decision: close S-Instancing-2`): R1 parked, P2 promoted, X1 and X2 done, P1 carried; report `S-Instancing-2-report.md`.
