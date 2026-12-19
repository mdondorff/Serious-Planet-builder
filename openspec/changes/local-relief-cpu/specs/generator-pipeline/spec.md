## ADDED Requirements

### Requirement: GEN-230 Where a world has relief recipes, the local relief replaces the crease band on land
Where the erosion layer is read (GEN-112) on a body with a sea level and a relief recipe table (GEN-232), the erosion field SHALL draw `h = h_pre + F f R` and then apply the safety net of GEN-234:
- `B + L`: the stored surface: the base composed as GEN-099 composes it, without detail, plus the faded plain change (GEN-188, GEN-113); no halo weight, no crease, no relief;
- `f = smoothstep(sea, sea + 2.5 m, B + L)`: the relief share; `1 - f`: the crease share;
- `h_pre`: the ground without the relief: the base plus GEN-205's faded change (the halo-blended read), with the crease detail of GEN-109, pinned as GEN-187 pins it, times `1 - f`, composed as GEN-099 composes the detail; where `h_pre` stands under the sea while `B + L` stands over it (GEN-205's ramp), `s_sea = 0` (GEN-234) and no relief is drawn;
- `R`: the blended relief of GEN-232, added after the composition (not scaled by the relief factor `k`);
- `F`: the shore and river fade of GEN-234.
A world without a recipe table, and a body without a sea level, SHALL draw today's field bit for bit, with today's keys.

