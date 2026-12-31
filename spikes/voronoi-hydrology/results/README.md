# Study Package: VORONOI (`study-voronoi`)

Voronoi erosion mesh, soft river primer, and canonical `GEN-189` river graph study for **Serious Planet Builder** against `main` commit `47350b782ef16a9d5b0ab7d388983de766600206`.

## Archive Layout (< 25 MB per zip)
- `study-voronoi.zip` (`~7.8 MB`): `study-voronoi.md`, `README.md`, `MANIFEST.md`, `MISSING.md`, `repo.patch`, `regions.json`, `code/`, `results/tables/`, `results/face2_continent/`, and `images/`.
- `study-voronoi-data-1.zip` (`16.7 MB`): `study-voronoi/results/r1h_alpine/` metadata and baseline `f32` rasters.
- `study-voronoi-data-2.zip` (`18.5 MB`): `study-voronoi/results/r1h_alpine/` solution rasters/CSV + `study-voronoi/results/f2_m3b_t59_45/` metadata and baseline rasters.
- `study-voronoi-data-3.zip` (`18.1 MB`): `study-voronoi/results/f2_m3b_t59_45/` solution rasters and `GEN-189` river CSV.

Unpack all four archives into the same directory to restore the full `study-voronoi/` tree.

## Tool & Package Versions
- **OS / Hardware used for measurements:** Ubuntu 24.04 Linux, 4 vCPU Intel Xeon @ `2.00 GHz`, `15 GiB` RAM.
- **Rust toolchain:** `rustc 1.100.0 (0ef1bc386 2026-11-09)`, `cargo 1.100.0 (3acc79c0c 2026-11-05)` (workspace MSRV `1.89`, edition `2021`).
- **Base repository:** `Serious-Planet-builder` at `main` `47350b782ef16a9d5b0ab7d388983de766600206` (`repo.patch` is empty: zero tracked files modified).
- **Workspace crates (`crates/cache/Cargo.toml`):** `planet-core`, `planet-world-def`, `planet-generators`, `planet-cache`, `planet-streaming` (`0.0.0`), `libm = 0.2.16`, `png = 0.18.1`, `blake3 = 1.8.7`, `lz4_flex = 0.14.0`, `brotli = 8.0.4`, `toml = 1.1.8`.
- **Standalone checker (`code/standalone_check/`):** zero external dependencies (pure Rust `std`).

## Configuration Setting
All repo-integrated study binaries use a single environment variable:
- `HYDRO_DATA_DIR` (defaults to `./hydro_out`): directory for intermediate region caches, rendered panels, and JSON outputs. No hardcoded user or machine paths remain in `code/`.

## Build Commands

### 1. Standalone Verification & Invariant Checker (No Repo Required)
From inside the unpacked `study-voronoi/` directory:
```bash
cargo build --release --manifest-path code/standalone_check/Cargo.toml
```

### 2. Full Repo-Integrated Study Examples (Requires `Serious-Planet-builder` at `47350b78`)
Copy `code/crates/cache/examples/*` into `<REPO>/crates/cache/examples/`, then build all 5 examples in one command:
```bash
cargo build --release -p planet-cache --example hydro_lab --example hydro_proto --example hydro_c2 --example hydro_rg --example hydro_promote
```

## Commands Per Results Table (with Expected Runtime & RAM)

| Results Table (`results/tables/`) | Command (run inside `<REPO>` after copying `code/crates/cache/examples/*`) | Expected Time (4 threads) | Peak RAM |
|---|---|---|---|
| `r1h_alpine_custom_metrics.csv` (baseline `hydro_lab`) | `cargo run --release -p planet-cache --example hydro_lab -- --out ./hydro_out/renders --cache ./hydro_out/cache --threads 4` | ~85 s (incl. cache build) | ~1.2 GB |
| `r1h_alpine_custom_metrics.csv` (Cycle 1 `B0`/`P1`–`P3`) | `cargo run --release -p planet-cache --example hydro_proto -- --out ./hydro_out/renders --cache ./hydro_out/cache/r1h_alpine --threads 4` | ~135 s | ~1.5 GB |
| `r1h_alpine_custom_metrics.csv` (Cycle 2 `C2a`–`C2d`) | `cargo run --release -p planet-cache --example hydro_c2 -- --out ./hydro_out/renders --cache ./hydro_out/cache/r1h_alpine --threads 4` | ~95 s | ~1.8 GB |
| `face2_continent_edit_modes.csv` (`M0`–`M3b`) | `HYDRO_DATA_DIR=./hydro_out cargo run --release -p planet-cache --example hydro_rg` | ~15 s | ~0.6 GB |
| `f2_m3b_t59_45_custom_metrics.csv` & `face2_basin_budget_24cases.csv` | `HYDRO_DATA_DIR=./hydro_out cargo run --release -p planet-cache --example hydro_promote` | ~155 s | ~2.2 GB |
| Re-export raw Part B `.f32` / `.rivers.csv` / `meta.json` | `HYDRO_DATA_DIR=./hydro_out cargo run --release -p planet-cache --example hydro_promote -- --export ./study_export` | ~165 s | ~2.2 GB |
| `standard_metrics_m1_m8.csv` | Compiled directly from the logged outputs of the five commands above; unmeasured cells (`M1`, `M2`, `M5` baseline, `M6`, `M7`) are marked `not measured`. | — | — |

