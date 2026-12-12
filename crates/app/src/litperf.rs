//! The M5 lit perf scenes (TEST-025, M5 item 8): the lit path (atmosphere, water, exposure, tone map) at 1440p with a GPU timestamp for
//! every pass, over the views of the viewer (`planet_frame::litscenes`: ground 1 m, aerial 20 km, the coast at 2 km and 3 m, orbit) and
//! the two coastal flights, with `water.shore_filter` at the look default (0) and 1 for inspection.
//!
//! The scenes follow `skeleton::perf_terrain`: the readiness gate, the warm-up to the clock floor (ADR 0034, ADR 0036), runs of waited
//! timed frames, the noise rule with one retry, the session validity of `planet_perf::validity`, the baseline comparison. What is new
//! is the lit setup shared with the streaming scenes' `--lit` variant (`LitSetup`: the look, the sea, the water plan per frame, the
//! warm-up of the lit path before the first measured frame, REND-017) and the per-pass rows (`planet_perf::lit`).

use crate::worldfield::WorldTerrain;
use crate::{err, Options};
use planet_core::cube::{FaceMapping, TangentWarp};
use planet_frame::litscenes::{lit_views, shore_flight_views, LitView, ViewKind};
use planet_frame::look::file::LookParams;
use planet_frame::viewer::{lit_warm_plan, viewer_lit_plan};
use planet_frame::water::{empty_water_plan, plan_water, WaterRequest, WaterTileCache, WaterView};
use planet_frame::{Camera, LodParams, SelectionCache, TerrainPlan, TerrainRequest, TerrainView};
use planet_perf::lit::{metrics_of, LitFrame};
use planet_perf::{summarize, Protocol, RunReport};
use planet_render::{GpuContext, TerrainRenderer};
use std::io::Write;
use std::sync::Arc;
use std::time::Instant;

/// `" [run +12.3 s]"` in a smoke run (the seconds since the run started), `""` otherwise: a run that stops on a CI timeout shows how far it got and how long each view took.
fn run_stamp(smoke: bool) -> String {
    if smoke {
        crate::stall::run_stamp()
    } else {
        String::new()
    }
}

/// Whether `--scene NAME` names a lit perf scene.
pub fn is_lit_scene(name: &str) -> bool {
    name == "lit" || crate::riverperf::is_river_scene(name)
}

/// Waves move with the clock: a flight's frame k is drawn at `WATER_T0 + k / 60` s.
pub(crate) const WATER_T0: f64 = 100.0;

/// What the lit frames of a run share: the look, the sea of the world, the liquids and the water plan cache.
pub(crate) struct LitSetup {
    pub look: LookParams,
    liquids: planet_world_def::LiquidTable,
    pub level_m: f64,
    lod: LodParams,
    radius_m: f64,
    cache: WaterTileCache,
    pub has_water: bool,
    /// The strength of the ground detail of every lit plan (`PLANET_GROUND_DETAIL`, 0 to 1, default 0: the scenes the baselines were measured with).
    ground_detail: f64,
    /// The `ground` table of an explicit `--look` file (curves, coefficients, patch, detail strength), applied to every lit plan; none without one, so the
    /// scenes the baselines were measured with are unchanged.
    ground_file: Option<planet_frame::look::file::GroundLook>,
    /// What the river plans of a run cost and carried (worlds with a river source only; nothing is counted without one).
    pub(crate) river: RiverCounters,
    /// The river coverage cache of the run (REND-064), made on the first plan of a world with a river source; its background builds run on `river_share` (a scene's own job system) or, without one, in the call.
    pub(crate) river_cov: Option<crate::rivers::RiverCoverage>,
    pub(crate) river_share: Option<(Arc<planet_streaming::jobs::JobSystem>, planet_streaming::jobs::Share)>,
    /// The fine-channel atlas of a world opened with `--channels on` (STRM-090): made on the first plan, timed on every plan; none without channels.
    pub(crate) atlas: Option<crate::atlasplan::RunAtlas>,
    /// The slots a plan builds at most, when not the renderer's (the stills build a pose's slots at once).
    pub(crate) atlas_builds_per_frame: Option<usize>,
    /// What the last plan's atlas did.
    pub(crate) last_atlas: Option<crate::atlasplan::AtlasFrame>,
    /// The surface material part's rules per tile (REND-080): a plan carries the part when the look turns the function on or its view is one of the two.
    pub(crate) material: crate::matplan::MaterialRules,
}

/// The river plans of a run (REND-062): the CPU time of each, the nodes they carried and dropped, the reader's cache.
#[derive(Clone, Debug, Default)]
pub(crate) struct RiverCounters {
    pub plans: u64,
    pub plan_ns_total: u64,
    pub plan_ns_max: u64,
    pub nodes_max: usize,
    pub dropped_max: u32,
    /// The nodes whose coverage was not built yet, at the worst frame and summed, and the cache's bytes at the most.
    pub not_ready_max: u32,
    pub not_ready_total: u64,
    pub cache_bytes_max: usize,
    pub reader_peak_bytes: usize,
    /// The finest and coarsest level of the terrain plans' nodes, and the nodes of the finest level (a river is seen only by nodes whose samples are narrower than it).
    pub level_max: u8,
    pub level_min: u8,
    pub finest_nodes_max: usize,
}

/// `lit` with the ground look of the file named by `--look` (VIEW-060's `File` choice at the natural strength): its curves, octave coefficients, patch and detail
/// strength; unchanged when the run named no look file.
pub(crate) fn with_ground_file(
    lit: planet_frame::look::LitPlan,
    ground: Option<&planet_frame::look::file::GroundLook>,
) -> planet_frame::look::LitPlan {
    use planet_frame::look::materials::{GroundDetailMode, LookChoice};
    match ground {
        Some(g) => lit.with_ground_look(LookChoice::File, GroundDetailMode::Natural, g),
        None => lit,
    }
}

impl LitSetup {
    pub(crate) fn new(o: &Options, world: &WorldTerrain, lod: &LodParams) -> Result<LitSetup, String> {
        let look = crate::lookload::load(o)?.params(planet_world_def::BodyId::PLANET);
        if let Err(why) = viewer_lit_plan(&look, world.radius_m(), 0.0, true, true) {
            return Err(format!("the lit scenes measure the atmosphere, which does not fit this body: {why}"));
        }
        let level_m =
            world.definition().sea(planet_world_def::BodyId::PLANET).map_err(|e| format!("the sea of the definition: {e}"))?.level_m;
        Ok(LitSetup {
            look,
            liquids: world.definition().liquids().map_err(|e| format!("the liquid table of the definition: {e}"))?,
            level_m,
            lod: lod.clone(),
            radius_m: world.radius_m(),
            cache: WaterTileCache::with_book(world.water_book()),
            has_water: world.has_water(),
            ground_detail: std::env::var("PLANET_GROUND_DETAIL").ok().and_then(|v| v.parse().ok()).unwrap_or(0.0),
            ground_file: o.look.is_some().then_some(look.ground),
            river: RiverCounters::default(),
            river_cov: None,
            river_share: None,
            atlas: None,
            atlas_builds_per_frame: None,
            last_atlas: None,
            material: crate::matplan::MaterialRules::default(),
        })
    }

    /// The log line of the run's atlas plans (`None` when the world has no channels): their number and median, p99 and largest time on the calling thread.
    pub(crate) fn atlas_time_line(&self) -> Option<String> {
        let (n, median, p99, max) = self.atlas.as_ref()?.time_summary()?;
        Some(format!("atlas plans: {n}, median {median:.3} ms, p99 {p99:.3} ms, largest {max:.3} ms on the frame thread"))
    }

    /// Plans the river coverage of `plan` and, when the coverage is built off the frame path, waits for the builds (a scene's warm-up before its measured frames: the tiles of a flight are built outside them). Returns the
    /// tiles queued by this call.
    pub(crate) fn warm_rivers(&mut self, world: &WorldTerrain, plan: &TerrainPlan) -> Result<u32, String> {
        let Some(src) = world.rivers() else { return Ok(0) };
        let share = self.river_share.clone();
        let cov = self.river_cov.get_or_insert_with(|| {
            crate::rivers::RiverCoverage::new(
                src.clone(),
                crate::rivers::COVERAGE_CACHE_BYTES,
                share.as_ref().map(|(_, s)| s.clone()),
                share.map(|(sys, _)| sys),
            )
        });
        let frame = cov.plan(plan)?;
        if !cov.wait_idle(std::time::Duration::from_secs(900)) {
            return Err("the river coverage builds did not finish within 15 minutes".into());
        }
        Ok(frame.queued)
    }

    /// The cut counters of the last water plan: horizon, height, of which the exact minimum, and nodes with no minimum (ATMO-020).
    pub(crate) fn cut_counts(&self) -> [u64; 4] {
        let c = &self.cache;
        [c.cut_horizon, c.cut_height, c.cut_exact, c.no_minimum]
    }
}

