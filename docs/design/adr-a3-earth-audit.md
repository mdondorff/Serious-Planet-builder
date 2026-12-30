# ADR `0001..0134`, `A3`, and Post-`#1222` `ADR 0108` Conformance Audit

Status: audit note, non-normative (`ag2-antigravity`, 2026-12-06, base `7dc8187a`). Companion to `ADR 0078`, `ADR 0108`, `SPIKE-103` (`spikes/earth-constants/results/results.md`, `#1222`), and `docs/design/terrain-target.md` (`A3`). Read-only audit: no accepted ADR or generator kernel was edited here (`ADR 0078` point 8, `docs/routing.md` rule 19).

## 1. Executive Summary
- **ADR index inventory (`docs/adr/README.md` vs `docs/adr/0001..0134`):** 128 ADR files match 128 rows (`0095`, `0123`–`0127` documented as unused/parked); **0 broken markdown links**. Concrete sync gaps: 1 direct post-`0118` README omission (`0122` amended by `0133`), 1 reverse omission (`0088:2` omits `0103`), 4 missing backward amendment annotations (`0121 -> 0120`, `0122 -> 0098`, `0103 -> 0102`, `0133 -> README:133`), 23 older back-reference omissions in `README.md`, 32 ADRs missing `## Licences of adopted code or techniques`, 5 ADRs placing `Maintained:` at line 4 instead of EOF (`ADR 0078` point 7), and 7 files with stale/moved repo path citations.
- **`A3` (`docs/design/terrain-target.md`) drift:** §14 stops at `2026-11-12` (`ADR 0119`). Landed ADRs `0122`, `0129`, `0132`, `0133`, `0134`, outcomes `O1`–`O9` (`docs/epics/landform-erosion.md`), and `S-Erosion-8` (`D2` driver channels) diverge from `A3` in 11 sections; notably `RegionLayout::PRODUCTION` (`tile: 768, halo: 64`) differs from `GEN-101` (`3,072`, `128`), and `CarveParams::default().round_f32` is `false` (`bake/carve.rs:95`), though `solve_region` enables it on Earth via `WorldPrecision::apply` (`region_bake.rs:243`, `precision.rs:67-70`).
- **Post-`#1222` `ADR 0108` Earth-literal delta (`744a7dda..7dc8187a`):** 52 files under `crates/generators/src/` changed (`+14,655 / -379` lines) after `SPIKE-103` (`2026-11-06`). New Earth-coupled literals landed in `ice.rs`, `coast.rs`, `classes.rs` (`BandRules`), `shelf.rs`, `erosion.rs` (`CreaseBand::of_the_bake` hardcodes `layer_cell_m: 101.8` m), `water_halo.rs`, `lake_flood.rs`, `bake/{breach,k7,lakes,hydro,build,channel_graph}.rs`. `YEAR_S` disagrees across two modules (`3.1557e7` at `orography.rs:90` vs `31_557_600.0` at `bake/build.rs:30`), `EARTH_RADIUS_M` remains hardcoded across 6 files, and `sea_level = 0.0` is hardcoded in `bake/build.rs`, `ice.rs`, `arid.rs`, `terrain.rs`, and `erosion.rs`.

---

## 2. ADR `0001..0134` vs `docs/adr/README.md` & `ADR 0078` Conformance

