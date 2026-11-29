---
name: look-compare
description: Compare N variants of one world (a binary, a commit, environment switches) on the same poses with `cargo xtask look-compare`: sheets with a diff panel against the first variant, step rows, and an index of numbers. Use for a switch row or a look item that needs the owner's or the lead's eyes (BUILD-085).
---
The tool composes pictures and numbers. It picks nothing: the lead views every sheet, and the owner decides.

**1. Poses.** One TOML file for all variants (the `capture-stills` format, TEST-048). Use three poses unless the item names others:
- high: 300 km, nadir (`altitude_m = 300000`, `pitch_deg = 90`), over the item's place;
- mid: 30 km, oblique, 30 degrees below the horizon, the camera `back_m = 51962` behind the place (heading toward it);
- low: an owner frame (read its path file, do not round), the owner's pose in the sprint file or the item.
The sun is fixed in the file (10 degrees elevation from azimuth 315, the fly1126 convention); the same file serves every variant.

**2. Variants.** The first is the reference (main's code, no switches); every sheet's diff panel is against it.
```
cargo xtask look-compare --poses poses.toml --size 2560x1440 --seed 14 \
  --variant A --bin PINNED.exe --commit DIR_A --what "main" \
  --variant B --bin PINNED.exe --commit DIR_B --env PLANET_X=1 --what "the switch row" --crops CROPS_B
```
- Name a binary for every variant (the pinned build) when the switches live in one binary; leave `--bin` out to build this checkout's.
- `--crops DIR` adds the step rows of that variant's crop store (peak, mid and low crops: the same cells for every variant); `--scale M` sets the metres at which the step tint saturates (200 for a base-to-S0 step, 50 for a final-to-S0 step).
- One heavy job at a time (the command takes the slot); not while the owner has `cargo xtask quiet` on.

**3. Report.** Output: `target/review/look-compare/<run>/` with `sheet-<pose>.png`, `index.md`, `steps/<variant>/`. Open every sheet before you send it.
- Write what you see as readings ("my reading, not measured"); state the index's numbers as numbers.
- **The colour-block rule:** the grey and white blocks with straight edges on the coarse surround (the parked ground-colour blocks) are not counted for or against a variant; say where a difference traces to them.
- Name no candidate better. Lakes, ribs and gullies the owner marked to keep are named as they appear.
