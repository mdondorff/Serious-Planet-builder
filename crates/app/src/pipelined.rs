//! The pipelined frame loop (STRM-016, ADR 0032 point 5): a loop that never waits for a plan and never waits for the GPU of the
//! frame it just submitted, driven by a script of cameras (`test-render --scene terrain --pipelined [--then SCRIPT]`). What it
//! draws is decided by `planet_frame::pipeline` (GPU-free); this file only moves data: plans come from a worker, meshes from
//! the streamer's workers, and the renderer executes the plan it is given. The synchronous path (`test-render` without
//! `--pipelined`) stays the reference: once the plans have settled the image is the same.

use crate::err;
use crate::framestep;
use crate::skeleton::MeshSource;
use crate::worldfield::WorldTerrain;
use planet_frame::managed::{FrameCounts, ManagedFrame, ManagedLoop, TileSink, UploadStats};
use planet_frame::pipeline::{
    residency_of, DrawKind, FrameColumns, FramesInFlight, PlanField, PlanPipeline, PlanWorker, MAX_FRAMES_IN_FLIGHT,
};
use planet_frame::{PlanError, ResidencySet, SelectionCache, TerrainPlan, TerrainRequest};
use planet_generators::compact::CompactTile;
use planet_render::{GpuContext, RgbaFrame, TerrainRenderer};
use planet_streaming::jobs::{Class, JobSystem};
use planet_streaming::{Priority, ResidencyManager, SlotRef, Spawner, StreamConfig, Streamer, SystemClock};
use std::io::Write;
use std::sync::Arc;
use std::time::Instant;

/// Plans over a world: borrows the world's shared field (`Arc<dyn HeightField>`), which rebuilds only when the definition or an edit changes its key.
struct WorldPlanner(Arc<WorldTerrain>);

impl PlanField for WorldPlanner {
    fn item_revision(&self) -> u64 {
        self.0.definition().revision()
    }

    fn water_cull(&self) -> (u64, u64) {
        self.0.water_cull_state()
    }

    fn plan(&self, req: &TerrainRequest, cache: &mut SelectionCache, par: &dyn planet_core::par::Par) -> Result<TerrainPlan, PlanError> {
        let field = self.0.field().map_err(PlanError::HeightField)?;
        planet_frame::plan_terrain_par(req, field.as_ref(), cache, par)
    }

    fn residency(&self, req: &TerrainRequest, cache: &mut SelectionCache) -> Result<ResidencySet, PlanError> {
        let field = self.0.field().map_err(PlanError::HeightField)?;
        residency_of(req, field.as_ref(), cache)
    }
}

/// What the loop saw in one frame it drew.
#[derive(Clone, Debug)]
pub struct FrameLog {
    /// Loop iteration (a frame is drawn only when the plan to draw changed).
    pub iteration: u64,
    pub kind: DrawKind,
    pub nodes: usize,
    /// Leaves of the drawn plan held back by the ceiling (`PlanNode.capped`, LOD-012).
    pub capped: usize,
    pub substituted: usize,
    pub columns: FrameColumns,
    /// What the scheduler and the manager did in the iteration that drew the frame (per-iteration counts).
    pub counts: FrameCounts,
    pub in_flight: u32,
    /// The frame whose camera the drawn plan was made for.
    pub base_seq: Option<u64>,
}

/// The frame a request settled on: the synchronous frame of its camera (TEST-252).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SettledPose {
    pub kind: DrawKind,
    /// `TerrainPlan::plan_hash` of the plan drawn.
    pub plan_hash: u64,
    pub blank: usize,
    pub substituted: usize,
    /// Leaves of the plan held back by the ceiling (`PlanNode.capped`, LOD-012).
    pub capped: usize,
}

/// The work a script did, read when it ended (TEST-252): what the loop's own counters hold, none of it timing. `field_builds` is the
/// difference of the world's counter over the run, the rig's start-up included.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunSummary {
    pub field_builds: u64,
    pub worker: planet_frame::pipeline::WorkerCounts,
    pub stream: planet_streaming::StreamStats,
    /// One entry per request of the script, in order.
    pub settled: Vec<SettledPose>,
}

/// The injected clock's step per loop iteration of a lockstep run, milliseconds (a 60 Hz frame).
const LOCKSTEP_STEP_MS: u64 = 17;

/// A script that did not settle within this long is an error, not a hang.
const SETTLE_LIMIT_S: u64 = 300;

