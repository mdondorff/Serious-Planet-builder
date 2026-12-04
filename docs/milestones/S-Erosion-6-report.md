# S-Erosion-6 report
Sprint: S-Erosion-6 (2026-12-02 to 2026-12-04)   Signed off: owner, 2026-12-04 (`Decision: close`, in chat)
## Exits
| # | Item | Mode | Final state | Gate result | Record |
|---|---|---|---|---|---|
| E1 | O3: edge-directed read and coordinate warp | P | parked E1-record.md | 2 rounds; sanity bars pass; round 2's sub-tile read leaves hard ledges on slopes; not flown | `S-Erosion-6/E1-record.md` |
| E2 | O3: learned directional read (RAISR, 3DEP 1 m) | P | parked E2-record.md | 2 rounds; sanity bars pass; held-out gain 0.9-1.6 %; bar 7 rises (hills x4, coast x6): a sharpener of K7's steps | `S-Erosion-6/E2-record.md` |
| E3 | O3: conditioned smoothing and creases, the shootout | P | promoted E3-record.md (e3p; the port is S-Erosion-7's) | sanity bars pass; bar 7 7.3 / 5.5 / 11.5 / 9.9 against main's 39 / 14 / 80 / 19; the owner's flight (2026-12-03): e3p the pick, "in essence just blurring main" | `S-Erosion-6/E3-record.md` |
| E4 | O7: tight LOD height bounds | X | done 2026-12-04 (#1803, #1817, merged on the owner's word) | bars met; the owner's flight found gentle ground held back; the follow-up widened the tight paths: 0 held back on the owner's poses (replay rule) | - |
| E5 | O5: live-editable lake shores | X | carried S-Erosion-7 | #1808 merged (codec C, owner); the owner's flight found edits outside the bowl dry and a sea-level tint; the follow-up #1818 floods through edited cells and tints by the lake (the owner's bay and channel flood, replay rule), its merge waits for the owner's `/bless` of one water golden | - |
- Side track: S1 done (#1809, variant labels on look-compare stills); S2 done (#1816, the viewer debug overlay with label and build).
- Named limits: e3p's 6 m creases barely show (the S-Erosion-7 roughness pass); frame-27391's straight baked shore cut and frame-25415's sawtooth (the 32 x 32 node mask) predate E4 and E5 and stay parking items; E5's codec 4 still writes unread bowl rows (dropped with O8's schema).

## Decisions
| # | Decision | Answered or default taken (date) | Outcome |
|---|---|---|---|
| D1 | E1-E3's bars | answered (owner, 2026-12-02, five adjustments) | six sanity bars, the water halo, relief, bar 7 reported |
| D2 | E2's training DEMs | answered (owner, 2026-12-02) | 3DEP 1 m, downloaded by the lead |
| D3 | O3's next step | answered (owner, 2026-12-03): C+ | no K7 re-bake; e3p ported in S-Erosion-7 with one bounded roughness pass; O2 dropped in the epic |

## Process
| Measure | Target | This sprint | Previous |
|---|---|---|---|
| Rules without a check | 0 | 8 of 18 routing rules are judgement only | 8 of 18 |
| Most open decisions at once | at most 3 | 3 (D1-D3, 2026-12-02) | 2 |
| Decisions defaulted against answered | - | 0 against 3 | 0 against 3 |
| Defaults fired against rows paused on silence | - | 0 against 0 | 0 against 0 |
| Unprefixed owner messages that changed the file | 0 | 3 (D2, D3 and S2 taken from plain chat lines, each logged in Changes or the side track) | 0 |
| Owner minutes per week | under 120 | unknown: not timed; an evening flight with 20 stills, three reviews | unknown |
| Looks judged by their date | all | all, four days early (the owner's flight on 2026-12-03) | 1 of 1 |
| Rows run per exit against its park counter | within | E1, E2, E3: 2 rounds each; E4, E5 within lane-days | within |
| Records for every closed P row | all | 3 of 3 | 1 of 1 |
| Planned against used lane-days | - | planned about 12; used about 12 in two and a half days | 5 against 3 |
| Merged or run work `plan` did not see | 0 | 0 | 0 |
- PRs merged in the sprint: 20 (#1798-#1817; 5 code: #1803, #1808, #1809, #1816, #1817; 15 docs and spike), 0 reverted.
- Sources: the sprint file, `cargo xtask plan`, the lanes' outboxes, `gh pr list`, the flight sheet `look-S-Erosion-6-flight.md`.

## What the lead would change
1. Fly early: the owner's flight two days ahead found what no bar caught (held-back gentle ground, edits outside the bowl, the sea-level tint).
2. Test through the real path: TEST-185 passed on a synthetic bowl and asserted the very behaviour the owner flagged.
3. Make bundles say which build flew: the working-dir `commit` misled one lane for an hour (fixed by S2).
4. Take times from the clock: the lead stamped messages and order files ahead of the real time several times.
5. Queue heavy jobs: three lanes' tests at once made a tracked test time out (rule 9).

## Next sprint
Draft: lanes digest `sprints/S-Erosion-7-draft.md`.
