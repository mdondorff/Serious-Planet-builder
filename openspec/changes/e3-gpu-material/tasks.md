## 1. Tests first
- [x] 1.1 The tier-B oracle (`oracle_material.rs`, explorer), against the probe API; red until the probes exist
- [x] 1.2 Tier A: packing, refusal, rule per node, anchor, offset formula, look table

## 2. Code
- [x] 2.1 WGSL: hash, octave, break-up, trapezoid, weights; the probes
- [x] 2.2 The plan: table, appearance, rule and water per node, anchor; the uniform; the node record (224 bytes)
- [x] 2.3 The lit ground when on; the two views; LOOK-015 (schema 11)
- [x] 2.4 Cost against REND-044 on the reference machine (a window, 2026-12-09: `cargo xtask perf stream ground-baseline` with and without `--look`; on +14.6 to +36.6 ms; off within the run spread of main; the profile in the PR)

## 3. Close
- [ ] 3.1 Numerics, spec-guardian, verifier; prepush; PR (`Sprint: S-GroundTex-3`, `Exit: E3`)
- [ ] 3.2 Archive: REND-080, REND-027, LOOK-015, TEST-226; the log line
