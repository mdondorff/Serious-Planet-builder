## Why
S-Erosion-9 E2 (landform-erosion O10): K5's regional solve tapers the uplift of a cell by `smoothstep(0, 60 m, h)`, so under 60 m a floor loses its gradient and grades to the sea level (SPIKE-154 mechanism B). On the E1 base the alpine K5 floor cells (land, `s0 <= 0.25 m`) are 16,357, 25.6 % of the 63,826 of the sprint's reference: D2's bar (at most 25 %, owner 2026-12-06) is missed by 357 cells.

## What Changes
- `region_carve_params` sets `uplift_taper_m` to `EARTH_K5_UPLIFT_TAPER_M` (40 m), an Earth-preset value (ADR 0108 point 1; it belongs in the world definition); the global bake's pass 1 keeps the carve's default of 60 m (GEN-100); `REGION_FRONT_VERSION` 4.
- GEN-216 and TEST-206 added; GEN-100 and the region bake's requirement name the regional taper.

## Impact
- Every region commit is stale (the region front's version is in the region identity). `GLOBAL_VERSION`, `BAKE_KERNEL_VERSION` and `CLASS_SOURCE_VERSION` stand; no global store or class-source store goes stale.
- The fixture of TEST-168 does not move its bytes with the taper alone. After the merge of E3 (lake rims at version 5, whose own pin of slot 12 was still 3, so the hash check never ran) the pins carry the region front at 4 and the lake rims at 5, with the hashes measured at those versions. The pin test now fails when the versions differ from the pinned list, naming the versions and both hashes, so that a version raise without a re-pin can no longer switch the guard off (the lead's order, 2026-12-07; it strengthens the test, CON-31); TEST-168 is MODIFIED in the delta (one Detail line).
- Measured (seed 14, `bl_dump --s0`, main with E1, `lanes/digest/o9-probe/e2-taper-matrix.md`): alpine floor cells 16,357 (60 m), 12,738 (40 m, 20.0 %), 9,702 (30 m), 6,625 (20 m), 4,819 (10 m), 3,739 (5 m); D1's M1 basins 24.48 % and depth p95 533 m, R1h 9.6 to 10.2 %, hills and piedmont: no change with the taper; K5's read overshoot (`s0 < -0.25 m`) 3,852 -> 3,446 in alpine, 1,880 -> 385 on the coast.
- The price: a smaller taper lifts a low plain. At 40 m a plain under 10 m is untouched (p95 0.0 m, at most 3.4 m) and a plain at 10 to 60 m rises 6.3 m on average; at 20 m a plain under 10 m rises up to 13 m (SPIKE-99's concern), which is why 40 m and not smaller.

## Earth-specific values (ADR 0108 points 1 and 4)
| Name | Value | Unit | Source | Holder |
|---|---|---|---|---|
| `EARTH_K5_UPLIFT_TAPER_M` | 40 | m above the sea level | the taper matrix above: the largest measured constant (60, 40, 30, 20, 10, 5 m) that meets D2 with margin and leaves a coastal plain under 10 m unlifted | a world parameter (the relief scale) is the holder to come; today a named constant of the region bake |

## For the lead
- ADR 0108 point 1: `EARTH_K5_UPLIFT_TAPER_M` has no world-definition holder yet; the lead accepted the deviation as tracked and easy to reverse (2026-12-07), as for E1's cap heights; the audit row is in `docs/design/adr-a3-earth-audit.md` (section 4.2).
- The global bake's first pass keeps the carve's default taper (60 m): its entry (`bake::build`: `build_resident`, `PlanParams::standard_for`) is called only from `examples/landmass_scale.rs` and generators tests, and K7's pass-2 carve has no uplift (the taper is inert), so no screen and no region commit reads it; BUILD-088 names that path off-limits for O8; the lead accepted keeping two values on that ground (2026-12-07). Three research examples (`edit_cases`, `k7_region`, `landmass_scale`) copy the region's carve settings with the default taper and no longer mirror the region bake; they are not changed.
- The same commit corrects the E1 proposal's description of the coast-test fix (the archived `s9-base-read/proposal.md`): the first version said the selection filter drops points, the shipped test asserts both kinds.
- The `lake_rims` check of D1 (rims under level 0), the H1-aligned valley steps and the K5 read overshoot of the combined bench are read on the E1 + E2 bench re-bake and reported there.
