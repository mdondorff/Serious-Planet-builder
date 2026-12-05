## ADDED Requirements

### Requirement: GEN-205 The layer is read smoothed away from water
The erosion field SHALL read the layer's change as `plain + w (smoothed - plain)`: `plain` is GEN-188's read, `smoothed` the cubic B-spline over the same 4 x 4 stencil, both cross-faded across a cube edge. The weight `w` SHALL be 0 on water and its 1-cell shore ring and 1 away from it: the bilinear read of cell weights, 0 within 3 centre distances of a wet cell, rising by a smoothstep to 1 at 6. A cell is wet where the baked lake mask has water, a bowl or its rim, or the lowest of its centre's and corners' base plus faded change is under the sea plus the estimated depth of its pinned detail.

Verify: A
Status: active
Source: Lead 2026-12-04 (S-Erosion-7 E1), S-Erosion-6 D3 (owner, 2026-12-03: C+, e3p to main) and D1 bar 4, ADR 0133 (accepted, owner 2026-12-05; amends ADR 0122 point 1), SPIKE-149 (e3p, the bench windows), GEN-187, GEN-188, GEN-203, CON-14, CON-28 to CON-30
Detail:
- `smoothed` is `kernel_read`: positive weights summing to 1 (it lies within the 16 cells' range and reproduces a plane), C2, a centre reads `1 4 1` of its row and column (not exact), its slope along an axis at most the largest difference of two touching cells (so `READ_SLOPE_FACTOR` bounds `w` blended reads); `ErosionLayer::change_pair` gives both reads from one stencil;
- the cell weights are made per block of 32 x 32 cells from the wet cells of the block and 6 cells around it: a smoothstep of the nearest wet cell's centre distance between 3 and 6, adjacent cells differing by at most 0.5;
- the weights are kept in a memo shared by the fields of one world (`WaterHalo`), stored as f32 so a read is the same whether the memo held it;
- a failed read stores nothing and gives NaN with the field's error;
- a cell is wet by the baked lake mask where the mask has water at its centre, a cell of a lake's bowl (the basin up to the spill, GEN-167) or a cell of the rim of a bowl (a cell with a bowl cell among its 8 neighbours): the cells GEN-206 floors (its zone is inside the bowl, and its rim is inside the bowl's 8-neighbours, so the wet set holds every cell the floor binds on); a source with no bowl answers the water for the bowl;
- the mask is the commit's (`LiveLakes::base`); the live flood is not read (GEN-204): the flood is decided on the drawn surface, so flood, tint and water read one surface, and a halo made from it would move heights beyond an edit's footprint (CON-29); `WaterHalo::new` refuses a source that holds the flood (`LakeMaskSource::holds_live_flood`);
- the mask and the layer share one grid: `with_water_halo` refuses a mask whose cell count is not the layer's, so no line of water falls between layer cell centres;
- a cell is wet at the sea where the lowest of the base plus the faded plain change at the cell's centre and its four corners (a read of the base and one of the layer a point, no surface; the corners of a block are read once) stands at or under the sea plus the margin;
- `margin = 1.5 * max(k, 1) * fine_share * amplitude_m(e_hi + (e_hi - e_lo), fine_carve(slope_factor, landform))`, where the factor 1.5 is the slack for the coarse octaves' residual under the pin and for a slope break the stencils do not see, and the margin is under 10 m on flat ground at the coast;
- `k` is the relief factor (GEN-099, 1 without the channels; the base is `m + k (e - m)` with the channels on), `fine_share` about 0.09 (the fine octaves' share of the crease amplitude: the term's extreme and the interpolant's together), `amplitude_m` the field's amplitude (ADR 0098), and `landform` the landform at the centre;
- `e_hi` and `e_lo` are the highest and lowest base of the five points (one more rise over the cell), and `slope_factor` is the larger of the factor of the base's rise over the cell and the factor of the bake's stencil at the centre of the block that holds the cell (kept in the halo's memo, at most 16,384 blocks);
- the margin is an estimate, not a bound, and a cell it misses would draw smoothed ground under water: TEST-189's falsifier counts pixels that are wet by a direct read and have a halo weight over 0, over the four bench regions and cliff coasts of 5 to 300 m, and the count is 0; the bound over a cap (GEN-017) takes the cap's highest base and steepest slope, reaches sea + 60 m on a coast and left the bench's coast window unsmoothed, the dead zone of the old rule;
- the weight is made only where it can matter: not where the coast fade is 0, nor where the two reads agree bit for bit (outside the layer's tiles);
- the height bounds hold the blend by holding both reads: the layer's range over a cap is the range of the cells the reads lie between, and the tight range takes the extremes of both reads at its grid points widened by the slope (GEN-203); no bound reads the halo;
- the keys carry the layer read version, the halo's version, and, where the layer is read smoothed, whether the halo has lakes and their identity (`LakeMaskSource::identity`, which every source answers: a commit's id); the plain read has one key whatever halo it was given and in whatever order of the calls; the halo's version is a version pin of the stage catalog (`water_halo`);
- a block the estimate certainly marks dry costs one bounds query, not its window's wet tests: no lake in the window (`LakeMaskSource::lake_free_box`, false for a source that cannot tell, so a certificate is never a guess) and the lowest of the base plus the faded change over a cap round the window above the sea by more than the largest margin a cell of the window can have (the amplitude at the cap's highest base and a rise more, at the steepest slope factor); it weighs 1 at every cell;
- a block within 7 cells of a face edge, one whose bounds cannot be read, and one over a lake source that does not certify (`LiveLakes` never does) are made in full;
- the halo's reads of the base, the layer and the lakes go straight to the field's own source, not to a batch's gathered footprint: a block is made once, whoever asks first, and kept (the same bits at any thread count);
- a cell beyond a face's edge is read where its centre lies on the neighbouring face, its face coordinate clamped to 1.5, half a face beyond the edge (only a face under 24 cells an edge, a test's, reaches it);
- the memo holds at most 32 shards of 96 blocks of 1,024 f32 (about 12 MB) and starts a shard over when it is full, and a block made again has the same bits;
- a thread keeps its last block so that a tile takes the memo's lock once, not once a height;
- the cost of a cold shore place is measured in a perf window (CON-20), not stated here;
- rivers are out of scope (`--rivers on` is deprecated): the smoothed read draws river beds away from water as it draws every other ground; the bake's G-SURF gate (GEN-154) keeps measuring the plain read (GEN-188), the read the runtime draws on water;
- the tests read the plain surface through `ErosionSwitch::plain_read` and `WorldTerrain::with_erosion_switch` (hidden test hooks; no world sets either);
- `ErosionField::with_plain_read` reads GEN-188's read alone (no smoothing, no halo; its keys differ): the surface the tests of the stored samples are made on;
- the bench's bake and `ErosionSwitch` carry the halo; a world with lakes gives it the baked mask, any other the sea alone; the 6 m creases of SPIKE-149 are not ported;

