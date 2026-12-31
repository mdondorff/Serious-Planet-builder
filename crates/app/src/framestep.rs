//! The one frame step of every loop over the real renderer (VIEW-038): the window, the pipelined loop of `test-render`
//! (`pipelined::run_script`), the streaming and lit perf scenes (`streamperf::Driver::tick`) and the edit perf harness
//! (`editperf`). A harness that drives this step runs the code the window flies; what differs is a value (the refusal policy)
//! or the caller's own work in the hooks (the window's editor, the driver's horizon jobs, the lit plan), never a second copy
//! of the sequence.
//!
//! The sequence: begin the managed frame (plan, residency, streaming, tile uploads) with the refusal policy; the `between` hook
//! (the caller's work on the frame, which may skip the draw); the frames-in-flight wait (STRM-016); the `lit` hook (the plan to
//! draw, `None` for the plan as decided); the preview; the `before_submit` hook (the caller's renderer state, and whether the
//! frame is timed); the submit; the frame counted in flight. Pacing, settling and lockstep waits stay with the caller.

use crate::pipelined::{RendererSink, Rig};
use planet_frame::managed::ManagedFrame;
use planet_frame::pipeline::DrawPlan;
use planet_frame::{TerrainPlan, TerrainRequest};
use planet_render::terrain::FrameTiming;
use planet_render::GpuContext;

/// What a refused plan does to the frame (VIEW-032, VIEW-038).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Refusal {
    /// A measured or checked run: the first frame after a refusal ends the run with the error (`begin_frame_strict`).
    Strict,
    /// The window: the frame draws the newest plan in hand and the refusal is handed to the `between` hook (`begin_frame`).
    Degrade,
}

/// The `between` hook's verdict: draw the frame, or skip its draw (the pipelined loop draws only a plan that changed).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Flow {
    Draw,
    Skip,
}

/// How the frame goes to the GPU: queued (`submit`), or rendered with GPU timing and waited for (`render(.., true)`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Submit {
    Queue,
    Timed,
}

/// The request of the frame: one request, or one per LOD choice with the window's coarse fallback (VIEW-014: a refused coarse
/// request falls back to the base parameters for this frame and after).
pub(crate) enum Request<'a> {
    Fixed(&'a TerrainRequest),
    Coarse(&'a dyn Fn(bool) -> TerrainRequest),
}

/// The parts of a step's host the step itself uses: the GPU context, the rig and, for the window, the coarse view's flag and its
/// refusal count.
pub(crate) struct RigParts<'a> {
    pub ctx: &'a GpuContext,
    pub rig: &'a mut Rig,
    pub coarse: Option<(&'a mut bool, &'a mut u64)>,
}

/// A loop that owns a rig: the window's state, a perf driver, a script's rig.
pub(crate) trait RigHost {
    fn parts(&mut self) -> RigParts<'_>;
}

/// A rig with the context it renders with (the pipelined loop and other bare callers).
pub(crate) struct Bare<'a> {
    pub ctx: &'a GpuContext,
    pub rig: Rig,
}

impl RigHost for Bare<'_> {
    fn parts(&mut self) -> RigParts<'_> {
        RigParts { ctx: self.ctx, rig: &mut self.rig, coarse: None }
    }
}

/// What a step produced.
pub(crate) struct StepOut {
    pub frame: ManagedFrame,
    /// The plan drawn when the `lit` hook made one; `None` when the frame drew the plan as decided or skipped its draw.
    pub lit: Option<TerrainPlan>,
    /// The submit's timing; `None` when `between` skipped the draw.
    pub timing: Option<FrameTiming>,
    /// Whether the frame was rendered with GPU timing.
    pub timed: bool,
}

impl StepOut {
    /// The plan the frame drew (the lit plan, or the plan as decided).
    pub fn drawn(&self) -> &TerrainPlan {
        self.lit.as_ref().unwrap_or(&self.frame.pipeline.draw.plan)
    }
}

