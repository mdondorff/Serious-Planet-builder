//! The flight replay's pure parts (BUILD-094): the path's clock (the pose at an elapsed replay time), the line of one frame of
//! `flight.txt` and the run's totals (P1: plan nodes not resident; P2: the drawn plan's age; the CPU's plan and record times). The scene
//! that drives the managed loop is [`run`]; [`read_inputs`] checks its inputs before any GPU work.

use planet_frame::pathlog::PathSample;

/// The GPU times a waited frame logs, in the order of REND-077's names (the ones a replay frame draws).
pub const GPU_NAMES: [&str; 10] = [
    "terrain",
    "water",
    "sky_view",
    "aerial_perspective",
    "sky_composite",
    "exposure_histogram",
    "exposure_adapt",
    "tonemap",
    "layer1",
    "span",
];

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
    let position = if f == 0.0 || a.position == b.position { a.position } else { lerp3(a.position, b.position, f) };
    let forward = if f == 0.0 || a.forward == b.forward { a.forward } else { unit(lerp3(a.forward, b.forward, f)) };
    let up = if f == 0.0 || a.up == b.up { a.up } else { unit(lerp3(a.up, b.up, f)) };
    let pose = PathSample {
        t_ms: t as u64,
        position,
        forward,
        up,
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

/// The scene's name (`test-render --perf --scene flight-replay`, BUILD-094).
pub const SCENE: &str = "flight-replay";

/// The waited frame's period when `--gpu-every` is not given.
pub const GPU_EVERY_DEFAULT: u64 = 30;

/// The frames a smoke run draws at most (`--perf-smoke`, the software adapter).
pub const SMOKE_FRAMES: u64 = 40;

pub fn is_scene(s: &str) -> bool {
    s == SCENE
}

/// The GPU times of a waited frame in [`GPU_NAMES`]' order (layer 1 is not timed by a replay frame: `-`).
fn gpu_times(p: &planet_render::gpu_timing::PassTimes) -> [Option<f64>; 10] {
    use planet_render::gpu_timing::GpuPass;
    let passes = [
        GpuPass::Terrain,
        GpuPass::Water,
        GpuPass::SkyView,
        GpuPass::AerialPerspective,
        GpuPass::SkyComposite,
        GpuPass::ExposureHistogram,
        GpuPass::ExposureAdapt,
        GpuPass::Tonemap,
    ];
    let mut g = [None; 10];
    for (k, pass) in passes.iter().enumerate() {
        g[k] = p.get(*pass);
    }
    g[9] = p.span_ms;
    g
}

/// The replay's inputs (BUILD-094), read and checked before any GPU work: the bundle's text (a terrain bundle that records a world), its
/// parsed form and the path's samples. Each missing option, unreadable file, seed-only bundle or empty path is refused, naming it.
pub fn read_inputs(
    repro: Option<&std::path::Path>,
    path: Option<&std::path::Path>,
    out_dir: Option<&std::path::Path>,
) -> Result<(String, planet_frame::TerrainBundle, Vec<PathSample>), String> {
    let bundle = repro.ok_or("flight-replay needs --repro BUNDLE (the terrain bundle F9 wrote)")?;
    let path = path.ok_or("flight-replay needs --replay-path PATH (the path file F9 wrote)")?;
    out_dir.ok_or("flight-replay needs --out-dir DIR")?;
    let text = std::fs::read_to_string(bundle).map_err(|e| format!("{}: {e}", bundle.display()))?;
    if !text.starts_with("planet-terrain-repro") {
        return Err(format!("{} is not a terrain repro bundle", bundle.display()));
    }
    let b = planet_frame::TerrainBundle::from_text(&text).map_err(|e| format!("{}: {e}", bundle.display()))?;
    if b.world.is_none() {
        return Err(format!("{} records no world (a seed-only bundle): the managed loop needs a world (BUILD-094)", bundle.display()));
    }
    let log_text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let log = planet_frame::pathlog::PathLog::from_text(&log_text).map_err(|e| format!("{}: {e}", path.display()))?;
    let samples: Vec<PathSample> = log.samples().copied().collect();
    if samples.is_empty() {
        return Err(format!("{} holds no pose", path.display()));
    }
    Ok((text, b, samples))
}

/// The options that name another world than the regions (`--regions` excludes each, VIEW-079).
const WORLD_OPTIONS: [&str; 6] = ["--store", "--commit", "--global-res", "--erosion", "--erosion-store", "--allow-memory-bake"];

/// The regions world's height field against the bundle's (BUILD-094): a difference is refused, naming both, the regions file and the rivers mode.
pub fn check_height_field(bundle: &str, recorded: &str, world: &str, file: &std::path::Path, rivers: bool) -> Result<(), String> {
    if world == recorded {
        return Ok(());
    }
    Err(format!(
        "{bundle} records height field {recorded}, but the regions of {} (rivers {}) resolve to {world} in this build",
        file.display(),
        if rivers { "on" } else { "off" }
    ))
}

/// The launch options of the window that wrote the bundle (VIEW-071), taken for each one the command line does not give: the regions file
/// and its rivers mode, the look and the ground pack. Returns one line per option taken; a bundle that cannot be read takes none
/// ([`read_inputs`] refuses it later, naming the cause).
pub fn fill_from_bundle(o: &mut crate::Options) -> Vec<String> {
    let Some(w) = o
        .repro
        .as_deref()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|t| planet_frame::TerrainBundle::from_text(&t).ok())
        .and_then(|b| b.world)
    else {
        return Vec::new();
    };
    let mut taken = Vec::new();
    // A world named on the command line wins over the recorded regions (they exclude each other, so the bundle's are left out).
    let named_world: Vec<&str> = WORLD_OPTIONS.iter().copied().filter(|f| o.given.contains(*f)).collect();
    if let (Some(file), false) = (&w.open_regions, o.given.contains("--regions")) {
        if named_world.is_empty() {
            o.regions = Some(std::path::PathBuf::from(file));
            taken.push(format!("--regions {file}"));
        } else {
            taken.push(format!("not --regions {file}: {} given", named_world.join(", ")));
        }
    }
    if let (Some(on), false, true) = (w.open_rivers, o.given.contains("--rivers"), o.regions.is_some()) {
        o.rivers = on;
        taken.push(format!("--rivers {}", if on { "on" } else { "off" }));
    }
    if let (Some(file), false) = (&w.open_look, o.given.contains("--look")) {
        o.look = Some(std::path::PathBuf::from(file));
        taken.push(format!("--look {file}"));
    }
    if let (Some(dir), false) = (&w.open_ground_pack, o.given.contains("--ground-pack")) {
        o.ground_pack = Some(std::path::PathBuf::from(dir));
        taken.push(format!("--ground-pack {dir}"));
    }
    taken
}

