# S-GroundTex-1 report
Sprint: S-GroundTex-1 (2026-12-07 to 2026-12-08)   Signed off: owner, 2026-12-08 ("Please close the current sprint and draft and open the next", an order given before this report; look on the bench sheet: "I think this is fine")
## Exits
| # | Item | Mode | Final state | Gate result | Record |
|---|---|---|---|---|---|
| E1 | Material bench (O1) | X | done 2026-12-08 | func: WARP (CI) and RTX: every E1 test passes (306 of 317; the rest 10 older golden mismatches, same at a9af0ceb6, 1 known gpu_skeleton timeout); num: decode exact, weights, octave, views within the spec deltas' bounds | #1906, #1912, #1915, #1921 |
| E2 | Baseline and adapter facts (O1) | X | done 2026-12-08 | num: 13 + 9 poses at 1440p; map 1.2-2.9 ms, layer 1 0.55-5.4, span 4.2-11.3; 9 of 268 flagged under the owner's floor (6 layer 1 or scene_copy, tracked; 3 re-timed, pass); BC on RTX, WARP, lavapipe. Limits: sea only at the horizon; 2 windows against 1; the map moved +9.3 / +11.3 % between windows (good to 0.1 ms) | `lanes/digest/sprints/S-GroundTex-1/e2-baseline.md`; #1916, #1917, #1923, #1924 |
| E3 | The LOD seam's cause (O2) | R | done 2026-12-08 | func: 20-39 % of level-boundary pixel pairs over 2/255 at levels 12-16; a 1.6 km stencil takes levels 12-17 to the floor (0.0 % near, 0.0-0.6 % mid; on/off). Limit: reproduced on the rough ramp (#1912), not the smooth `lod-step` (Changes); fix stage: the tile packer's normals (C2) and the morph blend | SPIKE-157, #1908 |
| E4 | Inputs at fixed scales (O2) | R | done 2026-12-08 | num: climate iso-line shift 434 m-1.4 km per level pair (alpine product form), 2-67 m on `lod-step`; deposit and fill decimated above level 14 (p95 3.2 m at 13, 6.0 m at 11, 7.2 m at 10); bilinear 0.80 cells, B-spline overshoot 0.39. Limits: terrain-gated bounded only; cells 659 / 82.4 m, not 814 / 102 (Changes) | SPIKE-156, #1907, #1920 |
| E5 | The bench's channels reach the GPU (O2) | X | done 2026-12-08 | num: tier-A round trip, decoded codes equal the stored ones; func: `--channels on` opens the bench | #1910, #1913 |
- Side track: S1 done (#1923); S2 not run, copied into S-GroundTex-2; S3 done (#1928, #1930). Side-track PRs merged: 3.
## Decisions
| # | Decision | Answered or default taken (date) | Outcome |
|---|---|---|---|
| D1 | The ground share of BUDG-002 | answered 2026-12-08 (owner) | 2.0 ms of per-pixel ground shading replaces REND-044's 1.5 ms; terrain share stays 5.0 (S3) |
| D2 | BC7 or an RGBA8 fallback | answered 2026-12-08 (owner) | BC7 required; BC on all three adapters, no decode fallback needed |
| D3 | Fixed-scale read form | answered 2026-12-08 (owner) | T0 in the climate block; deposit, fill, erosion depth via a per-view atlas (conditions in the sprint notes) |
## Process
| Measure | Target | This sprint | Previous |
|---|---|---|---|
| Rules without a check | 0 | 0 (spec-lint and `cargo xtask plan` green on the close PR) | 0 |
| Most open decisions at once | at most 3 | 3 | 0 |
| Decisions defaulted against answered | - | 0 / 3 | 0 / 3 |
| Defaults fired against rows paused on silence | - | 0 / 0 | 0 / 0 |
| Unprefixed owner messages that changed the file | 0 | 2 (D1, D2 and E2's gate in one message; D3 in another; both via Carbon, recorded as owner) | 1 |
| Owner minutes per week | under 120 | unknown: not measured (one review file, one look, one /bless) | unknown |
| Looks judged by their date | all | 1 of 1: the bench sheet (`look/sheet-material-bench.png`, no `look:` gate), 2026-12-08 against 12-13; look-review named the SPIKE-157 grid | all 3 |
| Rows run per exit against its park counter | within | within, except E2: 2 windows against 1 (the second a 5-minute re-time at the owner's word) | within |
| Records for every closed P row | all | n/a: no P rows | all |
| Planned against used lane-days | - | about 9 planned (E1 3, E3 2, E4 2, E5 2) plus 1 window; about 1.5 used (three lanes, 2026-12-07 23:00 to 2026-12-08 10:00, from the lanes' outboxes) plus 2 windows | 10 / about 6 |
| Merged or run work `plan` did not see (from the third sprint on) | 0 | 5 PRs no exit's Done when named (#1903 the owner's P1-P5 epic rules, #1911 the CON-25 fix, #1922 GEN-074's index fix, #1927 bless(auto), #1929 the S3 row; docs or goldens only) | 2 |
### Ground-textures measures (M1-M6)
| M | Target | This sprint |
|---|---|---|
| M1 defects by the tier that found them | 0 at the owner's look | tier A or review before push: 5 (ramp wall round the planet, antimeridian channel seam, concave-corner channel read, two unsound bounds); tier A twin: the LOD seam itself; picture first: 1 (plan stuck at level 9, then a tier-A test); tooling after merge: 1 (a `.sh` in a docs PR, CON-25); owner's look: 0 |
| M2 new WGSL functions with a compute-entry oracle | 100 % | unknown denominator: the new WGSL is in explorer's #1906, #1915, #1921 (7 tier-B oracles against f64 twins); crusader's PRs added no WGSL; the lead made no function inventory |
| M3 interfaces with spec IDs before code | 100 % | IDs and tiers reserved before code for every X row (id-reservations.md); requirement text before code in 1 of 4 E1 PRs; E2 and E5's text order not checked |
| M4 owner look rounds per outcome | <= 2 | O1 1, O2 0 (no look before its fix) |
| M5 days from a defect report to its stage | <= 1 | under 1 (the seam attributed the night E1 PR 1 merged) |
| M6 fixes that needed a re-bake or a store | 0 | 0 |
## What the lead would change
- Docs-only CI runs `repocheck` (S-GroundTex-2 S2).
- Orders say "spec text and bound before the code"; the verifier checks the order (M3).
- A spread gate names an absolute floor from the start (REND-077 now does).
- A decision that ends in code gets its side-track row when answered (S3).
- The RTX set is not green at close: 7 owner-approved goldens wait in #1931; `lit_orbit_ev_bands` and `river_lit_near` were skipped at /bless (status.md).
- Spikes' docs merges were refused twice by its permission check (#1907, #1920); the owner merged or retried.
## Next sprint
`docs/milestones/S-GroundTex-2.md` (draft, lead, 2026-12-08): O2's fix, O1's look reload, S2.
