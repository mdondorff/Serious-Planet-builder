# S-GroundTex-8 E3 record: natural local relief (SPIKE-166, parked)
Row: E3 [landform-erosion O8], mode P, lanes explorer (attribution), lead (opus subagents, variants)
Final state: parked 2026-12-17 (lead). Port to the next sprint per ADR 0144 (proposed), on the owner's decisions D1-D8 of 2026-12-17 (`lanes/digest/review/2026-12-17-e3-port-questions.md`)
Package: `spikes/local-relief/results/results.md` (rounds 1 and 2; #2058, #2061); attribution #2056; code `spike/local-relief` 5dbcc5e5c (never merged)

## Criteria (set at S-GroundTex-8 open, 2026-12-16; Done when changed 2026-12-17, `## Changes`)
| Criterion | Class | Value and date set | Result | Verdict |
|---|---|---|---|---|
| Wormy relief traced to its stage | func | 3 owner frames, 2026-12-16 | crease band GEN-109, octaves 7-11, on f35510 and f47911; f58210 has no F9 path | pass (2 of 3 frames) |
| Look: worms gone, rock and meadow natural, no grid form | look | owner sheet 1.8/30/300 m, 2026-12-16 | worms gone in both methods; no canon finding on r1 and r2 sheets; owner decisions D1-D8 taken on the sheets (2026-12-17); D3: both methods, stamps for rock, noise for meadow | decisions taken; the look verdict on the ported stage |
| Frame time unchanged | num | 2026-12-16 | vertex heights only, no new pass | not measured (by construction) |
| Tile generation | num | <= +25 %, 2026-12-16 | quiet run 2026-12-17, unpinned and band-limited: stamps -4 % / +8 %, noise +5 % / +19 % (1T / 20T); levels 14-17 alone +12 % and +26 %; the local pin +16-28 %; no band limit +45-68 % | pass only with D1 a and D2 c (owner, 2026-12-17) |
| Flight streaming lag no worse | num | 2026-12-16 | not measured; slower without the band limit (prototype editor) | open, port gate |
| GPU twin | func | <= 1 mm, 2026-12-16 | 0.11 mm WARP, 0.075 mm RTX (round-1 functions); round-2 weights not in the twin | pass for the functions built |
| No cut under a lake level | func | 0, 2026-12-16 | 0 cuts in r1 and r2 (unguarded 105-192) | pass; bowl lift not measured (port gate) |

## What stays on the branch
- Recipes (`recipes-r2.txt`), the probe `relief_probe` (crops, grid, guard, timing, cost, watch), stamp exemplar generation, the twin and its oracle.
- Not to port: the thread-local band limit, recipes from environment variables, the local pin (ADR 0144 point 5).

## Owner flight
- Spike binary, both methods, 2026-12-17 evening (owner); frames and the lead's readings in `lanes/digest/sprints/S-GroundTex-8/flight-2026-12-17/notes.md`.
- Owner: a direction worth taking: variety one can shape, the missing roughness, strong local variety at 1-2 km. Stamps: harsh, repetitive contrast in places, an unnatural rock-meadow mix, 10+ m borderline cliff (about 8 m acceptable). Noise: smoother, more natural blends, less contrast. Both: relief under 100 m too calm.
- Faults for the port: knife-thin fins and faint straight lines in both methods (hypothesis: the slope driver read from the layer's C0 plain read switches relief in straight strips); dimples at the layer centres (the local pin, removed by D2 = c); tiles held back as too steep to morph (ADR 0074), so a slope limit per recipe; rock flecks on relief flanks (N2, material side).
