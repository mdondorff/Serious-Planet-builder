## ADDED Requirements

### Requirement: TEST-172 The streaming smoke judges concurrency only over a pool that ran
The streaming smoke (TEST-035) SHALL judge `load_running_max` only over a dive whose pool ran its jobs as a pool: the median queue wait of a finished job (`load_wait_us_median`) at most `ahead` times the median run time (`load_run_us_median`), `ahead` read from the log's `protocol.gen` (`planet_perf::smoke::concurrency_precondition`). A dive that fails this SHALL be run again at the same frame count until it holds or the wall-time cap of TEST-035 runs out, and at the cap the test SHALL fail with the readings and without a finding about the streamer. A log without a run, `ahead` or a median SHALL fail it, naming the gap. The limits of TEST-035 are unchanged: the precondition passes a pool of one worker, which `load_running_max` still finds.

Verify: A, B
Status: active
Source: oracle_stream_smoke on #1229 (`load_running_max` 1, 2 expected; median queue wait 4.7 s against run times of milliseconds), lead 2026-11-29, TEST-035

#### Scenario: A starved dive and a pool that ran
- **WHEN** the precondition is read from logs with `ahead` 6 and a median wait of 855 us against a run of 902 us, of 5,000 us against 1,000 us, of exactly 6,000 us against 1,000 us, of 6,001 us against 1,000 us, and of 4,700,000 us against 1,100 us
- **THEN** the first three pass, the fourth and the fifth fail naming the wait, the run and the limit, and `ahead` 18 and 2 move the limit with it

#### Scenario: A log that cannot be read
- **WHEN** the precondition is read from text that is not JSON, from a log without a run, without `ahead` and without a median wait
- **THEN** each fails and names what it lacks
