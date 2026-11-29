## Why
Status Tracked "Local `test gpu` worse": `gpu_preflight`'s refusal of a bad `--out` must come under 8 s (`gpu_preflight.rs:24`) but took 47 s under load. `perf_preflight` checked the report path only after `test_render` had created the adapter context, so the refusal waited for the adapter's start (side track 2, lead 2026-11-29).

## What Changes
- `preflightperf::report_path` (the old inline check: a directory, `preflight.md`, the directory made) and `preflightperf::early_refusal`, called by `test_render` right after the option checks and before `GpuContext::new`.
- `perf_preflight` uses `report_path`; its behaviour for a good `--out` is unchanged. The test limit of 8 s stays.

## Impact
- Specs: TEST-174 added.
- Code: `crates/app/src/preflightperf.rs`, `crates/app/src/lib.rs`; tier-A tests in `preflightperf.rs`.
