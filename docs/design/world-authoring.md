# World Authoring: User-Journey & Invalidation Contract

**Status:** proposed concept, non-binding (owner, 2026-12-21; landed by the lead 2026-12-22)  
**Epic:** `docs/epics/world-authoring.md`  
**Precedence:** `docs/constitution.md` > accepted ADRs (`0007`, `0117` proposed, `0136`, `0138`, `0144`) > `openspec/specs/` > this note.

---

## 1. Purpose & Product Boundary
- Give one coherent coarse-to-fine authoring loop inside `planet editor`, backed by readable, version-controlled TOML files (`world.toml`, `*.look.toml`, `regions.toml`, `items/`).
- Eliminate silent rebuilds, false bake invalidations, and split tool surfaces between `planet editor` and `cargo xtask cockpit`.
- **Surface split:**
  - `planet editor`: sole interactive authoring and preview surface.
  - `cargo xtask bake-region`: sole supported region bake runner (`CON-25`, `heavy.lock`); run in terminal, followed by editor reopen.
  - `cargo xtask cockpit`: offline stage/layer error-attribution aid (Pipeline DAG, stage sheets, version/key pins); no further authoring UI.

---

## 2. Coarse-to-Fine User Journey

| Step | User Intent | Surface | Files Touched | Preview Loop | Cost / Latency Target |
|---|---|---|---|---|---|
| **1. Macro Planet** | Pick seed, radius, sea level, continent layout, and optional continent/basin pins | `Tab::World → Explorer` | `world.toml` (base + `[body.0.continents]` + `[[body.0.continent_pin]]`) | Off-thread 2D map (8 layers) + 3D unbaked base (`VIEW-069`) | `< 500 ms` 2D refresh; no recompile |
| **2. Macro Drivers** | Steer global climate/tectonic baselines and place regional feathered caps (`rainfall`, `temperature`, `lithology`, `uplift`) | `Tab::World → Drivers` + globe handles | `world.toml` (`[body.0.drivers]` + `[[driver_region]]`, ADR 0117) | 2D map overlays + region-zoom H0 trunk rivers | `< 500 ms` 2D refresh; domain-scoped keys |
| **3. Region Bake** | Place/resize tile-snapped bake boxes, check stale status, bake regions | `Tab::World → Regions` + terminal | `regions.toml` → `regions/<name>/` commits | Region-zoom 2D + H0 rivers + 3D unbaked base before baking | Minutes offline via `cargo xtask bake-region` |
| **4. Post-Bake Relief** | Shape sub-200 m landform micro/meso relief via driver-keyed noise/stamp recipes | `Tab::Relief` (split out of Materials) | `world.toml` `[relief.0]` (`WDEF-023`) | **Live incremental tile rebuild** in viewport (no reopen) | Seconds (visible tiles only); zero erosion re-bake |
| **5. Materials & Look** | Define materials (look + driver rules + region overrides) with CRUD and undo/redo | `Tab::Materials` (resizable / pop-out) | `world.toml` `[surface_material.0]` + `*.look.toml` (`ADR 0138`) | **Live 60 FPS GPU update** + 3D coverage/dead-zone/driver overlays | `< 1 ms` CPU per drag tick; zero tile rebuild |
| **6. Local Sculpting** | Place stamps, `ridge`/`channel` lines, brushes, mode-0 surface-type regions | Tool rail + `Near`/`Layers`/`Graph`/`Problems` | `items/0/<ULID>.toml` (`AUTH-001`) | Live preview + incremental tile refresh (`VIEW-023`) | Sub-second visible tile refresh |

---

## 3. Invalidation Contract (What Invalidates a Bake vs. Post-Bake)

Every editable control in `planet editor` MUST carry one of three explicit badges matching this table:

