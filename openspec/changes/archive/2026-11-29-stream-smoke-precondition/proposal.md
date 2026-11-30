## Why
`oracle_stream_smoke` failed once on #1229 with `load_running_max` 1 where 2 were expected (`docs/status.md`, Tracked, older flakes): the loaded runner's median queue wait was 4.7 s against run times of milliseconds, so the machine did not schedule the pool's workers, two jobs could not overlap, and the check read the machine, not the streamer. Lead's order 2026-11-29 (S-Erosion-1 side track, owner): tighten the precondition, never loosen the assertion (CON-31).

## What Changes
- `planet_perf::smoke::concurrency_precondition` (TEST-172): the median queue wait at most `ahead` run times, with `ahead` from the log; an `Err` names the readings.
- `oracle_stream_smoke` runs the dive again at the same frame count while the precondition fails, up to the existing 60 s cap, then fails with the readings, never with a finding about the streamer. The assertion `load_running_max >= max(workers / 3, 2)` and every other check are unchanged; the capped-streamer test is untouched.
- TEST-172: tier-A tests on fixtures (the quiet-machine dives, the loaded runner of #1229, the inclusive limit, `ahead`, unreadable logs).

## Impact
- Specs: TEST-172 added (testing).
- Code: `crates/perf/src/smoke.rs`, `crates/app/tests/oracle_stream_smoke.rs`; `docs/status.md` loses the flake's mention.
