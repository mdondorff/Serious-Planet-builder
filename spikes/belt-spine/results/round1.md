# S-Erosion-7 E5 round 1: an additive range spine (spikes lane, 2026-12-05; D2 = look only, owner 2026-12-04)
Branch `spike/belt-spine` (HEAD = my spike commit f95513bbf plus the merge of main 554944c1c). Order: lead 2026-12-04 18:22. Nothing here is for main; no variant is named better.

## Mechanism
- `e0 += SPINE_M * core * massif(d)` in `ClassSource::eval` (`crates/generators/src/classes.rs`): `core` is the belt membership (so the term lives only in the belts), `massif` a field in [0, 1] of three octaves from 200 km down to 50 km (frequencies 32, 64, 128), shaped by smoothstep(0.35, 0.75) so that massifs stand beside lower ranges. Strictly additive: the class decision reads `e_smooth`, which is unchanged, so the class weights, k and the band's amplitude (the detail under 25 km) are main's.
- Switch `PLANET_SPIKE_SPINE_M` (metres; 0 = off = main's bits); part of the lattice key and of the region identity (a commit baked with another value reads `stale`).
- Variants: 1200 m and 2400 m (both round 1; the amplitude is the one parameter).

## Reads (S0 of the window: the base plus the regional solve, as S-Erosion-1's E2; `bl_dump --no-k7`, `measure_e5.py`; M1 is seed 15, R1h seed 14, the counted box of each dump)
| Read | M1 main | M1 1200 | M1 2400 | R1h main | R1h 1200 | R1h 2400 |
|---|---|---|---|---|---|---|
| closed basins, share of land | 23.97 % | 22.31 % | 20.13 % | 6.51 % | 6.96 % | 7.28 % |
| closed basin depth p95 | 499 m | 476 m | 470 m | 157 m | 153 m | 166 m |
| 2 km relief p50 / p95 | 735 / 1593 | 735 / 1582 | 745 / 1590 | 107 / 564 | 108 / 571 | 109 / 574 |
| 5 km relief p50 / p95 | 1566 / 2557 | 1566 / 2550 | 1577 / 2573 | 242 / 964 | 246 / 980 | 248 / 991 |
| 10 km relief p50 / p95 | 2399 / 3046 | 2397 / 3037 | 2412 / 3100 | 432 / 1280 | 440 / 1303 | 442 / 1321 |
| 5 km relief CV (reported) | 0.136 | 0.136 | 0.143 | 0.880 | 0.886 | 0.893 |
| 25 km block-mean elevation std (reported) | 777 m | 755 m | 820 m | 293 m | 318 m | 348 m |

## The bars (safety; D2)
- Detail under 25 km within 10 % of main: the largest change of the 2, 5 and 10 km relief p50 and p95 over both windows is +3.2 % (R1h 10 km p95 at 2400 m); 1200 m +1.8 %. Pass for both.
- M1 closed basins at most main's, p95 depth at most 600 m: 22.31 % and 476 m (1200 m), 20.13 % and 470 m (2400 m) against 23.97 % and 499 m. Pass for both.
- Reported, no bar: the 5 km CV does not move (0.136 -> 0.136 / 0.143); the 25 km block-mean elevation std moves -3 % / +6 % on M1 and +9 % / +19 % on R1h. The owner's reasoning (an additive 50-200 km spine moves the 5 km relief by about 5 %, so a CV bar of 0.30 could only be met by scaling detail down) holds in these numbers.

## The look (main | 1200 m | 2400 m | diff of each against main; the same binary and the same pose files as S-Erosion-1's E3 compare, the alpine commit of each variant baked with main 554944c1c's code)
`lanes/digest/look-S-Erosion-7-E5/sheet-top300-main-1200-2400.png` (nadir, 300 km above -37.343, -162.421) and `sheet-flank7-main-1200-2400.png` (the owner's frame-24270 spot). My readings, not measured:
- top300: the alpine box (the sharp ridge pattern in the middle) reads the same in all three: its ridges, valleys and lakes sit where main's do. The differences (20.5 % of the pixels over 8 counts at 1200 m, 34.1 % at 2400 m) are broad tonal shifts: the darker upper-right and left of the box, the brighter lower-right, which is the coarse surround where the parked grey and white straight-edged colour blocks stand (not counted for or against a variant). At 2400 m the shift is wider and the belt around the box is visibly lighter; I read no new ridge line or massif outline in the box itself at either amplitude.
- flank7: the flank, its ribbed streams and its ridges are main's shapes in both variants; the two spine variants are slightly higher at the pose (the eye stays at the same height above each variant's own ground) and the lake at the upper right of main is not in either variant (the spine lifts the ground at that basin; not diagnosed).
- Whether round 1 still reads too uniform from 300 km is for the lead and the owner; round 2 (the spine plus a gentle upward / basin relief contrast) only if it does. Not started.

## Files
`spikes/belt-spine/results/raw/{measure_e5.py, m1-r1h-round1-s1200.txt}` (the 2400 m reads: `raw/m1-r1h-s2400.txt`; the look-compare numbers: `raw/look-index-top300.md`, `raw/look-index-flank7.md`), `tmp/s7-e5/` (dumps `main`, `s1200`, `s2400` of M1 and R1h; alpine bakes `r1-main`, `r1-s1200`, `r1-s2400`), `lanes/digest/look-S-Erosion-7-E5/` (sheets and their `index-*.md`).
