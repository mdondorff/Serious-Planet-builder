# Tasks: texture-pack (S-GroundTex-5 E3)
Order: each test first at the cheapest tier, then the code; every test cites its ID.

## 1. Decisions and specs
- [x] 1.1 The bind-group layout agreed with sonnet-crusader (design.md section 1, 2026-12-10)
- [x] 1.2 IDs from the lead: REND-090, BUILD-092, TEST-231, LOOK-016, ADR 0140
- [ ] 1.3 ADR 0140 (proposed) and the challenge-adr review
- [ ] 1.4 `cargo deny` with `intel_tex_2` (xtask) and `bcdec_rs` (render)

## 2. The pack command (BUILD-092, TEST-231 tier A)
- [ ] 2.1 Fixture sets (gradient, checker, noise, bumpy normals; one CC-BY, one with a changed byte, one missing Roughness) and the refusal tests
- [ ] 2.2 The CPU processing: flatten (F), mean tilt (T0), height scale, box mips in linear light, direction and L; tests against hand-made levels
- [ ] 2.3 The encode (intel_tex_2) and the block files with headers; `pack.toml` with sha256; `docs/tools/library/periods.toml`
- [ ] 2.4 The decode-bound tests (bcdec_rs) on the fixtures
- [ ] 2.5 The CI pack `tests/assets/ground-pack/` (five sets, size 128), its size and hash tests

## 3. The format and bind group (REND-090, TEST-231 tier C)
- [ ] 3.1 The pack reader in the renderer (sha256 checked), the BC arrays and the decoded fallback
- [ ] 3.2 The bind-group entries 8, 9, 11, 12 (bound, unread while the function is off); the WARP test of both paths and the equal-texel compute entry
- [ ] 3.3 numerics-reviewer on the processing and the shader's z and g

## 4. The look (LOOK-016)
- [ ] 4.1 `set`, `f0`, `metallic` keys, schema 12 and the migration; the Earth defaults

## 5. The sprint's gate (with E1)
- [ ] 5.1 REND-087 at most 2 % per set: the twin reading the decoded 1K pack (`ground_reqs e5-drift`, 1 km, 30,000 points)
- [ ] 5.2 E5-O5's bounds on the decoded texels (the explorer's oracle against the pack)
- [ ] 5.3 M2 no slower than L11 (RTX, a lead window)
- [ ] 5.4 spec-guardian, verifier, prepush, PR
