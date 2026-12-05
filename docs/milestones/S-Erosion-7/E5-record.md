# S-Erosion-7 E5: record (2 rounds, parked 2026-12-05)
Mode P at its round limit (rounds 2 -> park, keep main). Nothing is promoted; main's belts stay. Research: SPIKE-151, `spikes/belt-spine/results/` (`results.md`, `round1.md`, `round2.md`, sheets), code on `spike/belt-spine` (head `3cad4c6c0`).
Lever (both rounds additive on the belts' base `e0`; the class decision, hence the band and the detail under 25 km, are main's): round 1 `+ core * M * massif(d)`, a 200-50 km field, M = 1200 and 2400 m; round 2 M = 3000 m with sharper edges (0.45-0.80) and a gentle `- 500 m` where the field is low. Switches `PLANET_SPIKE_SPINE_*`, part of the region identity.

| Criterion | Class | Value (D2, set 2026-12-04) | Round 1 (1200 / 2400 m) | Round 2 | Verdict |
|---|---|---|---|---|---|
| detail under 25 km | num | 2, 5, 10 km relief p50 and p95 within 10 % of main (M1, R1h) | +1.8 % / +3.2 % at most | +3.3 % at most | pass |
| M1 closed basins | num | <= main 23.97 % | 22.31 % / 20.13 % | 18.83 % | pass |
| M1 basin depth p95 | num | <= 600 m (main 499 m) | 476 / 470 m | 471 m | pass |
| M1 5 km relief CV | reported | main 0.136 | 0.136 / 0.143 | 0.143 | - |
| 25 km block-mean elevation std | reported | main M1 777 m, R1h 293 m | 755 / 820 m, 318 / 348 m | 888 m, 350 m | - |
| look | look | `sheet-top300`, `flank7`, a 15-40 km oblique, the owner's flight | the alpine box reads as main's at 300 km; flank7's upper-right lake absent | same; the oblique lake absent too; pale far massifs | owner: not a clear win |

- Owner's look (the words are in `docs/log.d/2026-12-05-e5-park.md`), 2026-12-05, first flight: round 2 has "the features I'm looking for: more 'feathery detail' at a place that looks reasonable to have that; main shows bland against that" (the windows' overlays both read `main`: which window had which switches was not certain). After more flying: "It might be 'noise' in the visuals. There are other spots where main is more appealing. As that is the case, I think it might be quite similar of Round 2 vs. main."
- Why park: the owner's guardrail (round 2 is the last and parks unless it is a clear visual win) is not met; the statistics, the sheets and the flight show no clear gain, and in both rounds a lake of main's near the belt is absent (not diagnosed). The same-pose renders of the owner's frames 27738 / 27371 and the K7 detail read (does round 2 shift the stream network at a place) were cancelled with the park.
- The 300 km repetition read (the epic's O4 premise) was a misreading of the owner's 300 km (the view's altitude, not a period): calibrated null on main (`results.md`).

## What stays on the spike branch
- `spike/belt-spine`: the spine switches in `classes.rs`, `bl_dump --no-k7`, `belt_repeat`, `frame_map`, `cell_axes`; nothing is ported. The results, six sheets and the register rows are on main (#1834, #1844, this PR).
- Baked alpine commits (main, round 1 at 1200 and 2400 m, round 2) in `tmp/s7-e5/` until the sprint closes; sheets in `lanes/digest/look-S-Erosion-7-E5/`.

## Reopen note
- Only on the owner's word, if a later flight finds the far-belt variance missing again at a place where main's bland ground matters.
- Then: a spine that keeps the lakes (gate it off the lake basins), the same-pose renders and the K7 detail read of the cancelled step, a flight with labelled windows (`PLANET_LABEL`).
- A port is an OpenSpec change (IDs from the lead): CON-14 (`f64`, `libm`), the switches' keys in the class inputs, a bench re-bake.