## Check 1: Unpack, Build, and Run Verification (Real Output)

Unpacked all four archives (`study-voronoi.zip`, `study-voronoi-data-1.zip`, `study-voronoi-data-2.zip`, `study-voronoi-data-3.zip`) into a fresh empty folder `/tmp/verify_voronoi_unpack` and executed:

```bash
cargo build --release --manifest-path /tmp/verify_voronoi_unpack/study-voronoi/code/standalone_check/Cargo.toml
/tmp/verify_voronoi_unpack/study-voronoi/code/standalone_check/target/release/voronoi-study-check /tmp/verify_voronoi_unpack/study-voronoi
```

Real output (exit code `0`):
```text
   Compiling voronoi-study-check v0.1.0 (/tmp/verify_voronoi_unpack/study-voronoi/code/standalone_check)
    Finished `release` profile [optimized] target(s) in 1.23s
[invariants] PASS CON-14 (1T == 4T bit-exact across 2304 sites) & CON-30 (1152 shared seam cells, 0-ULP exact)
[tables] Found 5 CSV tables in results/tables/:
  - f2_m3b_t59_45_custom_metrics.csv     :   7 data rows
  - face2_basin_budget_24cases.csv       :  24 data rows
  - face2_continent_edit_modes.csv       :   5 data rows
  - r1h_alpine_custom_metrics.csv        :  16 data rows
  - standard_metrics_m1_m8.csv           :  18 data rows
  [data:f2_m3b_t59_45] solution_voro_2l.rivers.csv        :   50952 vertices,  5507 rivers, bed_rise>5m=0
  [data:f2_m3b_t59_45] solution_voro_2l.k5.f32            :  200704 f32 samples (non-finite=0)
  [data:f2_m3b_t59_45] solution_voro_2l_e3p.height.f32    : 2359296 f32 samples (non-finite=0)
  [data:f2_m3b_t59_45] baseline_prod_m3b.k5.f32           :  200704 f32 samples (non-finite=0)
  [data:f2_m3b_t59_45] baseline_prod_m3b_e3p.height.f32   : 2359296 f32 samples (non-finite=0)
  [data:f2_m3b_t59_45] solution_voro_2l_subcell.height.f32 : 2359296 f32 samples (non-finite=0)
[region:f2_m3b_t59_45] OK (5 f32 rasters, 1 rivers.csv files)
  [data:face2_continent] m3b_scoped.rivers.csv              :    5821 vertices,   228 rivers, bed_rise>5m=0
  [data:face2_continent] m0_baseline.k5.f32                 :  262144 f32 samples (non-finite=0)
  [data:face2_continent] m2_naive.k5.f32                    :  262144 f32 samples (non-finite=0)
  [data:face2_continent] m3a_soft.rivers.csv                :    5805 vertices,   240 rivers, bed_rise>5m=0
  [data:face2_continent] m3a_soft.k5.f32                    :  262144 f32 samples (non-finite=0)
  [data:face2_continent] m3b_scoped.k5.f32                  :  262144 f32 samples (non-finite=0)
  [data:face2_continent] m0_baseline.rivers.csv             :    5808 vertices,   240 rivers, bed_rise>5m=0
  [data:face2_continent] m1_post_k5.k5.f32                  :  262144 f32 samples (non-finite=0)
[region:face2_continent] OK (5 f32 rasters, 3 rivers.csv files)
  [data:r1h_alpine] solution_c2c_voro2l.height.f32     : 2359296 f32 samples (non-finite=0)
  [data:r1h_alpine] solution_c2c_voro2l.k5.f32         :  200704 f32 samples (non-finite=0)
  [data:r1h_alpine] baseline_b0_e3p.height.f32         : 2359296 f32 samples (non-finite=0)
  [data:r1h_alpine] baseline_b0.k5.f32                 :  200704 f32 samples (non-finite=0)
  [data:r1h_alpine] solution_c2c_voro2l.rivers.csv     :   46299 vertices,  5348 rivers, bed_rise>5m=0
  [data:r1h_alpine] baseline_b0_k7.height.f32          : 2359296 f32 samples (non-finite=0)
[region:r1h_alpine] OK (5 f32 rasters, 1 rivers.csv files)
[audit] PASS: study-voronoi package verified cleanly.
```
