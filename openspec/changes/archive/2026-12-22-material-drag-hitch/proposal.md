## Why
- A drag in `Tab::Materials` (Curve Studio, Region Rules) stutters although it moves no height and no item (S-Instancing-1 side track S5; world-authoring O1 draft, owner 2026-12-21).
- Each drag tick took the full path: `WorldTerrain::set_definition` dropped the shared field and refreshed the floods, `MaterialRules::attach` cleared its three tile caches (the definition's `Arc` was new), and the panel rebuilt its sweeps and drew the 2D swatch as 864 rectangles.
- WDEF-022: the surface-material table is outside `hash` and `base_hash`, so none of that work answers a changed input.

## What changes
- `WorldTerrain::set_surface_material_only(def)`: swaps the definition when `hash` and `base_hash` equal the live ones, else refuses and changes nothing; keeps the field, the floods and the new `geometry_epoch`. `set_definition` bumps the epoch; the field cache key follows the epoch.
- `MaterialRules::bind_geometry(epoch)`: with an epoch the three caches follow it, not the definition's identity; `cache_clears` counts the starts over. Callers that bind nothing keep the old rule. `framestep` binds `world.geometry_epoch()`; the window's three material swaps (live table, `SurfaceMaterialOnly`, the material half of `ReliefChanged`) call `set_surface_material_only`. Mode-0 region edits keep `set_definition`.
- Curve Studio: `curvecache` keeps the 1D sweep and the 2D swatch of each domain while table, axes, drivers and palette are the same; the swatch is one 36 by 24 texture drawn as one image (rows flipped once, sRGB conversion unchanged, hover readout from the kept `Swatch2D`).

## Out of scope
- Any change in `core`, `generators`, `cache`, `render`, `frame`, shaders, goldens, stage manifest or a spec requirement; no new requirement ID.
- Live `[relief.0]` reload; UI layout.

## Impact
- Specs: none (tests cite WDEF-021, WDEF-022, REND-080, REND-094, GEN-221, VIEW-015, CON-29).
- Code: `crates/app/src/{worldfield,matplan,framestep,window,panels,curvecache,lib}.rs`, `crates/app/tests/{material_drag,it}.rs`.
- Goldens: none; frames and uniforms are bit-identical (`plan.surface_material` and the probe equal a full swap's, tested).
- Numerics: none.