| Badge | Mutated Data | Moves `base_hash`? | Moves `region_inputs_id`? | Required Action |
|---|---|---|---|---|
| **Live** | `*.look.toml` (albedo, roughness, `f0`, `metallic`, `set`, sun, atmo, water) | No | No | Instant GPU uniform update (`LOOK-014`) |
| **Live** | `world.toml` `[surface_material.0]` (materials, trapezoids, breakup, `rules`) | No | No | Instant GPU uniform update (`WDEF-022`); **zero** `cached_field` drop, **zero** `refresh_flood`, **zero** tile cache clear |
| **Live** | Mode-0 `region` item `surface_type` / shape | No | No | Updates `surface_material_hash` + tile region map (`WDEF-022`) |
| **Tile Reload** | `world.toml` `[relief.0]` (`WDEF-023`) | No | No | Live incremental tile rebuild; zero erosion re-bake |
| **Tile Reload** | Local height items (`stamp`, `ridge`/`channel`, `brush`) | No | **Must be No** until items feed base heights (`ADR 0113`) | Live preview + tile refresh; must **not** mark baked regions `stale` |
| **Needs Bake** | `world.toml` base (`seed`, `radius_m`, `sea.*`, `relief_scale`, `[body.0.continents]`, `[body.0.drivers]`) | Yes | Yes (all regions) | Run `cargo xtask bake-region` + reopen editor |
| **Needs Bake (Scoped)** | `[[driver_region]]` (ADR 0117) | No (table hash scoped by overlap) | Yes (**only overlapping regions**) | Run `cargo xtask bake-region` for affected regions + reopen |

---

## 4. Known Deficiencies Addressed by the Epic

1. **Material drag hitch (`O1`):** `window.rs` routes live `[surface_material.0]` drags through `WorldTerrain::set_definition`, which drops `cached_field` and runs `refresh_flood()`; `MaterialRules::attach` clears `by_tile`/`tile_ranges`/`atlas_ranges` on `Arc::ptr_eq`; `panels.rs` clones the table, recomputes 1D/2D sweeps, and submits 864 individual `painter.rect_filled` quads per frame.
2. **Material UX fragmentation (`O2`):** Fixed 300 px left sidebar; 3 disconnected sub-views (`Probe & Look`, `Curve Studio`, `Region Rules`); raw linear RGB sliders; `slope_cos` instead of degrees; numeric-only trapezoid corners; no material CRUD or undo/redo; no 3D viewport coverage/driver overlays.
3. **Relief & journey seams (`O3`):** `[relief.0]` sits inside `Tab::Materials`, omits noise/stamp parameters, and forces editor reopen; `regions.toml` is duplicated across `Tab::Sites` and `Tab::World`; `region_inputs_id` hashes `def.hash()` (including items), so an item edit marks baked commits `stale` although the base reads no items; today this is by design (`bake-region` prints that items enter the commits' identity, WDEF-019), so the fix is a WDEF-019 spec delta, not a bug fix.
4. **Recompilation lock-in for global shaping (`O4`–`O5`):** Continent constants (`continents.rs`) and driver baselines (`uplift.rs`, `lithology.rs`, `climate.rs`) are hardcoded Rust `const`s; ADR 0117 (`[[driver_region]]`) remains `proposed`.
5. **Pre-bake blind spot (`O6`):** `Tab::World` offers only a low-res global 2D map without region zoom, H0 river preview, or a direct jump to unbaked 3D base inspection.

---

## 5. Verification & Lane Routing

| Outcome | Primary Crates | Route | Cheapest Falsification (`CON-17`) |
|---|---|---|---|
| **O1** | `crates/app` | Companion (`ag2/*`, cold zone) | Tier-A/B unit test asserting zero `cached_field` rebuild, zero `refresh_flood`, zero `MaterialRules` cache clear, and `< 1 ms` CPU drag tick |
| **O2 (UI/model)** | `crates/editor`, `crates/app` | Companion (`ag2/*`, cold zone) | Tier-A model tests (CRUD, undo/redo, degree↔cos round-trip, canonical TOML) |
| **O2 (3D overlay)** | `crates/frame`, `crates/render`, `crates/app` | Sprint (hot zone) | Tier-C debug-view golden / smoke (`CON-18`) |
| **O3** | `crates/editor`, `crates/app`, `crates/cache` (`regions_file.rs`) | Split: UI/live-relief in `app`/`editor`; `regions_file.rs` false-stale fix via lead/sprint | Tier-B live-vs-fresh tile equality (`CON-29`); Tier-A `region_inputs_id` invariance under post-bake items |
| **O4, O5** | `crates/world-def`, `crates/generators`, `crates/cache`, `crates/editor` | Sprint + `/challenge-adr` + owner schema acceptance | Tier-A migration + omitted-section bit-identity with seed 14; Tier-B cross-thread determinism (`CON-14`) |
| **O6** | `crates/app`, `crates/editor` | Companion or Sprint | Tier-A deterministic region-zoom + H0 preview; Tier-C unbaked base launch smoke |
