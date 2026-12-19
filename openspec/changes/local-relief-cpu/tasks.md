# Tasks: local-relief-cpu (S-Erosion-10 E1)

PR 1: this change's docs (proposal, design, spec deltas). PR 2: the CPU stage (tasks 1-6). PR 3: the oracle twin (task 7). Tasks 8-9 close E1.

## 1. Provenance of the spike code (CON-27), before PR 1's code follow-ups (lead, 2026-12-18: the milestone's "before PR 1" is read as before the first code PR; this docs PR carries no spike code)
- [x] 1.1 Read every file the spike adds or changes that the port takes (`crates/generators/src/local_relief.rs`, the relief parts of `erosion.rs` and `erosion_layer.rs`, the twin's WGSL, `crates/app/examples/relief_probe.rs`): no copied third-party source (Heitz and Neyret 2018 is a technique, ADR 0144's licence section).
- [x] 1.2 Record the result (files, method, finding) in the PR 2 body; a finding of copied source stops the port and goes to the lead.

## 2. Spike probes (on `spike/local-relief` only; never merged)
- [ ] 2.1 Check `lanes/explorer-outbox.md` first: an OPEN heavy line without its CLOSED line means hold.
- [ ] 2.2 Shore probe: steep rims (over 20 degrees) and flat coasts apart, with rule 2 and the 2.5 m split (ADR 0144 point 6 "prototyped first"; step 0b's rows are the record).
- [ ] 2.3 Sanity check 2 probe: add the crease share's bilinear pin to `shore_eval` (today unpinned, `pin` ignored); rerun step 0b's land-split rows (`B + L`, 2.5 m) with the pin on; expect `f` bit-equal pin on/off, wet test 0 of 7,632-20,000 points differ, cuts and lifts 0; record as `results/e1-step0c.md`.

## 3. Recipe table and plan (GEN-232, GEN-233)
- [x] 3.1 WDEF-023 (reserved by the lead, 2026-12-18): write the WDEF delta (the table's place `[relief.<n>]`, schema step, canonical text).
- [x] 3.2 Parser and faults; canonical text; round trip.
- [x] 3.3 `ReliefPlan`: flat versioned buffer; per-recipe method; stamp slots; plan bytes a pure function of the table and the manifests.
- [x] 3.4 Stamp pack: soft clip `c(e)`, manifest `[min, max]` per family, SHA-256 content hash; regenerate the spike's family.

## 4. Drivers and weights (GEN-231, GEN-232)
- [x] 4.1 Point drivers from `B_s + L_s`: a cubic B-spline read of the bake base (new, drivers only) and `kernel_read`, both with analytic gradient and Laplacian.
- [x] 4.2 Node lattice (stride 2), node products, displaced quadratic B-spline read, cube-edge cross-fade.
- [x] 4.3 `NODE_REACH_CELLS` 7 in the field's read reach; locate the quantity the commit's invalidation and STRM-034 widen by, and write its streaming-spec delta (a prerequisite of PR 2's merge).
- [x] 4.4 Slope bound `S_i`: `G_N <= 3.80` proven; the warp, damping (with `B''`), gully and stamp factors; the guard rule (owner, 2026-12-18: refuse only `S_i > tan(limit)`, no per-point cap).

## 5. Stage, fade, bounds (GEN-230, GEN-234, GEN-203, GEN-205, GEN-187, GEN-109)
- [x] 5.1 The split, `h_pre` with the pinned crease share, `R`, keys (`LOCAL_RELIEF_VERSION` 1, `+localrelief`); a world without recipes bit-equal.
- [ ] 5.2 (PR 2: all but the river-line factor, which waits for line placement in the field) Shore fade: band `max(0.5, 1.125 A_neg)` with the stamps' face-weight factor, lake reach rule 2, cascades by the nearest bowl's level, the net `h += w max(0, min(h_pre, level) - h)` with bind counters; river-line factor.
- [x] 5.3 GEN-205: the sea wet test reads `h_pre` on the plain read.
- [x] 5.4 GEN-203: per-term bounds, the share's corners, the recipe set per cap with the node-product pyramid, `sqrt(n)` stamp factor.
- [x] 5.5 Rewrite the tier-A tests that GEN-187's unpinned land term changes (`crates/generators/tests/runtime_layer.rs` centre cases, the pinned-term bounds in `erosion.rs`) for worlds with recipes; keep them as they are for worlds without (CON-31: rewritten with the ADR, not weakened).

## 6. Tests (TEST-240 to TEST-243, TEST-245)
- [x] 6.1 TEST-240 tier A (PR 2: most statements; PR 2b: the cross-fade RMS statistic, the drivers' 1e-9 identity, the GEN-187 centres, the version key).
- [x] 6.2 TEST-241 tier A fixtures; bench counts in the PR body.
- [x] 6.3 TEST-242 tier A; width table in the PR body.
- [x] 6.4 TEST-243 tier B.
- [x] 6.5 TEST-245 tier A synthetic and tier B bench.

## 7. Oracle twin (GEN-235, TEST-244)
- [ ] 7.1 WGSL compute twin in a test target reading the plan buffer; anchor plus f32 offset per term.
- [ ] 7.2 TEST-244 on WARP and llvmpipe, cube edges, corners, far points.

## 8. Reviews
- [ ] 8.1 numerics-reviewer on PR 2 and PR 3; spec-guardian before archive; verifier before each merge.

## 9. Archive
- [ ] 9.1 Archive the change; delete `design.md` and `tasks.md` (ADR 0055); log fragment.
