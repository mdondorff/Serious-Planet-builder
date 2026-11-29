## ADDED Requirements

### Requirement: TEST-177 X8 is registered under BUILD-069; the lattice pull and the chord share are not
`planet_cache::metric_calibration` SHALL register X8, SPIKE-143's lattice excess of the 8-cell lattice (814 m), read over the box's land cells outside the valley's zone, with the band -1 to 0.10. It SHALL be calibrated on TEST-155's smooth floors and on a facet floor (a 4 m pyramid on the 8-cell lattice, a defect at every angle); S0 SHALL count as a defect background for it. A metric MAY declare its own floors. The lattice pull and SPIKE-108's chord share SHALL stay unregistered, each with its table.

Verify: A
Status: active
Source: Lead 2026-11-29 (S-Erosion-2 E3; owner: E4's gate X8 <= 0.10 on M1 and R1h), BUILD-069, TEST-155, SPIKE-143, SPIKE-108
Detail:
- X8 = `lattice_excess_at(z, w, h, mask, 8)`: the share of the squared second differences `d_xx` held by the two adjacent phases `x mod 8` that hold most (cyclic), the same for `d_yy` against `y mod 8`, their mean over `2 / 8`, minus 1; a cell counts when it and its two neighbours along the axis are in the mask. The phase of the lattice does not enter (any 8-periodic line structure scores alike, up to the grid edge's partial period). A flat surface (cells counted, no energy) reads 0; no cell counted, or a non-finite height in a counted cell's stencil, reads NaN, outside every band, so that a gate window that measured nothing does not pass.
- the mask: the box's land cells outside the zone. A straight valley along an axis puts all its kink energy on one phase of the other axis (it would read as a lattice line), so the zone is left out and X8 judges the surface the valley sits in: the profile changes nothing inside the mask, the angle only through the zone's own edge.
- the facet floor: the smooth surface plus `4 m x tent(x) x tent(y)`, `tent(i) = 1 - |2 (i mod 8) / 8 - 1|`, on every cell (creases on the lines whose index is 0 and 4 mod 8). The floors X8 reads are smooth and facet; the sawtooth and the staircases are not its defects.
- readings (256 x 256, 101.802 m): flat 0.000; fBm 0.026 to 0.047 (the lattice-free noise); facet 1.01 to 1.04 on flat and 0.90 to 0.92 on fBm; S0 1.03 to 1.05, smooth floors included (SPIKE-143: S0 reads X8 0.74 to 1.07 on the windows, GLO-30 at most 0.019). 0.10 is 2 times the largest lattice-free reading of the smallest grid and 9 times below the facet; a gate window has more cells, so less noise.
- the lattice pull (`lattice-pull`, band -0.15 to 0.15 in its table): over the channel path's cells, `cos(8 phi_small) - cos(8 phi_large)`, `phi` the principal axis of the curvature tensor `H H` summed over 3 x 3 and 17 x 17 cells of the surface (`cos(8 phi)` is 1 along a multiple of 45 degrees and -1 halfway between); a round window (no axis) reads 0, no path cell reads NaN. Over flat and fBm backgrounds smooth floors read below 0.03 in size and staircases at least 0.27. Over S0 smooth floors read -0.13 to 0.13 and three round-profile staircase cases (stair8 at 22.5 degrees, stair4 and stair8 at 67.5) read inside the band: this band fails, and a narrower one fails S0's smooth cases (no band was swept). The pull does not meet the sanity condition (a metric reads outside its band on main's S0), so it stays unregistered, an owner item: E4's lattice-lock judgement is the look.
- the chord share (`chord-lattice-share`, no band): the share of the channel path's 8-step chords within 2.5 degrees of 0, 45, 90 or 135 degrees (SPIKE-108: uniform 0.089, GLO-30 0.139). A smooth valley along a lattice direction reads 1 and one between two reads 0, so it has no angle-invariant band.
- the path alone cannot tell a smooth valley from a staircase one: the steepest-descent path of a smooth valley is the staircase's cells.
- the harness extends TEST-155: a metric's `floors()` default is TEST-155's four and the harness builds the union, each metric reading its own; a metric may declare a defect background (all its cases are defects, judged on detection only), and only on an independent measurement that the background carries the defect (S0: SPIKE-143's X8 0.74 to 1.07) and with the metric passing on the backgrounds that remain; the tables of the unregistered entries are written beside the others; the S0 fixture and the pins of TEST-155 are unchanged.
- determinism: integer hashing; `libm`; the test pins the CRC32C of X8's readings on the fBm background.

#### Scenario: X8's calibration
- **WHEN** X8 is calibrated on the flat, fBm and S0 backgrounds
- **THEN** it passes: every smooth case on flat and fBm reads inside -1 to 0.10, every facet case and every S0 case reads outside it

#### Scenario: A pyramid on the lattice
- **WHEN** a pyramid of 4 m on the 8-cell lattice is read, and the same pyramid with its creases moved by 3 and 5 cells, and a flat surface, an empty mask and a surface with one NaN height
- **THEN** the pyramids read above 0.9 and within 0.05 of each other, the flat surface reads 0, and the empty mask and the NaN height read NaN

#### Scenario: The lattice pull on S0
- **WHEN** the lattice pull is calibrated on the flat and fBm backgrounds, and on S0
- **THEN** the first passes with band -0.15 to 0.15, the second fails (a staircase reads inside the band) and the pull is not registered

#### Scenario: The chord share's angle
- **WHEN** the chord share is read on smooth valleys at 0, 22.5, 45 and 67.5 degrees
- **THEN** it reads 1, 0, 1 and 0, and it has no band
