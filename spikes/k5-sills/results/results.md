Opened: 2026-11-30
Exit: S-Erosion-3 E3 (mode P)
Question: does r3b's K5 operator, with (a) no sill lifting after the last breach and a mass-conserving fill of closed pits, (b) a headwater ramp `A / (A + A_crit)` on K5's stream-power factor and (c) every part catchment-local (so `solve_rounds_memo` can take it), leave no 814 m terraces or pyramids in S0 and no extra pass lakes?
Hypothesis: yes in at most two rounds: r3b's missing X8 on R1h (0.159) comes from terraces that K5 cuts at one- and two-cell catchments, which the ramp stops at the source, and its 906 alpine lakes and 859 m M1 basin depth come from the diffusion that lifts sills and deepens closed pits after the last breach, which the guard, the pit fill and the cutoff stop.
Constraints: branch `spike/k5-defacet` from r3b (the round-3 operator, switches `PLANET_SPIKE_C2 _DINF _DIFF _DIFF_CHANGE _R3`); every new part on its own env switch (`_R4`, `_CUTOFF`, `_ACRIT`), default off and then main's bits; libm only, bit-exact on any thread count (CON-14); catchment-local by construction (CON-30); bake side only, no K7 change; no measured row before spikes' E2 (`X8_convex`, TEST-179) lands; 2 rounds (S-Erosion-3 E3 park cell).
Out of scope: any K7 change (O3), the runtime B read, the renderer, belt variance (O4), lakes beyond K5's own sills (O5, O6), deleting river code, the global store bake.
Evaluation (quantitative): X8 <= 0.10 on M1 and R1h (TEST-177, 2026-11-29; main 0.61 and 0.74, r3b 0.088 and 0.159); X8_convex in its band (TEST-179, 2026-11-30); 10 km relief p50 and p95 within 10 % of main on M1, R1h, R3a, R3b, F1 (main 2399, 432, 44, 79, 64 m and 3046, 1277, 420, 298, 204 m; r3b 0.95-1.02); M1 S0 closed basins <= 25.2 % and basin depth p95 <= 600 m (2026-11-30; main 25.2 % and 584 m, r3b 14.0 % and 859 m); bench lakes at most 2 x main per region (alpine 96, hills 66, piedmont 124, coast 114; main 48, 33, 62, 57; r3b 906, 37, 611, 67; D1, 2026-11-30).
Evaluation (visual): look-compare sheets main | r3b | the round's rows on the alpine bench poses (top300, oblique30, flank7), the 1.8 km close pose inside the alpine box (-36.288, -161.820, heading 124.4, pitch 25), spot 3555 under the recovered sun (local 13:00 at the anchor, declination 38.44), and spikes' E1 stage crops (S0 against B + L); the owner's look 2026-12-04.
Falsifier: after two rounds no row meets every gate above (X8 on M1 and R1h, X8_convex, relief, M1 basins, bench lakes), or a row meets them and the operator cannot be written catchment-locally.
Code location: branch `spike/k5-defacet` (throwaway): `crates/generators/src/bake/defacet.rs` and `carve.rs`; tier-A tests `crates/generators/tests/defacet.rs`.
Time box: 2 rounds.

# SPIKE-146: the K5 round from r3b

