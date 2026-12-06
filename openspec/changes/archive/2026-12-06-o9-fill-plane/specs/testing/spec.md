## ADDED Requirements

### Requirement: TEST-202 The fill plane equals a global flood, spares a lake's cells and is added back with its bounds
Tier-A tests SHALL cover GEN-213 and STRM-089 on mosaics of tiles, on a fixture region bake with a lake, and on the field with a layer that carries a fill plane.

Verify: A
Status: active
Source: Lead 2026-12-06 (S-Erosion-8 E2 fill), owner 2026-12-06 (ADR 0135 guards), GEN-213, STRM-089, GEN-203, GEN-205
Detail:
- the fill of a 3 x 3 mosaic equals a global priority flood on the mosaic (outlets: the cells at or below the sea and the cells beside a tile that is not in the run), bit for bit, with no sea and with a sea inside the terrain, across planar tile seams; with a tile missing from the run its neighbours drain through its edge and are shallower; a closed pit reads its wall's height less its bottom; the same bytes on one, two and eight threads and in any order of the tiles; a surface that is not finite and a missing surface are refused naming the tile;
- guard 1: with the cells of a lake marked, they read 0 and the other cells of the basin read what they read without the lake; a region bake with a lake has fill 0 on every cell of the tile's water and bowl, a pit of the stored surface under the lake exists (the exclusion has work to do), and every other cell reads the oracle's depth over the stored surfaces;
- the commit of the bake is the same on one and on four threads (the channel records included); the layer reads each cell as the stored core plus `fill_m(code)` and its range holds the added-back surface (guard 2);
- guard 3: a field over a layer that carries a fill plane reads the same heights, bit for bit, as over a layer of the summed cells, the halo weight at a point equals the weight over the unfilled layer, is 1 away from the lake, and the lake bed whose stencil holds only unfilled cells is the unfilled bed; the field's height bounds over a cap hold every height, and over pits they lie above the unfilled field's;
- the record round-trips with its fill plane, and a stage version or a plane length that does not fit is refused.

#### Scenario: Fixtures
- **WHEN** the tests named above run
- **THEN** each clause of GEN-213 and STRM-089 that a fixture can reach has an assertion that cites it and TEST-202; not tested: a basin across a cube edge or a corner (GEN-121's kernels are tested there), the stitched level of two regions (O8), and the fill read from a store on a real world
