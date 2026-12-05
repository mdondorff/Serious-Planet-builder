Opened: 2026-12-04
Exit: S-Erosion-7 E4 (attribution before the fix, then the owner's flight findings; id SPIKE-152 from the lead)
Question: Which stage of the pipeline makes TEST-183's 977 rim cells under their lake's level on the four-region bench, and what are the ledges (frame-1675), the sand plain with a straight water edge (frames 42880 / 43019) and the green/sand/water blocks (frame-55698) the owner saw flying the E4 bench?
Hypothesis: the rim cells come from K7's carve after the lake table was made; the owner's pictures trace to E4's rim floors or to the renderer.
Constraints: the S-Erosion-6 four-region bench (rivers off, seed 14), read only; one heavy job at a time; no fix before the lead and the owner have seen the attribution.
Out of scope: the fix (GEN-206, #1823 and #1832 through OpenSpec changes); the renderer's shore blocks (crusader's, #1818).
Evaluation (quantitative): per rim cell under the level, the first stage at which it is already under (K5, the H1 -> L resampling, K7); per window cell the stored ground before and after, with the floors off and on; wet, bowl and flat-dry cell counts and the alignment of their outlines to the 8-cell (814 m) H1 grid.
Evaluation (visual): the owner's frames 1675, 42880, 43019 and 55698 replayed on the pre-E4 and the E4 binaries through `cargo xtask look-compare`, the maps below.
Falsifier: the rim cells spread evenly over the stages with no dominant one; or the E4 code with its floors off differs from the pre-E4 bench.
Code location: branches `spike/e4-rim-attrib` (`rim_attrib`) and `spike/belt-spine` (`frame_map`, `cell_axes`, the floors-off switch `PLANET_SPIKE_NO_FLOORS` in `region_bake.rs`); throwaway, never merged.
Finding: (day 1) of 977 rim cells under the level 645 (66 %) come from K7's carve after `lakes_from_hydro`, 186 (19 %) from the H1 -> L resampling and 146 (15 %) from K5's fill and breach (`attribution.md`). (The flight) frame-1675's thin straight ledges, up to 53 m high along the H1-shaped bowl outline, were GEN-206 version 1's freeze of floored cells at their start surface where the floor did not bind (97 % of the cells lifted over 5 m stood over 1 m above their level; the E4 code with its floors off is bit-equal in L to the pre-E4 bench); fixed by #1832 (59 cells lifted, max 15.00 m, in that window). Frames 42880 / 43019: the ground and masks at the camera are identical before and after E4 (the picture changes in the renderer, #1817 to #1823 and E3 not at fault); frame-55698's blocks are not E4's data (crusader's bisect: #1818).
Decision: continue: the attributed defects were fixed through OpenSpec changes (#1823, #1832); nothing further from this exploration.

# SPIKE-152: rim cells and the owner's E4 flight findings, attributed

## Day 1: where the rim cells under the level come from
See `attribution.md` (tool `rim_attrib` on `spike/e4-rim-attrib`; raw numbers in `raw/rim-attrib.txt`, `raw/rims-baseline.txt`): K7's carve after `lakes_from_hydro` 645 cells (66 %), the H1 -> L resampling 186 (19 %), K5's fill and breach 146 (15 %).

## The owner's flight findings: frame-1675, frames 42880 / 43019, frame-55698 (spikes lane, 2026-12-04; the lead's 20:07 order)
Binaries: pre-E4 `planet_main_02ac58568.exe` on `sprints/S-Erosion-6-main` (alpine commit baked before E4), E4 + E3 `planet_main_c94243f7d.exe` on `sprints/S-Erosion-7-main`. Poses: the last sample of each frame's path file, converted (`tmp/s7-e4/f1675/poses-*.toml`). No fix is proposed here.

## Files
| File | What |
|---|---|
| `images/sheet-f1675-preE4-vs-E4.jpg`, `sheet-f42880-...`, `sheet-f43019-...` | pre-E4 | E4 | diff, 2560 x 1440, the owner's poses |
| `images/maps-after.jpg` | frame-1675 window after E4: wet (blue), flat-dry (magenta), the dry bowl 0.25-0.5 m above its level (orange), the bowl (cyan) |
| `images/maps-diff.jpg` | L(after) - L(before); the levee cells (red), lifted outside bowls (orange), lowered (light blue); wet gained / lost |
| `stats.txt`, `stats-w1-split.txt` | the numbers below |
| `images/w3-after.jpg`, `images/f55698-outline-overlay.jpg` | the frame-55698 window and an approximate projection of the cells into the frame |

## Frame-1675 (the alpine lake, 12 km up)
- Data: all of the L change is the rim floors. The E4 code with the floors switched off (spike env `PLANET_SPIKE_NO_FLOORS`, bake `tmp/s7-e4/f1675/nofloor`, commit 2f34c1ef0103a9c5) is bit-equal in L to the pre-E4 bench: 0 cells differ by more than 0.25 m. With the floors: 2,463 of the 2.36 M cells of the window change by more than 0.25 m (1,997 up, 466 down).
- Lifted cells (1,997): 1,846 in the dry bowl (the commit labels the floored shore as bowl), 93 wet, 58 outside every bowl (a one-cell-wide straight column at the lake's east edge, up to 3.25 m: floored rim cells without a bowl label). Median lift 2.25 m, p90 10.75, p99 36.8, max 53.0 m (475 cells over 5 m, 104 over 15 m, 28 over 30 m).
- 97 % of the cells lifted by more than 5 m stood more than 1 m above their lake's level before: the floor does not bind there. The largest (53.0 m) has level 5.00 m, ground 55.96 m before, 108.96 m after. This fits the numerics note (floored cells are frozen whether or not the floor binds): the cell keeps its start surface and K7's carve does not lower it, so a one- to three-cell band stands up to 53 m above its carved neighbours. That band is the thin straight ledge around the lake in the E4 still and absent in the pre-E4 still.
- The band follows the bowl's outline, which is H1-shaped: 69 % (x) and 80 % (y) of the bowl outline's steps lie on 8-cell (814 m) edges; the wet outline does not (23 % and 15 %). Hence the stair-stepped straight ledges.
- Per block of the order: levee = the red band (1,746 cells lifted by more than 0.25 m in the 260-cell crop); floored rim outside the bowl = the 58 cells (the vertical straight cut at the lake's right edge); flat bowl: 78 cells within 0.25 m of the level after E4 against 87 with the floors off and 89 before (not E4's); the lighter flat patches right of the lake are in the pre-E4 still too (older; colour, not flat-dry cells).
- Wet mask (GEN-167): 5,793 -> 5,819 wet cells (42 gained, 16 lost, mostly at the rim); dry bowl cells under the level 30 -> 0.

## Frames 42880 / 43019 (camera 2.6 m and 1.25 m up, the flat dry bowl of pose 2)
- At the camera the data are identical before and after E4: ground 6.17 m, the lake's level 5.01 m, a dry bowl cell, the nearest wet cell 100 m away. Within 3 km: 1,000 wet cells, 880 dry bowl cells, of them 23 flat-dry (|z - level| <= 0.25 m), 64 in the floored band (0.25-0.5 m above, 22 before), 103 at 0.5-2 m, 690 over 2 m above the level: the data hold no flat plain. L differs by more than 0.25 m on 257 of 3,600 cells there (the floors).
- The pictures differ a lot (pre-E4: water all round the camera; E4: a dry sand plain, water ending in a straight diagonal line) while the ground and the masks at the camera do not. So that change is the renderer between the two binaries (#1817..#1823 and E3), not the data E4 writes. I did not measure whether the diagonal edge is a mesh or node edge; crusader has the view-dependent water cases.

## Frame-55698 (green land, sand and water cut in blocks)
- Not E4's data: crusader's bisect panel (`look-S-Erosion-7-e3-shore/regress/cmp-55698-bisect.png`) shows the cuts at d5492373c (#1818) on the pre-E4 bench, clean at 3c70983f1 (#1817).
- My measure: the straight edges in the frame are about 360 m along a face-grid axis (a flat-plane estimate from the pose), not 814 m; E4's dry-bowl outline is 75-76 % on 814 m edges, its wet outline 16-18 %. Overlay: `images/f55698-outline-overlay.jpg` (approximate).

## E3 check (renderer only, expected no part)
- E4 without E3 (`planet_main_0e5dd7faf.exe`) against E4 + E3 (`planet_main_c94243f7d.exe`), the same S-Erosion-7 alpine commit, frame-1675 and frame-42880 poses (`images/sheet-f1675-E4only-vs-E4E3.jpg`, `images/sheet-f42880-E4only-vs-E4E3.jpg`): 0.16 % of pixels differ by more than 8 counts at both poses (mean 0.24 and 0.25), and the diff panels show only the label text. The ledges, the lake shape and the sand plain with its diagonal edge are in both: E3 plays no part in these findings.

## After the fix (2026-12-05, #1832, squash 554944c1c)
- Bench re-baked from the clean main 554944c1c build (alpine 21dcd012c437c041, hills afb511935e397f06, piedmont f2d74496c9227832, coast 6940fcde02e29593); `planet_main_554944c1c.exe` opens all four regions in a real window (2.7-3.6 s, no `stale`).
- Frame-1675 window against the pre-E4 bake: 59 cells change by more than 0.25 m (version 1: 2,463), all upward, median lift 3.25 m (1.50 m), max 15.00 m (53.0 m); the 6 cells over 5 m stood under their level before. The same code with the floors off equals the pre-E4 bench in L, bit for bit (`stats-w1-fix.txt`).
- `images/sheet-f1675-preE4-vs-fixed.jpg` (pre-E4 02ac58568 | fixed 554944c1c | diff, 2560 x 1440, the owner's pose). My reading, not measured: the thin straight ledges of the E4 still (`images/sheet-f1675-preE4-vs-E4.jpg`) around the lake are gone; the diff panel shows the lake's water tint and the small left pools, which differ between the two binaries (renderer changes between 02ac58568 and 554944c1c), and no line work on the slopes.

## Visuals
No render is needed for day 1. The flight findings use the images in `images/` (JPG, 2560 x 1440 stills and cell maps; the scripts in `raw/`): `sheet-f1675-preE4-vs-E4.jpg` (the ledges), `sheet-f1675-preE4-vs-fixed.jpg` (after #1832), `maps-after.jpg` and `maps-diff.jpg` (the window's cells and the lift), `sheet-f42880-preE4-vs-E4.jpg` and `sheet-f43019-preE4-vs-E4.jpg` (the lakeshore), `sheet-f*-E4only-vs-E4E3.jpg` (E3 plays no part), `w3-after.jpg` and `f55698-outline-overlay.jpg` (the frame-55698 window).
