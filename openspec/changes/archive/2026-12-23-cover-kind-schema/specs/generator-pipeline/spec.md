## MODIFIED Requirements

### Requirement: GEN-240 The cover kind table and the kind's suitability
A body's cover kind table SHALL give each kind an id, a class, a sub-tier, a spacing, a footprint radius, a slope cutoff `slope_max_k`, a compatibility in `[0, 1]` per surface material, trapezoid responses over GEN-221's driver vector and the distribution terms of ADR 0147; a table with a fault SHALL be refused, naming it, and a body without a table SHALL place no cover and inherit none. A kind's suitability SHALL be `(sum of compat times the material weights) * (product of its responses) * its region scale / max(S_tier, 1)`, `S_tier` the sum over the kinds of its tier; the table's hash, which folds every field, SHALL enter a cell's key (ADR 0145 points 4, 5, 7).

Verify: A
Status: active
Source: ADR 0145 (accepted, owner 2026-12-22, slope option (d)), ADR 0147 (accepted, owner 2026-12-23), S-Instancing-2 X1, IC1, GEN-221, WDEF-021, WDEF-024, CON-14
Detail:
- the table is world data of the body (WDEF-024: file form, schema version 6, the Earth preset): `planet_world_def::cover::CoverKindTable`, which `planet_generators::cover` names; `WorldDefinition::cover(body)` is the barren table for a body without one;
- a tier is a class or a class's sub-tier (`Tier { class, sub }`); its rank order is `Ord`: rock above shrub above ground cover, within a class the smaller `sub` (the coarser) above a finer one; a tier's spacing is the finest of its kinds' (at least 0.1 m); a surface-type rule scales a kind by at most `MAX_REGION_KIND_SCALE` (4);
- responses read the driver vector after the material table's surface-type bias and the break-up (`channel + bias + k (breakup - 0.5)`), as GEN-221's materials do; the slope driver is channel 0 as given by the one slope read (GEN-242);
- a kind's distribution terms (`KindDist`, default neutral; ADR 0147 points 2 to 7):

| term | fields | values |
|---|---|---|
| gain | `g` | in `[0, 1]`; the kind's mask factor is `c = 1 - g + g m / phi` |
| mask source | none, own, group, complement | own: `scale_m`, `phi`, `salt`; group: an index into the table's group masks; complement: `m = (1 - m_group) m_own`, `phi = (1 - phi_group) phi_own` |
| group masks | `(name, scale_m, phi, salt)`, at most 8 | shared by kinds |
| affinity | `alpha`, `width_m`, `targets` | `alpha`, `width_m` finite and at least 0; targets a non-empty set of classes, each ranking above the kind's class |
| scale marks | `k_jitter`, `k_mask`, `k_ring`, `lo`, `hi` | finite, `0 < lo <= 1 <= hi`; none: all gains 0 and `lo = hi = 1` |

- the footprint of an instance is the kind's `footprint_m` times its scale; the footprint's mean square is `footprint_m^2` times the scale's, so the table has no footprint moment fields (the spike's `foot_r_*` are derived); a kind's reach is `footprint_m * hi` and at most `MAX_FOOTPRINT_M` (8 m);
- the refusals (each names the kind, mask or group): a non-finite gain, bound, `alpha`, width, scale or mask field; `g` outside `[0, 1]`; `phi` outside `(0, 0.9]`; an effective `phi` (complement products included) below 0.05 for a kind with `g > 0`; two masks of the table with one salt (complement products need independent masks); a mask whose Poisson count cap truncates with a probability above 1e-9; a group index that is not in the table; empty affinity targets, or a target not ranking above the kind's class; a reach or a ring width above 8 m (they bound the point evaluation's reach); a mask scale outside 0.1 m to 10 km, a salt above `i64::MAX` (a file holds signed integers) or a blob density that is not finite; the summed footprint share `F = 1 - exp(-sum_t max_{k in t} pi footprint_k^2 B_k / s_t^2)` over every higher tier `t`, above `F_max` 0.25 (`Var_c(m) = (1 - g) E[m^2] + g E[m^3] / phi - c_m^2`, `c_m = (1 - g) phi + g E[m^2] / phi`; `E[m^j]` of an own or group mask is `1 - ...` from the keep moments, of a complement `E[(1 - m_g)^j] E[m_o^j]`; `B_k = min(hi^2, 1 + kj^2/3 + km^2 Var_c(m) + delta_lo)` for a kind of the top tier without affinity, else `hi^2`; `delta_lo = lo^2 - max(s_min, 0)^2` when `s_min = 1 - abs(kj) - km c_m < lo`); the body's radius makes the last refusal: `M_tier` times the candidates of the largest cell of a tier's level above the table size or `MAX_CELL_CANDIDATES` (GEN-241);
- `content_hash` is stable under an empty rule and changes with any kind, response, compatibility, footprint, rule, group mask or distribution field (every number, the mask source and its salts, the affinity, the scale marks); the cell key folds it with the stencil's identity (GEN-241).

