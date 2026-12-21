//! The edit-to-visible perf scene (SPIKE-13, the M6 exit criterion): `test-render --perf --scene edit-latency`. One stamp is put into the
//! definition of a settled, still view of the streamed world; the scene times the edit to the first frame that shows it as a preview
//! (`PreviewStamp`, REND-033, target <= 16 ms) and to the first frame whose tiles are all exact again (target <= 300 ms for a stamp up to
//! 150 m, <= 1 s up to 500 m and at 1 m altitude), then takes the edit back and settles again. It drives the pipelined managed loop on the
//! real renderer (`pipelined::Rig`) with the real `WorldTerrain::set_definition`, `ManagedLoop::edit` and `set_preview`, as the editor
//! does (order: swap the definition, name the edited tiles, set the preview).
//!
//! Timing starts at the call of `set_definition` and ends when the GPU has finished the frame (the loop waits for it), so the numbers
//! include the footprint find, the plan, the refresh of the tiles, their generation, upload and the frame. A smoke run exercises the path
//! (one altitude, one radius, one repeat, 768x432, no gate) and is never a measurement.

use crate::framestep::{self, RigHost, RigParts};
use crate::pipelined::Rig;
use crate::worldfield::WorldTerrain;
use crate::{err, Options};
use planet_core::cube::{FaceMapping, TangentWarp};
use planet_core::{PlanetFixed, TileId, Vec3};
use planet_frame::managed::ManagedFrame;
use planet_frame::pipeline::DrawPlan;
use planet_frame::preview::preview_delta_on;
use planet_frame::{Camera, LodParams, TerrainRequest, TerrainView};
use planet_render::GpuContext;
use planet_world_def::footprint::Cap;
use planet_world_def::stamp::{BrushKind, Stamp, StampKind, Stroke};
use planet_world_def::{BodyId, ItemSpec, WorldDefinition, DEFAULT_ITEM_LAYER};
use std::collections::{BTreeMap, HashSet};
use std::io::Write;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The scene's name on the command line.
pub const SCENE: &str = "edit-latency";

/// A settle that has not happened within this long is an error, not a hang.
const SETTLE_LIMIT: Duration = Duration::from_secs(900);

/// How long the horizon jobs must have neither a bake in flight nor a start before an edit is made (TEST-066): longer than their settle window (1 s), so a
/// map waiting for its neighbourhood to settle has started by then.
const HORIZON_QUIET: Duration = Duration::from_millis(1_500);

/// Targets of the M6 exit criterion (SPIKE-13): the preview, and the exact tiles for a stamp up to 150 m, up to 500 m and at 1 m altitude.
pub const PREVIEW_BUDGET_MS: f64 = 16.0;
pub const EXACT_BUDGET_SMALL_MS: f64 = 300.0;
pub const EXACT_BUDGET_LARGE_MS: f64 = 1000.0;

/// The altitudes above the ground and the stamp radii of a measured run; a smoke run takes the first radius at 200 m.
pub const ALTITUDES_M: [f64; 3] = [1.0, 200.0, 2000.0];
pub const RADII_M: [f64; 3] = [50.0, 150.0, 500.0];
/// The brush cases (TEST-042, the revisit trigger of the parked coarse-first refinement): one raise stroke of [`BRUSH_POINTS`] points at these
/// radii and altitudes. A smoke run takes the first radius at 200 m.
pub const BRUSH_RADII_M: [f64; 2] = [150.0, 1000.0];
pub const BRUSH_ALTITUDES_M: [f64; 2] = [200.0, 2000.0];
pub const BRUSH_POINTS: usize = 20;
/// The numbers of active preview stamps the preview cost is measured with (TEST-042): none, a few and the cap.
pub const PREVIEW_COST_COUNTS: [usize; 3] = [0, 8, planet_frame::preview::MAX_PREVIEW_STAMPS];
/// The regional cases (TEST-044): a stamp of these radii seen from these altitudes. 50 km is the owner's regional scale, but an item reaches
/// one cell edge at most (`CELL_EDGE_M`, 40 km), so the largest stamp is the largest an item can be. A smoke run leaves them out.
pub const REGIONAL_RADII_M: [f64; 2] = [5_000.0, planet_world_def::cells::CELL_EDGE_M];
pub const REGIONAL_ALTITUDES_M: [f64; 2] = [2_000.0, 20_000.0];
/// The line and region cases (TEST-044): a ridge of this length and a region of this side, at these altitudes.
pub const LINE_LENGTH_M: f64 = 5_000.0;
pub const REGION_SIDE_M: f64 = 2_000.0;
pub const LINE_ALTITUDES_M: [f64; 2] = [200.0, 2_000.0];
/// The surface types of the region case: `from` is in the world before the edit, `to` is the edit (rock to forest).
const REGION_TYPE_FROM: f64 = 0.0;
const REGION_TYPE_TO: f64 = 4.0;
/// The layer of the brush cases' item.
pub const BRUSH_LAYER: &str = "brush";
/// Repeats of each case (the median is reported).
pub const REPEATS: usize = 3;

/// Whether `--scene NAME` is this scene.
pub fn is_edit_scene(name: &str) -> bool {
    name == SCENE
}

/// The budget of the exact tiles for a stamp of `radius_m` seen from `altitude_m`.
pub fn exact_budget_ms(radius_m: f64, altitude_m: f64) -> f64 {
    if radius_m <= 150.0 && altitude_m > 1.5 {
        EXACT_BUDGET_SMALL_MS
    } else {
        EXACT_BUDGET_LARGE_MS
    }
}

/// The stamp of a case: a hill whose height is a fifth of its radius up to 100 m, at the place the scripted views look at (latitude 20,
/// longitude 30), `reach_m` the radius.
pub fn case_stamp(radius_m: f64) -> ItemSpec {
    let (la, lo) = (20f64.to_radians(), 30f64.to_radians());
    let at = Vec3::from_lat_lon(la, lo);
    let height = (0.2 * radius_m).min(100.0);
    ItemSpec {
        id: 1,
        layer: DEFAULT_ITEM_LAYER.into(),
        priority: 0,
        dir: at,
        content_hash: 0,
        reach_m: radius_m,
        max_delta_m: height * 1.5,
        stamp: None,
    }
    .with_stamp(Stamp::new(StampKind::Hill, [height, 0.0, 0.0]))
}

/// The place the scripted views look at (latitude 20, longitude 30).
pub(crate) fn case_centre() -> Vec3 {
    let (la, lo) = (20f64.to_radians(), 30f64.to_radians());
    Vec3::from_lat_lon(la, lo)
}

/// The brush case of radius `radius_m` on a planet of `planet_radius_m`: one raise stroke of [`BRUSH_POINTS`] points a quarter of the radius
/// apart (what a drag is resampled to), running east and centred on the place the views look at, as one brush item in [`BRUSH_LAYER`]: the
/// anchor is the first point, the reach holds the stroke and its radius, the bound is the strength (a fifth of the radius up to 100 m, the
/// height of the hill case). Returns the item and the centre of the stroke, which the camera looks at.
pub fn case_brush(radius_m: f64, planet_radius_m: f64) -> (ItemSpec, Vec3) {
    let at = case_centre();
    let north = Vec3::new(0.0, 0.0, 1.0);
    let east = north.cross(at).normalized();
    let spacing = 0.25 * radius_m;
    let points: Vec<Vec3> = (0..BRUSH_POINTS)
        .map(|k| {
            let along = (k as f64 - 0.5 * (BRUSH_POINTS - 1) as f64) * spacing / planet_radius_m;
            (at * libm::cos(along) + east * libm::sin(along)).normalized()
        })
        .collect();
    let strength = (0.2 * radius_m).min(100.0);
    let far = planet_radius_m * planet_frame_angle(points[0], points[BRUSH_POINTS - 1]);
    let stroke = Stroke { kind: BrushKind::Raise, radius_m, strength_m: strength, target_m: None, points: points.clone() };
    let spec = ItemSpec {
        id: 1,
        layer: BRUSH_LAYER.into(),
        priority: 0,
        dir: points[0],
        content_hash: 0,
        reach_m: far + radius_m + 2.0,
        max_delta_m: strength,
        stamp: None,
    }
    .with_stamp(Stamp::new(StampKind::Brush, [0.0; 3]).with_strokes(&[stroke]));
    (spec, at)
}

/// What the preview costs a frame with `stamps` active stamps (TEST-042): the nodes they flag, the median GPU time of the frame from the
/// timestamp queries when the device has them, the median wall time until the GPU finished it, and how many renders were timed.
#[derive(Clone, Debug, PartialEq)]
pub struct PreviewCost {
    pub altitude_m: f64,
    pub stamps: usize,
    pub flagged_nodes: usize,
    pub nodes: usize,
    pub gpu_ms: Option<f64>,
    pub wall_ms: f64,
    pub renders: usize,
}

/// The preview cost table (markdown): per altitude and number of active stamps, the flagged nodes of the plan, the GPU time and the wall time.
pub fn preview_cost_table(rows: &[PreviewCost]) -> String {
    let mut s = String::from(
        "| altitude | active stamps | flagged nodes / nodes | GPU ms (median) | wall ms (median) | renders |\n|---|---|---|---|---|---|\n",
    );
    for r in rows {
        s += &format!(
            "| {} m | {} | {} / {} | {} | {:.2} | {} |\n",
            r.altitude_m,
            r.stamps,
            r.flagged_nodes,
            r.nodes,
            r.gpu_ms.map_or("-".to_string(), |g| format!("{g:.3}")),
            r.wall_ms,
            r.renders
        );
    }
    s
}

/// `count` hill preview stamps of reach `reach_m` in a row east of `at`, a third of a reach apart: a worst case for the vertex stage, which
/// evaluates every active stamp at every vertex of every flagged node.
pub fn cost_stamps(at: Vec3, count: usize, reach_m: f64, planet_radius_m: f64) -> Vec<planet_frame::preview::PreviewStamp> {
    let east = Vec3::new(0.0, 0.0, 1.0).cross(at).normalized();
    (0..count)
        .map(|k| {
            let along = (k as f64 - 0.5 * count as f64) * reach_m / 3.0 / planet_radius_m;
            planet_frame::preview::PreviewStamp {
                sign: 1,
                kind: StampKind::Hill,
                amount_m: 20.0,
                dir: (at * libm::cos(along) + east * libm::sin(along)).normalized(),
                reach_m,
                max_delta_m: 20.0,
            }
        })
        .collect()
}

/// The preview cost on the settled rig for the view `req` looking at `at`: for each of [`PREVIEW_COST_COUNTS`] stamps the transient preview
/// is set, the frame is planned and drawn, and the plan is rendered `renders` times with the GPU waited for (`TerrainRenderer::render`, timed).
fn measure_preview_cost(
    h: &mut Harness<'_>,
    req: &TerrainRequest,
    at: Vec3,
    planet_radius_m: f64,
    altitude_m: f64,
    renders: usize,
    smoke: bool,
) -> Result<Vec<PreviewCost>, String> {
    let mut rows = Vec::new();
    for &count in &PREVIEW_COST_COUNTS {
        h.rig.managed.set_transient_preview(cost_stamps(at, count, 400.0, planet_radius_m));
        let mut frame = h.step(req)?;
        for _ in 0..if smoke { 1 } else { 3 } {
            frame = h.step(req)?;
        }
        h.rig.fi.retire_to(h.rig.renderer.wait_oldest(h.ctx));
        let plan = frame.pipeline.draw.plan.clone();
        let (mut gpu, mut wall) = (Vec::new(), Vec::new());
        for _ in 0..renders {
            let (timing, _) = h.rig.renderer.render(h.ctx, &plan, true).map_err(|e| format!("preview cost render: {e:?}"))?;
            gpu.extend(timing.gpu_ms);
            wall.push(timing.total_ms);
        }
        rows.push(PreviewCost {
            altitude_m,
            stamps: count,
            flagged_nodes: plan.nodes.iter().filter(|n| n.preview).count(),
            nodes: plan.nodes.len(),
            gpu_ms: median(gpu),
            wall_ms: median(wall).unwrap_or(0.0),
            renders,
        });
    }
    h.rig.managed.set_transient_preview(Vec::new());
    h.settle(req, if smoke { 2 } else { 5 })?;
    Ok(rows)
}

/// An item of the case view for the scene: at `centre_deg` (latitude, longitude), in `layer`, with its points in degrees.
fn case_item(
    id: u128,
    layer: &str,
    kind: &str,
    params: &[(&str, f64)],
    points: Vec<(f64, f64)>,
    reach_m: f64,
) -> planet_world_def::item::Item {
    planet_world_def::item::Item {
        id,
        body: BodyId::PLANET,
        surface: planet_world_def::item::DEFAULT_SURFACE.to_string(),
        layer: layer.to_string(),
        priority: 0,
        kind: kind.to_string(),
        anchor: planet_world_def::item::Anchor { latitude_deg: points[0].0, longitude_deg: points[0].1, height_m: 0.0, heading_deg: 0.0 },
        reach_m,
        max_delta_m: params.iter().find(|(k, _)| *k == "amount_m").map_or(0.0, |(_, v)| 1.5 * v),
        params: params.iter().map(|(k, v)| ((*k).to_string(), *v)).collect(),
        base_hash: 0,
        generator_version: 0,
        stage_version: 0,
        name: None,
        notes: None,
        points,
        group: None,
        part: None,
        mask_layer: None,
        strokes: Vec::new(),
    }
}