/// The renderer as the managed loop's sink: it writes a tile into the slot the manager chose and decides nothing.
pub(crate) struct RendererSink<'a> {
    pub(crate) ctx: &'a GpuContext,
    pub(crate) renderer: &'a mut TerrainRenderer,
}

impl TileSink for RendererSink<'_> {
    fn upload_at(&mut self, tile: &CompactTile, slot: SlotRef) -> Result<(), String> {
        self.renderer.upload_tile_at(self.ctx, tile, slot).map_err(|e| e.to_string())
    }

    fn upload_batch(&mut self, tiles: &[(&CompactTile, SlotRef)]) -> Result<UploadStats, String> {
        let before = self.renderer.upload_counters();
        self.renderer.upload_tiles_at(self.ctx, tiles).map_err(|e| format!("placing a batch of {} tiles: {e}", tiles.len()))?;
        let after = self.renderer.upload_counters();
        Ok(UploadStats { calls: after.write_calls - before.write_calls, staging_bytes: after.staging_bytes - before.staging_bytes })
    }

    fn forget(&mut self, tile: planet_core::TileId) {
        self.renderer.forget(tile);
    }
}

/// The parts of the pipelined loop on the real renderer: the renderer, the managed loop (plan worker, residency manager over a
/// streamer, prefetch), the frames in flight and the pool configuration. Built once per script or perf case; `run_script` and
/// the streaming perf scenes (`streamperf.rs`) drive it.
pub(crate) struct Rig {
    pub renderer: TerrainRenderer,
    pub managed: ManagedLoop,
    pub fi: FramesInFlight,
    pub pool: planet_streaming::PoolConfig,
    /// The start-up load of the roots (the tiles of the render floor, STRM-001): how many and how long it waited for them (a reading,
    /// STRM-022: the cold start of a run without a pre-fill is the one without the pack's tiles).
    pub roots: (usize, std::time::Duration),
    /// The horizon bakes' pool: the idle class of the terrain share (`WorldTerrain::enable_viewer_horizon_on`).
    pub horizon_pool: Arc<dyn Spawner>,
    /// The terrain share (tile, plan and horizon jobs): the reserve test reads its peak of busy threads (BUDG-012).
    pub terrain: planet_streaming::jobs::Share,
    /// The job system the tile and plan workers run on (BUDG-004); last, so it is dropped after the streamer and the plan worker that feed it.
    pub _system: Arc<planet_streaming::jobs::JobSystem>,
}

/// The tile workers and the ceiling of the terrain share for `workers` tile threads wanted, `horizon` idle bake threads and a cap of `cap` busy threads (BUDG-003): the plan
/// worker takes one thread of the cap, the tile workers the rest, and the ceiling is the cap (or the sum of the threads when that is less, a small machine).
pub(crate) fn terrain_sizes(workers: usize, horizon: usize, cap: usize) -> (usize, usize) {
    let tile = workers.min(cap.saturating_sub(1)).max(1);
    (tile, cap.min(tile + 1 + horizon))
}

/// The most tiles the viewer keeps resident (VIEW-070). The residency set R of the ten standard views is at most 10 % of the mid tier's 183,555 slots
/// (20,517, STRM-006), so the cap leaves R with its ancestors and the prefetch inside it.
pub const VIEWER_RESIDENT_CAP: usize = 24_000;

/// The streamer's capacity in slots (VIEW-070): the renderer's pool, or the cap when that is smaller. The streamer evicts only to make room
/// (STRM-007), so a pool of 200,000 slots lets a long flight keep every tile it ever loaded; the cap makes it evict the farthest and least recently used.
pub(crate) fn resident_capacity(pool_slots: usize, cap: Option<usize>) -> usize {
    cap.map_or(pool_slots, |c| c.min(pool_slots))
}

/// What the residency did over a run, for the viewer's closing line (VIEW-070): the most tiles resident in a frame and the tiles evicted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ResidencyLog {
    pub max_resident: usize,
    pub evicted: u64,
}

impl ResidencyLog {
    /// One frame's counts.
    pub fn note(&mut self, resident: usize, evicted: u64) {
        self.max_resident = self.max_resident.max(resident);
        self.evicted += evicted;
    }

    /// The line the window prints when it closes, naming the cap the run had.
    pub fn line(&self, cap: usize) -> String {
        format!("planet editor: resident tiles at most {}, evicted {} (cap {cap})", self.max_resident, self.evicted)
    }
}

