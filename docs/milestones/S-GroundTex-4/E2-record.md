# S-GroundTex-4 E2 record: terrain overdraw (promoted)
Row: E2 [ground-textures O3], mode P, lane explorer (orders #235, #238)
Final state: promoted (owner, 2026-12-10, `decision: promote E2`): REND-089 and TEST-230 in change `terrain-front-to-back`
Research package: `spikes/terrain-overdraw/results/results.md` (SPIKE-162; on main), code on `spike/terrain-overdraw` 6176171a3
## Criteria (the sprint's gate, set at the sprint's opening, 2026-12-09, before the code)
| Criterion | Class | Value and date set | Result | Verdict |
|---|---|---|---|---|
| G1 depth complexity | num | reported per pose, mean and p95 (2026-12-09) | tile order shaded 1.33-2.53 (p95 3-8), over 1.5 at 6 of 13 poses; rasterized 3.2-5.4 (WARP, 2560 x 1440) | reported |
| G2 cost | num | at alpine-30m terrain_no_material >= 20 % below 3.32 ms, or shaded >= 30 % fewer with the pass faster (2026-12-09) | front-to-back: 3.33 -> 2.21 ms (-34 %); shaded 2.53 -> 1.03 (-59 %), the pass 6.41 -> 3.69 ms (RTX, the lead's window, 2026-12-10) | pass |
| G3 picture | num | stills bit-equal (2026-12-09) | 13 of 13 byte-equal on WARP and on the RTX (2026-12-10) | pass |
| Draw runs (owner's note) | num | report the runs per view in both orders on a fragmented pool (2026-12-10) | ungrouped: 2 runs became up to 191 (128-slot blocks); grouped by class and block: the tile order's runs in both orders, shaded 1.004-1.082 (scripted views, WARP) | grouped |
## Owner's decision
- `decision: promote E2` (owner, 2026-12-10), with two notes: a deterministic tie-break (equal distances by TileId ascending, in REND-089 and tested), and the run count on a fragmented multi-block pool (answered by the grouping above).
## Promoted as
- REND-089 (renderer): the plan draws its terrain nodes nearest first by the selection's distance to each node's volume, equal distances by TileId; the cover by the same key; ordering 4,096 nodes at most 0.25 ms.
- REND-015 amended: the pass's draws grouped by class and block, REND-089's order within each; one multi-draw per class and block.
- TEST-230: the WARP oracle with the depth complexity counter at the scripted views (at most 1.10 shaded fragments a pixel, the tile order's bytes and fragments), the counter's oracles, the tier-B order and sort-time tests.
- Streaming unchanged: the draw wants keep the tile order (STRM-017); nearest-first streaming is a separate decision.
## What stays on the tag
- `spike/terrain-overdraw` 6176171a3: the switches `PLANET_SPIKE_FRONT_TO_BACK`, `PLANET_DEPTH_COMPLEXITY` and `PLANET_SPIKE_DRAWS` in the stills, and the WARP and RTX logs' commands.
- Not built: a depth pre-pass (the sort alone reached about 1 shaded fragment a pixel); the bench-pose oracle through an app seam (the scripted views stand for it in TEST-230).
