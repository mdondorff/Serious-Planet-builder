## MODIFIED Requirements

### Requirement: STRM-075 The reader of the kind 21 channels owns its handles and gives the erosion depth
The reader of the kind 21 channels (`CommitChannels`, ADR 0135) SHALL own its store and world handles and implement the generators' `ChannelSource` over one commit: the deposited depth, the drainage area, the moisture and the fill depth (GEN-213) at a direction, each read bilinearly in its plane's own grid, and the erosion depth `max(0, deposited - (change + pit))` of `erosion_depth_m` (GEN-208), the change and the pit read from the layer's own decoded tile (shared with the heights; no fill plane counts 0).

Verify: A
Status: active
Source: planner inbox #65 and #67 (2026-11-05), ground-channels-2b PR 4a, ADR 0135 (the legacy `LayerChannels` reader, STRM-072, is retired with the legacy chain, S-Erosion-8 E3; this requirement is for the reader of kind 21), GEN-208, STRM-088, STRM-089; lead 2026-12-07 (S-GroundTex-1 E5)
Detail:
- it reads under the commit's keys and decodes a tile once for workers asking together, in a byte-bounded least-recently-used cache (default 64 MiB, the newest tile kept); an evicted tile read again gives the same planes;
- a record the commit names but the store lacks, or a damaged one, or one under another key, is an error naming the tile and the commit, never a stop; a tile the commit names no channels for gives none (`Ok(None)`); a commit that names no channels has no reader, and the refusal says so;
- the values at a cell centre are the decoded codes: the deposit `depth_m(code)` metres, the area `code / 6 + 10 - log2(cell)` as log2 of pass 1's cells (`ChannelSource`'s unit), `cell` the area in m2 of one regional cell at the face centre, `(radius_m pi / 2 / regional cells)^2` of the commit's grid (814 m a side at 12,288 cells on 6,371 km; the commit's radius, not an Earth literal), the moisture `code / 255` (the annual runoff over 3,000 mm), the fill `fill_m(code)`, the erosion depth `max(0, depth_m(deposit) - core)` with `core` the layer's cell (the stored change plus the fill, STRM-089): equal to `erosion_depth_m(code, change, pit)`; between centres the read is bilinear, the erosion depth taken per cell and then interpolated;
- the plane grids are the local cells (deposit, fill) and the regional cells (area, moisture; the record's ratio); a read within one plane cell of a tile's edge reads the neighbouring tile's cells (STRM-088), clamped at the face's edge (no cross-fade across a cube edge); a cell whose tile has no channels takes the mean of the present cells beside it (left, right, below, above), else of the present diagonal ones: a value of the cell alone, so the read is continuous across the edges and corners of tiles without channels; a cell with no present neighbour has none, and a read of one gives none; a read over the commits of several regions takes each cell from the commit that holds its tile, so a read between two commits mixes both; a direction that is not finite or is zero is an error;
- its identity hashes the commit's id, the channels version, the version of the read rule and the ratio: another commit is another source.

#### Scenario: The reader
- **WHEN** a reader of the kind 21 channels exists
- **THEN** it reads under the commit's keys, decodes a tile once for workers asking together, and gives the erosion depth as `erosion_depth_m` does
