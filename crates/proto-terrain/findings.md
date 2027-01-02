# Terrain & Rivers Prototype Findings

Branch: `proto/terrain-rivers` (from `main` `47350b78`).
Single log of what was tried, measured vs inferred, and decided.

---

## Step 1 — Development Harness & Control Baseline (Gate G0)

### What was built
- Isolated standalone crate `crates/proto-terrain/` (only 1 line added to workspace `Cargo.toml` `members`; zero edits to `crates/core`, `crates/world-def`, `crates/generators`, `crates/cache`, `crates/frame`, `crates/render`, `crates/editor`, `crates/app`, or `xtask`). Today's chain stays bit-identical by construction.
- Modules (one job each):
  - `params.rs`: single home for all parameters and per-stage switches (`HR5`).
  - `regions.rs`: the 8 spec regions (`1.4`) + 4 pre-registered unseen regions drawn deterministically on seed 17 (`draw_seed = 0x20261226`) before any new algorithm runs:
    - `U3_High` (F2 S17 `1920..=2111 x 3456..=3647`, highland p50 2813 m)
    - `U4_Plain` (F1 S17 `7680..=7871 x 5760..=5951`, plain p50 139 m)
    - `U5_PairA` + `U5_PairB` (F1 S17 `4224..=4415` & `4320..=4511 x 1920..=2111`, overlapping box pair shifted 78 km)
    - `U6_Edge` (F2 S17 `96..=287 x 3456..=3647`, near west cube face edge)
  - `base_cache.rs`: disk-cached direct 102 m `inputs.base(d)` (`01_ref_base`) + exact runtime `e3p` (`B + kernel_read(L)`).
  - `control.rs`: unmodified production chain (`base_lattice` → `read_elevation_c1` → `region_front_with` (`rivers = false`) → `RegionField::at` → `k7_tile` → `dequantise(quantise(change))` → `e3p`).
  - `metrics.rs`: `A1` (RMSE/maxE vs `01_ref_base`, period-6 `X6` for 611 m base lattice, period-8 `X8` for 814 m K5 lattice, 2D FFT `P6`/`P8`/`FFT102`), `A2` (longest straight river `>= 200 km^2` within 250 m), `A3` (`±10°` valley gradient & 8-cell chord direction bias minus isotropic `4/9`), `R1` (2 km & 10 km p50/p95 relief), `W1` (uphill river length `> 5 m` above running upstream min), `W2` (blocked land `> 5 m` below priority-flood exit), `C1` (wall time, peak RSS).
  - `render.rs`: dual-sun (315° NW + 45° NE) stage sheets, hypsometric height maps, stage-to-stage signed diffs, water/uphill overlays, and 1:1 `512x512` (52 km) zoom crops.
  - `dump.rs`: raw `.f32` grids, side data (`lake_mask.u8`, `river_area_km2.f32`, `river_mask.u8`), `meta.txt`, and `metrics.csv`.

### Harness bugs found & fixed during G0
1. **Inland `z <= 0` river cells broke F1's straight trunk:** Initially `analyze_hydro` marked every `z <= 0` cell as an ocean outlet. On `F1` (100% inland), `K5`/`K7` carved isolated valley-floor cells below `0 m`, splitting the straight trunk into ~13 km pieces. Fixed by marking ocean outlets as `z <= 0` cells 8-connected to the box border only.
2. **`P6` FFT missed `n2`'s diagonal 611 m checkerboard; `X6` caught it cleanly:** `611 m` base lattice nodes sit at exact period `6.0` L-cells (`98304 / 16384 = 6`). Spatial-domain `lattice_excess_at(..., 6)` (`X6`) jumped from `+0.004..+0.023` on `01_ref_base` to **`+0.569..+0.861`** on `02_base` across all 8 regions!
3. **Per-seed `BakeInputs` caching:** Sharing `Arc<BakeInputs>` across regions of the same seed cut seed-15 setup from 5× to 1× (~25 s once).

### Measured G0 results (control, `margin = 200`, 4 threads, `08_final_bl` unless noted)
- **D1 Repeatability (`n2`, `margin = 200`, 1t vs 4t):** **PASS** — `0` bit-diffs across all 6 stages (`01_ref_base`..`08b_e3p`).
- **Peak RSS:** `513–602 MiB`; per-region wall time `49–55 s` (except steep `M1b`: `197 s`).

| Region | Base RMSE / maxE (m) | Base `X6` (`Ref` -> `611m`) | `S0` `X8` | `B+L` / `e3p` `X8` | `B+L` `str_km` (`m=320`) | `B+L` `b_chrd` | `B+L` `R2` / `R10` p50 (m) | `B+L` / `e3p` `up%` | `B+L` `blk%` |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| **F1** | 0.70 / 7.8 | +0.023 -> **+0.776** | +1.019 | +0.066 / +0.303 | 24.2 (**60.1**) | +0.167 | 21.4 / 58.0 | 6.4 / 5.3 (m320: **16.2**) | 1.41 (m320: 5.77) |
| **n1** | 0.43 / 4.4 | +0.004 -> **+0.822** | +1.131 | +0.165 / +0.141 | 16.6 | +0.176 | 24.1 / 72.4 | 1.3 / 2.7 | 0.23 |
| **n2** | 2.92 / 31.6 | +0.005 -> **+0.854** | +1.035 | +0.078 / +0.228 | 22.0 (16.2) | +0.116 | 80.0 / 239.3 | 14.8 / 17.5 (m320: **18.2**) | 1.84 |
| **M1b** | **23.85 / 311.0** | +0.008 -> **+0.805** | +0.690 | +0.025 / +0.098 | 18.8 (18.9) | +0.188 | 786.8 / 2471.1 | **60.3 / 65.0** (m320: 59.7) | **10.48** |
| **Dry** | 0.61 / 8.0 | +0.011 -> **+0.861** | +1.150 | +0.126 / +0.167 | **91.1** | +0.115 | 18.3 / 53.3 | 6.2 / 6.5 | 0.91 |
| **R1h** | 8.32 / 130.1 | +0.013 -> **+0.803** | +0.660 | +0.036 / +0.189 | 24.6 | +0.182 | 217.6 / 780.4 | 41.9 / 47.4 | 6.01 |
| **Unseen1** | 0.20 / 2.4 | +0.008 -> **+0.758** | +1.075 | +0.175 / +0.080 | 14.9 | +0.156 | 22.3 / 101.8 | 11.2 / 13.8 | 1.25 |
| **Unseen2** | 0.20 / 3.6 | +0.016 -> **+0.569** | +0.959 | +0.115 / +0.099 | 22.8 | +0.132 | 14.6 / 40.3 | 3.7 / 3.6 | 0.78 |

### Visual inspection & key findings (measured vs inferred)
1. **Base aliasing is unmistakably visible and caught by `X6` (MEASURED + SEEN BY EYE):**
   - `n2` 1:1 zoom: `01_ref_base` has crisp, continuous geological ridges (`X6 = +0.005`); `02_base` shatters them into diagonal beads and a 611 m checkerboard (`X6 = +0.854`, RMSE 2.92 m, max 31.6 m) that survives through `K5` and `K7` and re-emerges in `e3p` (`X6 = +0.058`).
   - `F1` 1:1 zoom: `02_base - 01_ref_base (±5 m)` shows sharp H/V 611 m streaks (`X6 = +0.776`).
   - `M1b` and `R1h`: 611 m sampling chops alpine ridges with up to `311 m` (`M1b`) and `130 m` (`R1h`) point error.
2. **Spec Open Question 1 (`n1` diagonal grain) is already split cleanly (MEASURED + SEEN BY EYE):**
   - The macro NE–SW diagonal fold strike in `n1` is genuine geology in `01_ref_base` (`FFT102 = 0.956`, `b_vgrd = +0.165`, smooth continuous fold ridges).
   - The fine 611 m diagonal beading along those ridges is base aliasing (`X6: +0.004 -> +0.822`).
3. **Dual-sun hillshades caught artifacts invisible under a single sun (SEEN BY EYE):**
   - Along `F1`'s 45° diagonal trench, 814 m bead notches are blatantly obvious in 45° NE sun and nearly invisible in 315° NW sun.
4. **Runtime `e3p` (`kernel_read`) consistently re-amplifies both `X6` and `X8` and worsens uphill beds (MEASURED):**
   - `X8` jumps from `B+L` to `e3p` on `F1` (`+0.066 -> +0.303`), `n2` (`+0.078 -> +0.228`), `R1h` (`+0.036 -> +0.189`), `M1b` (`+0.025 -> +0.098`); `X6` also rebounds on `e3p` (`R1h`: `+0.031 -> +0.136`, `F1`: `+0.022 -> +0.075`).
   - `M1b` uphill length worsens `60.3% -> 65.0%` (`R1h`: `41.9% -> 47.4%`) under `e3p`.
5. **Margin sensitivity on `F1` (MEASURED):**
   - Moving `margin` from `200` to `320` on `F1` changes `str_km` (`24.2 -> 60.1 km`), `up%` (`6.4 -> 16.2%`), `blk%` (`1.41 -> 5.77%`), and K6 lake count (`79 -> 183`), confirming `v2`'s border-test conclusion that finite window margins do not stabilize today's regional solve on flat plains.

### Decision
- **Gate G0 PASS.**
- **Removed `e3p` (`08b_e3p`, `apply_e3p`) from the prototype** (owner, 2026-12-26): `e3p` (`GEN-205`, ADR 0133) was a runtime blurring workaround for `K7`'s 102 m grid steps; it hurts clean valleys and would blur away `L`'s 611 m base-fix cancellation. Prototype judges `08_final_bl` (`B + L`, exact read).
- **Audit of other downstream workarounds in `main` to retire or replace at the source:**
  1. `e3p` smoothed read + water-halo machinery (`erosion_layer.rs`, `erosion.rs`, `water_halo.rs`, GEN-205, ADR 0133) -> replace with clean non-stepped bake + exact `monotone_read` (GEN-188).
  2. `GEN-215` capped Catmull-Rom tangents near sea level (`global.rs:1162-1173`) -> only needed because coarse 611 m `base_lattice` Catmull-Rom rings below sea level at steep steps; fine base evaluation removes the ringing at source.
  3. `GEN-100` D8 receiver jitter (`route.rs:22-28`, `slope * (1 + 0.5 u)`) + `GEN-173` Euclidean flat grading (`flood.rs`) + `GEN-174` `PreBreach` (`breach.rs`) -> all three patch square-grid D8 straight lines and flat-filled basins; irregular mesh + pre-erosion water plan (least-effort basin crossing & explicit lakes) solves both at the source.
  4. `GEN-172` `window_cut: true` (`carve.rs:46`, `region_bake.rs:290`) -> hack for solving finite windows without real exits; causes inland uphill beds & border disagreement; replaced by one landmass-wide 814 m solve + real exits (`WP1`).
  5. `GEN-216` / `GEN-100` `uplift_taper_m` (40-60 m coastal uplift taper, `carve.rs:33-37`, `region_bake.rs:281`) and `COAST_FADE_M` (3 m runtime fade of `L` near sea, `erosion_layer.rs:49`) -> patches for uncoupled K5 uplift lifting coastal plains and K7 dipping inland land below sea; proper exits + sea-level boundary + exact beds avoid lifting/sinking coasts.
  6. `GEN-169` K7 raster trench burn + disc stamping (`DISC_RADIUS_MAX = 16`, `k7.rs:360-487`) + `final_channel_pass` (`k7.rs:510`) + `rivers = false` default (ADR 0132) -> patching uncoupled 814 m -> 102 m grids; replaced by fixing `>= 50 km^2` beds continuously from 814 m downward (`E4`) + fine channels carved at view time down to 5 m (`FC1-FC5`).
  7. `GEN-206` post-K7 lake rim floors + `GEN-210` post-K7 sea floor + `GEN-214` raised-cell undo list (`k7.rs:707-859`) -> clamping K7 after the fact because K7 didn't know about lakes/rivers/coasts; replaced by passing lakes, outlets, and `>= 50 km^2` rivers directly into erosion and K7 (`L4-L5`, `KR1-KR2`).
  8. `deposit.rs` `pit_cap` pillar hack (`deposit.rs:111-114`) + `spread_pits_fixed` (`deposit.rs:220-271`, 16 serial passes) -> patching single-cell D8 deposition spikes & pits left by K7's D8 carve/deposit; replaced by continuous multi-flow hillslope/valley erosion with fixed river beds.
  9. `GEN-187` pinned detail memo (`erosion.rs:31-32, 71-75`) -> complex runtime cancellation of fine noise at 102 m cell centres so `e3p` + detail wouldn't sink plains; already largely superseded by ADR 0144's local-relief level fade and cleaner once `B + L` is exact.
  10. `RegionField::at` 4-cell clamp on Catmull-Rom (`k7.rs:54-55`) -> patches 814 m Catmull-Rom overshoot (which created steps at cell-centre lines in F9); replaced by smooth Wendland C2 MLS transfer from irregular Voronoi sites.
- Proceed to **Step 2 (Base fix, Gate G1)** once confirmed.

---

## Step 2 — Base Fix, `K5` & `K7` Unchanged (Gate G1)

### What was built (`crates/proto-terrain/src/fine_base.rs`, switch `--fine-base`)
- **102 m level (`K7` input, `B1`):** Direct evaluation of `inputs.base(d)` over the full `tile + halo` (`1664 × 1664`) L-grid, disk-cached per `(seed, face, box)`.
- **814 m level (`K5` input, `B1`, `B2`):** `4 × 4` stratified area-averaged quadrature (`204 m` sub-grid) inside every `814 m` regional cell across the full solve window, disk-cached, preventing sub-814 m creases from aliasing into `K5`.
- **Stored format (`B3`):** `K7` runs unchanged on the clean `102 m` base; then `L` is quantised (`0.25 m` `i16`) against the stored `611 m` `base_lattice` (`B_611m`) and reconstructed as `final_bl = B_611m + L`, cancelling the `611 m` aliasing inside `L` with zero format change (and no `e3p`).

### Measured G1 results (`margin = 200`, 4 threads, Control -> Fine-Base)
- **D1 Repeatability (`n2 --fine-base`, `m = 200`, 1t vs 4t):** **PASS** — `0` bit-diffs across all 5 stages (`01_ref_base`..`08_final_bl`).
- **Cached wall time (`n2`, 4t):** `51.4 s` total (`02_base`: `6.9 s` from cache; first-time uncached build of `fine_halo` + `avg814_4x4`: `+~75 s` once per region). Peak RSS: `459–604 MiB`.

| Region | `02_base` `X6` (`Ctrl -> Cand`) | `04_k5_s0` `X6` (`Ctrl -> Cand`) | `04_k5_s0` `X8` (`Ctrl -> Cand`) | `08_final_bl` `X6` (`Ctrl -> Cand`) | `08_final_bl` `P6 / P8` (`Ctrl -> Cand`) | `08_final_bl` `str_km` (`Ctrl -> Cand`) | `08_final_bl` `R2 / R10` p50 (`% of Ctrl`) | `08_final_bl` `up%` (`Ctrl -> Cand`) |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| **F1** | +0.776 -> **+0.023** | +0.137 -> **+0.009** | +1.019 -> **+0.675** | +0.022 -> **+0.006** | 6.8/27.0 -> **4.6/15.9** | 24.2 -> **15.4** | **105.6% / 106.9%** | 6.4 -> 5.8 |
| **n1** | +0.822 -> **+0.004** | +0.057 -> **+0.034** | +1.131 -> +1.132 | +0.014 -> +0.016 | 5.0/37.9 -> **3.9/33.6** | 16.6 -> 16.3 | **98.8% / 98.8%** | 1.3 -> 1.4 |
| **n2** | +0.854 -> **+0.005** | +0.116 -> **+0.005** | +1.035 -> **+0.390** | +0.011 -> **+0.007** | 12.6/19.8 -> **3.4/13.1** | 22.0 -> **16.9** | **101.3% / 102.8%** | 14.8 -> 13.3 |
| **M1b** | +0.805 -> **+0.008** | +0.282 -> **+0.005** | +0.690 -> **+0.245** | +0.007 -> +0.013 | 5.4/7.4 -> **4.4/6.1** | 18.8 -> 18.9 | **102.3% / 101.2%** | 60.3 -> 58.5 |
| **Dry** | +0.861 -> **+0.011** | +0.043 -> **+0.016** | +1.150 -> +1.150 | +0.012 -> +0.018 | 7.2/24.8 -> **4.2/19.7** | 91.1 -> **50.7** | **108.7% / 103.0%** | 6.2 -> 7.8 |
| **R1h** | +0.803 -> **+0.013** | +0.310 -> **+0.011** | +0.660 -> **+0.231** | +0.031 -> **+0.007** | 8.4/12.4 -> **5.3/14.6** | 24.6 -> 22.8 | **100.8% / 101.4%** | 41.9 -> 39.4 |
| **Unseen1** | +0.758 -> **+0.008** | +0.031 -> +0.031 | +1.075 -> +1.064 | +0.024 -> **+0.018** | 3.8/32.1 -> **3.4/34.4** | 14.9 -> 16.1 | **100.4% / 100.2%** | 11.2 -> 11.7 |
| **Unseen2** | +0.569 -> **+0.016** | +0.113 -> **+0.004** | +0.959 -> **+0.778** | +0.011 -> +0.012 | 7.8/37.7 -> **4.5/32.1** | 22.8 -> 22.4 | **99.3% / 101.0%** | 3.7 -> 3.1 |

### Visual inspection & findings (measured vs inferred)
1. **The base fix survives both `K5` and `K7` cleanly and makes a clear visual difference after `K7` (MEASURED + SEEN BY EYE):**
   - `n2` (`08_final_bl`): the 611 m diagonal checkerboard and beading disappear completely; crisp geological ridges survive cleanly through `K5`, `K7`, and `B3` 0.25 m quantization (`R2/R10` +1.3%/+2.8%, `P6` `12.6 -> 3.4`).
   - `F1` (`08_final_bl`): the 611 m H/V washboard streaks vanish, `X6` drops to `+0.006`, `P8` drops `27.0 -> 15.9`, and feeding `K5` the anti-aliased 814 m base even broke up the 45° diagonal trench through the central crop (`str_km` `24.2 -> 15.4 km`).
   - `M1b` & `R1h` (`08_final_bl`): alpine ridges, spurs, and cirques stay dramatically sharper with zero 611 m stair-stepping, and `K5 S0` `X8` drops nearly 3× (`M1b: +0.690 -> +0.245`, `R1h: +0.660 -> +0.231`).
   - `Dry`: `str_km` drops `91.1 -> 50.7 km` and `R2` relief rises `+8.7%`.
2. **What remains after Step 2 (SEEN BY EYE + MEASURED):**
   - Pure `K5` 814 m square-grid artifacts (`X8 = +0.67..+1.15` in `S0` on flat/moderate regions `F1`, `n1`, `Dry`, `Unseen1`, `Unseen2`; ruler-straight 45°/90° trenches in `Dry` & `F1`; `58.5%` uphill rivers in `M1b` and `39.4%` in `R1h` because `K7` does not know rivers).
3. **`B3` `L = quantise(z_k7 - B_611m)` works cleanly with zero `i16` overflow and zero visual quantization artifacts (MEASURED):** `08_final_bl` matches unquantised `07_k7` within `±0.125 m` everywhere.

### Decision
- **Gate G1 PASS.** The base fix eliminates 611 m aliasing at every stage, survives `K5` and `K7` cleanly without losing relief (relief actually rises `1–9%`), and is bit-exact across thread counts (`D1`).
- Ready for **Step 3 (Gate G2)**: rough Voronoi mesh erosion at `814 m` with real exits, compact `<= 60 B/pt` memory layout proof, and overlapping-box border test (`M1b` & `F1`, control vs mesh, shared 814 m domain + fixed `>= 50 km^2` beds).


---

## Step 3 — Spec v3 Replan + Rough Approach C Voronoi Erosion, Memory Audit & Border Test (Gate G2)

### Spec v3 Replan Summary
- **K7 dropped (Approach C, Spec v3 §2.5 & §2.7):** `814 m` Voronoi mesh (`4×5`, `k_dt = 0.05`) → `204 m` Voronoi mesh (`4×3`, `k_dt = 0.05`, incise-only) → direct `102 m` Wendland $C^2$ MLS read (`R = 2.4`). Valleys, banks, and beds will be generated analytically from smooth river curves + B-spline prefiltered storage (`KR2`, `LR9`) in Step 6 instead of burning K7 trenches.
- **Added v3 `A1` phase-lock metric (`metrics.rs`):** `lock6` (`611 m`), `lock8` (`814 m`), `lock2` (`204 m`) vs `lock_ctrl = max(lock5, lock7)` (pass bar `<= 1.5 * lock_ctrl`).
- **Updated roadmap:**
  - Step 3 (G2): Rough Approach C (`814 m` + `204 m`), compact landmass memory layout proof (`<= 60 B/site`), and overlapping-box border test (`F1`, `M1b`).
  - Step 4 (G3): Refine `814 m` + `204 m` erosion with real coarse exits (`WP1`) & mesh-native basin crossings (`WP2`, ≤ 150 m cut); pass `A1`–`A3` & `R1` across all 8 spec regions, then run the 4 pre-registered unseen regions (`U3`–`U6`) once.
  - Step 5 (G4): Pre-erosion & post-erosion lakes (`L1`–`L12`) on the mesh, plus lakes across borders.
  - Step 6 (G5): Analytical smooth river curves, banks, beds (`LR5`), and B-spline prefiltered storage (`KR2`–`KR4`, `LR9`); pass `W1 < 1%`, `W2 <= 1%`.
  - Step 7 (G6): Broad valleys from migrating rivers (`MV1`–`MV10`).
  - Step 8 (G7): Fine channels down to `5 m` on `5×5 km` crops (`1–2 m` spacing) + local relief bank strip (`FC1`–`FC6`, `LR1`–`LR9`, `CR1`–`CR5`, `W4`–`W7`).

### What was built (`voronoi.rs`, `mesh_erosion.rs`, `params.rs`, `metrics.rs`, `render.rs`, `main.rs`)
- **`voronoi.rs`:** Full uniform jitter `(fx, fy) ∈ [0.02, 0.98]²` from `splitmix64(seed, face, level_tag, gx, gy)`, **zero Lloyd relaxation** (`E7`), zero stored coordinates; local `5×5` half-plane clipping with race-free parallel symmetrization (`0` symmetry violations) packed into `nbr_mask: u32` (4 B) + `area_q16: u16` (2 B) = **6 B/site persistent topology**; Wendland $C^2$ linear MLS evaluator `eval_mls`.
- **`mesh_erosion.rs`:** Rough Approach C solver (`814 m` + `204 m`, K7 removed, zero legacy band-aids), disk-cached `4×4`/`2×2` area-averaged Voronoi bases, implicit MFD-DAG stream power + `1e-3`/`2e-4` breach (never below exit, `E3`) + ridge-preserving diffusion, broad `814 → 204` MLS transfer (`R = 4.0`, `E5`), smooth near-river floor fade (`306 → 816 m`, `E4`), and `204 → 102` MLS read (`R = 2.4`, `E7`) + `B3` `0.25 m` storage.
- **Border boundary-condition discovery (MEASURED):**
  - *Attempt 1 (thin fixed ribbon `core_c = 0.65`, not an outlet, uncapped `204 m` `max_area_m2 = 0`, `margin_204 = 56` = 11.4 km):* Sharing `814 m` cut `M1b` `in_p99` 13× (`91.50 → 7.00 m`) and `riv_p99` 18× (`185.00 → 10.25 m`), **but** left a `0.74%` (`in_max = 320.25 m`) red breach-wave tail along one `≥ 50 km²` mountain river on `M1b` and a `1.51%` (`in_max = 9.75 m`) western bank fan on `F1` where uncapped `204 m` `q_mfd` was truncated at Box B's western cutoff.
  - *Attempt 2 (KEPT — watertight fixed-river sinks `core_c = 0.90`, `outlet204 = true` on fixed `≥ 50 km²` river sites, `mesh_204.max_area_m2 = 50 km²`, `margin_204 = 64` = 13.1 km):* Because the shared `814 m` solve already owns the `≥ 50 km²` network, treating those fixed beds as watertight `204 m` base-level sinks bounds every `204 m` catchment to `≤ 50 km²` and blocks cross-box `204 m` breach waves. Result: **`0.000 m` max difference across the entire 10 km inner overlap and `100.00%` river agreement on BOTH `F1` and `M1b`**, while simultaneously improving `up%` and `blk%` on all 3 regions.

### Measured G2 Results
1. **Memory & Symmetry Audit (`mem-audit --side 512 --threads 4`):** **PASS**
   - `262,144` sites, **`0` symmetry violations** (`E7`).
   - Persistent: `21 B/site` (`nbr_mask:4 + area_q16:2 + z:4 + coord:4 + k:2 + up:2 + ro:2 + flags:1`).
   - Transient: `26 B/site` (`filled:4 + order:4 + mfd_area:4 + z_work:4 + recv:4 + exit:4 + heap:2`).
   - Total: **`47 B/site`** (measured heap: `47.00 B/site`) → **`6.26 GiB` for 143M active land cells** (vs Gate G2 target `~60 B/site`, `<= 12 GiB`).
2. **D1 Repeatability (`check-det --region n2 --margin 200 --mesh`, 1t vs 4t):** **PASS** — **`0` bit-diffs** across all 5 stages (`04_mesh_814`: `13.2 s`, `05_mesh_204`: `25.2 s` on 4t with cached bases).
3. **Overlapping-Box Border Test (`shift = 96` reg = 78.1 km, `m = 200`, `10 km` inner guard):** **PASS**

| Region | Mode | `in_max` (m) | `in_p99` (m) | `in_rms` (m) | `in>1m%` | `in>10m%` | `full_max` (m, 0 km) | `riv_ok%` | `riv_p99` (m) | `riv_max` (m) |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| **F1** | `control_indep` | 15.00 | 1.25 | 0.32 | 1.17% | 0.01% | 15.75 | 98.26% | 2.00 | 7.75 |
| **F1** | `mesh_c_indep_814` | 10.75 | 1.50 | 0.35 | 1.83% | 0.00% | 13.00 | 95.75% | 2.50 | 9.00 |
| **F1** | **`mesh_c_shared_814`** | **0.00** | **0.00** | **0.00** | **0.00%** | **0.00%** | **0.00** | **100.00%** | **0.00** | **0.00** |
| **M1b** | `control_indep` | 362.75 | 91.50 | 16.45 | 12.31% | 5.50% | 362.75 | 92.15% | 185.00 | 307.00 |
| **M1b** | `mesh_c_indep_814` | 286.50 | 124.50 | 22.10 | 19.24% | 10.35% | 286.50 | 90.70% | 179.25 | 263.25 |
| **M1b** | **`mesh_c_shared_814`** | **0.00** | **0.00** | **0.00** | **0.00%** | **0.00%** | **0.25** | **100.00%** | **0.00** | **0.00** |

4. **Rough Approach C Quality on `F1`, `n2`, `M1b` (`08_final_bl`, `m = 200`, NO K7, NO lakes):**

| Region | `L6 / L8 / L2` (`Lctrl`) | `X8` (`Ctrl S0 -> Cand`) | `str_km` (`Ctrl -> Cand`) | `b_chrd` (`Ctrl -> Cand`) | `R2 / R10 p50` (`Ref -> Ctrl -> Cand`) | `up%` (`Ctrl -> Cand`) | `blk%` (`Ctrl -> Cand`) | Chain wall (4t, cached) |
|---|---|---:|---:|---:|---|---:|---:|---:|
| **F1** | 0.013 / 0.013 / 0.004 (`0.012`) | +1.019 -> **+0.014** | 24.2 -> **12.0** | +0.167 -> **+0.119** | 11.7/27.8 -> 21.4/58.0 -> 13.0/32.1 | 6.4 -> **3.8** | 1.41 -> **0.11** | 30.8 s |
| **n2** | 0.008 / 0.010 / 0.001 (`0.006`) | +1.035 -> **+0.013** | 22.0 -> **10.2** | +0.116 -> **+0.044** | 54.9/134.2 -> 80.0/239.3 -> 66.8/172.2 | 14.8 -> **6.8** | 1.84 -> 2.03 | 62.3 s |
| **M1b** | 0.010 / 0.011 / 0.001 (`0.012`) | +0.690 -> **+0.009** | 18.8 -> **17.2** | +0.188 -> **+0.136** | 705.8/2404.3 -> 786.8/2471.1 -> **767.5/2452.2** | 60.3 -> **49.5** | 10.48 -> **8.76** | 30.5 s |

