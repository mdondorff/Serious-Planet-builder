## ADDED Requirements

### Requirement: TEST-208 A commit's cell set changes only the bed cells that joined a zone through the cut
The bed seam of a commit's cell set (ADR 0136 point 7) SHALL be measured on a fixture and on the bench: a commit baked whole and again with tiles left out, the common tiles compared.

Verify: B
Status: planned
Source: Owner 2026-12-06 (S-Erosion-8 E4, guardrail 2), lead 2026-12-06 (S-Erosion-9 E5: the seam measured through a bed, a results file, a fixture test), ADR 0136, GEN-182, GEN-209, GEN-214, GEN-218
Detail:
- tier B in a tier-A file (`lake_bed_baked`): the fixture face baked as four 256-cell tiles and as three, each tile left out in turn: no cell of the common tiles gains water, 0, 0, 5 and 0 bed cells are lost (the farthest 3 cells from the absent tile), and no stored core differs; the farthest distance is printed, not asserted
- not covered: a floored cell that a bed restores across the cut (the stored change of a common tile then depends on the set, GEN-182, GEN-214); no cut of the bench or of the fixture contains one, so the claim stands by construction
- the bench record (`lanes/digest/sprints/S-Erosion-9/e5-bed-seam.md`): the coast and alpine commits cut eight ways; the stored core differs in no cell, the wet and bowl labels in at most 21 cells within 8 cells of the cut
- when GEN-218 is implemented the counts flip to 0 and the test also bakes the fixture as two commits and compares them with the one commit

#### Scenario: A tile left out of the cell set
- **WHEN** the fixture is baked with and without one tile
- **THEN** the common tiles gain no water, lose the counted bed cells beside the absent tile, and keep every stored core bit for bit
