# Design: local-relief-cpu (S-Erosion-10 E1)

## Sources
- ADR 0144 (accepted, owner 2026-12-17), points 1-7 and 9; point 8 (tiles, morph) is E2.
- Evidence on `spike/local-relief` (never merged): `results/results.md` (rounds 1-2), `results/e1-step0.md` (5e808c1df), `results/e1-step0b.md` (1fe28cf6a).
- Owner answers: port decisions D1-D8 (2026-12-17); B1 yes, B2 yes margin 0.05, B3 yes (2026-12-18); challenge review answers (2026-12-17).
- Reviews of this change: spec-guardian and numerics-reviewer, 2026-12-18 (findings folded in; see the PR body).

## The field in a world with recipes
| symbol | definition |
|---|---|
| `B + L` | the stored surface: base composed as GEN-099 (no detail) plus the faded plain change (GEN-188); no halo weight |
| `f` | `smoothstep(sea, sea + 2.5 m, B + L)` |
| `c_pin` | `(1 - f) (c - I(c))`: the crease detail `c` (GEN-109) pinned (GEN-187, `I` the bilinear interpolant of the four centres), times the crease share |
| `h_pre` | base plus GEN-205's faded (halo-blended) change, composed with `c_pin` |
| `B_s + L_s` | the C2 driver surface: B-spline read of the bake, smoothed read of the layer |
| `R` | `sum_i s_i r_i v_i` (GEN-232) |
| `F` | `s_sea s_lake s_river` (GEN-234) |
| `h` | `h_pre + F f R`, then the net `h += w max(0, min(h_pre, level) - h)` |

- Order: `B + L`, `f`, `c_pin`, `h_pre`, drivers, `R`, `A_neg`, band, `F`, `h`, net.
- `R` is skipped (exactly 0) where `f = 0` or `F = 0`; the skip changes no bit.
- The relief is added after the composition: not scaled by `k` (spike: `h_pre + fade * rel`).

## Why `f` reads the plain change (numerics review finding 3)
- The spike's `h0` read the halo-blended change. In the port that is circular: the halo's wet test reads `h_pre`, which holds `(1 - f) c_pin`, so `f` would depend on the halo and the halo on `f`.
- The pinned crease at a cell corner can flip a coast cell's wet flag, which moves halo weights 3-6 cells away, so a halo-reading `f` would differ with the pin on and off.
- `B + L` on the plain read is the stored surface (routing and lakes read it; ADR 0144 point 5). It reads no halo, pin, crease or relief, and is C1.
- On the coast strip the halo weight is mostly 0 (within 3 cells of a wet sea cell), where plain and blended reads are equal: step 0b's numbers stand to first order. Not re-measured.

## Sanity check 2 (owner, 2026-12-18): the crease share's pin in the 0-2.5 m split
Step 0b ran `pin = 0` everywhere. The port pins the crease share (ADR 0122 point 1). Argument from the definitions.

### (a) The crease share `1 - f` stays C1 and clean
1. `f` reads only `B + L` (base and plain change). The pin, the crease, the halo and the relief are not inputs of `f`.
2. So `f` and `1 - f` have the same bits with the pin on or off.
3. `f` is C1: smoothstep is C1, the base read is C1 (Catmull-Rom), the plain read is C1 (GEN-188), the coast fade is C1.
4. The pin acts on the detail before the share: `c_pin = (1 - f) (c - I(c))`.
   - At a centre more than two cells from a cube edge `c - I(c) = 0`, so `c_pin = 0` for any `f`: centre exactness holds in the strip and under the sea.
   - `c - I(c)` is main's pinned detail (C0 across cell-centre lines, the interpolant's kinks); the C1 share adds no new kink line.
   - Pinning after the share (`(1 - f) c - I((1 - f) c)`) would read `f` at the four centres: more reads, and the share's variation would enter the interpolant. Not chosen.