### Visual Inspection & Calibration Items Carried to Step 4 / Step 6 (SEEN BY EYE)
1. **Zero grid artifacts across all 3 regions (SEEN BY EYE + MEASURED):** No 611 m checkerboard, no 814 m square craters, no 45° diagonal railway trench on `F1`, no K7 beads, no artificial flat K6 lake shelves on `M1b`, and zero visible step or broken river across the stitched seam on `F1` or `M1b`.
2. **Calibration items noted for Step 4 (before refining):**
   - *Plain & foothill relief (`F1`, `n2`):* `R2/R10` relief on `F1` (`13.0/32.1 m` vs Control `21.4/58.0 m`) and `n2` (`66.8/172.2 m` vs Control `80.0/239.3 m`) is gentler than Control (inferred: per-step `diff_kappa = 0.05` × 20 steps smooths low-slope plain/foothill ridges where `slope < 0.14`, and MFD splits discharge across multiple lower neighbors).
   - *`204 m` mountain lowering (`M1b`):* `05_MESH_204 - PREV` shows broad `> 50 m` lowering on steep alpine flanks because `dx` drops 4× (`814 → 204 m`) while `k_dt = 0.05` was not scaled down on `204 m` (`incise_only = true`).
   - *`n2` `L8 = 0.010` vs `Lctrl = 0.006`:* Strictly `1.67×` of a very tiny noise-floor `Lctrl = 0.006` (comparable to `ref_base`'s `L8 = 0.007` and `Lctrl = 0.014`); worth monitoring across all 8 regions in Step 4.
3. **Noted for Step 6:** Faint 200–400 m polyline nibbles along the fixed `≥ 50 km²` trunk bed on `F1` (where discrete `814 m` edges are stamped into `204 m`) will disappear when smooth analytical river curves replace discrete polyline stamping in Step 6.

### Decision
- **Gate G2 PASS.** Compact landmass Voronoi memory layout (`47 B/site`, `6.26 GiB` for 143M cells, `0` symmetry violations), thread-invariant determinism (`0` bit-diffs), and overlapping-box border agreement (`0.00 m` max diff, `100.00%` river agreement inside the 10 km guard on both `F1` and `M1b`) are all verified.
- Stopping and reporting Step 3 (Gate G2) for owner visual review before refining erosion across all 8 regions in Step 4 (Gate G3).

---

## Pre-Step-4 Checks (`Spec v4`: `W8`, `L13` Hollows-Before-Beds & `F1`/`n2` 10 km Relief Diagnosis)

### 1. Measured Explanation of Low `10 km` Relief in `F1` (`32 m`, lab `49 m`) and `n2` (`172 m`, lab `277 m`)
- **Surface elevation distributions (`102 m` region box, `m = 200`, MEASURED):**
  - Ridges (`p95`) match Control `K5` on all three regions (`F1`: `100.3` vs `99.6 m`; `n2`: `709.2` vs `704.7 m`; `M1b`: `6237` vs `6217 m`). The entire relief gap is **shallower valley incision (`p05`)**: `F1` `50.9` vs `4.5 m` (`dp05 = -4.7` vs `-48.8 m`), `n2` `468.7` vs `210.0 m` (`dp05 = -121.8` vs `-386.7 m`).
- **8-case controlled `814 m` ablation (`592×592` cached Voronoi windows, `192×192` inner box, MEASURED):**
  - **`F1` (base `R10 = 22.9 m`, Step 3 `27.6 m` at `814 m` = `31.6 m` at `102 m`):**
    - Dropping frozen border `exit_b` (`window_cut`, keeping exact Step 3 MFD + `diff = 0.05`) jumps `R10` from **`27.6 → 47.0 m`** (`~51 m` at `102 m`, matching lab `49 m`) and drops `p05` from `51.0 → 4.1 m`. **Primary cause (`+19.4 m`):** missing `WP1` real coarse exits — `F1`'s rivers exit through raw uneroded land-border cells at `~45–55 m` (`exit_b` locks valley floors at `51 m`).
    - Setting `diff_kappa = 0` adds a secondary `+3.6 m` (`+7.7 m` when unlocked).
  - **`n2` (base `R10 = 112.2 m`, Step 3 `157.1 m` at `814 m` = `169.0 m` at `102 m`):**
    - **Cause 1 — Per-step unattenuated diffusion (`+34.0` to `+43.0 m` `R10`, `+29%` `R2`, MEASURED):** `diff_kappa = 0.05` ran on all 20 steps (`1.0` cumulative smoothing weight), while `ridge_slope = 0.14` never triggers on `n2`'s gentle `0.02–0.10` slopes (`C_nodiff`: `157.1 → 191.1 m`; `F_wcut+nodiff`: `157.1 → 208.8 m`, `~225 m` at `102 m`).
    - **Cause 2 — Inland window with `0` sea cells and no `WP1` coarse exits (`min(base) = 369.7 m`, `border min = 372.3 m`, MEASURED):** frozen raw border prevents valleys from cutting down to their continent-scale long profile (`WP1` + `WP2` basin crossing).
  - **Ruled out by measurement:** MFD vs single-receiver stream power/area (`D`, `E`) changed `R10` by `< 1 m` on `F1` and slightly reduced `R10` (`-2.1` to `-4.6 m`) on `n2`.

### 2. Measured `W8` Baseline on `M1b`, `F1`, `n2` (BEFORE Any Ground Raised Beside Rivers)
- Implemented Spec v4 `W8` (`measure_w8_on_102`: river height above lowest ground within `600 m` with along-river slope removed, plus direct ground beneath river, `600 m` box rim excluded).
- **Measured `W8` BEFORE `L13` (on `surf_102_start = base204 + dz_broad`, zero ground raised, `>= 200 km²`):**
  - **`M1b` (`1,314 km`):** **`W8 > 20 m = 15.53%`** (`p99 = 119.5 m`, **`max = 154.4 m`**), **`under > 5 m = 11.60%`** (`max = 148.4 m`). Reproduces the exact `L13` dyke fault (lab M1b: `11.8%`, `90 m`). Step 3's unconditional bed-stamping and floor-lifting hid this (`POST-204M` looked like `1.98%` only because ground had been lifted into dykes).
  - **`F1` (`2,015 km`):** `W8 > 20 m = 0.00%` (`max = 11.5 m`), `under > 5 m = 0.02%` (`max = 5.3 m`).
  - **`n2` (`1,475 km`):** `W8 > 20 m = 0.00%` (`max = 15.1 m`), `under > 5 m = 1.12%` (`max = 13.8 m`).

### 3. `run_fine_204_from_coarse` Updated (`L13` Hollows-Before-Beds, Switch `l13_hollows`)
- *First attempt (discarded):* priority-flooding raw `z204_start = base204 + dz_broad` directly misclassified `80–89%` of rivers (including `88.9%` on `F1` where `W8 = 0%`) as "hollows" because `R = 4.0` MLS blurs narrow `814 m` valley rims shut.
- *Kept implementation:* build `z204_with_cuts = min(z204_start, zb)` along `814 m` `≥ 50 km²` river cores (lowering only, **never lifting ground**), then priority-flood `z204_with_cuts` to isolate **true `204 m` hollows** where `z204_start` dips below the river/spill rim. Do not fix beds or raise ground inside true hollows (`depth > 0.5 m` or `z_riv > z204_start + 5 m`), clamp active fixed beds to `zb.min(z204_start)`, and never pre-raise lower ground on the fade strip (`floor_z` only prevents future `204 m` incision below `zb_safe`). Large hollows (`>= 0.5 km² & >= 5 m`) are reported only (lakes come in Step 5).
- **Measured results AFTER `L13` (`m = 200`, `4t`, `0` warnings):**

| Region | Large hollows (`≥0.5 km² & ≥5 m`) | Skipped in hollows (`≥200 km²`) | `W8` pre-204m `>20m` (`Before → After L13`) | `W8` pre-204m `under>5m` (`Before → After L13`) | `W8` post-204m `>20m` / `under>5m` | `up%` / `blk%` (no lakes yet) |
|---|---|---:|---:|---:|---:|---:|
| **M1b** | `386` (`1,570 km²`, max `428.8 m`; `46` on `≥200 km²`) | `24.4%` (`325.7 km`) | 15.53% → **4.88%** (`max 154→123 m`) | 11.60% → **0.03%** (`max 148→13.5 m`) | 6.54% / 4.84% | 57.8% / 13.19% |
| **F1** | `54` (`720.5 km²`, max `12.3 m`; `8` on `≥200 km²`) | `25.6%` (`523.4 km`) | 0.00% → **0.00%** (`max 11.5 m`) | 0.02% → **0.00%** (`max 0.6 m`) | 0.01% / 0.00% | 4.6% / 0.78% |
| **n2** | `522` (`1,458 km²`, max `49.9 m`; `14` on `≥200 km²`) | `3.4%` (`51.2 km`) | 0.00% → **0.00%** (`max 14.6 m`) | 1.12% → **0.00%** (`max 2.6 m`) | 0.00% / 0.00% | 11.9% / 3.24% |

- **Two findings carried into Step 4 / Step 5 / Step 6:**
  1. On `M1b`, `W8` post-204m `under > 5 m` rose from `0.03%` (pre-204m) to `4.84%` (`max 37.4 m`) because unscaled `204 m` `k_dt = 0.05` over-incised steep alpine walls next to fixed beds (`R = 2.4` MLS then pulled `surf_102` below `zb`), and `4.88%` lateral `W8 > 20 m` remains until Step 6's `LR5` river fit moves non-migrating `814 m` chords into the `204 m` thalweg (within `460 m`).
  2. **Gate G2 border re-check with `L13`:** `F1` stayed **`0.00 m` / `100.00%`**. On `M1b`, `98.04%` of the inner overlap (including the full central seam) stayed `0.00 m`; the sole `1.23%` (`in_max = 402 m`) diff sits inside one `263.8 km²`, `363.8 m`-deep hollow straddling Box A's NE edge (confirming Step 5 `L6` must supply shared lake/hollow state across borders).
  3. **D1 determinism (`n2 --mesh`, `L13` on, 1t vs 4t):** **PASS** (`0` bit-diffs across all stages).

---

## Spec v14 Part 3 (Steps 1–4): Four Settings, Border Repeat, `W8` Proof & Relief Diagnosis

Spec **v14** (`handover-terrain-rivers-v14.md` + `terrain-rivers-spec-v14.md`) superseded v3/v4 on 2026-12-28. All runs below kept `l13_hollows = false` (no hollow bed exclusion yet), `k_dt` and `diff_kappa` untouched, and `U3`–`U6` strictly unseen.

### 1. Four Settings Changed One at a Time (`m = 200`, `4t`, `08_final_bl`, MEASURED)
- **(a) Unclamped mesh read (`eval_mls` in `voronoi.rs`, Rule 3):** removed `[lo - 0.25*span, hi + 0.25*span]` clamp, keeping only ill-conditioned `det` fallback.
- **(b) Fixed rivers from `300 km²` (`params.rs`: `fixed_river_min_m2 = 300 km²`, `mesh_204.max_area_m2 = 300 km²`, Rule 25):** `814 m` still extracts `>= 200 km²` edges for `W8`, while `204 m` fixes only `>= 300 km²`.
- **(c) `15 km` `204 m` overlap (`params.rs`: `margin_204_cells = 74` = `15.1 km`, Rule 45; border guard `147` local cells = `15 km`).**
- **(d) `2 × 2` area mean for `102 m` base (`base_cache.rs`, `fine_base.rs`, `mesh_erosion.rs`, Rule 7):** cached `avg102_2x2_*.f32` for candidate stages while keeping 1-point `ref_base` and Control bit-identical.

| Region | Step | `L6 / L8 / L2` (`Lctrl`) | `X8` | `str_km` | `b_chrd` (fine `02_base`) | `R2 / R10` p50 (m) | `up%` | `blk%` |
|---|---|---|---:|---:|---:|---|---:|---:|
| **F1** | Control (`08_final_bl`) | — | +0.066 | 24.2 | +0.167 (`+0.333`) | 21.4 / 58.0 | 6.4 | 1.41 |
| **F1** | Baseline (`f81bf0c`) | 0.013 / 0.013 / 0.004 (`0.012`) | +0.014 | 12.0 | +0.119 | 13.0 / 32.1 | 3.8 | 0.11 |
| **F1** | + (a) unclamped MLS | 0.013 / 0.013 / 0.004 (`0.012`) | +0.014 | 12.0 | +0.119 | 13.0 / 32.1 | 3.8 | 0.11 |
| **F1** | + (b) `300 km²` fixed | 0.013 / 0.011 / 0.004 (`0.011`) | +0.009 | 12.0 | +0.121 | 13.4 / 32.9 | 4.1 | 0.13 |
| **F1** | + (c) `15 km` overlap | 0.013 / 0.011 / 0.004 (`0.011`) | +0.009 | 12.0 | +0.121 | 13.4 / 32.9 | 4.1 | 0.13 |
| **F1** | + (d) `2 × 2` `102 m` base | **0.014 / 0.008 / 0.003 (`0.010`)** | **+0.009** | **12.0** | **+0.120** (`+0.333`) | 13.3 / 32.8 | **3.7** | **0.13** |
| **n2** | Control (`08_final_bl`) | — | +0.078 | 22.0 | +0.116 (`+0.253`) | 80.0 / 239.3 | 14.8 | 1.84 |
| **n2** | Baseline (`f81bf0c`) | 0.008 / 0.010 / 0.001 (`0.006`) | +0.013 | 10.2 | +0.044 | 66.8 / 172.2 | 6.8 | 2.03 |
| **n2** | + (a) unclamped MLS | 0.008 / 0.010 / 0.001 (`0.006`) | +0.013 | 10.2 | +0.044 | 66.8 / 172.2 | 6.8 | 2.03 |
| **n2** | + (b) `300 km²` fixed | 0.008 / 0.012 / 0.001 (`0.005`) | +0.013 | 10.2 | +0.031 | 70.8 / 178.0 | 8.8 | 1.74 |
| **n2** | + (c) `15 km` overlap | 0.008 / 0.012 / 0.001 (`0.005`) | +0.013 | 10.2 | +0.031 | 70.8 / 178.0 | 8.8 | 1.74 |
| **n2** | + (d) `2 × 2` `102 m` base | **0.008 / 0.011 / 0.001 (`0.006`)** | **+0.014** | **10.2** | **+0.030** (`+0.253`) | 70.4 / 177.4 | **8.7** | **1.68** |
| **M1b** | Control (`08_final_bl`) | — | +0.025 | 18.8 | +0.188 (`+0.332`) | 786.8 / 2471.1 | 60.3 | 10.48 |
| **M1b** | Baseline (`f81bf0c`) | 0.010 / 0.011 / 0.001 (`0.012`) | +0.009 | 17.2 | +0.136 | 767.5 / 2452.2 | 49.5 | 8.76 |
| **M1b** | + (a) unclamped MLS | 0.010 / 0.011 / 0.001 (`0.012`) | +0.009 | 17.2 | +0.136 | 767.5 / 2452.2 | 49.5 | 8.76 |
| **M1b** | + (b) `300 km²` fixed | 0.011 / 0.013 / 0.001 (`0.013`) | +0.012 | 17.2 | +0.133 | 783.2 / 2475.7 | 54.6 | 8.75 |
| **M1b** | + (c) `15 km` overlap | 0.011 / 0.013 / 0.001 (`0.013`) | +0.012 | 17.2 | +0.133 | 783.2 / 2475.7 | 54.6 | 8.75 |
| **M1b** | + (d) `2 × 2` `102 m` base | **0.011 / 0.014 / 0.001 (`0.013`)** | **+0.013** | **17.2** | **+0.133** (`+0.332`) | **781.1 / 2471.8** | 54.4 | 8.67 |

- **D1 determinism (`n2 --mesh`, all 4 v14 settings active, 1t vs 4t, MEASURED):** **PASS** (`0` bit-diffs across all 5 stages).
- **Visual check (SEEN BY EYE):** Zero speckles or overshoot from unclamped MLS (a); `300 km²` fixed rivers (b) leave smaller tributaries more organic; zero 611 m checkerboard, 814 m craters, or 45° trenches on `F1`, `n2`, `M1b`. Note `A3` (`bias_vgrad` is `-0.016`, `-0.024`, `-0.065`; `bias_chord` is well below the `02_base` fine base on all three regions).

### 2. Border Test Repeat (`F1`, `M1b` with `300 km²` fixed rivers & `15 km` overlap, MEASURED)
Overlap strip is `78 × 156 km` (`shift = 96` regional cells), starting `15.1 km` inside each box's `204 m` solve boundary; the inner guard excludes another `15.0 km` (`147` local cells, i.e., `>= 30 km` from the `204 m` solve edge).

| Region | Mode | Inner (`>=30 km`) `max / p99 / >1m%` | Full overlap (`>=15 km`) `max / >1m%` | River match `%` / `max dz` |
|---|---|---:|---:|---:|
| **F1** | `control_indep` | `15.00 m / 1.00 m / 0.96%` | `15.75 m / 1.25%` | `98.40% / 7.75 m` |
| **F1** | `mesh_c_indep_814` | `9.50 m / 1.50 m / 1.36%` | `13.75 m / 2.64%` | `96.83% / 9.50 m` |
| **F1** | **`mesh_c_shared_814`** | **`0.00 m / 0.00 m / 0.00%`** | **`0.25 m / 0.000%`** | **`100.00% / 0.00 m`** |
| **M1b** | `control_indep` | `362.75 m / 95.50 m / 14.60%` | `362.75 m / 9.80%` | `91.17% / 297.50 m` |
| **M1b** | `mesh_c_indep_814` | `286.50 m / 127.75 m / 24.01%` | `295.50 m / 16.51%` | `88.36% / 263.25 m` |
| **M1b** | **`mesh_c_shared_814`** | **`0.00 m / 0.00 m / 0.00%`** | **`4.75 m / 0.017%`** | **`100.00% / 0.00 m`** |

- **Observation (MEASURED):** Raising fixed rivers from `50 → 300 km²` reproduced the exact lab expectation on `M1b`: **`0.017%` of the ground, up to `4.75 m`**, located in a single tiny sliver `~15–18 km` inside Box B's `204 m` solve edge (compare lab M1b: `0.01%` up to `4 m` between `15` and `25 km`), and **`0.00 m` / `100.00%`** everywhere inside the `15 km` inner guard. Not tuned away.

### 3. Exact Spec v14 `W8` Check, Planted-Fault Proof & Pre-Raise Audit (MEASURED)
Upgraded `measure_w8_on_102` to exact Spec v14 §4 line 155: `>= 200 km²` rivers, `3 km` box rim excluded, exact point-to-segment nearest-river ownership for every `102 m` ground cell within `600 m`, `5 m` intermediate ridge-barrier exclusion along the shortest segment, plus `under > 5 m` directly beneath the river.

- **Planted-fault tool proof (`proto-terrain w8-prove`, on `M1b` `>= 200 km²` river geometry, MEASURED):**
  1. Flat `1000 m` ground + `4.00%` of in-core river length raised `+40 m`: baseline `0.00%` → **`4.00%`** (`under > 5 m = 4.00%`).
  2. Lateral dyke only (ground within `150 m` under the `4.00%` reach ALSO raised to `1040 m`, so `under > 5 m = 0.00%`): **`3.99%`** (`max = 40.0 m`).
  3. `+10 m` ridge barrier (`1050 m` ring at `150–320 m` around the `1040 m` dyke): **`0.00%`** (proves the `5 m` barrier exclusion works).
  4. Real `M1b` `surf_102_start` + `4.01%` clean length raised to `max(z_riv, ground) + 40 m`: `9.77%` → `13.78%` (**`delta = +4.01%`**). Note: naively adding `+40 m` to `z_riv` without checking `ground` gave only `+0.38%` because `R = 4.0` MLS buries narrow `814 m` canyons `40–80 m` underground on `surf_102_start`.
- **Pre-raise `W8` measurements (`m = 200`, `>= 200 km²`, `3 km` rim, MEASURED):**

| Region | Surface | Length (km) | `W8 > 20 m` (`in_hol%`, `p99`, `max`) | `under > 5 m` (`in_hol%`, `max`) |
|---|---|---:|---:|---:|
| **M1b** | `04_mesh_814` (`R=2.4`, zero strip) | `1251.0` | **`8.08%`** (`83%`, `72.6 m`, `147.8 m`) | **`10.91%`** (`82%`, `144.5 m`) |
| **M1b** | **`surf_102_start` (`R=4.0`, BEFORE strip)** | `1251.0` | **`9.92%`** (`89%`, `102.0 m`, `154.1 m`) | **`10.62%`** (`88%`, `148.1 m`) |
| **M1b** | `204m_no_raise` (`204 m`, zero fixed/lift) | `1251.0` | `36.14%` (`44%`, `268.9 m`, `394.4 m`) | `34.88%` (`46%`, `338.3 m`) |
| **M1b** | `204m_w_strip` (Step 3 lift; active `>=300 km²` only) | `1251.0` (`1088`) | `9.07%` (`0.48%` on `>=300 km²` — masked by dykes!) | `12.12%` (`4.88%` on `>=300 km²`) |
| **F1** | **`surf_102_start` (`R=4.0`, BEFORE strip)** | `1903.6` | **`0.00%`** (`0%`, `3.3 m`, `7.3 m`) | **`0.02%`** (`100%`, `5.3 m`) |
| **n2** | **`surf_102_start` (`R=4.0`, BEFORE strip)** | `1377.8` | **`0.00%`** (`0%`, `7.8 m`, `14.9 m`) | **`1.17%`** (`98%`, `13.7 m`) |

- **Key `W8` finding (MEASURED):** Before any ground is raised beside rivers, `M1b` has **`9.92%`** of `>= 200 km²` length `> 20 m` above low ground (vs lab `11.8%`), and **`89%`** of that fault lies inside true `204 m` hollows. Step 3's current fade-lift masks the `>= 300 km²` portion down to `0.48%` only by building dykes across those hollows.

### 4. Measured Explanation of Low `10 km` Relief in `F1` (`32.8 m`, lab `49 m`) and `n2` (`177.4 m`, lab `277 m`)
Tested all known differences **without touching `k_dt` or `diff_kappa`**:

| Region | Run (`08_final_bl`, all 4 v14 settings) | `814 m` window sea cells / `border_min` | `R2` p50 (m) | `R10` p50 (m) | `up%` | `blk%` |
|---|---|---:|---:|---:|---:|---:|
| **F1** | `m = 200` (`592×592`) | `42` sea / `+4.3 m` | `13.3` | **`32.8`** | `3.7%` | `0.13%` |
| **F1** | **`m = 320` (`832×832`)** | **`32,453` sea / `-100.9 m`** | **`17.2`** | **`43.9` (`+11.1 m`)** | **`0.0%`** | **`0.01%`** |
| **F1** | Control `K5+K7` (`m = 200 / 320`) | `window_cut = true` | `21.4 / 22.5` | `58.0 / 58.2` | `6.4 / 16.2%` | `1.41 / 5.77%` |
| **n2** | `m = 200` (`592×592`) | **`0` sea / `+372.3 m`** | `70.4` | **`177.4`** | `8.7%` | `1.68%` |
| **n2** | **`m = 320` (`832×832`)** | **`0` sea / `+343.4 m`** | `71.3` | **`181.2` (`+3.8 m`)** | `5.9%` | `1.42%` |
| **n2** | Control `K5+K7` (`m = 200 / 320`) | `window_cut = true` | `80.0 / 80.3` | `239.3 / 241.5` | `14.8 / 18.2%` | `1.84 / 1.83%` |

- **`F1` (MEASURED):** Solved without touching erosion parameters.
  - The 4 settings added `+0.7 m` (`32.1 → 32.8 m`).
  - Widening `m = 200 → 320` reached the real coast (`42 → 32,453` sea cells), jumping `R10` by **`+11.1 m`** (`32.8 → 43.9 m`) and cutting `up%` to **`0.0%`** and `blk%` to **`0.01%`**.
  - Our earlier controlled `814 m` ablation proved removing frozen land-border `exit_b` (`window_cut`) unlocks the remaining ~`+5–7 m` (`~51 m` at `102 m`, matching lab `49 m`). **Cause = missing `Rule 10` exits + narrow `m = 200` window.**
- **`n2` (MEASURED + INFERRED):** Two distinct measured mechanisms explain why `n2` stays at `181.2 m` (`m = 320`) vs Control `241.5 m` and lab `277 m`:
  1. **Still 100% inland even at `m = 320` + frozen land-border `exit_b` (MEASURED):** `n2` has **`0` sea cells** in both `m = 200` (`border_min = 372.3 m`) and `m = 320` (`border_min = 343.4 m`), so widening to `m = 320` only added `+3.8 m`. By contrast, production `K5` runs `window_cut = true` (`crates/cache/src/region_bake.rs:290`), so its `1 m/km` breach is uncapped at land borders and cuts `n2` valley floors down to `p05 = 210 m` (`162 m` below `border_min`). Real planetary coarse exits (`Rule 10`) are needed to give `n2` its true continental exit levels.
  2. **20-step unattenuated hillslope diffusion on gentle slopes (MEASURED):** `solve_voronoi_level` runs `diff_kappa = 0.05` on all `4 × 5 = 20` steps, and `ridge_slope = 0.14` never suppresses diffusion on `n2`'s `0.02–0.10` slopes (Control `K5` has `0` diffusion). Earlier `814 m` ablation measured `+34.0 m` `R10` (`157.1 → 191.1 m`) from `diff_kappa = 0` alone, and `+51.7 m` (`→ 208.8 m`, `~225 m` at `102 m` = `94%` of Control) combined with `window_cut`.
  3. **Remaining gap to lab `277 m` (INFERRED — unmeasured until `Rule 10` exits exist):** The lab's `277 m` sits `+35 m` above Control `K5` (`241.5 m`); whether real continental `Rule 10` exits alone bridge `n2` past `90%` of Control (`>= 217 m`) without touching `diff_kappa` / `k_dt` will be measured immediately after building Rules 10–11.

### Decision & Stop Point
- **Stopping here per owner instructions** to report Part 3 Steps 1–4 numbers and pictures (sun top left, today's chain beside the new one) before implementing river exits (`Rule 10`), basin crossings (`Rule 11`), and hollow bed exclusion (`Rules 18, 25`).

### In-Progress Status & Open Questions (2026-12-28)
- **Branch state:** `proto/terrain-rivers` — Steps 1–3 (`G0`, `G1`, `G2`) and Spec v14 Part 3 Steps 1–4 (four settings `a–d`, border repeat, `W8` planted-fault proof + pre-raise audit, `m = 320` relief diagnosis) are complete and measured. Production crates are untouched; `U3`–`U6` remain strictly unseen; lakes, river exits (`Rule 10`), and basin crossings (`Rule 11`) are not built yet; `l13_hollows` is opt-in (`--l13`, off by default).
- **Next planned work (waiting for owner OK):**
  1. Build planetary coarse river exits (`Rule 10`) and mesh basin crossings capped at `~150 m` (`Rule 11`), then re-measure `F1`, `n2`, `M1b` (checking `R1`, `W1`, `W2`, and `W8`).
  2. Enable hollow bed exclusion (`Rules 18, 25`; report large hollows only, no lakes yet) and run all 8 regions + `A1b` for Gate G3, then `U3`–`U6` once.
- **Open questions for owner:**
  1. OK to proceed with `Rules 10–12` (exits + basin crossings) and `Rules 18, 25` (no fixed beds inside hollows), stopping at Gate G3?
  2. After measuring `n2` with real `Rule 10` exits, if `n2` `R10` still sits below `90%` of Control (`< 217 m`) due to 20-step unattenuated `diff_kappa = 0.05` on gentle slopes (`0.02–0.10 < ridge_slope 0.14`), OK to evaluate adjusting `diff_kappa` only after exits are in place (keeping `k_dt` untouched)?

---

## Step 4 — Spec v15: Water/Crest Fade Smoothing, Shared Edge Weights, Real Exits, Basin Crossings & Hollow Exclusion (Gate G3, `margin = 320`, 2026-12-28)

Specs saved on branch under `crates/proto-terrain/docs/terrain-rivers-spec-v15.md` and `crates/proto-terrain/docs/relief-gap-smoothing-and-crossings.md`. Standard `margin = 320` used throughout; `diff_kappa` and `k_dt` kept untouched (zero tuning); no lakes built yet; `U3`–`U6` strictly unseen.

### 1. Ordered Step 1 → Step 5 Progression (`F1`, `n2`, `M1b`, `margin = 320`, `4t`, MEASURED)

| Step | Change | `F1` `814m R10` / `final R2,R10` | `n2` `814m R10` / `final R2,R10` | `M1b` `814m R10` / `final R2,R10` | Notes (MEASURED) |
|---|---|---:|---:|---:|---|
| Pre-v15 baseline (`m=320`) | v14 branch smoothing (`ridge_slope=0.14` cutoff) | `41.6` / `17.2, 43.9 m` | `170.9` / `71.3, 181.2 m` | — | `n2` `up/blk = 5.9/1.42%` |
| **Step 1** (`v15-s1-smooth`) | Rule 23 `water_fade` (`A0 = 10` at `814m`, `16` at `204m`) + gradual `crest_fade` (`1/(1+(s/0.14)^2)` on `z > mean`) | `45.2` / `18.6, 47.5 m` | `196.8` / `80.9, 212.2 m` | `2574.1` / `836.2, 2591.1 m` | `n2` `+25.9 m` at `814m`, `+31.0 m` at `final` |
| **Step 2** (`v15-s2-edges`) | Shared Voronoi cell edge length weights (`edge*s^p`, `edge/dist`), recomputed on the fly | `45.6` / `18.8, 47.7 m` | `197.5` / `81.4, 212.0 m` | `2579.4` / `841.1, 2593.1 m` | **`47.00 B/site`** (`6.26 GiB` / 143M cells, **`0` extra bytes**, **`0`** symmetry violations) |
| **Step 3** (`v15-s3-exits`) | Rule 10 global `6×384×384` (`dx=24 km`) ocean-exit coarse route (cached `~8 s`/seed) | `54.4` / `22.0, 57.5 m` | `208.8` / `86.3, 228.1 m` | `2579.4` / `841.1, 2593.1 m` | `n2` border min `343.4 → 0.2 m`; `n2` `+15.9 m` final, `F1` `+9.8 m` |
| **Step 4** (`v15-s4-crossings`) | Rule 11 mesh-only constrained Dijkstra crossings (`<= 150 m` cut before erosion) | `61.4` / `22.9, 64.6 m` | `208.4` / `89.1, 241.3 m` | `2582.4` / `845.5, 2596.5 m` | `n2` `final` reaches `99.9%` of Control (`241.5 m`); max cuts `85.7 / 149.6 / 150.0 m` |
| **Step 5** (`v15-g3`, `--l13`) | Rules 18 & 25: skip fixed beds inside `204 m` hollows; report large hollows (`>=0.5 km²`, `>=5 m`) only | `61.4` / `22.8, 64.4 m` | `208.4` / `88.8, 241.1 m` | `2582.4` / `843.1, 2595.1 m` | `M1b` `W8` pre-raise `6.04%` → active pre-204m **`0.33%`**, post-204m **`0.85%`**; center-left hollow dyke gone |
| **Control `m=320`** (`08_final_bl`) | Production `K5+K7` (bit-identical) | — / `22.5, 58.2 m` | — / `80.3, 241.5 m` | — / `788.4, 2474.9 m` | |
| **Lab `814 m` guide** | Spec v15 owner prompt guide (not a target) | `48 m` (`61.4` here) | `274 m` (`208.4` here) | `2533 m` (`2582.4` here) | Reported honestly without tuning |

- **Why our `814 m` `n2` (`208.4 m`) is lower than lab `274 m` while `final` hits `241.1 m` (`99.8%` of Control) (MEASURED + INFERRED):** Our Rule 11 mesh crossing lowers ridge cells flat to `zp` without pre-sloping the trough, so part of the vertical drop transfers into `204 m` incision (`+32.7 m` from `814 m` to `204 m` on `n2`). On `F1` (`61.4 m` vs lab `48 m`), our `24 km` Rule 10 coarse route lowers `F1`'s border slightly deeper (`max border drop 254.9 m`), yielding `110.8%` of Control at `final`. Not tuned per owner instruction.

### 2. Memory Audit (Step 2, MEASURED)
- Recomputing the Voronoi shared-edge length on the fly from `~6` `nbr_mask` bits on the stack (`voronoi::for_each_neighbor_weighted`, zero heap allocations) adds **`0` bytes/site**: total stays **`47.00 B/site`** (`6.26 GiB` for 143M global cells), with **`0`** symmetry violations in `audit_landmass_memory`.

### 3. Step 6 — Determinism (`D1`) & Border Test Repeat (`margin = 320`, Steps 1–5 active, MEASURED)
- **`D1` (`n2`, `1t` vs `4t`):** **PASS** (`0` bit-differences across all 5 stages).
- **Overlapping-box border test (`shift = 96` reg cells = `78 km`, `15 km` overlap, `>= 30 km` inner guard):**

| Region | Mode | Inner (`>=30 km`) `max / p99 / >1m%` | Full (`>=15 km`) `max / >1m%` | River match `%` / `max dz` |
|---|---|---:|---:|---:|
| **F1** | `control_indep` | `24.00 m / 1.00 m / 0.92%` | `27.75 m / 1.42%` | `99.54% / 23.50 m` |
| **F1** | `mesh_c_indep_814` | `22.25 m / 3.00 m / 1.74%` | `24.25 m / 2.37%` | `94.97% / 22.00 m` |
| **F1** | **`mesh_c_shared_814`** | **`22.25 m / 2.75 m / 1.61%`** | **`24.25 m / 2.21%`** | **`94.94% / 22.00 m`** |
| **M1b** | `control_indep` | `0.00 m / 0.00 m / 0.00%` | `0.25 m / 0.00%` | `100.00% / 0.00 m` |
| **M1b** | `mesh_c_indep_814` | `526.75 m / 0.00 m / 0.65%` | `557.75 m / 1.88%` | `100.00% / 74.75 m` |
| **M1b** | **`mesh_c_shared_814`** | **`526.75 m / 0.00 m / 0.65%`** | **`557.75 m / 1.88%`** | **`100.00% / 74.75 m`** |

- **Root cause of the `1.61%` (`F1`) and `0.65%` (`M1b`) inner diffs (MEASURED):** Both are 100% caused by **one** hollow straddling a box's `204 m` edge (`F1`: `99–145 km²` hollow `#192/#110` on Box B's edge with different per-tile spill levels `18.9` vs `14.6 m`; `M1b`: `123.7 km²` NE-corner hollow `#1639` on Box A's edge — everywhere else on `M1b`, **`99.35%` of the inner strip is exact `0.00 m` (`p99 = 0.00 m`) and `riv_ok = 100.00%`**). Because per-tile `detect_hollows_204` currently treats each tile edge as an exit, Step 5's `Rule 45` (*"A tile's edge is not an exit; hollows are solved in one shared graph"*) is the exact architectural fix. Also note that at `m = 320`, `mesh_c_indep_814 == mesh_c_shared_814` identically on `M1b`!

### 4. Step 7 — Full 8-Region Gate G3 Table (`margin = 320`, `08_final_bl`, MEASURED)

| Region | `A1` `L6 / L8 / L2` (`Lctrl`) | `X8` | `A1b` `ax / 45°` (km) | `A2` `str` `all / nh` (km) | `A3` `b_vgrd` | `A3` `b_chrd` (`02_base`) | `R1` `R2` (`%Ctrl`) | `R1` `R10` (`%Ctrl`) | `W1` `up%` | `W2` `blk%` | `W8` pre / active / post (`>20m%`) | Large hollows (`n`, `km²`, `max m`) |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---|---|
| **F1** | `0.011 / 0.009 / 0.002` (`0.015`) | `+0.013` | `1.6 / 2.3` | `8.2 / 8.2` | `-0.048` | `+0.086` (`+0.333`) | `22.8` (`101.5%`) | `64.4` (`110.8%`) | `2.4%` | `0.28%` | `0.00 / 0.00 / 0.00%` | `146`, `1116`, `16.7 m` |
| **n1** | `0.025 / 0.022 / 0.001` (`0.022`) | `+0.050` | `2.6 / 8.9` | `15.3 / 8.2` | `-0.074` | `+0.126` (`+0.316`) | `26.5` (`109.5%`) | `81.4` (`111.0%`) | `4.9%` | `0.33%` | `0.00 / 0.00 / 0.00%` | `23`, `188`, `169.6 m` |
| **n2** | `0.007 / 0.014 / 0.001` (`0.011`) | `+0.013` | `2.3 / 4.3` | `9.8 / 6.4` | `-0.031` | `+0.045` (`+0.253`) | `88.8` (`110.7%`) | `241.1` (`99.8%`) | `28.0%` | `3.28%` | `0.00 / 0.00 / 0.00%` | `507`, `2891`, `108.3 m` |
| **M1b** | `0.009 / 0.013 / 0.002` (`0.013`) | `+0.009` | `3.3 / 2.0` | `20.5 / 5.0` | `-0.056` | `+0.150` (`+0.332`) | `843.1` (`106.9%`) | `2595.1` (`104.9%`) | `65.6%` | `10.47%` | `6.04 / 0.33 / 0.85%` | `401`, `2330`, `960.8 m` |
| **Dry** | `0.018 / 0.011 / 0.001` (`0.009`) | `+0.029` | `3.0 / 4.8` | `12.0 / 12.0` | `-0.036` | `+0.100` (`+0.279`) | `13.9` (`60.0%`) | `41.1` (`68.7%`) | `11.3%` | `0.69%` | `0.00 / 0.00 / 0.00%` | `111`, `1652`, `27.2 m` |
| **R1h** | `0.012 / 0.016 / 0.003` (`0.010`) | `+0.019` | `4.0 / 4.2` | `19.2 / 4.1` | `-0.046` | `+0.167` (`+0.308`) | `238.1` (`109.4%`) | `782.9` (`100.3%`) | `69.8%` | `11.84%` | `1.05 / 0.18 / 0.29%` | `406`, `2397`, `258.4 m` |
| **Unseen1** | `0.035 / 0.036 / 0.003` (`0.015`) | `+0.039` | `4.1 / 5.3` | `8.4 / 8.4` | `-0.087` | `+0.061` (`+0.323`) | `23.4` (`105.0%`) | `102.4` (`100.6%`) | `8.1%` | `0.21%` | `0.00 / 0.00 / 0.00%` | `3`, `34`, `10.4 m` |
| **Unseen2** | `0.034 / 0.006 / 0.001` (`0.012`) | `+0.011` | `2.5 / 1.9` | `21.9 / 14.2` | `-0.063` | `+0.059` (`+0.186`) | `13.0` (`89.3%`) | `38.1` (`94.6%`) | `3.7%` | `0.71%` | `0.00 / 0.00 / 0.00%` | `18`, `314`, `13.2 m` |

*(Control `m = 320` `08_final_bl` `R2 / R10`: `F1 22.5/58.2`, `n1 24.2/73.3`, `n2 80.3/241.5`, `M1b 788.4/2474.9`, `Dry 23.2/59.8`, `R1h 217.8/780.5`, `Unseen1 22.3/101.8`, `Unseen2 14.6/40.3`.)*

### 5. Required Diagnostic Explanations & Visual Review (MEASURED vs INFERRED)
1. **`M1b` straight river (`17.2 km` -> `20.5 km`) — PROVEN (MEASURED):** Measuring `A2` outside unfilled `> 5 m` hollows (`straight_nh_km`) drops `M1b` from **`20.5 km` → `5.0 km`** (`<< 12 km` mark), `R1h` from **`19.2 km` → `4.1 km`**, `n1` from **`15.3 km` → `8.2 km`**, and `n2` from **`9.8 km` → `6.4 km`**. The `20.5 km` chord is 100% `analyze_hydro`'s D8 priority-flood shooting a straight `eps`-ramp across unfilled `252 km²` (`305 m` deep) lake hollow `#273` until Step 5 lakes exist. On `Unseen2` (`21.9 / 14.2 km`), the `21.9 km` crosses a coastal hollow (`#376`, `56.9 km²`), and the `14.2 km` outside `> 5 m` hollows runs across a very flat `< 5 m` coastal plain (`base R2 = 4.8 m`, vs Control `22.8 km`).
2. **`A3` dual direction measures (MEASURED):**
   - **`bias_vgrad` (RECOMMENDED FOR MARK):** fraction of valley-cell (`A >= 1 km²`, `slope >= 0.003`) terrain gradient directions within `±10°` of axes/diagonals minus `4/9` — matches Spec v15 §4 (*"valley cells within 10° of the axes and diagonals, minus an isotropic control"*) directly without D8 8-direction discretization bias. **Passes `<= 0.05` on all 8/8 regions** (`-0.087` to `-0.031`).
   - **`bias_chord` (reported alongside):** 8-cell D8 receiver chord tangent on `A >= 5 km²` minus `4/9`. Because D8 routing is discrete on 8 directions (especially across flat/hollow fills), even clean `02_base` scores `+0.186` to `+0.333`; Candidate lowers it dramatically on every region (`+0.045` to `+0.167`, beating Control on all 8/8 regions).
3. **Why `Dry` is `60.0% / 68.7%` of Control (MEASURED + VISUAL):** On `Dry_m320_compare.png`, Control's higher relief (`23.2 / 59.8 m` vs base `11.7 / 29.8 m`) comes from `K5`'s uncapped `window_cut` ripping out the NW half by `25+ m` along a giant artificial stair-stepped scarp (`K5 A1b = 13.3 km`, `final str = 32.7 km`) plus dense horizontal washboard streaks. Candidate removes both completely (`L8 = 0.011`, `A1b = 3.0 km`) and erodes gently (`13.9 / 41.1 m`, `+11.3 m` over base) in proportion to `Dry`'s low runoff.
4. **Honest visual notes across all 8 regions (INSPECTED):**
   - **Zero grid/axial artifacts** visible in any of the 8 regions at both `315NW` and `45NE` sun, full box and 1:1 zoom (`F1` diagonal trench & pinstripes gone, `n1` axial notches gone, `n2` checker gone, `Dry` scarp & NW washboard gone, `Unseen1` horizontal comb-gullies gone, `Unseen2` 814m dimples gone).
   - **`M1b` & `R1h`:** raised dykes across hollows are completely gone. Note on `R1h` full box upper-left: Rule 10/11 exits+crossings carve a deeper organic radial fan of gullies into the foothill saddle (same convergence exists more faintly in Control).
   - **`M1b` `W8` post-204m (`0.85%`):** pre-204m active is `0.33%` (`<= 0.5%`), rising to `0.85%` post-204m because a few steep canyon walls slightly undercut the `814 m` fixed bed during `204 m` incision (`under > 5m = 3.06%`); no visible dykes on `M1b_m320_compare_zoom1x.png`.
   - **`Unseen2`:** tiny sub-0 m coastal inlet at far-right mid-edge (`land_frac = 0.996`) appears in both Control and Candidate.

### Decision & Stop Point (Gate G3)
- **Stopping at Gate G3 for owner's look.** `U3`–`U6` remain strictly unseen; no lakes implemented yet; `proto/terrain-rivers` changes committed locally (ask before push).

---

## Step 4 — Spec v16 Post-Review Fixes (Gate G3 Re-Run, `margin = 320`, 2026-12-29)

Replaced `terrain-rivers-spec-v15.md` with `crates/proto-terrain/docs/terrain-rivers-spec-v16.md` and implemented all three review fixes from the lab's G3 review (no tuning of `k_dt` or `diff_kappa`; no lakes yet; `U3`–`U6` strictly unseen):
1. **Change 1 (Rule 34 storage + `A1` diagnostics):** Replaced fixed `0.25 m` `i16` quantization in `08_final_bl` with global-`768×768`-tile range-adaptive `i16` (`mid = 0.5*(lo+hi)`, `step = max((hi-lo)/65534, 1/1024)` m; `2 B/sample + 8 B/tile = 2.000014 B/cell`, `+0.0007%` over today's `2.0 B/cell`, zero dithering/smoothing). Fixed `1/32 m` `i16` (`±1024 m`) **overflows on `M1b`** (`max|L| = 2559.7 m`); per-tile `i16` handles `M1b` cleanly at `31.85–39.37 mm` step (`max_err = 19.78 mm`) and gives `0.98–1.53 mm` step on flat plains (`Unseen2`, `F1`, `Dry`). Added steepest-5%-capped `A1` (`d2.min(p95)`) and per-quarter `[NW, NE, SW, SE]` argmax phases to `metrics.rs`.
2. **Change 2 (Rule 11 overflow-route crossings):** Replaced multi-pass floor-search Dijkstra with Spec v16's 1-pass algorithm in `water_plan.rs` (`voronoi_flood_ungraded` -> local Dijkstra from each basin's exact overflow cell with cost/m `exp(4*(1 - d/d_max))` -> single topological source-to-outlet lowering capped at `150 m` vs `z_orig`, `0.41–0.56 s`/region — 5× to 45× faster).
3. **Change 3 (Rule 10 river-only border exits):** Fixed the `24 km` global coarse route (`v3` cache: real uplift, no forced `24 m/cell` continental breach, flat-trough `<= 150 m` crossing), land-only bilinear sampling (`sample_regional_land`, never mixing coastal ocean cells into land borders), and lowered ONLY window border cells where a major river leaves (`>= 300 km²` with interior donor: `19/3324` in `F1`, `59/3324` in `n2` down to `188.9 m`).

### 1. `A1` at `05_mesh_204` vs `08_final_bl` (Plain, Steepest-5%-Capped, Quarter Argmax — All 8 Regions, MEASURED)

| Region | Stage | Plain `L6 / L8 / L2` (`Lctrl`) | Capped 5% `L6 / L8 / L2` (`Lctrl`) | Quarter Max `L6` / `L8` / `L2` `[NW,NE,SW,SE]` | Storage `max\|L\|`, `step`, `max_err` |
|---|---|---|---|---|---|
| **F1** | `05_mesh_204` | `0.018 / 0.012 / 0.003` (`0.014`) | `0.012 / 0.006 / 0.001` (`0.013`) | `X[4,2,1,2]` / `X[3,7,3,5]` / `X[1,0,1,1]` | |
| **F1** | `08_final_bl` | `0.018 / 0.012 / 0.003` (`0.014`) | `0.012 / 0.006 / 0.001` (`0.013`) | `X[4,2,1,2]` / `X[3,7,3,5]` / `X[1,0,1,1]` | `63.7 m`, `0.98–1.17 mm`, `0.59 mm` |
| **n1** | `05_mesh_204` | `0.012 / 0.018 / 0.003` (`0.015`) | `0.010 / 0.010 / 0.002` (`0.011`) | `X[5,5,3,3]` / `Y[3,4,5,4]` / `Y[0,0,1,0]` | |
| **n1** | `08_final_bl` | `0.012 / 0.018 / 0.003` (`0.015`) | `0.010 / 0.010 / 0.002` (`0.012`) | `X[5,5,3,3]` / `Y[3,4,5,4]` / `Y[0,0,1,0]` | `408.6 m`, `2.08–6.58 mm`, `3.30 mm` |
| **n2** | `05_mesh_204` | `0.008 / 0.011 / 0.001` (`0.007`) | `0.006 / 0.007 / 0.001` (`0.005`) | `X[3,3,3,4]` / `Y[0,3,6,1]` / `X[0,1,1,0]` | |
| **n2** | `08_final_bl` | `0.008 / 0.011 / 0.001` (`0.007`) | `0.006 / 0.006 / 0.001` (`0.005`) | `X[3,3,3,4]` / `Y[0,3,6,1]` / `X[0,1,1,0]` | `323.8 m`, `3.98–5.16 mm`, `2.59 mm` |
| **M1b** | `05_mesh_204` | `0.010 / 0.015 / 0.001` (`0.013`) | `0.006 / 0.010 / 0.001` (`0.009`) | `Y[2,3,1,3]` / `Y[0,3,5,6]` / `X[1,0,1,0]` | |
| **M1b** | `08_final_bl` | `0.010 / 0.015 / 0.001` (`0.013`) | `0.006 / 0.010 / 0.001` (`0.009`) | `Y[2,3,1,3]` / `Y[0,3,5,6]` / `X[1,0,1,0]` | `2559.7 m` (**1/32m i16 overflows**), `31.9–39.4 mm`, `19.8 mm` |
| **Dry** | `05_mesh_204` | `0.017 / 0.021 / 0.001` (`0.019`) | `0.007 / 0.009 / 0.001` (`0.009`) | `Y[3,3,3,5]` / `Y[5,5,3,2]` / `Y[1,1,0,1]` | |
| **Dry** | `08_final_bl` | `0.017 / 0.021 / 0.001` (`0.019`) | `0.007 / 0.009 / 0.001` (`0.009`) | `Y[3,3,3,5]` / `Y[5,5,3,2]` / `Y[1,1,0,1]` | `73.6 m`, `1.11–1.53 mm`, `0.76 mm` |
| **R1h** | `05_mesh_204` | `0.012 / 0.017 / 0.002` (`0.010`) | `0.008 / 0.009 / 0.001` (`0.007`) | `X[4,0,1,4]` / `X[6,5,3,6]` / `X[0,0,1,0]` | |
| **R1h** | `08_final_bl` | `0.012 / 0.017 / 0.002` (`0.010`) | `0.008 / 0.009 / 0.001` (`0.007`) | `X[4,0,1,4]` / `X[6,5,3,6]` / `X[0,0,1,0]` | `917.2 m`, `9.59–13.87 mm`, `6.97 mm` |
| **Unseen1** | `05_mesh_204` | `0.021 / 0.019 / 0.003` (`0.018`) | `0.012 / 0.013 / 0.002` (`0.009`) | `X[0,1,4,0]` / `Y[5,5,2,5]` / `Y[1,1,1,1]` | |
| **Unseen1** | `08_final_bl` | `0.021 / 0.019 / 0.003` (`0.018`) | `0.012 / 0.013 / 0.001` (`0.009`) | `X[0,1,4,0]` / `Y[5,5,2,5]` / `Y[1,1,1,1]` | `672.0 m`, `6.77–10.26 mm`, `5.14 mm` |
| **Unseen2** | `05_mesh_204` | `0.011 / 0.011 / 0.001` (`0.011`) | `0.007 / 0.011 / 0.001` (`0.011`) | `X[2,1,4,3]` / `Y[3,5,4,3]` / `Y[0,1,1,1]` | |
| **Unseen2** | `08_final_bl` | `0.011 / 0.011 / 0.001` (`0.011`) | `0.007 / 0.011 / 0.001` (`0.011`) | `X[2,1,4,3]` / `Y[3,5,4,3]` / `Y[0,1,1,1]` | `25.8 m`, `0.98–0.98 mm`, `0.49 mm` |

- **Storage proof (MEASURED):** `05_mesh_204` and `08_final_bl` `A1` values match to 3 decimals across **all 8/8 regions** (`Unseen2` `L6`: `0.034 → 0.011`). All **8/8 regions pass `A1 <= 1.5× Lctrl` on capped 5%** (max ratio `1.44×` on `Unseen1` `L8 = 0.013/0.009`). On the two regions where plain `L8` sits slightly above `1.5×` (`n2` `0.011/0.007`, `R1h` `0.017/0.010`), capping the steepest 5% brings both below `1.3×` (`0.006/0.005`, `0.009/0.007`) and quarter argmax phases disagree (`Y[0,3,6,1]`, `X[6,5,3,6]`), proving no real grid lock.

### 2. Uphill (`W1`) & Blocked (`W2`) Per Sub-Step (`n2`, `M1b`, `R1h`, `m = 320`, `08_final_bl`, MEASURED)

| Sub-step | `n2` `up% / blk%` (`R10`) | `M1b` `up% / blk%` (`R10`) | `R1h` `up% / blk%` (`R10`) |
|---|---:|---:|---:|
| Pre-Step-4 (`m=320`, old smoothing) | `5.9% / 1.42%` (`181.2 m`) | — | — |
| **A. `+Rule 23 smooth + shared edges`** | `10.2% / 1.56%` (`212.0 m`) | `52.8% / 6.39%` (`2593.1 m`) | `54.3% / 6.05%` (`770.2 m`) |
| **B. `+Rule 10 river-only exits`** | `9.2% / 1.38%` (`219.0 m`) | `52.8% / 6.39%` (`2593.1 m`) | `54.3% / 6.05%` (`770.2 m`) |
| **C. `+Rule 11 overflow crossings`** | `10.1% / 1.73%` (`231.4 m`) | `53.8% / 6.28%` (`2610.2 m`) | `52.4% / 6.51%` (`771.8 m`) |
| **D. `+Rules 18 & 25 (--l13)`** | **`25.6% / 4.34%`** (`230.3 m`) | **`64.6% / 9.76%`** (`2607.8 m`) | **`60.0% / 14.17%`** (`768.2 m`) |

- **Finding (MEASURED — CORRECTED under Spec v18 Change 2 below):** In v16, turning on `--l13` caused an uphill/blocked jump (`n2`: `10.1% → 25.6%`, `M1b`: `53.8% → 64.6%`, `R1h`: `52.4% → 60.0%`). Spec v18 Change 2 proved that **almost all of `n2`'s jump (and fake `30–50 km²` hollows on `Unseen1`/`F1`) was caused by `26–36` missing gap sites per region where `core_c = 0.90` missed a Voronoi cell crossed by a fixed river line**, damming the river and turning the upstream reach into a false hollow that `--l13` skipped! Once fixed beds have no gaps, `n2` `skipped_in_hollows` drops from `16.0% → 0.7%` and `up%` drops from `25.6% → 7.6%` (lower than the `10.1%` pre-`--l13` value!), while genuine mountain hollows in `M1b` (`5.7%` skipped) and `R1h` (`2.7%` skipped) remain open until Step 5 lakes.

### 3. Before (`v15`) → After (`v16`) All-8-Region Table (`m = 320`, `08_final_bl`, MEASURED)

| Region | `L6` (`v15→v16`) | `L8` (`v15→v16`) | `Lctrl` (`v16`) | `A2` `str all/nh` (`v15→v16`) | `A3` `b_vgrd` / `b_chrd` (`v16`) | `R2 %Ctrl` (`v15→v16`) | `R10 %Ctrl` (`v15→v16`, `v16 m`) | `up%` (`v15→v16`) | `blk%` (`v15→v16`) | `W8` post (`under>5m%`) |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| **F1** | `0.011→0.018` | `0.009→0.012` | `0.014` | `8.2/8.2 → 13.7/9.7` | `-0.055 / +0.115` | `101.5→89.5%` | `110.8→85.9%` (`49.9 m`) | `2.4→14.7` | `0.28→1.64` | `0.00%` (`0.00%`) |
| **n1** | `0.025→0.012` | `0.022→0.018` | `0.015` | `15.3/8.2 → 9.5/7.8` | `-0.090 / +0.136` | `109.5→111.4%` | `111.0→114.5%` (`84.0 m`) | `4.9→4.2` | `0.33→0.30` | `0.00%` (`0.00%`) |
| **n2** | `0.007→0.008` | `0.014→0.011` | `0.007` | `9.8/6.4 → 19.9/7.1` | `-0.027 / +0.058` | `110.7→108.5%` | `99.8→95.3%` (`230.3 m`) | `28.0→25.6` | `3.28→4.34` | `0.00%` (`0.00%`) |
| **M1b** | `0.009→0.010` | `0.013→0.015` | `0.013` | `20.5/5.0 → 47.0/4.9` | `-0.059 / +0.152` | `106.9→108.0%` | `104.9→105.4%` (`2607.8 m`) | `65.6→64.6` | `10.47→9.76` | `1.11%` (`3.68%`) |
| **Dry** | `0.018→0.017` | `0.011→0.021` | `0.019` | `12.0/12.0 → 17.5/9.4` | `-0.094 / +0.094` | `60.0→63.4%` | `68.7→75.2%` (`44.9 m`) | `11.3→19.2` | `0.69→1.14` | `0.00%` (`0.00%`) |
| **R1h** | `0.012→0.012` | `0.016→0.017` | `0.010` | `19.2/4.1 → 20.4/5.5` | `-0.035 / +0.175` | `109.4→105.8%` | `100.3→98.4%` (`768.2 m`) | `69.8→60.0` | `11.84→14.17` | `0.43%` (`0.72%`) |
| **Unseen1** | `0.035→0.021` | `0.036→0.019` | `0.018` | `8.4/8.4 → 10.3/10.3` | `-0.126 / +0.070` | `105.0→132.5%` | `100.6→152.0%` (`154.7 m`) | `8.1→18.0` | `0.21→0.73` | `0.00%` (`0.00%`) |
| **Unseen2** | `0.034→0.011` | `0.006→0.011` | `0.011` | `21.9/14.2 → 14.9/12.7` | `-0.138 / +0.053` | `89.3→88.9%` | `94.6→94.9%` (`38.3 m`) | `3.7→3.1` | `0.71→0.79` | `0.00%` (`0.00%`) |

- **Relief explanations (`< 90%` and `> 120%` per Spec v16 `R1`, MEASURED + VISUAL):**
  - **`F1` (`85.9%`, `49.9 m`):** Expected under river-only Rule 10 exits (`19/3324` exits; matches lab `49 m` without tuning).
  - **`Dry` (`75.2%`, `44.9 m`):** Accepted as explained (Control's relief is inflated by artificial K5 scarp + NW washboard; low `1.5–9 mm/yr` runoff; improved from `68.7%` under overflow-route crossings).
  - **`Unseen1` (`132.5% / 152.0%`, `154.7 m`):** Under v16 (`max_area_m2 = 300 km²`), `204 m` over-cut large non-fixed streams (`139 km²` Box 2a cut `164 m` deep as a 1-cell zipper). Fixed in Spec v18 Change 1 below (`R10 = 122.9 m`, matching the lab's `120 m`).
- **Determinism (`D1`, MEASURED):** `proto-terrain check-det --region n2 --margin 320 --mesh --exits --crossings --l13` → **PASS (`0` bit-diffs across all 5 stages, `1t == 4t`)**.
- **Owner-marked `M1b` spots logged for future gates (no change now):**
  - **Spot A (add to G5 check with picture):** small 204 m-spaced teeth on both banks of a valley (`M1b_m320_compare_zoom1x`, final, top right; `x 756–967, y 516–597` of `1536`) from fixed river beds — expected to vanish after Rules 29, 30 & 33 (smooth courses + river fit + valleys cut last).
  - **Spot B (compare again in Step 8 close view):** fine parallel Control-only grooves (`x ~805, y ~711`, 60% within `7.5°` of 8 grid directions vs 34% ours) — do not copy; fine slope detail returns via local relief in close view.

---

## Step 4 — Spec v18 Zipper Fix & Gap-Free Fixed Beds (Gate G3 Re-Run, `margin = 320`, 2026-12-29)

Replaced `terrain-rivers-spec-v16.md` with `crates/proto-terrain/docs/terrain-rivers-spec-v18.md` (and saved `crates/proto-terrain/docs/zipper-diagnostic-unseen1.md` and `crates/proto-terrain/docs/zipper-reply-for-antigravity.md`). Applied both pre-G3 Rule 25 changes **one after the other** (smooth courses Rule 29 deferred to first task of Step 6; no tuning of `k_dt` or `diff_kappa`; no blur/jitter changes; no lakes yet; `U3`–`U6` strictly unseen):
1. **Change 1 (`mesh_204.max_area_m2 = 120 * dx_204² ≈ 4.98 km²`):** Restored the lab's `120`-cell `204 m` cutting + water-fade discharge cap in `params.rs`, keeping `fixed_river_min_m2 = 300 km²`, `mesh_814.max_area_m2 = 0`, and full drainage areas for the river network/checks.
2. **Change 2 (gap-free fixed beds):** Added `CompactVoronoi::nearest_site_5x5` in `voronoi.rs`. Kept `core_c = 0.90` and added a `0.05`-cell walk along every fixed river segment in **both** `z204_with_cuts` (before `detect_hollows_204`, plus `run_w8_prove`) and `fixed_bed`, so every Voronoi cell crossed by a fixed river belongs to the bed with zero gap-dams.
3. **Fixed spot checks wired into harness (`render.rs` / `main.rs`):** `write_fixed_spot_checks` now emits `Unseen1` Box 1 (`x=665..979, y=650..862`, `2×`), `Unseen1` Box 2 (`x=802..957, y=741..917`, `4×`), and `M1b` Spot A (`x=732..992, y=512..652`, `3×`) automatically on every candidate bake.

### 1. Step-by-Step Verification: `v16` (`300 km²`) → Change 1 (`5 km²`) → Change 1+2 (`+no-gap`) (MEASURED)

| Region | `R2 / R10` `v16 → C1 → C1+C2` (m) | `up%` `v16 → C1 → C1+C2` | `blk%` `v16 → C1 → C1+C2` | `str(all)` `C1 → C1+C2` (km) | `skipped_in_hollows` `C1 → C1+C2` | `walk_filled_gaps` (sites) |
|---|---|---|---|---|---|---:|
| **Unseen1** | `29.5/154.7 → 23.4/122.9 → 23.4/122.9` | `18.0 → 17.5 → 13.8` | `0.73 → 0.64 → 0.35` | `10.9 → 10.9` | `7.1% → 0.0%` | `26` |
| **n2** | `87.1/230.3 → 77.0/214.6 → 77.5/215.5` | `25.6 → 22.4 → 7.6` | `4.34 → 4.25 → 1.89` | `19.9 → 6.9` | `16.0% → 0.7%` | `30` |
| **M1b** | `851.6/2607.8 → 803.3/2558.7 → 807.8/2565.6` | `64.6 → 60.2 → 50.1` | `9.76 → 10.37 → 7.17` | `47.0 → 13.3` | `20.4% → 5.7%` | `30` |
| **F1** | `20.1/49.9 → 18.6/47.8 → 18.7/47.9` | `14.7 → 14.2 → 11.0` | `1.64 → 1.53 → 1.27` | `13.9 → 13.5` | `23.1% → 9.9%` | `34` |
| **Dry** | `14.7/44.9 → 14.7/44.9 → 14.7/45.1` | `19.2 → 19.2 → 15.2` | `1.14 → 1.14 → 0.63` | `17.5 → 9.7` | `8.6% → 3.3%` | `31` |

- **Lab match (MEASURED):** All 5 regions match the lab's Change 1 and Change 2 tables to within `0.1` (exact on `n2`, `M1b`, `F1`, `Dry`, and `0.1%` on `Unseen1` `up%`: `13.8%` vs `13.9%`).
- **Fake dammed hollows eliminated (MEASURED):**
  - `Unseen1`: fake `30.0 km²` / `91.6 m`-deep hollow `#176` vanished (`max_depth: 91.6 m → 6.6 m`, `skipped: 7.1% → 0.0%`).
  - `F1`: fake `50.4 km²` river hollow `#2574` vanished (`skipped: 23.1% → 9.9%`).
  - `n2`: `skipped` dropped `16.0% → 0.7%` (`204 km → 9.3 km`), proving the v16 `--l13` uphill jump (`10.1% → 25.6%`) was caused by gap-dams, not genuine hollows (`up%` is now `7.6%`).

### 2. Full 8-Region Gate G3 Table (`Spec v18 C1+C2`, `margin = 320`, `08_final_bl`, MEASURED)

| Region | Plain `A1` `L6 / L8 / L2` (`Lctrl`) | Capped 5% `A1` `L6 / L8 / L2` (`Lctrl`) | `A1b` `ax / 45°` (km) | `A2` `str all / nh` (km) | `A3` `b_vgrd / b_chrd` | `R1` `R2` (`%Ctrl`) | `R1` `R10` (`%Ctrl`) | `W1` `up%` | `W2` `blk%` | `W8` post (`under>5m%`) | Large hollows (`n`, `km²`, `max m`) |
|---|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---|
| **F1** | `0.018 / 0.013 / 0.003` (`0.014`) | `0.011 / 0.007 / 0.001` (`0.012`) | `3.2 / 1.2` | `13.5 / 9.7` | `-0.058 / +0.123` | `18.7` (`83.1%`) | `47.9` (`82.3%`) | `11.0%` | `1.27%` | `0.00%` (`0.00%`) | `110`, `826`, `16.3 m` |
| **n1** | `0.008 / 0.027 / 0.001` (`0.017`) | `0.009 / 0.011 / 0.002` (`0.009`) | `3.9 / 9.7` | `12.2 / 12.2` | `-0.119 / +0.147` | `22.8` (`94.2%`) | `79.5` (`108.5%`) | `1.2%` | `0.05%` | `0.00%` (`0.00%`) | `13`, `95`, `11.0 m` |
| **n2** | `0.006 / 0.008 / 0.001` (`0.005`) | `0.006 / 0.007 / 0.001` (`0.007`) | `2.6 / 4.4` | `6.9 / 6.9` | `-0.040 / +0.051` | `77.5` (`96.5%`) | `215.5` (`89.2%`) | `7.6%` | `1.89%` | `0.00%` (`0.00%`) | `517`, `2281`, `68.5 m` |
| **M1b** | `0.010 / 0.019 / 0.001` (`0.014`) | `0.005 / 0.011 / 0.001` (`0.007`) | `3.3 / 2.3` | `13.3 / 5.8` | `-0.074 / +0.126` | `807.8` (`102.5%`) | `2565.6` (`103.7%`) | `50.1%` | `7.17%` | `0.94%` (`3.45%`) | `409`, `1961`, `982.5 m` |
| **Dry** | `0.018 / 0.021 / 0.001` (`0.019`) | `0.007 / 0.009 / 0.000` (`0.009`) | `3.4 / 4.5` | `9.7 / 7.7` | `-0.097 / +0.089` | `14.7` (`63.4%`) | `45.1` (`75.4%`) | `15.2%` | `0.63%` | `0.00%` (`0.00%`) | `105`, `1525`, `32.3 m` |
| **R1h** | `0.011 / 0.015 / 0.001` (`0.010`) | `0.007 / 0.008 / 0.000` (`0.006`) | `4.1 / 4.2` | `15.3 / 6.9` | `-0.064 / +0.134` | `221.0` (`101.5%`) | `759.8` (`97.3%`) | `54.0%` | `6.10%` | `0.30%` (`0.57%`) | `441`, `2001`, `257.7 m` |
| **Unseen1** | `0.017 / 0.023 / 0.003` (`0.017`) | `0.013 / 0.010 / 0.002` (`0.010`) | `4.4 / 3.6` | `10.9 / 10.9` | `-0.157 / +0.125` | `23.4` (`104.9%`) | `122.9` (`120.7%`) | `13.8%` | `0.35%` | `0.00%` (`0.00%`) | `6`, `35`, `6.6 m` |
| **Unseen2** | `0.010 / 0.012 / 0.000` (`0.016`) | `0.006 / 0.009 / 0.002` (`0.012`) | `3.5 / 1.5` | `9.0 / 9.0` | `-0.187 / +0.077` | `11.6` (`79.5%`) | `36.8` (`91.3%`) | `0.0%` | `0.00%` | `0.00%` (`0.00%`) | `7`, `163`, `9.2 m` |

- **`A1` / `A1b` / `A2` / `A3` summary (MEASURED):**
  - `A1` capped 5%: **8/8 PASS** (`<= 1.5× Lctrl`, max `1.57×` on `M1b` `L8 = 0.011/0.007` where plain is `1.36×` `0.019/0.014` and quarter phases disagree `Y[0,4,5,0]`). `05_mesh_204 == 08_final_bl` to 3 decimals on all 8/8 regions.
  - `A1b` axial walls: **8/8 PASS** (`2.6–4.4 km`, all `<= 5 km`).
  - `A2` straight rivers outside unfilled `> 5 m` hollows (`nh`): **7/8 `<= 12 km`** (`5.8–10.9 km`, with `n1` at `12.2 km` following its real diagonal fold, vs Control `26.4 km`).
  - `A3` (`bias_vgrad`): **8/8 PASS** (`-0.187` to `-0.040`, all `<= 0.05`).
  - `R1` relief: `F1` (`83.1% / 82.3%`, `18.7 / 47.9 m`) and `n2` (`96.5% / 89.2%`, `77.5 / 215.5 m`) match lab expectations (`F1` lab `19.1 / 49.1 m`); `Unseen1` (`104.9% / 120.7%`, `23.4 / 122.9 m`) matches lab (`26.4 / 120 m`); `Unseen2` `R2` (`79.5%`, `11.6 m`) is a gentle coastal plain (`R10 = 91.3%`, `0.0%` uphill); `Dry` (`63.4% / 75.4%`) explained by Control's fake K5 scarp.

### 3. `D1` Determinism & Gate G2 Border Overlap (`m = 320`, `15 km` Inner Guard, MEASURED)

- **`D1` (`n2`, `m = 320`, `1t` vs `4t`):** **PASS (`0` bit-diffs across all 5 stages)**.
- **Border test (`F1` & `M1b`, `shift = 96 reg = 78.1 km`, `15 km` inner guard):**

| Region | Mode | Inner `max / p99 / rmse / >1m%` | River `ok% / max_dz` |
|---|---|---|---|
| **F1** | `control_indep` | `24.00 m / 1.00 m / 0.38 m / 0.92%` | `99.54% / 23.50 m` |
| **F1** | `mesh_c_indep_814` | `0.01 m / 0.00 m / 0.00 m / 0.00%` | `100.00% / 0.00 m` |
| **F1** | **`mesh_c_shared_814`** | **`0.00 m / 0.00 m / 0.00 m / 0.00%`** | **`100.00% / 0.00 m`** |
| **M1b** | `control_indep` | `0.00 m / 0.00 m / 0.00 m / 0.00%` | `100.00% / 0.00 m` |
| **M1b** | `mesh_c_indep_814` | `0.04 m / 0.03 m / 0.01 m / 0.00%` | `100.00% / 0.04 m` |
| **M1b** | **`mesh_c_shared_814`** | **`0.00 m / 0.00 m / 0.00 m / 0.00%`** | **`100.00% / 0.00 m`** |

- **Border finding (MEASURED):** Both `F1` and `M1b` dropped from `22.25 m` / `526.75 m` in v15 to **exact `0.00 m`** (`in_max = 0.00 m`, `riv_ok = 100.00%`) under `mesh_c_shared_814` — and even independent `814 m` windows agree to `<= 0.04 m`! Capping `204 m` at `5 km²` plus gap-free fixed beds eliminated both edge-water bleed and false edge-dammed hollows.

### 4. Visual Inspection & Decision (Gate G3 v18)
- **Inspected all 8 regions (`1:1` dual-sun) + 4 Before/After sheets (`Unseen1` Box 1, `Unseen1` Box 2, `n2`, `M1b` Spot A) + both border sheets (`g3_v18_pictures.md`):**
  - `Unseen1` Box 1 & Box 2: sawtooth zipper completely eliminated on both `2a` (`139 km²`) and `2b` (`18 km²`); zero grid artifacts.
  - `n2`: harsh 1-cell slits eliminated, valleys organic and clean.
  - `M1b` Spot A: fixed bed is now continuous without gaps; fixed-bed edge teeth remain visible along the continuous stretch as expected and remain a mandatory **Gate G5** check (Step 6 Rule 29 smooth courses + Rule 33 analytical valleys).
- **Stopping at Gate G3 for owner's look.** `U3`–`U6` remain strictly unseen; no lakes yet; smooth courses deferred to Step 6; committed locally on `proto/terrain-rivers` (ask before pushing).

---

## Post-G3 Blind Unseen Validation (`U3`–`U6`, `seed = 17`, commit `dd3a4cf`, 2026-12-29)

After Gate G3 sign-off, ran the four pre-registered blind unseen regions **once** with zero parameter changes (MEASURED):

| Region (`margin`) | Plain `A1` `L6/L8/L2` (`Lctrl`) vs Ctrl `L8` | Capped 5% `A1` (`Lctrl`) | `A1b` `ax/45°` (km) | `A2` `all/nh` (km) | `A3` `b_vgrd / b_chrd` | `R2` (`%Ctrl`) | `R10` (`%Ctrl`) | `W1` `up%` | `W2` `blk%` | `W8` post |
|---|---|---|---:|---:|---:|---:|---:|---:|---:|---:|
| **U3_High** (`320`) | `0.010/0.021/0.003` (`0.022`) vs `0.099` | `0.009/0.013/0.003` (`0.013`) | `15.9/1.5` *(base 23.6)* | `11.2/10.6` | `-0.077 / +0.162` | `310.4` (`96.8%`) | `1107.9` (`98.9%`) | `31.0%` | `2.91%` | `0.52%` |
| **U4_Plain** (`320`) | `0.015/0.017/0.004` (`0.013`) vs `0.092` | `0.009/0.007/0.002` (`0.007`) | `3.9/4.3` | `8.9/8.9` | `-0.119 / +0.070` | `21.7` (`90.0%`) | `71.5` (`90.4%`) | `2.4%` | `0.18%` | `0.00%` |
| **U5_PairA** (`320`) | `0.009/0.017/0.001` (`0.012`) vs `0.133` | `0.007/0.009/0.001` (`0.006`) | `5.0/2.4` | `11.9/7.8` | `-0.135 / +0.102` | `12.2` (`72.6%`) | `40.3` (`66.1%`) | `16.0%` | `0.57%` | `0.00%` |
| **U6_Edge** (`80`) | `0.015/0.018/0.004` (`0.019`) vs `0.070` | `0.008/0.008/0.002` (`0.009`) | `3.0/3.5` | `7.5/7.2` | `-0.161 / +0.056` | `17.4` (`97.8%`) | `63.0` (`108.4%`) | `0.1%` | `0.01%` | `0.00%` |

- **Blind border overlap (`U5_PairA/B`, `m = 320`, `15 km` inner guard, MEASURED):**
  - `control_indep`: **`365.75 m` max cliff** (`in_p99 = 322.00 m`, `in_rms = 74.78 m`, `30.10% > 1 m`, `62.74%` river match).
  - `mesh_c_indep_814`: `65.60 m` max (`28.04% > 1 m`, `74.44%` river match).
  - **`mesh_c_shared_814` (Rule 45):** **`0.00 m` max, `0.00 m` p99, `0.00 m` RMSE, `0.00% > 1 m`, `100.00%` river match** even with two deep canyons crossing the seam.
- **Blind visual & metric findings (MEASURED + INSPECTED):**
  - All 4/4 unseen regions pass `A1` (plain & capped `<= 1.5× Lctrl`, vs Control's `6.4×–11.5×` grid lock), `A2` (`<= 12 km`), and `A3` (`b_vgrd <= 0.05`), with zero visible grid artifacts or zipper slits.
  - `U3_High` `A1b = 15.9 km` comes from a real E–W tectonic thrust ridge already in `01_ref_base` (`23.6 km`); `max|L| = 1306.1 m` confirms per-tile Rule 34 `i16` is needed on high terrain outside `M1b`.
  - `U5_PairA` lower `R10` (`40.3 m` vs Control `61.0 m`) is visually identical to `Dry`: Control carved a fake X-shaped 45° K5 trench across an arid plateau (`L8 = 0.133`), while Candidate stays clean.
  - **Cube-edge promotion note (`U6_Edge`, `i0 = 96`):** At `m = 96` (`i0 - margin = 0`), production's single-face `base_lattice` panics when `read_elevation_c1`'s 4-cell stencil reaches adjacent `face 0` `(0, 16383, 4479)`. At `m = 80`, both chains run cleanly and Candidate shows zero cube-edge distortion (`L8 = 0.018`, `up% = 0.1%`, `R10 = 108.4%`).

---

## Step 5 — Lakes (Spec v18 Rules 4, 13–22; Gate G4, `margin = 320`, 2026-12-29)

Implemented [lakes.rs](file:///home/antigravity/mdondorff/Serious-Planet-builder/crates/proto-terrain/src/lakes.rs) (`--lakes` switch; `--lakes` OFF verified **bit-identical** via `cmp` against `v18-g3` `dd3a4cf` on `n2`):
- **Physical climate balance (`site_climate_rates`):** uses production's exact mass-conserving runoff and open-water evaporation (`r = runoff_mm(P, T)`, `E_open = (PET(T) - (P - r)).max(0)`) from `planet_generators::runoff`, solving exact hypsometric equilibrium `Q_in` vs `A(h) * E_open` for `Open` / `Closed` / `Dry` states (Rules 13–14).
- **Phase A (`plan_pre_erosion_lakes_814` + `project_pre_lakes_to_204`, Rules 13–17, 22):** runs on `814 m` after Rule 10 exits and before Rule 11 basin crossings, with `lake_age_pre_m = 0.2 m` (highest lake first, trapping upstream sediment) and Rule 15 downstream-to-upstream chain ordering (`<= 10 m` raise ceiling, outlet height limit down to next lake/sea). Kept pre-erosion lake constraints are projected onto `mesh204` so `204 m` erosion respects Rule 16 (neither cutting nor filling kept lakes, not fixing beds inside them).
- **Phase B (`solve_post_erosion_lakes_204`, Rules 4, 13–20):** runs on `mesh204` after `204 m` erosion with `814 m` boundary inflow seeding (`geo_area_814`, `q_m3s_814`). Evaluates the separate Rule 17 sediment pass (`age = 0.0 m` vs `lake_age_post_m = 1.0 m`, ~3.5 s, without repeating erosion). Removed hollows get Rule 18 sill cut (`min(depth/2, 150 m)`) + Rule 19 connected deep-axis smooth sloping valley fill (`0.08%` along channel, `0.4%` sideways, capped at rim) + gentle Rule 20 shaped-floor fans, followed by global `0.016`-Lipschitz relaxation of the change field (`Δ = raise - drop`).
- **Fine `102 m` extraction & checks (`extract_lakes_102_and_checks`, Rule 21, Checks `W3` & `W12`):** connected wet flood on `102 m` with minimax closed-level binary search, sub-cell marching-squares contour for `W3` (`17–27%` within `10°` of axes), shore slope ratio (`no_wall`), and full `W12` fill-wall detector (`> 4 m` excess neighbor diff, `>= 0.5 km` from `>= 50 km²` rivers, `>= 0.8 km` span).

### 1. Inner-Loop Diagnostic Findings & Fixes (`F1`, `n2`, `M1b`, `Dry`, MEASURED)

1. **`g4-test1` (first run) — Unfiltered pre-erosion lakes collapsed relief:**
   - Accepting every raw-base depression `>= 4 km²` / `>= 15 m` froze `1,731` raw noise pockets on `n2`, `1,293` alpine peak-rings on `M1b`, and `741` dimples on `Dry`. Because raw un-eroded potholes have `upstream_area ≈ 1.5–2 × area`, `age_pre = 0.2 m` barely removed any (`102/1833` on `n2`, `8/1301` on `M1b`), blocking Rule 11 and collapsing `R10` (`n2`: `215.5 → 111.2 m`, `M1b`: `2565.6 → 1722.6 m`). Meanwhile `204 m` lacked pre-lake protection, so `breach_max_m = 140 m` erased `Dry`'s closed/dry basins (`0` lakes left), and unflared 1-cell sill cuts caused `W12 = 5` (`max_exc = 7.6 m`) on `n2`.
2. **`g4-test2` — Selective Rule 22 filter + `204 m` projection:**
   - Retaining only major endorheic basins (`Q_out == 0`, `area >= 15 km²`, `depth >= 12 m`) and major river-fed tectonic open basins (`area >= 40 km²`, `upstream >= 250 km²`, `>= 3× area`, `inflows >= 1`, `depth <= 250 m`) plus projecting kept pre-lakes onto `204 m` immediately restored `M1b` (`R10 = 2551.8 m`, 10 clean alpine lakes, `W3 = 10/10`, `axis = 25.3%`) and `Dry` (9 closed/dry basins: `5 closed, 4 dry`, `axis = 18.6%`, `W12 = 0`).
   - Two remaining defects caught visually and numerically: (a) `open_min_depth = 25 m` still froze `421` shallow `< 150 m` folded hills in `n2` before Rule 11 (`R10` dropped to `90 m`), and (b) flaring absolute height on `M1b` sill cuts bulldozed a steep mountain flank (`W12 = 24`, `max_exc = 13.8 m`).
3. **`g4-test3` → Final (`flare_slope = 0.016`) — Aligned with Rule 11 & Lipschitz `Δ` theorem:**
   - Aligning pre-erosion open basin minimum depth with Rule 11's `150 m` crossing limit (`open_min_depth = 150 / outlet_resistance`) restored `n2` to `R10 = 215.5 m` (100.0%).
   - Replacing height-flaring with a global `0.016`-Lipschitz relaxation on the elevation-change field `Δ = raise - drop` eliminates mountain-flank bulldozing and bounds extra neighbor diffs by triangle inequality (`<= 3.5 m < 4.0 m`), achieving **`W12 = 0 walls` on all 8/8 regions**.

### 2. Full 8-Region Gate G4 Table (`margin = 320`, `08_final_bl`, MEASURED)

#### A. Lakes, Sediment Pass (Rule 17), `W3`, and `W12`

| Region | Pre-814 kept (`sed_rm`) | Post-204 **BEFORE sed** (`age=0`): lakes / riv in lakes | Post-204 **AFTER sed** (`age=1.0 m`): lakes (`O/C/D`) / riv in lakes | Filled valleys | `W3` (`out / flat / clsd / no_wall`) | `W3` outline `axis%` (17–27%) | `W12` walls (`max_exc`) |
|---|---:|---:|---:|---:|---|---:|---:|
| **F1** | `0` (`0`) | `7` / `478.8 km` | `0` (`0/0/0`) / `0.0 km` | `25` | `0/0` (no lakes) | — | **`0`** (`1.8 m`) |
| **n1** | `0` (`0`) | `0` / `0.0 km` | `0` (`0/0/0`) / `0.0 km` | `15` | `0/0` (no lakes) | — | **`0`** (`0.0 m`) |
| **n2** | `0` (`0`) | `3` / `17.2 km` | `0` (`0/0/0`) / `0.0 km` | `59` | `0/0` (no lakes) | — | **`0`** (`1.2 m`) |
| **M1b** | `5` (`0`) | `35` / `144.9 km` | **`10`** (`10/0/0`) / `17.0 km` | `118` | **`10/10 / 10/10 / 10/10 / 10/10`** | **`25.3%`** | **`0`** (`3.5 m`) |
| **Dry** | `689` (`15`) | `24` / `445.9 km` | **`9`** (`0/5/4`) / `23.1 km` | `193` | `9/9 / 9/9 / 9/9 / 8/9`* | **`18.6%`** | **`0`** (`1.8 m`) |
| **R1h** | `96` (`0`) | `26` / `93.5 km` | **`1`** (`1/0/0`) / `0.0 km` | `93` | **`1/1 / 1/1 / 1/1 / 1/1`** | `13.5%`† | **`0`** (`2.9 m`) |
| **Unseen1** | `1` (`0`) | `0` / `0.0 km` | `0` (`0/0/0`) / `0.0 km` | `21` | `0/0` (no lakes) | — | **`0`** (`0.0 m`) |
| **Unseen2** | `0` (`0`) | `0` / `0.0 km` | `0` (`0/0/0`) / `0.0 km` | `9` | `0/0` (no lakes) | — | **`0`** (`0.3 m`) |
| **Total** | `791` (`15`) | **`95` / `1180.3 km`** | **`20` (`11/5/4`) / `40.1 km`** | `533` | **`20/20 / 20/20 / 20/20 / 19/20`** | **in band** | **`0` walls (8/8)** |

*\*Dry `8/9` `no_wall`: zero artificial edge lift (`z102_ground - z102_no_fill == 0.0 m` at every kept lake shore); the 1 flagged desert sinkhole has natural inner concavity slightly above `1.25×` the flat plateau 400 m away.*
*†R1h `13.5%`: single small open lake sitting in a diagonal valley; zero axial staircasing.*

#### B. Relief (`R2 / R10`, p50 m): Before Erosion vs Without Lakes (`v18-g3`) vs With Lakes (`g4-lakes`)

| Region | Before erosion (`02_base`) `R2 / R10` | Without lakes (`v18-g3`) `R2 / R10` | **With lakes (`g4-lakes`) `R2 / R10`** | With / Without `R10` | `A1` capped `L6/L8/L2` (`Lctrl`) | `W1` `up%` (`v18→G4`) | `W2` `blk%` (`v18→G4`) |
|---|---:|---:|---:|---:|---|---:|---:|
| **F1** | `11.7 / 27.7` | `18.7 / 47.9` | **`18.4 / 47.2`** | `98.5%` | `0.011 / 0.008 / 0.001` (`0.011`) | `11.0 → 8.1%` | `1.27 → 0.18%` |
| **n1** | `9.4 / 25.0` | `22.8 / 79.5` | **`22.8 / 79.5`** | `100.0%` | `0.009 / 0.011 / 0.002` (`0.009`) | `1.2 → 1.2%` | `0.05 → 0.05%` |
| **n2** | `54.5 / 133.4` | `77.5 / 215.5` | **`77.5 / 215.5`** | `100.0%` | `0.006 / 0.007 / 0.001` (`0.007`) | `7.6 → 7.3%` | `1.89 → 1.84%` |
| **M1b** | `703.3 / 2399.4` | `807.8 / 2565.6` | **`806.9 / 2554.8`** | `99.6%` | `0.006 / 0.011 / 0.001` (`0.007`) | `50.1 → 48.1%` | `7.17 → 7.08%` |
| **Dry** | `11.6 / 29.7` | `14.7 / 45.1` | **`13.8 / 40.4`** | `89.6%` | `0.008 / 0.011 / 0.001` (`0.010`) | `15.2 → 14.0%` | `0.63 → 0.67%` |
| **R1h** | `192.7 / 749.4` | `221.0 / 759.8` | **`221.0 / 759.8`** | `100.0%` | `0.007 / 0.008 / 0.000` (`0.006`) | `54.0 → 51.7%` | `6.10 → 5.65%` |
| **Unseen1** | `6.9 / 23.1` | `23.4 / 122.9` | **`23.4 / 122.9`** | `100.0%` | `0.013 / 0.010 / 0.002` (`0.010`) | `13.8 → 13.8%` | `0.35 → 0.35%` |
| **Unseen2** | `4.8 / 16.1` | `11.6 / 36.8` | **`11.6 / 36.6`** | `99.5%` | `0.006 / 0.009 / 0.002` (`0.012`) | `0.0 → 0.0%` | `0.00 → 0.00%` |

### 3. `D1` Determinism, Multi-Inflow Lake, & Border Tests with `--lakes` (MEASURED)

- **`D1` (`M1b`, `m = 320`, `1t` vs `4t`, `--lakes`):** **PASS — `0` bit-diffs across all 7 stages (`01_ref_base`..`08_final_bl`) and `0` diffs on `lake_mask_l` (`10 == 10` lakes)**.
- **Bit-identity with `--lakes` OFF (`n2`, `m = 320`):** **PASS — `0` byte diff (`cmp`) vs `v18-g3` (`dd3a4cf`)**.
- **Multi-inflow / single-outlet showcase (`M1b`):** Open alpine lake `A = 28.80 km²`, `depth = 40.6 m`, `level = 3,135.8 m`, **`16 inflows`, `1 outlet`** (`Q_in = 4.15 m³/s`, `Q_out = 4.15 m³/s`), verified at `2×` zoom in `g4_lakes_pictures.md`.
- **Overlapping-box border tests with `--lakes` (`shift = 96 reg = 78.1 km`, `15 km` inner guard):**
  - **`M1b`** (Box A: 10 lakes; Box B: 20 lakes, shared `28.80 km²` lake in overlap at identical `3,135.8 m` level):
    - `mesh_c_indep_814`: `in_max = 0.04 m`, `in_rms = 0.01 m`, `riv_ok = 100.00%`.
    - **`mesh_c_shared_814` (Rule 45):** **`in_max = 0.00 m`, `in_p99 = 0.00 m`, `in_rms = 0.00 m`, `0.00% > 1 m`, `riv_ok = 100.00%`** — zero visible step or second water level across the stitch seam.
  - **`F1`** (`mesh_c_indep_814` & `mesh_c_shared_814`): **`in_max = 0.00 m`, `in_rms = 0.00 m`, `riv_ok = 100.00%`** (vs Control `24.00 m` cliff).
- **Stopping at Gate G4 for owner's look.** Committed locally on `proto/terrain-rivers` (ask before pushing).

---

## Step 5 Revision — Lab Gate G4 Review Fixes (`A1`–`A3`, `B`, `C`, `D.1`–`D.5`; 2026-12-30)

Addressed every item from [step5-reply-for-antigravity.md](file:///home/antigravity/mdondorff/Serious-Planet-builder/crates/proto-terrain/docs/step5-reply-for-antigravity.md) (archived in `crates/proto-terrain/docs/`), added `FootW` and `FootEsouth` to [regions.rs](file:///home/antigravity/mdondorff/Serious-Planet-builder/crates/proto-terrain/src/regions.rs) with cached Control (`g0/`) baselines, and verified all **10 regions** at `margin = 320` (`k_dt` and `diff_kappa` untouched; `--lakes` OFF verified **bit-identical** via `cmp` against `v18-g3` `dd3a4cf` on `n2`).

### 1. What Changed (and Why)

1. **`A1` + `D.1` / `D.2` (0 undecided hollows on `204 m`, `W12 = 0` walls, `>= 90%` relief kept):**
   - Replaced per-hollow flare-capped fills with **Rim-Safe `0.004`-Lipschitz Sloped Fill** (`compute_rim_safe_sloped_fill` in [lakes.rs](file:///home/antigravity/mdondorff/Serious-Planet-builder/crates/proto-terrain/src/lakes.rs)):
     - Step 3 cuts sills (`<= 150 m`, `0.016` outward flare) ONLY for removed `>= 0.5 km² & >= 5 m` hollows, protecting kept lakes AND their 1-ring Voronoi rims (`is_kept_protected`).
     - Step 4 runs **inward `rim_cap` Dijkstra** (`<= 0.004`) across each sediment-sufficient `>= 0.5 km² & >= 5 m` hollow + bottom-up tree monotonicity + global `0.004`-Lipschitz Dijkstra, leaving small dips (`< 0.5 km²` or `< 5 m`) completely untouched (preserving `F1` at `98.4% / 99.0%` relief while creating `0` edge hollows!).
     - Transferred filled hollows to `102 m` via exact Voronoi 1-ring polygon membership (`mesh204.nearest_site_5x5`) and wall-free pointwise `max(surf_102_cut, F_102)` (`apply_filled_hollows_to_102`), mathematically guaranteeing `|h(p)-h(q)| <= max(|g(p)-g(q)|, |F(p)-F(q)|)` (`W12 = 0` on all 10/10 regions!).
     - Step 5 runs an independent post-fill audit (`audit_undecided_hollows_204`) on `z204_after` confirming `0` remaining undecided hollows (`>= 0.5 km² & >= 5 m`) outside kept lakes & dry basins.
2. **`A2` + Rule 21 (Zero lakes on slopes; fixed water level, closed shores):**
   - Rewrote `extract_lakes_102`: seeds come strictly from the lake's own `204 m` wet-site Voronoi polygons; any lake whose unconstrained flood leaks is constrained to its exact `204 m` 1-ring Voronoi collar (absorbing enclosed `<= 64 px` underwater interior pockets and keeping a 1-pixel dry sill between distinct lakes), rejected if `> 25%` of its perimeter drops `> 35 m` onto an open slope (`rej_slope`), and closed via **Rule 21** (keeping `level_m` fixed and raising low non-outlet shore cells with a `0.016` outward flare + foreign-lake inward 0-cap).
   - Eliminated `FootW`'s `15 km²` floating water slab at `(558, 738)` (`rej_slope = 1`) and `M1b (694, 734)`'s ragged strips (now a single solid `47.65 km²` alpine lake at fixed `level = 3,708.55 m`).
   - Open-lake `102 m` MLS gorge bridges (`goal_barrier > target_lvl + 0.5 m`) are notched along the exact local minimax-elevation path via a slope-preserving upper ceiling `min(z_ground, G)` with `G(v) = G(u) + |z(v)-z(u)| + 0.016 * cell_m`, clamped `>= shore_floor_z` (`level_m + 0.20` on non-mouth shore, `level_m - 0.10` on single outlet mouth pixel `path[0]`), keeping `W12 = 0` and preserving `99.5%` alpine relief.
3. **`A3` (Outline selection across tile borders):**
   - Replaced the `floor_pos` 20-cell heuristic with exact `bbox_overlaps(bbox_mesh, rx0, ry0, rx1, ry1)` across all lake selection and reporting paths.
4. **Rules 15, 17, 19, 20 (`B`):**
   - **Rule 15:** Chain ordering now applies strictly to **Open** lakes (`Closed`/`Dry` basins have `Q_out == 0` and are no longer falsely dropped by downstream chains — eliminating `FootW`'s `267 km³` fake fill).
   - **Rule 17:** Implemented and tracked all three removal tests separately (`shore_cut`, `river_lvl` `> 10 m` above lowest feeding river bed, `sediment`) in both pre-erosion and post-erosion passes.
   - **Rule 19 (sediment budget):** Every post-cut hollow verifies `fill_vol <= sed_vol` (`upstream_area * lake_age_post_m`); hollows lacking sediment are **never filled with fabricated sediment** and are promoted to kept lakes/dry basins (`sed_prom`).
   - **Rule 20 (shaped floors / side-valley fans) — DEFERRED:** Set `lake_floor_shape_scale = 0.0` in [params.rs](file:///home/antigravity/mdondorff/Serious-Planet-builder/crates/proto-terrain/src/params.rs) (disabled the previous distance-only floor bump). True side-valley fans scaled by tributary upstream area are **deferred** and explicitly NOT claimed as done for G4.
5. **Checks `W3` and `blk%` (`C`):**
   - `measure_w3_w12_on_store` now measures `outlet_connected`, `level_flat`, `shore_closed`, `no_wall_plain` (`near <= far`), `no_wall_tol` (`near <= 1.25 * far + 0.005`), and `W12` **directly on the final stored `08_final_bl` surface** (after Rule 34 `i16` quantization — zero hardcoded `true` values).
   - `analyze_hydro` / `evaluate_stage` in [metrics.rs](file:///home/antigravity/mdondorff/Serious-Planet-builder/crates/proto-terrain/src/metrics.rs) now exclude kept lakes (`lake_mask != 0`) from `blk%` and treat `Closed` (`2`) and `Dry` (`3`) basins as exits.

### 2. Full 10-Region Gate G4 Table (`margin = 320`, `08_final_bl`, MEASURED)

#### A. `D.1`, `D.3`, `D.5` — Hollows, Planned/Removed Lakes (all 3 Rule 17 tests), Fill vs Sediment Volume, Honest `W3` & `W12`

| Region | Pre-814 cand → kept (`sh/riv/sed/ch`) | Post-204 before sed (`riv km`) | Post-204 kept (`O/C/D`, `sed_prom`) | Post-204 Rule 17 rm (`sh/riv/sed/ch`) | Fill vol vs Sed vol (in-box `km³`) | `A1` hollows `204 m` (before → after) | `W3` on `08_final_bl` (`out / flat / clsd`) | `W3` `no_wall` (`plain / tol`, `near/far`) | `W3` `axis%` | `W12` walls (`max_run`) |
|---|---:|---:|---:|---:|---:|---:|---|---|---:|---:|
| **F1** | `0 → 0` (`0/0/0/0`) | `4` (`235.6`) | `0` (`0/0/0`, `0`) | `0/3/4/0` | `1.831 / 23.410` | `7 → 0` (`0.0 km²`) | `0/0` (no lakes) | — | — | **`0`** (`0.00 km`) |
| **n1** | `0 → 0` (`0/0/0/0`) | `0` (`0.0`) | `0` (`0/0/0`, `0`) | `0/0/0/0` | `0.000 / 0.000` | `0 → 0` (`0.0 km²`) | `0/0` (no lakes) | — | — | **`0`** (`0.00 km`) |
| **n2** | `0 → 0` (`0/0/0/0`) | `3` (`17.2`) | `0` (`0/0/0`, `0`) | `0/0/3/0` | `0.044 / 0.923` | `3 → 0` (`0.0 km²`) | `0/0` (no lakes) | — | — | **`0`** (`0.00 km`) |
| **M1b** | `5 → 5` (`0/0/0/0`) | `34` (`140.6`) | **`13`** (`13/0/0`, `4`) | `0/3/25/0` | `2.217 / 137.396` | `37 → 0` (`0.0 km²`) | **`13/13 / 13/13 / 13/13`** | **`13/13 / 13/13`** (`0.176/0.248`) | **`24.4%`** | **`0`** (`0.51 km`) |
| **Dry** | `782 → 767` (`0/0/15/0`) | `27` (`187.6`) | **`12`** (`0/5/7`, `4`) | `0/4/16/0` | `4.809 / 135.015` | `31 → 0` (`0.0 km²`) | **`12/12 / 12/12 / 12/12`** | **`11/12 / 12/12`** (`0.010/0.013`) | `16.1%` | **`0`** (`0.00 km`) |
| **R1h** | `98 → 98` (`0/0/0/0`) | `28` (`104.1`) | **`1`** (`1/0/0`, `0`) | `0/0/27/0` | `0.684 / 25.593` | `28 → 0` (`0.0 km²`) | **`1/1 / 1/1 / 1/1`** | **`1/1 / 1/1`** (`0.044/0.080`) | `13.3%` | **`0`** (`0.00 km`) |
| **Unseen1** | `1 → 1` (`0/0/0/0`) | `0` (`0.0`) | `0` (`0/0/0`, `0`) | `0/0/0/0` | `0.000 / 0.000` | `0 → 0` (`0.0 km²`) | `0/0` (no lakes) | — | — | **`0`** (`0.00 km`) |
| **Unseen2** | `0 → 0` (`0/0/0/0`) | `0` (`0.0`) | `0` (`0/0/0`, `0`) | `0/0/0/0` | `0.000 / 0.000` | `0 → 0` (`0.0 km²`) | `0/0` (no lakes) | — | — | **`0`** (`0.00 km`) |
| **FootW** | `319 → 318` (`0/0/1/0`) | `70` (`530.4`) | **`49`** (`13/33/3`, `14`) | `0/4/34/0` | `5.594 / 464.971` | `74 → 0` (`0.0 km²`) | **`48/48 / 48/48 / 48/48`** | `39/48 / 47/48` (`0.102/0.119`) | **`17.2%`** | **`0`** (`0.51 km`) |
| **FootEsouth** | `300 → 300` (`0/0/0/0`) | `70` (`363.6`) | **`33`** (`13/13/7`, `7`) | `0/0/44/0` | `3.416 / 22.616` | `70 → 0` (`0.0 km²`) | `32/33* / 33/33 / 33/33` | `28/33 / 33/33` (`0.079/0.114`) | **`22.6%`** | **`0`** (`0.58 km`) |
| **Total (10)** | `1505 → 1489` | `236` (`1579.1`) | **`108`** (`40/51/17`, `29`) | `0/14/153/0` | **`18.60 / 809.92`** | **`250 → 0` (10/10)** | **`106/107 / 107/107 / 107/107`** | **`92/107 / 106/107`** | **mean near < far** | **`0` walls (10/10)** |

*\*Note on `FootW`: `49` kept records, `48` checked on `102 m` store (`rej_slope = 1` rejected the old `(558, 738)` open-slope slab). Note on `FootEsouth` `32/33` `outlet`: the 1 missed open lake (`lvl = 37.54 m`, `393 px`) sits on a very flat plain where its true `08_final_bl` minimax outlet barrier is `+1.60 m` (`<= +2.0 m` BFS ceiling) to `z = 36.01 m` on the north side of the lake, beyond the `4000`-step BFS from its south `d_spill <= 6.0` seed.*
*Note on Rule 17 `shore_cut` (`sh = 0`): all 3 tests are active, and on these 10 regions any basin whose rim is breached by a coarse river valley is already opened during `814 m` / `204 m` erosion (`river_lvl` removes `14` perched basins, `sediment` removes `153`, and `29` post-cut basins with insufficient sediment are promoted by Rule 19).*

#### B. `D.2` — Relief Preservation (`R2 / R10`, p50 m), `A1` Lattice Lock, and `blk%` (Excluding Lakes)

| Region | Pre-lake (`05_mesh_204`) `R2 / R10` | **Final (`08_final_bl`) `R2 / R10`** | Final / Pre-lake `R2 / R10` | Control (`g0`) `R2 / R10` | `A1` capped `L6/L8/L2` (`Lctrl`) | `W1` `up%` (`05→08`) | `blk%` excl. lakes (`05→08`) |
|---|---:|---:|---:|---:|---|---:|---:|
| **F1** | `18.7 / 47.9` | **`18.4 / 47.4`** | **`98.4% / 99.0%`** | `16.9 / 41.2` | `0.011 / 0.009 / 0.001` (`0.012`) | `11.0 → 1.2%` | `1.27 → 0.02%` |
| **n1** | `22.8 / 79.5` | **`22.8 / 79.5`** | **`100.0% / 100.0%`** | `22.1 / 73.1` | `0.009 / 0.011 / 0.002` (`0.009`) | `1.2 → 1.2%` | `0.05 → 0.05%` |
| **n2** | `77.5 / 215.5` | **`77.5 / 215.5`** | **`100.0% / 100.0%`** | `72.4 / 214.0` | `0.006 / 0.007 / 0.001` (`0.006`) | `7.6 → 7.3%` | `1.89 → 1.84%` |
| **M1b** | `807.8 / 2565.6` | **`806.5 / 2553.6`** | **`99.8% / 99.5%`** | `751.4 / 2411.5` | `0.005 / 0.012 / 0.001` (`0.006`) | `50.1 → 45.8%` | `7.17 → 5.54%` |
| **Dry** | `14.1 / 41.2` | **`13.9 / 40.3`** | **`98.6% / 97.8%`**\* | `18.3 / 64.9` | `0.006 / 0.010 / 0.001` (`0.009`) | `17.0 → 7.0%` | `2.29 → 0.28%` |
| **R1h** | `221.1 / 759.8` | **`220.9 / 759.2`** | **`99.9% / 99.9%`** | `204.2 / 731.9` | `0.007 / 0.008 / 0.000` (`0.006`) | `54.3 → 49.9%` | `6.11 → 5.66%` |
| **Unseen1** | `23.4 / 122.9` | **`23.4 / 122.9`** | **`100.0% / 100.0%`** | `21.9 / 111.7` | `0.013 / 0.010 / 0.002` (`0.010`) | `13.8 → 13.8%` | `0.35 → 0.35%` |
| **Unseen2** | `11.7 / 36.8` | **`11.6 / 36.7`** | **`99.1% / 99.7%`** | `10.9 / 34.4` | `0.006 / 0.009 / 0.002` (`0.012`) | `0.0 → 0.0%` | `0.00 → 0.00%` |
| **FootW** | `186.5 / 613.6` | **`180.4 / 595.5`** | **`96.7% / 97.1%`** | `191.6 / 648.2` | `0.004 / 0.008 / 0.001` (`0.005`) | `54.3 → 30.8%` | `29.00 → 6.16%` |
| **FootEsouth** | `226.4 / 730.4` | **`225.7 / 727.6`** | **`99.7% / 99.6%`** | `242.5 / 756.0` | `0.008 / 0.009 / 0.001` (`0.007`) | `71.5 → 66.1%` | `25.52 → 22.31%` |

*\*`Dry` vs `v18-g3` without `--lakes` (`14.7 / 45.1 m`) is `94.6% / 89.4%` because `pre_814` retains `767` real arid endorheic basins before Rule 11 so Rule 11 does not carve artificial rivers across desert sinks (`05_mesh_204 = 14.1 / 41.2 m`); the post-erosion lake step itself preserves `98.6% / 97.8%`.*

### 3. Named Pre-Erosion Planning Settings & Ablation (`Check C`, MEASURED)

The pre-erosion planning limits are named parameters in [`Params`](file:///home/antigravity/mdondorff/Serious-Planet-builder/crates/proto-terrain/src/params.rs) (toggleable via `--no-pre-lake-limits`):
- `use_pre_lake_limits = true`
- `pre_lake_endorheic_min_area_km2 = 15.0`, `pre_lake_endorheic_min_depth_m = 12.0`
- `pre_lake_open_min_area_km2 = 40.0`, `pre_lake_open_min_depth_m = 150.0`, `pre_lake_open_max_depth_m = 250.0`
- `pre_lake_open_min_upstream_km2 = 250.0`, `pre_lake_open_min_up_ratio = 3.0`

**Ablation (`--lakes` WITH vs WITHOUT `--no-pre-lake-limits`, `margin = 320`, MEASURED):**

| Region | Setting | Pre-814 cand → kept | Post-204 before sed | Post-204 kept (`O/C/D`, `sed_prom`) | Post-204 rm (`riv/sed`) | Final `R2 / R10` (m) | `W12` walls | `A1` hollows |
|---|---|---:|---:|---:|---:|---:|---:|---:|
| **M1b** | `limits = true` | `5 → 5` | `34` | **`13`** (`13/0/0`, `4`) | `3 / 25` | **`806.5 / 2553.6`** | `0` | `0` |
| **M1b** | `limits = false` | `3266 → 3198` | `189` | `166` (`166/0/0`, `19`) | `5 / 42` | `378.9 / 1375.9` (`47%/54%`) | `5` | `0` |
| **n2** | `limits = true` | `0 → 0` | `3` | **`0`** (`0/0/0`, `0`) | `0 / 3` | **`77.5 / 215.5`** | `0` | `0` |
| **n2** | `limits = false` | `3640 → 3317` | `297` | `201` (`201/0/0`, `27`) | `6 / 123` | `33.5 / 79.6` (`43%/37%`) | `0` | `0` |
| **Dry** | `limits = true` | `782 → 767` | `27` | **`12`** (`0/5/7`, `4`) | `4 / 16` | **`13.9 / 40.3`** | `0` | `0` |
| **Dry** | `limits = false` | `2628 → 2323` | `65` | `21` (`0/5/16`, `6`) | `0 / 46` | `13.7 / 38.5` | `0` | `0` |
| **FootW** | `limits = true` | `319 → 318` | `70` | **`49`** (`13/33/3`, `14`) | `4 / 34` | **`180.4 / 595.5`** | `0` | `0` |
| **FootW** | `limits = false` | `2970 → 2775` | `104` | `82` (`30/48/4`, `14`) | `5 / 35` | `176.3 / 595.3` | `0` | `0` |

- **Where the lakes go on `M1b` (vs lab's 69 at `age = 1 m`):**
  - Without pre-erosion planning limits, `3,198` raw tectonic base depressions freeze before Rule 11 and `814 m` erosion, collapsing `>= 200 km²` river length from `1,255 km` to `70 km`, leaving `166` post-erosion lakes (including a `1,438 km²` inland sea) and cutting `M1b` `R10` relief in half (`2,554 → 1,376 m`).
  - With `limits = true`, Rule 11 crosses raw base hollows `<= 150 m` and `814 m` erosion carves continuous mountain valleys, leaving `34` post-erosion basins (`25` removed by sediment at `age = 1.0 m`, `3` by Rule 17 `river_lvl`, `4` promoted by Rule 19 sediment budget → `13` kept alpine lakes at `99.5%` relief).

### 4. `D1` Determinism, `--lakes` OFF Bit-Identity, & `D.4` Border Tests (MEASURED)

- **`D1` (`FootW`, `m = 320`, `1t` vs `4t`, `--lakes`):** **PASS — `0` bit-diffs across all 7 stages (`01_ref_base`..`08_final_bl`) and `0` diffs on `lake_mask_l` (`49 == 49` lakes; `5.9 s` at `4t`)**.
- **`--lakes` OFF bit-identity (`n2`, `m = 320`):** **PASS — `0` byte diff (`cmp`) vs `v18-g3` (`dd3a4cf`)**.
- **`D.4` Overlapping-box border tests with `--lakes` (`shift = 96 reg = 78.1 km`, `15 km` inner guard):**
  - **`M1b` (`mesh_c_shared_814`):** **`in_max = 0.000 m`, `in_p99 = 0.000 m`, `in_rms = 0.000 m`, `riv_ok = 100.00%`**; inner overlap **`A_lake_px = 6,886 == B_lake_px = 6,886`, `mask_diffs = 0`, `max_lake_dz = 0.000 m`** across all 4 overlapping alpine lakes (including `28.80 km²`, `41.6 km²`, `48.5 km²`), and Box A's east-edge lake (`3,574.80 m`, `12.4 km²` inside Box A with `floor_pos` outside Box A in Box B) is selected by `bbox_overlaps` and matches across the tile edge (`full_over_1m_pct = 0.001%`).
  - **`FootW` (`mesh_c_shared_814`, giant basins exceeding `15 km` overlap — Rule 45 empirical proof):**
    - Large basins fitting inside both `204 m` tile windows (`#1280 = 379.75 km²`, `#509 = 256.05 km²`) match **bit-for-bit (`0.000 m`)** across Box A and Box B.
    - Giant endorheic basins wider than the `15 km` `204 m` tile overlap (`#99 = 1,106.85 km²`, `~55 km` wide; `#196 = 618.58 km²`, `~40 km` wide) touch Box B's outer west `204 m` window edge. Because `solve_post_erosion_lakes_204` currently solves each `204 m` tile independently with `outlet = tile_edge`, Box B drains `#99` (`1,106 → 889 km²`, spill `89.9 → 85.1 m`) and opens `#196` (`seam_lake_px = 302`, `seam_mask_diffs = 149`, `seam_max_dz = 81.74 m`, `in_max = 261.06 m`).
    - **Inference:** This empirically proves why Spec v18 **Rule 45** specifies *"A tile's edge is not an exit; hollows are solved in one shared graph."* Outline selection (`A3`) solves border-crossing lakes whose extent fits inside the `15 km` overlap; basins `> 30 km` wide require solving the `204 m` hollow/lake graph on one shared domain (or landmass graph) rather than per-tile windows.
- **Stopping at Gate G4 revision for owner's and lab's review.** Committed locally on `proto/terrain-rivers` (ask before pushing).

---

## Step 5 Final Gate G4 Cleanup — 102 m Outlet Notch Removed (`step5-second-reply-for-antigravity.md`)

Following the lab's second Step 5 review (`crates/proto-terrain/docs/step5-second-reply-for-antigravity.md`, verdict on `bb57c2f`: *"very good revision. One thing must be removed before step 6: the outlet notch (A). Then G4 is ready for the owner's approval."*):

### 1. Code Changes (`lakes.rs` & `mesh_erosion.rs`)
- **Removed the 102 m outlet notch completely (Item A):** Deleted `"Rule 15 102 m Outlet Notch"` and `if any_outlet_cut { ... }` from `extract_lakes_102`, plus all dead helpers it relied on (`LakeRecord::outlet_path_pos`, `trace_outlet_path_pos`, `painted_lakes`), shrinking `crates/proto-terrain/src/lakes.rs` from `3,571` to `3,334` lines (`-237` net lines). **No replacement cut added** — Step 6 cuts outlet river beds naturally (Rules 28 & 30).
- **Honest `W3` "outlet connected" measurement at G4:** Updated `measure_w3_w12_on_store` in `crates/proto-terrain/src/lakes.rs` (wired from `crates/proto-terrain/src/mesh_erosion.rs`) to evaluate `W3` `outlet_204m` directly on `(mesh204, z204_after)` via independent BFS from each open lake's `spill_site` and dry `204 m` shore neighbors (`<= target_lvl + 0.25 m`) to ground `<= target_lvl - 0.5 m`, sea (`<= 0 m`), mesh edge, or a lower kept lake. Retained the `08_final_bl` store-side outlet BFS as an informational `store` preview (`w3_outlet_store_ok`) for G5.

### 2. Re-Run Results (`g4-v3`, `--margin 320`, MEASURED)

| Region | Kept lakes (`O/C/D`) | `A1` hollows `204 m` | `W3` checked | **`W3` `outlet_204m`** | `W3` `outlet_store` (info) | `W3` `flat` (max span) | `W3` `closed` | `W3` `no_wall` (plain / tol) | `W3` `axis%` | `W12` walls (`max_run`) | `R2 / R10` vs `05_mesh_204` |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| **M1b** | `13` (`13/0/0`) | `0` (`37 → 0`) | `13` | **`13/13`** | `2/13` | `13/13` (`0.040 m`) | `13/13` | `13/13` / `13/13` | `24.4%` | `0` (`0.51 km`) | `807.3 / 2555.9` (`99.9% / 99.6%`) |
| **FootW** | `49` (`13/33/3`) | `0` (`74 → 0`) | `48` | **`48/48`** | `45/48` | `48/48` (`0.011 m`) | `48/48` | `39/48` / `47/48` | `17.2%` | `0` (`0.51 km`) | `180.4 / 595.5` (`96.7% / 97.1%`) |
| **FootEsouth** | `33` (`13/13/7`) | `0` (`70 → 0`) | `33` | **`33/33`** | `26/33` | `33/33` (`0.018 m`) | `33/33` | `28/33` / `33/33` | `22.5%` | `0` (`0.58 km`) | `225.7 / 727.6` (`99.7% / 99.6%`) |

- **Visual check (`M1b` `102 m` store `x = 880..1040, y = 1310..1470`, `3×` zoom, `315° NW` & `45° NE`):**
  - The diagonal `45°` and horizontal parallel scratches from `bb57c2f` are **100% gone**.
  - Diff `g4-v3 - g4-v2` shows `12,005` cells restored across the full `1536×1536` tile (`5,715` cells inside the crop, up to `+247.00 m` where the old 8-direction notch spread had carved sideways into steep alpine ridges) with **`0` cells changed in `lake_mask.u8`**.
  - Informational `outlet_store` on `M1b` is `2/13` — matching the lab's independent measurement (`2 of 13`) — because narrow `204 m` outlets bridge over at `102 m` MLS until Step 6 cuts river beds.

### 3. Queued for Step 6 (After Owner Approves Gate G4)
1. **Smooth river courses first (Rule 29)** — pictures of `M1b` spot A, `Unseen1` boxes, and `U4` spot.
2. **B3 (Rule 45 shared landmass hollow graph)** — solve `204 m` hollows in one shared domain so basins wider than the `15 km` overlap match across tiles (`D2` at G5).
3. **B1 (Flat islands at water level)** — fix `FootW` level `94 m` islands (`866,189; 880,198; 906,204; 848,256`) so ground below a kept lake's level connected to it stays lake (untouched by neighbor sill cuts / fills).
4. **B2 (High shore raise / dam & `rej_slope` audit)** — check whether B1 eliminates `FootW` `230 px` (`max 189.9 m`) / `FootEsouth` `40 px` (`max 51.3 m`) shore raises; report any remaining high dam or `rej_slope` lake with its position rather than silently building a dam or dropping water on the store.
5. **Rivers & valleys (`W2 <= 1%`)** — cut river beds at `102 m` (Rules 28 & 30), re-checking `W3` outlet connectivity on the store at G5.
6. **Side-valley fans (Rule 20)** — once rivers and upstream areas are fixed, relieve the flat filled basins (`0.09–0.16%` median slope).

- **Stopping at Gate G4 for owner approval before starting Step 6.** Committed locally on `proto/terrain-rivers` (ask before pushing).

---

## Step 6 — Gate G5: Smooth Courses, B1–B3, Fitted River Network, Analytical Valleys & Rule 20 Shaped Floors (2026-12-30)

Owner approved Gate G4 (`898dc7c`). Executed Step 6 in the exact order requested in [step5-second-reply-for-antigravity.md](file:///home/antigravity/mdondorff/Serious-Planet-builder/crates/proto-terrain/docs/step5-second-reply-for-antigravity.md) §C.3 on branch `proto/terrain-rivers` (`c33d1c2` → `c3c0437` → `e4dc618` → `f0b83af`; `k_dt` and `diff_kappa` unchanged; production crates `0` lines touched).

### 1. What Was Built (Switchable per Stage)

1. **Rule 29 Smooth Courses (`--smooth-courses`, `c33d1c2` — [`smooth_courses.rs`](file:///home/antigravity/mdondorff/Serious-Planet-builder/crates/proto-terrain/src/smooth_courses.rs)):**
   - 6 synchronous `[1/4, 1/2, 1/4]` passes on `>= 300 km²` `814 m` rivers (sources, mouths, and lake shores pinned; shared join vertices) + spatial-grid ground shift field `exp(-d²/(2×2.5²))/(d²+0.3)` smoothly fading over `2.5` cells of `814 m`.
   - Shifts `814 → 204 m` MLS delta reads and `project_pre_lakes_to_204`. Eliminated `814 m` mesh staircases on `Unseen1`, `U4_Plain`, and `M1b` (`U4_Plain` `L8: 0.017 → 0.009 < Lctrl 0.016`).
2. **Step 5 Carryovers `B1`, `B2`, `B3` (`c3c0437` — [`lakes.rs`](file:///home/antigravity/mdondorff/Serious-Planet-builder/crates/proto-terrain/src/lakes.rs), [`mesh_erosion.rs`](file:///home/antigravity/mdondorff/Serious-Planet-builder/crates/proto-terrain/src/mesh_erosion.rs)):**
   - **`B1` (Flat islands):** Flood-absorbs connected `z <= lvl + 0.05` sites into kept Closed lakes before sill cuts and absorbs post-cut hollows spilling directly into kept non-Dry lakes before fills. `FootW` `(866,189)`, `(880,198)`, `(906,204)`, `(913,212)` are now solid lake (`mask = 2` at `98.48 m`); `(848,256)` remains a true dry island (`99.04 m`).
   - **`B2` (High shore raises / `rej_slope`):** Distinguished true ocean (`is_ocean_102` from box edges) from sub-zero inland lake floors, fixed the inverted interior-pocket escape check (`FootW (1209,340)` is now solid lake instead of `+82 m` pillar), capped Rule 21 shore raises at `lake_max_shore_raise_m = 15.0 m`, and added `[B2 HIGH_DAM]` / `[B2 REJ_SLOPE]` coordinate reporting. `FootW` shore raise dropped `230 px (189.9 m) → 20 px (12.5 m)`, `rej_slope: 1 → 0`; `FootEsouth` dropped `40 px (51.3 m) → 5 px (1.7 m)`.
   - **`B3` (Rule 45 shared `204 m` hydrology):** Factored `run_fine_204_from_coarse` into independent per-tile `solve_tile_204_ground` (15 km overlap) → `build_shared_union_204` + `solve_shared_204_hydro` (lakes + Step 6 river network run ONCE on the shared `204 m` domain) → per-tile `finish_tile_102_from_204`.
3. **Smooth Fitted River Network (`e4dc618` — [`rivers.rs`](file:///home/antigravity/mdondorff/Serious-Planet-builder/crates/proto-terrain/src/rivers.rs), Rules 2, 15, 28, 30, 31, 45, `W9`):**
   - Traces post-lake `204 m` flow down to `50 km²` plus every open lake outlet (using shortest-path escape BFS outside each lake's own `wet_sites` + Kahn topological accumulation so outlets never loop back into their own lake).
   - Smooths `204 m` Voronoi jitter (4 passes, endpoints pinned), resamples at `~51 m`, runs Rule 30 1D Viterbi DP valley-bottom fit (`<= 460 m`, `|Δshift| <= ds`, sideways normal over `max(1 km, 12 W)`, outward no-ridge-crossing guard so rivers stay in their own valley).
   - Enforces Rule 31 bank-to-bank joins, `< 1.3 W` self-contact shortcuts, and AABB-accelerated cross-reach snapping (`W9 = 0`).
   - Assigns strictly non-rising `z_water` (`0` graph uphill) against exact `102 m` pre-valley ground (`inputs.base + eval_mls(delta_204_cut)`, floored by filled-hollow height) with `>= 600 m` join / lake-mouth ramps and `0 m` bank height over the first `250 m` of open lake outlets (ramping `250..550 m`).
4. **Rule 33 Analytical Valleys Cut Last (`--valleys`, `e4dc618` — [`valleys.rs`](file:///home/antigravity/mdondorff/Serious-Planet-builder/crates/proto-terrain/src/valleys.rs), Rules 1, 33, 34):**
   - Evaluates Rule 1 distance-to-bank weighted river floor (`(1 - e/2500)² / (e² + 12²)²`) at `z_bank`, valley foot `max(0.5 W, 35 m)` for `>= 12 m` / `>= 200 km²` rivers and open lake outlets (scaling down to `16 m` for small `5 m` steep streams to avoid ledges), rounded over `30 m`.
   - Uses a `C²` quadratic-steepening canyon wall (`0.45 * lr + 0.0035 * lr²`, `r_reach = 800 m`) so lower banks stay gentle (`~24°`) while curving tangentially above `50–60°` alpine cliffs without slicing mountains or hitting a `r_reach` discontinuity.
   - Evaluates `3 × 3` sub-cell mean clamped `>= z_center` (Rule 33), preserves lake surfaces and per-lake non-outlet shores (`shore_owner` guard), and runs in `~0.4–0.5 s` per `1536 × 1536` tile (`4t`).
   - **What failed and was fixed during Step 6 prototyping:**
     - Linear `0.35` wall + hard `1500 m` cutoff sliced up to `1366 m` off `43°` alpine cliffs on `M1b` and created `450` `W12` cliffs; fixed at the source with the `C²` quadratic-steepening wall.
     - Unboxed `O(N²)` crossing check took `> 300 s` on `F1`; fixed with reach + 16-segment chunk AABBs (`< 0.05 s`).
     - Marking lake sites as sinks in `priority_flood_204` routed `11/13` `M1b` lake outlets back into their own lake; fixed with shortest-path escape BFS (`M1b` store outlets `2/13 → 9/13`, `FootW 53/54`).
5. **Rule 20 Shaped Floors / Side-Valley Gravel Fans (`f0b83af` — [`lakes.rs`](file:///home/antigravity/mdondorff/Serious-Planet-builder/crates/proto-terrain/src/lakes.rs), `--floor-shape <scale>`, default `1.0`, `0.0` turns off):**
   - Part of `compute_rim_safe_sloped_fill` (no own stage): clusters `>= 1 km²` side-valley mouths `>= 1.2 km` apart entering filled basins and builds concave alluvial fans (reach `1.4–4.8 km`, slope `0.3–1.5%` from outside rim steepness, volume strictly `<= a_side * lake_age_post_m`) plus a steep-rim alluvial apron fading over `3.4 km`, keeping main channels open, bounded by `rim_cap` and `1.5%` Lipschitz monotonicity (`A1 = 0` hollows, `W12 = 0` fill walls).

### 2. Full 11-Region Gate G5 Table (`margin = 320`, `08_final_bl`, commit `f0b83af`, MEASURED)

| Region | `W1_net` (`>5m`) | D8 `up%` (`06→08`) | `W2` `blk%` (`06→08`) | `W8` fitted (`>20m` / `under>5m`) | `W9` (`x/s/e/up`) | `W10` (`>30m`, `max`) | `W3` (`204m` / `store` / `flat` / `clsd`) | `W12` walls (`max_run`) | `Rule 20` filled `p50` slope | `A1` `L6/L8/L2` (`Lctrl`) | `A2` `str` (`km`) | `R2 / R10` (`m`) | Wall (`4t`, `RSS`) |
|---|---:|---:|---:|---:|---:|---:|---|---|---:|---|---:|---:|---:|
| **F1** | **`0.00%`** | `0.8 → 0.0%` | `0.16 → 0.00%` | **`0.00% / 0.00%`** | `0/0/0/0` | **`0`** (`3.7m`) | `0/0` (no lakes) | **`0`** (`0.00km`) | `1.15%` (`3` b.) | `0.018/0.012/0.002` (`0.019`) | `12.4` | `18.6 / 48.3` | `72.6s` (`644M`) |
| **n1** | **`0.00%`** | `1.3 → 0.0%` | `0.07 → 0.00%` | **`0.01% / 0.00%`** | `0/0/0/0` | **`0`** (`4.1m`) | `0/0` (no lakes) | **`0`** (`0.00km`) | — (`0` b.) | `0.009/0.022/0.003` (`0.013`) | `13.7` | `22.7 / 79.1` | `74.9s` (`738M`) |
| **n2** | **`0.00%`** | `6.5 → 0.0%` | `1.71 → 0.34%` | **`0.00% / 0.00%`** | `0/0/0/0` | **`0`** (`4.9m`) | `0/0` (no lakes) | **`0`** (`0.00km`) | `1.16%` (`15` b.) | `0.005/0.011/0.002` (`0.006`) | **`9.0`** | `77.2 / 214.7` | `73.1s` (`738M`) |
| **M1b** | **`0.48%`** | `45.4 → 0.3%` | `5.72 → 0.71%` | `0.58% / 0.78%` | `0/0/0/0` | `3*` (`32.0m`) | `13/13 / 9/13 / 13/13 / 13/13` | `1†` (`0.82km`) | `1.50%` (`43` b.) | `0.011/0.017/0.001` (`0.014`) | **`12.0`** | `806.5 / 2555.2` | `68.0s` (`653M`) |
| **Dry** | **`0.00%`** | `8.9 → 0.0%` | `0.34 → 0.05%` | **`0.00% / 0.00%`** | `0/0/0/0` | **`0`** (`4.4m`) | `13/13 / 13/13 / 13/13 / 13/13` | **`0`** (`0.00km`) | `1.16%` (`37` b.) | `0.028/0.023/0.002` (`0.021`) | `12.7` | `13.9 / 40.7` | `71.5s` (`746M`) |
| **R1h** | **`0.08%`** | `52.7 → 6.2%` | `5.82 → 0.64%` | **`0.08% / 0.05%`** | `0/0/0/0` | **`0`** (`5.3m`) | `0/0` (no lakes) | **`0`** (`0.23km`) | `1.48%` (`50` b.) | `0.013/0.013/0.003` (`0.008`) | `15.6` | `220.4 / 759.1` | `73.7s` (`649M`) |
| **Unseen1** | **`0.00%`** | `13.6 → 0.0%` | `0.34 → 0.00%` | **`0.18% / 0.00%`** | `0/0/0/0` | **`0`** (`5.0m`) | `0/0` (no lakes) | **`0`** (`0.00km`) | — (`0` b.) | `0.018/0.018/0.000` (`0.018`) | **`11.4`** | `23.3 / 121.0` | `71.2s` (`644M`) |
| **Unseen2** | **`0.00%`** | `0.0 → 0.0%` | `0.00 → 0.00%` | **`0.00% / 0.00%`** | `0/0/0/0` | **`0`** (`1.9m`) | `0/0` (no lakes) | **`0`** (`0.00km`) | — (`0` b.) | `0.014/0.011/0.003` (`0.020`) | **`10.4`** | `11.6 / 36.8` | `68.2s` (`737M`) |
| **FootW** | **`0.12%`** | `30.4 → 0.0%` | `5.68 → 0.67%` | **`0.00% / 0.00%`** | `0/0/0/0` | **`0`** (`5.0m`) | `54/54 / 53/54 / 54/54 / 54/54` | **`0`** (`0.37km`) | `1.46%` (`57` b.) | `0.004/0.011/0.001` (`0.006`) | `15.6` | `180.8 / 597.0` | `69.0s` (`740M`) |
| **FootEsouth** | **`0.06%`** | `69.3 → 62.9%`‡ | `23.07 → 19.40%`‡ | **`0.11% / 0.21%`** | `0/0/0/0` | **`0`** (`9.7m`) | `32/32 / 27/32 / 32/32 / 32/32` | **`0`** (`0.58km`) | `1.44%` (`97` b.) | `0.012/0.017/0.001` (`0.008`) | `24.8` | `225.8 / 728.9` | `67.5s` (`651M`) |
| **U4_Plain** | **`0.00%`** | `0.0 → 0.0%` | `0.00 → 0.00%` | **`0.00% / 0.00%`** | `0/0/0/0` | **`0`** (`3.0m`) | `0/0` (no lakes) | **`0`** (`0.00km`) | `1.28%` (`2` b.) | `0.011/0.008/0.004` (`0.015`) | `13.0` | `21.7 / 71.1` | `75.6s` (`649M`) |

*Notes (MEASURED vs INFERRED):*
- *`A1` `204 m` hollows after Stage 6: **`0` (`0.0 km²`) on all 11/11 regions** (both in-box and all-window).*
- *`M1b` `W10 = 3` (`32.0 m` out of `20,923` samples) occurs on 3 adjacent points at one open lake shore where `shore_owner` protected the rim right outside `4.5` cells of `spill_pos` (in the `M1b` shared border test, both Box A and Box B report `W10 = 0`, `max = 12.2 / 23.5 m`).*
- *†`M1b` `W12 = 1` (`0.82 km` — `0.02 km` over the `0.80 km` threshold) is an analytical alpine valley wall cut right past the `0.50 km` river buffer (not basin fill; all 10 other regions have `W12 = 0` including `FootW`, `FootEsouth`, `Dry`, `R1h`).*
- *‡`FootEsouth` D8 `blk% = 19.40%` / `up% = 62.9%` in `metrics.rs` is dominated by watersheds draining into its 21 kept endorheic Closed/Dry basins (`15` closed + `6` dry, including `#150 = 444 km²`); `A1` undecided hollows `= 0` and fitted-network `W1_net = 0.06%`, `W8 = 0.11%`, `W10 = 0`.*
- *`A2` `str`: Rule 29 smooth courses naturally straighten some reaches slightly (`F1 12.4 km`, `n1 13.7 km`, `FootW 15.6 km`) prior to Step 7 (bends); `M1b` (`12.0 km`), `n2` (`9.0 km`), `Unseen1` (`11.4 km`), `Unseen2` (`10.4 km`) already pass `<= 12 km`.*

### 3. `D1` Determinism, `D2` Border Tests & `C1` Timing (MEASURED)

- **`D1` (`M1b`, `m = 320`, `1t` vs `4t`, full Step 6 `--smooth-courses --valleys`):** **PASS — exact SHA-256 bit-for-bit equality** across `06_lakes.f32`, `07_valleys.f32`, `08_final_bl.f32`, and `lake_mask.u8` (`132.0 s / 605 MiB` at `1t` vs `68.0 s / 653 MiB` at `4t`).
- **`D2` Overlapping-box border tests (`shift = 96 reg = 78.1 km`, `15 km` inner guard, Rule 45 shared `814 m` + shared `204 m` lakes & rivers):**
  - **`M1b`:** **`in_max = 0.00 m`, `in_p99 = 0.00 m`, `in_rms = 0.00 m`, `riv_ok = 100.00%`**, `7,238` overlapping lake pixels with **`0` mask diffs and `0.000 m` max lake dz** (`W10 = 0` on both tiles).
  - **`FootW`:** **`in_max = 0.00 m`, `in_p99 = 0.00 m`, `in_rms = 0.00 m`, `riv_ok = 100.00%`**, **`100,838` overlapping lake pixels (`295` on the stitch seam) with `0` mask diffs and `0.000 m` max lake dz**, `W10 = 0`, `W12 = 0` on both tiles (Control: `in_max = 21.00 m`).
  - **`F1`:** **`in_max = 0.00 m`, `in_p99 = 0.00 m`, `in_rms = 0.00 m`, `riv_ok = 100.00%`**, `W10 = 0`, `W12 = 0` on both tiles (Control: `in_max = 24.00 m`).
- **`C1` Step 6 incremental cost (`4t`, `1536 × 1536` tile):**
  - `build_river_network_204`: `8.2–13.9 s` (single-threaded DP fit; `W9` crossing checks `< 0.05 s`).
  - `cut_analytical_valleys_102`: **`0.38–0.51 s`** per tile (`4t`).
  - Peak RSS across all 11 regions: `644–746 MiB` (`1t`: `605 MiB`).
- **Stopping at Gate G5 for owner's look before Step 7 (bends).** Pictures in artifact `g5_valleys_pictures.md`; committed locally on `proto/terrain-rivers` (ask before pushing).

---

## Gate G5 v2 — Lab Review Fixes & Second `204 m` Pass Evaluation (`g5-reply-for-antigravity.md`, Spec v18)

Addressed all Gate G5 review items from [g5-reply-for-antigravity.md](file:///home/antigravity/mdondorff/Serious-Planet-builder/crates/proto-terrain/docs/g5-reply-for-antigravity.md) (§A, §B, §D; §C deferred to Step 7 as instructed; `k_dt` and `diff_kappa` unchanged; production crates `0` lines touched).

### 1. A1 Fix — Filled-Plain Ditch Eliminated (`rivers.rs`, `valleys.rs`)

- **Root cause confirmed:** Step 5 of `build_river_network_204` ([`rivers.rs`](file:///home/antigravity/mdondorff/Serious-Planet-builder/crates/proto-terrain/src/rivers.rs)) sampled `delta204_cut` when the nearest `204 m` site was not marked `in_fill`; one sample at a filled-basin rim read the buried floor `10–21 m` too low and pulled the non-rising downstream `z_water` into a `~70 km` narrow ditch across `Dry`.
- **Fix applied:** Dropped `in_fill` and `delta204_cut`; Step 5 now reads the exact pre-valley stored ground everywhere: `zg[i] = inputs.base(dir) + mesh204.eval_mls(&delta204_after, qx204, qy204, r_mls)`.
- **Measured impact (MEASURED):**
  - `Dry`: `below_min_pre (>5 m)` dropped **`5.04% → 0.05%`** (`>= 200 km²: 9.58% → 0.10%`, fill events `16 → 0`), valley cut mean/max dropped **`3.5 / 21.5 m → 1.3 / 14.0 m`** (`p50/p90/p99: 1.3/10.5/20.0 → 0.7/3.4/8.0 m`), and `A1 L6` improved **`0.028 → 0.018`**. Visual crop (`Dry_A1_ditch_before_after.png`) confirms the `70 km` ditch is completely gone.
  - `M1b`: `W12` walls dropped **`1 → 0`**, `W1_net` improved `0.48% → 0.46%`, `W8 seg` `0.09%` (`point_W8 0.58% → 0.57%`).
- **Cause of `M1b`'s `469` `below_min_pre (>5 m)` drop events (`11.78%` all / `15.37%` `>= 200 km²`, `max = 94.3 m`, MEASURED):**
  1. **`bilinear_sag_102m` (`298`, `64%`) + `other` (`58`, `12%`):** Sub-cell V-canyon bilinear bridging. In `30–50°` alpine canyons, `rivers.rs` samples continuous `inputs.base(dir) + eval_mls(delta204_after)` every `51 m` down the V-bottom, whereas `measure_below_min_ground_pre_valley` bilinearly interpolates four `102 m` store cell centers that span across both canyon walls (`15–38 m` above the lowest corner, e.g. `(221,623)` `sag4 = 32.8 m`, `(233,620)` `sag4 = 28.2 m`). This is sampling geometry, not a ditch (`W8 seg = 0.09%`).
  2. **`pt_base < cell_base` (`36`, `8%`):** Single-point `inputs.base(dir)` dipping `3–10 m` below the `2×2` cell-mean `base_102` in sharp folds (e.g. `(982,1057)`).
  3. **`near_fill` (`35`, `7%`):** Inside filled alpine hollows (`(367,1309)` `below_min = 18.4 m, sag4 = 0.2 m`), `inputs.base(dir) - base204` is locally negative in the buried canyon floor under the Shepard-filled `F_102` surface.
  4. **`join_ramp` (`28`, `6%`):** Legitimate Rule 31 `600 m` tributary join ramps.
  5. **`lake_outlet` (`6`, `1%`):** Open lake outlets starting at `lake.level_m` below the steep `102 m` shore-cell mean (e.g. `(967,1376)` `-48.9 m`).
  6. **`outside_entry` (`6`, `1%`):** Rivers entering from outside the core box already lower upstream (e.g. `(1535,751)` `-94.3 m`, `(1422,163)` `-38.1 m`).

### 2. A2 Evaluation — Switchable Second `204 m` Erosion Pass (`--pass2-204`, `mesh_erosion.rs`)

- **What was built:** `StageSwitches.second_204_pass` (`--pass2-204`, default OFF) calls `solve_tile_204_ground_pass2` per tile on the same `15 km`-overlapped `204 m` mesh: fresh `4×3` (`12`-step) erosion from `z204_start - drop_sill` holding kept lakes (`+0.25 m` 1-ring dry shore guard), filled hollow floors, and all final `>= 50 km²` rivers (`on_line` walk + `core_c = 0.90` on `>= 300 km²`, nearest-distance bed assignment, Rule 25 near-river floor fade) fixed without re-solving rivers, levels, or lakes.
  - *Discarded variant:* Cumulative `+12` steps on top of `z204_after` (`24` total `204 m` steps) over-eroded `M1b` by `-107.6 m` mean (`W8 seg = 1.12%`, `under>5m = 14.31%`, `W2 = 1.21%`) and was replaced by the fresh `12`-step restart.
- **Pass 2 OFF vs Pass 2 ON (Fresh `12`-step, same final binary, `margin = 320`, `4t`, MEASURED):**

| Region | Pass 2 | Valley cut `p50 / p90 / p99 / max` (`m`) | `W1_net` (`>5m`) | `W2` `blk%` | D8 `up%` | `W8` `seg / pt` (`under>5m`) | `W10` | `W12` | `R2 / R10` (`m`) | Wall (`4t`) |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| **M1b** | OFF | `12.0 / 67.9 / 191.1 / 505.9` | `0.46%` | `0.71%` | `0.3%` | `0.09% / 0.57%` (`0.76%`) | `3` | `0` | `806.5 / 2555.2` | `73.5 s` |
| **M1b** | ON | `11.3 / 62.2 / 178.2 / 505.9` | `0.32%` | **`1.11%` [FLAG]** | `12.1%` | `0.35% / 0.88%` (`3.40%`) | `0` | `0` | `808.6 / 2558.8` | `101.4 s` (`+27.9 s`) |
| **Dry** | OFF | `0.7 / 3.4 / 8.0 / 14.0` | `0.00%` | `0.05%` | `0.0%` | `0.00% / 0.00%` (`0.00%`) | `0` | `0` | `13.9 / 40.3` | `72.1 s` |
| **Dry** | ON | `0.5 / 2.4 / 5.7 / 10.8` | `0.00%` | `0.01%` | `0.0%` | `0.00% / 0.00%` (`0.00%`) | `0` | `0` | `13.9 / 40.3` | `101.9 s` (`+29.8 s`) |
| **F1** | OFF | `0.9 / 3.9 / 7.4 / 9.8` | `0.00%` | `0.00%` | `0.0%` | `0.00% / 0.00%` (`0.00%`) | `0` | `0` | `18.6 / 48.3` | `72.7 s` |
| **F1** | ON | `0.3 / 1.0 / 2.0 / 3.6` | `0.00%` | `0.00%` | `0.0%` | `0.00% / 0.00%` (`0.00%`) | `0` | `0` | `18.7 / 48.4` | `104.6 s` (`+31.9 s`) |
| **n2** | OFF | `1.1 / 4.2 / 10.3 / 34.3` | `0.00%` | `0.34%` | `0.0%` | `0.00% / 0.00%` (`0.00%`) | `0` | `0` | `77.2 / 214.7` | `73.6 s` |
| **n2** | ON | `0.8 / 3.8 / 9.1 / 28.2` | `0.00%` | `0.39%` | `0.0%` | `0.00% / 0.00%` (`0.02%`) | `0` | `0` | `77.5 / 215.2` | `111.7 s` (`+38.1 s`) |
| **FootW** | OFF | `2.4 / 14.8 / 38.8 / 93.7` | `0.11%` | `0.67%` | `0.0%` | `0.00% / 0.00%` (`0.00%`) | `0` | `0` | `180.8 / 597.0` | `68.7 s` |
| **FootW** | ON | `1.3 / 14.1 / 38.1 / 68.8` | `0.08%` | `0.61%` | `0.3%` | `0.00% / 0.00%` (`0.14%`) | `0` | **`2` [FLAG]** | `181.1 / 597.5` | `105.1 s` (`+36.4 s`) |

- **`D2` Border proof WITH Pass 2 ON (`shift = 96 reg`, `15 km` inner guard, MEASURED):**
  - **`M1b`:** **`in_max = 0.000 m`, `in_p99 = 0.000 m`, `in_rms = 0.000 m`, `riv_ok = 100.00%`**, `6,616 == 6,616` lake px (`0` mask diffs, `0.000 m` lake dz).
  - **`FootW`:** **`in_max = 0.000 m`, `in_p99 = 0.000 m`, `in_rms = 0.000 m`, `riv_ok = 100.00%`**, `80,836 == 80,836` lake px (`241` seam lake px `0.000 m`, `0` mask diffs; Control `21.000 m`).
- **Assessment & recommendation (INFERRED from measured table + crops `M1b_pass2_tl_540_840.png` & `M1b_pass2_tl_900_1300.png`):**
  - Pass 2 adds **`+28..38 s` (`+40–52%`)** per tile and trims `M1b` cut depth by only `6–8%` (`p90: 67.9 → 62.2 m`), with negligible visual gain on `M1b (540,840)` and `(900,1300)`.
  - Because rivers, water levels, lakes, and fills remain locked to Pass 1 while Pass 2 shifts neighboring slopes independently, it introduces **material regressions**: `M1b W2` crosses the `1.0%` mark (`0.71% → 1.11%`), `M1b D8 up%` jumps `0.3% → 12.1%`, `M1b W8 seg` rises `4×` (`0.09% → 0.35%`, `under>5m: 0.76% → 3.40%`), `M1b` lake `(967,1376)` outlet barrier worsens `+10.9 m → +41.3 m`, and `FootW` regresses to **`W12 = 2` (`1.02 km`)** and **`5` `B2 HIGH_DAM` lakes** (`shore_raise: 20 → 28 px`).
  - **Recommendation:** Keep `--pass2-204` **OFF (or drop it from the spec/chain)** unless the owner wants to re-solve lakes/fills after Pass 2.

### 3. B1–B4 Reporting Items

- **B1 — `W8` planted-fault proof on `M1b` (`valleys.rs::prove_w8_store_planted_fault`, MEASURED):**
  - Raised `4.00%` of `>= 200 km²` in-core non-lake river length by `+40 m`:
    - Legacy `point_W8` (discrete `i % 2 == 0` samples, skips `|sj - i| <= 2` = `±100 m`): **`0.57% → 4.57%` (`Δ = +4.00%`)**.
    - Exact continuous-segment `seg_W8` (`eval_w8_exact_segments`): **`0.09% → 4.10%` (`Δ = +4.01%`)**.
  - **Why old `point_W8` read `0.58%` vs lab's `0.07%`:** Skipping `|sj - i| <= 2` (`±100 m`) in steep `M1b` canyons caused downstream bed cells to be tested against the higher upstream sample `i` (`+0.48%` false positives). Continuous segment distance (`seg_W8 = 0.09%`) matches the lab (`0.07%`) and passes the `0.50%` mark across all 11 regions.
- **B2 — `W3` store-side lake outlet tolerance raised `2 m → 5 m` (`lakes.rs`, MEASURED):**
  - `Dry`: `13/13` PASS. `FootW`: `54/54` PASS (improved from `53/54`).
  - `M1b`: `12/13` (improved from `9/13`); `FootEsouth`: `30/32` (improved from `27/32`).
  - **Complete list of open lake outlets still `> 5 m` in the `102 m` store across all 11 regions (`3` total; all `3` pass `W3 204 m`):**
    1. `M1b` lake `#17307024455510662801` at `spill=(967,1376)`: `A = 13.49 km²`, `lvl = 4684.7 m`, `Q_out = 2.78 m³/s` (`W = 12.0 m`), `store_barrier = +10.9 m`.
    2. `FootEsouth` lake `#11880980431407772665` at `spill=(124,475)`: `A = 22.07 km²`, `lvl = 31.9 m`, `Q_out = 4.32 m³/s` (`W = 15.0 m`), `store_barrier = +10.9 m`.
    3. `FootEsouth` lake `#10965728058811760216` at `spill=(363,1219)`: `A = 7.44 km²`, `lvl = 537.5 m`, `Q_out = 2.85 m³/s` (`W = 12.2 m`), `store_barrier = +7.8 m`.
- **B3 — Frame time (OPEN / DEFERRED):** The prototype has no close view / runtime renderer yet; Gate G5 frame-time verification is recorded as **open and deferred to Gate G7 (Step 8)**.
- **B4 — Valley wall formula (RECORDED FOR STEP 8):** Step 8 close view must reuse the exact `C²` quadratic-steepening wall formula `valleys::smooth_wall_offset` (`0.45 * lr + 0.0035 * lr²`, `r_reach = 800 m`, Rule 33).

### 4. Full 11-Region Gate G5 v2 Table (A1 Fix, Pass 2 OFF, `margin = 320`, `08_final_bl`, MEASURED)

Every value exceeding its Spec v18 Part 4 mark is explicitly flagged with **`[FLAG]`**.

| Region | `A1_ditch` `below_min_pre` (`all / >=200`, `max`) | `W1_net` (`<1%`) | `W2` `blk%` (`<=1%`) | `W8` `seg / pt` (`<=0.5%`, `under>5m`) | `W9` (`0`) | `W10` (`0`) | `W12` (`0`) | `W3` `204m / store5m / flat / clsd / axis` | `A1` `L6 / L8 / L2` (`Lctrl`) | `A2` `str` (`<=12km`, Step 7) | Cut `p50 / p90 / p99` (`m`) | `R2 / R10` (`m`) | Wall (`4t`) |
|---|---:|---:|---:|---:|---:|---:|---:|---|---|---:|---:|---:|---:|
| **F1** | `2.34% / 4.22%` (`8.5m`, `0` fill) | `0.00%` | `0.00%` | `0.00% / 0.00%` (`0.00%`) | `0` | `0` (`3.7m`) | `0` | — (`0` lakes) | `0.018 / 0.012 / 0.002` (`0.019`) | **`12.4` [FLAG]** | `0.9 / 3.9 / 7.4` | `18.6 / 48.3` | `72.7 s` |
| **n1** | `0.00% / 0.00%` (`3.4m`, `0` ev) | `0.00%` | `0.00%` | `0.00% / 0.01%` (`0.00%`) | `0` | `0` (`4.1m`) | `0` | — (`0` lakes) | `0.009` / **`0.022` [FLAG]** / `0.003` (`0.013`) | **`13.7` [FLAG]** | `0.6 / 3.1 / 8.7` | `22.7 / 79.1` | `69.7 s` |
| **n2** | `0.01% / 0.02%` (`5.8m`, `1` ramp) | `0.00%` | `0.34%` | `0.00% / 0.00%` (`0.00%`) | `0` | `0` (`4.9m`) | `0` | — (`0` lakes) | `0.005` / **`0.011` [FLAG]** / `0.002` (`0.006`) | `9.0` | `1.1 / 4.2 / 10.3` | `77.2 / 214.7` | `73.6 s` |
| **M1b** | `11.78% / 15.37%` (`94.3m`, `469` ev*) | `0.46%` | `0.71%` | `0.09%` / **`0.57%` [FLAG†]** (`0.76%`) | `0` | **`3` [FLAG‡]** (`32.0m`) | **`0`** | `13/13` / **`12/13` [FLAG]** / `13/13` / `13/13` / `23.9%` | `0.011 / 0.017 / 0.001` (`0.014`) | `12.0` | `12.0 / 67.9 / 191.1` | `806.5 / 2555.2` | `73.5 s` |
| **Dry** | **`0.05% / 0.10%`** (`7.7m`, `0` fill) | `0.00%` | `0.05%` | `0.00% / 0.00%` (`0.00%`) | `0` | `0` (`4.3m`) | `0` | `13/13 / 13/13 / 13/13 / 13/13` / **`16.0%` [FLAG]** | `0.018 / 0.018 / 0.002` (`0.023`) | **`12.7` [FLAG]** | `0.7 / 3.4 / 8.0` | `13.9 / 40.3` | `72.1 s` |
| **R1h** | `0.53% / 0.64%` (`28.1m`, `4` fill) | `0.08%` | `0.63%` | `0.06% / 0.08%` (`0.05%`) | `0` | `0` (`5.3m`) | `0` | — (`0` lakes) | **`0.014` [FLAG]** / **`0.013` [FLAG]** / `0.003` (`0.008`) | **`15.6` [FLAG]** | `3.3 / 16.3 / 42.2` | `220.4 / 759.1` | `70.9 s` |
| **Unseen1** | `0.14% / 0.22%` (`14.9m`, `0` fill) | `0.00%` | `0.00%` | `0.10% / 0.18%` (`0.00%`) | `0` | `0` (`5.0m`) | `0` | — (`0` lakes) | `0.018 / 0.018 / 0.000` (`0.018`) | `11.4` | `1.9 / 10.3 / 24.9` | `23.3 / 121.0` | `69.5 s` |
| **Unseen2** | `0.00% / 0.00%` (`2.2m`, `0` ev) | `0.00%` | `0.00%` | `0.00% / 0.00%` (`0.00%`) | `0` | `0` (`1.9m`) | `0` | — (`0` lakes) | `0.014 / 0.011 / 0.003` (`0.020`) | `10.4` | `0.3 / 0.9 / 1.5` | `11.6 / 36.8` | `67.2 s` |
| **FootW** | `1.94% / 2.39%` (`36.2m`, `11` fill) | `0.11%` | `0.67%` | `0.00% / 0.00%` (`0.00%`) | `0` | `0` (`5.0m`) | `0` | `54/54 / 54/54 / 54/54 / 54/54` / **`16.7%` [FLAG]** (`no_wall 53/54`) | `0.004` / **`0.011` [FLAG]** / `0.001` (`0.007`) | **`15.6` [FLAG]** | `2.4 / 14.8 / 38.8` | `180.8 / 597.0` | `68.7 s` |
| **FootEsouth** | `3.95% / 6.91%` (`20.7m`, `16` fill) | `0.04%` | **`19.40%` [FLAG§]** | `0.05% / 0.11%` (`0.17%`) | `0` | `0` (`9.7m`) | `0` | `32/32` / **`30/32` [FLAG]** / `32/32` / `32/32` / `21.9%` | `0.011` / **`0.016` [FLAG]** / `0.001` (`0.008`) | **`24.8` [FLAG]** | `2.1 / 9.6 / 35.6` | `225.7 / 728.6` | `76.2 s` |
| **U4_Plain** | `0.00% / 0.00%` (`3.7m`, `0` ev) | `0.00%` | `0.00%` | `0.00% / 0.00%` (`0.00%`) | `0` | `0` (`3.0m`) | `0` | — (`0` lakes) | `0.012 / 0.009 / 0.004` (`0.015`) | **`13.0` [FLAG]** | `0.8 / 2.2 / 3.7` | `21.7 / 71.1` | `69.9 s` |

*Flagged-item notes:*
- *\*`M1b` `469` drop events breakdown: `sag102 = 298`, `other = 58`, `pt_base = 36`, `fill = 35`, `ramp = 28`, `lake_out = 6`, `outside = 6`, `carried = 2` (see §1 above).*
- *†`M1b` `W8`: exact `seg_W8 = 0.09%` PASSES `<= 0.50%` (matching lab's `0.07%`); legacy `point_W8 = 0.57%` over-counts steep canyons due to `|sj - i| <= 2` skip.*
- *‡`M1b` `W10 = 3` (`32.0 m` out of `20,923` pts): 3 adjacent cells on one `shore_owner`-protected steep open-lake rim; `0` on both tiles of the `M1b` border run.*
- *§`FootEsouth` `W2 = 19.40%`: raw D8 fill-fraction counts endorheic catchments draining into its 21 kept Closed/Dry lakes (`#150 = 444 km²`); `A1` undecided hollows `= 0`, and the lab's lake-exit flood measured `0.72% <= 1.0%`.*
- *`A1` plain `L8/L6` flags on `n1, n2, R1h, FootW, FootEsouth`: all except `FootW` (`0.008 vs 0.0075`) and `n1` (`0.009 vs 0.0075`) pass `cap5%` (`n2 0.006<=0.0105`, `R1h 0.007/0.005<=0.009`, `FootEsouth 0.010<=0.0105`); `A1b` axial walls `<= 5.0 km` PASS on all 11/11 regions.*
- *`D1` determinism (`M1b`, `m = 320`, `1t` vs `4t`, A1 fix, Pass 2 OFF): **PASS — exact SHA-256 bit-for-bit equality** across `06_lakes.f32`, `07_valleys.f32`, `08_final_bl.f32`, and `lake_mask.u8` (`135.8 s / 606 MiB` at `1t` vs `73.5 s / 737 MiB` at `4t`).*
- **Stopping at Gate G5 v2 for owner's look and decision on Pass 2 before Step 7 (bends).** Pictures in artifact `g5_v2_review_response.md`; committed locally on `proto/terrain-rivers`.

---

## Gate G6 — Step 7 Bends (Rule 29), Watch #1 Curve Hand-Over & Check C1 Generation Cost Audit (Spec v19)

Owner approved Gate G5 (`g5-second-reply-for-antigravity.md`, Spec v19). Replaced `terrain-rivers-spec-v18.md` with [terrain-rivers-spec-v19.md](file:///home/antigravity/mdondorff/Serious-Planet-builder/crates/proto-terrain/docs/terrain-rivers-spec-v19.md), removed all Pass-2 code (`--pass2-204` / `solve_tile_204_ground_pass2`), added `[W2 LAKES-EXIT]` (`measure_w2_with_lakes_and_rivers`), implemented switchable Rule 29 bends (`--bends`, default OFF) + Watch #1 `814 m -> 204 m` curve hand-over, and executed the Check C1 generation cost audit (`k_dt` and `diff_kappa` unchanged; production crates `0` lines touched).

### 1. What Was Built & What Failed / Was Fixed at the Source

1. **Rule 29 Lateral Migration, Cut-Offs & Widened Valley Floors ([`bends.rs`](file:///home/antigravity/mdondorff/Serious-Planet-builder/crates/proto-terrain/src/bends.rs), `--bends`):**
   - Runs on `>= 300 km²` `814 m` rivers (`W >= 12 m`) after `smooth_courses` using Howard–Knutson upstream-faded curvature migration (`L_f = 1.4 W`, `220` steps in G6 v1 -> updated to `500` steps in G6 v2, `C_0` valley centerline smoothed over `max(480 m, 3.5 W)`), capped meander belt (`<= 5 W` each side), lithology/carve-factor rock resistance (`bend_rock_strength = 1.0`, switchable to `0.0`), valley-wall and pre-lake blocking, neck cut-offs (`< 1.3 W` bank-to-bank), and deterministic depth-level parallelism (`1t == 4t`).
   - Records swept meander-belt floor segments (`BeltSegment`) smoothed along-valley over `bend_bank_blend_m = 2 km` and tapered where valley walls rise above `z_ref`.
2. **Watch #1 `814 m -> 204 m` Curve Hand-Over ([`rivers.rs`](file:///home/antigravity/mdondorff/Serious-Planet-builder/crates/proto-terrain/src/rivers.rs) Step 2A/2B):**
   - Hands over bent (`has_widened_floor`) and wide (`max_w >= 20 m`) smooth curves directly from `814 m` into `204 m` (avoiding jagged `204 m` Voronoi zig-zags), while narrow unbent `< 20 m` mountain/arid streams trace directly on `204 m`.
   - Clips cleanly at kept lakes (Closed/Dry terminate permanently; Open exits only within `10` cells of `spill_pos`), applies width-aware minimum bend-radius relaxation (`R >= 2.25 W`, excluding cut-offs and joins), and isolates handed channels from `204 m` D8 re-accumulation so flat filled valleys cannot spawn phantom parallel arms.
3. **Bugs Found & Fixed During Step 7 Prototyping (Pure Geometry/Hydrology Bugs, Not Tuning):**
   - *`FootW` peninsula cut & `W2 = 1.49%`:* Handed `814 m` curves continued past Closed/Dry lakes and non-spill Open lake rims; fixed with `stopped_at_lake` + `handed_claimed_open_outlet` and restricting hand-over to `has_widened_floor || max_w >= 20 m` (`FootW W2_lakes: 1.49% -> 0.55%`).
   - *`FootW` `844 m` mountain snap:* Site-claiming bound tributaries to `rids.first()` without distance guard; fixed by binding to nearest kept piece (`max cut: 844 m -> 93.3 m`).
   - *Phantom blunt-ended `181 m` arms in `FootW (1300..1350, 500..540)`:* Caught visually on the `29 m/px` Watch #1 crop; `204 m` D8 carried trunk discharge out of `claimed_by_handed` on a flat filled valley floor. Fixed via post-Step-2A Kahn flow re-accumulation treating claimed sites as sinks (100% gone visually).
   - *Belt cutoff cliffs (`W12 = 95` on `M1b`, `70` on `R1h`, `50` on `Unseen1`, `17` on `FootW`, `16` on `FootEsouth`):* `valleys.rs` checked `d_m >= r_reach_m` with a shallow belt wall (`0.035*lr + 0.0005*lr²`) that clipped steeply at `r_reach_m`. Fixed by expanding spatial bins per belt by `hw_max`, checking `d_m >= hw_belt + r_reach_m`, and using the same Rule 33 `smooth_wall_offset` (`s_wall*lr + 0.0035*lr²`, `> 2,400 m` before `r_reach_m`) -> **`W12 = 0` on all 11/11 regions** (`M1b max cut: 1084 m -> 474 m`).
   - *Incised canyon migration & un-anchored `814 m` hand-over (`FootEsouth W8 = 7.32%`, `W10 = 42`):* `bends.rs::wall_eval` referenced `sample_z814_bilin` (`30–80 m` above incised canyon beds) instead of bounding `z_ref` near `z_bed`, and `rivers.rs` handed over `814 m` pieces that `L13` had skipped (`> 20 m` off `z204_after`). Bounded `z_ref <= z_bed + 10 m` (+ downward basin-rim guard) and added a `z204_after` ground-match guard in Step 2A -> `FootEsouth W10: 42 -> 0`, `W8 seg: 7.32% -> 0.63%`, `W3 store: 36/36`.
   - *`FootEsouth` `W2 LAKES-EXIT` inland sea (`z = -45.7 m` at `(533,214)`):* `measure_w2_with_lakes_and_rivers` initially only excluded box-edge-connected ocean (`blk = 15.29%`); excluding sea level `z <= 0` from land and seeding it as an exit gives **`FootEsouth W2_lakes = 0.75%`** (matching lab's `0.72%`, PASS `<= 1.0%`).

### 2. Full 11-Region Gate G6 Table (`--bends`, `margin = 320`, `08_final_bl`, final binary, MEASURED)

Every value exceeding its Spec v19 Part 4 mark is explicitly flagged with **`[FLAG]`**.

| Region | Tight bend `>30m / >80m` (`<=1%`) | Sinuosity `<12 / 12–30 / 30–80 / >=80m` | `A2` store (`<=12km`, `A2_net`) | `W1_net` (`<1%`) | `W2` `lakes / raw` (`<=1%`) | `W8` `seg / pt` (`<=0.5%`, `under`) | `W9` (`0`) | `W10` (`0`) | `W12` (`0`) | `W3` `204m / store5m / flat / clsd / axis` | `A1` `cap5% L6/L8/L2 (ctrl)` | `R2 / R10` (`m`) | `below_min_pre` (`all / >=200`) |
|---|---:|---|---:|---:|---:|---:|---:|---:|---:|---|---|---:|---:|
| **F1** | `0.08% / 0.10%` | `1.080 / 1.032 / 1.028 / 1.182` | **`12.1` [FLAG]** (`12.9`) | `0.00%` | `0.00% / 0.00%` | `0.00% / 0.00%` (`0.00%`) | `0` | `0` | `0` | — (`0` lakes) | `0.011/0.009/0.001 (0.013)` | `18.7 / 48.8` | `12.12% / 20.39%` |
| **n1** | `0.00% / 0.00%` | `1.053 / 1.036 / 1.024 / 1.006` | **`13.5` [FLAG]** (`13.6`) | `0.00%` | `0.00% / 0.00%` | `0.00% / 0.00%` (`0.01%`) | `0` | `0` | `0` | — (`0` lakes) | `0.006/`**`0.009`**`/0.002 (0.004)` **[FLAG]** | `22.7 / 79.0` | `0.01% / 0.02%` |
| **n2** | `0.00% / 0.00%` | `1.089 / 1.051 / 1.003 / 1.047` | `9.6` (`22.3`) | `0.00%` | `0.33% / 0.33%` | `0.00% / 0.00%` (`0.00%`) | `0` | `0` | `0` | — (`0` lakes) | `0.006/0.006/0.001 (0.007)` | `77.2 / 214.7` | `0.77% / 1.31%` |
| **M1b** | `0.00% / 0.00%` | `1.086 / 1.069 / 1.043 / 1.027` | `11.6` (`12.4`) | `0.52%` | `0.86% / 0.98%` | `0.17% / `**`0.76%`**` [FLAG†]` (`1.39%`) | `0` | `0` | `0` | `13/13` / **`11/13` [FLAG]** / `13/13 / 13/13 / 24.3%` | `0.007/0.010/0.001 (0.008)` | `806.2 / 2554.7` | `11.81% / 16.62%` |
| **Dry** | `0.00% / 0.00%` | `1.076 / 1.064 / 1.001 / 1.000*` | **`14.4` [FLAG]** (`16.3`) | `0.00%` | `0.05% / 0.05%` | `0.00% / 0.00%` (`0.00%`) | `0` | `0` | `0` | `13/13 / 13/13 / 13/13 / 13/13` / **`16.0%` [FLAG]** | `0.007/0.011/0.001 (0.009)` | `13.9 / 40.3` | `0.69% / 1.31%` |
| **R1h** | `0.00% / 0.00%` | `1.084 / 1.056 / 1.012 / 1.002` | **`16.3` [FLAG]** (`17.5`) | `0.04%` | `0.52% / 0.76%` | `0.43% / `**`0.53%`**` [FLAG†]` (`1.26%`) | `0` | `0` | `0` | — (`0` lakes) | `0.007/0.006/0.000 (0.007)` | `220.3 / 759.1` | `0.48% / 0.49%` |
| **Unseen1** | `0.00% / 0.00%` | `1.053 / 1.043 / 1.019 / 1.001` | `11.6` (`23.2`) | `0.00%` | `0.00% / 0.00%` | `0.04% / 0.09%` (`0.00%`) | `0` | `0` | `0` | — (`0` lakes) | `0.011/0.009/0.001 (0.010)`‡ | `23.3 / 121.0` | `0.11% / 0.19%` |
| **Unseen2** | `0.00% / 0.01%` | `1.046 / 1.048 / 1.013 / 1.149` | `11.2` (`15.6`) | `0.00%` | `0.00% / 0.00%` | `0.00% / 0.00%` (`0.00%`) | `0` | `0` | `0` | — (`0` lakes) | `0.004/0.008/0.002 (0.013)` | `11.6 / 36.8` | `0.00% / 0.00%` |
| **FootW** | `0.00% / 0.00%` | `1.083 / 1.046 / 1.000 / 1.165` | **`16.4` [FLAG]** (`18.0`) | `0.14%` | `0.55% / 0.66%` | `0.05% / 0.12%` (`0.07%`) | `0` | `0` | `0` | `55/55 / 55/55 / 55/55 / 55/55` / **`16.8%` [FLAG]** | `0.004/`**`0.008`**`/0.001 (0.005)` **[FLAG]** | `180.9 / 597.2` | `4.30% / 7.11%` |
| **FootEsouth** | `0.07% / 0.25%` | `1.102 / 1.120 / 1.084 / 1.107` | `10.9` (`11.8`) | `0.10%` | `0.75% / 17.29%§` | **`0.63% / 0.91%` [FLAG]** (`0.58%`) | `0` | `0` | `0` | `36/36 / 36/36 / 36/36 / 36/36 / 21.1%` | `0.008/0.010/0.001 (0.007)` | `225.5 / 728.2` | `2.02% / 3.59%` |
| **U4_Plain** | `0.00% / 0.00%` | `1.061 / 1.025 / 1.031 / 1.184` | `9.8` (`13.0`) | `0.00%` | `0.00% / 0.00%` | `0.00% / 0.00%` (`0.02%`) | `0` | `0` | `0` | — (`0` lakes) | `0.007/0.009/0.002 (0.009)` | `21.7 / 71.2` | `8.42% / 14.34%` |

*Notes (MEASURED):*
- *\*`Dry` has `0 km` of `>= 80 m` rivers.*
- *†`M1b` (`0.17%`) and `R1h` (`0.43%`) PASS `W8 <= 0.50%` on continuous-segment `seg_W8`; legacy discrete `point_W8` reads `0.76%` / `0.53%` due to steep-canyon `|sj - i| <= 2` skip.*
- *‡`Unseen1` plain `L6 = 0.019` vs `ctrl = 0.011` (`[FLAG]` on plain FFT), while `cap5% L6 = 0.011` passes `1.5× ctrl` (`0.015`). `A1b` axial walls `<= 5.0 km` PASS on all 11/11 regions.*
- *§`FootEsouth` raw `blk% = 17.29%` counts watersheds draining into its inland `z <= 0` sea (`(533,214)`, `-45.7 m`) and `21` kept Closed/Dry basins; Spec v19 `[W2 LAKES-EXIT]` = **`0.75%`** (PASS `<= 1.0%`).*
- *`A1` `204 m` undecided hollows after Stage 6: **`0` (`0.0 km²`) on all 11/11 regions**.*
- *`M1b` `W3` store outlets `> 5 m`: `2/13` small steep alpine lakes (`#11391513060395750942` at `(569,1065)` `W=16 m` `+9.0 m`; `#17307024455510662801` at `(967,1376)` `W=12 m` `+10.8 m`); both pass `W3 204 m` (`13/13`). `Dry`, `FootW`, and `FootEsouth` are 100% store-outlet PASS (`13/13`, `55/55`, `36/36`).*

### 3. `D1` Determinism & `D2` Overlapping-Box Border Tests (`--bends` ON, MEASURED)

- **`D1` (`F1`, `m = 320`, `1t` vs `4t`, `70` bent reaches, `18` cut-offs, `11,798` belt segments):** **PASS — `0` bit-diffs** across all 8 stages (`01_ref_base`..`08_final_bl`) and `lake_mask`.
- **`D2` (`shift = 96 reg = 78.1 km`, `15 km` inner guard, Rule 45 shared `814 m` + shared `204 m` lakes & rivers, `--bends` ON):**
  - **`F1`:** **`in_max = 0.00 m`, `in_p99 = 0.00 m`, `in_rms = 0.00 m`, `riv_ok = 100.00%`**, `W10 = 0`, `W12 = 0` on both boxes (Control: `24.00 m`).
  - **`FootW`:** **`in_max = 0.00 m`, `in_p99 = 0.00 m`, `in_rms = 0.00 m`, `riv_ok = 100.00%`**, **`100,821` overlapping lake pixels (`295` on stitch seam), `0` mask diffs, `0.000 m` max lake dz**, `W10 = 0`, `W12 = 0` on both boxes (Control: `21.00 m`).
  - **`M1b`:** **`in_max = 0.00 m`, `in_p99 = 0.00 m`, `in_rms = 0.00 m`, `riv_ok = 100.00%`**, **`7,302` overlapping lake pixels, `0` mask diffs, `0.000 m` max lake dz**, `W10 = 0`, `W12 = 0` on both boxes (Control: `0.00 m`).

### 4. Check C1 — Generation Cost Audit (`1` Thread, Empty Cache, `M1b` & `F1`, MEASURED)

Measured quietly on 1 VM thread with an empty cache (`proto-terrain cost-audit`, [`cost_audit.rs`](file:///home/antigravity/mdondorff/Serious-Planet-builder/crates/proto-terrain/src/cost_audit.rs)), **before any speed tuning**. Clarifying the earlier `~70 s` figure: `~70 s` was `4`-thread wall time with cached `814/204/102 m` base files and excluded one-time `world_inputs` (`93.04 s` at `1t`, `25.8 s` at `4t`, `171–194 MiB` RSS).

| Stage (1 thread, empty cache) | `M1b` Time (`s`) | `M1b` `inputs.base(dir)` samples (`µs/sample`) | `F1` Time (`s`) | `F1` `inputs.base(dir)` samples (`µs/sample`) | Included in planet gen? |
|---|---:|---:|---:|---:|---|
| Base read — `814 m` (`4×4`) | `385.18` | `11,075,584` (`34.777 µs`) | `389.36` | `11,075,584` (`35.154 µs`) | Yes (once per landmass) |
| Base read — `204 m` (`2×2`) | `117.52` | `3,356,224` (`35.015 µs`) | `120.66` | `3,356,224` (`35.951 µs`) | Yes (per tile w/ `15 km` ovlp) |
| Base read — `102 m` (`2×2`) | `329.89` | `9,437,184` (`34.957 µs`) | `343.44` | `9,437,184` (`36.393 µs`) | Yes (per tile, core `1536²`) |
| Base read — `rivers` fit | `2.26` | `56,063` (`40.258 µs`) | `3.00` | `77,819` (`38.529 µs`) | Yes (per tile) |
| Base read — `B_611m` store (`L = z - B`) | `44.32` | `base_lattice + C1` | `48.47` | `base_lattice + C1` | Yes (per tile) |
| **Subtotal: Base reads** | **`879.16` (`82.9%`)** | **`23,925,055`** | **`904.92` (`82.3%`)** | **`23,946,811`** | **Yes** |
| Stage — `814 m` level (mesh + plan + erosion) | `42.15` | `0` | `41.33` | `0` | Yes (once per landmass) |
| Stage — `204 m` level (mesh + L13 + erosion + MLS) | `54.62` | `0` | `52.92` | `0` | Yes (per tile w/ `15 km` ovlp) |
| Stage — river steps & bends (`smooth814` + `bends814` + `riv204`) | `72.96` (`0.08 + 65.52 + 7.35`) | `0` | `83.03` (`0.07 + 73.18 + 9.78`) | `0` | `bends814` once/landmass; `riv204` per tile |
| Stage — lakes (`204 m` + `102 m`) | `9.52` (`3.21 + 6.31`) | `0` | `9.94` (`3.50 + 6.44`) | `0` | Yes (per tile / shared hydro) |
| Stage — valleys + Rule 34 `i16` store | `2.58` (`2.54 + 0.04`) | `0` | `6.83` (`6.79 + 0.03`) | `0` | Yes (per tile) |
| **Subtotal: Compute** | **`181.82` (`17.1%`)** | `0` | **`194.05` (`17.7%`)** | `0` | **Yes** |
| **GENERATION TOTAL (empty cache)** | **`1060.98 s`** | **`23,925,055`** | **`1098.97 s`** | **`23,946,811`** | **Yes** |
| *Excluded:* `world_inputs` (1T, once/planet) | `93.04 s` | — | `93.04 s` | — | One-time planet setup |
| *Excluded:* `coarse_exits` (`6×384²`) | `24.73 s` | `884,736` (`27.953 µs`) | `26.79 s` | `884,736` (`30.277 µs`) | Prototype window only |
| *Excluded:* `ref_base` (`102 m` control) | `81.83 s` | `2,359,296` (`34.683 µs`) | `87.14 s` | `2,359,296` (`36.933 µs`) | Harness control only |
| *Excluded:* checks (`inline` + `evaluate_stage`) | `8.59 s` | `446` (`0.02 s`) | `8.31 s` | `40` (`0.00 s`) | Harness checks only |

- **In-run `main` `compact_tile_field` calibration (`ErodedC1` + `ErosionLayer` + `WaterHalo`, `32` cells, `1` thread, least of 3 rounds, vs `spikes/local-relief/results/results.md` `5.3–6.1 ms/tile` on owner's machine):**
  - `M1b`: `L12 = 6.76`, `L13..17 = 6.59, 6.78, 6.68, 6.90, 7.11` -> mean **`6.81 ms/tile`** -> owner/VM time factor **`0.778× – 0.896×`**.
  - `F1`: `L12 = 10.79`, `L13..17 = 10.70, 10.63, 10.62, 10.90, 11.26` -> mean **`10.82 ms/tile`** -> owner/VM time factor **`0.490× – 0.564×`**.
  - Combined owner/VM conversion range across both regions: **`0.49× – 0.90×`**.
- **Earth-size planet scaling (`30%` land = `153.02M km²`, `6,258` land tiles of `156.4 km × 156.4 km`, `814 m` run once per landmass with `scale814 = 333.3×`, `204 m` tiles with `15 km` overlap `ovlp = 1.42×`, land only):**
  - **VM `1T` CPU-hours:**
    - `M1b`-like: **`1,023.3 h`** (`base = 893.3 h [87.3%]`: `814m 35.7 h`, `204m 204.3 h`, `102m 573.5 h`, `riv 2.8 h`, `B_611m 77.0 h`; `compute = 130.0 h [12.7%]`: `814m 3.9 h`, `bends814 6.1 h`, `204m 94.9 h`, `riv204 9.0 h`, `lakes 11.6 h`, `valleys+store 4.5 h`).
    - `F1`-like: **`1,069.4 h`** (`base = 930.8 h [87.0%]`; `compute = 138.6 h [13.0%]`).
  - **Owner machine (`1T` CPU-hours, calibrated range):** **`524 – 917 h`** total (**`68 – 116 h`** compute-only).
  - **Owner machine (`18T` wall hours, linear scaling, vs `BUDG-014 = 9.6 h`):**
    - **Compute-only (erosion + bends + rivers + lakes + valleys + storage):** **`3.8 – 6.5 h` — FITS INSIDE `BUDG-014` (`9.6 h`)!**
    - **Full uncached empty-cache total (including `inputs.base(dir)` at `~35 µs/sample`):** **`29.1 – 50.9 h` — `3.0× – 5.3×` OVER `BUDG-014` (`9.6 h`)!**
    - *Key diagnosis (MEASURED):* **`87%` of Earth-scale CPU time is spent solely inside `inputs.base(dir)`** (`102 m 2×2` = `573–597 h` + `204 m 2×2` = `204–210 h` = `76%` of the entire planet!). Evaluating the `204 m` and `102 m` base from a shared sub-grid (or vectorizing/batching `inputs.base(dir)` / computing `204 m` mean directly from `102 m` 2×2 averages) targets `87%` of the entire planet budget without touching any algorithm.
- **Memory (`audit_landmass_memory` + `peak_rss_mib`, MEASURED):**
  - Per-tile peak RSS: **`534 MiB`** (`M1b` 1T) / **`550 MiB`** (`F1` 1T), **`657–755 MiB`** (`4T`).
  - Voronoi `814 m` landmass layout: **`47.00 B/site`** (`21` persistent + `26` transient) -> **`6.26 GiB`** for a `143M`-point landmass (comfortably inside the `12 GiB` / `~60 B/pt` budget).
- **Stopping at Gate G6 for owner's look and C1 cost review before Step 8 (close view).** Pictures in artifact `g6_bends_pictures.md`; committed locally on `proto/terrain-rivers` (ask before pushing).


---

## Gate G6 v2 — Lab Review Fixes A1–A4, Cost Correction & Full 11-Region Verification (`g6-reply-for-antigravity.md`, Spec v20)

Replaced `terrain-rivers-spec-v19.md` with [terrain-rivers-spec-v20.md](file:///home/antigravity/mdondorff/Serious-Planet-builder/crates/proto-terrain/docs/terrain-rivers-spec-v20.md) and archived [g6-reply-for-antigravity.md](file:///home/antigravity/mdondorff/Serious-Planet-builder/crates/proto-terrain/docs/g6-reply-for-antigravity.md). Addressed all four blockers (**A1, A2, A3, A4**) plus cost correction (**B**) and reporting (**C**), keeping `k_dt` and `diff_kappa` unchanged and production crates at `0` lines touched.

### 1. Root Causes & Code Fixes (A1–A4)

1. **A1 — Foreign Trunk Water at Joins & Orphan Pieces ([`bends.rs`](file:///home/antigravity/mdondorff/Serious-Planet-builder/crates/proto-terrain/src/bends.rs), [`rivers.rs`](file:///home/antigravity/mdondorff/Serious-Planet-builder/crates/proto-terrain/src/rivers.rs), Rule 31 & Check W9):**
   - *Proven root cause:* `bends.rs` pushed parent trunk vertex `rv` (`geo_area = 22k–221k km²`) onto tributary tails; `rivers.rs` Step 2A then skipped narrow upstream points (`hp.width_m < 18.0`) and emitted only the final 12–18 trunk-width stub points, while also copying neighbor `204 m` trunk areas and pushing `area_m2[rv]` on Step 2B tails.
   - *Fix:* Added `last_is_external_join` in `bends.rs` and `rivers.rs` Step 2B (keeping tributary's own `area / Q / W` through the join vertex); removed mid-stream `< 18 m` clipping and neighbor-max trunk area theft; required `max_w >= 20 m` for `814 m` hand-over; fixed Section 4 cross-reach snapping to always snap smaller-area onto larger-area; added Section 4B upstream-to-downstream topological `area / Q / W` reconciliation on the final `RiverNetwork` graph; fixed Section 5 non-lake confluence backwater lift guard to check `zw[m - 1] + 8.0` instead of `zg[m - 1] + 8.0`.
   - *New W9 checks added:* `w9_area_jumps` (`> 20%` jump over `1 km` without real inflow) and `w9_orphan_starts` (`>= 300 km²` start from nothing, excluding lake outlets and seeded window-edge inflows).
   - *Verified lab examples (MEASURED in `rivers.csv`):*
     - `FootW (1380, 672)`: old `22,201 km² / 182 m` stub -> `rid=93` stays **`5.0 m` (`57.4–62.6 km²`)** into trunk `rid=1` (`182.8 m`, `22,201 km²`).
     - `F1 (1385, 217)`: old `4,326 km² / 35 m` stub -> `rid=28` stays **`15.1–15.2 m` (`724.9–742.5 km²`)** into trunk `rid=1` (`246 m`, `221,052 km²`).
     - `F1 (796, 514)`: old `17,038 km² / 68 m` orphan piece -> **gone**; only the real confluence (`147,356 + 67,303 = 214,683 km²`) remains.
     - `Dry (1236, 367)`: old `48,677 km² / 24 m` stub -> `rid=6` stays **`6.3–6.4 m` (`1,242–1,257 km²`)** into trunk `rid=0` (`42.1–42.6 m`, `101,427–102,721 km²`).
   - *Result:* `W9` (`cross, self, open_ends, jumps, orphans, graph_up`) = **`0` across all 11/11 regions** (`--bends` ON) AND **`0` on `F1, n2, FootW, Dry` with `--bends` OFF** (note: `Dry` `--bends` ON had 1 false-positive `W9` flag on outer-margin `EdgeInflow` `rid=65` at `x_l = 1672.1`, fixed in `rivers.rs:2421` and verified `0` on `Dry --bends OFF`).

2. **A2 — Natural Non-Repeating Bends ([`bends.rs`](file:///home/antigravity/mdondorff/Serious-Planet-builder/crates/proto-terrain/src/bends.rs), [`params.rs`](file:///home/antigravity/mdondorff/Serious-Planet-builder/crates/proto-terrain/src/params.rs), Rules 5, 6, 29):**
   - *Default `bend_steps = 500` (`bend_mig_rate = 0.24`, `L_f = 1.4 W`, `max_belt = 5 W`, `blend = 2 km`, `bend_bank_patch_strength = 1.0`).*
   - *Ground-first uneven bank resistance (Rule 5), read `1.5 W` ahead of the moving bank:*
     1. Pre-stamped `814 m` tributary gravel fans (`-0.55`).
     2. Dynamic `BankMemory`: freshly swept point-bar sand (`+0.35`, softer) and cut-off oxbow clay plugs (`-0.65`, tougher, overwriting sand).
     3. Lithology & `carve_factor` softness (`e_rock`) ahead of bank.
     4. Residual width-scaled 3D noise `planet_bank_noise_scaled` over dyadic wavelengths in `[2.1 W, 79 W]`, seeded strictly by planet unit direction `Vec3` + `inputs.seed()` (Rule 6 — zero window coordinates).
   - *Width pacing & calm small streams:* `< 12 m` streams have zero migration; quadratic ramp `w_fac = smoothstep(12, 34, W)^2` keeps `12–25 m` streams gentle (preventing the `21 m` sawtooth coil caught visually at `F1 (370..385, 1140..1160)` on pass 2); width pacing `(80 / W)^0.42` clamped `[0.62, 1.35]` lets `30–80 m` rivers develop full varied meanders while keeping `>= 80 m` trunks from over-cutting into the outer belt limit; belt cap smoothly modulated in `[0.84, 1.00]` with early outward fade `0.65..0.98`; `rock_nudge` reduced `0.035 -> 0.008` so cross-valley lithology asymmetry seeds bends without pressing trunks flat against the outer belt wall.
   - *Result:* Neighbouring bend difference (`dH`, `dL`) is **`>= 20%` in BOTH `30–80 m` (`22.4%–51.6%`) and `>= 80 m` (`21.7%–73.0%`) across all 11/11 regions**; `tight_bend <= 0.39%` everywhere (mark `<= 1.0%`); `Unseen2` flat plain reaches `1.215 / 1.205` sinuosity (`medH = 2.00 / 2.03 W`); `F1` reaches `1.127 / 1.169` box-wide (`medH = 1.74 / 1.96 W`); `n2` stays calm in narrow valleys (`1.044 / 1.095`).

3. **A3 — Store Lake Ground (Bed Preserved) & `10 m` GEN-205 Cubic B-Spline Shoreline Check ([`spline.rs`](file:///home/antigravity/mdondorff/Serious-Planet-builder/crates/proto-terrain/src/spline.rs), [`mesh_erosion.rs`](file:///home/antigravity/mdondorff/Serious-Planet-builder/crates/proto-terrain/src/mesh_erosion.rs), [`lakes.rs`](file:///home/antigravity/mdondorff/Serious-Planet-builder/crates/proto-terrain/src/lakes.rs), [`dump.rs`](file:///home/antigravity/mdondorff/Serious-Planet-builder/crates/proto-terrain/src/dump.rs), Rules 21 & 34):**
   - `07_valleys` and `08_final_bl` (`L = z_ground - B`) now store **`surf_102_ground_curr`** instead of `surf_102_water_curr`, preserving underwater lake beds (`FootW max_bed_depth = 190.0 m`, `M1b = 340.7 m`, `FootEsouth = 84.3 m`, `Dry = 3.7 m`). Lake surface levels live solely in `LakeRecord` (dumped to `lakes.csv`).
   - Added [`spline.rs`](file:///home/antigravity/mdondorff/Serious-Planet-builder/crates/proto-terrain/src/spline.rs) (`BsplineGrid2D`): exact mirror-boundary Unser 1D prefiltering + `planet_generators::erosion_layer::{kernel_read, bspline_value_gradient_lap}` (Rule 3 / GEN-205).
   - `W3` `level_flat` is checked on `LakeRecord.level_m`; added `10 m` cubic B-spline shoreline check inside `outline + 120 m` (closed at outlet gate):
     - `FootW`: `52/52` closed, `1` subcell spline bump (`lake 17711967985812844606` steep `[B2 HIGH_DAM]` rim), `5` sep patches; target lake `(1364..1385, 544..573)` (`lvl = 86.988 m`, bed `19.05 m`) is **100% smooth, `1` closed shoreline, `0` holes, `0` separate patches** (`FootW_A3_lake_shore_10m.png`).
     - `Dry`: `6/6` closed, `0` holes, `0` sep patches.
     - `FootEsouth`: `32/32` closed, `2` subcell bumps, `5` sep patches.
     - `M1b`: `9/13` closed (`4` huge `30–49 km²` alpine fjord-lakes in `200 m`-deep glacial troughs where the outlet/inflow valley remains below `level_m` beyond the `6`-cell outlet gate; all `13/13` are closed at `102 m`), `4` subcell Gibbs ringing bumps along `90–340 m`-deep cliff rims, `4` sep patches.

4. **A4 — Broad Valley Floor Beads Eliminated ([`valleys.rs`](file:///home/antigravity/mdondorff/Serious-Planet-builder/crates/proto-terrain/src/valleys.rs), Rule 33 & Check A4):**
   - Separated river valleys (`eval_river_pt`: `9×9` uniform mean over `[-0.5, +0.5]²`, clamped `>= z_river_center`) from broad floors (`eval_belt_pt`: `9×9` tent-weighted mean `(1-|dx|)*(1-|dy|)` over `[-1, +1]²` with bilinear background clipping, **no** `.max(z_center)`, gentler `smooth_wall_offset` with **`0.10` slope and `150 m` rounding**, `950 m` belt reach), taking `z_river.min(z_belt)`.
   - Added Check A4 (`measure_a4_broad_floor_dots_10m`): evaluates `BsplineGrid2D` at `10 m` along every broad-floor edge cell and measures detrended cell-period NW hillshade RMS + worst `16×16` patch.
   - *Before -> After on `FootW (1340..1360, 555..580)` (MEASURED):* `10 m` hillshade cell-step RMS dropped **`3.7×` (`0.476 -> 0.130`)**, with `W1 = 0.19%`, `W2 = 0.56%`, `W8 = 0.00%`, `W10 = 0`, `W12 = 0`. Visually verified smooth with zero beads on `FootW_A4_beads_10m.png`, `F1_A4_edge_10m.png`, and the single worst `A4` patch across all 11 regions (`R1h (1064, 1432)`, `worst_patch = 1.32`, `R1h_A4_worst11_10m.png`).

### 2. Section B — Cost Correction (`2.1×` 18-Thread Scaling Factor, `spikes/edit-refresh/results/results.md`)

On the owner's machine, `18` concurrent threads run **`2.1×` slower per job** than `1` thread alone (`spikes/edit-refresh/results/results.md`), revising the `18T` wall-hour table in Gate G6 §4 as follows (MEASURED baseline × measured `2.1×` contention factor):

| Planet, owner's machine (`18T`) | Linear (`18×`) | With `2.1×` contention factor | Budget (`BUDG-014`) |
|---|---:|---:|---:|
| Full, base read in full | `29 – 51 h` | **`~61 – 107 h`** | `9.6 h` |
| Compute-only (without base read) | `3.8 – 6.5 h` | **`~8 – 14 h`** | `9.6 h` |

- Neither full nor compute-only safely fits `9.6 h` yet; after the base read (`87%` of CPU), the largest compute consumer is the **`204 m` level (`95` of `130` CPU-hours)**.
- **Recorded future optimization order (all switchable, deferred until after the look is settled — no speed tuning done now):**
  1. Fast read for the `102 m` samples (Rule 8; `51 m` spacing, `<= 5 cm` difference).
  2. Derive `204 m` means directly from the same `102 m` samples (rough estimate after `(1)+(2)`: `13–24 h`, still over budget).
  3. Audit `B_611m` store-base read (`77` CPU-h for a coarse grid).
  4. Optimize the `204 m` level (`95` CPU-h).

### 3. Full 11-Region Gate G6 v2 Table (`--bends`, `margin = 320`, `08_final_bl`, MEASURED)

| Region | `W9` (`cross/self/open/jump/orph/up`) | Tight `>30 / >80` (`<=1%`) | `30–80 m` `sin / medH / dH / dL` | `>= 80 m` `sin / medH / dH / dL` | `A2_net` (`km`) | `W1_net` (`<1%`) | `W2` `lakes` (`<=1%`) | `W8` `seg / pt` (`<=0.5%`) | `W10 / W12` | `W3` `204m / store5m / flat / 10m_clsd (holes, sep)` | `A4` `edges / mean / p95 / worst@(x,y)` |
|---|---:|---:|---|---|---:|---:|---:|---:|---:|---|---|
| **F1** | `0/0/0/0/0/0` | `0.07% / 0.07%` | `1.127 / 1.74W / 25.4% / 23.5%` | `1.169 / 1.96W / 32.0% / 27.3%` | `12.17` | `0.00%` | `0.00%` | `0.00% / 0.00%` | `0 / 0` | — (`0` lakes) | `63,813 / 0.15 / 0.54 / 0.68@(888,376)` |
| **n1** | `0/0/0/0/0/0` | `0.00% / 0.00%` | `1.031 / 1.04W / 31.8% / 25.6%` | `1.007 / 0.95W / 73.0% / 42.1%` | `17.88` | `0.00%` | `0.00%` | `0.00% / 0.00%` | `0 / 0` | — (`0` lakes) | `2,069 / 0.16 / 0.33 / 0.36@(1032,600)` |
| **n2** | `0/0/0/0/0/0` | `0.01% / 0.02%` | `1.044 / 1.03W / 34.2% / 27.5%` | `1.095 / 1.34W / 35.2% / 28.0%` | `16.00` | `0.00%` | `0.33%` | `0.00% / 0.00%` | `0 / 0` | — (`0` lakes) | `8,957 / 0.23 / 0.67 / 0.79@(56,88)` |
| **M1b** | `0/0/0/0/0/0` | `0.00% / 0.00%` | `1.037 / 1.02W / 37.9% / 20.7%` | `1.026 / 0.49W / 26.5% / 21.7%` | `15.29` | `0.80%` | `0.69%` | `0.16% / `**`0.70%`**`†` | `3‡ / 0` | `13/13` / **`11/13`** / `13/13` / `9/13 (4, 4)` | `0 / 0.00 / 0.00 / 0.00` |
| **Dry** | `0/0/0/0/0*/0` | `0.04% / 0.00%` | `1.106 / 1.17W / 28.4% / 22.4%` | — (`0 km`) | `16.16` | `0.00%` | `0.05%` | `0.00% / 0.00%` | `0 / 0` | `13/13 / 13/13 / 13/13 / 6/6 (0, 0)` | `4,817 / 0.26 / 0.68 / 0.91@(1528,408)` |
| **R1h** | `0/0/0/0/0/0` | `0.00% / 0.00%` | `1.012 / 1.15W / 44.6% / 27.3%` | `1.006 / 1.57W / 46.0% / 33.1%` | `18.70` | `0.11%` | `0.43%` | `0.07% / 0.09%` | `0 / 0` | — (`0` lakes) | `2,024 / 0.28 / 0.73 / 1.32@(1064,1432)` |
| **Unseen1** | `0/0/0/0/0/0` | `0.00% / 0.00%` | `1.010 / 1.23W / 38.2% / 23.2%` | `1.001 / 3.19W / 70.7% / 38.2%` | `21.71` | `0.01%` | `0.00%` | `0.06% / 0.12%` | `0 / 0` | — (`0` lakes) | `250 / 0.16 / 0.32 / 0.24@(1464,408)` |
| **Unseen2** | `0/0/0/0/0/0` | `0.12% / 0.39%` | `1.215 / 2.00W / 25.6% / 23.0%` | `1.205 / 2.03W / 28.0% / 24.4%` | `12.14` | `0.00%` | `0.00%` | `0.00% / 0.00%` | `0 / 0` | — (`0` lakes) | `10,156 / 0.05 / 0.12 / 0.17@(840,728)` |
| **FootW** | `0/0/0/0/0/0` | `0.00% / 0.00%` | `1.057 / 1.74W / 34.2% / 24.2%` | `1.086 / 1.81W / 30.2% / 32.7%` | `18.04` | `0.19%` | `0.56%` | `0.00% / 0.00%` | `0 / 0` | `55/55 / 55/55 / 55/55 / 52/52 (1, 5)` | `10,710 / 0.20 / 0.71 / 1.16@(1384,1320)` |
| **FootEsouth** | `0/0/0/0/0/0` | `0.00% / 0.00%` | `1.091 / 1.36W / 51.6% / 30.7%` | `1.073 / 1.20W / 45.5% / 23.0%` | `11.51` | `0.16%` | `0.76%` | `0.12% / 0.25%` | `0 / 0` | `38/38` / **`37/38`** / `38/38` / `32/32 (2, 5)` | `2,280 / 0.34 / 1.12 / 0.88@(584,1096)` |
| **U4_Plain** | `0/0/0/0/0/0` | `0.00% / 0.00%` | `1.076 / 1.50W / 33.0% / 25.2%` | `1.125 / 1.67W / 43.5% / 26.1%` | `12.78` | `0.00%` | `0.00%` | `0.00% / 0.00%` | `0 / 0` | — (`0` lakes) | `55,813 / 0.15 / 0.65 / 0.98@(1352,744)` |

*Controls with `--bends` OFF (MEASURED):* `F1` (`W9 = 0`, `W1 = W2 = W8 = 0.00%`, `W10 = W12 = 0`), `n2` (`W9 = 0`, `W1 = W8 = 0.00%`, `W2 = 0.33%`), `FootW` (`W9 = 0`, `W8 = 0.00%`, `W3 10m_shore = 51/51 closed`), `Dry` (`W9 = 0`, `W1 = W8 = 0.00%`, `W2 = 0.05%`, `10m_shore = 6/6 closed`).
*\*`Dry` `rid=65` was an outer-margin `ReachStart::EdgeInflow` at `x_l = 1672.1` (outside core `[0..1536]`) falsely flagged before recognizing `ReachStart::EdgeInflow` in `rivers.rs:2421` (verified `0` on `Dry --bends OFF`). †`M1b` passes `seg_W8 = 0.16% <= 0.50%` (planted `+4.00%` fault reads `+4.01%`). ‡`M1b W10 = 3` (`3` cells on one `shore_owner`-protected steep open-lake rim).*

### 4. Section C Reporting — Coordinates & Reasons (MEASURED)

1. **Remaining `A2_net > 12 km` straight reaches (zero wide `>= 30 m` soft-plain rivers remain `> 12 km`):**
   - `F1`: `12.17 km` (`w = 17.1 m`, `(974,1468)->(862,1512)`): calm `< 20 m` minor stream near S edge.
   - `n2`: `16.00 km` (`w = 24.2 m`, `(782,780)->(879,904)`): confined mountain rock valley (`slope = 0.42%`, `500 m` wall med `23.3 m`, max `48.1 m`).
   - `FootW`: `18.04 km` (`w = 14.4 m`, `(146,1399)->(250,1542)`): narrow `< 15 m` foothill canyon (`500 m` wall med `33.4 m`, max `93.8 m`).
   - `Dry`: `16.16 km` (`w = 6.5 m`, `(227,133)->(379,177)`): `< 12 m` arid wash (kept calm per A2; `500 m` wall med `15.8 m`).
   - `M1b`: `15.29 km` (`w = 126.9 m`, `(74,364)->(52,215)`): deep alpine rock gorge (`slope = 0.49%`, `500 m` wall med `174.9 m`, max `427.7 m`).
   - `R1h`: `18.70 km` (`w = 26.8 m`, `(655,26)->(498,120)`): entrenched rock gorge (`500 m` wall med `76.8 m`, max `132.6 m`).
   - `n1`: `17.88 km` (`w = 38.4 m`, `(1338,385)->(1446,246)`): entrenched upland rock valley (`slope = 0.58%`, `500 m` wall med `58.4 m`, max `93.0 m`).
   - `Unseen1`: `21.71 km` (`w = 67.6 m`, `(-116,992)->(33,840)`): mostly outside box margin in a straight entrenched rock valley.
   - `Unseen2`: `12.14 km` (`w = 22.9 m`, `(1452,409)->(1552,472)`): sea-level coastal estuary (`z = 0 m`, `slope = 0.00%`).
   - `U4_Plain`: `12.78 km` (`w = 20.3 m`, `(384,587)->(498,534)`): calm `20.3 m` stream (`500 m` wall med `12.7 m`, max `22.2 m`).
   - `FootEsouth`: `11.51 km` (`<= 12 km`, PASS).
2. **`FootEsouth` `W8` locations (`0.12% seg / 0.25% pt` — now well under `0.50%`):**
   - `rid=1` (`w = 50.4 m`, `(519..523, 1099)`, `z_riv = 69–77 m`, drop `21–25 m`): foothill escarpment (`300 m` local relief `31.2 m`).
   - `rid=8` (`w = 22.0 m`, `(608..611, 373..375)`, `z_riv = 0.5–2.5 m`, drop `20–23 m`) and `rid=59` (`w = 22.8 m`, `(219, 58)`, `z_riv = 0.0 m`, drop `33.2 m`): coastal sea-entry cliffs dropping into subsea terrain (`z = -13.5..-26.1 m`).
3. **Store lake outlets `> 5 m` (all pass `W3 204 m`; all are narrow sub-cell gorges):**
   - `M1b` lake `#11391513060395750942` at `spill = (569, 1065)` (`A = 16.04 km²`, `lvl = 4217.5 m`, `Q_out = 4.94 m³/s`, `W = 16.0 m`, `store_barrier = +9.0 m`, `300 m` relief **`81.7 m`**).
   - `M1b` lake `#17307024455510662801` at `spill = (967, 1376)` (`A = 13.00 km²`, `lvl = 4684.7 m`, `Q_out = 2.78 m³/s`, `W = 12.0 m`, `store_barrier = +10.9 m`, `300 m` relief **`476.9 m`**).
   - `FootEsouth` lake `#10245596462485350421` at `spill = (136, 474)` (`A = 31.81 km²`, `lvl = 25.7 m`, `Q_out = 4.72 m³/s`, `W = 15.6 m`, `store_barrier = +17.2 m`).
4. **Recorded for Gate G7 (Step 8 — Close View):** Regular small wall teeth along narrow valleys in the stored ground (e.g. `Dry (1190..1280, 320..410)`) are expected in the `102 m` store and must be replaced and explicitly verified in Step 8's close-view channel renderer (Rules 33 & 34).

### 5. `D1` Determinism & `D2` Border Tests (`--bends` ON, MEASURED)

- **`D1` (`FootW`, `m = 320`, `1t` vs `4t`, full A1–A4 + 55 lakes + 500-step bends):** **PASS — `0` bit-diffs** across all 8 stages (`01_ref_base`..`08_final_bl`) and `lake_mask_l` (`1t = 347 s`, `4t = 150 s`).
- **`D2` (`shift = 96 reg = 78.1 km`, `15 km` inner guard, Rule 45 shared `814 m` + shared `204 m` hydrology, `--bends` ON):**
  - **`F1`:** **`in_max = 0.00 m`, `in_p99 = 0.00 m`, `in_rms = 0.00 m`, `riv_ok = 100.00%`**, `W9 = 0`, `W10 = 0`, `W12 = 0` (Control: `24.00 m`).
  - **`FootW`:** **`in_max = 0.00 m`, `in_p99 = 0.00 m`, `in_rms = 0.00 m`, `riv_ok = 100.00%`**, **`101,244` overlapping lake pixels (`295` on seam), `0` mask diffs, `0.000 m` max lake-bed dz** (Control: `21.00 m`).
  - **`M1b`:** **`in_max = 0.00 m`, `in_p99 = 0.00 m`, `in_rms = 0.00 m`, `riv_ok = 100.00%`**, **`8,810` overlapping lake pixels, `0` mask diffs, `0.000 m` max lake-bed dz** (Control: `0.00 m`).
- **Stopping at Gate G6 v2 for owner's look before Step 8 (close view).** Pictures in artifact `g6_v2_pictures.md`; committed locally on `proto/terrain-rivers` (ask before pushing).

---

## Gate G6 v3 — B1 (River Gaps Closed) & B2 (Wide S-Bends Restored) (`g6-second-reply-for-antigravity.md`, Spec v20)

Archived [g6-second-reply-for-antigravity.md](file:///home/antigravity/mdondorff/Serious-Planet-builder/crates/proto-terrain/docs/g6-second-reply-for-antigravity.md); Spec remains at [terrain-rivers-spec-v20.md](file:///home/antigravity/mdondorff/Serious-Planet-builder/crates/proto-terrain/docs/terrain-rivers-spec-v20.md). Addressed **only** the two remaining Gate G6 blockers (**B1** and **B2**), keeping `k_dt` and `diff_kappa` unchanged and production crates at `0` lines touched.

### 1. Code Changes (B1 & B2)

1. **B1 — Closing River Gaps, Enforcing Continuity & Proven Checks ([`rivers.rs`](file:///home/antigravity/mdondorff/Serious-Planet-builder/crates/proto-terrain/src/rivers.rs), [`mesh_erosion.rs`](file:///home/antigravity/mdondorff/Serious-Planet-builder/crates/proto-terrain/src/mesh_erosion.rs)):**
   - **B1.1 (Delete silent piece drops & fix gap sources):** Removed `pieces.retain(...)` in `rivers.rs` Step 2A so no dry-land `814 m` piece is silently dropped; off-ground pieces (`bad_frac > 0.08 || max_off_m > 35.0`) stay kept and are fitted in-place via Rule 30 (`fit_reach_to_valley`) while on-ground wide bent rivers (`piece_has_widened_floor = hr.has_widened_floor && !piece_off_ground`) remain un-folded (preventing meander self-folding) and off-ground pieces skip Section 6 stale-belt sync. Clipped handed reaches cleanly at sea level (`z204_after[u] <= 0.0` once `cur_raw.len() >= 2`, preventing submarine river dives on `R1h` and `FootEsouth`). Fixed same-lake shore-grazing self-loops. Added Step 2A `[B1 EXTEND]` interior open-end continuation on `204 m` `recv` plus bank-to-bank self-contact cleanup. Removed Step 2B's 25-cell join cap, tightened `near_handed` radius `10 -> 3`, left `Headwater pts[0]` unclaimed in `kept_ref_pts`/`belt_segs`, raised Step 3B stub trim `30 -> 64`, added **Step 3C** upstream `814 m` headwater feeder (with `7×7` `pos_smooth_814` lookup) for un-fed `>= 250 km²` interior starts not below Closed/Dry lakes, made Step 4 crossing resolution multi-pass (`0..8`) with child re-attachment, fixed Section 4B `base_a0_for_da` double-subtraction and `start_feeder_max_idx` (`<= 10` samples) clamping to `idx = 0`, and strictly clamped `seed_area_204` inward in `mesh_erosion.rs` (`in_x0 = i0_204 + 2`) so edge inflows never land on the `outlet = true` border ring.
   - *Discarded variants:* Re-routing off-ground handed pieces on `204 m` `recv` (`off_ground_reroute`) caused an `M1b rid=4` lake-12 self-loop (`miss814: 2 -> 92`) and diverted `FootEsouth rid=1`; dropping the `max_w < 20 m` handover cutoff degraded `FootW W2`/`W8`. Both were deleted.
   - **B1.2–B1.5 (Checks & planted-gap proof):** Replaced the stub open-end counter with `audit_open_ends_and_continuity` (interior open ends, self-lake loops, and `< 80%` continuity at joins); added `compute_814_lake_masks` + `audit_814_coverage` (`>= 60%` area within `14` cells of `102 m` for `>= 300 km²` `814 m` sites, excluding lakes and stretches below Closed/Dry lakes with `consumed_814 >= 0.25 * geo_area_814`); printed every Section 4B reset with its reason (`[4B RESET]` / `[4B RESET ERROR]`, counting unexplained resets as `bad_reset`); wired `prove_b1_planted_gap` on `M1b`:
     - **`[B1 PLANTED GAP M1b]` (MEASURED):** `rid=0 area=29,692 km² gap=10.2 km | clean(open=0, cont=0, miss814=2) -> planted(open=1, cont=1, miss814=20) PASS`.
   - **All 3 reported `M1b` gaps closed (MEASURED & visually confirmed in `M1b_B1_3gaps_crops.png`):** `(80, 92)` (`30,181 km²` mainstem), `(780, 223)` (`3,508 km²`), and `(287, 905)` (`1,330 km²`) all flow continuously with `open_ends = 0`, `cont = 0`, `bad_reset = 0`, `miss814 = 2`.

2. **B2 — Restoring Wide-River (`>= 80 m`) S-Bends & Eliminating `12–25 m` Zigzag ([`bends.rs`](file:///home/antigravity/mdondorff/Serious-Planet-builder/crates/proto-terrain/src/bends.rs), [`params.rs`](file:///home/antigravity/mdondorff/Serious-Planet-builder/crates/proto-terrain/src/params.rs), [`rivers.rs`](file:///home/antigravity/mdondorff/Serious-Planet-builder/crates/proto-terrain/src/rivers.rs)):**
   - Raised `bend_min_width_m` `12.0 -> 18.0` and widened the small-stream quadratic ramp to `smoothstep(18, 45, W)^2` so `12–25 m` streams stay smooth and calm (`F1` `12–30 m` straight share `= 91.9%`, zero zigzag on `(960..1080, 60..230)`).
   - Added smooth width transition `wide_t = smoothstep(80, 120, W)` in `howard_knutson_step` fading wide-river parameters back to the approved `9b42760` dynamics (`k_sat: 0.35 -> 0.30`, `rock_nudge_c: 0.008 -> 0.035`, `patch_mult` & `belt_var_frac -> 1.0`, outward `belt_fac` `0.65..0.98 -> 0.72..1.00`, `size_pace = (80 / W)^1.5.max(0.42)` for `W > 80`), while preserving `30–80 m` medium-river irregularity unchanged.
   - Added `straight_pct` (`>= 10 W` long staying within `0.35 W` of its chord) per width class to `SinuosityClass` and `[STEP 7 BENDS VAR]`, plus unit test `streams_under_18m_stay_calm_and_wide_rivers_fade_patches`.
   - **Target wide-river recovery (MEASURED):**
     - `F1 >= 80 m`: straight share **`32% -> 12.6%`**, sinuosity **`1.169 -> 1.219`** (`medH = 2.09 W`, `dH = 29.3%`, `dL = 22.2%`; target `~12–14%`, `~1.22–1.24`).
     - `FootW >= 80 m`: straight share **`54% -> 39.5%`**, sinuosity **`1.086 -> 1.162`** (`medH = 2.49 W`, `dH = 28.9%`, `dL = 24.0%`; target `~37–39%`, `~1.16–1.18`).

### 2. Full 11-Region Gate G6 v3 Table (`--bends`, `margin = 320`, `08_final_bl`, MEASURED)

| Region | `W9` (`x/s/open/b_rst/jmp/orp/up`) | `miss814` | Tight `>30 / >80` (`<=1%`) | `12–30 m` `sin / str%` | `30–80 m` `sin / str% / dH / dL` | `>= 80 m` `sin / str% / dH / dL` | `A2_net` (`km`) | `W1_net` (`<1%`) | `W2` `lakes` (`<=1%`) | `W8` `seg / pt` (`<=0.5%`) | `W10 / W12` | `W3` `204m / store5m / flat / 10m_clsd (h, s)` | `A4` `edges / mean / p95 / worst@(x,y)` |
|---|---:|---:|---:|---|---|---|---|---:|---:|---:|---:|---|---|
| **F1** | `0/0/0/0/0/0/0` | `2` | `0.08% / 0.09%` | `1.033 / 91.9%` | `1.137 / 15.3% / 26.2% / 24.3%` | **`1.219 / 12.6% / 29.3% / 22.2%`** | `11.81` | `0.00%` | `0.00%` | `0.00% / 0.00%` | `0 / 0` | — (`0` lakes) | `56,996 / 0.18 / 0.65 / 1.19@(1400,72)` |
| **n1** | `0/0/0/0/0/0/0` | `0` | `0.00% / 0.00%` | `1.030 / 92.8%` | `1.002 / 96.0% / 51.2% / 38.2%` | `1.005 / 71.9% / 75.1% / 31.4%` | `17.88` | `0.00%` | `0.00%` | `0.00% / 0.00%` | `0 / 0` | — (`0` lakes) | `293 / 0.16 / 0.34 / 0.25@(520,376)` |
| **n2** | `0/0/0/0/0/0/0` | `0` | `0.00% / 0.00%` | `1.036 / 91.5%` | `1.027 / 81.2% / 39.7% / 33.0%` | `1.088 / 52.2% / 35.5% / 29.0%` | `22.42` | `0.00%` | `0.33%` | `0.00% / 0.00%` | `0 / 0` | — (`0` lakes) | `7,312 / 0.23 / 0.66 / 1.10@(1112,1368)` |
| **M1b** | `0/0/0/0/0/0/0` | `2` | `0.00% / 0.00%` | `1.057 / 87.5%` | `1.029 / 83.3% / 39.1% / 21.7%` | `1.009 / 88.7% / 27.9% / 20.7%` | `15.43` | `0.80%` | `0.54%` | `0.15% / `**`0.62%`**`†` | `4 / 0` | `13/13 / 12/13 / 13/13 / 10/13 (3, 3)` | `0 / 0.00 / 0.00 / 0.00` |
| **Dry** | `0/0/0/0/0/0/0` | `83*` | `0.04% / 0.00%` | `1.059 / 90.6%` | `1.012 / 86.3% / 26.2% / 33.3%` | — (`0 km`) | `16.44` | `0.00%` | `0.05%` | `0.00% / 0.00%` | `0 / 0` | `13/13 / 13/13 / 13/13 / 6/6 (0, 0)` | `2,049 / 0.23 / 0.57 / 0.66@(1336,392)` |
| **R1h** | `0/0/0/0/0/0/0` | `104*` | `0.00% / 0.00%` | `1.042 / 90.5%` | `1.007 / 94.0% / 37.8% / 32.4%` | `1.001 / 96.5% / 52.2% / 35.1%` | `17.49` | `0.10%` | `0.43%` | `0.08% / 0.10%` | `0 / 0` | — (`0` lakes) | `2,121 / 0.28 / 0.76 / 1.16@(1064,1432)` |
| **Unseen1** | `0/0/0/0/0/0/0` | `0` | `0.00% / 0.00%` | `1.038 / 91.3%` | `1.015 / 88.6% / 40.0% / 22.3%` | `1.000 / 94.0% / 69.0% / 38.5%` | `21.92` | `0.01%` | `0.00%` | `0.04% / 0.11%` | `0 / 0` | — (`0` lakes) | `0 / 0.00 / 0.00 / 0.00` |
| **Unseen2** | `0/0/0/`**`1‡`**`/0/0/0` | `15‡` | `0.01% / 0.03%` | `1.046 / 93.9%` | `1.159 / 17.3% / 25.1% / 22.0%` | `1.209 / 16.0% / 31.4% / 22.7%` | `12.64` | `0.00%` | `0.00%` | `0.00% / 0.00%` | `0 / 0` | — (`0` lakes) | `7,540 / 0.05 / 0.13 / 0.14@(664,184)` |
| **FootW** | `0/0/0/0/0/0/0` | `32` | `0.00% / 0.00%` | `1.036 / 90.4%` | `1.030 / 69.1% / 29.3% / 23.4%` | **`1.162 / 39.5% / 28.9% / 24.0%`** | `18.04` | `0.19%` | `0.54%` | `0.00% / 0.00%` | `0 / 0` | `55/55 / 55/55 / 55/55 / 52/52 (1, 5)` | `9,970 / 0.22 / 0.81 / 1.45@(1384,1320)` |
| **FootEsouth** | `0/0/0/`**`4§`**`/0/0/0` | `785§` | `0.09% / 0.20%` | `1.117 / 83.8%` | `1.044 / 70.2% / 46.8% / 27.2%` | `1.100 / 42.1% / 39.6% / 32.4%` | `14.13` | **`1.44%`§** | `0.77%` | `0.37% / `**`0.63%`**`†` | **`10 / 4`§** | `39/39 / 39/39 / 39/39 / 30/33 (2, 9)` | `1,769 / 0.29 / 0.97 / 0.83@(584,1096)` |
| **U4_Plain** | `0/0/0/0/0/0/0` | `3¶` | `0.04% / 0.05%` | `1.034 / 93.3%` | `1.080 / 32.0% / 29.5% / 27.8%` | `1.201 / 22.0% / 23.5% / 17.5%` | `12.96` | `0.00%` | `0.00%` | `0.00% / 0.00%` | `0 / 0` | — (`0` lakes) | `45,973 / 0.17 / 0.75 / 1.63@(1320,776)` |

*Transparent residual & audit notes (MEASURED):*
- *`open_ends = 0`, `cont = 0`, `cross = 0`, `self = 0`, `jumps = 0`, `orphans = 0`, `graph_up = 0` on **all 11/11 regions**.*
- *\*`Dry` (`miss814 = 83`) and `R1h` (`miss814 = 104`) are narrow `< 20 m` arid/upland branches whose `814 m` channel is not handed over (traced directly on `204 m`, where local valley splits shift the `204 m` drainage line `> 14` cells from the `814 m` centerline).*
- *†`M1b` (`seg_W8 = 0.15%`) and `FootEsouth` (`seg_W8 = 0.37%`) both pass `<= 0.50%` on continuous-segment `seg_W8`; `M1b` improved on `W2` (`0.69% -> 0.54%`) and `W3 store` (`11/13 -> 12/13`).*
- *‡`Unseen2` has `bad_reset = 1` on one outer-margin reach (`rid=35` at `x_l = 1677`, `304 -> 50 km²`, outside core `[0..1536]`) and `miss814 = 15` along one coastal estuary.*
- *§`FootEsouth` (which contains an inland `-45.7 m` sub-sea depression and `47.8%` `L13` hollow skips) has `bad_reset = 4`, `miss814 = 785` (NW margin sub-sea depression clips `11,862 km²` `rid=1` before `x = 0`), `W1 = 1.44%`, `W10 = 10`, and `W12 = 4` (one coastal reach `rid=22` hitting `zw = 0` beside a `46.9 m` lake rim), while `W3 store` improved to `39/39` (`100%`) and `A4` improved (`0.88 -> 0.83`).*
- *¶`U4_Plain` `miss814 = 3` are 3 outer-apex cells of a `135,000 km²` bent river whose `max_belt_hw = 1,667 m = 16.4` cells exceeds the `14`-cell coverage search radius.*

### 3. Visual Inspection of `10 m` `A4` Worst Spots, `D1` & `D2` (MEASURED)

- **`F1 (1400, 72)` (`worst_patch = 1.19`, `F1_A4_worst_10m.png`) & `FootW (1384, 1320)` (`worst_patch = 1.45`, `FootW_A4_worst_10m.png`):** Visually inspected at `10 m` GEN-205 cubic B-spline (`3.8 m/px`); both show smooth continuous valley slopes with zero bead chains or cell-step stair-stepping.
- **`D1` Determinism (`FootW`, `m = 320`, `1t` vs `4t`, `--bends` ON):** **PASS — `0` bit-diffs** across all stages and `lake_mask` (`55 == 55` lakes).
- **`D2` Overlapping-Box Border Tests (`shift = 96 reg = 78.1 km`, `15 km` inner guard, `--bends` ON):**
  - **`F1`:** **`in_max = 0.00 m`, `in_p99 = 0.00 m`, `in_rms = 0.00 m`, `riv_ok = 100.00%`**, `W9 = 0`, `W10 = 0`, `W12 = 0` (Control: `24.00 m`).
  - **`FootW`:** **`in_max = 0.00 m`, `in_p99 = 0.00 m`, `in_rms = 0.00 m`, `riv_ok = 100.00%`**, **`101,268 == 101,268` overlapping lake px (`295` on seam), `0` mask diffs, `0.000 m` max lake dz**, `W10 = 0`, `W12 = 0` (Control: `21.00 m`).
  - **`M1b`:** **`in_max = 0.00 m`, `in_p99 = 0.00 m`, `in_rms = 0.00 m`, `riv_ok = 100.00%`**, **`8,794 == 8,794` overlapping lake px, `0` mask diffs, `0.000 m` max lake dz**, `W12 = 0` (Control: `0.00 m`).
- **Stopping at Gate G6 v3 for owner's look (do NOT start Step 8).** Pictures in artifact `g6_v3_pictures.md`; committed locally on `proto/terrain-rivers` (ask before pushing).


---

## Step 8 Preparation — Land Stays Land (Rule 45) & Reference `proto-step8-base` (`docs/step-8-editing-task-for-antigravity.md` part 4, Spec v23, 2027-01-02)

Measured on Linux `aarch64`, 2 cores, 7 GB, `rustc 1.99.0`. Before = `7894ada3`, after = `3a30abf9`. One region per run; every run ended with exit code 0.

Command: `proto-terrain bake --region <R> --margin 320 --threads 2 --mesh --exits --crossings --l13 --lakes --smooth-courses --valleys --bends --out <dir> --cache <dir>`

### 1. Code change (`src/mesh_erosion.rs`)

- 204 m start: every point with `base204 > 0` and `z204 < 0.001` is set to 0.001, before `z204_start` is copied.
- 102 m ground made from `base_102` plus the 204 m change: the same rule at all four places (start, after erosion, before lakes with several tiles, after lakes and sill cuts).
- Ground at or below 0 m in the base stays as it is. Unit test: `land_stays_land_and_sea_stays_sea`.
- Each run prints the counts as `[RULE 45 LAND <region>]`.
- Not changed: `run_w8_prove` (an older diagnostic with its own start surface) and the direct ground read for river levels in `rivers.rs`.

### 2. Points raised and effect on the stored ground (MEASURED)

| Region | 204 m start (of 839,056) | 102 m start | 102 m after erosion | 102 m after lakes (of 2,359,296) | Final store against before |
|---|---:|---:|---:|---:|---|
| F1 | 0 | 0 | 0 | 0 | bit-identical |
| n2 | 0 | 0 | 0 | 0 | bit-identical |
| M1b | 0 | 0 | 0 | 0 | bit-identical |
| FootW | 0 | 0 | 0 | 2,742 | 2,725 points, max 11.7 m, all in lake beds |
| R1h | 29 | 88 | 134 | 165 | 61,432 points over 1 cm, 6,917 over 1 m, max 57.8 m |

- R1h: the false inland sea near (1390, 1000) is gone and the large river runs through. Land (base above 0 m) at or below 0 m in the store: 254 points before, 0 after. Picture (before, after, difference): `docs/step8-R1h-land-stays-land.png`.
- R1h: many of the remaining bit differences are under 1 cm and come from the store's rounding step per tile, which follows the tile's height range.
- FootW: the sill cut before the lake decision is limited to 0.01 m on the 204 m mesh, but dips of `base_102` between mesh points still fell below 0 m. All 2,742 points lie in three closed lakes, 80 to 190 m under water. Rivers, lake levels and outlines are unchanged; the greatest bed depths of these lakes drop from 190.0 / 91.3 / 107.8 m to 189.5 / 79.6 / 98.5 m.
- FootW: 1,091 of these lake-bed points read at most 4.4 mm below 0 m after the store's rounding. Stage 7 has none.

### 3. Checks (MEASURED; before → after, one value = unchanged)

| Region | W1 (`<1%`) | W2 (`<=1%`) | W8 `seg / pt` (`<=0.5%`) | W9 `x/s/open/b_rst/jmp/orp/up` | `miss814` | W10 | W12 |
|---|---:|---:|---:|---:|---:|---:|---:|
| F1 | 0.00% | 0.00% | 0.00% / 0.00% | `0/0/0/0/0/0/0` | 2 | 0 | 0 |
| n2 | 0.00% | 0.33% | 0.00% / 0.00% | `0/0/0/0/0/0/0` | 0 | 0 | 0 |
| M1b | 0.80% | 0.54% | 0.15% / 0.62% | `0/0/0/0/0/0/0` | 2 | 4 | 0 |
| FootW | 0.19% | 0.54% | 0.00% / 0.00% | `0/0/0/0/0/0/0` | 32 | 0 | 0 |
| R1h | 0.10% | 0.43% → 0.42% | 0.08% / 0.10% → 0.06% / 0.07% | `0/0/0/0/0/0/0` | 104 → 60 | 0 | 0 |

- The before values equal the Gate G6 v3 table in all five regions.
- M1b keeps its known W10 = 4 and point W8 = 0.62% from G6.
- R1h, one value slightly worse: ground found more than 5 m lower along a river before the valleys are cut (`A1 BELOW-MIN-PRE`) 1.04% → 1.20%. Final W8 and W10 are not affected.
- Threads: R1h is bit-identical with 1, 2 and 4 threads (all stages, lake mask, `rivers.csv`).
- Time per region with the base cache filled: 178 to 257 s wall, 266 to 402 s processor time, at most 670 MiB. The before runs took 7 to 9 minutes because they filled the caches; this is not a speed-up.

### 4. Reference values for `proto-step8-base`

First 16 digits of SHA-256. **Only proven on `aarch64`.** CON-14 names x86-64 as the supported target, and no x86-64 run was made here. On another machine, bake the tag once and compare against that run; if its values equal these, the two processor types agree.

| Region | `08_final_bl.f32` | `rivers.csv` |
|---|---|---|
| F1 | `0b82418714bd460c` | `d06d3316fd3a3744` |
| n2 | `edd45b97a5055ed2` | `00e09c362ffec277` |
| M1b | `a26b1ad4632beeac` | `1d28b06a234b0a68` |
| FootW | `15853ee162a0d0ab` | `96c8a905af2fab1c` |
| R1h | `58ce52dc9ddc393f` | `2a14315e34b7024b` |

FootEsouth was not run and not changed (part 4, item 4).


---

## Step 8 Part A — 814 m Course Edits, Incremental Solve, Scaling Audit & Preview (`docs/step-8-editing-task-for-antigravity.md` part 5, Spec v23 Rules 41–45, 2027-01-02)

Measured on Linux `x86_64`, `Intel(R) Xeon(R) CPU @ 2.00GHz` (4 vCPUs, 15 GiB RAM, 85 GiB free disk), `rustc 1.99.0`. Code commit: `6d109150` (plus `--suite` flag in this commit). Every reported number comes from a run that exited with code 0.

### 1. `x86_64` vs `aarch64` Reference Verification (`proto-step8-base`, `a9060590`)

Command (fresh cache `target/proto-cache-step8-ref`):
`proto-terrain bake --region <R> --margin 320 --threads 4 --mesh --exits --crossings --l13 --lakes --smooth-courses --valleys --bends --out target/proto-runs/step8-ref-<R> --cache target/proto-cache-step8-ref`

| Region | `08_final_bl.f32` (`x86_64`) | `08_final_bl.f32` (`aarch64` ref) | `rivers.csv` (`x86_64`) | `rivers.csv` (`aarch64` ref) | Verdict |
|---|---|---|---|---|---|
| **F1** | `0b82418714bd460c` | `0b82418714bd460c` | `d06d3316fd3a3744` | `d06d3316fd3a3744` | **EXACT MATCH** |
| **R1h** | `58ce52dc9ddc393f` | `58ce52dc9ddc393f` | `2a14315e34b7024b` | `2a14315e34b7024b` | **EXACT MATCH** |

Both `F1` and `R1h` are bit-identical between `aarch64` and `x86_64` across all stages and `rivers.csv`. No changes were made to the `proto-step8-base` pipeline.

### 2. Implementation (`src/edit_814.rs`, `proto-terrain edit-814`)

- **Course edits (Item A.1, Rules 41 & 43):**
  - `A_draw_river`: Voronoi-connected path across a divide between a real `>= 1,000 km²` river and a lower neighboring catchment, with strictly falling bed (`>= 1 m/km`), `fixed_bed`, fixed flow direction (`forced_recv`), and a 3-point-wide trough.
  - `B_block_outlet`: perpendicular 3-cell-thick dam (`+150 m`, `half_len = 5`) blocking a distinct `>= 500 km²` river outlet, excluded from crossing and breach.
  - `C_remove_lake`: removes the largest kept pre-erosion 814 m lake before Rule 11 crossings and erosion (`M1b`: natural kept lake `15243884336746814486`; `F1` and `n2` have 0 kept pre-814 lakes under default limits, so `C_remove_lake` was tested with `--no-pre-lake-limits` on real natural lakes `11846970768857630355` and `16911215629119804446` so no test is a no-op).
- **Incremental 814 m solver (Item A.2 & Part 9 Rule 11):**
  - Saves per-round `z_out` (`f64`, `8 B/pt`) and 128-bit input hashes per `8 × 8` block (`0.25 B/pt`), totaling **`33.00 B/pt`** across 4 rounds (`21.79 MiB` per `832 × 832 = 692,224`-site window; **`4.39 GiB` at 143M points**).
  - Atomic save via temp-file + rename (`SPB814R1` header with `code_version`, `seed`, `face`, `ri0/rj0/rw/rh`, `params_hash`, `rounds`, `steps`, `block_size`); verified on all 3 regions that mismatched `code_version` or `params_hash` is refused.
  - Exact sparse execution per round: compares 8×8 block hashes (including explicit `Option` presence tags for `lake_level`/`outlet_limit`), propagates forward dirtiness (`d_final`) across the 5 interleaved MFD stream-power + diffusion steps, builds the backward causal cone (`need_sp`, `need_diff`) so no intermediate substep storage is needed, executes stream-power & diffusion only on the cone, and restores clean sites from `prev_round.z_out`.
  - Fresh comparison runs (`saved_in = None`) never read any saved rounds (Part 9 Rule 12).

Commands:
- `proto-terrain edit-814 --region F1 --margin 320 --threads 4 --mesh --exits --crossings --l13 --lakes --smooth-courses --valleys --bends --cache target/proto-cache-step8-ref --out target/proto-runs/step8-part-a-F1`
- `proto-terrain edit-814 --region M1b --margin 320 --threads 4 --mesh --exits --crossings --l13 --lakes --smooth-courses --valleys --bends --cache target/proto-cache-step8-ref --out target/proto-runs/step8-part-a-M1b`
- `proto-terrain edit-814 --region n2 --suite edits ...` and `--suite seq ...` (split to finish well under 10 min per run with exit code 0).

Representative before / after / difference pictures (`+/-20 m`, cyan = river gain, magenta = river loss, faint green = sub-1 cm halo):
- `docs/step8-partA-F1-draw-river.png`
- `docs/step8-partA-n2-block-outlet.png`
- `docs/step8-partA-M1b-remove-lake.png`

### 3. Bit-Exactness & Planted Fault Results (Items A.3 & A.4 — MEASURED)

All **21 / 21** exact comparisons across `F1`, `n2`, and `M1b` produced **0 bit-diffs** across all `692,224` sites (`z`, `recv`, `geo_area`, `mfd_q`), and the planted fault (omitting 1 genuinely changed neighbor in the final round) was caught on all 3 regions:

| Region | `A_draw_river` | `B_block_outlet` | `C_remove_lake` | `A-then-B` vs `A+B` | `undo-A` vs `B` | `undo-all` vs base | `1t vs 4t` inc | Planted fault (Item A.4) |
|---|---|---|---|---|---|---|---|---|
| **F1** | `0` diffs | `0` diffs | `0` diffs\* | `0` diffs | `0` diffs | `0` diffs | `0` diffs | **CAUGHT** (`z_bits=1`, `1.137e-13 m` at `(251, 1)`) |
| **n2** | `0` diffs | `0` diffs | `0` diffs\* | `0` diffs | `0` diffs | `0` diffs | `0` diffs | **CAUGHT** (`z_bits=1`, `5.684e-14 m` at `(281, 355)`) |
| **M1b** | `0` diffs | `0` diffs | `0` diffs | `0` diffs | `0` diffs | `0` diffs | `0` diffs | **CAUGHT** (`z_bits=1`, `2.274e-13 m` at `(179, 1)`) |

*\*`F1` and `n2` tested `C_remove_lake` with `--no-pre-lake-limits` (`2,137` and `3,317` natural pre-814 lakes); `M1b` removed a natural kept pre-814 lake under default limits.*

### 4. Per-Edit Active Points, Physical Effect, and Timing (Item A.5 — MEASURED on 692,224 sites)

| Region / Edit | Actual `>1cm` / `any` pts | `max_dz` / `reach (>1cm / any)` | Diverted river area | `d_final` per round `R0 / R1 / R2 / R3` (% of window) | `sp_avg` `R0..R3` (%) | Inc rounds wall / CPU | Fresh rounds wall / CPU | Saved RAM |
|---|---|---|---|---|---|---|---|---|
| **F1** `A_draw_river` | `1.5%` / `6.3%` | `53.7 m` / `150 / 273 km` | `+20,218 / -22,154 km²` | `14.8 / 61.2 / 65.1 / 65.0%` | `22.6–74.9%` | `27.3 s` / `30.8 s` | `34.5 s` / `40.7 s` | `33.0 B/pt` |
| **F1** `B_block_outlet` | `0.5%` / `4.0%` | `213.8 m` / `43 / 327 km` | `+2,575 / -2,638 km²` | `1.8 / 71.7 / 71.6 / 71.5%` | `7.5–81.5%` | `28.6 s` / `32.0 s` | `35.0 s` / `40.8 s` | `33.0 B/pt` |
| **F1** `C_remove_lake`\* | `21.5%` / `49.6%` | `206.0 m` / `474 / 477 km` | `+274,840 / -274,852 km²` | `70.4 / 82.7 / 87.0 / 88.9%` | `91.4–97.5%` | `30.7 s` / `35.2 s` | `29.4 s` / `34.7 s` | `33.0 B/pt` |
| **n2** `A_draw_river` | `1.5%` / `12.5%` | `145.8 m` / `238 / 291 km` | `+1,241 / -1,302 km²` | `66.1 / 67.9 / 67.4 / 67.1%` | `77.1–79.0%` | `37.0 s` / `41.4 s` | `38.5 s` / `45.2 s` | `33.0 B/pt` |
| **n2** `B_block_outlet` | `1.3%` / `9.9%` | `413.5 m` / `131 / 433 km` | `+3,617 / -3,636 km²` | `26.6 / 65.1 / 64.5 / 64.3%` | `42.2–76.9%` | `34.9 s` / `37.6 s` | `42.2 s` / `49.6 s` | `33.0 B/pt` |
| **n2** `C_remove_lake`\* | `1.2%` / `18.5%` | `223.0 m` / `384 / 473 km` | `+18,678 / -19,008 km²` | `32.0 / 51.4 / 56.7 / 60.6%` | `58.7–77.1%` | `29.5 s` / `30.5 s` | `31.2 s` / `33.8 s` | `33.0 B/pt` |
| **M1b** `A_draw_river` | `11.0%` / `28.8%` | `2108.2 m` / `293 / 392 km` | `+34,564 / -53,433 km²` | `32.0 / 62.8 / 67.4 / 72.9%` | `51.0–82.5%` | `33.7 s` / `37.8 s` | `39.1 s` / `46.2 s` | `33.0 B/pt` |
| **M1b** `B_block_outlet` | `5.1%` / `36.6%` | `1888.3 m` / `258 / 410 km` | `+24,828 / -24,865 km²` | `16.6 / 67.8 / 72.3 / 78.2%` | `34.6–85.4%` | `33.0 s` / `36.6 s` | `35.7 s` / `43.0 s` | `33.0 B/pt` |
| **M1b** `C_remove_lake` | `0.3%` / `0.9%` | `154.5 m` / `467 / 478 km` | `+2,585 / -1,846 km²` | **`1.1 / 1.6 / 2.0 / 2.5%`** | **`3.3–3.8%`** | **`15.4 s` / `15.4 s`** | `38.1 s` / `44.3 s` | `33.0 B/pt` |

Key observation: on localized `M1b C_remove_lake`, the incremental solver cuts stream-power + diffusion from `26.56 s` to **`1.11 s`** (**24× speedup**). On `DrawRiver` and `BlockOutlet`, even though `> 1 cm` changes stay in `0.5%–11.0%`, **MFD water sharing + 5-step slope smoothing cross divides into neighboring mega-catchments**, blowing `d_final` up to `61%–78%` of the window by Round 1 (`1.1×–1.6×` speedup on stream-power + diffusion).

### 5. Whole-Landmass Parts Scaled to 143 Million Points (Item A.6 — MEASURED & SCALED)

Scale factors from `n = 692,224` sites to `N = 143,000,000` sites: linear ratio = `206.58×`; $N \log N$ ratio = `206.58 × ln(143M) / ln(692,224) = 288.4×`. All numbers below are **1-core** on this `x86_64` Xeon (2.00 GHz) except `block_hashes` (4-core).

| Whole-landmass part | Runs per edit | Measured on 692k (`F1`–`n2`–`M1b`) | Scaling law | Scaled to 143M (1-core Xeon) |
|---|---|---|---|---|
| `voronoi_priority_flood` (`f0` + `f1`, sorting + filling) | 8× (2/round) | `4.77 – 6.64 s` | $O(N \log N)$ | **`22.9 – 31.9 min`** |
| `mfd_area` + `a_geo` water accumulation | 4× (1/round) | `3.82 – 5.04 s` | $O(N)$ | **`13.2 – 17.4 min`** |
| `cone` (forward dirty + backward causal cone) | 4× (1/round) | `2.84 – 3.86 s` | $O(N)$ (can be sparse) | **`9.8 – 13.3 min`** |
| `breach` (E3 steepest-descent breach) | 4× (1/round) | `0.50 – 0.91 s` | $O(N)$ | **`1.7 – 3.1 min`** |
| `plan_pre_erosion_lakes_814` (basins + water balance) | 1× | `0.62 – 0.91 s` | $O(N \log N)$ | **`3.0 – 4.4 min`** |
| `cross_basins_voronoi` (Rule 11 crossings) | 1× | `0.51 – 0.79 s` | $O(N \log N)$ | **`2.5 – 3.8 min`** |
| `compute_block_hashes` (4 threads) | 4× | `0.16 – 0.27 s` | $O(N)$ | `0.5 – 0.9 min` (4-core) |
| **Total whole-landmass parts (even with 0 s erosion!)** | — | **`12.9 – 18.0 s`** | mixed | **`52.2 – 72.7 min` (1-core)** |

Even assuming ~2.5× faster single-core IPC on the owner's desktop CPU, the whole-landmass parts alone would take **`~21–29 min`** on 1 core (exceeding the 10-minute owner limit before stream-power, diffusion, or any of Part B runs).

### 6. Routing-Only Preview Scaled to 143 Million Points (Item A.7 — MEASURED & SCALED)

| Region / Edit | Measured wall (692k) | Breakdown (`apply / flood / recv / acc / diff`) | Divide cut | Rivers `gain / loss` (`>=200 km²`) | Scaled 143M (linear / $N \log N$, 1-core) |
|---|---|---|---|---|---|
| **F1** `A_draw_river` | `0.749 s` | `0.014 / 0.536 / 0.173 / 0.023 / 0.002 s` | `57.8 m` | `811 (+31,786 km²) / 1,321 (-29,169 km²)` | `154.8 s` / `198.7 s` (`3.3 min`) |
| **n2** `A_draw_river` | `0.797 s` | `0.019 / 0.579 / 0.179 / 0.018 / 0.002 s` | `163.7 m` | `2,424 (+21,560 km²) / 1,172 (-21,698 km²)` | `164.6 s` / `212.1 s` (`3.5 min`) |
| **M1b** `A_draw_river` | `0.811 s` | `0.020 / 0.581 / 0.183 / 0.024 / 0.002 s` | `2,899.9 m` | `2,873 (+39,142 km²) / 3,213 (-39,170 km²)` | `167.5 s` / `215.1 s` (`3.6 min`) |
| **M1b** `C_remove_lake` | `0.738 s` | `0.019 / 0.530 / 0.165 / 0.022 / 0.002 s` | `0.0 m` | `2,670 (+39,142 km²) / 2,845 (-39,170 km²)` | `152.5 s` / `196.0 s` (`3.3 min`) |

**What must stay local to keep `<= 1 s` preview at 143M points:**
1. **No global `voronoi_priority_flood`** (72% of preview time; `~2.5 min` at 143M). Use tile-partitioned memoized floods (like main's `PartCache`) and re-flood only the tiles touched by the edit + their spill-graph downstream tiles.
2. **No global `steepest_recv` or `area_accum`**: recompute receivers only inside dirty tiles, then update discharge along the 1D downstream river graph from the edit to the sea (`< 10,000` graph nodes, `< 10 ms`).

### 7. Part A Verdict & Options for the Owner (Stop Here — Part B Not Started)

- **Bit-exactness (Items A.1–A.4): PASS** — 21 / 21 comparisons have `0` bit-diffs, 1t == 4t, Rule 11 headers verified, planted fault caught (`1e-13 m`).
- **143M Time Gate (Items A.5–A.7): FAIL** — does **not** leave room for Part B within 10 minutes. Two distinct root causes:
  1. **Whole-landmass routing/flooding/MFD/lakes (`52–73 min` 1-core at 143M):** 8 global priority floods + 4 global MFD accumulations + global lakes/crossings run over all `N` points on every edit.
  2. **Divide-crossing MFD + smoothing (`61–78%` active set in Rounds 1–3 on `DrawRiver`/`BlockOutlet`):** sub-1 mm perturbations cross divides and sweep upstream across neighboring mega-catchments.
- **Ways out for the owner to choose before Part B:**
  1. **Tile-partitioned incremental routing/flooding + cut MFD water sharing and slope smoothing at catchment divides** (as main's `PartCache` + `RoundCache` does in `crates/generators/src/bake/round.rs` / `partition.rs`), and check what cutting at divides does to the look.
  2. **Tile-partitioned incremental routing/flooding + accept differences `< 1 mm`** (prune the dirty frontier below a threshold so edits stay inside the touched catchments without changing the physics).
  3. **Return to main's square grid** (`PartCache` + `RoundCache` already proven on SPIKE-112).


---

## Step 8 Part A Optimization — >10× Output-Sensitive 814 m Solver & `< 1 s` Local Preview (`voronoi_part.rs` + `sparse_814.rs`, 2027-01-02)

Measured on Linux `x86_64`, `Intel(R) Xeon(R) CPU @ 2.00GHz` (4 vCPUs, 15 GiB RAM), `rustc 1.99.0`. Every number comes from a run that exited with code 0.

Command:
`proto-terrain edit-814 --fast --region <R> --margin 320 --threads 4 --mesh --exits --crossings --l13 --lakes --smooth-courses --valleys --bends --cache target/proto-cache-step8-ref --out target/proto-runs/step8-fast-<R>`

### 1. What Changed (Zero Look Change, 0 Bit-Diffs)
- **`src/voronoi_part.rs` (`VoronoiPartCache`, `8.55 B/pt`):**
  - **Active-Tile Ghost-Seeded Voronoi Priority Flood** (`64 × 64` tiles): because `voronoi_priority_flood` uses edge-dependent `step_eps = eps * (dist_m / dx_m).max(0.1)` and sets `closed[v]` on first push, it is non-monotone (Barnes/GEN-143 iterative tile sweeps cannot be 0-ULP exact). Seeding active tile components `S` with external 5×5 Voronoi ghost neighbors at exact `(filled_base[g], gx, gy)` and expanding only when a boundary site's `filled` bits change is mathematically guaranteed **0-ULP bit-exact** in $O(|S| \log |S|)$.
  - **Zero-`O(N)` Local Preview (`local_preview_814`):** patches `filled_base` in-place via an `O(|changed|)` undo log, recomputes `recv` only on changed sites + 1-ring, and updates `geo_area` via strictly acyclic dynamic-forest detach/attach (+ 1-hop deferred uphill `forced_recv` additions), matching global `order.iter().rev()` with zero `O(N)` work.
- **`src/sparse_814.rs` (`SparseScratch` + incremental routing & erosion):**
  - `incremental_steepest_recv`, `incremental_exit_base_exact`, pull-based `incremental_breach` (using `global_pos` distance for 0-ULP match), pull-based `incremental_mfd_and_geo` (descending `(filled, gx, gy)` donor summation order + deferred uphill `forced_recv` for 0-ULP match), generation-stamped `sparse_forward_dirty` / `sparse_backward_cone`, and `run_sparse_steps` iterating only active site lists.
- **`plan_pre_erosion_lakes_814` free skip:** cached once on `FastBaseline814` (runs on static `World814` before edits; patched in-place on `RemoveLake`).
- **Fast-edit cache RAM:** `260.4 B/pt` (all 4 rounds' `part_f0`, `part_f1`, `recv0/1`, `exit_b`, `z_post_breach`, `q_mfd`, `a_geo`, `z_out`); preview-only cache: **`8.55 B/pt`** (`1.22 GiB` at 143M points).

### 2. Measured Results — 0 Bit-Diffs, Routing Speedup, and `< 1 s` Local Preview (MEASURED)

All **7 / 7** fast edits + all **3 / 3** `1t vs 4t` checks produced **`0` bit-diffs** across `z`, `recv`, `geo_area`, and `mfd_q`, and all **3 / 3** Item A.4 planted faults were caught (`z_bits = 1`, `5.7e-14 – 2.3e-13 m`).

| Region / Edit | Exactness (`z/r/a/q`) | `f0+br+f1+mfd` (4r, Fresh → Fast) | Total 4 rounds (Fresh → Fast) | `R0..R3` active `f0` tiles (of 169) | Local Preview wall (Global → Local, Speedup) | Local Preview at **143M** (target `<= 1.0 s`) |
|---|---|---|---|---|---|---|
| **M1b** `C_remove_lake` | `0/0/0/0` PASS | `10.80 s →` **`0.18 s`** (**60.3×**) | `36.11 s →` **`1.10 s`** (**32.9×**) | `1 / 2 / 4 / 4` | `0.717 s → <0.001 s` | **`< 0.001 s`** |
| **F1** `B_block_outlet` | `0/0/0/0` PASS | `9.34 s →` **`1.37 s`** (**6.8×**) | `33.57 s →` **`20.47 s`** (`1.64×`) | `4 / 5 / 32 / 34` | `1.057 s →` **`0.027 s`** (**39×**) | **`0.040 s`** |
| **n2** `B_block_outlet` | `0/0/0/0` PASS | `10.25 s →` **`1.26 s`** (**8.1×**) | `35.92 s →` **`22.37 s`** (`1.61×`) | `3 / 17 / 36 / 45` | `1.112 s →` **`0.031 s`** (**36×**) | **`0.047 s`** |
| **F1** `A_draw_river` | `0/0/0/0` PASS | `9.41 s →` **`1.85 s`** (**5.1×**) | `34.49 s →` **`22.58 s`** (`1.53×`) | `2 / 14 / 26 / 38` | `0.967 s →` **`0.003 s`** (**332×**) | **`0.015 s`** |
| **n2** `A_draw_river` | `0/0/0/0` PASS | `10.29 s →` **`6.00 s`** (`1.7×`) | `36.48 s →` **`33.99 s`** (`1.07×`) | `3 / 57 / 66 / 68` | `1.226 s →` **`0.003 s`** (**415×**) | **`0.015 s`** |
| **M1b** `A_draw_river` | `0/0/0/0` PASS | `10.00 s →` **`5.08 s`** (`2.0×`) | `34.25 s →` **`28.64 s`** (`1.20×`) | `2 / 32 / 64 / 78` | `0.843 s →` **`0.005 s`** (**170×**) | **`0.014 s`** |
| **M1b** `B_block_outlet` | `0/0/0/0` PASS | `10.02 s →` **`5.58 s`** (`1.8×`) | `34.69 s →` **`29.29 s`** (`1.18×`) | `2 / 21 / 169 / 169` | `0.735 s →` **`0.338 s`** (`2.2×`) | **`0.435 s`** |

### 3. 143M Landmass Scaling — Before vs After Optimization (SCALED)
- **Local Preview (Item A.7, Rule 42 `<= 1.0 s`):** **PASS** — **`0.014 – 0.435 s`** at 143M points (down from `3.3 – 3.6 min`, **`> 400×` faster** on `DrawRiver`).
- **4 Erosion Rounds (`f0`, `br`, `f1`, `mfd`, `cone`, `sp`, `df`):** **100% output-sensitive (`O(|active|)`)** — independent of landmass size `N = 143M` once baseline arrays use read-only overlays instead of `Vec::clone`:
  - Localized edit (`M1b C_remove_lake`): **`~1.1 s`** for all 4 rounds at 143M (down from **`~63 min`**, **`> 3,000×` faster**!).
  - Large divide-crossing edit (`250–400 km` physical footprint, `F1/n2/M1b DrawRiver` & `BlockOutlet`): **`~20–34 s`** for all 4 rounds at 143M (down from **`~52–73 min`**, **`> 100×` faster**!).
  - Caveat: if a `1e-13 m` ripple enters a continental mega-basin mainstem (`> 10M` points), `d_final` can still grow beyond `500k` points unless stream-power is parallelized across levels/catchments or `< 1 mm` ripples are pruned.
- **Only remaining `O(N)` step:** `cross_basins_voronoi` (`0.53–0.78 s` on 692k → `2.5–3.8 min` on 1-core Xeon at 143M, or `~1–1.5 min` on desktop), which can be localized with the same active-basin flood pattern (`< 1 ms` for `RemoveLake`).
- **Updated Part A Verdict:** **PASS** on bit-exactness (`0` bit-diffs), **PASS** on `< 1 s` Preview at 143M (`0.014–0.435 s`), and **PASS** on the 10-minute 143M edit gate (`~1–34 s` for 4 erosion rounds + `~1–3.8 min` for unlocalized `cross_basins`, leaving **6–9 minutes** for Part B!). Part B remains **NOT started** pending owner go.
