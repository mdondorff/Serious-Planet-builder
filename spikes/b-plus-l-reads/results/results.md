# B + L reads (S-Erosion-5 E1, mode M, TEST-182)
Status: closed 2026-12-02 (spikes lane, `sonnet-spikes`). Question (lead, 2026-12-01 23:40): main's value of each read on B + L dumps of solve windows of 1,401 cells or more for M1, R1h, R3a, R3b, F1 and the four bench regions, and one case that passes each proposed bar, before E3's bars are set (D1, 2026-12-03). No bar comes from a candidate.

Decision: the reads exist (`window_read`, `bl_dump`; TEST-182) and main's table is below. Two findings change what E3 can gate on B + L:
- X8 by sign does not calibrate on B + L-like terrain: on real terrain the 4 m facet of TEST-177 reads inside every band (it shows from 16 m), and on main's B + L at the river the smooth valleys read outside. X8 stays a gate on S0 (K5's own output); on B + L main reads inside the bars on the mountain windows (M1 0.028, R1h 0.034, R3a 0.032) and outside on the lowland ones (R3b 0.236, F1 0.223, hills 0.140, coast 0.128; by sign the concave part 0.25 to 0.45).
- The one-cell trench read (the floor sharpness) separates a 6 m notch only on flat and fBm; on rough terrain it cannot, so it is reported (main's median 0.8 to 8.9 m, real terrain 1.2 m).

## Method
- **Dumps.** `crates/cache/examples/bl_dump.rs` (on main with this PR): the production bake-region path, rivers off (as the explorer's window dumps), K5's solve with margin 391 (the five windows: region of 620 cells, solve window 1,402) or 509 (the bench regions: 4 x 4 tiles = 384 cells, solve 1,402), K7 on the region's tiles. `final.f32` is B + L as the commit stores it. Reproduction: the alpine bench dump at spot 3555 gives the fine band 4.479 m against the S-Erosion-3 E1 package's 2.72 m times the corrected normalisation 1.633 = 4.44 m (the S0 there is the converged one: 1 % difference).
- **Windows.** R1h face 1 seed 14, M1 and F1 face 4 seed 15, R3b face 2 seed 15: the explorer's regions (`window.txt` of his dumps). R3a (face 4, seed 15): its region lies 368 cells from the face edge and a margin of 391 does not fit, and the base lattice refuses a window at the edge (node outside the sampled rectangle): the region is shifted 42 cells east (410..1029 against 368..987), j unchanged. Bench: `S-Erosion-1-regions.toml` (seed 14: alpine, hills, piedmont, coast; the alpine box holds spot 3555).
- **Reads.** `window_read DIR [--spot X,Y]` over the land of the box (the region in dump cells): X8, convex and concave (TEST-177, TEST-179, TEST-181), the floor sharpness, 10, 2 and 1 km relief p50 and p95 in floats (every 7th land cell; the explorer's S0 M1 dump reproduces his 2,399 m and 3,046 m), the rib bands of a 256-cell crop. Logs: the calibration tables `raw/calibration/`, `raw/groove-probe.txt`, `raw/window-reads-main.txt`, `raw/window-*.txt` (window files), `raw/bl-dump-run-main.log.txt`.
- **Outside references.** `code/glo30_relief.py` (10, 2 and 1 km relief of the 22 GLO-30 samples at about 93 to 103 m: `raw/glo30-relief.txt`) and `code/glo30_bands.py` (the rib bands per tile: `raw/glo30-bands.txt`; its numpy read equals `window_read` on the same crop to the digit).
- **Correction to S-Erosion-3 E1.** `stage_attr_view ribs` divided the windowed power by n^4 x 3/8 (the energy of one 1D Hann window); the 2D window is the product, mean square (3/8)^2. Every absolute RMS of that package (the fine band 2.3 to 2.7 m, "2.72 m" B + L at the spot) reads 1.633 times too low (4.44 m); its shares, ratios and percentages, and the Decision, are unaffected (a note is added to that package).

## Main's table (B + L, the box = the region in the dump)
| read | M1 | R1h | R3a | R3b | F1 | alpine | hills | piedmont | coast |
|---|---|---|---|---|---|---|---|---|---|
| X8 | 0.028 | 0.034 | 0.032 | 0.236 | 0.223 | 0.035 | 0.140 | 0.024 | 0.128 |
| X8 convex | 0.072 | 0.233 | 0.120 | 0.316 | 0.313 | 0.169 | 0.403 | 0.228 | 0.216 |
| X8 concave | 0.020 | 0.105 | 0.094 | 0.447 | 0.416 | 0.045 | 0.333 | 0.085 | 0.250 |
| 10 km relief p50 / p95 (m) | 2339.3 / 2986.7 | 442.4 / 1283.9 | 46.7 / 433.3 | 83.2 / 349.0 | 65.8 / 205.4 | 948.3 / 1490.4 | 133.6 / 396.2 | 521.4 / 1437.3 | 29.5 / 60.0 |
| 2 km relief p50 / p95 (m) | 748.9 / 1476.6 | 114.6 / 583.2 | 18.2 / 117.6 | 22.4 / 159.9 | 24.8 / 107.5 | 276.4 / 753.6 | 28.0 / 238.2 | 159.0 / 639.7 | 11.1 / 31.7 |
| 1 km relief p50 / p95 (m) | 392.6 / 803.2 | 58.3 / 341.8 | 9.8 / 60.0 | 11.6 / 92.1 | 13.4 / 62.9 | 141.4 / 440.2 | 14.2 / 148.8 | 82.9 / 366.1 | 5.8 / 18.8 |
| floor sharpness, median (m) | 8.885 | 2.304 | 2.958 | 1.057 | 1.381 | 2.868 | 0.795 | 2.967 | 1.860 |
| fine band at spot 3555 (m) | | | | | | 4.479 | | | |

The spot's mid and coarse bands: 11.714 m and 47.790 m. X8 by sign gates: bars 0.10 (X8), 0.30 (convex), 0.19 (concave): main is inside all three on M1, R1h (concave 0.105), R3a and the alpine, piedmont boxes; outside on R3b, F1, hills, coast.

Notes on the table: "margin" above is the regional solve margin, not cells of the dump around the box; F1 (box x0 = 0) and the four bench dumps (box = the whole dump) have their 10 km relief windows clipped at the dump's edge by up to 49 cells (about 6 % of a 3,072-cell box: p50 and p95 read slightly low; the bars are relative to main on the same window, the GLO-30 crops are clipped the same way). The floor sharpness of a rounded floor reads up to twice as negative across a diagonal step as along an axis, so its medians depend on the valleys' orientation as well as on their sharpness (a reported read).

## Outside references
- 10 km relief p50 / p95 of GLO-30 plains (`raw/glo30-relief.txt`): Arkansas N33 W092 37 / 76 m, Nebraska N41 W096 81 / 118, Germany N52 E012 60 / 88, Amazon S04 W061 37 / 85, South Dakota N43 W102 138 / 204, Alaska N70 W154 31 / 42 (54 % land). Hills and mountains: Black Forest 412 / 823, Appalachia 449 / 536, Alps N47 E011 1,365 / 2,078, Himalaya 2,134 / 3,532. Main's lowland boxes (R3a 47 / 433, R3b 83 / 349, F1 66 / 205, coast 29.5 / 60) lie in the plains range at p50; R3a and R3b's p95 lie above it (hills in the box).
- The rib bands of GLO-30 (`raw/glo30-bands.txt`): the fine band (250 to 660 m) is 2.5 to 3.9 m on plains, 5.9 to 9.9 m on hills and low mountains (Southwest Africa S25 E015 5.9, Appalachia 6.8, Black Forest 9.3, Cascades foothills 8.2); the Mojave N36 W117 reads 4.6, 12.7 to 19.9 m on the Alps, Himalaya, Cascades. Main's 4.479 m at spot 3555 is below real mountains at that scale: the energy of the ribs is not the defect; their direction is (S-Erosion-3 E1: 36.6 % of the fine band's energy within 20 degrees of the owner's horizontal, 22.2 % isotropic).
- Floor sharpness of real terrain (GLO-30 N40 W078 at about 93 m): median 1.158 m. Main's boxes read 0.8 m (hills), 1.1 (R3b), 1.4 (F1), 1.9 (coast), 2.3 to 3.0 (R1h, R3a, alpine, piedmont) and 8.9 m on M1: the grooves of K7 in the mountains are sharper than real ones.

## Proposed bars for D1, each with a case that passes it
These are forms drawn from main's table and the references; D1 sets the numbers (no bar from a candidate).
| read | bar form | main | a case that passes it |
|---|---|---|---|
| X8 by sign on S0 (K5's output) | unchanged: X8 <= 0.10, convex <= 0.30, concave <= 0.19 (TEST-177, 179, 181) | S0 reads 0.6 to 1.1 | r4e (S-Erosion-4: M1 0.057 / 0.022 / 0.105) |
| X8 by sign on B + L, lowland windows R3b, F1, hills, coast | the same bars; read only as a check, the calibration does not hold (below) | R3b 0.236, F1 0.223, hills 0.140, coast 0.128 | the GLO-30 crop read as it is: 0.033 / 0.099 / 0.076 (`raw/window-reads-glo30-n40w078.txt`) |
| 10 km relief p50 and p95 | within 10 % of main on each window | the table | a relative bar is met by the reference itself, so a case that passes it is main (no candidate is read here: no bar from a candidate) |
| 1 and 2 km relief p50 and p95 | within 15 % of main (these move with K7's texture) | the table | as above |
| fine band at spot 3555 | at most main's 4.479 m | 4.479 m | GLO-30 plains 2.5 to 3.9 m, hills 6 to 10 m |
| floor sharpness, median | at most main's value per window (reported, not gated: it does not calibrate) | 0.8 to 8.9 m | GLO-30 real terrain 1.158 m |

## What does not hold
- X8 by sign on B + L does not calibrate (TEST-182). Real terrain at about 93 m (GLO-30 N40 W078, relief 550 m): smooth valleys inside, but the 4 m facet inside too (X8 0.046 to 0.062); the facet shows from 16 m (X8 0.121, convex 0.509, concave 0.428; at 8 m 0.056, 0.242, 0.177). Main's B + L at the river (the S0 fixture's place) reads outside with no valley (0.23, 0.54, 0.52): the crop carries K5's lattice through K7's texture; the whole R1h box reads 0.034 because K7's texture dilutes it.
- The one-cell trench read does not calibrate on rough terrain (the sharpness of the backgrounds' own floors spans -27 to +38 m at p1 to p99 (`raw/groove-probe.txt`); on the B + L crop the trench does read above the smooth valleys at every angle (1.5 to 3.7 against -4.5 to +0.64), but the smooth cases fall outside any one band across angles, and on S0 the trench reads inside the smooth band); it passes on flat and fBm. The trench compared is the sharp V with a 6 m notch against TEST-155's smooth floors; a V with a 2.5 to 3 cell floor (the E3 candidate geometry) and the notch of main's measured groove are not calibrated. It stays reported.
- The solve window of R3a is 1,402 cells but its region sits 42 cells from the original: its numbers are not comparable with the explorer's R3a dumps.

## Not measured
- r4e or any candidate on B + L (no bar comes from a candidate); the runtime B read and CreaseBand (out of scope of the sprint); rivers on (the dumps are rivers off, as the explorer's).
- The anisotropy of the fine band over the nine dumps (only at spot 3555 in S-Erosion-3 E1).

## Direction share of the fine band (2026-12-02, D1 bar 8; TEST-182 extension)
The lead's order (2026-12-02 07:13): the share of the fine band's energy within 20 degrees of the dominant grid axis, as a read of `window_read`, with a TEST-155 comb case; registered at <= 0.30 if it calibrates, else reported with 0.30 as the target.

Findings:
- **Main's comb runs along the grid's diagonal, not along an axis.** At spot 3555 (alpine bench, 256-cell crop) the share within 20 degrees of the dominant grid axis is 0.186 (isotropic 0.222), so an axis read passes bar 8 on main without any change. The owner's horizontal (compass 43.5 degrees; the grid's +x runs at bearing 78.7 and +y at 0 at the spot) is a rib angle of about 40 degrees in the grid frame: 0.332 within 20 degrees of 40 and 0.324 of 45 (S-Erosion-3 E1's 0.366 is the same read through the exact Jacobian). The read to gate is `lattice_share`, the largest of the axes (0, 90) and the diagonals (45, 135): main 0.324 at the spot (45 degrees).
- **0.30 is inside real terrain's range.** GLO-30 (`raw/glo30-direction.txt`, 124 land crops of 256 cells, 19 tiles; the numpy twin equals Rust's read to the digit): axis share p10 0.222, p50 0.264, p90 0.353; lattice share p10 0.248, p50 0.294, p90 0.394. Half of the real crops read above 0.30 on the lattice share and one in ten above 0.35 on the axis share; the maximum over four windows of a field with no direction reads above 0.222 by noise alone. An absolute bar of 0.30 is no test of realism; relative to main at the spot (0.324) it asks for a reduction of 0.025.
- **Main over each dump's land crops** (`raw/window-reads-main.txt`, median of the 256-cell crops wholly on land; p10 to p90 in the file): lattice share M1 0.273 (361 crops), R1h 0.299 (141), R3a 0.445 (65), R3b 0.332 (253), F1 0.288 (238), alpine 0.296 (89), hills 0.294 (98), piedmont 0.293 (133), coast 0.278 (14); axis share 0.17 to 0.24 everywhere. The lowlands R3a and R3b carry a diagonal fine-band direction far above the mountains'.
- **Calibration (TEST-155 comb case: a 4-cell sinusoid of 6 m along x everywhere, read on a 64-cell crop 70 cells from the valley's axis, `raw/calibration/fine-band-lattice-share-on-flat-fbm-s0-glo30.txt`): does not calibrate.** The comb reads 1.00 on flat and fBm and 0.92 to 0.99 on S0, and the smooth flat cases read 0, but the smooth cases read outside 0.30 on fBm (0.41 to 0.57: its value-noise lattice is axis-aligned), S0 (0.39 to 0.53: K5's grid) and the GLO-30 crop (0.32 to 0.67 at 64 cells: few bins), and the comb reads 0.37 to 0.47 on the GLO-30 crop (it hides in the terrain's own fine band of 6.3 m). Failing cases: fBm smooth at every angle, S0 smooth at every angle, GLO-30 smooth at 0, 22.5, 45 and 135 degrees. It is reported (`unregistered()`) with 0.30 as the target.
- **A case that passes the bar:** hashed noise (0.19 to 0.26 in every window, TEST-182), and real crops of the Black Forest and the Germany plains (lattice share 0.26).