5. Clean: in the strip the ground is base + change + `c_pin` + `F f R`. The pin's amplitude pattern (calmer spots at centres) shows only where `1 - f > 0`: under the sea as in main today, fading out over 2.5 m of height on the coast. No pattern on land above the strip.

### (b) GEN-205's wet test stays bit-equal to the relief-off reference
1. The reference is the same world with the relief term 0 (same split, same pin). The default world without recipes is a different field (no split) and not the reference.
2. The wet test reads `h_pre` on the plain read at its five points (GEN-205 delta).
3. `h_pre` holds no relief, and `f` reads no halo: with the pin on, `c_pin` is the same function on both sides.
4. So the wet flags, and the halo weights made from them, have the same bits with the relief on and at 0. No cycle: the weights depend on `h_pre`, and `h_pre` on `f`, which reads no weight.
5. The estimate reads no detail; at a centre `c_pin = 0`, so the estimate equals `h_pre` there, as GEN-205 assumes.
6. The centre-detail memo is a pure cache: the same bits whichever read filled it.
7. Step 0b's `pin = 0` result (0 of 7,632-20,000 points differ) is a special case of the same argument.

### Probe
- The spike's shore path (`ErosionField::shore_eval`, `erosion.rs` 840-931 on `spike/local-relief`) builds the crease with `crease_detail` unpinned and ignores the `pin` key; `shore = 1` "needs `pin = 0`" (`local_relief.rs` 152). A pin switch needs spike code.
- Not run: this subagent's worktree isolation refuses git in the spike worktree, so no commit to `spike/local-relief` was possible. Left as task 2.3, with the expected result.

## Driver lattice and reach
- Nodes every 2nd layer cell centre (about 203 m); per recipe the product of node-driver trapezoids at each node; quadratic B-spline over 3 x 3 nodes at a noise-displaced point (up to 0.6 node; owner D4: keep).
- `height_over_sea_m` at a node reads `B + L` (plain), so no driver reads the halo.
- Point drivers read `B_s + L_s`: the C1 base's gradient kinks at bake lattice lines and its Laplacian steps there (numerics review finding 4), which a curvature-keyed recipe would turn into grid steps.
- Reach: 1.5 nodes (support) + 0.6 (displacement, convex cross-fade) = 2.1 nodes = 4.2 cells; a node's `B + L` reads the plain 4 x 4 stencil, +2 cells: 6.2, declared 7 layer cells.
- The field's read reach is the larger of its reach without recipes (GEN-205's halo, which already reaches beyond 7 cells near water) and 7. TEST-243 reads `r` from the field.

## Cube edges
- Noise terms read the world point: continuous by construction.
- Face weights `w_f`: smoothstep of the distance to the edge over 2 layer cells, `sum w_f = 1`, one three-face blend at a corner.
- Stamps (zero-mean, faces independent): `sum w_f x_f / sqrt(sum w_f^2)`; point bound factor `sqrt 3 / sqrt(sum w_f^2)` (continuous); cap factor `sqrt 3`, `sqrt 6`, 3.
- Node products and the displacement: convex `sum w_f x_f` (the variance-preserving form would raise two equal products 1 to 1.41; spec-guardian finding 1).