#### Scenario: Away from water
- **WHEN** the field with a layer is read away from any water, at random directions and at cell centres
- **THEN** the height is the band's height plus the faded smoothed change bit for bit, and at a cell centre the base plus the faded smoothed change

#### Scenario: At and beside water (S-Erosion-6 D1 bar 4)
- **WHEN** a field with the halo of a lake is read on the half-cell grid over and around the lake
- **THEN** on the water and its 1-cell ring the height equals the plain read's field bit for bit, from 8 cells out it equals the smoothed field's, and between them the difference to the plain read is the weight's ramp (reported by cell distance)

#### Scenario: No step and no overshoot
- **WHEN** the field is read at pairs of points 1e-7 cells apart across the ramp, a cell line and a cube edge, and over caps of a tenth of a cell to a few cells over the checkerboard layer of +-100 m cells
- **THEN** no pair differs by a millimetre, and every height lies in the cap's bounds

#### Scenario: Any order, any thread count
- **WHEN** a batch of heights beside a lake is read on 1 and on 8 threads
- **THEN** every height equals the single read, bit for bit

## MODIFIED Requirements

### Requirement: GEN-188 The erosion layer's runtime read is continuous across cell-centre lines and exact at the cell centres
The runtime read of the erosion layer (`ErosionLayer::change_at`) SHALL be a monotone C1 cubic per axis, rows first, then across them: the Hermite cubic through the two middle samples, with the slope `2ab/(a+b) * 2ab/(a²+b²)` where the neighbouring differences `a` and `b` share a sign, else 0. Away from the cube-edge blend the read SHALL stay within the four cells around the point without a clamp, step at most 1e-4 m across a cell-centre line, kink at most 5 m per cell inside a cell (scenario below), and equal the stored sample at a cell centre (`CENTRE_SNAP_CELLS`, 1e-9 cells). `ErosionLayer::change_at` stays this read; the field blends it with the smoothed read (GEN-205). `LAYER_READ_VERSION` 3 enters the field's keys.

