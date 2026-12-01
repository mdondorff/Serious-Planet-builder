# S-Erosion-3 report
Sprint: S-Erosion-3 (2026-11-30 to 2026-12-01)   Signed off: owner, 2026-12-01 (`decision: E3 park; r4e leads the next O2 round`, with the close and S-Erosion-4's plan, in chat)
## Exits
| # | Item | Mode | Final state | Gate result | Record |
|---|---|---|---|---|---|
| E1 | Stage attribution at spot 3555 | R | done 2026-12-01 | Decision `continue`: the comb ribs are K7's (98-100 % of the fine band's change), K5 owns the 814 m ribs, terraces and risers | #1776 |
| E2 | X8 convex calibrated | M | done 2026-12-01 | TEST-179 passes; band up to 0.30 | #1775 |
| E3 | K5 round from r3b (SPIKE-146) | P | parked E3-record.md | 2 rounds; r4e passes all but X8 on R1h (0.126) and the basin depth p95 (722 m) | `S-Erosion-3/E3-record.md` |
| E4 | Promote E3's pick | X | parked E3-record.md | not run (owner, 2026-12-01) | - |
| E5 | F9 bundles record the sun | X | done 2026-12-01 | TEST-180 passes | #1777 |
- Named limits: E2's band could not separate the rows that start from r3b (r3b already read inside it); the basin-depth p95 was mis-specified (it rose when shallow basins were removed); both are corrected in S-Erosion-4's gates with values from main.

## Decisions
| # | Decision | Answered or default taken (date) | Outcome |
|---|---|---|---|
| D1 | E3's bars and the lake bar | answered (owner, 2026-11-30, at the open) | the lake bar held (r4e 53 / 32 / 59 / 53) |
| D2 | Promote E3's pick | answered (owner, 2026-12-01): keep-off, E3 parked | today's base stays |
- Lane DECs answered by the lead: spikes-5 (delete the 6 GB scratch dumps at the order's close).

## Process
| Measure | Target | This sprint | Previous |
|---|---|---|---|
| Rules without a check | 0 | 8 of 18 routing rules are judgement only | 8 of 18 |
| Most open decisions at once | at most 3 | 1 (`plan`) | 2 |
| Decisions defaulted against answered | - | 0 against 2 | 0 against 2 |
| Defaults fired against rows paused on silence | - | 0 against 0 | 1 against 0 |
| Unprefixed owner messages that changed the file | 0 | 0 | 0 |
| Owner minutes per week | under 120 | unknown: not timed; two reviews read, two decisions | unknown |
| Looks judged by their date | all | 1 of 1 (E3, three days early) | 1 of 1 |
| Rows run per exit against its park counter | within | E3: 2 rounds against 2; E1 half a lane-day; E2, E5 within | within |
| Records for every closed P row | all | 1 of 1 (E3) | 1 of 1 |
| Planned against used lane-days | - | planned about 5; used about 2 overnight | 5 against 3 |
| Merged or run work `plan` did not see | 0 | 0 | 0 |
- PRs merged in the sprint: 7 (2 code, 5 docs and research), 0 reverted.
- Sources: the sprint file, `cargo xtask plan`, the lanes' outboxes, `gh pr list`, the three E3 reviews.

## What the lead would change
1. Check a proposed next row against every gate's slope, not only the failing one: the lead's kappa 0.16 line would have traded R1h's X8 for F1's relief (Fable, Carbon).
2. Validate a gate statistic before it gates: the conditioned basin p95 ordered the rows the wrong way since S-Erosion-2. New num and dom bars get a check that removing a defect cannot worsen them.
3. Gate where the defect is strongest: the lowland windows (R3a, R3b, F1) carried the most lattice and had no gate and no sheet.
4. Follow the park cell: E3 stood at look-pending after its last round; it is parked when the counter runs out, the look decides only a promotion.
5. Two independent reviews (one with project context, one fresh) caught different errors; keep that for every P row's park or promote.

## Next sprint
`docs/milestones/S-Erosion-4.md` (opened on the owner's word, 2026-12-01): O2 from r4e with corrected gates.
