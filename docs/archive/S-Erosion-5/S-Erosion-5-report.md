# S-Erosion-5 report
Sprint: S-Erosion-5 (2026-12-01 to 2026-12-02)   Signed off: owner, 2026-12-02 (`decision: close S-Erosion-5; open S-Erosion-6`, in chat)
## Exits
| # | Item | Mode | Final state | Gate result | Record |
|---|---|---|---|---|---|
| E1 | B + L reads | M | done 2026-12-02 | TEST-182 passes; X8 by sign and the trench read do not calibrate on B + L (reported) | #1790, #1795 |
| E2 | Lake rim read | M | done 2026-12-02 | TEST-183 passes; main's rims recorded as the baseline (117 / 168 / 90 / 602 cells under) | #1792, #1793 |
| E3 | K5 and K7 coupled on B + L (SPIKE-148) | P | parked E3-record.md | 2 rounds; no row passes D1's bars (X8 on hills and R3b, lake rims, tile seams) | `S-Erosion-5/E3-record.md` |
| E4 | The owner's flight, spike build | P | parked E3-record.md | not run (owner, 2026-12-02) | - |
- Named limits: bar 8 (direction share) did not calibrate and was reported; the area-cap row was not bench-baked (bars 9-11 unread for it).

## Decisions
| # | Decision | Answered or default taken (date) | Outcome |
|---|---|---|---|
| D1 | E3's bars | answered (owner, 2026-12-02): Carbon's and Fable's merge | 15 bars; held, no row passed |
| D2 | Port the flown pick | answered (owner, 2026-12-02): keep-off | today's base stays |
| D3 | Grid-relative core to main, off | answered (owner, 2026-12-02): no | main unchanged; the core stays on the spike tag |
- Lane DECs answered by the lead: none.

## Process
| Measure | Target | This sprint | Previous |
|---|---|---|---|
| Rules without a check | 0 | 8 of 18 routing rules are judgement only | 8 of 18 |
| Most open decisions at once | at most 3 | 2 (D2 and D3; D1 was answered before D3 was added) | 1 |
| Decisions defaulted against answered | - | 0 against 3 | 0 against 2 |
| Defaults fired against rows paused on silence | - | 0 against 0 | 0 against 0 |
| Unprefixed owner messages that changed the file | 0 | 0 (D3 added on the owner's chat line, logged in Changes) | 0 |
| Owner minutes per week | under 120 | unknown: not timed; four reviews read, five decisions | unknown |
| Looks judged by their date | all | 1 of 1 (E3 on the sheets, three days before its date) | 1 of 1 |
| Rows run per exit against its park counter | within | E3: 2 rounds against 2; E1, E2 within a lane-day | within |
| Records for every closed P row | all | 1 of 1 (E3; E4 not run) | 1 of 1 |
| Planned against used lane-days | - | planned about 5; used about 3 in two days | 4 against 1.5 |
| Merged or run work `plan` did not see | 0 | 0 | 0 |
- PRs merged in the sprint: 9 (4 code: #1790, #1792, #1793, #1795; 5 docs), 0 reverted.
- Sources: the sprint file, `cargo xtask plan`, the lanes' outboxes, `gh pr list`, the E3 reviews (Fable, the lead) and the D1 reviews (Carbon, Fable twice).

## What the lead would change
1. Check a bar's attribution before naming a cause: the lead blamed K7's D-infinity for the seams; Fable found the area cap.
2. Read the reference row against every bar before round 1: r4e already failed bar 11 (lake rims), so no row on r4e could pass it.
3. Judge where the owner looks: four sprints of 814 m work, while frame 24270's 102 m gullies at close range dominate the look (owner, 2026-12-02).
4. Track a structural finding to a conscious close decision (D3): it worked; keep the pattern.

## Next sprint
Draft: lanes digest `sprints/S-Erosion-6-draft.md` (O3 runtime upscalers on main's bakes; O7 and O5 on main).
