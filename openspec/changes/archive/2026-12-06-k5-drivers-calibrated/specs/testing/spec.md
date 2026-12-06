## ADDED Requirements

### Requirement: TEST-201 K5's drivers: arid erodes less, the exponent 0 is K 1, and the bench holds D1's bars
Tier-A tests SHALL show that the regional solve with the drivers (GEN-211) erodes an arid region materially less than a humid one, that the exponent 0 is the uniform K bit for bit and the thread count enters no bit, and that a spec and a call which disagree about the drivers are refused, and that a commit baked without the drivers reads stale; the recorded read of the bench (not a test) SHALL hold D1's bars.

Verify: A
Status: active
Source: Lead 2026-12-06 (S-Erosion-8 E1), owner 2026-12-05 (D1) and 2026-12-06 (the basin bar at most 25.0 %), GEN-211, WDEF-019, CON-28
Detail:
- tier A (`k5_drivers`): the lowered volume of the fixture solve at weight 0.07 is under 0.7 of that at 2.0 (measured 133,819 m against 278,412 m); `k5_erodibility(K, 0)` is 1 for every K and `(K, 1)` is K; the solve at the exponent 0 with a varying K equals the solve of K 1; 1 and 8 threads equal; the spec's identity differs with the flag and the mismatches are refused
- recorded read, not a test (it needs the S-Erosion-7 bench under `SeriousPlanetData`): the M1 window S0 read (`bl_dump`, seed 15) has closed basins at most 25.0 % (D1 as the owner relaxed it on 2026-12-06 from 23.97 %, main's own value) and p95 depth at most 600 m (main 23.97 % and 499 m), and `lake_rims` reads 0 rim cells under the level on the four regions; the 10 km relief of each region against main is reported, not gated (hills' drop is the arid contrast of GEN-211)
- the three bars are measured at the preset exponent (0.25: M1 24.48 % and 533 m, the S0 read of all three drivers; q 0.1 read 23.77 % and 495 m)

#### Scenario: Fixtures
- **WHEN** the tests named above run
- **THEN** each clause of GEN-211 has an assertion that cites TEST-201
