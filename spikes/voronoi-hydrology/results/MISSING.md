# Missing Files and Unmeasured Metrics (`study-voronoi`)

1. **`<variant>.water.f32` (all three regions: `r1h_alpine`, `f2_m3b_t59_45`, `face2_continent`):**
   - *Reason:* The Voronoi prototype pipeline did not run `bake::lakes::lakes_from_hydro` (`K6` lake extraction) or export water-surface rasters.
   - *Effect:* Lake-rim preservation (`P5`, `TEST-183`) and lake-area share (`M7`) cannot be evaluated from this package without running `lakes_from_hydro` on the exported `.height.f32` / `.k5.f32` surfaces.

2. **Baseline river CSVs (`baseline_b0.rivers.csv` on `r1h_alpine`, `baseline_prod_m3b.rivers.csv` on `f2_m3b_t59_45`):**
   - *Reason:* The production baseline (`main` `47350b78` with `RIVERS_DEFAULT = false`, ADR 0132) does not emit `kind 20` river graphs (`region_bake.rs` line 471). Only Voronoi `GEN-189` river graphs (`solution_*.rivers.csv`, `m0_baseline.rivers.csv`, `m3a_soft.rivers.csv`, `m3b_scoped.rivers.csv`) were exported.
   - *Effect:* Baseline `M1` (longest straight river stretch) and baseline `M5` (river length with beds `> 5 m` above lowest upstream point) cannot be computed directly from baseline CSVs without running a D8 flow/river extractor on `baseline_*.height.f32`.

3. **`face2_continent/<variant>.height.f32` (102 m local surface):**
   - *Reason:* `face2_continent` is a `512×512` continental-scale Voronoi preview at `dx = 9,773 m` (`~5,004 km × 5,004 km`), not a `102 m` tile bake. Its surfaces are exported as `<variant>.k5.f32` (`512×512` `f32`, `9,773 m` grid).
   - *Effect:* `102 m`-scale metrics (`M1`–`M7`) do not apply to `face2_continent`; `102 m` cascade verification was performed instead on the embedded `2×2` tile window `f2_m3b_t59_45`.

4. **Production `margin = 200` baseline runs:**
   - *Reason:* All regional experiments (`r1h_alpine` and `f2_m3b_t59_45`) used `margin = 128` regional cells (`448×448` solved window) rather than `SOLVE_MARGIN_CELLS = 200` (`592×592`).
   - *Effect:* Regional wall times (`M8`), border-adjacent inflow discharge, and closed-basin counts (`M6`) differ from a `margin = 200` bake and must be re-run at `margin = 200` for strict wall-time parity.

5. **Unmeasured standard comparison metrics (`M1`, `M2` at `±10°`, `M5` on `r1h_alpine` and baselines, `M6` at `> 5 m`, `M7`):**
   - *Reason:* Earlier runs logged `±7.5°` `GradEx`, `> 1 m` / `> 0.5 m` closed-basin share, and `GEN-189` `BedRise` count (`0` on `f2_m3b_t59_45`), not the exact shared-format definitions of `M1`, `M2` (`±10°`), `M6` (`> 5 m`), or `M7`. Rule 1 prohibits running new experiments to backfill them.
   - *Effect:* These cells are marked `not measured` (`NOT TESTED`) in `study-voronoi.md` and `results/tables/standard_metrics_m1_m8.csv`; every missing metric can now be evaluated offline on the exported `.height.f32` and `.rivers.csv` files (except `M7`, which requires running `lakes_from_hydro`).

6. **Lowland / coastal test region (`r3b_lowland`):**
   - *Reason:* The selected `Face 2` sub-box (`10080..=10271 × 8448..=8639`) turned out to be `100%` ocean (`X8 = NaN` in `task-173.log`) and was dropped.
   - *Effect:* Behaviour on flat alluvial plains, deltas, and meandering lowland rivers remains `NOT TESTED`.

7. **Archive split for `< 25 MB` zip limit:**
   - *Note (not missing, split across companion archives):* Because the raw `1536×1536` `f32` rasters compress to `~26–27 MB` per region, `results/r1h_alpine/` and `results/f2_m3b_t59_45/` are split across `study-voronoi-data-1.zip` (`16.7 MB`), `study-voronoi-data-2.zip` (`18.5 MB`), and `study-voronoi-data-3.zip` (`18.1 MB`) so every archive stays strictly under `25 MB`. Unpacking all four zips into the same directory restores the complete `study-voronoi/` tree.
