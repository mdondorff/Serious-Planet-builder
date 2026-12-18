# S-Erosion-10 E1 Stop A: provenance, spike probes, slope bound (tasks 1, 2 and 4.4 of `local-relief-cpu`; spike branch only)

Date: 2026-12-18 (owner "go" for Stop A, 2026-12-18; lead subagent of opus-architect).
Code: `spike/local-relief` at this commit: run keys `split_read`, `net_rule`, `driver_read` and the honoured `pin` in the shore path (`local_relief.rs`, `erosion.rs`: `shore_eval`, `crease_interpolant`, `crease_centre`, `bspline_base`); probe task `shore-a` and B_s rows of `align` (`crates/app/examples/relief_probe.rs`); example `slope_bound` (`crates/generators/examples/`); `global::c1_node` made `pub(crate)`.
World: `C:/DEV/SeriousPlanetData/tmp/ag2/sgt7-rebake/regions.toml`, seed 14, recipes `spikes/local-relief/recipes-r2.txt`.
Raw tables: `raw/e1s0c-*`. Probe outputs: `C:/DEV/SeriousPlanetData/tmp/serosion10-e1a/`.
Machine: explorer lane on light parser work (#255); no GPU, window or perf run; the timing row ran in a quiet window (OPEN/CLOSED in `lanes/explorer.md`).

## Summary
| item | number | expected | verdict |
|---|---|---|---|
| A1 provenance (CON-27) | no copied third-party source; 3 published techniques and 1 public-domain hash parameter set to record | no copied source | pass |
| 2.2 bowl lift | 0 of 74,914 bowl points (4 regions; noise, stamps, both driver reads) | 0 | pass |
| 2.2 post-net cuts, `w_r = 1` and at the sea | 0 | 0 | pass |
| 2.2 pre-net binds, noise | 0 per 10^6 land points | <= 5, none > 0.1 m | pass |
| 2.2 pre-net binds, stamps, C1 drivers | 1 of 240,106 land points (4.2 per 10^6), 0.014 m | <= 5, none > 0.1 m | pass |
| 2.2 pre-net binds, stamps, `B_s + L_s` drivers | 1 of 240,106 (4.2 per 10^6), 0.105 m | <= 5, none > 0.1 m | off (depth, by 5 mm; one point; raw exemplars) |
| 2.2 steep rims (> 20 deg) | 457-467 rim points; 0 binds | 0 binds | pass |
| 2.2 steep coasts (> 20 deg) | 11 coast points in all regions; 0 binds | 0 binds | pass, weak sample |
| 2.3 `f` pin on / off (plain read) | 0 of 1.6 M points differ in bits | bit-equal | pass |
| 2.3 wet test vs relief off, pin on | 0 of 60,204 weights differ | 0 | pass |
| 2.3 cuts, lifts, pin on | 0, 0 | 0, 0 | pass |
| (i) max abs `f` plain - `f` halo-blended, coast strip | 0.0299 (pin on), 0.0196 (pin off) | near-equal | pass |
| (i) coast relief share mean, plain / halo-blended | 0.5980 / 0.5980 (pin on); 0.8781 / 0.8781 (pin off) | near-equal | pass |
| (ii) slope-driver alignment, `B_s + L_s` - stored change's own | +0.025 / +0.003 / +0.013 / +0.013 (alpine / hills / piedmont / coast) | <= +0.05 | pass |
| (ii) rock-weight modulation, 0.5 m crops | max 2.30 (x and y) | <= 2.6 | pass |
| owner add-on: 1-thread cost of `B_s + L_s` | 5.73 us least of 3 (+6.3 % on step 0's 5.39; +5.9 % on this window's baseline median 5.41) | 5.39 us, within about +10 % | pass (noisy window, below) |
| 4.4 `G_N` | proven <= 3.80 (interval branch and bound); numeric maximum 3.75 (at the cell centre) | 3.75 numeric | proven with margin |
| 4.4 `S_i` rock noise / stamps | 19.4 (87.0 deg) / 14.2 clipped, 20.4 raw (86.0 / 87.2 deg) | - | a 35-45 deg refusal refuses the default rock recipe |

## 1. Provenance of the spike code (task 1, CON-27)
### Method
- Files: every file `spike/local-relief` adds or changes under `crates/` and `xtask/` against its merge base with `origin/main` (`git diff origin/main...HEAD`): 17 files, 5,183 lines added.
- Read in full: `crates/generators/src/local_relief.rs`; the `erosion.rs` diff (1,039 lines: shore fade, drivers, node lattice, stamps' fall line, local pin); the `erosion_layer.rs` diff (the smoothed and plain gradient and Laplacian reads); `crates/render/src/local_relief.wgsl`; the small diffs (`height_fields.rs`, `lib.rs`, `bake/route.rs`, `worldfield.rs`, `streamperf.rs`, `render/src/lib.rs`, `oracle_all.rs`, `xtask/src/lookcompare.rs`).
- Skimmed: `crates/render/tests/oracle_local_relief.rs`, `crates/app/examples/relief_probe.rs`, `crates/generators/examples/{carve_align,exemplars,relief_bounds}.rs` (probe and test harness code; the port takes none of it).
- Searched the diff for licence and attribution markers (`copyright`, `licen[cs]e`, `MIT`, `Apache`, `GPL`, `BSD`, `http`, `github`, `shadertoy`, author names, `adapted`, `ported from`, `based on`, `taken from`, `copied`): no match in added lines.
- Compared distinctive constants with `origin/main`.

### Finding
| item | where | origin | status |
|---|---|---|---|
| integer hash: multipliers `0x8da6b343`, `0xd8163841`, `0xcb1ab31f`, `0x9e3779b9`; finalizer shifts 16/15/16 with `0x7feb352d`, `0x846ca68b` | `hash3`, `lr_hash` (WGSL) | the finalizer is the published "lowbias32" parameter set (C. Wellons, hash-prospector, public domain); the same function is on main in `crates/generators/src/surface_material.rs` (ADR 0138 records "integer-hash noise ... written here") | parameters, not copied source; record the source line in the port |
| gradient noise: quintic fade `6t^5 - 15t^4 + 10t^3`, the 12 edge gradients padded to 16 with `(1,1,0), (-1,1,0), (0,-1,1), (0,-1,-1)` | `perlin_cf`, `lr_perlin` | K. Perlin, "Improving Noise", SIGGRAPH 2002 (a published technique; the table is the paper's) | technique; own code with an analytic derivative; record the source |
| hex tiling with three taps and a variance-preserving blend | `hex_taps`, `stamp_relief`, `lr_stamp_probe` | Heitz and Neyret 2018 (ADR 0144's licence section); the code uses axial hex coordinates, `b^4` weights and per-vertex turns, not the paper's skewed-grid listing | technique, recorded in ADR 0144 |
| derivative damping `1 / (1 + k |D|^2)` and domain warp | `noise_relief_plan_with` | known techniques of procedural terrain (derivative-weighted fBm, domain warping) | technique; record the source in the port's design notes |
| cubic B-spline and Catmull-Rom weights; MFD routing, stream power, diffusion in the exemplar generator | `erosion_layer.rs`, `make_exemplar_with` | textbook | no record needed |

- No copied third-party source, no licence text, no third-party comment found. No stop.
- CON-27 asks that adopted algorithms record their sources where appropriate: the port's design notes should name Perlin 2002 (gradient noise and its table) and the lowbias32 finalizer, as ADR 0144 names Heitz and Neyret.

## 2. Spike probes (task 2)
### Configuration
- Spec configuration (GEN-230, GEN-234): split on `B + L` over 2.5 m read plain (`split_read = 1`), crease share pinned (`pin = 1`: `(1 - f)(c - I(c))`, `I` GEN-187's interpolant of the crease at the four layer centres, cube-edge cross-fade as the layer's stencil), lake reach rule 2, band `max(0.5 m, 1.125 A_neg)` (proven bound), net `h += w max(0, min(h_pre, level) - h)` with binds counted before it (`net_rule = 1`), sea wet test on `h_pre` (`wet_pre = 1`), smoothed slope source (`slope_read = 1`).
- Point drivers: the C1 base's central difference over 3 bake cells plus `L_s` (step 0, `driver_read = 0`), or GEN-231's `B_s + L_s` (`driver_read = 1`: the cubic B-spline of the bake's 4 x 4 stencil with analytic gradient and Laplacian, no cube-edge cross-fade: interior regions only).
- 400,000 random points a region (salt `0x6775`, step 0b's points); the first variant of each run is the reference of the `f` bit test and the wet test.
- Classes: land `h_pre >= sea`; rim: lake zone (`w_r > 0`) with `h_pre >= level`; steep: the pre-relief slope driver over 20 deg; coast `h_pre` 0-20 m over the sea, flat coast 0.05-2 m; bind before the net; cut after it.

### 2.2 Shore probe (`raw/e1s0c-shore-noise-spec.md`, `raw/e1s0c-shore-stamps-spec.md`)
| method, drivers | region | land | rims steep / flat | rim binds steep / flat (worst m) | lake cuts `w_r = 1` / `< 1` (worst m) | bowl pts / lifts | coast flat / steep | coast binds | sea cuts | binds per 10^6 land |
|---|---|---|---|---|---|---|---|---|---|---|
| noise, C1 | alpine | 399,893 | 0 / 332 | 0 / 0 | 0 / 0 | 525 / 0 | 1,182 / 2 | 0 | 0 | 0 |
| noise, C1 | hills | 399,967 | 409 / 31,327 | 0 / 0 | 0 / 0 | 49,245 / 0 | 404 / 6 | 0 | 0 | 0 |
| noise, C1 | piedmont | 399,965 | 48 / 8,769 | 0 / 0 | 0 / 0 | 10,652 / 0 | 283 / 3 | 0 | 0 | 0 |
| noise, C1 | coast | 240,106 | 0 / 11,490 | 0 / 0 | 0 / 0 | 14,492 / 0 | 74,259 / 0 | 0 | 0 | 0 |
| noise, `B_s + L_s` | all four | as above | 467 rims steep in all | 0 / 0 | 0 / 0 | 74,914 / 0 | as above | 0 | 0 | 0 |
| stamps, C1 | alpine, hills, piedmont | as above | as above | 0 / 0 | 0 / 0 | 0 lifts | as above | 0 | 0 | 0 |
| stamps, C1 | coast | 240,106 | 0 / 11,490 | 0 / 1 (0.014) | 0 / 1 (0.014) | 14,492 / 0 | 74,259 / 0 | 0 | 0 | 4.16 |
| stamps, `B_s + L_s` | alpine, hills, piedmont | as above | as above | 0 / 0 | 0 / 0 | 0 lifts | as above | 0 | 0 | 0 |
| stamps, `B_s + L_s` | coast | 240,106 | 0 / 11,490 | 0 / 1 (0.105) | 0 / 1 (0.101) | 14,492 / 0 | 74,259 / 0 | 0 | 0 | 4.16 |

- Bowl lift 0, cuts where `w_r = 1` 0 and sea cuts 0 in every row: the net and the bowl rule hold by construction and by count.
- The one bind (stamps, coast region) sits on a flat rim in the reach's fade (`w_r < 1`); the net raises it by the share `w_r` only, so a partial cut of 0.014 m (C1 drivers) or 0.101 m (`B_s + L_s`) remains, as GEN-234 allows and bounds by the bind gate.
- The `B_s + L_s` row's bind is 0.105 m deep: over the gate's 0.1 m by 5 mm. Raw exemplars (rock to -6.95 RMS); GEN-233's soft clip halves the rock stamps' negative bound and changes the band with it, so this row does not predict the port's count.
- Steep rims: 457 (C1) and 467 (`B_s`) rim points over 20 deg, all in hills and piedmont; 0 binds. The regions hold 11 coast points over 20 deg in all: the cliff-coast check is weak here (no cliff coast in the bench regions); TEST-241's synthetic cliff fixtures carry it.
- Pre-net binds at most 1 per region: 4.2 per 10^6 land points in the coast region, 0 elsewhere (expected <= 5).

### 2.3 Sanity check 2: the crease share's pin (`raw/e1s0c-shore-noise-spec.md`, `raw/e1s0c-shore-noise-halo.md`)
| split read | variant against the reference (pin on, relief off) | `f` differs (of 1.6 M) | wet test differs (of 60,204) | cuts / lifts / binds |
|---|---|---|---|---|
| plain (GEN-230) | relief on, pin on | 0 | 0 | 0 / 0 / 0 |
| plain | relief on, pin off | 0 | 791 (coast; the pin moves `h_pre`) | 0 / 0 / 0 |
| plain | relief on, pin on, `B_s + L_s` drivers | 0 | 0 | 0 / 0 / 0 |
| halo-blended (step 0b) | relief on, pin on | 0 | 0 | 0 / 0 / 0 |
| halo-blended | relief on, pin off | 142 (coast) | 791 | 0 / 0 / 0 |
| halo-blended | relief off, pin off | 142 (coast) | 791 | 0 / 0 / 0 |

- With the plain read `f` has the same bits with the pin on and off at every point: design.md (a) holds by count.
- With step 0b's halo-blended read the pin moves `f` at 142 coast points: the pin flips wet flags, the halo weights move, and the halo read carries that into `f` (design.md's numerics finding 3, now measured).
- With the pin on, the wet test is bit-equal to its relief-off reference in all four regions (design.md (b)); the 791 differences of the pin-off rows are the pin's own effect on `h_pre`, not the relief's.
- The pin-off rows with the halo read reproduce step 0b's `B + L`, 2.5 m row (flat coast 9,462 points, coast relief share 0.878 / 0.514).
- The pin changes the coast picture: the pinned crease is calmer, so `h_pre` clusters at `B + L`, and the coast region's flat coast (0.05-2 m) grows from 9,462 to 74,259 points, land from 177,979 to 240,106; the mean relief share on the coast strip falls from 0.878 to 0.598 (flat coast 0.514 to 0.243). Not a gate; a look question for the coast (more of it lies in the 2.5 m split).

### Departure (i): `f` on the plain read against step 0b's halo-blended read (coast strip, `h_pre` 0-20 m over the sea)
| pin | max abs delta f | relief share mean, plain / halo-blended | flat coast share (plain) |
|---|---|---|---|
| on | 0.0299 | 0.5980 / 0.5980 | 0.2434 |
| off | 0.0196 | 0.8781 / 0.8781 | 0.5142 |

- Near-equal: the coast strip lies within 3 cells of a wet sea cell, where the halo weight is mostly 0; the largest difference is 0.03 of the share, the means agree to 4 decimals. Away from the coast both reads give `f = 1`.

### Departure (ii): point drivers from `B_s + L_s`
Region alignment (`raw/e1s0c-align.md`: 40,000 land points a region over sea + 10 m; slope-of rows: the gradient of the slope magnitude, 5-point stencil 1.5 m along the face axes):

| region | stored change's own (smoothed layer alone) | step 0 driver (C1 diff + `L_s`) | `B_s + L_s` | `B_s + L_s` - own | `B_s` alone |
|---|---|---|---|---|---|
| alpine | +0.400 | +0.424 | +0.425 | +0.025 | +0.094 |
| hills | +0.243 | +0.245 | +0.246 | +0.003 | +0.457 |
| piedmont | +0.812 | +0.824 | +0.825 | +0.013 | +0.050 |
| coast | +0.142 | +0.129 | +0.155 | +0.013 | +0.260 |

- Gate (alignment <= the stored change's own + 0.05 per region): pass in all four regions.
- The slope-driver rows of `strips-regions` (all points with a driver, `raw/e1s0c-strips-regions.md`): +0.202 / +0.237 / +0.388 / +0.168 against step 0's +0.202 / +0.236 / +0.385 / +0.144.

Rock-weight modulation, 0.5 m crops (256 m squares; `raw/e1s0c-strips05.md`; mod: highest across-line phase bin over the mean, x / y):

| place | step 0 (smoothed, C1 diff) | `B_s + L_s` | slope align step 0 / `B_s` |
|---|---|---|---|
| f12418 | 1.48 / 1.65 | 1.19 / 1.60 | +0.421 / +0.572 |
| f13341 | 1.41 / 2.15 | 1.99 / 2.30 | +0.376 / +0.396 |
| f51129 | no rock | no rock | +0.068 / +0.250 |
| f47911 | 2.59 / 2.62 | 1.67 / 2.11 | +0.185 / +0.241 |
| piedmont | no rock | no rock | -0.059 / -0.041 |

- Gate (modulation <= 2.6): pass, largest 2.30. Step 0's baseline had 2.62 on the y axis at f47911 (step 0 reported x only).
- Finding: at crop scale the slope driver's four-fold alignment rises at three of five places (+0.06 to +0.18). The C1 difference spans 6 bake cells (3.7 km) and is nearly constant over a crop; `B_s` varies inside a bake cell (611 m) with the tensor B-spline's axis form (`B_s` alone: +0.457 in hills). The region gate does not see it; the crop sheets would.

### Owner add-on: 1-thread cost of the `B_s + L_s` driver read
Method: step 0's `cost` task (180 x 180 heights at 2 m around f47911, warm second pass, one thread), three rounds, quiet window 11:49-11:53 (`raw/e1s0c-cost.txt`).

| variant | round 1 | round 2 | round 3 | least | median |
|---|---|---|---|---|---|
| main | 4.68 | 4.76 | 3.02 | 3.02 | 4.68 |
| noise, smoothed slope, C1 difference (step 0: 5.39 / 5.52 / 5.40) | 5.41 | 4.73 | 5.47 | 4.73 | 5.41 |
| noise, smoothed slope, `B_s + L_s` | 5.80 | 5.73 | 5.73 | 5.73 | 5.73 |

- `B_s + L_s` against step 0's least 5.39: +6.3 %, within the expected +10 %.
- Against this window's baseline median 5.41: +5.9 %. Against its least 4.73: +21 %; that value and main's 3.02 are single low outliers (clock variation), not reproduced in the other rounds, so the least-of-3 rule is not reliable in this window.
- The spike's `B_s` reads 16 bake nodes once a stencil (thread-local last stencil) and keeps the C1 base's gradient for the crease; a port that drops the unused C1 difference for the drivers would save part of the cost.

## 3. Slope bound `S_i` (task 4.4)
### Definition
- `S_i` bounds `|grad v_i|` on the ground (metres per metre) at response 1: the recipe's noise or stamp value, with the point drivers frozen (the pre-relief gradient, its fall line and the gully share held fixed); weights, responses, split and fades are out (GEN-232).
- Lattice terms read the world point (3D metres; rotations orthonormal), so their gradients carry no face distortion; the stamps read the face plane.

### 3.1 `G_N`, the gradient bound of `perlin_cf` per lattice unit (before `PERLIN_SCALE` 1.85)
- `n(f) = sum_k W_k(f) (g_k . p_k)`, `W_k = prod_a w_a`, `w_a` = `fade(f_a)` or `1 - fade(f_a)`, `p_k = f - o_k`; the hash picks `g_k` from 12 edge vectors (16 entries, 4 repeated).
- `D_u n = sum_k g_k . v_k`, `v_k = (u . grad W_k) p_k + W_k u`.
- The bound takes every corner's gradient choice independently (the hash is treated as adversarial): `max_g g . v` over the edge vectors is the sum of the two largest `|v_a|` (`M(v)`). So `G_N = max over f, |u| = 1 of F(f, u)`, `F = sum_k M(v_k)`.
- `F` is even and 1-homogeneous in `u`: the maximum over the unit sphere equals the maximum of `F(f, w) / |w|` over the cube's faces `w_a = +-1`.
- Symmetries (the 12 vectors are closed under sign flips and axis permutations; `fade(1 - t) = 1 - fade(t)`): `f in [0, 1/2]^3` with `f_x <= f_y <= f_z`, and the three faces `w_a = 1`, cover every case.
- Branch and bound (`raw/e1s0c-gn_bnb.py.txt`): interval arithmetic on boxes of `(f, w)` (on `[0, 1/2]` `fade` and `dfade` are increasing; every interval sum and product widened by a relative 1e-12 plus 1e-15), the upper bound of `F / |w|` per box with `|w| >= sqrt(1 + min w_b^2 + min w_c^2)`; boxes under the target are discarded, the rest split along the widest side.

| target | result | boxes | best point value found |
|---|---|---|---|
| 3.90 | proven (every box under it) | 7,894,343 | 3.749551 |
| 3.80 | proven (every box under it) | 42,517,745 | 3.749950 |

- Lower bound: at `f = (1/2, 1/2, 1/2)`, `u` along an axis, each corner gives `0.46875`, sum 3.75 (each of the 8 corners takes `|v| = (0.109, 0.234, 0.234)`, `M = 0.469`).
- So `3.75 <= G_N <= 3.80`; with `PERLIN_SCALE`, `G = 1.85 G_N <= 7.030` per lattice unit (the numeric 6.9375 is the lower end).

### 3.2 The factors (each a bound, proof in one or two lines)
| factor | bound | why |
|---|---|---|
| basis derivative `B` | perlin 1; billow and ridged 2 | `d/dn (2 sqrt(n^2 + 0.01)) = 2 n / sqrt(n^2 + 0.01)`, under 2 in magnitude |
| basis value `N_B` | perlin 1.9173; billow, ridged 2.9399 | GEN-203 |
| octave gradient | `B G / c_o` per metre | lattice unit = `c_o` metres; the rotation keeps lengths |
| warp Jacobian `|J|` | `1 + W (sqrt 3 G / c_w + 2 sqrt 3 N / R)` | `p' = p + W T(d) w(p)`; `|grad w|_op <= sqrt(sum |grad n_i|^2) <= sqrt 3 G / c_w`; the tangent projector's derivative is at most `2 |w| / R`, `|w| <= sqrt 3 N` |
| damping value | in (0, 1] | `1 / (1 + k |D|^2)` |
| damping derivative | `|grad d_o| <= 0.6495 sqrt(k) |grad D_o|_op` | `|grad d| = 2 k |D| |grad D| / (1 + k |D|^2)^2`; `max_x 2 x / (1 + x^2)^2 = 9 / (8 sqrt 3)` at `x = 1 / sqrt 3` |
| accumulated slope | `|grad D_o| <= sum_{o' < o} A a_o' (B H / c_o'^2 + B G / c_o' |grad d_o'|)` | `D_o = sum A a d T(dv)`; product rule; `H` the noise's Hessian bound |
| Hessian `H` | `1.85 x 101.84` per lattice unit^2 | max row sum: diagonal `2 x 2 x 5.7735 + 2 x 3.75` (`max |fade''| = 5.7735`, `|g . p| <= 2`), off-diagonal `2 x 4 x 1.875^2 + 2 x 3.75`; sound, loose |
| fBm | `A 2 inv_norm sum_o a_o (B G / c_o + N_B |grad d_o|)` | product rule over the octaves |
| gully profile | `|profile'| <= 2.8444` | `1 / (2 sqrt(1.03) sqrt(t + 0.03))` at `t = 0` |
| gully wave | `|grad wave| <= (2 sqrt 3 x 1.875 + 2 pi x 1.3) / c_g = 14.663 / c_g` | corner weights' gradient: per axis `2 x 1.875`; the cosines: `2 pi freq |dirk|`, `freq < 1.3`, `|dirk| = 1`, weights sum to 1 |
| gullies | `G_m inv_gully_norm sum_g a_g 2.8444 x 14.663 / c_g` | chain rule; share frozen |
| noise recipe | `S = |J| (fBm + gullies)` | the warp moves both |
| stamp exemplar | `sqrt 3 sqrt(Du^2 + Dv^2) / texel` | a bilinear read's partials are at most the largest adjacent difference per axis; `sum wt / sqrt(sum wt^2) <= sqrt 3` |
| stamp hex weights | `E x 12 sqrt 3 / hh`, `hh = cell sqrt 3 / 2`, `E = max abs e` | weight part `sum_t e_t c_t`, `c_t = grad wt_t / sqrt(S2) - wt_t (sum_s wt_s grad wt_s) / S2^1.5`; `max sum |c_t| = 12 sqrt 3 / hh` at the centroid (`raw/e1s0c-stamp_factors.py.txt`); C1 across a triangle switch (the dropped vertex has `b^4 = 0` and zero gradient) |
| face plane | `L_face = 1.5` | the stamps read face-plane metres; the tangent warp's plane metric stretches up to 1.5 per ground metre (at the face corners; 1 at the centre) |
| stamp recipe | `S = A L_face (exemplar + hex weights)` | |

### 3.3 `S_i` of recipes-r2 (`raw/e1s0c-s_i.py.txt`, `raw/e1s0c-slope_bound.txt`; `G_N <= 3.80`)
| recipe, method | `|J|` | fBm (no damping derivative) | damping derivative | gullies or stamp parts | `S_i` | degrees |
|---|---|---|---|---|---|---|
| rock, noise | 2.786 | 1.780 | 2.812 | 2.370 | 19.39 | 87.0 |
| rock, noise, without the damping-derivative term | 2.786 | 1.780 | - | 2.370 | 11.56 | 85.1 |
| rock, noise, with the sub-12 m column (4 octaves to 1.24 m) | 2.786 | 4.707 | 19.594 | 2.370 | 74.30 | 89.2 |
| meadow, noise | 3.029 | 0.351 | 0 | 0 | 1.064 | 46.8 |
| meadow, noise, with the sub-12 m column | 3.029 | 0.606 | 0 | 0 | 1.835 | 61.4 |
| rock, stamps, raw exemplars | - | - | - | exemplar 13.73, hex 6.70 | 20.43 | 87.2 |
| rock, stamps, soft-clipped (GEN-233, `E` 3.5) | - | - | - | exemplar 10.82, hex 3.38 | 14.19 | 86.0 |
| meadow, stamps, raw | - | - | - | exemplar 0.50, hex 0.87 | 1.374 | 53.9 |
| meadow, stamps, soft-clipped | - | - | - | exemplar 0.50, hex 0.79 | 1.291 | 52.2 |
| billow with rock's numbers (not in recipes-r2; the `B''` term) | 2.786 | 3.559 | 33.905 | 2.370 | 110.97 | 89.5 |

- Measured (200,000 random points, central differences 0.05 m, a frozen 40 deg pre-relief gradient): rock noise max 1.235 (51.0 deg), p99 0.700 (35.0 deg), without gullies max 0.964 (44.0 deg); rock stamps (raw exemplars) max 5.40 (79.5 deg), p99 2.39 (67.3 deg); meadow noise max 0.256 (14.3 deg); meadow stamps max 0.305 (16.9 deg).
- The proven rock noise bound is 16 x its measured maximum: the warp's Jacobian (2.79) and the damping derivative's loose Hessian (2.81 before the warp, 7.8 of 19.4 after it) take the corners of every factor at once.
- The rock stamps are steep in fact, not only in the bound: p99 67 deg at response 1 (owner flight 2026-12-17: tiles held back over stamps). The steepness is in the exemplars (adjacent differences up to 2.9 RMS a 2 m texel).

### 3.4 The refusal question (not decided here; the owner decides refuse vs per-point cap)
| limit | `tan` | rock noise (19.4) | rock stamps clipped (14.2) | meadow noise (1.06) | meadow stamps clipped (1.29) |
|---|---|---|---|---|---|
| 35 deg | 0.700 | refused | refused | refused | refused |
| 40 deg | 0.839 | refused | refused | refused | refused |
| 45 deg | 1.000 | refused | refused | refused | refused |
| 50 deg | 1.192 | refused | refused | passes | refused (1.29) |

- A refusal at any limit from 35 to 50 deg refuses the default rock recipe, noise and stamps; at 35-45 deg it refuses meadow too (its warp Jacobian 3.03 takes 0.35 to 1.06).
- Without the damping-derivative term (a tighter Hessian bound would shrink it) rock noise is 11.6 (85.1 deg); with the warp left out (an unwarped rock recipe) 7.0: still refused at every sensible limit.
- So the refusal rule with proven bounds refuses recipes whose measured slopes are moderate (rock noise p99 35 deg). A per-point smooth cap acts on the drawn slope instead and needs no proof; the refusal stays useful only as a guard on absurd recipes (a limit near 89 deg).

### Numerics review (numerics-reviewer, 2026-12-18; findings folded in)
- `G_N` branch and bound: sound (reduction, symmetries, interval arithmetic, permutation filter); `perlin_cf` coverage and the rotation's length preservation: sound.
- High: for billow and ridged the accumulated-slope row missed `B''(n) dn dn^T` (`B''` up to 20 at `n = 0`): added (`bdd` in the script); a billow recipe with rock's numbers goes from 37 to 111. recipes-r2 uses perlin only, so its numbers stand. GEN-232's factor list must name `B''` and the basis value bound `N_B` in the damping term.
- Medium: `S_i` must loop over the compiled plan, including octaves outside `inv_norm` (the sub-12 m column takes rock noise to 74.3); the plan-based loop is the port's rule.
- Medium: the spike's `shared_warp` reads recipe 0's warp cell with recipe `i`'s `warp_m`; the port drops it (GEN-232 has no shared warp) or bounds `|J|` with plan 0's cell.
- Low: the stamp factors (12 sqrt 3 / hh, `L_face` 1.5) are grid maxima; the reviewer confirms both (12 sqrt 3 at the centroid analytically; 1.4999995 at the corner); the port takes them with an analytic proof or a margin.
- Low: the compiler reads the body radius, not 6,371 km (ADR 0108); the term is 2.3e-5 of `|J|`.
- Terms left out, each under 1e-3 relative: the tangent projector's derivative in `D` and in the gullies' `across`, lattice reads at `R` rather than `R + h`, the clamp of `Exemplar::at` (zeroes the gradient), 4-decimal statistics.

### Not covered by `S_i`
- The stamps' cube-edge blend (GEN-230: `sum w_f x_f / sqrt(sum w_f^2)` over 2 layer cells): its face weights' gradient times the value bound adds a term not in the spike (the spike has no cross-fade) and not in GEN-232's factor list.
- The face-plane factor `L_face`, the Hessian `H`, `B''` and `N_B` are not in GEN-232's list of factors: a recipe's `S_i` needs them; GEN-232 still cites `G_N = 6.9375` as not proven (now `1.85 x 3.80`).
- The variation of the frozen drivers (fall line, gully share) with the surface: it multiplies the gullies by the pre-relief curvature, unbounded in general.

## Left open
- The `B_s + L_s` stamps bind of 0.105 m (one point): rerun with GEN-233's soft-clipped pack in the port's TEST-241 bench.
- Crop-scale slope alignment of `B_s` (+0.06 to +0.18 at three places): look at the crop sheets of the port; a region gate does not catch it.
- Cliff coasts: the regions hold 11 coast points over 20 deg; the synthetic fixtures of TEST-241 must carry the check.
- `B_s` across a cube edge (the quintic cross-fade of GEN-231) is not prototyped; interior regions only.
- No GPU, window or perf runs; no look sheet.
