# SPIKE-161 results: the spill-free surface material function (S-GroundTex-4 E1, ground-textures O3)

Opened: 2026-12-09
Exit: S-GroundTex-4 E1 (mode P; the lead's order #234, 2026-12-09)
Question: does a rewrite of REND-080's function without indexed local arrays, in one pass with no weight array, bring the function's own cost under 0.6 ms at the 13 baseline poses, inside TEST-226's bounds?
Hypothesis: the cost of S-GroundTex-3's function (+14.6 to +36.6 ms on, #1964) is register spill: the 64-wide weight array (about 60 % of it, the E3 profile) and the per-response copy of the 11-channel driver vector are local memory; three vec4 drivers, one accumulated vec4 and two scalar pairs fit in registers, and the function then costs about what its arithmetic does.
Constraints: spike code on `spike/sm-spillfree` (never merged); the product off path unchanged (the material pipelines of #1964 only); the CPU function (GEN-221) is the authority; a window on the RTX only when the lead gives one.
Out of scope: per-node weights (parked by the sprint), the break-up's cost (unchanged here; GEN-222), M2 (E3, spikes), the default switch.
Evaluation (quantitative): (set on 2026-12-09 before any code) the four bars below.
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

Status: promoted into O5 (owner with Carbon, 2026-12-10, D1 of S-GroundTex-4; `docs/milestones/S-GroundTex-4/E1-record.md`); before it parked (2026-12-10, the lead's #240: the lever's ceiling is over the gate at every pose)
Finding: the spill-free form with the generated `sm_mean` ((a)+(b)) costs 0.79 to 2.08 ms alone (alpine 1.55 to 2.08), 2.5 to 3 x under the first rewrite, inside every oracle bound; it misses 0.6 ms alone and costs 0.59 to 1.06 ms inside E4 (front to back).
Decision: promote (owner, 2026-12-10, D1 of S-GroundTex-4)
Research-Review: ready (research-review agent, 2026-12-10, 246e7cbe4)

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

## The ceiling and the park (2026-12-10; `cost.txt`, second table)
| Bar | Result |
|---|---|
| the lever's ceiling (every response on channels 2 to 9 taken as 1 per pixel) at most 0.6 ms at the 13 poses | 2.02 to 5.34 ms: FAIL at every pose |
| what those responses cost | about 0 to 0.5 ms of the function (the full 2.20 to 5.84 ms against the ceiling) |
- No per-node evaluation of the climate, liquid, drivers and channel responses can bring the function under 0.6 ms: their whole share is at most 0.5 ms. Not built (#240).
- What the rest is, from the two windows and the alpine ablation: the break-up 0.8 to 1.3 ms; the slope and height responses, the entries' loop over the table's uniform, and `sm_drivers`' second normal and driver reads, about 1.5 to 3.5 ms together; not split further.
- For D2 (the owner's): the function per pixel cannot meet 0.6 ms in this form; the options left are the sprint's parked per-node (or per-vertex) weights, a cheaper break-up (fewer octaves or per node: the look changes), or a wider share.

## Visuals
- `bench-sheet.jpg`: the material bench on the RTX at the five 30-degree poses of `spikes/e5-methods/results/poses-e5.toml` (pad at 1.8 m and 30 m, cone oblique, ridge crest, ramp at 300 m), 1280 x 720 each; columns: the function off (the default look), the spill-free function on (`[body.0.surface_material] on = true`), the dominant-material view, the top-two-weights view (red the first weight, green the second).
- My readings (not measured): with the function on the pad reads soil-brown, the cone and the ramp grass-green, the ridge keeps its pale band on the flank; a dark band lies behind the cone and the ridge (the wet overlay where the bench's moisture is high, my reading); the views have no hole and their boundaries follow the weights view's yellow transitions. The look of the function on is the owner's (TEST-226: not tested).

## Pick up
- The spill-free form (three vec4 drivers, one pass, the top two in scalars, encoded trapezoids) is 6 x cheaper than #1964's and keeps every bound: carry it into any later per-pixel form; the encoding and the refusal of a material in two places with it.
- Measure a material function alone with `MeasureVariant::MaterialOnly`; check a lever's ceiling before building it.

## The lead's check before D2 (2026-12-10, owner via Carbon's review; `cost.txt`, third table)
| Variant | The function alone at the 13 poses (median over the compiled-out frame) |
|---|---|
| the first rewrite (baseline) | 2.20 to 5.84 ms |
| (a) the tile normal and the climate albedo shared, the views out of the lit entry | 1.99 to 5.18 ms |
| (a)+(b) and `sm_mean` generated from the body's table (entries unrolled, constants) | 0.79 to 2.08 ms: hills 0.80 to 0.98, piedmont 0.83 to 1.02, coast 0.79 to 1.12, alpine 1.55 to 2.08 |
- (b) is most of it: the loop over the table's entries and responses, with their words read from the uniform, cost about 60 % of the function; the same arithmetic unrolled with constants costs a third.
- The slope's input stays `tile_normal(in)` (REND-080: the morph-blended normal, never the detail's), bound once by the entry; the lead agreed.
- Oracles on the generated form: SM-O4's worst errors are those of the loop (mean 4.0e-7, top two 9.2e-7), a still is bit-identical to the loop's, the bench's views pass.
- Against the lead's line (over about 0.8 to 1.0 ms: per pixel ruled out): 8 of the 13 poses are at or under 1.0 ms, the alpine poses (the steepest, most tiles at the finest levels) are at 1.55 to 2.08 ms, none at 0.6 ms. The decision is D2's (the owner's).
- The generated form's cost: one pipeline compile per table (a WorldDefinition edit of the table), the generated text a few kB for the Earth preset; not measured.