### 2.1 High-Priority Status & Amendment Sync Gaps
| Target | Finding | Proposed `ADR 0078` / Index Follow-up |
|---|---|---|
| `0122` / `README.md:133` | `0122:2` notes `; point 1 amended by ADR 0133`; `README.md:133` omits `0133`. | Sync `README.md:133` status column. |
| `0088` / `README.md:100` | `README.md:100` lists `point 4 by ADRs 0099, 0101, 0102 and 0103`; `0088:2` stops at `0102`. | Sync `0088:2` `Status:` line (`CON-23` status-only carve-out). |
| `0120` (`<- 0121`) | `0121:4` states `amends ADR 0120 point 7`; neither `0120:2` nor `README.md:131` notes `0121`. | Add `0121` to `0120:2` and `README.md:131`. |
| `0098` (`<- 0122`) | `0122:4` and `README.md:133` state `amends ADR 0098 point 2`; `0098:2` and `README.md:109` omit `0122`. | Add `0122` to `0098:2` and `README.md:109`. |
| `0102` (`<- 0103`) | `README.md:114` states `amends ADR 0102 point 3's wording`; `0102:2` and `README.md:113` omit `0103`. | Add `0103` to `0102:2` and `README.md:113`. |
| `0021` / `README.md:33` | `0021:2` starts `accepted in part`; `README.md:33` writes `accepted`. | Sync `README.md:33` wording. |
| `0077`, `0081`, `0082` | File `Status:` lines note `superseded in part by 0086`; `README.md:89,93,94` omit `0086`. | Sync `README.md` rows to reflect `0086`. |
| `0028`, `0066`, `0080` | `README.md:40,78,92` uses generic `0088/0089` while file `Status:` lines cite `0089` only. | Tighten `README.md` rows to match file headers. |

Other older ADRs whose file `Status:` notes a later amendment omitted in `docs/adr/README.md`: `0009` (`0017`), `0014` (`0016`), `0018` (`0023, 0066`), `0019` (`0024, 0025`), `0023` (`0066`), `0026` (`0027`), `0033` (`0073`), `0036` (`0057, 0059, 0060`), `0045` (`0062, 0063, 0088, 0089`), `0053` (`0056, 0058`), `0056` (`0058`), `0057` (`0060`), `0066` (`0067, 0068, 0070`), `0076` (`0086, 0089`), `0083` (`0092`), `0084` (`0086`), `0094` (`0093`), `0101` (`0109`), `0102` (`0108`), `0105` (`0109`). Non-breaking extensions (`0132` on `0129`, `0134` on superseded `0053`) and prototype-scoped `0110`–`0115` intentionally leave older production headers unchanged until the `O8` / A/B gate.

### 2.2 Structure, `Maintained:` Placement, and Stale Repo Paths
- **Missing `## Licences of adopted code or techniques` (32 / 128 ADRs):** `0056`, `0057`, `0096`–`0122`, `0129`, `0130`, `0131`.
- **`Maintained:` header placement drift (`ADR 0078` point 7 asks for EOF; 5 ADRs place it at line 4):** `0060:4`, `0065:4`, `0072:4`, `0086:4`, `0132:4` (all 16 `Maintained:` lines pass `spec-lint` syntax).
- **Stale / unarchived path citations in ADR headers/bodies (0 broken markdown links; 5 stale targets + 2 benign):**
  - `0031:2` and `0033:2`: `docs/milestones/M4-report.md` -> moved to `docs/archive/M4/M4-report.md` (single-kind `ADR 0078` `links` PR candidate).
  - `0032:4`: `docs/briefings/sonnet-explorer-m4.md` (missing on disk).
  - `0080:4`: `openspec/changes/m8-relief/proposal.md` and `0081:4`: `openspec/changes/m8-anet-chunk/design.md` (archived/deleted OpenSpec paths).
  - Benign: `0128:20,30` (`docs/milestones/P3.md`, already marked with `[Erratum 2026-11-28]` and `Maintained:`); `0131:15` (`docs/archive/epics/`, future archival folder rule).

---

## 3. `A3` (`docs/design/terrain-target.md`) Conformance & Drift Register

`A3` remains the prototype contract (`docs/design/terrain-target.md:3`); §14 stops at `2026-11-12` (`ADR 0119`). Items below separate accepted-ADR supersessions from open `O6`/`O8`/`O9` implementation drift.

