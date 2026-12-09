# S-GroundTex-2 report
Sprint: S-GroundTex-2 (2026-12-08 to 2026-12-09)   Signed off: owner, 2026-12-09 ("Close S-GroundTex-2 and mark BOTH O1 and O2 done", with Carbon, before this report)
## Exits
| # | Item | Mode | Final state | Gate result | Record |
|---|---|---|---|---|---|
| E1 | Normal options (O2) | R | done 2026-12-08 | num: option 1b 0.0 % of boundary pairs over 2/255 at every pair 10-11 to 16-17 (ramp and alpine), today 14-30 % (alpine), 20-48 % (ramp); +1,156 B per slot at 15 bit; option 3 fails (1.0-2.1 %); D1: 1b, 15 bit | SPIKE-158, #1935, #1936 |
| E2 | LOD-stable normals (O2) | X | done 2026-12-09 | num (PR body, the record): boundary pairs over inside-tile pairs matched by direction +0.4 and -2.0 points at 13-14, 14-15 (bar +1); +4.6 and +2.1 at 11-12, 12-13, quarantined and Tracked (owner accepted, 2026-12-09); cost: terrain pass +3.6 to +9.4 % at 12 of 13 poses, +15 % coast-west; goldens: the owner's /bless of 7 views x 2 adapters. Limits: the control changed after the first result (owner ruled); the four regions unmeasured (the mask harness is bench-only); look (bench sheet and flight) moves to S-GroundTex-3's owner look (Changes) | #1942 (844258cad), ADR 0137 |
| E3 | Climate at sea level (O2) | X | done 2026-12-09 | num: iso-line shift 0.58 m per level pair on the knee fixture (bound 5 m; before 1,418 m); CPU and shader 7e-6 K (bound 0.01 K); the owner's /bless of 10 orbit goldens. Limits: the fixture is a 1:1 coast, not a `lod-step` variant; on the gentle ramp the f16 step moves an iso-line about 8 m per pair | #1938, #1947 |
| E4 | Fine-channel atlas (O2) | X | done 2026-12-09 | num: atlas read equals the plane's at cell centres within the 8-bit half step (oracle 1.9e-6 of full scale, bound 1e-5 re-derived after a first run); deposit step 0.019 at 10/11 with the parent's 5 x 5 block (a 16-box mip failed: 0.370), 0.070 at 13/14 (bound 0.15) | #1941, #1943; SPIKE-156 section 11 (#1939) |
| E5 | Look reload (O1) | X | done 2026-12-09 | func: edit to new frame 122-138 ms on the RTX (bound 1 s); num: reloaded frame equals a fresh start (tested at tier C, the gate said B) | #1937 |
- Side track: S1 done (Opus challenge of the ground-class ADR; the owner answered its 2 blockers and accepted the revised draft, 2026-12-09; committed as ADR 0138 with S-GroundTex-3); S2 done (#1945, #1946). Side-track PRs merged: 2.
## Decisions
| # | Decision | Answered or default taken (date) | Outcome |
|---|---|---|---|
| D1 | E2's normal option | answered 2026-12-08 (owner, with Carbon) | option 1b at 15 bit; cost clause and morph fast paths added to E2 |
## Process
| Measure | Target | This sprint | Previous |
|---|---|---|---|
| Rules without a check | 0 | 0 (spec-lint and `cargo xtask plan` green on the close PR) | 0 |
| Most open decisions at once | at most 3 | 1 | 3 |
| Decisions defaulted against answered | - | 0 / 1 | 0 / 3 |
| Defaults fired against rows paused on silence | - | 0 / 1 (E2 paused for D1 under 1 day) | 0 / 0 |
| Unprefixed owner messages that changed the file | 0 | 2 (D1 with Carbon; E2's control and acceptance with Carbon) | 2 |
| Owner minutes per week | under 120 | unknown: not measured (two /bless runs, three Carbon-reviewed answer sets) | unknown |
| Looks judged by their date | all | 0 of 1: E2's look (bench sheet, flight) moves to S-GroundTex-3; goldens blessed 2026-12-09 | 1 of 1 |
| Rows run per exit against its park counter | within | within | within, except E2 |
| Records for every closed P row | all | n/a: no P rows | n/a |
| Planned against used lane-days | - | about 11 planned; about 1.5 used (three lanes, 2026-12-08 19:00 to 2026-12-09 07:00, spikes and crusader idle from about 22:40; the outboxes) | 9 / about 1.5 |
| Merged or run work `plan` did not see (from the third sprint on) | 0 | 1 PR outside any exit or side-track item, the lead's state PRs not counted (#1939, SPIKE-156 section 11, E4 support named only in E4's record) | 5 |
### Ground-textures measures (M1-M6)
| M | Target | This sprint |
|---|---|---|
| M1 defects by the tier that found them | 0 at the owner's look | review before push: E3 three (relief scale, lapse origin, G-RT fixture), E4 five (eviction tie, cross-face seam, quadrant above BOX_MAX_LEVEL, slot before free, failed-read state); the gate's CPU run on the real commit: E4's 16-box mip (0.370); tier C statistic: E2's coarse pairs; tooling: an invalid YAML `run:` (S2), a wrong-PID kill (explorer's message, 2026-12-09 05:01; the sprint notes); owner's look: 0 |
| M2 new WGSL with a compute-entry oracle | 100 % | E2 blend, E3 climate, E4 atlas each with an oracle (lanes' counts; no inventory) |
| M3 spec IDs before code | 100 % | IDs reserved before code for every row; text before code by the lanes' reports (E3, E5); not checked by commit order |
| M4 owner look rounds per outcome | <= 2 | O1 0 (E5 functional), O2 0 (E2's look moves to S-GroundTex-3; goldens blessed) |
| M5 days from a defect report to its stage | <= 1 | under 1 (E2's coarse pairs to the control's direction mix the same night) |
| M6 fixes that needed a re-bake or a store | 0 | 0 (MESH_VERSION 12, CLIMATE and CHANNEL_BLOCK versions re-key tiles only; no re-bake, no store write) |
## What the lead would change
- A seam statistic names its control's pair directions before the first run (E2's first control mixed rows and columns).
- A spike's wording for a new form is copied into the order with its unit ("a box of 16 cells"), not paraphrased (E4's 0.370; the lead's #222 misread too).
- A known-class prepush failure is cleared by the lead at the first rerun, not after three (lead's estimate: E2's prepush 11-13 and E3's tier C reruns, about 2 h).
- Kills check the PID's command line and folder first.
## Next sprint
`docs/milestones/S-GroundTex-3.md` (draft, lead, 2026-12-09; reviewed by Fable): O3 + O4.
