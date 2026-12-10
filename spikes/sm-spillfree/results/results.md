# SPIKE-161 results: the spill-free surface material function (S-GroundTex-4 E1, ground-textures O3)

Opened: 2026-12-09
Exit: S-GroundTex-4 E1 (mode P; the lead's order #234, 2026-12-09)
Question: does a rewrite of REND-080's function without indexed local arrays, in one pass with no weight array, bring the function's own cost under 0.6 ms at the 13 baseline poses, inside TEST-226's bounds?
Hypothesis: the cost of S-GroundTex-3's function (+14.6 to +36.6 ms on, #1964) is register spill: the 64-wide weight array (about 60 % of it, the E3 profile) and the per-response copy of the 11-channel driver vector are local memory; three vec4 drivers, one accumulated vec4 and two scalar pairs fit in registers, and the function then costs about what its arithmetic does.
Constraints: spike code on `spike/sm-spillfree` (never merged); the product off path unchanged (the material pipelines of #1964 only); the CPU function (GEN-221) is the authority; a window on the RTX only when the lead gives one.
Out of scope: per-node weights (parked by the sprint), the break-up's cost (unchanged here; GEN-222), M2 (E3, spikes), the default switch.
Evaluation (quantitative), set before any code:
- the gate: the function alone (today's ground detail compiled out: `MeasureVariant::MaterialOnly`, the `NoMaterial` source with `SURFACE_MATERIAL` on) at most 0.6 ms over the compiled-out frame, the median at each of the 13 baseline poses (the four regions of `docs/tools/poses/ground-baseline/`, RTX, 1440p, the ground baseline's rounds);
- TEST-226's bounds on the new path: the mean appearance within 1e-3, the hash, cells and break-up unchanged (the code is not touched);
- the top two `(id, weight)`: each weight within 1e-4 of the CPU's, the ids equal where the gap to the next weight exceeds 2e-4, never one id twice;
- the trapezoid encoding: bit-equal to GEN-221's at every f32 input for a step and an open end, within the ramp bound of REND-080 (1/64 width) on a ramp.
Evaluation (visual): the bench sheet (the two views and the lit ground with the function on), today's function beside the rewrite: no difference beyond the bounds.
Falsifier: the function alone over 0.6 ms at any pose with the rewrite in registers (the compiler's own report or the measured time), or a bound the rewrite cannot hold.
Code location: branch `spike/sm-spillfree` (throwaway).

## The rewrite (definitions, before the code)
- **Drivers:** three vec4 `(slope_cos, height_m, liquid_depth_m, temperature_c)`, `(precipitation_mm, soil_depth_m, moisture, insolation)`, `(fill_depth_m, erosion_depth_m, breakup, 0)`; the rule's biases added once per fragment (three vec4 from the table); a channel read as `select(select(v0, v1, ch >= 4), v2, ch >= 8)[ch & 3]` (a vector component, no array); the break-up shift uses the unbiased break-up, as GEN-221.
- **Trapezoids:** per response the CPU packs `(a', 1/rise, d', 1/fall)` and the shader takes `clamp(min((x - a') * 1/rise, (d' - x) * 1/fall), 0, 1)`: no branch, no division.
  - a ramp: `a' = a`, `1/rise = 1/(b - a)` (from f64, rounded once); the falling side the same with `d`, `c`;
  - a step (`a == b`): the first f32 `t` with `t >= a` (GEN-221's `b <= x`), `a'` the f32 below it and `1/rise = 1/(t - a')` (a power of two, exact): 0 below `t`, 1 from `t` on, at every f32; the falling step the mirror (`x <= c`);
  - an open end: `a' = -f32::MAX`, `1/rise = 1` (the term is at least 1 at every finite driver); the fall the mirror.
- **One pass, no weight array:** the overlays from the topmost down, `c = clamp(p, 0, 1)`, `acc += c * left * appearance[m]`, `left *= 1 - c`; then the substrates, `acc_s += q * appearance[m]`, `S += q`; at the end `acc += left * (acc_s / max(S, 1) + max(1 - S, 0) * appearance[fallback])`. Each product once. `acc` holds the albedo (xyz) and the roughness (w).
- **The top two `(id, weight)` in scalars:** the overlays tracked by their final weight, the substrates by `q` (one scale for all, so their order is final), then the substrates' two scaled, the fallback added, the candidates merged into the top two with a repeated id summed (no id twice). Exact where a material has at most one entry besides the fallback (every preset: a tier-A test); a material split over more entries may be under-ranked (recorded, not built).
- **The lead's checks (2026-12-09):** the channel pick is nested selects (`select(select(q.x, q.y, c == 1), select(q.z, q.w, c == 3), c >= 2)`), no index at run time, so no backend can lower it to a local array; and `pack_table` refuses a table with a material in two places (two entries, or an entry and the fallback), naming the material, so the top two's exactness is a refusal, not a silent drift.
- **Views:** 14 the top one's appearance, 15 the two weights as red and green (from the three largest of #1964).
- **Measure:** `MeasureVariant::MaterialOnly` draws the material pipelines from the `NoMaterial` source; the ground baseline times it as a third variant when `PLANET_SPIKE_SM=1`, with the look's function on (`--look` with `on = true`).

## Oracles (before the code)
| # | Oracle | Tier |
|---|---|---|
| SM-O1 | the trapezoid encoding: for ramps, steps at corners that are and are not f32 numbers, and open ends, the f32 formula against GEN-221's `trapezoid` at random and corner inputs: bit-equal for steps and open ends, within 1.5e-5 a response on a ramp of the precondition's width | A |
| SM-O2 | the one-pass mean and top two on the CPU in f32 (a twin of the WGSL) against GEN-221's weights: mean within 1e-3, top two within 1e-4, ids where the gap exceeds 2e-4 | A |
| SM-O3 | every preset has each material in at most one entry besides the fallback (the top two's exactness) | A |
| SM-O4 | the WGSL `material_mean` (compute entry) against GEN-221 on the Earth preset under every rule and none, the corners hit, the narrowest-ramp table: the bounds of SM-O2 | B |
| SM-O5 | the WGSL trapezoid (compute entry) bit-equal to SM-O1's f32 formula at the same inputs | B |
| SM-O6 | the off path: the product pipelines unchanged (#1964's unit test) and no golden moved | A, C |

Status: open (2026-12-10: the gate measured and missed; the lead decides the next lever)

## Results (RTX window 2026-12-09 23:20 to 2026-12-10 00:10; `cost.txt`)
| Bar | Result |
|---|---|
| the function alone at most 0.6 ms at the 13 poses | 2.20 to 5.84 ms (median over the compiled-out frame): FAIL at every pose, 3.7 to 9.7 x |
| TEST-226's bounds (SM-O4) | the mean appearance 4.0e-7, the top two 9.2e-7 (WARP): pass |
| the top two's ids (SM-O2, SM-O4) | equal wherever the gap exceeds 2e-4 (3,575 places on the GPU): pass |
| the trapezoid encoding (SM-O1, SM-O5) | bit-equal for steps and open ends, ramps 2.7e-6; the WGSL bit-equal to the twin: pass |
- The rewrite is 6 x faster than #1964 at alpine-30m (the whole frame with the function 44.2 to 13.0 ms; the function alone 5.85 ms), not 60 x: the spill was most of #1964's cost, not all of it.
- The break-up (24 corner hashes) is 0.8 to 1.3 ms of it at alpine (one ablation run); the rest, 3.1 to 4.6 ms, is the responses and products (the Earth preset's 9 materials, 17 responses), the table's uniform reads and the second normal and driver reads; not split further.
- The levers left (not built): the weights per node or per vertex (the sprint's parked option), the break-up per node or at fewer octaves, the responses of a node's ground evaluated once per node where their channel does not vary inside it (climate, liquid, the rule).

## The lever (the lead's #239 and #240, 2026-12-10)
- Chosen: the responses whose channel is constant over a node evaluated once per node on the CPU, into the plan (as the rule is); per pixel only the slope, the height and the break-up; the break-up's octaves kept; per-node weights stay out (D2, the owner's).
- GEN-221's two limits on it:
  - the break-up shift `k (breakup - 0.5)` moves a response's input per pixel; the Earth preset's climate and moisture responses carry one (precipitation 150 and 100, temperature 2, moisture 0.1), so only their input `x` (channel plus bias) is constant over a node, not their trapezoid's value; only the responses with `k = 0` (the liquid ones) are constant over a node as a whole;
  - the liquid depth is `max(W - h, 0)` at the fragment's own height, so it varies inside a node that carries water.
- So the full lever saves at most the cost of the responses on channels 2 to 9. Its ceiling is measured first (#240): `PLANET_SPIKE_SM_CEIL=1` takes every response on channels 2 to 9 as 1 per pixel in the MaterialOnly source (measurement only, 944ab6f6c). Over 0.6 ms at the poses: park with the record, the bench sheet and both numbers. Under: build the per-node path (`x` per node into the plan, the products of the `k = 0` responses per node) and measure it.
