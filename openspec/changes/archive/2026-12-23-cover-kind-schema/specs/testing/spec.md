## MODIFIED Requirements

### Requirement: TEST-254 Cover placement oracles and the X2 census
Tier-A tests SHALL verify `GEN-240`, `GEN-241` and `GEN-242` on synthetic worlds (`crates/generators/tests/cover_place.rs` and `cover_distribution.rs`, IC1, IC2, IC9 of `docs/design/instancing-testability.md`), SHALL measure the window-mean ensemble and the cost of a cell with three tiers, and SHALL log the build time of a cell per class without gating it.

Verify: A
Status: active
Source: S-Instancing-2 X1 (X2 census of `spike/instancing-patch`), ADR 0147, GEN-240, GEN-241, GEN-242, CON-14, CON-30
Detail:
- the census as tests: grass in a rock footprint is 0 (and none in a shrub's, none of a shrub in a rock's), the built higher cells and point evaluation agree, density across a cube-face edge, no grid on uniform ground, the border rule at a cube corner;
- the distribution tests (`cover_distribution.rs`): the table's hash and blue-noise prefixes; the mask's mean and orientation; neutral terms as ADR 0145's predicate; 1 and 4 threads and two partitions bit-equal with the full terms; clustering above neutral (variance to mean) with the window mean inside the bound; the ring and a target's footprint; every refusal; every field and the seed re-keying a cell; `M_tier` and the candidate count; the border property and the dip;
- the window bound itself and the ensemble are heavy-only: the tests of `cargo xtask test fast` check the window mean of single runs (within 5 to 12 %) and the other scenarios; the measurements are `#[ignore]` (release, `cargo xtask heavy`): `ensemble_window_mean_within_the_bound_two_and_three_tiers`, `ensemble_grass_over_hard_core_rocks_recorded`, `cost_of_three_tiers_on_the_real_point_evaluation`, `blue_table_regenerates`;
- the ensemble (production, 12 seeds with salts, uniform suitability, ratio to the neutral kind alone, mean and standard error): two tiers boulder 1.0071 +- 0.0104, scree 1.0066 +- 0.0063, grass 1.0129 +- 0.0120; three tiers boulder 1.0071, scree 1.0066, shrub 1.0168 +- 0.0069, grass 1.0113 +- 0.0127; all within the bound of 0.05; grass over evenly spaced rocks (the rocks' mask gain 0): 1.0736 +- 0.0173, outside the bound (the spike measured 1.052): the residual of a Poisson normaliser against a non-Poisson higher tier, ADR 0147 point 1's open case for the owner, a recorded measurement and not a gate (`ensemble_grass_over_hard_core_rocks_recorded`, no assertion);
- the cost (release, one thread, a cold `Ev`; recorded, not a gate): a cell with three tiers on a uniform world: rock 6 ms (1,996 candidates), shrub 10 ms (2,042), ground cover 71 to 76 ms (12,386; the X2 feed's longest cell was 75 ms); on the flank world: 6, 11 and 76 to 88 ms; on a real field through `Gen221Inputs` (`Reference(5)`, few suitable candidates) 7, 30 and 41 to 60 ms; a cold `cover_density` with three tiers: median 1.5 to 1.9 ms on the synthetic worlds and 16 ms on the real GEN-221 reads (the lattices' driver reads dominate), worst 28 ms;
- the production reads are tested on `Reference(5)`: the slope is GEN-221's channel 0 bit for bit, and cells place bit-exactly on 1 and N threads;
- CON-29 (fresh against incremental after an edit) is the cell cache's, X2's: `place` holds no cache and reads only inputs, and the key words are tested to follow every input.

#### Scenario: The cover oracles
- **WHEN** `cargo xtask test fast` runs the `cover_place` and `cover_distribution` tests
- **THEN** every GEN-240 to GEN-242 scenario but the heavy-only ensemble passes and the log holds the timing line per class
