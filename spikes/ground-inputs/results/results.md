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
Code location: branch `spike/ground-inputs` at 3eb0d2704 (worktree `.claude/worktrees/great-tu-e165e9`); `crates/app/examples/ground_inputs.rs` (throwaway); raw tables in `spikes/ground-inputs/results/raw/`.

Finding: a climate iso-line moves 434 m to 1.4 km (p95) per level pair while the texel is above the 610 m lattice node and 2 m below it (product-form read; the bench's own climate is a 9.8 km staircase, 9.7 km from the truth), and 19 to 67 m on the smooth lod-step ramp; the bilinear read of a stored channel turns an edge into a 0.80-cell ramp (527 m / 66 m on the alpine commit), the cubic B-spline into 1.2 to 1.4 cells and Catmull-Rom 0.66 to 0.77 with at most 6 % overshoot; the 9 x 9 block decimates the deposit and the fill (p95 3.2 m, 40 % of the spread at level 13) and is fixed-scale only from level 14 down, while the moisture, area and climate blocks are level-stable enough; three read options for the deposit and fill are in section 10.
Decision: continue (proposed by the spikes lane, signed by the lead 2026-12-08): the record is the input of D3 and of O2's next sprint (a lapse knee of 100 to 300 m as the case O2's bound needs; no rebuild of the bench's climate in S-GroundTex-1, lead 2026-12-08); no promotion proposed.

Status: closed 2026-12-08 (round 1 to 3; proposed, the lead signs the Decision).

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

## 7. The bleed of the kind 21 channels on real data (E5, #1910; `raw/bleed/alpine.txt`)

Tool: `crates/app/examples/ground_bleed.rs` on `spike/ground-inputs` at b9c2422a1 (CPU, tier A). The alpine commit's planes are read at the cell centres through `read_over` (at a centre the value is the decoded code), a window of 512 x 512 local cells round the region's centre (4,096 regional nodes, 262,144 local nodes). The strongest edges (the top 1 % of the neighbour differences along both axes: 72 area, 318 moisture, 1,434 deposit, 778 fill) get a profile along their axis in each form; width = the 10 % to 90 % distance of the step between the two nodes (first crossings over [-1, 2] cells), overshoot = the largest value inside the pair beyond its two node values, as a share of the step. The cells of the alpine commit are 659 m (regional, 8 local cells) and 82.4 m (local), not the 814 m and 102 m nominal of the sprint file (the same layout at another place on the face).

| Plane (cell) | Form | Width p50 / p95 (cells) | Width p50 / p95 (m) | Overshoot p95 / max |
|---|---|---|---|---|
| area (659 m) | bilinear | 0.80 / 0.80 | 527 / 527 | 0 / 0 |
| | cubic B-spline | 1.37 / 1.63 | 901 / 1,072 | 0 / 0 |
| | Catmull-Rom | 0.66 / 0.71 | 434 / 469 | 0 / 0.001 |
| moisture (659 m) | bilinear | 0.80 / 0.80 | 527 / 528 | 0 / 0 |
| | cubic B-spline | 0.95 / 0.95 | 630 / 630 | 0 / 0 |
| | Catmull-Rom | 0.76 / 0.78 | 500 / 514 | 0 / 0 |
| deposit (82.4 m) | bilinear | 0.80 / 0.80 | 66 / 66 | 0 / 0 |
| | cubic B-spline | 1.20 / 1.47 | 99 / 121 | 0 / 0.39 |
| | Catmull-Rom | 0.67 / 0.74 | 55 / 61 | 0.003 / 0.059 |
| fill (82.4 m) | bilinear | 0.80 / 0.80 | 66 / 66 | 0 / 0 |
| | cubic B-spline | 1.18 / 1.69 | 97 / 139 | 0 / 0.087 |
| | Catmull-Rom | 0.71 / 0.77 | 59 / 63 | 0 / 0.021 |

Reading:
- The real edges reproduce section 4's analytic step responses: bilinear 0.80 cells exactly (an edge is a ramp of 527 m on the regional planes and 66 m on the local ones); the B-spline is 1.2 to 1.4 cells (1.7 at p95) and rises up to 0.39 of a step above its node values on the deposit, because its control points are not the values; Catmull-Rom is the sharpest (0.66 to 0.77) with at most 6 % overshoot.
- No lattice read gets an edge sharper than 0.66 cells: a rule that is sharp at the texel scale on an 82 m deposit or a 659 m moisture shows the grid. The moisture is a stored code of 0 to 255, so its strongest edges are single steps of that plane.
- The cheapest improvement is none of the three read forms: keep a material rule's edge no sharper than the bilinear ramp (a smoothstep wider than 0.8 cells in the rule's own variable) or gate the edge by the terrain.
- Terrain-gated (not measured, a bound): a read whose edge is placed by a fine terrain variable (the height above the local valley floor, the slope) cannot be narrower than the gating field's own texel: tile edge / 32 is 306 m at level 10, 38 m at level 13 and 4.8 m at level 16 (section 1). A gated 82 m channel is therefore sharper than its lattice from level 13 down and not before, and the gate's own level dependence (E3) comes back in. A test would compare the gated edge's position with the terrain contour on `lod-step` with a knee (section 6).

