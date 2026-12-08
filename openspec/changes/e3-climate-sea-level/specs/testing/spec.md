## ADDED Requirements

### Requirement: TEST-220 The climate at sea level is tested on the CPU and against the shader
The sea-level climate block and the lapse of GEN-220 SHALL be tested at tier A on the CPU and at tier B against the shader's own code.

Verify: A, B
Status: active
Source: Lead 2026-12-08 (S-GroundTex-2 E3, order #217), GEN-220, GEN-021, TEST-214, REND-074
Detail:
- tier A (`generators/tests/climate`): the texels of a field with no bake do not change with the field's heights; over a lattice with a known elevation and temperature the block is the reader's value of `T + LAPSE * max(e, 0) / 1000` at the 81 positions; with a relief scale every lattice node's converted temperature less the lapse of its scaled elevation is the bake's own temperature (GEN-033: a relief scale moves no climate), and a gathered read of a scaled source equals the direct one; the G-RT fixture lattice converts to the coarse node's temperature at sea level inside its cell, whatever the exact elevation (`fixturebase`); `temperature_at(T0, h)` equals `global::temperature_c(seed, d, h)` to 1e-9 over random seeds, directions and heights from -4,000 to 9,000 m; the known answers of the content hashes and of the version word are re-recorded under `CLIMATE_VERSION` 2;
- tier A (the knee fixture, `materialbench`): on a coast from which the ground rises 1 : 1 to 300 m (its height crosses 100 to 300 m over 200 m of ground), for the level pairs 8-9 to 16-17, the iso-line of five temperatures (at 120 to 280 m of ground) found from `sample_at` over each level's tile moves by less than 5 m per pair; the same search over the pre-change construction (the temperature texels made with the height) moves by more than 50 m at least once, so the bound is not vacuous;
- tier A: the coupled lens's texels plus the lapse of the lens's height equal the lens colour;
- tier B (compute entry `probe_climate` of `ground_probe`): the shader's `tile_climate` over a slot whose climate block holds random f16 words, at texel centres and between them and at heights from -100 to 9,000 m, is within 0.01 K of the twin (the block's bilinear read in f64 less `lapse_c`), and its precipitation within 0.01 mm (at a texel's centre exactly the texel's decode); the bounds are declared in the test's header before the cases;
- a golden candidate of the temperature view or the lit views is a declared change of GEN-220 and goes through `golden-review`.

#### Scenario: The oracle of the lapse
- **WHEN** the shader's climate is read at a texel centre, between texels and at heights from below the datum to 9,000 m
- **THEN** its temperature is within 0.01 K of the twin's and its precipitation within 0.01 mm
