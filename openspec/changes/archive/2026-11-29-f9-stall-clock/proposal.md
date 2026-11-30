## Why
Every F9 press wrote a refusal report "a frame took 1059 ms ... plan refusals, sweep, repro files and the preview end: 1051 ms" (the owner's flight 2026-11-29): the capture writes its files and reads the screenshot back on the frame thread, and the stall probe counted it (side track 2, lead 2026-11-29).

## What Changes
- `StallProbe::exclude(spent)`: time that is no frame work is taken off the frame's clock; reset at the frame's start. The capture's phase keeps its time in the report.
- The window times `save_repro` and excludes it, so an F9 press reports no stall.
- Limit, named: the capture still runs on the frame thread, so the frame itself is about a second long on the press (a visible hitch). Moving it off needs the height field, which the window borrows (`Box<dyn HeightField + 'w>`), as an owned handle for the bundle's re-plan (the bulk of the second); that is a follow-up with the field's ownership (see the static memos).

## Impact
- Specs: TEST-173 added.
- Code: `crates/app/src/stall.rs`, `crates/app/src/window.rs`; tier-A tests in `stall.rs`.
