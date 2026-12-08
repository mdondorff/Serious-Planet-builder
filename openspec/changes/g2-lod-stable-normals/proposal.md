## Why
SPIKE-157 found the LOD seam of the lit ground in the stored texel normals: each level shows its own, aliased lattice of the 16 to 64 m relief, so a level boundary jumps over 2/255 at 20 to 30 % of its pixel pairs on rough ground. SPIKE-158 costed the options; the owner chose, on 2026-12-08, option 1b at 15 bits (D1): the child shows its parent's normals as it morphs onto the parent.

## What Changes (S-GroundTex-2 E2)
- GEN-025: the slot grows by the parent block, `4 (cells / 2 + 1)^2` bytes (1,156 B at cells 32, 9,812 -> 10,968), the parent's own normal words of the tile's quadrant, bit for bit; `MESH_VERSION` 11 -> 12 (the pack payload version stays 4: the key carries the mesh version); the tile builder reads the parent's lattice normals at the parent's own directions and heights, so no parent tile is built.
- REND-078: the lit fragment normal is `normalize(mix(own, parent, m))` with the vertex morph `m`; the parent block is read only where `m > 0`, the own texels not where `m >= 1`; the debug stage, the vertex stage and previews keep their normals.
- Twin `look::shading::blend_normal`, `ground_probe` compute entry and tier-B oracle, `tile_reads_morphed` in the bench, the boundary statistic of SPIKE-157 in Rust as the tier-C test (TEST-219); TEST-213's rough ramp bar flips from "over 2/255" to "none".
- REND-068 amended; pins of the slot size, the pool slot counts, the manifest hashes and the pack version follow the version.

Expected golden changes:
- lit_aerial20km_ev15: the lit ground of nodes with a morph factor above 0 shows the blend of the own and the parent's normal (REND-078)
- lit_ground_eye0p5m_natural_ev14p5: the lit ground of nodes with a morph factor above 0 shows the blend of the own and the parent's normal (REND-078)
- lit_ground_eye1p8m_natural_ev14p5: the lit ground of nodes with a morph factor above 0 shows the blend of the own and the parent's normal (REND-078)
- lit_ground_march_10deg_ev14p5: the lit ground of nodes with a morph factor above 0 shows the blend of the own and the parent's normal (REND-078)
- lit_ground_march_2deg_ev14p5: the lit ground of nodes with a morph factor above 0 shows the blend of the own and the parent's normal (REND-078)
- lit_ground_march_aerial_10deg_ev14p5: the lit ground of nodes with a morph factor above 0 shows the blend of the own and the parent's normal (REND-078)
- lit_ground_march_aerial_2deg_ev14p5: the lit ground of nodes with a morph factor above 0 shows the blend of the own and the parent's normal (REND-078)
- sky_aerial20km_ev15: the aerial view's lit terrain under the sky shows the blended normal (REND-078)
- water_class_coast_aerial2km: the terrain drawn under the water class view shows the blended normal (REND-078)
- water_class_lake_mask_stripes: the terrain drawn under the water class view shows the blended normal (REND-078)
- water_class_lava_lake: the terrain drawn under the water class view shows the blended normal (REND-078)

## Impact
- Format: slot layout and `MESH_VERSION` (packs, caches and stores of version 11 are refused or rebuilt; old stores need not stay compatible, owner 2026-11-05).
- Expected golden changes: the section above (the candidates of `cargo xtask test gpu` on the software adapter; the CI and RTX candidates are the same names unless the review says otherwise); lit, sky and water views escalate to the owner's /bless as ADR 0096 says.
- Cost: about +12 % slot bytes (the pool holds 0.89 of today's tiles), 4 more words per fragment where `m > 0`, 4 fewer where `m >= 1`; reported in one perf window (not gated).

## Earth-specific values (ADR 0108 points 1 and 4)
None.

## Test fixtures
Existing tests that pin the slot size, the strides and the known answers of `MESH_VERSION` 11 move to the new values; none is weakened, skipped or deleted.