/// The log text of cut counters (summed over a flight's plans or those of one held view's).
fn cut_text(c: [u64; 4]) -> String {
    format!("cut {} horizon + {} height ({} by the exact minimum), {} kept with no minimum", c[0], c[1], c[2], c[3])
}

impl LitSetup {
    /// What the water plan cache has counted so far (the streaming scenes log each frame's share).
    pub(crate) fn water_counters(&self) -> planet_frame::water::WaterCounters {
        self.cache.counters()
    }

    /// The plan of the throwaway frames that warm the lit path, the atmosphere and (in a world with water) the water pass before the
    /// first measured frame (REND-017).
    pub(crate) fn warm_plan(&self, camera: Camera, size: (u32, u32), cells: u32) -> Result<TerrainPlan, String> {
        let lit = with_ground_file(
            viewer_lit_plan(&self.look, self.radius_m, 0.0, true, true)?
                .with_water_level(self.level_m)
                .with_ground_detail(self.ground_detail),
            self.ground_file.as_ref(),
        );
        let mut warm = lit_warm_plan(camera, size, cells, lit);
        if self.has_water {
            warm.water = Some(empty_water_plan(&self.look.water));
        }
        Ok(warm)
    }

    /// `base` as a lit frame: the look's lit plan with the atmosphere (adaptive exposure on `dt_s`; `reset` snaps it) and the water
    /// plan of the nodes that carry water at `time_s`.
    pub(crate) fn plan(
        &mut self,
        world: &WorldTerrain,
        field: &dyn planet_generators::height::HeightField,
        base: &TerrainPlan,
        time_s: f64,
        dt_s: f32,
        reset: bool,
    ) -> Result<TerrainPlan, String> {
        let lit = with_ground_file(
            viewer_lit_plan(&self.look, self.radius_m, dt_s, reset, true)?
                .with_water_level(self.level_m)
                .with_ground_detail(self.ground_detail),
            self.ground_file.as_ref(),
        );
        let mut plan = base.clone();
        plan.lit = Some(lit);
        let (look, liquids, lod) = (&self.look.water, &self.liquids, &self.lod);
        let cache = &mut self.cache;
        let water = world.with_water(|wf| {
            plan_water(
                &WaterRequest {
                    source: wf,
                    map: &TangentWarp,
                    liquids,
                    look,
                    lod,
                    time_s,
                    view: WaterView::Lit,
                    cut: Some(field),
                    lakes: world.lake_masks(),
                },
                cache,
                &plan,
            )
        })?;
        if let Some(w) = water {
            plan.water = Some(w.map_err(|e| e.to_string())?);
        }
        // The rivers of the frame (REND-062): timed, with the nodes carried and dropped and the reader's cache.
        if let Some(src) = world.rivers() {
            let share = self.river_share.clone();
            let cov = self.river_cov.get_or_insert_with(|| {
                crate::rivers::RiverCoverage::new(
                    src.clone(),
                    crate::rivers::COVERAGE_CACHE_BYTES,
                    share.as_ref().map(|(_, s)| s.clone()),
                    share.map(|(sys, _)| sys),
                )
            });
            let t = Instant::now();
            let frame = cov.plan(&plan)?;
            let ns = u64::try_from(t.elapsed().as_nanos()).unwrap_or(u64::MAX);
            let c = &mut self.river;
            c.plans += 1;
            c.plan_ns_total += ns;
            c.plan_ns_max = c.plan_ns_max.max(ns);
            let (lo, hi) = (plan.nodes.iter().map(|n| n.level).min().unwrap_or(0), plan.nodes.iter().map(|n| n.level).max().unwrap_or(0));
            c.level_min = if c.plans == 1 { lo } else { c.level_min.min(lo) };
            c.level_max = c.level_max.max(hi);
            c.finest_nodes_max = c.finest_nodes_max.max(plan.nodes.iter().filter(|n| n.level == hi).count());
            c.nodes_max = c.nodes_max.max(frame.plan.nodes.len());
            c.dropped_max = c.dropped_max.max(frame.plan.dropped);
            c.not_ready_max = c.not_ready_max.max(frame.not_ready);
            c.not_ready_total += u64::from(frame.not_ready);
            c.cache_bytes_max = c.cache_bytes_max.max(frame.cache_bytes);
            c.reader_peak_bytes = c.reader_peak_bytes.max(src.reader().bytes());
            plan.rivers = Some(frame.plan);
        }
        // The fine-channel atlas of a world with channels (STRM-090), made as the window makes it.
        if let Some(readers) = world.channel_readers() {
            if self.atlas.as_ref().is_some_and(|a| !a.serves(readers)) {
                self.atlas = None;
            }
            // The scenes build the slot images in the call (no pool): a frame they capture never depends on a pool's timing (the window builds them off its frame thread).
            let builds = self.atlas_builds_per_frame;
            let atlas = self.atlas.get_or_insert_with(|| crate::atlasplan::RunAtlas::new(readers.clone(), builds, None));
            self.last_atlas = Some(atlas.plan(&mut plan)?);
        }
        self.attach_material(world, &mut plan)?;
        Ok(plan)
    }

    /// The surface material part of `plan` for its look and view (REND-080); a caller that changes the view after [`LitSetup::plan`] calls it again.
    pub(crate) fn attach_material(&mut self, world: &WorldTerrain, plan: &mut TerrainPlan) -> Result<(), String> {
        self.material.attach(&world.definition(), planet_world_def::BodyId::PLANET, &self.look.surface_material, plan)?;
        // Spike only (S-GroundTex-6 E1 step 2): the per-tile one-material flag into the node words.
        if crate::flagbits::enabled() && plan.surface_material.is_some() {
            let field = world.field()?;
            crate::flagbits::apply(&world.definition(), field.as_ref(), plan, world.radius_m());
        }
        Ok(())
    }
}

/// What one measured view produced.
struct ViewResult {
    path: String,
    reports: Vec<RunReport>,
    /// Every frame of the final batch, for the verdict rows.
    frames: Vec<LitFrame>,
    water_draws: u64,
    warmup: Option<planet_perf::clock::WarmUpOutcome>,
    load: planet_perf::load::CaseLoad,
    noisy: Option<f64>,
    noise_lines: Vec<String>,
    kind: ViewKind,
}

/// The settings every view of a run shares.
pub(crate) struct Rig<'a> {
    pub(crate) ctx: &'a GpuContext,
    pub(crate) world: &'a WorldTerrain,
    pub(crate) field: &'a dyn planet_generators::height::HeightField,
    pub(crate) lod: &'a LodParams,
    pub(crate) size: (u32, u32),
    pub(crate) smoke: bool,
    /// Measure the CPU calibration in a smoke run too (`--calibrate`, TEST-039).
    pub(crate) calibrate: bool,
    pub(crate) frames: usize,
    pub(crate) cells: u32,
    pub(crate) radius_m: f64,
    /// The ground texture pack of `--ground-pack` (REND-091), bound by [`new_renderer`]; none binds the 1 x 1 arrays.
    pub(crate) ground: Option<&'a planet_render::groundpack::GroundPack>,
}

fn frame_of(t: &planet_render::FrameTiming) -> LitFrame {
    let mut pass_ms = [None; 8];
    for p in planet_render::GpuPass::ALL {
        pass_ms[p as usize] = t.passes.get(p);
    }
    LitFrame { total_ms: t.total_ms, cpu_ms: t.cpu_ms, pass_ms, scene_copy_ms: t.passes.scene_copy_ms, span_ms: t.passes.span_ms }
}

pub(crate) fn request(rig: &Rig<'_>, camera: Camera) -> TerrainRequest {
    TerrainRequest {
        camera,
        size: rig.size,
        view: TerrainView::Level,
        lod: rig.lod.clone(),
        face_mapping: TangentWarp.id().to_string(),
        seed: rig.field.seed(),
    }
}

/// A renderer for the run, with the pools of the tier and the lit path warmed before the first measured frame.
pub(crate) fn new_renderer(rig: &Rig<'_>, setup: &LitSetup, camera: Camera) -> Result<TerrainRenderer, String> {
    let mut r = TerrainRenderer::with_frames_in_flight_and_ground(rig.ctx, rig.size, rig.cells, 1, rig.ground);
    r.warm_up(rig.ctx);
    r.warm_up_lit(rig.ctx, &setup.warm_plan(camera, rig.size, rig.cells)?).map_err(|e| format!("warming the lit path: {e}"))?;
    Ok(r)
}

fn count_water(plan: &TerrainPlan) -> u64 {
    plan.water.as_ref().map_or(0, |w| w.nodes.len() as u64)
}