#### Scenario: A table and a barren body
- **WHEN** the barren table and a table with each fault (a compatibility above 1, an unknown material, a spacing of 0, a negative footprint, a cutoff above 90 degrees, unpaired open ends, a repeated id, a scale above 4, and each fault of the refusals above) are given
- **THEN** the barren table places nothing and has no tiers, each faulty table is refused naming its fault, and the hash follows the content

#### Scenario: A tier sums to one at most
- **WHEN** driver vectors sweep slope, temperature, precipitation and fill, with and without liquid, a 34-degree slope and a non-finite liquid depth
- **THEN** every `u_k` is in `[0, 1]`, a tier's total is at most 1, the shrub's 28-degree cutoff gates it out at 34 degrees, and liquid zeroes every kind

#### Scenario: Every distribution field re-keys a cell
- **WHEN** each distribution field of a kind or a group mask, the footprint and the placement seed are changed in turn
- **THEN** the table hash and the cell's key words change each time, and the words hold the stencil table's hash and the border factor

### Requirement: GEN-241 place(cell): the cover placement field
`place(cell)` SHALL be one pure CPU function, f64 with `libm`, bit-exact on any thread count, order and partitioning (CON-14, CON-30): a planet-fixed cell at the tier's level yields `M_tier` times an equal-area count of candidates (the cell's spherical area over the tier's spacing squared) from the tier's stencil, the committed rank-ordered blue-noise table; candidate `i` of rank `r` is kept iff `r` is below `S' / M_tier`, `S'` the density at its direction (the cell's shared-border lattice times the distribution factors, the exact liquid and slope gates), no higher-ranked instance's footprint holds it and the border rule does not drop it. Higher-ranked instances SHALL be point-evaluated by the same predicate, never read from built cells.

Verify: A
Status: active
Source: ADR 0145 points 1, 2, 3, 6 (accepted, owner 2026-12-22, slope option (d)), ADR 0147 (accepted, owner 2026-12-23), S-Instancing-2 X1 (`spike/instancing-patch` 848076396, `spike/cover-distribution` 886820900), IC2, IC9, CON-03, CON-05, CON-28, CON-29, CON-30, CON-11
Detail:
- the cell level is the one whose edge is nearest the class's target (rock 128 m, shrub 64 m, ground cover 32 m) on the body's radius; a cell of another level is refused naming it; the realised edge varies with the radius (38 m for the 32 m target on the Earth);
- the realised edge is within 0.71 to 1.41 times the target (the level rounds in log2), and the per-cell budgets hold at the upper end; a kind's reach is at most 8 m (GEN-240), which bounds the point evaluation's reach; a cell whose `M_tier` times area over the tier's spacing squared exceeds `MAX_CELL_CANDIDATES` (65,536, the table's size) is refused naming it, never capped or wrapped; `place` and `cover_density` refuse a table with a fault (GEN-240); a candidate whose height is not finite is not placed;
- the stencil (ADR 0147 point 8): the blue-noise table `blue_table_v2.bin` (65,536 points, two little-endian u16 `q` per point, coordinate `(q + 0.5) / 65536`, rank order is prefix order, 256 KB; FNV-1a 64 `0xeb547811795cef16` is the stencil identity), mapped per cell by a hash of (seed, cell, tier): a toroidal offset in `[0, 1)^2` and one of 8 square symmetries; the table is generated offline by weighted sample elimination (Yuksel 2015: 4x hashed points, alpha 8, beta 0.65, gamma 1.5, progressive halvings, each stage's eliminated points taking the upper ranks in reverse elimination order) and regenerates bit for bit; candidate `i` has rank `(i + 0.5) / N` and stores `rank / (S' / M_tier)` (quantised to 16 bits for distance thinning, `thin_keep`); the kind is picked in id order by cumulative weight over the tier's total;
- the tier's ceiling `M_tier` (ADR 0147 point 6): the largest peak factor of its kinds, at least 1, `(1 - g + g / phi) (1 + alpha) / (1 - F_max)` (the last factor for a tier with a higher tier); a tier without a higher tier and without a mask gain or an affinity has `M_tier = 1` and places ADR 0145's predicate bit for bit on the same stencil; `N` is `round(M_tier * area / spacing^2)`;
- the clump mask (ADR 0147 point 2): `K = (1 - rho^2)^2`, `rho = abs(p - c) / r`, `p = R d` (f64 metres), a union `m = 1 - prod_j (1 - K_j)`; blobs have radius uniform in `[0.5 L, 1.5 L]` (`E[r^3] = 1.25 L^3`), centres in planet-fixed 3D cubes of edge `1.5 L` (27 cubes per evaluation, in the order `dz, dy, dx`), a Poisson count with mean `lambda (1.5 L)^3` (inverse CDF, capped at 32), hashed from the mask salt, the placement seed, the cube and the blob slot; density `lambda = -ln(1 - phi) / E[V]`, `E[V] = 32 pi E[r^3] / 105`; moments `E[P^j] = exp(-lambda E[r^3] I_j)`, `P = 1 - m`, `I_1 = 32 pi/105`, `I_2 = 2 I_1 - 512 pi/3465`, `I_3 = 3 I_1 - 3 (512 pi/3465) + 4096 pi/45045`; no grid, plane or face seam, no world read;
- the factor per kind (ADR 0147 points 3 to 5): `c a` with `c = 1 - g + g m / phi` and `a = (1 + alpha q) / ((1 + alpha Q) (1 - F))`, `a = 0` inside the footprint of any higher-ranked instance, and every kind of a tier with a higher tier takes `(1 - F)`; `q = 1 - prod_j (1 - q_j)` over the target classes' instances in canonical index order, `q_j = 1 - (d - r_j) / w` for `r_j <= d < r_j + w`; `Q = 1 - e^(-A_1)`, `E[q^2] = 1 - 2 e^(-A_1) + e^(-(2 A_1 - A_2))`, `E[q^3] = 1 - 3 e^(-A_1) + 3 e^(-(2 A_1 - A_2)) - e^(-(3 A_1 - 3 A_2 + A_3))`, `A_1 = pi w (E[r] + w/3)`, `A_2 = pi w (2 E[r]/3 + w/6)`, `A_3 = pi w (E[r]/2 + w/10)` summed over the targets' kinds weighted by `lambda_k = u_k / s_t^2` (`u_k` the higher kind's lattice value at the candidate, no mask factor and no gate: the regional mean), `F = 1 - exp(-sum_k lambda_k pi E[r_k^2] E_w[s_k^2])` over every kind of every higher tier, `E_w[s^2] = min(hi^2, 1 + kj^2/3 + km^2 Var_c(m) + kq^2 Var_a(q))` with `Var_a(q) = (E[q^2] + alpha E[q^3]) / (1 + alpha Q) - c_q^2` from the kind's own targets' ring moments, top-down; a footprint share above `F_max` at run time is an error (the refusal bounds it), never clipped;
- the support of a candidate (CON-29): the higher tiers' largest footprint reach plus the widest ring `w` of the tier, plus one lattice interval of each higher tier's lattice (its `Q` and `F` reads), and transitively each higher tier's own reads;
- the marks (ADR 0147 point 7): each reads its own salted hash; `s = clamp(1 + kj (2h - 1) + km (m - c_m) + kq (q - c_q), lo, hi)`, `m` and `q` of the chosen kind, `c_m = (1 - g) phi + g E[m^2] / phi`, `c_q = (Q + alpha E[q^2]) / (1 + alpha Q)`; the instance carries `scale`, `mask_value` and `ring_q`, and its footprint is `footprint_m * s`;
- the border rule (ADR 0147 point 8): candidate `i` (count `n`, cell area `A`) is dropped iff a stencil point `j` of a neighbour cell (`neighbors8`, deduplicated, across faces) with `rank_j < rank_i`, or an equal rank and a lower cell id, lies within the chord `beta sqrt(A / (2 sqrt(3) (i + 1)))` of it, `beta = BORDER_BETA` 0.6 (distances on the sphere); the edge distance for the pre-test is the smallest `R abs(n . d)` over the cell's four edge planes with margin 1.1; the neighbour's points are listed per neighbour by a conservative pre-test in its unit square; it reads the neighbours' stencils only, never their density;
- border bound: no kept cross-border pair closer than the loser's radius; in units of the kept spacing `s_k = s / sqrt(M_tier k)` at keep fraction `k`, the density dip in a strip of one `s_k` along a border is at most 6 % and within one `s_k` of a four-cell corner or a cube corner at most 15 % (measured at `s_k` = 1 m and keep fraction 1: strip 4.0 %, four-cell corner 9.0 %, cube corner 6.0 % in the spike);
- window bound: the ensemble-mean ratio of a kind's count in a window to the neutral kind alone is within 0.05 of 1 (12 seeds with their salts, windows of 320 m at a spacing of 1 m and 960 m at 4 to 6 m, on uniform suitability; source: half the adult numerosity Weber fraction of about 0.11, Halberda and Feigenson 2008, so the shift is not seen side by side; the order of GEN-241's 4 % cross-site agreement); the production figures are in TEST-254's Detail; a non-Poisson higher tier leaves a residual (grass over evenly spaced rocks), stated there and not loosened;
- cross-class rank (ADR 0145 point 6): a candidate inside the footprint of an accepted higher-ranked instance (rock above shrub above ground cover; a coarser sub-tier above a finer) is dropped; the higher tiers are evaluated at the candidates within the region's reach and the footprint reach of each level, so an instance exists iff `place` of its own cell keeps it; a finer sub-tier changes no coarser tier;
- reads (`CoverInputs`): GEN-221's driver vector and surface type, the height, the lake-aware liquid depth and the slope, every one at a direction; `Gen221Inputs` is the production reader; no tile, camera or resident state is read; the cell-local f32 offset is from the cell anchor `centre * (R + h)` (CON-11);
- the shared-border lattice has `(LATTICE_INTERVALS + 1)^2` = 81 nodes of the cells' exact border directions, bit-identical along a shared edge, across a cube face too;
- a cell's key words (`placement_identity_words`): the kind table's hash (every distribution field), the stencil table's hash and `BORDER_BETA`, the surface material table's hash, the radius, the face mapping, the tier, the seed, `PLACE_VERSION` 2 and the implementation id `cover-place-v2`; the implementation constants (`F_MAX`, the effective-`phi` floor, the kernel, the blob cap, the border margin) fall under the version and the id; GEN-221's identity and the regions' hash are the caller's (ADR 0145 point 7(b), (c)); cell builds are not cached here (ADR 0145 point 8's runtime cache is X2's).

#### Scenario: Threads, partitions and face edges
- **WHEN** the cells of a patch are placed on 1 and 4 threads, in two orders, one at a time, for each class, with the full distribution terms
- **THEN** every instance is bit-identical, marks included; candidates per area at a face centre, an edge and a corner on three radii agree within 2 %; kept instances per area on uniform ground agree within 4 %

#### Scenario: Cross-class rank
- **WHEN** rocks, shrubs and ground cover are placed over a rock flank
- **THEN** no shrub stands in a rock footprint and no ground cover in a rock or shrub footprint (at the footprint of every instance, scale included), every ground-cover candidate outside the built footprints with a rank below its density over `M_tier` is kept unless the border rule drops it near an edge, and a neutral tier under a higher tier keeps its window mean within 5 % of the tier alone

#### Scenario: Lakes and ledges
- **WHEN** a curved lake crosses a cell and a 5 m ledge of more than 45 degrees crosses it, on bodies of 1,737 km, 6,371 km and 15,000 km, with GEN-221's coarse slope as the seam
- **THEN** no instance stands under liquid at its own direction and none stands above its kind's physical cutoff; with the cutoff off shrubs stand on the ledge; `cover_density` is 0 on the ledge with the cutoff and positive without

#### Scenario: The border rule
- **WHEN** a kind of suitability 1 is placed on uniform ground in the cells around a face centre, a face edge and a cube corner
- **THEN** no two kept instances of different cells are closer than the loser's radius, the density in a strip of one kept spacing along the borders is within 6 % of the interior and within one kept spacing of a four-cell corner within 15 %, and the 8 x 8 histogram of in-cell positions has a chi-square per degree of freedom below 1.5

#### Scenario: The clump mask
- **WHEN** a mask is sampled over the sphere and in local windows at a face centre, a face edge, a cube corner and a diagonal, with two seeds and two salts
- **THEN** its mean is `phi` within 4 standard errors, the variogram's largest to smallest direction is below 1.15, the local mean is within 0.05 of `phi`, and the seed and the salt each change the value at most directions

### Requirement: GEN-242 cover_density(d), the one suitability slope and the physical cutoff
`cover_density(d)` SHALL return the tier's density at `d` as the same f64 function `place` keeps a candidate by (the lattice interpolation times the per-kind distribution factor `c a`, the exact liquid gate, the physical slope cutoff, 0 inside a higher-ranked footprint), so the expected count over a cell equals the kept count within 12 %. The suitability's slope driver SHALL be read only through `CoverInputs::slope_cos` (production: GEN-221's channel 0, bit for bit). The candidate cutoff SHALL read the slope of the authoritative height over a central difference of 2 x `CUTOFF_BASELINE_M` (1.5 m, radius-independent) at the candidate's exact direction, against the kind's `slope_max_k`, never a tile or lattice sample.

Verify: A
Status: active
Source: ADR 0145 points 3, 5, 10 and r3 F1, F2 (accepted, owner 2026-12-22, slope option (d)), ADR 0147 (accepted, owner 2026-12-23), S-Instancing-2 X1, GEN-221, CON-14
Detail:
- ADR 0145 point 5, option (d) (owner, 2026-12-22): the suitability keeps GEN-221's slope (`CoverInputs::slope_cos`; `slope_cos_at` is channel 0 alone and shares its code with `driver_vector`); the cutoff is separate and physical: 4 height reads per candidate and per `cover_density` call, at `CUTOFF_BASELINE_M` along the local east and north, so a cell's key support widens by that baseline (point 7(d)); the `slope_cos` of an instance is that physical slope;
- GEN-221's slope (38 m on the Earth, 10 m on a body of 1,737 km) does not see a 5 m ledge; the cutoff does, at every radius (IC9);
- the material agreement (`material_agreement`): per class and range bin, the per mille of instances on a drawn material with compatibility 0 for their kind; recorded in the test log, never a gate;
- the result carries `total = min(sum of the kinds' weights, M_tier)` and `m_tier`: the expected kept instances per square of the tier's spacing, so a candidate of rank below `total / m_tier` is kept; an instance's `rank = thin_rank * total / m_tier` is a stencil rank `(i + 0.5) / N` to 1e-6 at every kept instance; inside the footprint of a higher-ranked instance the density of the lower tiers is exactly 0;
- the parity (ADR 0147 point 9, amending ADR 0145 point 3): the border rule's dip is not modelled by `cover_density`; its share of a cell's count is the strip's share (10 % of a 38 m cell) times the dip, 0.4 %, inside the 12 %; the factors `c a` are the ones `place` multiplies, so the same function holds with the full distribution terms (tested: kept candidates against `total / m_tier` on the flank, the ring and the suppression);
- the cold cost of a call (recorded in TEST-254's Detail, not a gate): the lattices of every tier at `d` (81 driver reads each) and the higher tiers' candidates within the largest reach plus the ring width, transitively, each with its masks and border rule;
- neutral terms: the factor of a tier without a higher tier and without mask gain or affinity is not evaluated (`u_k` is `u_k` bit for bit).

#### Scenario: Density and place are one function
- **WHEN** a rock cell and a ground-cover cell are placed on a flank and the density is evaluated at every kept instance and at every stencil direction
- **THEN** each kept instance's stored rank over its density total over `M_tier` is a stencil rank, the integral of the density over the stencil over `M_tier` is within 12 % of the kept count, and the ground cover's density is 0 at every rock's centre

#### Scenario: The seam and the cutoff
- **WHEN** the seam says 35 degrees while the driver vector says flat, flat while it says 35 degrees, or not a number, and the height is a 60-degree ramp or flat
- **THEN** scree follows the seam only, the ramp excludes every kind whatever the seam says, a flat height with a 60-degree seam keeps the boulder, and the production reader's slope is the driver vector's channel 0 bit for bit