/// Begin a managed frame with `policy`: the one place the app begins one (VIEW-038). `Degrade` returns the refusal not yet reported.
pub(crate) fn begin(
    ctx: &GpuContext,
    rig: &mut Rig,
    req: &TerrainRequest,
    policy: Refusal,
) -> Result<(ManagedFrame, Option<String>), String> {
    let sink = &mut RendererSink { ctx, renderer: &mut rig.renderer };
    match policy {
        Refusal::Strict => Ok((rig.managed.begin_frame_strict(req, sink)?, None)),
        Refusal::Degrade => {
            let frame = rig.managed.begin_frame(req, sink)?;
            Ok((frame, rig.managed.take_plan_refusal()))
        }
    }
}

/// Wait at the frames-in-flight bound (STRM-016): retire what the GPU finished, then wait for the oldest frame while the bound is
/// reached (the only wait of the loop, counted).
fn wait_for_slot(ctx: &GpuContext, rig: &mut Rig) {
    rig.fi.retire_to(rig.renderer.retired_frames(ctx));
    while rig.fi.is_full() {
        rig.fi.note_wait();
        rig.fi.retire_to(rig.renderer.wait_oldest(ctx));
    }
}

/// One frame of a loop over the real renderer (see the module text). `frame_no` names the frame in a submit error
/// (`frame N: ...`); `None` passes the renderer's error as it is.
pub(crate) fn step<S, B, L, P>(
    host: &mut S,
    req: Request<'_>,
    policy: Refusal,
    frame_no: Option<u64>,
    mut between: B,
    mut lit: L,
    mut before_submit: P,
) -> Result<StepOut, String>
where
    S: RigHost,
    B: FnMut(&mut S, &ManagedFrame, Option<&str>) -> Result<Flow, String>,
    L: FnMut(&mut S, &ManagedFrame) -> Result<Option<TerrainPlan>, String>,
    P: FnMut(&mut S, &DrawPlan, &TerrainPlan) -> Result<Submit, String>,
{
    let (frame, refusal) = {
        let RigParts { ctx, rig, coarse } = host.parts();
        match (req, coarse) {
            (Request::Fixed(r), _) => begin(ctx, rig, r, policy)?,
            (Request::Coarse(make), Some((flag, refusals))) => {
                planet_frame::viewer::with_coarse_fallback(flag, refusals, |c| begin(ctx, rig, &make(c), policy))?
            }
            (Request::Coarse(make), None) => begin(ctx, rig, &make(false), policy)?,
        }
    };
    if between(host, &frame, refusal.as_deref())? == Flow::Skip {
        return Ok(StepOut { frame, lit: None, timing: None, timed: false });
    }
    {
        let RigParts { ctx, rig, .. } = host.parts();
        wait_for_slot(ctx, rig);
    }
    let lit_plan = lit(host, &frame)?;
    let draw = &frame.pipeline.draw;
    let plan = lit_plan.as_ref().unwrap_or(&draw.plan);
    host.parts().rig.renderer.set_preview_of(draw);
    let how = before_submit(host, draw, plan)?;
    let RigParts { ctx, rig, .. } = host.parts();
    let timed = how == Submit::Timed;
    let (timing, _) =
        if timed { rig.renderer.render(ctx, plan, true) } else { rig.renderer.submit(ctx, plan) }.map_err(|e| match frame_no {
            Some(n) => format!("frame {n}: {e}"),
            None => e.to_string(),
        })?;
    rig.fi.submit();
    debug_assert!(rig.fi.in_flight() <= planet_frame::pipeline::MAX_FRAMES_IN_FLIGHT);
    Ok(StepOut { frame, lit: lit_plan, timing: Some(timing), timed })
}

/// The `lit` hook of a loop on the debug path: the plan as decided.
pub(crate) fn unlit<S>(_: &mut S, _: &ManagedFrame) -> Result<Option<TerrainPlan>, String> {
    Ok(None)
}

/// The `before_submit` hook of a loop with nothing to add: queue the frame.
pub(crate) fn queue<S>(_: &mut S, _: &DrawPlan, _: &TerrainPlan) -> Result<Submit, String> {
    Ok(Submit::Queue)
}

