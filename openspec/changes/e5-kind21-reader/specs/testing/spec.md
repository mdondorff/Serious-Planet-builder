## ADDED Requirements

### Requirement: TEST-215 The reader of the kind 21 channels gives the stored codes
The reader of STRM-075 SHALL be tested on a baked fixture region: the decoded values at every cell centre are the stored codes.

Verify: A
Status: active
Source: Lead 2026-12-07 (S-GroundTex-1 E5), STRM-075, STRM-088, GEN-208, GEN-119, VIEW-066
Detail:
- tier A (`commit_channels`, the fixture of TEST-197): at every cell centre of two tiles the deposit, the moisture, the fill and the area equal the decoded stored codes and the erosion depth equals `erosion_depth_m` of the stored change and the pit; the regional planes at their regional centres;
- a tile asked for by several workers together is decoded once; under a cache of one tile an evicted tile read again gives the same values; the cache's bytes stay under its bound;
- a direction on either side of a tile edge reads the bilinear mix of the cells either side (no jump), and so does one beside a tile the commit names no channels for (the neighbour rule: the strip reads the present column, continuously along the edge, and at the corner of absent tiles, in x and in y); a tile the commit names none for gives none, and a direction that is not finite is an error; two commits that meet at a tile edge read as the one commit does (each cell from the commit that holds its tile); the moisture code after the driver block's encoding is the stored code at every regional centre; the area unit follows the commit's radius and cells; a commit that names none is refused naming it; a record missing from the store and one under another key are errors naming the tile and the commit;
- tier A (`driver_channels`): a sample with a moisture writes its code, one with an area alone keeps the ramp; the version word is pinned at `DRIVER_MAP_VERSION` 2;
- tier A (app): `--channels on` over a commit that names channels opens (the note says the driver block is read from the kind 21 channels); the regions' reader (`MultiChannels`) reads each region as its commit alone and mixes at their shared edge (the open of `--regions` itself is the bench smoke); over one that names none is refused naming its folder, without a commit is refused.

#### Scenario: The codes
- **WHEN** a fixture region is baked and read through the reader at the centres of its cells
- **THEN** every value is the decoded stored code and every refusal names what was found