/// Bring the GPU to its loaded state with chunks of frames of `plan` (ADR 0034, ADR 0036); not in a smoke run.
fn warm_clock(
    rig: &Rig<'_>,
    r: &mut TerrainRenderer,
    plan: &TerrainPlan,
    view: &str,
    out: &mut dyn Write,
) -> Result<Option<planet_perf::clock::WarmUpOutcome>, String> {
    if rig.smoke {
        return Ok(None);
    }
    // The GPU is power-capped and its clock falls with its temperature (window 7: 54-59 C held 1,455-1,567 MHz, 66-77 C read
    // 1,282-1,380 MHz), so a view starts cool (ADR 0057).
    writeln!(out, "{}", planet_perf::cool_gpu().line(view)).map_err(err)?;
    let started = Instant::now();
    // Warm-load phase (unmeasured): chunks of at least WARMUP_MIN_CHUNK_S of frames, until the clock has read the floor
    // WARMUP_HOLD_READINGS times in a row, with the cap of ADR 0034; the light views would otherwise read the floor once and fall.
    planet_perf::clock::warm_up_held(
        planet_perf::clock::WARMUP_CAP_S,
        planet_perf::clock::WARMUP_HOLD_READINGS,
        || {
            let chunk = Instant::now();
            let mut frames = 0;
            while frames < planet_perf::clock::WARMUP_CHUNK_FRAMES || chunk.elapsed().as_secs_f64() < planet_perf::clock::WARMUP_MIN_CHUNK_S
            {
                r.render(rig.ctx, plan, true).map_err(|e| e.to_string())?;
                frames += 1;
            }
            Ok(())
        },
        || planet_perf::query_nvidia_smi().as_ref().map(planet_perf::clock::ClockPoint::from),
        || started.elapsed().as_secs_f64(),
    )
    .map(Some)
}

/// The thread count of the CPU calibration: fixed at the reference count (or the machine's threads when fewer), independent of the pool, the count the limits of
/// `planet_perf::calibration` were measured with (ADR 0065).
pub(crate) fn calibration_threads() -> usize {
    planet_perf::calibration::calibration_threads()
}

/// Measure the CPU calibration of a view's session now (not in a smoke run unless `--calibrate` asks for it): the fixed job alone and on all the threads (STRM-022).
fn calibrate_before(rig: &Rig<'_>) -> Option<planet_perf::streaming::CpuCalibration> {
    (!rig.smoke || rig.calibrate).then(|| planet_perf::streaming::calibrate_cpu(calibration_threads()))
}

/// Add the calibration of a view (before and after its measured frames) to the counts of its runs; the harness judges it (ADR 0065).
fn add_calibration(reports: &mut [RunReport], before: Option<planet_perf::streaming::CpuCalibration>) {
    let Some(before) = before else { return };
    let after = planet_perf::streaming::calibrate_cpu(calibration_threads());
    for rep in reports {
        rep.counts.extend(planet_perf::streaming::calibration_counts("before", &before));
        rep.counts.extend(planet_perf::streaming::calibration_counts("after", &after));
    }
}

fn counts_of(r: &TerrainRenderer, plan: &TerrainPlan, stats: &planet_render::TerrainStats, water_draws: u64) -> Vec<(String, u64)> {
    vec![
        ("nodes".into(), plan.nodes.len() as u64),
        ("draw_calls".into(), u64::from(stats.draw_calls)),
        ("triangles".into(), stats.triangles),
        ("water_nodes".into(), water_draws),
        ("water_draws".into(), u64::from(stats.water_draws)),
        ("resident_tiles".into(), r.resident_tiles() as u64),
        ("tile_format_compact".into(), 1),
        ("lit".into(), 1),
        ("atmosphere".into(), 1),
    ]
}

/// A held camera: planned and uploaded once, waited timed frames in runs, the noise rule with one retry (ADR 0020).
fn measure_static(
    rig: &Rig<'_>,
    r: &mut TerrainRenderer,
    setup: &mut LitSetup,
    view: &LitView,
    path: &str,
    out: &mut dyn Write,
) -> Result<ViewResult, String> {
    let camera = view.cameras[0];
    let req = request(rig, camera);
    let mut cache = SelectionCache::new();
    let plan = planet_frame::plan_terrain_cached(&req, rig.field, &mut cache).map_err(|e| e.to_string())?;
    let started = Instant::now();
    let new = crate::skeleton::upload_missing_meshes(rig.ctx, Some(rig.world), r, &plan, rig.field, rig.radius_m, rig.cells)?;
    // Seed the exposure at the view (reset), then hold it: later frames adapt by one 60 Hz step each.
    let seed = setup.plan(rig.world, rig.field, &plan, WATER_T0, 0.0, true)?;
    r.render(rig.ctx, &seed, true).map_err(|e| e.to_string())?;
    let lit = setup.plan(rig.world, rig.field, &plan, WATER_T0, 1.0 / 60.0, false)?;
    let water_draws = count_water(&lit);
    writeln!(
        out,
        "{path}: {} nodes ({new} new meshes in {:.1} s), {water_draws} with water ({}){}",
        plan.nodes.len(),
        started.elapsed().as_secs_f64(),
        cut_text(setup.cut_counts()),
        run_stamp(rig.smoke)
    )
    .map_err(err)?;
    let (warm, measured, runs) = if rig.smoke { (1usize, 3usize, 1usize) } else { (60usize, rig.frames.max(10), 3usize) };
    for _ in 0..warm {
        r.render(rig.ctx, &lit, true).map_err(|e| e.to_string())?;
    }
    let warmup = warm_clock(rig, r, &lit, path, out)?;
    let calib_before = calibrate_before(rig);
    let load_sampler = (!rig.smoke).then(|| planet_perf::load::LoadSampler::start(planet_perf::load::SAMPLE_PERIOD_S));
    let mut attempt = 0;
    let (mut reports, mut batch_frames, mut noisy, mut noise_lines);
    loop {
        reports = Vec::new();
        batch_frames = Vec::<LitFrame>::new();
        noisy = None;
        noise_lines = Vec::new();
        let mut stats_last = planet_render::TerrainStats::default();
        let mut totals_by_run: Vec<f64> = Vec::new();
        let mut atmo_by_run: Vec<f64> = Vec::new();
        let mut water_by_run: Vec<f64> = Vec::new();
        for _ in 0..runs {
            let before = planet_perf::query_nvidia_smi();
            let mut frames = Vec::with_capacity(measured);
            for _ in 0..measured {
                let (t, s) = r.render(rig.ctx, &lit, true).map_err(|e| e.to_string())?;
                frames.push(frame_of(&t));
                stats_last = s;
            }
            let totals: Vec<f64> = frames.iter().map(|f| f.total_ms).collect();
            let stats = summarize(&totals, 0).ok_or("no valid samples")?;
            let metrics = metrics_of(&frames);
            totals_by_run.push(stats.median);
            let med = |n: &str| metrics.iter().find(|(m, _)| m == n).map(|(_, s)| s.median);
            atmo_by_run.extend(med("gpu_atmosphere_ms"));
            water_by_run.extend(med("gpu_water_total_ms"));
            reports.push(RunReport {
                path_name: path.to_string(),
                vram_cap_gb: 8,
                stats,
                clocks_before: before,
                clocks_after: planet_perf::query_nvidia_smi(),
                metrics,
                counts: counts_of(r, &lit, &stats_last, water_draws),
            });
            batch_frames.extend(frames);
        }
        // The noise rule (ADR 0020, 0036 point 3, 0059): above 10 % of the median and above the absolute floor, one retry. The waited
        // frame total decides (floor 0.5 ms); the atmosphere and water medians are reported with the per-pass floor of 0.1 ms.
        let needs_retry = !rig.smoke && planet_perf::gate::noise_needs_retry(&totals_by_run);
        for (label, medians) in [("atmosphere", &atmo_by_run), ("water", &water_by_run)] {
            if let Some((rel, abs, now, floor)) = planet_perf::lit::noise_floor_report(medians) {
                noise_lines.push(format!(
                    "  {path}: {label} run-to-run noise {rel:.3} ({abs:.3} ms): above 10 %: {}; above 10 % and the 0.1 ms floor (ADR 0059): {}",
                    if now { "yes" } else { "no" },
                    if floor { "yes" } else { "no" }
                ));
            }
        }
        if needs_retry && attempt == 0 {
            writeln!(
                out,
                "{path}: run-to-run noise {:.3} above {} and {} ms: one retry",
                planet_perf::run_to_run_noise(&totals_by_run).unwrap_or(f64::NAN),
                planet_perf::gate::MAX_NOISE,
                planet_perf::gate::NOISE_FLOOR_FRAME_MS
            )
            .map_err(err)?;
            attempt += 1;
            continue;
        }
        if needs_retry {
            noisy = planet_perf::run_to_run_noise(&totals_by_run);
        }
        break;
    }
    let load = load_sampler.map_or_else(planet_perf::load::CaseLoad::not_measured, planet_perf::load::LoadSampler::stop);
    add_calibration(&mut reports, calib_before);
    Ok(ViewResult {
        path: path.to_string(),
        reports,
        frames: batch_frames,
        water_draws,
        warmup,
        load,
        noisy,
        noise_lines,
        kind: ViewKind::Static,
    })
}