/// What the lit frame reads: the world, the one shared field of its revision, the look's tables and the clock of the waves.
pub(crate) struct LitSources<'a> {
    pub world: &'a crate::worldfield::WorldTerrain,
    pub field: &'a dyn planet_generators::height::HeightField,
    pub look: &'a planet_frame::look::file::LookParams,
    pub liquids: &'a planet_world_def::LiquidTable,
    pub lod: &'a planet_frame::LodParams,
    pub time_s: f64,
}

/// What the lit frame keeps from frame to frame: the water plan cache, the river coverage, the fine-channel atlas and the surface material rules.
pub(crate) struct LitCaches<'a> {
    pub water: &'a mut planet_frame::water::WaterTileCache,
    pub river_cov: &'a mut Option<crate::rivers::RiverCoverage>,
    /// Where the coverage's missing tiles are built (REND-064); none builds them in the call.
    pub river_share: Option<planet_streaming::jobs::Share>,
    pub river_sys: Option<std::sync::Arc<planet_streaming::jobs::JobSystem>>,
    pub atlas: &'a mut Option<crate::atlasplan::RunAtlas>,
    /// The slots one plan builds at most (`None`: the renderer's own bound), and the share that builds them off the frame thread.
    pub atlas_builds: Option<usize>,
    pub atlas_share: Option<planet_streaming::jobs::Share>,
    pub material: &'a mut crate::matplan::MaterialRules,
    /// The cover feed of `--cover on` (REND-096): `None` leaves the plan without a cover part.
    pub cover: Option<&'a mut crate::coverfeed::CoverFeed>,
}

/// How the material part finds a tile's driver ranges (REND-094): from the renderer's resident tiles (the window), or computed from the field.
pub(crate) enum TileRanges<'a> {
    Renderer(&'a dyn Fn(planet_core::TileId) -> Option<planet_frame::one_material::TileDriverRanges>),
    Field { radius_m: f64 },
}

/// What the river plan of a frame did (REND-062), for the callers that count it.
pub(crate) struct RiverStats {
    pub ns: u64,
    pub not_ready: u32,
    pub cache_bytes: usize,
    pub nodes: usize,
    pub dropped: u32,
    pub reader_bytes: usize,
}

/// What [`assemble_lit`] made.
pub(crate) struct LitAssembly {
    pub plan: TerrainPlan,
    pub river: Option<RiverStats>,
    pub atlas: Option<crate::atlasplan::AtlasFrame>,
}

