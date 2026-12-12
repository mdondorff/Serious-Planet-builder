# S-GroundTex-5: the surface material in the product, on the four-region bench
Status: closed (owner, 2026-12-12)
Opened: 2026-12-10   Closes by: 2026-12-17   Owner look: 2026-12-17   R&D lane: spikes
Objective: the material function and M2 replace today's ground detail in the product on the four-region bench, inside REND-044's 2.5 ms away from alpine, with per-pixel liquid, the full PBR texture set and the owner's look items.
Out of scope:
- landform-erosion O8 (the planet bake; the later gate before planet-wide use); the GEN-109 crease band (landform parking); plants, cliffs, painted layers; per-node weights (B+, rejected by D2).
## Exit items (at most 5)
| # | Item | Mode | Done when | Gate | Park | Lane | State | Result |
|---|---|---|---|---|---|---|---|---|
| E1 | [ground-textures O5] Port: the function and M2 | X | SPIKE-161's generated form and M2 L11 (gloss fix) in the product against E3's three-texture bind group (BC7 albedo + height, BC5 normal, BC5 roughness + AO), the top two sets by summed weight with the second faded (F9 31857); off until D1 | num: TEST-226 and E5-O5 bounds; num: all ground shading at most 2.5 ms at the 10 non-alpine poses, RTX, on #1982's order; func: off moves no golden | lane-days 3 -> carried | crusader | done 2026-12-11 | #1990, #1992, #1997; 1.88-2.31 ms |
| E2 | [ground-textures O5] Per-pixel liquid | X | depth from reads the fragment already has, `max(max(W_sea - h, 0), fill depth)`, not the node's water plan (F9 27989); ocean and dry-basin edges tested | num: no node-shaped step at the F9 pose and a lake-edge fixture; num: CPU and GPU within TEST-226; num: at most 0.05 ms | lane-days 2 -> carried | explorer | done 2026-12-11 | #1993; -0.046 ms |
| E3 | [ground-textures O5] Texture packer and formats | X | first the bind-group layout (with E1); `cargo xtask pack-assets` packs the library's PBR sets offline with a BC7/BC5 encoder (CON-27); f0, metallic per material in the look; one tiny committed CI pack (ADR 0139, under 1 MB) | num: REND-087 at most 2 % per set; num: E5-O5 bounds; num: M2 no slower than L11 | lane-days 2 -> carried | spikes | done 2026-12-11 | #1988, #2000, #2001 |
| E4 | [ground-textures O5] Look layers | P | on `spike/*`: height-blended transitions from E3's height (w 0 and 1 untouched); a per-material meso-normal (1-2 octaves); a 10-64 m macro layer | num: at most 0.4 ms; num: REND-081 to 086 no worse; num: REND-083 (c) at most 1 m on the ramp; look: descents and the 13 stills | lane-days 2 -> park, record | crusader | parked E4-record.md | owner, 2026-12-11: park |
| E5 | [ground-textures O5] M2 cuts | P | on `spike/*`: one tap on the second set under weight 0.5; two-plane biplanar on steep slopes; a per-tile one-material flag; each at the 13 poses | num: E1 + E4 + E5 at most 2.5 ms at every pose; num: D2's bars no worse | lane-days 2 -> park, record | spikes after E3 | parked E5-record.md | alpine option A |
## Decisions (at most 3 open)
| # | Decision | Lead's recommendation | Default | By | State |
|---|---|---|---|---|---|
| D1 | Promote E4 and E5 into the port | when their gates pass | park, keep-off | 2026-12-16 | answered: park E4 (owner, 2026-12-11); E5 parked |
| D2 | Material on by default (one /bless of the lit goldens) | after D1, the flight, far views (1, 30, 300 km) and S5 | keep-off | 2026-12-17 | carried S-GroundTex-6 |
## Side track (at most 3 open; outside the 4 KB)
Stage versions: the material function's version (E1, E2); the texture set format (E3)
Sprint views: E1's material views; lit goldens only at D2
| # | Item | Source | Affects the sprint's work | State |
|---|---|---|---|---|
| S1 | #1982 (front to back) and the 2.5 ms change | S-GroundTex-4 | no, because separate PRs | done (PRs 1989, 1986) |
| S2 | F9 chessboard: fixture climate bilinear (GEN-223) | owner, 2026-12-11 | no, because the fixture only | done (PR 2003) |
| S3 | I1/I2 lake grass: the lake mask's level (REND-092) | owner, 2026-12-11 | no, because E2 is done | done (PR 2008) |
| S4 | `cargo xtask shader-stats` (BUILD-093, ADR 0142), crusader | owner, 2026-12-11 | no, because a measuring tool | done (PR 2020) |
| S5 | D2's far look option 3: the Earth table (ramp 250-900 mm a year, forest, snow slope, sand), spikes | owner, 2026-12-11 | no, because no exit's gate changes | carried S-GroundTex-6 |
| S6 | The flicker test's local tier-C class (BUILD-056), explorer | lead, 2026-12-11 | no, because CI still runs it | done (PR 2012) |
| S7 | The O5 bar sync (REND-081 to 088, TEST-227), explorer | lead, 2026-12-11 | no, because spec text | done (PR 2015) |
| S8 | D2's switch: material on, the pack found; merges on D2, explorer | owner, 2026-12-11 | no, because D2's own answer | carried S-GroundTex-6 |
## Changes
- 2026-12-10 | Status | draft -> active | owner
- 2026-12-11 | E5 Gate | alpine accepted over 2.5 ms until the per-tile flag (next sprint); tap2, biplanar dropped | owner
- 2026-12-11 | E3 Done when | AO out of the normal's length (REND-087) | owner
- 2026-12-11 | E4 Lane | explorer after E2 -> crusader (E1 done; explorer keeps F9) | lead
- 2026-12-11 | E4 Done when | + km-scale break-up octaves (GEN-222), moisture responses in grass and soil | owner
- 2026-12-11 | D1 | open -> park E4 | owner
- 2026-12-11 | D2 condition | + S5, the far look option 3 | owner
- 2026-12-12 | Close | D2 carried to S-GroundTex-6 with S5 and S8 | owner
## Close
- 2026-12-12: closed by the owner (`decision: close S-GroundTex-5 with D2 carried`); report `S-GroundTex-5-report.md`; E1-E3 done, E4 and E5 parked, D2 carried.
