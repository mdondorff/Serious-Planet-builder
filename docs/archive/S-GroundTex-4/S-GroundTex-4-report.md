# S-GroundTex-4 report
Sprint: S-GroundTex-4 (2026-12-09 to 2026-12-10)   Signed off: owner, 2026-12-10 ("decision: D1 = promote both E1 and M2 into O5. Please close S-GroundTex-4", with Carbon)
## Exits
| # | Item | Mode | Final state | Gate result | Record |
|---|---|---|---|---|---|
| E1 | Spill-free material function (O3) | P | promoted E1-record.md | num: the function alone 2.20-5.84 ms spill-free, 0.79-2.08 ms generated per body (bar 0.6: missed); 0.59-1.06 ms inside E4 with front to back; per-node ceiling 2.02-5.34 ms rules out per-node responses; TEST-226 bounds held (weights 4.0e-7, top two 9.2e-7) | SPIKE-161 (#1971, #1974, #1985) |
| E2 | Terrain overdraw (O3) | P | promoted E2-record.md | num: shaded fragments a pixel 1.33-2.53 today, 1.01-1.03 front to back at all 13 poses; terrain pass without the material at alpine-30m 3.33 -> 2.21 ms (-34 %, bar -20 %); terrain pass -11 to -42 %; 13 stills byte-equal on WARP and the RTX | SPIKE-162 (#1975, #1977); the change #1982 merges on its own |
| E3 | M2's cost ladder (O4) | P | promoted E3-record.md | num: bench 8.33 -> 3.39 ms (-59 %); 13 poses 2.52-5.98 ms against REND-088's 1.0 (missed); REND-081 to 086 no worse; rock drift +1.94 % after the mean-tilt fix; a shared up-plane normal bug found and fixed (F0) | SPIKE-160 (E3 sections, #1984) |
| E4 | E1 and M2 together (O3, O4) | P | promoted E4-record.md | num: all ground shading 2.11-2.44 ms at the 10 non-alpine poses, alpine 2.65-3.39 (gate 2.5 after D2); look: bench sheet, descent strips, orbit, 13 stills, the owner's flight ("generally positive and promising"); gloss found in the stills and fixed at the source before sign-off | sgt4-e4 (#1978, #1985) |
- Side track: S1 (the 0.1 ms off-path residual) not measured, dropped (superseded by E1's generated form). Side-track PRs merged: 0.
## Decisions
| # | Decision | Answered or default taken (date) | Outcome |
|---|---|---|---|
| D1 | Promote E1, E3 (and E2) into O5 | answered 2026-12-10 (owner, with Carbon) | E1 and M2 promoted; E2 promoted separately the same day |
| D2 | E1 + M2 over 2.0 ms | answered 2026-12-10 (owner, with Carbon) | A: REND-044 2.5 ms, 0.5 ms from BUDG-002's headroom (3.1 -> 2.6); B+, C, D rejected |
## Process
| Measure | Target | This sprint | Previous |
|---|---|---|---|
| Rules without a check | 0 | 0 (spec-lint and `cargo xtask plan` green on the close PR) | 0 |
| Most open decisions at once | at most 3 | 2 | 3 |
| Decisions defaulted against answered | - | 0 / 2 | 0 / 3 |
| Defaults fired against rows paused on silence | - | 0 / 1 (E4 started early on the owner's word) | 0 / 1 |
| Unprefixed owner messages that changed the file | 0 | 1 (Carbon's morning review: E1's check, E3's steps, D2 held) | 2 |
| Owner minutes per week | under 120 | unknown: not measured | unknown |
| Looks judged by their date | all | 1 of 1 (E4, 2026-12-10, before 12-16) | 2 of 2 |
| Rows run per exit against its park counter | within | within (E1 about 1, E3 about 1.5 of 2 lane-days) | within |
| Records for every closed P row | all | 4 of 4 | 1 of 1 |
| Planned against used lane-days | - | 7 planned; about 2.5 used (three lanes, 2026-12-09 23:00 to 12-10 22:00, 4 h lost to a Windows restart) | 10 / about 1 |
| Merged or run work `plan` did not see (from the third sprint on) | 0 | 1 run: spikes' B+ design note for D2 (a file, no PR) | 5 |
### Ground-textures measures (M1-M6)
| M | Target | This sprint |
|---|---|---|
| M1 defects by the tier that found them | 0 at the owner's look | oracles: E3's up-plane normal turn (F0, twin and WGSL), E2's lavapipe order difference (CI, being diagnosed); review: E2's research-review not ready (4 gaps); lead's look of stills: E4's gloss (fixed before the flight's sign-off); owner's look: 2 F9 items, both O5 (per-node liquid, a smooth circular rock edge at 2.5 m) |
| M2 new WGSL with a compute-entry oracle | 100 % | E1 (SM-O4, SM-O5), E2 (O1-O3), E3 (E5-O5); lanes' counts |
| M3 spec IDs before code | 100 % | SPIKE-161, SPIKE-162, REND-089, TEST-230 reserved before code |
| M4 owner look rounds per outcome | <= 2 | O3 and O4: 1 (E4) |
| M5 days from a defect report to its stage | <= 1 | under 1 (the gloss: found 19:55, fixed at M2's roughness 20:40) |
| M6 fixes that needed a re-bake or a store | 0 | 0 |
## What the lead would change
- Hold every lane before the owner may fly: the flight ran under two lanes' tier-C prepush, so its stutters can't be attributed (the owner: lane load is the likely cause; the next flight runs under a 'quiet' status).
- A window's close kills the run's script first, then its children, checked by a process list (spikes' leftover script tripped crusader's gate).
- A cost ladder starts with "specialize per body" and the draw order: both came from Carbon's review and E2, and cut more than the planned steps.
- Compare against the right budget: the lead set the terrain pass against BUDG-002's 5.0 ms, which also holds water and shadows (Carbon caught it).
## Next sprint
`docs/milestones/S-GroundTex-5.md` (opened 2026-12-10 on the owner's word; no Fable round, owner)
