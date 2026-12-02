## ADDED Requirements

### Requirement: TEST-182 B + L window reads: relief, the rib band, X8 by sign on real terrain, the one-cell trench
`planet_cache::window_reads` SHALL read a B + L window dump over the land of its box: the 10 km, 2 km and 1 km relief p50 and p95 in floats, and the RMS of a wavelength band of a 256-cell crop. `planet_cache::metric_calibration` SHALL calibrate X8 by sign on real terrain and on main's B + L, and a one-cell trench (`Floor::Trench1`) by its floor sharpness; a metric that fails stays reported (BUILD-069). The example `bl_dump` SHALL write B + L of a region window of a chosen margin.

Verify: A
Status: active
Source: Lead 2026-12-01 (S-Erosion-5 E1: the B + L reads before any E3 row; D1 sets E3's bars from them), BUILD-069, TEST-155, TEST-177, TEST-179, TEST-181
Detail:
- the dump: `bl_dump NAME FACE SEED I0,I1,J0,J1 OUT [--margin M] [--s0] [--base]` runs `region_front` with the margin (the solve window holds the region plus 2 M regional cells a side; 391 gives 1,402 cells, S0 converged: S-Erosion-4 E2), K7 on the region's tiles (rivers off, as the explorer's window dumps), and writes `final.f32` (B + L, 0.25 m counts), optional `s0.f32` and `base.f32`, and `window.txt` (`L window W x H`, `origin`, `box` of the region in dump cells).
- relief: the range (maximum minus minimum) of the heights in the square of `k` cells round a cell (window `[i - k/2, i + (k - 1)/2]`, clipped at the grid's edge), `k` = 98, 20 and 10 cells for 10, 2 and 1 km of the 101.802 m cell; p50 and p95 by linear interpolation over every 7th land cell (a height above 0) of the box in row-major order, in metres as floats. Read on the explorer's M1 S0 dump it reproduces his 2,399 m and 3,046 m (10 km p50 and p95).
- the band: the RMS of the part of a 256 x 256 crop whose wavelength `n / |k|` lies in `[lo, hi)` cells, from the Hann-windowed (product of two 1D windows, mean square (3/8)^2) power with the crop's mean removed, by Parseval: RMS^2 = band power / (n^4 (3/8)^2). The fine band is 2.5 to 6.5 cells (250 to 660 m). The reads of S-Erosion-3 E1 divided by 3/8 and so read 1.633 times too low; its shares and ratios are unaffected. At spot 3555 main's B + L reads fine 4.479 m (4.44 m from that package's 2.72 m, corrected).
- X8 by sign on real terrain (GLO-30 N40 W078 at 100 m, the 256-cell crop `glo30-n40w078-256.f32`): the smooth valleys read inside every band (X8 0.043 to 0.059, convex 0.078 to 0.091, concave 0.100 to 0.116) and the 4 m facet of TEST-177 reads inside them too (X8 0.046 to 0.062, convex 0.110 to 0.138, concave 0.068 to 0.086): the calibration misses its defect. A facet of 8 m reads X8 0.056, convex 0.242, concave 0.177 (inside); of 16 m 0.121, 0.509, 0.428 (outside). On main's B + L at the S0 fixture's place (`bl-main-r1h-256.f32`) the smooth valleys read outside every band (X8 0.21 to 0.26, convex 0.48 to 0.55, concave 0.49 to 0.56): the crop carries the lattice. X8 by sign stays registered on S0 (TEST-177, TEST-179, TEST-181) and is reported on B + L.
- the one-cell trench: `Floor::Trench1` (the sharp V floor and a 6 m notch on the axis's 8-connected raster cells, whatever the profile; a defect at every angle). `floor_sharpness_at`: the median over the mask's floor cells (a cell whose best-direction `g1` exceeds 3 m) of `S = 2 g1 - g2` (`g1`, `g2` the rise to the mean of the heights one and two steps either side, the direction of the largest `g1` of the four grid directions); for a V with linear walls of `a` m a cell it is the notch minus `a` times the kink's offset from the cell centre (0 for a kink on the cell: `a` is 12.2 m in the harness, so an offset kink reads down to -6), about -5 across a one-cell rounded floor along an axis and down to -10 across a diagonal step, +6 across the notched V on a cell. On flat and fBm the smooth valleys read -8.0 to -1.6 and the trench 1.0 to 4.4 (band -1000 to 0: passes); on S0, B + L and real terrain the smooth valleys read above the trench at some angle (real terrain: smooth +0.73 at most, trench -0.67 at 135 degrees): no band passes, so it stays unregistered.
- main's reads (nine dumps, `spikes/b-plus-l-reads/results/results.md`): the values are measurements, not tests.
- determinism: integer arithmetic on indices, `libm`; the test pins the CRC32C of the band readings of a hashed crop.

#### Scenario: Relief of a square
- **WHEN** the relief is read on a ramp, a bump on a plain, and a box with sea or a NaN height
- **THEN** a ramp of 2 m a cell reads 2 (k - 1) m inside and a clipped range at the edge, the bump's squares read 100 m, percentiles interpolate between ranks and are floats, and a box without land or a NaN height reads NaN

#### Scenario: The rib band
- **WHEN** a sinusoid of 4 and 16 cells wavelength and 3 m amplitude along x or y, and a ramp of 10 m a cell, are read in the band 2.5 to 6.5 cells, and two band waves are added
- **THEN** the first reads 3 / sqrt 2 within 2 %, the others below 0.05 m, the sum reads the root of the summed squares within 3 %, and a NaN height reads NaN

#### Scenario: X8 by sign on real terrain and on B + L
- **WHEN** X8, X8 convex and X8 concave are calibrated on the GLO-30 crop, and on the B + L crop, and the facet is swept on the GLO-30 crop
- **THEN** each misses its defect on real terrain (the smooth cases inside), reads its smooth cases outside on the B + L crop, and the facet is outside the three bands from 16 m and inside them at 8 m

#### Scenario: The floor sharpness
- **WHEN** the floor sharpness is read on a V of 12 m a cell, the same V with a 6 m notch, a rounded floor, and on flat and fBm and on real terrain
- **THEN** it reads 0, 6 and about -5, passes on flat and fBm with the band -1000 to 0, does not pass on S0, B + L or real terrain, and is in `unregistered()` and not in `registered()`
