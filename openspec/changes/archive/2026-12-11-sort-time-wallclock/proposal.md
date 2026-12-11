## Why
REND-089's sort-time oracle (`oracle_draw_order::ordering_a_large_plan_costs_at_most_its_bound`, TEST-230) failed on Linux lavapipe CI three times (median 0.3485, 0.3533 and 0.3563 ms against 0.25 ms), blocking #1992 and #1993. It already ran alone in nextest (`threads-required = "num-test-threads"`): the shared runner's CPU, not the order, sets the time. The bound stays (CON-31; lead, 2026-12-11).

## What Changes
- The sort-time test becomes a wall-clock check of BUILD-003: `#[ignore = "wall clock: cargo xtask perf wallclock"]`, listed in xtask's `WALLCLOCK`; `cargo xtask perf wallclock` runs it alone in release under the readiness gate; CI and `test` do not run it.
- The nextest override that ran it alone is removed.
- TEST-230 (modified): the sort time is a wall-clock check; the order checks stay tier B.
- BUILD-003 (modified): its wall-clock list names the check.
