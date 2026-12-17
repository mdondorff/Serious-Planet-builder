# S-GroundTex-8 report
Sprint: S-GroundTex-8 (2026-12-16 to 2026-12-17)   Signed off: owner, 2026-12-17 (decision: close)
## Exits
| # | Item | Mode | Final state | Gate result | Record |
|---|---|---|---|---|---|
| E1 | [ground-textures O5] 4-region flight sign-off, grass tune | X | done 2026-12-17 | look: owner flight sign-off 2026-12-17 (rebake, look file, 300 km views run); func: TEST-235 blessed on WARP, lavapipe, RTX, 15/15 checks (#2057) | #2057, #2060 |
| E2 | [ground-textures O5] alpine <= 2.5 ms shader levers | P | carried S-Erosion-10 | not started (E3 before E2, owner 2026-12-16); prep `lanes/digest/sprints/S-GroundTex-8/e2-prep.md` | - |
| E3 | [landform-erosion O8] local relief: attribution and prototype | P | parked | worms gone, no canon finding; tile generation meets +25 % only unpinned and band-limited (quiet run 2026-12-17); frame time and streaming lag not measured; twin 0.11 mm | `docs/milestones/S-GroundTex-8/E3-record.md` |
- E3's Done when narrowed once (round 2: chosen by drivers, owner 2026-12-17, `## Changes`). The look clause ended in the owner's port decisions D1-D8, not a variant pick on the sheet; the look verdict moves to the ported stage.
## Decisions
| # | Decision | Answered or default taken (date) | Outcome |
|---|---|---|---|
| - | E3 round 2: relief keyed on drivers, coarse reads with no grid form | answered (owner, 2026-12-17) | `## Changes` line; round 2 run |
| D1-D8 | E3 port options (review file `lanes/digest/review/2026-12-17-e3-port-questions.md`) | answered (owner, 2026-12-17) | band-limited tiles with guards; unpinned relief with a shore fade; both methods; ADR 0144 drafted (proposed) and challenged (14 findings answered) |
| - | E1 bless (TEST-235) | answered (owner, 2026-12-17) | #2057 merged |
## Process
| Measure | Target | This sprint | Previous |
|---|---|---|---|
| Rules without a check | 0 | 0 (`spec-lint`: only the 3 BUILD-079 links the archive resolves) | 0 |
| Most open decisions at once | at most 3 | 0 in the sprint file; 8 at once in the E3 port review file | 3 |
| Decisions defaulted against answered | - | 0 / 10 | 0 / 3 |
| Defaults fired against rows paused on silence | - | 0 | 0 |
| Unprefixed owner messages that changed the file | 0 | 2 (E3 Done when 2026-12-17; E1 sign-off 2026-12-17) | 0 |
| Owner minutes per week | under 120 | unknown: two flights, one bless, two reviews; not timed | unknown |
| Looks judged by their date | all | all (E1 a day early; E3 decided on the sheets 2026-12-17) | all |
| Rows run per exit against its park counter | within | within (E1 1 d of 1; E3 2 d of 3; E2 0) | within |
| Records for every closed P row | all | 1 of 1 (E3, parked) | 1 of 1 |
| Planned against used lane-days | - | planned 6; used about 3 (explorer 1, lead subagents 2) | 7 / 3.5 |
| Merged or run work `plan` did not see | 0 | 0 (every merged PR after the open carries `Sprint:`; #2052, #2053 are pre-open drafts) | 0 |

Side track: 0 rows.
## What the lead would change
- The flight sheet pointed E1 at the 2026-12-07 bake, not the rebake; the dry run checked the process but not the world path. A dry run compares every path with the row's Done when.
- The dry run ran on a locked desktop: no frame was seen. Window dry runs are booked while the owner is at the machine.
- Round 1's gate verdict came from a shared machine; the quiet run moved the unpinned case by 15-20 points. One quiet timing before the first cost verdict of a P row.
- The port review missed the LOD morph rule that the ADR challenge found. Run the challenge on the option paper before the owner decides, not after.
## Next sprint
`docs/milestones/S-Erosion-10.md` (draft)
## Process review
- CI median per job (`cargo xtask ci-stats`, 2026-12-17, last 20 main runs; 4 runs a code job, 16 docs): docs 1.0 min; determinism 0.6; linux A+B 9.5 / 12.4 / 14.9, C 13.1; windows A+B 14.6 / 18.1 / 22.6, C 11.2 / 7.9 / 10.0 / 14.6, C build 3.8. BUDGET EXCEEDED: windows A+B 2/3 (18.1) and 3/3 (22.6) over 16 min: Tracked in `docs/status.md`.
