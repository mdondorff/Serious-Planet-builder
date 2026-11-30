## Why
The E3 look of S-Erosion-1 compared three variants of one world by hand: nine `capture-stills` runs, a Python sheet composer and a Python step-sheet scaler on the explorer's side (`look-S-Erosion-1-E3-compare`). S-Erosion-2 (E1, lead 2026-11-29) makes it one command, so every switch row and every look item gets the same sheet from the same poses, with the numbers beside the picture.

## What Changes
- `cargo xtask look-compare --poses FILE --variant NAME [--bin EXE] [--commit DIR | --store DIR] [--env K=V]... [--what TEXT] [--crops DIR] --variant NAME ...` (`xtask/src/lookcompare.rs`): plans one `test-render --scene capture-stills` run a variant (RTX by default, the variant's binary and switches), one heavy slot for the whole run, writes `variants.txt`, runs the step rows of a variant with crops, then the composer.
- `planet_cache::look_compare` and the `look_compare` example: a sheet a pose (the variants side by side, then the difference of each later variant against the first, red brighter, blue darker) and `index.md` (how each variant was drawn; pixels over 8 counts, mean and largest difference per variant and sheet). It names no variant better.
- `look-sheet --steps --scale M` (`write_steps_scaled`): the metres at which the step tint saturates (default 2, unchanged); the replacement of the explorer's `step_sheets_scaled.py`.
- BUILD-085, TEST-175. The skill (`.claude/skills/look-compare/`) is part of the change; the poses of the skill are the explorer's three.

## Impact
- Specs: BUILD-085 and TEST-175 added.
- Code: `xtask/src/{lookcompare,looksheet,main}.rs`, `crates/cache/src/{look_compare,look_sheet,lib}.rs`, `crates/cache/examples/{look_compare,look_sheet}.rs`; tests in those files and `crates/cache/tests/look_steps.rs`.
- No change in the renderer, the generators, a stage version or a golden.
