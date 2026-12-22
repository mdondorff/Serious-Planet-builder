# Epic: World authoring: coarse-to-fine shaping and fast look-dev
Created: 2026-12-21
Status: draft (owner, 2026-12-21)
Vision: shape a planet from continents and driver maps through region bakes to local relief and materials without recompiling, previewing macro changes before baking and iterating post-bake look interactively.
Unlocks: bespoke worlds beyond seed 14, fast material/biome iteration, pre-bake de-risking, coherent authoring loop.
Directions:
- `planet editor` is the sole authoring surface; `cargo xtask cockpit` stays a stage/layer error-attribution aid;
- keep ADR 0138's file split (`world.toml` rules, `*.look.toml` look), CPU determinism (CON-14, CON-28), and terminal `bake-region` + manual reopen (CON-25);
- post-bake edits (`*.look.toml`, `[surface_material.0]`, `[relief.0]`) never invalidate a region bake and iterate live;
- continents: procedural knobs + optional lat/lon pins in `world.toml` (no raster masks);
- drivers: global baselines + ADR 0117 circular `[[driver_region]]` caps with domain-scoped keys;
- cold-zone UI (O1-O3) runs on companion (`ag2/*`, BUILD-087); hot-zone schema/generators (O4-O6) wait for lead scheduling.
Non-goals: in-editor bake runner or live commit reload; raster continent masks; belt driver shapes; global sun/atmo/water look UI; items below erosion (ADR 0113).
Exit signal: material drags `< 1 ms` CPU with direct controls and viewport masks; `[relief.0]` reloads live; `world.toml` shapes continents and driver caps with region-zoom + 3D unbaked preview before `bake-region`.

## Target outcomes
| ID | Outcome | Why it matters | Acceptance signal | State |
|---|---|---|---|---|
| O1 | Zero-hitch material drags | drags rebuild field, run flood, clear tile caches, draw 864 quads/frame | `< 1 ms` CPU/drag, zero field drops, flood refreshes or tile cache clears; cached 1D/2D swatch texture; tier A+B | open |
| O2 | Unified material UI & masks | 300 px 3-tab split, linear RGB, no CRUD/undo or spatial masks stall look-dev | material-centric card, sRGB picker, degrees, draggable handles, CRUD + undo/redo, resizable/pop-out UI, live coverage/dead-zone/driver overlays | open |
| O3 | Live `[relief.0]` & journey | `[relief.0]` hidden in Materials, misses knobs, needs reopen; items mark region bakes stale though the base reads none | dedicated `Tab::Relief` (all WDEF-023 knobs + live tile reload); single `World -> Regions` home; Live/Tile/Bake badges; items out of the region identity until the base reads them (WDEF-019 delta); `cockpit` debug-only | open |
| O4 | Continents & lat/lon pins | `continents.rs` hardcodes every shape constant in Rust | optional `[body.0.continents]` + `[[body.0.continent_pin]]` (absent = bit-identical Earth defaults); zero recompile; tier A+B | open |
| O5 | Driver baselines & ADR 0117 | no way to steer rainfall, temp, hardness or uplift regionally | ADR 0117 accepted + built (`[[driver_region]]` + `[body.0.drivers]`), domain-scoped keys, globe/2D cap handles; tier A+B | open |
| O6 | Region-zoom & 3D preview | low-res global 2D map alone cannot de-risk region bakes | `Tab::World` region-zoom 2D (H0 trunk rivers + drivers); one-click 3D unbaked base preview (`VIEW-069`) | open |

## Open tensions and guardrails
- Cold vs. hot split: O1, O2 UI, O3 UI stay in `crates/{app,editor}`; O2 3D overlay (`render`), O3 `regions_file.rs` (`cache`), and O4-O6 (`world-def`, `generators`, `cache`) need lead/sprint + `/challenge-adr`.
- Schema: ADR 0145's step lands when cover placement is built; O4 and O5 (ADR 0117, continents, drivers) share one later step, before `landform-erosion O8`; no version number is reserved; an omitted section keeps seed 14's `base_hash` and `class_inputs_key` (tier A).
- Contract & journey: `docs/design/world-authoring.md`.

## Sprint steering log
- 2026-12-21 | draft | owner `/grill-me`; O1 queued for companion; O4-O6 linked to O8/schema coordination