/// Degrees of longitude and latitude that are `east_m` and `north_m` metres at the view's place (latitude 20, longitude 30).
fn view_degrees(east_m: f64, north_m: f64, planet_radius_m: f64) -> (f64, f64) {
    let lat = 20.0f64;
    (lat + (north_m / planet_radius_m).to_degrees(), 30.0 + (east_m / (planet_radius_m * libm::cos(lat.to_radians()))).to_degrees())
}

/// The ridge case: one straight ridge of [`LINE_LENGTH_M`] running east, centred on the place the views look at (17 points, so a point
/// every 312.5 m), 30 m high and 200 m of half-width. Returns the item's spec and the centre the camera looks at.
pub fn case_ridge(planet_radius_m: f64) -> (ItemSpec, Vec3) {
    let points: Vec<(f64, f64)> =
        (0..17).map(|k| view_degrees((f64::from(k) - 8.0) * LINE_LENGTH_M / 16.0, 0.0, planet_radius_m)).collect();
    let item = case_item(3, "stamps", "ridge", &[("amount_m", 30.0), ("width_m", 200.0)], points, LINE_LENGTH_M + 200.0 + 2.0);
    (item.spec(), case_centre())
}

/// The region case: a square of [`REGION_SIDE_M`] centred on the place the views look at, in the layer `regions`, labelling only (mode 0) and
/// of surface type `surface_type`. The case puts the rock one in the world first and edits it to the forest one. Returns the spec and the centre.
pub fn case_region(surface_type: f64, planet_radius_m: f64) -> (ItemSpec, Vec3) {
    let h = REGION_SIDE_M / 2.0;
    let points: Vec<(f64, f64)> = [(-h, -h), (h, -h), (h, h), (-h, h)].iter().map(|(e, n)| view_degrees(*e, *n, planet_radius_m)).collect();
    let item = case_item(
        4,
        "regions",
        "region",
        &[("surface_type", surface_type), ("mask_mode", 0.0)],
        points,
        REGION_SIDE_M * std::f64::consts::SQRT_2 + 2.0,
    );
    (item.spec(), case_centre())
}

/// The angle in radians between two unit directions.
fn planet_frame_angle(a: Vec3, b: Vec3) -> f64 {
    a.angle_to(b)
}

/// A camera `altitude_m` above the ground at ground distance `rho_m` from `at`, looking at the stamp's centre.
pub fn camera_for(at: Vec3, ground: &dyn Fn(Vec3) -> f64, radius_m: f64, rho_m: f64, altitude_m: f64, aspect: f64) -> Camera {
    let north = Vec3::new(0.0, 0.0, 1.0);
    let t1 = (north - at * north.dot(at)).normalized();
    let a = rho_m / radius_m;
    let dir = (at * libm::cos(a) + t1 * libm::sin(a)).normalized();
    let position = PlanetFixed(dir * (radius_m + ground(dir) + altitude_m));
    let target = at * (radius_m + ground(at));
    Camera { position, forward: (target - position.0).normalized(), up: dir, fov_y_rad: 60f64.to_radians(), aspect, near_m: 0.1 }
}

/// What one run of a case measured.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CaseRun {
    /// The edit to the first frame that shows the preview, GPU finished (`None`: no node was previewed).
    pub preview_ms: Option<f64>,
    /// The edit to the first all-exact frame, GPU finished (`None`: not within the limit).
    pub exact_ms: Option<f64>,
    pub resident: usize,
    pub refreshed: usize,
    pub previewed_nodes_max: usize,
    pub frames: usize,
    /// Where the time of the run went (the attribution of the preview and the exact time, M6 plan E1/E3).
    pub stages: Stages,
    /// The refreshed set by level: how many of the tiles the edit named the plan drew, and at how many levels the stamp's largest change
    /// is below the sample spacing (the change cannot show there).
    pub levels: Vec<LevelRow>,
    /// The first frames after the edit: (ms from set_definition, frame ms, tiles refreshed, jobs in flight, tiles waiting for an upload).
    pub trace: Vec<[f64; 5]>,
    /// The refresh jobs of the case that ended last, by tile (queued behind the streamer, waited for a worker, ran, ended at, jobs beside it).
    pub stragglers: Vec<String>,
}

/// The tiles the edit named at one level (the refreshed set's breakdown, M6 plan E1).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LevelRow {
    pub level: u8,
    pub found: usize,
    /// Of `found`, the tiles the plan drawn before the edit contains (the rest were resident only).
    pub drawn: usize,
    /// The worst-case sample spacing of the level, metres (`LodParams::sample_spacing`).
    pub spacing_m: f64,
    /// Of `found`, the tiles at a level whose spacing is above the stamp's `max_delta_m`.
    pub below_spacing: usize,
}

/// The breakdown of the edit's find by level, against the tiles of the plan that was drawn and the stamp's largest change.
pub fn level_rows(found: &[TileId], drawn: &HashSet<TileId>, lod: &LodParams, max_delta_m: f64) -> Vec<LevelRow> {
    let mut by: BTreeMap<u8, LevelRow> = BTreeMap::new();
    for t in found {
        let level = t.level();
        let row = by.entry(level).or_insert_with(|| LevelRow { level, spacing_m: lod.sample_spacing(level), ..Default::default() });
        row.found += 1;
        row.drawn += usize::from(drawn.contains(t));
        row.below_spacing += usize::from(row.spacing_m > max_delta_m);
    }
    by.into_values().collect()
}

/// The refreshed set of the first run of each case: per case and level, the tiles named, drawn, resident only and below the spacing.
pub fn levels_table(rows: &[CaseRow]) -> String {
    let mut s = String::from(
        "| altitude | stamp radius | level | spacing m | named | drawn | resident only | change below spacing |\n|---|---|---|---|---|---|---|---|\n",
    );
    for r in rows {
        let Some(run) = r.runs.first() else { continue };
        for l in &run.levels {
            s += &format!(
                "| {} m | {} | {} | {:.3} | {} | {} | {} | {} |\n",
                r.altitude_m,
                r.radius_label(),
                l.level,
                l.spacing_m,
                l.found,
                l.drawn,
                l.found - l.drawn,
                l.below_spacing
            );
        }
    }
    s
}

/// The stages of one run, each in milliseconds from the call of `set_definition` unless it says it is a duration: the instants are taken
/// at the end of the frame that first shows the stage (before the GPU wait), so they are exact to one frame. `None`: the stage did not
/// happen in the run.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stages {
    /// Durations of the three calls of the edit, in the editor's order: `set_definition`, `ManagedLoop::edit`, `set_preview` with the
    /// `preview_delta` that makes its argument.
    pub set_definition_ms: f64,
    pub edit_ms: f64,
    pub preview_call_ms: f64,
    /// The first frame after the edit that delivered a plan: its instant, and the worker's own time for it (a duration).
    pub plan_delivered_ms: Option<f64>,
    pub plan_worker_ms: Option<f64>,
    /// The first frame after the edit that delivered the residency set R.
    pub residency_delivered_ms: Option<f64>,
    /// The first frame in which a tile job had been handed to the spawner since the edit.
    pub first_dispatch_ms: Option<f64>,
    /// The frame in which half of the refresh requests, and all of them, had completed (the streamer's `refreshed` counter), if the
    /// count reached them (a refresh whose job was cancelled and loaded again counts when it completes).
    pub half_refreshed_ms: Option<f64>,
    pub all_refreshed_ms: Option<f64>,
    /// The first frame in which nothing waited for an upload (the new tiles were written).
    pub uploaded_ms: Option<f64>,
    /// The median wall time of the frames of the run (a duration): the pacing and the frame cost inside every instant above.
    pub frame_median_ms: f64,
    /// The footprint find of the edit (`planet_editor::feed::edited_tiles`, what the editor runs), a duration inside `edit_ms`.
    pub find_ms: f64,
    /// The first frame after the edit whose draw plan is exact (`DrawKind::Exact`: every drawn tile has the plan's key), which may come
    /// before the idle frame `exact_ms` waits for (the refreshes of tiles nothing draws).
    pub drawn_exact_ms: Option<f64>,
    /// The refresh settle window of the run in milliseconds (ADR 0072) and the pre-emption counts of the run (STRM-031): refreshes that found
    /// theirs waiting, running jobs a refresh stopped, results dropped before they were made resident.
    pub settle_ms: u64,
    pub coalesced: u64,
    pub cancelled: u64,
    pub dropped: u64,
    /// The horizon maps the edit touched (a run with the horizon jobs): per map the chunk and the milliseconds from `set_definition` to the
    /// first landing after it (`None`: it had not landed when the run stopped waiting). `None` without the jobs.
    pub horizon: Option<Vec<(planet_generators::chunkfield::ChunkKey, Option<f64>, f64)>>,
    /// The horizon bakes after the edit, one line each with the start, the end and the step times (see `horizon_diag`).
    pub horizon_diag: Option<String>,
}

/// What a case edits: a hill stamp, or a brush stroke (TEST-042).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaseKind {
    Stamp,
    Brush,
    /// One ridge of [`LINE_LENGTH_M`] (TEST-044).
    Line,
    /// One region of [`REGION_SIDE_M`] whose surface type changes (TEST-044).
    Region,
}

/// One row of the report: a case with its repeats.
#[derive(Clone, Debug, PartialEq)]
pub struct CaseRow {
    pub kind: CaseKind,
    pub altitude_m: f64,
    pub radius_m: f64,
    pub runs: Vec<CaseRun>,
}

/// The median of the values that exist (`None` when none does).
pub fn median(mut v: Vec<f64>) -> Option<f64> {
    if v.is_empty() {
        return None;
    }
    v.sort_by(f64::total_cmp);
    Some(v[v.len() / 2])
}

impl CaseRow {
    /// The radius as the tables print it: `150 m` for a stamp, `150 m brush` for a brush stroke.
    pub fn radius_label(&self) -> String {
        match self.kind {
            CaseKind::Stamp => format!("{} m", self.radius_m),
            CaseKind::Brush => format!("{} m brush", self.radius_m),
            CaseKind::Line => format!("{} m ridge", self.radius_m),
            CaseKind::Region => format!("{} m region", self.radius_m),
        }
    }

    /// Whether the verdict reads the budgets: the regional stamps (over 1 km), the ridge and the region are only recorded (the owner sets a
    /// number after measuring, TEST-044).
    pub fn gated(&self) -> bool {
        matches!(self.kind, CaseKind::Stamp | CaseKind::Brush) && self.radius_m <= 1_000.0
    }

    pub fn preview_median(&self) -> Option<f64> {
        median(self.runs.iter().filter_map(|r| r.preview_ms).collect())
    }

    pub fn exact_median(&self) -> Option<f64> {
        median(self.runs.iter().filter_map(|r| r.exact_ms).collect())
    }

    /// The edit to the first frame whose draw plan is exact: "exact" of the M6 criterion (ADR 0072: every tile the plan draws is exact).
    pub fn drawn_exact_median(&self) -> Option<f64> {
        median(self.runs.iter().filter_map(|r| r.stages.drawn_exact_ms).collect())
    }

    /// `ok` or `OVER` against the budgets; a row with no frame that showed the preview is judged on the exact time alone and says
    /// `(no preview)`; `no result` when a run produced no exact frame.
    pub fn verdict(&self) -> &'static str {
        if !self.gated() {
            return "recorded";
        }
        match (self.preview_median(), self.drawn_exact_median()) {
            (Some(p), Some(e)) if p <= PREVIEW_BUDGET_MS && e <= exact_budget_ms(self.radius_m, self.altitude_m) => "ok",
            (Some(_), Some(_)) => "OVER",
            (None, Some(e)) if e <= exact_budget_ms(self.radius_m, self.altitude_m) => "ok (no preview)",
            (None, Some(_)) => "OVER (no preview)",
            _ => "no result",
        }
    }
}

/// The loaded verdicts of the gated rows (BUILD-031, BUILD-032): the preview and the drawn-exact times as unpinned CPU times against their budgets.
/// Empty in a quiet session. The M6 verdict column of the table stays as it is.
pub fn loaded_section(rows: &[CaseRow], validity: &planet_perf::gate::Validity) -> String {
    if validity.load.is_none() {
        return String::new();
    }
    let mut s = String::from(
        "\nloaded verdicts (BUILD-031; the verdict column above is the quiet rule):\n\n| altitude | stamp radius | reading | ms | budget ms | loaded verdict |\n|---|---|---|---|---|---|\n",
    );
    for r in rows.iter().filter(|r| r.gated()) {
        let mut line = |name: &str, v: Option<f64>, budget: f64| {
            if let Some(v) = v {
                let judged = planet_perf::loaded::loaded_verdict(planet_perf::loaded::Kind::Cpu { pinned: false }, v, budget);
                s += &format!("| {} m | {} | {name} | {v:.1} | {budget} | {} |\n", r.altitude_m, r.radius_label(), judged.text());
            }
        };
        line("preview", r.preview_median(), PREVIEW_BUDGET_MS);
        line("drawn exact", r.drawn_exact_median(), exact_budget_ms(r.radius_m, r.altitude_m));
    }
    s
}

