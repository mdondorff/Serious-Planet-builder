# S-Instancing-1 report
Sprint: S-Instancing-1 (2026-12-21 to 2026-12-22)   Signed off: pending
## Exits
| # | Item | Mode | Final state | Gate result | Record |
|---|---|---|---|---|---|
| R1 | Material-choice surface scale | R | carried S-Instancing-2 | look: speckle gone with (e) (alpine 9.34 % -> 0.10 %, piedmont crop-3 4.96 % -> 2.50 %), no grid form; num: BUILD-093 168 regs, 0 spills; num: fragment cost not measured (perf window cancelled); owner flight 2026-12-22: `decision: R1 neither`: main better despite specks, (e) has practically no rock; relief-aware term next on today's slope | `spikes/material-scale/results/README.md` (#2114, #2116, #2119, #2125); ADR 0146 draft rejected |
| X0 | Lit-plan assembly in the shared frame step | X | done 2026-12-21 (#2115) | func: TEST-252 one caller entry, counts unchanged; func: 0 golden candidates; cold field ms not recorded (Changes) | log fragment |
| X1 | [instancing O2] Bench and draw path | X | carried S-Instancing-2 (cost table only) | func: IC3, IC4, IC8 pass (#2113); num: cost table not recorded (perf window cancelled) | #2113 |
| X2 | [instancing O1] Rocks and grass on a shared boundary | P | parked (record) | func: IC2, IC9, kind table, barren pass; census per mechanism (A-D); no-grid partial (border spacing, stencil lattice); num: build ms per cell cold 62-216, warm 13-22; look: owner, 2026-12-22 evening | `S-Instancing-1/X2-record.md` (#2112) |
## Decisions
| # | Decision | Answered or default taken (date) | Outcome |
|---|---|---|---|
| D1 | Accept ADR 0145 | default (keep-off) 2026-12-23: stays proposed | revised twice (#2121, #2124: pre-relief slope, class rank, stencil without lattice, per-stencil normalisation); R1 neither removes ADR 0146: next sprint binds point 5 to the drawn material's slope (F6 moot) and adds the distribution hook (owner's X2 look: too uniform) |
| D2 | Cross-class overlap rule | answered (owner, 2026-12-22) | B: class rank rock > shrub > ground cover, point-evaluated footprint suppression (folded into ADR 0145 point 6) |
## Process
| Measure | Target | This sprint | Previous |
|---|---|---|---|
| Rules without a check | 0 | 0 (spec-lint ok) | 0 |
| Most open decisions at once | at most 3 | 2 in the sprint file (D1, D2) | 2 |
| Decisions defaulted against answered | - | 1 / 1 | 0 / 2 |
| Defaults fired against rows paused on silence | - | 0 | 0 |
| Unprefixed owner messages that changed the file | 0 | 1 (R1 carried, "record R1 as carried", 2026-12-22); side tracks S4, S5 by `decision:` lines | 3 |
| Owner minutes per week | under 120 | unknown: two sheet explanations, one review relay round per ADR, an evening flight and look; not timed | unknown |
| Looks judged by their date | all | all (X2 and R1 judged 2026-12-22, before 2026-12-23) | all |
| Rows run per exit against its park counter | within | R1 about 1.5 days against 1 (over: metric round, promote, relief rethink); X0 0.5 within; X1 about 1.5 within; X2 about 1.5 within 2 | over |
| Records for every closed P row | all | 1 of 1 (X2) | 1 of 1 |
| Planned against used lane-days | - | planned 5.5; used about 6: carbon X1 about 1.5, explorer X0 + S3 about 1.5, lead subagents R1, X2, ADR revisions, S4, S5 about 3 | 6 / 8 |
| Merged or run work `plan` did not see | 0 | 0 (companion PRs on `ag2/*` with `Sprint: companion`) | 0 |

Side track: S1 done (#2108), S2 dropped (sccache: 85 % hits, -24 % wall, proc-macro cascades), S3 done (#2117: Windows A+B 18.2 -> 10.0 min), S4 done (#2126), S5 done (#2127: field builds 61 -> 1 over a 60-tick drag).
Perf window: preflight refused 3 times on 2026-12-22 (CPU calibration single 46-55 ms against 52, parallel 128-133 ms against 112); the owner cancelled it (no restart cycles); all perf numbers carried.
## What the lead would change
- One executor family per sprint: relayed prompts to a second harness cost more owner time than the work they saved (owner, 2026-12-22); the lead drives execution, warm worktrees over fresh ones.
- Every review claim is verified before it is folded: two review rounds cited WDEF-005 for stamps and two claimed defects that the code disproved (F3a, F3b).
- Perf rows plan for a refused preflight: a perf-gated cell names its carry default up front.
- Never wait idle on CI: queue the next local job while checks run (owner, 2026-12-22).
## Next sprint
`docs/milestones/S-Instancing-2.md` (draft)
