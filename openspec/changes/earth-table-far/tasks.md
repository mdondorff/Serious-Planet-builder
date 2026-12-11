## 1. The preset and the schema step
- [x] 1.1 WDEF-021: `SurfaceMaterialTable::earth` is version 4's preset; `earth_v3` keeps version 3's (tests: the two presets entry by entry)
- [x] 1.2 WDEF-002: schema version 4; the step from 3 writes version 3's preset into every body without a table (tests: fixtures v1 to v4, bodies left out, listed and explicit)
- [x] 1.3 m9r2.world.toml rewritten as version 4

## 2. The look defaults
- [x] 2.1 LOOK-015: sand 0.53, 0.44, 0.31; forest (id 10) 0.045, 0.075, 0.03 with grass's roughness
- [x] 2.2 LOOK-016: forest's set Grass004

## 3. Checks
- [ ] 3.1 tier A and B green; prepush
- [ ] 3.2 shader stats of the generated `sm_mean` with ten entries against nine (S4's tool, when merged); one paired REND-077 run in a window from the lead (E1's non-alpine cost at most 2.5 ms)
- [ ] 3.3 the far views (alpine and hills at 300 and 30 km, planet-3000km, planet-12000km, coast-300km) on the product build for the owner's sheet