## 8. The package for D3 (fixed-scale and read option per input)

| Input | Today | Option to keep | Option to change (oracle test) |
|---|---|---|---|
| temperature | 9 x 9 at tile edge / 8; the iso-line shifts 434 m to 1.4 km per level pair above the 610 m node (product form); the bench's own climate is a 9.8 km staircase | keep the block for the latitude and fbm terms | store the sea-level T and apply the lapse with the fragment's height: tier A, the iso-line shift of T0 under 5 m per pair on the alpine window; tier B, the WGSL against f64 within 0.05 K |
| precipitation | same block; orographic, smooth at 610 m | keep | none needed (no sharp rule on it; the same shift test) |
| deposit, fill | 82 to 102 m local cells; the block samples the plane at the tile texel (edge / 8), so at a coarse level it decimates the plane | the lattice read for the base value | sample the plane at a fixed scale at every level (a larger block or a texture per commit): tier A, the decimation error of the read against the plane's own bilinear read under 0.15 of the plane's spread at p95 at every level (section 9: today 14 % at level 14, 40 % at level 13, 120 % at level 8) |
| moisture, area | 659 m regional cells | keep as a slow modifier | no sharp rule on it: a rule's edge at least 0.8 cells (527 m) wide |
| slope | texel normals; p99 28 to 35.5 degrees on the alpine bench, nothing above 45 | keep | two fixed scales (O2): tier A, the slope delta p95 over a shared level edge on `lod-step` |
| lithology | analytic, not in the pack | evaluate at the fragment | same function, version and K preset; oracle: f64 against the shader within one code |

For the lead: D3 needs the owner's decision only if the block grows (a larger block for the deposit and fill) or the climate block stores T0; the other rows are read-side rules. The decimation error is in section 9 (the deposit and the fill are fixed-scale only from level 14 down).

## 9. The decimation error of the 9 x 9 block against the plane's own read (D3's missing number; `raw/decimate/alpine.txt`)

Tool: `crates/app/examples/ground_decimate.rs` on `spike/ground-inputs` (CPU, tier A). A tile of level l holds the plane at 9 x 9 points a tile edge / 8 apart and the fragment stage reads it bilinearly; this compares that read with the plane's own bilinear read (`read_over`) at 20,000 scattered points of a 512 x 512 local-cell window round the alpine region's centre, per level. The texel in local cells is the tile edge / 8 over the 82.4 m local cell.

Error (m for deposit and fill, code units 0 to 255 for moisture), p50 / p95 / max, and the share of points off by more than half of the plane's p5-p95 spread in the window (deposit 8.1 m, fill 89.7 m, moisture 38.8 codes):

