## Why
- S-Erosion-10 E2 gate (owner, 2026-12-21): production-path work counts at HEAD must not exceed main on a recorded camera path; the path proof must show the counts come from the viewer's own loop.
- A per-call field rebuild (one build per plan, residency pass and tile load) slipped past tests that replayed the calls by hand; a count over the real loop catches that class.

## What changes
- `StreamStats.requests_made`, `FrameLog.capped`, and `run_script` returns a `RunSummary` (field builds delta, worker counts, stream stats, one settled frame per pose); additive.
- New `crates/app/src/pathcount.rs`: a thin wrapper over `pipelined::run_script` in lockstep; no loop of its own.
- New tier-B test `crates/app/tests/oracle_test252.rs` with the trimmed F9 path `tests/data/test252-path.txt` and main's baseline `tests/data/test252-main.txt`.
- New TEST-252 in the testing spec.

## Out of scope
- Fixing the field rebuilds (PR #2104 shares one field per revision); the bound test stays `#[ignore]` until it lands.
- The window's own loop (`window.rs`): the frame-step extraction follows #2104.

## Expected golden changes:
- none.

## Impact
- Specs: testing (TEST-252).
- Code: `crates/streaming/src/lib.rs`, `crates/app/src/{pipelined,pathcount,skeleton,lib}.rs`, `crates/app/tests/`.
