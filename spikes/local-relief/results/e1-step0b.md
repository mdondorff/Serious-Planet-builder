# S-Erosion-10 E1 step 0b: residual alignment, proven bounds, lake reach, land split (SPIKE-166 follow-up, spike branch only)

Date: 2026-12-18
Code: `spike/local-relief` (this commit and its parent d70e4ff69): `local_relief.rs` (`PERLIN_BOUND`, `basis_bounds`, `noise_bounds`, `stamp_bounds`, `amplitude_proven`; run keys `shore_amp = 2`, `lake_reach`, `split_pre`, `split_m`); `erosion.rs` (`nearest_bowl_rule`, the split in `shore_eval`, `layer_change_plain`); `bake/route.rs` (`PLANET_SPIKE_JITTER`, default 0.5 unchanged); probe tasks `align`, `lattice` and the extended `shore` (`crates/app/examples/relief_probe.rs`); examples `carve_align`, `relief_bounds` (`crates/generators/examples/`).
World: `C:/DEV/SeriousPlanetData/tmp/ag2/sgt7-rebake/regions.toml`, seed 14, recipes `spikes/local-relief/recipes-r2.txt`. Raw tables: `raw/e1s0b-*`. Probe outputs: `C:/DEV/SeriousPlanetData/tmp/serosion10-e1s0b/`.
Every row below runs `pin = 0`, `slope_read = 1` (smoothed slope source), `wet_pre = 1`. Heavy lock; explorer lane idle; no GPU, window or perf run.

