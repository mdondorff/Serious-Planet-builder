# S-Erosion-7 E5 (O4, belt variance): the 300 km repetition read on main, a calibrated null (spikes lane, 2026-12-04)
Status: held (lead 2026-12-04 15:30): the owner's D2 bar rests on a misreading; no spine is built.
Tool: `crates/app/examples/belt_repeat.rs` (spike branch, not for main). Seed 14 and seed 4, `B` at `global_res 1024` (9.77 km cells at a face centre; the interior of the six faces, |s|, |t| <= 0.7). Belt land = `B >= 1500 m` (seed 14: 125,222 of 731,682 land cells); the anomaly is `B` less its mean over a 600 km box (anomaly std 486 m); the masked normalised autocovariance along x and y, lags to 700 km.
## Result on main (no repetition in `B`)
| lag | 0 | 100 km | 200 | 300 | 400 | 500 | 600 |
|---|---|---|---|---|---|---|---|
| autocorrelation, seed 14 | 1.000 | 0.581 | 0.178 | -0.072 | -0.124 | -0.112 | -0.064 |
No secondary maximum at 300 or 600 km; the main lobe is the belts' own width (about 150 km half-width). Seed 4: the mean over 260-340 km is -0.046 against 0.075 at its neighbours.
## The calibrated case (a plane wave of 300 km wavelength and AMP m added to the belt cells, x and y)
| AMP | 0 | 50 | 100 | 200 | 400 |
|---|---|---|---|---|---|
| C(300 km) | -0.072 | -0.069 | -0.061 | -0.028 | +0.085 |
| C(600 km) | -0.064 | -0.061 | -0.053 | -0.022 | +0.086 |
The read sees a repetition only from about 200 m (0.4 of the anomaly's std); a wave of 100 m or less does not move it. TEST-191 (the calibrated case) would pin that.
## Source of the item
The epic's "belt height repeats at 300 km" misreads the owner's S-Erosion-1 E3 verdict ("at 300 km A is repetitive and artificial", `lanes/digest/look-S-Erosion-1-E3-notes-2026-11-29.md` line 15): 300 km is the altitude of the view (`sheet-top300.png`, nadir above -37.343, -162.421), not a period. The measure that read the look then was S-Erosion-1 E2's M1 5 km CV (main 0.136, C1 0.307, C2 0.351; bar >= 0.30). D2 waits for the owner to restate its bar.
