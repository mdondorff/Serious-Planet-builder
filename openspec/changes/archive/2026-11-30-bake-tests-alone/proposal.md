## Why
S1 (#1755) gave four more planet bake tests 4 nextest slots each (BUILD-070). It did not stop the 180 s kill of the region-bake tests: they run 61-75 s alone and over 180 s in a full `test fast` beside other work (the tracked entry in `docs/status.md`; two more hits on 2026-11-30 after the merge). The lead's order S4 (2026-11-30): the slowest of them run alone.

## What Changes
- `.config/nextest.toml`: a second override before BUILD-070's 4-slot one, filter `kind(lib) and package(=planet)` over three tests (`a_region_of_a_regions_file_...`, `the_base_under_a_commit_...`, `two_regions_baked_one_after_the_other_...`), `threads-required = "num-test-threads"`: each takes every slot, so nothing else runs beside it. nextest takes the first matching override for a setting, hence the order; the 4-slot list still names them.
- `xtask/src/repocheck.rs`: TEST-156's check of the 4-slot override is unchanged (its name check moved into a helper); a new test checks the run-alone override (the setting, no slow-timeout, retries or group, three names or more, each a `#[test]` of `crates/app/src`, and it comes first).
- BUILD-070 and TEST-156 modified.

## Not in this change
- No slow-timeout change, no test body change, no skip or retry (CON-31). A cheaper fixture for the region-bake tests is a separate item.

## Impact
- Specs: BUILD-070 and TEST-156 modified.
- Code: `.config/nextest.toml`, `xtask/src/repocheck.rs`. No renderer, generator, stage, golden or manifest change.
- Cost: a full `test fast` serialises these three, each 61-75 s alone, so it can take up to about 3.5 minutes longer in the worst case on an idle machine (the other tests wait while one runs).