impl Rig {
    /// A rig for requests like `first`: one tile size (cells) and one finest level, the pools sized for the first request; `ground` the
    /// pack of `--ground-pack` (REND-091) for a run that draws the lit plan, none for the unlit debug paths.
    pub(crate) fn new(
        ctx: &GpuContext,
        world: &Arc<WorldTerrain>,
        first: &TerrainRequest,
        gen: planet_streaming::GenWorkers,
        ground: Option<&planet_render::groundpack::GroundPack>,
    ) -> Result<Rig, String> {
        Rig::new_with_progress(ctx, world, first, gen, None, ground, &mut |_, _| {})
    }

    /// [`Rig::new`] reporting the start-up load of the roots: `progress(done, total)` as in
    /// `Streamer::load_roots_blocking_with` (the window shows it in its title).
    pub(crate) fn new_with_progress(
        ctx: &GpuContext,
        world: &Arc<WorldTerrain>,
        first: &TerrainRequest,
        gen: planet_streaming::GenWorkers,
        resident_cap: Option<usize>,
        ground: Option<&planet_render::groundpack::GroundPack>,
        progress: &mut dyn FnMut(usize, usize),
    ) -> Result<Rig, String> {
        Rig::new_with_clock(ctx, world, first, gen, resident_cap, ground, progress, None)
    }

    /// [`Rig::new_with_progress`] with the clock of the streamer and the prefetch injected (CON-04): `None` is the system clock; a
    /// lockstep run passes a clock it advances by hand, so the prefetch's predicted positions are a function of the script (TEST-252).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new_with_clock(
        ctx: &GpuContext,
        world: &Arc<WorldTerrain>,
        first: &TerrainRequest,
        gen: planet_streaming::GenWorkers,
        resident_cap: Option<usize>,
        ground: Option<&planet_render::groundpack::GroundPack>,
        progress: &mut dyn FnMut(usize, usize),
        clock: Option<Arc<dyn planet_streaming::Clock>>,
    ) -> Result<Rig, String> {
        crate::stall::phase_mark("rig start");
        let mut renderer =
            TerrainRenderer::with_frames_in_flight_and_ground(ctx, first.size, first.lod.cells, u64::from(MAX_FRAMES_IN_FLIGHT), ground);
        // REND-013: the pools' first block, the ring and every pipeline's first draw happen here, before frame 0 (frame 0 stays
        // a measured frame, ADR 0032).
        renderer.warm_up(ctx);
        crate::stall::phase_mark("renderer warm-up");
        // One job system for the rig (BUDG-004): the tile workers below normal priority (ADR 0046) and the plan worker, a frame-critical thread at normal priority,
        // on the one share `terrain`, whose ceiling holds both.
        // The terrain share holds at most the machine's terrain share of busy threads (BUDG-003, ADR 0092): the tile workers, the plan worker and the horizon bakes together.
        // The tile pool shrinks to what is left beside the plan worker (and the streamer's limit with it, STRM-020); the bakes are half the share (STRM-064). An explicit
        // size (`--gen-workers`, `--gen-reserve`) overrides the share, uncapped (STRM-020): its threads, the plan worker and the bakes.
        let share = planet_streaming::shares::Shares::machine().terrain;
        let horizon = crate::horizonworld::horizon_workers(share);
        let cap = if gen.from_share { share } else { gen.workers + 1 + horizon };
        let (tile_workers, ceiling) = terrain_sizes(gen.workers, horizon, cap);
        let gen = planet_streaming::GenWorkers { workers: tile_workers, ..gen };
        // The horizon bakes (STRM-060, STRM-064) are the idle class of the same share: `horizon` more threads that run idle jobs only, so a bake never holds a worker a visible job needs and the tile jobs keep their `gen.workers` threads.
        let system = Arc::new(JobSystem::with_dedicated_workers(gen.workers, gen.priority, 1, Priority::Normal, horizon));
        let terrain = system.share_with_idle("terrain", ceiling, horizon);
        let horizon_pool: Arc<dyn Spawner> = Arc::new(terrain.clone());
        let terrain_share = terrain.clone();
        world.set_job_par(Arc::new(terrain.par()));
        let plan_pool: Arc<dyn Spawner> = Arc::new(terrain.classed(Class::FrameCritical));
        let plan_par = Arc::new(terrain.par());
        let tile_pool: Arc<dyn Spawner> = Arc::new(terrain);
        let pipe = PlanPipeline::new(PlanWorker::with_par(plan_pool, Arc::new(WorldPlanner(Arc::clone(world))), plan_par));
        // The streamer counts its slots in the renderer's pools: what it places, the renderer can hold.
        let pool = *renderer.pool_config();
        let clock: Arc<dyn planet_streaming::Clock> = clock.unwrap_or_else(|| Arc::new(SystemClock::new()));
        let mut streamer = Streamer::new(
            Arc::new(MeshSource { world: Arc::clone(world), max_level: first.lod.max_level, cells: first.lod.cells }),
            // The tile threads and the jobs running at once are one number (STRM-020).
            tile_pool,
            Arc::clone(&clock),
            gen.apply(StreamConfig {
                capacity: resident_capacity(pool.main_slots() as usize, resident_cap),
                retire_frames: u64::from(MAX_FRAMES_IN_FLIGHT),
                retry_after_ms: 1000,
                floor: first.lod.floor_level(),
                record_dispatches: false,
                record_changes: true,
                ..Default::default()
            }),
        );
        // The one wait of the loop (CON-22): the roots (the tiles of the render floor, 384 at floor 3) exist before the first frame,
        // so there is always something to draw; a load step of the body, not a steady frame (STRM-001).
        let roots_started = Instant::now();
        streamer.load_roots_blocking_with(progress)?;
        crate::stall::phase_mark("root tiles");
        let roots = (streamer.stats().resident, roots_started.elapsed());
        // Prefetch along the camera's translation (STRM-018, ADR 0031): the same clock as the streamer's.
        let managed = ManagedLoop::new(pipe, ResidencyManager::new(streamer)).with_prefetch(
            planet_frame::prefetch::PrefetchConfig::default(),
            first.lod.radius_m,
            clock,
        );
        let mut managed = managed;
        // The roots go to the GPU here too (STRM-001, ADR 0064): the start-up load is a step of the body, so frame 0 is a steady frame and
        // carries no root upload (a measured frame stays under the cap of STRM-006 and the CON-21 limits).
        managed.upload_roots(&mut RendererSink { ctx, renderer: &mut renderer })?;
        Ok(Rig {
            renderer,
            managed,
            fi: FramesInFlight::new(MAX_FRAMES_IN_FLIGHT),
            pool,
            roots,
            horizon_pool,
            terrain: terrain_share,
            _system: system,
        })
    }
}

