//! The flight replay's pure parts (BUILD-094): the path's clock (the pose at an elapsed replay time), the line of one frame of
//! `flight.txt` and the run's totals (P1: plan nodes not resident; P2: the drawn plan's age; the CPU's plan and record times). The scene
//! that drives the managed loop is `streamperf::flight_replay`.

use planet_frame::pathlog::PathSample;

/// The GPU times a waited frame logs, in the order of REND-077's names (the ones a replay frame draws).
pub const GPU_NAMES: [&str; 10] =
    ["terrain", "water", "sky_view", "aerial_perspective", "sky_composite", "exposure_histogram", "exposure_adapt", "tonemap", "layer1", "span"];

/// The columns of a frame's line before the GPU times.
pub const COLUMNS: [&str; 20] = [
    "frame",
    "wall_ms",
    "t_ms",
    "pose",
    "kind",
    "resident",
    "slots_in_use",
    "main_free",
    "evicted",
    "uploaded",
    "queued",
    "in_flight",
    "substituted",
    "blank",
    "plan_age_frames",
    "plan_ms",
    "scheduler_ms",
    "upload_ms",
    "record_ms",
    "gpu",
];

/// The header line of `flight.txt`: the columns, then the GPU names.
pub fn header() -> String {
    COLUMNS.iter().chain(GPU_NAMES.iter()).copied().collect::<Vec<_>>().join(" ")
}

fn lerp3(a: [f64; 3], b: [f64; 3], f: f64) -> [f64; 3] {
    [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f, a[2] + (b[2] - a[2]) * f]
}

fn unit(a: [f64; 3]) -> [f64; 3] {
    let l = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
    if l > 0.0 {
        [a[0] / l, a[1] / l, a[2] / l]
    } else {
        a
    }
}

/// The pose at `elapsed_ms` of the replay's wall time on the path's own clock (BUILD-094): the time `t0 + elapsed`, `t0` the first
/// sample's; the position and the altitude linear between the two samples around it, forward and up a normalised linear blend. Returns
/// the pose, the index of the sample at or before it, and whether the replay is at its end (the time at or past the last sample's, which
/// is then the pose). `samples` is not empty and in time order (VIEW-024's path).
pub fn pose_at(samples: &[PathSample], elapsed_ms: f64) -> (PathSample, usize, bool) {
    let last = samples.len() - 1;
    let t = samples[0].t_ms as f64 + elapsed_ms.max(0.0);
    if t >= samples[last].t_ms as f64 {
        return (samples[last], last, true);
    }
    let i = samples.partition_point(|s| (s.t_ms as f64) <= t).saturating_sub(1);
    let (a, b) = (samples[i], samples[i + 1]);
    let span = (b.t_ms - a.t_ms) as f64;
    let f = if span > 0.0 { (t - a.t_ms as f64) / span } else { 0.0 };
    let pose = PathSample {
        t_ms: t as u64,
        position: lerp3(a.position, b.position, f),
        forward: unit(lerp3(a.forward, b.forward, f)),
        up: unit(lerp3(a.up, b.up, f)),
        altitude_m: a.altitude_m + (b.altitude_m - a.altitude_m) * f,
        frame_ms: a.frame_ms,
    };
    (pose, i, false)
}

/// One frame of the replay (BUILD-094's columns).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FrameLine {
    pub frame: u64,
    pub wall_ms: f64,
    pub t_ms: u64,
    pub pose: usize,
    /// The drawn plan's kind: `exact`, `stale` or `cover`.
    pub kind: &'static str,
    pub resident: usize,
    pub slots_in_use: usize,
    pub main_free: u32,
    pub evicted: u64,
    pub uploaded: u64,
    pub queued: usize,
    pub in_flight: usize,
    /// Plan nodes drawn as a resident ancestor and with nothing resident (P1).
    pub substituted: usize,
    pub blank: usize,
    /// The frame minus the frame whose camera the drawn plan was made for; `None` for a cover (P2).
    pub plan_age_frames: Option<u64>,
    pub plan_ms: f64,
    pub scheduler_ms: f64,
    pub upload_ms: f64,
    pub record_ms: f64,
    /// A waited frame's GPU times in [`GPU_NAMES`]' order; `None` on a frame that was submitted unwaited.
    pub gpu: Option<[Option<f64>; 10]>,
}

impl FrameLine {
    /// The line of `flight.txt` (the columns of [`header`]): times with three decimals, absent values `-`.
    pub fn line(&self) -> String {
        let ms = |v: f64| format!("{v:.3}");
        let opt = |v: Option<f64>| v.map_or("-".to_string(), ms);
        let mut f = vec![
            self.frame.to_string(),
            ms(self.wall_ms),
            self.t_ms.to_string(),
            self.pose.to_string(),
            self.kind.to_string(),
            self.resident.to_string(),
            self.slots_in_use.to_string(),
            self.main_free.to_string(),
            self.evicted.to_string(),
            self.uploaded.to_string(),
            self.queued.to_string(),
            self.in_flight.to_string(),
            self.substituted.to_string(),
            self.blank.to_string(),
            self.plan_age_frames.map_or("-".to_string(), |a| a.to_string()),
            ms(self.plan_ms),
            ms(self.scheduler_ms),
            ms(self.upload_ms),
            ms(self.record_ms),
            if self.gpu.is_some() { "gpu".into() } else { "-".into() },
        ];
        f.extend((0..GPU_NAMES.len()).map(|k| opt(self.gpu.and_then(|g| g[k]))));
        f.join(" ")
    }
}

