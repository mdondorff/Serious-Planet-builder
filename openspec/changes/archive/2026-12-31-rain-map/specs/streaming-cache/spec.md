## ADDED Requirements
### Requirement: STRM-091 The rain map is a record of the global bake
The global bake SHALL store its rain map (GEN-243) as one record of kind 22 under a key that has the bake's stage key as its source. `build_global` SHALL write the record when the store does not hold it under that key, from the stored blocks, without baking a block again; `verify_global` SHALL compare it with the map recomputed from the stored blocks. A store without the record SHALL open, and its far tiles SHALL draw their own rain.

Verify: A
Status: active
Source: owner 2026-12-31, ADR 0148 (proposed), GEN-243, STRM-012, STRM-025
Detail:
- key: kind 22, the root tile of face 0, the stage key as source, the bake's resolution under tag 4, implementation `rain-map-v1`, no reads; another rain is another stage key and so another map;
- payload: codec version (u8), the bake's resolution (u32), raw length (u32), one LZ4 block of the codes as a plane of low bytes and a plane of high bytes; at most 3.2 MB before the LZ4 block;
- a hostile header is refused before anything is allocated;
- a store made before this record gains it with `generate --global-dir DIR`; until then the world says so once, naming that command.

#### Scenario: Built once, added to an older store
- **WHEN** a bake is built on 1 and 3 threads, built again, and a store with every record but this one is built again
- **THEN** both maps equal the map of the same bake in memory, the second build writes nothing, and the older store gains only the map

#### Scenario: Verified
- **WHEN** a map with one wrong node, and one with an unknown codec version, stand under the current key
- **THEN** `verify_global` names the node and the damaged record
