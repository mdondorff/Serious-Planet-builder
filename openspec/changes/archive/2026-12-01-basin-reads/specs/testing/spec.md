## ADDED Requirements

### Requirement: TEST-181 The basin reads read all land, and X8 concave is registered
`planet_cache::basin_reads` SHALL read the closed basins of a window over all land of a box (share in basins, mean fill depth, basins deeper than 500 m, deepest depth) and check a candidate's basins against a reference's; removing a basin SHALL never worsen a read. `planet_cache::metric_calibration` SHALL calibrate a smooth valley field registered to the 814 m lattice (`Floor::LatticeValleys`, a defect at 0 degrees) and register X8 concave (`lattice_excess_concave_at`: X8 over the concave second differences, `d > 0`) with the band -1 to 0.19, over X8's cells, on the smooth, facet and lattice-valley floors, S0 a defect background.

Verify: A
Status: active
Source: Lead 2026-12-01 (S-Erosion-4 E1: the gate corrections before any E3 row; E3's gate: the basin reads, X8 by sign), BUILD-069, TEST-155, TEST-177, TEST-179
Detail:
- the fill: the priority flood of the grid with the border cells and every cell at or below 0 m as outlets (8 neighbours); the fill depth is the filled height minus the height. A basin is a connected set (8 neighbours) of at least 16 cells deeper than 0.5 m, over the whole window; a read counts a basin by its cells inside the box that are land (a height above 0). A non-finite height anywhere in the window gives NaN reads; so does an empty box or mask. A surface with no concave energy reads 0 on X8 concave.
- the reads: land share in basins; mean fill depth over all land of the box (0 outside a basin: a pit of fewer than 16 cells or of 0.5 m or less is none); basins deeper than 500 m (a basin whose deepest land cell in the box is deeper) as a count and as a land share; the deepest depth (of a basin). The deepened-basin check: a candidate basin's deepest depth minus the reference's deepest depth over the same cells; it counts when above the limit (500 m in E3's gate); the reference's depth is its raw fill depth over the same cells (0 where it has no fill, so a basin it lacks reads as its whole depth; a pit of the reference that is no basin still counts as depth).
- the old statistic, the p95 of the depth over the basin cells, is conditioned on the basin population: on the synthetic surface (a plain with 20 pits of 5 m, one of 50 m and one of 700 m) it reads 50 m, and 700 m after the 20 shallow pits are removed, while every read here holds or falls.
- sanity reads and reproduction are measurements, not tests. Reproduction on the explorer's M1 dumps (`cargo xtask heavy ./target/release/examples/basin_read.exe DIR [--main DIR2]`, S0 of the window dump, margin 1,600 L cells): main 25.19 % of the land in basins, mean fill depth 64.53 m, 152 basins deeper than 500 m on 19.06 % of the land, deepest 1,375 m; r4e 16.34 %, 25.10 m, 4 basins on 2.55 %, deepest 1,384 m, and no basin deeper than main's by more than 500 m (the worst excess is 327 m). A read depends on the solve window (S-Erosion-4 E2): rows are compared on one window.
- the valley field: parallel valleys `FIELD_SPACING_CELLS` = 24 cells apart (three lattice cells), the TEST-155 profiles and carve, their floor lines at the lattice cell centre (index 3.5 of 8) when they run along x; at the other angles they cross every phase. No zone is left out: the field is the surface under read. At 0 degrees every floor line has the same phase of the lattice, which X8 reads whatever the phase.
- readings (256 x 256, 101.802 m): X8 on the registered field 0.93 to 1.88 (above its bar 0.10); X8 convex 0.33 to 1.57; X8 concave 1.36 to 1.55; the same field at 22.5, 45, 67.5 and 135 degrees 0.010 to 0.019 on all three. X8 concave on the lattice-free surfaces (smooth floors, flat and fBm): 0.000 to 0.095; facet 3.00 on flat and 2.704 to 2.720 on fBm; S0 0.46 to 1.67. The band 0.19 is 2.0 times the fBm noise; a window of more cells has less.
- sanity reads of the gate windows (`x8_read`, the land cells of the box, S0 of the window dump, margin 1,600 L cells), X8 / convex / concave: main M1 0.610 / 0.532 / 0.675, R1H 0.739 / 0.671 / 0.788, R3B 1.107 / 1.136 / 1.065 (main reads outside the concave band on all three windows); r4e M1 0.057 / 0.022 / 0.105, R1H 0.126 / 0.060 / 0.208, R3B 0.619 / 0.584 / 0.635. r4e reads inside the concave band at M1 and outside it at R1H and R3B.
- determinism: integer hashing; `libm`; the fill compares heights and takes no transcendental; the test pins the CRC32C of X8 concave's readings on the fBm background.

#### Scenario: A pit fills to its spill level
- **WHEN** a pit of 1,000 m floor in a plain of 2,000 m has a one-cell channel of 1,600 m to the border, or to a sea cell
- **THEN** the floor's fill depth is 600 m, the channel and the plain read 0, and a non-finite height gives no depth

#### Scenario: Removing a basin
- **WHEN** each of 22 pits (20 of 5 m, one of 50 m, one of 700 m) is removed in turn, and the 20 shallow ones together
- **THEN** no read worsens, the deepened-basin check against the original counts nothing, and the p95 over the basin cells reads 700 m instead of 50 m

#### Scenario: A deeper basin
- **WHEN** the 700 m pit is dug to 1,300 m, and a new pit of 800 m is added where the reference has none
- **THEN** the first is 600 m deeper (counted above 500 m, not above 600 m) and the second reads 800 m

#### Scenario: X8 concave's calibration
- **WHEN** X8 concave is calibrated on the flat, fBm and S0 backgrounds
- **THEN** it passes: every smooth case reads inside -1 to 0.19, every facet case, every registered valley field and every S0 case reads outside it

#### Scenario: A smooth valley field on the lattice
- **WHEN** the valley field is read at 0 degrees and at the other four angles, on flat and fBm
- **THEN** X8, X8 convex and X8 concave read above their bars at 0 degrees (above 0.9, 0.3 and 1.3) and every one reads below 0.02 at the other angles
