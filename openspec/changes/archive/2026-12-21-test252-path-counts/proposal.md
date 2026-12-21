## Why
- S-Erosion-10 E2 gate (owner, 2026-12-21): production-path work counts at HEAD must not exceed main on a recorded camera path; the path proof must show the counts come from the viewer's own loop.
- A per-call field rebuild (one build per plan, residency pass and tile load) slipped past tests that replayed the calls by hand; a count over the real loop catches that class.

## What changes
- `StreamStats.requests_made`, `FrameLog.capped`, and `run_script` returns a `RunSummary` (field builds delta, worker counts, stream stats, one settled frame per pose); additive.
- New `crates/app/src/pathcount.rs`: a thin wrapper over `pipelined::run_script` in lockstep; no loop of its own.
- New tier-B test `crates/app/tests/oracle_test252.rs` with the trimmed F9 path `tests/data/test252-path.txt` and main's baseline `tests/data/test252-main.txt`.
- New TEST-252 in the testing spec.
- The path flies over land (9 poses rotated 208 degrees about the polar axis); the gate holds per-counter rules against a frozen baseline (owner, 2026-12-21) on a world with an empty erosion layer, so the relief variant is exercised; a sensitivity assertion fails when it is not.
- The relief stage's lithology is memoised per process and seed.

## Out of scope
- The one-field-per-revision bound test stays `#[ignore]`: two rigs at once on the software adapter crash (tracked in docs/status.md).
- The window's own loop (`window.rs`): the frame-step extraction follows #2104.

## Expected golden changes:
- none.

## Impact
- Specs: testing (TEST-252).
- Code: `crates/generators/src/erosion_relief.rs`, `crates/streaming/src/lib.rs`, `crates/app/src/{pipelined,pathcount,skeleton,lib}.rs`, `crates/app/tests/`.