/// A camera path: every camera planned, its new tiles uploaded, then one untimed and `reps` timed waited frames; one run, report only.
fn measure_flight(
    rig: &Rig<'_>,
    r: &mut TerrainRenderer,
    setup: &mut LitSetup,
    view: &LitView,
    path: &str,
    out: &mut dyn Write,
) -> Result<ViewResult, String> {
    let reps = if rig.smoke { 1 } else { 2 };
    let mut cache = SelectionCache::new();
    let mut frames: Vec<LitFrame> = Vec::new();
    let (mut water_max, mut nodes_max) = (0u64, 0usize);
    let mut cut_total = [0u64; 4];
    let mut warmup = None;
    let mut before = None;
    let mut calib_before = None;
    let mut load_sampler = None;
    let started = Instant::now();
    let mut last_stats = planet_render::TerrainStats::default();
    for (k, camera) in view.cameras.iter().enumerate() {
        let plan = planet_frame::plan_terrain_cached(&request(rig, *camera), rig.field, &mut cache).map_err(|e| e.to_string())?;
        crate::skeleton::upload_missing_meshes(rig.ctx, Some(rig.world), r, &plan, rig.field, rig.radius_m, rig.cells)?;
        let t = WATER_T0 + k as f64 / 60.0;
        let lit = setup.plan(rig.world, rig.field, &plan, t, 1.0 / 60.0, k == 0)?;
        water_max = water_max.max(count_water(&lit));
        for (acc, c) in cut_total.iter_mut().zip(setup.cut_counts()) {
            *acc += c;
        }
        nodes_max = nodes_max.max(plan.nodes.len());
        if k == 0 {
            warmup = warm_clock(rig, r, &lit, path, out)?;
            calib_before = calibrate_before(rig);
            before = planet_perf::query_nvidia_smi();
            load_sampler = (!rig.smoke).then(|| planet_perf::load::LoadSampler::start(planet_perf::load::SAMPLE_PERIOD_S));
        }
        // The first draw of a new set of tiles pays for their first use; it is not a measured frame.
        r.render(rig.ctx, &lit, false).map_err(|e| e.to_string())?;
        for _ in 0..reps {
            let (timing, s) = r.render(rig.ctx, &lit, true).map_err(|e| e.to_string())?;
            frames.push(frame_of(&timing));
            last_stats = s;
        }
    }
    let load = load_sampler.map_or_else(planet_perf::load::CaseLoad::not_measured, planet_perf::load::LoadSampler::stop);
    writeln!(
        out,
        "{path}: {} cameras x {reps} timed frames in {:.1} s, up to {nodes_max} nodes, {water_max} with water ({}){}",
        view.cameras.len(),
        started.elapsed().as_secs_f64(),
        cut_text(cut_total),
        run_stamp(rig.smoke)
    )
    .map_err(err)?;
    let totals: Vec<f64> = frames.iter().map(|f| f.total_ms).collect();
    let stats = summarize(&totals, 0).ok_or("no valid samples")?;
    let mut counts = vec![("cameras".to_string(), view.cameras.len() as u64), ("timed_frames".to_string(), frames.len() as u64)];
    counts.extend(counts_of(
        r,
        &TerrainPlan { nodes: Vec::new(), ..lit_warm_plan(view.cameras[0], rig.size, rig.cells, planet_frame::look::LitPlan::fixed(0.0)) },
        &last_stats,
        water_max,
    ));
    counts.retain(|(n, _)| n != "nodes");
    counts.push(("nodes_max".into(), nodes_max as u64));
    let report = RunReport {
        path_name: path.to_string(),
        vram_cap_gb: 8,
        stats,
        clocks_before: before,
        clocks_after: planet_perf::query_nvidia_smi(),
        metrics: metrics_of(&frames),
        counts,
    };
    let mut reports = vec![report];
    add_calibration(&mut reports, calib_before);
    Ok(ViewResult {
        path: path.to_string(),
        reports,
        frames,
        water_draws: water_max,
        warmup,
        load,
        noisy: None,
        noise_lines: Vec::new(),
        kind: ViewKind::Flight,
    })
}

/// The rows of a view on the console.
fn print_view(res: &ViewResult, gpu: &planet_perf::clock::GpuValidity, smoke: bool, out: &mut dyn Write) -> Result<(), String> {
    let totals: Vec<f64> = res.frames.iter().map(|f| f.total_ms).collect();
    let frame = summarize(&totals, 0).ok_or("no frames")?;
    let metrics = metrics_of(&res.frames);
    let gated = res.kind == ViewKind::Static;
    let state = match gpu {
        planet_perf::clock::GpuValidity::Valid(s) => format!("clock state {s}"),
        planet_perf::clock::GpuValidity::Below(_, r) => format!("GPU below the floor: {r}"),
        planet_perf::clock::GpuValidity::Invalid(r) => format!("GPU not valid: {r}"),
    };
    let state = match planet_perf::view_thermal_text(&res.reports, &res.path) {
        Some(t) if !smoke => format!("{state} ({t})"),
        _ => state,
    };
    writeln!(
        out,
        "{}: frame (waited) median {:.3} / p99 {:.3} / max {:.3} ms{}{}",
        res.path,
        frame.median,
        frame.p99,
        frame.max,
        if smoke { String::new() } else { format!(" [{state}]") },
        if gated { "" } else { " [flight: report only]" }
    )
    .map_err(err)?;
    // A smoke run is no measurement: no budget rows, only the pass rows that prove the timestamps flow.
    if !smoke {
        for row in planet_perf::lit::view_verdicts_with(
            &metrics,
            &frame,
            gpu,
            gated,
            res.water_draws,
            true,
            planet_perf::lit::water_budget_ms(&res.path),
        ) {
            writeln!(out, "{}", row.line(&res.path)).map_err(err)?;
        }
    }
    writeln!(out, "  {}: {}", res.path, planet_perf::lit::pass_rows_line(&metrics)).map_err(err)?;
    // The sums need every pass of a frame: a frame that lost one drops out of the median, so the count is shown.
    let n_of = |m: &str| metrics.iter().find(|(n, _)| n == m).map_or(0, |(_, s)| s.samples);
    writeln!(
        out,
        "  {}: frames behind the sums: atmosphere {} of {}, water {} of {}",
        res.path,
        n_of("gpu_atmosphere_ms"),
        res.frames.len(),
        n_of("gpu_water_total_ms"),
        res.frames.len()
    )
    .map_err(err)?;
    if !smoke {
        writeln!(out, "  {}: {}", res.path, res.load.line()).map_err(err)?;
        for n in res.load.notes() {
            writeln!(out, "  {}: LOAD NOTE (recorded, the session's validity is unchanged): {n}", res.path).map_err(err)?;
        }
    }
    for l in &res.noise_lines {
        writeln!(out, "{l}").map_err(err)?;
    }
    Ok(())
}

