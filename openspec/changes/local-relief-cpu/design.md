# Design: local-relief-cpu (S-Erosion-10 E1)

## Sources
- ADR 0144 (accepted, owner 2026-12-17), points 1-7 and 9; point 8 (tiles, morph) is E2.
- Evidence on `spike/local-relief` (never merged): `results/results.md` (rounds 1-2), `results/e1-step0.md` (5e808c1df), `results/e1-step0b.md` (1fe28cf6a).
- Owner answers: port decisions D1-D8 (2026-12-17); B1 yes, B2 yes margin 0.05, B3 yes (2026-12-18); challenge review answers (2026-12-17).

## The field in a world with recipes
| symbol | definition |
|---|---|
| `B + L` | base composed as GEN-099 (no detail) plus the faded change as GEN-205 reads it |
| `f` | `smoothstep(sea, sea + 2.5 m, B + L)` |
| `c_pin` | `(1 - f) (c - I(c))`: the crease detail `c` (GEN-109) pinned (GEN-187), times the crease share |
| `h_pre` | `B + L` composed with `c_pin` |
| `R` | `sum_i s_i r_i v_i` (GEN-232) |
| `F` | `s_sea s_lake s_river` (GEN-234) |
| `h` | `h_pre + F f R`, then the net `max(h, level)` where `h_pre >= level` |

- Order of evaluation: `B + L`, `f`, `c_pin`, `h_pre`, drivers, `R`, `A_neg`, band, `F`, `h`, net.
- `R` is skipped (exactly 0) where `f = 0` or `F = 0`; the skip changes no bit.
- The relief is added after the composition: not scaled by `k` (spike: `h_pre + fade * rel`).

## Sanity check 2 (owner, 2026-12-18): the crease share's pin in the 0-2.5 m split
Step 0b ran `pin = 0` everywhere. The port pins the crease share (ADR 0122 point 1). Argument from the definitions:

### (a) The crease share `1 - f` stays C1 and clean
1. `f` reads only `B + L`. Neither the pin, nor the crease, nor the relief is an input of `f`.
2. So `f` and `1 - f` have the same bits with the pin on or off. The pin cannot change the share.
3. Regularity of `f`: smoothstep is C1; `B + L` is C1 where GEN-205's halo weight is constant (the C1 base, the C1 plain read or the C2 smoothed read). Across the halo's ramp (3-6 cells from a wet cell) the weight's bilinear read is C0, so `B + L` and `f` are C0 there, as the drawn ground already is. The 0-2.5 m strip lies mostly within 3 cells of a wet sea cell (`w = 0`).
4. The pin acts on the crease detail, not on the share: `c_pin = (1 - f) (c - I(c))`, `I` the bilinear interpolant of the four centres (the pin of the unscaled detail, then the share).
   - At a centre `c - I(c) = 0`, so `c_pin = 0` at every centre for any `f`: centre exactness holds in the strip and under the sea.
   - `c - I(c)` is main's pinned detail today (C0 across cell-centre lines, the bilinear interpolant's kinks); the product with a C1 share adds no new kink line.
   - Pinning after scaling (`(1 - f) c - I((1 - f) c)`) would read `f` at the four centres too: more reads, and the share's own variation would enter the interpolant. Not chosen.
5. "Clean": in the strip the ground is `B + L + (1 - f) c_pin + F f R`. The pin's amplitude pattern (calmer spots at centres, ADR 0144 context) is present only where `1 - f > 0`, scaled by it: under the sea as in main today, fading out over 2.5 m of height on the coast. No pattern on land above the strip.
6. Conclusion: the share is unchanged by the pin and is C1 wherever `B + L` is. The pinned crease term in the strip has main's sea-floor regularity times a C1 weight.

### (b) GEN-205's wet test stays bit-equal to the relief-off reference
1. The reference is the same world with the relief term 0 (same split, same pin). The default world without recipes is a different field (no split) and is not the reference.
2. The wet test reads `h_pre` on the plain read at its five points (GEN-205 delta).
3. `h_pre` holds no relief: by definition it is `B + L` composed with `c_pin`. The relief term enters only `h`.
4. With the pin on, `c_pin` is the same function on both sides (same `f`, same detail, same interpolant). So `h_pre` has the same bits with the relief on and at 0.
5. The estimate (base plus faded plain change at the five points) reads no detail; at a centre `c_pin = 0` exactly, so the estimate equals `h_pre` there, as GEN-205 already assumes.
6. The memo of the centre details (a pure cache) gives the same bits whether filled by a relief-on or relief-off read.
7. Conclusion: the halo weights are bit-equal to the relief-off reference with the pin on. Step 0b's `pin = 0` result (0 of 7,632-20,000 points differ) is a special case of the same argument.

