## ADDED Requirements

### Requirement: GEN-223 The fixture base reads its climate channels bilinearly
The fixture base of the `--regions` world (`FixtureLattice`, VIEW-079) SHALL answer a lattice node between the coarse in-memory lattice's nodes with the bilinear blend of the four coarse nodes in the precipitation and in the temperature at sea level (GEN-220: each node's temperature plus the lapse of its own elevation), less the lapse of the node's own elevation; the elevation stays as it was (bilinear off the regions' rectangles, the exact base inside them). A coarse node off the rectangles SHALL read as the coarse lattice gives it.

Verify: A
Status: active
Source: Lead 2026-12-11 (S-GroundTex-5 side track S2; the owner's F9 frame 27989), GEN-220, GEN-177, VIEW-079
Detail:
- why: the fixture read the climate of the cell corner (`i / ratio`), constant over each coarse cell; the coarse in-memory lattice has 1,024 cells a face edge (about 9.8 km on Earth), its cells on the tile grid, so the surface material's precipitation responses drew one material per node: the 8 to 10 km squares of F9 27989;
- the blend runs in the order the elevation was always blended, so the elevation's bits are unchanged; the continent stays the cell corner's;
- the fixture lives in memory (sampled before the first frame of a run, no stored key), so no cache holds the old climate;
- the field's climate version word does not change with this rule: a persistent mesh cache over the `--regions` world would need it (or a fixture version folded in) to change;
- production stores read their bake with `read_lattice`, bilinear in every channel: only the `--regions` world changes.

#### Scenario: Between coarse nodes
- **WHEN** a lattice node lies between coarse nodes, inside a region's rectangle or outside it
- **THEN** its precipitation and its sea-level temperature are the bilinear blend of the four coarse nodes', and neighbouring nodes differ by the coarse step over the ratio, never by a coarse step

#### Scenario: On a coarse node
- **WHEN** a lattice node coincides with a coarse node off the rectangles
- **THEN** it reads the coarse node's values bit for bit
