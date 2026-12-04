## ADDED Requirements

### Requirement: WDEF-020 Per-cell and hierarchical quadtree height-delta bound aggregates
`WorldDefinition` SHALL maintain a deterministic `CellBound` aggregate per body, layer, and summary quadtree node alongside `summaries` (WDEF-008), updated in `O(cell_level)` per item edit and rebuilt on radius `reindex`, without altering any definition hash, summary hash, or file schema. `summary_bound`, `layer_bound`, `cap_bound`, and `tile_bound` SHALL return conservative bounds (non-summing max/min for ridges/channels, additive sums for hills/craters/brushes/opaque items, seek target envelopes for plateaus/flatten, zero for regions) by pruning disjoint subtrees and merging contained subtrees in `O(nodes)` without scanning individual items.

Verify: A
Status: active
Source: owner 2026-12-04 (1D / SPIKE-29 per-cell bound aggregate), WDEF-007, WDEF-008, WDEF-014, GEN-028, CON-14, CON-29

#### Scenario: Determinism and containment
- **WHEN** mixed stamps (hill, crater, plateau, ridge, channel, region, brush, opaque) are inserted in different orders, removed, re-inserted, or reindexed
- **THEN** `summary_bound`, `layer_bound`, `cap_bound`, and `tile_bound` are bit-identical, never miss an item returned by `footprint_items_cap`, and `CellBound::apply_to_base` contains every height produced in any application order

#### Scenario: Cluster scaling
- **WHEN** `cap_bound_with_visits` queries a 5,000-item dense cluster over empty ground, a wide covering cap, or a fine cap
- **THEN** the query visits at most `64` summary quadtree nodes (never scanning individual items) and `layer_bound` runs in `6` face-root lookups