## Bounds
- Per-term bounds: step 0b's proofs (N = 1.9173; billow and ridged top 2.9399 rounded up; gully; stamps).
- Over a cap: `[-max neg_i, max pos_i]` over recipes that can weigh there (node-product pyramid, as GEN-102). Global per world as the fallback.
- Small caps: E1 uses the recipe range; a tighter per-octave cap bound needs `G_N` proven and is an E2 lever if the widths cost LOD selection (TEST-242 reports them; E2's gate counts held-back tiles).

## Slope limit per recipe
- Owner flight 2026-12-17 (F6): 105 tiles held back as too steep over stamps; stamps over about 8 m amplitude read as borderline cliff.
- Rule: a recipe's proven slope bound `S_i` of `v_i` at response 1 must not exceed `tan(slope_max_deg)`; the compiler refuses it otherwise. `S_i` does not bound the drawn slope (weight, response, split and fade gradients times `R` add to it).
- `G_N`, the gradient bound of the gradient noise per lattice unit: numeric maximum 3.75 x 1.85 = 6.9375 (25^3 fractions x 400 directions, per corner the best of the 12 gradients, then a local search; maximum at the cell centre along an axis, `2 x 30/16`; reproduced independently by the numerics review). Not yet a proof.
- Risk: a sound `S_i` includes the basis factor (2 for billow and ridged), the warp's Jacobian (rock: `sqrt 3 x 22 x 6.94 / 150` = 1.76, a factor 2.76) and the damping's derivative; the bound may be loose enough that sensible limits refuse the default rock. Decide with the first measured `S_i` (task 4.4); the alternative is a per-point smooth cap.

## Stamps
- Seam: `stamp = Heightmap(<stamp_id>)`; plan slot: content hash, family, `[min, max]`.
- E1 regenerates the spike's exemplar family under GEN-233 (soft clip: identity within 2.5, `2.5 + tanh(|e| - 2.5)` beyond, C2 at the knee, `libm::tanh`).
- Per-recipe method replaces the spike's global `Method`.

## Not ported from the spike (challenge F10, ADR 0144 point 4)
- The thread-local band limit, the env-var recipe install, the static recipe holder.
- The local pin, its radius noise and the 10-60 m sea blend (ADR 0144 point 5: unpinned).
- The `w <= 1e-3` weight cut (a recipe of weight 0 adds exactly 0; no threshold step).
- `libm::pow` for the blend power (integer powers by multiplication, CPU and twin alike).
- Run keys `pin`, `relief_scale`, `shore*`, `split*`, `wet_pre`, `slope_read`, `lake_reach`: their chosen values are fixed rules in the spec.

## Open
- The WDEF place of the recipe table (schema step) needs a WDEF ID from the lead with the parser's change.
- The home of the field's read reach in the streaming spec (STRM-034 / the commit's invalidation) is a delta of the stage's change.
- The nearest-lake switch at a cascade can step `s_lake` where two lakes' bowls are equally near; TEST-241 reports it; a product rule over lakes would be continuous but bald on a lower lake's shore (F13).
- ADR 0144 point 1 says land is where the ground without relief stands above the sea; the spec splits on the stored surface `B + L` over 2.5 m and keeps a crease share there (owner, 2026-12-18). Whether the ADR needs an amendment line is the lead's call (ADR 0078).
- F14 (non-zero-mean billow and ridged bases shift a filtered tile's mean) is E2's.

## PR 2 port notes (the CPU stage; lead subagent, 2026-12-18)
- Origins (CON-27): the integer hash's finalizer is the "lowbias32" parameter set (C. Wellons, hash-prospector, public domain; the same function as `surface_material.rs`); the gradient noise with its quintic fade and 12 edge gradients is K. Perlin, "Improving Noise", SIGGRAPH 2002; the hex tiling is Heitz and Neyret 2018 (ADR 0144); derivative damping and domain warping are known procedural-terrain techniques. All own code; SHA-256 (FIPS 180-4) is written in `local_relief/sha256.rs`, no new dependency.
- Provenance check of the ported spike files (task 1): `results/e1-step0c.md` section 1 (no copied third-party source).
- Modules: `local_relief/{noise,stamps,plan,sha256}.rs` (pure arithmetic over the plan), `erosion_relief.rs` (a child module of `erosion`: split, crease share, `h_pre`, drivers, lattice, fade, net).
- Plan buffer: `u32` words, a header of 8, 8 fixed slots of 512 words, 8 words of SHA-256 per pack; an `f64` as two words. The CPU decodes the words (`ReliefPlan::from_words`) and evaluates the decoded recipes.
- Dropped from the spike: the shared warp (owner, 2026-12-18), the band limit, the env-var install, the static holder, the sub-12 m column, the local pin, the weight cut.
- The node read's displacement is normalised by the noise's value bound so it is at most `NODE_JITTER` (the spike's could reach about 3 spacings, beyond the declared reach).
- Nodes beyond a face's edge are the face plane's continuation: the drivers at that direction (a function of the direction alone); the faces' lattice reads are cross-faded convexly.
- The response's height `height_over_sea_m` is read at the point (`B + L` minus the sea), not through the lattice: continuous and one read fewer.
- The fallback's weight is `max(0, 1 - S)` times its lattice product and its point trapezoids (a fallback without point trapezoids, as both fixtures, takes the node product alone).
- Implementation ids: the layered ids with `+localrelief` appended (`cpu-erosion-v2+band+layer+localrelief`); the relief channels' `+relief` sits earlier in the id.
- `B_s` applies active relief channels `m + k (e - m)` at its 4 x 4 bake stencil nodes (PR 2b, L6) and uses the exact analytic `TangentWarp` Jacobian and harmonic Laplace-Beltrami operator (`smoothed_on_face` removes the outer half-cell clamp and reads ghost cells across face edges, PR 2b, L5).
- Completed in PR 2b: GEN-203's per-cap recipe set (tile-aligned node-product pyramid, exact crease-share corners, sea skip, per-regime `sqrt(n)` stamp factor), `HeightField::read_reach_rad()` widening in `SelectionCache::keep_across` (STRM-034), face-symmetric 6-face `relief_nearest_bowl` (L4), NaN net guards, TEST-240 remaining items, TEST-242, TEST-243, TEST-245, and GEN-187 `runtime_layer.rs` coverage. Still waiting on line placement in the field: the river line's `s_river` (`s_river = 1`).
- Measured: the slope bounds of the fixtures from the compiled plan: noise rock 19.39 (87.05 deg), meadow 1.064 (46.78 deg); stamps rock 14.37 (86.02 deg) with the built-in clipped pack. The built-in pack: rock `[-3.4997, 2.7893]`, meadow `[-3.3104, 3.3785]`.

### PR 2 review answers (2026-12-18)
- Superseded above: "`G_N` ... Not yet a proof" and the per-point cap alternative (section "Slope limit per recipe"): `G_N <= 3.80` is proven and the rule is a guard only (owner, 2026-12-18; GEN-232's table).
- Proof summary of GEN-232's factors (`spike/local-relief` ca5e1c8c4, `results/e1-step0c.md` 3): `G_N` by interval branch and bound over `f in [0, 1/2]^3` sorted and the three cube faces of `w` (42.5 M boxes under 3.80; lower bound 3.75 at the cell centre); `H` the maximal row sum `2 x 2 x 5.7735 + 2 x 3.75` and `2 x 4 x 1.875^2 + 2 x 3.75` (5.7735 = max |fade''|, 1.875 = max |fade'|); `B''` = `0.02 / 0.01^1.5` at `n = 0`; damping `max_x 2x / (1 + x^2)^2 = 9 / (8 sqrt 3)`; gully profile `1 / (2 sqrt 1.03 sqrt 0.03)`, wave `2 sqrt 3 x 1.875 + 2 pi x 1.3`; hex weights `12 sqrt 3 / hh` at the centroid (analytic), face plane 1.5 at a face corner (1.4999995 by grid search), each with 1 % margin.
- The curvature driver uses the inverse metric of the face's cell axes (`(bb lxx - 2 ab lxy + aa lyy) / det`; numerics review M1).
- Where a recipe reads a channel driver (soil, moisture, erosion or fill depth) the channels' identity enters the keys and the field takes a fresh id (numerics review H1).
- Resolved in PR 2b: L4 (face-symmetric 6-face nearest-bowl search with symmetric `(d, level, f, cj, ci)` tie-break), L5 (unclamped ghost-cell `smoothed_on_face` with exact analytic `TangentWarp` Jacobian), and L6 (relief channels `m + k (e - m)` in `relief_bspline_base`).
- ADR 0144 points 1 and 5 against the spec's split on `B + L` and the pinned crease share: an amendment line is the lead's call (ADR 0078).
