## ADDED Requirements

### Requirement: TEST-254 Cover placement oracles and the X2 census
Tier-A tests SHALL verify `GEN-240`, `GEN-241` and `GEN-242` on synthetic worlds (`crates/generators/tests/cover_place.rs`, IC1, IC2, IC9 of `docs/design/instancing-testability.md`), and SHALL log the build time of a cell per class without gating it.

Verify: A
Status: planned
Source: S-Instancing-2 X1 (X2 census of `spike/instancing-patch`), GEN-240, GEN-241, GEN-242, CON-14, CON-30
Detail:
- planned with GEN-240 to GEN-242 until ADR 0145 is accepted;
- the census as tests: grass in a rock footprint is 0 (and none in a shrub's, none of a shrub in a rock's), point evaluation equals the built higher cells, density across a cube-face edge, no grid on uniform ground, the cell-edge rule at a cube corner;
- the build time: `build ms per cell: <class> level L edge E m: T ms, N candidates, K kept` per class on the synthetic flank (on the 2026-12-22 Rasierklinge run with the test profile: rock 6.5 ms, shrub 7.6 ms, ground cover 40 ms per cell with the higher classes point-evaluated); a real-world cell time is recorded by X2's flight;
- the production reads are tested on `Reference(5)`: the slope is GEN-221's channel 0 bit for bit, and cells place bit-exactly on 1 and N threads.
- CON-29 (fresh against incremental after an edit) is the cell cache's, X2's: `place` holds no cache and reads only inputs, and the key words are tested to follow every input.

#### Scenario: The cover oracles
- **WHEN** `cargo xtask test fast` runs the `cover_place` tests
- **THEN** every GEN-240 to GEN-242 scenario passes and the log holds the timing line per class