/// The report table (markdown): one row per case, medians over the repeats, budgets named.
pub fn table(rows: &[CaseRow]) -> String {
    let mut s = String::from(
        "| altitude | stamp radius | preview ms (budget 16) | drawn exact ms (budget) | tiles refreshed / resident | previewed nodes (max) | repeats | verdict |\n|---|---|---|---|---|---|---|---|\n",
    );
    let cell = |v: Option<f64>| v.map_or("-".to_string(), |x| format!("{x:.1}"));
    for r in rows {
        let last = r.runs.last().cloned().unwrap_or_default();
        s += &format!(
            "| {} m | {} | {} | {} ({}) | {} / {} | {} | {} | {} |\n",
            r.altitude_m,
            r.radius_label(),
            cell(r.preview_median()),
            cell(r.drawn_exact_median()),
            if r.gated() { format!("{}", exact_budget_ms(r.radius_m, r.altitude_m)) } else { "recorded".to_string() },
            last.refreshed,
            last.resident,
            r.runs.iter().map(|x| x.previewed_nodes_max).max().unwrap_or(0),
            r.runs.len(),
            r.verdict()
        );
    }
    s
}

/// The attribution table (markdown): per case the median over the repeats of every stage, in milliseconds from `set_definition` (the
/// three calls and the frame median are durations).
pub fn stages_table(rows: &[CaseRow]) -> String {
    let mut s = String::from(
        "| altitude | stamp radius | set_definition call | edit call | preview call | plan delivered (worker ms) | R delivered | first job dispatched | half refreshed | all refreshed | uploaded | preview | all exact | frame median | find call | drawn exact | settle ms | coalesced | cancelled | dropped |\n|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|\n",
    );
    let cell = |v: Option<f64>| v.map_or("-".to_string(), |x| format!("{x:.1}"));
    for r in rows {
        let pick = |f: &dyn Fn(&CaseRun) -> Option<f64>| median(r.runs.iter().filter_map(f).collect());
        let (plan, worker) = (pick(&|x| x.stages.plan_delivered_ms), pick(&|x| x.stages.plan_worker_ms));
        s += &format!(
            "| {} m | {} | {} | {} | {} | {} ({}) | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} |\n",
            r.altitude_m,
            r.radius_label(),
            cell(pick(&|x| Some(x.stages.set_definition_ms))),
            cell(pick(&|x| Some(x.stages.edit_ms))),
            cell(pick(&|x| Some(x.stages.preview_call_ms))),
            cell(plan),
            cell(worker),
            cell(pick(&|x| x.stages.residency_delivered_ms)),
            cell(pick(&|x| x.stages.first_dispatch_ms)),
            cell(pick(&|x| x.stages.half_refreshed_ms)),
            cell(pick(&|x| x.stages.all_refreshed_ms)),
            cell(pick(&|x| x.stages.uploaded_ms)),
            cell(r.preview_median()),
            cell(r.exact_median()),
            cell(pick(&|x| Some(x.stages.frame_median_ms))),
            cell(pick(&|x| Some(x.stages.find_ms))),
            cell(pick(&|x| x.stages.drawn_exact_ms)),
            pick(&|x| Some(x.stages.settle_ms as f64)).map_or("-".to_string(), |v| format!("{v:.0}")),
            pick(&|x| Some(x.stages.coalesced as f64)).map_or("-".to_string(), |v| format!("{v:.0}")),
            pick(&|x| Some(x.stages.cancelled as f64)).map_or("-".to_string(), |v| format!("{v:.0}")),
            pick(&|x| Some(x.stages.dropped as f64)).map_or("-".to_string(), |v| format!("{v:.0}")),
        );
    }
    s
}

struct Harness<'a> {
    ctx: &'a GpuContext,
    rig: Rig,
    iteration: u64,
    /// The tiles the last frame's plan drew.
    drawn: HashSet<TileId>,
    /// How long a settle may take before it is an error (a smoke run is short, so a hang names itself instead of waiting for the runner).
    settle_limit: Duration,
    /// The refresh settle window of the run (ADR 0072), for the report.
    settle_ms: u64,
    /// What the horizon step counted (the announcements of item changes, TEST-058).
    counters: crate::horizonstep::FeatureCounters,
    /// The world whose horizon jobs run (the default since the owner's fallback, STRM-064), and the maps that landed since the log was cleared.
    horizon_world: Option<Arc<WorldTerrain>>,
    horizon_landed: Vec<(Instant, planet_generators::chunkfield::ChunkKey)>,
    /// The chunks the horizon jobs were asked for in the last frame (the same tiles and truncation as the jobs see).
    horizon_wanted: Vec<(planet_generators::chunkfield::ChunkKey, f64)>,
    /// The horizon jobs the last frame started (0 once the wave is over, see `settle_horizon`).
    horizon_started: usize,
}

impl RigHost for Harness<'_> {
    fn parts(&mut self) -> RigParts<'_> {
        RigParts { ctx: self.ctx, rig: &mut self.rig, coarse: None }
    }
}

