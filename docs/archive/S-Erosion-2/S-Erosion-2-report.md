# S-Erosion-2 report
Sprint: S-Erosion-2 (2026-11-29 to 2026-11-30)   Signed off: owner, 2026-11-30 (`decision: E4 park; ... close S-Erosion-2 cleanly without running E5`, in chat)
## Exits
| # | Item | Mode | Final state | Gate result | Record |
|---|---|---|---|---|---|
| E1 | look-compare tool | X | done 2026-11-30 | TEST-175 passes; used for every E4 sheet | #1751 |
| E2 | Side-track route | X | done 2026-11-30 | TEST-176 passes; 11 side-track items merged through it | #1752, #1753 |
| E3 | Facet and angle metrics | M | done 2026-11-30 | TEST-177: X8 registered (band <= 0.10); no angle metric registrable, so the angle bias went to the look (E3's park default) | #1749 |
| E4 | De-faceting spike (SPIKE-145) | P | parked E4-record.md | 3 rounds, hard stop; r3b passes relief and M1 basin share, fails X8 on R1h (0.159) and M1 basin depth p95 (859 m) | `S-Erosion-2/E4-record.md` |
| E5 | Promote E4's pick | X | parked E4-record.md | not run: nothing to promote (owner, 2026-11-30) | - |
- Named limits: E4's round 3 was added by one Changes line (owner, 2026-11-30), the epic's O2 guardrail moved from 2 to 3 rounds with it.

## Decisions
| # | Decision | Answered or default taken (date) | Outcome |
|---|---|---|---|
| D1 | E4's bars | answered (owner, 2026-11-29, at the open) | X8, relief, then M1 basins added for round 3 |
| D2 | Promote E4's pick | answered (owner, 2026-11-30): keep-off, E4 parked | today's base stays on main |
- Lane DECs answered by the lead: spikes-4 (the lattice-pull angle metric), crusader-2 (push on the tracked near-limit test, CI judges), explorer-S1 (the same for S1).

## Process
| Measure | Target | This sprint | Previous |
|---|---|---|---|
| Rules without a check | 0 | 8 of 18 routing rules are judgement only (1, 4, 6, 7, 10, 11, 14, 15); rule 17 got its check (BUILD-086) | 9 of 18 |
| Most open decisions at once | at most 3 | 2 (`plan`) | 2 |
| Decisions defaulted against answered | - | 0 against 2 | 0 against 2 |
| Defaults fired against rows paused on silence | - | 1 against 0: E3's park default (the angle bias to the look) | 0 against 0 |
| Unprefixed owner messages that changed the file | 0 | 0 | 0 |
| Owner minutes per week | under 120 | unknown: not timed; one flight (r3a), three reviews read, four decisions | unknown |
| Looks judged by their date | all | 1 of 1 (E4, two days early) | 1 of 1 |
| Rows run per exit against its park counter | within | E4: 3 rounds against 3 (after the Changes line); E1, E2, E3 within a lane-day each | within |
| Records for every closed P row | all | 1 of 1 (E4) | 1 of 1 |
| Planned against used lane-days | - | planned about 5; used about 3 over 1.5 days | 5 against 3.5 |
| Merged or run work `plan` did not see (from the third sprint on) | 0 | 0: every code PR named an exit or a side-track item (BUILD-086) | not counted |
- PRs merged in the sprint: 27 (15 code, 12 docs), 0 reverted. Side track: S1-S11 done, among them S4, which cured the near-limit region-bake timeout that had blocked every prepush.
- Sources: the sprint file's Changes and side track, `cargo xtask plan`, the lanes' outboxes, `gh pr list`, the lead's handoff note.

## What the lead would change
1. Keep the side track: 11 no-regret fixes landed while the R&D row ran, none moved a sprint output. Done rows can leave the section once merged (the 1,536-byte cap forced compaction twice).
2. Judge the final surface, not only S0: r3 removed the terraces the owner saw (1.8 km pose, B + L + CreaseBand) while S0's X8 still failed on R1h. The next O2 round gates on S0 and shows an S0 against B + L stage crop, so K5 is not smoothed to chase a K7 component (the owner's spot-3555 note).
3. Record the sun in F9 bundles: the owner's spot needed a recovered sun before the renders matched his frame (a side-track candidate).
4. Answer lane questions within the hour, also at night: explorer's round-3 question waited about two hours.
5. Owner reviews go as a local `.md` in the lanes digest with images in `review/images/` (owner, 2026-11-30).

## Next sprint
`docs/milestones/S-Erosion-3.md` (draft, lead, 2026-11-30): the epic's O2 again, starting from r3b (the owner's notes, 2026-11-30).
