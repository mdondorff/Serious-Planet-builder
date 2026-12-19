# Design: Band-Limited Local Relief, Morph Rule, and Cutover (`S-Erosion-10` E2)

## 1. Smooth Octave Fade & Single-Pass Parent Band (`GEN-236`)
At tile level `L`, cell count `cells`, and body radius `R`, canonical vertex spacing is:
$$s(L, \text{cells}, R) = \frac{R \cdot \frac{\pi}{2}}{2^L \cdot \text{cells}}$$
(identical to `LodParams::sample_spacing`). For any relief term with characteristic scale $\lambda$ (metres), the smooth C1 band-limit weight is:
$$w(\lambda, s) = \begin{cases} 0 & \lambda \le 2s \\ t^2(3 - 2t),\; t = \frac{\lambda - 2s}{2s} & 2s < \lambda < 4s \\ 1 & \lambda \ge 4s \end{cases}$$

- **Noise octaves & gully octaves:** $\lambda = t.\text{cell\_m}$. Because octaves are ordered coarse-to-fine, once $w(\lambda, s) = 0$ all remaining finer octaves are skipped.
- **Domain warp:** evaluated once whenever at least one octave or gully of that recipe has $w(\lambda, s) > 0$, using the identical warped coordinate `q` for both child (`s`) and parent (`2s`) accumulators so no second noise pass occurs.
- **Stamp recipes:** $\lambda_{\text{stamp}} = 0.5 \cdot \text{cell\_m}$ (56 m for rock `cell_m = 112`, 48 m for meadow `cell_m = 96`: skipped at $L \le 13$, smoothly faded at $L = 14$, full exact value at $L \ge 15$).
- **Coarse early-out:** when every term of every recipe has $w(\lambda, s) = 0$ (e.g. $L \le 13$ on Earth with `recipes-r2`), `ErosionField` skips `relief_point`, `relief_point_drivers`, `relief_lattice_on_face`, `relief_nearest_bowl`, and `LocalRelief::relief` completely, returning `(h_pre, h_pre)`.
- **Single-pass parent band (`2s`):** since $2s > s$ and $w$ is monotone non-increasing in $s$, $0 \le w(\lambda, 2s) \le w(\lambda, s) \le 1$. Each active noise octave `(v, dv)`, gully wave `g`, and stamp evaluation `x` is computed once and accumulated into both child (`w_c`, `slope_c`) and parent (`w_p`, `slope_p`) accumulators. Because $2 \cdot s(L) = s(L - 1)$ is exact in IEEE-754 `f64` (exponent shift only), the child's parent partial sum executes the exact same operations in the exact same order as the parent tile's own evaluation — bit-identical across every vertex, coast, lake, rim, bowl, cube edge, and corner.
- **Shore fade invariance:** `band = max(SHORE_BAND_MIN_M, SHORE_BAND_FACTOR * rel.a_neg)` uses the unfiltered point bound `rel.a_neg` (identical at every level), so `s_sea`, `s_lake`, and the safety net are shared once per vertex by child and parent, and `h_pre` is an exact fixed point of the safety net when `r_parent == 0.0`.
- **Fine-level exactness:** when every term of every recipe has $w(\lambda, s) = 1$, the evaluation matches `height(dir)` bit for bit (no extra scaling multiply when $w = 1$).

## 2. Compact Tile Slot & Parent-Band Morph (`GEN-025`, `LOD-015`)
Previously, an even vertex `(2a, 2b)` at morph `m = 1` stayed at `own_h`, which would step against a coarser parent tile whenever `h(L) != h(L - 1)`.

