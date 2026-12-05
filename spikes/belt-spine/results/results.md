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
Finding: round 1 (1200 m, 2400 m) and round 2 (3000 m spine plus a 500 m basin lowering) both pass the safety bars (largest detail change +3.3 %; M1 closed basins 18.83 % to 22.31 % against 23.97 %; p95 depth 470 to 476 m against 499 m) and change how the far belt reads (pale massifs at the far right of the 30 km oblique and the 15 km horizon), but flank7's upper-right lake and the oblique frame's lake are absent (not diagnosed), the alpine box reads as main's at 300 km, and the owner's flights (2026-12-05) find round 2 not a clear win over main (`round1.md`, `round2.md`, `../../../docs/milestones/S-Erosion-7/E5-record.md`).
Decision: reject: the owner's guardrail (the last round parks unless it is a clear visual win) is not met; E5 parks and main stays (lead, owner's look 2026-12-05). The calibrated null read of the 300 km repetition below stays as the record of the epic's misread premise.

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

## Rounds 1 and 2 and Visuals
The records of rounds 1 and 2 (`round2.md` too; mechanism, reads for main / 1200 m / 2400 m on M1 and R1h, the bars, the look) is `round1.md`; the tools `measure_e5.py` and the raw numbers are in `raw/`.

![main | 1200 m | 2400 m, nadir at 300 km, with the diff of each against main (RTX, 2560 x 1440 stills, alpine commits baked with main 554944c1c; the grey and white straight-edged blocks of the coarse surround are the parked colour blocks)](images/sheet-top300-main-1200-2400.jpg)
![main | 1200 m | 2400 m at the owner's frame-24270 spot (flank7), with the diff of each against main](images/sheet-flank7-main-1200-2400.jpg)
