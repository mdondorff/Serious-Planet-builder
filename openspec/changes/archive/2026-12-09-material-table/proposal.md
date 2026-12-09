## Why
ADR 0138 (accepted, owner 2026-12-09): what the ground is made of becomes world data with one CPU answer that placement, physics, sounds and the renderer share. S-GroundTex-3 E2 builds the table and the CPU point query; E3 adds the shader's function against it.

## What Changes (S-GroundTex-3 E2)
- WDEF-021 (new): the surface material table of a body in the WorldDefinition: materials with stable ids, substrates with trapezoid responses over an 11-channel driver vector, ordered overlays, a fallback substrate, the surface-type rules (driver biases and suitability scales); the Earth preset; schema version 3 (a body without a table has the Earth preset of version 3, so the step from version 2 is the identity; a later preset change is a new schema version that writes the former preset into the files relying on it).
- WDEF-022 (new): the table's own hash, folding the regions (polygons, surface types, modes, layers, priorities) and the readers' versions; it is not part of the definition hash, the base hash or the class inputs, so no height key moves with a table or surface-type edit.
- WDEF-012 (modified): a region's content hash leaves out the surface type, and a mode-0 region's points (it cuts no height); a mode-2 region keeps its points in it (they cut the layer's edits, so they move heights).
- GEN-221 (new): the CPU point query: f64, bit-exact on any thread count, reading only keyed sources at fixed cells (the field's lattice normals at level 13, the climate block of the level-13 tile, the commit's channel planes, the liquid source with the body's ocean mask, the regions), never a resident tile; `MATERIAL_FUNCTION_VERSION` 1, implementation id `surface-material-v1`.
- GEN-222 (new): the break-up noise: integer-hash value noise on world cells at 1/32 m, two octaves, three planet-fixed planes blended by the direction, continuous over the sphere.
- TEST-224 (new): the oracles of E2.
- Repro bundles (CON-19) record the table's hash: `TerrainBundle` format 3, `ReproBundle` format 2; older bundles load with no material hash.
- `docs/domain.md`: "surface material" (the lead's file; the entry is proposed in this PR).

## ADR 0138 point 5, as applied
- A mode-2 region's polygon cuts the layer's edits (`generators/src/stamp.rs`, the region mask), so it moves heights: it stays in the region's content hash and also folds into the material hash. Only the surface type and a mode-0 region's points leave the height key. This narrows point 5's wording; an amendment line under ADR 0078 is for the lead and the owner.
- The table cannot be WorldDefinition nodes (every node enters the class inputs and `region_inputs_id`), so it is held beside the nodes, as `height_field` is.

## Not covered (stated in the specs)
- The shader's function, the debug view and the look's appearance per material id (E3).
- The current lit path: LOOK-008, GEN-072, REND-055 and REND-056 stay as they are until E3's switch amends them; LOOK-008's surface-type input is fed 0 by the shader and its CPU twin's callers read no region, and the region overlay (VIEW-030) builds its polygons per frame from the footprint, so no artefact keyed by the definition hash reads a region's surface type (audit of this change).
- Driver paint (ADR 0076): no paint layer exists; the function takes none.
- Lake shores: the shore entries read the height above the sea level; `liquid_depth_m` covers a lake where the liquid source holds one; a lake source over the store is a later reader.
- The query's cost (BUDG-003) is reported by a tier-A timing, not gated: about 80 us a direction on one thread on the `Reference` field.

## Impact
- Format: schema version 2 -> 3 (the identity step: a version-2 file loads, every body has the Earth preset, and it equals the version-3 fixture of the same content); `TERRAIN_BUNDLE_FORMAT_VERSION` 2 -> 3, `BUNDLE_FORMAT_VERSION` 1 -> 2.
- Keys: the content hash of every region item changes once (WDEF-012's new rule), so the tiles of a layer that a mode-2 region clips re-key once; no other key moves.
- No golden changes: nothing draws the material yet.

## Earth-specific values (ADR 0108 points 1 and 4)
- The Earth preset table (WDEF-021) is a preset of the definition, not a constant of the function; it is the only preset (every body has a sea, WDEF-006), and a body without a liquid surface writes its own table without the shore and seabed entries.
- GEN-222's lengths (1/32 m cells, 32 m and 8 m octaves) are ground-detail scales, the same on every body; GEN-221's slope level (13, 32 cells) is lattice-relative (38 m on the Earth, the preset's slope corners tuned to it); `docs/design/adr-a3-earth-audit.md` gains the line.

## Test fixtures
- The version-2 world fixture keeps its content and gains a version-3 twin.
- The schema version pins move to 3, declared: `crates/world-def/tests/liquids.rs` (`SCHEMA_VERSION` 3, two migration steps), `crates/world-def/tests/toml_io.rs` (the pinned canonical texts of the plain, height-field and site worlds now begin `schema_version = 3`, and the newer-version refusal reads 4 against 3).
- The edit-latency scene's region case (TEST-044: the surface type of a label edited from rock to forest) now re-keys no tile: `crates/app/src/editperf.rs`'s check that the two content hashes differ becomes that they are equal, declared; the case still runs and records its time.
- Bundle header pins: `crates/app/tests/gpu_skeleton.rs` and `gpu_world_field.rs` read `planet-terrain-repro 3` with a `material_hash` line (the format-1 copy drops the line); the editor's repro shelf reads `planet-repro 2` as well as 1.
- Region tests that pin the re-key of a surface-type change move to the new rule, declared: `crates/world-def/tests/regions.rs` (`a_region_that_clips_is_filed_in_the_layer_it_clips_and_rekeys_only_what_it_touches`: the surface type no longer re-keys the footprint and moves the material hash instead); none is weakened, skipped or deleted.
