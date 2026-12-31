# Package Manifest (`study-voronoi`)

Every file across `study-voronoi.zip`, `study-voronoi-data-1.zip`, `study-voronoi-data-2.zip`, and `study-voronoi-data-3.zip`, its purpose, and status (`final` or `superseded`).

## Top-Level Documents (`study-voronoi.zip`)
| Path | Purpose | Status |
|---|---|---|
| `study-voronoi.md` | Shared-format write-up (Part A, Sections 1–8); byte-identical to standalone `study-voronoi.md`. | final |
| `README.md` | Build/run commands, tool & package versions, expected runtime/RAM, and Check 1 verification output. | final |
| `MANIFEST.md` | Complete file inventory and status table. | final |
| `MISSING.md` | Explicit list of absent files/metrics and their effect. | final |
| `repo.patch` | `git diff 47350b78` against `Serious-Planet-builder` `main` (`0` bytes; zero tracked files modified). | final |
| `regions.json` | Machine-readable list of tested regions (`r1h_alpine`, `f2_m3b_t59_45`, `face2_continent`) and dropped `r3b_lowland`. | final |

## Source Code (`study-voronoi.zip` → `code/`)
| Path | Purpose | Status |
|---|---|---|
| `code/standalone_check/Cargo.toml` | Zero-dependency standalone Check 1 crate manifest. | final |
| `code/standalone_check/src/main.rs` | Self-contained `CON-14`/`CON-30` Voronoi invariant test and package/CSV/raster auditor. | final |
| `code/crates/cache/examples/hydro_promote/main.rs` | Final promotion-aligned driver (`--export <dir>` + 4-scale cascade + 24-case basin budget). | final |
| `code/crates/cache/examples/hydro_promote/voronoi.rs` | Final blue-noise Voronoi mesh (`0 ULP` fractional-coord clipping), `CON-14`/`CON-30` checks, MFD `K5`, Wendland `C²` MLS, receiver-free `K7`. | final |
| `code/crates/cache/examples/hydro_promote/primer.rs` | Final `RiverPrimerSpec` (`WDEF-003` content hash), `BasinRole` locks, physics-snapped Dijkstra router, soft valley seed. | final |
| `code/crates/cache/examples/hydro_promote/graph_bridge.rs` | Final Voronoi hydrology extractor, canonical `GEN-189` `river_graph::Graph` bridge & validator, runtime sub-cell bed indenter. | final |
| `code/crates/cache/examples/hydro_promote/cascade.rs` | Final 4-scale (`9.77 km → 814 m → 204 m → 102 m`) `f2_m3b_t59_45` cascade benchmark. | final |
| `code/crates/cache/examples/hydro_promote/basin_budget.rs` | Final 24-scenario (`3` presets × `8` lock configs) continental basin-budget & `K7` tile re-bake solver. | final |
| `code/crates/cache/examples/hydro_promote/export.rs` | Deterministic raw `f32` raster, downstream-ordered `rivers.csv`, and `meta.json` exporter for Part B. | final |
| `code/crates/cache/examples/hydro_c2.rs` | Cycle 2 Voronoi refinement benchmark on `r1h_alpine` (`C2a`–`C2d`, winning `C2c` tuning). | final |
| `code/crates/cache/examples/hydro_rg.rs` | Initial continental river-graph mode benchmark (`M0`, `M1`, `M2`, `M3a`, `M3b` on `face2_continent`). | superseded (by `hydro_promote/` for production alignment; final for `face2_continent_edit_modes.csv`) |
| `code/crates/cache/examples/hydro_proto.rs` | Cycle 1 comparative prototype benchmark (`B0`, `P1a/b`, `P2a/b`, `P3a/b` on `r1h_alpine`). | superseded (by `hydro_c2.rs`; retained for rejected alternatives & `B0_MAIN` baseline) |
| `code/crates/cache/examples/hydro_lab.rs` | Stage-by-stage `47350b78` baseline diagnostic on `r1h_alpine` & `r3b_lowland` (`K3→K5→K7→e3p`). | final (baseline reference) |

## Results Tables (`study-voronoi.zip` → `results/tables/`)
| Path | Purpose | Status |
|---|---|---|
| `results/tables/standard_metrics_m1_m8.csv` | Shared comparison table (`M1`–`M8`) across all tested regions. | final |
| `results/tables/r1h_alpine_custom_metrics.csv` | Full `r1h_alpine` metrics from `hydro_lab.rs`, `hydro_proto.rs`, and `hydro_c2.rs`. | final |
| `results/tables/f2_m3b_t59_45_custom_metrics.csv` | Full `f2_m3b_t59_45` 102 m surface & `GEN-189` vector alignment metrics from `hydro_promote/cascade.rs`. | final |
| `results/tables/face2_continent_edit_modes.csv` | Continental editing modes (`M0`–`M3b`) from `hydro_rg.rs`. | final |
| `results/tables/face2_basin_budget_24cases.csv` | 24-scenario basin piracy, discharge, cut, sinuosity & dirty `K7` tile counts from `hydro_promote/basin_budget.rs`. | final |

