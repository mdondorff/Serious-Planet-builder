## Why
The E5 follow-up (#1818) made `LiveLakes` serve only the baked water and the flood, "never the baked bowl", to remove the foam-edged pockets H1-square bowl cells drew on unedited ground (frame-27391). It also dropped the lake's own extent: the baked wet mask is dry where the basin lies above the level on the bake's surface, while the live surface `B + L` lies under the level there, so lake water went missing in cell-aligned blocks, nodes lost their water record and the ground shows as sand, green land or tinted bed in straight blocks (owner's frames 55698 and 7317, the shore teeth of 19035; replays of 2026-12-04: no blocks at #1817, blocks at #1818 and on every build since, with or without edits). Attribution and the one-method test: `lanes/digest/look-S-Erosion-7-e3-shore/regress/`.

Restoring the whole bowl brings the pockets back (27391 has no edit: they are unedited bowl cells; E4's baked water does not hold them). Lead's decision 2026-12-04: the bowl returns only where it joins the lake's water under the live surface.

## What Changes
- `LakeMaskSource::bowl_under(map, face, i, j, surface, token)` (default: `bowl_at`): the lake whose bowl holds a cell under a live surface; `LakeProducer::with_surface_token` gives it the token (the definition's revision).
- `LiveLakes::bowl_under` (GEN-207): the baked water and the flood, and the cells of the baked bowl that stand under their lake's level and are 4-connected to its water through such cells, and the bowl cells beside those or the water (the ring of 8 neighbours: the mask is a superset of where the GPU can find water per fragment; frame-19035's shore teeth); a part of the bowl without water is wet at `BOWL_SEARCH_CAP` cells or more and dry below. A search in a fixed order over integer cell indices; its answer is a function of the cell, the bowl, the flood and the surface; kept per surface token and dropped when the flood's revision moves.
- `FloodOverlay::bowl_stamp`: the revision of `LiveLakes` also moves for an edit whose reach holds a cell of a bowl, so the water plan forgets its answers (`forget_answers`) when an edit cuts or joins a bowl.
- The water plan reads the bowl under the frame's field (`LiveSurface` of `plan_water`: the cut's height and its item revision): `bowl_water`, the node lake masks (`node_lake_mask_under`) and the CPU lake producer.
- REND-065 and GEN-204 name the new rule (GEN-207 holds it); TEST-194 holds the new tests.
- Not touched: E1's halo reads the baked source only (`WaterHalo::new` is given the base source, never a `LiveLakes`).

## Impact
- Specs: GEN-207 and TEST-194 added; REND-065 (statement and Detail) and GEN-204 (Detail) modified.
- Code: `crates/generators/src/{lake_water,lake_flood}.rs`, `crates/frame/src/water.rs`, `crates/app/src/worldfield.rs`; tests in `lake_flood.rs` (tier A), `crates/app/tests/lake_flood_edit.rs` (world test).
- Plans: lake nodes whose water the baked mask lost are planned again (the lake's own bowl joined to its water); a lake whose bowl has no such cell plans as before; worlds with no lake as before.
- Cost: a search per bowl cell asked under a token (memoised per part of the bowl); bounded by `BOWL_SEARCH_CAP`; measured in a perf window (the lead's call).
- Limits: a part of the bowl at or above the cap that holds no water is wet (a bowl that large is the lake's); the connectivity is read through bowl cells, so a bay dug beyond the bowl's rim joins through the flood only (GEN-204).

Expected golden changes:
- none expected: the lit and water goldens draw stubs whose lake source has no bowl of its own (the default `bowl_under` is `bowl_at`)

Bound tests:
- none: no golden changes expected
