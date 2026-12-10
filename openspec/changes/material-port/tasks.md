## 1. Oracles first (TEST-232)
- [ ] 1.1 CPU twins: per-set sums, the top two over the third, the blend weights, the composite
- [ ] 1.2 Tier-B compute entries: the selection, the continuity path, M2's sample against E5-O5's twin, the composite
- [ ] 1.3 Tier A: the uniform's second vec4 and per-set constants, the refusal of a missing layer

## 2. Code (REND-091)
- [ ] 2.1 frame: the plan part's per-slot (f0, metallic, layer, flags) and per-set (mean roughness, mean luminance, period)
- [ ] 2.2 render: the WGSL selection and blend, M2 L11's port, the composite; only in the material pipelines with the pack bound
- [ ] 2.3 render: the three texture arrays and the sampler from E3's pack, the uncompressed fallback

## 3. Measure and review
- [ ] 3.1 The RTX window: the 10 non-alpine poses on REND-089's order (at most 2.5 ms)
- [ ] 3.2 numerics-reviewer, spec-guardian, verifier, prepush
- [ ] 3.3 archive: sync the deltas, delete design.md and tasks.md, log fragment
