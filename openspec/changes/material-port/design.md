## Sources
- E3's layout note, `openspec/changes/texture-pack/design.md` (REND-090, LOOK-016, TEST-231, ADR 0140), agreed with spikes on 2026-12-10:
  - bind group 0 binding 8 `albedo_height` (BC7 sRGB, a the height);
  - binding 9 `normal` (BC5, z rebuilt);
  - binding 12 `rough_ao` (BC5, g = AO x L);
  - binding 11 the sampler (trilinear, repeat, no anisotropy);
  - an uncompressed fallback decoded at load for adapters without BC;
  - the pack's manifest gives each set's period, mean roughness and mean luminance.
- SPIKE-161's generated `sm_mean` (`spike/sm-spillfree` cceee5aab) and E4's port (`spike/sgt4-e4` 47f74f2e3: `e5.wgsl` at level 11, the gloss fix).

## Decisions
- The level and the variation:
  - E1's `acc` (the weights' mean appearance) is the albedo and roughness level;
  - the sets give only ratios to their own means: luminance for albedo, roughness for roughness;
  - so a set never carries a colour of its own;
  - per-set colour accumulators are not needed (E4's merge of two slots of one set goes away);
  - the result is continuous wherever the function is.
- The blend over the third set: `w1 = (s1 - s3) / (s1 + s2 - 2 s3)`. Of the forms that sample two sets, it is the one whose weights are continuous where any two sums cross. E4 cut by slot, and E5 summed by set but blended the top two by their raw sums; both stepped where the second and third crossed (F9 31857).
- Per-set sums in two vec4:
  - `acc_s0 += w * vec4(layer == 0, ..., layer == 3)` and the same for 4 to 7;
  - no indexed local array (SPIKE-161's register lesson);
  - at most 8 layers, which E3's pack keeps (5 sets today).
- The per-set constants in the uniform: the mean roughness, the mean luminance, the period in m. They are read once per set, with no texture read (the gloss fix's last-mip read goes away).
- M2's code is ported from `e5.wgsl` at level 11 with its switches fixed:
  - the ladder levels, the split mask and the colour mode become constants;
  - the code paths of other levels are removed;
  - E5's legacy `material_weights` path and its slope break-up are not ported (E4's cut).
- The pipelines: REND-080's material pipelines carry REND-091 only when the pack is bound; the product pipelines are unchanged (TEST-226's off test).

## Order of work
1. Tier-A and tier-B oracles (TEST-232) on CPU twins, with a synthetic uncompressed pack in E3's layout, so E1 does not wait for E3's packer.
2. The uniform's second vec4 and per-set constants (frame).
3. The WGSL: the selection, the blend, M2's port, the composite.
4. The bind group's arrays from E3's pack (the CI pack in tests).
5. The RTX window: the 10 non-alpine poses on REND-089's order.