// spec: TEST-025, TEST-012, TEST-023
/// `test-render --perf --scene lit`: the lit path's GPU time by pass over the viewer's views and the coastal flights at
/// 1440p, on the reference GPU after the readiness gate; `--perf-smoke` proves the path on any adapter and is never a measurement.
pub fn perf_lit(o: &Options, ctx: &GpuContext, out: &mut dyn Write) -> Result<(), String> {
    // The ground texture pack of `--ground-pack` (REND-091), loaded once for the run's renderers.
    let gpack = crate::ground_pack(o)?;
    use planet_perf::compare;
    let smoke = o.perf_smoke;
    crate::streamperf::check_options(o)?;
    let river = crate::riverperf::is_river_scene(&o.scene);
    if river {
        crate::riverperf::check_options(o)?;
    }
    let from_store = o.store.is_some();
    let world = if river { crate::riverperf::open_world(out)? } else { crate::streamperf::open_world(o, false)? }.bounding_water();
    if !world.has_water() {
        return Err("the lit scenes measure the water pass, but this world has no ocean channel (a store made before GLOBAL_VERSION 4?): regenerate it with `generate --global-dir`".into());
    }
    let field = world.field()?;
    let radius_m = world.radius_m();
    let measured_field = world.describe();
    let source = crate::streamperf::source_label(&world, from_store);
    let mut owner_override: Vec<String> = Vec::new();
    if smoke && from_store {
        crate::streamperf::print_store_check(&world, o, out)?;
    }
    if !smoke {
        planet_perf::check_reference_adapter(&crate::facts(ctx)).map_err(|r| r.to_string())?;
        owner_override = crate::readiness_gate(o, ctx, out)?;
    }
    let size = if smoke { (640u32, 360u32) } else { (2560u32, 1440u32) };
    // A smoke run keeps the real tolerance in pixels where the frame allows it (the plan needs viewport / tau above about 64 for 32 cells).
    // The river scene's smoke resolves its rivers: at 360 px a tolerance of 5 px keeps the plan at levels 6 to 7 (nodes of 2 km), 2.5 px reaches level 17.
    let tau = if smoke { o.tau.min(f64::from(size.1) / 72.0).min(if river { 2.5 } else { f64::MAX }) } else { o.tau };
    let max_level = o.finest_level_for(o.cells);
    let lod = LodParams {
        cells: o.cells,
        viewport_h_px: f64::from(size.1),
        tau_px: tau,
        max_level,
        min_level: o.min_level(),
        radius_m,
        max_height_m: LodParams::earth_1080p().max_height_m.max(field.max_abs_height_m()),
        ..LodParams::earth_1080p()
    };
    lod.validate().map_err(|e| format!("--cells {} --tau {}: {e}", o.cells, tau))?;
    let aspect = f64::from(size.0) / f64::from(size.1);
    let mut setup = LitSetup::new(o, &world, &lod)?;
    if river {
        // The river coverage is built off the frame path, on a job system of the scene (a share of two threads at the normal priority): the viewer builds it on the terrain share.
        let system = Arc::new(planet_streaming::jobs::JobSystem::new(2, planet_streaming::Priority::Normal));
        let share = system.share("river-coverage", 2);
        setup.river_share = Some((system, share));
    }
    let is_sea = |d: planet_core::Vec3| carries_sea(&world, d);
    let flight_frames = if smoke && !o.given.contains("--flight-frames") { 4 } else { o.flight_frames };
    let mut views = if river {
        crate::riverperf::views(&world, field.as_ref(), radius_m, setup.level_m, aspect, flight_frames.max(if smoke { 4 } else { 240 }))?
    } else {
        lit_views(radius_m, aspect, field.as_ref(), setup.level_m, &is_sea, flight_frames)?
    };
    if o.views.is_some() && !river {
        views.extend(planet_frame::litscenes::ground_views(radius_m, aspect, field.as_ref()));
    }
    if let Some(names) = &o.views {
        for n in names {
            if !views.iter().any(|v| v.name == n) {
                return Err(format!("--views: no view '{n}' (known: {})", views.iter().map(|v| v.name).collect::<Vec<_>>().join(", ")));
            }
        }
        views.retain(|v| names.iter().any(|n| n == v.name));
    }
    if views.is_empty() {
        return Err("--views names no view".into());
    }
    let rig = Rig {
        ground: gpack.as_ref(),
        ctx,
        world: &world,
        field: field.as_ref(),
        lod: &lod,
        size,
        smoke,
        calibrate: o.calibrate,
        frames: o.frames,
        cells: o.cells,
        radius_m,
    };
    if smoke {
        writeln!(
            out,
            "SMOKE RUN: exercises the lit perf path only (a few frames, {}x{}, no gate); the numbers are not a measurement",
            size.0, size.1
        )
        .map_err(err)?;
    }
    writeln!(
        out,
        "lit perf: {}x{}, cells {}, tau {} px, finest level {}, timestamps {}, tile format compact, {measured_field}; lit path (atmosphere, water); source: {source}",
        size.0, size.1, o.cells, tau, max_level, ctx.timestamps_supported()
    )
    .map_err(err)?;
    writeln!(
        out,
        "  GPU time per pass from timestamps of waited frames of the lit path (terrain, water + scene copy, sky view, aerial perspective, composite, exposure histogram and adapt, tone map); the atmosphere row is the sum of its three passes; the LUT upload is a queue write on a body's load, not a pass of a steady frame"
    )
    .map_err(err)?;
    let mut results: Vec<ViewResult> = Vec::new();
    // A river flight whose plans carry no river node measures nothing of the river path: it fails the scene (a gate figure over it would mean nothing).
    let mut river_empty: Vec<String> = Vec::new();
    let mut river_dropped: Vec<String> = Vec::new();
    let first_camera = views[0].cameras[0];
    // The run's clock and its phases (the views and flights): a run that stops on a timeout shows, in the output and in `stall::phase_report`, which one it was in.
    crate::stall::run_clock_start();
    crate::stall::phase_mark_owned("lit run: renderer".to_string());
    let mut r = new_renderer(&rig, &setup, first_camera)?;
    for view in &views {
        let path = format!("lit/{}", view.name);
        match view.kind {
            ViewKind::Static => {
                crate::stall::phase_mark_owned(format!("{path} start"));
                results.push(measure_static(&rig, &mut r, &mut setup, view, &path, out)?);
                crate::stall::phase_mark_owned(format!("{path} end"));
            }
            ViewKind::Flight => {
                // Both settings of the shore filter, the look's default first (ATMO-017; the inspection of the gate).
                let default = setup.look.water.shore_filter;
                crate::stall::phase_mark_owned(format!("{path} flight start"));
                if river {
                    // The coverage of the flight's nodes is built before its measured frames, off the frame path (REND-064): the warm-up is reported, the frames then find it ready.
                    let started = Instant::now();
                    let mut queued = 0u32;
                    let mut cache = SelectionCache::new();
                    for camera in &view.cameras {
                        let plan =
                            planet_frame::plan_terrain_cached(&request(&rig, *camera), rig.field, &mut cache).map_err(|e| e.to_string())?;
                        queued += setup.warm_rivers(rig.world, &plan)?;
                    }
                    writeln!(
                        out,
                        "  river coverage warmed: {queued} tiles built off the frame path in {:.1} s ({path})",
                        started.elapsed().as_secs_f64()
                    )
                    .map_err(err)?;
                }
                setup.river = RiverCounters::default();
                if let Some(a) = setup.atlas.as_mut() {
                    a.plan_ns.clear();
                }
                results.push(measure_flight(&rig, &mut r, &mut setup, view, &path, out)?);
                crate::stall::phase_mark_owned(format!("{path} flight end"));
                // A world with channels: the flight's atlas plans on the frame thread (CON-22) and the last frame's atlas nodes by level (STRM-090).
                if let (Some(line), Some(last)) = (setup.atlas_time_line(), setup.last_atlas.as_ref()) {
                    writeln!(out, "{path}: {line}; last frame {}", last.levels_text()).map_err(|e| e.to_string())?;
                }
                if river {
                    // The river flights run once (the shore filter is the water scenes' inspection) and report their river plans.
                    crate::riverperf::report(&setup.river, setup.river_cov.as_ref().map(|c| c.counters()), out)?;
                    if setup.river.nodes_max == 0 {
                        river_empty.push(path.clone());
                    }
                    // No river is dropped for want of a slot: a dropped river is a held-back tile under G-RT (REND-061).
                    if setup.river.dropped_max > 0 {
                        river_dropped.push(format!("{path} ({} dropped)", setup.river.dropped_max));
                    }
                    continue;
                }
                let other = if default == 0.0 { 1.0 } else { 0.0 };
                setup.look.water.shore_filter = other;
                let off_path = format!("{path}@filter{}", other as u32);
                crate::stall::phase_mark_owned(format!("{off_path} flight start"));
                let off = measure_flight(&rig, &mut r, &mut setup, view, &off_path, out);
                crate::stall::phase_mark_owned(format!("{off_path} flight end"));
                setup.look.water.shore_filter = default;
                results.push(off?);
            }
        }
    }
    // The session: validity from the machine and the runs, in one place (planet_perf::validity).
    let all_reports: Vec<RunReport> = results.iter().flat_map(|r| r.reports.iter().cloned()).collect();
    let scheme = planet_perf::query_power_scheme();
    let throttled: Vec<String> = all_reports.iter().filter(|r| crate::run_throttled(r)).map(|r| r.path_name.clone()).collect();
    let noisy: Vec<(String, f64)> = results.iter().filter_map(|r| r.noisy.map(|n| (r.path.clone(), n))).collect();
    let mut validity = if smoke { planet_perf::gate::Validity::default() } else { planet_perf::gate::validity(&throttled, &noisy) };
    if river {
        validity
            .reasons
            .push("the base is the in-memory fixture of the G-RT scene: G-RT on it is PROVISIONAL (no base store reads)".to_string());
    } else if !from_store {
        validity.reasons.push(format!("the bake is {source}: the lit budgets are judged over the production store only"));
    }
    let verdict = planet_perf::validity::SessionVerdict::assess(
        &crate::facts(ctx),
        scheme.as_deref(),
        &all_reports,
        smoke,
        &validity,
        &owner_override,
    );
    if smoke {
        for w in verdict.warnings() {
            writeln!(out, "WARNING (not valid for time budgets): {w}").map_err(err)?;
        }
    } else {
        crate::session_verdict_line(out, &verdict)?;
    }
    let mut failed: Vec<String> = Vec::new();
    for res in &results {
        let gpu = planet_perf::view_gpu_validity(&all_reports, &res.path);
        if let Some(w) = &res.warmup {
            writeln!(out, "{}", w.line(&res.path)).map_err(err)?;
        }
        print_view(res, &gpu, smoke, out)?;
        if res.kind == ViewKind::Static && !smoke {
            let totals: Vec<f64> = res.frames.iter().map(|f| f.total_ms).collect();
            let frame = summarize(&totals, 0).ok_or("no frames")?;
            for row in planet_perf::lit::view_verdicts_with(
                &metrics_of(&res.frames),
                &frame,
                &gpu,
                true,
                res.water_draws,
                true,
                planet_perf::lit::water_budget_ms(&res.path),
            ) {
                if row.fails() && row.counts_in(verdict.frame_valid(), verdict.gpu_session_valid()) {
                    failed.push(row.line(&res.path));
                }
            }
        }
    }
    let warmups: Vec<(String, planet_perf::clock::WarmUpOutcome)> =
        results.iter().filter_map(|r| r.warmup.clone().map(|w| (r.path.clone(), w))).collect();
    let loads: Vec<(String, planet_perf::load::CaseLoad)> = results.iter().map(|r| (r.path.clone(), r.load.clone())).collect();
    let protocol = Protocol {
        warmup_frames: if smoke { 1 } else { 60 },
        measured_frames: if smoke { 3 } else { o.frames.max(10) },
        runs: if smoke { 1 } else { 3 },
        internal_resolution: size,
        field: Some(format!("{measured_field}; lit path (atmosphere, water), compact tiles")),
        source: Some(source.clone()),
        smoke,
        ..Protocol::default()
    };
    let json = planet_perf::report_json_full(
        &crate::facts(ctx),
        scheme.as_deref(),
        &owner_override,
        &validity,
        &protocol,
        &all_reports,
        &warmups,
        &loads,
    );
    if smoke && o.out.is_none() {
        writeln!(out, "smoke run: no log written (pass --out to keep it)").map_err(err)?;
    } else {
        let file = format!("{}.json", o.scene);
        let path = match &o.out {
            Some(p) => crate::streamperf::out_log_path(p, &file)?,
            None => std::path::Path::new("perf").join("logs").join(&file),
        };
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(err)?;
        }
        let baseline = compare::baseline_path(&path);
        let last_valid = compare::choose_baseline(std::fs::read(&baseline).ok(), std::fs::read(&path).ok());
        let gpu_baseline = compare::gpu_baseline_path(&path);
        let last_gpu_valid = compare::choose_baseline(std::fs::read(&gpu_baseline).ok(), std::fs::read(&path).ok());
        for line in compare::comparison_lines_gpu(last_valid.as_deref(), last_gpu_valid.as_deref(), json.as_bytes()) {
            writeln!(out, "{line}").map_err(err)?;
        }
        std::fs::write(&path, &json).map_err(err)?;
        // A partial log (`--views`) is not a window: it never becomes a baseline.
        if o.views.is_some() {
            writeln!(out, "--views: a partial log, not kept as a baseline").map_err(err)?;
        } else {
            if compare::replaces_baseline(json.as_bytes()) {
                std::fs::write(&baseline, &json).map_err(err)?;
            }
            if compare::replaces_gpu_baseline(json.as_bytes()) {
                std::fs::write(&gpu_baseline, &json).map_err(err)?;
            }
        }
        writeln!(out, "wrote {}", path.display()).map_err(err)?;
    }
    writeln!(
        out,
        "{} gated measure(s) over budget{}",
        failed.len(),
        if smoke || (!verdict.frame_valid() && !verdict.gpu_session_valid()) {
            " (the session does not count)"
        } else if !verdict.frame_valid() {
            " (the frame verdicts do not count)"
        } else {
            ""
        }
    )
    .map_err(err)?;
    for f in &failed {
        writeln!(out, "{f}").map_err(err)?;
    }
    if !river_dropped.is_empty() {
        return Err(format!(
            "FAIL: the river flight(s) {} dropped rivers for want of a coverage slot ({} slots): a dropped river is a held-back tile (REND-061)",
            river_dropped.join(", "),
            planet_render::RIVER_SLOTS
        ));
    }
    if !river_empty.is_empty() {
        return Err(format!(
            "FAIL: the river flight(s) {} carried no river node at any frame: the scene measured nothing of the river path (the camera is not over a river the finest nodes resolve)",
            river_empty.join(", ")
        ));
    }
    Ok(())
}

