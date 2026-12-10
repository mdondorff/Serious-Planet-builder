## ADDED Requirements

### Requirement: TEST-231 The pack command and the ground texture format are tested against decode references
The pack command (BUILD-092) and the format (REND-090) SHALL be tested at tier A on fixture sets and on the committed CI pack, and locally on the library's sets, against the decode references of `openspec/changes/texture-pack/design.md` section 5a (bound moved after a result, lead 2026-12-10): the decode of every level against its source level no more than 10 % worse than its set's reference, the manifest's refusals, and the CI pack's size; and at tier C the CI pack bound on the BC path and on the fallback path.

Verify: A, C
Status: planned
Source: Lead 2026-12-10 (S-GroundTex-5 E3, order #243; IDs), BUILD-092, REND-090, ADR 0140
Detail:
- the figures per set, its worst level: BC7 albedo and height RMS and p99 (/255, all four channels); the BC5 normal direction's angle RMS and p99 (degrees); BC5 rough_ao RMS and p99 (/255); each at most 1.1 x its reference (design 5a); a set or size without a reference fails;
- the bounds set before data (BC7 4/255 and 16/255, the normal 3 and 8 degrees, rough_ao 4/255 and 16/255) stay recorded in design section 5 as the targets the library misses (Grass004, Ground037, Gravel026 BC7; Rock030, Gravel026 normal; Gravel026 rough_ao at 1024);
- the library sets are checked at 128 and 1024 by an ignored test that reads `SeriousPlanetData/library` (ADR 0139);
- the tests decode with `bcdec_rs` and compare with the pack command's own pre-encode levels; they check decode error, never the encoder's bytes (ADR 0140: the ISPC kernels may differ by CPU target);
- the CI pack: under 1 MB in all, its sha256 values equal `pack.toml`'s, the five sets and eight levels present;
- tier C: on WARP the arrays bind at 8, 9 and 12 with BC and with the fallback, and a compute entry reads equal BC7 texels from both and BC5 texels within 1/255; without a pack the 1 x 1 arrays bind and the function stays off.

#### Scenario: References on fixtures
- **WHEN** fixture sets with a gradient, a checker, a noise albedo and a bumpy normal map are packed at size 64
- **THEN** every set's worst figures are at most 1.1 x their recorded references, the test prints each worst value, and two runs give the same bytes
