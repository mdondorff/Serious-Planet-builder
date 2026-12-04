## ADDED Requirements

### Requirement: TEST-188 The frustum cut keeps the water of a deep lake in view
Tests SHALL cover REND-071: the node selection over a field that names a lake's level and over one that does not, the world's cut level over its lakes and its flood, and the lit water pass over a deep lake seen from above.

Verify: A, C
Status: active
Source: Lead 2026-12-04 (E3: the owner's `decision: E3 = water over masked ground`), REND-071, LOD-012, GEN-204
Detail:
- tier A, the selection (`frame/tests/lake_cull.rs`): a camera 170 m over a lake whose bed lies 140 m under it looks 12 degrees down: every pixel of the lowest rows whose ray meets the water lies in a selected tile when the field names the lake's level, and some do not when it names none; a lake far from the view changes the selection by nothing
- tier A, the lakes: a channel dug 12 cells out from a lake's edge names the lake's level at its far end and none beside it, and none again once the edit is undone (`lake_flood`); the cut level of a field with lakes nests over random nested caps, wide ones included, and over caps on a face edge, a cap that reaches a lake across the edge between two of its rim points included (`bounds_monotone`); the mask tile's level memo equals the cells' maximum and the box query equals a scan (`cache/tests/lake_read.rs`)
- the world test (`app/tests/lake_flood_edit.rs`): the viewer's world names a lake's level at the lake's centre, inside and on its shore and for a cap wider than the lookup's reach, the sea's elsewhere, and a world with no lake names the sea's level everywhere
- tier C (`gpu_water`): a deep lake seen from above with the class view: every pixel of the lowest quarter of the image whose ray meets the lake is water when the field names the level, and some are not when it names none
- replay (the owner's look rule): frame-25415 over the bench shows water down to the bottom of the frame and no node-aligned edge

#### Scenario: A deep lake from above
- **WHEN** the frame of a camera over a deep lake is planned and drawn with the lake's level named and unnamed
- **THEN** the named plan draws water over every pixel that sees the lake and the unnamed one does not
