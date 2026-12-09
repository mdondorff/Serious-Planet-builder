//! The streaming smoke checks of tier B (TEST-035): the log of a short `test-render --perf-smoke` dive on a small in-memory world,
//! read for order-of-magnitude findings. Not a performance verdict (the adapter is the software one and the world a toy): it
//! catches a configuration cap, the M4 kind of mistake (a worker count or an `ahead` limit that leaves most of the streamer idle, a
//! pool a tenth of its size, a scheduler or upload step ten times its cost), without a perf window. Pure over the log text.
//!
//! The thresholds are about a tenth of the first measurements on the software adapter (WARP, 2026-10-17, dive, 48 frames, 6
//! workers, a 256-cell in-memory bake; three runs): at most 6 and a median of 4 jobs running at once,
//! 231,090 slots in the pool, medians of 0.044 ms (scheduler) and 0.16 ms (upload). The concurrency is judged against the workers
//! the run was asked for, not against a constant. The number of tile jobs and of resident slots is NOT judged against a tenth of the
//! first run (187 jobs, 189 slots): the frame loop of a software renderer paces the dive, and the first CI run (a 4-core runner)
//! finished 5 jobs and 11 slots in the same 48 frames. Those two only show that the streamer works at all.

use crate::accept::count;
use crate::compare::{parse, Json};

/// Fewest tile jobs a 48-frame dive must complete (187 on the development machine, 5 on a 4-core CI runner): the streamer is alive.
pub const MIN_JOBS: u64 = 3;
/// Fewest resident slots at the peak (189 and 11): tiles reached the pool.
pub const MIN_RESIDENT_SLOTS: u64 = 3;
/// Fewest slots the pool offers (a tenth of the 205,170 the tier's share held at the slot of 9,812 B; 183,555 at 10,968 B since MESH_VERSION 12, still nine times this floor, which stays).
pub const MIN_POOL_SLOTS: u64 = 20_517;
/// Most the median of the scheduler step may cost, ms (measured 0.044 and 0.10 on a development machine), the floor of its limit: the limit is the
/// larger of this and [`SCHEDULER_SHARE_OF_FRAME`] of the same run's `record_ms` median.
pub const MAX_SCHEDULER_MEDIAN_MS: f64 = 0.5;
/// The share of the dive's own frame time (`record_ms`, median) the scheduler's median may take, 0.1 (the measured shares: 0.04 on a development
/// machine, 0.0115 on a loaded 4-core lavapipe runner, where the scheduler step took 1.0 to 1.5 ms while the generation workers ran at their
/// usual speed and the frame took 132 ms). On a quiet machine the frame is a few ms and the floor above decides; on a loaded one the limit
/// follows the load, so a stall of the main thread by other processes is not a finding while a scheduler ten times dearer than its frame is.
pub const SCHEDULER_SHARE_OF_FRAME: f64 = 0.1;
/// Most the median of the upload step may cost, ms (measured 0.16).
pub const MAX_UPLOAD_MEDIAN_MS: f64 = 1.6;

/// The fewest jobs that must have run at once, at the peak, for a streamer asked to run `workers` workers: a third of them, and at
/// least two. One worker running alone is a configuration cap, whatever the machine.
pub fn min_concurrent_jobs(workers: usize) -> u64 {
    (workers as u64 / 3).max(2)
}

/// Whether the streamer of a smoke log has shown it is alive: at least [`MIN_JOBS`] tile jobs finished and [`MIN_RESIDENT_SLOTS`] slots
/// were resident at the peak. The stop rule of the tier-B smoke: the dive is run until this holds (with a wall-time cap whose expiry is
/// the failure), so that the check judges liveness, not how many frames a loaded runner paced in a fixed number. An unreadable or
/// incomplete log is not alive.
pub fn liveness_met(log: &str) -> bool {
    let Ok(root) = parse(log.as_bytes()) else { return false };
    let counts = match root.get("runs") {
        Some(Json::Arr(a)) => a.first().and_then(|r| r.get("counts")),
        _ => None,
    };
    counts.is_some_and(|c| {
        count(c, "load_jobs").is_some_and(|v| v >= MIN_JOBS) && count(c, "max_resident_slots").is_some_and(|v| v >= MIN_RESIDENT_SLOTS)
    })
}

