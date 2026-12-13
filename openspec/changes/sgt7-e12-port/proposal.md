## Why
- S-GroundTex-6 promoted three ground-texture prototypes into the port (`docs/archive/S-GroundTex-6/E1-record.md`, `E2-record.md`, `E3-record.md`; owner 2026-12-12 and 2026-12-13):
  1. **E1 (M2 cost levers):** `E5Frag` stored 8 per-plane axes and spilled 80 B per thread to local memory at 168 registers (`BUILD-093`), and every fragment ran `sm_drivers` and `sm_mean` even on tiles where one material holds >= 99.5 % everywhere.
  2. **E2 (height blend at S1's cut):** linear blends between the two largest texture sets washed transitions; height blending using `albedo_height.a` through M2 (`k = 0.5`, `d = 0.05`) sharpens the rock/grass transition while fading out with M2's distance fade.
  3. **E3 (far vegetation tone):** `MaterialLit` applied `gs.diffuse` (the blended normals' length, already < 1 at mip 0 and shorter at far mips) to both direct and ambient light, darkening far ground so blue aerial perspective dominated.
- Separately, Earth preset v4 (`WDEF-021`, `SCHEMA_VERSION = 4`) left a shallow-water dead zone between 0.25 m and 1.0 m liquid depth (falling back to brown soil), mismatched sand/grass precipitation break-up amplitudes (`k = 100` vs `150`), and a `forest` surface-type rule that scaled `grass` (id 4) instead of `forest` (id 10) (`docs/parking.md`, owner D1 of S-GroundTex-7).
- Batching E1-E3's port with Earth preset v5 lands all look changes under a single `TEST-235` owner `/bless`.

## What Changes
- **REND-091 (spill fix, height blend, `far_g` normaliser):**
  - `E5Frag` stores tangent-projected `pu` instead of `tvx[4]`/`tvy[4]`; vertical taps rebuild their plane axes (`e5_vaxes`) from `pe`, `pn`, `pu` (0 B local memory at <= 168 registers).
  - Each set's height (`albedo_height.a`) rides M2's taps, planes and fades (`E5Sample.h`, faded to manifest `mean_height` at far); `ground_sets` samples both active sets and height-blends their weights at S1's cut (`e = w + 0.5 (h - mean_h)`, `b = w max(e - max(e) + 0.05, 0)`, rescaled to `wa + wb`).
  - `MaterialTable` adds `set_aux2: array<vec4<f32>, 8>` holding `(mean_height, far_g, 0, 0)` from pack manifest v2 (replacing load-time BC decode and per-pixel last-mip fetch). `e5_far` uses `far_g` directly; `ground_sets` computes `gnorm = w0 + wa * far_g[first] + wb * far_g[second]`; direct light takes `gs.diffuse / max(gs.gnorm, 1e-3)` and ambient light (plus albedo view) takes no diffuse factor (`1.0`).
- **REND-094 & REND-092 (per-tile one-material flag):**
  - The CPU plan bounds the 11 drivers conservatively over every drawn tile (spherical-cone slope bound over fine & parent normals and tile directions, height, climate with lapse, driver & channel blocks, fine-channel atlas cells when present, sea level, full break-up `[0, 1]`; lake nodes and previewed nodes left unflagged) and evaluates GEN-221 in interval arithmetic.
  - When one material's lower bound is `>= 1 - 0.005`, the plan sets `NODE_ONE_MATERIAL_BIT` (bit 29) and the 6-bit material slot in bits 16..21 of `tile_refs[node].w`. Flagged nodes skip `sm_drivers` and `sm_mean` in `material_lit`.
- **BUILD-092 (pack manifest v2):**
  - `pack.toml` increments `version = 2` and stores per-set `mean_height` (mip-0 displacement mean in `[0, 1]`) and `far_g` (1x1 last-mip normal length `L` in `(0, 1]`). `GroundPack::load` reads them directly and refuses other versions naming `cargo xtask pack-assets`. The committed CI pack `tests/assets/ground-pack/` is repacked to version 2.
- **WDEF-002 & WDEF-021 (`SCHEMA_VERSION` 4 -> 5, Earth preset v5):**
  - Increment `SCHEMA_VERSION` from 4 to 5 with a tested `v4 -> v5` migration (`write_earth_v4`) writing version 4's preset into table-less v4 bodies so old files mean what they meant (`CON-10`).
  - Earth preset v5 overlaps `shore` (`height_m [-2.0, -1.5, 1.5, 3.0]` k=1, `liquid_depth_m [-inf, -inf, 0.0, 1.0]`) and `seabed` (`liquid_depth_m [0.0, 1.0, inf, inf]`) across 0.0-1.0 m liquid depth, sets `sand` precipitation break-up `k = 150`, and updates the `forest` surface-type rule to scale `forest` (id 10) by 2.
  - Rewrite `crates/app/data/m9r2.world.toml` to `schema_version = 5` (no table) so the bundled editor world uses preset v5 without changing its definition or base hashes.
- **TEST-238 & TEST-239 (verification):**
  - CPU interval unit tests and CPU fuzz test (0 violations `>= 0.005` on flagged nodes); Tier-C flag-on vs flag-off parity at 13 poses (`0 px > 2/255`).
  - `REND-083 (c)` rock/grass luminance transition `<= 1 m`, `REND-087` rock-grass mix drift `<= 2 %` (1 km, 30 deg), LOD 6.5-8 no-pop still pair, M2/material oracles (`TEST-226`, `TEST-232`), pack v2 tests (`TEST-231`), and v4->v5 migration tests.

## Expected golden changes:
- lit_material_pad_eye1p8m: E2 height blend at S1's cut + E3 `far_g` direct-light diffuse normaliser and ambient without diffuse factor + E2 Earth preset v5 (TEST-235; single owner `/bless`)
- lit_material_flank_30m: E2 height blend at S1's cut + E3 `far_g` direct-light diffuse normaliser and ambient without diffuse factor + E2 Earth preset v5 (TEST-235; single owner `/bless`)
- lit_material_shore_60m: E2 shallow-water overlap (shore/seabed 0.0-1.0 m closes the brown soil band) + E2 height blend + E3 `far_g` normaliser (TEST-235; single owner `/bless`)
- lit_material_site_3km: E3 `far_g` direct-light diffuse normaliser and ambient without diffuse factor + E2 height blend + E2 Earth preset v5 (TEST-235; single owner `/bless`)

## Impact
- `crates/world-def` (schema 5, `earth_v4`, preset v5, `v4 -> v5` migration, `v5_single_planet.toml`), `crates/app/data/m9r2.world.toml`
- `xtask/src/packassets.rs`, `tests/assets/ground-pack/` (pack manifest v2)
- `crates/frame` (`surface_material.rs` `set_aux2` & `NODE_ONE_MATERIAL_BIT`, `one_material.rs` CPU interval bounds)
- `crates/render` (`groundpack.rs`, `m2.wgsl`, `material.rs`, `terrain.rs`, `atmosphere.rs`, `reference.rs`, `ground_probe.rs`, tests)
- `crates/app` (`matplan.rs`, `litperf.rs`, `window.rs`, parity/fuzz/no-pop tests)
- `openspec/specs/` (renderer, build-tooling, world-definition, testing)
