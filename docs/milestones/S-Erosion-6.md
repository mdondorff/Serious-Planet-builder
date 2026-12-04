# S-Erosion-6: close-range O3 upscaler shootout on main's bakes, and O7 and O5 on main
Status: closed (owner, 2026-12-04)
Opened: 2026-12-02   Closes by: 2026-12-09   Owner look: 2026-12-08   R&D lane: explorer
Objective: at 400 m-1 km slant range in the owner's flight, a runtime decode of main's stored `L` (no re-bake) shows no 102 m square gully steps; main ships O7 and O5.
Out of scope:
- K5 and K7 solvers, any re-bake, a port of S-Erosion-5's rows;
- belt variance (O4), bowls and rim notches (O6), the store schema and planet bake (O8); rivers on.
## Exit items (at most 5)
| # | Item | Mode | Done when | Gate | Park | Lane | State | Result |
|---|---|---|---|---|---|---|---|---|
| E1 | [landform-erosion O3] Edge-directed read and coordinate warp | P | on `spike/o3-upscale`, behind a switch: GEN-188's monotone cubic replaced by an edge-directed (ICBI) read, plus a continuous `f64` curl-noise lookup warp of 35-70 m, held at water per D1 bar 4, `change_bounds` widened by the warp radius (LOD-008) | func: `S-Erosion-6/D1-bars.md` 1, 3; num: 2, 4, 6 (2026-12-02); look: flight | rounds 2 -> park, keep today's | explorer | parked E1-record.md | 2 rounds; ledges |
| E2 | [landform-erosion O3] Learned directional read (RAISR) | P | on the same branch, behind a switch: 216 static 5 x 5 filters (24 angles x 3 strengths x 3 coherences) fitted offline by least squares on 3DEP at 6 m degraded to 102 m with D8-step quantisation, 4 sub-pixel phases (D1-bars.md), provenance recorded (CON-27), applied bit-exact on the CPU (CON-14) within exact sub-tile bounds | func: D1 1, 3; num: D1 2, 4, 6; look: flight | rounds 2 -> park, keep today's | spikes | parked E2-record.md | bar 7 up |
| E3 | [landform-erosion O3] Conditioned procedural detail, and the shootout | P | on the same branch, behind a switch: `L` read through a 4-cell kernel (GEN-187's pin off) and GEN-109's band up to 450 m as slope- and curvature-conditioned downhill creases (0 on flat floors), both held at water per D1 bar 4; look-compare and a spike viewer build of main, E1, E2, E3 and E2 + E3 at D1's poses | func: D1 1, 3; num: D1 2, 4, 6; look: flight | rounds 2 -> park, keep today's | explorer | promoted E3-record.md | e3p (owner) |
| E4 | [landform-erosion O7] Tight LOD height bounds | X | an OpenSpec change on main: bounds no longer the sum of independent `B`, `L` and pin intervals; tier A containment and tightness tests | func: containment on every bench tile, tightness against today's (value from the baseline read, 2026-12-03); look: no unedited held-back tile on the 4-region flight | lane-days 3 -> carried | spikes | done 2026-12-04 | #1803, #1817 |
| E5 | [landform-erosion O5] Live-editable lake shores | X | an OpenSpec change on main: REND-065's wet mask out to each lake's bowl (its label, to the spill rim; dry shore with `B + L >= level` diggable) and shore wake-up on live edits; tier A and tier C (`gpu_water`) tests: a dug bay floods, a raised island dries | func: the tests, TEST-183 rims reported; look: flight | lane-days 3 -> carried | crusader | carried S-Erosion-7 | #1808; #1818 |
## Decisions (at most 3 open)
| # | Decision | Lead's recommendation | Default | By | State |
|---|---|---|---|---|---|
| D1 | E1-E3's bars before any row | six sanity bars and the look | pauses E1-E3 | 2026-12-03 | decided 2026-12-02 (owner): `S-Erosion-6/D1-bars.md` |
| D2 | E2's training DEMs | USGS 3DEP 1 m lidar at 6 m (GLO-30 is 30 m) | pauses E2 | 2026-12-03 | 3DEP 1 m (owner, 12-02) |
| D3 | O3's next step if no upscaler wins | at the close | O3 stays open | 2026-12-09 | C+ (owner, 12-03) |
## Changes
- 2026-12-02 | Status | draft -> active | owner
- 2026-12-02 | D3 | -> O3 stays open | owner
- 2026-12-02 | D2 | -> 3DEP 1 m | owner (in chat)
- 2026-12-02 | D1; E1, E2, E3 Gate | -> D1-bars.md | owner
- 2026-12-02 | E2 Done when | + D8-step degradation | owner (in chat)
- 2026-12-02 | E5 Done when | + dry margin | owner (in chat)
- 2026-12-02 | E1, E2, E3 Gate | num 5 -> 6 | owner (D1)
- 2026-12-02 | E1, E3 Done when | -> bar 4 | owner (D1)
- 2026-12-03 | D3 | -> C+ | owner
## Side track
Stage versions: BAKE_KERNEL_VERSION, PASS2_KERNEL_VERSION, EROSION_VERSION, EROSION_C1_VERSION, READER_C1_VERSION, GLOBAL_VERSION, CLASS_SOURCE_VERSION, H1_HYDRO_VERSION, LAKES_VERSION
Sprint views: none

| # | Item | Source | Affects the sprint's work | State |
|---|---|---|---|---|
| S1 | look-compare prints each variant's name and `--what` on its stills (crusader) | owner, 2026-12-03 | no, because it adds one printed line to stills and changes no stage, manifest or golden | done 2026-12-03 (#1809) |
| S2 | viewer debug overlay: the variant label, build commit and branch, fps and the title's status in a small overlay outside the editor, on by default, in F9 stills (a clean scene PNG kept) and in F9 bundles (crusader) | owner, 2026-12-03 | no, because it changes the viewer's panels only; no stage, manifest or golden of a sprint view | done 2026-12-04 (#1816) |

## Close
- report: docs/milestones/S-Erosion-6-report.md; signed off: owner, 2026-12-04