/// Drive `requests` in order: each camera is held until the frame drawn is the synchronous frame (every node of the plan made for
/// it resident). Returns the last frame's image and the log of the frames drawn.
///
/// The residency manager drives the requests: the plan worker computes the draw set D and, after it, the residency set R from the
/// camera position only; the manager requests D first, then the rest of R, within the slots of the renderer's pools, and the
/// loop executes its placement with `upload_at` (STRM-005, STRM-006, STRM-007).
///
/// With `lockstep` every iteration ends by waiting until the plan worker is idle and no generation job is running, so what
/// arrives before the next iteration is everything the last one asked for: the sequence of frames and the tiles each uploads are
/// then a function of the script, not of thread timing (a test mode; the loop otherwise never waits).
pub fn run_script(
    ctx: &GpuContext,
    world: &Arc<WorldTerrain>,
    requests: &[TerrainRequest],
    gen: planet_streaming::GenWorkers,
    lockstep: bool,
    out: &mut dyn Write,
) -> Result<(RgbaFrame, Vec<FrameLog>, RunSummary), String> {
    let first = requests.first().ok_or("an empty script")?;
    // One tile size and one finest level per script: the pools are sized for the first request's cells, and the streamer does not
    // re-fetch resident tiles when the cap changes, so a script that changes it is refused.
    if let Some(r) = requests.iter().find(|r| r.lod.cells != first.lod.cells || r.lod.max_level != first.lod.max_level) {
        return Err(format!(
            "every request of a script must use the first one's cells ({}) and finest level ({}), got cells {} and level {}",
            first.lod.cells, first.lod.max_level, r.lod.cells, r.lod.max_level
        ));
    }
    // The streamer's roots are the tiles of the first request's render floor and are never evicted: another floor is refused.
    if let Some(r) = requests.iter().find(|r| r.lod.floor_level() != first.lod.floor_level()) {
        return Err(format!(
            "every request of a script must use the first one's render floor ({}), got {}",
            first.lod.floor_level(),
            r.lod.floor_level()
        ));
    }
    // The job system stays bound for the whole run: dropping it ends the workers.
    let builds_before = world.counters().field_builds;
    // A lockstep run owns its clock: the loop advances it one frame step per iteration, so the prefetch (which reads the camera's
    // speed on the clock) predicts the same positions on every run (CON-04, TEST-252).
    let fake = lockstep.then(|| Arc::new(planet_streaming::FakeClock::default()));
    let clock = fake.clone().map(|c| c as Arc<dyn planet_streaming::Clock>);
    let mut host = framestep::Bare { ctx, rig: Rig::new_with_clock(ctx, world, first, gen, None, None, &mut |_, _| {}, clock)? };
    let mut log: Vec<FrameLog> = Vec::new();
    let mut settled_poses: Vec<SettledPose> = Vec::new();
    let mut last_drawn: Option<TerrainPlan> = None;
    let mut iteration = 0u64;
    // Worker time of plans delivered since the last frame drawn (a delivery on an iteration that draws nothing is not lost).
    let mut plan_ms_carry = 0.0f64;
    let mut first_cover = 0usize;
    for (n, req) in requests.iter().enumerate() {
        let started = Instant::now();
        loop {
            iteration += 1;
            if let Some(c) = &fake {
                c.advance(LOCKSTEP_STEP_MS);
            }
            let wall = Instant::now();
            // The window's frame step (VIEW-038): the manager requests, evicts and collects; the renderer receives what became
            // resident in the slot chosen for it. The plan for this camera is asked for, never waited for; the frame draws what it
            // can. A frame is drawn when its plan differs from the last one drawn (a real loop draws every frame; a harness on a
            // software adapter has no use for identical ones).
            let out = framestep::step(
                &mut host,
                framestep::Request::Fixed(req),
                framestep::Refusal::Strict,
                Some(iteration),
                |_, frame: &ManagedFrame, _| {
                    plan_ms_carry += frame.pipeline.delivered.map_or(0.0, |d| d.1);
                    if n == 0 && log.is_empty() {
                        first_cover = frame.pipeline.draw.plan.nodes.len();
                    }
                    Ok(if last_drawn.as_ref() == Some(&frame.pipeline.draw.plan) { framestep::Flow::Skip } else { framestep::Flow::Draw })
                },
                framestep::unlit,
                framestep::queue,
            )?;
            let (frame, fi, managed) = (&out.frame, &host.rig.fi, &host.rig.managed);
            let draw = &frame.pipeline.draw;
            let settled = draw.kind == DrawKind::Exact;
            if let Some(timing) = out.timing {
                log.push(FrameLog {
                    iteration,
                    kind: draw.kind,
                    nodes: draw.plan.nodes.len(),
                    capped: draw.plan.nodes.iter().filter(|n| n.capped).count(),
                    substituted: draw.substituted,
                    columns: FrameColumns {
                        plan_ms: std::mem::take(&mut plan_ms_carry),
                        scheduler_ms: frame.scheduler_ms,
                        upload_ms: frame.upload_ms,
                        record_ms: timing.cpu_ms,
                        gpu_ms: None,
                        wall_ms: wall.elapsed().as_secs_f64() * 1000.0,
                    },
                    counts: frame.counts,
                    in_flight: fi.in_flight(),
                    base_seq: frame.pipeline.base_seq,
                });
                last_drawn = Some(draw.plan.clone());
            }
            if settled {
                settled_poses.push(SettledPose {
                    kind: draw.kind,
                    plan_hash: draw.plan.plan_hash(),
                    blank: draw.blank,
                    substituted: draw.substituted,
                    capped: draw.plan.nodes.iter().filter(|n| n.capped).count(),
                });
                break;
            }
            if started.elapsed().as_secs() > SETTLE_LIMIT_S {
                let wanted_missing = frame.pipeline.wanted.iter().filter(|(t, _)| !managed.resident().contains_key(t)).count();
                return Err(format!(
                    "view {n} did not settle within {SETTLE_LIMIT_S} s (last frame: {:?}, plan for this request {}, {} nodes, {} blank, {} substituted, {} of {} wanted tiles not resident; {:?}, {} frames in flight)",
                    draw.kind,
                    frame.pipeline.plan_matches_request,
                    draw.plan.nodes.len(),
                    draw.blank,
                    draw.substituted,
                    wanted_missing,
                    frame.pipeline.wanted.len(),
                    managed.manager().streamer().stats(),
                    fi.in_flight()
                ));
            }
            if lockstep {
                // Everything this iteration asked for arrives before the next one looks (bounded like the settle itself).
                while managed.pipeline().worker().busy() || managed.manager().streamer().unfinished_jobs() > 0 {
                    if started.elapsed().as_secs() > SETTLE_LIMIT_S {
                        return Err(format!("view {n}: the plan worker or the generation did not go idle within {SETTLE_LIMIT_S} s"));
                    }
                    std::thread::sleep(std::time::Duration::from_millis(1));
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    }
    if lockstep {
        // The last view settled with work still running (the residency pass, prefetch, tile jobs): let it finish and collect it, so the
        // counters below are a function of the script (TEST-252). Nothing is drawn for it.
        let started = Instant::now();
        let managed = &host.rig.managed;
        while managed.pipeline().worker().busy() || managed.manager().streamer().unfinished_jobs() > 0 {
            if started.elapsed().as_secs() > SETTLE_LIMIT_S {
                return Err(format!("the plan worker or the generation did not go idle within {SETTLE_LIMIT_S} s after the last view"));
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        if let Some(last) = requests.last() {
            let rig = &mut host.rig;
            rig.managed.begin_frame_strict(last, &mut RendererSink { ctx, renderer: &mut rig.renderer })?;
        }
    }
    let Rig { renderer, managed, fi, pool, _system, .. } = host.rig;
    // The settled frame is the last one submitted; reading the colour target waits for it.
    let image = renderer.read_color(ctx);
    let count = |k: DrawKind| log.iter().filter(|f| f.kind == k).count();
    let stats = managed.manager().streamer().stats();
    writeln!(
        out,
        "pipelined: {} frames drawn in {iteration} iterations (cover {}, stale {}, exact {}), first frame {first_cover} nodes, peak {} of {} in flight, {} waits for the GPU; plans {:?}; slots {} resident of {} (dispatched {}, completed {}, cancelled {}, evicted {}, blocked {})",
        log.len(),
        count(DrawKind::Cover),
        count(DrawKind::Stale),
        count(DrawKind::Exact),
        fi.peak(),
        fi.max(),
        fi.waits(),
        managed.pipeline().worker().counts(),
        stats.resident,
        pool.main_slots(),
        stats.dispatched,
        stats.completed,
        stats.cancelled,
        stats.evicted,
        stats.blocked,
    )
    .map_err(err)?;
    let summary = RunSummary {
        field_builds: world.counters().field_builds.saturating_sub(builds_before),
        worker: managed.pipeline().worker().counts(),
        stream: stats,
        settled: settled_poses,
    };
    Ok((image, log, summary))
}

/// The per-frame log as text: one line per frame drawn, the time columns of TEST-012, then the scheduler's counts.
pub fn log_text(log: &[FrameLog]) -> String {
    let mut s = format!(
        "# iteration kind nodes substituted in_flight base_seq {} {}\n",
        FrameColumns::NAMES.join(" "),
        FrameCounts::NAMES.join(" ")
    );
    for f in log {
        let base = f.base_seq.map_or("-".to_string(), |b| b.to_string());
        let kind = match f.kind {
            DrawKind::Exact => "exact",
            DrawKind::Stale => "stale",
            DrawKind::Cover => "cover",
        };
        let v = f.columns.values();
        let counts: Vec<String> = f.counts.values().iter().map(u64::to_string).collect();
        s.push_str(&format!(
            "{} {kind} {} {} {} {base} {:.3} {:.3} {:.3} {:.3} {} {:.3} {}\n",
            f.iteration,
            f.nodes,
            f.substituted,
            f.in_flight,
            v[0],
            v[1],
            v[2],
            v[3],
            if v[4].is_nan() { "-".to_string() } else { format!("{:.3}", v[4]) },
            v[5],
            counts.join(" ")
        ));
    }
    s
}

#[cfg(test)]
mod size_tests {
    use super::{resident_capacity, terrain_sizes, ResidencyLog, VIEWER_RESIDENT_CAP};

    // spec: VIEW-070
    #[test]
    fn the_closing_line_names_the_most_resident_tiles_the_evictions_and_the_cap() {
        let mut log = ResidencyLog::default();
        log.note(9_000, 0);
        log.note(24_000, 35);
        log.note(23_500, 120);
        assert_eq!(log.line(24_000), "planet editor: resident tiles at most 24000, evicted 155 (cap 24000)");
        assert_eq!(ResidencyLog::default().line(1), "planet editor: resident tiles at most 0, evicted 0 (cap 1)");
    }

    // spec: VIEW-070
    #[test]
    fn the_capacity_is_the_pool_or_the_cap_when_that_is_smaller() {
        assert_eq!(resident_capacity(205_170, None), 205_170);
        assert_eq!(resident_capacity(205_170, Some(VIEWER_RESIDENT_CAP)), VIEWER_RESIDENT_CAP);
        assert_eq!(resident_capacity(13_678, Some(VIEWER_RESIDENT_CAP)), 13_678);
        // R of the standard views (the smoke floor of the pool slots, a tenth of the mid tier before MESH_VERSION 12) fits the cap.
        const { assert!(VIEWER_RESIDENT_CAP >= 20_517) };
    }

    // spec: BUDG-003
    #[test]
    fn the_terrain_share_never_holds_more_than_the_cap_and_a_small_machine_is_not_capped() {
        // A cap of 12 (a large machine's share would be at most 10; a model value): 15 tile threads wanted and 7 bakes: 11 tile workers, the plan worker and the ceiling 12.
        assert_eq!(terrain_sizes(15, 7, 12), (11, 12));
        // A 4-core CI machine: 1 tile worker, 1 bake: the sum of threads, below the cap.
        assert_eq!(terrain_sizes(1, 1, 12), (1, 3));
        assert_eq!(terrain_sizes(10, 5, 12), (10, 12));
        assert_eq!(terrain_sizes(11, 0, 12), (11, 12));
        // Never below one tile worker, whatever the cap.
        assert_eq!(terrain_sizes(8, 2, 1), (1, 1));
        assert_eq!(terrain_sizes(8, 2, 0), (1, 0));
    }

    // spec: GEN-230, GEN-238, TEST-249, STRM-020, STRM-022, STRM-034, CON-29
    #[test]
    fn shared_field_builds_zero_on_unchanged_plans_residency_and_tile_loads_and_one_per_edit() {
        use super::{PlanField, WorldPlanner};
        use crate::skeleton::MeshSource;
        use crate::worldfield::{default_world, WorldTerrain};
        use planet_core::cube::{FaceMapping, TangentWarp};
        use planet_core::{Face, PlanetFixed, TileId, Vec3, EARTH_RADIUS_M as R};
        use planet_frame::camera::Camera;
        use planet_frame::{LodParams, SelectionCache, TerrainRequest, TerrainView};
        use planet_generators::bake::tile::{TileGrid, TileId as PassTile, TileResult, TileStats};
        use planet_generators::erosion_layer::{ErosionLayer, LayerSource, LayerTile};
        use planet_generators::height_fields::ErosionSwitch;
        use planet_generators::water_halo::WaterHalo;
        use planet_streaming::{CancelToken, TileSource};
        use planet_world_def::stamp::{Stamp, StampKind};
        use planet_world_def::{BodyId, ItemSpec};
        use std::sync::Arc;

        struct ZeroLayer {
            grid: TileGrid,
            tile: Arc<LayerTile>,
        }
        impl LayerSource for ZeroLayer {
            fn grid(&self) -> &TileGrid {
                &self.grid
            }
            fn tile(&self, _face: Face, _ti: u32, _tj: u32) -> Result<Option<Arc<LayerTile>>, String> {
                Ok(Some(Arc::clone(&self.tile)))
            }
            fn global_range(&self) -> (f64, f64) {
                (0.0, 0.0)
            }
            fn id(&self) -> u64 {
                0xE230_F1ED_0001
            }
        }

        let grid = TileGrid { cells: 98_304, tile: 64, halo: 8, radius_m: R };
        let t = grid.tile;
        let result = Arc::new(TileResult {
            id: PassTile { face: Face(0), ti: 0, tj: 0 },
            core: vec![0.0f32; t * t],
            deposited: Vec::new(),
            fill: Vec::new(),
            heights: Vec::new(),
            stats: TileStats {
                land_cells: 0,
                thermal_passes: 0,
                thermal_moving_at_cap: 0,
                eroded_m3: 0.0,
                deposited_m3: 0.0,
                exported_m3: 0.0,
                clamped_cells: 0,
            },
        });
        let layer = Arc::new(
            ErosionLayer::new(Arc::new(ZeroLayer { grid, tile: Arc::new(LayerTile::new(result, t).expect("tile")) })).expect("layer"),
        );
        let sw = ErosionSwitch {
            relief: None,
            layer,
            sea_level_m: 0.0,
            channels: None,
            halo: Arc::new(WaterHalo::sea_only()),
            plain_read: false,
        };

        let world = Arc::new(WorldTerrain::open(default_world(14, R), 32).expect("open world").with_erosion_switch(sw));
        assert_eq!(world.counters().field_builds, 0, "no field built before first request");

        let f0 = world.field().expect("initial field");
        assert_eq!(world.counters().field_builds, 1, "first field() builds exactly once");
        let f0_again = world.field().expect("cached field");
        assert!(Arc::ptr_eq(&f0, &f0_again), "unchanged field() returns the same Arc");
        assert_eq!(world.counters().field_builds, 1, "unchanged field() builds zero times");

        let planner = WorldPlanner(Arc::clone(&world));
        let mesh = MeshSource { world: Arc::clone(&world), max_level: 16, cells: 32 };
        let dir = Vec3::from_lat_lon(0.2, 0.3);
        let cam = Camera::at_surface_point(PlanetFixed(dir * (R + 25_000.0)), Vec3::new(0.0, 1.0, 0.0), 0.4, 1.0, 16.0 / 9.0, 1.0);
        let lod = LodParams {
            cells: 32,
            max_level: 16,
            viewport_h_px: 360.0,
            tau_px: 4.0,
            max_height_m: LodParams::earth_1080p().max_height_m.max(f0.max_abs_height_m() + 200.0),
            ..LodParams::earth_1080p()
        };
        let req = TerrainRequest {
            camera: cam,
            size: (640, 360),
            view: TerrainView::Level,
            lod,
            face_mapping: TangentWarp.id().to_string(),
            seed: 14,
        };
        let tiles = [
            TileId::new(Face(0), 3, 1, 1).expect("t0"),
            TileId::new(Face(1), 4, 2, 3).expect("t1"),
            TileId::new(Face(2), 5, 4, 5).expect("t2"),
        ];
        let exercise = |cache: &mut SelectionCache| {
            let _ = planner.plan(&req, cache, &1usize).expect("plan");
            let _ = planner.residency(&req, cache).expect("residency");
            for tile in tiles {
                let _ = mesh.load(tile).expect("load");
                let _ = mesh.load_staged(tile, &CancelToken::never()).expect("load_staged");
            }
        };

        let mut cache = SelectionCache::default();
        exercise(&mut cache);
        exercise(&mut cache);
        assert_eq!(world.counters().field_builds, 1, "unchanged plans, residency, and tile loads build zero times");
        assert!(Arc::ptr_eq(&f0, &world.field().expect("still f0")));

        // Stamp item edit: rebuilds exactly once, then zero times on unchanged calls.
        let mut with_stamp = (*world.definition()).clone();
        let stamp =
            ItemSpec { id: 1, layer: "stamps".into(), priority: 0, dir, content_hash: 0, reach_m: 1_500.0, max_delta_m: 80.0, stamp: None }
                .with_stamp(Stamp::new(StampKind::Hill, [50.0, 0.0, 0.0]));
        with_stamp.put_item_spec(BodyId::PLANET, stamp).expect("put stamp");
        world.set_definition(Arc::new(with_stamp)).expect("set definition with stamp");
        let f1 = world.field().expect("field after stamp");
        assert_eq!(world.counters().field_builds, 2, "stamp edit rebuilds exactly once");
        assert!(!Arc::ptr_eq(&f0, &f1), "stamp edit produces a new Arc");
        exercise(&mut cache);
        assert_eq!(world.counters().field_builds, 2, "unchanged calls after stamp edit build zero times");
        assert!(Arc::ptr_eq(&f1, &world.field().expect("still f1")));

        // Relief table edit: rebuilds exactly once, then zero times on unchanged calls.
        let mut with_relief = (*world.definition()).clone();
        let mut relief = with_relief.relief(BodyId::PLANET).expect("earth relief").clone();
        relief.recipes[0].amplitude_m *= 1.5;
        with_relief.set_relief(BodyId::PLANET, relief);
        world.set_definition(Arc::new(with_relief)).expect("set definition with relief");
        let f2 = world.field().expect("field after relief edit");
        assert_eq!(world.counters().field_builds, 3, "relief edit rebuilds exactly once");
        assert!(!Arc::ptr_eq(&f1, &f2), "relief edit produces a new Arc");
        exercise(&mut cache);
        assert_eq!(world.counters().field_builds, 3, "unchanged calls after relief edit build zero times");
        assert!(Arc::ptr_eq(&f2, &world.field().expect("still f2")));
    }
}
