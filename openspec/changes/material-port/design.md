## Sources
- E3's layout note, `openspec/changes/texture-pack/design.md` (REND-090, LOOK-016, TEST-231, ADR 0140), agreed with spikes on 2026-12-10:
  - bind group 0 binding 8 `albedo_height` (BC7 sRGB, a the height);
  - binding 9 `normal` (BC5, the direction stereographic; the lead, 2026-12-10);
  - binding 12 `rough_ao` (BC5, g = AO x L);
  - binding 11 the sampler (trilinear, repeat, no anisotropy);
  - an uncompressed fallback decoded at load for adapters without BC;
  - the pack's manifest gives each set's period, mean roughness and mean luminance.
- SPIKE-161's generated `sm_mean` (`spike/sm-spillfree` cceee5aab) and E4's port (`spike/sgt4-e4` 47f74f2e3: `e5.wgsl` at level 11, the gloss fix).

## Dependencies
- REND-090, LOOK-016 and the pack: E3's change `texture-pack` (spikes).
- REND-089: #1982 (explorer).
- REND-044 at 2.5 ms: the change `ground-share-2p5` (#1986).
- Until E3 lands, the oracles and the code run on a synthetic uncompressed pack in REND-090's layout. The archive waits for all three on main.

## Decisions
- The level and the variation:
  - the function's `acc` gives the albedo and roughness levels;
  - each set gives only ratios to its own means (luminance for albedo, roughness for roughness);
  - no set carries a colour of its own, so no per-set colour accumulators are needed;
  - the result is continuous wherever the function is.
- The blend (REND-091's Detail): `w1 = (s1 - s3) / (D + e)`, `w2 = (s2 - s3) / (D + e)`, `D = s1 + s2 - 2 s3`, `e = 0.02`, the rest a flat share.
  - The weights are continuous everywhere: the denominator is at least `e`, and the form is symmetric in the first two sets.
  - A rank swap of the first two moves nothing.
  - The departing set's weight is 0 where the second and third swap.
  - The cost: a flat share of at least `e / (D + e)`, about 2 % of texture contrast where `D` is near 1.
- Per-set sums in two vec4: `acc_s0 += w * vec4(layer == 0, ..., layer == 3)` and the same for 4 to 7. No indexed local array (SPIKE-161's register lesson).
- The per-set constants (mean roughness, mean luminance, period) sit in the material uniform: 8 sets x 1 vec4 = 128 B, beside the 64 slots' second vec4 (1 KB). They are read once per set, with no texture read.
- M2's code is ported from `e5.wgsl` at level 11 with its switches fixed:
  - the ladder levels, the split mask and the colour mode become constants;
  - the other levels' paths are removed;
  - E5's legacy `material_weights` path and its slope break-up are not ported.
- The pipelines: REND-080's material pipelines carry REND-091 only with the pack bound; the product pipelines are unchanged (TEST-232's static check).

## Review findings (numerics, spec-guardian, 2026-12-11)
- Fixed: the generated masks take the uploaded table (with the layers), not the plan's raw one (B1); both lit entries light with the shading normal after `material_lit` (B2); the multiplier divides by the climate albedo of the shaded normal, so it cancels (S2); slots without a name take `NO_LAYER` (S3); a debug view other than the albedo view keeps today's detail (S4); a step within 2^-125 of 0 encodes a 2^-126 ramp, finite (S1); non-finite set means refused (N8).
- Kept, by decision:
  - the albedo is not clamped to 1 (N1): a set's ratio over its mean is the texture's contrast; clamping would change the look and the twin, so it waits for the owner's look;
  - a per-channel clamp of a sample around the grey mean (N2) stays as E5 measured it;
  - the far value reads the last mip (N3), so a pack needs its full chain; the CI pack and the BUILD-092 packs have it, and below 2^9.5 texels the distance fade never starts;
  - the table with the sets is rebuilt each frame before the byte compare (a few KB, not measured); a cache keyed by the plan part and the pack waits for a measurement that shows a cost.

## Order of work
1. TEST-232's tier-A and tier-B oracles on CPU twins and a synthetic uncompressed pack.
2. The uniform's second vec4 and per-set constants (frame).
3. The WGSL: the set sums, the blend, M2's port, the composite.
4. The three arrays and the sampler from E3's pack (the CI pack in tests).
5. The RTX window: the 10 non-alpine poses on REND-089's order.
