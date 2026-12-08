# S-GroundTex-2: the LOD seam fixed at its source, inputs at fixed scales
Status: draft (lead, 2026-12-08)
Opened: 2026-12-08   Closes by: 2026-12-15   Owner look: 2026-12-14   R&D lane: spikes
Objective: on the bench and the four regions no level boundary shows a normal seam over the interior floor, the climate and fine channels read at fixed scales, and a look edit reloads without a bake.
Out of scope:
- O3 code and the surface-material table; the O4 spike; rocks and plants;
- landform-erosion O8; layer 1's cost and the alpine fragment count (tracked).
## Exit items (at most 5)
| # | Item | Mode | Done when | Gate | Park | Lane | State | Result |
|---|---|---|---|---|---|---|---|---|
| E1 | [ground-textures O2] Normal options | R | SPIKE-157's three options (parent-stencil set, fixed-scale product, shader-derived) on the CPU twin and the bench's four regions; per option the slot bytes, reads per fragment, golden changes | num: boundary pairs over 2/255 per level pair per option; num: bytes per tile, reads per fragment | lane-days 2 -> park, record | spikes | open | - |
| E2 | [ground-textures O2] LOD-stable normals | X | D1's option built; TEST-213's rough-ramp bar flipped to the interior floor | num: boundary pairs over 2/255 at or under the interior floor at every level pair, rough ramp and four regions; look: bench sheet and a flight | lane-days 3 -> carried | explorer after D1 | open | - |
| E3 | [ground-textures O2] Climate at sea level | X | the 9 x 9 block stores T0 (CLIMATE_VERSION), the fragment applies the climate's own lapse rate with its height; the CPU query uses the same constant | num: iso-line shift per level pair under 5 m on `lod-step` with a 100-300 m knee and the alpine bench (tier A); num: CPU and shader agree within the spec's bound | lane-days 2 -> carried | crusader | open | - |
| E4 | [ground-textures O2] Fine-channel atlas | X | one Rgba8Unorm atlas (deposit, fill, erosion depth) for levels 11-13, slot word in the per-node aux buffer; handovers inside the morph band | num: atlas read equals the plane's read at cell centres; num: step at the 10/11 and 13/14 handovers within the bound set before the test; num: fill cost per frame (CPU, upload, GPU) | lane-days 3 -> carried | crusader after E3 | open | - |
| E5 | [ground-textures O1] Look reload | X | a look edit reloads the bench in the editor (LOOK-004), no bake, no store change | func: edit to new frame under 1 s; num: reloaded frame equals a fresh start (tier B) | lane-days 1 -> carried | explorer | open | - |
## Decisions (at most 3 open)
| # | Decision | Lead's recommendation | Default | By | State |
|---|---|---|---|---|---|
| D1 | E2's normal option (option 1 grows GEN-025's slot: a format) | from E1's package | pauses E2 | 2026-12-10 | open |
| D2 | The ground-class ADR, after S1's challenge | accept with the challenge's fixes | pauses O3's spec delta | 2026-12-12 | open |
| D3 | E4's fill share inside the 2.0 ms ground share | 0.2 ms median | keep today's: no separate share | 2026-12-12 | open |
## Side track (at most 3 open; outside the 4 KB)
Stage versions: none
Sprint views: none
| # | Item | Source | Affects the sprint's work | State |
|---|---|---|---|---|
| S1 | `/challenge-adr` (Opus) on the ground-class ADR draft (lead) | S-GroundTex-1 S2 | no, because a review only | open |
| S2 | the docs-only CI path runs `repocheck` (BUILD-089) | S-GroundTex-1 report | no, because CI only | open |
## Changes
## Close
