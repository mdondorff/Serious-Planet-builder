Opened: 2026-12-04
Exit: S-Erosion-7 E5 (mode P, run on this spike branch; id SPIKE-151 from the lead)
Question: Does a strictly additive range spine at 50 to 200 km give the 300 km view the belts' height variance without scaling down any detail under 25 km?
Hypothesis: yes: an additive term on the belts' base elevation moves the 10 km relief by a few per cent only (so the detail bar holds) and changes how the ranges read from 300 km.
Constraints: additive only (the class decision and the ridged band stay main's); seed 14, rivers off; S0 reads on the windows M1 (seed 15) and R1h (seed 14); the machine's heavy slot (one job at a time); two rounds at most (the sprint row).
Out of scope: scaling or modulating the 25-100 km detail (S-Erosion-1 E2); any change on main; the 300 km repetition read as a bar (dropped by the owner's D2 of 2026-12-04).
Evaluation (quantitative): detail under 25 km within 10 % of main (2, 5, 10 km relief p50 and p95 of S0 on M1 and R1h); M1 closed basins at most main's (23.97 %) and p95 depth at most 600 m (main 499 m); reported only: M1 5 km relief CV (main 0.136) and the 25 km block-mean elevation std (main 777 m). Values set 2026-12-04 (lead, owner's D2).
Evaluation (visual): `sheet-top300` (nadir, 300 km above -37.343, -162.421) and `flank7` of the S-Erosion-1 E3 compare poses, main against each round, through `cargo xtask look-compare`.
Falsifier: a safety bar fails at every amplitude tried, or the sheets show no difference from main at 300 km.
Code location: branch `spike/belt-spine` (the spine switch `PLANET_SPIKE_SPINE_M` in `crates/generators/src/classes.rs`, `bl_dump --no-k7`, `belt_repeat`; throwaway, never merged).
Round 1 so far (the spike is open; no closing Finding yet; 1200 m and 2400 m): both safety bars pass (largest detail change +3.2 %; M1 closed basins 22.31 % and 20.13 % against 23.97 %, p95 depth 476 and 470 m against 499 m); the 5 km CV does not move (0.136 / 0.136 / 0.143); at 300 km the alpine box reads the same as main and the differences are broad tonal shifts, mostly in the coarse surround (my reading, `round1.md`).
Next (the lead signs a Decision when the spike closes): the lead and the owner read the sheets; round 2 (the spine plus a gentle upward / basin relief contrast) only if round 1 still reads too uniform from 300 km.

# S-Erosion-7 E5 (O4, belt variance): the 300 km repetition read on main, a calibrated null (spikes lane, 2026-12-04)
Status: the 300 km read of the epic's item was a misreading (held 2026-12-04 15:30); the owner restated D2 as look only (2026-12-04 18:22) and round 1 of the additive spine was run: `round1.md`.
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

## Round 1 and Visuals
The record of round 1 (mechanism, reads for main / 1200 m / 2400 m on M1 and R1h, the bars, the look) is `round1.md`; the tools `measure_e5.py` and the raw numbers are in `raw/`.

![main | 1200 m | 2400 m, nadir at 300 km, with the diff of each against main (RTX, 2560 x 1440 stills, alpine commits baked with main 554944c1c; the grey and white straight-edged blocks of the coarse surround are the parked colour blocks)](images/sheet-top300-main-1200-2400.jpg)
![main | 1200 m | 2400 m at the owner's frame-24270 spot (flank7), with the diff of each against main](images/sheet-flank7-main-1200-2400.jpg)
