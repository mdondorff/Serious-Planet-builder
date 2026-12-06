## Why
S-Erosion-9 E1 (landform-erosion O10): K5 takes the base's cells at or under 0 m as sea outlets, and 40.8 % of the alpine valley floors drain to 52 small spots of them. Spikes' census (SPIKE-154 section 2, `ocean-census.md` section 5) found them: not sea components of the continent field, but the overshoot of the base's C1 read (`read_elevation_c1`, an unbounded Catmull-Rom) at the foot of a steep drop to the flat floor of exactly 1.0 m that `elevation_m_with` makes under a negative hill band (alpine 30,463 cells, 316 km2). The owner decided (D1, 2026-12-06): a smooth floor, no flat 1.0 m shelf, GEN-022 as it is.

## What Changes
- `read_elevation_c1` takes capped tangents at nodes on a step near the datum (a tangent cap, not a clamp: a clamp steps at lattice lines, GEN-188's history); bits unchanged away from steps and above 400 m; `READER_C1_VERSION` 2; the field's tight bounds use the same blend.
- `ClassSource::elevation_m_with` takes `land_elevation(e0, band)`: a valley floor follows the base (10 % of its height above `MIN_LAND_M` at the lowest) instead of the flat 1.0 m; `CLASS_SOURCE_VERSION` 10.
- GEN-215 and TEST-205 added; GEN-098 and GEN-107 point at them.

## Impact
- Every region commit is stale (the C1 reader is a stage of the region identity) and every store of the class source is another key (`CLASS_SOURCE_VERSION`); `GLOBAL_VERSION` does not move. Terrain goldens near steps and low ground move (`golden-review`).
- Not changed: GEN-022 (the sea rule; the one Caspian-size basin stays dry), K5's taper (E2, GEN-216, benched together with this), the continent stage.
- Measured on the alpine box: the pits of the read are gone (7,824 L cells at or under 0 m to 0) and the flat floor with them (30,463 cells).
