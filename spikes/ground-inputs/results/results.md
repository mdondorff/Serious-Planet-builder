# SPIKE-156: ground inputs at fixed scales (spikes lane, S-GroundTex-1 E4)

Opened: 2026-12-07
Exit: S-GroundTex-1 E4 (mode R; the lead's order 2026-12-07, ground-textures O2)
Question: at which scale is each ground input sampled today (climate 9 x 9 GEN-021, driver block GEN-074, channel block GEN-126, slope from `tile_normal`, detail octaves), how far does a snowline and a lapse edge move per level pair of tiles, and how far do the kind 21 channels (814 m area/moisture, 102 m deposit/fill) bleed through bilinear, cubic B-spline and terrain-gated reads?
Hypothesis: the 9 x 9 climate block moves an iso-line by a sizeable share of the coarser level's texel per level pair (at least 0.25 texel at p95), the bench's climate (the in-memory fixture's coarse globe, nearest vertex) puts it on blocks of the coarse lattice, and the bilinear read of an 814 m or 102 m channel bleeds across a sharp material edge by about half its cell.
Constraints: scratch code on `spike/ground-inputs` only (never merged: `crates/app/examples/ground_inputs.rs` and later examples); seed 14; the four-region bench `C:/DEV/SeriousPlanetData/worlds/s9-bench-c1` (read only) and explorer's `lod-step` (E1 PR 1, by 2026-12-09); heavy jobs under `cargo xtask heavy`; the bleed part waits for E5's kind 21 reader; time box 2 lane-days, then park with the record.
Out of scope: the shader's seam attribution (E3, explorer), the material system (O3), the fix itself (next sprint), rocks, plants and painted layers.
Evaluation (quantitative): num: shift in m per level pair of the T = -4.5 C iso-line (the middle of the snow ramp -8..-1 C), first order `|I_a - I_b| / |grad truth|` at the points within 2.5 K of -4.5 C with |grad| >= 0.001 K/m, p50, p95 and max, over levels 9 to 17; the same on the steepest quarter of the gradient (lapse edges); references outside the candidate: the class source's pointwise temperature (`GlobalWorld::field`, truth), the coarser level's texel (m) and one L cell (102 m); both fixtures (the bench and `lod-step`). num: edge contrast per read form after E5: for a step of a channel at a stored cell edge, the distance from the edge over which the read goes from 10 % to 90 % of the step (m) and the overshoot (share of the step), bilinear, cubic B-spline and terrain-gated, at 814 m and 102 m.
Evaluation (visual): none for the shift (a table of numbers); the bleed gets one crop sheet per read form on the bench's alpine pose (a rock/grass edge by a 102 m channel), after E5.
Falsifier: p95 shift per level pair under 0.05 of the coarser texel on both fixtures and the bench's climate within 25 m of the truth iso-line: then the climate block does not move a snowline visibly and O2's cause lies elsewhere.
Code location: branch `spike/ground-inputs` at fec4fb7ad (worktree `.claude/worktrees/great-tu-e165e9`); `crates/app/examples/ground_inputs.rs` (throwaway); raw tables in `spikes/ground-inputs/results/raw/`.

Status: open (round 1 of 2 days, 2026-12-07). Done: the inventory and the shift on the bench's alpine region. Open: `lod-step` (E1 PR 1 not merged at 2026-12-07 22:00), the bleed (E5's reader), the option package.

## 1. Inventory: every ground input and its sampling scale

| Input | Producer (CPU canonical) | Block per tile | Scale | Read in the fragment stage | Depends on the level |
|---|---|---|---|---|---|
| temperature, precipitation (GEN-021) | `climate_tile` = `read_tile_sample` of the lattice at 81 texels | 9 x 9, 2 x f16 | texel = tile edge / 8 (4.5 km at level 8, 484 m at 11, 15 m at 16 on the bench) | `tile_climate`: bilinear of the tile's block | yes |
| soil depth, moisture, insolation (GEN-074) | `ChannelSample` per texel, neutral without a channel reader | 9 x 9, 3 x u8 + neutral insolation | same texel | `tile_drivers`: bilinear, `neutral + w (value - neutral)`, w = 1 | yes |
| fill and erosion depth (GEN-126) | the same | 9 x 9 channel words | same texel | `tile_channels`: bilinear | yes |
| slope | the tile's texel normals (height texel = edge / 32) | 33 x 33 normals | edge / 32 | `tile_normal`: bilinear of the cell's four normals, then `cs = dot(n, up)` | yes (a coarse tile's normal is smoother) |
| height above water (beach, seabed) | the vertex height | the mesh | edge / 32, morphed to the parent | `in.height` | yes (morph) |
| detail octaves | the shader | none | fixed cell sizes (3 cm, 8 m, 64 m: `1/32 m << shift`) per node phase | `gd_octave`, faded by the pixel footprint | no for the size; the node phase is E3's |
| river coverage | per node texture | one texel grid per node | node-local | `river_wet` | yes |

What the climate lattice is, by world:
- Product form (a stored bake of 16384 nodes a face edge, one node about 610 m): `read_tile_sample` is bilinear of the lattice; a tile whose texel is under one node reads the lattice's own interpolant.
- The bench (`open_regions_in_memory`, `FixtureLattice`): elevation is exact over the regions' rectangles, but every other channel (temperature, precipitation) is the nearest vertex of the class source's 1,024-cell in-memory bake, one value per 16 nodes (about 9.8 km). The bench's temperature therefore does not follow the exact terrain at all (`crates/app/src/fixturebase.rs`, `LatticeSource::at`).
- Temperature is analytic: `30 - 55 sin^2(lat) - 6.5 K/km * max(elevation, 0) + 4 fbm`, the elevation the class source's base `inputs.base(d)` (smooth); only the lapse term has a steep gradient.

## 2. The shift of an iso-line per level pair (alpine region, seed 14, `raw/alpine/pairs.csv`)

Method: `crates/app/examples/ground_inputs.rs` on `spike/ground-inputs`. Points every 8 L cells (82.4 m cells, 660 m) over the region's 3 x 3 tiles; the shift is `|I_a - I_b| / |grad truth|` at the points whose truth lies within 3 K of -1 C (the snow ramp's upper edge: the window's coldest truth is -2.7 C, so it holds no -4.5 C line) with |grad| >= 0.0001 K/m (36,459 points; the steepest quarter, 9,115 points, are the lapse edges). Three reads: `bench` (the viewer's field on the bench), `prod` (the same tiles over a 16384-node lattice of the true samples), truth. Texel = the finer level's pair partner as printed.

Shift in m per level pair, all points / lapse edges, p50 / p95 / max:

| Pair (texel m) | bench all | bench lapse | prod all | prod lapse |
|---|---|---|---|---|
| 8-9 (3877 -> 1938) | 1,353 / 11,489 / 44,862 | 879 / 5,964 / 14,500 | 345 / 1,432 / 5,522 | 246 / 820 / 2,062 |
| 9-10 (1938 -> 969) | 0 / 8,343 / 30,857 | 0 / 4,375 / 11,220 | 198 / 822 / 2,413 | 136 / 474 / 1,117 |
| 10-11 (969 -> 484) | 0 / 6,307 / 31,257 | 0 / 3,653 / 12,762 | 94 / 434 / 1,911 | 58 / 216 / 716 |
| 11-12 and finer (484 m and under) | 0 | 0 | 0.4 / 2.2 / 10 | 0.2 / 1.1 / 3 |

Against the truth iso-line (any level at or under 484 m texel): bench 9,719 / 37,421 / 89,926 m (p50 / p95 / max; 2.07 K median, 6.5 K at p95); prod 55 / 256 / 1,500 m (the lattice's own interpolation, 12 mK median; no level dependence from level 11 down).

Reading:
- Product form: the climate block moves an iso-line by 434 m to 1.4 km at p95 per level pair while the texel is above the lattice node (610 m), and by 2 m at p95 once it is below. A snowline therefore steps by up to 1.4 km between the far levels and is stable inside 4 km of the camera; the hypothesis' 0.25 texel share holds at the coarse pairs (822 m = 0.42 of 1938 m) and fails at the fine ones.
- Bench: no shift from level 11 down because every level reads the same 9.8 km staircase; the iso-line is 9.7 km (p50) from the truth. A snowline or lapse edge on the bench is therefore a block edge of the coarse globe, and any look judgement of O2 on the bench's alpine pose sees that, not the product's read. Levels 8 to 10 read through the staircase's interpolation and shift by km.
- The lapse edges (steepest quarter) shift 0.6 to 0.7 as far in m as the whole set in the product form (they have the larger gradient).
- Hills (face 0): the truth range is 14.5 to 17.9 C (no snowline) and the gradient is 0.0001 K/m (11 of 144,432 points reach it): no lapse edge to measure; `raw/hills/log.txt`. Piedmont and coast not run (lowland).

Not yet done: `lod-step` (E1 PR 1), the bleed (E5 reader), the package per input.

## 3. Options per input (preliminary, to be measured before they enter D3)

| Input | Option | Cost / risk |
|---|---|---|
| temperature | store the sea-level temperature `T0 = T + 6.5 * h` in the block (smooth: only latitude and the 4 K fbm vary) and apply the lapse in the fragment stage with the fragment's own height; the iso-line then follows the terrain and the block's level dependence moves to a field of gradient about 5e-6 K/m | one `h` per fragment (already read); the height itself morphs per level (E3's seam cause); not measured |
| temperature, bench | rebuild the bench's climate from a fine lattice (as the product's 16384 nodes) before any look judgement of O2 | one bench rebake or a `FixtureLattice` that carries the exact channels |
| precipitation, soil, moisture, insolation | keep 9 x 9 at the tile texel, read at a fixed scale: the block is sampled at the finer of the tile texel and a fixed 610 m | the 610 m floor is the lattice; below it nothing varies |
| slope | two fixed scales from the texel normals of the finest resident level of the tile's footprint (O2's 'slope at two fixed scales') | not measured here (E3's shader side) |
| kind 21 channels | after the bleed numbers | E5 |

## Visuals

None: the shift is a table of numbers (no render); the bleed crops come after E5.