/// Whether the plan carries the sea at `dir` (ADR 0056): the water of the tile of level 14 (about 600 m) that holds it, by the rule of
/// the water plan, so the coast views stand where the water is drawn.
pub fn carries_sea(world: &WorldTerrain, dir: planet_core::Vec3) -> bool {
    let map = planet_core::cube::TangentWarp;
    let tile = planet_core::TileId::from_direction(&map, dir, 14);
    world
        .with_water(|f| WaterTileCache::new().tile_water(f, &map, tile, world.radius_m()).ok().flatten().is_some())
        .ok()
        .flatten()
        .unwrap_or(false)
}

/// The LOD parameters of a capture at `size`: the production tolerance at 1440p, a smaller frame keeping the plan's
/// viewport-to-tolerance ratio above its minimum; the height bound is the field's.
pub(crate) fn capture_lod(
    o: &Options,
    size: (u32, u32),
    radius_m: f64,
    field: &dyn planet_generators::height::HeightField,
) -> Result<LodParams, String> {
    let tau = if size.1 >= 1440 { o.tau } else { o.tau.min(f64::from(size.1) / 72.0) };
    let lod = LodParams {
        cells: o.cells,
        viewport_h_px: f64::from(size.1),
        tau_px: tau,
        max_level: o.finest_level_for(o.cells),
        min_level: o.min_level(),
        radius_m,
        max_height_m: LodParams::earth_1080p().max_height_m.max(field.max_abs_height_m()),
        ..LodParams::earth_1080p()
    };
    lod.validate().map_err(|e| format!("--cells {} --tau {}: {e}", o.cells, tau))?;
    Ok(lod)
}

/// Whether `--scene NAME` names the flight capture (a tool, never a measurement).
pub fn is_capture_scene(name: &str) -> bool {
    matches!(name, "capture-flights" | "capture-stills" | "river-frames")
}

