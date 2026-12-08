//! The statistics and the log of the ground baseline (REND-077, TEST-218, S-GroundTex-1 E2). Pure: no GPU, no clock.
//!
//! A time is measured in rounds (one vector of frame times each). Its value is the median of the round medians (the minimum would bias a share low); its p95 is the nearest-rank 95th percentile over every timed frame of
//! every round; its spread is the largest minus the smallest round median over the median. A time whose spread is [`FLAG_SPREAD`] of its median or more and [`FLAG_FLOOR_MS`] or more is flagged: the baseline names it, it does not hide it (a spread under the floor is timer jitter on a pass of hundredths of a millisecond).

use crate::stills::median;

/// A spread of this fraction of the median or more is flagged, if it is also [`FLAG_FLOOR_MS`] or more (the gate of E2: spread under 10 % or under 0.05 ms absolute, owner 2026-12-08).
pub const FLAG_SPREAD: f64 = 0.10;
/// The absolute floor of the flag, milliseconds: a spread under it is timer jitter on a pass of a few hundredths of a millisecond, not a drift of the pass.
pub const FLAG_FLOOR_MS: f64 = 0.05;

/// The named times of a pose, in the order of the log (`layer1` is the sum of the five resolve passes).
pub const NAMES: [&str; 13] = [
    "terrain",
    "terrain_no_material",
    "material_map",
    "layer1",
    "water",
    "sky_view",
    "aerial_perspective",
    "sky_composite",
    "exposure_histogram",
    "exposure_adapt",
    "tonemap",
    "scene_copy",
    "span",
];

/// The summary of one named time over its rounds.
#[derive(Clone, Debug, PartialEq)]
pub struct Stat {
    /// The median of the round medians, milliseconds.
    pub median: f64,
    /// The nearest-rank 95th percentile over all the frames of all the rounds, milliseconds.
    pub p95: f64,
    /// The largest minus the smallest round median over the median (the fraction of the median).
    pub spread: f64,
    /// The same spread in milliseconds.
    pub spread_ms: f64,
    /// The timed frames of all the rounds.
    pub n: usize,
}

impl Stat {
    /// Whether the time is flagged: its spread is [`FLAG_SPREAD`] of the median or more and [`FLAG_FLOOR_MS`] or more in milliseconds (a spread that is not a number is flagged too).
    pub fn flagged(&self) -> bool {
        self.spread.is_nan() || (self.spread >= FLAG_SPREAD && self.spread_ms >= FLAG_FLOOR_MS)
    }
}

/// The nearest-rank 95th percentile of `frames`: the `ceil(0.95 n)`-th smallest; NaN when empty.
pub fn p95(frames: &[f64]) -> f64 {
    if frames.is_empty() {
        return f64::NAN;
    }
    let mut v = frames.to_vec();
    v.sort_by(|a, b| a.total_cmp(b));
    let rank = ((0.95 * v.len() as f64).ceil() as usize).clamp(1, v.len());
    v[rank - 1]
}

/// The largest minus the smallest of the round values, milliseconds.
fn range_of(medians: &[f64]) -> f64 {
    let (lo, hi) = medians.iter().fold((f64::MAX, f64::MIN), |(lo, hi), m| (lo.min(*m), hi.max(*m)));
    hi - lo
}

/// The summary of the rounds of one time; none when no round holds a frame.
pub fn stat(rounds: &[Vec<f64>]) -> Option<Stat> {
    let rounds: Vec<&Vec<f64>> = rounds.iter().filter(|r| !r.is_empty()).collect();
    if rounds.is_empty() {
        return None;
    }
    let medians: Vec<f64> = rounds.iter().map(|r| median((*r).clone())).collect();
    let all: Vec<f64> = rounds.iter().flat_map(|r| r.iter().copied()).collect();
    let m = median(medians.clone());
    let spread_ms = range_of(&medians);
    Some(Stat { median: m, p95: p95(&all), spread: spread_ms / m.abs(), spread_ms, n: all.len() })
}