/// Whether the pool of a smoke log ran its jobs as a pool, the precondition of the concurrency check (TEST-172): `Ok` when the median
/// queue wait of a finished job (`load_wait_us_median`) is at most `ahead` times the median run time (`load_run_us_median`), `ahead` read
/// from the log's `protocol.gen`. A job waits behind at most `ahead - 1` others, so on a pool that runs, a worker one job at a time included,
/// the wait is below `ahead` run times (about 1 on a quiet machine, below 5 for one worker); a median wait of seconds against run times of
/// milliseconds (the loaded runner of 2026-11-26: 4.7 s) means the machine did not schedule the workers, two jobs could not overlap, and
/// `load_running_max` says nothing about the streamer. `Err` names the readings; a log without them is `Err` too. It never judges a
/// configuration cap: a one-worker pool passes it and is found by `load_running_max`.
pub fn concurrency_precondition(log: &str) -> Result<(), String> {
    let root = parse(log.as_bytes()).map_err(|e| format!("the log is not readable JSON: {e}"))?;
    let counts = match root.get("runs") {
        Some(Json::Arr(a)) => a.first().and_then(|r| r.get("counts")),
        _ => None,
    }
    .ok_or("the log has no run with counts")?;
    let ahead = root
        .get("protocol")
        .and_then(|p| p.get("gen"))
        .and_then(|g| g.get("ahead"))
        .and_then(Json::num)
        .filter(|a| *a >= 1.0)
        .ok_or("the log does not name the streamer's `ahead` (protocol.gen.ahead)")? as u64;
    let (Some(wait), Some(run)) = (count(counts, "load_wait_us_median"), count(counts, "load_run_us_median")) else {
        return Err("`load_wait_us_median` or `load_run_us_median` is missing from the log".to_string());
    };
    let limit = ahead * run.max(1);
    if wait > limit {
        return Err(format!(
            "the pool did not run its jobs as a pool: the median job waited {wait} us in the queue against a median run of {run} us, \
             more than the {ahead} runs ({limit} us) a queue of at most {ahead} jobs can cost on workers that get a CPU; the machine held \
             the dive back, so `load_running_max` cannot be judged"
        ));
    }
    Ok(())
}

