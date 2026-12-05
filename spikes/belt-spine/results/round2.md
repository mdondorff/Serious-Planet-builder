# S-Erosion-7 E5 round 2 (the final round): the massif spine plus a gentle basin lowering (spikes lane, 2026-12-05)
The owner's word of 2026-12-05 via the lead: round 2 now, strictly as parallel filler (the heavy lock yielded to the critical path: each of my steps started only on an empty queue); the final round: park E5 and keep main if it is not a clear visual win. Branch `spike/belt-spine` (switches committed, 3cad4c6c0). No variant is named better.

## Mechanism (round 1 plus one term)
- `e0 += core * (3000 m * smoothstep(0.45, 0.80, field) - 500 m * (1 - smoothstep(0.30, 0.55, field)))`, `field` the 200-50 km massif field of round 1 (`PLANET_SPIKE_SPINE_M=3000`, `_LO=0.45`, `_HI=0.80`, `_DN=500`, `_DN_LO=0.30`, `_DN_HI=0.55`): taller, sharper massifs where the field is high, a gentle lowering of the belt's base where it is low (calmer lower passes and basins), both weighted by the belt membership `core`. The class decision reads `e_smooth` (unchanged): the band's amplitude, hence the detail under 25 km, is main's.
- The 500 m term is additive too (a large-scale base term, no scaling of detail).

## Reads (S0 of the window, as round 1: `bl_dump --no-k7`, `raw/measure_e5.py`)
| Read | M1 main | M1 r1 1200 | M1 r1 2400 | M1 round 2 | R1h main | R1h r1 1200 | R1h r1 2400 | R1h round 2 |
|---|---|---|---|---|---|---|---|---|
| closed basins, share of land | 23.97 % | 22.31 % | 20.13 % | 18.83 % | 6.51 % | 6.96 % | 7.28 % | 7.14 % |
| closed basin depth p95 | 499 m | 476 m | 470 m | 471 m | 157 m | 153 m | 166 m | 168 m |
| 2 km relief p50 / p95 | 735 / 1593 | 735 / 1582 | 745 / 1590 | 753 / 1599 | 107 / 564 | 108 / 571 | 109 / 574 | 109 / 574 |
| 5 km relief p50 / p95 | 1566 / 2557 | 1566 / 2550 | 1577 / 2573 | 1593 / 2589 | 242 / 964 | 246 / 980 | 248 / 991 | 249 / 985 |
| 10 km relief p50 / p95 | 2399 / 3046 | 2397 / 3037 | 2412 / 3100 | 2430 / 3147 | 432 / 1280 | 440 / 1303 | 442 / 1321 | 444 / 1308 |
| 5 km relief CV (reported) | 0.136 | 0.136 | 0.143 | 0.143 | 0.880 | 0.886 | 0.893 | 0.889 |
| 25 km block-mean elevation std (reported) | 777 m | 755 m | 820 m | 888 m | 293 m | 318 m | 348 m | 350 m |
- Safety bars: detail under 25 km within 10 % of main: the largest change of round 2 is +3.3 % (M1 10 km p95); M1 closed basins 18.83 % against main's 23.97 %, p95 depth 471 m against 499 m (bar 600 m). Pass.
- Reported only: the 5 km CV 0.143 (main 0.136); the 25 km block-mean elevation std +14 % on M1, +19 % on R1h.

## The look (main | round 2 | diff; alpine commits baked by the same build, main 554944c1c's code plus the switches; RTX, 2560 x 1440)
`images/round2-top300.jpg`, `round2-flank7.jpg`, `round2-oblique30.jpg` (30 km up, 30 degrees below the horizon, from 52 km south-west of the alpine centre, heading 45) and `round2-horizon15.jpg` (15 km up, 8 degrees below the horizon, 80 km back, heading 45). Pixels over 8 counts against main: 31.5 % (top300), 37.8 % (flank7), 29.0 % (oblique30), 15.4 % (horizon15). My readings, not measured; the grey and white straight-edged blocks of the coarse surround are the parked colour blocks and not counted:
- top300: the alpine box reads as main's. The visible change is the lower-right quarter of the frame, which is lighter and whiter in round 2 (the coarse surround, where the colour blocks also stand), and a darker upper-right and left; no new massif outline inside the box.
- flank7: the flank shapes are main's; **the lake at the upper right of main does not survive**: round 2 shows a dry, darker flat in its place (round 1 lacks it too).
- oblique30: across the belt the far ridges at the upper right carry bright, pale patches in round 2 that main does not have (taller massifs reading as pale high ground), the ridges in the middle distance are main's shapes, the basins read a little darker; **the lake in the middle of main's frame (the blue lake at the foot of the middle ridge) is gone in round 2**.
- horizon15: the far right of the horizon shows the same pale patches; the rest, the pale lake flats at the left included, reads as main's.
- Reading: round 2 does change how the far belt reads at 30 km and at the horizon (pale massifs at the far right), but at 300 km and at the flank it is a tonal shift on main's picture, and two lakes of main's near the belt are absent. I do not read it as a clear visual win over main; the call is the lead's and the owner's. If it is not one, E5 parks and main stays.

## Where the baked region is, for the owner's flight
`C:/DEV/SeriousPlanetData/tmp/s7-e5/r2-alpine/regions/alpine` (commit 74eaee52dbe9c6fb; rivers off, seed 14), with `regions.toml` beside it; open it with the spike build `Serious-Planet-Builder/.claude/worktrees/great-tu-e165e9/target/release/planet.exe editor --seed 14 --regions C:/DEV/SeriousPlanetData/tmp/s7-e5/r2-alpine/regions.toml --rivers off` with the environment `PLANET_SPIKE_SPINE_M=3000 PLANET_SPIKE_SPINE_LO=0.45 PLANET_SPIKE_SPINE_HI=0.80 PLANET_SPIKE_SPINE_DN=500` set (the switches are part of the region identity: without them the commit reads `stale`). The round 1 commits are `tmp/s7-e5/r1-s1200` and `r1-s2400`, main's `tmp/s7-e5/r1-main` (all alpine).

## Files
`raw/m1-r1h-round2.txt` (the measure output of the round 2 dumps), `raw/m1-r1h-round1-s1200.txt` and `raw/m1-r1h-s2400.txt` (main, 1200 m, 2400 m), `raw/look-index-*-round2.md` (the look-compare indexes with the pixel shares: top300, flank7, oblique30, horizon15), `images/round2-*.jpg`.
