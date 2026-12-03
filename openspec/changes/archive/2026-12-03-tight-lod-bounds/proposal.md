## Why
The LOD selection holds a tile back (a capped leaf, ADR 0074) when its height bounds leave its morph interval no room. On the 4-region bench the bound over a 10 m tile at level 20 was 189, 22, 78 and 43 m wide against sampled ranges of 1.8, 0.3, 0.9 and 0.1 m, and it did not shrink with the cap: the layer's pyramid nodes (4 cells of margin), the pin's 4-cell reach and the base's slope scan each set a floor. 89 % of the alpine near-ground poses held a leaf back. The lead (2026-12-02, S-Erosion-6 E4) ordered bounds that are no longer the sum of independent B, L and pin intervals.

## What Changes
- `ErosionLayer::tight_range_over_cap` (the layer's change at fixed grids over the cap's box, plus and minus the read's proven slope times the spacing, and the range of the cells the reads lie between), `ErosionLayer::cap_stencil` (the centres the pin's interpolant reads); `scan_base` intersects the C1 base's range with `tight_c1_range`; `ErosionField::height_bounds` takes the layer's range from it, the pinned term square by square of fixed grids (`ErosionLayer::cap_pieces`, the detail's noise bounds over a square less the interpolant at its corners) and bounds the crease band's blend by the share's interval. Every grid-based term intersects the range it had, so a cap near a face edge or wider is as before; the crease band's blend is bounded by the share's interval for every cap that reaches it. GEN-102 and GEN-109 read as modified.
- Slope constants: `READ_SLOPE_FACTOR` (4, from the monotone cubic read's derivative and the harmonic slope's partials, `HARMONIC_SLOPE_PARTIALS` 1.6), `C1_SLOPE_IN_FACE` (1.875).
- `bound_read` example (the bench read and the containment check); tier A tests in `runtime_layer.rs`.
- GEN-203 added (the bounds over a small cap); TEST-184 added (containment and tightness on the bench, the bars of the lead 2026-12-03).

## Impact
- Specs: GEN-203, TEST-184 added; GEN-102 and GEN-109 modified (a pointer and the blend's bound); GEN-187 and LOD-012 read as before (the new ranges nest with the cap and lie inside the old).
- Code: `crates/generators/src/{erosion_layer,erosion,terrain,global}.rs`, `crates/generators/tests/runtime_layer.rs`, `crates/app/examples/bound_read.rs`.
- Bench (level 20, bound over sampled range p50 / p95): alpine 8.5 / 20.5, hills 6.1 / 8.6, piedmont 7.5 / 17.5, coast 0.8 m / 2.0 m; poses with a capped leaf alpine 19 %, hills 0 %, piedmont 8 %, coast 0 % (from 89 / 37 / 61 / 29 %); every bar of TEST-184 met.
- E1 and E3 widen bounds on the spike (warp radius, kernel and crease margins): the terms stay separable (base, layer, pin, detail), so a margin is added to one.
