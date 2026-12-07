Opened: 2026-12-06
Exit: S-Erosion-9 E4 (mode P; the lead's order 2026-12-06, owner's D3)
Question: which stage of K7 makes the grid-aligned comb ribs in L's cells (the hills' flat-floor slits, piedmont lake 24's row-contoured peninsula), and does a change at that stage remove them without moving the 2 km and 5 km relief or the lake rims?
Hypothesis: the ribs are made by the grid neighbourhood of one of K7's four local stages after the burn (the incising carve's routing, thermal's 8-neighbour talus, the deposition sweep, pit spreading), not by K5's change or the base: S-Erosion-3 E1 attributed 98-100 % of the 250-660 m band to K7, and the comb runs along the grid's diagonals on the hills floor (lattice share 0.45) and along L's rows at p24 (shoreline 24 % within 8 degrees of rows against 9 % random).
Constraints: scratch code on `spike/k7-ribs` only (never merged); one heavy job at a time under `cargo xtask heavy`; rivers off, seed 14, the S-Erosion-8 E1 bench (`tmp/s7-e1/bench-q0.25b`, main 1f2a585c9 + E1) as the reference; two rounds, then park (keep today's K7); the stored L, its 0.25 m steps and the region identity stay as main's apart from the prototype's own switch.
Out of scope: K5's regional families (S-Erosion-9 E1/E2), the base read (E1), lake levels (E3), the render, the runtime read of L (GEN-188), rivers on.
Evaluation (quantitative): dom: TEST-182 lattice share at the hills slit spot at most 0.30 (main 0.451), num: 2 and 5 km relief p50/p95 within 15 % of main, rims 0 (values written into the sprint file's D3 by the lead, 2026-12-06, #1883; the bullets give the references):
- dom (D3): TEST-182's `lattice_share` (the largest share of the fine band 2.5-6.5 cells within 20 degrees of 0, 45, 90, 135, `window_reads::lattice_share`) of the 256-cell crop wholly on land centred on the hills slit spot (face 0, L cell (23600, 78800); the crop is 256 x 256 cells of the E1 bench): main reads 0.451 (E4-era bench 0.490), bar at most 0.30 (TEST-182's Comb target, the calibrated floor; real terrain's median is 0.294). A second spot (23500, 78650) reads 0.370. Piedmont: the spot read at p24 (50362, 70038) is 0.295 (angle 0, along rows; E4-era 0.262), already at the target: it is reported, the p24 gate is the look and the contour read below. The over-the-box medians of the 256-cell land crops (hills 0.294, piedmont 0.293 on the E4-era bench) must not rise above main + 0.02. Reported with it: the fine band RMS at the spots (hills 2.36 m, piedmont p24 4.31 m on E1) and p24's shoreline share within 8 degrees of L's rows (main 24 %, random 9 %; crusader's e4e commit, `look-S-Erosion-8-valley-floors/peninsula-contour.md`).
- num: the 2 km and 5 km relief p50 and p95 of the region boxes within +-15 % of main (E1 bench, land cells every 7th, k = 20 and 49 cells): hills 2 km 17.1 / 181.0 m, 5 km 35.4 / 249.3 m; piedmont 2 km 170.3 / 626.4 m, 5 km 337.5 / 1,048.8 m; rim cells under their lake's level 0 on all four regions (`lake_rims`).
- reported only: the 10 km relief (hills 64.1 / 288.8, piedmont 524.2 / 1,345.4), D1's M1 basin share and p95 depth (24.48 % / 533 m), K7's pit counts.
Evaluation (visual): `cargo xtask look-compare` of main and the candidate on the hills-oblique30 pose (the slit band, upper left), the hills-low2 pose and the piedmont p24 pose (`p24d-low-e`), 2560 x 1440, sun 10 degrees up from azimuth 315, plus a shaded top-down crop of the slit spot (256 cells) for main and the candidate; the lead and the owner look.
Falsifier: removing each K7 stage in turn (scratch switches: the incising carve, thermal, the deposition sweep, pit spreading) leaves the hills spot's lattice share above 0.40 in all four, or the stage that removes it moves the 2 km or 5 km relief outside +-15 %: then the comb is made by their interaction or by the routing on the plane the stages share, and the prototype parks.
Code location: branch `spike/k7-ribs` (worktree `.claude/worktrees/spike-k7-ribs`; throwaway scratch switches in K7 and examples of `planet-cache`); analysis scripts in `spikes/k7-ribs/results/raw/`.
Finding: only K7's incising carve makes the fine band (250-660 m: 2.36 -> 0.40 m with it off; thermal, deposit and pit spreading change nothing), and its diagonal share comes from the D8 receiver (jitter 0 reads 0.596, a full-strength jitter 0.411, an incision over all lower neighbours 0.378, both 0.372; main 0.451), but none of the K7 variants run reaches the 0.30 bar (best 0.372); the carve-OFF read suggests, but does not show, that a K7-only change cannot: with the carve OFF the slit spot still reads 0.413 on the columns and its mid band (660-1,120 m) holds 3.2 m RMS at 0.57 diagonal share: the diagonal ripples of the slit spot are in the surface K7 starts from, `B + C1(K5's change)`, so they are probably mostly K5's regional change (E2's): an inference from the carve-OFF run (the mid band of B alone is 0.22 m, of B + L with the carve off 3.2 m), not tested by a run with K5's change switched off, which is the next candidate's test.
Decision: reject (park; keep today's K7): two rounds, best 0.372 against the bar 0.30; the spikes lane proposes it (the lead signed, 2026-12-07). The next candidate belongs to K5's regional families (E2) and then the carve's receiver (a receiver-free or rotated-routing incision), measured again at the same spot.

# SPIKE-155: K7's grid-aligned comb ribs (spikes lane, S-Erosion-9 E4)

Status: closed 2026-12-07 as a park record (the lead signed). The pre-reads of 2026-12-06 (before any round) come first, then the rounds.

## Pre-read 1: TEST-182's rib share does not see the ribs on the benches
- The whole-bench read (256-cell crops wholly on land, fine band 2.5 to 6.5 cells; scripts in `raw/`): hills lattice share p10/p50/p90 0.249 / 0.294 / 0.387, share along L's rows (x) 0.199, along y 0.191; piedmont 0.251 / 0.293 / 0.403, rows 0.180, y 0.201. Main is already under TEST-182's 0.30 target at the median and at isotropic (0.222) on the axes; the same on L alone.
- The row anisotropy of the second differences (E_y / E_x, land cells) is 0.99 on hills and 1.06 on piedmont: no bench-wide row structure.
- So a bar set at 0.30 on the bench-wide read passes on main without any change; the ribs are local (flat floors and canyon walls), and the gate reads them at their spots (the hills slit spot lattice share 0.451, 45 degrees; p24 0.295 along rows).

## Pre-read 2: where the hills slits are
- hills-oblique30 (E1 sheet): the slit band in the upper left back-projects to face 0 cells (23,370 to 23,740, 78,560 to 79,100), tile (30.4 to 30.9, 102.3 to 103.0): the north-east corner of the hills region box (80 to 240 L cells from its east edge, 0 to 540 from its north edge), 91 to 130 km from the camera. Slit spot for the gate: (23600, 78800).
- The E1 bench dump there (`tmp/s7-e1/ribs/hills-e1`): flat floor at the lake level 190.98 m, diagonal ripple texture in the shaded relief along both grid diagonals; lattice share 0.451 (45 degrees), fine band 2.36 m.

## Round 1: stage ablation at the slit tile (tile 30, 102 of the hills region, E1 bench, rivers off)
Scratch switches on `spike/k7-ribs` (`PLANET_SPIKE_K7_OFF`, `PLANET_SPIKE_TILES`; bake of the one tile, about 1.5 min; the dump at the slit spot read by `raw/spot_read.py`). The baseline reproduces the E1 bench's spot exactly (0.451, 2.36 m).
| Variant | Lattice share (the 45 degree share) | Fine band RMS (m) | L difference to main over the spot's 256-cell crop p50 / p95 / max (m) |
|---|---|---|---|
| main | 0.451 (0.451) | 2.36 | - |
| incising carve OFF | 0.413 (0.100; columns 0.413) | 0.40 | 2.75 / 30.25 / 106.75 |
| thermal OFF | 0.451 | 2.36 | 0 / 0 / 10.5 |
| deposition sweep OFF | 0.460 | 2.40 | 0 / 0.25 / 14.0 |
| pit spreading OFF | 0.451 | 2.36 | 0 / 0 / 0 |
| candidate 1: the carve's incision goes to all lower neighbours (Freeman weights), D8 receiver kept for order and clamp (`PLANET_SPIKE_MFDINC`) | 0.378 (0.378) | 2.04 | 0.5 / 5.75 / 34 |

The falsifier (all four stages off leave the share above 0.40) is met by the letter (0.413, 0.451, 0.460, 0.451: the share stays above 0.40 whichever stage is off); the carve is nonetheless the only stage that changes the fine band (2.36 -> 0.40 m), and the park follows either way. Candidate 1 is a first form of an incision that does not depend on one receiver; it moves the share by 0.07.

## Round 2: diagnostics and the second candidate (same tile)
| Variant | Lattice share (45 degrees) | Fine band RMS (m) |
|---|---|---|
| D8 receiver jitter 0 (`PLANET_SPIKE_JITTER`) | 0.596 (0.596) | 1.73 |
| jitter 1.0 (main 0.5) | 0.411 (0.411) | 2.45 |
| no breach before the re-route (`PLANET_SPIKE_NOBREACH`) | 0.481 (0.481) | 1.93 |
| re-route every step (`PLANET_SPIKE_REROUTE=1`, main every 5) | 0.551 (0.551) | 2.63 |
| candidate 2: candidate 1 with jitter 1.0 | 0.372 (0.372) | 2.10 |

The diagonal comb is the D8 receiver's bias: the less of it the lower the share (pure D8 worst, a stronger jitter or the MFD incision better), and re-routing every step sharpens it. No variant reaches 0.30; the best is 0.372.

## Why it cannot reach the bar at this spot (band by band, 256-cell crop)
| Variant | fine 2.5-6.5: RMS, 45 degree share | mid 6.5-11 cells (660-1,120 m) | coarse 11-30 |
|---|---|---|---|
| main | 2.36 m, 0.45 | 4.75 m, 0.53 | 19.78 m, 0.11 |
| carve OFF | 0.40 m, 0.10 | 3.20 m, 0.57 | 17.20 m, 0.07 |
| candidate 2 | 2.10 m, 0.37 | 4.62 m, 0.50 | 20.74 m, 0.10 |

- With the carve off the picture still shows the diagonal ripples at the slit spot (images): they are in the surface K7 starts from, `B + C1(K5's change)`: the mid band's 3.2 m at a 0.57 diagonal share is probably K5's regional family (the 814 m grid; not tested: no run switched K5's change off, and thermal, deposit and pit spreading were still on in the carve-OFF run); the carve adds the fine band and about 1.5 m to the mid band.
- TEST-182's share is a share of the band's power, not an amplitude: with the carve off the fine band is 0.40 m and its share still reads 0.413 (columns), so the bar of 0.30 on the share was not reached by the K7 variants run, and a projection (not run) is that no K7-only change reaches it at this spot even at a sixth of main's amplitude. The comb the owner sees is probably a K5 + K7 composite.
- Not run (the dom gate failed first): the 2 and 5 km relief and rims on the full regions, the look sheets. Candidate 1's L differs from main by p50 0.5 m, p95 5.75 m, max 34 m over the spot's 256-cell crop.

## Park record
Keep today's K7. Candidates to carry: (1) K5's regional change at the slit spot (S-Erosion-9 E2's taper and the 814 m families), then re-read the spot; (2) a receiver-free incision in K7's carve (candidate 1 is a first form; its reduction of 0.07 is real but small); (3) the metric: a bar on the fine band's amplitude (RMS at the spot) as well as its share, since the share alone punishes a weak band. Scratch code on `spike/k7-ribs` (f52badf74), never merged.

## Visuals
![The slit spot (256 cells, L cell (23600, 78800), E1 bench): shaded B + L, sun from the north-west; main, the carve off, candidate 1, candidate 2, D8 jitter 0, re-route every step](images/slit-spot-rounds.jpg)
- The six variants at the hills slit spot, shaded B + L (CPU read of the dumps, not a render): the diagonal ripples are in every variant, also with the incising carve off (top middle).
