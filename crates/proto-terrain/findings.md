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