| A3 Section | A3 Contract | Landed Reality at `7dc8187a` | Disposition |
|---|---|---|---|
| §1 (`R4a`/`R4b`) & §5.1–5.2, §5.4 | H0 coarse hydrology + H1 persisted channel graph; rivers active | Multi-scale river graphs parked (`ADR 0129`); `--rivers off` default (`ADR 0132`, `regions_file.rs:355`); H0 not in `region_bake.rs` | Recorded in `ADR 0129`/`0132`; add A3 §14 rows |
| §2 (`K2` -> `K5`) | `K5` reads `K2` lithology, uplift, wind, climate | `solve_region_with` passes K^q (the preset exponent `K5_K_EXPONENT`), the uplift and the discharge weight (`GEN-211`, `S-Erosion-8` `E1`); `Drivers` (`round.rs:38-42`) still lacks layered `K(x, z)` | Drift closed for the drivers by `E1`; layered K open (`O9`, `E2`–`E3`) |
| §3.1 (`L(d)`), §9, §12.1 (`G-SURF`) | Clamped C1 read of `L`; exact at centres to `0.125 m` | `GEN-188` unclamped monotone cubic (`plain`); `ADR 0133` / `GEN-205` blends 4x4 B-spline (`e3p`) away from water (`plain_read: false` default) | Recorded in `ADR 0133`; add A3 §14 row (`G-SURF` gates `plain`) |
| §3.1 (`C(d)`), §12.1 | Unpinned analytic fine-detail octaves | `ADR 0122` / `GEN-187` pins fine detail to 0 at stored sample centres (and river cells) | Recorded in `ADR 0122`; add A3 §14 row |
| §3.1, §5.3, §5.5 (`Lakes`) | Steady-state baked water mask; no live lake flood | `O5` landed `FLAG_BOWL` (`GEN-167`, `l_writer.rs:535`), runtime `flood_edited` (`GEN-204`, `worldfield.rs:863`), and lake frustum keep (`ADR 0134`, `REND-071`) | Landed (`O5`, `ADR 0134`); bowl holes active in `S-Erosion-8 E4` (`O6`) |
| §3.3 (`K7` burn-in) | Channel burn-in `w = a Q_w^b` + breach | Bypassed when `--rivers off` (`ADR 0132`, `region_bake.rs:321`); `GEN-206` (`l_writer.rs:479,514`) adds post-K7 lake rim floor `level + 0.376 m` | Recorded in `ADR 0132` / `GEN-206`; add A3 §14 row |
| §4.1 & §6.7 (`K7` tiling) | `GEN-101` `3,072 x 3,072` tile, `128`-cell halo | `RegionLayout::PRODUCTION` (`regions_file.rs:51-52`) uses **`tile: 768, halo: 64`** (`128` tiles/edge, `margin: 200`, `rounds: 4`) | Recorded in `GEN-101` (`S-Erosion-9` `S1`: the spec states the layout's tile and halo) |
| §4.2 & §6.1 (`Region scope`) | Whole connected landmass across cube faces | Single-face boxes (`FACE_EDGE_CELLS = 4`, `window_cut: true`, `region_bake.rs:140,240`) | Recorded in `ADR 0132` point 5; face edges parked (`REND-063`) |
| §6.5–6.6 (`Memory` & `Re-solve`) | Compact resident route; catchment memo for L2 | Partitioned rounds (`REGION_TILE = 256`, `RoundCache::without_memory()`, `region_bake.rs:249-252`, `GEN-192`) | Open drift: L2 / edit re-solve deferred to `O8` (`ADR 0129` point 4) |
| §7.1–7.4 (`Below-erosion edits`) | Automatic catchment L2 re-bake & swap | `WorldTerrain::set_definition` swaps definition + `refresh_flood()` only (`worldfield.rs:746-753`) | Open drift: deferred to `O8` |
| §8 & §9 (`round_f32`) | Narrow `z` to `f32` between rounds (`A3 §9:531,541`) | `CarveParams::default().round_f32` is `false` (`bake/carve.rs:95`), while `solve_region` enables it on Earth via `WorldPrecision::apply` (`region_bake.rs:243`, `precision.rs:67-70`) and `PlanParams::base` sets `true` (`bake/build.rs:60`) | Matches `A3 §9` on Earth (`WorldPrecision::apply`); watch callers using raw `CarveParams::default()` |
| §10 (`Store budget`) | Whole-planet `B + L + H0 + H1 + round records` (<= 40 GB) | Per-region commits, no H0/round records/H1 graph under `--rivers off`, plus `S-Erosion-8 D2` driver channels (`erosion_depth`, `deposit`, `drainage_area`, `moisture`) | Re-budgeted in `S-Erosion-8 E2` & `O8` |

---

## 4. `ADR 0108` Earth-Specific Literal Audit (Post-`#1222` Delta & Master Lifting Checklist)

`SPIKE-103` (`spikes/earth-constants/results/results.md`, `#1222`, `2026-11-06`) catalogued the pre-`#1222` kernels (`continents.rs`, `global.rs`, `classes.rs`, `orography.rs`, `lithology.rs`, `uplift.rs`, `arid.rs`, `shelf.rs`, `runoff.rs`, `drivers.rs`, `bake/carve.rs`, `bake/thermal.rs`, `bake/tile.rs`). Between `744a7dda` and `7dc8187a`, **52 files under `crates/generators/src/` changed (`+14,655 / -379` lines)**. Tables below list (1) every **new or modified Earth-coupled literal since `#1222`** and (2) the **unwired couplings & parameter-struct readiness** needed for `BasePreset` (`GEN-184`, `docs/parking.md:69-70`).

### 4.1 High-Impact Unfixed Couplings Across `crates/generators/src/`
| Issue | Locations (`7dc8187a`) | Why It Violates `ADR 0108` / `CON-15` |
|---|---|---|
| **6 files hardcoding `EARTH_RADIUS_M` (`6_371_000.0` m)** | `classes.rs:48,219`; `continents.rs:226`; `orography.rs:91,167,400,407,416`; `bake/preview.rs:16`; `manifest.rs:24`; `shape.rs:58,64,209,278` | `ClassSource::new` and `orography` ignore `WorldDefinition::body_radius_m`; only `ErosionGenerator`, `CoastLattice`, `Ring`, `TileGrid`, `FaceSpec`, `Metric`, `GlobalGrid`, and `flood_edited_capped` accept `radius_m`. |
| **Hardcoded `layer_cell_m: 101.8` m** *(post-`#1222`)* | `erosion.rs:279` (`CreaseBand::of_the_bake`) | Assumes Earth radius at `98,304` cells instead of deriving cell size from `self.radius_m` and `layer.cells()`. |
| **Inconsistent `YEAR_S`** *(post-`#1222`)* | `orography.rs:90` (`3.1557e7` s) vs `bake/build.rs:30` (`31_557_600.0` s) | Two different Earth Julian-year constants (`600 s` mismatch); neither read from body state. |
| **Hardcoded `sea_level = 0.0` m** | `bake/build.rs:54,172,291`; `terrain.rs:54`; `erosion.rs:156` (`-200..300` m); `arid.rs:58`; `ice.rs:84` | Ignores `body.<n>.sea.level_m` (which `height_fields.rs:140` already passes to `ErosionField::with_layer`). |
| **`BakeInputs::new` bypasses `WorldDefinition`** | `bake/inputs.rs:31,42,49,112` | Instantiates `ClassSource::new(seed)`, `AridRules::earth()`, `SEASONS`, and `ROCK_K_SCALE` (`1.16`) directly without taking `WorldDefinition` / `GenContext`. |

### 4.2 Post-`#1222` New & Modified Earth-Specific Literals (`744a7dda..7dc8187a`)
Category per `ADR 0108` Decision 4: `Earth state`, `calibration`, `class threshold`, `law (Earth units)`.

| File:line | Symbol / Expression | Default & Unit | Category | Parameter Group |
|---|---|---|---|---|
| `classes.rs:973,975,977` | `RIDGED_WAVELENGTHS_M`, `HILL_WAVELENGTHS_M`, `SLOPE_STEP_M` | `[16,8,4,2,1]` km, `[8,4,2]` km, `3000.0` m (scales by `self.radius_m`, which is hardcoded Earth at `:219`) | `calibration` | `classes` |
| `classes.rs` | `BELT_FOOT_ROUNDED` (GEN-094, 2026-12-29) | 0.3 of a belt's half-width | `calibration` | `classes` |
| `shelf.rs:41-51` | `ShelfProfile::earth()` updated (`passive_width_km: 80.0`, `coast_lattice_cells: 512`, `coast_ramp: 0.01`, `min_sea_m: 5.0`, `min_sea_ramp: 0.01`) | km, cells, m (struct exists; hardcoded in `classes.rs:223`) | `Earth state` / `calibration` | `shelf` / `ocean` |
| `coast.rs:14` | `MIN_BUCKET_RAD` | `0.02` rad (~130 km on Earth) | `calibration` | `shelf` |
| `ice.rs:39-45,84` | `IceParams::earth()` (`lgm_cooling_c: 6.0`, `ela_dry_temp_c: -10.0`, `ela_dry_precip_mm: 300.0`, `ela_temp_per_decade_c: 10.0`, `ela_temp_range_c: (-12.0, 2.0)`, `cover_ramp_m: 200.0`, `land_ramp_m: 50.0`) | °C, mm/yr, m (struct exists; not in `WorldDefinition`; `:84` assumes `0.0` m sea) | `Earth state` / `calibration` | `climate` / `ice` |
| `erosion.rs:47,51,279` | `HALO_WET_AMPLITUDES`, `HALO_EXACT_SLACK`, `CreaseBand::of_the_bake` | `1.5`, `0.25`, `layer_cell_m: 101.8` m / `blend_m: 200.0` m | `Earth state` (`101.8`) / `calibration` | `erosion` |
| `water_halo.rs:18,20,22` | `HALO_START_CELLS`, `HALO_END_CELLS`, `HALO_SEARCH_CELLS` | `3.0`, `6.0`, `6` layer cells | `calibration` | `erosion` |
| `bake/breach.rs:31` | `PreBreach::PROFILE` | `passes: 8`, `halo: 128`, `max_depth_m: 500.0` m, `min_lift_m: 0.5` m | `calibration` | `erosion` / `hydrology` |
| `bake/k7.rs:163,487,490` | `WidthLaw::STANDARD`, `DISC_RADIUS_MAX`, `PROFILE_CARRY_MIN` | `a: 7.2`, `b: 0.5` (SI m, m³/s); `16` cells; `8` cells | `law (Earth units)` / `calibration` | `hydrology` |
| `bake/hydro.rs:45` | `HydroParams::default()` | `initiation_m2: 75.0e6` m², `pit_min_m: 0.5` m, `min_cells: 4`, `min_depth_m: 2.0` m | `Earth state` / `calibration` | `hydrology` |
| `bake/lakes.rs:129` | `RING_WALK` | `16` H1 cells | `calibration` | `hydrology` |
| `bake/channel_graph.rs:19,21,23` | `Q_CODE_MIN`, `Q_CODE_MAX`, `BED_STEP_M` | `1.0e-4` m³/s, `1.0e7` m³/s, `0.5` m | `calibration` (format bounds) | `hydrology` |
| `bake/build.rs:30,54,59-62,172,291` | `YEAR_S`, `PlanParams::base` (`rounds: 4`, `epsilon: 1e-3`, `sea_level: 0.0`) | `31_557_600.0` s, `0.0` m | `Earth state` / `calibration` | `body` / `erosion` / `hydrology` |
| `lake_flood.rs:18` | `TOUCH_EPSILON_M` | `0.01` m | `calibration` | `hydrology` |
| `global.rs:1131,1133` | `EARTH_C1_CAP_FULL_BELOW_M`, `EARTH_C1_CAP_NONE_ABOVE_M` (`GEN-215`, `S-Erosion-9` `E1`) | `100.0` m, `400.0` m above the datum (the heights between which the C1 read's tangent cap fades out) | `Earth state` / `calibration` | `classes` (relief scale) |
| `region_bake.rs:281` | `EARTH_K5_UPLIFT_TAPER_M` (`GEN-216`, `S-Erosion-9` `E2`) | `40.0` m above the sea level (the height over which K5's regional uplift is tapered) | `Earth state` / `calibration` | `erosion` (relief scale) |
| `world-def/src/surface_material.rs` (`earth`), `generators/src/surface_material.rs:22-31` | `SurfaceMaterialTable::earth` (`WDEF-021`), the break-up cells and octaves (`GEN-222`), `MATERIAL_SLOPE_LEVEL` (`GEN-221`, `S-GroundTex-3` `E2`) | the Earth preset table (a preset of the definition, per body); `1/32` m cells, `32` m and `8` m octaves; level `13` of `32` cells (lattice-relative: 38 m on the Earth, the preset's slope corners tuned to it) | `Earth state` (the preset, a definition preset per body) / `calibration` (the break-up's lengths and amplitudes and the slope level: human-scale ground detail, not planet-radius values, the same lattice-relative rule on every body) | `surface material` |
| `classes.rs:632,637,639` | `LAND_FLOOR_SHARE`, `LAND_DAMP_WIDTH`, `MIN_LAND_M` (`GEN-215`, `S-Erosion-9` `E1` revised) | `0.9` and `0.1` (shares of `e0 - MIN_LAND_M` and of the band's reference depth), `1.0` m | `calibration` / `Earth state` (`MIN_LAND_M`) | `classes` (relief scale) |

### 4.3 `BasePreset` Lifting Readiness Summary (`docs/parking.md:69-70`)
| Module Group | Existing Parameter Structs (Wire to `WorldDefinition`) | Remaining Module Consts / Inline Literals to Lift |
|---|---|---|
| `body` / `ocean` | `WorldDefinition` (`radius_m`, `relief_scale`, `sea.level_m`, `sea.min_area_fraction`), `ShelfProfile::earth()` | `EARTH_RADIUS_M` (6 sites), `YEAR_S` (2 sites), `SEA_LEVEL_C` (`0.1`), `MIN/MAX_ELEVATION_M` (`±9000` m), hardcoded `0.0` m sea checks |
| `continents` | None | `LAND_FRACTION` (`0.29`), `SIZES`, `MASSES`, `LARGEST`, `1e6` km² mass cutoff (`continents.rs:19-59,259`) |
| `classes` / `tectonics` / `arid` | `AridParams::default()` | `PLATES` (`14`), `CLASS_K`, `CLASS_CARVE`, `BELT_AMPLITUDE_M` (`7800` m), `PLATEAU_UPLIFT_M` (`600` m), `RIDGED/HILL_WAVELENGTHS_M`, `HILL_BAND_*` (`classes.rs`, `global.rs`, `relief_channels.rs`) |
| `climate` / `ice` | `IceParams::earth()` | Zonal temperature/lapse/rain bands (`global.rs:416-446`), wind cells, seasonal shift (`12°`/`5°`), monsoon and the land's heat (`HEAT_RADIUS_M`, `HEAT_REACH_M`, `HEAT_HEIGHT_M`, `HEAT_MAX`, GEN-117, 2026-12-29), moisture column & PET regression (`orography.rs:53-96,195-198,360`), `drivers.rs:141` (`23.45°`, `365 d`) |
| `lithology` / `uplift` | None (`ROCK_K_SCALE = 1.16` hashed) | Band thickness/hardness/offsets (`lithology.rs:27-46,93-97,239-282,325`), `U_CRATON..U_BELT` (`2..70`, `uplift.rs:17-24`) |
| `erosion` / `hydrology` | `CarveParams`, `ThermalParams`, `Pass2Params`, `HydroParams`, `PreBreach`, `WidthLaw`, `DriverParams` | `runoff.rs:9-19` (Budyko `n=2.6`, `RUNOFF_REF_MM=300`, `VEG_PEAK_MM=300`), `COAST_FADE_M` (`3.0` m), `CreaseBand` (`101.8` m), `erosion.rs:124-156`, `water_halo.rs:18-22` |

Note: `SPIKE-103` (`spikes/earth-constants/results/results.md`) already holds the full line-by-line pre-`#1222` table for `continents.rs`, `global.rs`, `classes.rs`, `orography.rs`, `lithology.rs`, `uplift.rs`, `runoff.rs`, and `bake/{carve,thermal,tile}.rs`; combining `SPIKE-103` with §4.1–§4.3 above completes the read-only audit listed in `docs/parking.md:69` up to `7dc8187a`.
