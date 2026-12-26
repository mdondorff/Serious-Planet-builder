# Study: VORONOI — Voronoi Erosion Mesh, Soft River Primer, and River Graph

## 1. Scope and baseline

This study set out to understand and resolve two coupled deficits in the terrain and hydrology bake pipeline of Serious Planet Builder: (1) lattice-aligned terrain artifacts introduced after `K3` base elevation (`0°`/`45°`/`90°` river trunks, `814 m` pyramidal hillslope faceting, and `102 m` comb ribs), and (2) the absence of an editable, geomorphically integrated river network spanning continental to local scales (`K5`–`K8`) while respecting planet-scale determinism, tiling, and format contracts.

**Exact "today" baseline used in this study:**
- **Repository commit:** `47350b782ef16a9d5b0ab7d388983de766600206` (`main`).
- **Rivers flag:** `rivers = false` (matches `RIVERS_DEFAULT = false` in `crates/cache/src/regions_file.rs`, ADR 0132, GEN-193; `K7` receives no channel burn in `region_front_with`, `crates/cache/src/region_bake.rs`).
- **Solve windows and margins:**
  - `r1h_alpine` (`Face 1`, Seed `14`, regional `8352..=8543 × 768..=959`, `2×2` production `K7` tiles of `768×768` = `1536×1536` local cells): **margin `128`** regional cells (`448×448` solved window), **NOT** the production default `SOLVE_MARGIN_CELLS = 200` (`RegionLayout::PRODUCTION` in `crates/cache/src/regions_file.rs`).
  - `f2_m3b_t59_45` (`Face 2`, Seed `14`, regional `5664..=5855 × 4320..=4511`, `2×2` `K7` tiles): **margin `128`** (`448×448` solved window), evaluated on a shared pre-edited continental valley base (`PROD_M3b` baseline runs unmodified `47350b78` `region_front_with` + `k7_tile` on that valley base).
  - `face2_continent` (`Face 2`, Seed `14`, `s ∈ [-0.62, 0.38]`, `t ∈ [-0.92, 0.08]`, `512×512` at `dx = 9,773 m`): continental-scale test window (`~5,004 km × 5,004 km`) rather than a `102 m` production region bake; its baseline (`M0_BASELINE`) is an unedited `512×512` continental solve at `9.77 km`, not `RegionLayout::PRODUCTION`.
- **Stages measured:** `K5`-stage upsampled surface `S0 = B + C1(ΔR)` (on `102 m` local grid), `K7`-stage quantised `B + L` (`0.25 m` `i16`, `bake::tile::quantise`/`dequantise`), and runtime `e3p` cubic B-spline read `B + kernel_read(L)` (`crates/generators/src/erosion_layer.rs`).
- **Effect of deviating from the shared production default (`margin = 200`):** Using `margin = 128` instead of `200` reduces the upstream catchment horizon outside the `192×192` core by `72` regional cells (`~58.6 km`) on each side. This affects long-range inflow discharge `A` near window borders, regional solve wall time (`M8`, smaller `448²` vs `592²` grid, roughly `0.57×` cell count), and closed-basin counts (`M6`), while leaving `814 m` / `102 m` local lattice-excess (`M3`, `FFT`, `RMS`) behaviour comparable (`INFERRED`). On `f2_m3b_t59_45`, evaluating the `PROD_M3b` baseline on the pre-edited continental valley base means `R10`/`R2` and `Basin` reflect the edited valley rather than unedited `47350b78` terrain (`MEASURED (f2_m3b_t59_45, seed 14, hydro_promote)`).

---

## 2. Problem statement

