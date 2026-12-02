# S-Erosion-6 D1: E1-E3's bars (owner, 2026-12-02)
Decided by the owner in chat (2026-12-02), from the lead's proposal (lanes digest `review/s6-d1-bars-2026-12-02.md`) with an outside review's corrections. Set before any measured row.
All bars: the candidate's decoded surface against main's, on main's 4-region bench bakes with rivers off (`--rivers on` is deprecated, owner 2026-12-02), no re-bake.

## The bars
| # | Bar | Class | Value |
|---|---|---|---|
| 1 | determinism | func | decoded heights bit-identical on 1 and 8 threads, and incremental = fresh (CON-14, CON-29) |
| 2 | seams | num | at tile edges and one cube-face edge, both sides' decoded heights agree within main's gap + 1 mm |
| 3 | LOD bounds | func | every decoded sample inside its tile's LOD-008 bound (widened by the warp radius for E1) |
| 4 | water and its halo | num | change against main = 0 inside the ocean and lake masks; every lever fades to raw `L` across a halo of at least 4 cells (about 410 m) outside them |
| 5 | lake rims | num | TEST-183 per region no worse than main: rim cells under <= max(ceil(1.05 x main), main + 8); worst depth <= main + 1 m; lakes under <= main + 1 |
| 6 | decode time | reported | ms per tile on the bench against main; a perf window before any port |
| 7 | look | look | the owner's flight, 2026-12-08, at 400 m to 1 km slant range: frame 24270 plus one pose per bench region; the look picks among the rows that pass bars 1-5 |

- With bar 4's halo every rim cell keeps main's height, so bar 5 reads main's values; a rim cell outside the halo is a bar 4 failure.
- No X8, comb or overview bar (owner, 2026-12-02).
- Reported only: 2 km and 10 km relief against main; E2's held-out error at the fit's target scale against plain bicubic.

## E2's training (owner, 2026-12-02)
- Truth: USGS 3DEP 1 m lidar mountain tiles resampled to 6 m (public domain, CON-27; `C:/DEV/SeriousPlanetData/dem/3dep-1m/`).
- Degradation to 102 m: never smooth box or Gaussian averaging alone (that trains a sharpener of K7's 90-degree steps); include 102 m point or staircase quantisation, or a 102 m D8 carve step, so the filters learn one-cell D8 steps -> smooth diagonal gullies.
- Sub-pixel phase: a 4 x pre-upsample with 5 x 5 filters per phase, so the read upscales 102 m to about 25 m.
