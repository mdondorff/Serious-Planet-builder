## Why
S-Erosion-9 E1 (landform-erosion O10): K5 takes the base's cells at or under 0 m as sea outlets, and 40.8 % of the alpine valley floors drain to 52 small spots of them. Spikes' census (SPIKE-154 section 2, `ocean-census.md` section 5) found them: not sea components of the continent field, but the overshoot of the base's C1 read (`read_elevation_c1`, an unbounded Catmull-Rom) at the foot of a steep drop to the flat floor of exactly 1.0 m that `elevation_m_with` makes under a negative hill band (alpine 30,463 cells, 316 km2). The owner decided (D1, 2026-12-06): a smooth floor, no flat 1.0 m shelf, GEN-022 as it is.

## What Changes
- `read_elevation_c1` takes capped tangents at nodes on a step near the datum (a tangent cap, not a clamp: a clamp steps at lattice lines, GEN-188's history); bits unchanged away from steps and above 400 m; `READER_C1_VERSION` 2; the field's tight bounds use the same blend.
- `ClassSource::elevation_m_with` takes `land_elevation(e0, band)`: a valley floor follows the base (10 % of its height above `MIN_LAND_M` at the lowest) instead of the flat 1.0 m; `CLASS_SOURCE_VERSION` 10.
- GEN-215 and TEST-205 added; GEN-098 and GEN-107 point at them.

## Impact
- Every region commit is stale (the C1 reader is a stage of the region identity) and every store of the class source is another key (`CLASS_SOURCE_VERSION`: the class-source global bake of every seed, the relief store and the class inputs cache are re-keyed through `BakeInputs::id()`); `GLOBAL_VERSION` does not move (the legacy bake is unchanged). The eroded C1 field's keys move through the reader (`EROSION_C1_VERSION` folds `READER_C1_VERSION`). Terrain goldens near steps, on low ground and on the sea floor move (`golden-review`); the cap acts wherever adjacent differences of one sign differ by more than a factor of 3, at an extremum whose larger difference is over 1.5 times the smaller, or beside a flat node, at or under 400 m.
- Not changed: GEN-022 (the sea rule; the one Caspian-size basin stays dry), K5's taper (E2, GEN-216, benched together with this), the continent stage.
- Measured on the alpine box: the pits of the read are gone (7,824 L cells at or under 0 m to 0) and the flat floor with them (30,463 cells).

## Earth-specific values (ADR 0108 points 1 and 4)
| Name | Value | Unit | Source | Holder |
|---|---|---|---|---|
| `EARTH_C1_CAP_FULL_BELOW_M` | 100 | m above the datum | SPIKE-154's seed-14 bench: the undershoot of a drop is up to 11 % of its height, so a floor that matters (a few metres) is under it | a world parameter (the relief scale) is the holder to come; today a named constant of the reader |
| `EARTH_C1_CAP_NONE_ABOVE_M` | 400 | m above the datum | the same: above it the read is today's, so mountains are untouched | as above |
| `MIN_LAND_M` | 1.0 | m | existing (GEN-098) | the datum's land floor |
The shares (`LAND_FLOOR_SHARE` 0.9, `LAND_FLOOR_KNEE` 0.85, the tangent knees and limits) are dimensionless.

## Test fixtures
`runtime_layer.rs`'s coast test picked the first five random directions on the first 3 m above the sea and asserted that the layer has a change there (`change.abs() > 1e-3`); which directions fall on those 3 m moves with the base's read (the cap lifts reads beside a step to the floor, about 1 m), and one of the first five now falls on an absent tile of the test's layer (change 0). The test now collects both kinds (up to five with a change, up to five on an absent tile) and asserts both bit for bit: with a change, `height = band + fade x change` (the old assertion, unchanged); on an absent tile, `change == 0` and `height = band` (new); each list holds at least 3. Measured: 2,499 of 400,000 draws fall on the first 3 m, 170 of them on an absent tile; nothing was relaxed.

## For the lead
- ADR 0108 point 1: `EARTH_C1_CAP_FULL_BELOW_M` and `EARTH_C1_CAP_NONE_ABOVE_M` are Earth-preset heights with no world-definition holder yet; the lead accepted the deviation as tracked and easy to reverse (2026-12-07) and the two rows are in `docs/design/adr-a3-earth-audit.md` (section 4.2).
- CON-31: the coast test weakens no assertion (above); the lead confirmed it on #1887.