/// The share of a feature (the material map): the draw with it minus the draw without it. The median is that of the per-round differences, the p95 the full draw's minus the other's, the spread that of the
/// per-round differences over the absolute median (a share near zero is flagged); its frames are those of the full draw. None when either has no frames or the rounds do not pair.
pub fn share(full: &[Vec<f64>], without: &[Vec<f64>]) -> Option<Stat> {
    if full.len() != without.len() {
        return None;
    }
    let (f, w) = (stat(full)?, stat(without)?);
    let diffs: Vec<f64> = full
        .iter()
        .zip(without)
        .filter(|(a, b)| !a.is_empty() && !b.is_empty())
        .map(|(a, b)| median(a.clone()) - median(b.clone()))
        .collect();
    let m = median(diffs.clone());
    let spread_ms = range_of(&diffs);
    Some(Stat { median: m, p95: f.p95 - w.p95, spread: spread_ms / m.abs(), spread_ms, n: f.n })
}

/// The named times of one pose; a time the frames did not run (no water in view) is `None`.
#[derive(Clone, Debug, PartialEq)]
pub struct PoseTimes {
    pub pose: String,
    pub times: Vec<(&'static str, Option<Stat>)>,
}

fn num(x: f64) -> String {
    if x.is_finite() {
        format!("{x:.4}")
    } else {
        "null".into()
    }
}

/// The log of a run (`perf/logs/ground-baseline.json`): the adapter and its BC fact, the size, the frames and rounds, and for every pose every named time with `median_ms`, `p95_ms`, `spread`, `spread_ms`, `flag`
/// and `frames`, or `null` for a time the frames did not run.
/// The facts of a run that the log names (REND-077).
pub struct LogFacts<'a> {
    /// `ground-baseline` or `material-bench`.
    pub scene: &'a str,
    pub adapter: &'a str,
    pub bc: bool,
    pub size: (u32, u32),
    /// The timed frames of a round.
    pub frames: usize,
    pub rounds: usize,
    /// What the readiness gate was overridden with (none in a window).
    pub owner_override: &'a [String],
}

pub fn log_json(f: &LogFacts<'_>, rows: &[PoseTimes]) -> String {
    let LogFacts { scene, adapter, bc, size, frames, rounds, owner_override } = *f;
    let poses: Vec<String> = rows
        .iter()
        .map(|r| {
            let times: Vec<String> = r
                .times
                .iter()
                .map(|(name, s)| match s {
                    Some(s) => format!(
                        "      \"{name}\": {{\"median_ms\": {}, \"p95_ms\": {}, \"spread\": {}, \"spread_ms\": {}, \"flag\": {}, \"frames\": {}}}",
                        num(s.median),
                        num(s.p95),
                        num(s.spread),
                        num(s.spread_ms),
                        s.flagged(),
                        s.n
                    ),
                    None => format!("      \"{name}\": null"),
                })
                .collect();
            format!("    {{\"pose\": {:?}, \"times\": {{\n{}\n    }}}}", r.pose, times.join(",\n"))
        })
        .collect();
    format!(
        "{{\n  \"scene\": \"{scene}\",\n  \"adapter\": \"{}\",\n  \"texture_compression_bc\": {bc},\n  \"owner_override\": {owner_override:?},\n  \"size\": [{}, {}],\n  \"frames_per_round\": {frames},\n  \"rounds\": {rounds},\n  \"flag_spread\": {FLAG_SPREAD},\n  \"flag_floor_ms\": {FLAG_FLOOR_MS},\n  \"poses\": [\n{}\n  ]\n}}\n",
        adapter.replace('"', "'"),
        size.0,
        size.1,
        poses.join(",\n")
    )
}