/// The scene (BUILD-094): the bundle's world through the viewer's managed loop, the camera on the path's own clock, a line per frame in
/// `DIR/flight.txt` and the totals printed. A perf run passes the reference-adapter check and the readiness gate first.
pub(crate) fn run(o: &crate::Options, ctx: &planet_render::GpuContext, out: &mut dyn std::io::Write) -> Result<(), String> {
    use crate::err;
    use std::sync::Arc;
    let (text, parsed, samples) = read_inputs(o.repro.as_deref(), o.replay_path.as_deref(), o.out_dir.as_deref())?;
    let none = std::path::Path::new("");
    let (bundle, dir) = (o.repro.as_deref().unwrap_or(none), o.out_dir.as_deref().unwrap_or(none));
    let (b, world) = match &o.regions {
        // The regions world the window flew (VIEW-079): the bundle's definition over the regions file's ready commits; its height field must be the bundle's.
        Some(file) => {
            crate::skeleton::check_bundle_build(&parsed)?;
            let w = parsed.world.as_ref().ok_or_else(|| format!("{} records no world (a seed-only bundle)", bundle.display()))?;
            let def = crate::reproworld::rebuild_world(&w.definition_toml, &w.items)?;
            if def.hash() != parsed.definition_hash {
                return Err(format!(
                    "{}: the recorded definition hashes to {:016x}, the bundle records {:016x}",
                    bundle.display(),
                    def.hash(),
                    parsed.definition_hash
                ));
            }
            let world = crate::streamperf::open_regions_world(def, file, o.items.as_deref(), o.rivers, o.threads, o.channels)?;
            check_height_field(&bundle.display().to_string(), &w.height_field, world.id(), file, o.rivers)?;
            (parsed, world)
        }
        None => {
            let (b, world) = crate::skeleton::open_terrain_bundle(&text, bundle, o.store.as_deref())?;
            (b, world.ok_or_else(|| format!("{} records no world (a seed-only bundle)", bundle.display()))?)
        }
    };
    let world = Arc::new(world.with_rain_map(o.rain_map));
    let smoke = o.perf_smoke;
    if !smoke {
        planet_perf::check_reference_adapter(&crate::facts(ctx)).map_err(|r| r.to_string())?;
        for l in crate::readiness_gate(o, ctx, out)? {
            writeln!(out, "{l}").map_err(err)?;
        }
    }
    let request = |s: &PathSample| planet_frame::TerrainRequest { camera: s.camera(&b.request.camera), ..b.request.clone() };
    let first = request(&samples[0]);
    let setup = crate::litperf::LitSetup::new(o, &world, &b.request.lod)?;
    let ground = crate::ground_pack(o)?;
    let mut d = crate::streamperf::lit_driver(ctx, &world, &first, o.gen_workers(), setup, ground.as_ref())?;
    let gpu_every = o.gpu_every.unwrap_or(GPU_EVERY_DEFAULT);
    writeln!(
        out,
        "{SCENE}: {} poses over {:.1} s, {}x{}, the waited frame every {gpu_every}{}",
        samples.len(),
        (samples[samples.len() - 1].t_ms - samples[0].t_ms) as f64 / 1000.0,
        first.size.0,
        first.size.1,
        if smoke { " (smoke: never a measurement)" } else { "" }
    )
    .map_err(err)?;
    let started = std::time::Instant::now();
    let mut lines: Vec<FrameLine> = Vec::new();
    for frame in 0u64.. {
        let elapsed = started.elapsed().as_secs_f64() * 1000.0;
        let (pose, index, end) = pose_at(&samples, elapsed);
        if frame % gpu_every == 0 {
            d.wait_next();
        }
        let t = d.tick(&request(&pose))?;
        lines.push(FrameLine {
            frame,
            wall_ms: elapsed,
            t_ms: pose.t_ms,
            pose: index,
            kind: match t.kind {
                planet_frame::pipeline::DrawKind::Exact => "exact",
                planet_frame::pipeline::DrawKind::Stale => "stale",
                planet_frame::pipeline::DrawKind::Cover => "cover",
            },
            resident: t.record.resident,
            slots_in_use: t.slots_in_use,
            main_free: t.main_free,
            evicted: t.evicted,
            uploaded: t.record.uploaded,
            queued: t.record.queued,
            in_flight: t.record.in_flight,
            substituted: t.substituted,
            blank: t.record.blank_nodes,
            plan_age_frames: t.plan_age,
            plan_ms: t.record.plan_ms,
            scheduler_ms: t.record.scheduler_ms,
            upload_ms: t.record.upload_ms,
            record_ms: t.record.record_ms,
            gpu: t.passes.as_ref().map(gpu_times),
        });
        if end || (smoke && frame + 1 >= SMOKE_FRAMES) {
            break;
        }
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut text = header();
    text.push('\n');
    for l in &lines {
        text.push_str(&l.line());
        text.push('\n');
    }
    let file = dir.join("flight.txt");
    std::fs::write(&file, text).map_err(|e| format!("{}: {e}", file.display()))?;
    if smoke {
        writeln!(out, "the totals of a smoke run (smoke: never a measurement):").map_err(err)?;
    }
    write!(out, "{}", summary(&totals(&lines))).map_err(err)?;
    writeln!(out, "wrote {}", file.display()).map_err(err)
}
