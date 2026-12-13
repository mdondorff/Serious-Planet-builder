# S-GroundTex-6 report
Sprint: S-GroundTex-6 (2026-12-12 to 2026-12-13)   Signed off: owner, 2026-12-13
## Exits
| # | Item | Mode | Final state | Gate result | Record |
|---|---|---|---|---|---|
| D3 (row 0) | Material on by default (carried D2) | - | done 2026-12-12 | TEST-235's 12 goldens blessed by the owner; no other golden moved | #2025, #2027, #2028, #2029 |
| E1 | M2 cost levers: the spill fix and the per-tile flag | P | promoted E1-record.md | spill fix -0.14 to -0.26 ms at 13 poses (0 B local memory); flag pixel-identical at 13 poses, -0.4 to -0.5 ms where ground is one material; with E2 12 of 13 poses within 2.5 ms, alpine-30m 2.92 (named limit) | #2038 |
| E2 | Height blend alone | P | promoted E2-record.md | alone +0.20 to +0.39 ms (gate 0.15); with E1 net -0.08 to -0.31 at all 13 poses; owner's flight: "Alpine low: looking correct"; look on launch B; REND-083 (c) and no pop at LOD 6.5-8 deferred to the port; cost exception accepted (owner, 2026-12-13) | #2038 |
| E3 | Far vegetation tone | P | promoted E3-record.md | the diffuse factor (normal length; Grass004 0.68) named; the fix removes 67 % (3,000 km) and 76 % (alpine 300 km) of the shift; owner's flight; port entry criteria: far_g in the uniform, 13 poses within 2.5 ms, REND-087 on the mix | #2036 |
| E4 | Flight replay scene for P1/P2 | X | done 2026-12-13 (named limit) | the owner's path end to end on the RTX (3,260 frames, height field matched); P2 first plan 25.2 s, P1 generation throughput (11 in flight, 23,450 queued); the 10 % gate not applicable (no exact plan at the first pose; owner, 2026-12-13) | #2032, #2037, #2039 |
| E5 | Displacement research (SPIKE-164) | R | parked E5-record.md | Decision: reject (park); no other renderer needed for vertex displacement | #2034 |
## Decisions
| # | Decision | Answered or default taken (date) | Outcome |
|---|---|---|---|
| D1 | Promote E1, E2, E3 | answered (owner, 2026-12-12): E3 into the port; "promote both" for E1 and E2 | E1, E2, E3 promoted; E1's alpine-30m 2.92 ms and E2's cost exception accepted (owner, 2026-12-13) |
| D2 | Renderer decision from E5 | dropped with E5's park (2026-12-12) | no switch |
| D3 | Material on by default | answered (owner, 2026-12-12) | done (#2027) |
## Process
| Measure | Target | This sprint | Previous |
|---|---|---|---|
| Rules without a check | 0 | 0 | 0 |
| Most open decisions at once | at most 3 | 3 (D1, D2, D3) | 2 |
| Decisions defaulted against answered | - | 0 / 3 (D2 dropped) | 0 / 1 |
| Defaults fired against rows paused on silence | - | 0 | 0 |
| Unprefixed owner messages that changed the file | 0 | 0 | 0 |
| Owner minutes per week | under 120 | unknown: morning decisions, the /bless, two evening flights; not timed | unknown |
| Looks judged by their date | all | all (E2, E3 flown 2026-12-12 evening) | all |
| Rows run per exit against its park counter | within | within (E1 about 8 h, E2 about 5 h, E3 about 4 h) | within |
| Records for every closed P row | all | 3 of 3 (E1, E2, E3) plus E5's R package | 2 of 2 |
| Planned against used lane-days | - | planned about 1.5 (3 lanes, 20 h); used about 1.5 | 11 / about 7 |
| Merged or run work `plan` did not see | 0 | 0 (`cargo xtask plan` at the close) | 0 |

Side track: S1 to S3 done (#2024, #2025, #2027, #2028, #2029).
### Ground-textures measures (M1-M6)
| M | Target | This sprint |
|---|---|---|
| M1 defects by the tier that found them | 0 at the owner's look | review: numerics' seam at a rank swap (S5's first cut), the share-cut bound; tier A/B: TEST-226's undecided pose, TEST-232's ninth slot; CI: gpu_water_coverage timeouts (S3); owner's look: the shore golden's shallow-water band (parked), the E3 binary's resize freeze (not reproduced) |
| M2 new WGSL with a compute-entry oracle | 100 % | lanes' counts: the ratio fade (TEST-232), the flag (tier-C on/off), E2's twin values; not audited by the lead |
| M3 spec IDs before code | 100 % | 100 %: SPIKE-164, BUILD-094, TEST-237 reserved at the open |
| M4 owner look rounds per outcome | <= 2 | O5: 1 (the evening flight) |
| M5 days from a defect report to its stage | <= 1 | under 1 (the shore band, the 300 km tone, P1/P2) |
| M6 fixes that needed a re-bake or a store | 0 | 0 |
## What the lead would change
- One tier-C slot and one RTX window for three lanes serialised the day; four timing runs were spoiled by overlapping load, one by the lead's own cargo. Check the outboxes before any cargo, the lead included.
- A PR opened before a sprint opens cannot name the new sprint's rows (pr-gate reads the base); reopen early.
- Flight notes plus one comparison still replaced most rendered stills at the owner's request, which freed the GPU for timing; keep that as the default for look rows.
- F9 bundles now record the launch's regions, look and pack (#2037): a replay needs no launch line next time.
## Next sprint
none drafted by this lead: from 2026-12-13 Antigravity leads and drafts the next sprint (owner, 2026-12-12); the parking list's "Next sprint" holds the E1/E2/E3 port, the shallow-water overlap with one TEST-235 re-bless, and the material function's per-node pruning.
