# S-Erosion-10 E1 step 0: shore fade, slope source, dimples (SPIKE-166 follow-up, spike branch only)

Date: 2026-12-17
Code: `spike/local-relief` (this commit and its parent): run keys `shore`, `shore_band_m`, `shore_band_mult`, `shore_amp`, `shore_net`, `wet_pre`, `slope_read`, `relief_scale` (`crates/generators/src/local_relief.rs`); `ErosionField::shore_eval`, `nearest_bowl`, `slope_parts` (`erosion.rs`); `ErosionLayer::change_gradient_lap_smoothed` (`erosion_layer.rs`); probe tasks `shore`, `strips`, `strips-regions`, `dimples`, `line`, `slope-cost` (`crates/app/examples/relief_probe.rs`).
World: `C:/DEV/SeriousPlanetData/tmp/ag2/sgt7-rebake/regions.toml`, seed 14, recipes `spikes/local-relief/recipes-r2.txt` (noise unless a row says stamps). Raw tables: `raw/e1s0-*.md`. Probe outputs: `C:/DEV/SeriousPlanetData/tmp/serosion10-e1s0/`.
Machine: heavy lock; shared with the explorer lane (idle during the runs); timings not a quiet measurement.

## Summary
| task | result |
|---|---|
| (a) shore fade | 0 bowl lifts, 0 sea crossings, 0 coast binds in every fade variant; net binds 0 on all four regions except 2-3 points (0.08-0.14 m) in the coast region, all inside the lake reach's fade-out (reach weight < 1). The round-1 guard (unpinned) binds 4-305 rim points, lifts 16-436 bowl points and lets the relief cross the sea at 69,835 coast points. |
| (a) band rule | `band = max(0.5 m, 1.5 A_bnd)` (A_bnd: the point's blended hard amplitude bound, below): 0 binds outside the reach fade-out, faded land 0-4.6 %. A multiple of the nominal amplitude fails (relief reaches 3.5-4.2 x A_nom). Stamps need about 1.9 x (relief reaches 1.70 x A_bnd). |
| (a) wet test | with the relief in the five-point surface the halo weight changes at 441-448 alpine and 267-936 coast points of 7,264-20,000; with the sea wet test reading `h_pre` the weights are bit-equal to relief off at every point (0 of 58,886). |
| (b) fins, lines | confirmed: the slope driver from the plain read (GEN-188) draws face-axis strips and one-pixel slope ridges; the smoothed read (GEN-205) removes them. Slope driver alignment +0.36 to +0.72 -> -0.06 to +0.42; rock weight across-line phase modulation 2.9-6.9 -> 1.4-2.6 (0.5 m crops). Cost per height: no increase (5.63 -> 5.39 us, one thread). |
| (c) dimples | confirmed: 7 of 7 dimples picked off frame 38661 project 0.9-5.9 m from a layer cell centre (phase <= 0.05 cell); the pin field's minima sit at centres (mean 0.004-0.005 cell, 100 % within 0.1 cell); pin = 0 removes them. |

## (a) Shore fade (ADR 0144 point 6)
### Rule as prototyped
- `h_pre`: the ground without the relief (base, crease share under the coast blend, faded change; `compose` with the relief term 0).
- Sea: `s_sea = smoothstep(0, band, h_pre - sea)`, 0 at and under the sea.
- Lakes: the bowl cell nearest the point within 2 layer cells (F13: the nearest bowl's lake, ties to the lower level), distance `d` from the point to the cell's square; reach weight `wr = 1 - smoothstep(1, 2, d)`; `s_lake = 1 - wr (1 - smoothstep(0, band, h_pre - level))`.
- Relief drawn: `fade = s_sea * s_lake` times the relief; safety net `h = max(h, level)` where `h_pre >= level` (sea and lake), binds counted.
- Band rules tried: fixed 0.5-8 m; `mult x A_nom` (A_nom: the blend's share x driver response x (amplitude + gully depth), summed over recipes); `mult x A_bnd` (A_bnd: the same with the fBm's factor `2 sum a / sqrt(sum a^2)`, the bound if every noise value lay within 1).
- All with `pin = 0` (ADR 0144 point 5), the slope from the plain read unless named.

### Counts (400,000 random points a region; `raw/e1s0-shore-r1.md`, `raw/e1s0-shore-r2.md`)
- Lake zone: a bowl cell within 2 cells. Rim: lake-zone points with `h_pre >= level`. Lift: a bowl-cell point with `h_pre < level` drawn above the level. Coast: `h_pre` 0-20 m above the sea; flat coast 0.05-2 m. Cross: drawn ground and `h_pre` on different sides of the sea.
- Region sizes: rim 204 / 30,212 / 8,397 / 10,561 (alpine / hills / piedmont / coast); bowl points 525 / 49,245 / 10,652 / 14,492; coast 4,380 / 4,183 / 2,396 / 81,345; flat coast 387 / 412 / 292 / 13,758.

| variant | rim binds (alpine / hills / piedmont / coast) | worst rim cut m | lifts (sum) | coast binds (sum) | cross (sum) | faded land % (hills / coast) |
|---|---|---|---|---|---|---|
| round-1 guard, unpinned | 110 / 53 / 4 / 305 | 24.48 | 527 | 71,500 | 71,207 | - |
| fade, band 1 m | 0 / 4 / 0 / 3 | 0.27 | 0 | 0 | 0 | 5.6 / 4.7 |
| fade, band 2 m | 0 / 0 / 0 / 2 | 0.08 | 0 | 0 | 0 | 5.6 / 6.5 |
| fade, band 4 m | 0 / 0 / 0 / 1 | 0.07 | 0 | 0 | 0 | 5.7 / 10.2 |
| fade, band 8 m | 0 / 0 / 0 / 0 | 0 | 0 | 0 | 0 | 5.9 / 17.3 |
| fade, max(0.5, 1.125 A_nom) | 0 / 17 / 2 / 32 | 0.36 | 0 | 52 | 0 | 5.6 / 3.8 |
| fade, max(0.5, 2 A_nom) | 0 / 5 / 0 / 14 | 0.23 | 0 | 22 | 0 | 5.6 / 3.9 |
| fade, max(0.5, 1.125 A_bnd) | 0 / 0 / 0 / 3 | 0.09 | 0 | 0 | 0 | 5.6 / 4.2 |
| fade, max(0.5, 1.5 A_bnd) | 0 / 0 / 0 / 2 | 0.08 | 0 | 0 | 0 | 5.6 / 4.6 |
| fade, max(0.5, 1.5 A_bnd), smoothed slope | 0 / 0 / 0 / 2 | 0.08 | 0 | 0 | 0 | 5.6 / 4.6 |
| stamps, fade, band 4 m | 0 / 0 / 0 / 3 | 0.14 | 0 | 0 | 0 | 5.7 / 10.2 |

- The round-1 guard row runs with `pin = 0`, so its coast numbers also hold the unpinned crease share in the 10 m coast blend on `e`; the fade rows hold the same creases inside `h_pre`, so their counts are the relief's alone.
- Every remaining bind of every fade variant (r2 run) lies where the reach weight is under 1 (`2 (0; 2 reach<1)` in the raw table): the reach fade-out lets the relief back in on ground still within the band of the level. 0 binds on steep rims (slope over 20 degrees) in every fade variant.
- "faded land %" in hills (5.6 %) is the bowl ground under the level (relief 0 by design), the same for every band; on the coast region it grows with the band (the calm strip along the shore).
- Relief against the amplitude estimates (most negative relief over the estimate, land points): noise 3.50-3.65 x A_nom, 1.27-1.32 x A_bnd; stamps 3.83-4.24 x A_nom, 1.45-1.70 x A_bnd. A_nom is no bound; A_bnd is short by 32 % (noise) and 70 % (stamps): the noise values exceed 1 (the basis' true maximum, not derived here) and the stamp exemplars exceed unit RMS several times.
- Shelf: the net bound on 0-3 points of 400,000 a region (0.08-0.14 m deep, all in the reach fade-out); no shelf at the level is drawn in normal ground. The flat coast (0.05-2 m above the sea, 13,758 points) has 0 binds with every band, because the relief is faded to 0 at the waterline rather than cut.

### GEN-205's sea wet test (halo weight at coast and lake-zone points, against relief off; `raw/e1s0-shore-*.md`, wet table)
| five-point surface read | alpine | hills | piedmont | coast |
|---|---|---|---|---|
| drawn plain surface with the relief (any band, and the round-1 guard) | 441-448 of 7,264 differ | 0 of 20,000 | 0 of 11,622 | 267-936 of 20,000 differ |
| `h_pre` (the relief left out, `wet_pre = 1`) | 0 | 0 | 0 | 0 |

- With the fade the relief never moves ground across the sea level (cross 0), so a direct read is wet exactly where `h_pre` is under the sea; TEST-189's falsifier count cannot change. The wet test's corner read, if it keeps the drawn surface, does change (cells near sea + margin/4 flip; max |dw| 1.0); reading `h_pre` leaves it bit-equal.

### Recommendation for the spec (shore)
1. Fade on `h_pre - level` with `band = max(0.5 m, 1.125 x A_neg)`, `A_neg` the point's negative bound of the blended relief: share x response x each term's proven negative bound. Until a term's bound is proven, the measured factor stands in: `1.5 x A_bnd` for noise (1.125 x 1.32), about `1.9 x A_bnd` for stamps (1.125 x 1.70). A fixed band of 2 m also gives 0 binds here, but only because the shore recipes are meadow (0.6 m); it fails F3 for rock at a shore.
2. The lake level is the nearest bowl cell's lake within 2 cells (F13). The reach fade-out must not re-admit the relief under the band: the remaining binds all sit there. Candidate (not measured): fade the reach on the bowl distance only where `h_pre - level >= band`, or keep `wr = 1` over the whole 2-cell reach and end it where the ground is above `level + band`.
3. Keep the net; gate "net binds <= a few points in 10^6, none deeper than 0.15 m" or fix item 2 and gate 0.
4. GEN-205's sea wet test reads `h_pre` (the relief left out): measured bit-equal to relief off; the fade guarantees no relief-made water.

## (b) Fins and straight lines: the slope source
### Places (camera from the path file's last sample, ray from the centre pixel; camera altitude checks against the field to 0.1 m)
| frame | look point lat, lon | face, layer cell x / y | distance m |
|---|---|---|---|
| 12418 | -37.365351, -162.403135 | 1, 68372.47 / 6883.80 | 446 |
| 13341 | -37.367893, -162.403594 | 1, 68371.97 / 6881.07 | 495 |
| 51129 | -37.097370, -163.659580 | 1, 67000.10 / 7383.71 | 684 |

### Mechanism (measured on a face-x line through the f13341 fin, `raw/e1s0-fin-line.txt`)
- The plain read is C1, its gradient C0: the cross pass's slope `harmonic_slope(a, b)` switches branch where a difference of two rows' values changes sign, at a fixed `fx` for the whole cell column. The gradient kinks along that straight face-axis line.
- On the line: bake slope constant 0.0695; the layer's plain gradient 0.5475 -> 0.5905 -> 0.5427 over 3.5 m (a ridge starting with a kink at x = 68371.977), the total slope 31.5 -> 33.3 -> 31.3 degrees; the smoothed read's gradient 0.4705 -> 0.4691, smooth.
- The rock weight ramp 22-34 degrees, cubed by the contrast blend (`blend_power = 3`), turns 1.7 degrees into a large weight step; the amplitude response (20-45 degrees) and the gully share follow the same slope: a straight thin rock strip = the fin. The material (final slope, ADR 0138) follows the relief's edge.
- Strips also run along cell-centre lines (the monotone slope's flats at extrema): the 1.5 m crops' peak phase sits at 0.03 / 0.97 (centre line); the 0.5 m crops' at 0.47 (a mid-cell branch line) at f13341 and f51129.

### Strip statistics (`raw/e1s0-strips*.md`)
- align: `sum |g|^2 cos 4 theta / sum |g|^2` of the field's gradient against the face axes (0 isotropic). mod x: across-line gradient energy binned by the phase in the layer cell (16 bins), highest bin over the mean (about 1-1.5 for a field without strips at this sample size).

| place (256 m at 0.5 m) | slope align plain / smoothed | slope mod x plain / smoothed | rock weight align plain / smoothed | rock weight mod x plain / smoothed |
|---|---|---|---|---|
| f12418 | +0.446 / +0.421 | 3.49 / 1.45 | +0.082 / -0.139 | 2.90 / 1.48 |
| f13341 | +0.718 / +0.376 | 3.36 / 2.14 | +0.536 / -0.212 | 5.74 / 1.41 |
| f51129 | +0.361 / +0.068 | 3.29 / 1.82 | +0.574 / no rock | 5.80 / - |
| f47911 | +0.632 / +0.185 | 4.64 / 1.42 | +0.534 / -0.210 | 6.91 / 2.59 |
| piedmont | +0.364 / -0.059 | 1.60 / 1.73 | no rock | - |

| place (768 m at 1.5 m) | slope align plain / smoothed | rock weight align plain / smoothed | rock weight mod x plain / smoothed |
|---|---|---|---|
| f12418 | +0.491 / +0.179 | +0.347 / +0.160 | 2.04 / 1.53 |
| f13341 | +0.632 / +0.370 | +0.495 / +0.225 | 2.49 / 1.87 |
| f51129 | +0.405 / +0.035 | +0.452 / no rock | 3.98 / - |
| f47911 | +0.550 / +0.046 | +0.466 / +0.204 | 2.98 / 1.99 |

- Regions (40,000 random points each, 5-point stencils): slope driver alignment +0.42 to +0.53 plain, +0.14 to +0.39 smoothed; energy share at the centre lines 1.2-1.8 x even (plain), 0.9-1.5 x (smoothed). The rock-weight row is too sparse there (few points on the ramp) to read.
- The relief term itself is not axis-aligned in either variant (-0.08 to +0.09).
- The smoothed slope still shows some alignment (up to +0.42): the bake's gradient and the B-spline's tensor form; not investigated.

### Crops (`images/`, columns per variant: hillshade sun 55 degrees up, slope driver 10-45 degrees, rock weight 0-1; red dots: layer cell-centre lines; left three plain read, right three smoothed)
- `e1s0-strips-zoom-f13341.png` (256 m at 0.5 m): the knife-thin slope ridge and its rock strip on the plain side; neither on the smoothed side.
- `e1s0-strips-zoom-f12418.png`, `e1s0-strips-zoom-f51129.png`: the same at the other fin and line frames.
- `e1s0-strips-f12418.png`, `e1s0-strips-f13341.png`, `e1s0-strips-f47911.png` (768 m at 1.5 m): cell-block slope and rock patches with straight edges (plain) against smooth blobs (smoothed).

### Cost (one thread, 180 x 180 heights at 2 m around f47911, warm; `cost` task; machine shared)
| variant | us a height |
|---|---|
| main | 4.69 |
| noise, plain slope | 5.63 |
| noise, smoothed slope | 5.39 |
| noise, shore fade (band 2 m) | 5.87 |
| noise, shore fade, smoothed slope | 5.74 |

- The smoothed slope's analytic gradient and Laplacian (one 16-tap pass) replace four monotone reads: no increase; three rounds: plain 5.63 / 5.67 / 5.68, smoothed 5.39 / 5.52 / 5.40, main 4.69 / 4.69 / 4.75 us (`raw/e1s0-cost.txt`).

### Recommendation for the spec (slope source)
1. The relief's point drivers (slope, curvature, fall line, gully share, amplitude response) read the layer change's smoothed read (GEN-205's cubic B-spline, C2: analytic gradient and Laplacian), not the plain read.
2. Gate: the slope driver's four-fold alignment and the rock weight's across-line phase modulation over the bench, against the smoothed baseline here (alignment <= 0.45; modulation <= 2.6 at 0.5 m).
3. Open: the drawn surface and the material still use the plain read near water (GEN-205) and the material reads the final slope; the plain read's mid-cell kinks can still switch the material on a steep slope near water. Not measured.

## (c) Dimples (frames 38661, 48076)
- Projection (vertical fov 60 degrees from the bundle, 1280 x 720, camera from the path file): 7 dimples picked off `frame-38661-clean.png` by eye land at layer cell phase -0.03 to +0.05, 0.9-5.9 m from a centre; nearest-neighbour spacing 83.0-117.5 m (cells 101.8 m; 83 m is a diagonal pick across a perspective-compressed row).
- Pin field (round-2 local pin minus `pin = 0`, 512 m at 1 m): RMS 0.093 m (38661) and 0.102 m (48076); minima under -0.1 m: 7 and 13, mean distance to a centre 0.005 and 0.004 cell, 100 % within 0.1 cell, median spacing 101.0 and 83.0 m. Dents and bumps of radius about 0.2-0.4 cell sit at every centre (the right panel of `images/e1s0-dimples-f48076.png`).
- `pin = 0` removes them by construction (the difference field is the pin); ADR 0144 point 5 already drops the pin on land.

## Left open
- The lake reach's fade-out (2-3 binds a region, coast only): a rule that never re-admits relief under the band (item (a) 2).
- The noise basis' and the stamps' true negative bounds (measured 1.32 x and 1.70 x the estimate).
- The crease/relief split still runs on the bake base `e` over 10 m (prototype); ADR 0144 point 1 sets land by `h_pre`; not changed here.
- Residual alignment of the smoothed slope (+0.14 to +0.42 in regions).
- No GPU, window or perf runs; no look sheet.
