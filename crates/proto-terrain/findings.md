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
- **Gate G0 PASS.** Proceed to **Step 2 (Base fix, Gate G1)**: replace the 611 m `base_lattice` read inside the prototype with the cached fine 102 m `inputs.base` (and area-averaged 814 m cells feeding unchanged `K5` + unchanged `K7`), storing `L = final - stored_611m_base` (`B3`), and verify whether the base fix survives `K5`, `K7`, `0.25 m` quantization, and `e3p`.
