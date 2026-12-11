## 1. Spec and IDs
- [x] 1.1 IDs from the lead: REND-093 (the layers), LOOK-017 (the keys), TEST-234 (the oracles and the gate)
- [x] 1.2 Spec deltas: REND-093, LOOK-017, TEST-234 added; BUILD-092 (mean_height) and REND-091 (pointer) modified
- [ ] 1.3 design.md from crusader's mapping (`lanes/digest/sprints/S-GroundTex-5/e4-port-mapping.md`)
## 2. Tests first
- [ ] 2.1 Tier A: the look keys (defaults, refusals, migration of the look schema) and the uniform packing
- [ ] 2.2 Tier B: the blend formula exactly (weights 0 and 1, the sum, continuity), the face-plane noise gradient, the composite's bounds, against CPU twins from compute entries
- [ ] 2.3 Pack: `mean_height` written and read (BUILD-092's tests)
## 3. Code (from spike/look-layers, crusader's mapping)
- [ ] 3.1 m2.wgsl: `E5Sample.h` plumbing, `e4_height_blend`, `e4_noise_grad`, `e4_fields`, macro; constants from the uniform, no env switch
- [ ] 3.2 frame/look: the keys, the packing into `slot_aux`, `set_aux`, the flags
- [ ] 3.3 xtask pack-assets (spikes, after D1): `mean_height` per set, the mean of `rah[..][2]` before the chain; `groundpack::PackSet.mean_height` with a 0-1 range check
## 4. Gate and review
- [ ] 4.1 REND-081 to 086 on the twin with the layers; REND-083 (c) local form; REND-087 per set
- [ ] 4.2 RTX cost at the 13 poses (a window from the lead), at most 0.4 ms
- [ ] 4.3 Golden candidates declared, golden-review, the owner's look at D1
- [ ] 4.4 numerics-reviewer (shader), spec-guardian, verifier, prepush; merge only after D1
