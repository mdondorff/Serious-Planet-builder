# S-Erosion-7 report
Sprint: S-Erosion-7 (2026-12-04 to 2026-12-05)   Signed off: owner, 2026-12-05
## Exits
| # | Item | Mode | Final state | Gate result | Record |
|---|---|---|---|---|---|
| E1 | e3p's smoothed read to main (O3) | X | done 2026-12-05 | func: D1 bars 1-4, 6 pass (bar 4: 0 differing on water and ring; bar 6 0.9955-0.9973); look: the owner's replay ok, the 11645 spot fixed by #1853 | #1822, #1842, #1851, #1853 |
| E2 | one bounded roughness pass (O3) | P | parked | func: D1's bars pass at 8 m, weak (16 m reads as ripple); look not run | E2-record.md, SPIKE-150 |
| E3 | lake shores: water over masked ground | X | done 2026-12-05 | func: TEST-188; look: frame-25415 replay ok | #1826, ADR 0134 |
| E4 | bowls and rims (O6) | X | done 2026-12-05 | num: rim cells under the level 977 -> 0, 10 km relief within 1.6 %; look: ok without a re-flight (frame-1675 and #1843 stills, rim counts); inland `z <= 0`: see Changes | #1823, #1832, SPIKE-152 |
| E5 | 300 km belt variance (O4) | P | parked | look: round 2 flown, not a clear win; safety bars pass | E5-record.md, SPIKE-151 |
- Not an exit, fixed under E4's flight: the #1818 shore regression (#1843, the owner's /bless of `water_class_lake_mask_stripes`).
- Not an exit, the owner's word: SPIKE-153 (K5 drivers: free in RAM and time; M1's basin bars fail): signed "continue with a calibration", S-Erosion-8 E1.
## Decisions
| # | Decision | Answered or default taken (date) | Outcome |
|---|---|---|---|
| D1 | E2's bars | answered 2026-12-04 (owner) | as drafted |
| D2 | E5's bars | answered 2026-12-04, restated the same day (owner) | look only, two reported reads (the 300 km read was a view altitude, not a period) |
## Process
| Measure | Target | This sprint | Previous |
|---|---|---|---|
| Rules without a check | 0 | 0 (spec-lint, BUILD-076) | 0 |
| Most open decisions at once | at most 3 | 2 (sprint file) | 3 |
| Decisions defaulted against answered | - | 0 / 2 (sprint file) | 0 / 3 |
| Defaults fired against rows paused on silence | - | 0 / 1 (E5 paused on D2's restatement, 2026-12-04) | 0 / 0 |
| Unprefixed owner messages that changed the file | 0 | 2 (E5's round-2 guardrails, E3's look; both recorded in the owner's words) | unknown: not counted |
| Owner minutes per week | under 120 | unknown: not measured (two flights and the regression review on 2026-12-04 and 05) | unknown |
| Looks judged by their date | all | all 4 (E1, E3, E4, E5) by 2026-12-05, look date 2026-12-10 | all |
| Rows run per exit against its park counter | within | within: E2 1 of 1 round, E5 2 of 2 rounds | within |
| Records for every closed P row | all | 2 of 2 (E2, E5) | all |
| Planned against used lane-days | - | 12 planned (3+3+2+3 lane-days, 1+2 rounds); about 9 used (lane outboxes) | unknown |
| Merged or run work `plan` did not see (from the third sprint on) | 0 | 1 (SPIKE-153, the owner's word; no exit) | 0 |
## What the lead would change
- Build flight binaries only from a clean main checkout (a spike-branch build carried a `main` file name, 2026-12-04).
- Compare every fix candidate against the owner's last good build at the same pose before any PR (the #1818 fix took three candidates without a reference panel).
- A ready-to-stable streaming measure at a fixed pose on every PR that changes tile building (#1822 merged with a permanent stall; found in the owner's flight).
- A spike's register row and docs PR at its open, not at its close (SPIKE-150 to 152 reached main only after the owner asked).
## Next sprint
`lanes/digest/sprints/S-Erosion-8-draft.md` (carried as drafted with the owner's guardrails and D1, D2 answered, 2026-12-05).
