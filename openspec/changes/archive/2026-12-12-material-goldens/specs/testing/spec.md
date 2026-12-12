## ADDED Requirements

### Requirement: TEST-235 The lit ground with the surface material and the CI pack is pinned by goldens
The lit terrain path with a surface material part and the committed CI pack bound (REND-090, REND-091) SHALL be checked against goldens per adapter at four views: the pad at eye height, a hill flank from 30 m, the shore and the site from 3 km.

Verify: C
Status: active
Source: Lead 2026-12-11 (D2 prep of S-GroundTex-5; the golden dry list found no golden drawing the material path), S-GroundTex-5 D2, REND-090, REND-091, LOOK-015, LOOK-016, TEST-231 (the CI pack), ADR 0017; first goldens blessed by the owner 2026-12-12
Detail:
- the site: `gpu_ground_look`'s (20 N, 30 E, two stamped hills and a crater), the lit path with the atmosphere, exposure fixed at EV 14.5, the sun 40 degrees up, 640 x 360;
- the tiles carry a temperate climate in every climate texel (15 C, 800 mm a year), so the Earth table's substrates decide by slope; every node is the grass surface type;
- the part is built as the app's material plan builds it: `build_part` with the default look's appearances, its texture sets, f0 and metallic (LOOK-015, LOOK-016), the function on;
- the shore: the reference field's first coast east of the site along its latitude (where the height crosses 0 m), the eye 60 m over the waterline looking out to sea, 15 degrees down, every node's sea level 0 m: the material's shore band and the seabed under the liquid; no water surface is drawn;
- the goldens are exact per adapter (ADR 0017); their first candidates are the owner's `/bless`.

#### Scenario: The four views
- **WHEN** the test draws the four views with the CI pack bound and the part on
- **THEN** each view covers more than 10,000 terrain pixels with more than 1,000 colours and matches its golden exactly
