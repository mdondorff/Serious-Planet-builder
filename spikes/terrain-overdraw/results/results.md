# SPIKE-162 results: terrain overdraw (S-GroundTex-4 E2, ground-textures O3)

Opened: 2026-12-09
Exit: S-GroundTex-4 E2 (mode P; the lead's order #235, 2026-12-09); park after 2 lane-days with this record.
Finding: the plan's tile order draws a face's coarse levels before its fine ones, so the terrain pass shades 1.33 to 2.53 fragments a covered pixel at the 13 baseline poses (over 1.5 at 6); drawn nearest first it shades 1.01 to 1.03 with all 13 stills byte-equal on WARP and the RTX, and alpine-30m's pass without the material falls 3.33 -> 2.21 ms (-34 %, G2's bar -20 %).
Question: how many fragments per pixel does the lit terrain pass shade at the 13 baseline poses, and if more than 1.5 anywhere, does a front-to-back block order (in the frame's plan, CON-03) or a depth pre-pass cut the pass's cost without changing the picture?
Hypothesis: the terrain pass shades several fragments per pixel because the plan draws its nodes in tile order (coarse before fine within a face: back to front), so early depth rejects little; ordering the draws front to back leaves about one shaded fragment per pixel and cuts the pass's time where it is fragment-bound, without changing a pixel.
Constraints: spike code on `spike/terrain-overdraw` (never merged); the order lives in the frame's plan (CON-03), behind a switch, default unchanged; counts on WARP (counting is not timing), times only in an RTX window the lead grants; the 13 baseline poses at 1440p (stills at 2560 x 1440).
Out of scope: the material function and M2 themselves (E1, E3); water, sky and the shadow passes; changing the default draw path on main (spike branches never merge).
Evaluation (quantitative): the sprint's gate, set before the code: G1, G2 and G3 below.
Evaluation (visual): none beyond G3 (the stills byte-equal between the orders); no sheet, since the picture is not to change.
Falsifier: the shaded count at most 1.5 at every pose (nothing to cut), or front-to-back leaving the shaded count or the terrain pass's time at alpine-30m-midday within the bars' margins (G2), or any still differing (G3).
Code location: branch `spike/terrain-overdraw` (throwaway): `crates/render/src/overdraw.rs`, `crates/render/tests/gpu_overdraw.rs`, `crates/frame/src/terrain.rs` (`plan_terrain_keyed`), `crates/app/src/stills.rs` (the prints).
Header fields (2026-12-10): Hypothesis to Code location were added for BUILD-076 after the first runs; they restate the order and the bars set before the code.

## Definitions (before the code)
| Term | Definition |
|---|---|
| poses | the 13 of `docs/tools/poses/ground-baseline/` (alpine 3, hills 3, piedmont 3, coast 4) on `worlds/s9-bench-c1`, seed 14, rivers off, 1440p |
| rasterized count | per pixel, the terrain fragments the rasterizer produces for the frame's terrain draws, depth test off (the geometry's depth complexity; an upper bound) |
| shaded count | per pixel, the terrain fragments that pass the pass's own depth test in the plan's draw order (what early depth leaves to the fragment stage on the pipelines without `discard`) |
| covered pixel | a pixel with a rasterized count of at least 1 |
| depth complexity of a pose | the mean and the p95 of the shaded count over the covered pixels; the rasterized count's mean and p95 beside it |
| counter view | the terrain pass's own draws (vertex stage, node order, depth state and clear) with a fragment stage that adds 1 into an R16Float target by additive blending; read back after the frame (measurement only, behind a switch) |

