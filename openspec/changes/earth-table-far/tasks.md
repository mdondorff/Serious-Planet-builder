## 1. The preset and the schema step
- [x] 1.1 WDEF-021: `SurfaceMaterialTable::earth` is version 4's preset (snow from -1 C, full at -8 C, the owner 2026-12-12); `earth_v3` keeps version 3's (tests: the two presets entry by entry)
- [x] 1.2 WDEF-002: schema version 4; the step from 3 writes version 3's preset into every body without a table (tests: fixtures v1 to v4, bodies left out, listed and explicit)
- [x] 1.3 m9r2.world.toml rewritten as version 4

## 2. The look defaults
- [x] 2.1 LOOK-015: sand 0.48, 0.39, 0.27 (half way; the owner, 2026-12-12); forest (id 10) 0.045, 0.075, 0.03 with grass's roughness
- [x] 2.2 LOOK-016: forest's set Grass004

## 3. Checks
- [ ] 3.1 tier A and B green; prepush
- [x] 3.2a the paired cost at the 10 non-alpine poses: 1 of 10 over 2.5 ms (hills-30m-midday 2.55); the second set's fade measured at the hills poses: the share cut (2.10, a seam) and the ratio fade over [0.44, 0.54] (2.24)
- [x] 3.2b REND-091's ratio fade over [0.44, 0.54], the twin, the tie test, TEST-232's derived bounds and the near-third crossing path
- [ ] 3.2c re-time the 7 other non-alpine poses with the ratio fade after merge (before the archive)
- [ ] 3.2 shader stats of the generated `sm_mean` with ten entries against nine (S4's tool, when merged); one paired REND-077 run in a window from the lead (E1's non-alpine cost at most 2.5 ms)
- [ ] 3.3 the far views (alpine and hills at 300 and 30 km, planet-3000km, planet-12000km, coast-300km) on the product build for the owner's sheet

## 4. Follow-ups (not in this change; the lead, 2026-12-12)
- [ ] 4.1 sand's break-up amplitude k 100 against grass's k 150: the flat-ground sum of sand's fall and grass's rise over 250-900 mm is 1 only at break-up 0.5, off by up to 0.038 at its ends (soil fills the shortfall); equal amplitudes make it exact (numerics review, 2026-12-12)
- [ ] 4.2 the `forest` surface-type rule still scales grass (x 2), not the forest material (id 10) of version 4
- [x] 4.3 the owner's look questions (2026-12-12): sand half way (2.1), snow on today's line (1.1), vegetation's tone kept (its attribution goes to S-GroundTex-6)
