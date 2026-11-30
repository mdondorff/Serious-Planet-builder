## Why
BUILD-027 lists STRM-044 with a `#### Detail` block. Lead's order 2026-11-29 (S-Erosion-1 side track): split it, keep every normative statement.

## What Changes
- STRM-087 carries the Detail sentence word for word with its own scenario; STRM-044 keeps its statement and scenario; two tests cite STRM-087; `STRM-044` leaves `detail_blocks.txt`.

## Impact
- Specs: STRM-044 modified, STRM-087 added.
- Code: comments only (`crates/app/src/coupledworld.rs`) and `xtask/src/detail_blocks.txt`.
