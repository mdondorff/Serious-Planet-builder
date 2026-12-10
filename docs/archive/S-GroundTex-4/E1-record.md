# S-GroundTex-4 E1 record: spill-free material function (promoted into O5)
Row: E1 [ground-textures O3], mode P, lane crusader (orders #234, #239, #240; the lead's check before D2)
Final state: promoted into O5 (owner, 2026-12-10, D1 with Carbon: E1 and M2 go into O5)
Research package: `spikes/sm-spillfree/results/results.md` (SPIKE-161; on main); code on `spike/sm-spillfree` cceee5aab
## Criteria (the sprint's gate, set at the sprint's opening, 2026-12-09, before the code)
| Criterion | Class | Value and date set | Result | Verdict |
|---|---|---|---|---|
| The function alone | num | at most 0.6 ms at the 13 poses, median over the compiled-out frame, RTX (2026-12-09) | the first rewrite 2.20-5.84 ms; (a) 1.99-5.18; (a)+(b) 0.79-2.08: hills 0.80-0.98, piedmont 0.83-1.02, coast 0.79-1.12, alpine 1.55-2.08 (RTX, 2026-12-10) | miss alone |
| The function inside E4 | num | reported (D2, 2026-12-10) | 0.59-1.06 ms (E4's pass over the compiled-out frame, front to back) | reported |
| TEST-226's bounds (SM-O4) | num | the mean within 1e-3 (2026-12-09) | the mean 4.0e-7, the top two 9.2e-7 (WARP), equal on the loop and the generated form | pass |
| The top two (SM-O2, SM-O4) | num | each weight within 1e-4, ids equal where the gap exceeds 2e-4, no id twice (2026-12-09) | ids equal at all 3,575 places with a gap (GPU) | pass |
| Trapezoid encoding (SM-O1, SM-O5) | num | bit-equal for steps and open ends, ramps within the bound (2026-12-09) | steps and ends bit-equal, ramps 2.7e-6; the WGSL bit-equal to the twin | pass |
| The lever's ceiling (#240) | num | the per-node ceiling under 0.6 ms or park (2026-12-10) | 2.02-5.34 ms: over at every pose | parked the per-node path |
| Bench sheet | look | no difference beyond the bounds (2026-12-09) | the views have no hole; a still of the generated form bit-identical to the loop's | pass |
## Owner's decisions
- D2 (owner, 2026-12-10): option A, REND-044 widened to 2.5 ms of ground shading. BUDG-002's terrain share is 5.5 ms; the headroom is 2.6 ms.
- D1 (owner with Carbon, 2026-12-10): E1 and M2 are promoted into O5.
## What the promotion carries
- The spill-free form: drivers in three vec4, `sm_channel` by nested selects, one pass with `acc`, `S` and the top two in scalars, trapezoids encoded `(a', 1/rise, d', 1/fall)` with exact step and open-end encodings.
- `pack_table` refuses a material listed in two places.
- (a): the entry's tile normal and climate albedo shared with the function; the views out of the lit entry.
- (b): `sm_mean` generated from the body's table at pipeline creation (entries unrolled, words as constants).
## What stays on the tag
- `spike/sm-spillfree` cceee5aab: `PLANET_SPIKE_SM` (`MeasureVariant::MaterialOnly`), `PLANET_SPIKE_SM_CEIL`, `PLANET_SPIKE_SM_GEN`; SM-O1 to SM-O5 (`frame/tests/sm_spillfree.rs`, `render/tests/oracle_sm.rs`).
- Not built: per-node weights (D2: the ceiling is over the gate).
