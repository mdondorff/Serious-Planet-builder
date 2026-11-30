## ADDED Requirements

### Requirement: TEST-179 X8 convex is registered under BUILD-069
`planet_cache::metric_calibration` SHALL register X8 convex (`lattice_excess_convex_at`): TEST-177's lattice excess of the 8-cell lattice over the convex second differences only (`d < 0`: ridges, terrace edges), apart from the banks of a one-cell valley floor, with the band -1 to 0.30, over the same cells, floors and defect background as X8 (S0 counts as a defect background). The band is about twice the largest lattice-free reading of the 256 x 256 grid. A non-finite height reads NaN, an empty mask reads NaN and a surface with no convex energy reads 0.

Verify: A
Status: active
Source: Lead 2026-11-30 (S-Erosion-3 E2: X8 convex through TEST-155 before any E3 row; E3's gate: X8 convex in its band), BUILD-069, TEST-155, TEST-177
Detail:
- the convex part: the `d_xx` and `d_yy` of TEST-177's X8 with `d = z(x+1) - 2 z(x) + z(x-1)`; a cell counts its energy `d^2` only when `d < 0` and neither neighbour along the axis is a strict local minimum along that axis (lower than its own two neighbours). A trench one cell wide has a positive `d` at its floor and a negative `d` at each bank: the banks belong to the trench, not to a ridge. A neighbour whose own neighbour lies outside the grid or outside the mask is not tested: a cell outside the measured set does not decide a bank.
- the share and the excess are TEST-177's: the two adjacent phases mod 8 that hold most of the convex energy, `(share_x + share_y) / 2 / (2 / 8) - 1`. Convex energy at one phase only reads 3 (a facet's creases at one phase); a lattice-free surface reads about 0.
- readings (256 x 256, 101.802 m): flat 0.000; fBm 0.129 to 0.155 (the lattice-free noise: noisier than X8, whose noise is 0.047, because half of the second differences are left out); facet 3.00 on flat and 2.745 to 2.747 on fBm; S0 1.12 to 1.43, smooth floors included. The band 0.30 is 1.9 times the fBm noise; a window of more cells has less.
- sanity reads of the gate windows (`cargo run --release -p planet-cache --example x8_read -- DIR`, the land cells of the box, S0 of the window dump, margin 1,600 L cells): main R1H X8 0.739, X8 convex 0.6705; main M1 0.610 and 0.532; r3b (SPIKE-145's round 3 switches, the dumps regenerated 2026-11-30) R1H 0.160 and 0.082; M1 0.088 and 0.040. Main reads outside the band on both windows; r3b reads inside it (its convex lattice, the ridges and terraces, is already gone; the X8 that is left is concave).
- the same cells as X8 (the box's land cells outside the valley's zone), the same floors (smooth and facet) and the same defect background; TEST-177's pins, the S0 fixture and TEST-155's list are unchanged.
- determinism: integer hashing; `libm`; the test pins the CRC32C of the readings on the fBm background.

#### Scenario: X8 convex's calibration
- **WHEN** X8 convex is calibrated on the flat, fBm and S0 backgrounds
- **THEN** it passes: every smooth case on flat and fBm reads inside -1 to 0.30, every facet case and every S0 case reads outside it

#### Scenario: Trench banks are not ridges
- **WHEN** the convex excess is read from a surface with a one-cell trench, and from the same surface with one ridge line 5 m high at one phase
- **THEN** the first reads 0 and the second reads 3, while the full lattice excess counts the trench

#### Scenario: Nothing measured
- **WHEN** the convex excess is read with an empty mask, with one NaN height, with one -inf height, and from a bowl
- **THEN** the first three read NaN and the bowl reads 0
