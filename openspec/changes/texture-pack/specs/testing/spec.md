## ADDED Requirements

### Requirement: TEST-231 The pack command and the ground texture format are tested against decode bounds
The pack command (BUILD-092) and the format (REND-090) SHALL be tested at tier A on fixture sets and on the committed CI pack, against bounds set before the code (`openspec/changes/texture-pack/design.md` section 5): the decode of every level against its source level within the stated error bounds, the manifest's refusals, and the CI pack's size; and at tier C the CI pack bound on the BC path and on the fallback path.

Verify: A, C
Status: planned
Source: Lead 2026-12-10 (S-GroundTex-5 E3, order #243; IDs), BUILD-092, REND-090, ADR 0140
Detail:
- the bounds per level: BC7 albedo and height, RMS at most 4/255 a channel and p99 at most 16/255; BC5 normal direction, angle RMS at most 3 degrees and p99 at most 8 degrees; BC5 rough_ao, RMS at most 4/255 a channel and p99 at most 16/255;
- the tests decode with `bcdec_rs` and compare with the pack command's own pre-encode levels; they check decode error, never the encoder's bytes (ADR 0140: the ISPC kernels may differ by CPU target);
- the CI pack: under 1 MB in all, its sha256 values equal `pack.toml`'s, the five sets and eight levels present;
- tier C: on WARP the arrays bind at 8, 9 and 12 with BC and with the fallback, and a compute entry reads equal BC7 texels from both and BC5 texels within 1/255; without a pack the 1 x 1 arrays bind and the function stays off.

#### Scenario: Bounds on fixtures
- **WHEN** fixture sets with a gradient, a checker, a noise albedo and a bumpy normal map are packed at size 64
- **THEN** every level's decode is within its bounds and the test prints each worst value
