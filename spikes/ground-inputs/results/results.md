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
Code location: branch `spike/ground-inputs` at be7f7b192 (worktree `.claude/worktrees/great-tu-e165e9`); `crates/app/examples/ground_inputs.rs` (throwaway); raw tables in `spikes/ground-inputs/results/raw/`.

Status: open (2026-12-08: the lod-step run is done). Done: the inventory, the shift on the bench's alpine region and on lod-step. Open: the bleed on real data (E5's reader), the option package.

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

## 4. Components and oracles (P1-P5, lead's message 2026-12-07; components C1-C9 of `epic-drafts/ground-textures-testability.md`)

Tier of the measurements so far: A (CPU, the sampled field, no render): the shift in section 2 is `ClimateTexture::sample` of `climate_tile_direct` against the class source's pointwise value, as the fragment stage reads it (`tile_climate`). No picture is needed for any finding below.

Step response of a read form (analytic, tier A, a step of a channel at a cell edge; the table's width is the 10 % to 90 % distance in cells, then in m):

| Read | width (cells) | 814 m (area, moisture) | 102 m (deposit, fill) | overshoot |
|---|---|---|---|---|
| bilinear (today's `tile_drivers`, `tile_channels`) | 0.80 | 651 m | 82 m | 0 |
| cubic B-spline (nodal values as control points) | 1.31 | 1,069 m | 134 m | 0 |
| Catmull-Rom (interpolating cubic, reference only) | 0.71 | 580 m | 73 m | +/- 7.4 % |
| terrain-gated | set by the gating field, not the lattice | to be measured on the bench after E5 | | |

So no read form of a stored 814 m or 102 m channel makes a sharp edge: the bleed of the smoothest form is about one cell; a sharp rock/grass rule on such a channel shows the grid (the bleed is the channel's, not the shader's). The terrain-gated read is the only form whose edge can follow the terrain; its width needs E5's data.

| Finding | Component | Cheapest tier | Oracle test that would guard it |
|---|---|---|---|
| the bench's temperature and precipitation are the 9.8 km globe's nearest vertex | C1 (the bench fixture of the bake drivers, `FixtureLattice::at`) | A | on the alpine window, `FixtureLattice` temperature equals `class_sample`'s at the exact nodes, or the T iso-line lies within 256 m of the truth's (the product form's own error, p95, section 2) |
| a climate iso-line moves 434 m to 1.4 km (p95) per level pair above the 610 m node | C2 (the 9 x 9 block's texel) and C3 (the bilinear read) | A | for a tile pair (L, L + 1) over a window of the bench: the iso-line shift of the stored climate at T = -4.5 C and 0 C (p95 over the points of section 2) at most B m per pair; B is set by D3 (the lead's, from the owner's look), the measured values are the baseline |
| option: store the sea-level temperature and apply the lapse with the fragment's height | C2 (stores `T0 = T + 6.5 K/km * h`), C3 (the shader's `T0 - 6.5 K/km * h`), C4 (the snow rule's input) | A for `T0` (smoothness: the iso-line shift of `T0` per level pair under 5 m), B for the WGSL function against the f64 `temperature_c` within 0.05 K | compute-entry oracle with the declared bound (P4) |
| the kind 21 channels at 814 m and 102 m bleed over a cell | C1 (the stored cell size), C3 (the read form) | A | step-response test of the read (CPU twin of `tile_drivers`/`tile_channels`): 10-90 % width under W cells and overshoot 0 for each form; W 0.8 (bilinear) is the baseline above |
| slope is read at the tile's texel normals (edge / 32), a coarser tile is smoother | C5 (projection and slope) | A | not measured here: a tile pair over `cube-edge` and `lod-step` of E1, the slope delta p95 over the shared edge texels |

## 5. Prior evidence and what today adds (lead's message 2026-12-07)

- SPIKE-32 (`spikes/realism`): material weights computed per tile at the tile's own vertex spacing change with the LOD (an 18 m tile cannot see a 4 m curvature), so they must be a fixed-scale product sampled by the tiles; every step needs data spanning kilometres. Today adds the numbers for the climate block of the product-form read: an iso-line moves 434 m to 1.4 km (p95) per level pair while the texel is above the 610 m lattice node and 2 m below it (section 2), and the bench's own climate is a 9.8 km staircase, 9.7 km (p50) from the truth. SPIKE-32's conclusion holds for the climate and driver blocks; the lapse term can be made level-stable without a new product (option in section 3).
- SPIKE-85 (`spikes/m9-slope-ceiling`): the Alps above 45 degrees fall from 4.3 % (30 m) to 2.2 % (100 m, the bake layer) and 0 % (600 m, the global store); a ceiling of 45 degrees at 30 m was proposed. Today's slope the ground inputs see, on the bench's alpine region (an 8 km window round its highest 2 km sample, 2,380 m; the viewer's field sampled at each level's texel spacing edge / 32; `raw/slope/alpine.txt`, `crates/app/examples/ground_slope.rs` on `spike/ground-inputs`):

| Spacing (level) | p50 | p99 | share above 35 degrees | above 45 | above 55 |
|---|---|---|---|---|---|
| 306 m (10) | 14.1 | 28.2 | 0.15 % | 0 | 0 |
| 153 m (11) | 15.1 | 31.4 | 0.48 % | 0 | 0 |
| 76 m (12) | 15.4 | 33.2 | 0.72 % | 0 | 0 |
| 38 m (13) | 15.5 | 34.1 | 0.80 % | 0 | 0 |
| 19 m (14) | 15.7 | 34.5 | 0.87 % | 0 | 0 |
| 9.5 m (15) | 15.8 | 35.0 | 0.99 % | 0 | 0 |
| 4.8 m (16) | 16.0 | 35.5 | 1.15 % | 0 | 0 |

  The slope is nearly level-stable (p50 +2 degrees, p99 +7 degrees from 306 m to 4.8 m), but only because nothing steeper than about 36 degrees exists at any spacing: the bake's thermal rule caps the slope at the 102 m grid and the detail below it adds no cliff (no cell above 45 degrees in 2.8 million at 4.8 m). A slope-driven rock rule (`rock_w` from `cs`, full rock only above 36.9 degrees, none under 56.6 degrees: `snow_cos_none` 0.55 and `snow_cos_full` 0.80 of the albedo table, `AlbedoParams::EARTH`) therefore never sees a wall, and a 100 m slope cannot see cliffs by construction: cliffs need another input (the cliff layer, the owner's 2026-11-01 ruling), not a finer slope read. One window of one region: the bench's other regions are lowland.
- Lithology (GEN-116, S-Erosion-8 E1): analytic, never stored, keyed by `LITHOLOGY_VERSION`; hardness from the class source's plate-history terms on a lattice of the class lattice's geometry plus a 4-octave noise at frequency 6, strata bands 30 to 170 m thick tilted and folded by a smooth offset of the height, K continuous in the height. It is not in the tile pack today (the component table of the epic notes 'lithology absent'). Scale: horizontal, the province lattice (the class lattice's cells) and the noise (a few hundred km down to a few km); vertical, 30 to 170 m. A read at tile pack or in the fragment stage is level-stable only if it uses the same function, the same version and the bake's K preset (`ROCK_K_SCALE` 1.16 included) and is evaluated at the fragment's own height; a tile-pack read at the texel's height would move the band edges (30 m bands) with the level. Oracle: the f64 function at a direction and height equals the packed or shader value within one code.

## 6. The material bench's `lod-step` (E1 PR 1, #1906; `raw/lodstep/`)

Tool: `crates/app/examples/ground_inputs_lodstep.rs` on `spike/ground-inputs` at be7f7b192, CPU only, no GPU: the ramp (35N, 100E, 4,800 m over 40 km northward) under the bench's own climate (`MaterialBench::climate` = `height_climate` over its heights, a 9 x 9 block per tile), truth = `temperature_c` at the exact bench height. Window 50 km by 30 km, a point every 100 m (150,801 points, truth -21.0 to 10.6 C); the points within 2.5 K of -4.5 C (the middle of the snow ramp) with |grad| >= 0.0001 K/m (12,943; gradient 0.00118 K/m at p50, p75 and p95). Levels 8 to 17 (texel 4,033 m to 8 m).

| Pair (texel m) | shift p50 / p95 / max (m) | steepest quarter p95 (m) |
|---|---|---|
| 8-9 (4033 -> 2013) | 10.3 / 66.6 / 352 | 70.8 |
| 9-10 (2013 -> 1006) | 1.9 / 18.9 / 105 | 19.3 |
| 10-11 (1006 -> 503) | 0.8 / 2.2 / 18 | 1.6 |
| 11-12 (503 -> 252) | 0.4 / 1.3 / 8.3 | 1.4 |
| 12 to 17 (252 m and finer) | 0.1 to 0.5 / 1.0 to 1.5 / 1.6 to 2.0 | 1.1 to 1.6 |

Against the truth: 13.7 / 87.3 / 424 m at level 8, 2.9 / 19.0 / 114 m at level 9, 0.9 / 2.3 / 25 m at level 10, and 1.3 m at p95 or less from level 11 (503 m).

Reading:
- The fixture's temperature field is smooth: the height is a smoothstep ramp of 40 km, so T is nearly linear (a constant gradient of 0.00118 K/m) and a bilinear block reproduces it within a few metres from a 1 km texel down. The shift per level pair (p95 67, 19 and 2 m for texels above 1 km) is 20 to 200 times smaller than on the alpine region's product-form read (1,432, 822 and 434 m at similar texels): the fixture is the best case, because it has no lapse edge whose width is under the texel. A seam test on lod-step therefore cannot show the climate's share of an LOD seam at the near levels (under 3 m at p95 for texels of 503 m and finer) and, if it finds a seam there, the cause is not the climate block (E3's attribution: the shader's normal, footprint or edge texels).
- What the fixture cannot show: a snowline on terrain whose lapse changes inside one texel (a ridge crest, a cliff foot). For the O2 requirement the bound has to be set on a field with such an edge: a second ramp profile in the bench (a knee of 100 to 300 m width over the snow band), since the alpine bench's own climate is the coarse staircase of section 2. Proposal for E1 PR 2 and D3: a lod-step variant whose ramp has such a knee, so the climate test has a case that fails today's block.

## Visuals

None: the shift is a table of numbers (no render); the bleed crops come after E5.