| ID | In scope? | Symptom observed | Cause claimed | Evidence and label | Other causes ruled out, and how |
|---|---|---|---|---|---|
| **P1** | Yes | Dead-straight `45°` trunk valleys and parallel `0°`/`90°` tributaries on moderate slopes (`r1h_alpine` flank, `images/01_r1h_baseline_zoom1x.png`). | `K5` (`region_front_with`, `bake/route.rs`, `bake/carve.rs`) solves 1D implicit stream power strictly along single-receiver D8 (`0°`/`45°`/`90°`) edges; jittered tie-breaking does not remove the 8 discrete edge directions. | `JUDGED BY EYE` (`r1h_alpine`, seed `14`, `hydro_lab.rs` `baseline_r1h_alpine_zoom1x.png`); `MEASURED (r1h_alpine, seed 14, hydro_proto.rs)`: `B0_MAIN_K7` `S0 X8 = +0.68`, `GradEx z = +0.009`. | Ruled out single-receiver D8 tie-breaking alone vs square-lattice anisotropy: square-grid multi-flow (MFD) + 9-pt diffusion and 4-level square-grid multigrid ablations still kept the exact `45°` trunk and `0°` horizontal notch (`JUDGED BY EYE`, `r1h_alpine`, seed `14`, `hydro_proto.rs`). |
| **P2** | Yes | Regular `814 m` pyramidal hillslope facets and terraces aligned to the regional grid; runtime `e3p` (`kernel_read`) worsens convex faceting (`X8 cx` jumps `+0.220 → +0.434`). | Every `K5` node lies on fixed `x mod 8, y mod 8` phases (`LOCAL_PER_REGIONAL = 8`, `region_bake.rs`), and `K5` applies zero parity-coupling hillslope diffusion before `RegionField::at` Catmull-Rom upsampling (`bake/k7.rs`). `O2` was dropped after `S-Erosion-2..5` (`docs/epics/landform-erosion.md`). | `MEASURED (r1h_alpine, seed 14, hydro_lab.rs)`: `Base B` `X8 = +0.011`, `K5 S0` `X8 = +0.663` (`cx=+0.585`, `cv=+0.726`), `K7 B+L` `X8 = +0.030` (`cx=+0.220`), `e3p` `X8 = +0.186` (`cx=+0.434`). | Ruled out `K3` base lattice: `Base B` has `X8 = +0.011` (`MEASURED`, `hydro_lab.rs`). Ruled out `e3p` smoothing as a cure: `e3p` reduces `102 m` `RMS` (`3.23 → 2.25 m`) while doubling `X8 cx` (`+0.220 → +0.434`). |
| **P3** | Yes | Parallel `102 m` comb-like gully ribs and steps along steep alpine walls (`r1h_alpine` alpine zoom). | `K7` (`k7_tile`, `bake/k7.rs`) runs D8 incise-only carve (area capped at `96` cells ≈ `1 km²`) on the square `102 m` grid before `thermal` and `deposit_on_own_route`. | `JUDGED BY EYE` (`r1h_alpine`, seed `14`, `hydro_lab.rs` `baseline_r1h_alpine_zoom1x.png`); `MEASURED (r1h_alpine, seed 14, hydro_lab.rs)`: `K7 B+L` `RMS102 = 3.23 m`, `FFT102 = 0.258` vs isotropic `0.222`. | Ruled out `K5` upsampling alone: `K5 S0` has `RMS102 = 0.59 m`, which jumps `5.5×` to `3.23 m` inside `K7` (`MEASURED`, `hydro_lab.rs`). |
| **P4** | Partly | Uphill bed steps, false hollows, dams, and window-edge exits when rivers are extracted or burned across grids. | Discrete D8/raster channel quantization (`ChannelGraph::bed_code`, `0.5 m` steps, `GEN-170`) and uncoupled `K5`/`K7` routing/breaching (`GEN-169`, `GEN-174`, `GEN-176`); finite regional windows treat border cells as outlets (`bake/mod.rs` line 6). | `INFERRED` from `crates/generators/src/bake/k7.rs` (`GEN-169`, `GEN-176`), `bake/river_graph.rs` (`Reason::RiseOverBudget`, `BedRise`), and `bake/mod.rs` (`BAKE_KERNEL_VERSION` history). Baseline `M5` not directly measured on `47350b78`. | Not experimentally isolated on `47350b78` (`NOT TESTED`). |
| **P5** | Not addressed (tracked as regression check) | Lakes and closed basins can be missing, misplaced, or drained by `K5`'s `500 m` breach (`BAKE_KERNEL_VERSION = 4`, `bake/breach.rs`), or created as unintended depressions. | `K5` breaches depressions up to `500 m` per round (`GEN-174`) before `K6` `lakes_from_hydro` (`bake/lakes.rs`), while `K3` base terrain on `r1h_alpine` starts with `63.0%` closed basins (`fill = 165.8 m`). | `MEASURED (r1h_alpine, seed 14, hydro_lab.rs)`: `Base B` `Basin = 63.0%` (`fill = 165.8 m`), `K5 S0` `Basin = 0.0%` (`31` lakes reported by `front.lakes.lakes.len()`). `f2_m3b_t59_45` `Base B` `Basin = 25.9%` (`1.33 m`). | Lake-rim mechanics (`TEST-183`, `bake/lakes.rs`) were not modified or tested (`NOT TESTED`). |
| **P6** | Partly | Rivers and gorges narrower than `814 m` (`K5`) or `102 m` (`K7`) cannot be represented cleanly without raster trench scars (ADR 0132, `O1`). | An `8:1` resolution jump (`814 m → 102 m`, `LOCAL_PER_REGIONAL = 8`) leaves `200–600 m` valleys under-resolved in `K5`, while burning `H1` channels into `K7` scars valley floors (hence `RIVERS_DEFAULT = false`). | `INFERRED` from `docs/epics/landform-erosion.md` (`O1`, ADR 0132) and `crates/generators/src/bake/k7.rs` (`GEN-169`, trench width cap `32` cells). | Ruled out `K7` channel burn as acceptable without artifacts by project record ADR 0132 (`INFERRED`). |
| **P7** | Partly | `K5`, `K6`, `K7`, neighbouring regions, and cube faces can disagree on river topology; `region_bake.rs` refuses regions within `FACE_EDGE_CELLS = 4` of a face edge (line 3–4). | `K5` and `K7` run separate routing passes (`region_front_with` vs `k7_tile`), and `RIVERS_DEFAULT = false` omits writing `kind 20` graphs (`region_bake.rs` line 471). | `INFERRED` from `crates/cache/src/region_bake.rs` lines 3–4, 89–91, 471 and `crates/generators/src/bake/river_graph.rs` (`GEN-189` data-only contract: "no algorithm here builds a graph from terrain"). | Cross-face disagreement was not benchmarked (`NOT TESTED`). |
| **P8** | Yes | Continental edits applied *after* `K5` cut narrow, ungraded slots across ridges; edits sketched *before* `K5` on raw `K3 Base B` ignore where erosion wants valleys and passes to form, slicing through high peaks. | `K5` is a one-way batch pass from `K3 Base B` (`region_front_with`); post-`K5` edits cannot trigger `K5` hillslope/tributary re-grading, while pre-`K5` edits lack eroded valley/saddle context. | `MEASURED (face2_continent, seed 14, hydro_rg.rs)`: post-`K5` trench (`M1_POST_K5`) disturbs only `65,658 km²` (`21` connected tributaries) vs `641,705 km²` (`44` tributaries) when run through `K5` (`M2_NAIVE_PRIMER`), while the naive pre-`K5` line cuts straight through a `4,575 m` barrier (`sinuosity = 1.07`). | Ruled out post-`K5` carving depth as the cause: even when carved deep enough to intercept `1.17M km²` hydrologically, valley-sculpting footprint stayed `10×` smaller (`MEASURED`, `hydro_rg.rs`). |
| **P9** | Yes | Adding a continental river pirates drainage from neighbouring basins, shrinking existing rivers, weakening their downstream `K5` stream power (leaving `+50..+200 m` less-eroded valleys), and shifting unrelated rivers. | Mass/water conservation over a finite continent plus global priority-flood / breach sensitivity in `K5`. | `MEASURED (face2_continent, seed 14, hydro_rg.rs & hydro_promote)`: an unconstrained naive pre-`K5` edit (`M2_NAIVE_PRIMER` / `m2_naive`) stole `25.3–36.7%` of `B1` and `34.7%` of `B3` drainage, created `+50..+200 m` starved downstream valleys, and triggered `2.3%` distant collateral river drift. | Separated intentional basin capture from distant `K5` sensitivity by measuring collateral drift strictly outside donor/recipient basins (`ColDr%`, `MEASURED`, `hydro_rg.rs`), though pure single-cell perturbation sensitivity of unmodified `47350b78` `K5` was `NOT TESTED`. |
| **P10** | Partly | Continental edits invalidate large swaths of cached `K7` tiles (`WDEF-019`, `RegionSpec::effective_inputs_id`), and lifetime/stacking of multiple edits is undefined. | `region_inputs_id` hashes all world items (`crates/cache/src/regions_file.rs` line 483), so any global item marks every region commit stale; spatial blast radius depends on how far `Δz` propagates in `K5`. | `MEASURED (face2_continent, seed 14, hydro_promote)`: unconstrained naive pre-`K5` edits (`m2_naive`) dirtied `313` (`grand_river`) and `371` (`north_diversion`) production `K7` tiles (`768×768`) on `Face 2`; `INFERRED` staleness behaviour from `regions_file.rs` line 483 (`WDEF-019`). | Multi-edit stacking and orphaned edits were `NOT TESTED`. |
| **X1** | Not addressed (flagged) | Straight `~220 km` rain-band stripes aligned to a coarse face lattice. | `orography.rs` (`LAND_CELLS = 64`, `~156 km/cell`) computes `wind_at` via finite-difference gradients over bilinearly interpolated cells. | `INFERRED` from inspecting `crates/generators/src/orography.rs` lines 22, 160 (`main` `47350b78`). | Not experimentally isolated (`NOT TESTED`). |

---

## 3. Constraints

