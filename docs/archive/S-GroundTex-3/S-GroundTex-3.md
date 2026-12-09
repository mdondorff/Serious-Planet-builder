# S-GroundTex-3: the surface material and the rock and grass spike
Status: closed (owner, 2026-12-09)
Opened: 2026-12-09   Closes by: 2026-12-16   Owner look: 2026-12-16   R&D lane: spikes
Objective: the ground's material is world data with a CPU point query and a GPU function in its bound, the atlas is cheap and on the offline paths, and rock and grass methods are measured against requirements set before the spike.
Out of scope:
- O5; landform-erosion O8; plants, cliffs, painted layers; packs beyond rock and grass; height blend; the T0 encoding.
## Exit items (at most 5)
| # | Item | Mode | Done when | Gate | Park | Lane | State | Result |
|---|---|---|---|---|---|---|---|---|
| E1 | [ground-textures O3] Atlas hygiene | X | one `atlas_cells` per fragment; quadrant read skipped at morph 0, own reads at morph 1; `AtlasSlots::plan` timed, moved to the prefetch pool if over; stills and `test-render` build the atlas with `--channels on`, log level 11-13 nodes | num: loads per fragment (WGSL static count) 8 in the level-11 band, 4 outside; num: `probe_atlas` values bit-equal to today's; num: plan time tier-B bound, RTX figure reported in a window | lane-days 2 -> carried | crusader | done 2026-12-09 | PR 1959, 1960 |
| E2 | [ground-textures O3] Material table and point query | X | the table (own hash with region polygons and surface type, in repro bundles), substrates, ordered overlays, a fallback substrate, the CPU point query, continuous break-up; a region's surface type a driver (WDEF-012, no height re-key) | num: query independent of residency and partition (CON-29, CON-30); num: break-up continuous over the plane switch; num: zero-sum inputs give the fallback | lane-days 3 -> carried | explorer | done 2026-12-09 | PR 1955 |
| E3 | [ground-textures O3] GPU material function | X | oracle after E2: the shader's function on `tile_normal(in)` (never detail normals), appearance by material id with a fallback, a compute-entry oracle, bench views; off by default; per-pixel cost reported against REND-044 | num: hash and break-up bit-exact, weights within 1e-4 of the CPU on identical inputs; func: off changes no golden | lane-days 3 -> carried | crusader after E1 | done 2026-12-09 | PR 1964, 1965; on +15-37 ms |
| E4 | [ground-textures O4] Rock and grass requirements | R | requirement text with reserved IDs: stretch, repetition (autocorrelation peak), rock/grass edge, frame flips at crests, bedded rock under rotation, projection continuity at face edges and levels, luminance drift over altitude, cost per fragment; metric, oracle, proposed bar each | num: each metric on today's shading as the baseline | lane-days 2 -> park, record | spikes | done 2026-12-09 | SPIKE-159 (PR 1954) |
| E5 | [ground-textures O4] Rock and grass methods | P | after D2: two methods (projection, anti-tiling with hex fetch) with macro tint and roughness from moisture, insolation, deposit and noise, on `spike/*`, a minimal loader and validator (licence, sha256, unit normals), the C7 CPU reference sampling, sheet `look/e5-methods.png` | num: E4's bars as D2 sets them; look: the owner picks | rows 2 -> park, keep today's | spikes after E4 | parked E5-record.md | SPIKE-160; M2 carried to S-GroundTex-4 E3 |
## Decisions (at most 3 open)
| # | Decision | Lead's recommendation | Default | By | State |
|---|---|---|---|---|---|
| D1 | Accept the revised ground-class ADR | accept | pauses E2, E3 | 2026-12-10 | accepted (owner 12-09) |
| D2 | E4's bars for the O4 gate | from E4's package | pauses E5 | 2026-12-12 | answered (owner 12-09) |
| D3 | The local asset library (ADR 0139): SPIKE-32's five CC0 sets, every map, a manifest | yes | no download; E5 parks | 2026-12-11 | yes; fetched (owner 12-09) |
## Side track (at most 3 open; outside the 4 KB)
Stage versions: the material function's version (E2), a WorldDefinition migration step (E2, CON-10)
Sprint views: material views (E3, appended); stills with `--channels on` only (default off: none, checked by E1)
| # | Item | Source | Affects the sprint's work | State |
|---|---|---|---|---|
| S1 | E2's far-row same-level tile-edge excess (+9.6 / +7.2 points, levels 11 / 12): attribute (geometry or raster); Tracked in status (explorer after E2) | S-GroundTex-2 E2 (owner, 2026-12-09) | no, because a far-row effect outside O3 and O4 | done (note 2026-12-09-s1) |
| S2 | S-GroundTex-2 E2's owner look (bench sheet, flight of the LOD-stable normals) at this sprint's owner look (explorer prepares the sheet) | S-GroundTex-2 close (owner, 2026-12-09) | no, because a look of merged work | done (look: pass, owner 2026-12-09) |
| S3 | `cargo xtask fetch-assets` for the library (ADR 0139; BUILD-090, TEST-228; spikes) | D3, spikes DEC-6 (the firewall) | no, because a fetch tool: no gate measures it, E5's methods read its files | done (PR 1953; 5 sets, 90 MB) |
## Changes
- 2026-12-09 | Status | draft -> active | owner
- 2026-12-09 | E5 Done when | fetch command -> S3 (firewall) | lead
- 2026-12-09 | E3 Gate | break-up bit-exact = cells, hashes; value in REND-080's bound | lead
- 2026-12-09 | E5 Gate | D2: REND-081 split, REND-083 (c) to O5 | owner
- 2026-12-09 | E5 State | open -> parked (M1 dropped, M2 carried) | owner
## Close
Closed 2026-12-09 (owner: "approve parking E5 ..., closing S-GroundTex-3 (keeping O3 and O4 open)"); report `S-GroundTex-3-report.md`; next S-GroundTex-4.
