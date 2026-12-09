## Why
The look loops of the ground textures (O3, O4) edit a look file and look at the world again. Today the window reads the look once at its start: every edit costs a restart of the window and its world. S-GroundTex-2 E5 (epic O1): a look edit reloads in the running viewer or editor window, no restart, no bake, no store change.

## What Changes (E5)
- `lookload::LookWatcher` (pure, no GPU): the watched path (`--look F`, else the `<stem>.look.toml` beside `--world`, also when it appears after the start), the last seen stamp (modification time and length), a poll that stats at most every 250 ms of the frame clock and reads only when the stamp changed; it answers the new `LookSet`, or the refusal text, once per stamp.
- Window: the look and the atmosphere flag move from the immutable `Config` into the running state; the frame loop polls the watcher; on a new look the body's `LookParams` replace the window's, the atmosphere flag is decided again as at the start, the lit pass is warmed again when the flag changed, and the exposure snaps on the next lit frame as on a first frame. A refused file leaves the look as it is and shows the error in the notice and on stderr.
- `lookload::atmosphere_fit`: the one decision of the atmosphere flag, used by the start and by every reload.
- Smoke: `PLANET_SMOKE_LOOK_EDIT=FILE` writes the text of FILE over the watched look file at frame 12; the run waits for the reload (or the refusal) and prints `look reloads: <n> (worst edit to frame <ms> ms)` and `look refusals: <n>`.
- LOOK-014 and TEST-222 (IDs reserved for E5).

## Impact
- Presentation only (ADR 0035): the reload reaches no tile, bake, store, cache key, streamer job or plan node; only `LookParams` and the atmosphere flag change.
- Expected golden changes: none (no shader, no plan text, no default changes).
- A run without a look file and without `--world` watches nothing and prints what it printed.
- Not in this change: `test-render` and `capture-*` (they read the look once, at their start), the F8 choice, other bodies' entries, a key to force a reload.

## Earth-specific values (ADR 0108 points 1 and 4)
None: the poll period and the timing bound are interaction constants of the window.

## Test fixtures
New tests only; nothing existing is relaxed.