## Exported Region Data (`results/<region>/`)
| Archive & Path | Purpose | Status |
|---|---|---|
| `study-voronoi.zip` → `results/face2_continent/meta.json` | Grid metadata (`512×512`, `dx = 9,773 m`). | final |
| `study-voronoi.zip` → `results/face2_continent/{m0_baseline,m1_post_k5,m2_naive,m3a_soft,m3b_scoped}.k5.f32` | `512×512` little-endian `f32` continental `K5` elevation grids (m). | final |
| `study-voronoi.zip` → `results/face2_continent/{m0_baseline,m3a_soft,m3b_scoped}.rivers.csv` | Downstream-ordered continental river networks in `102 m` face-cell coordinates. | final |
| `study-voronoi-data-1.zip` → `results/r1h_alpine/meta.json` | Grid metadata (`1536×1536` at `101.8 m`; `448×448` `K5` at `814.4 m`). | final |
| `study-voronoi-data-1.zip` → `results/r1h_alpine/{baseline_b0_k7,baseline_b0_e3p}.height.f32` | `1536×1536` `f32` `102 m` baseline surfaces (m). | final |
| `study-voronoi-data-1.zip` → `results/r1h_alpine/baseline_b0.k5.f32` | `448×448` `f32` `814 m` `K5` baseline surface (m). | final |
| `study-voronoi-data-2.zip` → `results/r1h_alpine/solution_c2c_voro2l.{height.f32,k5.f32,rivers.csv}` | `r1h_alpine` Voronoi `C2c` `102 m` height, `814 m` `K5`, and downstream-ordered river CSV. | final |
| `study-voronoi-data-2.zip` → `results/f2_m3b_t59_45/{meta.json,baseline_prod_m3b_e3p.height.f32,baseline_prod_m3b.k5.f32}` | `f2_m3b_t59_45` metadata and production square baseline (`102 m` `e3p` + `814 m` `K5`). | final |
| `study-voronoi-data-3.zip` → `results/f2_m3b_t59_45/{solution_voro_2l_e3p,solution_voro_2l_subcell}.height.f32` | `1536×1536` `f32` `102 m` Voronoi runtime `e3p` and sub-cell surfaces (m). | final |
| `study-voronoi-data-3.zip` → `results/f2_m3b_t59_45/{solution_voro_2l.k5.f32,solution_voro_2l.rivers.csv}` | `448×448` `f32` `814 m` `K5` surface and downstream-ordered `204 m` `GEN-189` river CSV. | final |

## Images Referenced in `study-voronoi.md` (`study-voronoi.zip` → `images/`)
| Path | Referenced In | Status |
|---|---|---|
| `images/01_r1h_baseline_zoom1x.png` | Sections 2, 6 (`r1h_alpine` `47350b78` baseline grid artifacts) | final |
| `images/02_r1h_c2_compare_zoomA_flank.png` | Section 6 (`r1h_alpine` Cycle 2 flank comparison) | final |
| `images/03_r1h_c2_compare_zoomB_alpine.png` | Section 6 (`r1h_alpine` Cycle 2 alpine comparison) | final |
| `images/04_continent_M2_naive.png` | Section 5 (`face2_continent` `M2` naive barrier cut) | final |
| `images/05_continent_M3a_soft.png` | Section 5 (`face2_continent` `M3a` soft physics-snapped primer) | final |
| `images/06_continent_M3b_piracy.png` | Section 5 (`face2_continent` `M3b` Basin #3 protected piracy map) | final |
| `images/07_continent_M3b_dz.png` | Section 5 (`face2_continent` `M3b` elevation delta & downstream starvation) | final |
| `images/08_f2_102m_prod_e3p.png` | Section 6 (`f2_m3b_t59_45` production square `e3p` 102 m) | final |
| `images/09_f2_102m_voro_e3p.png` | Section 6 (`f2_m3b_t59_45` Voronoi 2L `e3p` 102 m) | final |
| `images/10_f2_102m_voro_rg.png` | Section 6 (`f2_m3b_t59_45` Voronoi + `GEN-189` vector river overlay) | final |
