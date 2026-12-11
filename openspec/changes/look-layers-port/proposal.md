## Why
S-GroundTex-5 E4 (SPIKE-163, `spike/look-layers`, crusader): three look layers on E1's port, the height blend of the two sets, a per-material meso-normal and a zero-mean macro layer, ran in the twin and the shader behind spike switches. This change ports them to the product if the owner's D1 promotes E4. It is drafted ahead of D1 and is not merged before it (the lead, 2026-12-11).

## What Changes
- REND-093 (new, renderer): the look layers on the ground sets of REND-091:
  - the height blend of the top two sets: `b_i = w_i max(a_i - max(a) + d, 0)`, `a_i = w_i + k (h_i - mean_i + 0.5)`, renormalised to the sum; weights 0 and 1 untouched, the sum kept, continuous in the weights; `h` E3's height (the albedo alpha) through M2's planes, taps and fades; `mean_i` the set's mean height from the pack;
  - the meso-normal: the shading normal tilted by the tangential gradient of 2D face-plane value noise at 4 m and 1.3 m, weighted by each material's meso strength, world-anchored, cross-faded at cube edges like the sets;
  - the macro layer: albedo times `1 + a (0.7 n48 + 0.3 n16)`, each octave faded by the footprint: zero mean at every range, so it preserves the mean (the owner, 2026-12-11).
- LOOK-017 (new, look): the keys that replace the spike's environment switches (CON-04): per body the blend's `d` and `k` and the macro amplitude `a`; per material the meso strength (0 to 1, beside LOOK-016's entry); their packing into the material uniform (spare lanes of `slot_aux`, `set_aux` and the flags vec4).
- TEST-234 (new, testing): tier-A tests of the keys and the packing; tier-B oracles of the blend (exact formula), the noise gradient and the composite against CPU twins from compute entries (TEST-232's form); the gate: the RTX cost at most 0.4 ms, REND-081 to 086 no worse, REND-083 (c) in its local form (the runs where the blended rock share is between 0.1 and 0.9; REND-081 to 087 are the bars of SPIKE rock-grass-reqs, not spec requirements, so the form is TEST-234's text) at most 1 m on the ramp, REND-087 at most 2 % per set at 30 degrees; the look at D1.
- BUILD-092 (modified): the pack manifest records each set's mean height (`mean_height`: the mean of the f32 linear height at mip 0 before quantisation, beside `mean_roughness`; spikes, 2026-12-11), so the shader reads it from `set_aux` instead of a texture.
- REND-091 (modified): a pointer to REND-093 for the layers.
- Not ported: the twin examples (`crates/app/examples/ground_reqs/*`), `crates/render/src/e5lib.rs`, the `bcdec_rs` dev-dependency, the env switches, the meso set mask. mean_g (`E4_MEANG`) only if the owner keeps it at the look (a separate key then).
- Not carried: the flat rock and scree drift at slope 0 (+8.45 / +4.90 %): a finding for the owner (zero-mean layers cannot offset a near-range brightening).

Expected golden changes: none with the function off (the default); the material views and the lit ground with the function on move by design (declared per golden once the IDs and the test list exist; the owner's /bless at O5).

## Additions (the lead, 2026-12-11, 15:10)
- GEN-222 (modified, `BREAKUP_VERSION` 2): two km octaves centred about their mean (2,048 m and 512 m); the range becomes [-0.4, 1.4] with mean 1/2; CPU canonical and WGSL together.
- WDEF-021 (modified, the Earth preset): grass gains `moisture` [0.2, 0.45, inf, inf] k 0.05 (a new schema version).
- REND-093's macro layer reads the break-up's km part and its meso-normal the gradient of the 8 m octave; the separate value noise is gone.
