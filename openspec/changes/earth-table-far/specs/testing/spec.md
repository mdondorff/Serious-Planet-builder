## MODIFIED Requirements

### Requirement: TEST-224 The surface material table and point query are tested at tier A
Tier-A tests SHALL cover the surface material table (WDEF-021), its hash (WDEF-022), the region content-hash rule (WDEF-012), the point query (GEN-221) and the break-up (GEN-222), each against an oracle written in the test, not by calling the code under test for the expected value: the trapezoid and the shares from their formulas, the hash's corner values from the hash written in the test, the residency and partition checks by bit equality across runs.

Verify: A
Status: active
Source: S-GroundTex-3 E2, owner 2026-12-07 (P1 to P4), WDEF-021, WDEF-022, GEN-221, GEN-222, CON-29, CON-30
Detail:
- `crates/world-def/tests/surface_material.rs`: both presets (versions 3 and 4) entry by entry against WDEF-021's tables; the round trip; every refusal; the migration of the version-2 and version-3 fixtures to version 4 with version 3's preset written in, their equality, and the version-4 fixture; the step from 3 on a body left out, a body listed and a body with its own table; the hash scenarios of WDEF-022 (what moves it, what does not) and the region content-hash rule of WDEF-012;
- `crates/generators/tests/surface_material.rs`: the trapezoid at its corners, open ends, steps and break-up shift; the shares on hand-made suitabilities (`S` below 1, at 1, above 1, zero), the overlays' attenuation, the sum within 1e-12 over 10,000 random inputs; a region's bias and scale and the order of overlapping regions; the query on a synthetic field, channel source and liquid source at directions over the whole sphere: bits equal on 1 and 8 threads, in two orders, with a memoising cache evicted at random, and after an edit and its revert; the height tile over a mode-0 region before and after a non-anchor point moves; the break-up's continuity, range and world anchoring (GEN-222's scenarios); the cost timing printed;
- `crates/cache/tests/commit_channels.rs`: the query over the channel planes of one commit and of the same planes split into two commits at a tile boundary gives the same bits;
- `crates/frame/tests/plan.rs` and `crates/frame/tests/terrain.rs`: the material hash in both bundles, and an older bundle loading with none.

#### Scenario: The oracles
- **WHEN** the tier-A suite runs
- **THEN** every test above passes on every platform, and none takes its expected value from the function it checks