Verify: A
Status: planned
Source: ADR 0144 points 1, 4, 5 and 9 (accepted, owner 2026-12-17), S-Erosion-10 E1, SPIKE-166 (`spike/local-relief`: `results/e1-step0b.md` section 4, the split `B + L` over 2.5 m), owner 2026-12-18 (crease share pinned per ADR 0122 point 1), ADR 0098, ADR 0122, GEN-099, GEN-109, GEN-187, GEN-205, CON-05, CON-14, CON-29, CON-30
Detail:
- the split reads `B + L`, not `h_pre`: `h_pre` holds the crease share, so a split on it would read itself; it reads the plain change, not GEN-205's blended one, since the halo's wet test reads `h_pre` (GEN-205) and so `f`;
- `f` reads no halo weight, pin, crease or relief: `f` is a function of `B + L` alone (the same bits with the crease share's pin on or off) and C1, as the C1 base and the C1 plain read are;
- at and under the sea (`B + L <= sea`) `f` is 0, no relief is drawn and the height is `h_pre` with the whole crease detail, pinned (ADR 0098, ADR 0122 point 1);
- at every layer cell centre more than two cells from a cube edge the crease share's pinned detail is 0, so `h_pre` there is the base plus GEN-205's faded change (GEN-205's wet estimate reads it);
- `RELIEF_SPLIT_M` and the shore band's floor (GEN-234) are heights over a water level, not lengths tied to the body's radius (ADR 0108);

| constant | value | meaning |
|---|---|---|
| `RELIEF_SPLIT_M` | 2.5 m | the land split's width over the sea level |
| `LOCAL_RELIEF_VERSION` | 1 | the stage's version, in the field's keys |

- keys: `LOCAL_RELIEF_VERSION`, the hash of the recipe table's canonical text and the content hash of every stamp pack the table names (GEN-233) enter the field's inputs hash, and the implementation id carries `+localrelief` appended last (the relief channels' `+relief` is the earlier one); a world without a recipe table adds nothing;
- no process-global state: the recipes reach the field through the world definition alone; no environment variable, static or thread-local selects, scales or band-limits them; a memo is a pure cache (the same bits whether it held a value or not);
- cube edges and corners: `R`, the driver lattice (GEN-231) and the stamp tiling (GEN-232) cross every cube edge and corner without a step and without a calm band: the noise terms read the world point (no face); a face-plane term is cross-faded over the 2 layer cells next to the edge by face weights `w_f >= 0`, `sum w_f = 1`, each a smoothstep (C1) of the distance to the edge, one blend of the three faces at a corner (no nested pairs);
- the blend's form: the zero-mean relief terms of independent faces (the stamps' face results) take the variance-preserving `sum w_f x_f / sqrt(sum w_f^2)`, so the relief's variance is kept; correlated or non-zero-mean values (the driver lattice's node products, the node read's displacement) take the convex `sum w_f x_f`, so a weight stays in `[0, 1]` and the displacement within `NODE_JITTER`;
- the field stays a pure function of the direction, bit-exact on any thread count (CON-14); a batch equals single reads.

#### Scenario: A world without recipes
- **WHEN** a world without a recipe table, and a body with recipes but no sea level, are read at random directions, at cell centres and across cube edges
- **THEN** every height equals today's field bit for bit, and the inputs hash and implementation id are today's

#### Scenario: The split
- **WHEN** heights of a world with recipes are read where `B + L` runs from 1 m under the sea to 4 m over it, and at coast cells whose corner estimate lies within a quarter of GEN-205's margin of the sea
- **THEN** `f` equals `smoothstep(sea, sea + 2.5 m, B + L)` bit for bit, is 0 at and under the sea and 1 from 2.5 m over it, and every height where `B + L` is at or under the sea equals `h_pre` bit for bit

#### Scenario: Keys
- **WHEN** one recipe value, the recipe order, a stamp pack's content hash and the version change in turn, and two texts with the same canonical form are read
- **THEN** each change moves the inputs hash and the implementation id carries `+localrelief`, and the two equal canonical texts give one key

#### Scenario: Cube edges and corners
- **WHEN** a world with noise and stamp recipes is read at pairs of points 0.13 mm apart across every cube edge and at every corner, and the relief's RMS is taken in the 2-cell cross-fade band and in the band from 4 to 8 cells in, at constant node products of 1 and of 0.5 over 10^5 points each
- **THEN** no pair differs by a millimetre, every weight lies in `[0, 1]`, and the band's RMS is within 0.9 to 1.1 of the inner band's

### Requirement: GEN-231 The relief reads stage drivers at the point and on a fixed node lattice
A recipe's weight (GEN-232) SHALL read only the drivers of the Detail's table. Point drivers SHALL be read at the point from the C2 driver surface `B_s + L_s`: `B_s` the cubic B-spline read of the bake's base over its 4 x 4 lattice stencil, `L_s` the layer's smoothed read (GEN-205's `kernel_read`), both with analytic gradient and Laplacian; never the C1 base read or the plain read (GEN-188), whose gradients kink on their grids. Node drivers SHALL be read at the nodes of a fixed lattice of the layer's cells, as functions of the world definition and the node alone, and interpolated through a smooth noise-displaced kernel, so no answer depends on residency, partitioning or order (CON-29, CON-30). The nodes' reach SHALL be declared, and an edit's invalidation footprint SHALL widen by it. The drawn surface material SHALL never be an input.

Verify: A, B
Status: planned
Source: ADR 0144 points 2 and 3 (accepted, owner 2026-12-17), owner D4 and D5 (2026-12-17: keep the displaced B-spline read; the driver table with cube-edge cross-fade), SPIKE-166 round 2, `results/e1-step0.md` (b) (the plain read's C0 gradient draws face-axis fins; the smoothed read removes them), challenge review of ADR 0144 F7 (the reach), numerics review 2026-12-18 (the C1 base's Laplacian steps at bake lattice lines: drivers read `B_s`, a C2 read, with C2 cube-edge weights; not measured in the spike, which read the C1 base), GEN-119, GEN-205, GEN-220, GEN-221, WDEF-007, STRM-034, CON-29, CON-30
Detail:

| driver | read at | unit | source | without channels |
|---|---|---|---|---|
| `slope_deg` | point | degree | `atan` of the gradient of `B_s + L_s` | - |
| `curvature` | point | 1/m | the Laplacian of `B_s + L_s`, positive in a hollow | - |
| `height_over_sea_m` | node | m | `B + L` (GEN-230: base plus faded plain change) at the node minus the sea level | - |
| `temperature_c` | node | degree C | the climate block at the node with the lapse of GEN-220 | - |
| `precipitation_mm` | node | mm/yr | the climate block's precipitation | - |
| `hardness` | node | 0-1 | the seed lithology | - |
| `soil_depth_m` | node | m | the deposited depth (GEN-119) | 1 |
| `moisture` | node | 0-1 | the stored moisture (GEN-119) | 0.5 |
| `erosion_depth_m` | node | m | the erosion depth (STRM-075, GEN-126) | 0 |
| `fill_depth_m` | node | m | the pit depth (GEN-213) | 0 |
| `node_noise` | node | 0-1 | a noise of the node's direction | - |

| constant | value | meaning |
|---|---|---|
| `NODE_STRIDE_CELLS` | 2 | nodes at every 2nd layer cell centre of a face (about 203 m on the production layer) |
| `NODE_JITTER` | 0.6 | the largest displacement of the kernel's read point, in node spacings |
| `NODE_REACH_CELLS` | 7 | the declared reach of the relief's reads, in layer cells |

- the driver names are the relief's own set, distinct from WDEF-021's driver vector (`slope_cos`, `height_m`, GEN-221);
- the point drivers read `B_s + L_s` whatever GEN-205's halo weight is (also on water and its ring, where the drawn change is the plain read): the drivers have no gradient kink on the layer's or the bake's grid; `B_s` serves the drivers only, the drawn base stays GEN-099's, and no height bound (GEN-203) reads it;
- `B_s` is the cubic B-spline of the bake's samples: positive weights summing to 1 over the 4 x 4 stencil (within its range, reproducing a plane, C2), the bake's own `kernel_read`; across a cube edge each face's analytic slope and Laplacian of `B_s + L_s` are cross-faded by face weights that are C2 (the quintic `t^3 (6 t^2 - 15 t + 10)` of the distance over 2 cells; the driver values are blended, the weights' own derivatives do not enter), so the drivers have no step at the band's ends;
- no driver reads GEN-205's halo weight;
- the lattice read: per recipe the product of its node-driver trapezoids is formed at each node, and those products are read at the point by a quadratic B-spline over 3 x 3 nodes, at the point displaced in face coordinates by a smooth noise of its own lattice (per axis `NODE_JITTER (0.5 + 0.5 n_a / N) n_x / N`, `n_a`, `n_x` gradient noises and `N` their value bound: at most `NODE_JITTER` spacings); the point drivers' trapezoids multiply after the read (GEN-232);
- across a cube edge the faces' lattice reads, and their displacements, are cross-faded by the convex blend of GEN-230; a node beyond a face's edge is the neighbouring face's node at that direction;
- the reach: the kernel's support (1.5 nodes) plus the displacement (at most 0.6 nodes, also in a cross-fade) is 2.1 nodes, 4.2 cells; a node's `B + L` reads the plain read's 4 x 4 stencil, 2 cells more: 6.2 cells, declared as 7; the point drivers (2 cells of the layer, 2 of the bake's lattice) and the lake reach of GEN-234 (3 cells and the point's cell) lie within it; the displacement noise reads no data;
- the footprint: where the field has recipes, its read reach (the distance in layer cells within which a change of the stored data or of a node input can move a height, the quantity STRM-034's halo and the commit's invalidation widen by) is the larger of its reach without recipes (GEN-205's halo included) and `NODE_REACH_CELLS`; a tile beyond it keeps its key, a tile within it is rebuilt, and either equals a fresh build (CON-29); the quantity's home in the streaming spec is a delta of the stage's change (tasks.md);
- the surface material table (WDEF-021) and the point query (GEN-221) are not read: material follows the final slope (ADR 0138), so reading it would close a cycle.

#### Scenario: The point drivers
- **WHEN** the slope and curvature drivers are read over a non-flat bake base along scans across layer cell lines, cell-centre lines and bake lattice lines, on water, on its ring and away from it, and at pairs 1e-7 cells apart across those lines and across both ends of a cube edge's cross-fade band
- **THEN** they equal the slope and Laplacian of `B_s + L_s` from the analytic gradients within 1e-9, and no pair's curvature differs by more than 1e-6 1/m

#### Scenario: Residency
- **WHEN** one point is read cold, after its neighbours' tiles, after other faces' tiles, and in batches of 1 and 8 threads
- **THEN** every driver, weight and height has the same bits

#### Scenario: The reach
- **WHEN** a commit changes `L` in one inland cell and in one coast cell whose change flips a sea wet flag, and tiles at the read reach and one cell beyond it are asked whether the change reaches them
- **THEN** the tiles within the reach are invalidated, the tile beyond it keeps its key, and every tile's heights equal a fresh build's

### Requirement: GEN-232 Relief recipes are world data and compile to one plan
The WorldDefinition SHALL hold per body an optional relief recipe table: recipes, each with a method (`noise` or `stamps`), its terms, its driver responses and a slope limit, one fallback recipe and the blend's power. Loading SHALL refuse a fault of the Detail naming the body, the recipe and the key. The table SHALL compile to one plan (`ReliefPlan`), a flat versioned buffer that the CPU evaluates and the oracle twin reads (GEN-235). The relief at a point SHALL be `R = sum_i s_i r_i v_i`, with no weight threshold: a recipe of weight 0 adds exactly 0.

Verify: A
Status: planned
Source: ADR 0144 points 2 and 4 (accepted, owner 2026-12-17), owner D3 and D5 and the stamps-data note (2026-12-17: recipes from runtime data hashed into the field key, the plan to the twin as a buffer, a `Heightmap(stamp_id)` seam), S-Erosion-10 E1 (noise and stamps per recipe, a slope limit per recipe; owner flight 2026-12-17: tiles held back as too steep over stamps), SPIKE-166 round 2 (`recipes-r2.txt`), WDEF-021, GEN-221, CON-05, CON-06
Detail:
- weights: `w_i`, for each recipe but the fallback, is the lattice read of its node products (GEN-231) times its point-driver trapezoids; `S = sum w_i`; where `S > 1` each `w_i` is divided by `S`; the fallback's `w` is `max(0, 1 - S)` times its node product and its point-driver trapezoids (a fallback without any takes the node product alone); with `m = max_j w_j` the shares are `s_i = W (w_i / m)^p / sum_j (w_j / m)^p`, `W = min(1, sum_j w_j)`, `p` the table's blend power, an integer from 1 to 4 (1 linear), the power by repeated multiplication; every `s_i` is 0 where `m = 0`; so `sum s_i = W <= 1`;
- a trapezoid `[a, b, c, d]` is GEN-221's response: 1 on `[b, c]`, linear on `(a, b)` and `(c, d)`, 0 elsewhere;
- `r_i` in `[0, 1]`: the recipe's amplitude response, a trapezoid over `slope_deg` floored at the recipe's slope floor, times a trapezoid over `height_over_sea_m`;
- a recipe's bounds `[-neg_i, pos_i]` at response 1 are the sum of its method's rows of GEN-203's table (noise: the fBm row plus the gully row; stamps: the stamp row), computed from the plan; `A_neg` (GEN-234) and `R` use the same `s_i r_i` bits;
- `v_i`: the method's value at response 1: `noise`: the recipe's octaves of a basis (perlin, billow or ridged) times `2 a_o inv_norm A`, with derivative damping and a domain warp, plus fall-line gullies; `stamps`: a hex tiling of exemplars of one pack family (GEN-233), three taps blended by `sum wt e / sqrt(sum wt^2)` with `sum wt = 1`, each tap a bilinear read, turned and offset per hex vertex, times `A`;
- the method is per recipe: one table may hold noise and stamp recipes;
- the stamp-source seam: a stamp recipe names `stamp = Heightmap(<stamp_id>)`; the plan holds per stamp id a pack slot (the pack's content hash, its family and the manifest's `[min, max]`, GEN-233); a stamp id no pack supplies is refused;
- the slope limit is a guard (owner, 2026-12-18): each recipe has `slope_max_deg` (default 90, no limit); the compiler refuses a recipe whose proven slope bound `S_i` exceeds `tan(slope_max_deg)`, naming the recipe, `S_i` and the limit; there is no per-point cap; `S_i` bounds the slope of `v_i` at response 1 inside one face's tiling only, not the drawn slope (the gradients of `s_i`, `r_i`, `f`, `F` and the stamps' cube-edge face weights times their values add to it); `S_i` is computed from the compiled plan over every octave it holds, by the factors below (proofs: `spike/local-relief` at ca5e1c8c4, `results/e1-step0c.md` section 3; their summary in design.md):

| factor | bound |
|---|---|
| `G`, the gradient noise's gradient per lattice unit | `1.85 G_N`, `G_N <= 3.80` (proven by interval branch and bound; numeric maximum 3.75) |
| `H`, its Hessian per lattice unit squared | `1.85 x 101.844` (maximal row sum) |
| basis derivative `B` | 1 perlin; 2 billow and ridged |
| basis second derivative `B''` | 0 perlin; 20 billow and ridged (at `n = 0`) |
| basis value `N_B` | 1.9173 perlin; 2.9399 billow and ridged (GEN-203) |
| warp Jacobian `|J|` | `1 + W (sqrt 3 G / c_w + 2 sqrt 3 N / R)`, `R` the body radius |
| damping derivative | `|grad d_o| <= 0.6495 sqrt(k) |grad D_o|`, `|grad D_o| <= sum_{o' < o} A a_o' (B H / c_o'^2 + B'' (G / c_o')^2 + B G / c_o' |grad d_o'|)` |
| fBm | `2 A inv_norm sum_o a_o (B G / c_o + N_B |grad d_o|)` |
| gullies | `G_m inv_gully_norm sum_g a_g 2.8444 x 14.6634 / c_g` |
| noise recipe | `|J| (fBm + gullies)` |
| stamps | `A L_face (sqrt 3 |(D_u, D_v)| / texel + E 12 sqrt 3 / hh)`, `D_u`, `D_v` the family's largest adjacent differences, `E` its largest magnitude, `hh = cell sqrt 3 / 2`; `L_face = 1.5` and `12 sqrt 3` each taken with a stated margin of 1 % (a corner maximum and a centroid maximum) |

- the plan: per recipe its terms (cell in metres, weight, rotation index, salt), trapezoids, method, stamp slot and slope bound; its version and bytes are a pure function of the table and the packs' manifests; the CPU reads its terms from the plan, not from the text;
- faults loading refuses: a value that is not finite; an unknown section, key, driver, basis or method; more than 8 recipes (the plan's fixed slot count, SPIKE-166's `MAX_RECIPES`); no fallback or more than one; a trapezoid whose corners decrease; an amplitude, a cell or a texel at or under 0; a min wavelength above the wavelength; a gain at or under 0; a lacunarity at or under 1; a derivative damping, a warp or a gully depth under 0; a gully slope ramp whose first corner is at or under 0 degrees (the fall line is undefined on flat ground); a blend power outside the integers 1 to 4 (recipes-r2 uses 3; integer powers keep the CPU and the twin on exact multiplications, numerics review 2026-12-18); a stamp recipe without a stamp id; a slope limit outside (0, 90];
- the table enters no node hash (as WDEF-021's); it enters the field's inputs hash through GEN-230, so a table edit re-keys every tile of the body over the layer (CON-05, CON-06); its place in the definition file and the schema step are a WDEF delta of the parser's change (a WDEF ID reserved before it).

#### Scenario: The table
- **WHEN** a table with a noise and a stamp recipe and a fallback is loaded, written and read back, and tables with each fault of the Detail are loaded
- **THEN** the first round-trips bit for bit and compiles to the same plan bytes twice, and each fault is refused naming the body, the recipe and the key

#### Scenario: The shares
- **WHEN** weights are read over random drivers, with `S` under 1, at 1 and over 1, with blend powers 1 and 3, with every weight 0 and with every weight 1e-120
- **THEN** every share is finite and lies in `[0, 1]`, the shares sum to `min(1, sum w)` within 1e-12, a recipe of weight 0 adds exactly 0, all-zero weights give all-zero shares, and the fallback's weight is `max(0, 1 - S)` times its node product and point trapezoids

#### Scenario: The slope limit
- **WHEN** a recipe is compiled with a limit above its slope bound and with one below it
- **THEN** the first compiles and the second is refused naming the recipe, its bound and the limit

### Requirement: GEN-233 A stamp pack's exemplars are soft-clipped and its manifest records their exact range
A stamp pack SHALL hold, per family, exemplars high-pass filtered and scaled to unit RMS, then soft-clipped by the smooth curve of the Detail to at most 3.5 RMS, and a manifest recording per family the exact `[min, max]` of the clipped values. Each range SHALL contain 0; a family whose range does not SHALL be refused. The manifest's values SHALL enter the pack's content hash, and the hash the field's keys (GEN-230).

Verify: A
Status: planned
Source: owner 2026-12-18 (B3: soft clip at +-3.5 RMS, the manifest's per-family min and max in the pack's hash), `results/e1-step0b.md` section 2 (rock exemplars to -6.95 RMS; the clip halves the rock band: negative bound 36.1 m to about 18.2 m), ADR 0144 point 4, GEN-203, CON-05
Detail:
- the soft clip: `c(e) = e` for `|e| <= 2.5`; `c(e) = sign(e) (2.5 + tanh(|e| - 2.5))` beyond (`libm::tanh`, so the bytes and the hash are the same on every platform): monotone, C2 at the knee, `|c(e)| <= 3.5` (equal only where f32 rounds `tanh` to 1, beyond about 10.8 RMS);
- the range is taken over every texel of every exemplar of the family after the clip, in the values the reader reads (decoded, f32);
- the content hash: SHA-256 over the manifest (families, exemplar sizes, texel, each `min` and `max` as their f32 bits) and the exemplars' bytes in the manifest's order;
- E1's pack is the spike's generated exemplar family, made under this rule; heightmap packs from files are out of E1 (the seam only, GEN-232).

#### Scenario: The clip and the manifest
- **WHEN** a family with values from -7 to 3 RMS is packed, and its manifest is read
- **THEN** no value exceeds 3.5 in magnitude, values within 2.5 are unchanged bit for bit, the manifest's range equals the packed values' min and max exactly, and changing one texel changes the hash

### Requirement: GEN-234 The relief fades at every water level and is 0 on a river line
The relief SHALL be scaled by `F = s_sea s_lake s_river`, each in `[0, 1]`, from `h_pre` (GEN-230):
- `s_sea = phi(h_pre - sea)`, `s_lake = 1 - w_r (1 - phi(h_pre - level))`, `phi(x) = smoothstep(0, band, x)`: 0 at and under the level;
- `band = max(0.5 m, 1.125 A_neg)`, `A_neg` the point's proven negative bound of the blended relief (GEN-203: `sum_i s_i r_i neg_i`, continuous in the point);
- `level` the baked level of the lake of the nearest bowl cell within 3 layer cells, `w_r` its reach weight (Detail);
- `s_river` 0 on a river line's trench and 1 a cell outside it.
After the fade the safety net SHALL raise the height by `w max(0, min(h_pre, level) - h)`, `w = 1` for the sea and `w = w_r` for the lake, continuous in `h_pre` and in the distance. A bind is a point whose `h_pre` stands at or over a level and whose height before the net lies under it. Over a sample of at least 10^6 random land points of a world (TEST-241: synthetic fixtures; the bench regions as reported evidence), binds SHALL number at most 5 per 10^6 points, none deeper than 0.1 m under its level, and after the net no point whose `h_pre` stands at or over the sea, or over a lake's level where `w_r = 1`, SHALL lie under that level.

Verify: A
Status: planned
Source: ADR 0144 points 6 and 7 (accepted, owner 2026-12-17), `results/e1-step0.md` (a) and `results/e1-step0b.md` sections 2 and 3 (band 1.125 x the proven bound, lake reach rule 2), owner 2026-12-18 (net gate as two checks: post-net cuts 0, pre-net binds at most 5 per 10^6 land points and none deeper than 0.1 m, the values of `e1-step0b.md` section 3; bowl lift 0), numerics review 2026-12-18 (the net weighted by `w_r`, the stamps' point bound by face weights), challenge review of ADR 0144 F3 and F13, ADR 0122 point 2, GEN-165, GEN-167, GEN-206, GEN-219
Detail:
- the band: with `t = x / band`, `phi = t t (3 - 2 t)` (one evaluation form), and `x - phi A >= 0` on `[0, band]` exactly when `band >= max_t (3 t - 2 t^2) A = 1.125 A`; since `F f R >= -phi A_neg`, the drawn ground stands at or above the sea wherever `h_pre` does, and at or above a lake's level wherever `h_pre` does and `w_r = 1`; equality is touched at `t = 0.75`, so binds of an ulp are possible and are counted;
- the stamps' share of `A_neg` at a point takes `sqrt 3 A |min e| / sqrt(sum_f w_f^2)` with GEN-230's face weights (continuous; `sqrt 3` inside a face, at most `sqrt 6` at an edge and 3 at a corner), so the band has no step at a cross-fade band's edge;
- the lake reach: `d`, the distance in layer cells from the point to the square of the nearest bowl cell (GEN-167: the basin up to the spill) within 3 cells, searched over the 7 x 7 cells round the point's cell after GEN-205's lake-free box test (across a cube edge, the neighbouring face's cells, as GEN-205 reads a rim); `w_r = 1` for `d <= 2`, `1 - smoothstep(2, 3, d)` for `2 < d < 3`, 0 beyond and with no bowl cell; a tie of distance takes the lower level;
- cascades: the level is the nearest bowl cell's own lake's (GEN-219's effective level), not the highest level near the point;
- bowl lift: a point in a bowl cell has `d = 0`, so where `h_pre` is under the level `s_lake = 0` and the drawn ground stays at `h_pre`;
- the remaining binds lie where `w_r < 1`: the reach's fade lets the relief back in on ground still within the band (measured: 0-1 point of 400,000 a region, 0.04 m deep at most); there the net raises only by the share `w_r`, so a partial cut under the level is possible and is reported, and bounded by the bind gate, since every partial cut is a bind no deeper than its pre-net depth (TEST-241);
- below a lake's level and outside its bowl (`h_pre < level`, `w_r < 1`), the net lifts the ground toward `h_pre` by the share `w_r`: it removes a share of the relief's dip, never lifts above `h_pre`;
- the nearest-lake switch at a cascade (two lakes' bowls equally near) can step `s_lake`; TEST-241 reports the step;
- the river line: the trench cells of the commit's line placement (ADR 0122 point 2: the width law of GEN-165, the trench of `max(1 cell, w)`) have `s_river = 0`, rising by a smoothstep over the one cell outside the trench (ADR 0122 point 2); a commit without lines has `s_river = 1`;

| constant | value | meaning |
|---|---|---|
| `SHORE_BAND_MIN_M` | 0.5 m | the band's floor |
| `SHORE_BAND_FACTOR` | 1.125 | the band over `A_neg` (smoothstep's exact factor) |
| `LAKE_REACH_FULL_CELLS` | 2 | `w_r = 1` within this distance |
| `LAKE_REACH_CELLS` | 3 | `w_r = 0` from this distance |

#### Scenario: A bowl and its rim
- **WHEN** a world with recipes is read over lakes with steep rims (slope over 20 degrees) and with flat shores, on bowl points under the level and rim points over it
- **THEN** no bowl point is drawn above its level, and no rim point within 2 cells of a bowl cell is drawn under its level before the net

#### Scenario: The coast
- **WHEN** heights are read on cliff coasts and on flat coasts 0.05 to 2 m over the sea
- **THEN** no point whose `h_pre` stands at or over the sea is drawn under it before the net, and the relief at the waterline is 0

#### Scenario: Continuity
- **WHEN** heights are read at pairs 1e-7 cells apart across the reach's 2- and 3-cell distances, across `h_pre = level` inside the 2-3 cell ring with a forced bind, across the band's top, across a cross-fade band's edge on a coast at a cube edge and across a trench's fade
- **THEN** no pair differs by a millimetre

#### Scenario: A river line
- **WHEN** a commit with a line is read on the trench, one cell outside and two cells outside
- **THEN** the relief is 0 on the trench, partial in the fade and full beyond it

### Requirement: GEN-235 A WGSL twin of the compiled plan is the relief's test oracle
A WGSL compute twin SHALL evaluate the compiled plan (GEN-232's buffer, the same bytes the CPU reads) at points given in a buffer, and SHALL give `R` within 1 mm and each recipe's share within 1e-5 of the CPU's at every point, also within 2 layer cells of every cube edge and at every corner. The twin SHALL be a test oracle only: it builds no tile, takes no part in a frame, and no CPU system or field reads its output (CON-07, CON-28).

Verify: C
Status: planned
Source: ADR 0144 point 9 (accepted, owner 2026-12-17), S-Erosion-10 E1 (owner at open: "reading the compiled plan from a buffer"; "cube edges and corners"), SPIKE-166 (twin 0.075-0.11 mm), CON-07, CON-11, CON-14, CON-28
Detail:
- the inputs per point: per lattice term an integer anchor and an f32 offset from it (CON-11: no planet-radius value in the shader), the face-plane point split the same way, the point drivers and the node products as the CPU read them;
- the bound is CON-14's height bound `max(1e-6 |v|, 1 mm)`, which for the relief's values is 1 mm; the shares' 1e-5 is the f32 room of the normalisation (the blend power by repeated multiplication, no `pow`);
- the shader is in a test target, not in the renderer's pipelines; the field's implementation id does not name it.

#### Scenario: The twin against the CPU
- **WHEN** the twin and the CPU evaluate one plan with noise and stamp recipes at 10^5 random points, at points within 2 cells of every cube edge and at the 8 corners
- **THEN** every `R` differs by at most 1 mm and every share by at most 1e-5, and the report lists the largest difference by region

## MODIFIED Requirements

### Requirement: GEN-109 The crease band
`with_crease_band(CreaseBand)` MAY drop a field's crease octaves above the erosion layer's grid (ADR 0098):
- it works with or without the relief channels (without them `k` is 1 and `m` is not read); without the call the field is today's, bit for bit;
- an octave of at most `near` layer cells (2) keeps its weight, one of `far` (4) or more is dropped, between them a smoothstep in the log of its cell;
- above the sea level it blends in over `blend_m` (200 m); below it the creases are today's;
- in a world with a relief recipe table (GEN-230) the crease detail, banded or not, is weighted by the crease share `1 - f`: 1 at and under the sea, 0 from 2.5 m over it, where the local relief takes the land; a world without a table keeps the crease detail everywhere.

Verify: A
Status: active
Source: ADR 0098 (owner, 2026-11-03), ADR 0088 points 2 and 5, GEN-099; the channels optional: planner 2026-11-04 (the layer sits on the lattice read at `k` 1); ADR 0144 point 1 (accepted, owner 2026-12-17: land replaced by the local relief where a world has recipes), GEN-230

Detail: - the bounds take the weighted octaves, and where a cap reaches the blend the extremes at the corners of the intervals of the share, the plain and the banded detail (a convex blend, for every cap, GEN-203);
- the band enters the keys and the implementation id, not the field version;
- the crease share `1 - f` multiplies the pinned detail (after GEN-187's pin), so the crease term is 0 at every layer cell centre more than two cells from a cube edge for any share; the bounds take the share's interval over the cap as they take the blend's (GEN-203).

#### Scenario: Off
- **WHEN** the field has the relief channels on or off and the call is not made, or the band keeps every octave, or its sea level is above every ground
- **THEN** every height equals today's field's to the bit, with and without the C1 base

#### Scenario: The weights
- **WHEN** the weight is read at 2 cells, 4 cells, their geometric mean and everything between and beyond
- **THEN** it is 1, 0 and 0.5, non-increasing, and the octaves of the Earth keep octaves 7 to 11, drop octaves 0 to 5 and weigh octave 6 below 0.02

#### Scenario: The sea floor, the land and the shore
- **WHEN** heights are read where the base is below the band's sea level, and along a line across a shore with a blend of 200 m and of 0
- **THEN** the first equal today's field's to the bit, most of the land's differ, and the largest step per half metre across the shore is a third of the hard step's or less, and under 3 m

#### Scenario: Bounds
- **WHEN** random caps, caps on cube edges and caps that reach the blend are bounded, and nested caps are compared
- **THEN** every height, also rounded to f32, lies within its bounds, the width of a cap on land of a world without recipes is no more than today's, and an inner cap's bounds lie within the outer cap's, on both bases

#### Scenario: Keys
- **WHEN** the band's cell, cells, sea level or blend change, or it is switched on with and without the relief channels, and the relief channels are asked for after the band
- **THEN** the inputs hash and the implementation id differ (`+band` without the channels), the late call is refused, and a batch and every thread count give the single reads' bits

#### Scenario: The crease share in a world with recipes
- **WHEN** a world with recipes is read where `B + L` is under the sea, inside the 2.5 m split and above it
- **THEN** the crease detail is today's under the sea, scaled by `1 - f` inside the split and 0 above it

### Requirement: GEN-187 Where the layer is read the fine detail is pinned to the stored samples
Where the erosion layer is read (GEN-112) the field's fine-detail term (ADR 0098) SHALL be the detail minus its bilinear interpolant from the four layer cell centres around the point, 0 at a centre, so the drawn ground equals the stored base plus the faded change the field reads at every cell centre (GEN-205), bit for bit. Within two cells of a cube edge the interpolant is cross-faded with the neighbouring face's, so the term has no step there. The height bounds SHALL hold the pinned detail, a batch SHALL read the centres as single reads do, and the pinning's version SHALL enter the keys of every field that reads the layer. In a world with a relief recipe table (GEN-230) the pinned term is the crease share's detail; the local relief is not pinned (ADR 0144 point 5), so the centre equality holds there only where the relief term `F f R` is 0 (at and under the sea, on water and where the fade is 0).

Verify: A
Status: active
Source: S-Erosion-7 E1 (GEN-205, ADR 0133 accepted), ADR 0122 point 1 (accepted, owner 2026-11-13), SPIKE-113, VIEW-072's probe (the drawn ground minus B + L on R3a: p50 -2.1 m, all of it the detail); ADR 0144 point 5 (accepted, owner 2026-12-17: the local relief unpinned on land; amends ADR 0122 point 1 and ADR 0133 point 1 for that term), GEN-230

#### Scenario: A cell centre
- **WHEN** the field with the layer, in a world without recipes, is read at the centre of a layer cell more than two cells from a cube edge
- **THEN** the height is the base elevation plus the coast-faded change there, bit for bit (the stored sample where the halo weighs 0, the smoothed read where it weighs 1, the blend between, GEN-205)

#### Scenario: A cell centre in a world with recipes
- **WHEN** a world with recipes is read at layer cell centres more than two cells from a cube edge, under the sea, on lake water and on land
- **THEN** under the sea and on water the height is the base plus the coast-faded change bit for bit, and on land it is that plus the faded relief `F f R` there

#### Scenario: A cube edge
- **WHEN** the field with a layer of zeros is read at pairs of points 0.13 mm apart across every cube edge and corner
- **THEN** no pair differs by a millimetre

#### Scenario: A batch over a blocked source
- **WHEN** sparse, dense, edge and cross-face batches are read over a source with blocks
- **THEN** every height is finite and equals the single read, and no error is recorded

#### Scenario: Between the centres
- **WHEN** it is read between centres
- **THEN** the detail is the unpinned detail minus its interpolant from the four centres, a batch reads as single reads, and the height lies within the bounds of every cap that holds the point

### Requirement: GEN-203 Cap bounds over a small cap are tight
Over a cap inside a face whose box is at most 4 cells wide, the eroded field's height bounds SHALL take the base, the layer's change and the pinned term (GEN-187), each intersected with its earlier range (GEN-016, GEN-102, GEN-187): the C1 base read and both layer reads (GEN-205) at the points of fixed grids over the box, plus and minus the read's slope bound times the spacing; the pinned term square by square of fixed grids, the detail's noise bounds over a square less the interpolant at its corners. Every grid the box is narrow enough for SHALL be taken, so the bounds hold and nest (LOD-012). Another cap keeps the earlier ranges, save the crease band's blend (Detail). In a world with a relief recipe table (GEN-230) the bounds of every cap SHALL also take the crease share and the local relief by the proven per-term bounds of the Detail, every term's range holding 0 over any cap or part the bounds use (ADR 0144 point 4).

Verify: A
Status: active
Source: S-Erosion-7 E1 (GEN-205), lead 2026-12-02 (S-Erosion-6 E4: tight LOD height bounds, owner 2026-12-02), ADR 0028 point 3, ADR 0074, GEN-102, GEN-187, LOD-008, LOD-012; ADR 0144 point 4 (accepted, owner 2026-12-17), `results/e1-step0b.md` section 2 (the proven bounds; 0 points over them in about 13 M evaluations), owner 2026-12-18 (B3: the stamp range from the pack's manifest), GEN-230, GEN-232, GEN-233

Detail:
- the box is the cap's face coordinates widened by 2 per radian (`FACE_LIPSCHITZ`) in cells; interior means 3.5 cells of the layer from the face's edge, and 3 lattice cells at the low edge and 4 at the high edge for the bake (no cross-fade, no ghost, no clamp);
- the grids are the multiples of a spacing in cells (not grids of the cap): the base 1/4, 1/8, 1/32, 1/128 and 1/512 (a box of at most 24 spacings), the layer 1/4, 1/8, 1/32 and 1/128 (the same), and for a box of at most 4 cells the range of the cells of the reads' 4 x 4 windows (the smoothed read lies within its window, not within the four cells around its point) (a tile of level 16 on a bake of 102 m cells has a box of 3.9 cells, of level 17 1.9, of level 19 0.5); the 4-cell limit is the layer's and the pin's, the base's own is its 24 spacings of the 1/4 grid, 6 lattice cells;
- the base read's slope is at most `C1_SLOPE_IN_FACE` (1.875: 1.5, the largest sum of the Catmull-Rom derivative's weights, times 1.25, the largest sum of the row weights) times the largest difference of adjacent samples along each axis in its window; only the C1 base (the eroded field's) takes the grids, the terrain field's bilinear base keeps its range;
- the field's change lies between the plain and the smoothed read (a weight in [0, 1]), the smoothed read's slope is at most the largest difference of two touching cells, so the extremes of both reads at the grid points, widened by `READ_SLOPE_FACTOR` times the spacing, hold the blend (no weight is read);
- the layer read's slope is at most `READ_SLOPE_FACTOR` (4) times the largest difference of two touching cells of its window: a monotone cubic's slope is at most 2 times its segment's difference, the harmonic slope's partials sum to at most 1.6 (peak 1.5908), and 2 + 2 (4 / 27) 4 1.6 = 3.9;
- the pinned term over a box that meets at most 2 x 2 layer cells and at most 8 squares of a grid of 1/8, 1/16, 1/32, 1/64 or 1/128 cell: per square the detail's range (the cap's amplitude intervals times the noise bounds over the cap that holds the square, radius `(pi / 4)(1 + w^2) sqrt(2) s / n`, `w` the tangent of the far corner's face angle) less the bilinear interpolant's extremes at the square's corners, the union over the squares, the grids' ranges intersected; the centre details are read as the field reads them (GEN-187); a box meeting more than 2 x 2 cells, up to 5 x 5 (6 x 6 centres), has no squares and takes the least and greatest centre of the cells it meets and the cells beyond them (`cap_hull`; a point's interpolant is the blend of the four centres round it);
- the crease band's blend `(1 - s) a + s b` takes the extremes at the corners of the intervals of its share, the plain and the banded detail, for every cap that reaches the blend (the share is nondecreasing in the base elevation);
- with a recipe table: the crease share `1 - f` times the pinned term takes the extremes at the corners of the share's interval over the cap (from the interval of `B + L`) and of the pinned term's range; the relief term `F f R` lies in the relief's range `[-neg, pos]` (both `>= 0`), since `F f` lies in `[0, 1]` and the range holds 0; the safety net's result lies between the drawn height and `h_pre`, both within the bounds;
- the relief's range over a cap is `[-max_i neg_i, max_i pos_i]` over the recipes that can weigh in the cap; a recipe counts unless the cap's node-product ranges (from a pyramid of node ranges, as GEN-102's) prove its weight 0; with no proof every recipe counts; the test nests (LOD-012): an inner cap's set is a subset of the outer's; a cap where the upper bound of `B + L` is at or under the sea has `f = 0` and no relief;
- the per-term bounds at response 1, each range holding 0 (a band limit or a faded term only removes terms):

| term | bound `[-neg, pos]` |
|---|---|
| gradient noise | `[-N, N]`, `N = 1.9173` (1.85 x 1.036354, the maximum over the fraction and every corner's gradient choice, rounded up) |
| basis perlin | `[-N, N]` |
| basis billow `2 sqrt(n^2 + 0.01) - 0.9` | `[-0.7, 2 sqrt(N^2 + 0.01) - 0.9]` = `[-0.7, 2.9399]` (rounded up) |
| basis ridged | `[-(2 sqrt(N^2 + 0.01) - 0.9), 0.7]` = `[-2.9399, 0.7]` (rounded up) |
| fBm octaves with damping and warp | `A x 2 x sum_o a_o x inv_norm x [lo, hi]` of the basis (damping in (0, 1] scales a term toward 0; the warp moves the point only) |
| gullies of depth `G` | `[-0.6587 G, G]` (`2 sqrt(0.03 / 1.03) - 1`; the wave lies in [-1, 1], the share is at most 1) |
| stamps | at a point `sqrt 3 / sqrt(sum_f w_f^2) x A x [min e, max e]`, `[min e, max e]` the family's manifest range (GEN-233, holding 0), `w_f` GEN-230's face weights; over a cap the largest factor it reaches: `sqrt 3` inside a face, `sqrt 6` within the cross-fade band of a cube edge, 3 at a corner (a bilinear read lies within its texels; a face's `sum wt e / sqrt(sum wt^2)` over 3 taps with `sum wt = 1` is at most `sqrt 3` times the extreme; the faces' variance-preserving blend multiplies by `sum w_f / sqrt(sum w_f^2)`) |
| recipe blend | `sum_i s_i r_i [-neg_i, pos_i]`, `s_i >= 0`, `sum s_i <= 1`, `r_i` in [0, 1]: within `[-max_i neg_i, max_i pos_i]` |

- the point's `A_neg = sum_i s_i r_i neg_i` is the shore band's input (GEN-234);
- GEN-203's width scenarios below hold for a world without recipes; a world with recipes reports the widths of its caps (TEST-242).

#### Scenario: Small caps
- **WHEN** random caps of 1e-7 to 1e-3 rad, on face edges and at a cube corner too, are bounded over a synthetic bake and layer of a world without recipes, each with caps inside it
- **THEN** every sampled height lies in the bounds, the inner bounds lie in the outer's within `MONOTONE_SLACK_M`, and the median bound of a 6 m cap is under 5 m wide

#### Scenario: Caps a few cells wide
- **WHEN** caps of 0.35 to 1.9 layer cells (boxes of 1.1 to 6 cells) are bounded over a synthetic bake and layer of a world without recipes, with caps inside them, and the pin's hull is asked for boxes of up to 4 cells and beyond
- **THEN** the hull holds every centre a read in the cap blends and is refused beyond 4 cells, every sampled height lies in the bounds, the inner bounds lie in the outer's, and a cap of 0.6 to 1.27 cells is at most 0.8 of the width main had before

#### Scenario: The slope constants
- **WHEN** the partials of the harmonic slope are swept and the cubic read's slope is taken over adversarial 4 x 4 stencils
- **THEN** the partials sum to at most 1.6 and the slope is at most `READ_SLOPE_FACTOR` times the largest touching difference

#### Scenario: The relief's bounds
- **WHEN** random caps of 1e-7 to 1e-2 rad, at cube edges and corners too, are bounded over a synthetic bake and layer with noise and stamp recipes, each with caps inside it, and the relief is sampled at 10^6 points
- **THEN** every sampled height and every relief value lies in its bounds (0 points over), every term's range over every cap holds 0, and an inner cap's bounds lie in the outer's within `MONOTONE_SLACK_M`

### Requirement: GEN-205 The layer is read smoothed away from water
The erosion field SHALL read the layer's change as `plain + w (smoothed - plain)`: `plain` is GEN-188's read, `smoothed` the cubic B-spline over the same 4 x 4 stencil, both cross-faded across a cube edge. The weight `w` SHALL be 0 on water and its 1-cell shore ring and 1 away from it: the bilinear read of cell weights, 0 within 3 centre distances of a wet cell, rising by a smoothstep to 1 at 6. A cell is wet where the baked lake mask has water, a bowl or its rim, or the ground at the sea reaches the water (the estimate and the plain surface at its five points, below). In a world with a relief recipe table (GEN-230) the sea's wet test SHALL read the ground without the relief (`h_pre` on the plain read), so the weights equal those of the same world with the relief term 0, bit for bit.

Verify: A
Status: active
Source: Lead 2026-12-04 (S-Erosion-7 E1), S-Erosion-6 D3 (owner, 2026-12-03: C+, e3p to main) and D1 bar 4, ADR 0133 (accepted, owner 2026-12-05; amends ADR 0122 point 1), SPIKE-149 (e3p, the bench windows), GEN-187, GEN-188, GEN-203, CON-14, CON-28 to CON-30; ADR 0144 point 6 and its consequences (accepted, owner 2026-12-17: GEN-205's wet test changes for the unpinned land term), `results/e1-step0.md` (a) (the drawn surface in the wet test moves 267-936 weights of 20,000 on the coast; `h_pre` moves none), GEN-230, GEN-234
Detail:
- `smoothed` is `kernel_read`: positive weights summing to 1 (it lies within the 16 cells' range and reproduces a plane), C2, a centre reads `1 4 1` of its row and column (not exact), its slope along an axis at most the largest difference of two touching cells (so `READ_SLOPE_FACTOR` bounds `w` blended reads); `ErosionLayer::change_pair` gives both reads from one stencil;
- the cell weights are made per block of 32 x 32 cells from the wet cells of the block and 6 cells around it: a smoothstep of the nearest wet cell's centre distance between 3 and 6, adjacent cells differing by at most 0.5;
- the weights are kept in a memo shared by the fields of one world (`WaterHalo`), stored as f32 so a read is the same whether the memo held it;
- a failed read stores nothing and gives NaN with the field's error;
- a cell is wet by the baked lake mask where the mask has water at its centre, a cell of a lake's bowl (the basin up to the spill, GEN-167) or a cell of the rim of a bowl (a cell with a bowl cell among its 8 neighbours, across a cube edge too): the cells GEN-206 floors (its zone is inside the bowl, and its rim is inside the bowl's 8-neighbours, so the wet set holds every cell the floor binds on); a source with no bowl answers the water for the bowl;
- the mask is the commit's (`LiveLakes::base`); the live flood is not read (GEN-204): the flood is decided on the drawn surface, so flood, tint and water read one surface, and a halo made from it would move heights beyond an edit's footprint (CON-29); `WaterHalo::new` refuses a source that holds the flood (`LakeMaskSource::holds_live_flood`);
- the mask and the layer share one grid: `with_water_halo` refuses a mask whose cell count is not the layer's, so no line of water falls between layer cell centres;
- a cell is a candidate at the sea where the lowest of the base plus the faded plain change at the cell's centre and its four corners (a read of the base and one of the layer a point, no surface; the corners of a block are read once) stands at or under the sea plus the margin: the estimate rules a cell out, it does not make it wet;
- a candidate is wet where the plain surface (the base, the pinned detail and the faded plain change, no halo weight) at one of its five points stands at or under the sea plus a quarter of the margin; the surface at the centre is the estimate (the pinned detail is 0 at a layer cell centre; within 3 cells of a cube edge, where the layer cross-fades, it is read) and a corner's is read only where that corner's estimate is within the margin;
- in a world with a recipe table the plain surface of the wet test is `h_pre` on the plain read: the base, the crease share's pinned detail and the faded plain change, without the relief; the relief never moves ground across the sea (GEN-234), so a direct read is wet exactly where `h_pre` is under the sea, and the falsifier count below cannot change; the margin's `fine_share` stays an over-estimate, since the crease share `1 - f` is at most 1;
- a block's weights are made from the wet flags of the cells of its own block and its eight neighbours, each block's flags tested once and kept in the halo's memo (a block at a face edge tests its whole window); the weights are the same bits either way, and a test that fails in a neighbour's cell fails the blocks that read that neighbour's flags;
- the quarter of the margin is the room for the detail between the five points, where a pixel can dip under the sea while the points do not; ground that stands more than that above the sea at its points is dry, however deep the stored change cuts below the base there (a trench of an alpine valley is not a shore);
- `margin = 1.5 * max(k, 1) * fine_share * amplitude_m(e_hi + (e_hi - e_lo), fine_carve(slope_factor, landform))`, where the factor 1.5 is the slack for the coarse octaves' residual under the pin and for a slope break the stencils do not see, and the margin is under 10 m on flat ground at the coast;
- `k` is the relief factor (GEN-099, 1 without the channels; the base is `m + k (e - m)` with the channels on), `fine_share` about 0.09 (the fine octaves' share of the crease amplitude: the term's extreme and the interpolant's together), `amplitude_m` the field's amplitude (ADR 0098), and `landform` the landform at the centre;
- `e_hi` and `e_lo` are the highest and lowest base of the five points (one more rise over the cell), and `slope_factor` is the larger of the factor of the base's rise over the cell and the factor of the bake's stencil at the centre of the block that holds the cell (kept in the halo's memo, at most 16,384 blocks);
- the margin is an estimate, not a bound, and a cell it rules out wrongly would draw smoothed ground under water (the second test cannot make a cell wet that the estimate rules out): TEST-189's falsifier counts pixels that are wet by a direct read and have a halo weight over 0, over the four bench regions and cliff coasts of 5 to 300 m, and the count is 0; the bound over a cap (GEN-017) takes the cap's highest base and steepest slope, reaches sea + 60 m on a coast and left the bench's coast window unsmoothed, the dead zone of the old rule;
- the weight is made only where it can matter: not where the coast fade is 0, nor where the two reads agree bit for bit (outside the layer's tiles);
- the height bounds hold the blend by holding both reads: the layer's range over a cap is the range of the cells the reads lie between, and the tight range takes the extremes of both reads at its grid points widened by the slope (GEN-203); no bound reads the halo;
- the keys carry the layer read version, the halo's version, and, where the layer is read smoothed, whether the halo has lakes and their identity (`LakeMaskSource::identity`, which every source answers: a commit's id); the plain read has one key whatever halo it was given and in whatever order of the calls; the halo's version is a version pin of the stage catalog (`water_halo`);
- a block the estimate certainly marks dry costs one bounds query, not its window's wet tests: no lake in the window (`LakeMaskSource::lake_free_box`, false for a source that cannot tell, so a certificate is never a guess) and the lowest of the base plus the faded change over a cap round the window above the sea by more than the largest margin a cell of the window can have (the amplitude at the cap's highest base and a rise more, at the steepest slope factor); it weighs 1 at every cell;
- a block within 7 cells of a face edge, one whose bounds cannot be read, and one over a lake source that does not certify (`LiveLakes` never does) are made in full;
- the halo's reads of the base, the layer and the lakes go straight to the field's own source, not to a batch's gathered footprint: a block is made once, whoever asks first, and kept (the same bits at any thread count);
- the baked lakes are read a block at a time: `LakeMaskSource::window_flags` returns the water and bowl flags of the window a block's wet tests read (the block, 6 cells round it and one more ring for the rim), and the wet tests read the flags; each answer is `lake_at` and `bowl_at` of that cell, bit for bit, so the weights do not change;
- a source that holds its lakes by tile (`CommitLakes`, `MultiLakes`) takes the lock of its mask cache once for each tile the window meets, and the default of the method reads the cells one by one;
- a cell the window does not hold (beyond the face's edge, or a window that failed to read) is read one by one, as before, and fails where its read fails;
- a cell beyond a face's edge is read where its centre lies on the neighbouring face, its face coordinate clamped to 1.5, half a face beyond the edge (only a face under 24 cells an edge, a test's, reaches it);
- the memo holds at most 32 shards of 512 blocks of 1,024 f32 (4 KB each: 16,384 blocks, about 67 MB), and the wet flags at most 2,048 blocks of 1,024 bytes a shard (65,536 blocks, about 67 MB more; about 135 MB in all when full), and starts a shard over (clears it whole) when it is full, so it never grows past that however long the flight; a block made again has the same bits; the size holds the blocks a pose reads at once (a pose of about 10,400 blocks makes each block once);
- a thread keeps its last block so that a tile takes the memo's lock once, not once a height;
- the cost of a cold shore place is measured in a perf window (CON-20), not stated here;
- rivers are out of scope (`--rivers on` is deprecated): the smoothed read draws river beds away from water as it draws every other ground; the bake's G-SURF gate (GEN-154) keeps measuring the plain read (GEN-188), the read the runtime draws on water;
- the tests read the plain surface through `ErosionSwitch::plain_read` and `WorldTerrain::with_erosion_switch` (hidden test hooks; no world sets either);
- `ErosionField::with_plain_read` reads GEN-188's read alone (no smoothing, no halo; its keys differ): the surface the tests of the stored samples are made on;
- the bench's bake and `ErosionSwitch` carry the halo; a world with lakes gives it the baked mask, any other the sea alone; the 6 m creases of SPIKE-149 are not ported;

#### Scenario: Away from water
- **WHEN** the field with a layer, in a world without recipes, is read away from any water, at random directions and at cell centres
- **THEN** the height is the band's height plus the faded smoothed change bit for bit, and at a cell centre the base plus the faded smoothed change

#### Scenario: At and beside water (S-Erosion-6 D1 bar 4)
- **WHEN** a field with the halo of a lake is read on the half-cell grid over and around the lake
- **THEN** on the water and its 1-cell ring the height equals the plain read's field bit for bit, from 8 cells out it equals the smoothed field's, and between them the difference to the plain read is the weight's ramp (reported by cell distance)

#### Scenario: No step and no overshoot
- **WHEN** the field is read at pairs of points 1e-7 cells apart across the ramp, a cell line and a cube edge, and over caps of a tenth of a cell to a few cells over the checkerboard layer of +-100 m cells
- **THEN** no pair differs by a millimetre, and every height lies in the cap's bounds

#### Scenario: Any order, any thread count
- **WHEN** a batch of heights beside a lake is read on 1 and on 8 threads
- **THEN** every height equals the single read, bit for bit

#### Scenario: The wet test in a world with recipes
- **WHEN** the halo weights of a world with recipes are made at coast and lake-zone cells, with the relief term on and with it 0, with the crease share's pin on
- **THEN** every weight is the same bits in both