Verify: A
Status: active
Source: Lead 2026-12-04 (S-Erosion-7 E1: the version, GEN-205), lead 2026-11-13 (order #110, under P2 E1), the #108 diagnosis of F9 frame-13715 (the four-cell clamp stepped at cell-centre lines: 1.5 % of crossings over 0.1 m on R3a, up to 12.5 m), numerics review 2026-11-13 (a harmonic-mean slope kinked inside the cells), ADR 0122 (detail pinned to the stored samples)

#### Scenario: No step at a cell-centre line
- **WHEN** a layer with cell-scale noise of 25 m is read on both sides of a cell-centre row or column, 1e-7 cells apart, at 20,000 random crossings away from the cube edges
- **THEN** no pair differs by more than 1e-4 m

#### Scenario: No crease inside a cell
- **WHEN** the same layer is read along a 6-cell scan at 1e-4 cells, along x at a fixed fraction of a row and along y at a fixed fraction of a column, 60 scans
- **THEN** no second difference over the step exceeds 5 m per cell (the harmonic-mean slope alone gives about 15-20)

#### Scenario: The sample at a cell centre
- **WHEN** the layer is read at the direction made from a cell's indices, on a 256-cell face and on the production face of 98,304 cells
- **THEN** the read is the stored sample (f32 widened) bit for bit

#### Scenario: No overshoot
- **WHEN** the layer is read at random points away from the cube edges
- **THEN** every read lies within the range of the four cells around the point

### Requirement: GEN-187 Where the layer is read the fine detail is pinned to the stored samples
Where the erosion layer is read (GEN-112) the field's fine-detail term (ADR 0098) SHALL be the detail minus its bilinear interpolant from the four layer cell centres around the point, 0 at a centre, so the drawn ground equals the stored base plus the faded change the field reads at every cell centre (GEN-205), bit for bit. Within two cells of a cube edge the interpolant is cross-faded with the neighbouring face's, so the term has no step there. The height bounds SHALL hold the pinned detail, a batch SHALL read the centres as single reads do, and the pinning's version SHALL enter the keys of every field that reads the layer.

Verify: A
Status: active
Source: S-Erosion-7 E1 (GEN-205, ADR 0133 accepted), ADR 0122 point 1 (accepted, owner 2026-11-13), SPIKE-113, VIEW-072's probe (the drawn ground minus B + L on R3a: p50 -2.1 m, all of it the detail)

#### Scenario: A cell centre
- **WHEN** the field with the layer is read at the centre of a layer cell more than two cells from a cube edge
- **THEN** the height is the base elevation plus the coast-faded change there, bit for bit (the stored sample where the halo weighs 0, the smoothed read where it weighs 1, the blend between, GEN-205)

#### Scenario: A cube edge
- **WHEN** the field with a layer of zeros is read at pairs of points 0.13 mm apart across every cube edge and corner
- **THEN** no pair differs by a millimetre

#### Scenario: A batch over a blocked source
- **WHEN** sparse, dense, edge and cross-face batches are read over a source with blocks
- **THEN** every height is finite and equals the single read, and no error is recorded

#### Scenario: Between the centres
- **WHEN** it is read between centres
- **THEN** the detail is the unpinned detail minus its interpolant from the four centres, a batch reads as single reads, and the height lies within the bounds of every cap that holds the point

### Requirement: GEN-203 Cap bounds over a small cap are tight
Over a cap inside a face whose box is at most 4 cells wide, the eroded field's height bounds SHALL take the base, the layer's change and the pinned term (GEN-187), each intersected with its earlier range (GEN-016, GEN-102, GEN-187): the C1 base read and both layer reads (GEN-205) at the points of fixed grids over the box, plus and minus the read's slope bound times the spacing; the pinned term square by square of fixed grids, the detail's noise bounds over a square less the interpolant at its corners. Every grid the box is narrow enough for SHALL be taken, so the bounds hold and nest (LOD-012). Another cap keeps the earlier ranges, save the crease band's blend (Detail).

Verify: A
Status: active
Source: S-Erosion-7 E1 (GEN-205), lead 2026-12-02 (S-Erosion-6 E4: tight LOD height bounds, owner 2026-12-02), ADR 0028 point 3, ADR 0074, GEN-102, GEN-187, LOD-008, LOD-012

Detail:
- the box is the cap's face coordinates widened by 2 per radian (`FACE_LIPSCHITZ`) in cells; interior means 3.5 cells of the layer from the face's edge, and 3 lattice cells at the low edge and 4 at the high edge for the bake (no cross-fade, no ghost, no clamp);
- the grids are the multiples of a spacing in cells (not grids of the cap): the base 1/4, 1/8, 1/32, 1/128 and 1/512 (a box of at most 24 spacings), the layer 1/4, 1/8, 1/32 and 1/128 (the same), and for a box of at most 4 cells the range of the cells of the reads' 4 x 4 windows (the smoothed read lies within its window, not within the four cells around its point) (a tile of level 16 on a bake of 102 m cells has a box of 3.9 cells, of level 17 1.9, of level 19 0.5); the 4-cell limit is the layer's and the pin's, the base's own is its 24 spacings of the 1/4 grid, 6 lattice cells;
- the base read's slope is at most `C1_SLOPE_IN_FACE` (1.875: 1.5, the largest sum of the Catmull-Rom derivative's weights, times 1.25, the largest sum of the row weights) times the largest difference of adjacent samples along each axis in its window; only the C1 base (the eroded field's) takes the grids, the terrain field's bilinear base keeps its range;
- the field's change lies between the plain and the smoothed read (a weight in [0, 1]), the smoothed read's slope is at most the largest difference of two touching cells, so the extremes of both reads at the grid points, widened by `READ_SLOPE_FACTOR` times the spacing, hold the blend (no weight is read);
- the layer read's slope is at most `READ_SLOPE_FACTOR` (4) times the largest difference of two touching cells of its window: a monotone cubic's slope is at most 2 times its segment's difference, the harmonic slope's partials sum to at most 1.6 (peak 1.5908), and 2 + 2 (4 / 27) 4 1.6 = 3.9;
- the pinned term over a box that meets at most 2 x 2 layer cells and at most 8 squares of a grid of 1/8, 1/16, 1/32, 1/64 or 1/128 cell: per square the detail's range (the cap's amplitude intervals times the noise bounds over the cap that holds the square, radius `(pi / 4)(1 + w^2) sqrt(2) s / n`, `w` the tangent of the far corner's face angle) less the bilinear interpolant's extremes at the square's corners, the union over the squares, the grids' ranges intersected; the centre details are read as the field reads them (GEN-187); a box meeting more than 2 x 2 cells, up to 5 x 5 (6 x 6 centres), has no squares and takes the least and greatest centre of the cells it meets and the cells beyond them (`cap_hull`; a point's interpolant is the blend of the four centres round it);
- the crease band's blend `(1 - s) a + s b` takes the extremes at the corners of the intervals of its share, the plain and the banded detail, for every cap that reaches the blend (the share is nondecreasing in the base elevation);

#### Scenario: Small caps
- **WHEN** random caps of 1e-7 to 1e-3 rad, on face edges and at a cube corner too, are bounded over a synthetic bake and layer, each with caps inside it
- **THEN** every sampled height lies in the bounds, the inner bounds lie in the outer's within `MONOTONE_SLACK_M`, and the median bound of a 6 m cap is under 5 m wide

#### Scenario: Caps a few cells wide
- **WHEN** caps of 0.35 to 1.9 layer cells (boxes of 1.1 to 6 cells) are bounded over a synthetic bake and layer, with caps inside them, and the pin's hull is asked for boxes of up to 4 cells and beyond
- **THEN** the hull holds every centre a read in the cap blends and is refused beyond 4 cells, every sampled height lies in the bounds, the inner bounds lie in the outer's, and a cap of 0.6 to 1.27 cells is at most 0.8 of the width main had before

#### Scenario: The slope constants
- **WHEN** the partials of the harmonic slope are swept and the cubic read's slope is taken over adversarial 4 x 4 stencils
- **THEN** the partials sum to at most 1.6 and the slope is at most `READ_SLOPE_FACTOR` times the largest touching difference

### Requirement: GEN-112 The runtime read of the erosion layer
`ErosionField::with_layer(layer, sea_level)` MAY add the stored layer (STRM-065) to a relief field; without the call the field is today's, bit for bit:
- it switches the crease band of the bake on (GEN-109) and needs no relief channels (without them the base is the lattice read at `k` 1, `m` unread);
- the layer's change is the stored change with the pit depth added back (GEN-120, until lake water and a pit-tolerance rule exist), and the pyramid (GEN-102) and the range of the manifest hold that sum;
- the height is the base (the relief base with the channels) plus the layer's change (read as GEN-205 sets) times the coast fade (GEN-113), not scaled by `k`;

Verify: A
Status: active
Source: S-Erosion-7 E1 (GEN-205), ADR 0088 point 5 as amended by ADR 0100 (the runtime read is C1, with the coast fade and the cube-edge cross-fade; owner 2026-11-04), ADR 0098, ADR 0099; m9-bake PR 6

Detail: - the change is GEN-205's read of the cell centres: the monotone C1 read (GEN-188) on water and its shore (exact at a centre, within the four cells around the point), the smoothed read away from it (within the sixteen cells of its stencil), reading the neighbouring tiles' cells, clamped at a face edge and cross-faded over 2 cells with the neighbouring face's read; a tile the layer lacks is 0;
- the fine detail is pinned to the cell centres (GEN-187).

#### Scenario: Off and zeros
- **WHEN** the call is not made, or the layer holds only zeros
- **THEN** without the call every height equals the relief field's to the bit; with zeros it is the band's field with the pinned detail (GEN-187), on both bases

#### Scenario: The read
- **WHEN** the change is read at cell centres, at random points, along cell lines and across tile seams, and a tile of the layer is absent
- **THEN** on the plain read (and on water and its shore) a centre reads its stored value and every read lies within its four cells' range (the smoothed read: GEN-205); the one-sided slopes at a knot agree, a cell of an absent tile counts as 0, the stencil reads the neighbouring tile's cells, and a batch of heights equals the single reads' bits

#### Scenario: The cube edge
- **WHEN** a layer that is a smooth function of the direction is read within 1e-9 rad either side of every cube edge and around every corner
- **THEN** the reads differ by under a millimetre, where one face's clamped read alone steps by about a cell's change

