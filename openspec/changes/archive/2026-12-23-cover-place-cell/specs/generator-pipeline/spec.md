## ADDED Requirements

### Requirement: GEN-240 The cover kind table and the kind's suitability
A body's cover kind table SHALL give each kind an id, a class (rock, shrub, ground cover), a sub-tier, a spacing, a footprint radius, a physical slope cutoff `slope_max_k` in degrees, a compatibility in `[0, 1]` per surface material and trapezoid responses over GEN-221's driver vector; a table with a fault SHALL be refused, naming it, and a body without a table SHALL place no cover and inherit none. A kind's suitability SHALL be `(sum of compat times the material weights) * (product of its responses) * its region scale / max(S_tier, 1)`, `S_tier` the sum of those values over the kinds of its tier; the table's hash SHALL enter a cell's key (ADR 0145 points 4, 5, 7).

Verify: A
Status: active
Source: ADR 0145 (accepted, owner 2026-12-22, slope option (d)), S-Instancing-2 X1, IC1, GEN-221, WDEF-021, CON-14
Detail:
- the table is in memory only (`planet_generators::cover::CoverKindTable`), no WorldDefinition schema step until the owner accepts the cover distribution ADR (CON-10): the kind table's schema, its TOML and its migration are not here;
- a tier is a class or a class's sub-tier (`Tier { class, sub }`); its rank order is `Ord`: rock above shrub above ground cover, within a class the smaller `sub` (the coarser) above a finer one; a tier's spacing is the finest of its kinds' (at least 0.1 m); a surface-type rule scales a kind by at most `MAX_REGION_KIND_SCALE` (4);
- responses read the driver vector after the material table's surface-type bias and the break-up (`channel + bias + k (breakup - 0.5)`), as GEN-221's materials do; the slope driver is channel 0 as given by the one slope read (GEN-242);
- `content_hash` is stable under an empty rule and changes with any kind, response, compatibility, footprint or rule.

#### Scenario: A table and a barren body
- **WHEN** the barren table and a table with each fault (a compatibility above 1, an unknown material, a spacing of 0, a negative footprint, a cutoff above 90 degrees, unpaired open ends, a repeated id, a scale above 4) are given
- **THEN** the barren table places nothing and has no tiers, each faulty table is refused naming its fault, and the hash follows the content

#### Scenario: A tier sums to one at most
- **WHEN** driver vectors sweep slope, temperature, precipitation and fill, with and without liquid, a 34-degree slope and a non-finite liquid depth
- **THEN** every `u_k` is in `[0, 1]`, a tier's total is at most 1, the shrub's 28-degree cutoff gates it out at 34 degrees, and liquid zeroes every kind