| Level (texel in local cells) | deposit | fill | moisture |
|---|---|---|---|
| 8 (48) | 0.72 / 9.7 / 94 (16.6 %) | 0 / 42.6 / 142 (4.4 %) | 0.16 / 0.48 / 0.99 (0 %) |
| 9 (24) | 0.62 / 8.1 / 96 (12.9 %) | 0 / 29.0 / 159 (2.0 %) | 0.13 / 0.39 / 0.93 |
| 10 (12) | 0.53 / 7.2 / 81 (11.5 %) | 0 / 17.9 / 123 (0.6 %) | 0.09 / 0.30 / 0.98 |
| 11 (6) | 0.36 / 6.0 / 73 (9.3 %) | 0 / 8.7 / 65 | 0.01 / 0.14 / 0.49 |
| 12 (3) | 0.17 / 4.7 / 69 (6.3 %) | 0 / 4.1 / 49 | 0 / 0.06 / 0.23 |
| 13 (1.5) | 0 / 3.2 / 30 (3.5 %) | 0 / 1.6 / 28 | 0 / 0.02 / 0.11 |
| 14 (0.8) | 0 / 1.1 / 13 (0.5 %) | 0 / 0.38 / 12 | 0 / 0.005 / 0.04 |
| 15 (0.4) | 0 / 0.30 / 7.1 | 0 / 0.04 / 4.9 | 0 |
| 16 (0.2) | 0 / 0.05 / 2.6 | 0 / 0 / 2.5 | 0 |

Reading:
- The deposit and the fill (the 82 m planes) are read at a fixed scale only from level 14 down (texel 0.8 local cell, 66 m): the p95 error is 1.1 m on a plane whose spread is 8.1 m (14 %), and 3.2 m (40 %) one level up, where a deposit edge of one cell is decimated. At levels 8 to 12 the block misses the plane by 4.7 to 9.7 m at p95 and by up to 96 m at the strongest edges: a deposit-driven rule (sand against rock, soil depth) on a coarse tile reads a different plane from the one a fine tile reads, and the difference moves with the level.
- The moisture (a smooth 659 m plane) is level-stable at every level (p95 under 0.5 of 255 codes at level 8): no change needed for it, and the same holds for the area plane by the same smoothness (its strong edges are 72 in 4,096 nodes, section 7; not run here).
- For D3: a block that keeps the tile's 9 x 9 grid decimates the deposit and the fill at all levels above 14; the option that fixes it is a fixed-scale read of those two planes (a larger block, 33 x 33 or more, or a texture per commit at the plane's own cell) with a tier A test of the error against the plane's own read under, say, 0.15 of the plane's spread at p95 at every level. 9 x 9 is enough for the climate, the moisture and the area.

## 10. D3's options for the fine deposit and fill read (lead's order #212, owner 2026-12-08)

