# S-Erosion-4 report
Sprint: S-Erosion-4 (2026-12-01 to 2026-12-01)   Signed off: owner, 2026-12-01 (`decision: close S-Erosion-4 (E3 parked with r4e, not r5c), and do not open S-Erosion-5 as an O2-only promote sprint`, from Carbon's contrast review, in chat)
## Exits
| # | Item | Mode | Final state | Gate result | Record |
|---|---|---|---|---|---|
| E1 | Gate corrections: basin reads and the X8 valley-floor case | M | done 2026-12-01 | TEST-181 passes; a smooth valley field on the lattice reads X8 0.93-1.88, so X8 is read by sign | #1785 |
| E2 | S0's window dependence | R | done 2026-12-01 | Decision `continue`: GEN-172's window cut is not the cause; S0 converges from 1,401-cell windows (0.002 m), 1,101 cells read 58 m | #1783 |
| E3 | K5 round from r4e (SPIKE-147) | P | parked E3-record.md | 2 rounds; r5c passes M1, R1h, relief, basins and lakes; R3b fails every row (r5c 0.508 / 0.599) | `S-Erosion-4/E3-record.md` |
| E4 | Promote E3's pick | X | parked E3-record.md | not run (owner, 2026-12-01) | - |
- Named limits: the gate dumps solve 1,020-cell windows, under E2's converged 1,401, so absolutes carry the window; the lowland relief gate keeps 6-8 m of the lattice (Fable); the b121 read filter is emulated on the dumps, not run as a row.

## Decisions
| # | Decision | Answered or default taken (date) | Outcome |
|---|---|---|---|
| D1 | E3's bars (main-anchored basin reads, X8 on R3b, the lowland pose) | answered (owner, 2026-12-01, at the open) | the basin reads and the lake bar held; R3b failed every row |
| D2 | Promote E3's pick | answered (owner, 2026-12-01): keep-off, E3 parked, r4e leads | today's base stays |
- Lane DECs answered by the lead: none.

## Process
| Measure | Target | This sprint | Previous |
|---|---|---|---|
| Rules without a check | 0 | 8 of 18 routing rules are judgement only | 8 of 18 |
| Most open decisions at once | at most 3 | 1 (`plan`) | 1 |
| Decisions defaulted against answered | - | 0 against 2 | 0 against 2 |
| Defaults fired against rows paused on silence | - | 0 against 0 | 0 against 0 |
| Unprefixed owner messages that changed the file | 0 | 0 | 0 |
| Owner minutes per week | under 120 | unknown: not timed; four reviews read, three decisions | unknown |
| Looks judged by their date | all | 1 of 1 (E3 on the sheets, four days before its date) | 1 of 1 |
| Rows run per exit against its park counter | within | E3: 2 rounds against 2; E1 within its lane-day; E2 within 30 minutes | within |
| Records for every closed P row | all | 1 of 1 (E3) | 1 of 1 |
| Planned against used lane-days | - | planned about 4; used about 1.5 in one day | 5 against 2 |
| Merged or run work `plan` did not see | 0 | 0 | 0 |
- PRs merged in the sprint: 5 (1 code, 4 docs and research), 0 reverted.
- Sources: the sprint file, `cargo xtask plan`, the lanes' outboxes, `gh pr list`, the E3 reviews (Fable twice, Carbon, the lead).

## What the lead would change
1. Check that a gate set can be passed at all before the rows run: no field passed X8 on R3b and lowland relief within 10 % of main together (Fable's emulation).
2. Never gate on "no worse than main" where every row already beats main by far: the lead's first S-Erosion-5 draft did, and Fable caught it.
3. Gate the surface the owner sees: four O2 sprints gated S0 alone, while K7 (O3) shapes the same valleys on B + L (Carbon).
4. Keep an epic guardrail binding: O2's 3-round limit (owner, 2026-11-30) was passed without a steering line; the next sprint's open names it.
5. Weigh the look cost of a lever next to its numbers: r5c's bevel passed the mountain gates and strengthened the trunk trench.

## Next sprint
To be drafted: S-Erosion-5, K5 and K7 coupled on B + L on a spike branch, flown before any port (owner, 2026-12-01).
