## Why
- S-Erosion-10 E1 (owner, 2026-12-17): port the local relief of ADR 0144 (points 1-7, 9) to the CPU field in main.
- ADR 0144 (accepted, owner, 2026-12-17) replaces the crease band of ADR 0098 point 2 on land by a sum of recipes chosen by stage drivers, unpinned (amends ADR 0122 point 1 and ADR 0133 point 1 for this term), faded at every water level.
- Spec values come from SPIKE-166 rounds 1-2 and E1 steps 0 and 0b (`spike/local-relief`: `results/results.md`, `results/e1-step0.md` at 5e808c1df, `results/e1-step0b.md` at 1fe28cf6a).
- Owner decisions folded in: port decisions D1-D8 (2026-12-17); B1 yes, B2 yes with margin 0.05, B3 yes (2026-12-18).

## What changes
- GEN-109: in a world with relief recipes the crease detail is weighted by the crease share `1 - f`; a world without recipes keeps today's field bit for bit.
- GEN-187: the pin applies to the crease share only; the local relief is not pinned; the centre equality holds where the relief term weighs 0.
- GEN-203: the relief's proven per-term bounds; every term's range holds 0 over any cap the bounds use; the stamp factor `sqrt n` by taps.
- GEN-205: the sea wet test reads `h_pre` (the ground without the relief); the margin stays an over-estimate under the crease share.
- New GEN-230: the local relief stage, the land split `f = smoothstep(sea, sea + 2.5 m, B + L)` on the stored surface (base plus faded plain change, no halo weight), keys, the default world unchanged, cube edges.
- New GEN-231: the driver interface: point drivers from the smoothed read, node drivers on a fixed lattice through a noise-displaced kernel, the declared node reach and the widened edit footprint.
- New GEN-232: recipes as world data, weights, per-recipe method (noise or stamps), per-recipe slope limit, the stamp-source seam `Heightmap(stamp_id)` with a pack-hash slot.
- New GEN-233: stamp packs: exemplars soft-clipped to +-3.5 RMS, the manifest's per-family range in the pack's hash.
- New GEN-234: the shore fade at the sea and at baked lake levels, the lake reach rule, the safety net, relief 0 on river lines.
- New GEN-235: the WGSL oracle twin of the compiled plan.
- New TEST-240 to TEST-245: the E1 gates as tests with tiers.

## Out of scope
- Band-limited tiles, the morph rule, the default world's cutover, the filtered tile's deviation bound (E2, ADR 0144 point 8).
- Placement layer, heightmap stamp packs beyond the seam, editor hot reload of recipes (S-Erosion-10 out of scope).
- The region bake's lattice fix (B1: O8's pre-bake list).

## Expected golden changes:
- none: the default world has no relief recipes and keeps the crease band bit for bit (GEN-230); E2's cutover declares the lit goldens.

## Impact
- Specs: generator-pipeline (GEN-109, GEN-187, GEN-203, GEN-205; GEN-230 to GEN-235), testing (TEST-240 to TEST-245).
- Code (follow-up PRs of E1): `crates/generators` (recipe compiler, driver lattice, relief stage, shore fade, bounds), a WGSL oracle under `crates/render/tests` or `crates/generators/tests` (tier C), `crates/world-def` (the recipe table's place, WDEF delta with PR 2).
- Keys: every land tile of a world with recipes re-keys; a world without recipes keeps its keys.
- Cost: measured in E2's quiet window (tile generation <= +25 %).
