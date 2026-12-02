Opened: 2026-12-02
Exit: S-Erosion-6 E1 and E3 (mode P; E2, the learned read, is spikes' on the same branch behind its own switch)
Question: at 400 m to 1 km slant range, does one runtime decode of main's stored `L` (102 m, no re-bake) show no 102 m square gully steps when it reads `L` (E1) through an edge-directed ICBI read in place of GEN-188's monotone cubic and a continuous `f64` curl-noise lookup warp of 35-70 m from the 3D direction (0 at ocean and lake masks, `change_bounds` widened by the warp radius, LOD-008), or (E3) through a 4-cell kernel (GEN-187's pin off) with GEN-109's crease band up to 450 m as slope- and curvature-conditioned downhill creases (0 on flat floors); and does either, or E2, or E2 + E3, win the owner's flight against main?
Hypothesis: the stair-steps of the stored 102 m grid at close range are the decode's, not the data's: an edge-directed read puts the interpolation along the gully instead of across it, a lookup warp breaks the square lattice, and a conditioned band adds the missing 100-450 m detail where gullies are, so a decode alone removes the squares without a re-bake.
Constraints: branch `spike/o3-upscale` from main; every lever on a switch (runtime environment `PLANET_SPIKE_*`), off = main bit for bit (the runtime field's keys carry the switches); `f64` and `libm` only, bit-exact on any thread count (CON-14); no store or bake change, decode over main's bench bakes (`sprints/S-Erosion-2-main`); rivers off (the H1 -> K7 raster burn, `--rivers on`, is deprecated: owner, 2026-12-02); no row measured before D1's bars (2026-12-03, the lead's proposal in the sprint file); 2 rounds, then park (keep today's).
Out of scope: K5 and K7 solvers, any re-bake, a port of S-Erosion-5's rows; belt variance (O4), bowls and rim notches (O6), the store schema and planet bake (O8); a port of any row (the spec changes GEN-187, GEN-188 and LOD-008 are X changes of the next sprint).
Evaluation (quantitative): D1's bars of S-Erosion-6 (determinism on two thread counts, seams no worse than main across tiles and a face edge, LOD-008 containment, 0 change at water masks, lake rims (TEST-183) no worse than main, decode time reported), set by a dated line under this header when D1 is decided; until then the references are main's reads on the bench bakes.
Evaluation (visual): look-compare of main, E1, E2, E3 and E2 + E3 at frame 24270 and one 400 m to 1 km slant pose per bench region (alpine, hills, piedmont, coast; never overview stills alone), then a pinned spike viewer build of the pick(s) with a fly sheet for the owner's look on 2026-12-08.
Falsifier: after two rounds no row meets D1's bars and shows no 102 m square steps in the 400 m to 1 km poses, or a row that does cannot hold the bars at a cube edge and at water masks.
Code location: branch `spike/o3-upscale` (throwaway): the runtime read of the erosion layer (`crates/generators`: `erosion_layer.rs`, `height_fields.rs`), tier-A tests beside it.
Time box: 2 rounds.

2026-12-02 (explorer, on the lead's order of 23:10, D1 of S-Erosion-6, owner 2026-12-02): the Constraints line read "rivers on"; it is rivers off. Main's four bench commits (`sprints/S-Erosion-2-main`) were checked rivers off: `bake-region --rivers off` skips each as ready (the staleness key carries the rivers mode), so they are rivers-off bakes. D1's bars (`docs/milestones/S-Erosion-6/D1-bars.md`): determinism on 1 and 8 threads, seams within main's gap + 1 mm, LOD-008 containment, 0 change in water and across a 4-cell halo outside it, lake rims no worse than main, decode time reported, then the look. E1 and E3 fade to raw `L` across the halo (the water weight of `ErosionField::water_weight`).

2026-12-02 (explorer, on the lead's order of 23:25, D1 final #1802): the water halo built on the 23:10 line (weight 0 within 5.5 cell centres of a wet cell, 1 beyond 9.5) is replaced by D1's final bar 4: delta_h 0 on wet ocean and lake cells and their 1-cell shore ring, every lever fading 0 -> 1 across cells 1 to 5 out (cell weight 0 up to 2.5 centre distances from a wet cell, 1 from 6; a bilinear read of the weights); the weight cross-fades across cube edges as the layer's own read does (a seam found by the cube-edge test); relief gates (10 km p50 +-10 %, 2 km p50 -20 % to +15 %) are read on the decoded surface. The earlier halo's rows were not read.

# SPIKE-149: O3 upscalers on main's `L`

## Status (2026-12-02)
- Opened with S-Erosion-6 (#1797). Switches are built and tested (tier A) first; no measured row before D1.

## Design
Not yet written.

## Rounds
None run.

## Visuals
None yet.