/// The findings of a smoke log of a streaming scene run with `workers` generation workers; empty means every check holds. Each
/// finding names the measure, the value and the limit.
pub fn streaming_smoke_findings(log: &str, workers: usize) -> Vec<String> {
    let root = match parse(log.as_bytes()) {
        Ok(r) => r,
        Err(e) => return vec![format!("the log is not readable JSON: {e}")],
    };
    let Some(run) = (match root.get("runs") {
        Some(Json::Arr(a)) => a.first(),
        _ => None,
    }) else {
        return vec!["the log has no run".to_string()];
    };
    let (Some(counts), Some(metrics)) = (run.get("counts"), run.get("metrics")) else {
        return vec!["the run has no counts or metrics".to_string()];
    };
    let mut out = Vec::new();
    let need = |name: &str, min: u64, why: &str, out: &mut Vec<String>| match count(counts, name) {
        None => out.push(format!("`{name}` is missing from the log")),
        Some(v) if v < min => out.push(format!("{why}: `{name}` is {v}, at least {min} expected")),
        Some(_) => {}
    };
    let want = min_concurrent_jobs(workers);
    need(
        "load_running_max",
        want,
        &format!("the streamer ran fewer jobs at once than {workers} workers allow (a worker or ahead cap?)"),
        &mut out,
    );
    need("load_jobs", MIN_JOBS, "the streamer finished almost no tile jobs", &mut out);
    need("max_resident_slots", MIN_RESIDENT_SLOTS, "too few slots became resident", &mut out);
    need("pool_slots", MIN_POOL_SLOTS, "the pool is a tenth of its size or less (a pool cap?)", &mut out);
    let median = |name: &str| metrics.get(name).and_then(|m| m.get("median")).and_then(Json::num);
    // The scheduler's limit follows the run's own frame time (a log without `record_ms` has the floor alone).
    let scheduler_max = MAX_SCHEDULER_MEDIAN_MS.max(SCHEDULER_SHARE_OF_FRAME * median("record_ms").unwrap_or(0.0));
    for (name, max) in [("scheduler_ms", scheduler_max), ("upload_ms", MAX_UPLOAD_MEDIAN_MS)] {
        match median(name) {
            None => out.push(format!("`{name}` is missing from the log")),
            Some(v) if v > max => {
                out.push(format!("the {name} median is {v:.3} ms, at most {max:.3} ms expected (ten times the first measurement, or {SCHEDULER_SHARE_OF_FRAME} of the frame for the scheduler)"))
            }
            Some(_) => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A log with the counters and medians of the first measurement, one value replaced by `(counter, value)`.
    fn log(running_max: u64, jobs: u64, resident: u64, pool: u64, sched: f64, upload: f64) -> String {
        format!(
            "{{\"runs\":[{{\"counts\":{{\"load_running_max\":{running_max},\"load_jobs\":{jobs},\"max_resident_slots\":{resident},\"pool_slots\":{pool}}},\"metrics\":{{\"scheduler_ms\":{{\"median\":{sched}}},\"upload_ms\":{{\"median\":{upload}}}}}}}]}}"
        )
    }

    // spec: TEST-035
    #[test]
    fn the_first_measurement_passes_and_each_configuration_cap_is_found_by_name() {
        let ok = log(6, 187, 189, 231_090, 0.044, 0.16);
        assert!(streaming_smoke_findings(&ok, 6).is_empty());
        // A worker cap to 1: the run reaches one job at a time (the real run with `--gen-workers 1` reads 1).
        let f = streaming_smoke_findings(&log(1, 58, 63, 231_090, 0.033, 0.14), 6);
        assert!(f.len() == 1 && f[0].contains("load_running_max") && f[0].contains("6 workers"), "{f:?}");
        // A pool of a tenth of its size, too few jobs, too few resident slots, a scheduler and an upload step ten times dearer.
        let f = streaming_smoke_findings(&log(6, 1, 1, 20_000, 0.6, 2.0), 6);
        for name in ["load_jobs", "max_resident_slots", "pool_slots", "scheduler_ms", "upload_ms"] {
            assert!(f.iter().any(|l| l.contains(name)), "{name}: {f:?}");
        }
        // The limits are inclusive: exactly at them passes.
        let edge = log(2, MIN_JOBS, MIN_RESIDENT_SLOTS, MIN_POOL_SLOTS, MAX_SCHEDULER_MEDIAN_MS, MAX_UPLOAD_MEDIAN_MS);
        assert!(streaming_smoke_findings(&edge, 6).is_empty(), "{:?}", streaming_smoke_findings(&edge, 6));
    }

    /// A log whose frame took `record_ms` (median) with the scheduler at `sched`.
    fn log_with_frame(sched: f64, record_ms: f64) -> String {
        format!(
            "{{\"runs\":[{{\"counts\":{{\"load_running_max\":6,\"load_jobs\":348,\"max_resident_slots\":720,\"pool_slots\":651960}},\"metrics\":{{\"scheduler_ms\":{{\"median\":{sched}}},\"upload_ms\":{{\"median\":0.12}},\"record_ms\":{{\"median\":{record_ms}}}}}}}]}}"
        )
    }

    // spec: TEST-090
    #[test]
    fn the_schedulers_limit_follows_the_runs_own_frame_time_and_a_dear_scheduler_is_still_found() {
        // The failures of the loaded lavapipe runner (2026-11-04/05): the scheduler's median 1.0 to 1.5 ms in a dive whose frame took 132 ms (workers at their usual speed).
        assert!(streaming_smoke_findings(&log_with_frame(1.516, 132.7), 6).is_empty());
        assert!(streaming_smoke_findings(&log_with_frame(1.132, 140.3), 6).is_empty());
        // A quiet machine (a frame of 2.5 ms, the scheduler at 0.10): the floor decides, and a scheduler ten times dearer is found.
        assert!(streaming_smoke_findings(&log_with_frame(0.10, 2.5), 6).is_empty());
        let f = streaming_smoke_findings(&log_with_frame(1.0, 2.5), 6);
        assert!(f.len() == 1 && f[0].contains("scheduler_ms"), "{f:?}");
        // On the loaded runner a scheduler ten times its measured share is found too (a cap that makes the step dear in proportion to its frame).
        let f = streaming_smoke_findings(&log_with_frame(14.0, 132.7), 6);
        assert!(f.len() == 1 && f[0].contains("scheduler_ms") && f[0].contains("13.27"), "{f:?}");
        // The limit is inclusive and a log without `record_ms` has the floor alone.
        assert!(streaming_smoke_findings(&log_with_frame(13.27, 132.7), 6).is_empty());
        assert!(!streaming_smoke_findings(&log(6, 187, 189, 231_090, 0.6, 0.16), 6).is_empty());
    }

    // spec: TEST-035
    #[test]
    fn the_stop_rule_is_liveness_at_the_limits_and_an_unreadable_log_is_not_alive() {
        assert!(liveness_met(&log(6, 187, 189, 231_090, 0.044, 0.16)));
        // Exactly the limits are alive; one short of either is not (the runner that finished 2 jobs in 48 frames).
        assert!(liveness_met(&log(1, MIN_JOBS, MIN_RESIDENT_SLOTS, 0, 9.0, 9.0)), "inclusive");
        assert!(!liveness_met(&log(6, MIN_JOBS - 1, 189, 231_090, 0.044, 0.16)));
        assert!(!liveness_met(&log(6, 187, MIN_RESIDENT_SLOTS - 1, 231_090, 0.044, 0.16)));
        // Only liveness stops the dive: a capped streamer (one worker, pool or timing findings) is alive and its findings stay.
        assert!(liveness_met(&log(1, 58, 63, 20_000, 0.6, 2.0)));
        assert!(!streaming_smoke_findings(&log(1, 58, 63, 231_090, 0.033, 0.14), 6).is_empty());
        // No log, no run, no counts, missing counters: not alive.
        assert!(!liveness_met("not json") && !liveness_met("{\"runs\":[]}") && !liveness_met("{\"runs\":[{\"counts\":{}}]}"));
        assert!(!liveness_met("{\"runs\":[{\"counts\":{\"load_jobs\":9}}]}"), "both counters are needed");
    }

    /// A log with the queue wait and run time medians of a dive (microseconds) and the streamer's `ahead`.
    fn log_with_queue(ahead: u64, wait_us: u64, run_us: u64) -> String {
        format!(
            "{{\"protocol\":{{\"gen\":{{\"workers\":6,\"ahead\":{ahead}}}}},\"runs\":[{{\"counts\":{{\"load_running_max\":1,\"load_wait_us_median\":{wait_us},\"load_run_us_median\":{run_us}}},\"metrics\":{{}}}}]}}"
        )
    }

    // spec: TEST-172
    #[test]
    fn a_dive_whose_pool_did_not_run_cannot_judge_the_concurrency_and_a_pool_that_ran_can() {
        // The quiet-machine dives (2026-11-29, 6 workers, ahead 6): the wait is about one run time.
        assert!(concurrency_precondition(&log_with_queue(6, 855, 902)).is_ok());
        assert!(concurrency_precondition(&log_with_queue(6, 1068, 1541)).is_ok());
        // One worker behind six jobs in flight: five run times at most, which is a configuration cap for `load_running_max`, not for this.
        assert!(concurrency_precondition(&log_with_queue(6, 5_000, 1_000)).is_ok());
        // The limit is inclusive: exactly `ahead` run times passes, one microsecond more does not.
        assert!(concurrency_precondition(&log_with_queue(6, 6_000, 1_000)).is_ok());
        let e = concurrency_precondition(&log_with_queue(6, 6_001, 1_000)).unwrap_err();
        assert!(e.contains("6001") && e.contains("1000 us") && e.contains("6000 us") && e.contains("load_running_max"), "{e}");
        // The loaded runner of 2026-11-26: a median wait of 4.7 s against run times of a millisecond.
        let e = concurrency_precondition(&log_with_queue(6, 4_700_000, 1_100)).unwrap_err();
        assert!(e.contains("4700000") && e.contains("did not run its jobs as a pool"), "{e}");
        // The limit follows `ahead`, and a zero run time does not divide or multiply to nothing.
        assert!(concurrency_precondition(&log_with_queue(18, 17_000, 1_000)).is_ok());
        assert!(concurrency_precondition(&log_with_queue(2, 17_000, 1_000)).is_err());
        assert!(concurrency_precondition(&log_with_queue(6, 7, 0)).is_err() && concurrency_precondition(&log_with_queue(6, 6, 0)).is_ok());
        // An unreadable log, a log without a run, without `ahead` or without a median is not judgeable, and says what is missing.
        assert!(concurrency_precondition("not json").unwrap_err().contains("not readable"));
        assert!(concurrency_precondition("{\"runs\":[]}").unwrap_err().contains("no run"));
        let no_ahead = "{\"runs\":[{\"counts\":{\"load_wait_us_median\":1,\"load_run_us_median\":1},\"metrics\":{}}]}";
        assert!(concurrency_precondition(no_ahead).unwrap_err().contains("ahead"));
        let no_median = "{\"protocol\":{\"gen\":{\"ahead\":6}},\"runs\":[{\"counts\":{\"load_run_us_median\":1},\"metrics\":{}}]}";
        assert!(concurrency_precondition(no_median).unwrap_err().contains("missing"));
    }

    // spec: TEST-035
    #[test]
    fn the_concurrency_asked_for_follows_the_workers_and_an_unreadable_log_is_a_finding() {
        assert_eq!([1, 2, 3, 6, 18].map(min_concurrent_jobs), [2, 2, 2, 2, 6]);
        // With 18 workers asked for, 6 at once is the least that passes, and 5 is a finding.
        assert!(!streaming_smoke_findings(&log(1, 187, 189, 231_090, 0.04, 0.15), 18).is_empty());
        assert!(streaming_smoke_findings(&log(5, 187, 189, 231_090, 0.04, 0.15), 18).iter().any(|l| l.contains("18 workers")));
        assert!(!streaming_smoke_findings("not json", 6).is_empty());
        assert!(streaming_smoke_findings("{\"runs\":[]}", 6)[0].contains("no run"));
        let missing = streaming_smoke_findings("{\"runs\":[{\"counts\":{},\"metrics\":{}}]}", 6);
        assert!(missing.len() == 6 && missing.iter().all(|l| l.contains("missing")), "{missing:?}");
    }
}