/// The nearest-rank percentile `p` (0 to 1) of `v`; `None` when `v` is empty.
pub fn percentile(v: &[f64], p: f64) -> Option<f64> {
    if v.is_empty() {
        return None;
    }
    let mut s = v.to_vec();
    s.sort_by(f64::total_cmp);
    let k = ((p * s.len() as f64).ceil() as usize).clamp(1, s.len()) - 1;
    Some(s[k])
}

/// The longest run of consecutive frames for which `pred` holds: its frame count and its duration in seconds (the wall time from its first
/// frame to the frame after its last, or to its last frame when the run ends the replay).
fn longest_run(lines: &[FrameLine], pred: impl Fn(&FrameLine) -> bool) -> (usize, f64) {
    let (mut best, mut best_s, mut start) = (0usize, 0.0f64, None::<usize>);
    for i in 0..=lines.len() {
        let on = i < lines.len() && pred(&lines[i]);
        match (on, start) {
            (true, None) => start = Some(i),
            (false, Some(s)) => {
                let end_ms = if i < lines.len() { lines[i].wall_ms } else { lines[i - 1].wall_ms };
                let (n, secs) = (i - s, (end_ms - lines[s].wall_ms) / 1000.0);
                if n > best || (n == best && secs > best_s) {
                    best = n;
                    best_s = secs;
                }
                start = None;
            }
            _ => {}
        }
    }
    (best, best_s)
}

/// The run's totals (BUILD-094).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Totals {
    pub frames: usize,
    pub max_resident: usize,
    pub evicted: u64,
    /// P1: frames with plan nodes not resident (substituted or blank), the longest such run in frames and seconds.
    pub p1_frames: usize,
    pub p1_run: (usize, f64),
    /// P2: the largest plan age in frames and the longest run of a stale plan (age above 0) in frames and seconds.
    pub p2_max_age: u64,
    pub p2_run: (usize, f64),
    /// The CPU: p50 and p95 of the worker's plan time over the frames that delivered a plan, and of the record time over all frames.
    pub plan_ms: (Option<f64>, Option<f64>),
    pub record_ms: (Option<f64>, Option<f64>),
    /// The first waited frame's GPU times.
    pub first_gpu: Option<[Option<f64>; 10]>,
}

pub fn totals(lines: &[FrameLine]) -> Totals {
    let not_resident = |l: &FrameLine| l.substituted > 0 || l.blank > 0;
    let plans: Vec<f64> = lines.iter().map(|l| l.plan_ms).filter(|&v| v > 0.0).collect();
    let records: Vec<f64> = lines.iter().map(|l| l.record_ms).collect();
    Totals {
        frames: lines.len(),
        max_resident: lines.iter().map(|l| l.resident).max().unwrap_or(0),
        evicted: lines.iter().map(|l| l.evicted).sum(),
        p1_frames: lines.iter().filter(|l| not_resident(l)).count(),
        p1_run: longest_run(lines, not_resident),
        p2_max_age: lines.iter().filter_map(|l| l.plan_age_frames).max().unwrap_or(0),
        p2_run: longest_run(lines, |l| l.plan_age_frames.is_some_and(|a| a > 0)),
        plan_ms: (percentile(&plans, 0.5), percentile(&plans, 0.95)),
        record_ms: (percentile(&records, 0.5), percentile(&records, 0.95)),
        first_gpu: lines.iter().find_map(|l| l.gpu),
    }
}

/// The totals as the lines the scene prints.
pub fn summary(t: &Totals) -> String {
    let o = |v: Option<f64>| v.map_or("-".to_string(), |v| format!("{v:.3}"));
    let mut s = format!(
        "flight-replay: {} frames, at most {} resident, {} evicted\n\
         P1 (plan nodes not resident): {} frames, the longest run {} frames over {:.1} s\n\
         P2 (the drawn plan's age): at most {} frames, the longest stale run {} frames over {:.1} s\n\
         CPU: plan p50 {} p95 {} ms (frames that delivered a plan), record p50 {} p95 {} ms\n",
        t.frames,
        t.max_resident,
        t.evicted,
        t.p1_frames,
        t.p1_run.0,
        t.p1_run.1,
        t.p2_max_age,
        t.p2_run.0,
        t.p2_run.1,
        o(t.plan_ms.0),
        o(t.plan_ms.1),
        o(t.record_ms.0),
        o(t.record_ms.1),
    );
    match t.first_gpu {
        Some(g) => {
            let parts: Vec<String> = GPU_NAMES.iter().zip(g).map(|(n, v)| format!("{n} {}", o(v))).collect();
            s.push_str(&format!("GPU of the first waited frame (ms): {}\n", parts.join(", ")));
        }
        None => s.push_str("GPU: no waited frame\n"),
    }
    s
}
