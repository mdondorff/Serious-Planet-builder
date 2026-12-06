# S-Erosion-8 report
Sprint: S-Erosion-8 (2026-12-05 to 2026-12-06)   Signed off: owner, 2026-12-06 ("close S-Erosion-8 tonight as soon as E4 merges", taken with the approval to open S-Erosion-9)
## Exits
| # | Item | Mode | Final state | Gate result | Record |
|---|---|---|---|---|---|
| E1 | Calibrated K5 drivers (O9) | X | done 2026-12-06 | num: M1 closed basins 24.48 % (bar 25.0 %, q = 0.25), p95 533 m (600 m), rims 0; arid 133,819 against humid 278,412 m lowered (TEST-201); look: ok (owner), the hills' rib slits to S-Erosion-9 | #1865, SPIKE-153 round 2 (#1871) |
| E2 | Driver channels from the one bake path (O9) | X | done 2026-12-06 | func: TEST-197 (planes byte-equal on 1, 2, 8 threads; regional planes equal across L tilings); kind 21 3.18 GB at Earth, the fill plane +0.19 GB | #1862, #1872, ADR 0135 |
| E3 | One bake path (O9) | X | done 2026-12-06 | func: the K1-K8 audit on 0137599d2 finds no production entrypoint with a silent default (build_resident named for O8) | #1866, #1877 |
| E4 | Bowls without holes (O6) | X | done 2026-12-06 | num: holes under the level 0 on all four regions, rim cells under the level 0, straight rim-wall runs 0; look: 23074 ok, 34611 by B (owner) with two named residuals (6 spill squares, 10 coast lake pairs) | #1863, #1879 |
| E5 | E1's halo cost | M | parked | num: 14.4 -> 10.8 s, gate 7.1 s (1.5 x the plain read) unmet | E5-record.md, #1869 |
- Not an exit: SPIKE-154 (the owner's word; inland valleys graded to the sea): signed "continue", three fixes for S-Erosion-9 (#1875, #1876).
## Decisions
| # | Decision | Answered or default taken (date) | Outcome |
|---|---|---|---|
| D1 | E1's bars | answered 2026-12-05, bar moved 2026-12-06 (owner) | M1 basins <= 25.0 % with q = 0.25; p95 600 m and rims kept |
| D2 | the store's driver channels | answered 2026-12-05 (owner) | as recommended; at ADR 0135: Q, annual runoff, fill (b) |
## Process
| Measure | Target | This sprint | Previous |
|---|---|---|---|
| Rules without a check | 0 | 0 (spec-lint, plan) | 0 |
| Most open decisions at once | at most 3 | 2 (sprint file) | 2 |
| Decisions defaulted against answered | - | 0 / 2 (sprint file) | 0 / 2 |
| Defaults fired against rows paused on silence | - | 0 / 0 | 0 / 1 |
| Unprefixed owner messages that changed the file | 0 | 0 (every change came with a decision: or look: line, sprint file Changes) | 2 |
| Owner minutes per week | under 120 | unknown: not measured (two review files and one bless on 2026-12-06) | unknown |
| Looks judged by their date | all | all 2 (E1, E4) by 2026-12-06, look date 2026-12-11 | all |
| Rows run per exit against its park counter | within | within (no P rows) | within |
| Records for every closed P row | all | none closed; E5's M park record written (#1874, research-review READY) | all |
| Planned against used lane-days | - | 12 planned; about 7 used (lane outboxes, two days) | 12 / about 9 |
| Merged or run work `plan` did not see (from the third sprint on) | 0 | 2 (#1861 the xtask date bomb; #1868 the look-review skill, the owner's ask) | 1 |
## What the lead would change
- A census runs on the whole commit, never on a window round a pose (the 3 x 3 dump gave wrong lake counts twice).
- An outlet census counts every outlet, not only the sea (the "0 of 35 lakes spill" claim missed lakes spilling into a downstream basin).
- No test reads the real clock against a fixture date (#1861); prepush should not stop at a known near-limit test (tracked BUILD item).
- Keep owner questions in one file from the first one on (the noon file helped); lane messages per owner message stay capped, so batch them.
## Next sprint
`lanes/digest/sprints/S-Erosion-9-draft.md` (approved to open by the owner, 2026-12-06; D1-D3 decided).
