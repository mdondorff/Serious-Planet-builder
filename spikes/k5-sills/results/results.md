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
- Opened with S-Erosion-3. Until spikes' E2 lands only the design below, the operator and its tier-A tests exist; no measured row has run.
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

## Rounds
None run (waits for E2, TEST-179). Planned round 1: r4 = r3b + `_R4 _CUTOFF`, kappa 0.08; r4+ramp = r4 + `_ACRIT` 4 and 8 (three rows over the five windows, then the bench, the sheets, the close pose and spot 3555).

## Visuals
None yet (no row has run).
