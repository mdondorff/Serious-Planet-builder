# S-Erosion-1 report
Sprint: S-Erosion-1 (2026-11-28 to 2026-11-29)   Signed off: owner, 2026-11-29 (`decision: ... close S-Erosion-1 when #1737 and E4 are merged green`, in chat)
## Exits
| # | Item | Mode | Final state | Gate result | Record |
|---|---|---|---|---|---|
| E1 | Region staleness keys, `--rivers`, 4-region bench | M | done 2026-11-29 | WDEF-019, GEN-177, VIEW-079 tier A pass | #1717, #1723 |
| E2 | Mountain input sanity, ADR 0132 | P | parked E2-record.md | 3 rounds, hard stop; C2 passed every num gate, C1 failed the M1 basins; look: the base kept (owner, 2026-11-29) | `S-Erosion-1/E2-record.md`, #1721, #1731 |
| E3 | Owner look, ADR 0132, the cut lakes | X | done 2026-11-29 | look: the base (A) kept; ADR 0132 accepted; REND-069 and TEST-170 pass, the lake golden blessed on WARP, llvmpipe and RTX | #1737, #1745 (RTX), lanes digest `look-S-Erosion-1-E3-compare/` |
| E4 | Rivers off by default | X | done 2026-11-29 | GEN-193 and TEST-169 pass; determinism on Windows and Linux | #1743 |
| E5 | Epic checks (BUILD-079) | X | done 2026-11-29 | TEST-167 passes | #1718 |
- Named limits:
  - E2's levers are rejected for the look, not for the numbers: C1 and C2 added 300 km variety but lost the base's close-up places. The range spine is the epic's O4.
  - E4 changed its Done when by one Changes line (owner, 2026-11-29): the base unchanged, no version bump.
  - The near-limit region-bake test timed out under load in E4's prepush and passed alone (83 s); the push was cleared by the lead, CI judged. Its nextest-group fix waits on a held branch.

## Decisions
| # | Decision | Answered or default taken (date) | Outcome |
|---|---|---|---|
| D1 | E2's bars | answered (owner, 2026-11-28, at the open); re-set for round 3 (owner, 2026-11-29) | E2 judged on them, then on the look |
| D2 | Promote to main (E4) | answered (owner, 2026-11-29): promote | the rivers-off default alone |
- Lane DECs answered by the lead: crusader-1 (static memos after the sprint).

## Process
| Measure | Target | This sprint | Previous |
|---|---|---|---|
| Rules without a check | 0 | 9 of 18 routing rules are judgement only (1, 4, 6, 7, 10, 11, 14, 15, 17) | 7 of 14 |
| Most open decisions at once | at most 3 | 2 (`plan`) | 1 |
| Decisions defaulted against answered | - | 0 against 2 | 0 against 2 |
| Defaults fired against rows paused on silence | - | 0 against 0 | 0 against 0 |
| Unprefixed owner messages that changed the file | 0 | 0: every change came from a `decision:` or `look:` line; the look came as "look: Base is the better" | 1 |
| Owner minutes per week | under 120 | unknown: not timed; two flights (A/B in the morning, A/C1/C2 at night), one sheet read, about 12 decisions in chat | unknown |
| Looks judged by their date | all | 1 of 1 (E3, four days early) | 1 of 1 |
| Rows run per exit against its park counter | within | E2: 3 rounds against 3 (the hard stop); E1, E4, E5 within a lane-day each | all within |
| Records for every closed P row | all | 1 of 1 (E2) | no P rows |
| Planned against used lane-days | - | planned about 5; used about 3.5 over two days | 7 against 1.3 |
| Merged or run work `plan` did not see (from the third sprint on) | 0 | not counted: the second sprint in the new form | - |
- PRs merged in the sprint: 28 (8 code, 20 docs; #1745, the RTX bless, merges after the close), 0 reverted. Five side-track branches were held by the firewall until the close.
- Sources: the sprint file's Changes, `cargo xtask plan`, the lanes' outboxes, `gh pr list`, the lead's handoff note.

## What the lead would change
1. Fixes alongside the sprint: blocked lanes take no-regret fixes from a side track, judged on outputs (version bumps, stage manifest, goldens), not on a file list. Now routing rules 17 and 18; the firewall's route is S-Erosion-2's E2.
2. Process lives in `docs/routing.md`, not in ADRs (owner, 2026-11-29); lessons in `docs/learnings.md` with `Scope: process`.
3. Judge looks on full-render compare sheets from fixed poses (high, mid, low, with diffs and step sheets): the owner judged E3 from them in minutes. Now S-Erosion-2's E1 (`look-compare`).
4. Split a look round's levers so each can be judged alone: b1 mixed the modulation and the strike stretch, so the 300 km win and the ribbed flanks could not be told apart until round 3.
5. Defects of the sprint's own results go into an exit early (the lake fix): it widened E3 by one Changes line and closed the same day.

## Next sprint
`docs/milestones/S-Erosion-2.md` (opened on the owner's word, 2026-11-29): the epic's O2, the 814 m de-faceting, after the look-compare tool and the side-track route.
