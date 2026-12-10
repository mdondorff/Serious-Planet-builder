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
