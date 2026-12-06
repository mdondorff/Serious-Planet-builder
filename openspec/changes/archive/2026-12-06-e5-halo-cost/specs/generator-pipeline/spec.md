## MODIFIED Requirements

### Requirement: GEN-205 The layer is read smoothed away from water
The erosion field SHALL read the layer's change as `plain + w (smoothed - plain)`: `plain` is GEN-188's read, `smoothed` the cubic B-spline over the same 4 x 4 stencil, both cross-faded across a cube edge. The weight `w` SHALL be 0 on water and its 1-cell shore ring and 1 away from it: the bilinear read of cell weights, 0 within 3 centre distances of a wet cell, rising by a smoothstep to 1 at 6. A cell is wet where the baked lake mask has water, a bowl or its rim, or the ground at the sea reaches the water (the estimate and the plain surface at its five points, below).

Verify: A
Status: active
Source: Lead 2026-12-04 (S-Erosion-7 E1), S-Erosion-6 D3 (owner, 2026-12-03: C+, e3p to main) and D1 bar 4, ADR 0133 (accepted, owner 2026-12-05; amends ADR 0122 point 1), SPIKE-149 (e3p, the bench windows), GEN-187, GEN-188, GEN-203, CON-14, CON-28 to CON-30
Detail:
- `smoothed` is `kernel_read`: positive weights summing to 1 (it lies within the 16 cells' range and reproduces a plane), C2, a centre reads `1 4 1` of its row and column (not exact), its slope along an axis at most the largest difference of two touching cells (so `READ_SLOPE_FACTOR` bounds `w` blended reads); `ErosionLayer::change_pair` gives both reads from one stencil;
- the cell weights are made per block of 32 x 32 cells from the wet cells of the block and 6 cells around it: a smoothstep of the nearest wet cell's centre distance between 3 and 6, adjacent cells differing by at most 0.5;
- the weights are kept in a memo shared by the fields of one world (`WaterHalo`), stored as f32 so a read is the same whether the memo held it;
- a failed read stores nothing and gives NaN with the field's error;
- a cell is wet by the baked lake mask where the mask has water at its centre, a cell of a lake's bowl (the basin up to the spill, GEN-167) or a cell of the rim of a bowl (a cell with a bowl cell among its 8 neighbours, across a cube edge too): the cells GEN-206 floors (its zone is inside the bowl, and its rim is inside the bowl's 8-neighbours, so the wet set holds every cell the floor binds on); a source with no bowl answers the water for the bowl;
- the mask is the commit's (`LiveLakes::base`); the live flood is not read (GEN-204): the flood is decided on the drawn surface, so flood, tint and water read one surface, and a halo made from it would move heights beyond an edit's footprint (CON-29); `WaterHalo::new` refuses a source that holds the flood (`LakeMaskSource::holds_live_flood`);
- the mask and the layer share one grid: `with_water_halo` refuses a mask whose cell count is not the layer's, so no line of water falls between layer cell centres;
- a cell is a candidate at the sea where the lowest of the base plus the faded plain change at the cell's centre and its four corners (a read of the base and one of the layer a point, no surface; the corners of a block are read once) stands at or under the sea plus the margin: the estimate rules a cell out, it does not make it wet;
- a candidate is wet where the plain surface (the base, the pinned detail and the faded plain change, no halo weight) at one of its five points stands at or under the sea plus a quarter of the margin; the surface at the centre is the estimate (the pinned detail is 0 at a layer cell centre; within 3 cells of a cube edge, where the layer cross-fades, it is read) and a corner's is read only where that corner's estimate is within the margin;
- a block's weights are made from the wet flags of the cells of its own block and its eight neighbours, each block's flags tested once and kept in the halo's memo (a block at a face edge tests its whole window); the weights are the same bits either way, and a test that fails in a neighbour's cell fails the blocks that read that neighbour's flags;
- the quarter of the margin is the room for the detail between the five points, where a pixel can dip under the sea while the points do not; ground that stands more than that above the sea at its points is dry, however deep the stored change cuts below the base there (a trench of an alpine valley is not a shore);
- `margin = 1.5 * max(k, 1) * fine_share * amplitude_m(e_hi + (e_hi - e_lo), fine_carve(slope_factor, landform))`, where the factor 1.5 is the slack for the coarse octaves' residual under the pin and for a slope break the stencils do not see, and the margin is under 10 m on flat ground at the coast;
- `k` is the relief factor (GEN-099, 1 without the channels; the base is `m + k (e - m)` with the channels on), `fine_share` about 0.09 (the fine octaves' share of the crease amplitude: the term's extreme and the interpolant's together), `amplitude_m` the field's amplitude (ADR 0098), and `landform` the landform at the centre;
- `e_hi` and `e_lo` are the highest and lowest base of the five points (one more rise over the cell), and `slope_factor` is the larger of the factor of the base's rise over the cell and the factor of the bake's stencil at the centre of the block that holds the cell (kept in the halo's memo, at most 16,384 blocks);
- the margin is an estimate, not a bound, and a cell it rules out wrongly would draw smoothed ground under water (the second test cannot make a cell wet that the estimate rules out): TEST-189's falsifier counts pixels that are wet by a direct read and have a halo weight over 0, over the four bench regions and cliff coasts of 5 to 300 m, and the count is 0; the bound over a cap (GEN-017) takes the cap's highest base and steepest slope, reaches sea + 60 m on a coast and left the bench's coast window unsmoothed, the dead zone of the old rule;
- the weight is made only where it can matter: not where the coast fade is 0, nor where the two reads agree bit for bit (outside the layer's tiles);
- the height bounds hold the blend by holding both reads: the layer's range over a cap is the range of the cells the reads lie between, and the tight range takes the extremes of both reads at its grid points widened by the slope (GEN-203); no bound reads the halo;
- the keys carry the layer read version, the halo's version, and, where the layer is read smoothed, whether the halo has lakes and their identity (`LakeMaskSource::identity`, which every source answers: a commit's id); the plain read has one key whatever halo it was given and in whatever order of the calls; the halo's version is a version pin of the stage catalog (`water_halo`);
- a block the estimate certainly marks dry costs one bounds query, not its window's wet tests: no lake in the window (`LakeMaskSource::lake_free_box`, false for a source that cannot tell, so a certificate is never a guess) and the lowest of the base plus the faded change over a cap round the window above the sea by more than the largest margin a cell of the window can have (the amplitude at the cap's highest base and a rise more, at the steepest slope factor); it weighs 1 at every cell;
- a block within 7 cells of a face edge, one whose bounds cannot be read, and one over a lake source that does not certify (`LiveLakes` never does) are made in full;
- the halo's reads of the base, the layer and the lakes go straight to the field's own source, not to a batch's gathered footprint: a block is made once, whoever asks first, and kept (the same bits at any thread count);
- the baked lakes are read a block at a time: `LakeMaskSource::window_flags` returns the water and bowl flags of the window a block's wet tests read (the block, 6 cells round it and one more ring for the rim), and the wet tests read the flags; each answer is `lake_at` and `bowl_at` of that cell, bit for bit, so the weights do not change;
- a source that holds its lakes by tile (`CommitLakes`, `MultiLakes`) takes the lock of its mask cache once for each tile the window meets, and the default of the method reads the cells one by one;
- a cell the window does not hold (beyond the face's edge, or a window that failed to read) is read one by one, as before, and fails where its read fails;
- a cell beyond a face's edge is read where its centre lies on the neighbouring face, its face coordinate clamped to 1.5, half a face beyond the edge (only a face under 24 cells an edge, a test's, reaches it);
- the memo holds at most 32 shards of 512 blocks of 1,024 f32 (4 KB each: 16,384 blocks, about 67 MB), and the wet flags at most 2,048 blocks of 1,024 bytes a shard (65,536 blocks, about 67 MB more; about 135 MB in all when full), and starts a shard over (clears it whole) when it is full, so it never grows past that however long the flight; a block made again has the same bits; the size holds the blocks a pose reads at once (the owner's frame-34611 pose reads about 10,400 distinct blocks, which 96 a shard made 2.8 times each);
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
