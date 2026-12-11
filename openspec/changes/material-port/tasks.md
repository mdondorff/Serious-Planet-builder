## 1. Oracles first (TEST-232)
- [x] 1.1 CPU twins: per-layer sums, the blend over the third, the flat share and the fade (the composite with 2.2)
- [x] 1.2 Tier-B compute entries: the set sums, the blend on the GPU's sums and against the CPU (by layer), the continuity paths (2-3 and 1-2 crossings, the three-way tie), M2's sample against E5-O5's twin, the composite
- [x] 1.3 Tier A: the uniform's second vec4 and per-set constants; the refusals (a missing layer, more than 8 layers, a mean luminance below 0.01); the product pipelines' source free of REND-091's symbols

## 2. Code (REND-091, REND-080's delta)
- [x] 2.1 frame: the uniform's per-slot (f0, metallic, layer, flags) and per-set (mean luminance, mean roughness, period) regions and `put_sets` (the plan part's data from LOOK-016 and the pack waits for E3)
- [x] 2.2 render: the WGSL set sums, blend and composite, M2 L11's port; only in the material pipelines with the pack bound; REND-080's multiplier and today's detail not applied there
- [x] 2.3 render: the three texture arrays and the sampler from E3's pack, the uncompressed fallback (E3's `groundpack`, merged from change/texture-pack); the plan part carries each slot's set name, the renderer resolves it

## 3. Measure and review
- [ ] 3.1 The RTX window: all ground shading at most 2.5 ms at the 10 non-alpine poses of REND-077's baseline, on REND-089's order
- [x] 3.2 Tier C on the software adapter once E3's CI pack is in: off moves no golden; the bench draws with no hole (prepush bad1a4cc6: every golden passes; known WARP abort class only)
- [ ] 3.3 numerics-reviewer, spec-guardian, verifier, prepush
- [ ] 3.4 archive after REND-090, LOOK-016, REND-089 and the 2.5 ms change are on main: sync the deltas, delete design.md and tasks.md, a learnings entry (F9 31857: the cut by slot steps; the blend over the third is continuous), log fragment