/// The one assembly of a lit frame (VIEW-038): `lit` on `base`, then the water of the nodes that carry water, the rivers, the fine-channel
/// atlas and the surface material part, in that order. The window and the lit perf harness both call it: a frame time measured by the
/// harness is the time of the frame the window draws.
pub(crate) fn assemble_lit(
    src: &LitSources<'_>,
    caches: &mut LitCaches<'_>,
    lit: planet_frame::look::LitPlan,
    base: &TerrainPlan,
    ranges: TileRanges<'_>,
) -> Result<LitAssembly, String> {
    use planet_frame::water::{plan_water, WaterRequest, WaterView};
    let mut plan = base.clone();
    plan.lit = Some(lit);
    // The water of the frame (ADR 0041, ADR 0051 point 6): decided by one query of the field W per new tile; the lakes (the baked water and
    // the live flood) answer under the live surface (REND-065): the CPU water is what the pass draws.
    let field = src.field;
    let surface = |d: planet_core::Vec3| field.height(d);
    let water = {
        let (look, liquids, lod, cache) = (&src.look.water, src.liquids, src.lod, &mut *caches.water);
        src.world.with_water_over(Some(&surface), |wf| {
            let req = WaterRequest {
                source: wf,
                map: &planet_core::cube::TangentWarp,
                liquids,
                look,
                lod,
                time_s: src.time_s,
                view: WaterView::Lit,
                cut: Some(field),
                lakes: src.world.lake_masks(),
            };
            plan_water(&req, cache, &plan)
        })?
    };
    if let Some(w) = water {
        plan.water = Some(w.map_err(|e| e.to_string())?);
    }
    // The rivers of the frame (REND-062): the plan is a lookup in the coverage cache, missing tiles are built off the frame path; a
    // coverage built over another source (another commit) is dropped with its cache.
    let mut river = None;
    if let Some(rs) = src.world.rivers() {
        if caches
            .river_cov
            .as_ref()
            .is_some_and(|c| std::sync::Arc::as_ptr(c.source()).cast::<()>() != std::sync::Arc::as_ptr(rs).cast::<()>())
        {
            *caches.river_cov = None;
        }
        let (share, sys) = (caches.river_share.clone(), caches.river_sys.clone());
        let cov = caches
            .river_cov
            .get_or_insert_with(|| crate::rivers::RiverCoverage::new(rs.clone(), crate::rivers::COVERAGE_CACHE_BYTES, share, sys));
        let t = std::time::Instant::now();
        let frame = cov.plan(&plan)?;
        river = Some(RiverStats {
            ns: u64::try_from(t.elapsed().as_nanos()).unwrap_or(u64::MAX),
            not_ready: frame.not_ready,
            cache_bytes: frame.cache_bytes,
            nodes: frame.plan.nodes.len(),
            dropped: frame.plan.dropped,
            reader_bytes: rs.reader().bytes(),
        });
        plan.rivers = Some(frame.plan);
    }
    // The fine-channel atlas (STRM-090): the nodes whose edge spans 12 to 48 cells of the plane read the plane's own cells; the nearest are built first.
    let mut atlas_frame = None;
    if let Some(readers) = src.world.channel_readers() {
        if caches.atlas.as_ref().is_some_and(|a| !a.serves(readers)) {
            *caches.atlas = None;
        }
        let (builds, share) = (caches.atlas_builds, caches.atlas_share.clone());
        let atlas = caches.atlas.get_or_insert_with(|| crate::atlasplan::RunAtlas::new(readers.clone(), builds, share));
        atlas_frame = Some(atlas.plan(&mut plan)?);
    }
    // The surface material part (REND-080, REND-094): after the water and the atlas.
    // A live drag of the table alone keeps the geometry epoch, so the material rules keep their per-tile caches (WDEF-022). The epoch is read
    // before the definition (as `WorldTerrain::field` does): a swap between the two reads gives an epoch older than the definition, never newer.
    let epoch = src.world.geometry_epoch();
    let def = src.world.definition();
    let body = planet_world_def::BodyId::PLANET;
    caches.material.bind_geometry(epoch);
    let rain = src.world.rain_map();
    match ranges {
        TileRanges::Renderer(lookup) => {
            caches.material.attach_with_ranges(&def, body, &src.look.surface_material, rain.as_ref(), &mut plan, lookup)?
        }
        TileRanges::Field { radius_m } => {
            caches.material.attach_with_field(&def, body, &src.look.surface_material, field, radius_m, rain.as_ref(), &mut plan)?
        }
    }
    // The cover part (REND-096, X2): the resident placement cells around the camera, after every other part; only with the feed on.
    if let Some(feed) = caches.cover.as_deref_mut() {
        plan.cover = Some(feed.plan(src, &base.camera)?);
    }
    Ok(LitAssembly { plan, river, atlas: atlas_frame })
}

/// The world's shared field of its current revision, with the cold build timed: a call that builds (not one that reads the cached `Arc`)
/// logs `field: revision R cold build N ms` (a timing line, no gate).
pub(crate) fn timed_field(
    world: &crate::worldfield::WorldTerrain,
) -> Result<std::sync::Arc<dyn planet_generators::height::HeightField>, String> {
    let started = std::time::Instant::now();
    let field = world.field()?;
    let ms = started.elapsed().as_secs_f64() * 1000.0;
    if ms >= COLD_FIELD_MIN_MS {
        eprintln!("field: revision {} cold build {ms:.1} ms", field.item_revision());
    }
    Ok(field)
}

