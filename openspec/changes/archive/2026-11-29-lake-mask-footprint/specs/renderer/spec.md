## MODIFIED Requirements

### Requirement: REND-065 The water pass draws a lake node only where the commit's lake mask is wet
The water plan SHALL give each lake node (REND-058) a mask of its samples, each read over its footprint of the commit's lake grid (REND-069); a node none of whose samples is the lake's SHALL carry no water. The water pass SHALL discard a lake node's fragment where the mask interpolated over the node is under one half; the sea has no mask.
- The masks share the river coverage atlas (REND-061 layout), in the slots after the rivers'; a mask with no slot left is drawn without it and counted in the frame stats.
- The masks are part of the plan's text form.

Verify: A
Status: active
Source: Architect 2026-11-11 (item 15 PR 4 decisions), lead 2026-11-13 (E1), REND-058, REND-061

#### Scenario: A mask
- **WHEN** a node of 8 cells, one cell a sample, over the cells 24 to 32 of a 64-cell face is masked for a lake that holds the first half
- **THEN** every sample is wet but the last column, whose nearest cell lies in the other half

#### Scenario: The plan
- **WHEN** a lake everywhere is planned with a mask wet everywhere, with one dry everywhere, and the sea with either
- **THEN** every lake node has a mask, the dry mask leaves no node, and the sea's nodes have none

## ADDED Requirements

### Requirement: REND-069 A lake node's mask covers the footprint of each sample
A lake node's mask sample SHALL be wet where a probe of its footprint finds the lake: the footprint is the square of one sample spacing round it, probed at up to 8 x 8 cells spaced by an eighth of it, each read at its nearest cell clamped to the face. A lake narrower than the probe spacing can still be missed.
A node whose samples are at most one cell apart SHALL probe the one nearest cell.
A wet sample only widens the area the water pass may draw: it still draws water where the lake's level stands above the terrain (REND-065).

Verify: A
Status: active
Source: lead 2026-11-29 (S-Erosion-1 side track; owner's E3 run A, frame 32364), REND-058, REND-065

#### Scenario: A narrow lake at a coarse node
- **WHEN** a lake 10 cells wide lies between two samples that are 32 cells apart, and again with samples one cell apart
- **THEN** the two samples whose footprints hold it are wet and no sample farther than half a spacing from it is, and the fine node reads each sample at its nearest cell as before
