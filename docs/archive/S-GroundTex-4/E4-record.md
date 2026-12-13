# S-GroundTex-4 E4 record: E1 and M2 together, looked at (promoted into O5)
Row: E4 [ground-textures O3, O4], mode P, lane crusader (the lead's orders and the owner's notes, 2026-12-10)
Final state: promoted into O5 (owner, 2026-12-10, D1 with Carbon)
Research package: `spikes/sgt4-e4/results/` (#1978; on main); code on `spike/sgt4-e4` 47f74f2e3
## Criteria (set 2026-12-09; the gate amended by D2, 2026-12-10)
| Criterion | Class | Value and date set | Result | Verdict |
|---|---|---|---|---|
| Ground shading | num | at most 2.5 ms at every baseline pose (D2, 2026-12-10; was 2.0) | 2.11-3.39 ms: hills 2.12-2.26, piedmont 2.11-2.44, coast 2.11-2.42, alpine 2.65-3.39 (RTX, front to back, 2026-12-10) | non-alpine 10 of 10 pass; alpine 3 of 3 over |
| Terrain pass | num | BUDG-002's 5.5 ms terrain share (D2), reported | 3.65-5.63 ms; alpine-30m-midday 5.63 | reported |
| Split | num | E1, M2 per pose (owner's note 2, 2026-12-10) | E1 0.59-1.06, M2 1.33-2.49 ms (about two thirds); E4 over today's product +0.37 to +1.22 ms | reported |
| Oracles | num | SM-O4, E5-O5, overdraw O1-O3 pass (2026-12-10) | all pass on WARP at 155ef6915, E5-O5 with E4 on and off; E5-O5 with E4 on again at 47f74f2e3 (`raw/oracles.txt`) | pass |
| Bench sheet | look | against L11's sheet (2026-12-10) | L11 equal to E3's final sheet; E4: no hole, seam, grid or swirl; colours from the function | pass |
| 4-region flight, stills | look | owner's look (2026-12-10) | owner, 2026-12-10, in the lead's session: "generally positive and promising"; too little variance at 20-100 m (results.md, `look-index.md`, `flight.md`) | positive |
## Owner's decisions
- D2 (owner, 2026-12-10): option A, 2.5 ms. E4's gate is amended to it.
- D1 (owner with Carbon, 2026-12-10): E1 and M2 are promoted into O5.
## Look findings and what they became
- Gloss: M2's Grass004 roughness (0.26) replaced the look's 0.75. Fixed on the tag (47f74f2e3): roughness is the slot's appearance roughness times the texel's ratio to the set's mean. The cost table is 93091617f's; the fix adds up to two one-texel last-mip reads and two uniform reads per fragment, unmeasured.
- Coast 2-15 m flat: M2 replaces today's detail normal octaves. A look question to the owner.
- Hard curved outlines in both columns: terrain geometry (the crease band, GEN-109), shown by the no-detail still.
- F9 27989 (hills edge, 56 km): staircase water at the region edge is world data (also without E4). The square blocks come from E1's per-node liquid depth (REND-080). An O5 item.
- F9 31857 (alpine, 2.5 m), the ellipse with a hard edge: E4's top-two cut by material slot (two soil-set slots merge and drop grass, the third), inferred, not measured. The fix class: sum per set before the top two. An O5 item.
## What stays on the tag
- `spike/sgt4-e4` 47f74f2e3: the merge of cceee5aab, f1c21f5bc and 6176171a3; `PLANET_SPIKE_E4`; `e4_sets_packed` (the Earth preset's slot-to-set map); the roughness fix; look-compare's per-variant `--look`; `spikes/sgt4-e4/run.md`.
- The run used SPIKE-162's ungrouped order, not REND-089's grouped order.
- Look material: `lanes/digest/sprints/S-GroundTex-4/e4-look/` and `e4-flight/` (outside the repo).
