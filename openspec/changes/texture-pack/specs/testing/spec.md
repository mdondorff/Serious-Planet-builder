## ADDED Requirements

### Requirement: TEST-231 The pack command and the ground texture format are tested against decode references
The pack command (BUILD-092) and the format (REND-090) SHALL be tested at tier A on fixture sets and on the committed CI pack, and locally on the library's sets, against the decode references below (bound moved after a result, lead 2026-12-10): the decode of every level against its source level no more than 10 % worse than its set's reference, the manifest's refusals, and the CI pack's size; and at tier C the CI pack bound on the BC path and on the fallback path.

Verify: A, C
Status: planned
Source: Lead 2026-12-10 (S-GroundTex-5 E3, order #243; IDs), BUILD-092, REND-090, ADR 0140
Detail:
- the figures per set, its worst level: BC7 albedo and height RMS and p99 (/255, all four channels); the BC5 normal direction's angle RMS and p99 (degrees); BC5 rough_ao RMS and p99 (/255); each RMS and degree figure at most 1.1 x its reference, each p99 in /255 (whole codes) at most max(1.1 x, + 1 code); a set or size without a reference fails;
- the bounds set before data (BC7 4/255 and 16/255, the normal 3 and 8 degrees, rough_ao 4/255 and 16/255) stay the targets; the library misses them at 1024: BC7 RMS Grass004 6.24, Ground037 5.09, Gravel026 4.84, BC7 p99 Grass004 17; the normal Rock030 3.67 / 9.31 deg, Gravel026 3.48 / 8.08 deg; rough_ao RMS Gravel026 4.05; at 128 BC7 RMS Gravel026 4.84 and Grass004 4.18;
- the library sets are checked at 128 and 1024 by an ignored test that reads `SeriousPlanetData/library` (ADR 0139);
- the references (worst level per set; intel_tex_2 0.5.0's profiles of BUILD-092; the stereographic normal; mip 0 at most unit length; Rasierklinge, 2026-12-10):

| Set | Size | BC7 RMS | BC7 p99 | Normal RMS (deg) | Normal p99 (deg) | rough_ao RMS | rough_ao p99 |
|---|---|---|---|---|---|---|---|
| Rock030 | 128 | 2.65 | 7 | 3.01 | 7.40 | 2.07 | 6 |
| Gravel026 | 128 | 4.84 | 13 | 2.54 | 5.05 | 3.40 | 9 |
| Snow006 | 128 | 1.20 | 3 | 0.58 | 1.79 | 1.09 | 4 |
| Grass004 | 128 | 4.18 | 11 | 1.05 | 2.01 | 1.54 | 4 |
| Ground037 | 128 | 3.18 | 9 | 0.73 | 1.27 | 1.25 | 3 |
| Rock030 | 1024 | 2.66 | 7 | 3.67 | 9.31 | 2.25 | 8 |
| Gravel026 | 1024 | 4.84 | 13 | 3.48 | 8.08 | 4.05 | 12 |
| Snow006 | 1024 | 1.20 | 3 | 1.51 | 3.96 | 1.09 | 4 |
| Grass004 | 1024 | 6.24 | 17 | 2.87 | 5.94 | 3.90 | 10 |
| Ground037 | 1024 | 5.09 | 15 | 2.94 | 6.21 | 2.24 | 7 |
| Grad (fixture) | 64 | 20.37 | 54 | 1.14 | 1.99 | 1.13 | 2 |
| Check (fixture) | 64 | 1.77 | 5 | 1.14 | 1.99 | 1.16 | 2 |
| Noise (fixture) | 64 | 29.25 | 99 | 1.14 | 1.99 | 1.15 | 2 |

- the fixtures' BC7 figures are the encoder's worst cases (an independent gradient per channel; white noise), not quality targets;
- the tests decode with `bcdec_rs` and compare with the pack command's own pre-encode levels; they check decode error, never the encoder's bytes (ADR 0140: the ISPC kernels may differ by CPU target);
- the CI pack: under 1 MB in all, its sha256 values equal `pack.toml`'s, the five sets and eight levels present;
- tier C: on WARP the arrays bind at 8, 9 and 12 with BC and with the fallback, and a compute entry reads equal BC7 texels from both and BC5 texels within 1/255; without a pack the 1 x 1 arrays bind and the function stays off.

#### Scenario: References on fixtures
- **WHEN** fixture sets with a gradient, a checker, a noise albedo and a bumpy normal map are packed at size 64
- **THEN** every set's worst figures are at most 1.1 x their recorded references, the test prints each worst value, and two runs give the same bytes