## Status (2026-11-30)
- Opened with S-Erosion-3. E2 landed (#1775); rounds 1 and 2 are run (below).
- Background to check, not to trust: Carbon's review `review/s-erosion-2-e4-round3-review-2026-11-30.md` section 3; E4's record `docs/archive/S-Erosion-2/E4-record.md`; SPIKE-145's results.

## Design: the operator, part by part (switch; what it changes; why catchment-local)
| Part | Switch | What | Catchment-local because |
|---|---|---|---|
| r3b's base | `_C2 _DINF _DIFF=kappa _DIFF_CHANGE _R3` | unclamped C2 read; D-infinity second receiver; change-diffusion before each step's sweep, its channel-filling part divided by `1 + A / (4 dx^2)` | see the next rows |
| Local stencil | `_R4` | a neighbour of another catchment counts as the cell itself (no flux across a divide); the second receiver of D-infinity must share the cell's catchment | a catchment's result reads its own cells and its routing alone; tier-A test: a change in another catchment changes no bit |
| Pit fill | `_R4` | a cell with `z < z[receiver]` (a closed pit) is filled at the full step: no damping there | the flag reads the cell and its receiver (same catchment) |
| Monotone guard | `_R4` | after a diffusion step a cell that was raised stands at most at `max(before, min over donors of z_donor - eps)`, visited donor-first | donors and receiver share a catchment; a sill never rises above the cells it drains |
| Cutoff | `_CUTOFF` | no change-diffusion after the last re-routing step (steps 16-19 of 20) | a schedule, no data |
| Headwater ramp | `_ACRIT=n` | stream-power factor `f` times `A / (A + n dx^2)`; `A` is the routing's drainage area (m^2) | `A` is a cell's own routing value |
- The sequence per round in `solve_rounds_memo`: the diffusion before a re-routing step is the last operation of the previous round, done with that round's catchments and areas, before the new routing and breach (the same order as the serial `carve`); so a round is [breach, sweep, (diffuse, sweep) x 4] per catchment and one diffusion at its end. What `catchment_round` (`round.rs`) needs for the port: the catchment's cells, its routing (receivers, areas), the start surface of the carve and the label of the catchment; nothing of another catchment. The round solver's memo key must carry the new parameters (a step in E4).
- Why a guard, not a longer cutoff: the sweep lifts the donors of a cell that sits above them (it keeps `z >= z[receiver] + eps`), so a sill that diffusion lifted dams the valley behind it into a pit or lake; the guard keeps the routing's invariant at every step and not only after step 15, so the diffusion never has to wait for a breach. The cutoff stays as a switch to measure what the guard leaves.
- Why the ramp: K5's `sqrt(A)` stream power cuts a cell of one or two cells of area down to its receiver in a step, which stamps 200-350 m steps at 814 m spacing (the places p1, p3 and s143 of E4); the ramp lets the headwater incision grow with the area.
- Numerics review (2026-11-30, no blocker): levers off are main's bits; every new part reads only its own catchment; the sort-free donor-first guard is deterministic. Fixed from it: a donor that the diffusion lowered below its receiver would be lifted back by the sweep (a second, receiver-first pass of the guard holds it at `min(before, z[receiver] + eps)`; a lowered pit is restored to its height before), the local-stencil test's catchment-1 change reaches the divide, a guard case for the lowered donor and a cutoff test. Labels, not fixes: the operator is not mass-conserving overall (the damping, the guard and the `floor` clamp remove or add mass; the stencil conserves only where every cell takes the full step); `A_crit` is in cells (`n dx^2`), so the same switch differs at another resolution (a physical `A_crit` in m^2 from a world parameter if this graduates); a large `n` leaves headwaters with almost uplift only.
- For the port into `catchment_round` (E4): `CatchmentInputs` and the memo key gain the start surface of the whole carve (`zstart`), the 8-ring neighbour positions inside the member list with the grid-edge flag, and the outlet and fixed flags; none exists yet.

## Tier-A tests (on the branch; not a requirement of main)
The local stencil has no flux across a divide and a catchment depends on its own cells alone; a closed pit fills at the full step where the damping would keep it; the monotone guard keeps a raised sill under its donor and leaves the rest; the second receiver lies in the cell's own catchment; the ramp cuts the headwaters less and leaves the trunk; the round-4 operator is deterministic, makes no pit the carve alone does not and differs from round three.

## Rounds (2026-12-01; E2's X8 convex landed with #1775; rows on the five windows' S0, X8 and X8 convex the registered functions)
| Row | X8 M1 / R1h | X8 convex M1 / R1h | relief p50 share of main M1 / R1h / R3a / R3b / F1 | p95 share M1 / R1h | M1 basins, depth p95 | lakes alpine / hills / piedmont / coast |
|---|---|---|---|---|---|---|
| main | 0.61 / 0.74 | 0.53 / 0.67 | 2399 / 432 / 44 / 79 / 64 m | 3046 / 1277 m | 25.2 %, 584 m | 48 / 33 / 62 / 57 |
| r3b | 0.088 / 0.159 | 0.04 / 0.08 | 1.02 / 0.99 / 0.95 / 0.97 / 0.95 | 1.02 / 1.01 | 14.0 %, 859 m | 906 / 37 / 611 / 67 |
| r4a: r3b + guard, local stencil, pit fill, cutoff | 0.111 / 0.228 | 0.061 / 0.147 | 0.98 / 0.98 / 0.98 / 0.97 / 0.97 | 0.98 / 0.99 | 16.2 %, 700 m | - |
| r4b: r4a + ramp A_crit 4 | 0.260 / 0.375 | 0.176 / 0.282 | 1.12 / 1.05 / 1.09 / 1.03 / - | 1.11 / 1.14 | 19.3 %, 593 m | - |
| r4c: r4a + ramp A_crit 8 | 0.289 / 0.408 | 0.198 / 0.313 | M1 1.14, R1h 1.06 | 1.12 / 1.15 | 19.2 %, 581 m | - |
| r4d: r3b + guard, local stencil, pit fill, kappa 0.08 | 0.070 / 0.158 | 0.029 / 0.082 | 0.97 / 0.97 / 0.95 / 0.97 / 0.95 | 0.97 / 0.98 | 16.2 %, 711 m | - |
| r4e: the same at kappa 0.12 | 0.057 / 0.126 | 0.022 / 0.060 | 0.97 / 0.96 / 0.93 / 0.96 / 0.92 | 0.97 / 0.98 | 16.3 %, 722 m | 53 / 32 / 59 / 53 |
- Round 1 = r4a, r4b, r4c; round 2 = r4d, r4e (the time box).
- The cutoff and the headwater ramp cost X8 and relief (r4a, r4b, r4c): not part of the pick. The guard, the local stencil and the pit fill remove the pass lakes (906 -> 53 in the alpine bake), take 150 m off the M1 basin depth (859 -> 722 m), lower M1 X8 (0.088 -> 0.057) and keep relief within 8 % and the convex band; the diffusion strength lowers R1h X8 by about 0.03 per 0.04 of kappa (r4d 0.158, r4e 0.126).
- Gates after two rounds: X8 <= 0.10 on M1 passes and on R1h fails (0.126); X8 convex in its band passes on M1 and R1h; relief within 10 % on all five passes; M1 basins <= 25.2 % passes (16.3 %); M1 basin depth p95 <= 600 m fails (722 m); the bench lakes (bars 96 / 66 / 124 / 114) pass (53 / 32 / 59 / 53). The residual on R1h is mostly the concave side (X8 0.126 against convex 0.060: the one-cell valley floors, E2's finding).
- Look (the owner's, 2026-12-04): `lanes/digest/look-S-Erosion-3-E3/` (sheets main | r3b | r4e on top300, oblique30, flank7, the 1.8 km close pose and spot 3555 under the recovered sun). On the final surface r4e removes main's terrace rows like r3b without r3b's extra lakes.
- Operator labels: net sink of the change (damping, guard and the floor clamp move mass); `A_crit` in cells; the K5 levers run on the serial carve; the port into `catchment_round` needs `zstart`, the 8-ring neighbour positions and the outlet and fixed flags in `CatchmentInputs` and the memo key.

## Visuals
The sheets and stage sheets are in `lanes/digest/look-S-Erosion-3-E3/` (outside the repository; the owner's images are in `lanes/digest/review/images/e5-r1-*`).
