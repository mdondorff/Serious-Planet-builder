# SPIKE-162 results: terrain overdraw (S-GroundTex-4 E2, ground-textures O3)

Opened: 2026-12-09
Exit: S-GroundTex-4 E2 (mode P; the lead's order #235, 2026-12-09); park after 2 lane-days with this record.
Question: how many fragments per pixel does the lit terrain pass shade at the 13 baseline poses, and if more than 1.5 anywhere, does a front-to-back block order (in the frame's plan, CON-03) or a depth pre-pass cut the pass's cost without changing the picture?
Out of scope: the material function and M2 themselves (E1, E3); water, sky and the shadow passes; changing the default draw path on main (spike branches never merge).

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

Status: open (2026-12-10: G1 and G3 measured on WARP; G2 waits for an RTX window)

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
| G2 | the shaded count at alpine-30m-midday is 59 % lower (bar: at least 30 % with the whole pass faster); the terrain pass's time on the RTX is not yet measured |
| G3 | all 13 stills byte-equal between today's order and front-to-back (WARP); the counter itself leaves the frame byte-equal (O3) |

Readings (mine, not measured): the rasterized count (3.2 to 5.4) is the skirts and the LOD tiles' overlap and does not change with the order; the shaded count falls to about 1.0 because near tiles now write depth before the far, coarse ones. The cost on the RTX depends on how many of today's extra fragments the hardware's coarse depth test already rejects, and on the extra draw calls: front-to-back breaks the indirect path's runs of one block (the counter view and the stills draw per node). The counts leave out the 2 x 2 quads' helper lanes.
