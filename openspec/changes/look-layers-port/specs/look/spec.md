## ADDED Requirements

### Requirement: LOOK-017 The look layers' keys
The surface material look SHALL hold the keys of REND-093: per body `blend_d` (from 0 to 1, default 0.05), `blend_k` (from 0 to 4, default 0.5) and `macro` (the amplitude, from 0 to 0.5, default 0.15); per material (LOOK-016's entry and the fallback) `meso` (the slope amplitude, from 0 to 1, default 0, Earth's soil and snow 0.3). The lit plan SHALL carry them into the material uniform's spare lanes; a value outside its range is a refusal naming its key.

Verify: A
Status: planned
Source: Lead 2026-12-11 (S-GroundTex-5 E4, the IDs), SPIKE-163, LOOK-016, CON-04
Detail:
- they replace SPIKE-163's environment switches (`PLANET_SPIKE_E4_*`), never read in the product (CON-04);
- `blend_d` 0 turns the height blend off (REND-091's weights), `macro` 0 the macro layer, `meso` 0 a material's meso-normal;
- the canonical text writes a key only when not its default; a new schema version, and a file of the previous version migrates with the defaults.

#### Scenario: The keys
- **WHEN** a look gives `blend_d = 0.1`, grass `meso = 0.2` and `macro = 0.7`
- **THEN** the first two read and write back equal and `macro` is refused naming its key
