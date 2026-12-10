## ADDED Requirements

### Requirement: REND-091 The ground's material textures follow the function's sets
When the lit plan turns the surface material function on (REND-080) and the material texture pack is bound, the terrain shader SHALL replace today's ground detail with M2's hex sampling of the two largest texture sets of the function's weights summed per set, each set weighted over the third set's sum, the albedo and roughness levels the function's mean and the sets their variation (Detail). Turned off, no pixel SHALL change, and the product pipelines SHALL hold none of its code.

Verify: A, B, C
Status: planned
Source: Lead 2026-12-10 (S-GroundTex-5 E1, order #241); owner with Carbon 2026-12-10 (D1 of S-GroundTex-4: E1 and M2 promoted into O5); `spikes/sgt4-e4/results/` (E4; F9 31857's hard edge from the cut by slot); SPIKE-161, SPIKE-160, REND-080, REND-044, REND-089, LOOK-015, LOOK-016, GEN-221
Detail:
- the weights: GEN-221's on REND-080's drivers in SPIKE-161's generated form (`sm_mean` built from the body's table when the pipeline is made); each material slot names its set by the layer index of its LOOK-016 entry;
- the sets: the slots' weights summed per layer in two vec4 accumulators (at most 8 layers), added by a component mask, never an indexed local array; the largest `s1`, the second `s2` and the third `s3` by comparisons (the lower layer first on a tie);
- the blend: `w1 = (s1 - s3) / (s1 + s2 - 2 s3)` and `w2 = 1 - w1`; where `s1 + s2 - 2 s3` is below 1e-6, `w1 = 1`. A set's weight is then continuous where any two set sums cross: at `s2 = s3` the second's weight is 0, at `s1 = s2` both are 1/2;
- the second set is skipped where `w2` is below 0.03 and faded in to 0.06 (L11's threshold, applied to `w2`);
- a set's sample: M2 at E3's level 11 (the hex fetch with its cube-edge cross-fade, the two-stage fade over the set's lod 4 to 6 and 6.5 to 8, the distance fade to the set's far value). Each set's period comes from the pack's manifest, not a constant;
- the albedo: the function's mean albedo (`acc.xyz`, REND-080) times the blended ratio of each set's texel luminance to its own mean luminance; the shading normal is M2's blended normal; the diffuse is multiplied by the blended `g` of `rough_ao` (AO x the mip's mean normal length, E3);
- the roughness: the function's mean roughness (`acc.w`) times the blended ratio of each set's texel roughness to its mean roughness (a per-set constant of the pack, no texture read); f0 and metallic from LOOK-016;
- off: the function off, the pack not bound, or a debug view: today's ground detail and REND-080's multiplier as before;
- cost: all ground shading (REND-044's share) at most 2.5 ms, the median at each of the 10 non-alpine poses of the ground baseline (REND-077), RTX, with REND-089's order.

#### Scenario: A set's weight is continuous where two sets cross
- **WHEN** a fragment's set sums are 0.5, 0.25 and 0.25 (the second and third tied)
- **THEN** the first set's blend weight is 1, the second's 0, and the second set is not sampled

#### Scenario: Off by default
- **WHEN** the lit plan carries no surface material part, or the part with the function off
- **THEN** every golden is unchanged and the product pipelines hold none of REND-091's code
