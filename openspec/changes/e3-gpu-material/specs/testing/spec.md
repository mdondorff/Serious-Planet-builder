## ADDED Requirements

### Requirement: TEST-226 The GPU surface material function is tested against the CPU function, off and on
The shader's material function of REND-080 SHALL be tested at tier B against the CPU function from compute entries, its inputs and plan parts at tier A, its look table (LOOK-015) at tier A, and its views and its off state at tier C (Detail).

Verify: A, B, C
Status: active
Source: Lead 2026-12-09 (S-GroundTex-3 E3, order #226), REND-080, LOOK-015, GEN-221, GEN-222, TEST-225
Detail:
- tier B (`crates/render/tests/oracle_material.rs`, written before the WGSL by explorer): the hash over random cells of the whole i32 range and its limits, bit-exact; 3,000 octaves and cell edges, negative cells and cells of 1.92e9, the cells bit-exact and the values within 2e-6; 3,000 directions as anchor and offset (offsets -3.7, 5.2 and 17.875, directions on the planes' blend edges, cube edges and corners), within 2e-6 of `breakup_from_cells`; the Earth preset under each of its nine rules and none over 2,000 random driver vectors with every corner hit, a zero-sum table (the fallback 1) and shares around S = 1 with overlays, every weight within 1e-4 and the sum 1 within 1e-4; a table whose ramps are at the narrowest width of REND-080's bound (2^-6 of their corners) at magnitudes of 0.7 and 5,000, within 1e-4; at tier A every preset table meets that width; a table beyond the GPU's room refused; the shader's node reads on real node records and words (the offset, the break-up, the liquid depth, the rule; origins whose anchor cells are NaN or subnormal bit patterns) and its shade (the mean appearance within 1e-3, the three largest weights within 1e-4, the dominant material);
- tier A: the plan's table packing and its refusal beyond the room; the node's rule chosen from the region that holds its origin direction (application order, two layers); the anchor cells and fractions from f64 against `breakup`'s own cells; the fragment's offset formula against an f64 `32 R (u - u0)` at offsets up to 2 km on bodies of 1,737 km and 6,371 km (the bound derived: at 2 km the offset is 64,000 cells, where an f32 step is 3.9e-3 cells; the formula rounds about five times at that size, and its f32 inputs `up0`, `rho` and `1/|origin|` once each, about 1.8e-2 in all: within 2e-2 cells; the first value of 1e-2 was under that derivation, measured 1.2e-2; presentation, not the oracle's identical inputs); the look table's reads, refusals and migration;
- tier C (software adapter): every golden view with the function off is unchanged (the whole tier-C suite); the `surface-material` and `surface-weights` views of the material bench draw with no hole and give the dominant material the CPU function gives at the bench's feature points;
- on the reference machine: the terrain pass with the function on against off at the ground baseline's poses (REND-044), reported in the PR;
- not tested: a region's edge on the GPU (presentation by REND-080), the look of the function turned on (the owner's look).

#### Scenario: Against the CPU
- **WHEN** the oracle runs on the software adapter
- **THEN** the hash and the octave cells are bit-exact, the break-up within 2e-6, the weights within 1e-4

#### Scenario: Off
- **WHEN** tier C runs with the default look
- **THEN** no golden moves
