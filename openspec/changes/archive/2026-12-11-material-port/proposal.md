## Why
S-GroundTex-5 E1 (the lead's order #241, 2026-12-10). D1 of S-GroundTex-4 (owner with Carbon, 2026-12-10) promoted SPIKE-161's material function and M2 into O5.

E4 measured them together (`spikes/sgt4-e4/results/`):
- ground shading 2.11 to 2.44 ms at the 10 non-alpine baseline poses;
- 2.65 to 3.39 ms at alpine;
- the owner's look positive.

E4 cut the set choice by material slot, which draws hard edges where the second and third materials cross (F9 31857).

## What Changes
- REND-091 (new, renderer): with the surface material function on (REND-080) and the material texture pack bound, the terrain shader replaces today's ground detail with M2.
  - The function's weights are summed per texture set.
  - M2 samples the two largest sets.
  - The set weights are taken over the third set's sum, so no set enters or leaves at a step.
  - The albedo and roughness levels are the function's mean (E1's `acc`); the sets give the variation around their own means.
  - The normal is M2's; the diffuse takes the set's AO x normal length (E3's `rough_ao.g`).
- TEST-232 (new, testing): REND-091's oracles.
  - Tier B: the compute-entry probe of the per-set sums, the top two, the blend weights and their continuity, and M2's sampling against E5-O5's twin.
  - Tier A: the uniform's packing.
  - Tier C: off moves no golden; the bench draws with no hole.
  - RTX: the cost at the 10 non-alpine poses.
- The texture layout is E3's REND-090 (`openspec/changes/texture-pack/design.md`, agreed with spikes on 2026-12-10). The per-material f0 and metallic are E3's LOOK-016; E1 reads them.
- Off by default (until S-GroundTex-5's D2): the product pipelines hold none of the code, and no golden moves.

## Impact
- Specs: renderer (REND-091), testing (TEST-232).
- Code: `crates/render` (the terrain shader's material pipelines, the bind group's texture arrays from E3, the material uniform's second vec4 and per-set constants) and `crates/frame` (the plan part's per-set data).
- Not in this change:
  - per-pixel liquid (E2);
  - the packer (E3);
  - the look layers (E4) and M2 cuts (E5);
  - the default switch and its /bless (D2).