## Bars (the sprint's gate; set before the code)
| # | Bar |
|---|---|
| G1 | the depth complexity (shaded and rasterized, mean and p95) reported at every pose |
| G2 | only if a pose's shaded mean exceeds 1.5: at alpine-30m-midday the terrain pass without the material at least 20 % below main's 3.32 ms (E3's cmp-main), or the shaded fragments at least 30 % fewer with the whole terrain pass faster |
| G3 | the picture bit-equal to main's at every pose (the counter view and any order change alter no pixel of the normal frame) |

## Oracles (before the code; O1 and O2 revised before the first run, 2026-12-09: a flat tile cannot hold "exactly 1" because the skirts add fragments along its edges)
| # | Oracle | Tier |
|---|---|---|
| O1 | at every pixel the shaded count is at most the rasterized one, and at least 1 where the pixel is covered | C (WARP) |
| O2 | every node drawn twice in a row: the rasterized count exactly doubles, the shaded count is exactly unchanged (the second copy fails the reversed-Z `Greater` test at its own depth: the counter applies the pass's depth test) | C (WARP) |
| O3 | the frame with the switch off is byte-equal to the frame without the counter code (G3 for the counter itself) | C (WARP and RTX) |
| O4 | any order change: the frame byte-equal to main's at the 13 poses (G3) | C (RTX), WARP where the store allows |

Status: open (2026-12-10: G1, G2 and G3 met, G3 on WARP and the RTX; the owner's decision is promote; `Decision:`, `Research-Review:` and the closed status follow the research-review)

## Results (WARP, 2560 x 1440, `test-render --scene capture-stills` with `PLANET_DEPTH_COMPLEXITY=1`; `raw/depth-complexity-warp.txt`)
Today's draw order is the selection's `TileId` order: within a face the coarse levels draw before the fine ones, roughly back to front. Front-to-back (`PLANET_SPIKE_FRONT_TO_BACK=1`) orders the plan's nodes by the selection's distance to their bounds, nearest first (in `planet_frame`, CON-03). The counts are fragments per covered pixel: shaded (with the pass's depth test) and rasterized (without it).
| pose | nodes | shaded mean / p95, today | shaded mean / p95, front-to-back | change | rasterized mean / p95 (both) |
|---|---|---|---|---|---|
| alpine-300m-midday | 2082 | 1.72 / 5 | 1.01 / 1 | -41 % | 4.09 / 16 |
| alpine-300m-sunset | 2082 | 1.72 / 5 | 1.01 / 1 | -41 % | 4.09 / 16 |
| alpine-30m-midday | 2959 | 2.53 / 7 | 1.03 / 1 | -59 % | 5.37 / 20 |
| hills-300m-midday | 1706 | 1.38 / 3 | 1.01 / 1 | -27 % | 3.48 / 13 |
| hills-300m-sunset | 1706 | 1.38 / 3 | 1.01 / 1 | -27 % | 3.48 / 13 |
| hills-30m-midday | 2184 | 1.56 / 4 | 1.01 / 1 | -35 % | 4.89 / 21 |
| piedmont-300m-midday | 1564 | 1.39 / 4 | 1.01 / 1 | -28 % | 3.51 / 14 |
| piedmont-300m-sunset | 1564 | 1.39 / 4 | 1.01 / 1 | -28 % | 3.51 / 14 |
| piedmont-30m-midday | 2026 | 1.62 / 4 | 1.01 / 1 | -38 % | 4.46 / 18 |
| coast-300m-midday | 1470 | 1.33 / 3 | 1.01 / 1 | -24 % | 3.24 / 13 |
| coast-300m-sunset | 1470 | 1.33 / 3 | 1.01 / 1 | -24 % | 3.24 / 13 |
| coast-30m-midday | 1862 | 1.47 / 4 | 1.01 / 1 | -32 % | 4.46 / 17 |
| coast-300m-west | 1451 | 2.14 / 8 | 1.01 / 1 | -53 % | 3.23 / 14 |

| Bar | Result |
|---|---|
| G1 | reported at all 13 poses; today's order exceeds 1.5 at 6 (alpine-300m twice, alpine-30m, hills-30m, piedmont-30m, coast-300m-west); front-to-back at none (at most 1.03) |
| G2 | the shaded count at alpine-30m-midday is 59 % lower; the times are in the section G2 below |
| G3 | all 13 stills byte-equal between today's order and front-to-back on WARP (`raw/warp-completeness.md`) and on the RTX (`raw/stills-rtx.txt`, 2026-12-10); the counter itself leaves the frame byte-equal (O3) |

Readings (mine, not measured): the rasterized count (3.2 to 5.4) is the skirts and the LOD tiles' overlap and does not change with the order; the shaded count falls to about 1.0 because near tiles now write depth before the far, coarse ones. The cost on the RTX depends on how many of today's extra fragments the hardware's coarse depth test already rejects, and on the extra draw calls: front-to-back breaks the indirect path's runs of one block (the counter view and the stills draw per node). The counts leave out the 2 x 2 quads' helper lanes.

## G2: the terrain pass on the RTX (2026-12-10 09:03-09:37, the lead's window; `perf stream ground-baseline`, 1440p, readiness gate ok on all 8 runs; medians of three round medians; `raw/terrain-pass-rtx.txt`, logs in `lanes/digest/sprints/S-GroundTex-4/e2-overdraw/`)
Each region ran today's order, then front-to-back, back to back. `material_map` is terrain minus terrain_no_material.
| pose | terrain_no_material ms, today -> front-to-back | terrain ms | material_map ms | encoded draws, today / front-to-back |
|---|---|---|---|---|
| alpine-300m-midday | 2.46 -> 1.92 (-22 %) | 4.48 -> 3.29 (-26 %) | 2.03 -> 1.38 | 1 / 1 |
| alpine-300m-sunset | 2.48 -> 1.98 (-20 %) | 4.69 -> 3.48 (-26 %) | 2.21 -> 1.50 | 1 / 1 |
| alpine-30m-midday | 3.33 -> 2.21 (-34 %) | 6.41 -> 3.69 (-42 %) | 3.08 -> 1.48 | 1 / 1 |
| hills-300m-midday | 1.89 -> 1.70 (-10 %) | 3.45 -> 2.97 (-14 %) | 1.56 -> 1.27 | 1 / 1 |
| hills-300m-sunset | 1.84 -> 1.69 (-8 %) | 3.37 -> 2.98 (-11 %) | 1.53 -> 1.29 | 1 / 1 |
| hills-30m-midday | 1.88 -> 1.67 (-11 %) | 3.30 -> 2.77 (-16 %) | 1.42 -> 1.10 | 1 / 1 |
| piedmont-300m-midday | 1.94 -> 1.59 (-18 %) | 3.37 -> 2.79 (-17 %) | 1.43 -> 1.20 | 1 / 1 |
| piedmont-300m-sunset | 1.75 -> 1.53 (-13 %) | 3.25 -> 2.69 (-17 %) | 1.50 -> 1.16 | 1 / 1 |
| piedmont-30m-midday | 2.19 -> 1.80 (-18 %) | 3.92 -> 3.07 (-22 %) | 1.73 -> 1.27 | 1 / 1 |
| coast-300m-midday | 1.78 -> 1.66 (-7 %) | 3.25 -> 2.75 (-16 %) | 1.47 -> 1.09 | 1 / 1 |
| coast-300m-sunset | 1.74 -> 1.54 (-12 %) | 3.23 -> 2.70 (-16 %) | 1.49 -> 1.16 | 1 / 1 |
| coast-30m-midday | 1.78 -> 1.58 (-11 %) | 3.10 -> 2.59 (-16 %) | 1.32 -> 1.01 | 1 / 1 |
| coast-300m-west | 2.33 -> 1.57 (-33 %) | 4.26 -> 2.72 (-36 %) | 1.93 -> 1.15 | 1 / 1 |

| Bar | Result |
|---|---|
| G2 | met: at alpine-30m-midday terrain_no_material 3.33 -> 2.21 ms (-34 %; bar -20 % below main's 3.32 ms, which today's 3.33 reproduces); the shaded fragments 59 % fewer with the whole pass 42 % faster |

Readings (mine, not measured): the material map's share falls about as the shaded count (alpine-30m 3.08 -> 1.48 ms: the function runs once per shaded fragment, and early depth now leaves about one a pixel); the multi-draw caveat does not arise here: every pose's nodes sit in one block, so both orders encode one indirect draw a frame. The cut is largest where today's order shaded most (alpine, coast-300m-west).