| ID | What it means for this problem |
|---|---|
| **C1** | **Bit-exact across machines and thread counts (`CON-14`):** Every routing, flood, erosion, interpolation, and graph-serialization kernel must use deterministic transcendental math (`libm`), fixed visiting orders, and thread-count-independent reduction so `1 thread == N threads` to the exact IEEE-754 bit (`crates/generators/src/bake/mod.rs` lines 4–6). |
| **C2** | **Independent of tiling and region borders (`CON-30`):** Any cell or site computed inside overlapping regional windows or adjacent `768×768` `K7` tiles must produce bit-identical geometry and heights strictly inside its halo margin, with zero visible tile seams (`crates/cache/src/region_bake.rs` line 36, `G-PART`). |
| **C3** | **Incremental result equals a fresh bake (`CON-29`):** Re-baking only invalidated tiles or regions after an edit must match a fresh bake from scratch on the same `WorldDefinition` (`crates/generators/src/bake/channel_graph.rs` line 6; `crates/generators/src/lake_water.rs` line 80). |
| **C4** | **Works across cube faces:** The cube-sphere has 6 faces (`Face(0..5)`, `TangentWarp`, ADR 0003); global erosion and continental rivers must eventually route and interpolate continuously across face edges (`Grid::cube`, `GEN-144`, lifting `region_bake.rs`'s `FACE_EDGE_CELLS = 4` restriction). |
| **C5** | **Planet bake within 12 GB RAM and an acceptable time:** A full Earth bake at `12,288`/face regional (~`906M` cells across 6 faces, ~`270M` active land cells via `Grid::compact_cube`, `GEN-147`) and `98,304`/face local (`16,384` `K7` tiles/face) must stream or partition within a `12 GB` RAM ceiling without making regional/planet bakes prohibitively slow. |
| **C6** | **Stored formats and runtime cost:** Must remain compatible with existing `kind 13` `L` tiles (`0.25 m` `i16` quantization, `bake/tile.rs`), `kind 19` lakes, `kind 20` river graphs, and the runtime surface read `B + kernel_read(L) + LocalRelief` (`e3p`, `ADR 0144`) without increasing runtime GPU/frame cost. |
| **C7** | **River graph contract `GEN-189` (levels `814 m` and `101.8 m` only):** Emitted river graphs must populate `planet_generators::bake::river_graph::Graph` (`Level::H1` at `814 m` and `Level::L` at `101.8 m` only), pass `river_graph::validate` with zero violations (monotone `0.5 m` beds, exact confluence conservation of `a_geo`/`a_run`/`q`/`q_w`, unique canonical IDs), and round-trip `Graph::canonical()` / `Graph::parse()`. |
| **C8** | **Relief, lake rims and closed basins do not get worse:** Eliminating grid artifacts or editing rivers must not flatten `2 km` / `10 km` topographic relief (`window_reads::relief_percentiles`), breach protected lake rims (`TEST-183`), or increase closed-basin share/fill depth beyond production baseline. |

---

## 4. Solution

### Pipeline Table

| Step | Replaces, changes or adds to K1–K8 | Input | Output | Problem IDs addressed | Works without the other steps? | Code file |
|---|---|---|---|---|---|---|
| **S1. Coarse Continental Preview** | Adds (pre-`K5` authoring preview) | `K2`/`K3` sampled on `512×512` Voronoi (`dx = 9.77 km`) | Eroded preview `z_m0`, `area_mfd`, baseline basins `B1–B6` | P8, P9 | Yes (standalone fast preview) | `code/crates/cache/examples/hydro_promote/cascade.rs` (`load_or_build_continent`) |
| **S2. Physics-Snapped Soft River Primer & Basin Locks** | Adds (between `K3` and `K5`) | `RiverPrimerSpec` (`waypoints`, `BasinRole`), preview `z_m0`, `area_mfd`, `K` | Snapped path, soft valley seed `zb_p`, early `k_boost`, divide blend mask `lock_blend` | P8, P9, P10 | Partially (can feed square `K5` too, as tested in `PROD_M3b`, but inherits P1–P3 grid artifacts) | `code/crates/cache/examples/hydro_promote/primer.rs` (`route_primer_path`, `prepare_soft_primer_inputs`) |
| **S3. `814 m` Blue-Noise Voronoi `K5`** | Replaces `K5` (`region_front_with` D8 carve) | `K3 Base B`, `K2` (`K`, `U`, `runoff_w`), optional S2 primer + continental inflow | Eroded `814 m` Voronoi heights `z_814`, `area_814_mfd`, delta `d814` | P1, P2, P8 | Yes (can feed `102 m` `K7` directly as in Cycle 1 `P2b`, though `R10/R2` and `FFT102` are weaker without S4) | `code/crates/cache/examples/hydro_promote/voronoi.rs` (`VoronoiGrid::build`, `solve_voronoi_k5`) |
| **S4. `204 m` Intermediate Voronoi** | Adds (between `K5` and `K7`) | `K3 Base B`, `d814` via Wendland `C²` MLS, inherited `a814`/`q814` | Eroded `204 m` Voronoi heights `z_204`, delta `d204` | P1, P2, P6 | Needs S3 (or coarse delta) for macro drainage; can run without S5 (`C2b`) with slightly softer `102 m` gullies | `code/crates/cache/examples/hydro_promote/cascade.rs` (`run_multiscale_m3b_cascade`) |
| **S5. Receiver-Free `102 m` `K7` (`kind 13`)** | Changes `K7` (`k7_tile` D8 carve → MFD + 9-pt diffusion; keeps `thermal`, `deposit`, `spread_pits`, `quantise`) | `B + MLS(d204)` on `102 m` grid | Standard `0.25 m` `i16` `kind 13` `L` tiles | P3, P6 | Yes (improves `102 m` ribs even on S3 alone, as in `C2a`, but needs S4 to prevent `814 m` dimples) | `code/crates/cache/examples/hydro_promote/voronoi.rs` (`run_k7_mfd_sharp`) |
| **S6. Canonical `GEN-189` River Graph Extraction** | Changes `K6` (`ChannelGraph` → Voronoi `river_graph::Graph`) | Eroded `814 m` and `204 m` Voronoi `z`, `rw`, `runoff_m_per_s` | Validated `river_graph::Graph` (`kind 20`, 0 violations) | P4 (monotone beds), P7 | Yes (runs on any `VoronoiGrid` surface) | `code/crates/cache/examples/hydro_promote/graph_bridge.rs` (`extract_voronoi_hydro`, `build_and_validate_canonical_graph`) |
| **S7. Runtime Sub-Cell Smooth-Min River Bed** | Adds to `K8`/`K11` (post-`e3p`, no `K7` raster burn) | `B + kernel_read(L)` (`e3p`) + `204 m` vector river polylines & `Q_w` | Sub-cell smooth-min bed indentation (`W = 7.2 √Q_w`, ADR 0114) | P6, P8 (local) | Needs S6 vector graph | `code/crates/cache/examples/hydro_promote/graph_bridge.rs` (`apply_subcell_river_bed`) |

### Explicit Changes to `K5`, `K6`, and `K7`
- **`K5` (`region_front_with` / `bake/round.rs`, `bake/route.rs`, `bake/carve.rs`):**
  - Replace the regular `814 m` square grid and jittered-D8 single-receiver carve with a deterministic blue-noise Voronoi–Delaunay mesh (`VoronoiGrid::build`, seeded from global `(seed, face, gx, gy)` with 1 local Lloyd pass in fractional `(fx, fy)` coordinates).
  - Replace 1D D8 stream power with implicit MFD-DAG stream power (`mfd_p = 1.25`) + nonlinear ridge-preserving finite-volume Voronoi diffusion (`diff_kappa = 0.045–0.05`, suppressed on steep convex crests `max_slope > 0.14`) + Voronoi steepest-descent depression breach (`500 m` cap).
  - Accept optional pre-`K5` soft river primer (`zb_p` valley seed, early-round `k_boost` in rounds `0..1`, free erosion in rounds `2..3`, post-`K5` smooth divide lock `lock_blend` outside active donor basins).
  - Insert an intermediate `204 m` Voronoi cascade (`2 rounds × 3 steps`, incise-only, capped at `120` cells) transferred via Wendland `C²` linear MLS (`R = 1.75–1.80` Voronoi cells).
- **`K6` (`bake/hydro.rs`, `bake/river_graph.rs`):**
  - Extract single-flow steepest-descent river topology (`a_geo`, `a_run`, `q_w` in `m³/s`, Strahler order, monotone `0.5 m` bed codes) directly on the Voronoi mesh and emit canonical `river_graph::Graph` (`GEN-189`), leaving `K7` channel burn off (ADR 0132).
  - **Note on `C7` deviation:** The prototype extracted `Level::H1` at `814 m` (`12,288`/face) and used `Level::L` to store the `204 m` (`49,152`/face) graph rather than `101.8 m` (`98,304`/face), and validated against Voronoi-Delaunay adjacency rather than strict 8-connected square adjacency.
- **`K7` (`bake/k7.rs`):**
  - Replace `RegionField::at` Catmull-Rom upsampling of `814 m` `ΔR` with Wendland `C²` MLS evaluation of `204 m` Voronoi `ΔR`.
  - Replace D8 single-receiver local carve with receiver-free MFD-implicit carve (`mfd_p = 1.35`, `2 rounds × 3 steps`, `max_area = 72` cells) + light 9-pt Mehrstellen diffusion (`kappa = 0.028`).
  - Keep production `thermal` (`160` passes, `k = 1/8`), `deposit_on_own_route` (`Kc = 1e5`, `zeta = 0.5`), `spread_pits` (`0.5 m`, `16` passes), and `0.25 m` `i16` `quantise`/`dequantise` (`kind 13` `L` tiles) unchanged.

### Parameters

| Name | Value | How chosen | Regions tuned on |
|---|---|---|---|
| Voronoi jitter amplitude | `±0.41` cells (`0.82` span) | Manual blue-noise choice to break square lattice without collapsing polygons | `r1h_alpine` |
| Lloyd relaxation passes / weight | `1` pass, step `0.45`, clamp `[0.06, 0.94]` | Chosen in Cycle 1 to regularize polygon areas while keeping site disorder | `r1h_alpine` |
| `K5` (`814 m`) rounds × steps, `k_dt`, `breach` | `4 × 5`, `k_dt = 0.05`, `500 m` | Kept identical to production `K5` defaults (`BAKE_KERNEL_VERSION = 8`) | Production default |
| `K5` (`814 m`) `mfd_p`, `diff_kappa`, `a_hill` | `1.25`, `0.045–0.05`, `10` cells, ridge slope `0.14` | Tuned in Cycle 2 (`C2a`–`C2d`) to recover Cycle 1's `−10%/−13%` relief loss (`diff_kappa` cut from `0.14 → 0.045`) | `r1h_alpine` |
| `204 m` Voronoi rounds × steps, `k_dt`, `mfd_p`, `diff_kappa`, `max_area`, `breach` | `2 × 3`, `0.032`, `1.30`, `0.032`, `120` cells, `140 m` | Tuned in Cycle 2 (`C2b`/`C2c`) to bridge `814 m → 102 m` without over-incising flanks | `r1h_alpine` |
| Wendland `C²` MLS radius `R` | `1.80` (`814→204`), `1.75` (`204→102`) | Tuned in Cycle 2 after `R = 2.1` over-smoothed relief (`P2b`) and `R = 1.55` exposed `814 m` dimples (`C2a`) | `r1h_alpine` |
| `102 m` `K7` MFD `steps`, `kappa`, `max_area`, `thermal` | `2 × 3`, `0.028`, `72` cells, `160` passes | Tuned in Cycle 2 (`C2c`) for lowest `FFT102` (`0.247`) while retaining `R2` relief | `r1h_alpine` |
| Primer router `physics_weight`, `tether`, `Protected` penalty | `2.2`, `0.045·(d/14)²`, `×22.0` (`Donor ×0.82`) | Tuned on `face2_continent` after initial `0.008` tether allowed coastal detours (`sinuosity 2.69`) | `face2_continent` |
| Soft primer envelope width, weight, `k_boost`, `primer_rounds` | `12` cells, `0.88`, `+1.8×` (rounds `0..2`), free rounds `2..4` | Chosen on `face2_continent` so `K5` captures the corridor (`~90–94%` fidelity) without rigid straight walls | `face2_continent` |
| Scoped divide blend `lock_blend` | `smoothstep(0.5, 5.5)` cells (`~50 km`) outside active domain | Chosen on `face2_continent` (`M3b`) to isolate protected basins without hard terrain cliffs | `face2_continent` |

### Constraint Table (`C1`–`C8`)

| ID | Status | Evidence |
|---|---|---|
| **C1** (`CON-14`) | **Met** (in tested window) | `MEASURED (synthetic 96×96 on Face 2, seed 14, hydro_promote/voronoi.rs)`: `verify_con14_and_con30` passed `1 thread == 4 threads` bit-exact (`f64::to_bits()`) across `9,216` Voronoi sites, `solve_voronoi_k5`, and `4,096` MLS reads. Cross-architecture (x86 vs ARM) `NOT TESTED`. |
| **C2** (`CON-30`) | **Met for Voronoi geometry; NOT TESTED for full `K5` solve seams** | `MEASURED (Face 2 shifted 96×96 tiles, seed 14, hydro_promote/voronoi.rs)`: `3,520` shared seam cells agreed with `0 ULP` polygon area diff (`max_area_err = 0.0e0`) and identical neighbor degrees (`max_pos_err = 7.1e-15` in window-relative `px - i`). Full end-to-end `K5`+`K7` cross-tile height continuity across independent tile bakes (`G-PART`) is `NOT TESTED`. |
| **C3** (`CON-29`) | **Violated / Not tested for `M3b` scoped blend; Met for fresh `K5`** | `INFERRED`: `RiverPrimerSpec::content_hash()` (`WDEF-003`) guarantees cache invalidation on edit, so a full fresh bake is deterministic. However, `M3b`'s post-`K5` `lock_blend` (`z_m3b = lerp(z_m3b, z_m0, l)`) depends on prior `z_m0`, meaning a scoped incremental re-bake matches a fresh bake *only* if `z_m0` is defined as the canonical unedited reference pass (costing two `K5` passes on a fresh world). Formal `CON-29` diff test `NOT TESTED`. |
| **C4** (Cube faces) | **Not tested** | `VoronoiGrid::build` operates on single-face rectangular windows (`NOT TESTED` across cube-face edges). |
| **C5** (`12 GB` RAM & time) | **Met regionally; NOT TESTED at planet scale** | `MEASURED (r1h_alpine & f2_m3b_t59_45, seed 14, 4-core Xeon 2.0 GHz)`: `26.2–26.6 s` vs `42.7–45.1 s` production baseline (`1.6–1.7×` faster regionally). **Risk (`INFERRED`):** Full Voronoi CSR (`px, py, area, head, nbr, dist, elen`) takes `~40–56 B/site` (`~11–15 GB` for `270M` active land cells if held in memory simultaneously), so global `K5` would exceed `12 GB` unless streamed/partitioned via `REGION_TILE` (`bake/partition.rs`). |
| **C6** (Formats & runtime) | **Met for `kind 13` `L` & `e3p`; NOT TESTED on GPU** | `MEASURED (r1h_alpine & f2_m3b_t59_45, seed 14, hydro_promote)`: writes unchanged `0.25 m` `i16` `L` tiles (`bake::tile::quantise`/`dequantise`) and reads cleanly through unchanged `kernel_read` (`e3p`). Runtime cost of `apply_subcell_river_bed` in GPU `frame/src/river.rs` is `NOT TESTED`. |
| **C7** (`GEN-189`, `814 m` & `101.8 m` only) | **Partly met / Violated on level pitch & 8-connectivity** | `MEASURED (f2_m3b_t59_45, seed 14, hydro_promote/graph_bridge.rs)`: `river_graph::validate` returned `0` violations and bit-exact `Graph::canonical()` / `Graph::parse()` round-trip on `Level::H1` (`814 m`, `17,228` nodes, `17,087` reaches) and `204 m` (`5,735` nodes, `5,507` reaches). **Violations vs strict `C7`:** (1) `Level::L` was populated at `204 m` (`49,152`/face), not `101.8 m` (`98,304`/face); (2) `Checks::adjacent` used Voronoi-Delaunay adjacency rather than strict 8-connected grid adjacency (`~2%` of Voronoi edges step `(±2, ±1)`). |
| **C8** (Relief, lake rims, closed basins) | **Mixed: Relief met; closed basins regressed on `f2_m3b_t59_45`; lake rims NOT TESTED** | `MEASURED`: Relief kept `102.3–105.8%` on `r1h_alpine` (`C2c` vs `B0_MAIN_K7`) and `98.3–99.5%` on `f2_m3b_t59_45` (`VORO_2L_e3p` vs `PROD_M3b_e3p`). Closed basins (`>1 m`) improved on `r1h_alpine` (`4.7% → 4.1%` vs `B0_MAIN_K7`), **but regressed on `f2_m3b_t59_45`** (`Basin >0.5 m`: `25.9% / 1.33 m → 32.3% / 7.44 m` vs `PROD_M3b`). Lake-rim preservation (`TEST-183`) is `NOT TESTED`. |

---

## 5. Editing model

### What the user edits, at which stage, and what is recalculated
- **Continental / macro scale (pre-`K5` input via `RiverPrimerSpec`):**
  - The user places ordered coarse waypoints (`Vec3` unit directions: source → intermediate controls → target coast) and assigns per-basin roles (`BasinRole::{Free, Donor, Protected}`) on existing major watersheds (`B1–B6`).
  - `RiverPrimerSpec::content_hash()` (`WDEF-003`, `planet_core::hash::hash_u64s`) enters `region_inputs_id`.
  - **Recalculated:** Coarse `K5` preview (`~1 s`), then `814 m` `K5` + `204 m` Voronoi + `102 m` `K7` tiles strictly inside the dirty footprint (`|Δz| > 2 m`), plus `GEN-189` `kind 20` river graphs.
- **Local / reach scale (post-`K5`/`K7` output via `kind 20` vector graph):**
  - Downstream `K8`/`K11` reads continuous `(x, y, bed_m, Q_w)` polylines and applies sub-cell smooth-min bed carving (`apply_subcell_river_bed`, `W = 7.2 √Q_w`) without re-baking `K5` or `K7`. *Note: interactive reach dragging / `WDEF-012` mask editing was not implemented in this prototype (`NOT TESTED`).*

### Preview: time, grid, and prediction accuracy
- **Preview grid & time:** `512×512` blue-noise Voronoi mesh covering `~5,004 km × 5,004 km` (`dx = 9,773 m`). Wall time: **`1.01–1.05 s`** (`hydro_rg.rs`) / **`1.42–1.67 s`** (`hydro_promote/basin_budget.rs`, including RLE raster + K7 tile counting) on 4 Xeon 2.0 GHz threads (`MEASURED (face2_continent, seed 14)`).
- **How well it predicts the final `102 m` result:** Tested on one `156 km` (`2×2` tile) valley window (`f2_m3b_t59_45`) where the continental `M3b` delta and upstream inflow were cascaded down `9.77 km → 814 m → 204 m → 102 m`: the `204 m` river graph aligned with `102 m` `B + L` (`i16`) to `mean |Δz| = 2.54 m` (`p95 = 10.28 m`) and `e3p` to `2.67 m` (`p95 = 10.09 m`), but **mean lateral offset in the lake-trough valley floor was `305–324 m` (`p95 = 448–454 m`)** (`MEASURED (f2_m3b_t59_45, seed 14, hydro_promote)`). Predictive accuracy of continental `Q_w` / basin boundaries against a full-continent `814 m` solve is `NOT TESTED`.

### Locks, conflicts between edits, orphaned edits
- **Basin locks (`BasinRole`):** `Protected` multiplies Dijkstra routing cost by `22×` and excludes that basin from `zb_p`/`k_boost`, blending terrain back to `M0` over a `~50 km` divide band. `Donor` gives a `0.82×` routing preference and keeps the basin inside the active re-bake zone.
- **Physical conservation constraint observed:** Locking a basin does not preserve water globally — it shifts capture to other free basins or shrinks the new river (`MEASURED`, `face2_continent`, `basin_budget.rs`).
- **Conflicts between multiple edits & orphaned edits:** `NOT TESTED`. Only single-primer edits were run; multi-primer priority merging (`ItemSpec::priority`) and orphaned-basin re-binding when an upstream edit moves an outlet are unimplemented.

### Per-edit tests (`face2_continent`, Seed `14`)

| Region & Preset | Cases | Best / Controlled Result | Worst Case / Failure Observed | Label & Script |
|---|---|---|---|---|
| `face2_continent` · `grand_river` (`P0(372,118)→P1(286,184)→P2(176,208)`) | `5` modes (`hydro_rg`) + `8` lock configs (`basin_budget`) | `prot_b3_b5`: `634k km²` (`25,218 m³/s`), `B3 −0.5%`, `B5 0.0%`, `B1 −19.1%`, cut `2,875 m`, sinuosity `1.54`, `146` dirty `K7` tiles (`−51%` vs `free`). `M3a`: `60` auto-captured tribs, `94.0%` fidelity. | `m1_post` (C2): narrow `65.7k km²` slot, `4,592 m` peak cut, `21` tribs. `m2_naive` (C3): `4,592 m` peak cut, sinuosity `1.07`, `313` dirty tiles. `prot_b3` alone: forced headwater detour (`sinuosity = 2.20`) that doubled `B1` loss (`−19.1% → −42.8%`) and stole `15.1%` from `B5`. | `MEASURED (face2_continent, seed 14, hydro_rg.rs & hydro_promote)` |
| `face2_continent` · `north_diversion` (`(418,148)→(326,108)→(204,128)`) | `8` lock configs (`basin_budget`) | `prot_b3_b5`: `1,072k km²` (`32,660 m³/s`), `B3 −3.7%` (down from `−62.0%`), `B5 −1.0%`, cut `904 m`, `155` dirty `K7` tiles. | `prot_b1_b3`: path forced into extreme `sinuosity = 2.22`, caused `B3` to *gain* `+21.1%` via unintended capture and `B5 −12.0%`, increasing dirty tiles to `245`. | `MEASURED (face2_continent, seed 14, hydro_promote)` |
| `face2_continent` · `south_rift` (`(280,280)→(218,340)→(88,382)`) | `8` lock configs (`basin_budget`) | `free`: `503k km²` (`8,316 m³/s`), cut `3,627 m` (vs `5,241 m` naive), sinuosity `1.42`, `287` dirty `K7` tiles. | `B1`/`B3`/`B5` locks did not cover the southern donor basins (`B2`/`B4`), so `prot_b3`/`prot_b1`/`prot_b5` only reduced dirty tiles (`287 → 169`) without protecting `B2`/`B4`. | `MEASURED (face2_continent, seed 14, hydro_promote)` |

![Continental M2 naive cut vs M3a soft pass](images/04_continent_M2_naive.png)
![Continental M3a soft physics primer](images/05_continent_M3a_soft.png)
![Continental M3b Basin #3 protected piracy map](images/06_continent_M3b_piracy.png)
![Continental M3b elevation delta and downstream starvation](images/07_continent_M3b_dz.png)

---

## 6. Results

### Standard Comparison Metrics (`M1`–`M8`)

*(Matches `results/tables/standard_metrics_m1_m8.csv`. Hardware for all `M8` timings: 4 vCPU Intel Xeon @ `2.00 GHz`, `15 GiB` RAM, Ubuntu 24.04, `rustc 1.100.0 --release`, `4` threads.)*

| Region (face, seed, regional cells) | Split | Metric | Stage | Baseline | Result | Label | Script |
|---|---|---|---|---|---|---|---|
| `r1h_alpine` (`F1`, `S14`, `8352..=8543 × 768..=959`, `m=128`) | Tuned on | **M1** Longest straight river (`<250 m`, km) | Any | not measured | not measured | `NOT TESTED` (run vector polyline straight-run scan over exported `rivers.csv`) | — |
| `r1h_alpine` (`F1`, `S14`, `8352..=8543 × 768..=959`, `m=128`) | Tuned on | **M2** Direction bias (`±10°` of `0/45/90/135`) | Any | not measured | not measured | `NOT TESTED` (only `±7.5°` `GradEx` measured below; run `±10°` bin on exported `.height.f32`) | — |
| `r1h_alpine` (`F1`, `S14`, `8352..=8543 × 768..=959`, `m=128`) | Tuned on | **M3** `X8` (`all`, `cx` / `cv`) | `K5` (`S0`) | `+0.68` (`+0.60` / `+0.74`) [`B0_MAIN`] | `+0.15` (`+0.11` / `+0.19`) [`C2c_VORO_2L_K7`]; `+0.05` (`+0.08`/`+0.03`) [`P2b`] | `MEASURED (r1h_alpine, seed 14, hydro_proto.rs & hydro_c2.rs)` | `hydro_c2.rs` |
| `r1h_alpine` (`F1`, `S14`, `8352..=8543 × 768..=959`, `m=128`) | Tuned on | **M4** Relief kept at `2 km` / `10 km` (`p50`, `%` of `B0_MAIN_K7`) | `K7` (`B+L`) | `100%` / `100%` (`224 m` / `795 m`) | `105.8%` / `102.3%` (`237 m` / `813 m`) [`C2c_VORO_2L_K7`] | `MEASURED (r1h_alpine, seed 14, hydro_proto.rs & hydro_c2.rs)` | `hydro_c2.rs` |
| `r1h_alpine` (`F1`, `S14`, `8352..=8543 × 768..=959`, `m=128`) | Tuned on | **M5** River length bed `>5 m` above lowest upstream (`%`) | Any | not measured | not measured | `NOT TESTED` (run upstream-min bed audit on exported `rivers.csv`) | — |
| `r1h_alpine` (`F1`, `S14`, `8352..=8543 × 768..=959`, `m=128`) | Tuned on | **M6** Land `>5 m` below lowest exit (`%`, lakes) | Any | not measured | not measured | `NOT TESTED` (only `>1 m` pit share measured below; run `>5 m` flood check on `.height.f32`) | — |
| `r1h_alpine` (`F1`, `S14`, `8352..=8543 × 768..=959`, `m=128`) | Tuned on | **M7** Lake share (`%`) | `K6` | not measured (`31` lakes in `hydro_lab`, area `%` not logged) | not measured (lakes not run on Voronoi) | `NOT TESTED` (run `lakes_from_hydro` on `C2c` surface) | — |
| `r1h_alpine` (`F1`, `S14`, `8352..=8543 × 768..=959`, `m=128`) | Tuned on | **M8** Processor time per region (`4` threads, Xeon 2.0 GHz) | `K5+K7` | `45.07 s` (`hydro_lab` full `k7_tile`) / `19.8 s` (`hydro_proto` single-window) | `26.2 s` [`C2c_VORO_2L_K7`]; `38.4 s` [`C2d_VORO_3L_PURE`] | `MEASURED (r1h_alpine, seed 14, hydro_lab.rs, hydro_proto.rs, hydro_c2.rs)` | `hydro_c2.rs` |
| `f2_m3b_t59_45` (`F2`, `S14`, `5664..=5855 × 4320..=4511`, `m=128`) | Unseen (for solver params) | **M1** Longest straight river (`<250 m`, km) | Any | not measured | not measured | `NOT TESTED` (run straight-run scan on exported `rivers.csv`) | — |
| `f2_m3b_t59_45` (`F2`, `S14`, `5664..=5855 × 4320..=4511`, `m=128`) | Unseen | **M2** Direction bias (`±10°`) | Any | not measured | not measured | `NOT TESTED` (run `±10°` gradient bin on exported `.height.f32`) | — |
| `f2_m3b_t59_45` (`F2`, `S14`, `5664..=5855 × 4320..=4511`, `m=128`) | Unseen | **M3** `X8` (`all`, `cx` / `cv`) | `K5` (`S0` / `204 m`) | not measured (only `K7`/`e3p` logged for `PROD_M3b`) | `+0.040` (`+0.03` / `+0.10`) [`VORO_2L_S0`] | `MEASURED (f2_m3b_t59_45, seed 14, hydro_promote)` | `cascade.rs` |
| `f2_m3b_t59_45` (`F2`, `S14`, `5664..=5855 × 4320..=4511`, `m=128`) | Unseen | **M4** Relief kept at `2 km` / `10 km` (`p95`, `%` of `PROD_M3b_e3p`) | Runtime `e3p` | `100%` / `100%` (`481 m` / `1,002 m`) | `98.3%` / `99.5%` (`473 m` / `997 m`) [`VORO_2L_e3p`] | `MEASURED (f2_m3b_t59_45, seed 14, hydro_promote)` | `cascade.rs` |
| `f2_m3b_t59_45` (`F2`, `S14`, `5664..=5855 × 4320..=4511`, `m=128`) | Unseen | **M5** River length bed `>5 m` above lowest upstream (`%`) | `K6` (`H1`/`204 m`) | not measured | `0.0%` on `GEN-189` graph (`0` `BedRise` violations across `17,087` `H1` & `5,507` `204 m` reaches; raw `102 m` terrain bed not measured) | `MEASURED (f2_m3b_t59_45, seed 14, hydro_promote)` | `graph_bridge.rs` |
| `f2_m3b_t59_45` (`F2`, `S14`, `5664..=5855 × 4320..=4511`, `m=128`) | Unseen | **M6** Land `>5 m` below lowest exit (`%`, lakes) | Any | not measured | not measured (only `>0.5 m` regional share measured below; **regressed `25.9% → 32.3%`**) | `NOT TESTED` (run `>5 m` flood check on `.height.f32`) | — |
| `f2_m3b_t59_45` (`F2`, `S14`, `5664..=5855 × 4320..=4511`, `m=128`) | Unseen | **M7** Lake share (`%`) | `K6` | not measured | not measured | `NOT TESTED` (run `lakes_from_hydro` on `VORO_2L` surface) | — |
| `f2_m3b_t59_45` (`F2`, `S14`, `5664..=5855 × 4320..=4511`, `m=128`) | Unseen | **M8** Processor time per region (`4` threads, Xeon 2.0 GHz) | `K5+K7+e3p` | `42.73 s` [`PROD_M3b_K7+e3p`] | `26.55 s` [`VORO_2L_K7+e3p+subcell`] | `MEASURED (f2_m3b_t59_45, seed 14, hydro_promote)` | `cascade.rs` |
| `face2_continent` (`F2`, `S14`, `512×512`, `dx=9.77 km`) | Tuned on (primer) | **M1–M7** | Continental `K5` | not measured (not a `102 m` bake) | not measured | `NOT TESTED` | — |
| `face2_continent` (`F2`, `S14`, `512×512`, `dx=9.77 km`) | Tuned on (primer) | **M8** Processor time per continental solve (`4` threads, Xeon 2.0 GHz) | Continental `K5` | `1.01 s` [`M0_BASELINE`] | `1.03–1.05 s` [`M3a`/`M3b` in `hydro_rg`]; `1.42–1.67 s` [in `basin_budget`] | `MEASURED (face2_continent, seed 14, hydro_rg.rs & hydro_promote)` | `hydro_rg.rs` |

### Study-Specific Metrics (Defined, Calibrated / Uncalibrated, Blind Spots)

- **Custom 1 — `FFT 814` & `FFT 102` (`window_reads::lattice_share`, calibrated: isotropic = `0.222`):** Share of 2D FFT spectral energy near cardinal/diagonal lattice bands at `6..12` L-cells (`~610–1,220 m`) and `2.5..6.5` L-cells (`~255–660 m`). *Cannot detect:* isolated straight diagonal river canyons if overall terrain texture is noisy.
- **Custom 2 — `RMS 814` & `RMS 102` (`window_reads::band_rms`, uncalibrated):** Bandpass topographic roughness (metres) guarding against over-smoothing. *Cannot detect:* whether roughness is natural or grid-aligned.
- **Custom 3 — `GradEx` (`±7.5°` around `0°/45°/90°/135°`, calibrated: isotropic = `0.000`):** Excess gradient-angle share within `±7.5°` of the 8 D8 directions (`min_slope = 0.02` on `z`, `0.008` on `ΔR`). *Cannot detect:* alignment outside `±7.5°` or flat valley floors below `min_slope`.
- **Custom 4 — `Fin X8` (`metric_calibration::lattice_excess_at` on `K7` / `e3p`, uncalibrated on final surface per `M3` note):** Reported here only to show `e3p`'s re-exposure of convex `814 m` peaks (`+0.22 → +0.44` baseline vs `+0.04–+0.08` Voronoi). *Cannot detect:* non-period-8 artifacts.
- **Custom 5 — `Basin >1 m` (`r1h_alpine`, `4×`-downsampled `407 m` grid) & `Basin >0.5 m` (`f2_m3b_t59_45`, `814 m` grid), uncalibrated:** Share of land cells below priority-flood level and mean fill depth (metres). *Cannot detect:* legitimate lakes vs spurious pits.
- **Custom 6 — Vector-to-Terrain Alignment (`mean |Δz|`, `p95 |Δz|`, `lateral offset` in `7×7` local window, uncalibrated):** Compares `204 m` `GEN-189` river vertices to `102 m` terrain (`Strahler ≥ 3`). *Blind spot:* in flat lake troughs (`z ≈ const`), lowest-pixel search drifts to the `7×7` corner (`~300–450 m`).
- **Custom 7 — Continental Edit Metrics (`NewKm2`, `B1Loss`, `B3Loss`, `ColDr%`, `Tribs`, `ValKm2`, `Rebk%` / `K7 tiles`, `MaxCut`, `Sinuosity`, `Fidelity%`, uncalibrated):** Defined in `hydro_rg.rs` and `basin_budget.rs`. *Cannot detect:* sub-`10 km` gorge geometry (checked separately on `f2_m3b_t59_45`).

*(Full per-variant numbers are stored in `results/tables/r1h_alpine_custom_metrics.csv`, `results/tables/f2_m3b_t59_45_custom_metrics.csv`, `results/tables/face2_continent_edit_modes.csv`, and `results/tables/face2_basin_budget_24cases.csv`.)*

#### Key Custom Metric Highlights (`r1h_alpine` & `f2_m3b_t59_45`)
- **`r1h_alpine` (`B0_MAIN_K7` / `e3p` vs `C2c_VORO_2L_K7`, `MEASURED`, `hydro_proto.rs` & `hydro_c2.rs`):**
  - `FFT 814 / 102`: `0.251 / 0.268` (`B0_MAIN_K7`) vs `0.286 / 0.247` (`C2c`) — `C2c` improved `FFT 102` (`−0.021`), slightly higher `FFT 814` (`+0.035`).
  - `RMS 814 / 102`: `8.87 / 3.31 m` (`B0_MAIN_K7`) vs `9.64 / 3.47 m` (`C2c`).
  - `Fin X8 (cx/cv)`: `+0.17 (+0.44 / +0.05)` (`B0_MAIN_e3p`) vs `+0.08 (+0.06 / +0.11)` (`C2c`).
  - `GradEx z / dR (±7.5°)`: `+0.009 / +0.003` (`B0_MAIN_K7`) vs `+0.021 / +0.004` (`C2c`).
  - `Basin >1 m / fill`: `4.7% / 0.5 m` (`B0_MAIN_K7`) vs `4.1% / 0.5 m` (`C2c`).
- **`f2_m3b_t59_45` (`PROD_M3b_e3p` vs `VORO_2L_e3p` / `VORO_2L_SUBCELL`, `MEASURED`, `hydro_promote/cascade.rs`):**
  - `Fin X8 (cx/cv)`: `+0.128 (+0.19 / +0.06)` (`PROD_M3b_e3p`) vs `+0.030 (+0.04 / +0.08)` (`VORO_2L_e3p` & `SUBCELL`).
  - `FFT 814 / 102`: `0.271 / 0.242` (`PROD_M3b_e3p`) vs **`0.281 / 0.276` (`VORO_2L_e3p` — regression on `FFT102`)**.
  - `Basin >0.5 m / fill (814 m)`: `25.9% / 1.33 m` (`PROD_M3b`) vs **`32.3% / 7.44 m` (`VORO_2L` — clear regression)**.
  - `204 m` `GEN-189` alignment (`21,649` samples): `mean |Δz| = 2.54 m` (`p95 = 10.28 m`) vs `K7 i16`; `2.67 m` (`p95 = 10.09 m`) vs `e3p`; `2.63 m` (`p95 = 10.85 m`) vs `e3p + SubCell`; lateral offset `305.6–324.3 m` (`p95 = 448.0–454.2 m`).

![r1h_alpine baseline grid artifacts at 1x zoom](images/01_r1h_baseline_zoom1x.png)
![r1h_alpine Cycle 2 flank comparison](images/02_r1h_c2_compare_zoomA_flank.png)
![r1h_alpine Cycle 2 alpine comparison](images/03_r1h_c2_compare_zoomB_alpine.png)
![f2_m3b_t59_45 102m gorge production square e3p](images/08_f2_102m_prod_e3p.png)
![f2_m3b_t59_45 102m gorge Voronoi 2L e3p](images/09_f2_102m_voro_e3p.png)
![f2_m3b_t59_45 102m gorge Voronoi + GEN-189 vector RG](images/10_f2_102m_voro_rg.png)

---

## 7. Limits and corrections

### Known Regressions
1. **Closed-basin share & depth regressed on `f2_m3b_t59_45` (`MEASURED`, `cascade.rs`):** `VORO_2L` `814 m` grid increased `Basin >0.5 m` from `25.9% / 1.33 m` (`PROD_M3b`) to **`32.3% / 7.44 m`** because `VoronoiGrid::priority_flood` lacks `GEN-173` Euclidean flat grading and MLS resampling from irregular Voronoi sites back onto `814 m` creates shallow ripples in flat lake troughs.
2. **`FFT 102` and `FFT 814` regressed on `f2_m3b_t59_45` and `FFT 814` slightly on `r1h_alpine` (`MEASURED`):** On `f2_m3b_t59_45`, `VORO_2L_e3p` had `FFT 102 = 0.276` vs `PROD_M3b_e3p = 0.242` (likely because `VORO_2L_K7` runs `2×3` MFD steps on the `102 m` square grid without `r1h_alpine`'s steeper slopes). On `r1h_alpine`, `FFT 814` was `0.286` (`C2c`) vs `0.251` (`B0_MAIN_K7`), and `GradEx z` was `+0.021` vs `+0.009`.
3. **Strict `C7` (`GEN-189`) level & adjacency mismatch (`MEASURED`, `graph_bridge.rs`):** `Level::L` graph was emitted at `204 m` (`49,152`/face) with Voronoi adjacency instead of `101.8 m` (`98,304`/face) with strict 8-connected adjacency.
4. **Lateral vector offset in flat troughs (`MEASURED`, `cascade.rs`):** `mean 305–324 m` (`p95 = 448–454 m`) on `f2_m3b_t59_45` where valley floors sit in flat lake depressions.
5. **Protected-basin lock side effects (`MEASURED`, `basin_budget.rs`):** Locking a single basin (`prot_b3` on `grand_river`) forced a `sinuosity = 2.20` headwater hook that worsened `B1` loss (`−19.1% → −42.8%`) and stole `15.1%` from `B5`. On `north_diversion`, `prot_b1_b3` pushed sinuosity to `2.22` and caused `B3` to *gain* `+21.1%` via unintended capture.
6. **`C2a_VORO_SHARP` single-level tight MLS regression (`MEASURED`, `hydro_c2.rs`):** Tightening MLS radius to `R = 1.55` on 1-level `814 m` Voronoi drove `S0 X8` back up to `+0.58` and `Basin >1 m` to `8.9% / 1.7 m`.

### Untested Areas & Cheapest Disproving Test

| Untested Area | Cheapest Test That Could Disprove the Approach |
|---|---|
| **Lowland / coastal plains & flat alluvial deltas** (`r3b_lowland` sub-window was 100% ocean) | Pick one 100%-land lowland window from `crates/cache/data/g3-windows.toml` (`R3b` land tiles), run `C2c_VORO_2L_K7` vs `47350b78` (`margin = 200`), and measure `M1`–`M7`; failure if `M6 > baseline` or braided/meandering channels collapse into pits. |
| **Lake-rim preservation (`TEST-183`, `bake/lakes.rs`)** | Run `lakes_from_hydro` on `r1h_alpine` and `f2_m3b_t59_45` after `C2c` Voronoi solve; check rim height delta and `M7` lake share vs production `47350b78`. |
| **Cube-sphere cross-face seams (`C4`) & full-region `CON-30` (`G-PART`)** | Run two overlapping `2×2` tile `C2c` bakes (shifted by `1` tile) and measure max `|z_A - z_B|` on the shared `768×768` tile; separately build `VoronoiGrid` straddling a `Face 0 / Face 2` edge. |
| **Planet-scale RAM ceiling (`C5`, `≤ 12 GB`)** | Measure peak RSS of partitioned `REGION_TILE = 256` streaming Voronoi `K5` over one full cube face (`12,288²`) using `Grid::compact_cube` landmask. |
| **Multi-primer stacking, `CON-29` incremental equivalence, and post-`K5` reach editing** | Place two crossing `RiverPrimerSpec` items on `face2_continent`, compare incremental scoped re-bake vs fresh bake (`CON-29`), and test local reach bend edit on `kind 20` without `K5`. |
| **Missing standard metrics (`M1`, `M2`, `M5` baseline, `M6`, `M7`) & `margin = 200`** | Run a `margin = 200` comparison script on `r1h_alpine` + 1 lowland window computing exact `M1`–`M8`. |

### Rejected Alternatives

| Idea | Region | Why Rejected |
|---|---|---|
| **`P1a / P1b` (Square-grid MFD-implicit + 9-pt Mehrstellen diffusion)** | `r1h_alpine` | `MEASURED` & `JUDGED BY EYE` (`hydro_proto.rs`): lowered `S0 X8` (`+0.68 → +0.16`), **but** retained the dead-straight `45°` trunk and `0°` horizontal notch while losing `19%` `R10` (`795 → 641 m`) and `32%` `R2` (`224 → 153 m`) relief. |
| **`P3a` (4-level square-grid multigrid `814→407→204→102 m`)** | `r1h_alpine` | `MEASURED` & `JUDGED BY EYE` (`hydro_proto.rs`): kept the exact same `0°`/`45°` square-grid creases, over-smoothed fine detail (`RMS 102 = 0.87 m`, `−74%`), and raised `GradEx z` to `+0.060`. |
| **`P3b` (Continuous-coordinate inertia hydraulic droplets)** | `r1h_alpine` | `MEASURED` (`hydro_proto.rs`): stalled in depressions (`Basin >1 m = 9.5% / 7.0 m`, `14×` worse fill depth), flattened gentle flanks (`R2 = 114 m`, `−49%`), and is path-order dependent (poor fit for `CON-30`). |
| **`C2a_VORO_SHARP` (1-level `814 m` Voronoi + tight MLS `R=1.55`)** | `r1h_alpine` | `MEASURED` (`hydro_c2.rs`): re-exposed `814 m` Voronoi dimples (`S0 X8 = +0.58`) and doubled closed basins (`8.9% / 1.7 m`). |
| **`C2d_VORO_3L_PURE` (Pure 3-level Voronoi `814→204→102 m`)** | `r1h_alpine` | `MEASURED` (`hydro_c2.rs`): marginally lower `Fin X8` (`+0.07` vs `+0.08`) and `Basin` (`3.7%` vs `4.1%`), but `1.5×` slower (`38.4 s` vs `26.2 s`) with worse `FFT 102` (`0.271` vs `0.247`) than `C2c`. |
| **`M1_POST_K5` (River graph as `K5` output only)** | `face2_continent` | `MEASURED` (`hydro_rg.rs`): fast (`0.00 s`, `45` dirty tiles), but carved a `65.7k km²` artificial slot (`10×` narrower than `M3a`) with only `21` tributaries and ungraded cliffs (`P8`). |
| **`M2_NAIVE_PRIMER` (Hard primer drawn on raw `K3 Base B`)** | `face2_continent` | `MEASURED` (`hydro_rg.rs`): sawed straight (`sinuosity = 1.07`) through `4,575–4,592 m` peaks with `313` dirty tiles and uncontrolled basin piracy (`P8`, `P9`). |

### Corrected Numbers

| Metric / Region | Old Value | Final Value | Reason |
|---|---|---|---|
| `r3b_lowland` (`hydro_lab.rs`) | `X8 = NaN` | Dropped (untested) | Sub-box `i=10080..10271, j=8448..8639` (`Face 2`) was 100% ocean (`task-173.log`). |
| `face2_continent` `M3a`/`M3b` `NewKm2`, `Fidel%`, `Sinu` (`hydro_rg.rs`) | `NewKm2 = 6,909 km²`, `Fidel = 0%`, `Sinu = 2.69`, `B3Loss = −132.6%` (`task-353.log`) | `M3a`: `745,633 km²`, `94.0%`, `1.56`, `B3Loss = 34.8%`; `M3b`: `745,535 km²`, `89.4%`, `2.07`, `B3Loss = 4.3%` (`task-417.log`) | Fixed 3 bugs: (1) `dijkstra_leg` allowed intermediate coastal cells causing northern coastal breakout; (2) `nearest_outlet` picked an offshore cell blocking `leg2`; (3) emergent outlet detector radius (`4.5` → NW bay search) missed the natural pass exit `(198, 147)`. |
| `face2_continent` `M3b` `Rebk%` (`hydro_rg.rs`) | `39.0%` (`task-353.log`) | `6.5%` (`task-417.log`) | Replaced per-step `lock_w` against `z_m0` (which perturbed early K5 rounds) with post-`K5` smooth divide blending outside the active edit domain. |
| `CON-30` tile-seam area error (`hydro_promote/voronoi.rs`) | `area_err = 1.16e-10`, `pos_err = 8.88e-16` | `area_err = 0.0e0` (`0 ULP`), `max_pos_err = 7.1e-15` (`task-525.log`) | Fixed floating-point origin subtraction `(i + fx) - i` by clipping Voronoi polygons strictly in fractional `(fx, fy)` coordinates. |
| `f2_m3b` cascade target box (`hydro_promote/cascade.rs`) | `tiles 50..51 × 50..51` (`t50_50`, `task-503.log`, `Basin = 32.6% / 2.68 m`, `Q_w = 53,104 m³/s`) | `tiles 59..60 × 45..46` (`t59_45`, `task-525.log`, `X8 = +0.030`, `Basin = 32.3% / 7.44 m`) | Moved target box inland (`z_m3b >= 180 m`) to avoid sea-level coastal estuary flats where `0.25 m` quantization dropped floodplain cells `<= 0 m`. |
| `face2_continent` `basin_budget` `B1`/`B3`/`B5` % losses (`task-503.log`) | `0.0%` for `grand_river` & `north_diversion` | `grand_river free`: `B1 −19.1%`, `B3 −34.8%`; `prot_b3_b5`: `B3 −0.5%`, `B5 0.0%` (`task-525.log`) | Replaced fragile rank-ordered `top_basins[0..6]` (which shuffled after adding `face` into `hash_global_unit`) with geographic outlet-zone selection. |

---

## 8. Summary

- **Solved (on tested regions):** `P1` (ruler-straight trunks eliminated by eye), `P2` (`S0 X8` `0.68→0.15`, `e3p` `cx` `0.44→0.06` on `r1h_alpine`; `0.19→0.04` on `f2_m3b_t59_45`), `P3` (`102 m` comb ribs removed on `r1h_alpine`), `P8` (`~1 s` coarse preview + soft physics primer cuts barrier `−1,700 m` and sculpts full valleys).
- **Partly solved:** `P4` (monotone `GEN-189` beds; baseline `M5` untested), `P6` (`204 m` bridge + runtime sub-cell bed), `P7` (`GEN-189` `0` violations at `814`/`204 m`, not `101.8 m` or cross-face), `P9` (`BasinRole` locks cut `B3` loss `8–70×`, but water conservation shifts losses to free basins and causes downstream starvation), `P10` (`K7` re-bake cut `2–3×` to `105–146` tiles; multi-edit stacking untested).
- **Not addressed:** `P5` (lakes / `TEST-183`), `X1` (`orography.rs` `LAND_CELLS = 64`).
- **Strongest result:** `C2c` (`814→204 m` Voronoi + receiver-free `102 m` `K7`) cut `X8` `4.3×` (`+0.128→+0.030`), kept `98–106%` relief, ran `1.6×` faster (`26.6 s` vs `42.7 s`), and passed `CON-14`, `CON-30` (`0 ULP` geometry), and `GEN-189` (`0` violations) while writing unchanged `kind 13` tiles.
- **Largest cost:** Full-planet `814 m` Voronoi CSR takes `~40–56 B/site` (`~11–15 GB` for `270M` land cells), requiring partitioned/streamed `K5` to stay within `12 GB` RAM (`C5`), and `M3b` scoped locking needs `z_m0` reference terrain (`C3`).
- **Largest unknown:** Behaviour on flat lowlands/deltas, lake rims (`TEST-183`), cross-face seams (`C4`), and why `f2_m3b_t59_45` closed basins regressed (`25.9% → 32.3%`, fill `1.33 → 7.44 m`) without `GEN-173` flat grading.