- **Unfiltered `h_origin` (`LOD-009` invariant):** `TerrainPlan` computes every node's `origin` as `centre * (radius_m + field.height(centre))` from unfiltered `field.heights_threaded` (`crates/frame/src/terrain.rs:246`). Therefore `compact_tile_field` keeps `h_origin = field.height(centre)` (unfiltered) for `CompactTile::origin` and the nine `ctrl` points, while computing tile-relative heights `hr_own = h_own - h_origin` and `hr_parent = h_parent - h_origin` from the filtered own (`s`) and parent (`2s`) heights. This guarantees zero radial offset between `TerrainPlan` and `CompactTile`.
- Extend the compact slot (`MESH_VERSION = 13`, `GEN-025`) with `parent_heights`: `(cells / 2 + 1)^2` `u32` quantized height step counts immediately after `parent_words` (`PARENT_HEIGHT_WORD = PARENT_WORD + (cells / 2 + 1)^2`), quantized in the tile's own `(hr_min, hr_step)` range expanded to cover `min/max(hr_own, hr_parent)` so neither own nor parent heights clamp.
- Slot stride becomes `1,100 + 8 (cells + 1)^2 + 8 (cells / 2 + 1)^2` bytes (`4,060 B` at cells 16, `12,124 B` at cells 32, `43,612 B` at cells 64; +1,156 B / +10.5 % at 32 cells).
- In `COMPACT_VERTEX` (`crates/render/src/compact.rs`) and its CPU mirror `CompactTile::shade_vertex` (`crates/generators/src/compact.rs`), `cplace(i, j)` reads `parent_rel_height(i, j)` from `PARENT_HEIGHT_WORD`:
  - even vertex `(2a, 2b)`: `coarse = cplace(i, j)` (morphs directly to parent vertex height);
  - odd vertices: `coarse` is the midpoint of the two adjacent even `cplace` positions/heights (lies exactly on the parent triangle's edge/diagonal).
- `parent_words` (parent octahedral normals at `m = 1`) are computed from the parent-band heights (`2s`: already obtained in the single pass for all interior even points, plus the 1-cell border ring of the parent quadrant at `2s`).
- For non-band-limited fields, render-floor tiles (`L == COMPACT_MIN_LEVEL`), and fine levels where own == parent, `parent_heights` equals the even `texels` height words bit for bit, leaving non-recipe renders unchanged.

## 3. Deviation Bound & Conservative CPU Callers (`GEN-237`, `LOD-016`)
- **Deviation bound:** for recipe $i$ at spacing $s$:
  - Noise recipe: let $k_0$ be the first octave with $w_o < 1$; for `damping == 0` or $o = k_0$, factor is $(1 - w_o)$, and for `damping > 0` and $o > k_0$, factor is `1.0` (proven sound under arbitrary slope-vector damping differences). Add gully omitted bound $A_g \cdot \text{inv\_gully\_norm} \sum_j (1 - w_j) a_j$.
  - Stamp recipe: $(1 - w_{\text{stamp}}(s)) \cdot \max(\text{neg}_i, \text{pos}_i)$ with tile cap `sw2_min` (`1.0` interior, `0.5` edge, `1/3` corner).
  - Tile bound: $\max_i \text{dev}_i(s)$ (since $\sum s_i \le 1$, $r_i, F, f \in [0, 1]$, and the safety net is 1-Lipschitz). Zero at fine levels where all weights are 1 and on non-band-limited fields.
- **`GEN-203` cap bounds:** unchanged and automatically conservative because every relief term's proven range contains 0 (`ADR 0144` point 4).
- **CPU callers (`cpu-callers.md`):**
  - `CompactTile::deviation_bound_m: f64` (serialized in `meshpack` `PAYLOAD_VERSION = 5` beside `relief_m`).
  - `CompactTile::min_height_m()` takes the minimum across own and `parent_heights` vertices; `CompactTile::conservative_min_height_m()` subtracts `deviation_bound_m + height_error_bound_m()` (outward in `f32`) for `WaterBook::set_min_height` (`crates/app/src/worldfield.rs`).
  - `TileDriverRanges::from_compact_tile` includes `parent_heights` and widens `height_m` by `±deviation_bound_m` (widening lapsed `temp_c` automatically).
  - `cache-verify` (`crates/cache/src/tiles.rs`) uses `generate_tile_field` which calls `field.tile_heights_filtered`, staying deterministic and self-consistent under the new keys.
  - `globalperf` (`crates/app/src/globalperf.rs`) step diagnostic records the new band-limited baseline once.
  - `LOD-016` Tier-A source-guard test verifies no CPU field system outside the audited allowlist reads `CompactTile` or `TileData` vertex heights.

## 4. Keys & Versioning
- `LOCAL_RELIEF_BAND_LIMIT_VERSION: u32 = 1` (folded into `HeightField::band_limit_version()` when local relief is active; `0` otherwise so non-recipe worlds keep their height keys).
- `cache_key_field` includes `band_limit_version` when non-zero, and persistent `crates/cache/src/key.rs` (`height_key` / `field_inputs`, which does not read `inputs_hash()`) folds non-zero `band_limit_version` via an explicit output parameter (`PARAM_BAND_LIMIT = 21`). `MESH_VERSION = 13` (`PARAM_MESH_VERSION`) and `PAYLOAD_VERSION = 5` re-key all mesh/meshpack records.
- `determinism_manifest` includes the band-limit and relief versions and re-blessed hashes.
- When syncing/archiving `GEN-025` (`MESH_VERSION = 13`, `12,124 B` at 32 cells), also refresh the slot-size references in `GEN-019`, `STRM-006`, and `REND-016` (matching commit `844258ca` for v12).

## 5. Timing Harness (`E2-2`) & Cutover (`E2-3`)
- `E2-2`: `cargo xtask` subcommand (`cargo xtask relief-timing` or `perf relief-timing`, std-only delegating to a release `planet` example/subcommand under the exclusive heavy lock) timing compact tile generation at levels 12–17 and 14–17 separately, 1T and 20T, minimum of 3 interleaved rounds, main vs `recipes-r2` noise and stamps (reporting meadow noise vs stamps for D2), run ONLY in an owner-confirmed quiet window.
- `E2-3`: add the default `[relief]` recipe table to the Earth preset (seed 14), run `golden-review` (escalating lit/sky/water goldens to `/bless`), build the 4-region `look-compare` sheet (1.8 m, 30 m, 300 m, low-sun oblique, f12418/f13341/f47911/f51129, low-coast pose), run `look-review`, measure REND-077 frame time + streaming lag in a confirmed perf window, and merge only after owner look and `/bless`.
