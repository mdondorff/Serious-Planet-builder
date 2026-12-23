# Change: World Authoring O6 Cold-Zone — `Tab::World` Region-Zoom 2D Preview & Unbaked 3D Preview Launcher

## Why
Per `docs/epics/world-authoring.md` (O6) and `docs/design/world-authoring.md` (§2–§3), the `96×48` global equirectangular preview in `Tab::World` was too coarse to inspect individual `regions.toml` boxes (elevation, climate, relief classes, hardness, uplift, and dominant materials) before committing to `cargo xtask bake-region`.

## What Changes
- **Antimeridian-safe `MapViewport` & regional stats (`crates/editor/src/world_explorer.rs`, `crates/editor/tests/world_explorer.rs`):**
  - Added `MapViewport` (`GLOBAL`, `from_region_box` with circular-arc antimeridian detection + configurable margin, `zoom_around`, `cell_lat_lon`, `cell_direction`, `uv_to_geo`, `geo_to_uv`), `WorldMapPreview::from_cells_in_viewport`, and `preview_cli_command` (`VIEW-069`, `CON-11`, `CON-14`).
- **Off-thread region-zoom preview sampling (`crates/app/src/worldpreview.rs`):**
  - Extended `PreviewRequest` with `viewport: MapViewport` and `REGION_ZOOM_PREVIEW_{WIDTH,HEIGHT}` (`128×128`), reusing the cached `ClassSource` on the worker thread so toggling between Global and Region Zoom incurs zero main-thread stall (`CON-22`).
- **`Tab::World` Region-Zoom UI (`crates/app/src/{editwin,panels}.rs`):**
  - Added zoom controls (`Global`, `+`, `-`, `Zoom to Region` dropdown, `Zoom to Site`, `Zoom to Camera`), per-region `Zoom 2D` buttons in `Regions` and `Inspector`, live hover cell readout (`lat, lon`, elevation, climate, relief class, material), viewport-projected region-box outlines & camera/site markers, regional summary stats, and one-click `Copy 3D preview CLI` (`VIEW-069`).
