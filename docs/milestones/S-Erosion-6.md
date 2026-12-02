# S-Erosion-6: close-range O3 upscaler shootout on main's bakes, and O7 and O5 on main
Status: active (owner, 2026-12-02)
Opened: 2026-12-02   Closes by: 2026-12-09   Owner look: 2026-12-08   R&D lane: explorer
Objective: at 400 m to 1 km slant range in the owner's flight, one runtime decode of main's stored `L` (102 m) shows no 102 m square gully steps, with no re-bake; and main ships tight LOD bounds (O7) and live lake shores (O5).
Out of scope:
- K5 and K7 solvers, any re-bake, a port of S-Erosion-5's rows;
- belt variance (O4), bowls and rim notches (O6), the store schema and planet bake (O8); rivers on.
## Exit items (at most 5)
| # | Item | Mode | Done when | Gate | Park | Lane | State | Result |
|---|---|---|---|---|---|---|---|---|
| E1 | [landform-erosion O3] Edge-directed read and coordinate warp | P | on `spike/o3-upscale`, behind a switch: GEN-188's monotone cubic replaced by an edge-directed (ICBI) read, plus a continuous `f64` curl-noise lookup warp of 35-70 m, 0 at ocean and lake masks, `change_bounds` widened by the warp radius (LOD-008) | func: D1 bars (2026-12-03); look: flight | rounds 2 -> park, keep today's | explorer | open | - |
| E2 | [landform-erosion O3] Learned directional read (RAISR) | P | on the same branch, behind a switch: 216 static 5 x 5 filters (24 angles x 3 strengths x 3 coherences) fitted offline by least squares on D2's DEMs degraded to 102 m, provenance recorded (CON-27), applied bit-exact on the CPU (CON-14) within exact sub-tile bounds | func: D1 bars; look: flight | rounds 2 -> park, keep today's | spikes | open | - |
| E3 | [landform-erosion O3] Conditioned procedural detail, and the shootout | P | on the same branch, behind a switch: `L` read through a 4-cell kernel (GEN-187's pin off) and GEN-109's band up to 450 m as slope- and curvature-conditioned downhill creases (0 on flat floors); look-compare and a spike viewer build of main, E1, E2, E3 and E2 + E3 at frame 24270 and one 400 m-1 km pose per bench region | func: D1 bars; look: flight at 400 m-1 km, never only overview stills | rounds 2 -> park, keep today's | explorer | open | - |
| E4 | [landform-erosion O7] Tight LOD height bounds | X | an OpenSpec change on main: bounds no longer the sum of independent `B`, `L` and pin intervals; tier A containment and tightness tests | func: containment on every bench tile, tightness against today's (value from the baseline read, 2026-12-03); look: no unedited held-back tile on the 4-region flight | lane-days 3 -> carried | spikes | open | - |
| E5 | [landform-erosion O5] Live-editable lake shores | X | an OpenSpec change on main: REND-065's wet mask out to each lake's bowl (its label, to the spill rim) and shore wake-up on live edits; tier A and tier C (`gpu_water`) tests: a dug bay floods, a raised island dries | func: the tests, TEST-183 rims reported; look: flight | lane-days 3 -> carried | crusader | open | - |
## Decisions (at most 3 open)
| # | Decision | Lead's recommendation | Default | By | State |
|---|---|---|---|---|---|
| D1 | E1-E3's bars before any row | determinism (CON-14, two thread counts); seams no worse than main across tiles and a face edge; LOD-008 containment; 0 change at water masks; lake rims (TEST-183) no worse than main; decode time reported | pauses E1-E3 | 2026-12-03 | open |
| D2 | E2's training DEMs | USGS 3DEP 1 m lidar resampled to 6 m on a few mountain tiles (GLO-30 is 30 m: no truth below 30 m); download needs the owner's yes | pauses E2 | 2026-12-03 | decided 2026-12-03 (owner): 3DEP 1 m, `dem/3dep-1m/` |
| D3 | O3's next step if no upscaler wins the flight | decide at the close from the flight's findings | O3 stays open | 2026-12-09 | open |
## Changes
- 2026-12-02 | Status | draft -> active | owner
- 2026-12-02 | D3 | close O3 on a loss -> O3 stays open | owner
- 2026-12-03 | D2 | open -> 3DEP 1 m download (public domain) | owner (in chat)
## Close
- report: docs/milestones/S-Erosion-6-report.md; signed off: -
