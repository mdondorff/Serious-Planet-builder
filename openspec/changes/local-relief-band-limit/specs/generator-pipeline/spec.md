## MODIFIED Requirements

### Requirement: GEN-025 Compact slot layout
A compact tile SHALL be one slot of contiguous bytes, the same in the CPU tile, the pack payload (STRM-021), the pool block (REND-016) and the shader's reads (ADR 0062 point 2), with the stride and the offsets of the Detail as constants of the layout version and `MESH_VERSION` 13 (payload version 5). The slot SHALL be bit-identical across runs, thread counts and operating systems, with every value tile-local or a unit vector (CON-11).

Verify: A, B
Status: active
Source: ADR 0062 point 2, ADR 0063, ADR 0076 (proposed, for M10), SPIKE-12 Q3, ADR 0033 points 3-4, GEN-019, GEN-021, GEN-074, GEN-126, CON-11, CON-14, SPIKE-158, owner 2026-12-08 (D1: option 1b at 15 bits), ADR 0144 point 8 (S-Erosion-10 E2: `MESH_VERSION` 13 adds `parent_heights`, payload version 5 adds `deviation_bound_m`)
Detail:
- the stride is `1,100 + 8 (cells + 1)^2 + 8 (cells / 2 + 1)^2` bytes (`4,060`, `12,124` and `43,612` B at cells 16, 32 and 64), a multiple of 4 for every even cell count, with these offsets:

| offset | bytes | content |
|---|---|---|
| 0 | 128 | header: nine control points, `hr_min`, `hr_step`, origin height, skirt depth, flags |
| 128 | 324 | climate block (GEN-021) |
| 452 | 324 | driver block (GEN-074) |
| 776 | 324 | channel block (GEN-126) |
| 1100 | 8 (cells + 1)^2 | texels (GEN-019), row-major |
| 1100 + 8 (cells + 1)^2 | 4 (cells / 2 + 1)^2 | parent normal block (`parent_words`, REND-078), row-major |
| 1100 + 8 (cells + 1)^2 + 4 (cells / 2 + 1)^2 | 4 (cells / 2 + 1)^2 | parent height step counts (`parent_heights`, LOD-015), row-major |

- `hr_min` and `hr_step` cover both the tile's own relative heights and its `parent_heights` without clamping; on non-band-limited fields, render-floor tiles and fine levels where own equals parent, `parent_heights` equals the even texels' height step counts bit for bit.
- `meshpack` payload version 5 stores `deviation_bound_m: f64` beside `relief_m: f64` before the slot bytes; older payload versions are refused naming the version.

#### Scenario: Slot round trip at MESH_VERSION 13
- **WHEN** a compact tile at cells 16, 32 or 64 is written to slot bytes and read back through `CompactTile::from_slot_data` and `meshpack`
- **THEN** the strides are 4,060, 12,124 and 43,612 bytes, every header, block, texel, parent normal, parent height and `deviation_bound_m` round-trips bit for bit, and a slot of the old length or with reserved bits set is refused

## ADDED Requirements

### Requirement: GEN-236 Band-limited local relief for tiles with single-pass parent band
When building a tile of level `L` and `cells` cells on a body of radius `R` over a field with local relief (GEN-230), each relief term of scale `lambda` SHALL be weighted by `smoothstep(2 s, 4 s, lambda)` where `s = R (pi / 2) / (2^L cells)`: 0 at and under `2 s` (skipped) and 1 from `4 s`. The parent band (`2 s`) SHALL be accumulated in the same evaluation with no second pass and SHALL equal the parent tile's own band bit for bit. Levels where every term has weight 1 SHALL equal `height(dir)` bit for bit.

Verify: A
Status: planned
Source: ADR 0144 point 8 (accepted, owner 2026-12-17), owner D1 guards (2026-12-17, `review/2026-12-17-e3-port-questions.md`), S-Erosion-10 E2 (`handoff-e2-2026-12-19.md`), GEN-230, GEN-232, CON-14, TEST-246
Detail:
- `band_weight(lambda, s)`: `0.0` for `lambda <= 2 s`, `1.0` for `lambda >= 4 s`, else `t^2 (3 - 2 t)` with `t = (lambda - 2 s) / (2 s)`;
- term scales: noise octaves and gully octaves use `t.cell_m`; stamp recipes use `lambda_stamp = 0.5 * cell_m`; domain warp runs once at its unmodified coordinates whenever at least one octave or gully of that recipe has `band_weight > 0`, shared by child and parent accumulators;
- coarse early-out: when every term of every recipe has `band_weight(lambda, s) == 0`, the erosion field skips driver reads, lattice reads, lake searches and relief evaluation and returns `(h_pre, h_pre)`;
- shore fade and safety net (GEN-234): `band` uses the unfiltered point bound `rel.a_neg` at every level, shared by child and parent in one pass so `h_parent` equals the parent tile's own height bit for bit even across coasts, lake rims and bowls;
- `LOCAL_RELIEF_BAND_LIMIT_VERSION: u32 = 1` enters `HeightField::band_limit_version()` when local relief is active (0 without recipes, preserving non-recipe height keys), and enters tile record keys, mesh/meshpack keys (`MESH_VERSION = 13`) and `determinism_manifest`;
- every `HeightField` wrapper (`Box`, `Bound`, `WaterBounded`, `StampStage`, `CoupledLensField`, `CancelGuarded`, `Timed`) forwards band-limited tile evaluation (`StampStage` adds its stamp delta to both own and parent heights).

