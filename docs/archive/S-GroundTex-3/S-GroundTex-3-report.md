# S-GroundTex-3 report
Sprint: S-GroundTex-3 (2026-12-09 to 2026-12-09)   Signed off: owner, 2026-12-09
## Exits
| # | Item | Mode | Final state | Gate result | Record |
|---|---|---|---|---|---|
| E1 | Atlas hygiene (O3) | X | done 2026-12-09 | num: loads per fragment 8 and 4 (main 16 and 8); `probe_atlas` bit-equal in 1,950 cases, the quadrant alone at morph 1 (declared); plan 0.003-0.006 ms (bound 0.5); RTX first plan (826-928 ms) moved to `Prefetch` jobs, settled 0.17-0.23 ms. Limit: RTX figure from the stills, not an in-window p99 (tracked) | #1959, #1960 |
| E2 | Material table and point query (O3) | X | done 2026-12-09 | num: weights bit-identical on 1 and 8 threads, two orders, a forgetting cache, edit and revert; break-up no step over 2e-3 at 1 cm across planes, face edges, corners, cells; zero sum gives the fallback, sums within 1e-12. Cost about 80 us a direction (reported) | #1955, ADR 0138 |
| E3 | GPU material function (O3) | X | done 2026-12-09 | num: hashes and cells bit-exact, octave and break-up 1.2-1.8e-7 (bound 2e-6), weights 1.19e-6 (bound 1e-4) on WARP and RTX; func: off moves no golden. Cost on: +14.6 to +36.6 ms of the terrain pass against the 2.0 ms share (reported, not gated); the weight array about 60 %. TEST-226's offset bound moved 1e-2 -> 2e-2 cells after measuring | #1964, #1965 |
| E4 | Rock and grass requirements (O4) | R | done 2026-12-09 | num: REND-081 to 088 with today as baseline; today passes repetition, crest flips, continuity; fails stretch (1.92), the edge, bedding, drift (-6.6 %), cost; two metrics revised after failing their controls | SPIKE-159 (#1954) |
| E5 | Rock and grass methods (O4) | P | parked E5-record.md (owner's look 2026-12-09) | num: both pass 081 and 086; M2 passes 082 (0.009-0.020), M1 fails it (0.22-0.47); both: 083 (a) 12.6 deg (the table's band, not the method's), 084 max over 1.2x in 7 of 36, 085 not testable (no bedded set), 087 rock M1 +2.74 %, M2 +2.01 % (bar 2 %); 088 (a) M2 24 samples outside the cube-edge band, M1 32-64; 088 (b) against 1.0 ms: #231 over the off frame at five 30-degree poses M1 +4.3 to +8.7, M2 +6.0 to +12.4 ms; #233's split in its own window, mean M1 6.18, M2 7.86, M2 2.27 ms left with all six parts off; #233's M2 no-cut runs are 10-34 % below #231's (cone 13.84 -> 9.12 ms), unexplained, so the split compares only within its window; look-review: M1 four grid findings, M2 none. M2 carried to S-GroundTex-4 E3 | SPIKE-160 (`spike/e5-methods` c2bbdb059) |
- Side track: S1 done (note 2026-12-09-s1), S2 done (look pass, owner 2026-12-09), S3 done (#1953, 5 sets, 90 MB). Side-track PRs merged: 1.
## Decisions
| # | Decision | Answered or default taken (date) | Outcome |
|---|---|---|---|
| D1 | Accept the revised ground-class ADR | answered 2026-12-09 (owner) | ADR 0138 accepted; E2, E3 ran |
| D2 | E4's bars for the O4 gate | answered 2026-12-09 (owner, with Carbon) | REND-081 split (1.25; 1.75 worst, 1.50 mean); 083 (b) islands 1-2 m, (c) to O5; six as proposed |
| D3 | The local asset library | answered 2026-12-09 (owner) | ADR 0139; fetched (S3) |
## Process
| Measure | Target | This sprint | Previous |
|---|---|---|---|
| Rules without a check | 0 | 0 (spec-lint and `cargo xtask plan` green on the close PR) | 0 |
| Most open decisions at once | at most 3 | 3 (at opening) | 1 |
| Decisions defaulted against answered | - | 0 / 3 | 0 / 1 |
| Defaults fired against rows paused on silence | - | 0 / 1 (E5 paused for D2 under 1 day) | 0 / 1 |
| Unprefixed owner messages that changed the file | 0 | 2 (D2 with Carbon; D3's fetch approval) | 2 |
| Owner minutes per week | under 120 | unknown: not measured | unknown |
| Looks judged by their date | all | 2 of 2 (S2 passed; E5 parked) | 0 of 1 |
| Rows run per exit against its park counter | within | within (E5: two methods, one split) | within |
| Records for every closed P row | all | 1 of 1 (SPIKE-160) | n/a |
| Planned against used lane-days | - | 10 planned plus E5's rows; about 1 used (three lanes, 2026-12-09) | about 11 / 1.5 |
| Merged or run work `plan` did not see (from the third sprint on) | 0 | 5: #1951 (ADR 0138 erratum); orders #231, #233 (crusader's E5 cost runs) and #232 (explorer's E5 break-up and oracle), not in E5's lane cell; #1967 (BUILD-062 agent guard, the owner's companion work, `Sprint: companion`) | 1 |
### Ground-textures measures (M1-M6)
| M | Target | This sprint |
|---|---|---|
| M1 defects by the tier that found them | 0 at the owner's look | review before code: E2 three HIGH (spec-guardian), F1-F9 (numerics); tier A/B controls: E4's two metrics failed their controls and were revised; oracles: E5-O5 (the turn of the up plane, constant turns, the normal bound); bounds moved after a result: E1 (morph 1), E3 (TEST-226 offset); tooling: prepush load failures; owner's look: 0 (S2 passed) |
| M2 new WGSL with a compute-entry oracle | 100 % | E1 (`oracle_atlas`), E3 (TEST-226), E5 (E5-O5); lanes' counts, no inventory |
| M3 spec IDs before code | 100 % | IDs reserved before code for every row; text before code except E1 (written after its first commit, disclosed in #1960) |
| M4 owner look rounds per outcome | <= 2 | O3 0 (off by default), O4 1 (E5, 2026-12-09) |
| M5 days from a defect report to its stage | <= 1 | under 1 (E3's cost profile into the next draft; M1's grid attributed to the maps' mean tilt the same night) |
| M6 fixes that needed a re-bake or a store | 0 | 0 (bundle formats 3 and 2 record the material hash; no re-bake, no store write) |
## What the lead would change
- A cost bar per part before a function's first run: E3's cost was reported only and came in 7-18x over its share; S-GroundTex-4 gates each part.
- An outside review's numbers checked against main before they change a draft (a pre-fix off-run figure reached two reviews).
- One GPU-tier prepush at a time across lanes: tonight three reruns failed in known load classes while two lanes ran together.
- A P row's lane cell names every lane its orders use (E5 used crusader and explorer).
## Next sprint
`docs/milestones/S-GroundTex-4.md` (opened 2026-12-09; reviewed by Fable and twice by Carbon)
