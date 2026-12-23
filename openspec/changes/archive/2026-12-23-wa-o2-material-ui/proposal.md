# Change: World Authoring O2 Cold-Zone — Unified Material UI (Resizable/Pop-out Studio, sRGB Picker, Slope in Degrees, Draggable Trapezoid Handles, Material CRUD & Undo/Redo)

## Why
Per `docs/epics/world-authoring.md` (O2) and `docs/design/world-authoring.md` (§2–§3), editing a material in `Tab::Materials` required bouncing between three separate sub-views (`Look`, `Curve Studio`, `Region Rules`) inside a fixed `300 px` dock, entering raw linear RGB floats and `slope_cos` cosines instead of sRGB colors and slope degrees, typing trapezoid corners numerically instead of dragging handles on the 1D plot, and hand-editing `world.toml` to add/clone/delete materials or undo a material change.

## What Changes
- **Pure-CPU Material Studio model (`crates/editor/src/material_studio.rs`, `crates/editor/src/material_look.rs`, `crates/editor/tests/material_studio.rs`):**
  - Deterministic IEC 61966-2-1 sRGB ↔ linear RGB conversion (`CON-14` via `libm::pow`) with exact 8-bit round-trip across `0..=255`.
  - Exact `slope_cos` ↔ `slope_deg` (`0°..=90°`) conversion, trapezoid corner reversal preserving `±inf` open ends, and `sweep_1d_slope_deg`.
  - Monotone draggable trapezoid corner solver (`drag_trapezoid_corner` / `drag_response_corner`) preserving `a <= b <= c <= d` and open-end pairs.
  - Validated Material CRUD (`add_material`, `clone_material`, `delete_material` with fallback/last-material guard and rule pruning, `rename_material`, `set_fallback_material`) plus look appearance copy/remove helpers.
  - Bounded unified `MaterialHistory` (`Undo` / `Redo`) over `(SurfaceMaterialTable, LookFile)` snapshots with continuous drag-gesture coalescing.
- **Unified Material UI & resizable workspace (`crates/app/src/{editwin,panels}.rs`):**
  - Made the left editor dock resizable (`default_width(layout.left_width)`, `120..=800 px` matching `VIEW-018`) and added an optional pop-out resizable `Material Curve Studio` floating window toggle (`VIEW-018`).
  - Added material CRUD toolbar (`+ Substrate`, `+ Overlay`, `Clone`, `Delete` disabled on fallback, `Undo`, `Redo`) and unified selected-material inspector card combining sRGB color picker + linear albedo/PBR/texture set, inline slope-in-degrees (`0°..=90°`) response editing, and region rule overrides for the selected material.
  - Added interactive draggable trapezoid handles `[a, b, c, d]` directly on the 1D material curve plot (sweeping `slope_cos` in `0°..=90°` degrees), feeding live drags into O1's `< 1 ms` `set_surface_material_only` path (`WDEF-021`, `LOOK-015`, `CON-19`).
  - Preserved all existing `Tab::Materials` sub-views, marks, and live-reload invariants (`CON-31`).