impl Harness<'_> {
    /// One frame of the loop: the managed frame, the GPU wait at the frames-in-flight bound, the submit.
    fn step(&mut self, req: &TerrainRequest) -> Result<planet_frame::managed::ManagedFrame, String> {
        self.iteration += 1;
        let iteration = self.iteration;
        // The window's frame step (VIEW-038), strict: a refused plan ends the run.
        let out = framestep::step(
            self,
            framestep::Request::Fixed(req),
            framestep::Refusal::Strict,
            Some(iteration),
            |h: &mut Self, frame: &ManagedFrame, _| {
                if let Some(world) = &h.horizon_world {
                    let tiles: Vec<TileId> = frame.pipeline.draw.plan.nodes.iter().map(|n| n.tile).collect();
                    h.horizon_wanted = world.horizon_wanted(&tiles, req.camera.position);
                    let update = world.horizon_frame(&tiles, req.camera.position);
                    h.horizon_started = update.started;
                    let now = Instant::now();
                    h.horizon_landed.extend(update.landed.iter().map(|k| (now, *k)));
                }
                Ok(framestep::Flow::Draw)
            },
            framestep::unlit,
            |h: &mut Self, draw: &DrawPlan, _| {
                h.drawn = draw.plan.nodes.iter().map(|n| n.tile).collect();
                Ok(framestep::Submit::Queue)
            },
        )?;
        Ok(out.frame)
    }

    /// Whether nothing is left to do: the plan is the exact one, nothing generates, nothing waits for an upload.
    fn idle(&self, frame: &planet_frame::managed::ManagedFrame) -> bool {
        crate::editwin::exact_and_idle(&self.rig.managed, frame)
    }

    /// Frames with the camera still until the horizon jobs are quiet (a no-op without them): no bake in flight and none started for longer than the jobs'
    /// settle window, so an edit that follows is not made during the wave of bakes the last edit, the revert or the first view started (TEST-066).
    /// Returns the seconds it took.
    fn settle_horizon(&mut self, req: &TerrainRequest) -> Result<f64, String> {
        let Some(world) = self.horizon_world.clone() else { return Ok(0.0) };
        let started = Instant::now();
        let mut quiet_since: Option<Instant> = None;
        loop {
            self.step(req)?;
            let busy = world.horizon_in_flight() > 0 || self.horizon_started > 0;
            if busy {
                quiet_since = None;
            } else if horizon_quiet_over(&mut quiet_since, Instant::now()) {
                return Ok(started.elapsed().as_secs_f64());
            }
            if started.elapsed() > Duration::from_secs(600) {
                return Err(format!(
                    "the horizon jobs were not quiet in 600 s: {} in flight, {} started in the last frame",
                    world.horizon_in_flight(),
                    self.horizon_started
                ));
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// Frames with the camera still until `calm` consecutive idle frames.
    fn settle(&mut self, req: &TerrainRequest, calm: usize) -> Result<f64, String> {
        let limit = self.settle_limit;
        let started = Instant::now();
        let mut quiet = 0;
        loop {
            let frame = self.step(req)?;
            quiet = if self.idle(&frame) { quiet + 1 } else { 0 };
            if quiet >= calm {
                return Ok(started.elapsed().as_secs_f64());
            }
            if started.elapsed() > limit {
                return Err(format!(
                    "did not settle in {} s after {} frames: kind {:?}, substituted {}, blank {}, unfinished jobs {}, plan worker busy {}, pending {}",
                    limit.as_secs(),
                    self.iteration,
                    frame.pipeline.draw.kind,
                    frame.pipeline.draw.substituted,
                    frame.pipeline.draw.blank,
                    self.rig.managed.manager().streamer().unfinished_jobs(),
                    self.rig.managed.pipeline().worker().busy(),
                    self.rig.managed.pending().len()
                ));
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}

/// The nodes a frame draws in place of the plan's own (a resident tile of another key, or an ancestor standing in) with what keeps each from
/// becoming exact (edit-stale-diagnostics): the tile, the key the plan wants against the key resident, whether the edit named it for refresh,
/// and the streamer's state of it. At most 16 lines.
fn substituted_report(h: &Harness<'_>, world: &WorldTerrain, frame: &planet_frame::managed::ManagedFrame, refreshed: &[TileId]) -> String {
    use planet_frame::terrain::TileState;
    let Ok(field) = world.field() else { return String::new() };
    let streamer = h.rig.managed.manager().streamer();
    let resident = h.rig.managed.resident();
    let cells = frame.pipeline.draw.plan.cells;
    let lines: Vec<String> = frame
        .pipeline
        .draw
        .plan
        .nodes
        .iter()
        .filter(|n| {
            matches!(n.state, TileState::Stale | TileState::Previewed | TileState::StandIn)
                && !(n.state == TileState::Previewed && n.transient_only)
        })
        .take(16)
        .map(|n| {
            let wanted = planet_generators::mesh::mesh_key_field(field.as_ref(), &TangentWarp, n.tile, cells, world.radius_m());
            format!(
                "
  {:?} face {} level {} ({}, {}): wanted key {wanted:#018x}, resident {}, in the edit's refresh list {}, streamer {:?}",
                n.state,
                n.tile.face().0,
                n.tile.level(),
                n.tile.x(),
                n.tile.y(),
                resident.get(&n.tile).map_or("none".to_string(), |r| format!("{:#018x}", r.mesh_key)),
                refreshed.contains(&n.tile),
                streamer.tile_report(n.tile)
            )
        })
        .collect();
    if lines.is_empty() {
        String::new()
    } else {
        format!("; substituted nodes:{}", lines.concat())
    }
}

/// The resident tiles the stamp's reach touches: the edit's find as the editor makes it (`planet_editor::feed::edited_tiles`), what
/// `ManagedLoop::edit` is given.
fn found_tiles(def: &WorldDefinition, stamp: &ItemSpec, resident: &[TileId], radius_m: f64) -> Vec<TileId> {
    let affected = [planet_editor::commands::Affected {
        body: BodyId::PLANET,
        dir: stamp.dir,
        reach_m: stamp.reach_m,
        brush: stamp.stamp.clone().map(std::sync::Arc::new),
    }];
    planet_editor::feed::edited_tiles_reading(&affected, BodyId::PLANET, resident, radius_m, &TangentWarp, &|t| {
        crate::editwin::reads_summary(def, BodyId::PLANET, t)
    })
}

/// Items of `layer` near the stamp, for the preview delta (the whole body would be the same list: only stamps that differ count).
fn items_near(def: &WorldDefinition, layer: &str, at: Vec3) -> Vec<planet_world_def::footprint::FootprintItem> {
    def.footprint_items_cap(BodyId::PLANET, layer, Cap { centre: at, angle: core::f64::consts::PI }).unwrap_or_default()
}

/// The preview stamps the editor sets for the edit of `stamp` from `before` to `edited`, seen from `camera` on a body of `planet_radius_m`:
/// the footprint delta with the brushes (VIEW-036), so a brush stroke is previewed as its chain of stamps as in the editor.
/// Plans the case view of `altitude_m` on the CPU over the world of `o` with the pair's parameters and with the parameters of `generate --plan-check`, and says
/// how deep each plan goes and how many nodes it holds back (ADR 0074): tells whether a plan stops short because of the harness or because of the field.
pub fn plan_probe(o: &Options, altitude_m: f64, site: Option<(f64, f64)>) -> Result<String, String> {
    let world = crate::streamperf::open_world(o, false)?;
    let planet_m = world.radius_m();
    let field = world.field()?;
    let mut case = cases_at(altitude_m, true, planet_m).into_iter().next().ok_or("no case")?;
    if let Some((lat, lon)) = site {
        case.centre = Vec3::from_lat_lon(lat.to_radians(), lon.to_radians());
    }
    let ground = |d: Vec3| field.height(d);
    let rho = (1.5 * case.size_m).max(200.0);
    let mut out = String::new();
    // (label, viewport height px, tau px, max_height_m)
    let variants = [
        ("pair: 432 px, tau 6, max |h| + 200 m", 432.0, o.tau, field.max_abs_height_m() + 200.0),
        ("720 px, tau 6, max |h|", 720.0, o.tau, field.max_abs_height_m()),
        ("1080 px, tau 6, max |h|", 1080.0, o.tau, field.max_abs_height_m()),
        ("1440 px, tau 6, max |h|", 1440.0, o.tau, field.max_abs_height_m()),
        ("432 px, tau 4.5, max |h|", 432.0, 4.5, field.max_abs_height_m()),
        ("plan-check: 1080 px, tau 4.5, max |h|", 1080.0, 4.5, field.max_abs_height_m()),
    ];
    for (label, vh, tau, max_h) in variants {
        let size = ((vh * 16.0 / 9.0) as u32, vh as u32);
        let lod = LodParams {
            cells: o.cells,
            viewport_h_px: vh,
            tau_px: tau,
            max_level: o.finest_level_for(o.cells),
            min_level: o.min_level(),
            radius_m: planet_m,
            max_height_m: LodParams::earth_1080p().max_height_m.max(max_h),
            ..LodParams::earth_1080p()
        };
        let req = TerrainRequest {
            camera: camera_for(case.centre, &ground, planet_m, rho, altitude_m, 16.0 / 9.0),
            size,
            view: TerrainView::Level,
            lod,
            face_mapping: TangentWarp.id().to_string(),
            seed: field.seed(),
        };
        match planet_frame::plan_terrain_field(&req, field.as_ref()) {
            Ok(plan) => {
                let mut by_level = BTreeMap::<u8, (usize, usize)>::new();
                for n in &plan.nodes {
                    let e = by_level.entry(n.level).or_default();
                    e.0 += 1;
                    e.1 += usize::from(n.capped);
                }
                out += &format!(
                    "{label}: {} nodes, {} capped; level: (nodes, capped) {by_level:?}\n",
                    plan.nodes.len(),
                    plan.nodes.iter().filter(|n| n.capped).count()
                );
            }
            Err(e) => out += &format!("{label}: plan refused: {e:?}\n"),
        }
    }
    Ok(out)
}

#[cfg(test)]
fn case_preview(
    before: &WorldDefinition,
    edited: &WorldDefinition,
    stamp: &ItemSpec,
    camera: Vec3,
    planet_radius_m: f64,
) -> Vec<planet_frame::preview::PreviewStamp> {
    case_preview_list(before, edited, stamp, camera, planet_radius_m).stamps
}

/// [`case_preview`] with the stamps the delta left out at the cap, for `ManagedLoop::set_preview_list`.
fn case_preview_list(
    before: &WorldDefinition,
    edited: &WorldDefinition,
    stamp: &ItemSpec,
    camera: Vec3,
    planet_radius_m: f64,
) -> planet_frame::preview::PreviewList {
    preview_delta_on(&items_near(before, &stamp.layer, stamp.dir), &items_near(edited, &stamp.layer, stamp.dir), camera, planet_radius_m)
}

/// Writes the report as `edit-latency.md` under `out` (or at `out` when it names a `.json` file), creating the directory that is missing.
fn write_report(out: &std::path::Path, text: &str) -> Result<std::path::PathBuf, String> {
    let path = crate::streamperf::out_log_path(out, "edit-latency.md")?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(path)
}

/// Tell the plan cache where the items changed from `old` to the world's definition now, as the viewer does after a swap (STRM-034), so the plan
/// after the edit keeps what the change cannot reach; `old_revision` is the item revision of the field before the swap.
fn announce_item_change(h: &mut Harness<'_>, world: &Arc<WorldTerrain>, old: &planet_world_def::WorldDefinition, old_revision: u64) {
    crate::horizonstep::announce_item_change(&mut h.rig.managed, world, old, old_revision, &mut h.counters);
}

/// One run of a case on a settled harness: edit, time the preview and the exact frame, take the edit back and settle. `quiet`: wait for the horizon jobs to be
/// quiet first (TEST-066); false is the informational run that edits during a wave of bakes.
fn run_once(
    h: &mut Harness<'_>,
    world: &Arc<WorldTerrain>,
    req: &TerrainRequest,
    stamp: &ItemSpec,
    limit: Duration,
    quiet: bool,
) -> Result<CaseRun, String> {
    let waited_s = if quiet { h.settle_horizon(req)? } else { 0.0 };
    let before_def = world.definition();
    let mut edited = (*before_def).clone();
    edited.put_item_spec(BodyId::PLANET, stamp.clone()).map_err(|e| format!("the case's stamp: {e:?}"))?;
    let edited = Arc::new(edited);
    let mut out = CaseRun { resident: h.rig.managed.resident().len(), ..Default::default() };
    let before_stats = h.rig.managed.manager().streamer().stats();
    let wanted_keys: Vec<planet_generators::chunkfield::ChunkKey> = h.horizon_wanted.iter().map(|w| w.0).collect();
    let wanted_dist: Vec<f64> = h.horizon_wanted.iter().map(|w| w.1).collect();
    let words_before: Vec<u64> = wanted_keys.iter().map(|k| world.horizon_edit_word(*k)).collect();
    let old_revision = world.field()?.item_revision();
    let sampler_started = Instant::now();
    let job_log = h.rig.managed.manager().streamer().job_log();
    let (jobs_before, t0_us) = (job_log.len(), job_log.now_us());
    let ms = |t: Instant| t.elapsed().as_secs_f64() * 1000.0;
    // The edit as the editor does it: swap the definition, name the edited tiles, set the preview.
    if h.horizon_world.is_some() {
        crate::horizonworld::bake_log_start();
    }
    let call = Instant::now();
    world.set_definition(Arc::clone(&edited))?;
    out.stages.set_definition_ms = ms(call);
    let call = Instant::now();
    announce_item_change(h, world, &before_def, old_revision);
    // The resident tiles and those still loading from the old field (STRM-071).
    let resident: Vec<TileId> = h.rig.managed.edit_candidates();
    let found = Instant::now();
    let tiles = found_tiles(&edited, stamp, &resident, world.radius_m());
    out.stages.find_ms = ms(found);
    out.levels = level_rows(&tiles, &h.drawn, &req.lod, stamp.max_delta_m);
    out.refreshed = h.rig.managed.edit(&tiles);
    out.stages.edit_ms = ms(call);
    let call = Instant::now();
    h.rig.managed.set_preview_list(case_preview_list(&before_def, &edited, stamp, req.camera.position.0, world.radius_m()));
    out.stages.preview_call_ms = ms(call);
    let mut waiting_for_exact = false;
    let mut frame_ms: Vec<f64> = Vec::new();
    h.horizon_landed.clear();
    loop {
        let frame_started = Instant::now();
        let frame = h.step(req)?;
        frame_ms.push(ms(frame_started));
        out.frames += 1;
        let at = ms(sampler_started);
        let stats = h.rig.managed.manager().streamer().stats();
        if out.stages.plan_delivered_ms.is_none() {
            if let Some((_, worker_ms)) = frame.pipeline.delivered {
                out.stages.plan_delivered_ms = Some(at);
                out.stages.plan_worker_ms = Some(worker_ms);
            }
        }
        if out.stages.residency_delivered_ms.is_none() && frame.pipeline.residency_delivered.is_some() {
            out.stages.residency_delivered_ms = Some(at);
        }
        if out.stages.first_dispatch_ms.is_none() && stats.dispatched > before_stats.dispatched {
            out.stages.first_dispatch_ms = Some(at);
        }
        let refreshed = stats.refreshed - before_stats.refreshed;
        if out.trace.len() < 400 && at < 3000.0 {
            out.trace.push([at, ms(frame_started), refreshed as f64, stats.in_flight as f64, h.rig.managed.pending().len() as f64]);
        }
        if out.stages.half_refreshed_ms.is_none() && out.refreshed > 0 && refreshed * 2 >= out.refreshed as u64 {
            out.stages.half_refreshed_ms = Some(at);
        }
        if out.stages.all_refreshed_ms.is_none() && out.refreshed > 0 && refreshed >= out.refreshed as u64 {
            out.stages.all_refreshed_ms = Some(at);
        }
        if out.stages.uploaded_ms.is_none()
            && out.stages.first_dispatch_ms.is_some()
            && h.rig.managed.pending().is_empty()
            && stats.in_flight == 0
        {
            out.stages.uploaded_ms = Some(at);
        }
        if out.stages.drawn_exact_ms.is_none() && out.frames > 1 && frame.pipeline.draw.kind == planet_frame::pipeline::DrawKind::Exact {
            out.stages.drawn_exact_ms = Some(at);
        }
        let previewed = frame.pipeline.draw.plan.nodes.iter().filter(|n| n.preview).count();
        out.previewed_nodes_max = out.previewed_nodes_max.max(previewed);
        if out.preview_ms.is_none() && previewed > 0 {
            // The frame is submitted: wait for the GPU to finish it, then stop the clock.
            h.rig.fi.retire_to(h.rig.renderer.wait_oldest(h.ctx));
            out.preview_ms = Some(sampler_started.elapsed().as_secs_f64() * 1000.0);
        }
        if h.idle(&frame) && (out.frames > 1 || waiting_for_exact) {
            h.rig.fi.retire_to(h.rig.renderer.wait_oldest(h.ctx));
            out.exact_ms = Some(sampler_started.elapsed().as_secs_f64() * 1000.0);
            out.stages.frame_median_ms = median(frame_ms.clone()).unwrap_or(0.0);
            let end = h.rig.managed.manager().streamer().stats();
            out.stages.settle_ms = h.settle_ms;
            out.stages.coalesced = end.refresh_coalesced - before_stats.refresh_coalesced;
            out.stages.cancelled = end.refresh_cancelled - before_stats.refresh_cancelled;
            out.stages.dropped = end.refresh_dropped - before_stats.refresh_dropped;
            break;
        }
        waiting_for_exact = true;
        if sampler_started.elapsed() > limit {
            let streamer = h.rig.managed.manager().streamer();
            return Err(format!(
                "the edit did not become exact in {} s: kind {:?}, substituted {}, blank {}, previewed {}, unfinished jobs {}, plan worker busy {}, pending {}, refreshed {} of {} resident, held refreshes {}, queued draw/residency/prefetch {:?}{}",
                limit.as_secs(),
                frame.pipeline.draw.kind,
                frame.pipeline.draw.substituted,
                frame.pipeline.draw.blank,
                previewed,
                streamer.unfinished_jobs(),
                h.rig.managed.pipeline().worker().busy(),
                h.rig.managed.pending().len(),
                out.refreshed,
                out.resident,
                streamer.held_refreshes(),
                streamer.queued_by_class(),
                substituted_report(h, world, &frame, &tiles)
            ));
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    // The first wave only: the jobs that ended within 2.5 s of the edit (later ones follow the chunks that land, the table below).
    let mut jobs: Vec<_> =
        job_log.since(jobs_before).into_iter().filter(|j| j.refresh && j.ended_us.saturating_sub(t0_us) <= 2_500_000).collect();
    jobs.sort_by_key(|j| j.ended_us);
    let from = jobs.len().saturating_sub(10);
    out.stragglers = jobs[from..]
        .iter()
        .map(|j| {
            format!(
                "{:?} level {}: queued {} ms, worker wait {:.1} ms, ran {:.1} ms, ended {:.0} ms, {} loads beside it",
                (j.tile.face().0, j.tile.x(), j.tile.y()),
                j.level,
                j.queue_ms,
                j.wait_us as f64 / 1000.0,
                j.run_us as f64 / 1000.0,
                j.ended_us.saturating_sub(t0_us) as f64 / 1000.0,
                j.running
            )
        })
        .collect();
    // The horizon side: the maps the edit touched (their edit word changed, the maps of the chunks it reaches and of the neighbours inside
    // the march's halo) are baked again after the settle window; each one's time from the edit to its landing is the shadow of the edit on screen (M8 criterion 6).
    if h.horizon_world.is_some() {
        let touched: Vec<(planet_generators::chunkfield::ChunkKey, f64)> = wanted_keys
            .iter()
            .zip(&words_before)
            .zip(&wanted_dist)
            .filter(|((k, w0), _)| world.horizon_edit_word(**k) != **w0)
            .map(|((k, _), d)| (*k, *d))
            .collect();
        let limit = Duration::from_secs(60);
        loop {
            let all = touched.iter().all(|(k, _)| h.horizon_landed.iter().any(|l| l.1 == *k));
            if all || sampler_started.elapsed() > limit {
                break;
            }
            h.step(req)?;
            std::thread::sleep(Duration::from_millis(1));
        }
        out.stages.horizon_diag = Some(format!(
            "waited {waited_s:.1} s for a quiet horizon before the edit; {}",
            horizon_diag(&crate::horizonworld::bake_log_take(), sampler_started, out.exact_ms)
        ));
        out.stages.horizon = Some(
            touched
                .into_iter()
                .map(|(k, d)| {
                    (k, h.horizon_landed.iter().find(|l| l.1 == k).map(|l| l.0.duration_since(sampler_started).as_secs_f64() * 1000.0), d)
                })
                .collect(),
        );
    }
    // Take the edit back: the old definition, the same tiles refreshed, no preview, settled.
    let edited_revision = world.field()?.item_revision();
    world.set_definition(Arc::clone(&before_def))?;
    announce_item_change(h, world, &edited, edited_revision);
    h.rig.managed.edit(&tiles);
    h.rig.managed.set_preview(Vec::new());
    h.settle(req, 20)?;
    // The revert changed the edit words of the touched maps: they are baked again, and the next edit waits for that wave to be over.
    h.settle_horizon(req)?;
    Ok(out)
}

/// Where the time of the horizon bakes after one edit went (markdown): the edit's exact frame, the first bake's start, the bakes dropped by a later edit
/// (and so started again), and per bake its start, end and the thread time in the edit words, the field build, the height tiles and the march.
pub fn horizon_diag(log: &[crate::horizonworld::BakeRecord], t0: Instant, exact_ms: Option<f64>) -> String {
    let at = |t: Instant| t.saturating_duration_since(t0).as_secs_f64() * 1000.0;
    let mut bakes = log.to_vec();
    bakes.sort_by_key(|b| b.started);
    let made = bakes.iter().filter(|b| b.made).count();
    let running = bakes.iter().filter(|b| b.ended.is_none()).count();
    let before_edit = bakes.iter().filter(|b| b.started < t0).count();
    let mut s = format!(
        "edit to exact frame {} ms; {} bakes already running when the edit landed; first bake started {} ms after the edit; {} bakes, {} made, {} dropped by a later edit (started again), {} still running\n\n",
        exact_ms.map_or("-".to_string(), |v| format!("{v:.0}")),
        before_edit,
        bakes.first().map_or("-".to_string(), |b| format!("{:.0}", at(b.started))),
        bakes.len(),
        made,
        bakes.len() - made - running,
        running
    );
    s += "| map (face, x, y) | started ms | ended ms | made | edit words ms | field ms | height tiles ms | march ms |\n|---|---|---|---|---|---|---|---|\n";
    for b in &bakes {
        s += &format!(
            "| {:?} | {:.0} | {} | {} | {:.0} | {:.0} | {:.0} | {:.0} |\n",
            b.key,
            at(b.started),
            b.ended.map_or("running".to_string(), |e| format!("{:.0}", at(e))),
            b.made,
            b.step_ms[0],
            b.step_ms[1],
            b.step_ms[2],
            b.step_ms[3]
        );
    }
    let sum = |i: usize| bakes.iter().map(|b| b.step_ms[i]).sum::<f64>();
    s += &format!("| sum | | | | {:.0} | {:.0} | {:.0} | {:.0} |\n", sum(0), sum(1), sum(2), sum(3));
    s
}

/// One step of the wait for a quiet horizon (TEST-066): `quiet_since` is when the quiet began (`None`: busy now); true once it has lasted [`HORIZON_QUIET`].
fn horizon_quiet_over(quiet_since: &mut Option<Instant>, now: Instant) -> bool {
    now.saturating_duration_since(*quiet_since.get_or_insert(now)) >= HORIZON_QUIET
}

/// The informational runs that edit while the first wave of bakes is still running (TEST-066): per altitude the first case once, with no verdict (the
/// header carries no `verdict` column, so `accept M8` does not read it) and the bake diagnosis of that edit. Empty without such a run.
pub fn horizon_wave_section(waves: &[(f64, f64, CaseRun)]) -> String {
    if waves.is_empty() {
        return String::new();
    }
    let mut s = String::from(
        "\nthe same edit made right after the view settled, during the wave of bakes the view started (informational, not judged; the rows above wait for the horizon to be quiet):\n\n| altitude | stamp radius | map (face, x, y) | distance m | edit to map ms (edit during a bake wave) |\n|---|---|---|---|---|\n",
    );
    for (altitude, radius, run) in waves {
        match run.stages.horizon.as_ref().filter(|m| !m.is_empty()) {
            None => s += &format!("| {altitude} m | {radius} m | - | - | - |\n"),
            Some(maps) => {
                for (k, t, dist) in maps {
                    s += &format!(
                        "| {altitude} m | {radius} m | {k:?} | {dist:.0} | {} |\n",
                        t.map_or("-".to_string(), |t| format!("{t:.1}"))
                    );
                }
            }
        }
    }
    for (altitude, radius, run) in waves {
        if let Some(d) = &run.stages.horizon_diag {
            s += &format!("\nthe horizon bakes of that edit, {altitude} m altitude, {radius} m stamp:\n\n{d}");
        }
    }
    s
}

/// The first run of every case with its horizon bake diagnosis (`horizon_diag`), empty when no run has one.
fn horizon_diag_section(rows: &[CaseRow]) -> String {
    let mut s = String::new();
    for r in rows {
        if let Some(d) = r.runs.first().and_then(|x| x.stages.horizon_diag.as_ref()) {
            s += &format!("\nthe horizon bakes after the edit, first run, {} m altitude, {} m stamp:\n\n{d}", r.altitude_m, r.radius_m);
        }
    }
    s
}

/// The table of the horizon side of every case (a run with the horizon jobs): per case one row per wanted map the edit touched
/// (the first run of the case) and the milliseconds from the edit to the map's landing. Reported, not judged (M8 criterion 6 amended 2026-10-29, TEST-065).
pub fn horizon_table(rows: &[CaseRow]) -> String {
    let mut s = String::from("| altitude | stamp radius | map (face, x, y) | distance m | edit to map ms |\n|---|---|---|---|---|\n");
    for r in rows {
        let maps = r.runs.first().and_then(|x| x.stages.horizon.as_ref());
        match maps.filter(|m| !m.is_empty()) {
            None => s += &format!("| {} m | {} | - | - | - |\n", r.altitude_m, r.radius_label()),
            Some(maps) => {
                for (k, t, dist) in maps {
                    let ms = t.map_or("-".to_string(), |t| format!("{t:.1}"));
                    s += &format!("| {} m | {} | {:?} | {dist:.0} | {ms} |\n", r.altitude_m, r.radius_label(), k);
                }
            }
        }
    }
    s
}

/// One case of the scene: what is edited, how big it is (the radius, the length or the side), where the camera looks, and the item that
/// is in the world before the edit, if any.
pub struct Case {
    pub kind: CaseKind,
    pub name: String,
    pub size_m: f64,
    pub spec: ItemSpec,
    pub centre: Vec3,
    pub base: Option<ItemSpec>,
}

/// The cases of an altitude, in the order they run (a smoke run has one altitude, 200 m, the small hill, the brush and the region only): the hill
/// stamps, the regional stamps (TEST-044), the brush strokes (TEST-042), then the ridge and the region (TEST-044).
pub fn cases_at(altitude_m: f64, smoke: bool, planet_radius_m: f64) -> Vec<Case> {
    let stamp = |r: f64| Case {
        kind: CaseKind::Stamp,
        name: format!("stamp radius {r} m"),
        size_m: r,
        spec: case_stamp(r),
        centre: case_centre(),
        base: None,
    };
    let mut v = Vec::new();
    let hill_radii: Vec<f64> = if smoke {
        vec![RADII_M[0]]
    } else if ALTITUDES_M.contains(&altitude_m) {
        RADII_M.to_vec()
    } else {
        Vec::new()
    };
    v.extend(hill_radii.into_iter().map(stamp));
    // A smoke run leaves out the regional stamps and the ridge (5 km and more: the most tiles to generate and draw on the software adapter);
    // their construction is tested at tier A and the measured scene runs them.
    let regional: Vec<f64> = if smoke {
        Vec::new()
    } else if REGIONAL_ALTITUDES_M.contains(&altitude_m) {
        REGIONAL_RADII_M.to_vec()
    } else {
        Vec::new()
    };
    v.extend(regional.into_iter().map(stamp));
    if BRUSH_ALTITUDES_M.contains(&altitude_m) || smoke {
        let brush_radii: Vec<f64> = if smoke { vec![BRUSH_RADII_M[0]] } else { BRUSH_RADII_M.to_vec() };
        for r in brush_radii {
            let (spec, centre) = case_brush(r, planet_radius_m);
            v.push(Case { kind: CaseKind::Brush, name: format!("brush stroke radius {r} m"), size_m: r, spec, centre, base: None });
        }
    }
    if LINE_ALTITUDES_M.contains(&altitude_m) || smoke {
        if !smoke {
            let (spec, centre) = case_ridge(planet_radius_m);
            v.push(Case {
                kind: CaseKind::Line,
                name: format!("ridge of {LINE_LENGTH_M} m"),
                size_m: LINE_LENGTH_M,
                spec,
                centre,
                base: None,
            });
        }
        let (base, _) = case_region(REGION_TYPE_FROM, planet_radius_m);
        let (spec, centre) = case_region(REGION_TYPE_TO, planet_radius_m);
        v.push(Case {
            kind: CaseKind::Region,
            name: format!("region of {REGION_SIDE_M} m, surface type changed"),
            size_m: REGION_SIDE_M,
            spec,
            centre,
            base: Some(base),
        });
    }
    v
}

/// The scene: `test-render --perf --scene edit-latency [--store DIR]`, or `--perf-smoke` for a run of the path.
pub fn perf_edit_latency(o: &Options, ctx: &GpuContext, out: &mut dyn Write) -> Result<(), String> {
    let smoke = o.perf_smoke;
    crate::streamperf::check_options(o)?;
    let opened = Instant::now();
    // The editor's world is a plain `WorldTerrain`: a stage with an empty footprint passes its key through (GEN-027, ADR 0068).
    let world = Arc::new(crate::streamperf::open_world(o, false)?);
    writeln!(out, "world opened in {:.1} s", opened.elapsed().as_secs_f64()).map_err(err)?;
    let radius_m = world.radius_m();
    // SPIKE-29: `PLANET_EDIT_ITEMS=DIR` loads an item set (the edit-scale scene's `target/edit-scale/n<count>`) into the definition before the cases run,
    // so the latency of one edit is measured in a world with authored edits (the cluster of the set is centred on the place the cases edit).
    if let Some(dir) = std::env::var_os("PLANET_EDIT_ITEMS") {
        let dir = std::path::PathBuf::from(dir);
        let ids = planet_editor::ids::IdMaker::new(
            Box::new(planet_editor::ids::FixedClock(1_760_000_000_000)),
            Box::new(planet_editor::ids::SeededEntropy(9)),
        );
        let t = Instant::now();
        let rt = crate::editwin::EditRuntime::with_ids(
            (*world.definition()).clone(),
            radius_m,
            Some(&dir),
            planet_editor::layout::Layout::default(),
            ids,
        )?;
        world.set_definition(Arc::new(rt.session.editor().definition().clone()))?;
        writeln!(out, "items loaded from {}: {} in {:.1} s", dir.display(), rt.session.editor().items().count(), t.elapsed().as_secs_f64())
            .map_err(err)?;
    }
    if !smoke {
        planet_perf::check_reference_adapter(&crate::facts(ctx)).map_err(|r| r.to_string())?;
        crate::readiness_gate(o, ctx, out)?;
    }
    // The horizon jobs bake the maps from the base terrain (STRM-064, TEST-065).
    let with_horizon = !smoke && !o.no_horizon_jobs && o.store.is_some() && !o.allow_memory_bake;
    if with_horizon {
        if let Some(n) = o.horizon_threads {
            world.set_horizon_threads(n);
        }
        world.enable_viewer_horizon(o.gen_workers(), Arc::new(planet_streaming::SystemClock::new()))?;
    }
    let size = if smoke { (768u32, 432u32) } else { (2560u32, 1440u32) };
    let tau = o.tau;
    let field = world.field()?;
    let lod = LodParams {
        cells: o.cells,
        viewport_h_px: f64::from(size.1),
        tau_px: tau,
        max_level: o.finest_level_for(o.cells),
        min_level: o.min_level(),
        radius_m,
        max_height_m: LodParams::earth_1080p().max_height_m.max(field.max_abs_height_m() + 200.0),
        ..LodParams::earth_1080p()
    };
    lod.validate().map_err(|e| format!("--cells {} --tau {}: {e}", o.cells, tau))?;
    let aspect = f64::from(size.0) / f64::from(size.1);
    let seed = field.seed();
    // `--altitudes-m` and `--radii-m` narrow a run to the named altitudes and hill stamps (a diagnosis of one case; the full run takes neither).
    let parse_list = |what: &str, s: &Option<String>| -> Result<Option<Vec<f64>>, String> {
        s.as_ref()
            .map(|s| {
                s.split(',')
                    .map(|x| x.trim().parse::<f64>().map_err(|_| format!("{what} {s}: expected metres separated by commas")))
                    .collect()
            })
            .transpose()
    };
    let only_altitudes = parse_list("--altitudes-m", &o.altitudes_m)?;
    let only_radii = parse_list("--radii-m", &o.radii_m)?;
    let altitudes: Vec<f64> = if smoke {
        vec![200.0]
    } else if let Some(a) = only_altitudes {
        a
    } else {
        let mut v = ALTITUDES_M.to_vec();
        v.extend(REGIONAL_ALTITUDES_M.iter().filter(|a| !v.contains(a)).copied().collect::<Vec<_>>());
        v
    };
    let repeats = if smoke { 1 } else { o.repeats.unwrap_or(REPEATS).max(1) };
    let limit = Duration::from_secs(if smoke { 40 } else { 600 });
    if smoke {
        writeln!(
            out,
            "SMOKE RUN: exercises the edit path only (one altitude, one radius, 768x432, no gate); the numbers are not a measurement"
        )
        .map_err(err)?;
    }
    writeln!(
        out,
        "edit-latency: {}x{}, cells {}, tau {} px, finest level {}, {}",
        size.0,
        size.1,
        o.cells,
        tau,
        lod.max_level,
        world.describe()
    )
    .map_err(err)?;
    let ground = |d: Vec3| field.height(d);
    let req_of = |camera: Camera| TerrainRequest {
        camera,
        size,
        view: TerrainView::Level,
        lod: lod.clone(),
        face_mapping: TangentWarp.id().to_string(),
        seed,
    };
    let mut rows = Vec::new();
    let mut costs: Vec<PreviewCost> = Vec::new();
    let mut waves: Vec<(f64, f64, CaseRun)> = Vec::new();
    for &altitude in &altitudes {
        let mut cases = cases_at(altitude, smoke, radius_m);
        if let Some(radii) = &only_radii {
            cases.retain(|c| c.kind == CaseKind::Stamp && radii.contains(&c.size_m));
        }
        if cases.is_empty() {
            continue;
        }
        let mut focus: Option<(TerrainRequest, Vec3)> = None;
        // One rig per altitude, built for the first case's camera and settled from empty; every case then edits and reverts on it.
        let first = &cases[0];
        let rho = (1.5 * first.size_m).max(altitude);
        let first_req = req_of(camera_for(first.centre, &ground, radius_m, rho, altitude, aspect));
        let mut rig = Rig::new(ctx, &world, &first_req, o.gen_workers(), None)?;
        // The editor's refresh settle window, or the one the run names (ADR 0072): a run at 0 and a run at 40 show its share of a case.
        rig.managed.set_refresh_settle(o.settle_ms);
        let mut h = Harness {
            ctx,
            rig,
            iteration: 0,
            drawn: HashSet::new(),
            settle_limit: if smoke { Duration::from_secs(120) } else { SETTLE_LIMIT },
            settle_ms: o.settle_ms,
            counters: Default::default(),
            horizon_world: with_horizon.then(|| Arc::clone(&world)),
            horizon_landed: Vec::new(),
            horizon_wanted: Vec::new(),
            horizon_started: 0,
        };
        let mut first_case = true;
        for case in &cases {
            let rho = (1.5 * case.size_m).max(altitude);
            let req = req_of(camera_for(case.centre, &ground, radius_m, rho, altitude, aspect));
            // A case that edits an item already in the world (the region's surface type) puts the earlier state in first.
            let original = world.definition();
            if let Some(base) = &case.base {
                let mut with_base = (*original).clone();
                with_base.put_item_spec(BodyId::PLANET, base.clone()).map_err(|e| format!("the case's earlier state: {e:?}"))?;
                world.set_definition(Arc::new(with_base))?;
                // The tiles the earlier state touches are refreshed, as an edit's are, so that the frames settle on the world as it is.
                // The resident tiles and those still loading from the old field (STRM-071).
                let resident: Vec<TileId> = h.rig.managed.edit_candidates();
                h.rig.managed.edit(&found_tiles(&world.definition(), base, &resident, radius_m));
            }
            // A smoke run needs the frames to be exact once, not a long calm: every frame is slow on the software adapter.
            let settle = h.settle(&req, if smoke { 3 } else { 20 })?;
            writeln!(out, "  altitude {altitude} m, {}: settled in {settle:.1} s", case.name).map_err(err)?;
            let mut runs = Vec::new();
            // The first case of an altitude is also edited once right after the view settled, while the first wave of bakes is still running: an
            // informational run, kept out of the verdict (TEST-066).
            if with_horizon && !smoke && first_case {
                let wave = run_once(&mut h, &world, &req, &case.spec, limit, false)?;
                waves.push((altitude, case.size_m, wave));
            }
            first_case = false;
            for _ in 0..repeats {
                runs.push(run_once(&mut h, &world, &req, &case.spec, limit, true)?);
            }
            world.set_definition(original)?;
            if let Some(base) = &case.base {
                // The resident tiles and those still loading from the old field (STRM-071).
                let resident: Vec<TileId> = h.rig.managed.edit_candidates();
                h.rig.managed.edit(&found_tiles(&world.definition(), base, &resident, radius_m));
            }
            rows.push(CaseRow { kind: case.kind, altitude_m: altitude, radius_m: case.size_m, runs });
            focus = Some((req, case.centre));
        }
        // The cost of the preview with the cap of active stamps (TEST-043), on the last view of the altitude.
        if let Some((req, at)) = focus {
            costs.extend(measure_preview_cost(&mut h, &req, at, radius_m, altitude, if smoke { 1 } else { 20 }, smoke)?);
        }
    }
    let table = table(&rows);
    let stages = stages_table(&rows);
    let levels = levels_table(&rows);
    let horizon = if with_horizon {
        format!("
the horizon side of every case (ms from set_definition to the landing of each map the edit touched; the maps baked from the base terrain). The viewer no longer draws the maps (rm-horizon-render), so the landing is the end of this side:

{}{}{}", horizon_table(&rows), horizon_wave_section(&waves), horizon_diag_section(&rows))
    } else {
        String::new()
    };
    writeln!(out, "{horizon}").map_err(err)?;
    writeln!(out, "\n{table}\nstages (ms from set_definition; the calls and the frame median are durations):\n\n{stages}").map_err(err)?;
    writeln!(out, "\nthe refreshed set by level (first run of each case):\n\n{levels}").map_err(err)?;
    writeln!(
        out,
        "
the refresh frame by frame (first run of each case; rows where a count moved or a frame took over 30 ms):

{}",
        trace_table(&rows)
    )
    .map_err(err)?;
    let cost = preview_cost_table(&costs);
    writeln!(
        out,
        "\nthe cost of the preview with 0, 8 and {} active stamps on every flagged node:\n\n{cost}",
        planet_frame::preview::MAX_PREVIEW_STAMPS
    )
    .map_err(err)?;
    if let Some(dir) = &o.out {
        let validity = planet_perf::run_validity();
        let text = format!(
            "{}{table}{}\n{stages}\n{levels}\n{horizon}\n{cost}",
            planet_perf::mode_lines(&validity),
            loaded_section(&rows, &validity)
        );
        let path = write_report(dir, &text)?;
        writeln!(out, "table written to {}", path.display()).map_err(err)?;
    }
    if smoke && rows.iter().any(|r| r.runs.iter().any(|x| x.exact_ms.is_none())) {
        return Err("the smoke run's edit never became exact".into());
    }
    Ok(())
}

/// The first run of every case frame by frame (the tail of the refresh): ms from `set_definition`, the frame's own ms, tiles refreshed so far, jobs
/// in flight, tiles waiting for an upload; rows where the refreshed count or the in-flight count moved, plus the slow frames.
pub fn trace_table(rows: &[CaseRow]) -> String {
    let mut s = String::new();
    for r in rows {
        let Some(run) = r.runs.first().filter(|x| !x.trace.is_empty()) else { continue };
        s += &format!(
            "{} m, {}: {} refreshed of {}\n\n| at | frame | refreshed | in flight | pending |\n|---|---|---|---|---|\n",
            r.altitude_m,
            r.radius_label(),
            run.refreshed,
            run.resident
        );
        let mut last = (f64::NAN, f64::NAN);
        for t in &run.trace {
            if t[2] != last.0 || t[3] != last.1 || t[1] > 30.0 {
                s += &format!("| {:.0} | {:.1} | {:.0} | {:.0} | {:.0} |\n", t[0], t[1], t[2], t[3], t[4]);
            }
            last = (t[2], t[3]);
        }
        s.push('\n');
        if !run.stragglers.is_empty() {
            s += "the last refresh jobs of the case, by their end (face, x, y):\n";
            for j in &run.stragglers {
                s += &format!("- {j}\n");
            }
        }
        s.push('\n');
    }
    s
}

/// One frame of a still camera, read back (the still-flicker detector, TEST-068).
#[derive(Clone)]
pub struct StillFrame {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    /// The drawn nodes: tile, level and state, sorted.
    pub nodes: Vec<(TileId, u8, String)>,
}

/// The pictures of a still camera after streaming has settled (TEST-068): `--perf-smoke`'s world (a stored or memory bake), one view of the edit-latency
/// scene's first case at 200 m on one rig; per debug view in `views`, settled as the scene settles, then `frames` more frames of the same request, each read back once the GPU has finished it.
/// The detector (`tests/gpu_still_flicker.rs`) compares them; nothing here is a measurement.
pub fn still_frames(
    o: &Options,
    ctx: &GpuContext,
    views: &[TerrainView],
    frames: usize,
) -> Result<Vec<(TerrainView, Vec<StillFrame>)>, String> {
    let world = Arc::new(crate::streamperf::open_world(o, false)?);
    let radius_m = world.radius_m();
    let size = (768u32, 432u32);
    let field = world.field()?;
    let lod = LodParams {
        cells: o.cells,
        viewport_h_px: f64::from(size.1),
        tau_px: o.tau,
        max_level: o.finest_level_for(o.cells),
        min_level: o.min_level(),
        radius_m,
        max_height_m: LodParams::earth_1080p().max_height_m.max(field.max_abs_height_m() + 200.0),
        ..LodParams::earth_1080p()
    };
    lod.validate().map_err(|e| format!("--cells {} --tau {}: {e}", o.cells, o.tau))?;
    let ground = |d: Vec3| field.height(d);
    let case = cases_at(200.0, true, radius_m).into_iter().next().ok_or("the scene has no case at 200 m")?;
    let aspect = f64::from(size.0) / f64::from(size.1);
    let rho = (1.5 * case.size_m).max(200.0);
    let req = TerrainRequest {
        camera: camera_for(case.centre, &ground, radius_m, rho, 200.0, aspect),
        size,
        view: TerrainView::Level,
        lod,
        face_mapping: TangentWarp.id().to_string(),
        seed: field.seed(),
    };
    let rig = Rig::new(ctx, &world, &req, o.gen_workers(), None)?;
    let mut h = Harness {
        ctx,
        rig,
        iteration: 0,
        drawn: HashSet::new(),
        settle_limit: Duration::from_secs(120),
        settle_ms: o.settle_ms,
        counters: Default::default(),
        horizon_world: None,
        horizon_landed: Vec::new(),
        horizon_wanted: Vec::new(),
        horizon_started: 0,
    };
    let mut all = Vec::with_capacity(views.len());
    for &view in views {
        let req = TerrainRequest { view, ..req.clone() };
        h.settle(&req, 20)?;
        let mut out = Vec::with_capacity(frames);
        for _ in 0..frames {
            let frame = h.step(&req)?;
            h.rig.fi.retire_to(h.rig.renderer.wait_oldest(h.ctx));
            let px = h.rig.renderer.read_color(h.ctx);
            let mut nodes: Vec<(TileId, u8, String)> =
                frame.pipeline.draw.plan.nodes.iter().map(|n| (n.tile, n.level, format!("{:?}", n.state))).collect();
            nodes.sort();
            out.push(StillFrame { width: px.width, height: px.height, rgba: px.rgba, nodes });
        }
        all.push((view, out));
    }
    Ok(all)
}

/// The three frames of one edit in one view (TEST-076): the stale frame before the edit, the preview frame (the first frame after the edit, the stale tiles with
/// the REND-033 preview) and the exact frame once the refresh has settled.
#[derive(Clone)]
pub struct PairFrames {
    pub view: TerrainView,
    pub stale: StillFrame,
    pub preview: StillFrame,
    pub exact: StillFrame,
    /// The control: the frame after the edit was taken back and the world settled again, which must equal the stale frame.
    pub restored: StillFrame,
}

/// One frame of the loop read back once the GPU has finished it.
fn frame_read(h: &mut Harness<'_>, req: &TerrainRequest) -> Result<StillFrame, String> {
    let frame = h.step(req)?;
    h.rig.fi.retire_to(h.rig.renderer.wait_oldest(h.ctx));
    let px = h.rig.renderer.read_color(h.ctx);
    let mut nodes: Vec<(TileId, u8, String)> =
        frame.pipeline.draw.plan.nodes.iter().map(|n| (n.tile, n.level, format!("{:?}", n.state))).collect();
    nodes.sort();
    Ok(StillFrame { width: px.width, height: px.height, rgba: px.rgba, nodes })
}

/// The pairs of the edit of the case with the stamp radius `radius_m` at `altitude_m` (TEST-076): per debug view in `views`, the stale frame, the edit as the editor
/// makes it (definition swap, the edited tiles named, the preview set), the first frame after it, then the exact frame once everything has settled, and the
/// edit taken back so the next view starts from the same world. A world source as in `still_frames`; nothing here is a measurement.
pub fn pair_frames(
    o: &Options,
    ctx: &GpuContext,
    views: &[TerrainView],
    altitude_m: f64,
    radius_m: f64,
    site: Option<(f64, f64)>,
) -> Result<Vec<PairFrames>, String> {
    let world = Arc::new(crate::streamperf::open_world(o, false)?);
    let planet_m = world.radius_m();
    let size = (768u32, 432u32);
    let field = world.field()?;
    let lod = LodParams {
        cells: o.cells,
        viewport_h_px: f64::from(size.1),
        tau_px: o.tau,
        max_level: o.finest_level_for(o.cells),
        min_level: o.min_level(),
        radius_m: planet_m,
        max_height_m: LodParams::earth_1080p().max_height_m.max(field.max_abs_height_m() + 200.0),
        ..LodParams::earth_1080p()
    };
    lod.validate().map_err(|e| format!("--cells {} --tau {}: {e}", o.cells, o.tau))?;
    let ground = |d: Vec3| field.height(d);
    let mut case = cases_at(altitude_m, true, planet_m)
        .into_iter()
        .find(|c| c.kind == CaseKind::Stamp && (c.size_m - radius_m).abs() < 1e-6)
        .ok_or_else(|| format!("the scene has no stamp case of radius {radius_m} m at {altitude_m} m"))?;
    if let Some((lat, lon)) = site {
        let d = Vec3::from_lat_lon(lat.to_radians(), lon.to_radians());
        case.centre = d;
        case.spec.dir = d;
    }
    let aspect = f64::from(size.0) / f64::from(size.1);
    let rho = (1.5 * case.size_m).max(200.0);
    let req = TerrainRequest {
        camera: camera_for(case.centre, &ground, planet_m, rho, altitude_m, aspect),
        size,
        view: TerrainView::Level,
        lod,
        face_mapping: TangentWarp.id().to_string(),
        seed: field.seed(),
    };
    let rig = Rig::new(ctx, &world, &req, o.gen_workers(), None)?;
    let mut h = Harness {
        ctx,
        rig,
        iteration: 0,
        drawn: HashSet::new(),
        settle_limit: Duration::from_secs(120),
        settle_ms: o.settle_ms,
        counters: Default::default(),
        horizon_world: None,
        horizon_landed: Vec::new(),
        horizon_wanted: Vec::new(),
        horizon_started: 0,
    };
    let mut all = Vec::with_capacity(views.len());
    for &view in views {
        let req = TerrainRequest { view, ..req.clone() };
        h.settle(&req, 20)?;
        let stale = frame_read(&mut h, &req)?;
        // The edit as the editor does it.
        let before_def = world.definition();
        let mut edited = (*before_def).clone();
        edited.put_item_spec(BodyId::PLANET, case.spec.clone()).map_err(|e| format!("the case's stamp: {e:?}"))?;
        let edited = Arc::new(edited);
        let old_revision = world.field()?.item_revision();
        world.set_definition(Arc::clone(&edited))?;
        announce_item_change(&mut h, &world, &before_def, old_revision);
        // The resident tiles and those still loading from the old field (STRM-071).
        let resident: Vec<TileId> = h.rig.managed.edit_candidates();
        let tiles = found_tiles(&edited, &case.spec, &resident, planet_m);
        h.rig.managed.edit(&tiles);
        h.rig.managed.set_preview_list(case_preview_list(&before_def, &edited, &case.spec, req.camera.position.0, planet_m));
        let preview = frame_read(&mut h, &req)?;
        h.settle(&req, 20)?;
        let exact = frame_read(&mut h, &req)?;
        // Take the edit back.
        let edited_revision = world.field()?.item_revision();
        world.set_definition(Arc::clone(&before_def))?;
        announce_item_change(&mut h, &world, &edited, edited_revision);
        h.rig.managed.edit(&tiles);
        h.rig.managed.set_preview(Vec::new());
        h.settle(&req, 20)?;
        let restored = frame_read(&mut h, &req)?;
        all.push(PairFrames { view, stale, preview, exact, restored });
    }
    Ok(all)
}

/// One probe of [`pair_metres`]: the height change an edit makes at a place, as the exact tile has it and as the preview's node has it.
#[derive(Clone, Debug, PartialEq)]
pub struct MetreRow {
    /// Metres from the case centre, east.
    pub at_m: f64,
    /// The field's own change there (edited minus stale), metres.
    pub true_delta_m: f64,
    /// The change of the drawn node's surface there: the node's lattice with the stamp's delta at its vertices, interpolated, minus the stale lattice, metres.
    pub node_delta_m: f64,
    /// `node_delta_m - true_delta_m`: the error of the node's resolution.
    pub error_m: f64,
}

/// The pair in metres (TEST-076), on the CPU: where the case's stamp changes the ground and how closely the drawn node can show that change. The node is the deepest one
/// the CPU plan (the pair's own parameters) has over the case centre; its cell is `edge / cells` metres. The preview adds the stamp's delta at the node's vertices
/// (REND-033: one function with the stage), so the previewed node's surface is the edited field sampled on the stale node's lattice: its change against the true change
/// is the interpolation error of that lattice, in metres, with no pixels in it. Returns the node's level and cell size beside the rows (centre, a quarter, a half,
/// three quarters and the whole radius, east of the centre).
pub fn pair_metres(o: &Options, altitude_m: f64, radius_m: f64, site: Option<(f64, f64)>) -> Result<(u8, f64, Vec<MetreRow>), String> {
    let world = Arc::new(crate::streamperf::open_world(o, false)?);
    let planet_m = world.radius_m();
    let mut case = cases_at(altitude_m, true, planet_m)
        .into_iter()
        .find(|c| c.kind == CaseKind::Stamp && (c.size_m - radius_m).abs() < 1e-6)
        .ok_or_else(|| format!("the scene has no stamp case of radius {radius_m} m at {altitude_m} m"))?;
    if let Some((lat, lon)) = site {
        let d = Vec3::from_lat_lon(lat.to_radians(), lon.to_radians());
        case.centre = d;
        case.spec.dir = d;
    }
    let before_def = world.definition();
    let mut edited = (*before_def).clone();
    edited.put_item_spec(BodyId::PLANET, case.spec.clone()).map_err(|e| format!("the case's stamp: {e:?}"))?;
    let (level, plan_edge_m, cells) = {
        let field = world.field()?;
        let size = (768u32, 432u32);
        let lod = LodParams {
            cells: o.cells,
            viewport_h_px: f64::from(size.1),
            tau_px: o.tau,
            max_level: o.finest_level_for(o.cells),
            min_level: o.min_level(),
            radius_m: planet_m,
            max_height_m: LodParams::earth_1080p().max_height_m.max(field.max_abs_height_m() + 200.0),
            ..LodParams::earth_1080p()
        };
        let ground = |d: Vec3| field.height(d);
        let rho = (1.5 * case.size_m).max(200.0);
        let req = TerrainRequest {
            camera: camera_for(case.centre, &ground, planet_m, rho, altitude_m, f64::from(size.0) / f64::from(size.1)),
            size,
            view: TerrainView::Level,
            lod,
            face_mapping: TangentWarp.id().to_string(),
            seed: field.seed(),
        };
        let plan = planet_frame::plan_terrain_field(&req, field.as_ref()).map_err(|e| format!("plan: {e:?}"))?;
        let level = plan
            .nodes
            .iter()
            .filter(|n| TileId::from_direction(&TangentWarp, case.centre, n.level) == n.tile)
            .map(|n| n.level)
            .max()
            .ok_or("no node over the case centre")?;
        // A tile of this level spans 2 / 2^level of the face's s range; the face edge of a cube of this radius is about pi/2 R across.
        (level, core::f64::consts::FRAC_PI_2 * planet_m / (1u64 << level) as f64, o.cells)
    };
    // The probe points and their lattice cells.
    let east = Vec3::new(0.0, 0.0, 1.0).cross(case.centre).normalized();
    let fractions = [0.0, 0.25, 0.5, 0.75, 1.0];
    struct Probe {
        at_m: f64,
        dir: Vec3,
        weights: [f64; 4],
        lattice: [Vec3; 4],
    }
    let probes: Vec<Probe> = fractions
        .iter()
        .map(|f| {
            let at_m = f * radius_m;
            let dir = (case.centre * libm::cos(at_m / planet_m) + east * libm::sin(at_m / planet_m)).normalized();
            let tile = TileId::from_direction(&TangentWarp, dir, level);
            let (face, s, t) = planet_core::cube::direction_to_face(&TangentWarp, dir);
            debug_assert_eq!(face, tile.face());
            let (s0, s1, t0, t1) = tile.bounds();
            let (u, v) = ((s - s0) / (s1 - s0) * f64::from(cells), (t - t0) / (t1 - t0) * f64::from(cells));
            let (k, l) = ((u.floor() as u32).min(cells - 1), (v.floor() as u32).min(cells - 1));
            let (fu, fv) = (u - f64::from(k), v - f64::from(l));
            Probe {
                at_m,
                dir,
                weights: [(1.0 - fu) * (1.0 - fv), fu * (1.0 - fv), (1.0 - fu) * fv, fu * fv],
                lattice: [
                    tile.sample_direction(&TangentWarp, cells, k, l),
                    tile.sample_direction(&TangentWarp, cells, k + 1, l),
                    tile.sample_direction(&TangentWarp, cells, k, l + 1),
                    tile.sample_direction(&TangentWarp, cells, k + 1, l + 1),
                ],
            }
        })
        .collect();
    let sample = |world: &WorldTerrain| -> Result<Vec<(f64, [f64; 4])>, String> {
        let field = world.field()?;
        Ok(probes.iter().map(|p| (field.height(p.dir), p.lattice.map(|d| field.height(d)))).collect())
    };
    let stale = sample(&world)?;
    world.set_definition(Arc::new(edited))?;
    let after = sample(&world);
    world.set_definition(before_def)?;
    let after = after?;
    let rows = probes
        .iter()
        .zip(stale.iter().zip(&after))
        .map(|(p, ((h0, l0), (h1, l1)))| {
            let lattice = |l: &[f64; 4]| l.iter().zip(&p.weights).map(|(h, w)| h * w).sum::<f64>();
            let (true_delta_m, node_delta_m) = (h1 - h0, lattice(l1) - lattice(l0));
            MetreRow { at_m: p.at_m, true_delta_m, node_delta_m, error_m: node_delta_m - true_delta_m }
        })
        .collect();
    Ok((level, plan_edge_m / f64::from(cells), rows))
}

#[cfg(test)]
mod tests {
    use super::*;

    const R: f64 = 6_371_000.0;

    // spec: TEST-042
    #[test]
    fn the_brush_case_is_one_raise_stroke_of_twenty_points_a_quarter_radius_apart_that_the_definition_accepts() {
        for radius in BRUSH_RADII_M {
            let (spec, centre) = case_brush(radius, R);
            let stamp = spec.stamp.as_ref().expect("a stamp");
            assert_eq!(stamp.kind, StampKind::Brush);
            let strokes = stamp.strokes();
            assert_eq!(strokes.len(), 1);
            assert_eq!((strokes[0].kind, strokes[0].radius_m()), (BrushKind::Raise, radius));
            let points = strokes[0].to_stroke().points;
            assert_eq!(points.len(), BRUSH_POINTS);
            for w in points.windows(2) {
                let d = R * planet_frame_angle(w[0], w[1]);
                assert!((d - 0.25 * radius).abs() < 1e-3, "{d} for radius {radius}");
            }
            assert!(R * planet_frame_angle(points[0], points[BRUSH_POINTS - 1]) + radius <= spec.reach_m, "the reach holds the stroke");
            assert_eq!(spec.layer, BRUSH_LAYER);
            assert!(spec.max_delta_m >= strokes[0].strength_m());
            // The stroke is centred on the place the views look at.
            let mid = (points[BRUSH_POINTS / 2 - 1] + points[BRUSH_POINTS / 2]).normalized();
            assert!(R * planet_frame_angle(mid, centre) < 1.0, "centred");
            // The index takes it (the first point is the anchor, the reach and the bound hold).
            let mut def = WorldDefinition::single_planet(R, 7);
            def.put_item_spec(BodyId::PLANET, spec).unwrap_or_else(|e| panic!("radius {radius}: {e:?}"));
        }
    }

    // spec: TEST-044
    #[test]
    fn the_ridge_and_the_region_cases_are_items_the_index_accepts_and_the_region_case_changes_only_its_surface_type() {
        let (ridge, centre) = case_ridge(R);
        let stamp = ridge.stamp.as_ref().expect("a stamp");
        assert_eq!((stamp.kind, stamp.points().len()), (StampKind::Ridge, 17));
        let pts = stamp.points();
        let length = R * planet_frame_angle(pts[0], pts[16]);
        assert!((length - LINE_LENGTH_M).abs() < 1.0, "{length}");
        assert!(ridge.reach_m >= length + 200.0, "the reach holds the line and its half-width");
        let mid = (pts[7] + pts[9]).normalized();
        assert!(R * planet_frame_angle(mid, centre) < 1.0, "centred on the place the views look at");
        let (from, c1) = case_region(REGION_TYPE_FROM, R);
        let (to, c2) = case_region(REGION_TYPE_TO, R);
        assert_eq!((c1, from.layer.as_str(), to.layer.as_str()), (c2, "regions", "regions"));
        assert_eq!((from.id, from.dir, from.reach_m), (to.id, to.dir, to.reach_m), "the same region, edited in place");
        // Only the surface type differs, and it is out of a region's content hash (WDEF-012, WDEF-022): the edit moves the surface material hash, no height key.
        assert_eq!(from.content_hash, to.content_hash, "only the surface type differs: the content hash does not");
        let (fp, tp) = (from.stamp.as_ref().unwrap(), to.stamp.as_ref().unwrap());
        assert_eq!(
            (fp.kind, fp.points(), fp.params()[0], tp.params()[0]),
            (StampKind::Region, tp.points(), REGION_TYPE_FROM, REGION_TYPE_TO)
        );
        let side = R * planet_frame_angle(fp.points()[0], fp.points()[1]);
        assert!((side - REGION_SIDE_M).abs() < 1.0, "{side}");
        // The index takes them all, the earlier region first and then its edit in place.
        let mut def = WorldDefinition::single_planet(R, 7);
        def.put_item_spec(BodyId::PLANET, ridge).unwrap();
        def.put_item_spec(BodyId::PLANET, from).unwrap();
        def.put_item_spec(BodyId::PLANET, to).unwrap();
        assert_eq!(def.footprint_items_cap(BodyId::PLANET, "regions", Cap { centre: case_centre(), angle: 1.0 }).unwrap().len(), 1);
    }

    // spec: TEST-044
    #[test]
    fn the_cases_of_an_altitude_are_the_hills_the_regional_stamps_the_brush_the_ridge_and_the_region_where_they_are_measured() {
        let names = |alt: f64, smoke: bool| -> Vec<String> { cases_at(alt, smoke, R).into_iter().map(|c| c.name).collect() };
        // 1 m: the hills only. 200 m: hills, brush, ridge and region. 2 km: hills, 5 km and 40 km stamps, brush, ridge, region. 20 km: the regional stamps.
        assert_eq!(names(1.0, false).len(), 3);
        assert_eq!(names(200.0, false).len(), 3 + 2 + 2);
        assert_eq!(names(2_000.0, false).len(), 3 + 2 + 2 + 2);
        assert_eq!(names(20_000.0, false), ["stamp radius 5000 m", "stamp radius 40000 m"]);
        const { assert!(REGIONAL_RADII_M[1] <= planet_world_def::cells::CELL_EDGE_M, "the largest stamp an item can be") };
        // A smoke run: one altitude, the small hill, the brush and the region (the regional stamps and the ridge are measured-only).
        let kinds: Vec<CaseKind> = cases_at(200.0, true, R).iter().map(|c| c.kind).collect();
        assert_eq!(kinds, [CaseKind::Stamp, CaseKind::Brush, CaseKind::Region]);
        // Only the region case has an earlier state.
        assert!(cases_at(2_000.0, false, R).iter().all(|c| c.base.is_some() == (c.kind == CaseKind::Region)));
    }

    // spec: TEST-044
    #[test]
    fn the_regional_stamp_the_ridge_and_the_region_are_recorded_not_gated_and_say_what_they_are() {
        let run =
            CaseRun { levels: vec![LevelRow { level: 12, found: 3, drawn: 2, spacing_m: 1.0, below_spacing: 0 }], ..Default::default() };
        let row = |kind, size| CaseRow { kind, altitude_m: 2_000.0, radius_m: size, runs: vec![run.clone()] };
        let rows =
            [row(CaseKind::Stamp, 150.0), row(CaseKind::Stamp, 5_000.0), row(CaseKind::Line, 5_000.0), row(CaseKind::Region, 2_000.0)];
        assert_eq!(rows.iter().map(CaseRow::gated).collect::<Vec<_>>(), [true, false, false, false]);
        assert!(rows.iter().skip(1).all(|r| r.verdict() == "recorded"));
        let t = table(&rows);
        for label in ["| 2000 m | 150 m |", "| 2000 m | 5000 m |", "| 2000 m | 5000 m ridge |", "| 2000 m | 2000 m region |"] {
            assert!(t.contains(label), "{label} in {t}");
        }
        assert_eq!(t.matches("recorded").count(), 6, "the budget cell and the verdict of the three recorded rows: {t}");
    }

    // spec: TEST-043
    #[test]
    fn the_preview_cost_stamps_are_a_row_of_hills_at_the_cap_and_the_table_prints_the_counts_and_the_times() {
        let at = case_centre();
        for count in PREVIEW_COST_COUNTS {
            let stamps = cost_stamps(at, count, 400.0, R);
            assert_eq!(stamps.len(), count);
            assert!(stamps.iter().all(|s| s.kind == StampKind::Hill && s.sign == 1 && (s.dir.length() - 1.0).abs() < 1e-12));
        }
        assert_eq!(PREVIEW_COST_COUNTS, [0, 8, planet_frame::preview::MAX_PREVIEW_STAMPS]);
        let rows = [
            PreviewCost { altitude_m: 200.0, stamps: 32, flagged_nodes: 5, nodes: 40, gpu_ms: Some(1.25), wall_ms: 3.5, renders: 20 },
            PreviewCost { altitude_m: 200.0, stamps: 0, flagged_nodes: 0, nodes: 40, gpu_ms: None, wall_ms: 2.0, renders: 20 },
        ];
        let t = preview_cost_table(&rows);
        assert!(t.contains("| 200 m | 32 | 5 / 40 | 1.250 | 3.50 | 20 |") && t.contains("| 200 m | 0 | 0 / 40 | - | 2.00 | 20 |"), "{t}");
    }

    // spec: TEST-042
    #[test]
    fn a_brush_row_says_so_in_the_radius_column_of_all_three_tables() {
        let run =
            CaseRun { levels: vec![LevelRow { level: 12, found: 3, drawn: 2, spacing_m: 1.0, below_spacing: 0 }], ..Default::default() };
        let rows = [
            CaseRow { kind: CaseKind::Stamp, altitude_m: 200.0, radius_m: 150.0, runs: vec![run.clone()] },
            CaseRow { kind: CaseKind::Brush, altitude_m: 200.0, radius_m: 150.0, runs: vec![run] },
        ];
        for t in [table(&rows), stages_table(&rows), levels_table(&rows)] {
            assert!(t.contains("| 200 m | 150 m |") && t.contains("| 200 m | 150 m brush |"), "{t}");
        }
        assert_eq!(rows[1].radius_label(), "150 m brush");
        assert_eq!(exact_budget_ms(1000.0, 2000.0), EXACT_BUDGET_LARGE_MS, "a 1 km brush has the large budget");
    }

    // spec: TEST-042
    #[test]
    fn a_brush_case_is_previewed_as_its_chain_of_stamps_as_the_editor_does() {
        let before = WorldDefinition::single_planet(R, 7);
        for radius in BRUSH_RADII_M {
            let (spec, centre) = case_brush(radius, R);
            let mut edited = before.clone();
            edited.put_item_spec(BodyId::PLANET, spec.clone()).unwrap();
            let stamps = case_preview(&before, &edited, &spec, centre, R);
            assert!(!stamps.is_empty(), "the {radius} m brush is previewed: the chain of its stroke");
            assert!(stamps.len() <= planet_frame::preview::MAX_PREVIEW_STAMPS, "{} stamps over the cap", stamps.len());
        }
    }

    // spec: BUILD-032
    #[test]
    fn the_edit_report_names_its_mode_and_a_loaded_one_judges_the_gated_rows() {
        let run = CaseRun {
            preview_ms: Some(10.0),
            stages: Stages { drawn_exact_ms: Some(100.0), ..Default::default() },
            exact_ms: Some(100.0),
            ..Default::default()
        };
        let stamp = CaseRow { kind: CaseKind::Stamp, altitude_m: 200.0, radius_m: 150.0, runs: vec![run.clone()] };
        let region = CaseRow { kind: CaseKind::Region, altitude_m: 200.0, radius_m: 5000.0, runs: vec![run] };
        let quiet = planet_perf::gate::Validity::default();
        assert_eq!(planet_perf::mode_lines(&quiet), "mode: quiet\n");
        assert_eq!(loaded_section(std::slice::from_ref(&stamp), &quiet), "", "a quiet report has no loaded section");
        let load = planet_perf::gate::LoadRecord {
            cpu_pct: Some(30.0),
            cpu_perf_pct: Some(90.0),
            gpu_util_pct: None,
            gpu_temp_c: None,
            processes: Some(vec![]),
        };
        let loaded = planet_perf::gate::Validity { reasons: vec![], load: Some(load) };
        assert!(planet_perf::mode_lines(&loaded).starts_with("mode: loaded\nload: "));
        let section = loaded_section(&[stamp, region], &loaded);
        // preview 10 ms of 16 is 37.5 % under (loaded pass at 30 %); exact 100 ms of 300 is far under; the 5 km region is only recorded.
        assert!(section.contains("| 200 m | 150 m | preview | 10.0 | 16 | loaded pass |"), "{section}");
        assert!(section.contains("| drawn exact | 100.0 | 300 | loaded pass |"), "{section}");
        assert!(!section.contains("5000"), "{section}");
    }

    // spec: TEST-042
    #[test]
    fn a_row_without_a_preview_frame_is_judged_on_its_exact_time_alone() {
        let run = |exact: f64| CaseRun {
            stages: Stages { drawn_exact_ms: Some(exact), ..Default::default() },
            exact_ms: Some(exact),
            ..Default::default()
        };
        let row = |exact| CaseRow { kind: CaseKind::Brush, altitude_m: 200.0, radius_m: 150.0, runs: vec![run(exact)] };
        assert_eq!(row(200.0).verdict(), "ok (no preview)");
        assert_eq!(row(400.0).verdict(), "OVER (no preview)");
        let none = CaseRow { kind: CaseKind::Brush, altitude_m: 200.0, radius_m: 150.0, runs: vec![CaseRun::default()] };
        assert_eq!(none.verdict(), "no result", "no exact frame at all");
    }

    // spec: TEST-041
    #[test]
    fn the_report_is_written_into_an_output_directory_that_does_not_exist_yet() {
        let dir = std::env::temp_dir().join(format!("planet-editperf-{}", std::process::id())).join("a").join("b");
        let path = write_report(&dir, "table").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "table");
        assert!(path.ends_with("edit-latency.md"));
        std::fs::remove_dir_all(dir.parent().unwrap().parent().unwrap()).unwrap();
    }

    // spec: TEST-065
    #[test]
    fn the_horizon_diagnosis_counts_the_dropped_bakes_and_sums_the_steps() {
        let t0 = Instant::now();
        let rec = |key, start_ms: u64, end_ms: u64, made, step_ms| crate::horizonworld::BakeRecord {
            key,
            started: t0 + Duration::from_millis(start_ms),
            ended: Some(t0 + Duration::from_millis(end_ms)),
            step_ms,
            made,
        };
        let mut log =
            vec![rec((0, 1, 1), 5, 900, false, [1.0, 0.0, 800.0, 0.0]), rec((0, 1, 1), 900, 2900, true, [1.0, 2.0, 300.0, 1500.0])];
        log.push(crate::horizonworld::BakeRecord {
            ended: None,
            made: false,
            step_ms: [0.0; 4],
            ..rec((0, 2, 1), 900, 0, false, [0.0; 4])
        });
        let d = horizon_diag(&log, t0, Some(120.0));
        assert!(d.starts_with("edit to exact frame 120 ms; 0 bakes already running when the edit landed; first bake started 5 ms after the edit; 3 bakes, 1 made, 1 dropped"), "{d}");
        assert!(d.contains("still running\n"), "{d}");
        assert!(d.contains("| (0, 2, 1) | 900 | running | false |"), "{d}");
        assert!(d.contains("| (0, 1, 1) | 900 | 2900 | true | 1 | 2 | 300 | 1500 |"), "{d}");
        assert!(d.ends_with("| sum | | | | 2 | 2 | 1100 | 1500 |\n"), "{d}");
        assert!(horizon_diag(&[], t0, None).contains("0 bakes, 0 made, 0 dropped"));
    }

    // spec: TEST-066
    #[test]
    fn the_wait_for_a_quiet_horizon_ends_after_the_quiet_window_and_the_window_exceeds_the_jobs_settle_window() {
        assert!(HORIZON_QUIET.as_millis() as u64 > planet_streaming::horizonjobs::HorizonConfig::default().settle_ms);
        let t0 = Instant::now();
        let mut since = None;
        assert!(!horizon_quiet_over(&mut since, t0), "the first quiet frame starts the window");
        assert!(!horizon_quiet_over(&mut since, t0 + HORIZON_QUIET - Duration::from_millis(1)));
        assert!(horizon_quiet_over(&mut since, t0 + HORIZON_QUIET), "quiet for the whole window");
        since = None; // a bake in flight or a start resets it
        assert!(!horizon_quiet_over(&mut since, t0 + HORIZON_QUIET));
    }

    // spec: TEST-066
    #[test]
    fn the_wave_rows_are_informational_and_carry_no_verdict_column() {
        assert_eq!(horizon_wave_section(&[]), "");
        let run = CaseRun {
            stages: Stages {
                horizon: Some(vec![((0, 1, 1), Some(41_000.0), 1800.0), ((0, 2, 1), None, 4600.0)]),
                horizon_diag: Some(horizon_diag(&[], Instant::now(), Some(3000.0))),
                ..Stages::default()
            },
            ..CaseRun::default()
        };
        let t = horizon_wave_section(&[(1.0, 500.0, run)]);
        assert!(t.contains("informational, not judged"), "{t}");
        assert!(t.contains("| 1 m | 500 m | (0, 1, 1) | 1800 | 41000.0 |"), "{t}");
        assert!(t.contains("| 1 m | 500 m | (0, 2, 1) | 4600 | - |"), "{t}");
        assert!(!t.contains("verdict"), "no horizon table carries a verdict: {t}");
    }

    // spec: TEST-065
    #[test]
    fn the_horizon_table_has_a_row_per_touched_map_with_its_time_and_no_verdict() {
        let run = |maps: Vec<(planet_generators::chunkfield::ChunkKey, Option<f64>, f64)>| CaseRun {
            stages: Stages { horizon: Some(maps), ..Stages::default() },
            ..CaseRun::default()
        };
        let rows = vec![
            CaseRow {
                kind: CaseKind::Stamp,
                altitude_m: 200.0,
                radius_m: 400.0,
                runs: vec![run(vec![
                    ((2, 10, 11), Some(2_500.0), 120.0),
                    ((2, 11, 11), Some(12_000.0), 5_100.0),
                    ((2, 10, 12), None, 9_800.0),
                ])],
            },
            CaseRow { kind: CaseKind::Stamp, altitude_m: 2_000.0, radius_m: 50.0, runs: vec![run(Vec::new())] },
            CaseRow { kind: CaseKind::Stamp, altitude_m: 2_000.0, radius_m: 100.0, runs: vec![CaseRun::default()] },
        ];
        let t = horizon_table(&rows);
        let lines: Vec<&str> = t.lines().collect();
        assert!(lines[0].ends_with("| edit to map ms |") && !t.contains("verdict"), "{t}");
        assert!(lines[2].contains("(2, 10, 11)") && lines[2].ends_with("| 120 | 2500.0 |"), "{t}");
        assert!(lines[3].ends_with("| 5100 | 12000.0 |"), "a slow map is a number, not a verdict: {t}");
        assert!(lines[4].ends_with("| 9800 | - |"), "a map that never landed: {t}");
        assert!(lines[5].ends_with("| - | - | - |") && lines[6].ends_with("| - | - | - |"), "a case that touched no map: {t}");
    }
}
