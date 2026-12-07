## Why
S-Erosion-9 E1's land floor (GEN-215, `land_elevation(e0, band)`: a knee at 0.85 of the room the base leaves the band and a rational bend beyond it) flattens the alpine valley floors. The owner's look of 2026-12-07 did not accept E1: the valley floor in the oblique30 pose is flat where pre-E1 had hill relief. The explorer's attribution (`lanes/digest/look-S-Erosion-9-E1E2/flat-valley.md`): in the 4,610 bent lattice nodes (1.8 % of alpine land) the band's deep lobe is as deep as the room (depth over room 1.04 at the median), so the whole lobe is bent with slope `1 / (1 + x)^2` (0.20 at the median); the median 9 x 9 final relief of the bent cells falls from 29.3 m to 18.8 m and the 33 x 33 relief from 145 m to 92 m (0.64 and 0.63 of pre-E1). E1's gate (9 x 9 range under 0.1 m) cannot see a loss of that kind. The owner decided: revise E1 so the valley floors keep their relief, and add a valley-relief bar beside the 0.1 m gate.

## What Changes
- `land_elevation(e0, band, depth_ref)` damps the negative band by `h(d) = s' d + (1 - s') d w / (d + w)` (`w = LAND_DAMP_WIDTH x depth_ref`, `s'` chosen so that the band's deepest value, `depth_ref`, lands on the room `0.9 (e0 - 1 m)`), the C1 form of `s = min(1, room / depth_ref)`; where the room holds `depth_ref` the band is untouched. `depth_ref = MOUNTAIN_BAND_CENTRE x wm x amp` is the band's lower bound (GEN-098), a smooth function of the class weights. The knee and `LAND_FLOOR_KNEE` go.
- `CLASS_SOURCE_VERSION` 11.
- GEN-215 and TEST-205 revised; GEN-098's pointer updated; TEST-212 added (the valley-relief bar: tier-A fixture on nodes plus the bench gate recorded in its detail).

## Impact
- Every store of the class source is another key (`CLASS_SOURCE_VERSION` through `BakeInputs::id()`); every region commit is stale (the base is a stage of the region identity). Terrain goldens on alpine-type ground may move (`golden-review`). The reader (`READER_C1_VERSION` 2) and K5's taper are not changed.
- Measured on the alpine region (bench: `bl_dump`, seed 14, K5 + K7), against pre-E1 and the first form:

| | pre-E1 | first form (main) | this form |
|---|---|---|---|
| bent cells 9 x 9 final relief (x pre-E1) | 29.3 m (1.00) | 18.8 (0.64) | 30.8 (1.05) |
| bent cells 33 x 33 | 145.0 m (1.00) | 91.7 (0.63) | 115.8 (0.7986) |
| never-floored cells 9 x 9 / 33 x 33 (x pre-E1) | 1.00 / 1.00 | 0.58 / 0.63 | 0.91 / 0.79 |
| land cells with B <= 0 | 7,824 | 0 | 0 |
| K5 floor cells (s0 <= 0.25 m; D2 bar 15,956) | 52,094 | 12,738 | 12,507 |
| K5 overshoot (s0 < -0.25 m) | 21,053 | 3,446 | 3,205 |
| 9 x 9 base cells flatter than 0.1 m | 17,326 | 40 | 36 |

- `LAND_DAMP_WIDTH` 0.1 (the lead's pick, for a smooth slope at band = 0): the 33 x 33 ratio is 0.7986. Narrower widths reach 0.80 (0.07: 0.8027, 0.05: 0.8036) at the same 9 x 9 ratio, floor cells, overshoot and flat count, but the width is chosen for the crease and not for the gate; the kinked form (`s` itself, no C1) gives 0.82. The owner set TEST-212's bench bar on 2026-12-07: 9 x 9 at least 0.9, 33 x 33 at least 0.75 of pre-E1 (0.7986 passes).
- Not changed: GEN-022 (the sea rule), K5's taper (GEN-216), the C1 read.

## Earth-specific values (ADR 0108 points 1 and 4)
| Name | Value | Unit | Class | Holder |
|---|---|---|---|---|
| `LAND_FLOOR_SHARE` | 0.9 | share of `e0 - MIN_LAND_M` | calibration (kept from the first form of GEN-215) | `classes` (relief scale); dimensionless, scales with the band; lift deferred, row in `docs/design/adr-a3-earth-audit.md` 4.2 |
| `LAND_DAMP_WIDTH` | 0.1 | share of the band's reference depth | calibration (the lead's pick for a smooth slope at band = 0) | as above |
| `MIN_LAND_M` | 1.0 | m | Earth state (the datum's land floor, GEN-098) | as above |
`MOUNTAIN_BAND_CENTRE` (0.45) and the band's amplitude are GEN-098's. No length, wavelength or planet-radius literal is added (`depth_ref` is derived from the amplitude).

## Test fixtures
`classes.rs` (GEN-215 tests): `land_elevation` takes the reference depth; the knee-based assertions are replaced by the new form's (identity where the room holds `depth_ref`, never under the old rule, the room or the band, strictly decreasing to the last bit of the f64, a slope at depth, C1 across a band of 0, continuity in the base at the two switch points); the real-seed flat-floor test is unchanged (0 of 90,000). The knee assertion `LAND_FLOOR_KNEE` is removed with the constant. `the_class_source_version_goes_with_its_output` carries version 11 and its fingerprint is re-pinned (8656538722808717466 to 5061318017849953435): 64 alpine nodes of seed 14 are added to the hashed points, because the 24 seed-1 points do not reach a damped valley (the hash of the 24 alone is unchanged).
CON-31: no assertion is weakened: each knee assertion is replaced by the one that states the same property for the new form (never under the old rule or the room, monotone, C1), and two are added (the slope at depth, the relief bar of TEST-212).

## For the lead
- The owner's bar (2026-12-07): "decision: E1 bar 0.9 / 0.75 (keeps safe headroom since C1 s is estimated right at ~0.80 before finals are dumped, while still rejecting the 0.63 / 0.70 variants). Agree with the C1 s formula (share 0.9, no shallow protection) and the 0.1 m / B <= 0 / D2 floor guards." TEST-212: 9 x 9 at least 0.9, 33 x 33 at least 0.75 of pre-E1, B <= 0 cells 0, the 0.1 m count kept, floor cells at most 15,956; `LAND_DAMP_WIDTH` 0.1. The fixture's node-level bar (a different measure, on lattice nodes) is 0.8 (3 x 3 nodes 0.86, 5 x 5 nodes 0.81 under this form, 0.29 and 0.55 under the first form).
