# S-Erosion-9 report
Sprint: S-Erosion-9 (2026-12-06 to 2026-12-07)   Signed off: owner, 2026-12-07 ("Close S-Erosion-9 tonight", with "look: E1 ok; look: E2 ok", "look: E3 ok"; S-Erosion-10 not opened)
## Exits
| # | Item | Mode | Final state | Gate result | Record |
|---|---|---|---|---|---|
| E1 | The base's read and land floor (O10) | X | done 2026-12-07 | num: alpine land cells with B <= 0: 7,824 -> 0; the 0.1 m flat count kept (36); bent-floor relief 1.05 (9 x 9) / 0.7986 (33 x 33) of pre-E1 against the owner's 0.9 / 0.75 (TEST-212); look: first form not accepted (valley floors filled flat), revised form ok (owner) | #1887, #1897, #1898 |
| E2 | Valleys keep a gradient (O10) | X | done 2026-12-07 | num: K5 taper 40 m; alpine floor cells 12,738 = 20.0 % of 63,826 (D2 25 %); 2/5 km relief within 10 % of main; rims 0; look: ok (owner) | #1888 |
| E3 | Lake levels against fine sills (O10) | X | done 2026-12-07 | num: coast lake-step cells 1,864 -> 0, rim cells under the level 8,777 -> 0, water beside the sea at another level 8,721 -> 0, the coast lake 2,038,081 -> 9,194 cells; look: ok (owner) | #1891, #1893 |
| E4 | K7's east-west ribs (O10) | P | parked | dom: TEST-182 lattice share at the hills slit 0.451, best 0.372 against 0.30; the ripples sit in K5's 814 m change | E4-record.md, #1882, #1886, #1890 |
| E5 | Regions meet without seams (O10) | X | done 2026-12-07 | func: seam measured under B and after E3 (coast labels up to 1,912 cells within 137 cells of a cut, core 23 cells, levels up to 0.027 m, no playa change); the stitch is GEN-218 (planned, O8); ADR 0136 accepted with the owner's three decisions | #1885 |
- Side track: S1 done (#1889); S3 done (record `lanes/digest/sprints/S-Erosion-9/s3-halo-remeasure.md`: halo lag 9.7 s against the plain read's 4.1 s, 2.4x against 1.5x; goes to O8's pre-bake list). Side-track PRs merged: 1.
## Decisions
| # | Decision | Answered or default taken (date) | Outcome |
|---|---|---|---|
| D1 | The land floor (E1) | answered 2026-12-06 (owner) | a smooth floor above the sea; revised after the look (owner's bar, 2026-12-07) |
| D2 | E2's floor bar | answered 2026-12-06 (owner) | alpine floor cells <= 25 % of 63,826; 20.0 % reached |
| D3 | E4's rib-share value | answered 2026-12-06 (owner) | 0.30 at the hills slit; not reached, E4 parked |
## Process
| Measure | Target | This sprint | Previous |
|---|---|---|---|
| Rules without a check | 0 | 0 (spec-lint, plan) | 0 |
| Most open decisions at once | at most 3 | 0 in the file (D1-D3 decided at the open); outside it Q1-Q3 and the E1 bar (review files) | 2 |
| Decisions defaulted against answered | - | 0 / 3 (sprint file) | 0 / 2 |
| Defaults fired against rows paused on silence | - | 0 / 0 | 0 / 0 |
| Unprefixed owner messages that changed the file | 0 | 1 (E1's gate: the owner's look answer to a prompt; confirmed by `decision: E1 bar 0.9 / 0.75`) | 0 |
| Owner minutes per week | under 120 | unknown: not measured (four review or question files, three look verdicts) | unknown |
| Looks judged by their date | all | all 3 (E1, E2, E3) on 2026-12-07, look date 2026-12-12 | all |
| Rows run per exit against its park counter | within | within (E4: 2 rounds -> park) | within |
| Records for every closed P row | all | all (E4, research-review READY, #1890) | all |
| Planned against used lane-days | - | about 10 planned; about 6 used (three lanes, two days; lane outboxes) | 12 / about 7 |
| Merged or run work `plan` did not see (from the third sprint on) | 0 | 2 (#1892 parking and status, #1894 routing rules 15 and 19; both the owner's asks, docs only) | 2 |
## What the lead would change
- Any change that clamps, floors or bends terrain gets a relief-preservation bar beside its flatness count (E1's 0.1 m count passed a 36 % relief loss; the canon line is in the look-review skill).
- A guard that can switch itself off fails instead (TEST-168's fixture hash ran only when the pinned versions matched; fixed in #1888).
- The "before" variant of a sheet is the merge's parent, checked with `git log` (one wrong base was caught before the bakes).
- Quota: one batched message per lane per milestone, effort by task (medium for mechanical work), complex questions in review files, lane clears at natural breaks (routing rule 15 trial).
## Next sprint
`docs/milestones/S-GroundTex-1.md` (draft, ground-textures epic; the owner reviews and opens it). Landform-erosion O8 is deferred until ground-textures O1-O4 (pre-bake list in `docs/status.md`).
