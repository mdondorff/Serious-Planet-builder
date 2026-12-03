## MODIFIED Requirements

### Requirement: STRM-081 The local change L is a kind 13 record of layer version 3
The local change L of the new chain SHALL be stored as one record of kind 13 per tile: layer version 3, codec byte 4, the core's change in 0.25 m counts with K7's stats block, and no fill channel. An optional water section (empty for a tile without a lake) is outside the key, for the lake water mask and the lakes' bowl (GEN-167); a record of codec 3 (a commit baked before the bowl) is read with its bowl as its water, and any other codec is refused naming what was found.

Verify: A
Status: planned
Source: Architect 2026-11-10, item 14 (GEN-156), item 15; lead 2026-12-02 (S-Erosion-6 E5: the bowl in the water section; codec 3 still read; owner 2026-12-03 `decision: e5 codec c`)
Detail:
- the key covers the base's identity, K7's other inputs, the tile grid, K7's parameters and the kernel versions
- a record of the previous layer version, of another key or damaged is refused naming what was found; a tile of another key is never mixed in
- the water section is returned as stored and capped; codec 4 holds the bowl; codec 3 is codec 4's layout with the water rows alone, read, never written, so the commits baked before stay readable

#### Scenario: Round trip and refusals
- **WHEN** a tile of L is written and read, and read under another base, parameters or version, and a payload is damaged
- **THEN** the core is within half a quantisation step with the stats equal and the clamped cells counted, a previous-layer record is refused with both versions in the message, and every other mismatch is refused or reads as absent as stated