#### Scenario: Smooth fade, single-pass parent parity and fine exactness
- **WHEN** a field with noise and stamp recipes is evaluated across levels 12 to 18 (including coasts, lakes, cube edges and corners)
- **THEN** terms with `lambda <= 2 s` weigh 0, terms with `lambda >= 4 s` weigh 1, intermediate terms follow `smoothstep(2 s, 4 s, lambda)`, every child's single-pass parent height equals the parent tile's own height bit for bit, and levels where every term weighs 1 equal `height(dir)` bit for bit

### Requirement: GEN-237 Filtered-tile deviation bound and conservative CPU callers
Every `HeightField` SHALL declare `tile_deviation_bound_m(tile, cells, radius_m) >= 0`, a proven upper bound on `|height(dir) - tile_height(dir, L)|` over the tile from the omitted octaves' and stamps' amplitude bounds (0 without band limiting and at fine levels where every term weighs 1). `GEN-203` tile and cap bounds SHALL stay conservative for every filtered level. `WaterBook`'s dry-tile `min_height` and `TileDriverRanges::from_compact_tile` SHALL widen by `deviation_bound_m`; `cache-verify` SHALL stay unchanged and self-consistent; `globalperf`'s child-vs-parent step diagnostic SHALL record its new baseline once.

Verify: A
Status: planned
Source: ADR 0144 points 4 and 8, owner D1 guards (2026-12-17), lead CPU-caller decisions (`sprints/S-Erosion-10/cpu-callers.md`), S-Erosion-10 E2, GEN-203, GEN-236, CON-14, TEST-246
Detail:
- per-recipe deviation bound at spacing `s`:
  - noise recipe: let `k0` be the first octave with `w_o < 1`; sum `factor_o * a_o` where `factor_o = 1 - w_o` for `damping == 0` or `o == k0`, and `1.0` for `damping > 0` and `o > k0` (sound under derivative-damping differences), scaled by `2 * inv_norm * amplitude_m * max(-lo, hi)`, plus gully `gully_m * inv_gully_norm * sum_j (1 - w_j) * a_j`;
  - stamp recipe: `(1 - band_weight(0.5 * cell_m, s)) * max(neg_i, pos_i)` using the tile cap's `sw2_min` (`1.0` interior, `0.5` edge, `1/3` corner);
  - tile bound: `max_i dev_i(s)` (since shares sum to at most 1, response and shore fades lie in `[0, 1]` and the safety net is 1-Lipschitz);
- `CompactTile::min_height_m()` takes the minimum across own and `parent_heights` vertices; `CompactTile::conservative_min_height_m()` subtracts `deviation_bound_m` for `WaterBook::set_min_height` (`crates/app/src/worldfield.rs`);
- `TileDriverRanges::from_compact_tile` includes `parent_heights` and widens `height_m` by `[-deviation_bound_m, +deviation_bound_m]` (automatically widening `temp_c` through `lapse_c`).

#### Scenario: Deviation bound and conservative callers
- **WHEN** filtered tile heights are compared against `height(dir)` across levels 12 to 18 and passed through `WaterBook` and `TileDriverRanges`
- **THEN** every point satisfies `|height(dir) - tile_height| <= tile_deviation_bound_m`, `GEN-203` cap bounds enclose every filtered height, `conservative_min_height_m <= min(height(dir))` over the tile's vertices, and `TileDriverRanges::height_m` encloses the unfiltered vertex heights

### Requirement: GEN-238 Default-world local-relief cutover
The default world (Earth preset, seed 14) SHALL carry the shipped `[relief]` recipe table replacing the crease band on land (ADR 0144 point 1), with per-recipe method settled by S-Erosion-10 decision D2 (default on silence: stamps for rock, noise for meadow). Old stores SHALL be refused by their keys without writing into or deleting them (CON-05). Moved goldens SHALL pass `cargo xtask golden-review` with lit, sky and water views escalated to the owner's `/bless`, and the cutover PR SHALL merge only after the owner's look on the 4-region `look-compare` sheet.

Verify: A, C
Status: planned
Source: ADR 0144 point 1, S-Erosion-10 E2 (`handoff-e2-2026-12-19.md`, D2), owner rules (2026-11-05 store keys, ADR 0017, ADR 0096), GEN-230, GEN-236, TEST-249
Detail:
- shipped recipe table on the default Earth world: `rock` and `meadow` (fallback) recipes calibrated from SPIKE-166 `recipes-r2`, method per D2;
- look sheet (`cargo xtask look-compare` of main against the cutover build): 4 regions at 1.8 m, 30 m and 300 m, a low-sun oblique view, owner frames `f12418`, `f13341`, `f47911` and `f51129`, and a low-coast pose; checked by the `look-review` skill before owner review.

#### Scenario: Default world uses recipes and refuses stale keys
- **WHEN** the default Earth world (seed 14) builds its erosion field and opens an old store from before cutover
- **THEN** `local_relief_on()` is true, land replaces the crease band while the sea floor keeps it, and stale tile/meshpack keys miss cleanly without altering the store
