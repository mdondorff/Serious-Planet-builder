## ADDED Requirements

### Requirement: TEST-215 The reader of the kind 21 channels gives the stored codes
The reader of STRM-075 SHALL be tested on a baked fixture region: the decoded values at every cell centre are the stored codes.

Verify: A
Status: active
Source: Lead 2026-12-08 (S-GroundTex-1 E5), STRM-075, STRM-088, GEN-208, GEN-119, VIEW-066
Detail:
- tier A (`commit_channels`, the fixture of TEST-197): at every cell centre of two tiles the deposit, the moisture, the fill and the area equal the decoded stored codes and the erosion depth equals `erosion_depth_m` of the stored change and the pit; the regional planes at their regional centres;
- a tile asked for by several workers together is decoded once; under a cache of one tile an evicted tile read again gives the same values; the cache's bytes stay under its bound;
- a direction on either side of a tile edge reads continuous values (the difference is under one plane step of the codes); a tile the commit names no channels for gives none; a commit that names none is refused naming it; a record missing from the store and one under another key are errors naming the tile and the commit;
- tier A (`driver_channels`): a sample with a moisture writes its code, one with an area alone keeps the ramp; the version word is pinned at `DRIVER_MAP_VERSION` 2;
- tier A (app): `--channels on` over a commit that names channels opens (the note names the reader), over one that names none is refused naming its folder, without a commit is refused.

#### Scenario: The codes
- **WHEN** a fixture region is baked and read through the reader at the centres of its cells
- **THEN** every value is the decoded stored code and every refusal names what was found