/// One line of the run's table for a named time: `name median p95 spread`, with `*` after a flagged spread and `absent` for a time that did not run.
pub fn table_line(name: &str, s: &Option<Stat>) -> String {
    match s {
        Some(s) => format!(
            "{name:<20} median {:>8.3} ms  p95 {:>8.3} ms  spread {:>5.1} %{}",
            s.median,
            s.p95,
            100.0 * s.spread,
            if s.flagged() { " *" } else { "" }
        ),
        None => format!("{name:<20} absent (the frames did not run it)"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // spec: REND-077, TEST-218
    #[test]
    fn the_p95_is_the_nearest_rank_over_every_frame_and_the_median_is_that_of_the_round_medians() {
        // 20 frames: the 95th percentile is the 19th smallest (ceil(0.95 * 20) = 19), not the largest.
        let frames: Vec<f64> = (1..=20).map(f64::from).collect();
        assert_eq!(p95(&frames), 19.0);
        assert_eq!(p95(&[5.0]), 5.0);
        assert_eq!(p95(&[1.0, 9.0]), 9.0, "two frames: the second smallest");
        assert!(p95(&[]).is_nan());
        // Three rounds of 2.0 ms frames with one spike: the spike moves the p95 of the 41 frames of a round into it only when it is the 39th or later.
        let mut r1 = vec![2.0; 41];
        r1[40] = 2.6;
        let rounds = vec![r1, vec![2.1; 41], vec![2.0; 41]];
        let s = stat(&rounds).unwrap();
        assert_eq!(s.median, 2.0, "the median of the round medians 2.0, 2.1, 2.0");
        assert_eq!(s.n, 123);
        assert_eq!(s.p95, 2.1, "the 117th smallest of 123 frames: 2.1 (the spike is the largest, not the p95)");
        assert!((s.spread_ms - 0.1).abs() < 1e-12 && (s.spread - 0.05).abs() < 1e-12, "{s:?}");
        assert!(!s.flagged());
    }

    // spec: REND-077, TEST-218
    #[test]
    fn a_spread_of_ten_percent_and_fifty_microseconds_or_more_is_flagged_and_an_odd_or_even_count_or_one_round_is_summarised() {
        let even = stat(&[vec![2.0; 5], vec![2.2; 5]]).unwrap();
        assert!((even.median - 2.1).abs() < 1e-12, "an even count of rounds: the mean of the middle two");
        assert!(even.spread > 0.095 && even.spread < 0.096 && !even.flagged(), "0.2 over 2.1 is 9.5 %: {}", even.spread);
        assert!(stat(&[vec![3.0; 4], vec![3.4; 4], vec![3.0; 4]]).unwrap().flagged(), "0.4 over 3.0 is 13 %");
        assert!(stat(&[vec![1.0; 3], vec![1.2; 3]]).unwrap().flagged(), "0.2 over 1.1 is 18 %");
        // The floor (owner, 2026-12-08): a spread of 10 % or more under 0.05 ms is timer jitter and is not flagged; at 0.05 ms and 10 % it is.
        let tone = stat(&[vec![0.050; 4], vec![0.057; 4], vec![0.050; 4]]).unwrap();
        assert!(tone.spread > 0.10 && tone.spread_ms < FLAG_FLOOR_MS && !tone.flagged(), "14 % of a 0.05 ms pass is 0.007 ms: {tone:?}");
        let small = stat(&[vec![0.30; 4], vec![0.345; 4]]).unwrap();
        assert!(small.spread > 0.10 && small.spread_ms < FLAG_FLOOR_MS && !small.flagged(), "14 % but 0.045 ms: {small:?}");
        let edge = stat(&[vec![0.35; 4], vec![0.41; 4]]).unwrap();
        assert!(edge.spread > 0.10 && edge.spread_ms >= FLAG_FLOOR_MS && edge.flagged(), "16 % and 0.06 ms: {edge:?}");
        let big = stat(&[vec![2.0; 4], vec![2.1; 4], vec![2.0; 4]]).unwrap();
        assert!(big.spread_ms >= FLAG_FLOOR_MS && big.spread < FLAG_SPREAD && !big.flagged(), "0.1 ms but 5 %: {big:?}");
        let one = stat(&[vec![1.0, 2.0, 3.0]]).unwrap();
        assert_eq!((one.median, one.spread), (2.0, 0.0), "one round: no spread");
        assert!(!one.flagged());
        assert!(stat(&[]).is_none() && stat(&[vec![]]).is_none(), "no frames, no statistic");
        let nan = Stat { median: f64::NAN, p95: 1.0, spread: f64::NAN, spread_ms: 0.0, n: 1 };
        assert!(nan.flagged(), "a spread that is not a number is flagged");
    }

    // spec: REND-077, TEST-218
    #[test]
    fn the_material_maps_share_is_the_difference_of_the_round_medians_and_of_the_p95s() {
        let full = vec![vec![3.0, 3.0, 3.0, 3.4], vec![3.2; 4], vec![3.1; 4]];
        let without = vec![vec![2.0; 4], vec![2.1; 4], vec![2.0, 2.0, 2.0, 2.2]];
        let s = share(&full, &without).unwrap();
        // The per-round differences are 1.0, 1.1 and 1.1: their median is 1.1 and their spread 0.1.
        assert!((s.median - 1.1).abs() < 1e-12 && (s.spread_ms - 0.1).abs() < 1e-12, "{s:?}");
        assert!((s.p95 - (3.4 - 2.2)).abs() < 1e-12, "the p95 of the full draw (3.4) minus the build without the map (2.2): {}", s.p95);
        // A share near zero or negative under noise is flagged, never passed: the spread is over the absolute median.
        let noisy = share(&[vec![2.0; 4], vec![2.0; 4]], &[vec![2.1; 4], vec![2.0; 4]]).unwrap();
        assert!((noisy.median + 0.05).abs() < 1e-12 && noisy.spread > 1.0 && noisy.flagged(), "differences -0.1 and 0.0: {noisy:?}");
        let zero = share(&[vec![2.0; 4], vec![2.1; 4]], &[vec![2.0; 4], vec![2.0; 4]]).unwrap();
        assert!(zero.flagged(), "a zero share with a spread is flagged: {zero:?}");
        assert_eq!(s.n, 12, "the frames of a share are those of the full draw");
        assert!(share(&full, &without[..2]).is_none(), "the rounds must pair");
        assert!(share(&full, &[vec![], vec![], vec![]]).is_none());
    }

    // spec: REND-077, TEST-218
    #[test]
    fn the_log_holds_every_named_time_of_every_pose_with_its_fields_and_an_absent_pass_is_null() {
        let s = stat(&[vec![1.0; 3], vec![1.0; 3], vec![1.0; 3]]).unwrap();
        let times = |water: bool| -> Vec<(&'static str, Option<Stat>)> {
            NAMES.iter().map(|n| (*n, if *n == "water" && !water { None } else { Some(s.clone()) })).collect()
        };
        let rows =
            [PoseTimes { pose: "coast-eye".into(), times: times(true) }, PoseTimes { pose: "alpine-high".into(), times: times(false) }];
        let facts = |scene, adapter| LogFacts { scene, adapter, bc: true, size: (2560, 1440), frames: 41, rounds: 3, owner_override: &[] };
        let log = log_json(&facts("ground-baseline", "NVIDIA \"RTX\""), &rows);
        assert_eq!(log.matches('{').count(), log.matches('}').count(), "balanced braces");
        assert_eq!(log.matches('[').count(), log.matches(']').count(), "balanced brackets");
        assert_eq!(log.matches('"').count() % 2, 0, "balanced quotes");
        for name in NAMES {
            assert_eq!(log.matches(&format!("\"{name}\":")).count(), 2, "{name} is in both poses");
        }
        assert_eq!(log.matches("\"median_ms\"").count(), (NAMES.len() * 2) - 1, "every present time has its median");
        for field in ["p95_ms", "spread", "spread_ms", "flag"] {
            assert_eq!(log.matches(&format!("\"{field}\"")).count(), (NAMES.len() * 2) - 1, "{field}");
        }
        assert_eq!(log.matches("\"frames\"").count(), (NAMES.len() * 2) - 1, "every present time has the frames of all its rounds");
        assert!(
            log.contains("\"frames_per_round\": 41") && log.contains("\"scene\": \"ground-baseline\""),
            "the run's own count and its scene"
        );
        assert!(log_json(&facts("material-bench", "x"), &[]).contains("\"scene\": \"material-bench\""), "the bench's log names its scene");
        assert!(log.contains("\"water\": null"), "the pose without water has it absent");
        assert!(log.contains("\"texture_compression_bc\": true") && log.contains("\"adapter\": \"NVIDIA 'RTX'\""));
        assert!(log.contains("\"flag_spread\": 0.1") && log.contains("\"flag_floor_ms\": 0.05"), "the flag's two limits are in the log");
        assert!(log.contains("\"size\": [2560, 1440]") && log.contains("\"rounds\": 3") && log.contains("\"frames_per_round\": 41"));
        assert!(table_line("water", &None).contains("absent") && table_line("terrain", &Some(s)).contains("median"));
    }
}