Measured (tier A, `raw/decimate/alpine.txt`, `alpine-grid16.txt`, `alpine-grid32.txt`; the same tool with the block size as a parameter, `spike/ground-inputs` 3eb0d2704): the decimation error of a block of K x K cells per tile against the plane's own read depends on one number, the block's texel in local cells (tile edge in local cells / K); the alpine local cell is 82.4 m. p95 error of the deposit (the plane's p5-p95 spread is 8.1 m) and of the fill (89.7 m):

| Texel (local cells) | 0.1 | 0.2 | 0.4 | 0.8 | 1.5 | 3 | 6 |
|---|---|---|---|---|---|---|---|
| deposit p95 (m) | 0 | 0.05 | 0.30 | 1.1 | 3.2 | 4.7 | 6.0 |
| share of the spread | 0 | 0.6 % | 3.7 % | 14 % | 40 % | 58 % | 74 % |
| fill p95 (m) | 0 | 0 | 0.04 | 0.38 | 1.6 | 4.1 | 8.7 |

The tile edge in local cells is 98,304 / 2^level on the bench (6 at level 14, 12 at 13, 24 at 12, 48 at 11, 96 at 10), so a block of K cells per tile reaches a texel of 0.8 cells or finer at level 14 (K = 8), 13 (K = 16) and 12 (K = 32). A bound of 0.15 of the plane's spread at p95 (deposit 1.2 m, a texel of 0.8 cells or finer) is the test below.

The pool numbers are the lead's (ADR 0033 pool, GEN-025 stride 9,812 B at 32 cells); bytes of the atlas forms are this record's.

| | 1. K x K block in the slot (33 x 33) | 2. A bounded per-view atlas of the plane's own cells, near nodes | 3. The same atlas kept across frames, LRU |
|---|---|---|---|
| Bytes | 4 B words +4,032 B per tile (+41 %); packed 2 B +1,854 B (+19 %) | the plane's own cells per node, R8 per plane with a 1-texel border: (cells + 3)^2 B per plane, two planes: 1,458 B at level 12 (24 cells), 5.2 KB at 11, 19.6 KB at 10, 450 B at 13, 162 B at 14; a slot sized for level 12 (27 x 27 x 2) is 1.5 KB, 2,048 slots 3 MB | the same per slot; the slots persist, so the upload is only on a miss |
| Pool effect | the pool holds 1/1.41 (words) or 1/1.19 (packed) of today's tiles in the same VRAM | none (the slot is unchanged); a texture and a sampler binding more in the terrain pass (S1: the adapter gate counts fragment storage buffers, a texture is another limit to read from E2's adapter facts) | none; the cache needs a table (tile to slot) and an eviction rule |
| Per frame | none beyond today's tile uploads | one fill of the near nodes' slots from the kind 21 reader (decoded tiles are cached by the reader): at most the near nodes x bytes above, not measured here (E2's plan counts give the nodes) | only the nodes that are new in the near set |
| Levels served at fixed scale (error under 0.15 of the spread) | from level 12 (K = 32; 13 at K = 16; 14 today at K = 8); the levels above keep the decimated block (deposit p95 6.0 m at 11, 7.2 m at 10) | every level the atlas holds, error 0 by construction (a texel per plane cell, a bilinear read as the plane's own); the levels above it (under about 11) read the 9 x 9 block | the same as 2, with a stable slot per tile |
| Tier A test | p95 of the block's read against the plane's own read at most 0.15 of the plane's p5-p95 spread, at every level from the first served level, on the alpine window (`ground_decimate --grid 32`) | the atlas read equals the plane's own read: bit-equal codes at the cell centres, bilinear within one code between them, at every level of the near set; a level outside the near set refuses the atlas (the block is read) | test 2, plus: the slot of a tile is the same before and after another tile is evicted, and a miss gives the plane's own values |
| Needs the owner's format decision | yes: it changes the slot stride (GEN-025) and the pool | no stored format and no slot change (presentation data derived from the kind 21 reader at plan time, as `river_cov`); the owner's decision only for the per-frame cost and the new binding | no format; the same as 2 |
| Risk | the pool loses 16 to 29 % of its tiles in the same VRAM; simplest read (`tile_drivers` with a bigger block) | `river_cov` fills per frame by plan index and evicts nothing, a design the atlas shares; a texture binding the adapter gate must allow | LRU plus a stable slot adds a table and eviction to the frame loop (the ADR 0033 pool already has one) |

Recommendation for D3 (the spikes lane's, the lead decides): keep the 9 x 9 block for the climate, the moisture and the area (section 9: level-stable); read the deposit and the fill through option 2 first (no format change, error 0, bytes only for near nodes), and take option 3 only if the per-frame fill shows on the frame time in E2's baseline; option 1 is the smallest change in code and the largest in VRAM (+19 to +41 % of every tile) and needs the owner's format decision, and it serves level 12 and below only.

## 11. The steps at the 10/11 and 13/14 handovers (S-GroundTex-2 E4 support, lead's order #219, owner 2026-12-08; `raw/handover/`)

Tool: `crates/app/examples/ground_handover.rs` on `spike/ground-handover` (8b00e059a; CPU, tier A, `cargo xtask heavy`; alpine about 4 minutes). On the alpine commit (82.4 m local cells, window 512 x 512 cells round the region's centre) and on `lod-step-rough` (the bench's analytic channels `soil_m`, `fill_m`, `erosion_m`; no cell structure). The plane's exact read is `read_over` (its own bilinear read, `Plane::Deposit`, `Fill`, `Erosion`; the erosion depth `max(0, deposited - (change + pit))` per cell then interpolated, STRM-075), which is what E4's atlas holds at levels 11 to 13. The block read is the 9 x 9 block of a tile (texel = tile edge / 8), read bilinearly as the fragment stage does: `point9` (the plane sampled at the lattice point, today) and `box9` (each texel the mean of the exact plane over the texel's footprint, E4's form at levels <= 10; 144 samples a texel at level 10). The step is |block read - exact read| at 6,000 points on the edges of the tiles of the level (where a plan boundary runs; the block of the tile whose edge it is). Spread = the plane's p5 to p95 in the window: deposit 7.90 m, fill 88.9 m, erosion depth 685.5 m. E4's bound: step under 0.15 of the spread.

### The hard step (no blend), alpine
Edge step p50 / p95 / max in m, p95 as a share of the spread, share of the points over 0.15 of the spread:

| handover | plane | `point9` (today) | `box9` (E4's form at <= 10) |
|---|---|---|---|
| 10/11 (level 10's block against the exact atlas read) | deposit | 0.16 / 6.64 / 70.0; 0.84; 27.6 % | 0.70 / 6.17 / 69.6; 0.78; 35.2 % |
| | fill | 0.00 / 12.5 / 67.3; 0.14; 4.7 % | 0.00 / 16.3 / 60.0; 0.18; 6.6 % |
| | erosion depth | 10.4 / 61.8 / 166.7; 0.09; 0.6 % | 17.4 / 67.7 / 178.4; 0.10; 0.7 % |
| 13/14 (the exact atlas read against level 14's block) | deposit | 0.00 / 0.57 / 11.4; 0.07; 2.0 % | 0.00 / 0.78 / 11.4; 0.10; 2.6 % |
| | fill | 0.00 / 0.10 / 9.3; 0.001; 0 % | 0.00 / 0.27 / 9.3; 0.003; 0 % |
| | erosion depth | 0.00 / 1.00 / 11.8; 0.001; 0 % | 0.13 / 1.20 / 11.8; 0.002; 0 % |

- **10/11 fails E4's bound on the deposit with either block form** (p95 0.78 to 0.84 of the spread; 28 to 35 % of the edge points over 0.15; the strongest edges 70 m): the box average does not shrink the step: p95 falls by 7 % and p50 rises from 0.16 to 0.70 m (it no longer reproduces the plane at the lattice points), because the detail is what a 12-cell texel cannot hold whichever way it is filled. The fill is at the bound with `point9` (0.14) and over it with `box9` (0.18). The erosion depth passes (0.09 to 0.10), because its spread is 685 m.
- **13/14 holds as it is**: every p95 is at most 0.10 of the spread, and level 14 reads the plane at 0.75 cell (finer than the plane), which `point9` and `box9` both do.
- Levels 11, 12 and 13 are the atlas (exact): their steps among themselves are 0 by construction. If the atlas stopped at 12, level 13's block would show deposit p95 2.04 m (0.26 of the spread) against 14's: the atlas covers 13 for a reason.
- `lod-step-rough` cannot show this: its channels are smooth (periods 9 to 30 km, only the `max(0, ...)` kinks of fill and erosion have an edge), so the step is at most 0.012 of the spread for the deposit and 0.14 (fill) and 0.13 (erosion) at 10/11 with `box9`, at most 0.003 at 13/14 (`raw/handover/bench.csv`). The real planes, not the bench, set the bound.

### The morph band and what the child shows at its end
- A blend by the morph factor removes the step only if the child's read at m = 1 is what the parent shows. The parent's block is not resident when its children are drawn (the plan replaces the parent), so the child cannot read level 10's `box9` at m = 1 without carrying it: 25 words (a 5 x 5 quadrant of the parent's block) a tile at 10/11, or a read the atlas itself can give.
- The atlas can give it with mip levels: the child's read at m = 1 is a mip of the atlas whose box matches level 10's texel (12 cells). Mismatch of level 10's `box9` read against the exact plane box-averaged over 2^k cells (an ideal mip; a real mip is a bilinear read of aligned boxes), along the edges:

| plane | 4 cells | 8 cells | 16 cells |
|---|---|---|---|
| deposit (p95 m; share of the spread; share of points over 0.15) | 4.35; 0.55; 24.6 % | 2.32; 0.29; 13.5 % | **0.99; 0.125; 3.8 %** |
| fill | 13.6; 0.15; 5.3 % | 9.9; 0.11; 2.7 % | **4.73; 0.053; 0.1 %** |
| erosion depth | 63.9; 0.09; 0.5 % | 51.5; 0.075; 0.1 % | **23.0; 0.033; 0 %** |

  So a 16-cell mip (level 4 of the atlas, the box nearest the 12-cell texel of level 10) holds E4's bound at p95 for all three planes (deposit 0.125, with 3.8 % of its edge points still over 0.15); the 8-cell mip fails on the deposit (0.29). The atlas needs at least 5 mip levels (1 to 16 cells) and a trilinear read at the child's m, or the bound is measured at p95 and the deposit's 3.8 % named.
- The band's width does not decide the step: the step is at m = 1 and the band only spreads the change. Over the band (0.3 of the split distance, 47 spacings of level 11: 124 m a spacing at 3,955 m a tile, 5.8 km, about 280 px at tau 6 px) the deposit changes by its p95 6.2 m: 0.02 m a pixel, 0.3 % of the spread a pixel. A wider band is not needed.
- Not the box average at <= 10: the form that makes the handover hold is the mip match above (or the parent's block carried by the child), not a change of the block's average. Inside the tile at level 10 `box9` lowers the deposit's p95 error from 7.21 to 6.27 m (0.91 to 0.79 of the spread) and does not lower the fill's (18.3 to 18.8 m); neither is near 0.15 (`raw/handover/alpine.csv`, `where = inner`).

### For E4 (crusader, the lead)
1. The 10/11 step needs a read of the child that ends at the parent's read: the atlas with a 16-cell mip level and a trilinear blend by m (bound met at p95: deposit 0.125, fill 0.053, erosion 0.033), or the parent's 5 x 5 block in the child's record. A hard handover with either block form fails the deposit (0.78 to 0.84 at p95).
2. The 13/14 handover needs nothing (p95 at most 0.10 of the spread, level 14's block at `point9` or `box9`).
3. Erosion depth passes every row; its bound is the loosest only because its spread is 685 m (its p95 step at 10/11 is 62 to 68 m).
4. Tier A for E4 on this basis: the three steps above on the alpine window (p95 under 0.15 of the spread at 10/11 through the mip form and at 13/14), `box9` against the exact plane's box mean at the level-10 handover.
- Not covered: the atlas's own 8-bit codes (the mip and the blend are in metres here), the plane edges at tile borders beyond the window, one window and one seed; a real mip's bilinear read of aligned boxes against the ideal box mean used here.

## Visuals

None: the shift is a table of numbers (no render); the bleed crops come after E5.
