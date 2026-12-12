# S-GroundTex-5 report
Sprint: S-GroundTex-5 (2026-12-10 to 2026-12-12)   Signed off: owner, 2026-12-12
## Exits
| # | Item | Mode | Final state | Gate result | Record |
|---|---|---|---|---|---|
| E1 | Port: the function and M2 | X | done 2026-12-11 | 1.88-2.31 ms at the 10 non-alpine poses (gate 2.5); TEST-226 and E5-O5 bounds pass | #1990, #1992, #1996, #1997 |
| E2 | Per-pixel liquid | X | done 2026-12-11 | no node step at F9 27989; -0.046 ms; the lake bed restored by S3 (+0.007 ms) | #1993, #2008 |
| E3 | Texture packer and formats | X | done 2026-12-11 | REND-087 at most 2 % per set on the decoded pack (AO out of g); ADR 0140 accepted | #1988, #2000, #2001 |
| E4 | Look layers | P | parked E4-record.md | cost +0.84 to +1.68 ms; the cut +0.35 to +1.09 ms over the 13 poses, its layers alone +0.16 to +0.55 ms (gate 0.4; `e4-cost/cut-table.txt`); REND-083 (c) pass; no register step (shader-stats: 168 registers in every variant) | #2011 |
| E5 | M2 cuts | P | parked E5-record.md | alpine over 2.5 ms accepted until the per-tile flag (option A) | #2001 |
## Decisions
| # | Decision | Answered or default taken (date) | Outcome |
|---|---|---|---|
| D1 | Promote E4 and E5 | answered: park E4 (owner, 2026-12-11) | E4 and E5 parked |
| D2 | Material on by default, one /bless | carried (owner, 2026-12-12) with S5 and S8 | S-GroundTex-6's row 0: S5's table and cost cut, TEST-235's /bless, S8's switch |
## Process
| Measure | Target | This sprint | Previous |
|---|---|---|---|
| Rules without a check | 0 | 0 (the side-track cap is checked by plan; one owner exemption, 2026-12-12) | 0 |
| Most open decisions at once | at most 3 | 2 (D1, D2) | 2 |
| Decisions defaulted against answered | - | 0 / 1 (D1 answered; D2 carried) | 0 / 2 |
| Defaults fired against rows paused on silence | - | 0 | 0 / 1 |
| Unprefixed owner messages that changed the file | 0 | 0 (every change carries a `decision:` or owner line in `## Changes`) | 1 |
| Owner minutes per week | under 120 | unknown: two flights (2026-12-11) and the evening and morning decisions; not timed | unknown |
| Looks judged by their date | all | all: the flight (2026-12-11), the far-look sheets (2026-12-11 evening, answered 2026-12-12 morning) | 1 of 1 |
| Rows run per exit against its park counter | within | E4: 2 lane-days, parked at its counter; E5: within | within |
| Records for every closed P row | all | 2 of 2 (E4, E5) | 4 of 4 |
| Planned against used lane-days | - | planned 11, used about 7 (3 lanes, 2.5 days, about 2 h lost to a forced Windows restart) | 7 / about 2.5 |
| Merged or run work `plan` did not see | 0 | 0 (`cargo xtask plan` at the close) | 1 |

Side track: S1 to S8; 9 PRs merged (S1 #1989 #1986 #1995; S2 #2003; S3 #2008; S4 #2020; S6 #2012; S7 #2015; the rows #2013 #2017 not counted); S5 (#2019) and S8 (#2021) carried.
### Ground-textures measures (M1-M6)
| M | Target | This sprint |
|---|---|---|
| M1 defects by the tier that found them | 0 at the owner's look | tier A/B and CI: TEST-232's layer-sum oracle on S5's ninth slot, TEST-226's undecided pose (S5); review: numerics' seam at a rank swap in S5's first cut, the verifier's BUILD-001 layering (S4); lead's and lanes' sheets: the 300 km teal (D2's far views, before the owner); owner's look: 1 correctness defect, the lake grass I1/I2 from E2 (fixed in S3), plus the F9 chessboard (fixture, pre-existing) and the alpine pits (E4's spike only) |
| M2 new WGSL with a compute-entry oracle | 100 % | lanes' counts: E1 (TEST-232), E2 (TEST-233), S3 (the lake term's tier-B probe), S5 (TEST-232's re-derived bounds); not audited by the lead |
| M3 spec IDs before code | 100 % | 100 %: REND-090 to 093, TEST-231 to 236, BUILD-092 and 093, GEN-223, ADRs 0140 and 0142 reserved before their code |
| M4 owner look rounds per outcome | <= 2 | O5: 2 (the flight of 2026-12-11; the far-look sheets of 2026-12-11 evening, answered 2026-12-12 morning) |
| M5 days from a defect report to its stage | <= 1 | under 1: I1/I2 (reported 2026-12-11 morning, attributed 15:45), finding 1 (15:22), the 300 km teal (17:10 to 18:26), S5's seam (same hour) |
| M6 fixes that needed a re-bake or a store | 0 | 0 (all at serve time or in shaders and tables) |
## What the lead would change
- Gate a P row's cost before its look work: E4 spent its stills on a build that failed 0.4 ms by 2-4x; a cost-first window would have saved a day.
- Draw far views (300 km and orbit) before a default switch, not at the switch: the material table's missing forest and narrow grass band showed only at D2.
- One tier-C slot serialised three lanes for hours on 2026-12-11/12; a load-sensitive test (the flicker settle) failed three prepushes. Keep known local classes current, and check a prepush's failure class before rerunning the whole tier.
- Side-track caps exist for load balance while exits are open; at a close with every exit settled they should not block.
Epic: ground-textures O5 stays open (D2's default switch, the cost levers and the far tone continue in S-GroundTex-6).
## Next sprint
`docs/milestones/S-GroundTex-6.md`: D2 carried as row 0; the 80 B spill fix and the per-tile flag (E1), the height blend (E2), the far vegetation tone (E3), the flight replay scene (E4), displacement research (E5); the owner's look 2026-12-12 evening.
