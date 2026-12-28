# Parking list

Owner, 2026-11-12 (ADR 0120). These items are outside the current milestone, one line each. Nobody works on them. Only the owner moves an item into a milestone; when one moves in, another moves out or the date moves. New owner ideas land here by default. Each line ends with its source and, where useful, its trigger.

## Bugs and look items (owner flight of S-Instancing-1 R1, 2026-12-22; binary `perf-r1` 5b350abab: R1 spike merged with main, alpine and piedmont, seed 14)
- LOD blend changes with camera rotation: turning makes some tiles pop in or draw with another LOD blend value; terrain looks sharp while turning and blurrier when still (owner). Canon line: popping between LOD levels in flight is a fault. Mechanism unknown (the lead's guess, not measured: view-direction-dependent LOD selection or morph). No capture; next flight: F9 during a turn and still. 2026-12-27: frames of a turn or flight were drawn without morph, fixed by #2153 (LOD-017); the owner's look decides whether this item is closed.
- Tiles do not stay resident on a small turn: from a fully loaded view, turn about 10 degrees, wait for loading, turn back: parts of the first view load again (owner). Recurrence of 'Flight performance' P1 (2026-12-11, section 'Next sprint (owner, 2026-12-11)'); repro: the same turn-and-back path in the residency replay planned there. 2026-12-26: cause found (a maximised window kept the tolerance of its small start) and fixed by #2154 (VIEW-006); the owner's look decides whether this item is closed.
- A clear rectangular shape seen once on the ground, not found again (owner); grid canon line; no capture.

## Bugs and look items (owner flight of S-GroundTex-8 E1, 2026-12-17; captures in `lanes/digest/sprints/S-GroundTex-8/flight-2026-12-17/`)
- Hard straight-edged material blends (frame 38416, alpine, 2.7 m): grass against scree in triangle and polygon shapes; the lead reads mesh-triangle edges of per-vertex material weights (not measured); grid canon line; on main. Judge with N2 (rock flecks on relief flanks, SPIKE-166) on the E3 port's first sheet (owner: track for now).
- Lake water missing in tile-aligned rectangles, with a striped specular pattern (frame 91603, about -2.3 / +7.9, outside the 4 regions over the 1024-cell bake, 593 m): lakes canon line (as frame 23074); mechanism unknown (the frame's per-tile water plan or the coarse lake mask). Owner: a bug, not from this sprint.
- P2 bug: F9 then a window resize while the F9 capture is being written hangs the process (likely indefinitely; owner, 2026-12-17).
- Liked: natural material blend into the rock shape below (frame 43892, alpine, 2.5 m; owner: "stellar"), a target for the blend fix above.

## Next sprint (from S-GroundTex-7, 2026-12-15)
- Alpine `<= 2.5 ms` cost levers (owner, 2026-12-15: D3 parked `SPIKE-165` per-node `sm_mean` pruning because static 3-entry `ceil3` saved only `-0.079 ms` / `-3,712 B` at `0 B local`, `docs/archive/S-GroundTex-7/E3-record.md`): attack `material_breakup` (`-10,368 B`, 24 hashes/px) and/or M2's 2nd texture set (`-28,544 B`, second `e5_sample_f` on blended pixels).

## Ground textures
- Dust, sand and gravel patches as a ground material layer, keyed by drivers (water, slope); the near-range counterpart of instancing O7 (owner, 2026-12-22; reference 03 in `SeriousPlanetData/library/references/look-2026-12-22/`).

## Build tooling
- Shared compile cache (sccache 0.22.0, S-Instancing-1 S2 probe, carbon 2026-12-21): 85 % hits but a warm fresh target only -24 % wall (3.2 against 4.2 min), binaries identical but timestamps; misses are the heavy crates because 6 proc-macro crates rebuild per target and cascade; test binaries never cache. Retry only if fresh worktrees become frequent, with `/Brepro` and `CARGO_INCREMENTAL=0` (stats `SeriousPlanetData/tmp/ag2/sccache-probe/stats.txt`).

## Owner items moved from docs/status.md at P3's closure (2026-11-27)
- For later planning: owner test 2026-10-27 groups F and G scope, the 1 m / 500 m exception (`docs/milestones/M8/owner-test-2026-10-27/README.md`).
- Sunset shadow look: the sky ambient as a hemisphere average is dark at a 7 degree sun; options: sky light plus a lift, sky light as is, or the old term. Every lit and sky golden moves with it; SPIKE-96 follows. The ADR 0095 draft never reached the repo.
- Architecture re-plan and the A/B gate (owner, 2026-11-08; SPIKE-104, SPIKE-105): phases, items and the A/B gate in `docs/archive/P3/briefings/terrain-prototype.md` (archived 2026-11-27; its gate contract lines are in `docs/design/terrain-target.md` section 14); deferred with no date (owner, 2026-11-15).
- Smooth base as default (GEN-107, `cpu-erosion-v2`): draft #1137 switches the default; decide with the base work (river graphs and hydrology section).
- World-build share values (ADR 0097, BUDG-014): terrain 40 %, future content 40 %, margin 20 % of a 24 h day, proposed.
- Cliffs (SPIKE-94, #1082): asset library or procedural only; the Alps' 4.3 % of area above 45 degrees as the v1 coverage.
- Optional: the M6 retest list (`docs/archive/M6/briefings/m6-owner-test-plan.md`, "Retest"); excluding the repo's `target` folders from Windows Search indexing.

## Sprint process (ADR 0130), deferred checks (2026-11-28)
- Built only when a sprint's close review shows the need (the combined plan's stage "Later"):
  - the gate-ledger park counters (`exit` cell, `days`, `look-unjudged`); until then the lead reads park criteria by hand;
  - the full rewrite of `docs/routing.md` and the `CLAUDE.md` folding (plan item 9);
  - the skills `/record` and `/defect-ladder`;
  - `plan`'s checks left out of BUILD-074: a criterion's date set against the exit's first ledger row, A2 (unprefixed owner messages change nothing), the capped-row limit while three decisions are open, a closed spike without a `Decision:` line.
- M-Erosion: superseded by the epic `docs/epics/landform-erosion.md` (ADR 0131, owner, 2026-11-28); the plan draft stays in the lanes digest `review/m-erosion-plan-draft-2026-11-27.md` as reference.

## Look faults from S-Erosion-1's flight (owner, 2026-11-29; next-sprint candidates, the epic placement decided at the next sprint's open)
- Coarse ground-colour blocks at about 300 km: large green and grey blocks with straight edges (owner image: lanes digest `review/2026-11-29-coarse-ground-blocks-300km.png`; seen before, never tracked). The per-texel reading is refuted (`render/src/compact.rs:454-467` reads the 9 x 9 climate block bilinearly); a straight edge where baked driver values meet neutral ones (`generators/src/compact.rs:379-400`) fits better. Cheapest check: the J soil and moisture views at the owner's 300 km pose (explorer, 2026-11-29). Long-standing (owner, 2026-11-29); a sprint look fault that traces back to it is not counted against the sprint.
- Pixelated gullies: single-cell D8 trenches with one-cell levees in K7's stored cells (crusader's attribution; the line cite is to be corrected: `k7.rs:745-751` is the stats path, the burn's one-cell line `k7.rs:471-479` runs only with rivers on); fix in K7 with a width law (a 2-3 cell V) that keeps the multi-layered flank streams (lanes digest `look-S-Erosion-1-E3-attribution.md`).
- Retired term `chunk_stage`: the world-definition setting (hashed, WDEF-018) and the M8 envelope log field still carry it (14 spec-lint warnings); renaming them is a format change for the owner, with the next store-version change (crusader, 2026-11-29).
- Lakes cut off at node edges: the 32 x 32 mask premise was false; the frustum cut dropped lake nodes (fixed by #1826, ADR 0134). Left, identical with the cut off (crusader, 2026-12-04, `look-S-Erosion-7-e3-shore/fix/`): 19035 ground teeth with dark wedges along node edges on the near shore, 27391's straight baked south edge, 11912's small notches; the owner's E3 look decides what stays here. The 19035 teeth, the green land cut into node-aligned sand blocks (frames 55698, 7317) and 11912's cut were the regression of #1818 (the bowl dropped from `LiveLakes`, the lake-level tint), fixed by e5-bowl-tint-restore (2026-12-05; the S6 sheets `look-S-Erosion-7-e3-shore/regress/cmp-s6-<pose>.png`). Accepted with the whole bowl: 27391's foam-edged pockets and 11912's dark pools are back (they are in #1817's picture); a connected-bowl rule that keeps them dry exists on the branch `spike/e5-bowl-connected` on origin (kept, not merged) (GEN-207 draft, tested, reviewed; waits for the owner's word after the replay).

## River graphs and hydrology (parked 2026-11-26, ADR 0129)
- Local relief 0 on river lines (GEN-234 `s_river`, ADR 0122 point 2's fade; owner 2026-12-19, deferred from S-Erosion-10 E1): the factor is 1 today; trigger: line placement reaches the erosion field; then un-ignore `the_river_line_is_zero_on_the_trench` (TEST-241).
- `--rivers on` deprecated (owner, 2026-12-02): the H1 -> K7 raster burn is never measured or gated in new lake or erosion work. Plan: an ADR 0132 amendment removes the `--rivers` bake switch (GEN-193, BUILD-078's flag, the `rivers` staleness key of TEST-168), keeping `frame/river.rs`, `render/graph.rs` and `graph_store` for post-erosion vector rivers; in O8 with the store schema (lead's recommendation) or alongside S-Erosion-6 E5 (owner's choice).
- **Retire the `--rivers on|off` bake/CLI/viewer dual mode** (needs a small ADR amending ADR 0132 point 2 when scheduled; owner, 2026-12-18):
  - **Retire:** `--rivers on|off` flag and commit filtering across `app`, `cache`, `xtask`, `flightreplay`, `openspec`; GEN-177 legacy `--rivers on` bit-exactness; K7 raster trench burn (`burn_channels_wide`); and bake-time kind-20 `ChannelGraph` writes (the two-grid `814 m -> 102 m` burn is structurally superseded by ADR 0132 and does not transfer to rivers-after-erosion).
  - **Keep:** producer-agnostic runtime river planning and GPU SDF rendering (`frame/src/river.rs`, `render` river path, `gpu_rivers.rs` — reusable for `docs/design/rivers-after-erosion.md` once the 1-cell width floor is lifted), the dormant P3 river metrics/validators (`river_suite.rs`, `river_gate*.rs`, `river_graph.rs`), and the relief-zeroing hook on river lines (ADR 0144 point 7).
  - **Trigger:** schedule as a housekeeping/cleanup change when flag noise or bake-schema work makes it worthwhile, or when rivers-after-erosion is unparked.
- Rivers after erosion (proposed project): terrain-assisted river and lake authoring above erosion (ADR 0113 point 2, ADR 0072, WDEF-012) over B's stabilized rivers; design sketch and seam rules in `docs/design/rivers-after-erosion.md` (ADR 0129). Trigger: after the landform erosion sign-off.
- Lake authoring (owner, 2026-12-05; after the O8 bake, not in landform-erosion or the next epic; the epic open): edit items that place a new lake (a seed point and a level), lower an existing lake's level, or fill it up to its spill point (above it: clamp or overflow, a design choice); each fills every connected cell under its level, live (CON-29) and per lake (CON-30); runtime over the baked world, no bake change. Joins the rivers-after-erosion project above.
- The live flood stops at edited cells (owner's frame 11912, 2026-12-05, `look-S-Erosion-7-e3-shore/regress/crop-11912-lit.png`): a dug channel joins a lake (level 5 m) to two dry basins (floors -20 to -39 m) over a sill under the level, but GEN-204 floods only cells an edit touched, so the water ends in a stepped edge. Filling only the edited cells is not intended (owner, 2026-12-05): a defect of GEN-204's rule, not a design decision; the fix is the connected rule above (`spike/e5-bowl-connected` holds its first half). Parked with lake authoring, not fixed in landform-erosion (owner). The bake-side holes inside a lake's own bowl (frames 23074, 34611) are fixed before O8 (S-Erosion-8 draft E4).
- Dry inland ground under the sea level is tinted as seabed (frame 11912's basins; the tint keys on the sea level, not on connection to the sea). The base's own depressions behind a sill (coast, 78k cells) stay as natural dry depressions (owner, 2026-12-06); their look goes with ground textures.
- River graphs (RG): the chain on tag `archive/rg-parked-2026-11-26`; the record in `docs/archive/P3/river-graph/`. Restart only under ADR 0129 point 4.
- K5's diagonal washboard: a hillslope term coupling the two cell parities, calibrated against GLO-30 (4-7 lane-days, open-ended; `o16-base-fixes-scoping` fix 2).
- K5's straight trunks: a km-scale planform bias (1-2 lane-days to build, 5-10 to calibrate; fix 3).
- K7's C2 read of K5's change: about 60 % less of the H1 pattern for 2.5-6.4 % of relief; an owner trade (fix 1).
- Look bars that pass TEST-155 (chainsaw, sinuosity, straightness); until then the owner judges by eye on fixed crops.
- The world parameters that feed hydrology (precipitation, runoff, sea level, relief scale) in the attribution of any river or lake defect (routing rule 10; ADR 0108, GEN-184).
- Lakes by water balance (ADR 0111 point 5), not by a geometric keep rule.
- The editor's edit model below erosion within BUDG-003/005 (amends ADR 0112, 0113); wave 1 alone takes 4.4 h and 9.26 GB at 16 threads.

## Terrain prototype (P2 and the A/B gate)
- CP2: rivers and lakes drawn on the stored region, G-RT frame time, the thermal-dam options brief; then the A/B gate (`docs/archive/P3/briefings/terrain-prototype.md`).
- G-RT river-flight smoke (the 2,048-slot atlas, dropped == 0), then a G-RT perf window (crusader's next after river-frames; handover 2026-11-12).
- River look frames over R3a for the owner's river look review (the straight river; shape below H1 resolution).
- G-PROFILE re-run on tiles R1h (21, 2), R3a (1, 12), R3b (26, 22) after the starting-surface decision.
- K7 TEST-130: K7 on one layout at 1, 3 and 8 threads and two schedules bit-identical (ADR 0119 point 3; explorer; ID reserved).
- G-SEAM reading on the four terrain types (ADR 0119 point 6; spikes); the ledger row says "not run".
- A3 §12.4 P1: thermal-dam investigation; compaction peak, temp disk and crash-safe replacement tests (G-STORE extension); a smaller and a larger body (G-SCALE).
- A3 §12.4 P1: editor commit readiness, supersession, undo/replay with basin split and merge, latency of three levels (after ADR 0117).
- Briefing item 16: editor path and preview levels E1-E6.
- Briefing item 17: noise of the base bands (gradient noise, crease filter or turned lattice), decided at the gate.
- Per-round convergence indicators (spikes).
- GEN-173: an independent flood check is still unwritten (the spec text is done, #1508, #1683).
- (Done by GEN-210, #1863, 2026-12-06: the K7 sea floor.) K7 carves below sea level inland: R3a, 4,764 cells 3.5-42 m below 0 m, 1-23 km from the sea (p50 14 km); the starting surface and the rounds leave them at or above 0 m; the coastal band (ADR 0056) floods them as sea ponds. Fix at the source: a carve never goes below its outlet level (E1 stills, 2026-11-13).
- Ledger row for the k=4 memory pair (10,565 against 11,136 MiB, hashes equal; #1447).

## Starting surface (look work; the owner decides on a picture sheet after flying E1)
- Candidates:
  - band slope cap GEN-179 (merged, off);
  - monotone plateau GEN-183 (PR #1449, verified, parked as draft);
  - the valley network, candidate C (SPIKE-111, finishing its time-box).
- Flag PR GEN-181/TEST-129 (`--band-cap`, `--coast-tilt`, plateau switch on generate and test-render) and the production-path picture sheet (R1h, R3b, switches off against on, DEM reference beside it).
- Starting-surface bars (z0 basins over 30 cells at most 7 % of land, depth p95 at most 270 m) and the switch-on, after the owner's look approval.
- The valley-network decision brief: a world-level stored lattice (format, CON-10) and a new starting-surface design.

## World parameters (ADR 0108)
- Audit table of every Earth-specific value in continents.rs, global.rs, classes.rs, the band, the carve and the rounds (0.5 day, read-only).
- Lift: a `BasePreset` block in the world definition; the radius from the world definition in ClassSource; the Earth preset reproduces today's bits (GEN-184 reserved).
- Off-Earth presets in the scorecard (ADR 0108 point 6), after the lift.

## Formats and owner decisions waiting
- ADR 0117 schema, with two format questions: the flood epsilon in the commit spec; height bounds in the world definition.
- River at a cube face edge, fix (B): overlapping runs, width in metres per face (store format; REND-063 reserved).
- Audit batch E: waits on the owner's list.
- Downstream (`M10`–`M13` and game Seam 1) producer invariants in `docs/design/hydrology-downstream-seams.md` (`kind 20` vector richness, no extra `G-STORE` rasters, `soil_m` source, unified commit query & mouth `coast_fade`). Trigger: `P3` `G3` production ADRs and `P4` move to production (owner, 2026-11-22).

## Perf and stores
- Perf: REND-052 verdicts, ground-detail and channel-read cost; TEST-099 waits for a perf window; a current store first (MESH_VERSION 11).
- All stores on disk are refused by keys since #1218/#1225 (read-only references); in-memory `--world` runs only until a new store.

## Later milestones (moved from `docs/status.md` "Dormant", 2026-11-12)
- Horizon removal (`shadow-clipmap-march` PRs 7-8; owner, 2026-11-27): the horizon jobs and generators go, with their requirements (GEN-044 to 046, 085, 086; STRM-045, 048 to 050, 057, 059, 061, 064; TEST-065, 066) and STRM-060's and TEST-054's new text (no horizon jobs). Its spec delta, not synced: `openspec/changes/archive/2026-11-27-shadow-clipmap-march/specs/` (streaming-cache, testing, generator-pipeline). Its PRs 4 and 5b (the resolve's perf window, the real visibility) and the perf window of REND-052 are open too.
- Region mask mode 1, "clip outside" (owner, 2026-10-19): a mode-1 region cuts every delta of its layer outside its polygon; global layer items and a fifth read-record kind (ADR 0066). The proposal and design stay in `openspec/changes/region-mode1/` (parked 2026-11-27, D9).
- Volcanoes (SPIKE-102 D5; owner, 2026-11-05: after M9). Young edifices as an additive layer; old ones in the base. Trigger: terrain round 2.
- Isostatic rebound (GEN-124): dropped from M9; a flexural version is the candidate. Trigger: hypsometry tuning, rifts, escarpments.
- Glacial erosion (ADR 0106) and coastal erosion (ADR 0107): out of the prototype's scope (replan, 2026-11-08).
- ADR 0045 (bodies, bake resolution, storage budget): proposed; point 2 superseded by ADR 0115. Trigger: multi-body work.
- Region keep-inside for Cities (owner, 2026-10-21, Q8). Trigger: Cities.
- Global authoring preview (owner, 2026-10-31): a coarse whole-planet preview before the bake. Trigger: after M9's bake, or SPIKE-69.
- Coarse-first refinement of an edit (owner, 2026-10-20). Trigger: a brush case missing its budget.
- River floodplain bounded by the valley walls (SPIKE-113, 2026-11-13): a fixed-width floodplain on the level makes causeways and cuts canyon walls. Trigger: after the line placement (REND-067) lands.
- Window-edge outlet never lowered (SPIKE-112, 2026-11-13): `Grid::outlets` marks window edges as outlets and the breach never lowers one, so a margin lake forms behind it. Trigger: the next region-solve change.
- Edit wash-out (SPIKE-112, 2026-11-13): a 400 m dome under the erosion ends about 200 m high; tune how strongly an edit holds against the rounds. Trigger: the editor work under ADR 0113.
- River planform layer (meandering; external reviewer C, 2026-11-15): a reach-level vector model between H1 and the terrain (centreline, width, discharge profile, valley envelope, planform parameters); its slot is reserved in P3's D-2 contract. First a small experiment on three reaches (low-gradient, confined, steep): the drainage centreline against a procedural meander against a curvature-driven evolution; later Howard-type migration, cutoffs and floodplains. Trigger: after P3's D-1 has a winner.

## From the owner's S-Region-Authoring smoke and its external review (2026-11-28)
- Sites tab layout: the panel gets cluttered with regions beside bookmarks; a UX sprint, not a fix now (owner, 2026-11-28).
- Cube face edges: regions at or across a face edge stay refused and untested (REND-063, out of the sprint's scope; owner, 2026-11-28).

## Render look, after O8 (ground-textures epic or the post-O8 look phase)
- Water waves without a lattice (owner, 2026-12-07; look item #3's deep-water grid): ATMO-013's four fixed plane waves (60 / 37.2 / 22.8 / 13.8 m, fixed directions) cross into a regular lattice of about 35 m (explorer, `lanes/digest/look-S-Erosion-8-E1/item3-water-grid.md`). When built: A and B together, irregular wavelength ratios and directions plus more small waves, and a slow non-periodic spatial modulation so crests do not stripe across multi-km lakes; changes ATMO-013's numbers; golden and look review after. Pure runtime shading, outside S-Erosion-9's bake scope.

## From S-GroundTex-4 (owner, 2026-12-10)
- The bench world's crease band (GEN-109) draws hard curved outlines in the lit ground and steps the material weights (E4's geometry-only still, `lanes/digest/sprints/S-GroundTex-4/e4-look/`): landform-erosion, out of ground-textures.

## Next sprint (owner, 2026-12-11)
- Shallow-water dead zone (owner, 2026-12-12; TEST-235's shore golden blessed with it): grass, sand, shore and forest reach 0 at liquid_depth_m 0.25 m while the seabed starts over [0.25, 1.0] m, so the soil fallback takes the whole band (a brown band in shallow water). Fix: overlap shore and seabed across 0.0-1.0 m in the Earth preset; S-GroundTex-7 at the latest, batched with E3's table change if E3 lands one (one preset step, one re-bless). Source: owner and Carbon, 2026-12-12.
- The E3 port (S-GroundTex-6 E3 promoted, owner 2026-12-12; `docs/archive/S-GroundTex-6/E3-record.md`): the ground sets' diffuse factor over the sets' last-mip normal length on the direct light, none on the ambient; entry: (1) the normaliser in the material uniform (`far_g`, no fetch per pixel) and the RTX ground at most 2.5 ms at the 13 poses; (2) REND-087 on the rock-grass mix at most 2 %. Batched with the shallow-water overlap above: one preset step, one TEST-235 re-bless.
- Displacement research row (R, next sprint): near-field vertex displacement of the finest ground ring (about 50 m) from the pack's height (REND-090) against a short parallax pass on rock only; reports cost against REND-044's 2.5 ms, the look on the 13 stills, and the gap to the CPU height (CON-28 to CON-30). Today a non-goal of `docs/epics/ground-textures.md`; ADR 0091 point 2 names steep-face displacement its own decision; SPIKE-94 sized it 4-8 agent-weeks. Source: owner, 2026-12-11.
  - The row also answers the renderer question (owner, 2026-12-11): does displacement need another renderer or backend than wgpu (no tessellation or geometry stage in WebGPU; mesh shaders and ray queries only as native, experimental features), or does a wgpu path suffice (compute-built near mesh, vertex displacement of a dense ring)? Would a switch enable other properties, each named with the epic it serves (hardware ray tracing for lighting and GI, mesh shaders, bindless and virtual texturing, async compute, variable-rate shading), and what it costs (rewrite size, platforms, CI's software adapter, the FramePlan seam of CON-03)? Ends in a research package; a switch is an owner decision by ADR.
- Lake shore band (owner's I2, 2026-12-11): the shore response reads height above sea level, so lakes get no shore band; a shore response above the local water level (lake or sea). Explorer's attribution, 2026-12-11; source: owner's flight.
- Flight performance (owner's P1-P3, 2026-12-11): tiles not staying resident on a horizon scan, view lag over 30 s, CPU 20 ms at 8,086 plan nodes (frame-47911). GPU attributed (explorer, 2026-12-11: main 9.3 ms, half the pre-port build; layer1 shadow march 5.2 ms the largest pass). Next: a test-render scene that replays an F9 path (frame-47911-path.txt, 525 samples) through the managed loop, logging residency, slots, eviction and CPU/GPU per frame (about half a day); then attribute CPU (planning, draw recording).
- Straight rain bands (owner, 2026-12-11; D2's far views): the precipitation field shows straight-edged bands about 220 km long (hills-300km). A climate-field item; option 3's ramp hides them.
  - Stage (explorer's CPU probe, 2026-12-12): GEN-117's monsoon term (`orography.rs` `wind_at`): its wind is the finite-difference gradient (h 0.08 rad, about 510 km) of the 64-cell land-fraction lattice (about 156 km a cell), read bilinearly, so the wind breaks along straight lattice-aligned lines and the vapour advection turns them into rain blocks of one to two land cells.
  - Evidence: seed 14 around the hills, the production lattice (512): the two seasons with the monsoon 207-1,290 mm in blocks; the same seasons without it 193-406 mm and the annual wind 54-327 mm, both smooth (`lanes/digest/sprints/S-GroundTex-5/d2-far/rain-bands-probe.png`).
  - Corrected 2026-12-28: the blocks come from the wind's convergence, the second derivative of that lattice; the transport is the smaller part, and a finer land lattice makes it worse. GEN-117's `MonsoonLand::Smooth` fixes it at the source, switched off; open: switching it on (`OROGRAPHY_VERSION` 2), after the owner's look.
- REND-083 (c), the rock/grass luminance transition at most 1 m (D2, 2026-12-09): moved to O5 and measured on S-GroundTex-5 E4's ramp, which is parked (2026-12-11); unmeasured until E4's redesign or its own row.
- E4 redesign seeds (owner, 2026-12-11): the height blend split from the meso and macro noise; heavy noise octaves only after E5's per-tile flag or the lighting epic's shader split; measure with `cargo xtask shader-stats` before timing.
- Sand's break-up amplitude (WDEF-021 version 4, S-GroundTex-6 S1's numerics review, 2026-12-12): sand's precipitation response has k 100, grass's k 150, so their flat-ground sum over 250-900 mm is 1 only at break-up 0.5 and off by up to 0.038 at its ends (soil fills the shortfall); equal amplitudes make it exact.
- The `forest` surface-type rule (WDEF-021, S-GroundTex-6 S1, 2026-12-12): it scales grass (x 2) and biases moisture, but not the forest material (id 10) that version 4 added; a forest region pushes toward grass and does nothing above 2,200 mm.
- Shallow water's material (WDEF-021, TEST-235's shore golden, 2026-12-12): between 0.25 m and 1 m of liquid grass and sand are off and the seabed not yet full, so the soil fallback draws a brown band along gentle coasts (blessed as today's state by the owner); a shallow-water material or ramps that meet would close it, and the shore golden moves as a declared look change.

## Instancing (owner flight of S-Instancing-2 X2, 2026-12-23; piedmont, seed 14, main cf2c831c9 with `--cover on`)
- Density and variety of cover to improve; rocks need more variety in scale: e.g. 1-5 % very large rocks, with smaller rocks of the same class sometimes spread closer to them (an affinity within one class, by variety factors); authoring may set it once the engine supports it (owner). Candidates: instancing O7, the kind table's fields (ADR 0147 affinity is between classes today).
- Cell build speed (grass 76-88 ms per cell) needs an optimization pass later; too early now (owner).
- Grass reach: grass is gone at 45 m (fade 25-45 m); the owner flew a throwaway `PLANET_GRASS_FADE` scale to judge a doubled reach (not committed).

## Sidelane findings (remote/GitHub sidelane sessions, `.claude/skills/sidelane/SKILL.md`)
- Uncovered bugs and deferred follow-ups from `docs/sidelane/` closing PRs land here with date, source `SL-*` ID/PR, and relevant epic ID (sidelanes never edit `docs/epics/*.md` directly).
- `EditWindow` external cover sync on live reload (`crates/app/src/editwin.rs`): `EditWindow` has `sync_external_surface_material` / `sync_external_relief` but no `sync_external_cover` helper, so if an editor window is open during a live `[cover.*]` reload (`SL-002`, `#2163`) and later publishes a stamp via `set_definition`, the editor session's definition still holds its pre-reload cover table (2026-12-28, `SL-002` / `#2163`, epics `instancing`, `world-authoring`).