/// A field call slower than this built the field (a cached `Arc` is returned in microseconds).
const COLD_FIELD_MIN_MS: f64 = 20.0;

#[cfg(test)]
mod tests {
    /// The app's sources outside this file, with comments, strings and test modules left in (a call in any of them would count).
    fn app_sources() -> Vec<(String, String)> {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut out = Vec::new();
        let mut stack = vec![dir];
        while let Some(d) = stack.pop() {
            for e in std::fs::read_dir(&d).expect("read src") {
                let p = e.expect("entry").path();
                if p.is_dir() {
                    stack.push(p);
                } else if p.extension().is_some_and(|x| x == "rs") {
                    let name = p.strip_prefix(env!("CARGO_MANIFEST_DIR")).expect("under the crate").to_string_lossy().replace('\\', "/");
                    out.push((name, std::fs::read_to_string(&p).expect("read source")));
                }
            }
        }
        out.sort();
        out
    }

    // spec: VIEW-038
    #[test]
    fn one_frame_step_begins_every_managed_frame() {
        let sources = app_sources();
        // A managed frame is begun only here: `ManagedLoop::begin_frame` and `begin_frame_strict` (the residency manager's own
        // `begin_frame` of the synchronous reference path is another type, reached as `manager.`).
        let mut begins = Vec::new();
        for (name, text) in &sources {
            for (i, line) in text.lines().enumerate() {
                let code = line.split("//").next().unwrap_or("");
                if (code.contains("managed.begin_frame") || code.contains(".begin_frame_strict(")) && name != "src/framestep.rs" {
                    begins.push(format!("{name}:{}: {}", i + 1, line.trim()));
                }
            }
        }
        assert!(begins.is_empty(), "managed frames begun outside framestep.rs (VIEW-038: one frame step):\n{}", begins.join("\n"));
        // Every loop over the real renderer runs the step: the window, the pipelined loop, the perf driver and the edit harness.
        for loop_file in ["src/window.rs", "src/pipelined.rs", "src/streamperf.rs", "src/editperf.rs"] {
            let text = &sources.iter().find(|(n, _)| n == loop_file).unwrap_or_else(|| panic!("{loop_file} missing")).1;
            assert!(text.contains("framestep::step("), "{loop_file} does not run framestep::step");
        }
        // The frames-in-flight wait and the submit exist once: in the step.
        for (name, text) in &sources {
            if name == "src/framestep.rs" {
                continue;
            }
            for (i, line) in text.lines().enumerate() {
                let code = line.split("//").next().unwrap_or("");
                assert!(
                    !code.contains(".fi.note_wait()") && !code.contains("fi.submit()") && !code.contains(".set_preview_of("),
                    "{name}:{}: a frames-in-flight wait, preview or submit outside the frame step: {}",
                    i + 1,
                    line.trim()
                );
            }
        }
    }

    // spec: VIEW-038
    #[test]
    fn one_assembly_makes_the_lit_plan_of_the_window_and_the_harness() {
        let sources = app_sources();
        // The water, river, atlas and cover plans of a frame are made only in `assemble_lit`.
        for (name, text) in &sources {
            if name == "src/framestep.rs" {
                continue;
            }
            for (i, line) in text.lines().enumerate() {
                let code = line.split("//").next().unwrap_or("");
                assert!(
                    !code.contains("plan_water(")
                        && !code.contains("RunAtlas::new(")
                        && !code.contains(".attach_with_ranges(")
                        && !code.contains("plan.cover = ")
                        && (name == "src/matplan.rs" || !code.contains("plan.rain = ")),
                    "{name}:{}: a lit-plan part assembled outside framestep::assemble_lit (VIEW-038): {}",
                    i + 1,
                    line.trim()
                );
            }
        }
        // The window and the lit perf harness both run it.
        for f in ["src/window.rs", "src/litperf.rs"] {
            let text = &sources.iter().find(|(n, _)| n == f).unwrap_or_else(|| panic!("{f} missing")).1;
            assert!(text.contains("framestep::assemble_lit("), "{f} does not run framestep::assemble_lit");
        }
    }
}
