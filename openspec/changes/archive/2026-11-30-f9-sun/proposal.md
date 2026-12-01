## Why
The owner's F9 files (path file and bundle) say where the camera was and what the plan was, not which sun lit the frame. For the owner's frame 3555 the explorer recovered the 13:00 / 38.44 degree sun by hand before a still could re-render it (S-Erosion-3 E5, lead 2026-11-30). Without the sun, a frame the owner marks cannot be re-rendered under its own light.

## What Changes
- `planet_frame::sunrecord::SunRecord` (`crates/frame/src/sunrecord.rs`): the sun of a frame as one line `sun <local_hours> <declination_deg> <offset_h>`: the local solar time at the camera, the declination, and the hours the viewer's sun keys had moved the look's sun (VIEW-054). `libm`, round-trip floats.
- The path file (`PathLog::set_sun`, the line before `samples`) and the terrain bundle (`TerrainBundle::sun`, the line after the adapter and the commit, before the world lines) carry it; the window sets it from the frame's sun every lit frame (`window.rs`). No format version changes: a file without the line reads as before.
- `capture-stills`: a pose takes `sun_from = "<file>"` (an F9 path file or bundle beside the poses file, or an absolute path) in place of `sun_local_hours` and `sun_declination_deg` (`stills::parse_config_with`).
- VIEW-084, TEST-180.

## Limits
- The sun is the look's sun with the offset; the editing light (VIEW-042) is camera-fixed and not recorded.
- A pose's still is lit by the frame's local solar time at the pose's eye longitude: a pose at the frame's place gets the frame's light exactly, one elsewhere gets the same local time.
- An older build refuses a file with the line (it knows no `sun` key); a file made before this change has no line and `sun_from` refuses it, naming the file.

## Impact
- Specs: VIEW-084 and TEST-180 added.
- Code: `crates/frame/src/{sunrecord,pathlog,terrain_text,lib}.rs`, `crates/app/src/{window,skeleton,stills}.rs`; tests in those files, `crates/frame/tests/terrain.rs`, `crates/editor/tests/bookmarks_and_repros.rs` (the new field) and the tier-C `crates/app/tests/gpu_window.rs`.
- No change in the renderer, the generators, a stage version or a golden.
