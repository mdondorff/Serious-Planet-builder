Opened: 2026-11-30
Exit: S-Erosion-3 E1 (mode R)
Question: at the owner's spot 3555 and at the E4 pyramid places p1, p2, p3 and s143, which stage, K5 or K7, makes each visible rib family of the terrain, for main and for r3b, and in particular the fine east-west comb ribs along the central valley wall?
Hypothesis: the comb ribs are K7's (the local pass), not K5's 814 m lattice: S0 holds almost none of them, B + L holds them, and they stay when K5's levers change.
Constraints: measurement only (no change to K5, K7, H1 or the class source, no version bump); the explorer's binary switches r3b (spike/k5-defacet, 35fc35526); one heavy job at a time under `cargo xtask heavy`; a time box of about 3 hours of work.
Out of scope: any K7 change (O3); which sub-stage of K7 (incising carve, thermal, deposition sweep, pit spreading) makes the comb; the runtime crease detail (ADR 0098); the renderer.
Evaluation (quantitative): X8 = `planet_cache::metric_calibration::lattice_excess_at(z, w, h, mask, 8)` (BUILD-069, TEST-177; the owner's bar is X8 <= 0.10) on S0 and on B + L at each place, main and r3b, and rib RMS per wavelength band of S0, B + L, S0 - B (K5's change) and B + L - S0 (K7's change); references outside the candidate: B (the base, same in all rows) and the explorer's own S0 dumps and bench commits (reproduction checks below).
Evaluation (visual): shaded relief of S0, S0 - B, B + L and B + L - S0 side by side, same crop, 10 degrees sun; at the spot in the owner's frame (heading 133.52, sun azimuth 348 and 13.6 degrees up recovered by the explorer, drawn at 10 degrees).
Falsifier: S0's fine-band RMS (250-660 m, all directions) is at least half of B + L's at the spot, or the fine band of K7's change moves with K5's levers (main against r3b) by more than a third at the spot.
Values fixed late (2026-11-30, spikes lane, added after the research review): the band edges (2.5-6.5, 6.5-11 and 11-30 cells), the 20 degree tolerance, the crop sizes (128, 256, 512), the 128-cell wall square at (69434, 7475) and the reading of "east-west" as the horizontal of the owner's frame (compass bearing 43.5, not compass east-west) were set by the spikes lane after the first runs (runs 22:58 to 23:28), and the header and the results went into one commit (23:32). The falsifier above is the numeric form of the first draft's "comparable to B + L's"; none of the findings changes under it: S0's share of B + L's fine-band RMS is 17 % at the spot (0.46 of 2.72 m, main) and 22-32 % at p1, s143, p2 and p3 (main), 3-11 % on r3b (spot 9 %, wall 11 %); the spot's change with K5's levers is -6 % (wall +15 %); the -44 % and -45 % at s143 and p1 are lowland risers, not the spot, and are reported as such.
Code location: branch spike/stage-attribution-3555; `code/stage_attr.rs` and `code/stage_attr_view.rs` here are throwaway examples of `planet-cache` (they build on any tree with the generators' spike switches, e.g. spike/k5-defacet; main alone runs main's rows).
Finding: the fine comb ribs of the owner's wall (wavelengths 250-660 m, 2.3-2.7 m RMS in B + L, 37 % of that band's energy on main and 43 % on r3b within 20 degrees of his frame's horizontal) are K7's: S0 holds 0.46 m (main) and 0.24 m (r3b) of that band, B + L 2.7 m and 2.6 m, K7's own change 2.7 m and 2.6 m (K7 share of the two stage changes' energy 98-100 %), and the band is the same in main and r3b (-6 %). K5 makes the 814 m lattice families (beads, terraces, risers, rows): S0 X8 0.50-1.40 on main and 0.07-0.74 on r3b against B's 0.008-0.33; K7 removes most of that excess from B + L (X8 0.014-0.32), not all of it at s143 (0.115-0.25). The runtime crease detail (`CreaseBand`, wavelengths under about 200-400 m) is not in B + L: part of the fine band below about 400 m wavelength in the owner's frame may be crease detail on top of K7; the 460-660 m part is K7 alone.
Decision: continue: the east-west comb ribs come from K7, so E3's K5 rounds cannot remove them and E3 is not judged on them (spot 3555 keeps its comb in every K5 round; they go to O3); E3 proceeds on K5's own families (814 m beads, terraces and risers in S0, X8 <= 0.10, where r3b's S0 still reads above 0.10 at all five places at 128 cells and at p1, s143 and p2 at every crop), and touches no K7 lever.

Correction (2026-12-02, spikes lane): `stage_attr_view ribs` divided the windowed power by n^4 x 3/8, the energy of one 1D Hann window; the 2D window is the product, mean square (3/8)^2, so every absolute RMS of this package (the fine band 2.3 to 2.7 m, B + L 2.72 m at the spot) reads 1.633 times too low (B + L at the spot: 4.44 m; the S-Erosion-5 E1 read of the same place gives 4.479 m). The shares, ratios and percentages, and the Decision, are unaffected (`spikes/b-plus-l-reads/results/results.md`).

# Stage attribution at spot 3555 and the E4 pyramid places

## Method
- **The surfaces.** `code/stage_attr.rs` runs the bake-region path (`RegionEntry::region_spec`, the production layout, rivers off, `region_front`, then `k7_tile` per tile) and writes B, S0 = B + the regional change (K5's result read at L, `RegionField::at`) and B + L (L as the commit stores it, 0.25 m counts) over a box of L tiles. Spike switches come from the environment: none for main, `PLANET_SPIKE_C2=1 _DINF=1 _DIFF=0.08 _DIFF_CHANGE=1 _R3=1` for r3b.
- **Reproduction checks (all passed).**
  - Spot 3555: the alpine bake box (face 1, tiles 87..90 x 7..10), main and r3b. L against the bench commits `S-Erosion-2-main/regions/alpine` and `S-Erosion-2-r3b/regions/alpine`: 16 tiles each, largest difference 0.0000 m (the bench's own record).
  - p1 and s143: the R1H window (region 8056..8675 x 760..1379, margin 200, seed 14, as `window_dump`); S0 against the explorer's `pyr-r1h-{main,r3b}` dumps over the 128-cell crops: largest difference 0.0000 m, main and r3b.
  - p2: a tile box (face 1, tiles 83..84 x 13..14): S0 identical to the explorer's dump, 0.0000 m, main and r3b.
  - p3: the M1 window (face 4, region 6600..7219 x 10200..10819, margin 200, seed 15): S0 against `pyr-m1-{main,r3b}`: 0.0000 m.
  - The explorer's X8 table (E4 index, 128-cell crops, S0) is reproduced to within 0.03 (p1 main 1.400 against 1.397, r3b 0.556 against 0.527; p2 r3b 0.372 against 0.367; p3 r3b 0.635 against 0.612; s143 r3b 0.737 against 0.726): the S0 arrays are the same, the crop or mask handling differs a little.
- **Side finding on K5 (not investigated).** S0 at a place depends on the solve window: a tile box with margin 200 around p1 gives an S0 that differs from the R1H window's by up to 96 m (RMS 16 m) over the p1 crop, and around p3 from the M1 window's by up to 516 m (RMS 135 m). p2 and s143 agree (0.00 and 0.02 m). The attribution below uses the explorer's windows so that S0 matches his dumps. Constitution rules CON-28 to CON-30 concern partitions of one window; the window itself is a K5 input.
- **X8.** `lattice_excess_at` period 8, over a square crop centred on the place, mask = land (S0 above 0 m), no valley zone left out. Also over S0 - B ("d5", K5's change) and B + L - S0 ("d7", K7's change).
- **Rib bands.** `stage_attr_view ribs`: Hann-windowed 2D FFT of the crop, power by wavelength band and by the compass bearing of the rib direction (through the grid's Jacobian), converted to RMS metres (Parseval). Bands: fine 2.5-6.5 cells (250-660 m), mid 6.5-11 (660-1,120 m), coarse 11-30 (1.1-3 km); 1 cell = 101.8 m.
- **The owner's frame.** At the spot the grid's +x axis runs at compass bearing 78.7 degrees and +y (image down) to the north, so the raw grid is a mirrored map. The sheets "ownerframe" resample the grid to his frame (top = bearing 133.52, right = bearing 223.52, handedness as a map) and shade with his sun (azimuth 348 compass = 214.5 clockwise from the image top, drawn at 10 degrees up). "East-west comb ribs" is read as ribs running along the horizontal of his frame, compass bearing 43.5 (= 223.5 mod 180). Along compass east-west (bearing 90, 20 degrees tolerance) the fine band holds 14.4 % (main) and 12.5 % (r3b) of its energy, under the 22.2 % an isotropic field gives.

## Numbers
### X8 (bar 0.10) on S0 and on B + L, crops centred on the place; B is the base, the same in both rows
| Place | Crop (L cells) | B | main S0 | main B + L | r3b S0 | r3b B + L |
|---|---|---|---|---|---|---|
| spot 3555 (69383, 7450) | 128 | 0.080 | 0.501 | 0.098 | 0.150 | 0.161 |
| | 256 | 0.115 | 0.525 | 0.066 | 0.150 | 0.034 |
| | 512 | 0.024 | 0.605 | 0.077 | 0.068 | 0.029 |
| | 960 | 0.013 | 0.585 | 0.066 | 0.076 | 0.024 |
| | whole alpine box 3,072 | 0.008 | 0.586 | 0.035 | 0.079 | 0.021 |
| p1 R1H (65920, 8960) | 128 | 0.082 | 1.400 | 0.197 | 0.556 | 0.098 |
| | 256 | 0.091 | 1.219 | 0.061 | 0.479 | 0.025 |
| | 512 | 0.028 | 1.123 | 0.055 | 0.599 | 0.042 |
| s143 R1H (66072, 8184) | 128 | 0.177 | 1.026 | 0.185 | 0.737 | 0.115 |
| | 256 | 0.049 | 1.050 | 0.252 | 0.714 | 0.193 |
| | 512 | 0.024 | 1.042 | 0.198 | 0.618 | 0.145 |
| p2 R1H (64640, 10752) | 128 | 0.065 | 1.371 | 0.173 | 0.372 | 0.103 |
| | 256 | 0.072 | 1.219 | 0.078 | 0.353 | 0.045 |
| | 512 | 0.020 | 1.122 | 0.064 | 0.607 | 0.030 |
| p3 M1 (53120, 86400) | 128 | 0.328 | 1.187 | 0.321 | 0.635 | 0.246 |
| | 256 | 0.082 | 0.822 | 0.052 | 0.159 | 0.049 |
| | 512 | 0.045 | 0.692 | 0.059 | 0.103 | 0.014 |
- K5's change alone (S0 - B) reads X8 1.037-1.407 on main and 0.488-0.831 on r3b at 128 to 512 cells, the spot's whole box 1.107 and 0.635 (`raw/x8-large.txt`): the lattice excess of S0 is K5's.
- K7's change alone (B + L - S0) reads 0.020-0.328 on main and 0.016-0.245 on r3b; largest at s143 (main 0.19, 0.30, 0.25 for 128, 256, 512; r3b 0.11, 0.19, 0.14) and p1 128 (main 0.33), the places where K5 leaves an 814 m riser.
- Raw lines: `raw/x8-numbers.txt`.

### Rib RMS (m) by band, K5's and K7's change (`raw/rib-groups.txt` has every place; `raw/ribs-raw.txt` the 12 wavelength bins)
The spot square is 256 cells centred on the spot; "wall" is a 128-cell square on the comb of the owner's frame, centre (69434, 7475).
| Square | Variant | Band | Directions | B | S0 | B + L | K5 change | K7 change | K7 share of the two changes' energy |
|---|---|---|---|---|---|---|---|---|---|
| spot | main | fine 250-660 m | within 20 deg of 43.5 | 0.06 | 0.15 | 1.64 | 0.13 | 1.64 | 99 % |
| spot | main | fine | all | 0.23 | 0.46 | 2.72 | 0.39 | 2.71 | 98 % |
| spot | r3b | fine | within 20 deg of 43.5 | 0.06 | 0.07 | 1.67 | 0.01 | 1.66 | 100 % |
| spot | r3b | fine | all | 0.23 | 0.24 | 2.55 | 0.06 | 2.55 | 100 % |
| wall | main | fine | all | 0.31 | 0.46 | 2.34 | 0.34 | 2.37 | 98 % |
| wall | r3b | fine | all | 0.31 | 0.31 | 2.73 | 0.03 | 2.73 | 100 % |
| spot | main | mid 660-1,120 m | all | 5.66 | 7.61 | 9.86 | 5.36 | 5.82 | 54 % |
| spot | r3b | mid | all | 5.66 | 5.92 | 8.69 | 1.92 | 5.38 | 89 % |
| spot | main | coarse 1.1-3 km | all | 21.24 | 26.10 | 28.24 | 20.75 | 6.87 | 10 % |
| spot | r3b | coarse | all | 21.24 | 21.91 | 23.06 | 11.51 | 6.86 | 26 % |
- The fine band by place (all directions, 256-cell squares), S0 -> B + L (K7 share): p1 main 0.36 -> 1.14 (91 %), r3b 0.03 -> 0.64 (100 %); s143 main 0.77 -> 2.83 (94 %), r3b 0.10 -> 1.62 (100 %); p2 main 0.10 -> 0.44 (95 %), r3b 0.01 -> 0.37 (100 %); p3 main 0.74 -> 3.40 (96 %), r3b 0.19 -> 3.04 (100 %).
- Main against r3b, the fine band of K7's change: spot 2.71 -> 2.55 (-6 %), wall 2.37 -> 2.73 (+15 %), p3 3.41 -> 3.04 (-11 %), p2 0.43 -> 0.37 (-14 %); at p1 1.16 -> 0.64 (-45 %) and s143 2.91 -> 1.63 (-44 %), where K5's riser and beads are what r3b softens. So K7's fine ribs do not depend on K5's lattice on the alpine slopes (spot, p3), and follow it partly on the lowland risers (p1, s143).
- Anisotropy at the spot (`raw/anisotropy.txt`): 36.6 % (main) and 42.8 % (r3b) of the fine band's B + L energy lies within 20 degrees of the horizontal of the owner's frame (an isotropic field puts 22.2 % there). The ribs tend to run along the contours (energy-weighted cos2 of the rib wave vector against the S0 slope, 0.66 on main and 0.69 on r3b over 512 cells, 0.5 = no preference; S0's own coarse texture 0.71 and 0.76): a mild preference, not the rills-down-the-fall-line look.

## The rib families, by stage
| Family | Where | Stage | Evidence (images looked at) |
|---|---|---|---|
| Fine comb ribs across the lit valley walls, 250-660 m wavelength, horizontal in the owner's frame | spot 3555, the wall of the frame (69434, 7475) and the whole 300-cell footprint; the diagonal fine ribs on the lowland slopes at p2 and the walls at p3 and s143 | K7 (98-100 % of the band's change; S0 0.0-0.8 m, B + L 0.4-3.4 m) | `e5-attr-spot3555-{main,r3b}-combwall-s0-final-d7.png`: S0 smooth on the bright slope, B + L carries the horizontal teeth, K7's change shows them everywhere; `e5-attr-spot3555-{main,r3b}-ownerframe-s0-final-d7.png`; `e5-attr-p2-{main,r3b}-s0-d5-final-d7.png` (rills only in the last two panels); the band's amplitude is the same in main and r3b at the spot |
| 814 m lattice ribs: bead chains, terrace steps with axis-parallel risers, columns and rows of small ridges | p1 (terrace blocks at the top, beads at the lower left), s143 (axis-parallel step lines), p2 (north-south columns of beads), p3 (the beaded crest line); at the spot the "rows of small ridges" of main's S0 | K5. K5's change reads X8 1.0-1.4 (main); the bumps are in S0 - B; r3b softens them (S0 X8 0.07-0.74). K7 leaves the shapes and adds fine texture over them (B + L X8 0.035-0.32 against S0 0.50-1.40, main) | `e5-attr-p1-main-s0-d5-final-d7.png`, `e5-attr-s143-main-s0-d5-final-d7.png`, `e5-attr-p2-main-s0-d5-final-d7.png`, `e5-attr-p3-main-s0-d5-final-d7.png` (the second panel, S0 - B, is the terraces; the third, B + L, still has them) and the r3b files of the same names (rounder, fewer) |
| Coarse rows and diagonal washboard, 1.1-3 km | spot (grid frame, main's S0: diagonal rows), p2 | K5 (K7 share 6-13 % on main, 12-26 % on r3b where K5's part falls) | `e5-attr-spot3555-main-stages-az315.png` (S0 and B + L share the rows; the grid frame is a mirrored map) |
| 814 m straight scars of K7's own, along K5's risers | s143 (axis-parallel lines in K7's change; K7's change reads X8 0.11-0.30), p1 128 (0.33) | both: K5 makes the riser, K7's local pass cuts along it; the share cannot be separated from X8 (it does not add) | `e5-attr-s143-{main,r3b}-s0-d5-final-d7.png`, last panel; in B + L s143 keeps X8 0.115-0.25 with r3b |

## What E3 should therefore change, or not touch
- Not touch K7 (O3, out of scope) and not expect any K5 round to remove the comb: its amplitude in B + L is K7's alone, the same under main's and under r3b's S0 at the spot.
- Judge E3 at spot 3555 on K5's own families (S0 and the beads, terraces and rows in B + L), and say in each look-compare row that the horizontal comb on the valley walls stays; X8 does not see the comb (X8 on B + L at the spot is already 0.021-0.161 with it present, 0.098 or less at 256 cells and wider).
- The X8 gate on S0 still has work to do: r3b's S0 stays above 0.10 at p1 (0.48-0.60), s143 (0.62-0.74), p2 (0.35-0.61) and p3 (0.10-0.64), and at s143 B + L stays above it (0.115-0.25); at the spot r3b's S0 is 0.07-0.15 and passes at 512 cells and wider.
- If the owner wants the comb gone, a band metric on B + L (the fine band's RMS above) is the measure to register under BUILD-069 before an O3 row; it is a reading here, not a gate.

## Not verified
- Which part of K7 makes the comb (the incising carve, thermal, the deposition sweep or pit spreading): K7 reports no per-sub-stage surface and K7 may not change here.
- Where exactly the owner points: the comb was located by looking at his frame 3555 and the ribs it shows on the slopes (the two images side by side in the explorer's folder), not by his marking; "east-west" is read as the horizontal of his frame. In compass east-west the fine band has no excess (14 % and 12 %, `raw/anisotropy.txt`).
- The runtime's crease detail (`CreaseBand`, octaves of at most 2 cells kept, 4 cells and more dropped, i.e. wavelengths under about 200-400 m) is not in B + L here, but is in his frame: part of what he sees below about 400 m wavelength may be crease detail on top of K7; the 460-660 m part of the band is K7 alone.
- The sheets are CPU hillshades at a 10 degree sun, not the engine's lit path.
- Window dependence of S0 (p1, p3) is reported, not explained.
- One spot and four places; no flight, no other pose.

## Visuals
![Spot 3555, the wall with the comb, r3b: S0, B + L, K7's change shaded (owner's frame)](images/e5-attr-spot3555-r3b-combwall-s0-final-d7.png)
- r3b at the wall, 150 cells in the owner's frame, CPU hillshade 10 degrees: S0 (left) smooth with soft rows, B + L (middle) horizontal comb teeth across the slope, K7's change shaded at 4 times (right) the same teeth.

![Spot 3555, the wall with the comb, main: S0, B + L, K7's change](images/e5-attr-spot3555-main-combwall-s0-final-d7.png)
- Main, same crop and sun: S0 has coarser diagonal streaks and one straight line (K5), B + L the same comb as r3b.

![Spot 3555, the footprint of frame 3555 in the owner's frame, r3b](images/e5-attr-spot3555-r3b-ownerframe-s0-final-d7.png)
- r3b over 300 cells (30 km): S0, B + L, K7's change shaded; the ladders of dark slope rows in S0 persist, the comb is added by K7.

![p1 main: S0, K5's change shaded, B + L, K7's change shaded](images/e5-attr-p1-main-s0-d5-final-d7.png)
- p1 main, 160 cells, grid frame, sun 315 degrees: the terraces and beads are in S0 and in S0 - B (K5); B + L keeps them; K7's change is fine texture and a strengthened scar.

Further images (not committed; `C:/DEV/SeriousPlanetData/lanes/digest/review/images/`): `e5-attr-spot3555-main-stages-az315.png`, `e5-attr-spot3555-main-ownerframe-s0-final-d7.png`, `e5-attr-{p1,p2,p3,s143}-{main,r3b}-s0-d5-final-d7.png` (the p1 main file is also here). All images cited were opened and looked at before they were described.

## Data and how to repeat
- Dumps (f32, L grid, with `box.txt`): `C:/DEV/SeriousPlanetData/tmp/stage-attr-3555/{spot,r1h,m1}-{main,r3b}` and `p2-{main,r3b}` (`base.f32`, `s0.f32`, `final.f32`). Folders `val-*` are copies of the explorer's dumps for the reproduction checks.
- Boxes: spot `box 1 87,7,90,10` (with `--check` the bench's alpine commit); R1H `win 1 8056,8675,760,1379 84,10,86,13`; M1 `win 4 6600,7219,10200,10819 68,111,69,112 --seed 15`; p2 `box 1 83,13,84,14`. `raw/run-*.sh.txt` hold the command lines.
- Readings: `stage_attr_view x8 | sheet | spec | ribs | align | diff | bearing`.
- Build: a tree with `spike/k5-defacet`'s switches (a scratch worktree at 35fc35526 with the two examples copied in); run as `cargo xtask heavy ./target/release/examples/stage_attr.exe ...`.
- Logs behind the numbers (`raw/`): `repro-checks.txt` (S0 and base against the explorer's dumps, the X8 comparison, the L check), `window-dependence.txt` (tile boxes against his windows), `x8-numbers.txt` and `x8-large.txt` (every X8), `rib-groups.txt` and `ribs-raw.txt` (the band RMS and the 12 wavelength bins), `anisotropy.txt` and `anisotropy-raw.txt` (the shares and cos2), `spot-geometry.txt` (grid axes and bearings), `run-spot-main.log.txt`, `run-boxes.log.txt` and `run-windows.log.txt` (the bake runs, including the `--check` lines).
