## Why
`SPIKE-29` (`spikes/edit-scale/results/results.md`, `docs/status.md`) identified that coarse-cap height-bound queries over 5,000–20,000 authored items scan every item in the cluster (`3.75 s` at 5k, `9.4 s` at 20k on cold plans) because `WorldDefinition` kept Merkle hashes in its summary quadtree (`WDEF-008`) without per-cell height-delta aggregates.

## What Changes
- `crates/world-def/src/summary.rs`: add `CellBound` (`from_item`, `from_items`, `merge`, `apply_to_base`) with deterministic `(priority, id)` folding, non-summing ridge/channel extrema (`GEN-028`), seek target envelopes (`Plateau`/`BrushKind::Flatten`), and `-0.0` canonicalization (`CON-14`).
- `crates/world-def/src/lib.rs`: maintain `summary_bounds` in `refresh_summary` (`O(cell_level)` per edit) and `reindex`; expose `summary_bound`, `layer_bound` (`O(6)`), `cap_bound` / `cap_bound_with_visits` (top-down pruning quadtree walk), and `tile_bound`. Zero changes to hashes, keys, TOML schema, or hot crates (`crates/generators` can adopt `cap_bound` in a later sprint without touching `world-def`).
- `crates/world-def/tests/cell_bounds.rs`: Tier-A tests (`WDEF-020`, `TEST-193`) covering determinism, containment over all 7 stamp kinds + opaque items, cross-face queries, 5,000-item cluster node visit bounds (`<= 64`), and input validation.

## Impact
- Specs: `WDEF-020` added in `openspec/specs/world-definition/spec.md`, `TEST-193` added in `openspec/specs/testing/spec.md`.
- Code: `crates/world-def` only (cold zone under `BUILD-087`); zero schema bump, zero generator/cache/render/golden changes.
