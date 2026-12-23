# S-Instancing-2 report
Sprint: S-Instancing-2 (2026-12-22 to 2026-12-23)   Signed off: owner, 2026-12-23
## Exits
| # | Item | Mode | Final state | Gate result | Record |
|---|---|---|---|---|---|
| R1 | Relief-aware material term | P | parked (owner, 2026-12-23) | flips fall where it acts (alpine 30 m 0.179 -> 0.042 %); fails "no pattern of its own" (piedmont bare 13 -> 45 %, 48 m blotches); owner look on the R1 sheets; remaining term to ground-textures O6 | `S-Instancing-2/R1-record.md` (#2140, #2141) |
| P2 | [instancing O1] Cover distribution | P | promoted (owner, 2026-12-23) | func: neutral bit for bit; window mean within 0.05 except grass over evenly spaced rocks 1.074 (owner: intermediate, 2026-12-23); rocks VMR 0.44 -> 3.23, grass 0.99 -> 3.27 after retune; ADR 0147 accepted after three challenges; look: drawn sheets "much better compared to x2" (owner, 2026-12-23) | `S-Instancing-2/P2-record.md` |
| X1 | [instancing O1] Production placement field | X | done 2026-12-23 (#2136, #2144) | func: IC2, IC9 at 3 radii, 1/N threads bit-equal, `cover_density` parity; schema 6 with migration (WDEF-024); num: 3 tiers, grass cell 76-88 ms, rock 6, shrub 10-12, cold `cover_density` 16 ms on real reads | log fragments |
| X2 | [instancing O3] Cells drawn on piedmont | X | done 2026-12-23 (#2139) | look: flight pass (owner, 2026-12-23; density and variety to improve, instancing O7); func: switch off 0 golden moves; num: base gap p95 grass L19 0.024 m, rock L17-18 0.07-0.11 m, max 0.38 m; 11.3k/15.9k/2.7k instances at 1.8/30/300 m | #2139 |
| P1 | Carried perf: X1 cost table, X0 cold field ms | M | carried (park line: no window) | num: not recorded | none |
## Decisions
| # | Decision | Answered or default taken (date) | Outcome |
|---|---|---|---|
| D1 | Accept ADR 0145 | answered (owner, 2026-12-22) | accepted, slope option (d) (#2134) |
| D2 | Accept ADR 0147 | answered (owner, 2026-12-23) | accepted as proposed; amends ADR 0145 point 3 (#2143) |
## Process
| Measure | Target | This sprint | Previous |
|---|---|---|---|
| Rules without a check | 0 | 0 (spec-lint ok) | 0 |
| Most open decisions at once | at most 3 | 2 (D1, D2) | 2 |
| Decisions defaulted against answered | - | 0 / 2 | 1 / 1 |
| Defaults fired against rows paused on silence | - | 0 | 0 |
| Unprefixed owner messages that changed the file | 0 | 1 (R1 "decision park that", unprefixed wording, folded as a decision) | 1 |
| Owner minutes per week | under 120 | unknown: three challenge relays, two decision write-ups, one flight; not timed | unknown |
| Looks judged by their date | all | R1, P2, X2 yes (2026-12-23) | all |
| Rows run per exit against its park counter | within | R1 about 1 of 1.5; P2 about 1.5 of 1.5 (two revision rounds); X1 about 1.5 of 2.5; X2 about 1 of 1.5 | over |
| Records for every closed P row | all | 2 of 2 (R1, P2) | 1 of 1 |
| Planned against used lane-days | - | planned 7.5; used about 5: explorer X1, X2, S2 about 3.5, lead subagents P2, R1 about 2 | 5.5 / 6 |
| Merged or run work `plan` did not see | 0 | 0 | 0 |

Side track: S1 carried (touches the authoring files carbon works in); S2 done (#2146): 1 side-track PR merged.
Perf window: none requested; P1 carried again.
## What the lead would change
- Relay outcomes, not progress: the lead passed on every lane turn note (owner, 2026-12-23); lanes report a merge, a failure or a decision.
- A review's reviewer figures are estimates until measured: the challenge's 82 %, 15 % and 22 % border figures were not borne out (measured 4.0 %, 9.0 %, 6.0 %).
- A side-track row names the files it may touch, so it never collides with a parallel companion task.
- A schema step that moves a preset into world data checks the seed-only default world too: #2144 left it without a kind table, so `--cover on` drew nothing until the re-render showed it (fixed 2026-12-23, `default_world`, #2149).
- Perf-gated cells: P1 carried twice; the next sprint either books a window on day 1 or drops the row.
## Next sprint
`docs/milestones/S-Instancing-3.md` (placeholder draft carrying P1 and S1; development pause from 2026-12-24)
