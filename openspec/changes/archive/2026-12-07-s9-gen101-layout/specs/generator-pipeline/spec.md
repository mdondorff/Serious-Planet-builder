## MODIFIED Requirements

### Requirement: GEN-101 Pass 2 works per tile of the layer's grid
The bake's second pass SHALL work per tile of the layer grid: 98,304 cells per face edge (101.8 m), tiles of the layout's size with the layout's halo: in the production layout (`RegionLayout::PRODUCTION`, WDEF-019) 768 x 768 core cells (128 a face edge) with a 64-cell halo, the halo the lake pockets need (GEN-209); SPIKE-61's design tiles were 3,072 x 3,072 with a 128-cell halo and SPIKE-98 measured the same core as at 256 except near the edges, and the code, the tests and the stores of record use the layout's values. Per tile it SHALL take:

Verify: A, B
Status: active
Source: ADR 0088 points 4.2 and 6, ADR 0088/0089 accepted 2026-11-01; SPIKE-61, SPIKE-64, SPIKE-70, SPIKE-71, SPIKE-72, SPIKE-73

Detail: - the base field, evaluated on every 4th cell of the window and interpolated between by Catmull-Rom kept within the range of the four nodes around the point (the base is 86 % of a tile's cost; the stored change is taken against this interpolated window, so the interpolation error cancels in it: design.md), plus the face carve's change (read by Catmull-Rom (C1) in a face, kept within the range of the four cells around the point (a Catmull-Rom spline overshoots by up to 7.4 % of a step beside a sharp feature, which would read a one-cell channel as a levee and could put a coastal plain below the sea), since a bilinear read leaves a crease along every cell line of the pass-1 grid that the carve and the viewer would show; cross-faded within the halo of a cube edge: GEN-100);
- a local carve of catchments up to 96 cells (1 km^2 at 101.8 m) that only incises: no fill, no breach, no uplift (the routing of GEN-100, the area by multiple flow direction);
- thermal at a critical slope of 33 degrees, perturbed by up to 25 % (an integer hash of the unordered pair of global cell ids), moving 1/8 of the excess per pass (a share over 1/8 SHALL be refused: a cell would overshoot), at most 300 passes, on active cells (the cells that moved and their neighbours: bit for bit the run over every cell); a pair over the critical difference by under 1 mm does not move (the excess would never reach 0), and a cell whose height rounding leaves unchanged wakes no neighbour; the sweep keeps a cell at or below the lowest final height of its donors; land above the sea level off the grid's border gives, any cell receives;
- one deposition sweep (on its own route, whose area is by multiple flow direction too) with `kc` (1e5 uniform while every class of GEN-097 has 1e5; per class when they differ) and `zeta` 0.5 on a route of its own on the carved and thermally settled window (the load of a cell is its donors' plus its eroded column; it fills the depression first (at most to the receiver's carved height plus half the filled drop: a closed bowl's route does not become a pillar of the bowl's fill), then `zeta` of the excess over the capacity `kc sqrt(A) S` settles, at most to the filled level plus half the drop to the receiver; what reaches an outlet leaves; eroded = deposited + exported).
- a pit spreading after the sweep (`pit_min_m` 0.5 m, at most `pit_passes` 32): a land cell whose 8 neighbours are inside the grid's border, none at or below the sea level, and all higher than it by more than `pit_min_m` rises by 0.8 of its depth below the lowest neighbour while its 8 neighbours each fall by an eighth of that rise, so the sum of the heights is unchanged; the pits are taken in cell order, the pass repeats until none is deeper than `pit_min_m` (the neighbours' fall can make a smaller one), and the border cells are never lowered; serial and deterministic.
It SHALL store the core's change against the base field (STRM-065) and checkpoint per tile, with per tile the cells that still gave in the last thermal pass (the unsettled slopes at the pass cap; the pass cap is the only bound on thermal: no wall-clock budget, which would make the result depend on the machine, CON-14). The tile grid, the halo and the tiles of a run (every land tile, or a region list) are parameters of the run; the local carve runs 10 steps without uplift, breach or fill, with the drainage area capped at 96 cells (1 km^2 at 101.8 m; the cap follows the cell size, so a coarse planet pass keeps the same number of cells), and a window's cells follow the global cell of the face's grid in the jitter and the thermal's pair hash. Every kernel SHALL be a Jacobi gather or a fixed topological sweep in f64 with `libm`. The constants are start values (SPIKE-61, SPIKE-64, SPIKE-70, SPIKE-72). The seam check is TEST-084.

#### Scenario: Thermal on active cells
- **WHEN** thermal runs on one synthetic tile of 3,584 cells a side (the kernel defaults of 100 passes of 1/16, 4 threads; the production setting is set in `Pass2Params::standard`), an upland and a steeper one
- **THEN** it keeps the mass, gives the bytes of the run over every cell, evaluates at most 5 % (upland) or 25 % (steeper) of the cells of the full run, and takes 5 s on the reference machine for the upland (the test bounds the time by ADR 0087's loaded margin; the cost grows steeply with relief: see the design)

#### Scenario: The base is sampled sparsely
- **WHEN** the base of a window is sampled every 4 cells and interpolated, on 1 and on 8 threads
- **THEN** the bytes are equal, the value at a node is the field's, and between the nodes it is within 5 m of a field of amplitude 550 m and wavelength over 20 cells and always within the range of the four nodes around the point (so a cliff does not put a coastal plain below the sea)

#### Scenario: The pass-1 change is read smoothly
- **WHEN** the pass-1 change is read at the centre of a cell and just before and after it, along each axis
- **THEN** the value at the centre is the cell's, and the slope before equals the slope after to 3 % (a bilinear read does not)

#### Scenario: The read stays in range
- **WHEN** the pass-1 change holds one cell of -100 m among zeros and is read at points around it
- **THEN** every read lies between -100 and 0 m

#### Scenario: Pits are spread
- **WHEN** a land with pits of 3 to 70 m (two adjacent, one beside the border, one beside the sea) is spread with a threshold of 0.5 m, and a tile of the synthetic planet is run
- **THEN** no pit over 0.5 m is left, the sum of the heights is unchanged to 1e-9, the border and the sea cells keep their bits, the same input gives the same bits, a pass count of 0 moves nothing, and no one-cell pit over 0.5 m is left in the tile's core

#### Scenario: A bowl's fill is not a pillar
- **WHEN** the deposition sweep runs on a closed bowl of 80 m in a plateau
- **THEN** what was eroded is deposited or exported to 1e-9 and no cell of the bowl rises by 60 m or more

#### Scenario: Incise only
- **WHEN** pass 2's local carve runs on a synthetic tile with a closed basin
- **THEN** no cell ends higher than its input, and the basin is not filled
