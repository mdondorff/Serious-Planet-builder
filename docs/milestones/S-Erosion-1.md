# S-Erosion-1: rivers-off region bakes, a sane mountain base, epic checks
Status: active (owner, 2026-11-28)
Opened: 2026-11-28   Closes by: 2026-12-03   Owner look: 2026-12-03   R&D lane: explorer
Objective: region bakes run with `--rivers off` (no H1 trench burn, ocean and lakes on), mountain belts get ranges and valleys frozen after one 4-region flight, and `spec-lint` checks `docs/epics/`.
Out of scope:
- deleting any river code (ADR 0129 point 3);
- tectonics, volcanoes, isostasy, DEM-spectrum matching on raw noise;
- C2 upsampling, ocean outlets, the breach cap, live lake shores (`landform-erosion` O2-O4);
- the global store bake; `docs/dev_screenshots/`.
## Exit items (at most 5)
| # | Item | Mode | Done when | Gate | Park | Lane | State | Result |
|---|---|---|---|---|---|---|---|---|
| E1 | [landform-erosion O1] Region staleness keys (WDEF-019), `--rivers` (GEN-177), 4-region bench | M | `region_inputs_id` hashes the K5, K7 and H1 versions; `region_bake` and `bake-region` take `--rivers on` or `off` (off: no K7 trench burn, no channel graph, ocean and CommitLakes kept; on: bit-equal to today); a seed 14 `regions.toml` of 4 boxes (alpine, hills, piedmont, coast) opens together (VIEW-079) | func: WDEF-019, GEN-177, VIEW-079 tier A (2026-11-28) | lane-days 1 -> ship keys and switch, park the bench | crusader | done 2026-11-29 | #1717, #1723 |
| E2 | [landform-erosion O1] Mountain input sanity (GEN-107, GEN-094/097, SPIKE-140) and the two-grid rivers ADR (0132) | P | on `spike/erosion-input-sanity` with `--rivers off`: smooth base against smooth base + 25-100 km belt modulation + strike stretch on M1, R1h, R3b, R3a, F1 (R1h also rivers on/off); `look-sheet --steps` per round; ADR 0132 proposed from the lead's brief, its claims checked on main | num: M1 5 km CV >= 0.30 (2026-11-28); num: M1 S0 basins <= 25.2 %, p95 <= 600 m (2026-11-29); num: 10 km relief within 10 % of main on R3a, R3b, F1, p95 >= 0.9x main on M1, R1h, R1h p50 >= 0.85x main (2026-11-29); look: sheets and flight, 2026-12-02 | rounds 3 (hard stop) -> promotion record of the best base, rivers off | explorer | look-pending | #1721, #1731 |
| E3 | [landform-erosion O1] Owner look (`quiet on`): sheets, flight, ADR 0132 | X | in 20 minutes: the step sheets and a flight over the 4 seed 14 regions (today against E2's candidate, rivers off, lakes on); the owner picks the base to freeze and accepts or returns ADR 0132 | look: 4-region flight, sheet and ADR, 2026-12-03 | look-unjudged 2026-12-03 -> keep-off, carry E4 | lead | look-pending | sheet |
| E4 | [landform-erosion O1] Promote the base and rivers off to main | X | an OpenSpec change and the accepted ADR 0132 make `--rivers off` the `bake-region` default (`--rivers on` kept) and land E3's base (`CLASS_SOURCE_VERSION`, `EROSION_VERSION` bumped, pins updated) | func: spec-lint, determinism on Windows and Linux (2026-11-28) | lane-days 1 -> carry to the next sprint | explorer | open | - |
| E5 | Epic checks (BUILD-079) and `docs/epics/landform-erosion.md` (ADR 0131) | X | `spec-lint` checks `docs/epics/*.md` (4 KB, header, outcome states, the `[<epic> O<n>]` to `in <M>` link both ways, no active epic without an open outcome, no closed epic outside the archive); `plan` lists epics; `archive-milestone` moves closed ones; the sprint skills updated | func: TEST-167 (2026-11-28) | lane-days 0.5 -> ship the spec-lint check | crusader | done 2026-11-29 | #1718 |
## Decisions (at most 3 open)
| # | Decision | Lead's recommendation | Default | By | State |
|---|---|---|---|---|---|
| D1 | E2's bars (CV, closed basins, 2 rounds) | accept as stop-at-good-enough bars | pauses E2 | 2026-11-29 | decided 2026-11-28: accepted (owner) |
| D2 | Promote E2's base and rivers off to main (E4) | the variant passing E2 and E3 | keep-off on main | 2026-12-03 | open |
## Changes
- 2026-11-28 | file | M-E1 -> S-Erosion-1 | owner
- 2026-11-28 | Status | draft -> active; D1 accepted | owner
- 2026-11-29 | E2 Park, Gate | rounds 3, hard stop; bars re-set | owner
## Close
- report: docs/milestones/S-Erosion-1-report.md; signed off: -
