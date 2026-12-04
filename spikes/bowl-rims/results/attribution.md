# S-Erosion-7 E4, day 1: where TEST-183's rim cells under the level come from (spikes lane, 2026-12-04)
Tool: `crates/cache/examples/rim_attrib.rs` (branch `spike/e4-rim-attrib`; a diagnostic, not for main). Bench: the S-Erosion-6 four-region bakes (`lanes/digest/sprints/S-Erosion-6-main/`, rivers off, seed 14, codec 4; main 02ac58568 bits). The stored read reproduces TEST-183's baseline exactly (under the level: alpine 117 cells, hills 168, piedmont 90, coast 602; `raw/rims-baseline.txt`).
Method: per region the bake's front is re-run (K5's regional solve, H1, `lakes_from_hydro`), and each judged rim cell more than 0.25 m under its lake's level is put in the first stage at which it is already under:
- **k5**: the regional cell that holds it has K5's solved surface `zs` under the level (K5's fill and breach);
- **resample**: the regional cell holds the level but the start surface K7 gets (`B` C1 plus the regional change interpolated to the 102 m cell) is under it (the H1 -> L resampling);
- **k7**: the start surface holds the level and K7's stored surface is under it (K7's carve, after `lakes_from_hydro`).
| region | cells under | k5 | resample | k7 | worst depth (stage) |
|---|---|---|---|---|---|
| alpine | 117 | 12 (max 5.1 m) | 68 (max 14.5 m) | 37 (max 4.8 m) | 14.54 m (resample) |
| hills | 168 | 0 | 37 (max 46.7 m; all in the lake's bowl cells) | 131 (max 42.9 m) | 46.74 m (resample) |
| piedmont | 90 | 0 | 12 (max 14.5 m) | 78 (max 18.9 m) | 18.93 m (k7) |
| coast | 602 | 134 (max 2.7 m) | 69 (max 2.8 m) | 399 (max 3.5 m) | 3.53 m (k7) |
| all | 977 | 146 (15 %) | 186 (19 %) | 645 (66 %) | |
- K7 lowers the start surface at its `k7` cells by 4 m (coast) to 33 m (piedmont) on average: a carve with no knowledge of the lake's level.
- No cell is in a regional cell the lake calls water (the mask decides wet by status and `zl < level`); the cells are Dry, Ring or Bowl cells of H1.
- Not measured: K7's own sub-steps (carve, thermal, deposition, pit spreading) inside `k7`; the flat dry bowl and the inland `z <= 0` sea (E4's other two symptoms); rivers on.
