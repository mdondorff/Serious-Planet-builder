## 1. Spec and tests first
- [ ] 1.1 REND-092 and TEST-233 deltas; REND-080's liquid line amended at archive
- [ ] 1.2 Tier A: `liquid_depth` cases (sea, fill, both, dry basin, known limit); the lake-edge and ocean-edge fixtures (no step across a node edge)
- [ ] 1.3 Tier B: the node oracle (oracle_material_node) with the fill input, bit-exact against `liquid_depth`
## 2. Code
- [ ] 2.1 `liquid_depth`, `build_part` sea levels, matplan passes sea nodes only
- [ ] 2.2 Shader `material_liquid(word, height, fill)`; probe case gains the fill
## 3. Evidence
- [ ] 3.1 F9 pose stills before and after (view 14, lit), the step count
- [ ] 3.2 Cost on the RTX (window from the lead)
- [ ] 3.3 numerics-reviewer, spec-guardian, verifier, prepush, PR
