Opened: 2026-12-25
Exit: external comparison study (VORONOI vs parallel study; no active sprint R row — status kept open pending owner comparison and decision)
Question: Can replacing K5's 814 m square D8 grid with a deterministic 814 m -> 204 m blue-noise Voronoi erosion mesh, a receiver-free 102 m K7 pass, a pre-K5 physics-snapped soft river primer with basin locks, and canonical GEN-189 river-graph extraction remove grid-aligned terrain artifacts (P1-P3) and enable continental-to-local river authoring (P8-P10) without losing relief or breaking CON-14, CON-30, and kind 13 compatibility?
Hypothesis: Moving K5 onto a blue-noise Voronoi-Delaunay mesh (814 m -> 204 m) with Wendland C2 MLS transfer and receiver-free 102 m MFD K7 removes 0/45/90-degree valley lock-in, 814 m convex pyramids, and 102 m comb ribs while keeping 98-106 % relief; feeding a coarse (~1 s) physics-snapped soft primer and BasinRole locks into K5 sculpts natural valleys while bounding basin piracy and K7 re-bake cost.
Constraints: Read-only on main 47350b782ef16a9d5b0ab7d388983de766600206; no edits to main crates, specs, ADRs, docs/status.md, or docs/log.md; all code under spikes/voronoi-hydrology/code/ on branch spike/voronoi-hydrology; CPU-only headless Ubuntu 24.04 VM (4 vCPU Xeon @ 2.00 GHz, 15 GiB RAM, rustc 1.100.0); rivers off baseline (RIVERS_DEFAULT = false), regional margin = 128 (deviation from production margin = 200 documented in study-voronoi.md and MISSING.md).
Out of scope: Lake-rim mechanics (P5, TEST-183, bake/lakes.rs); cube-sphere cross-face Voronoi seams (C4); full-planet 12 GB streaming K5 bake (C5); GPU frame/src/river.rs runtime shaders (C6); strict 101.8 m 8-connected Level::L graph generation (C7 deviation noted); multi-primer stacking and post-K5 interactive reach dragging; lowland/delta regions (r3b_lowland sub-box was 100 % ocean and dropped).
Evaluation (quantitative): On r1h_alpine (Face 1, seed 14, 192x192 reg, margin 128) and f2_m3b_t59_45 (Face 2, seed 14, 192x192 reg, margin 128): K5-stage X8 (M3, reference B0_MAIN +0.68), relief kept at 2 km and 10 km (M4, reference 100 % of B0_MAIN_K7 / PROD_M3b_e3p), FFT 814/102 lattice share (isotropic 0.222), band RMS, closed-basin share/fill, processor time per region (M8), CON-14 (1T == 4T bit-exact), CON-30 (0-ULP tile-seam Voronoi geometry), GEN-189 river_graph::validate violations (0), and 24-case face2_continent basin piracy / dirty K7 tile counts.
Evaluation (visual): Hillshade + slope/river comparison crops on r1h_alpine (flank 45-degree trunk zoom and steep alpine comb-rib zoom), face2_continent (M2 naive barrier cut vs M3a soft pass vs M3b piracy and delta-z maps), and f2_m3b_t59_45 (102 m production square e3p vs Voronoi 2L e3p vs GEN-189 vector river overlay); CPU raster renders (no GPU flight sheet).
Falsifier: Voronoi K5 fails to cut S0 X8 below +0.20 or loses > 10 % of 2 km / 10 km relief; CON-14 or CON-30 geometry fails bit-exact parity; or soft primer fails to beat naive pre-K5 peak cutting and post-K5 ungraded slots.
Code location: spikes/voronoi-hydrology/code/ on branch spike/voronoi-hydrology (throwaway; zero edits to crates/*).
Finding: On tested alpine/upland regions (r1h_alpine tuned, f2_m3b_t59_45 unseen for solver params), 814 m -> 204 m Voronoi + receiver-free 102 m K7 (C2c) cut K5 X8 +0.68 -> +0.15 (+0.040 on f2_m3b_t59_45), cut runtime e3p convex X8 +0.44 -> +0.06 (r1h_alpine) and +0.19 -> +0.04 (f2_m3b_t59_45), kept 102.3-105.8 % / 98.3-99.5 % relief, ran 1.6-1.7x faster regionally (26.2-26.6 s vs 42.7-45.1 s on 4 Xeon threads), and passed CON-14, CON-30 (0-ULP geometry), and GEN-189 (0 violations, though Level::L was emitted at 204 m with Voronoi adjacency rather than strict 101.8 m 8-connected). On face2_continent (512x512, ~1.0-1.6 s preview), physics-snapped soft primer + BasinRole locks cut barrier depth 4,592 m -> 2,875 m, protected B3 loss 34.8 % -> 0.5 %, and halved dirty K7 tiles (298 -> 146). Known regressions: closed basins regressed on f2_m3b_t59_45 (25.9 % / 1.33 m -> 32.3 % / 7.44 m), FFT 102 regressed on f2_m3b_t59_45 (0.242 -> 0.276), flat-trough vector lateral offset averaged 305-324 m, and single-basin locks caused detour sinuosity up to 2.22. Lowlands, lake rims (TEST-183), cross-face seams (C4), and planet 12 GB streaming (C5) remain untested.

# SPIKE-170: Voronoi erosion mesh, soft river primer, and river graph (VORONOI study, 2026-12-25)

Status: **open** (awaiting owner side-by-side comparison with the parallel study; no active sprint R row, no `Decision:` signed yet).

## Full Report & Companion Package Files
- **Shared-format comparison write-up:** [study-voronoi.md](study-voronoi.md) (Sections 1–8: scope/baseline, P1–P10 + X1 problem statement, C1–C8 constraints, Voronoi pipeline & parameters, editing model, M1–M8 + custom metrics, limits/regressions/corrections, and 10-line summary).
- **Build, reproduction commands & Check 1 output:** [README.md](README.md)
- **Inventory & absent files/metrics:** [MANIFEST.md](MANIFEST.md), [MISSING.md](MISSING.md), [regions.json](regions.json)
- **CSV tables (`tables/`):**
  - [tables/standard_metrics_m1_m8.csv](tables/standard_metrics_m1_m8.csv)
  - [tables/r1h_alpine_custom_metrics.csv](tables/r1h_alpine_custom_metrics.csv)
  - [tables/f2_m3b_t59_45_custom_metrics.csv](tables/f2_m3b_t59_45_custom_metrics.csv)
  - [tables/face2_continent_edit_modes.csv](tables/face2_continent_edit_modes.csv)
  - [tables/face2_basin_budget_24cases.csv](tables/face2_basin_budget_24cases.csv)
- **Prototype code (throwaway, on this branch only):** `spikes/voronoi-hydrology/code/` (includes zero-dependency `standalone_check/` for CON-14/CON-30 + table audit, plus `crates/cache/examples/{hydro_lab.rs, hydro_proto.rs, hydro_c2.rs, hydro_rg.rs, hydro_promote/}`).
- **Raw `.f32` rasters & `.rivers.csv` exports:** Not committed to git (~53 MB compressed across `study-voronoi-data-1..3.zip` + `face2_continent` in `study-voronoi.zip`); reproducible deterministically via `hydro_promote --export <dir>` (see [README.md](README.md)).

## Visuals

All renders are CPU-generated hillshade / diagnostic rasters (no GPU adapter involved; headless Linux VM).

![r1h_alpine baseline grid artifacts at 1x zoom](images/01_r1h_baseline_zoom1x.png)
- `r1h_alpine` (`Face 1`, seed 14, `102 m` local grid, `47350b78` `margin = 128` baseline, CPU hillshade): shows dead-straight `45°` trunk valleys (P1), `814 m` pyramidal hillslope faceting (P2), and `102 m` alpine comb ribs (P3) across stages `K3 -> K5 S0 -> K7 B+L -> e3p`.

![r1h_alpine Cycle 2 flank comparison](images/02_r1h_c2_compare_zoomA_flank.png)
- `r1h_alpine` flank zoom (`102 m` grid, CPU hillshade): side-by-side baseline (`B0_MAIN`) vs Cycle 2 Voronoi variants (`C2a`–`C2d`), showing removal of the `45°` trunk and `814 m` pyramids in `C2c_VORO_2L_K7`.

![r1h_alpine Cycle 2 alpine comparison](images/03_r1h_c2_compare_zoomB_alpine.png)
- `r1h_alpine` steep alpine zoom (`102 m` grid, CPU hillshade): side-by-side baseline vs `C2a`–`C2d`, showing removal of `102 m` D8 comb ribs while keeping alpine ridge relief (`R10 = 102.3 %`, `R2 = 105.8 %`).

![Continental M2 naive primer cut](images/04_continent_M2_naive.png)
- `face2_continent` (`Face 2`, seed 14, `512×512`, `dx = 9.77 km`, CPU raster): `M2_NAIVE_PRIMER` hard pre-K5 line slicing straight (`sinuosity = 1.07`) through a `4,575 m` mountain barrier.

![Continental M3a soft physics-snapped primer](images/05_continent_M3a_soft.png)
- `face2_continent` (`512×512`, `dx = 9.77 km`, CPU raster): `M3a_SOFT_PRIMER` physics-snapped valley corridor (`sinuosity = 1.56`, barrier cut reduced to `2,875 m`, `60` auto-captured tributaries).

![Continental M3b Basin #3 protected piracy map](images/06_continent_M3b_piracy.png)
- `face2_continent` (`512×512`, `dx = 9.77 km`, CPU raster): `M3b_SCOPED_PRIMER` basin piracy map showing `B3` protected (`34.8 % -> 4.3 %` in `hydro_rg`, `0.5 %` with `prot_b3_b5` in `basin_budget`) while shifting capture to free basins.

![Continental M3b elevation delta and downstream starvation](images/07_continent_M3b_dz.png)
- `face2_continent` (`512×512`, `dx = 9.77 km`, CPU raster): `M3b` elevation change `Δz` highlighting carved valley corridor, bounded re-bake footprint (`6.5 %` / `146` dirty `K7` tiles), and `+50..+200 m` downstream donor starvation.

![f2_m3b_t59_45 102m production square e3p](images/08_f2_102m_prod_e3p.png)
- `f2_m3b_t59_45` (`Face 2`, seed 14, `2×2` `K7` tiles `59..60 × 45..46`, `102 m` runtime `e3p`, CPU hillshade): production square `K5+K7+e3p` (`PROD_M3b_e3p`, `X8 = +0.128`, `cx = +0.19`) on the edited continental valley.

![f2_m3b_t59_45 102m Voronoi 2L e3p](images/09_f2_102m_voro_e3p.png)
- `f2_m3b_t59_45` (`102 m` runtime `e3p`, CPU hillshade): Voronoi `814 -> 204 -> 102 m` (`VORO_2L_e3p`, `X8 = +0.030`, `cx = +0.04`, `98.3-99.5 %` relief kept; closed basins regressed `25.9 % -> 32.3 %`).

![f2_m3b_t59_45 102m Voronoi plus GEN-189 river overlay](images/10_f2_102m_voro_rg.png)
- `f2_m3b_t59_45` (`102 m` runtime `e3p` + `204 m` `GEN-189` vector river overlay, CPU raster): `5,507` validated reaches (`0` violations) overlaid on `VORO_2L_e3p` (`mean |Δz| = 2.67 m`; flat-trough lateral offset `305-324 m`).
