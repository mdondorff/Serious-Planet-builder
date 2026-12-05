Opened: 2026-12-04
Exit: S-Erosion-7 E2 (mode P)
Question: on E1's smoothed read of `L` (GEN-205, PR 1822), does one bounded additive roughness pass of 30 to 180 m features on steep hard ground (amplitude from the lithology's hardness and the climate, grooves steered by the gradient of `B + L_smooth`, 0 on flat floors and at water) give back the roughness the owner missed in e3p ("in essence just blurring main") without moving the relief and without bringing the 102 m lattice back?
Hypothesis: the missing roughness is the 30 to 180 m band that the stored 102 m `L` cannot carry and the smoothing removed; a groove pattern that runs down the slope of the shown surface, strongest on hard, dry or frost-shattered rock and in valleys, 0 on floors and water, restores it at a few metres of amplitude, inside the relief gates.
Constraints: branch `spike/o3-roughness` from `change/e3p-smoothed-read` (E1, 93a33f608); one lever on environment switches `PLANET_SPIKE_ROUGH*`, off = E1 bit for bit (the field's keys carry the lever); `f64` and `libm` only, bit-exact on any thread count (CON-14); no store or bake change; decode over main's bench commits (`sprints/S-Erosion-6-main`, rivers off); the lever's reads go through the field's own lattice source, not a gathered batch's; 1 round (about a day), then park, keeping E1.
Out of scope: a K7 re-carve; rivers; a learned read; the live flood; a port to main (an OpenSpec change with IDs from the lead, only if the round promotes); a perf budget (a window later).
Evaluation (quantitative): S-Erosion-6 D1's sanity bars on the bench commits (alpine, hills, piedmont, coast): bar 1 bit-identical on 1 and 8 threads, batch = single; bar 3 every sample inside the cap's bounds (the bounds widened by the lever's largest amplitude); bar 4 `delta_h` 0 on wet cells and their 1-cell shore ring against E1; S-Erosion-7 D1 (owner, 2026-12-04): relief 10 km p50 within 10 % of E1's, 2 km p50 -20 % to +15 %; bar 7 (the 102 m step read of the slope spectrum, sonnet-spikes' `step_read`) at most max(1.15 x E1's, 12) per region. Set 2026-12-04.
Evaluation (visual): look-compare sheets of main, E1 and the lever at the owner's four poses (11645, 13074, 16658, 23746) and slant poses at 400 m to 1 km, one lit sun for all; the lead and the owner look (the flight at 400 m to 1 km is the owner's).
Falsifier: any region fails a relief gate or bar 7 or bar 4; or the sheets show straight ledges and lines (as round 2 of S-Erosion-6's E1) or the 102 m lattice again; or roughness on floors, in the water or its halo.
Code location: branch `spike/o3-roughness` (throwaway; `crates/generators/src/rough.rs`).
Finding: over E1 (93a33f608) the roughness lever at 8 m passes D1 bars 1 to 4, 6 and 7 on the four bench commits (relief 10 km p50 ratio 1.0000 / 0.9978 alpine, 1.0000 hills, piedmont, coast; bar 7 median ratio alpine 6.93 -> 4.58, hills 5.54 -> 5.54, piedmont 11.52 -> 11.75, coast 19.20 -> 19.20, gate max(1.15 x E1's, 12); 0 change on water and its ring), but it reads weakly: it moves the ground only where the slope is over 0.10 (alpine centre window p50 1.4 m, p99 3.5 m; hills 0 %, piedmont 5.9 %, coast 0 % of samples by over 0.5 m), at the owner's four poses (1.8 to 6 km up) the sheets show 8 m as a faint ripple (the pixel shares at those poses are against main and include E1's own change: 8 m 27.4 / 9.8 / 13.1 / 2.2 % against 23.0 / 8.7 / 12.3 / 2.1 % for E1, so the lever's own share there was not measured; my reading, not measured), at 300 m slant over the alpine place 8 m changes 4.6 % and 16 m 11 % and reads as fine ripple across the slope, not as gullies down it; the 16 m bars were not run.
Decision: revise: clean on every gate at 8 m but weak (hardly visible at 300 m or above) and a ripple at 16 m; parked after round 1 (the lead, 2026-12-04), not promote, E1 stays as it is.
Reopen note: a second round only on the owner's word, after the owner's flight at 400 m to 1 km says whether the texture is the missing roughness; then (1) a lower slope floor so hills, piedmont and coast are reached, (2) gully-style grooves along the contour instead of grain down the slope, (3) the 16 m bars (not run in round 1), (4) look-compare slant poses at 400 m to 1 km against E1.

## Method
- Branch `spike/o3-roughness` off `change/e3p-smoothed-read` (E1, 93a33f608), one lever on `PLANET_SPIKE_ROUGH*` (amplitude in metres, clamped 40; `_NOHARD`, `_NOCLIM`), off = E1 bit for bit (the field's keys carry the lever).
- `rough_term` (`crates/generators/src/rough.rs`) adds ridged grooves cut into the ground: three cross wavelengths (30, 60, 120 m) of the 3D position averaged over 180 m along the downhill direction of `B + L_smooth`; weighted by slope (0 under 0.10, 1 from 0.35), curvature across the slope (a quarter on ridges), lithology hardness (0 under 0.35, 1 from 0.75), climate (0.5 wet to 1.3 frost-shattered), the coast fade and the water halo's weight. The bounds widen by amplitude x 1.3.
- Bars: `crates/app/examples/e2_bars.rs` (lever on against off, one field) and `step_read.rs` (bar 7), output `bars-e2-amp8.txt`; the 16 m bars were not run. Earlier text: `e2_bars` (lever on against off, one field) and `step_read` (bar 7) on `sprints/S-Erosion-6-main/regions/{alpine,hills,piedmont,coast}`, `bars-e2-amp8.txt`.
- Looks: `cargo xtask look-compare`, one lit sun for all, pinned binary `planet_e2_f67da852d.exe`; variants E1 (lever off), 8 m, 16 m (main in the first four-pose run); poses: the owner's frames 11645, 13074, 16658, 23746 and the S-Erosion-6 E3 slant poses at 300 m (alpine, piedmont). Sheets and indexes in `lanes/digest/look-S-Erosion-7-E2/sheets/`.

## Numbers
- Bars at 8 m: `lanes/digest/look-S-Erosion-7-E2/bars-e2-amp8.txt`.
- Share of pixels over 8 counts against the first variant (look-compare index): owner poses 11645: E1 23.0 % (against main), 8 m 27.4 %, 16 m 33.7 %; 13074: 8.7, 9.8, 12.4; 16658: 12.3, 13.1, 15.4; 23746: 2.1, 2.2, 2.9; slant alpine (against E1) 8 m 4.6 %, 16 m 11.1 %; slant piedmont 0.28 %, 0.62 %.

## What it shows (my reading, not measured)
- No straight ledges, no lattice, nothing on water, its shore or the halo; at 8 m next to nothing visible at 300 m or above; at 16 m a fine ripple on lit alpine hillsides that reads as texture, not as gullies.
- E1's own terrace rows along the gullies (frame 16658) are unchanged by the lever.
- The slope weight leaves the hills, piedmont and coast untouched by design; the missing roughness the owner named may need to be there too.

## Visuals
Sheets (each variant in order, then the diff against the first); the full-size sheets are in `lanes/digest/look-S-Erosion-7-E2/sheets/`.

![Slant alpine, 300 m up, 0.75 m/px, the E1 read (lever off), 8 m and 16 m grooves and their diffs against E1; the same lit sun (azimuth 315, 10 degrees up); 8 m is nearly the same as E1, 16 m adds a fine ripple on the lit hillside](images/slant-alpine-e1-8m-16m.jpg)

![The owner's frame 11645 (1.8 km up, 2.7 m/px): main, E1, 8 m, 16 m and their diffs against main; the lever's changes are faint ripples on the shaded slopes, the large relief and the lake are the same](images/frame-11645-main-e1-8m-16m.jpg)

![The owner's frame 16658 (3.7 km up, 6.35 m/px): main, E1, 8 m, 16 m and diffs; E1's rib rows along the gully are unchanged by the lever](images/frame-16658-main-e1-8m-16m.jpg)
