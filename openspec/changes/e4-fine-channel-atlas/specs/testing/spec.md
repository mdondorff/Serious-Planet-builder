## ADDED Requirements

### Requirement: TEST-221 The fine-channel atlas is tested against the plane's reader, the shader's twin and the handover bound
The atlas of STRM-090, the box means of GEN-126 and the shader's reads SHALL be tested at tier A on the CPU and at tier B against the shader's own code, and the handover bound SHALL be measured on the real alpine commit.

Verify: A, B
Status: active
Source: Lead 2026-12-08 (S-GroundTex-2 E4, orders #217 and #222), STRM-090, GEN-126, REND-074, TEST-214, TEST-215, SPIKE-156 section 11
Detail:
- tier A (`cache`, `generators`): the image of a node's slot read at the centre of every cell equals the plane's value (`read_over` at the cell centre) within the half step of the code (deposit exactly for a stored cell), over a stored commit with cell detail, and the border cells are the neighbours' (clamped at the face edge); the quadrant texels are the parent's block texels (the means over the 8 x 8 points of the footprints through the block's codes); a node that does not fit a slot, or asks for a quadrant with no parent, is refused; the slots of a frame keep their tiles across frames, give the least recently drawn slot to a new tile, count the nodes that got none and build at most the frame's share; the code scales (`FILL_MAX_M` 256, `EROSION_MAX_M` 1,024) are asserted, a value above its scale clamps to code 255, and the slot word packs and unpacks every field;
- tier A: at levels 10 and coarser the block's texel is the mean of the plane's values at 8 x 8 points over its footprint (a plane that is linear inside the footprint gives its centre value; a step gives the share), the lattice point at finer levels, and `CHANNEL_BLOCK_VERSION` 2 is in the channel word (known answer re-recorded);
- the handover on the real alpine commit (`C:/DEV/SeriousPlanetData`, not in CI) is measured by an example binary (`atlas_handover`) through the real forms: the 8 x 8 point block of level 10, the slot of the node built by `slot_of` (8-bit codes) and read by the shader's rule; the deposit's step at 10/11 through the node's block quadrant at the end of its band, the hard step (the fine read) beside it, and the 13/14 step, each as the plane's metres over the plane's p5-p95 spread and as the ground shading consumes them (clamped to the soil's 8 m and the depths' 64 m), p95 against 0.15; its numbers go into the PR and the sprint report;
- tier B (compute entry `probe_atlas` of `ground_probe`, software adapter): the shader's atlas read at every code and at cell centres and between them, the quadrant read, and the blend at morph factors 0, 0.25, 0.5 and 1, against the f64 twin within 1e-5 of the full scales (REND-074: the f32 cell position of a node of up to 48 cells is exact to 4e-6 cells, and a neighbouring cell may differ by a full scale), the bounds declared in the test's header before the cases; a texel without a value makes the read absent only where it carries weight;
- the form of the 10/11 handover was chosen by this measurement: the first form (a mip of 16 boxes across the tile) measured 0.370 of the spread for the deposit at the blend, the hard step 0.77, and the parent's block quadrant the child carries the form that holds the bound; the cost of the fill is not measured in this change (a window, next sprint).

#### Scenario: The atlas against the reader
- **WHEN** the slot of a node is built from a stored commit and read at every cell centre
- **THEN** each channel equals the reader's value within the half step of its code

#### Scenario: The shader against the twin
- **WHEN** the shader's atlas read and blend run from the compute entry at cell centres and between them
- **THEN** every value is within 1e-5 of the full scale of the twin's