### Requirement: GEN-241 place(cell): the cover placement field
`place(cell)` SHALL be one pure CPU function, f64 with `libm`, bit-exact on any thread count, order and partitioning (CON-14, CON-30): a planet-fixed cell at the tier's level yields candidates of an equal-area count (the cell's spherical area over the tier's spacing squared) from the tier's stencil; a candidate of rank `r` is kept iff `r` is below the density at its direction (the cell's shared-border lattice, the exact liquid and slope gates), no higher-ranked instance's footprint holds it and the cell-edge rule does not drop it. Higher-ranked instances SHALL be point-evaluated by the same predicate, never read from built cells.

Verify: A
Status: active
Source: ADR 0145 points 1, 2, 3, 6 (accepted, owner 2026-12-22, slope option (d)), S-Instancing-2 X1 (`spike/instancing-patch` 848076396), IC2, IC9, CON-03, CON-28, CON-29, CON-30, CON-11
Detail:
- the cell level is the one whose edge is nearest the class's target (rock 128 m, shrub 64 m, ground cover 32 m) on the body's radius; a cell of another level is refused naming it; the realised edge varies with the radius (38 m for the 32 m target on the Earth);
- the realised edge is within 0.71 to 1.41 times the target (the level rounds in log2), and the per-cell budgets hold at the upper end; a kind's footprint is at most `MAX_FOOTPRINT_M` (8 m, refused above it), which bounds the point evaluation's reach; a cell whose area over the tier's spacing squared exceeds `MAX_CELL_CANDIDATES` (65,536) is refused naming it, never capped; `place` and `cover_density` refuse a table with a fault (GEN-240); a candidate whose height is not finite is not placed;
- the stencil is the 2D R2 sequence with a cell-hashed shift, rotation and flip (`stencil_uv`); its point set is the distribution ADR's to change; candidate `i` has rank `(i + 0.5) / N`; a kept candidate stores `rank / S` (quantised to 16 bits for distance thinning, `thin_keep`) and picks its kind in id order by cumulative `u_k / S`;
- the cell-edge rule: a candidate is dropped when a candidate of a neighbouring cell (`neighbors8`, across cube faces) of lower rank (then the lower cell id) lies within `BORDER_SPACING_FRACTION` (0.5) of the tier's spacing; it reads the neighbours' stencils, never their density;
- cross-class rank (ADR 0145 point 6): a candidate inside the footprint of an accepted higher-ranked instance (rock above shrub above ground cover; a coarser sub-tier above a finer) is dropped; the higher tiers are evaluated at the candidates within the region's reach and the footprint reach of each level, so an instance exists iff `place` of its own cell keeps it; a finer sub-tier changes no coarser tier;
- reads (`CoverInputs`): GEN-221's driver vector and surface type, the height, the lake-aware liquid depth and the slope, every one at a direction; `Gen221Inputs` is the production reader; no tile, camera or resident state is read; the cell-local f32 offset is from the cell anchor `centre * (R + h)` (CON-11);
- the shared-border lattice has `(LATTICE_INTERVALS + 1)^2` = 81 nodes of the cells' exact border directions, bit-identical along a shared edge, across a cube face too;
- a cell's key words (`placement_identity_words`): the kind table's hash, the surface material table's hash, the radius, the face mapping, the tier, the seed, `PLACE_VERSION` 1 and the implementation id `cover-place-v1`; GEN-221's identity and the regions' hash are the caller's (ADR 0145 point 7(b), (c)); cell builds are not cached here (ADR 0145 point 8's runtime cache is X2's).

#### Scenario: Threads, partitions and face edges
- **WHEN** the cells of a patch are placed on 1 and 4 threads, in two orders, one at a time, for each class
- **THEN** every instance is bit-identical; candidates per area at a face centre, an edge and a corner on three radii agree within 2 %; kept instances per area on uniform ground agree within 4 %

#### Scenario: Cross-class rank
- **WHEN** rocks, shrubs and ground cover are placed over a rock flank and the ground cover is also placed without the higher classes
- **THEN** no shrub stands in a rock footprint, no ground cover in a rock or shrub footprint, and the ground cover equals the class-free cell minus what the built higher cells cover, bit for bit

#### Scenario: Lakes and ledges
- **WHEN** a curved lake crosses a cell and a 5 m ledge of more than 45 degrees crosses it, on bodies of 1,737 km, 6,371 km and 15,000 km, with GEN-221's coarse slope as the seam
- **THEN** no instance stands under liquid at its own direction and none stands above its kind's physical cutoff; with the cutoff off shrubs stand on the ledge; `cover_density` is 0 on the ledge with the cutoff and positive without

#### Scenario: No grid
- **WHEN** ground cover is placed on uniform ground over 49 cells
- **THEN** the density in a 1 m strip along the borders is within 6 % of the interior, the 8 x 8 histogram of in-cell positions has a chi-square per degree of freedom below 1.5, and no two instances of different cells are closer than the cell-edge rule's reach, at a cube corner and across a face edge too

### Requirement: GEN-242 cover_density(d), the one suitability slope and the physical cutoff
`cover_density(d)` SHALL return the tier's density at `d` as the same f64 function `place` keeps a candidate by (the lattice interpolation times the per-kind distribution factor, the exact liquid gate, the physical slope cutoff, 0 inside a higher-ranked footprint), so the expected count over a cell equals the kept count within 12 %. The suitability's slope driver SHALL be read only through `CoverInputs::slope_cos` (production: GEN-221's channel 0, bit for bit). The candidate cutoff SHALL read the slope of the authoritative height over a central difference of 2 x `CUTOFF_BASELINE_M` (1.5 m, radius-independent) at the candidate's exact direction, against the kind's `slope_max_k`, never a tile or lattice sample. The distribution factor SHALL be exactly 1 until the distribution ADR is accepted.

Verify: A
Status: active
Source: ADR 0145 points 3, 5, 10 and r3 F1, F2 (accepted, owner 2026-12-22, slope option (d)), S-Instancing-2 X1, GEN-221, CON-14
Detail:
- ADR 0145 point 5, option (d) (owner, 2026-12-22): the suitability keeps GEN-221's slope (`CoverInputs::slope_cos`; `slope_cos_at` is channel 0 alone and shares its code with `driver_vector`); the cutoff is separate and physical: 4 height reads per candidate and per `cover_density` call, at `CUTOFF_BASELINE_M` along the local east and north, so a cell's key support widens by that baseline (point 7(d)); the `slope_cos` of an instance is that physical slope;
- GEN-221's slope (38 m on the Earth, 10 m on a body of 1,737 km) does not see a 5 m ledge; the cutoff does, at every radius (IC9);
- the material agreement (`material_agreement`): per class and range bin, the per mille of instances on a drawn material with compatibility 0 for their kind; recorded in the test log, never a gate;
- the parity: an instance's `rank = thin_rank * total(dir)` is a stencil rank `(i + 0.5) / N` to 1e-6 at every kept instance; inside the footprint of a higher-ranked instance the density of the lower tiers is exactly 0;
- `distribution_factor(kind, d)` is `1.0` for every kind and direction, so `u_k * factor` is `u_k` bit for bit; the per-kind clustering is the distribution ADR's (S-Instancing-2 P2).

#### Scenario: Density and place are one function
- **WHEN** a rock cell and a ground-cover cell are placed on a flank and the density is evaluated at every kept instance and at every stencil direction
- **THEN** each kept instance's stored rank over its density total is a stencil rank, the integral of the density over the stencil is within 12 % of the kept count, and the ground cover's density is 0 at every rock's centre

#### Scenario: The seam and the cutoff
- **WHEN** the seam says 35 degrees while the driver vector says flat, flat while it says 35 degrees, or not a number, and the height is a 60-degree ramp or flat
- **THEN** scree follows the seam only, the ramp excludes every kind whatever the seam says, a flat height with a 60-degree seam keeps the boulder, and the production reader's slope is the driver vector's channel 0 bit for bit
