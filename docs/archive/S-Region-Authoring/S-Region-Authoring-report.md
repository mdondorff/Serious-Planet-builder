# S-Region-Authoring report
Sprint: S-Region-Authoring (2026-11-28 to 2026-11-28)   Signed off: owner, 2026-11-28 (in chat)
## Exits
| # | Item | Mode | Final state | Gate result | Record |
|---|---|---|---|---|---|
| E1 | `regions.toml` and `bake-region` | X | done 2026-11-28 | TEST-165 passes; a production 4x4 box bakes in 89 s, a 2x2 in about 32 s, with a progress line | #1698, #1706 |
| E2 | Editor regions, several reopened together | X | done 2026-11-28 | TEST-166 passes, incl. two regions baked one after the other opening together | #1700, #1705, #1707 |
| E3 | The owner's end-to-end smoke | X | done 2026-11-28 | `look: E3 pass` (owner, 2026-11-28, run 2); run 1 had one region, under 4 min | smoke sheet in the lanes digest |
| E4 | The process up to the close | M | done 2026-11-28 | this report, signed off | - |
| E5 | P3's leftovers | M | done 2026-11-28 | spec-lint passes | #1694, #1696 |
- Named limits, not narrowed Done-when clauses:
  - E1 loads `--items` (CON-05), but the base reads none; items enter the commit identity only, so an item edit makes every region stale (WDEF-019).
  - E2 reopens by starting a new editor run (its park path; no hot swap). Adjacent regions are solved apart, so rivers and lakes may not join across a shared edge (VIEW-079).
  - Outside the regions the coarse globe is the class-source base at 1,024 cells: the same world, so steps at the boundary come from resolution (owner's criterion, 2026-11-28).

## Decisions
| # | Decision | Answered or default taken (date) | Outcome |
|---|---|---|---|
| D1 | The `regions.toml` format | answered (owner, 2026-11-28, at the open) | the owner's format, built in E1 |
| D2 | Several ready regions reopen together | answered (owner, 2026-11-28, in chat after run 1) | in this sprint; E2, E3 and the Objective widened by one Changes line |
- Lane DECs answered by the lead: DEC-62 (keep 42.1 GB of river-graph text dumps), DEC-63 (VIEW-079).

## Process
| Measure | Target | This sprint | Previous |
|---|---|---|---|
| Rules without a check | 0 | 7 of 14 routing rules are judgement only (rules 1, 4, 6, 7, 10, 11, 14) | 6 of 13 (P3's close) |
| Most open decisions at once | at most 3 | 1 (`plan`) | 8 (P3, 2026-11-25) |
| Decisions defaulted against answered | - | 0 against 2 | unknown: P3 kept no decision table |
| Defaults fired against rows paused on silence | - | 0 against 0 | unknown: no such rule in P3 |
| Unprefixed owner messages that changed the file | 0 | 1: D2 was decided in chat without `decision:` (the lead recorded it) | unknown: no prefix rule in P3 |
| Owner minutes per week | under 120 | unknown: not timed; two smoke runs, about 15 min of feedback and two decisions | unknown |
| Looks judged by their date | all | 1 of 1 (E3, three days early); E4's look is this report | three planned flights unflown |
| Rows run per exit against its park counter | within | all within: about 3 lane-hours for E1 (park 1.5 lane-days), 6 for E2 (park 2 + 2.5), 1.5 for E5 (park 1) | unknown: no park counters in P3 |
| Records for every closed P row | all | no P rows | - |
| Planned against used lane-days | - | planned 7 (incl. D2's 2.5); used about 10.5 lane-hours, all on one day | unknown |
| Merged or run work `plan` did not see (from the third sprint on) | 0 | not counted: the first sprint in the new form | - |
- PRs merged in the sprint: 17 (7 code, 10 docs), 0 reverted; one red CI run (#1707, a new test at 180 s on WARP, fixed by a cheaper test, limit unchanged).
- Sources: the sprint file's Changes, `cargo xtask plan`, the lanes' outboxes, `git log`, the lead's notes (`digest/sprints/S-Region-Authoring-e4-notes.md`).

## What the lead would change
1. Dry-run every owner sheet in a real window before sending it (run 1's step 1 failed on a stale default store; `--smoke` and tier-A tests hid it). Now routing rule 14.
2. Hold the lanes' heavy work during owner runs. Every sheet now starts with `cargo xtask quiet on`.
3. Scope the authoring loop with the owner before the open. Several regions were the real need and came in as D2 mid-sprint (the owner named the miss).
4. A Result cell names limits; it never narrows a Done when (`/sprint-close` step 1). Tag the close as `sprint/<M>`.
5. The sprint closed in one day against a three-day plan. Size the next one closer to the plan's lane-days, or open it earlier.

## Next sprint
`docs/milestones/M-E1.md` (draft, lead, 2026-11-28; the owner picks the topic and opens it). Candidates: M-Erosion (draft `lanes/digest/review/m-erosion-plan-draft-2026-11-27.md`); the parked region items (Sites tab UX, face edges, `REGION_BAKE_VERSION` wiring before K7 changes).
