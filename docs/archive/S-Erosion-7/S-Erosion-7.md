# S-Erosion-7: e3p on main, sound bowls, no belt repeat, clean lake shores
Status: closed (owner, 2026-12-05)
Opened: 2026-12-04   Closes by: 2026-12-11   Owner look: 2026-12-10   R&D lane: explorer
Objective: main reads `L` without 102 m steps (e3p) plus one bounded roughness pass, bowls and rims are sound at their source, the 300 km look less uniform, and lake shores have no node sawtooth; then only O8 is left.
Out of scope:
- O8 (store schema, edit model, 12 GB bake, 20-minute flight, the `--rivers` switch removal); rivers;
- a K7 re-carve for O3; a learned read (S-Erosion-6 E2 parked).
## Exit items (at most 5)
| # | Item | Mode | Done when | Gate | Park | Lane | State | Result |
|---|---|---|---|---|---|---|---|---|
| E1 | [landform-erosion O3] e3p's smoothed read to main | X | an OpenSpec change: the 4-cell B-spline read of `L` with the pin kept, its margin in GEN-203's tight paths, the per-tile water halo (with #1818's live flood); e3p's 6 m creases stay off main (E2 replaces them) | func: S-Erosion-6 D1 bars 1-4, 6 on main; look: replay of the owner's e3p poses | lane-days 3 -> carried | explorer | done 2026-12-05 | #1822 |
| E2 | [landform-erosion O3] One bounded roughness pass | P | on a spike over E1: 30-180 m roughness on steep hard ground from lithology, climate and `B + L_smooth` steering, 0 on floors and water | func: D1; look: flight at 400 m-1 km | rounds 1 -> park, keep E1 | explorer | parked E2-record.md | - |
| E3 | Lake shores: water over masked ground | X | water is drawn over all masked ground below the lake level (frame-25415), REND-071; the 600-700 m wedges attributed | func: a tier-C test of water over deep masked ground near a shore (TEST-188); look: replay of frame-25415 | lane-days 2 -> carried | crusader | done 2026-12-05 | #1826; look ok (owner) |
| E4 | [landform-erosion O6] Bowls and rims | X | day 1: attribute TEST-183's rim cells under the level (K5's fill and breach, K7's carve after `lakes_from_hydro`, the H1 -> L resampling); then the fix at that stage: no flat dry bowl, no sub-level rim notch, no inland `z <= 0` sea; one bench re-bake | num: TEST-183 rims under the level 0 or listed, 10 km relief within 5 % of main; look: flight | lane-days 3 -> carried | spikes | done 2026-12-05 | #1823, #1832 |
| E5 | [landform-erosion O4] 300 km belt variance | P | on a spike, apart from E4's re-bake: a strictly additive range spine (no scaling down of detail under 25 km) that makes the mountains less uniform seen from 300 km up | func: D2; look: `sheet-top300`, `flank7`, a 15-40 km oblique, flight | round 2 last; no clear win or the rest closes first -> park, keep today's | spikes | parked E5-record.md | - |
## Decisions (at most 3 open)
| # | Decision | Lead's recommendation | Default | By | State |
|---|---|---|---|---|---|
| D1 | E2's bars | S-Erosion-6 D1's sanity bars; relief 10 km within 10 %, 2 km -20 % to +15 % of main; bar 7 <= max(1.15 x E1's, 12) | pauses E2 | 2026-12-05 | decided 2026-12-04 (owner) |
| D2 | E5's bars | look only: `sheet-top300` and `flank7`; detail under 25 km within 10 %; closed basins on M1 <= main, p95 depth <= 600 m; reported only: M1 5 km CV, M1 25 km block-mean elevation std | pauses E5 | 2026-12-06 | decided 2026-12-04 (owner, restated) |
## Changes
- 2026-12-04 | Status | draft -> active; D1, D2 decided as drafted | owner
- 2026-12-04 | E3 Item, Done when | mask finer than the node grid -> the tint band; wedges attributed (the mask premise was false) | owner
- 2026-12-04 | E3 Item, Done when, Gate | the tint band -> water over masked ground (the tint premise was false too) | owner
- 2026-12-04 | E5 Done when, Gate; D2 | 300 km repetition read -> look only, two reported reads (300 km was the view's altitude, not a period) | owner
- 2026-12-05 | E5 Gate, Park | + oblique look; round 2 last, filler, parks on no clear win | owner
- 2026-12-05 | E4 Result | look ok without a re-flight; `z <= 0` inland: count at close (`inland-z0.md`), dry cells to S-Erosion-8 E4 | owner, lead
## Close
- report: docs/milestones/S-Erosion-7-report.md; signed off: owner, 2026-12-05