### Probe
- The spike's shore path (`ErosionField::shore_eval`, `erosion.rs` 840-931 on `spike/local-relief`) builds the crease with `crease_detail` unpinned and ignores the `pin` key; `shore = 1` "needs `pin = 0`" (`local_relief.rs` 152). A pin switch needs spike code (the bilinear pin of the share in `shore_eval`).
- Not run here; left as task 2.3 with the expected result: `f` bit-equal pin on/off; wet test 0 differ; centre heights `B + L` where `F f R = 0`.

## Driver lattice and reach
- Nodes every 2nd layer cell centre (about 203 m); per recipe the product of node-driver trapezoids at each node; quadratic B-spline over 3 x 3 nodes at a noise-displaced point (up to 0.6 node; owner D4: keep).
- Reach: 1.5 nodes (support) + 0.6 (displacement) = 2.1 nodes = 4.2 cells; a node's `B + L` reads a 4 x 4 stencil, +2 cells: 6.2, declared 7 layer cells.
- Footprint: the field's tile read reach widens by 7 layer cells (STRM-034's halo, WDEF-007's reach). TEST-243 checks 1-8 cells.

## Cube edges
- Noise terms read the world point: continuous by construction.
- Face-plane terms (driver lattice, hex stamps, the node displacement noise in face coordinates) cross-fade over the 2 layer cells next to an edge with `sum w x / sqrt(sum w^2)` of the faces' terms; at a corner three faces.
- The stamp bound's factor grows with the taps a read blends: `sqrt 3` inside a face, `sqrt 6` in an edge band, 3 at a corner (GEN-203 delta). The owner's `sqrt 3` holds inside a face.
- Driver products are smooth values: the variance-preserving form is used for them too (one code path); their bounds are not used by the field's height bounds.

## Bounds
- Per-term bounds: step 0b's proofs (N = 1.9173; billow, ridged, gully, stamps).
- Over a cap: `[-max neg_i, max pos_i]` over recipes that can weigh there (node-product pyramid, as GEN-102). Global per world as the fallback.
- Small caps: E1 uses the recipe range; a tighter per-octave cap bound (centre value plus a Lipschitz term, widened to hold 0) needs `G_N` proven and is an E2 lever if the widths cost LOD selection (TEST-242 reports them; E2's gate counts held-back tiles).

## Slope limit per recipe
- Owner flight 2026-12-17 (F6): 105 tiles held back as too steep over stamps; stamps over about 8 m amplitude read as borderline cliff.
- Rule: a recipe's proven slope bound `S_i` at response 1 must not exceed `tan(slope_max_deg)`; the compiler refuses it otherwise (no silent rescaling).
- `G_N`, the gradient bound of the gradient noise per lattice unit: numeric maximum 3.75 x 1.85 = 6.9375 (lead subagent, 2026-12-18: 25^3 fractions x 400 directions, per corner the best of the 12 gradients, then a local search; maximum at the cell centre along an axis, `2 x 30/16`). Not yet a proof: the compiler's change proves it as step 0b proved `N`.
- Risk: a sound `S_i` includes the warp's Jacobian (rock: `sqrt 3 x 22 x 6.94 / 150` = 1.76, so a factor 2.76) and the damping's derivative; the bound may be loose enough that sensible limits refuse the default rock. Decide with the first measured `S_i` (task 4.4); the alternative is a per-point smooth cap of the recipe's analytic slope.

## Stamps
- Seam: `stamp = Heightmap(<stamp_id>)`; plan slot: content hash, family, `[min, max]`.
- E1 regenerates the spike's exemplar family under GEN-233 (soft clip `c(e)`: identity within 2.5, `2.5 + tanh(|e| - 2.5)` beyond, C2 at the knee).
- Per-recipe method replaces the spike's global `Method`.

## Not ported from the spike (challenge F10, ADR 0144 point 4)
- The thread-local band limit, the env-var recipe install, the static recipe holder.
- The local pin, its radius noise and the 10-60 m sea blend (ADR 0144 point 5: unpinned).
- The `w <= 1e-3` weight cut (a recipe of weight 0 adds exactly 0; no threshold step).
- Run keys `pin`, `relief_scale`, `shore*`, `split*`, `wet_pre`, `slope_read`, `lake_reach`: their chosen values are fixed rules in the spec.

## Open
- The WDEF place of the recipe table (schema step) needs a WDEF ID from the lead with the parser's change.
- The nearest-lake switch at a cascade can step `s_lake` where two lakes' bowls are equidistant; TEST-241 reports the step; a product rule over lakes would be continuous but bald on a lower lake's shore (F13).
- F14 (non-zero-mean billow and ridged bases shift a filtered tile's mean) is E2's.
