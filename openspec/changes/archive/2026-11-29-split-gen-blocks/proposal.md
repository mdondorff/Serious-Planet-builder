## Why
BUILD-027 lists GEN-043, GEN-063, GEN-064 and GEN-065 with a `#### Detail` block each. Lead's order 2026-11-29 (S-Erosion-1 side track): split them, keep every normative statement and number, no generator code and no version change.

## What Changes
- GEN-194 and GEN-195 carry GEN-043's Detail sentences, GEN-196 GEN-063's, GEN-197 and GEN-198 GEN-064's, GEN-199 GEN-065's, word for word, each with scenarios (moved, or one new where the statement had none); GEN-064's scenario about the clamp is split between GEN-064 and GEN-198.
- The `// spec:` citations of the tests that cover the moved text name the new IDs. One test is new: `a_worlds_run_has_erosion_off` (GEN-199, `run_params().erode` is false), the only test the split adds; no assertion changes.
- GEN-043, GEN-063, GEN-064 and GEN-065 leave `xtask/src/detail_blocks.txt`.

## Impact
- Specs: GEN-043, GEN-063, GEN-064, GEN-065 modified; GEN-194 to GEN-199 added.
- Code: comments, one test (`crates/app/src/coupledworld.rs`), `xtask/src/detail_blocks.txt`; no generator code, no stage version.
