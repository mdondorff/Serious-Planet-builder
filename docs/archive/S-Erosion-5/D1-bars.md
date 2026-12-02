# S-Erosion-5 D1: E3's bars (owner, 2026-12-02)
Set before any measured row (routing rule 12). The owner adopted the merge of Fable's and Carbon's reviews with Fable's second look (2026-12-02, in chat). Reviews: lanes digest `review/fable-s5-d1-review-2026-12-02.md`, `review/s5-d1-bars-final-2026-12-02.md`; Carbon `C:/dev/ag_serious-planet-builder/review/s5-d1-review-2026-12-02.md`. Reads: E1 (`spikes/b-plus-l-reads/results/results.md`, TEST-182), E2 (TEST-183).

## The bars (E3; all on 1,402-cell windows, rivers off)
| # | Bar | Class | Value | Passing case |
|---|---|---|---|---|
| 1 | X8 by sign on S0, five windows | dom | convex <= 0.30 (TEST-179), concave <= 0.19 (TEST-181) | r4e + b121 mode 2 emulated: R3b 0.058 / 0.118 |
| 2 | 10 km relief p50 and p95: M1, R1h, alpine, piedmont | num | within 10 % of main | r4e (S0: 0.92-0.97) |
| 3 | 10 km relief: R3a, R3b, F1, hills, coast | num | p50 0.85-1.15 of main, p95 0.85-1.20 | r4e + b121 mode 2: F1 0.873, R3b 0.890, R3a 0.916 (S0, 1,020 cells) |
| 4 | 2 km relief p50, nine windows | num | mountains (M1, R1h, alpine, piedmont) 0.85-1.20 of main; lowlands (R3a, R3b, F1, hills, coast) 0.75-1.20 | r4e + b121 mode 2: M1 0.917, R1h 0.881; F1 0.760, R3b 0.837, R3a 0.804 |
| 5 | 1 km relief p50, nine windows | num | mountains >= 0.85 of main; lowlands >= 0.75 | r4e + b121 mode 2: M1 0.891, R1h 0.863; F1 0.751, R3b 0.816, R3a 0.770 |
| 6 | 1 and 2 km relief p95, nine windows | num | <= 1.15 x main | main |
| 7 | fine band (250-660 m) at spot 3555 | num | 0.8 x main (3.6 m, a stated judgment; real plains' top 3.9 m) to 12.7 m (the Alps, GLO-30) | main 4.48 m |
| 8 | direction share of the fine band at spot 3555 | dom if calibrated (TEST-155 comb case), else reported | <= 0.30 (main 0.37, isotropic 0.22) | an isotropic field |
| 9 | basins (tripwire): M1, R3b, F1 | num | mean fill depth and basins deeper than 500 m <= main's on E1's 1,402-cell dumps (`basin_read`); no deepening beyond main's by more than 500 m | r4e |
| 10 | bench lakes (tripwire) | num | <= 2 x main per region | r4e |
| 11 | lake rims, per region | num | rim cells under <= max(ceil(1.05 x main), main + 8); worst depth <= main + 1.0 m; lakes under <= main + 1; matched-lake worst depth reported as the tie-breaker (main: 117 / 168 / 90 / 602 cells; 14.5 / 46.7 / 18.9 / 3.5 m; 3 / 1 / 2 / 25 lakes) | main |
| 12 | tile seams | func | `k7-layout` under the row's env; p99 and max of the all-cells and line-cells rows <= 2 x baseline | main |
| 13 | determinism | func | tier A under the row's env; one window's `final.f32` bit-identical on two thread counts (CON-14) | main |
| 14 | reported, no bar | - | B + L X8 on the lowlands; the trench read; mode 1 relief; rivers-on rims; deep cuts (p99 and max of `main - row`, cells lowered by more than 100 m); bake time | - |
| 15 | look | look | sheets and the flight: rib direction, 102 m staircases (frame 24270), the trunk trench, the lowland lattice; poses add the deepest cut and an R3b lowland view | - |
- Fable's second look: in the lowlands the 814 m lattice is most of main's 1-2 km relief (r4e alone reads 0.81-0.89 at 2 km), so a 0.85 floor there would protect the artifact one scale down: the lowland floors at 1-2 km are 0.75. K7 adds about 2 m at these scales, so the shares carry to B + L.
- Bar 9 needs main's S0 on the 1,402-cell windows (E1's dumps hold B + L only): the first read dumps it (`bl_dump --s0`).
- The passing cases of bars 1, 3, 4 and 5 are S0 emulations on 1,020-cell windows: the first row reads main and the candidate on the 1,402-cell windows before any verdict.
- The 0.85 lowland floor is the lever's own loss plus margin; real plains (24.8-138 m, GLO-30) are a lower bound only.
- The hills lake (46.7 m under its level) is an O5 or O6 defect on main; bar 11 keeps it from getting worse.
