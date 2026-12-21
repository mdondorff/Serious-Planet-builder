# S-Erosion-10 report
Sprint: S-Erosion-10 (2026-12-17 to 2026-12-21)   Signed off: owner, 2026-12-21
## Exits
| # | Item | Mode | Final state | Gate result | Record |
|---|---|---|---|---|---|
| E1 | Local relief stage on the CPU (ADR 0144 points 1-7, 9) | X | done 2026-12-19 | all func gates met (twin TEST-244, bounds GEN-203, reach STRM-034, alignment and modulation per the 2026-12-18 Changes) | #2069, #2070, #2073, #2084, #2086, #2089, #2090 (7 PRs; #2084 is test-harness dedup) |
| E2 | Band-limited tiles, morph, cutover, recipe-weight break-up | X | done 2026-12-21 | num: tile generation (TEST-248, final head 833587c6, stamps micro+break-up) 12-17 -18.0 % / -20.7 %, 14-17 +5.1 % / +4.1 % (1T / 20T) vs +25 %: met; num: frame time REND-077 mean +3.0 % (-4.4 to +8.8 %), every pose <= 10.1 ms of 16.6: met (lead); num: streaming lag -> TEST-252, earth against no relief on 9 land poses (owner, 2026-12-21): field builds 0, residencies and capped equal, submitted equal, requests +0.10 % (<= +0.5 %), completed +0.61 % (<= +2 %, E2 only): met on 33c08384d (verifier; #2105 merging); frozen baseline guards later sprints; func: L/L+1 continuity (LOD-015, TEST-247): met, CI green on 833587c6; func: 1.8 m precision far out (TEST-247): met, CI green on 833587c6; func: LOD-012 held-back alpine 1/40 (67 L21 leaves, one pose), piedmont 2/40, hills and coast 0/40 against 0 regressions: exception (owner, 2026-12-21); deviation bound GEN-237: 0 of 3,978,000 points outside; look: accepted, better than main, not perfect, no named fault (owner, 2026-12-21) | #2094-#2096, #2103-#2107; golden blessed (owner, 2026-12-21); perf `lanes/digest/sprints/S-Erosion-10/perf-e2/` |
| E3 | Alpine <= 2.5 ms shader levers | P | parked 2026-12-20 | not run (owner) | `docs/archive/S-Erosion-10/E3-record.md` |

- E1: river lines deferred to parking (owner, 2026-12-19); relief is not yet 0 on river lines.
- Named limits (E2): the lit-plan assembly still exists twice (window and `litperf`; S-Instancing-1 X0) (the shared frame step VIEW-038 merged in #2106, 2026-12-21); cold field build 2.1 s -> 3.3 s once per revision (S-Instancing-1 X0); held-back on real regions is a local tier-C run (needs the region bake); the alpine low-sun golden stops at L16, so micro octaves are band-limited out of it.
## Decisions
| # | Decision | Answered or default taken (date) | Outcome |
|---|---|---|---|
| D1 | Accept ADR 0144 | answered (owner, 2026-12-17) | accepted |
| D2 | Method per recipe | answered (owner, 2026-12-20) | stamps rock (wider ramp, break-up 8 deg), noise meadow with micro (slope floor 0.5, min wavelength 1.5 m, gain 0.55; #2104) |
## Process
| Measure | Target | This sprint | Previous |
|---|---|---|---|
| Rules without a check | 0 | 0 (spec-lint, 851 requirements) | 0 |
| Most open decisions at once | at most 3 | 2 in the sprint file; 5 answer lines in the E2 stop-gate review file | 0 (8 in a review file) |
| Decisions defaulted against answered | - | 0 / 2 | 0 / 10 |
| Defaults fired against rows paused on silence | - | 0 | 0 |
| Unprefixed owner messages that changed the file | 0 | 3 (E3 parked and E2 break-up 2026-12-20; LOD-012 "fix in the change" 2026-12-21); the streaming-lag gate and the LOD-012 exception came as `decision:` lines | 2 |
| Owner minutes per week | under 120 | unknown: one partial flight, two sheet looks, four restarts for the perf window, one bless; not timed | unknown |
| Looks judged by their date | all | all (E2 judged 2026-12-21, two days before 2026-12-23) | all |
| Rows run per exit against its park counter | within | E1 7 PRs against "PRs 3 -> carried": over (owner kept it); E2 about 4 lane-days against 2: over (cutover, break-up, field bug, LOD fix); E3 0 | within |
| Records for every closed P row | all | 1 of 1 (E3, parked) | 1 of 1 |
| Planned against used lane-days | - | planned 6; used about 8: carbon about 6 (executed E1 and E2; the sprint file's Lane cells read `lead (opus)`), lead subagents about 2 (TEST-252, frame step, perf) | 6 / 3 |
| Merged or run work `plan` did not see | 0 | 0: 13 companion PRs merged (#2071, 2072, 2074, 2075, 2077, 2078, 2080-2083, 2085, 2098, 2099) and draft #2100, all on `ag2/*` with `Sprint: companion` (BUILD-087) | 0 |

Side track: S1 prepush speed-up done (#2093; 37.2 -> 13.6 min on a render diff). Companion 4B (#2085) CI rebalance.
## Process review
- CI median per job (`cargo xtask ci-stats`, 2026-12-21, last 20 main runs; 7 code runs, 13 docs): docs 1.1 min; determinism 0.2; linux A+B 9.8 / 9.4 / 15.5, C 10.3, build 6.8; windows A+B 10.6 / 10.2 / 18.2, C 9.0 / 15.6 / 10.2 / 11.4, build 14.4.
- 4B (#2085) cleared windows A+B 2/3 (18.1 -> 10.2) and cut 3/3 (22.6 -> 18.2); BUDGET EXCEEDED: windows A+B 3/3 18.2 min > 16 min stays a Tracked item in `docs/status.md`.
## What the lead would change
- A harness must drive the product's own loop: the relief timing passed while the viewer rebuilt the field per call (found in the owner's flight). TEST-252 and the frame step close it; new perf or count harnesses reuse `Rig`, never a test-side loop.
- A count gate needs a sensitivity check: TEST-252's first path flew over sea floor, where relief cannot act, and passed trivially.
- A tolerance against a moving baseline ratchets: count gates compare with a frozen recorded file, re-recorded only on an owner decision line; allowances are one-time and per exit.
- A gate brief names the comparison, not only the file: TEST-252 first compared each world with its own post-E2 run.
- Read every gate cell against the evidence before calling it met: the lead read LOD-012's held-back share against TEST's older bar, not E2's "0 regressions", and corrected it the next morning.
- Perf windows start right after a true restart with fans at max: the CPU passes then and throttles within minutes (preflight refused 4 times on 2026-12-20/21). Write it as a learning; the agent-guard stale-holder bug is S-Instancing-1 S1.
- Lane cells name the executor: E1 and E2 read `lead (opus)` but carbon executed them.
## Next sprint
`docs/milestones/S-Instancing-1.md`

