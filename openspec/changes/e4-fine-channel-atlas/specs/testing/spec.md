## ADDED Requirements

### Requirement: TEST-221 The fine-channel atlas is tested against the plane's reader, the shader's twin and the handover bound
The atlas of STRM-090, the box means of GEN-126 and the shader's reads SHALL be tested at tier A on the CPU and at tier B against the shader's own code, and the handover bound SHALL be measured on the real alpine commit.

Verify: A, B
Status: active
Source: Lead 2026-12-08 (S-GroundTex-2 E4, orders #217 and #222), STRM-090, GEN-126, REND-074, TEST-214, TEST-215, SPIKE-156 section 11
Detail:
- tier A (`cache`, `generators`): the image of a node's slot read at the centre of every cell equals the plane's value (`read_over` at the cell centre) within the half step of the code (deposit exactly), over a stored commit with cell detail at levels 11, 12 and 13, and the border cells are the neighbours' (clamped at the face edge); the 16-cell means are the means of the plane's cells; a node whose `n` is no multiple of 16 at level 11 is refused; the code scales (`FILL_MAX_M` 256, `EROSION_MAX_M` 1,024) are asserted, and a value above its scale clamps to code 255; the slot word packs and unpacks every field;
- tier A: at levels 10 and coarser the block's texel is the mean of the plane's values at 8 x 8 points over its footprint (a plane that is linear inside the footprint gives its centre value; a step gives the share), the lattice point at finer levels, and `CHANNEL_BLOCK_VERSION` 2 is in the channel word (known answer re-recorded);
- tier A (the handover, a stored commit with cell detail made for the test): the deposit's step at the 10/11 handover through the 16-cell read blended by the morph factor is under 0.15 of the plane's p5-p95 spread at p95 and the hard step without the mip is over it, so the case separates the two; at 13/14 the step is under 0.15; the bound is declared in the test's header before the numbers;
- tier B (compute entry `probe_atlas` of `ground_probe`, software adapter): the shader's atlas read at every code and at cell centres and between them, and the level-11 blend at morph factors 0, 0.25, 0.5 and 1, against the f64 twin within 1e-5 of the full scales (REND-074: the f32 cell position of a node of up to 48 cells is exact to 4e-6 cells, and a neighbouring cell may differ by a full scale), the bounds declared in the test's header before the cases;
- the real alpine commit (`C:/DEV/SeriousPlanetData`, not in CI): an example binary measures the three steps (10/11 with the mip, 10/11 hard, 13/14) on the alpine window of SPIKE-156 section 11 and its numbers go into the PR and the sprint report, beside spikes' (deposit 0.125, fill 0.053, erosion depth 0.033 with ideal mips);
- the cost of the fill is not measured in this change (a window, next sprint).

#### Scenario: The atlas against the reader
- **WHEN** the slot of a node is built from a stored commit and read at every cell centre
- **THEN** each channel equals the reader's value within the half step of its code

#### Scenario: The shader against the twin
- **WHEN** the shader's atlas read and blend run from the compute entry at cell centres and between them
- **THEN** every value is within 1e-5 of the full scale of the twin's
