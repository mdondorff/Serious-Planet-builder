## ADDED Requirements

### Requirement: TEST-206 The regional solve's uplift taper is tested at the plain and at the plateau
A tier-A test SHALL cover GEN-216: the regional solve's carve parameters hold the taper of 40 m (`EARTH_K5_UPLIFT_TAPER_M`) and the carve's default stays 60 m; a flat plain at 45 m keeps its whole uplift under the regional taper and loses over a tenth of it under 60 m (the test fails on 60 m); a plain at 10 m keeps over 1.5 times the lift; a plateau at 500 m is the same bits under both, and a plain at the sea level gets none; and `REGION_FRONT_VERSION` is 4 (asserted in that test: the pins of TEST-168 compare the fixture's bytes only when every version is as pinned, so they would not catch a forgotten bump).

Verify: A
Status: active
Source: Lead 2026-12-06 (S-Erosion-9 E2), GEN-216, GEN-100
Detail:
- covered elsewhere: a carve without uplift is unchanged by the taper (GEN-100's taper test, `bake_kernels.rs`);
- not tested: the bench numbers of the taper matrix (alpine floor cells, D1 reads, the coastal plain): they are measured on the bench (heavy) and recorded in GEN-216's detail and the matrix file; that the taper multiplies the drivers' per-cell uplift (GEN-211) and that the global bake's bits are unchanged (the global carve's default is not touched); the fixture of TEST-168 does not move its bytes with the taper.

#### Scenario: The taper test
- **WHEN** the regional solve's carve parameters are read and the plains and the plateau are carved under them
- **THEN** the taper is 40 m, the plain at 45 m keeps its whole uplift, the plain at 10 m keeps more than 1.5 times its 60 m lift, and the plateau is the same under both tapers
