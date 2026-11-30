## ADDED Requirements

### Requirement: TEST-170 A coarse node draws the lake it covers
Tier-A tests of the water plan's lake masks SHALL cover a lake narrower than a coarse node's sample spacing (the samples whose footprints hold it are wet, none farther than half a spacing is), a node whose samples are one cell apart (read at their nearest cells as before), the face's outer edge, another lake's body and a dry node.

Verify: A
Status: active
Source: lead 2026-11-29 (S-Erosion-1 side track), REND-065, REND-069

#### Scenario: The narrow lake
- **WHEN** a 10-column lake lies between the samples of a 32-cells-apart node
- **THEN** the coarse node's mask is wet at the two samples whose footprints hold it, where the nearest-cell read made it dry
