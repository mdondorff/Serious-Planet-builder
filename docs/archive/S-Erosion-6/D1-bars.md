# S-Erosion-6 D1: E1-E3's bars (owner, 2026-12-02)
Decided by the owner (`decision: D1 approved with five adjustments`, 2026-12-02, in chat) on the lead's proposal (lanes digest `review/s6-d1-bars-2026-12-02.md`; bar numbers as there). Set before any measured row.
All bars: the candidate's decoded surface against main's, on main's 4-region bench bakes with rivers off (verified per bake; `--rivers on` is deprecated, owner 2026-12-02), no re-bake.

## The bars
| # | Bar | Class | Value |
|---|---|---|---|
| 1 | determinism | func | decoded heights bit-identical on 1 and 8 threads, and incremental = fresh (CON-14, CON-29) |
| 2 | seams | num | bench: both sides' heights at identical boundary points of the 768-cell `L` tiles and of LOD mesh edges agree within main's gap + 1 mm (+ 2 mm where a probe is offset by +-0.5 mm on steep slopes); cube-face edge: a tier-A `LayerSource` fixture with non-zero `L` across the edge (bench regions stay inside one face, ADR 0132 point 5) |
| 3 | LOD bounds | func | LOD-008 containment and LOD-012 nesting (the erosion field says its bounds nest) for every candidate; margins: E1 the warp radius; E2 the post-filter sub-tile range or the filters' L1 negative-lobe overshoot plus the stencil; E3 the 4-cell kernel plus the largest crease amplitude |
| 4 | water and shores | num | `LakeMaskSource` threaded into `ErosionSwitch` on the spike; `delta_h == 0` on wet ocean and lake cells and their 1-cell shore ring, asserted; every lever fades 0 -> 1 across cells 1 to 5 out (about 450 m), wider than E2's 5 x 5 stencil and E3's kernel |
| 5 | lake rims | by bar 4 | every 1-cell rim keeps main's height by construction; no decoded-surface TEST-183 read is built |
| 6 | relief | num | 10 km relief p50 within +-10 % of main; 2 km relief p50 within -20 % to +15 % of main |
| 7 | 102 m step read | reported | the 102 m lattice peak of the decoded slope spectrum against main, sampled at 12.7 m spacing or finer; no calibration |
| 8 | decode time | reported | ms per tile on the bench against main; a perf window before any port |
| 9 | look | look | the owner's flight, 2026-12-08, at 400 m to 1 km slant range: frame 24270 plus one pose per bench region; picks among the rows that pass bars 1-4 and 6 |
- No X8, comb or overview bar (owner, 2026-12-02).
- Bar 6's lower 2 km edge: removing K7's one-cell trenches and levees trims 2 km relief on lowlands (owner).

## E2's training (owner, 2026-12-02)
- Truth: USGS 3DEP 1 m lidar mountain tiles resampled to 6 m (public domain, CON-27; `C:/DEV/SeriousPlanetData/dem/3dep-1m/`).
- Degradation to 102 m: never smooth box or Gaussian averaging alone (that trains a sharpener of K7's 90-degree steps); include 102 m point or staircase quantisation, or a 102 m D8 carve step, so the filters learn one-cell D8 steps -> smooth diagonal gullies.
- Sub-pixel phase: a 4 x pre-upsample with 5 x 5 filters per phase, so the read upscales 102 m to about 25 m.
- Held-out 6 m RMSE on tiles left out of the fit, against plain bicubic: reported, diagnostic.