## Summary
| task | result | recommendation |
|---|---|---|
| 1 alignment | The stored layer change `L` carries the axis form itself: node differences (no read kernel) +0.09 to +0.32 in the face frame, locked to the face lattice (sin term about 0; it rotates into the sin term in the geographic frame by 4 x 10.7 deg). The read adds no alignment (B-spline on isotropic data <= +0.05). The bake base is not the source (+0.00 to +0.17; hills' form is diagonal, a landform trend). `L` also holds a period-8 lattice: gradient energy by cell index mod 8 peaks at the regional (814 m) cell edges, 1.19-1.45 x mean, troughs 0.65-0.73 x at the regional centres; strongest every 24 cells (regional and bake edges coincide). | A grid form, not terrain. Source stage: the region bake (K5 regional solve + K7 local pass), not the relief and not the read. Cheapest named fix: K7 reads the regional change with the cubic B-spline instead of the clamped Catmull-Rom (synthetic: lattice modulation 1.26/0.69 -> 1.03/0.97). The four-fold part on slopes over 15 deg (+0.15 to +0.46) is not reproduced by the pass-1 carve or thermal on isotropic input; not located further (needs a region re-bake). |
| 2 bounds | Proven per-term bounds derived (formulas below). Measured relief over the proven bound: noise 0.67-0.71 (neg) / 0.69-0.76 (pos), stamps 0.63-0.68 / 0.62-0.66; 0 points over the bound in about 13 M point evaluations (8 relief rows x 1.6 M). | `band = max(0.5 m, 1.125 A_neg)` with `A_neg` the proven bound; 1.125 is exact for the smoothstep (`max 3t - 2t^2 = 1.125`), no extra margin. |
| 3 lake reach | step-0 rule: 2 coast binds (0.08 m). Rule 1 (weight 1 over 2 cells, hard end): 0 binds, but a height step at the 2-cell edge (12 points per 400 k with a step over 5 cm, worst 0.50 m). Rule 2 (weight 1 within 2 cells, smoothstep to 0 at 3): 1 bind (0.04 m noise, 0.01 m stamps), continuous; with the 2.5 m land split 0 binds. | Rule 2. Keep the net; gate "net binds <= 5 per 10^6 land points, none deeper than 0.1 m". |
| 4 land split | Split on `B + L` over 10 m: crease share on the flat coast (0.05-2 m) rises 0.375 -> 0.786, crease-made sea flips +24 % (70,718 -> 87,678 of 400 k, coast). Over 2.5 m: flat-coast crease share 0.486, flips 67,552 (-4 %), relief share on the coast 0.878. Cuts, binds, crosses 0; wet test bit-equal to its relief-off reference in every split row. | Split on `B + L` (ADR 0144 point 1) with `split_m = 2.5 m`. |

## 1. Residual four-fold alignment
### Method
- 40,000 random land points a region (bake base over sea + 10 m), the same points as step 0's `strips-regions` (salt 0x7374).
- Statistic: `sum |g|^2 cos 4 theta / sum |g|^2`; in brackets the `sin 4 theta` term. Theta from the face x axis (face frame) or from east (geographic frame).
- "Slope of": the gradient (5-point stencil, 1.5 m along the face axes) of a slope magnitude, the form step 0 measured. "Grad": the vector at the point. "Nodes": central differences of stored values one cell apart, no read kernel.
- Synthetic control (`raw/e1s0b-synthetic-reads.txt`): isotropic Gaussian fields (spectral slope 0-4) on a 1024^2 lattice.

### Synthetic: the reads alone (isotropic data)
| read | first-order align | slope-of align |
|---|---|---|
| node central differences | -0.02 to +0.00 | (-0.04 to -0.15, method bias of a node slope) |
| cubic B-spline (GEN-205's smoothed read) | -0.02 to +0.01 | +0.00 to +0.05 |

### Regions (`raw/e1s0b-align.md`)
| field | alpine (face 1, x axis 10.9 deg from east) | hills (face 0, 10.5 deg) | piedmont (face 0, -0.2 deg) | coast (face 0, 0.2 deg) |
|---|---|---|---|---|
| slope of: bake + smoothed layer (the driver) | +0.424 (+0.020) | +0.245 (+0.032) | +0.824 (+0.002) | +0.129 (-0.062) |
| slope of: smoothed layer alone | +0.400 | +0.243 | +0.812 | +0.142 |
| slope of: bake base alone | -0.075 | +0.303 (+0.444) | -0.010 | +0.100 |
| slope of: bake + plain layer (GEN-188) | +0.541 | +0.553 | +0.778 | +0.489 |
| slope of: main's drawn ground | -0.156 | -0.071 | -0.044 | -0.098 |
| grad: layer change, smoothed read | +0.137 (-0.070) | +0.270 (-0.224) | +0.255 | +0.133 |
| grad: bake base | +0.035 | +0.166 (+0.118) | +0.029 | +0.000 |
| nodes: layer change (stored) | +0.094 (+0.020) | +0.324 (-0.037) | +0.227 (+0.027) | +0.143 (+0.002) |
| nodes: layer change, geographic frame | +0.052 (+0.081) | +0.264 (+0.191) | +0.227 | +0.143 |
| nodes: layer change, slope over 15 deg | +0.152 | +0.459 | +0.329 | - |
| nodes: layer change, slope 3-15 deg | +0.006 | +0.230 | +0.060 | -0.048 |
| nodes: layer change, slope under 3 deg | -0.053 | +0.156 | +0.033 | +0.148 |

- The driver's alignment is the smoothed layer's (the bake adds nothing). The layer's own stored values carry it; the face-frame sin term is about 0 while the geographic frame shows it rotated (hills: 0.324 x cos 42 deg = 0.24, sin 0.22; measured 0.264 / 0.191): it follows the face lattice, not a geographic trend.
- Main's drawn ground reads -0.04 to -0.16: its slope is dominated by the creases at this scale, which hide the layer's form; no comparison of the layer there.
- The energy-weighted statistic is driven by steep places: piedmont's +0.82 (step 0's all-points figure +0.385) comes from slopes over 15 deg.

### Lattice phase of the stored change (node gradient energy by face cell index, mean 1)
| region | mod 8 (regional cells of 814 m) | mod 24 peaks |
|---|---|---|
| alpine | peaks at the regional cell edges 1.19-1.31, troughs 0.71-0.72 at the centres (3, 4, 11, 12, 19, 20) | 1.97 / 1.31 at 23 / 0 |
| hills | 1.35-1.52 / 0.65-0.69 | 1.51 / 1.52 |
| piedmont | 0.98-1.03 / 0.56-0.58 | 3.01 / 4.12 |
| coast | 1.18-1.23 / 0.73-0.75 | 1.41 / 1.33 |

- Period 8 = `LOCAL_PER_REGIONAL` (`crates/cache/src/region_bake.rs`): K7 starts from `B + C1(change)`, the regional change read by the clamped Catmull-Rom (`bake::map::change_in_face`; `k7.rs` `RegionField`). Mod 6 alone (the bake's 16384 cells) shows no modulation outside the 24-cell coincidence.
- Synthetic (`raw/e1s0b-regional_read.py.txt`): isotropic regional data read at 8 local nodes a cell: clamped Catmull-Rom 1.26 / 0.69 (spectral slope 3) and 1.07 / 0.92 (slope 4), the same shape as the regions; cubic B-spline 1.03 / 0.97 and 1.00 / 1.00. Neither read adds four-fold alignment (+0.03 / -0.02).
- Crop `images/e1s0b-lattice-piedmont.png` (3 km at 7.5 m; hillshade of `B + L`, slope driver 0-45 deg, the layer's own slope 0-30 deg; red dots every 8 cells, blue every 6, both every 24): the modulation is a statistical one (1.2-1.5 x energy), not a line visible at this crop.

### What does not produce the four-fold part (synthetic, `raw/e1s0b-carve-thermal.txt`)
| stage on isotropic input (512^2 at 101.8 m) | change align |
|---|---|
| pass-1 carve, jitter 0 / 0.5 (today) / 0.95 | -0.076 / -0.067 / -0.055 |
| thermal (33 deg, 8 neighbours), steep surface | -0.037 |
| carve + thermal | -0.015 to -0.001 |

- The receiver jitter does not matter here. The remaining suspects for the slope-over-15-deg part: the K5 regional solve's own forms read up from 814 m, K6 channels rasterised 8-connected at the local grid, K7's deposition and pit spreading. Locating it needs the region bake's stages dumped or re-run; not done (no bake in this step).

### Verdict
- A grid form (the owner's canon "grids must be invisible"), at the source stage of the region bake. Not a relief or read fault: the relief term itself stays unaligned (-0.08 to +0.09, step 0), and the smoothed read adds at most +0.05.
- Cheapest fix for the measured lattice part: K7 reads the regional change with the cubic B-spline (C2, approximating; a prefilter if centre exactness is wanted). Cost: a re-bake of the regions and new goldens; measured on synthetic data only.
- Until fixed upstream, the relief's driver gate stays relative: slope-driver alignment no worse than the stored change's slope-of alignment + 0.05 per region (today +0.13 to +0.82; step 0's fixed 0.45 fails piedmont on land-only points).

## 2. Proven bounds of the blended relief (ADR 0144 point 4, GEN-203, the shore band)
### Per term (each range holds 0; a band limit or a faded term only removes terms)
| term | bound `[-neg, pos]` | value |
|---|---|---|
| gradient noise `perlin_cf` | `N = 1.85 x 1.036354` both sides | N = 1.9173 (max of `sum_k w_k(f) max_g g . p_k` over f and every corner's gradient choice; at f = (0.3553, 0.4815, 0.5); `raw/e1s0b-perlin_bound.py.txt`) |
| basis perlin | `[-N, N]` | |
| basis billow `2 sqrt(n^2 + 0.01) - 0.9` | `[-0.7, 2 sqrt(N^2 + 0.01) - 0.9]` | [-0.7, 2.937] |
| basis ridged | `[-(2 sqrt(N^2 + 0.01) - 0.9), 0.7]` | [-2.937, 0.7] |
| fBm with derivative damping, warp | `A x 2 x sum_o a_o x inv_norm x [lo, hi]` of the basis | damping in (0, 1] scales each term toward 0; the warp moves the point only |
| gully | `G x [2 sqrt(0.03/1.03) - 1, 1]` | [-0.6587 G, G] (wave in [-1, 1]: corner weights sum to 1; share <= 1) |
| stamps, hex blend | `A x sqrt 3 x [min e, max e]` over the family's exemplars | `sum wt e / sqrt(sum wt^2)` with `sum wt = 1`, 3 taps: factor <= sqrt 3 (equal weights, reached at a triangle's centroid); a bilinear read stays within its texels; rotation and offset move the read only |
| recipe blend | `sum_i s_i r_i [-neg_i, pos_i]` x `relief_scale` | contrast weights `s_i >= 0`, `sum s_i = w_land <= 1`; response `r_i` in [0, 1] |
| over a cap | `[-max_i neg_i, max_i pos_i]` x `relief_scale` | the blend is a sub-convex combination; the cap bound is the largest recipe's |

- Seed 14, recipes-r2 (`raw/e1s0b-carve-thermal.txt`, second part):

| recipe | octaves (cell m: a) | `2 sum a inv_norm` | noise neg / pos m | stamp exemplar min / max | stamp neg / pos m |
|---|---|---|---|---|---|
| rock (A 3, G 2.5) | 64: 1, 33.2: 0.55, 17.2: 0.3025 | 3.138 | 19.70 / 20.55 | -6.95 / 2.80 | 36.13 / 14.54 |
| meadow (A 0.6) | 48: 1, 24.9: 0.35, 12.9: 0.1225 | 2.761 | 3.18 / 3.18 | -3.63 / 3.87 | 3.77 / 4.02 |

### Against the measured relief (400,000 points a region, `raw/e1s0b-shore1.md`)
| method | max -relief / A_neg | max relief / A_pos | points over the bound |
|---|---|---|---|
| noise | 0.672-0.708 | 0.694-0.761 | 0 |
| stamps | 0.632-0.681 | 0.615-0.665 | 0 |

- Step 0's 1.27-1.32 x (noise) and 1.45-1.70 x (stamps) over its estimate are explained: the estimate assumed noise values within 1 (true bound 1.917) and stamps within unit RMS (rock exemplars reach -7 RMS, x sqrt 3 for the blend).
- The proven noise bound is 1.4 x the measured extreme (the octaves rarely peak together); the stamp bound 1.5 x. A tighter stamp bound needs a pack rule, for example exemplars soft-clipped to a declared range (+-3.5 RMS: rock neg 18.2 m instead of 36.1 m); a pack's content (and hash) then carries its per-family min and max.

### Shore band with the proven bound
| band rule (noise) | rim binds alpine / hills / piedmont / coast | faded land % hills / coast |
|---|---|---|
| `max(0.5, 1.5 A_bnd)` (step 0) | 0 / 0 / 0 / 2 | 5.6 / 4.6 |
| `max(0.5, 1.125 A_neg)` (proven) | 0 / 0 / 0 / 2 | 5.6 / 5.3 |
| stamps, `max(0.5, 1.125 A_neg)` | 0 / 0 / 0 / 3 | 5.7 / 5.7 |

- Every remaining bind sits in the lake reach's fade-out (task 3). Coast binds, crosses, lifts 0 in every row; wet test bit-equal to relief off (0 of 7,632-20,000 points differ).

## 3. Lake reach fade (coast region; all other regions 0 binds in every rule)
| rule | rim binds noise (worst m) | stamps (worst m) | step at the reach end |
|---|---|---|---|
| 0: weight 1 within 1 cell, smoothstep to 0 at 2 (step 0) | 2 (0.08) | 3 (0.41) | none (continuous) |
| 1: weight 1 over 2 cells, none beyond | 0 | - | 12 of 114 points within 0.1 cell of the 2-cell edge step over 5 cm, worst 0.50 m (noise; stamps 18, 0.55 m) |
| 2: weight 1 within 2 cells, smoothstep to 0 at 3 | 1 (0.04) | 1 (0.01) | none (continuous) |
| 2, with the 2.5 m land split | 0 | - | none |

- No continuous reach rule can guarantee 0: where the reach fades the relief returns on ground that may still lie within the band of the level. Rule 1 trades the binds for a visible step; rule 2 halves the binds and their depth without a step.
- Pick: rule 2. The search widens from 5 x 5 to 7 x 7 cells (the lake-free box test first, as now); rim points grow 8 % (10,561 -> 11,535, coast).

## 4. Land split on `B + L` (ADR 0144 point 1)
- Prototype: the relief share `f = smoothstep(sea, sea + split_m, h0)`, `h0 = B + L` (the stored surface: base, relief channels, faded change; no crease, no relief); the crease share `1 - f` (ADR 0098 under the sea). Step 0 ran `f` on the bake base `e` over 10 m.
- All rows: proven band, lake rule 2. Wet test against each split's own relief-off reference.

| split | coast relief share mean (0-20 m) / flat coast (0.05-2 m) | crease-made sea flips (h_pre vs B + L), alpine / coast | rim binds coast | faded land % coast | cuts, coast binds, cross | wet test |
|---|---|---|---|---|---|---|
| `e`, 10 m (step 0) | 0.841 / 0.625 | 1,644 / 70,718 | 1 | 5.3 | 0 | 0 differ |
| `B + L`, 10 m | 0.684 / 0.214 | 2,325 / 87,678 | 1 | 2.1 | 0 | 0 differ |
| `B + L`, 2.5 m | 0.878 / 0.514 | 1,173 / 67,552 | 0 | 3.5 | 0 | 0 differ |

- On the coast `B + L` stands lower than `e` (relief channels and the change), so a 10 m split on it hands the low coast back to the creases: more crease-made flips and a coast of creases rather than relief.
- The flips are ADR 0098's creases under the coast blend (unpinned here, `pin = 0`); the relief causes none (cross 0). They are the coast's existing behaviour and depend on the split width only.
- Pick: `B + L` with `split_m = 2.5 m`: ADR 0144's land definition, fewer flips than step 0, more relief on the coast.

## Recommended spec values
| item | value |
|---|---|
| shore band | `band = max(0.5 m, 1.125 A_neg)`, `A_neg = relief_scale x sum_i s_i r_i neg_i` (the proven negative bound) |
| noise bound | `N = 1.85 x 1.036354` (round up to 1.9173); fBm term `A x 2 sum a x inv_norm x N` |
| gully bound | `[-0.6587 G, G]` |
| stamp bound | `sqrt 3 x A x [min e, max e]`, min and max per family stored with the pack (in its hash) |
| cap bounds (GEN-203) | `[-max_i neg_i, max_i pos_i] x relief_scale` over the recipes present in the cap |
| lake reach | the nearest bowl cell within 3 cells; weight 1 within 2 cells, `1 - smoothstep(2, 3, d)` beyond |
| safety net gate | binds <= 5 per 10^6 land points, none deeper than 0.1 m |
| land split | `f = smoothstep(sea, sea + 2.5 m, B + L)` |
| wet test (GEN-205) | reads `h_pre` (step 0; bit-equal here in every row) |
| driver alignment gate | slope-driver alignment <= the stored change's own + 0.05 per region, until the region bake's lattice is fixed |

## Left open
- The four-fold part of the stored change on slopes over 15 deg: stage not located (K5 regional forms, K6 8-connected channels, or K7's deposition); needs a region bake with stage dumps.
- The K7 B-spline read: measured on synthetic data only; a region re-bake measures it on the world (owner approval for a bake).
- The stamp bound is 1.5 x the measured extreme; a soft-clipped pack would halve the rock band.
- Rule 2 still lets 1 point per 400 k bind (0.04 m); 0 is not reachable with a continuous reach.
- No GPU, window or perf runs; no look sheet.