/// `test-render --scene capture-flights --out-dir DIR [--store DIR | --allow-memory-bake --global-res N] [--size WxH] [--flight-frames N]`
/// (TEST-027): the two coastal flights drawn on the lit path, each with `water.shore_filter` at the look's default and at the other
/// setting, every frame written as `DIR/<flight>-filter<k>/frame_NNNN.png` (1440p by default) for the owner's look review (ADR 0037).
/// It takes no timestamp, no clock reading and no gate, prints no budget and writes no perf log: it is a separate tool beside the
/// harness and must not run during a perf window. `cargo xtask capture flights` runs it and encodes the videos when `ffmpeg` exists.
pub fn capture_flights(o: &Options, ctx: &GpuContext, out: &mut dyn Write) -> Result<(), String> {
    // The ground texture pack of `--ground-pack` (REND-091), loaded once for the run's renderers.
    let gpack = crate::ground_pack(o)?;
    let dir = o.out_dir.clone().ok_or("capture-flights needs --out-dir")?;
    let from_store = o.store.is_some();
    let world = crate::streamperf::open_world(o, false)?.bounding_water();
    if !world.has_water() {
        return Err(
            "the flights need the water: this world has no ocean channel (regenerate the store with `generate --global-dir`)".into()
        );
    }
    let field = world.field()?;
    let radius_m = world.radius_m();
    let size = o.size.unwrap_or((2560, 1440));
    let lod = capture_lod(o, size, radius_m, field.as_ref())?;
    let aspect = f64::from(size.0) / f64::from(size.1);
    let mut setup = LitSetup::new(o, &world, &lod)?;
    let is_sea = |d: planet_core::Vec3| carries_sea(&world, d);
    let frames = o.flight_frames;
    let mut views = lit_views(radius_m, aspect, field.as_ref(), setup.level_m, &is_sea, frames)?;
    // The capture-only shore flights (20 s and 15 s at 60 frames per second unless `--flight-frames` is given).
    let shore_frames = o.given.contains("--flight-frames").then_some(frames);
    views.extend(shore_flight_views(radius_m, aspect, field.as_ref(), setup.level_m, &is_sea, shore_frames)?);
    if let Some(names) = &o.views {
        let flights: Vec<&str> = views.iter().filter(|v| v.kind == ViewKind::Flight).map(|v| v.name).collect();
        if let Some(bad) = names.iter().find(|n| !flights.contains(&n.as_str())) {
            return Err(format!("--views: no flight '{bad}' (the capture flights: {})", flights.join(", ")));
        }
        // The first view of the list seeds the renderer: keep the static views, drop the flights that were not asked for.
        views.retain(|v| v.kind == ViewKind::Static || names.iter().any(|n| n == v.name));
    }
    let rig = Rig {
        ground: gpack.as_ref(),
        ctx,
        world: &world,
        field: field.as_ref(),
        lod: &lod,
        size,
        smoke: true,
        calibrate: false,
        frames: 0,
        cells: o.cells,
        radius_m,
    };
    writeln!(
        out,
        "capture-flights: NOT a measurement (no gate, no timestamps, no log); {}x{}, {} cameras per flight, tile format compact, {}{}",
        size.0,
        size.1,
        frames,
        world.describe(),
        if from_store { "" } else { " (in-memory bake)" }
    )
    .map_err(err)?;
    std::fs::create_dir_all(&dir).map_err(err)?;
    let clamp_note = "the one-frame stills (still-*) set the camera directly, below the viewer's 1 m ground clamp (VIEW-004): the viewer itself does not go this low";
    writeln!(out, "capture-flights: {clamp_note}").map_err(err)?;
    let mut index = format!("# directory frames width height shore_filter\n# {clamp_note}\n");
    let default = setup.look.water.shore_filter;
    let first = views[0].cameras[0];
    let mut r = new_renderer(&rig, &setup, first)?;
    // The flights show what the viewer shows by default: the clipmap shadow (REND-051).
    let mut march = if o.shadow_march {
        Some(crate::stills::StillShadow::new(ctx, o, rig.world, rig.field, &mut r, &[], radius_m, rig.lod.max_height_m)?)
    } else {
        None
    };
    for view in views.iter().filter(|v| v.kind == ViewKind::Flight) {
        for filter in [default, if default == 0.0 { 1.0 } else { 0.0 }] {
            setup.look.water.shore_filter = filter;
            let name = format!("{}-filter{}", view.name, filter as u32);
            let sub = dir.join(&name);
            std::fs::create_dir_all(&sub).map_err(err)?;
            let started = Instant::now();
            let mut cache = SelectionCache::new();
            for (k, camera) in view.cameras.iter().enumerate() {
                let plan = planet_frame::plan_terrain_cached(&request(&rig, *camera), rig.field, &mut cache).map_err(|e| e.to_string())?;
                crate::skeleton::upload_missing_meshes(ctx, Some(rig.world), &mut r, &plan, rig.field, radius_m, o.cells)?;
                let lit = setup.plan(&world, rig.field, &plan, WATER_T0 + k as f64 / 60.0, 1.0 / 60.0, k == 0)?;
                if let (Some(m), Some(l)) = (march.as_mut(), lit.lit.as_ref()) {
                    let tiles: Vec<planet_core::TileId> = plan.nodes.iter().map(|n| n.tile).collect();
                    m.extend(ctx, o, rig.world, rig.field, &mut r, &tiles)?;
                    let sun = planet_core::Vec3::new(f64::from(l.sun_dir[0]), f64::from(l.sun_dir[1]), f64::from(l.sun_dir[2]));
                    r.set_shadow_frame(m.frame(camera, sun, k));
                }
                r.render(ctx, &lit, false).map_err(|e| e.to_string())?;
                // The owner's frames carry the scale bar and the pose (ADR 0118 point 5), drawn on these review pictures only.
                let mut image = r.read_color(ctx);
                planet_render::annotate::annotate(
                    &mut image,
                    &crate::stills::pose_label(camera, &|d| rig.field.height(d), radius_m, setup.level_m),
                );
                image.write_png(&sub.join(format!("frame_{k:04}.png"))).map_err(|e| format!("writing frame {k} of {name}: {e}"))?;
                if k % 40 == 39 {
                    writeln!(out, "{name}: {} of {} frames", k + 1, view.cameras.len()).map_err(err)?;
                }
            }
            writeln!(out, "{name}: {} frames in {:.1} s -> {}", view.cameras.len(), started.elapsed().as_secs_f64(), sub.display())
                .map_err(err)?;
            index += &format!("{name} {} {} {} {}\n", view.cameras.len(), size.0, size.1, filter as u32);
        }
    }
    setup.look.water.shore_filter = default;
    std::fs::write(dir.join("capture.txt"), index).map_err(err)?;
    writeln!(out, "wrote {} (frames of each flight and shore filter, and capture.txt)", dir.display()).map_err(err)
}

/// `test-render --scene river-frames --out-dir DIR` with `PLANET_RIVER_STORE` (item 15, queue row 2): the river look frames, low over the G-RT fixture's rivers, each written as an annotated PNG
/// (scale bar and pose, TEST-128) with a report line: the pose, the river's drawn width in metres and in pixels at the centre of the picture, and the river plan's nodes and drops. The coverage is warmed
/// before each frame, so the river is drawn at full sample count; a frame whose plan dropped a river node FAILS the run. Never a measurement, no gate, no log. The rivers are straight between the
/// graph points of H1 (about 816 m apart at the regional grid): the report says so, as the pictures show it. The scene is for the owner's look review; whether to add shape below that resolution is the architect's call.
pub fn capture_river_frames(o: &Options, ctx: &GpuContext, out: &mut dyn Write) -> Result<(), String> {
    // The ground texture pack of `--ground-pack` (REND-091), loaded once for the run's renderers.
    let gpack = crate::ground_pack(o)?;
    let dir = o.out_dir.clone().ok_or("river-frames needs --out-dir")?;
    crate::riverperf::check_options(o)?;
    let world = crate::riverperf::open_world(out)?.bounding_water();
    let field = world.field()?;
    let radius_m = world.radius_m();
    let size = o.size.unwrap_or((2560, 1440));
    let lod = capture_lod(o, size, radius_m, field.as_ref())?;
    let aspect = f64::from(size.0) / f64::from(size.1);
    let mut setup = LitSetup::new(o, &world, &lod)?;
    let system = Arc::new(planet_streaming::jobs::JobSystem::new(2, planet_streaming::Priority::Normal));
    setup.river_share = Some((system.clone(), system.share("river-coverage", 2)));
    let mut poses = crate::riverperf::frame_poses(&world, field.as_ref(), radius_m, setup.level_m, aspect)?;
    if let Some(names) = &o.views {
        poses.retain(|p| names.iter().any(|n| p.name.contains(n.as_str())));
        if poses.is_empty() {
            return Err("--views names no river frame (a name or part of one: along-12, along-40, across-25, alt30, sun2, ...)".into());
        }
    }
    let rig = Rig {
        ground: gpack.as_ref(),
        ctx,
        world: &world,
        field: field.as_ref(),
        lod: &lod,
        size,
        smoke: true,
        calibrate: false,
        frames: 0,
        cells: o.cells,
        radius_m,
    };
    writeln!(out, "river-frames: NOT a measurement (no gate, no timestamps, no log); {}x{}, {} frames, rivers are straight between the H1 graph points (about 816 m apart)", size.0, size.1, poses.len())
        .map_err(err)?;
    std::fs::create_dir_all(&dir).map_err(err)?;
    let mut r = new_renderer(&rig, &setup, poses[0].camera)?;
    let mut index = String::from("# frame width_m_drawn width_px_at_centre river_nodes dropped\n");
    for (k, pose) in poses.iter().enumerate() {
        let camera = pose.camera;
        let mut cache = SelectionCache::new();
        let base = planet_frame::plan_terrain_cached(&request(&rig, camera), rig.field, &mut cache).map_err(|e| e.to_string())?;
        crate::skeleton::upload_missing_meshes(ctx, Some(rig.world), &mut r, &base, rig.field, radius_m, o.cells)?;
        setup.warm_rivers(&world, &base)?;
        // The sun: the look's own, or `sun_deg` above the horizon from the camera's right (a grazing light across the river). The exposure adapts over three frames of a second each.
        let mut last_plan = None;
        for step in 0..3 {
            let mut lit = setup.plan(&world, rig.field, &base, WATER_T0 + k as f64, 1.0, step == 0)?;
            if let (Some(deg), Some(l)) = (pose.sun_deg, lit.lit.as_mut()) {
                let right = camera.forward.cross(camera.up).normalized();
                let a = deg.to_radians();
                let v = (right * libm::cos(a) + camera.up * libm::sin(a)).normalized();
                l.sun_dir = [v.x as f32, v.y as f32, v.z as f32];
            }
            r.render(ctx, &lit, false).map_err(|e| e.to_string())?;
            last_plan = Some(lit);
        }
        let plan = last_plan.expect("three frames");
        let (nodes, dropped) = plan.rivers.as_ref().map_or((0, 0), |p| (p.nodes.len(), p.dropped));
        if dropped > 0 {
            return Err(format!(
                "river frame {}: the plan dropped {dropped} river nodes (the layer cap): the picture would hide rivers, so the run fails",
                pose.name
            ));
        }
        // The centre of the picture: the distance along the view ray to the ground (as the pose label measures it).
        let label = crate::stills::pose_label(&camera, &|d| rig.field.height(d), radius_m, setup.level_m);
        let px = label.metres_per_pixel(size.1).map_or(f64::NAN, |m| pose.drawn_width_m / m);
        let mut image = r.read_color(ctx);
        planet_render::annotate::annotate(&mut image, &label);
        let file = dir.join(format!("{}.png", pose.name));
        image.write_png(&file).map_err(|e| format!("writing {}: {e}", file.display()))?;
        writeln!(
            out,
            "{} -> river drawn {:.1} m wide = {:.1} px at the centre; {nodes} river nodes, {dropped} dropped; {}",
            pose.name,
            pose.drawn_width_m,
            px,
            file.display()
        )
        .map_err(err)?;
        index += &format!("{} {:.2} {:.2} {nodes} {dropped}\n", pose.name, pose.drawn_width_m, px);
    }
    std::fs::write(dir.join("river-frames.txt"), index).map_err(err)?;
    writeln!(out, "wrote {} ({} frames and river-frames.txt); the river is straight between the H1 graph points: that is the resolution of its channel, not of the drawing", dir.display(), poses.len())
        .map_err(err)
}

