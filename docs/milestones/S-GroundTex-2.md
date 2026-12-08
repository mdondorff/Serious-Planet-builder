# S-GroundTex-2: the LOD seam fixed at its source, inputs at fixed scales
Status: active (owner, 2026-12-08)
Opened: 2026-12-08   Closes by: 2026-12-15   Owner look: 2026-12-15   R&D lane: spikes
Objective: on the bench and the four regions no level boundary shows a normal seam over the interior floor, the climate and fine channels read at fixed scales, and a look edit reloads without a bake.
Out of scope:
- O3 code; the O4 spike; rocks and plants; the atlas fill's cost share (a window, next sprint);
- landform-erosion O8; layer 1's cost and the alpine fragment count (tracked).
## Exit items (at most 5)
| # | Item | Mode | Done when | Gate | Park | Lane | State | Result |
|---|---|---|---|---|---|---|---|---|
| E1 | [ground-textures O2] Normal options | R | SPIKE-157's options 1 (parent-stencil set) and 3 (shader-derived) on the CPU twin; option 2 costed only; per-level normals checked on the bench's alpine spectrum; slot bytes and reads per fragment | num: boundary pairs over 2/255 per level pair per option; num: bytes per tile, reads per fragment | lane-days 2 -> park, record | spikes | open | - |
| E2 | [ground-textures O2] LOD-stable normals | X | D1's option; TEST-213 amended with the seam statistic as a tier-C test; a compute-entry oracle for the morph blend; the material slope reads the same normal | num: boundary pairs over 2/255 at or under the interior floor at every level pair, rough ramp and four regions; look: bench sheet and a flight | lane-days 3 -> carried | explorer after D1 | open | - |
| E3 | [ground-textures O2] Climate at sea level | X | a `lod-step` knee fixture (lapse knee 100-300 m); the 9 x 9 block stores T0, the fragment applies the climate's own lapse rate with its height; the CPU query uses the same constant | num: iso-line shift per level pair under 5 m on the knee fixture (tier A); num: CPU and shader T within 0.01 K (compute-entry) | lane-days 2 -> carried | crusader | open | - |
| E4 | [ground-textures O2] Fine-channel atlas | X | one Rgba8Unorm atlas (deposit, fill, CPU erosion depth) for levels 11-13, slot word in the per-node aux buffer; a compute-entry oracle of the read; box-averaged block at <= 10 under a version bump | num: atlas read equals the plane's read at cell centres; num: deposit step at the 10/11 and 13/14 handovers under 0.15 of the plane's p5-p95 spread, inside the morph band | lane-days 3 -> carried | crusader after E3 | open | - |
| E5 | [ground-textures O1] Look reload | X | a new LOOK requirement (text before code): a look edit reloads the bench in the editor, no bake, no store change | func: edit to new frame under 1 s on the RTX; num: reloaded frame equals a fresh start (tier B) | lane-days 1 -> carried | explorer | open | - |
## Decisions (at most 3 open)
| # | Decision | Lead's recommendation | Default | By | State |
|---|---|---|---|---|---|
| D1 | E2's normal option (option 1 grows GEN-025's slot: a format) | option 3 if its reads fit the 2.0 ms ground share, else option 1 | pauses E2 | 2026-12-10 | open |
## Side track (at most 3 open; outside the 4 KB)
Stage versions: CLIMATE_VERSION (E3), CHANNEL_BLOCK_VERSION (E4), MESH_VERSION (E2 if option 1)
Sprint views: rough-ramp lit goldens, lit region views (E2)
| # | Item | Source | Affects the sprint's work | State |
|---|---|---|---|---|
| S1 | `/challenge-adr` (Opus) on the ground-class ADR draft; its acceptance goes to the next sprint (lead) | S-GroundTex-1 S2 | no, because a review only | open |
| S2 | the docs-only CI path runs `repocheck` (BUILD-089) | S-GroundTex-1 report | no, because CI only | open |
## Changes
- 2026-12-08 | Status | draft -> active (Fable's two reviews applied) | owner
- 2026-12-08 | E1 | Fable review | lead
- 2026-12-08 | E2 | Fable review | lead
- 2026-12-08 | E3 | Fable review | lead
- 2026-12-08 | E4 | Fable review | lead
- 2026-12-08 | E5 | Fable review | lead
- 2026-12-08 | D2, D3 | dropped: D2 to S1, D3's cost out of scope | lead
## Close