/// One lit still: the frames of a held camera drawn on the lit path (atmosphere, water, exposure), read back, and how the exposure ended (TEST-069).
pub struct LitStillRun {
    pub name: String,
    /// The adapted EV100 and its target when the frames were drawn, and the frames the exposure needed to reach it.
    pub exposure_ev100: f32,
    pub exposure_target_ev100: f32,
    pub warm_frames: usize,
    /// Plan nodes that carry water (a coast view without any proves nothing).
    pub water_nodes: usize,
    /// The share of the lit target's pixels that carry any light (zero: night, or nothing drawn).
    pub lit_share: f64,
    pub frames: Vec<crate::editperf::StillFrame>,
}

/// The lit stills of the coast view at 2 km on a bake with a sea (TEST-069): per case `frames` consecutive frames of the same plan at the same water time,
/// after the exposure has adapted to its target (the state is read back; it is not hidden). The cases are the plain view, the sun ahead (the glint
/// report) and the terrain debug overlay on the tiles (each with a sun above the horizon: the look's own sun is below it at this coast); the world is the in-memory bake of the options.
pub fn lit_still_frames(o: &Options, ctx: &GpuContext, size: (u32, u32), frames: usize) -> Result<Vec<LitStillRun>, String> {
    // The ground texture pack of `--ground-pack` (REND-091), loaded once for the run's renderers.
    let gpack = crate::ground_pack(o)?;
    let world = crate::streamperf::open_world(o, false)?.bounding_water();
    if !world.has_water() {
        return Err("the lit stills need the water: this world has no ocean channel".into());
    }
    let field = world.field()?;
    let radius_m = world.radius_m();
    let lod = capture_lod(o, size, radius_m, field.as_ref())?;
    let aspect = f64::from(size.0) / f64::from(size.1);
    let mut setup = LitSetup::new(o, &world, &lod)?;
    let is_sea = |d: planet_core::Vec3| carries_sea(&world, d);
    let views = lit_views(radius_m, aspect, field.as_ref(), setup.level_m, &is_sea, 1)?;
    let camera = views.iter().find(|v| v.name == "coast-2km").ok_or("no coast-2km view")?.cameras[0];
    let rig = Rig {
        ground: gpack.as_ref(),
        ctx,
        world: &world,
        field: field.as_ref(),
        lod: &lod,
        size,
        smoke: true,
        calibrate: false,
        frames: 0,
        cells: o.cells,
        radius_m,
    };
    let mut r = new_renderer(&rig, &setup, camera)?;
    let mut cache = SelectionCache::new();
    let base = planet_frame::plan_terrain_cached(&request(&rig, camera), rig.field, &mut cache).map_err(|e| e.to_string())?;
    crate::skeleton::upload_missing_meshes(ctx, Some(rig.world), &mut r, &base, rig.field, radius_m, o.cells)?;
    // The look's own sun is below the horizon at this coast (night: the lit target is all zeros and the picture black), so every case sets a sun above it:
    // from the side at 35 degrees for the plain and the overlay cases, and ahead of the camera at 17 degrees for the glint.
    let dir = |toward: planet_core::Vec3, deg: f64| {
        let a = deg.to_radians();
        let v = (toward * libm::cos(a) + camera.up * libm::sin(a)).normalized();
        [v.x as f32, v.y as f32, v.z as f32]
    };
    let side = dir(camera.forward.cross(camera.up).normalized(), 35.0);
    let ahead = dir(camera.forward, 17.0);
    let cases: [(&str, [f32; 3], planet_frame::look::Overlay); 3] = [
        ("coast-2km", side, planet_frame::look::Overlay::None),
        ("coast-2km-sun-ahead", ahead, planet_frame::look::Overlay::None),
        ("coast-2km-overlay-tiles", side, planet_frame::look::Overlay::Tiles),
    ];
    let mut runs = Vec::new();
    for (name, sun, overlay) in cases {
        // The same plan every frame: water time held, exposure stepping by one second so that it reaches its target (the EV range is 18 stops).
        let mut lit = setup.plan(rig.world, rig.field, &base, WATER_T0, 1.0, false)?;
        if let Some(l) = lit.lit.as_mut() {
            l.sun_dir = sun;
            l.overlay = overlay;
            l.reset_exposure = false;
        }
        let water_nodes = count_water(&lit) as usize;
        // The first case snaps the exposure to its view; the next ones start from the exposure the case before left, so that it has to adapt (and stop) on its own.
        if runs.is_empty() {
            let mut seed = lit.clone();
            if let Some(l) = seed.lit.as_mut() {
                l.reset_exposure = true;
            }
            r.render(ctx, &seed, true).map_err(|e| e.to_string())?;
        }
        let mut warm_frames = 0;
        let state = loop {
            r.render(ctx, &lit, true).map_err(|e| e.to_string())?;
            warm_frames += 1;
            let s = r.lit_path().ok_or("no lit path")?.read_exposure(ctx);
            if (s.ev100 - s.target_ev100).abs() < 1e-6 {
                break s;
            }
            if warm_frames >= 60 {
                return Err(format!(
                    "{name}: the exposure did not reach its target in 60 one-second steps: ev100 {} target {}",
                    s.ev100, s.target_ev100
                ));
            }
        };
        let mut out = Vec::with_capacity(frames);
        for _ in 0..frames {
            r.render(ctx, &lit, false).map_err(|e| e.to_string())?;
            let px = r.read_color(ctx);
            let mut nodes: Vec<(planet_core::TileId, u8, String)> =
                base.nodes.iter().map(|n| (n.tile, n.level, format!("{:?}", n.state))).collect();
            nodes.sort();
            out.push(crate::editperf::StillFrame { width: px.width, height: px.height, rgba: px.rgba, nodes });
        }
        // The lit target of the last frame: the share of its pixels with any light in them (an empty target is a night or nothing drawn, and an empty exposure histogram).
        let hdr = r.lit_path().ok_or("no lit path")?.read_hdr(ctx);
        let lit_share = hdr.iter().filter(|p| p[0] > 0.0 || p[1] > 0.0 || p[2] > 0.0).count() as f64 / hdr.len().max(1) as f64;
        runs.push(LitStillRun {
            name: name.to_string(),
            exposure_ev100: state.ev100,
            exposure_target_ev100: state.target_ev100,
            warm_frames,
            water_nodes,
            lit_share,
            frames: out,
        });
    }
    Ok(runs)
}

#[cfg(test)]
mod tests {
    use super::*;
    use planet_frame::litscenes::FLIGHTS;

    // spec: TEST-025
    #[test]
    fn the_pass_names_of_the_renderer_and_of_the_log_are_the_same_list_in_the_same_order() {
        let render: Vec<&str> = planet_render::GpuPass::ALL.iter().map(|p| p.name()).collect();
        assert_eq!(render, planet_perf::lit::PASS_NAMES);
        assert!(is_lit_scene("lit") && !is_lit_scene("lit-formats") && !is_lit_scene("dive") && !is_lit_scene("terrain"));
        assert_eq!(FLIGHTS.len(), 2);
    }

    // spec: REND-055
    #[test]
    fn a_look_files_ground_table_reaches_the_lit_plan_only_when_the_run_names_a_look_file() {
        use planet_frame::look::file::GroundLook;
        let mut ground = GroundLook { detail: 0.4, patch: 0.1, ..GroundLook::default() };
        ground.coef.octaves[5].tilt = [0.2; 4];
        ground.materials.curves[4][planet_frame::look::materials::Input::SlopeCos as usize] = [0.9, 0.5];
        let plain = planet_frame::look::LitPlan::fixed(15.0);
        // Without a file the plan is as it was; with one it takes the curves, the coefficients, the patch and the detail strength.
        assert_eq!(with_ground_file(plain, None), plain);
        let lit = with_ground_file(plain, Some(&ground));
        assert_eq!((lit.ground_detail, lit.ground_patch, lit.coef, lit.materials), (0.4, 0.1, ground.coef, ground.materials));
        assert_ne!(lit, plain);
    }
}
