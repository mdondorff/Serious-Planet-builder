//! `planet editor`: the viewer window (VIEW-001 to VIEW-006, ADR 0042 point 4). A thin `winit` loop around decisions that live in
//! GPU-free crates: the adapter gate (`planet_frame::adapter`), the flight clock, the key commands, the free camera and the title
//! (`planet_frame::viewer`), the pipelined loop (`pipelined::Rig`) and the plan. `render` owns the surface (ADR 0015); nothing
//! here names a graphics API type.
//!
//! The window runs the scripted orbit-to-1 m flight (the `dive` script of ADR 0032) on the injected clock, on today's debug path.
//! `--smoke` is the test mode: it opens the window, drives the keys through the same command path for a few dozen frames and
//! closes it. Where there is no display it stops with an error that starts with [`NO_DISPLAY`], which a test reports as a skip.

use crate::coupledworld::Standing;
use crate::editwin::{EditKey, EditRuntime, Pointer, EDIT_KEYS_HELP, SMOKE_EDIT_FRAMES};
use crate::pipelined::Rig;
use crate::worldfield::WorldTerrain;
use crate::{err, Options};
use planet_core::TileId;
use planet_editor::layout::Layout;
use planet_frame::globe::{marker_at, visible_markers, wheel_zoom_factor, ClickTracker, Marker, ScreenMarker, Viewport, HIT_RADIUS_PX};
use planet_frame::look::file::LookParams;
use planet_frame::mouselook::{Grab, GrabChange, GRAB_ORDER};
use planet_frame::pathlog::PathLog;
use planet_frame::pick::PickLimits;
use planet_frame::scenes::{build_script_at, DrawnSet, StreamScene, SITE_LAT_DEG, SITE_LON_DEG};
use planet_frame::viewer::{
    lit_warm_plan, mode_label, view_coverage, viewer_lit_plan, Command, ExposureReading, FrameStats, Held, Readiness, SmokeCounts,
    TitleInfo, ViewCoverage, ViewerState, KEYS_HELP,
};
use planet_frame::water::{empty_water_plan, WaterTileCache};
use planet_frame::{Camera, ControllerParams, LodParams, TerrainRequest, TerrainView};
use planet_generators::height::HeightField;
use planet_render::{AdapterPolicy, GpuContext, Presented, WindowSurface};
use planet_streaming::{Clock, SystemClock};
use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalSize;
use winit::event::{DeviceEvent, DeviceId, ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{CursorGrabMode, Window, WindowId};

/// The start of the error of a run that found no display to open a window on: a test reports it as a skip with this reason.
pub const NO_DISPLAY: &str = "no display: ";

/// Frames the smoke run drives before it closes the window.
const SMOKE_FRAMES: u64 = 48;

/// The `(latitude, longitude)` in degrees the scripted descent opens over (GEN-108): the `--site` option if given, else the world definition's `[world] site`, else the land
/// the default site's shore walk finds ([`planet_frame::litscenes::default_land_site`], at the definition's sea level): a pure function of the world.
pub fn descent_site(option: Option<(f64, f64)>, world: &WorldTerrain, field: &dyn HeightField, radius_m: f64) -> (f64, f64) {
    let def = world.definition();
    if let Some(site) = option.or_else(|| def.site()) {
        return site;
    }
    let level_m = def.sea(planet_world_def::BodyId::PLANET).map_or(0.0, |s| s.level_m);
    let is_sea = |d: planet_core::Vec3| crate::litperf::carries_sea(world, d);
    planet_frame::litscenes::default_land_site(&is_sea, &|d| field.height(d), level_m, (SITE_LAT_DEG, SITE_LON_DEG), radius_m)
}
/// The pose the viewer starts at over a commit opened in memory (VIEW-069): the eye 20 km behind the anchor and 25 km above the ground,
/// looking north 50 degrees down (the E1 cluster still).
pub fn commit_start_pose() -> crate::stills::Pose {
    crate::stills::Pose {
        name: "commit-start".into(),
        altitude_m: 25_000.0,
        back_m: 20_000.0,
        heading_deg: 0.0,
        pitch_deg: 50.0,
        sun_local_hours: 13.0,
        sun_declination_deg: 0.0,
        view: None,
    }
}

/// The anchor of the start pose over a commit (VIEW-069): `--site` when given, else the centre of the commit's tiles.
pub fn commit_start_anchor(region: &crate::worldfield::CommitRegion, site: Option<(f64, f64)>) -> Option<planet_core::Vec3> {
    match site {
        Some((lat, lon)) => Some(planet_core::Vec3::from_lat_lon(lat.to_radians(), lon.to_radians())),
        None => region.centre(),
    }
}

/// What the title says of the camera and the commit's region (VIEW-069): over the region the layer, lakes and rivers of the commit lie on
/// the exact base; elsewhere the viewer draws the coarse in-memory bake.
pub fn region_text(region: &crate::worldfield::CommitRegion, camera_position: planet_core::Vec3) -> &'static str {
    if region.contains(camera_position.normalized()) {
        "inside the region"
    } else {
        "outside the region: coarse base"
    }
}

/// Frames after which a smoke run that has presented nothing gives up (a window that is never shown is not a pass).
const SMOKE_GIVE_UP: u64 = 1500;
/// Seconds between the title updates, and between the GPU-time samples.
const TITLE_PERIOD_MS: u64 = 500;
/// The smoke run reports sooner, so that its short run shows a title.
const SMOKE_TITLE_PERIOD_MS: u64 = 100;
const GPU_SAMPLE_PERIOD: Duration = Duration::from_secs(1);

/// Whether a key press is the camera's and the commands': it is when the world gets it (no text field has the focus), and always while the
/// pointer is captured (looking around: the cursor is hidden and cannot have clicked into a field, so a focus left over from before the
/// capture must not swallow the movement keys).
pub fn key_goes_to_world(world: bool, captured: bool) -> bool {
    world || captured
}

/// Whether a key event is the user's: a release always is (it lets go of a held key), a press only when winit did not make it up on a
/// focus gain (VIEW-022).
pub fn key_press_counts(down: bool, synthetic: bool) -> bool {
    !(down && synthetic)
}

/// The name the key table knows a key by: the `Debug` name of its `KeyCode` (VIEW-055).
pub fn key_name(code: KeyCode) -> String {
    format!("{code:?}")
}

/// The command a key press asks for, if any (from the key table, VIEW-055).
pub fn key_command(code: KeyCode) -> Option<Command> {
    planet_frame::keytable::command_for(&key_name(code))
}

/// What a mouse button does in the editor mode (VIEW-022).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditMouse {
    /// The left button went down in the world: press.
    Press,
    /// The left button went up, wherever: release.
    Release,
    /// The right button went down: look around while it is held.
    StartLook,
    /// The right button went up: stop looking.
    EndLook,
}

/// The decision for a mouse button in the editor mode. `world` says the event is the world's (not a panel's), `captured` that the pointer is
/// captured (looking around), `holding` that the left button holds an edit.
pub fn edit_mouse_action(button: MouseButton, state: ElementState, world: bool, captured: bool, holding: bool) -> Option<EditMouse> {
    match (button, state) {
        // A press while the pointer is captured is not at the cursor the window last saw: it does nothing.
        (MouseButton::Left, ElementState::Pressed) if world && !captured => Some(EditMouse::Press),
        (MouseButton::Left, ElementState::Released) => Some(EditMouse::Release),
        // Looking around waits for the left button: a handle held is not let go of by a second button.
        (MouseButton::Right, ElementState::Pressed) if world && !holding => Some(EditMouse::StartLook),
        (MouseButton::Right, ElementState::Released) => Some(EditMouse::EndLook),
        _ => None,
    }
}

/// Whether the scripted descent (`cameras` of it, one per frame step) has played to its last camera at flight time `t_s`: the editor mode of
/// `--edit --site` turns on there, where the free camera takes the flight's landing pose (VIEW-022).
pub fn descent_finished(t_s: f64, cameras: usize) -> bool {
    t_s >= cameras.saturating_sub(1) as f64 * planet_frame::scenes::FRAME_STEP_S
}

/// The store the viewer opens (VIEW-052): `--store`; none for a commit or region boxes (the production base computed in memory, VIEW-069, VIEW-077), a smoke run,
/// a definition of its own or a bake size asked for (the default store holds the default world only); else the default store, if one is on disk.
pub fn viewer_store(o: &crate::Options, root: &Path, env: Option<PathBuf>) -> Option<PathBuf> {
    match &o.store {
        Some(dir) => Some(dir.clone()),
        None if o.commit.is_some() || o.regions.is_some() => None,
        None if o.smoke || o.world.is_some() || o.given.contains("--global-res") => None,
        None => crate::worldfield::default_store_in(root, env),
    }
}

/// The cells a face edge of the class-source base computed in memory for an editor run given `--regions` or `--world` and no `--store` or `--commit` (VIEW-052): the base
/// `bake-region` bakes against, at the size `--commit` reads outside its tiles (`--global-res N`: N); `None` for other runs, which keep their bake. Not under `--smoke`.
pub fn class_base_res(o: &crate::Options) -> Option<u32> {
    let wanted = o.store.is_none() && o.commit.is_none() && !o.smoke && (o.regions.is_some() || o.world.is_some());
    wanted.then(|| if o.given.contains("--global-res") { o.global_res } else { crate::worldfield::MAX_RUN_BAKE_RES })
}

/// Whether the editor mode starts on (VIEW-022, VIEW-077): `--edit`, or region boxes to edit (`--regions`, or a regions file beside `--world`), so the Sites tab and the boxes show without Tab.
pub fn editor_starts_on(edit: bool, regions_given: bool, regions_file: Option<&Path>) -> bool {
    edit || regions_given || regions_file.is_some_and(Path::is_file)
}

/// The launch options an F9 bundle records (VIEW-071): the regions file with its rivers mode, the look and the folder of the pack bound
/// (`ground`, given or discovered), as absolute paths; the commit and the site stay in their own fields.
pub fn launch_record(o: &crate::Options, ground: Option<&Path>) -> planet_frame::BundleWorld {
    planet_frame::BundleWorld {
        open_regions: o.regions.as_deref().map(absolute_text),
        open_rivers: o.regions.as_ref().map(|_| o.rivers),
        open_look: o.look.as_deref().map(absolute_text),
        open_ground_pack: ground.map(absolute_text),
        ..Default::default()
    }
}

/// A path as an F9 bundle records it (VIEW-071): absolute, so a replay from another folder finds it.
fn absolute_text(p: &Path) -> String {
    std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf()).to_string_lossy().into_owned()
}

/// What to do when the default store cannot be read: the ways to a world without it.
pub fn default_store_ways_out(dir: &Path) -> String {
    format!(
        "{} is the default store (no --store given): open a commit with --commit DIR, bake in memory with --global-res N, or make a current store with `cargo xtask store`",
        dir.display()
    )
}

/// Whether the window plays the scripted descent over `--site` before the editor mode (`--edit`) turns on: not in a smoke run, which turns the
/// mode on itself, and not without a site, where the mode starts on as before (VIEW-022).
pub fn site_descent_wanted(edit: bool, site_given: bool, smoke: bool) -> bool {
    edit && site_given && !smoke
}

/// One frame of the wait for the end of the descent, as (still waiting, turn the editor mode on now): a mode already on (a Tab) ends the wait
/// without a toggle, the last camera of the flight turns it on, and otherwise the wait goes on (VIEW-022).
pub fn descent_wait_step(waiting: bool, edit_on: bool, t_s: f64, cameras: usize) -> (bool, bool) {
    if !waiting || edit_on {
        return (false, false);
    }
    let done = descent_finished(t_s, cameras);
    (!done, done)
}

/// What the editor mode does to the camera and the overview this frame (VIEW-022), as (end the overview, take the free camera): turning
/// the mode on ends the overview once (`end_overview` is that one request, taken by the caller), and while the mode is on and no overview
/// is shown the camera is the free one. The overview shown later with G stays.
pub fn mode_camera_steps(end_overview: bool, edit_on: bool, globe: bool, free: bool) -> (bool, bool) {
    let end_globe = end_overview && globe;
    let globe_after = globe && !end_globe;
    (end_globe, edit_on && !globe_after && !free)
}

/// The viewer commands the editor mode does not take: it edits from the free camera (VIEW-022); the overview (G) is shown as before.
pub fn editor_mode_blocks(cmd: Command) -> bool {
    matches!(cmd, Command::ToggleCamera)
}

/// The key of the editor mode a key press asks for, if any (VIEW-022).
///
/// Undo and redo are the keys *labelled* Z and Y, whatever the layout (`logical` is the character of the key; on a QWERTZ keyboard the
/// physical key `KeyZ` is labelled Y); without a character the physical keys of a QWERTY keyboard stand in. The rest are physical keys.
pub fn edit_key(code: KeyCode, logical: Option<&str>, ctrl: bool, shift: bool) -> Option<EditKey> {
    let (z, y) = match logical {
        Some(c) => (c.eq_ignore_ascii_case("z"), c.eq_ignore_ascii_case("y")),
        None => (code == KeyCode::KeyZ, code == KeyCode::KeyY),
    };
    if ctrl && z {
        return Some(if shift { EditKey::Redo } else { EditKey::Undo });
    }
    if ctrl && y {
        return Some(EditKey::Redo);
    }
    if logical == Some("?") {
        return Some(EditKey::Help);
    }
    planet_frame::keytable::edit_key_for(&key_name(code))
}

/// Set or clear the held key `code` stands for; `false` when the key is not a held key.
pub fn set_held(held: &mut Held, code: KeyCode, down: bool) -> bool {
    match planet_frame::keytable::held_for(&key_name(code)) {
        Some(slot) => {
            *slot.slot(held) = down;
            true
        }
        None => false,
    }
}

/// What the run needs besides the window.
struct Config {
    size: (u32, u32),
    /// The ground texture pack of `--ground-pack` (REND-091), loaded once before the device opens.
    ground: Option<planet_render::groundpack::GroundPack>,
    lod: LodParams,
    seed: u64,
    smoke: bool,
    /// Draw the editor UI (VIEW-011); `--no-ui` turns it off.
    ui: bool,
    /// Start in the editor mode (`--edit`, VIEW-022).
    edit: bool,
    /// `--edit` with `--site` (not a smoke run): the scripted flight descends over the site first, and the editor mode turns on where it ends.
    site_descent: bool,
    /// The directory the edits are written to and loaded from (`--items`).
    items: Option<PathBuf>,
    /// Where site bookmarks live outside `WorldDefinition` (`--bookmarks`, VIEW-073, VIEW-075).
    bookmarks: Option<PathBuf>,
    /// The regions file the Sites tab edits (`--regions`, else beside `--world`; none under `--smoke`; VIEW-077), and the world's options for the open command.
    regions: Option<PathBuf>,
    /// `--regions` was given (the editor mode starts on, VIEW-077).
    regions_given: bool,
    world_args: crate::regionedit::WorldArgs,
    /// The panel layout (`--editor-layout`, VIEW-018).
    layout: Layout,
    /// `--preview-l1`: the cells a face edge of the level-1 preview's grid (VIEW-068).
    preview_l1: Option<usize>,
    /// Frames a smoke run drives before it closes the window (`--frames`, default [`SMOKE_FRAMES`]).
    smoke_frames: u64,
    vsync: bool,
    /// The clipmap shadow pass runs with the lit frames (on unless `--no-shadow-march`).
    shadow_march: bool,
    policy: AdapterPolicy,
    gen: planet_streaming::GenWorkers,
    /// The most tiles the streamer keeps resident (`--resident-cap`, VIEW-070).
    resident_cap: usize,
    /// The run's `--commit` (absolute) and `--site` (`LAT,LON` degrees), recorded in an F9 bundle so that a window replay reopens the same world (VIEW-071).
    open_commit: Option<String>,
    open_site: Option<String>,
    /// The run's `--regions`, `--rivers` (with the regions), `--look` and ground pack, recorded in an F9 bundle so that a flight replay opens the
    /// world, look and pack the window drew (VIEW-071, BUILD-094).
    open_regions: Option<String>,
    open_rivers: Option<bool>,
    open_look: Option<String>,
    open_ground_pack: Option<String>,
    initial_view: usize,
    /// Where the terrain comes from, for the title: the store the editor opened, or the in-memory preview bake (VIEW-052).
    world_label: String,
    /// Pre-fill and bake progress of the world, fixed for the run.
    base_readiness: Readiness,
    radius_m: f64,
    /// The water level W the lit plan shades against: the sea of the definition (ADR 0041 point 1; the sea is M5's only producer).
    water_level_m: f64,
    /// `--cover on`: the cover feed draws the placed rocks and grass (REND-096).
    cover: bool,
    draw: Option<planet_render::DrawMode>,
    upload: Option<planet_render::UploadMode>,
    /// The body's look at the start (`--look`, the file beside `--world`, else the Earth defaults): the sun, units, exposure range and
    /// atmosphere of the lit path (VIEW-007); the running window's is `Running::look` (LOOK-014).
    look: LookParams,
    /// Full loaded look file (all sections and bodies preserved when the Materials tab saves `.look.toml`, LOOK-015).
    look_file: planet_frame::look::file::LookFile,
    /// Target `.look.toml` save path (`--look`, else beside `--world`, else `None`).
    look_save_path: Option<PathBuf>,
    /// Whether the lit path draws the atmosphere at the start (the look's atmosphere fits the body); the lit path starts on, the debug path with L.
    atmosphere: bool,
    /// The watcher of the look file (LOOK-014): `--look F`, else the file beside `--world`; none for a run without either.
    look_watch: Option<crate::lookload::LookWatcher>,
    /// The `--world` file path when opened from a definition file, for the editor and watcher.
    world_path: Option<PathBuf>,
    /// The watcher of the `--world` file for live `[surface_material.*]` hot-swap; none without `--world`.
    world_watch: Option<crate::worldload::WorldWatcher>,
    /// The liquid table of the world definition (WDEF-006): what the water tiles are made of.
    liquids: planet_world_def::LiquidTable,
    /// The item markers of the globe overview (`--marker`, VIEW-013).
    markers: Vec<Marker>,
}

/// What the look reloads of the run did (LOOK-014).
#[derive(Default)]
struct LookReloads {
    /// Reloads whose first frame was presented.
    count: u64,
    /// Files the watcher refused (a bad file, or one that could not be read).
    refused: u64,
    /// Reloads that changed the atmosphere flag.
    flag_changes: u64,
    /// The modification time of the file of a reload whose frame is not presented yet.
    pending: Option<Option<std::time::SystemTime>>,
    /// The worst time from a file's modification time to the end of the frame that presented its look.
    worst_ms: f64,
}

/// The frame at which a smoke run with `PLANET_SMOKE_LOOK_EDIT` writes the scripted edit over the watched look file (LOOK-014).
const SMOKE_LOOK_EDIT_FRAME: u64 = 12;

/// What the globe overview did in the run (the smoke summary reports it).
#[derive(Default)]
struct GlobeStats {
    frames: u64,
    markers_shown_max: usize,
    flights: u64,
    landings: u64,
}

/// Frames the gate waits after its edit script ends, before the camera path starts: the edited tiles are refreshed.
const GATE_SETTLE_FRAMES: u64 = 240;

/// The settling frames of this run: `PLANET_GATE_SETTLE` frames, else [`GATE_SETTLE_FRAMES`] (the small world in CI uses fewer: its software frames are slow).
fn gate_settle_frames() -> u64 {
    std::env::var("PLANET_GATE_SETTLE").ok().and_then(|v| v.parse().ok()).unwrap_or(GATE_SETTLE_FRAMES)
}

/// Frames after which a gate run that has not finished fails (a hung edit script or path).
const GATE_GIVE_UP: u64 = 400_000;

/// The no-degradation gate of a window run (`PLANET_GATE`, TEST-061): the counters, the camera path of `PLANET_GATE_PATH` and the file of
/// `PLANET_GATE_REPORT` the report goes to.
struct GateRun {
    gate: crate::gate::Gate,
    replay: Option<crate::gate::Replay>,
    report: Option<PathBuf>,
    /// The frame the edit script ended at.
    edit_done_at: Option<u64>,
}

impl GateRun {
    fn from_env() -> Result<Option<GateRun>, String> {
        if std::env::var_os("PLANET_GATE").is_none() {
            return Ok(None);
        }
        let replay = match std::env::var_os("PLANET_GATE_PATH") {
            Some(p) => {
                let text = std::fs::read_to_string(&p).map_err(|e| format!("PLANET_GATE_PATH {}: {e}", PathBuf::from(&p).display()))?;
                Some(crate::gate::Replay::from_text(&text).map_err(|e| format!("PLANET_GATE_PATH {}: {e}", PathBuf::from(&p).display()))?)
            }
            None => None,
        };
        Ok(Some(GateRun {
            gate: Default::default(),
            replay,
            report: std::env::var_os("PLANET_GATE_REPORT").map(PathBuf::from),
            edit_done_at: None,
        }))
    }

    /// Whether the edit script ended, the settling frames passed and the path (if any) was replayed to its end.
    fn finished(&self, frames: u64, now_ms: u64) -> bool {
        self.edit_done_at.is_some_and(|at| frames >= at + gate_settle_frames())
            && self.replay.as_ref().is_none_or(|r| r.started() && r.pose(now_ms).1)
    }
}

/// Everything that exists once the window does.
struct Running {
    /// The editor UI (VIEW-011): egui in the frame after the tone map; `None` with `--no-ui`.
    ui: Option<crate::ui::EditorUi>,
    /// The editor mode (VIEW-022); present with the UI, on or off.
    edit: Option<EditRuntime>,
    /// Control and shift are down (the keys of the editor mode).
    ctrl: bool,
    shift: bool,
    /// The primary button is down in the world in the editor mode.
    edit_down: bool,
    /// The markers of the edits on the overview this frame, and their labels (VIEW-022).
    edit_markers: Vec<Marker>,
    marker_labels: HashMap<u64, String>,
    /// The tiles the last plan wanted: what the overview's markers are found over.
    last_wanted: Vec<TileId>,
    /// Turning the mode on ends the overview, once.
    end_overview: bool,
    /// The editor mode waits for the end of the scripted descent (`--edit --site`, VIEW-022).
    descent_wait: bool,
    window: Arc<Window>,
    ctx: GpuContext,
    surface: WindowSurface,
    rig: Rig,
    viewer: ViewerState,
    stats: FrameStats,
    /// The phases of the frame and the lock waits of the main thread (VIEW-056).
    stall: crate::stall::StallProbe,
    /// The camera's position at the last height warm-up and when (the velocity the next warm-up looks ahead along).
    warm_prev: Option<(u64, planet_core::Vec3)>,
    /// What the scheduler counted in the last frame, for a stall report.
    last_counts: planet_frame::managed::FrameCounts,
    /// The residency over the run, printed when the window closes (VIEW-070).
    residency: crate::pipelined::ResidencyLog,
    /// The GPU allocator after the start-up (VIEW-070): the closing lines set it beside the end.
    gpu_start: String,
    last_ms: Option<u64>,
    last_gpu_sample: Instant,
    gpu_ms: Option<f64>,
    report: Option<planet_frame::viewer::StatsReport>,
    readiness: Readiness,
    world_label: String,
    altitude_m: f64,
    frames: u64,
    presented: u64,
    skipped: Option<&'static str>,
    views_seen: usize,
    adapter_line: String,
    /// Whether the lit frames draw the atmosphere (decided again at a look reload, LOOK-014).
    atmosphere: bool,
    /// The look the lit frames draw: the start's, then the last good file the watcher read (LOOK-014).
    look: LookParams,
    /// The look file's watcher and what its reloads did.
    look_watch: Option<crate::lookload::LookWatcher>,
    look_reloads: LookReloads,
    /// The `--world` file's watcher for live `[surface_material.*]` hot-swap without tile re-bake.
    world_watch: Option<crate::worldload::WorldWatcher>,
    /// The last title set (the smoke run prints it).
    last_title: String,
    /// The exposure the last sampled lit frame was shown at (the title).
    exposure: Option<ExposureReading>,
    /// What the smoke run counts (VIEW-005); kept in every run, judged only in the smoke run.
    counts: SmokeCounts,
    /// The per-tile answers of the water selection query (ADR 0051 point 6, option 1), kept for the life of the run.
    water_cache: WaterTileCache,
    /// The river coverage cache of the run (REND-064): built from the world's river source on the first lit frame, filled by prefetch jobs of the terrain share.
    river_cov: Option<crate::rivers::RiverCoverage>,
    /// The fine-channel atlas's slots (STRM-090) with the readers they were built from: dropped with them when the world changes.
    atlas_slots: Option<crate::atlasplan::RunAtlas>,
    /// The surface material part's rules per tile (REND-080).
    material_rules: crate::matplan::MaterialRules,
    /// The cover feed of `--cover on` (REND-096).
    cover: Option<crate::coverfeed::CoverFeed>,
    /// The nodes of the last lit frame whose river coverage was not built yet (they drew no river).
    river_not_ready: u32,
    /// The scale references in the world (VIEW-050) and whether they are dropped.
    scale_refs: Vec<planet_frame::scalerefs::RefBox>,
    scale_refs_on: bool,
    /// The lens the world was asked for and the one the resident tiles were last refreshed with (VIEW-053).
    coupled_asked: Option<planet_generators::coupled::CoupledLens>,
    coupled_shown: Option<planet_generators::coupled::CoupledLens>,
    /// The no-degradation gate (`PLANET_GATE`, TEST-061): its counters, the camera path to replay and the file the report goes to.
    gate: Option<GateRun>,
    /// The sun of the last lit plan before the editing light, for the title's local solar time (VIEW-054).
    sun_dir: [f32; 3],
    /// Whether a lit plan has set `sun_dir` yet: until then it is a placeholder the F9 files must not record (VIEW-084).
    sun_seen: bool,
    /// Where the camera was on the last frame, planet-fixed.
    camera_position: planet_core::Vec3,
    /// The clipmap shadow pass's planner and last plan (`--shadow-march`).
    shadow: Option<crate::shadowrig::ShadowRig>,
    coupled_standing: Standing,
    /// The item markers of the globe overview, the ones the overview shows this frame (window pixels) and the one under the cursor.
    markers: Vec<Marker>,
    screen_markers: Vec<ScreenMarker>,
    hover: Option<u64>,
    /// The free camera's ground, read on a thread of its own (VIEW-061).
    ground: crate::cameraground::CameraGround,
    /// The cursor in render pixels, the camera of the last frame (what a click on the overview is traced through) and a press in progress.
    cursor: [f64; 2],
    /// What a click at the cursor would do in the overview (VIEW-045), kept from the last cursor move; `None` outside the overview.
    click_target: Option<planet_frame::globe::ClickTarget>,
    /// The cursor is the pointer (a click acts here), as last set on the window.
    pointer_cursor: bool,
    last_camera: Camera,
    /// The last minute of camera poses at 10 Hz and the files F9 has written (VIEW-024).
    path: PathLog,
    repro_files: u64,
    /// What the console and the crash directory get of the plan refusals (VIEW-040).
    refusals: planet_frame::pipeline::RefusalReporter,
    /// What the console gets of the tiles held back from refinement (ADR 0074, VIEW-040).
    capped_log: planet_frame::pipeline::CappedReporter,
    /// How many drawn nodes are in each tile state in the last frame drawn with the stale-tile overlay (VIEW-044), for the title.
    tile_states: [usize; 5],
    /// The notice the title and the overlay show after F9 and the clock time it is shown until.
    notice: Option<(String, u64)>,
    /// The variant label of this run and the build it was compiled in (VIEW-085).
    label: String,
    build: planet_frame::overlay::BuildInfo,
    press: ClickTracker,
    globe_stats: GlobeStats,
    /// The item sweep (`PLANET_SWEEP`, `crate::sweep`): the camera goes to every item of `--items` and the run ends after the last stop.
    sweep: Option<crate::sweep::Sweep>,
}

impl crate::framestep::RigHost for Running {
    /// The window's rig with the coarse view's flag and its refusal count (F4, VIEW-014).
    fn parts(&mut self) -> crate::framestep::RigParts<'_> {
        crate::framestep::RigParts {
            ctx: &self.ctx,
            rig: &mut self.rig,
            coarse: Some((&mut self.viewer.coarse_lod, &mut self.counts.coarse_lod_refusals)),
        }
    }
}

struct App<'w> {
    cfg: &'w Config,
    world: &'w Arc<WorldTerrain>,
    /// The height field the window picks and reads the ground from; rebuilt when the edits change the definition.
    field: Arc<dyn HeightField>,
    /// What the world's field was built from ([`WorldTerrain::field_stage`]); a change builds `field` and the plan's height bound again.
    field_stage: Option<planet_generators::coupled::CoupledLens>,
    /// The world's last seen [`WorldTerrain::geometry_epoch`]; moves on live `[relief.0]` reloads too so `field` stays in sync.
    geometry_epoch: u64,
    /// The plan parameters: the configured ones, with the height bound raised to the field's maximum when the stamps lift it (VIEW-022).
    lod: LodParams,
    cameras: &'w [Camera],
    /// The size of the 3D target in pixels: the window's inner size, as of the last resize that has settled (it starts as `--size`).
    size: (u32, u32),
    /// A resize the window reported and the time it did (the target follows when the size has held for [`RESIZE_SETTLE_MS`]).
    pending_resize: Option<((u32, u32), u64)>,
    clock: Arc<SystemClock>,
    params: ControllerParams,
    state: Option<Running>,
    error: Option<String>,
    summary: Option<String>,
    /// What the residency did over the run, taken when the window closes or the smoke run ends (the state may be gone by then, VIEW-070).
    closing: Option<String>,
}

/// How long a window size must hold before the 3D target is made again at it, milliseconds (an edge drag sends a size per mouse move).
const RESIZE_SETTLE_MS: u64 = 150;

/// The target size a pending window resize asks for now: the pending size when it differs from the current one and has held for
/// [`RESIZE_SETTLE_MS`].
pub fn resize_due(current: (u32, u32), pending: Option<((u32, u32), u64)>, now_ms: u64) -> Option<(u32, u32)> {
    pending.filter(|(size, at)| *size != current && now_ms.saturating_sub(*at) >= RESIZE_SETTLE_MS).map(|(size, _)| size)
}

/// The window's report of a new size: the pending resize it makes (a size of 0, a minimised window, leaves what was pending).
pub fn on_resized(pending: Option<((u32, u32), u64)>, width: u32, height: u32, now_ms: u64) -> Option<((u32, u32), u64)> {
    if width > 0 && height > 0 {
        Some(((width, height), now_ms))
    } else {
        pending
    }
}

/// The plan parameters of a window resized to `height` (VIEW-006): the start's with its tolerance at the same share of the height, and the
/// height bound in use (an edit may have raised it over the start's).
pub fn resized_lod(start: &LodParams, current: &LodParams, height: u32) -> LodParams {
    LodParams { max_height_m: current.max_height_m, ..start.for_target_height(height) }
}

/// The aspect (width over height) of a target size, as the camera's projection takes it.
pub fn aspect_of(size: (u32, u32)) -> f64 {
    f64::from(size.0) / f64::from(size.1.max(1))
}

/// How long the title keeps the notice of an F9 capture, milliseconds (VIEW-026).
const NOTICE_MS: u64 = 8_000;

/// Where F9 writes its files: `PLANET_REPRO_DIR`, else `target/review` (VIEW-024).
fn repro_dir() -> PathBuf {
    std::env::var_os("PLANET_REPRO_DIR").map_or_else(|| PathBuf::from("target/review"), PathBuf::from)
}

impl App<'_> {
    /// F9 (VIEW-024): `frame-<n>-path.txt` (the camera path of the last minute) and `frame-<n>.bundle` (the terrain repro bundle of this
    /// frame's request over the world as the window holds it, edits included) in [`repro_dir`]; `cargo xtask repro` replays the bundle.
    fn save_repro(&self, st: &Running, camera: Camera, view: TerrainView) -> Result<String, String> {
        let dir = repro_dir();
        std::fs::create_dir_all(&dir).map_err(|e| format!("creating {}: {e}", dir.display()))?;
        let n = st.frames;
        // The camera path of the last minute first: a bundle that cannot be written never loses it.
        let path_path = dir.join(format!("frame-{n}-path.txt"));
        std::fs::write(&path_path, st.path.to_text()).map_err(|e| format!("writing {}: {e}", path_path.display()))?;
        let bundle_path = dir.join(format!("frame-{n}.bundle"));
        let bundle =
            self.repro_bundle(st, camera, view).map_err(|e| format!("{e} (the camera path was written to {})", path_path.display()))?;
        std::fs::write(&bundle_path, bundle.to_text()).map_err(|e| format!("writing {}: {e}", bundle_path.display()))?;
        // The last frame the renderer submitted, as the final tone-mapped colour target: without the egui panels (they are painted on the
        // swapchain image only). `frame-N-clean.png` is the scene alone; `frame-N.png` has the overlay's lines drawn in (VIEW-085), whether or
        // not the overlay is shown. A failed write is said in the notice, it does not lose the bundle.
        let png = write_frame_pictures(&dir, n, st.rig.renderer.read_color(&st.ctx), &overlay_lines_now(st, self.clock.now_ms(), false));
        Ok(format!("{}{png}", st.path.saved_notice(n, &dir.display().to_string())))
    }

    /// The terrain repro bundle of this frame's request over the world as the window holds it: the definition text and, with edits, each
    /// item's file text (VIEW-024).
    fn repro_bundle(&self, st: &Running, camera: Camera, view: TerrainView) -> Result<planet_frame::TerrainBundle, String> {
        let request = self.request(camera, view, st.viewer.coarse_lod);
        let plan = planet_frame::plan_terrain_cached(&request, self.field.as_ref(), &mut planet_frame::SelectionCache::new())
            .map_err(|e| format!("planning the frame for the bundle: {e}"))?;
        let definition = self.world.definition();
        let items: Vec<_> = st.edit.as_ref().map(|e| e.session.editor().items().cloned().collect()).unwrap_or_default();
        let (toml, item_texts) = crate::reproworld::record_world(&definition, &items)?;
        Ok(planet_frame::TerrainBundle {
            generator_version: planet_generators::GENERATOR_VERSION,
            implementation_id: planet_generators::IMPLEMENTATION_ID.to_string(),
            mesh_version: planet_generators::mesh::MESH_VERSION,
            definition_hash: definition.hash(),
            // The surface material hash of the world's body (WDEF-022, CON-19), beside the definition hash.
            material_hash: Some(planet_generators::surface_material::surface_material_hash(&definition, planet_world_def::BodyId::PLANET)),
            // The cover kind table hash of the world's body (WDEF-024, ADR 0145 point 7, CON-19).
            cover_hash: Some(definition.cover(planet_world_def::BodyId::PLANET).content_hash()),
            // Short alphanumeric build hash (< 16 chars) beside the full commit and stamp (VIEW-085, CON-19).
            build_hash: Some(crate::buildinfo::short_hash()),
            adapter: st.ctx.adapter_key(),
            commit: crate::crash::bundle_commit(),
            build: Some(crate::buildinfo::stamp()),
            sun: st.path.sun(),
            world: Some(planet_frame::BundleWorld {
                height_field: self.world.id().to_string(),
                global_res: self.world.global_res(),
                definition_toml: toml,
                items: item_texts,
                open_commit: self.cfg.open_commit.clone(),
                open_site: self.cfg.open_site.clone(),
                open_regions: self.cfg.open_regions.clone(),
                open_rivers: self.cfg.open_rivers,
                open_look: self.cfg.open_look.clone(),
                open_ground_pack: self.cfg.open_ground_pack.clone(),
            }),
            request,
            plan,
        })
    }

    fn fail(&mut self, el: &ActiveEventLoop, e: String) {
        if self.error.is_none() {
            self.error = Some(e);
        }
        el.exit();
    }

    fn start(&mut self, el: &ActiveEventLoop) -> Result<(), String> {
        let cfg = self.cfg;
        let attrs = Window::default_attributes().with_title("planet").with_inner_size(PhysicalSize::new(cfg.size.0, cfg.size.1));
        let window = Arc::new(el.create_window(attrs).map_err(|e| format!("{NO_DISPLAY}the window could not be created: {e}"))?);
        crate::stall::phase_mark("window");
        let inner = window.inner_size();
        // The gate runs here, before the device: an integrated or software adapter, or one missing a feature or limit, is a
        // message that names the reason (VIEW-001).
        let (ctx, surface) =
            GpuContext::for_window(Arc::clone(&window), (inner.width, inner.height), cfg.policy, cfg.vsync).map_err(|e| e.to_string())?;
        crate::stall::phase_mark("device");
        let adapter_line = ctx.adapter_log_line();
        if let Some(mode) = cfg.draw {
            ctx.prefer_draw_mode(mode);
        }
        if let Some(mode) = cfg.upload {
            ctx.prefer_upload_mode(mode);
        }
        let first = self.request(self.cameras[0], TerrainView::ALL[cfg.initial_view], false);
        // The 384 floor tiles load here, before frame 0 (STRM-001): the title shows how many are in.
        let mut rig =
            Rig::new_with_progress(&ctx, self.world, &first, cfg.gen, Some(cfg.resident_cap), cfg.ground.as_ref(), &mut |done, total| {
                window.set_title(&planet_frame::viewer::roots_title(done, total));
            })?;
        crate::stall::phase_mark("floor tiles");
        // `enable_lit` is not part of `warm_up`: the lit and atmosphere passes are enabled and used once per ring set here, before the
        // first measured frame, whether the window starts lit or on the debug path (REND-017, VIEW-007).
        rig.renderer
            .warm_up_lit(&ctx, &self.lit_warm(cfg.size, &cfg.look, cfg.atmosphere)?)
            .map_err(|e| format!("warming the lit path: {e}"))?;
        let cover_feed =
            cfg.cover.then(|| crate::coverfeed::CoverFeed::new(crate::coverfeed::CoverFeedConfig::default(), rig.renderer.cover_inbox()));
        // The clipmap shadow pass (ADR 0085 layer 1), off unless asked for: the planner runs on the terrain share.
        // A smoke run uses 256-texel levels (the software adapter gathers 1024^2 levels in seconds a frame); a real run the full size.
        let shadow = cfg.shadow_march.then(|| {
            let params = planet_frame::clipmap::ClipmapParams {
                texels: if cfg.smoke { 256 } else { planet_frame::clipmap::CLIPMAP_TEXELS },
                ..planet_frame::clipmap::ClipmapParams::new(cfg.radius_m, cfg.lod.cells)
            };
            rig.renderer.enable_shadow(&ctx, params.texels, params.levels, cfg.radius_m);
            crate::shadowrig::ShadowRig::new(rig.horizon_pool.clone(), params)
        });
        let now = self.clock.now_ms();
        // The editor holds a re-keyed tile's refresh until its edits have been quiet for a moment (STRM-031, ADR 0072).
        if cfg.ui {
            rig.managed.set_refresh_settle(crate::editwin::REFRESH_SETTLE_MS);
        }
        let viewer = ViewerState::new(now, TerrainView::ALL.len(), cfg.initial_view, cfg.vsync).with_lit(true).with_radius_m(cfg.radius_m);
        let ui = cfg.ui.then(|| crate::ui::EditorUi::new(&window, surface.ui_painter(&ctx)));
        let edit = if cfg.ui {
            let mut e = EditRuntime::new(self.world.definition().as_ref().clone(), cfg.radius_m, cfg.items.as_ref(), cfg.layout.clone())?;
            // A smoke run turns the mode on itself, at the frame its script says, after the overview phases.
            e.on = editor_starts_on(cfg.edit, cfg.regions_given, cfg.regions.as_deref()) && !cfg.smoke && !cfg.site_descent;
            // The level-1 preview of the edit being made, on a thread of its own, only behind its flag (VIEW-068, CON-18).
            if let Some(n) = cfg.preview_l1 {
                e.enable_preview(n, cfg.seed);
            }
            if std::env::var_os("PLANET_GATE").is_some() {
                e.set_gate();
            }
            // The hover pick runs on a thread of its own against a field it makes (the current definition and stamps): a cold bake block is decoded there (VIEW-059).
            let world = self.world.clone();
            e.set_hover_sample_source(std::sync::Arc::new(move |ray, limits| {
                let field = world.field().ok()?;
                let hit = planet_frame::pick::pick_surface(&ray, &limits, &|d| field.height(d))?;
                let readout = planet_editor::ruler::cursor_readout(hit.dir, hit.height_m, limits.radius_m, &|d| field.height(d));
                let material = world.surface_material_probe_with(field.as_ref(), hit.dir);
                Some(crate::hoverpick::HoverSample { hit, readout, material })
            }));
            let material_sets = cfg.ground.as_ref().map(|g| g.sets().iter().map(|s| s.name.clone()).collect()).unwrap_or_default();
            e.set_available_material_sets(material_sets);
            e.set_look_file(cfg.look_file.clone(), cfg.look_save_path.clone());
            e.set_world_path(cfg.world_path.clone());
            // The brush guard limits the stack of strokes by what these parameters can draw (VIEW-043).
            e.session.set_drawable_slope(cfg.lod.drawable_slope());
            e.set_bookmarks_file(cfg.bookmarks.clone())?;
            e.set_regions(cfg.regions.clone(), cfg.world_args.clone())?;
            e.set_repros_dir(repro_dir());
            if !cfg.smoke || std::env::var_os("PLANET_REPRO_DIR").is_some() {
                e.refresh_repros();
            }
            Some(e)
        } else {
            None
        };
        // The free camera's ground is read on a thread of its own, with the blocks under the camera pinned (VIEW-061, CON-22).
        let ground_world = self.world.clone();
        let ground = crate::cameraground::CameraGround::new(std::sync::Arc::new(move |d| ground_world.ground_pinned(d)));
        let gpu_start = crate::gpumem::line(&ctx, "at the start");
        self.state = Some(Running {
            ground,
            ui,
            edit,
            ctrl: false,
            shift: false,
            edit_down: false,
            edit_markers: Vec::new(),
            marker_labels: HashMap::new(),
            last_wanted: Vec::new(),
            end_overview: false,
            descent_wait: cfg.site_descent,
            window,
            ctx,
            surface,
            rig,
            viewer,
            stats: FrameStats::new(now, if cfg.smoke { SMOKE_TITLE_PERIOD_MS } else { TITLE_PERIOD_MS }),
            stall: Default::default(),
            warm_prev: None,
            last_counts: Default::default(),
            residency: Default::default(),
            gpu_start,
            last_ms: None,
            last_gpu_sample: Instant::now(),
            gpu_ms: None,
            report: None,
            readiness: cfg.base_readiness,
            world_label: cfg.world_label.clone(),
            altitude_m: 0.0,
            frames: 0,
            presented: 0,
            skipped: None,
            views_seen: 0,
            adapter_line,
            last_title: String::new(),
            exposure: None,
            atmosphere: cfg.atmosphere,
            look: cfg.look,
            look_watch: cfg.look_watch.clone(),
            look_reloads: LookReloads::default(),
            world_watch: cfg.world_watch.clone(),
            counts: SmokeCounts::default(),
            water_cache: WaterTileCache::with_book(self.world.water_book()),
            river_cov: None,
            atlas_slots: None,
            material_rules: crate::matplan::MaterialRules::default(),
            cover: cover_feed,
            river_not_ready: 0,
            scale_refs: Vec::new(),
            scale_refs_on: false,
            coupled_asked: None,
            coupled_shown: None,
            gate: GateRun::from_env()?,
            sun_dir: [0.0, 0.0, 1.0],
            sun_seen: false,
            camera_position: planet_core::Vec3::new(1.0, 0.0, 0.0),
            shadow,
            coupled_standing: Standing::Idle,
            markers: cfg.markers.clone(),
            screen_markers: Vec::new(),
            hover: None,
            cursor: [0.0, 0.0],
            click_target: None,
            pointer_cursor: false,
            last_camera: self.cameras[0],
            path: PathLog::new(),
            repro_files: 0,
            refusals: Default::default(),
            capped_log: Default::default(),
            tile_states: [0; 5],
            notice: None,
            label: crate::buildinfo::label(),
            build: crate::buildinfo::info(),
            press: ClickTracker::default(),
            globe_stats: GlobeStats::default(),
            sweep: crate::sweep::Sweep::from_env(cfg.items.as_deref())?,
        });
        Ok(())
    }

    /// A click on the globe overview at the cursor: a marker or the surface under it, and the flight there starts (VIEW-013).
    fn globe_click(&mut self) {
        let Some(st) = self.state.as_mut() else { return };
        let viewport = Viewport { width_px: f64::from(self.size.0), height_px: f64::from(self.size.1) };
        let limits = planet_frame::pick::PickLimits::new(self.cfg.radius_m, self.lod.max_height_m);
        let field = self.field.as_ref();
        let height = |d: planet_core::Vec3| field.height(d);
        if let Some(g) = st.viewer.globe.as_mut() {
            let all: Vec<Marker> = st.markers.iter().chain(st.edit_markers.iter()).copied().collect();
            // A click that cannot act says so and why, in the title's notice (VIEW-045).
            if let Some(why) = g.click_target(st.cursor, &st.last_camera, viewport, &all, &limits, &height).ignored() {
                st.notice = Some((why.to_string(), self.clock.now_ms() + NOTICE_MS));
            }
            if let Some(click) = g.click(st.cursor, &st.last_camera, viewport, &all, &limits, &height) {
                st.globe_stats.flights += 1;
                // A marker of an edit selects the edit as the flight to it starts.
                if let planet_frame::globe::Click::Marker(id) = click {
                    if let Some(e) = st.edit.as_mut() {
                        e.select_marker(id);
                    }
                }
            }
        }
    }

    /// What a click at the cursor would do in the overview, and the cursor to show for it (VIEW-045): a pointer where a click acts, the
    /// arrow elsewhere. Outside the overview the cursor is the arrow and there is no target.
    fn update_click_target(&mut self) {
        let Some(st) = self.state.as_mut() else { return };
        let viewport = Viewport { width_px: f64::from(self.size.0), height_px: f64::from(self.size.1) };
        let limits = planet_frame::pick::PickLimits::new(self.cfg.radius_m, self.lod.max_height_m);
        let field = self.field.as_ref();
        let height = |d: planet_core::Vec3| field.height(d);
        st.click_target = st.viewer.globe.as_ref().map(|g| {
            let all: Vec<Marker> = st.markers.iter().chain(st.edit_markers.iter()).copied().collect();
            g.click_target(st.cursor, &st.last_camera, viewport, &all, &limits, &height)
        });
        let pointer = st.click_target.is_some_and(planet_frame::globe::ClickTarget::acts);
        if pointer != st.pointer_cursor {
            st.pointer_cursor = pointer;
            st.window.set_cursor(if pointer { winit::window::CursorIcon::Pointer } else { winit::window::CursorIcon::Default });
        }
    }

    /// The lit plan the renderer is warmed with at `size`: the look's plan with the atmosphere, and the water pass where the world has water.
    fn lit_warm(&self, size: (u32, u32), look: &LookParams, atmosphere: bool) -> Result<planet_frame::TerrainPlan, String> {
        let cfg = self.cfg;
        let lit = viewer_lit_plan(look, cfg.radius_m, 0.0, true, atmosphere)?.with_water_level(cfg.water_level_m);
        let mut warm = lit_warm_plan(self.cameras[0], size, cfg.lod.cells, lit);
        // A world with water warms the water pass too (no node: the pipelines and the copy target exist before frame 0).
        if self.world.has_water() {
            warm.water = Some(empty_water_plan(&look.water));
        }
        Ok(warm)
    }

    /// LOOK-014: poll the look file watcher and apply what it found. A good file replaces the look and decides the atmosphere flag again
    /// as at the start (the lit pass is warmed again when the flag changed, REND-017), and the exposure snaps on the next lit frame; a
    /// refused file leaves the look and says why. Presentation only: nothing of the world is touched.
    fn reload_look(&self, st: &mut Running, now_ms: u64) -> Result<(), String> {
        let Some(found) = st.look_watch.as_mut().and_then(|w| w.poll(now_ms)) else { return Ok(()) };
        let text = match found {
            crate::lookload::Reload::Loaded { set, modified } => {
                let look = set.params(planet_world_def::BodyId::PLANET);
                let note = crate::lookload::atmosphere_fit(&look, self.cfg.radius_m);
                let atmosphere = note.is_none();
                let flag_changed = atmosphere != st.atmosphere;
                st.look_reloads.flag_changes += u64::from(flag_changed);
                st.look = look;
                if let Some(e) = st.edit.as_mut() {
                    e.sync_external_look(set.file());
                }
                st.atmosphere = atmosphere;
                st.viewer.reset_exposure();
                if flag_changed {
                    let warm = self.lit_warm(self.size, &st.look, st.atmosphere)?;
                    st.rig.renderer.warm_up_lit(&st.ctx, &warm).map_err(|e| format!("warming the lit path after a look reload: {e}"))?;
                }
                st.look_reloads.pending = Some(modified);
                let path = st.look_watch.as_ref().map(|w| w.path().display().to_string()).unwrap_or_default();
                match note {
                    Some(why) => format!("look reloaded: {path}; atmosphere off: {why}"),
                    None if flag_changed => format!("look reloaded: {path}; atmosphere on"),
                    None => format!("look reloaded: {path}"),
                }
            }
            crate::lookload::Reload::Refused(why) => {
                st.look_reloads.refused += 1;
                format!("{why}; the look stays")
            }
        };
        eprintln!("{text}");
        st.notice = Some((text, now_ms + NOTICE_MS));
        Ok(())
    }

    /// Poll the `--world` file watcher and apply `[surface_material.*]` edits live with zero tile re-bake
    /// and `[relief.*]` edits live via incremental tile refresh (`WDEF-022`, `WDEF-023`). Base generator
    /// changes leave resident tiles untouched and notify the user to reopen.
    fn reload_world(&self, st: &mut Running, now_ms: u64) -> Result<(), String> {
        let Some(found) = st.world_watch.as_mut().and_then(|w| w.poll(now_ms)) else { return Ok(()) };
        let path = st.world_watch.as_ref().map(|w| w.path().display().to_string()).unwrap_or_default();
        let body = planet_world_def::BodyId::PLANET;
        let text = match found {
            crate::worldload::WorldReload::Loaded { def, .. } => {
                let current = self.world.definition();
                match crate::worldload::classify_world_change(&current, &def, body) {
                    crate::worldload::WorldChange::Unchanged => return Ok(()),
                    crate::worldload::WorldChange::SurfaceMaterialOnly => {
                        let table = def.surface_material(body).into_owned();
                        let updated = crate::worldload::apply_surface_material_preserving_items(&current, table.clone(), body)?;
                        self.world.set_surface_material_only(Arc::new(updated))?;
                        if let Some(e) = st.edit.as_mut() {
                            let _ = e.sync_external_surface_material(table);
                        }
                        format!("world reloaded: {path} (surface_material updated, zero re-bake)")
                    }
                    crate::worldload::WorldChange::CoverChanged { surface_material_changed } => {
                        let new_sm = surface_material_changed.then(|| def.surface_material(body).into_owned());
                        let new_cover = def.cover(body).into_owned();
                        let mut updated = if let Some(table) = new_sm.clone() {
                            crate::worldload::apply_surface_material_preserving_items(&current, table, body)?
                        } else {
                            (*current).clone()
                        };
                        updated = crate::worldload::apply_cover_preserving_items(&updated, new_cover.clone(), body)?;
                        self.world.set_cover_and_surface_material_only(Arc::new(updated))?;
                        if let Some(e) = st.edit.as_mut() {
                            if let Some(table) = new_sm {
                                let _ = e.sync_external_surface_material(table);
                            }
                            let _ = e.sync_external_cover(new_cover);
                        }
                        if surface_material_changed {
                            format!("world reloaded: {path} (surface_material + [cover] updated live, zero re-bake)")
                        } else {
                            format!("world reloaded: {path} ([cover] updated live, zero re-bake)")
                        }
                    }
                    crate::worldload::WorldChange::ReliefChanged { surface_material_changed, cover_changed } => {
                        let new_relief = def.relief(body).cloned();
                        let new_sm = surface_material_changed.then(|| def.surface_material(body).into_owned());
                        let new_cover = cover_changed.then(|| def.cover(body).into_owned());
                        if let Some(relief_table) = new_relief {
                            let mut updated = crate::worldload::apply_relief_preserving_items(&current, relief_table.clone(), body)?;
                            if let Some(table) = new_sm.clone() {
                                updated = crate::worldload::apply_surface_material_preserving_items(&updated, table, body)?;
                            }
                            if let Some(cover_table) = new_cover.clone() {
                                updated = crate::worldload::apply_cover_preserving_items(&updated, cover_table, body)?;
                            }
                            let flood_before = self.world.flood_revision();
                            match self.world.try_set_relief_definition(Arc::new(updated)) {
                                Ok(()) => {
                                    if self.world.flood_revision() != flood_before {
                                        st.water_cache.forget_answers();
                                    }
                                    if let Some(e) = st.edit.as_mut() {
                                        e.sync_external_relief(Some(relief_table));
                                        if let Some(table) = new_sm {
                                            let _ = e.sync_external_surface_material(table);
                                        }
                                        if let Some(cover_table) = new_cover {
                                            let _ = e.sync_external_cover(cover_table);
                                        }
                                    }
                                    let tiles = st.rig.managed.edit_candidates();
                                    st.rig.managed.edit(&tiles);
                                    st.water_cache.forget(&tiles);
                                    st.water_cache.forget_heights();
                                    match (surface_material_changed, cover_changed) {
                                        (true, true) => format!(
                                            "world reloaded: {path} (surface_material + [cover] + [relief] updated live; visible tiles rebuilding)"
                                        ),
                                        (true, false) => format!(
                                            "world reloaded: {path} (surface_material + [relief] updated live; visible tiles rebuilding)"
                                        ),
                                        (false, true) => {
                                            format!("world reloaded: {path} ([cover] + [relief] updated live; visible tiles rebuilding)")
                                        }
                                        (false, false) => format!("world reloaded: {path} ([relief] updated live; visible tiles rebuilding)"),
                                    }
                                }
                                Err(why) => {
                                    if new_sm.is_some() || new_cover.is_some() {
                                        let mut fallback = if let Some(table) = new_sm.clone() {
                                            crate::worldload::apply_surface_material_preserving_items(&current, table, body)?
                                        } else {
                                            (*current).clone()
                                        };
                                        if let Some(cover_table) = new_cover.clone() {
                                            fallback = crate::worldload::apply_cover_preserving_items(&fallback, cover_table, body)?;
                                            self.world.set_cover_and_surface_material_only(Arc::new(fallback))?;
                                        } else {
                                            self.world.set_surface_material_only(Arc::new(fallback))?;
                                        }
                                        if let Some(e) = st.edit.as_mut() {
                                            if let Some(table) = new_sm {
                                                let _ = e.sync_external_surface_material(table);
                                            }
                                            if let Some(cover_table) = new_cover {
                                                let _ = e.sync_external_cover(cover_table);
                                            }
                                        }
                                        let applied = match (surface_material_changed, cover_changed) {
                                            (true, true) => "surface_material + [cover]",
                                            (true, false) => "surface_material",
                                            (false, true) => "[cover]",
                                            (false, false) => unreachable!(),
                                        };
                                        format!(
                                            "world reloaded: {path} ({applied} updated; [relief] refused: {why}; previous terrain stays)"
                                        )
                                    } else {
                                        format!("world reload refused [relief] in {path}: {why}; previous terrain stays")
                                    }
                                }
                            }
                        } else {
                            if let Some(e) = st.edit.as_mut() {
                                e.sync_external_relief(None);
                            }
                            if new_sm.is_some() || new_cover.is_some() {
                                let mut updated = if let Some(table) = new_sm.clone() {
                                    crate::worldload::apply_surface_material_preserving_items(&current, table, body)?
                                } else {
                                    (*current).clone()
                                };
                                if let Some(cover_table) = new_cover.clone() {
                                    updated = crate::worldload::apply_cover_preserving_items(&updated, cover_table, body)?;
                                    self.world.set_cover_and_surface_material_only(Arc::new(updated))?;
                                } else {
                                    self.world.set_surface_material_only(Arc::new(updated))?;
                                }
                                if let Some(e) = st.edit.as_mut() {
                                    if let Some(table) = new_sm {
                                        let _ = e.sync_external_surface_material(table);
                                    }
                                    if let Some(cover_table) = new_cover {
                                        let _ = e.sync_external_cover(cover_table);
                                    }
                                }
                                let applied = match (surface_material_changed, cover_changed) {
                                    (true, true) => "surface_material + [cover]",
                                    (true, false) => "surface_material",
                                    (false, true) => "[cover]",
                                    (false, false) => unreachable!(),
                                };
                                format!(
                                    "world reloaded: {path} ({applied} updated, zero re-bake; [relief] removed on disk, reopen to clear terrain relief)"
                                )
                            } else {
                                format!("world changed: {path} ([relief] removed on disk; reopen to clear terrain relief)")
                            }
                        }
                    }
                    crate::worldload::WorldChange::BaseChanged { changed_keys } => {
                        if let Some(e) = st.edit.as_mut() {
                            let _ = e.sync_external_world_base(&def);
                        }
                        let keys = if changed_keys.len() > 4 {
                            format!("{}, +{} more", changed_keys[..4].join(", "), changed_keys.len() - 4)
                        } else if changed_keys.is_empty() {
                            "base definition".to_string()
                        } else {
                            changed_keys.join(", ")
                        };
                        format!("world changed: {path} ({keys}); reopen to apply base generator changes")
                    }
                }
            }
            crate::worldload::WorldReload::Refused(why) => format!("{why}; the world stays"),
        };
        eprintln!("{text}");
        st.notice = Some((text, now_ms + NOTICE_MS));
        Ok(())
    }

    /// The 3D target takes the window's size (VIEW-006): the renderer makes its targets again, the plan's viewport height and pixel tolerance follow, the
    /// exposure snaps, and the lit path is warmed again at once so the first drawn frame after the resize creates and first-uses nothing
    /// (REND-017).
    fn apply_resize(&mut self, new: (u32, u32)) -> Result<(), String> {
        self.size = new;
        self.pending_resize = None;
        self.lod = resized_lod(&self.cfg.lod, &self.lod, new.1);
        let Some((look, atmosphere)) = self.state.as_ref().map(|st| (st.look, st.atmosphere)) else { return Ok(()) };
        let warm = self.lit_warm(new, &look, atmosphere)?;
        if let Some(st) = self.state.as_mut() {
            st.rig.renderer.resize(&st.ctx, new);
            st.viewer.reset_exposure();
            st.rig.renderer.warm_up_lit(&st.ctx, &warm).map_err(|e| format!("warming the lit path after a resize: {e}"))?;
        }
        Ok(())
    }

    /// The request of a frame; `coarse` is the editor's coarse-LOD inspection view (the error bound times four, VIEW-014).
    fn request(&self, camera: Camera, view: TerrainView, coarse: bool) -> TerrainRequest {
        TerrainRequest {
            camera,
            size: self.size,
            view,
            lod: planet_frame::viewer::effective_lod(&self.lod, coarse),
            face_mapping: planet_core::cube::FaceMapping::id(&planet_core::cube::TangentWarp).to_string(),
            seed: self.cfg.seed,
        }
    }

    /// One frame of the pipelined loop, drawn and presented. Returns `true` when the window should close.
    fn frame(&mut self) -> Result<bool, String> {
        let cfg = self.cfg;
        let began = Instant::now();
        let now_ms = self.clock.now_ms();
        // The 3D target takes the window's size once it has settled; every size the frame reads comes from `self.size`.
        if let Some(new) = resize_due(self.size, self.pending_resize, now_ms) {
            self.apply_resize(new)?;
        } else if self.pending_resize.is_some_and(|(sz, _)| sz == self.size) {
            self.pending_resize = None;
        }
        if let Some(st) = self.state.as_mut() {
            st.stall.begin();
        }
        // A changed definition goes to the generator before the frame plans: the definition first, then the tiles it changed (STRM-028); the
        // field the window picks and reads the ground from is then built again from the new definition.
        let mut republished = false;
        // The item revision an edit's republish told the plan cache of (STRM-034): the frame draws with a field of that revision.
        let mut told_revision: Option<u64> = None;
        // The coupled lens (VIEW-053): K hands it to the world, which loads or runs the global run on a thread; the resident tiles are refreshed
        // (re-keyed, drawn from their old version until the new one is up, STRM-026) once the run is ready, or at once when the lens goes off.
        if let Some(st) = self.state.as_mut() {
            if st.viewer.coupled_lens != st.coupled_asked {
                st.coupled_asked = st.viewer.coupled_lens;
                self.world.set_coupled_lens(st.coupled_asked);
            }
            let standing = self.world.coupled_standing();
            st.coupled_standing = standing.clone();
            if st.coupled_shown != st.coupled_asked && (st.coupled_asked.is_none() || matches!(standing, Standing::Ready(..))) {
                st.coupled_shown = st.coupled_asked;
                // Every tile of the old lens, the ones still loading from it included (STRM-071).
                let tiles = st.rig.managed.edit_candidates();
                st.rig.managed.edit(&tiles);
                st.water_cache.forget(&tiles);
                st.water_cache.forget_heights();
            }
        }
        if let Some(st) = self.state.as_mut() {
            st.stall.mark("coupled lens and plan refusals");
        }
        if let Some(st) = self.state.as_mut() {
            if let Some(e) = st.edit.as_mut() {
                if let Some(def) = e.take_changed_definition() {
                    let (old_def, old_revision) = (self.world.definition(), self.field.item_revision());
                    let flood_before = self.world.flood_revision();
                    match self.world.set_definition(Arc::clone(&def)) {
                        Ok(()) => {
                            // `set_definition` grew the lakes over the ground the items touched (REND-065); a plan that kept answers of the lakes asks again when they changed.
                            if self.world.flood_revision() != flood_before {
                                st.water_cache.forget_answers();
                            }
                            // The plan cache is told where the items changed, so that it keeps what the change cannot reach (STRM-034).
                            // The revision told is the one of the field the frame step draws with (checked below).
                            if let Ok(new_field) = self.world.field() {
                                let changes = def
                                    .item_changes_from(&old_def)
                                    .into_iter()
                                    .map(|(dir, reach_m)| planet_frame::lod::ItemChange { dir, reach_m })
                                    .collect();
                                st.rig.managed.note_item_change(old_revision, new_field.item_revision(), changes);
                                told_revision = Some(new_field.item_revision());
                            }
                            // The find runs over the resident tiles and those still loading from the old field (STRM-071).
                            let candidates = st.rig.managed.edit_candidates();
                            let tiles = e.refresh_tiles(&candidates);
                            st.rig.managed.edit(&tiles);
                            // The live shore (REND-065): the water of the tiles the edit changed is asked again, so a dug bay floods and a raised island dries.
                            st.water_cache.forget(&tiles);
                            st.water_cache.forget_heights();
                            // The edit in flight is drawn at once from the stale tiles, displaced by the change (VIEW-023).
                            e.preview_begin(&def);
                            let list = e.preview_list(st.last_camera.position.0);
                            st.rig.managed.set_preview_list(list);
                            republished = true;
                        }
                        Err(why) => {
                            e.stats.refused += 1;
                            e.session.set_status(format!("the terrain did not take the edit: {why}"));
                        }
                    }
                }
                if let Some(table) = e.take_live_relief_table() {
                    let body = planet_world_def::BodyId::PLANET;
                    let flood_before = self.world.flood_revision();
                    match crate::worldload::apply_relief_preserving_items(&self.world.definition(), table.clone(), body)
                        .and_then(|updated| self.world.try_set_relief_definition(Arc::new(updated)))
                    {
                        Ok(()) => {
                            e.confirm_live_relief_applied(table);
                            if self.world.flood_revision() != flood_before {
                                st.water_cache.forget_answers();
                            }
                            let tiles = st.rig.managed.edit_candidates();
                            st.rig.managed.edit(&tiles);
                            st.water_cache.forget(&tiles);
                            st.water_cache.forget_heights();
                            republished = true;
                        }
                        Err(why) => {
                            e.stats.refused += 1;
                            let msg = format!("relief refused (GEN-232): {why}");
                            e.note_relief_refused(msg.clone());
                            st.notice = Some((msg, now_ms + NOTICE_MS));
                        }
                    }
                }
            }
        }
        if let Some(st) = self.state.as_mut() {
            st.stall.mark("edit republish (set_definition, field, tile refresh)");
        }
        // The brush stroke under the pointer is previewed as it is painted (VIEW-036); when it ends the put stroke's delta takes over.
        if let Some(st) = self.state.as_mut() {
            if let Some(stamps) = st.edit.as_mut().and_then(|e| e.transient_preview()) {
                st.rig.managed.set_transient_preview(stamps);
            }
        }
        // The coupled lens or a live `[relief.0]` reload changes what the world's field reads, as an edit does.
        let stage = self.world.field_stage();
        let geom_epoch = self.world.geometry_epoch();
        if republished || stage != self.field_stage || geom_epoch != self.geometry_epoch {
            self.field_stage = stage;
            self.geometry_epoch = geom_epoch;
            let world = self.world;
            // The world's one shared field of this revision (the cached `Arc`): the edit's republish told the plan cache of the same one.
            self.field = crate::framestep::timed_field(world)?;
            if let Some(told) = told_revision {
                debug_assert_eq!(
                    self.field.item_revision(),
                    told,
                    "the frame draws another field revision than the plan cache was told of"
                );
            }
            // The stamps lift the field: the plan's bound for the horizon, the frustum and the morph follows the field's
            // maximum, and is never below the configured one (a run with no edits plans as it did).
            self.lod.max_height_m = cfg.lod.max_height_m.max(self.field.max_abs_height_m());
        }
        if let Some(st) = self.state.as_mut() {
            st.stall.mark("field rebuild (a new lens)");
        }
        let lod_max_height_m = self.lod.max_height_m;
        let (field, radius) = (self.field.as_ref(), cfg.radius_m);
        // Take the state out so the helpers that borrow `self` stay usable; it is put back before returning.
        let mut st = self.state.take().ok_or("no window")?;
        let result = (|| {
            // Frame time on the injected clock; a stall (a dragged window, a breakpoint) does not fling the free camera.
            let dt = st.last_ms.map_or(0.0, |t| now_ms.saturating_sub(t) as f64 / 1000.0).min(0.25);
            st.last_ms = Some(now_ms);
            // The smoke run presses keys through the same command path as the keyboard does.
            let mut quit = false;
            if cfg.smoke {
                quit |= smoke_keys(&mut st, self.cameras, now_ms)?;
                smoke_look_edit(&mut st)?;
            }
            // A look file that changed on disk is read and applied before this frame's plan is made (LOOK-014).
            self.reload_look(&mut st, now_ms)?;
            // A world file that changed on disk hot-swaps `[surface_material.*]` live with zero re-bake.
            self.reload_world(&mut st, now_ms)?;
            // `--edit --site`: the flight descends over the site first and the editor mode turns on where it ends (a Tab before then turns it on at once).
            if st.descent_wait {
                let t_s = st.viewer.clock.time_s(now_ms);
                let (still_waiting, turn_on) = descent_wait_step(true, st.edit.as_ref().is_some_and(|e| e.on), t_s, self.cameras.len());
                st.descent_wait = still_waiting;
                if let (true, Some(e)) = (turn_on, st.edit.as_mut()) {
                    e.toggle();
                    st.end_overview = e.on;
                }
            }
            // The editor mode edits from the free camera: turning it on ended the overview once (G may show it again).
            {
                let flight = planet_frame::viewer::camera_at(self.cameras, st.viewer.clock.time_s(now_ms));
                let on = st.edit.as_ref().is_some_and(|e| e.on);
                let (end_globe, to_free) =
                    mode_camera_steps(std::mem::take(&mut st.end_overview), on, st.viewer.globe.is_some(), st.viewer.is_free());
                if end_globe {
                    st.viewer.command(Command::ToggleGlobe, now_ms, &flight);
                }
                if to_free {
                    st.viewer.command(Command::ToggleCamera, now_ms, &flight);
                }
            }
            if cfg.smoke && cfg.edit {
                let viewport = Viewport { width_px: f64::from(self.size.0), height_px: f64::from(self.size.1) };
                let limits = PickLimits::new(radius, lod_max_height_m);
                let camera = st.last_camera;
                let frames = st.frames;
                if let Some(e) = st.edit.as_mut() {
                    e.smoke_step(frames, &camera, viewport, &limits, field)?;
                }
            }
            // A command of this frame (C back to the flight, restart) may have released the mouse.
            apply_grab(&mut st);
            st.stall.mark("input, commands and the smoke script");
            // The bake blocks the camera is about to fly over are read ahead on a thread of their own (CON-22). The free camera's ground is the
            // ground thread's last answer, for the nadir of a frame at most one request old (VIEW-061); before the first answer and after a jump
            // (`usable_ground`) the field is read here.
            let nadir = st.last_camera.position.0;
            let answer = if nadir.length() > 0.0 { st.ground.poll(nadir.normalized()) } else { st.ground.last() };
            let ground_m = crate::cameraground::usable_ground(answer, nadir, radius);
            let ground = |p: planet_core::PlanetFixed| radius + ground_m.unwrap_or_else(|| field.height(p.0.normalized()));
            let height = |p: planet_core::PlanetFixed| p.0.length() - ground(p);
            let had_globe = st.viewer.globe.is_some();
            let mut camera = st.viewer.camera(self.cameras, now_ms, dt, &self.params, &height, &ground);
            // The scripted cameras carry the aspect of the start size: the projection follows the window.
            camera.aspect = aspect_of(self.size);
            let camera = match st.sweep.as_ref() {
                Some(s) if !s.done() => s.camera(&|d| field.height(d), radius, f64::from(self.size.0) / f64::from(self.size.1)),
                _ => camera,
            };
            // The gate holds the first pose of its path while the edit script runs, then replays the path in real time.
            let camera = match st.gate.as_mut() {
                Some(g) => {
                    let edit_done = crate::gate::edit_done(cfg.edit, st.edit.as_ref().map(|e| e.smoke_finished()));
                    if edit_done {
                        let at = *g.edit_done_at.get_or_insert(st.frames);
                        if st.frames >= at + gate_settle_frames() {
                            if let Some(r) = g.replay.as_mut() {
                                r.start(now_ms);
                            }
                        }
                    }
                    match g.replay.as_ref() {
                        Some(r) => r.pose(now_ms).0.camera(&camera),
                        None => camera,
                    }
                }
                None => camera,
            };
            st.last_camera = camera;
            if st.frames % 6 == 0 {
                let pos = camera.position.0;
                let mut dirs = Vec::new();
                let mut push = |p: planet_core::Vec3| {
                    if p.length().is_finite() && p.length() > 0.0 {
                        dirs.push(p.normalized());
                    }
                };
                push(pos);
                if let Some((t0, p0)) = st.warm_prev {
                    let dt = now_ms.saturating_sub(t0) as f64 / 1000.0;
                    if dt > 0.05 {
                        let v = (pos - p0) * (1.0 / dt);
                        for s in [1.0, 2.0, 4.0] {
                            push(pos + v * s);
                        }
                    }
                }
                st.warm_prev = Some((now_ms, pos));
                if !dirs.is_empty() {
                    self.world.warm_heights(dirs);
                }
            }
            st.globe_stats.landings += u64::from(had_globe && st.viewer.globe.is_none() && st.viewer.is_free());
            // The globe overview: the markers it shows (render pixels to window pixels) and the one under the cursor.
            let viewport = Viewport { width_px: f64::from(self.size.0), height_px: f64::from(self.size.1) };
            if st.viewer.globe.is_some() {
                // The edits the camera shows are markers too (VIEW-022), found over the tiles the last plan wanted.
                if let Some(e) = st.edit.as_mut() {
                    st.edit_markers = e.globe_markers(&camera, viewport, &st.last_wanted);
                    st.marker_labels = e.marker_labels();
                }
                let all: Vec<Marker> = st.markers.iter().chain(st.edit_markers.iter()).copied().collect();
                let seen = visible_markers(&camera, &all, radius, viewport);
                st.hover = marker_at(&seen, st.cursor, HIT_RADIUS_PX);
                st.globe_stats.frames += 1;
                st.globe_stats.markers_shown_max = st.globe_stats.markers_shown_max.max(seen.len());
                let inner = st.window.inner_size();
                let (sx, sy) = (f64::from(inner.width) / viewport.width_px, f64::from(inner.height) / viewport.height_px);
                st.screen_markers = seen.iter().map(|m| ScreenMarker { id: m.id, pixel: [m.pixel[0] * sx, m.pixel[1] * sy] }).collect();
                if cfg.smoke {
                    smoke_globe(&mut st, &camera, viewport, radius, lod_max_height_m, field);
                }
            } else {
                st.screen_markers.clear();
                st.edit_markers.clear();
                st.marker_labels.clear();
                st.hover = None;
            }
            st.stall.mark("camera, ground heights and the globe overview");
            st.altitude_m = height(camera.position);
            st.camera_position = camera.position.0;
            st.path.record(now_ms, &camera, st.altitude_m, dt * 1000.0);
            // The sun the lit frames are drawn with, as the F9 path file and bundle record it (VIEW-084): the previous frame's, which is the one the pose is seen by.
            if st.viewer.lit && st.sun_seen {
                st.path.set_sun(planet_frame::sunrecord::SunRecord::of(st.sun_dir, camera.position.0, st.viewer.sun_offset_h));
            }
            let view = TerrainView::ALL[st.viewer.view_index];
            // The window's frame step (VIEW-038), the one the pipelined loop and the perf harnesses run: it begins the frame (plan,
            // residency, streaming, tile uploads), waits at the frames-in-flight bound, puts the preview on and submits; the window's own
            // work runs in its hooks. The coarse view's error bound may not fit the terrain here (a steep neighbourhood leaves no morph
            // room, the plan worker says so): back to the base parameters for this frame and after (F4 asks again), never a dead window.
            // A refusal of the plan for the base parameters degrades the frame (it draws the newest plan in hand).
            let request = |coarse: bool| self.request(camera, view, coarse);
            let frame_no = st.frames;
            let out = crate::framestep::step(
                &mut st,
                crate::framestep::Request::Coarse(&request),
                crate::framestep::Refusal::Degrade,
                Some(frame_no),
                |st: &mut Running, frame: &planet_frame::managed::ManagedFrame, refusal: Option<&str>| {
                    st.counts.coarse_lod_frames += u64::from(st.viewer.coarse_lod);
                    st.last_counts = frame.counts;
                    st.residency.note(frame.counts.resident, frame.counts.evicted);
                    st.stall.mark("plan and residency (begin_frame)");
                    // A refusal of the plan for the base parameters degrades the frame (it draws the newest plan in hand); it is said once, never fatal.
                    // One line, one report file and one title notice per cause (kind and level) in 5 s; the title counts all of them.
                    let refusal = refusal.map(str::to_string);
                    if let Some(why) = refusal.clone() {
                        if let Some(line) = st.refusals.observe(&why, now_ms) {
                            crate::crash::note(&format!("warning: {line}\n  the window keeps the last plan and goes on"));
                            crate::crash::set_path_text(st.path.to_text());
                            let report = crate::crash::snapshot("plan refusal (the window went on)", &line);
                            let text = report.map_or_else(|| why.clone(), |p| format!("plan refused, report {}", p.display()));
                            st.notice = Some((text, now_ms + NOTICE_MS));
                        }
                    }
                    if let Some(g) = st.gate.as_mut() {
                        let held: Vec<TileId> = frame.pipeline.draw.plan.nodes.iter().filter(|n| n.capped).map(|n| n.tile).collect();
                        let under = st.edit.as_ref().map_or(&[][..], |e| e.capped_under_edit());
                        g.gate.held(st.frames, &held, under);
                        let region = self.world.commit_region();
                        g.gate.held_where(&held, &|t| {
                            region.is_some_and(|r| r.contains(t.center_direction(&planet_core::cube::TangentWarp)))
                        });
                    }
                    let capped = frame.pipeline.draw.plan.nodes.iter().filter(|n| n.capped).count();
                    if let Some(line) = st.capped_log.observe(capped, now_ms) {
                        crate::crash::note(&line);
                    }
                    if let Some(sw) = st.sweep.as_mut() {
                        sw.frame(
                            dt * 1000.0,
                            frame.pipeline.delivered.map(|d| d.1),
                            frame.pipeline.residency_delivered.map(|d| d.1),
                            st.rig.managed.pipeline().refused_plans(),
                            refusal,
                        );
                        if sw.done() {
                            let (text, ok) = sw.finish()?;
                            println!("{text}");
                            if !ok {
                                return Err("the sweep had refused plans (the report above lists the stops)".into());
                            }
                            quit = true;
                        }
                    }
                    // A lost GPU device cannot be drawn on again: report it and end the run with the reason.
                    if let Some(lost) = st.ctx.device_lost() {
                        crate::crash::set_path_text(st.path.to_text());
                        crate::crash::report("GPU device lost", &lost, "wgpu device-lost callback", "");
                        return Err(lost);
                    }
                    // The path the report carries, refreshed about once a second.
                    if st.frames.is_multiple_of(60) {
                        crate::crash::set_path_text(st.path.to_text());
                    }
                    // F9: the camera path of the last minute and the repro bundle of this frame (VIEW-024).
                    if st.viewer.take_repro_request() {
                        // The capture writes files and reads the screenshot back: about a second that is no frame work, so the stall clock leaves it out (TEST-173).
                        let captured = std::time::Instant::now();
                        let saved = self.save_repro(st, camera, view);
                        st.stall.exclude(captured.elapsed());
                        match saved {
                            Ok(text) => {
                                st.repro_files += 1;
                                eprintln!("{text}\n{}", st.path.summary());
                                st.window.set_title(&format!("planet | {text}"));
                                st.notice = Some((text, now_ms + NOTICE_MS));
                                if let Some(e) = st.edit.as_mut() {
                                    e.refresh_repros();
                                }
                            }
                            Err(e) => {
                                eprintln!("F9: the repro files were not written: {e}");
                                let text = format!("F9: the repro files were not written: {e}");
                                st.window.set_title(&format!("planet | {text}"));
                                st.notice = Some((text, now_ms + NOTICE_MS));
                            }
                        }
                    }
                    st.last_wanted = frame.pipeline.wanted.iter().map(|w| w.0).collect();
                    // The preview ends when the exact tiles are in (VIEW-023).
                    if let Some(e) = st.edit.as_mut() {
                        e.stats.previewed_max =
                            e.stats.previewed_max.max(frame.pipeline.draw.plan.nodes.iter().filter(|n| n.preview).count());
                        if e.preview_active() && crate::editwin::exact_and_idle(&st.rig.managed, frame) {
                            st.rig.managed.set_preview(Vec::new());
                            e.preview_end();
                        }
                    }
                    st.stall.mark("plan refusals, sweep, repro files and the preview end");
                    // The editor mode: what the camera shows of the edits, their outlines and handles, the hover, the lists; the resident tiles the
                    // edits of the last frame can touch (the footprint find).
                    if let Some(e) = st.edit.as_mut().filter(|e| e.on) {
                        let wanted = st.last_wanted.clone();
                        let limits = PickLimits::new(radius, lod_max_height_m);
                        let over_ui = st.ui.as_ref().is_some_and(|u| u.ctx.is_pointer_over_egui());
                        // The tiles the plan holds back (ADR 0074): the edits over them are problems of the list (VIEW-047).
                        e.set_capped_tiles(
                            frame
                                .pipeline
                                .draw
                                .plan
                                .nodes
                                .iter()
                                .filter(|n| n.state == planet_frame::TileState::Capped)
                                .map(|n| n.tile)
                                .collect(),
                        );
                        e.set_camera_altitude(st.altitude_m);
                        e.update(&camera, viewport, &wanted, field, &limits, Pointer { cursor: st.cursor, over_ui });
                    }
                    st.stall.mark("editor update (picks, outlines, lists)");
                    Ok(crate::framestep::Flow::Draw)
                },
                |st: &mut Running, frame: &planet_frame::managed::ManagedFrame| {
                    let draw = &frame.pipeline.draw;
                    // The lit path puts the look's lit plan (adaptive exposure on this frame's dt, the sun and the atmosphere) on the plan
                    // the pipelined loop decided; the debug path draws the plan as it is (VIEW-007).
                    let lit_plan = if st.viewer.lit {
                        let reset = st.viewer.take_exposure_reset();
                        let mut lit = viewer_lit_plan(&st.look, cfg.radius_m, dt as f32, reset, st.atmosphere)?
                            .with_water_level(cfg.water_level_m)
                            .with_overlay(st.viewer.overlay)
                            .with_ground_look(st.viewer.look_choice, st.viewer.ground_detail, &st.look.ground);
                        // The coupled lens shows through the climate views (VIEW-053).
                        lit.view = match st.viewer.coupled_lens {
                            Some(planet_generators::coupled::CoupledLens::Height) => planet_frame::look::shading::ShadeView::Temperature,
                            Some(planet_generators::coupled::CoupledLens::Area) => planet_frame::look::shading::ShadeView::Precipitation,
                            None => match st.viewer.shade_view {
                                planet_frame::look::shading::ShadeView::Lit => lit.view,
                                picked => picked,
                            },
                        };
                        // The sun moved in local solar time (VIEW-054); the editing light below wins over it.
                        lit.sun_dir = planet_frame::viewer::sun_with_offset(lit.sun_dir, st.viewer.sun_offset_h);
                        st.sun_dir = lit.sun_dir;
                        st.sun_seen = true;
                        // The editing light (VIEW-042): one sun for the terrain shading, the atmosphere and the sky, fixed in camera space.
                        if st.viewer.editing_light {
                            lit.sun_dir = planet_frame::viewer::editing_sun_dir(&draw.plan.camera);
                        }
                        st.counts.overlay_frames += u64::from(lit.overlay != planet_frame::look::Overlay::None);
                        st.counts.mesh_overlay_frames += u64::from(lit.overlay == planet_frame::look::Overlay::Mesh);
                        if lit.overlay == planet_frame::look::Overlay::Stale {
                            st.counts.stale_overlay_frames += 1;
                            st.tile_states = planet_frame::viewer::state_counts(&draw.plan.nodes);
                        }
                        // The water, rivers, fine-channel atlas and surface material of the frame: the one assembly the lit perf harness runs too (VIEW-038).
                        let time_s = now_ms as f64 / 1000.0;
                        let coarse_lod = planet_frame::viewer::effective_lod(&self.lod, st.viewer.coarse_lod);
                        // The river coverage builds its missing tiles, and the atlas its slot images, off the frame path on the terrain share.
                        let share = st.rig.terrain.clone();
                        let renderer = &st.rig.renderer;
                        let out = crate::framestep::assemble_lit(
                            &crate::framestep::LitSources {
                                world: self.world,
                                field,
                                look: &st.look,
                                liquids: &cfg.liquids,
                                lod: &coarse_lod,
                                time_s,
                            },
                            &mut crate::framestep::LitCaches {
                                water: &mut st.water_cache,
                                river_cov: &mut st.river_cov,
                                river_share: Some(share.clone()),
                                river_sys: None,
                                atlas: &mut st.atlas_slots,
                                atlas_builds: None,
                                atlas_share: Some(share),
                                material: &mut st.material_rules,
                                cover: st.cover.as_mut(),
                            },
                            lit,
                            &draw.plan,
                            crate::framestep::TileRanges::Renderer(&|tile| renderer.tile_driver_ranges(tile)),
                        )?;
                        if let Some(r) = &out.river {
                            st.river_not_ready = r.not_ready;
                        }
                        let plan = out.plan;
                        Some(plan)
                    } else {
                        None
                    };
                    st.stall.mark("wait for the GPU (frames in flight) and the lit plan with the water");
                    Ok(lit_plan)
                },
                |st: &mut Running, draw: &planet_frame::pipeline::DrawPlan, plan: &planet_frame::TerrainPlan| {
                    // The scale references (VIEW-050): dropped on the ground in front of the camera when the key turns them on, taken away when it turns
                    // them off; the renderer draws what it is given.
                    if st.viewer.scale_refs != st.scale_refs_on {
                        st.scale_refs_on = st.viewer.scale_refs;
                        st.scale_refs = if st.scale_refs_on {
                            planet_frame::scalerefs::drop_references(plan.camera.position, plan.camera.forward, radius, &|d| {
                                field.height(d)
                            })
                        } else {
                            Vec::new()
                        };
                    }
                    st.rig.renderer.set_scale_refs(&st.scale_refs);
                    st.stall.mark("scale references");
                    // The clipmap shadow pass (`--shadow-march`): the planner job on the terrain share, the plan that landed (or the last one, unchanged)
                    // with this frame's camera, sun and preview.
                    if let (Some(shadow), Some(lit)) = (st.shadow.as_mut(), plan.lit.as_ref()) {
                        let mut resident: Vec<TileId> = st.rig.managed.resident().keys().copied().collect();
                        resident.sort();
                        let placed = st.rig.renderer.take_placed_tiles();
                        let landed = shadow.step(crate::shadowrig::ShadowInputs {
                            camera: plan.camera.position,
                            resident,
                            placed,
                            stamps: draw.preview.clone(),
                        });
                        let sun = planet_core::Vec3::new(f64::from(lit.sun_dir[0]), f64::from(lit.sun_dir[1]), f64::from(lit.sun_dir[2]));
                        if let Some(f) = shadow.frame(
                            landed,
                            &plan.camera,
                            sun,
                            cfg.radius_m,
                            self.lod.max_height_m,
                            &draw.preview,
                            draw.preview_delta_len,
                            &plan.nodes,
                        ) {
                            st.rig.renderer.set_shadow_frame(f);
                        }
                    }
                    st.stall.mark("shadow plan and frame");
                    // The regions overlay (VIEW-030): the region items of the editor's definition nearest the camera, decided here, drawn by the renderer.
                    if plan.lit.is_some_and(|l| l.overlay == planet_frame::look::Overlay::Regions) {
                        let list = st.edit.as_ref().map(|e| e.region_list(plan.camera.position.0)).unwrap_or_default();
                        st.rig.renderer.set_regions(&list);
                    }
                    st.stall.mark("regions overlay");
                    // One frame a second is timed on the GPU, which waits for it: the title's GPU time (meaningful with vsync off).
                    let timed = st.ctx.timestamps_supported() && st.last_gpu_sample.elapsed() >= GPU_SAMPLE_PERIOD;
                    if timed {
                        st.last_gpu_sample = Instant::now();
                    }
                    Ok(if timed { crate::framestep::Submit::Timed } else { crate::framestep::Submit::Queue })
                },
            )?;
            let ctx = &st.ctx;
            let (frame, timed) = (&out.frame, out.timed);
            let draw = &frame.pipeline.draw;
            let (lit_plan, plan) = (&out.lit, out.drawn());
            let timing = out.timing.ok_or("the window's frame step skipped the draw")?;
            if timed {
                st.gpu_ms = timing.gpu_ms;
            }
            st.stall.mark("render submit");
            let drew_lit = lit_plan.is_some();
            if drew_lit {
                st.counts.lit_frames += 1;
                st.counts.editing_light_frames += u64::from(st.viewer.editing_light);
                st.counts.atmosphere_frames += u64::from(plan.lit.is_some_and(|l| l.atmosphere.is_some()));
                st.counts.water_frames += u64::from(plan.water.as_ref().is_some_and(|w| !w.nodes.is_empty()));
                if cfg.smoke {
                    // The renderer's own account of the last frame's passes: the exposure passes ran, and the sky with the atmosphere.
                    let passes = st.rig.renderer.lit_path().map(|p| p.executed_passes()).unwrap_or_default();
                    st.counts.renderer_ran_lit |= passes.contains(&"exposure-histogram") && passes.contains(&"exposure-adapt");
                    st.counts.renderer_ran_atmosphere |= passes.contains(&"sky-view");
                    st.counts.renderer_ran_water |= passes.contains(&"water");
                }
            } else {
                st.counts.debug_frames += 1;
            }
            let cpu_ms = began.elapsed().as_secs_f64() * 1000.0 - if timed { timing.total_ms - timing.cpu_ms } else { 0.0 };
            // The exposure the GPU holds is read back where the title wants it (a wait for the GPU, twice a second), and in a smoke
            // run every eighth frame so that a short run takes readings by frame count.
            let report = st.stats.frame(self.clock.now_ms(), cpu_ms);
            if drew_lit && (report.is_some() || (cfg.smoke && st.frames % 8 == 0)) {
                if let Some(path) = st.rig.renderer.lit_path() {
                    let e = path.read_exposure(ctx);
                    st.exposure = Some(ExposureReading { ev100: e.ev100, target_ev100: e.target_ev100 });
                    st.counts.exposure_readings += 1;
                }
            }
            if let Some(report) = report {
                st.report = Some(report);
                let wanted: Vec<_> = frame.pipeline.wanted.iter().map(|w| w.0).collect();
                st.readiness.view = view_coverage(&wanted, &DrawnSet::of_plan(&draw.plan));
                let text = title_text(&st, now_ms);
                st.window.set_title(&text);
                st.last_title = text;
            }
            st.stall.mark("title, exposure readback");
            let mut panel_events: Vec<crate::panels::Event> = Vec::new();
            // The debug overlay (VIEW-085): drawn where the shell is, so not while the editor mode's panels are.
            let overlay_lines = overlay_shown(&st).then(|| overlay_lines_now(&st, now_ms, true));
            let presented = if let Some(ui) = st.ui.as_mut() {
                ui.debug_overlay = overlay_lines.unwrap_or_default();
                let factor = if st.viewer.coarse_lod { cfg.lod.coarse_factor() } else { 1.0 };
                let status = planet_frame::viewer::overlay_status(st.viewer.overlay, factor);
                let inner = st.window.inner_size();
                let scale = [f64::from(inner.width) / viewport.width_px, f64::from(inner.height) / viewport.height_px];
                let layer = crate::ui::MarkerLayer { markers: &st.screen_markers, hover: st.hover, labels: &st.marker_labels };
                // The legend of the stale-tile overlay (VIEW-044) in the corner while it is on.
                ui.legend =
                    if st.viewer.overlay == planet_frame::look::Overlay::Stale { planet_frame::viewer::state_legend() } else { Vec::new() };
                let sun_time = st.viewer.lit.then(|| sun_time_text(st.sun_dir, st.camera_position));
                let keys = planet_frame::keytable::rows(true, &st.viewer, sun_time.as_deref());
                let mut frame_ui = match st.edit.as_mut().filter(|e| e.on) {
                    Some(e) => {
                        e.set_keys(keys);
                        let view_status = format!("{} · {status}", crate::editwin::mode_status(e));
                        let mut draw = |ui: &mut egui::Ui| panel_events = e.draw(ui, &view_status, scale);
                        ui.frame(&st.window, &status, &layer, Some(&mut draw))
                    }
                    None => ui.frame(&st.window, &status, &layer, None),
                };
                st.stall.mark("editor panels (egui frame)");
                let shown = st.surface.present_with_ui(ctx, &st.rig.renderer, Some((ui.painter(), &mut frame_ui)));
                ui.reclaim(frame_ui);
                shown.map_err(|e| e.to_string())?
            } else {
                st.surface.present(ctx, &st.rig.renderer).map_err(|e| e.to_string())?
            };
            st.stall.mark("present (swapchain, tone map, egui paint)");
            // What the panels asked for, and camera jumps (bookmark, coordinate target, repro capture, or Fly to).
            if let Some(e) = st.edit.as_mut() {
                e.apply(panel_events);
                if let Some(sm) = e.take_live_surface_material_look() {
                    st.look.surface_material = sm;
                }
                if e.take_look_saved() {
                    if let Some(w) = st.look_watch.as_mut() {
                        w.note_saved();
                    }
                }
                if let Some(table) = e.take_live_surface_material_table() {
                    let body = planet_world_def::BodyId::PLANET;
                    let updated = crate::worldload::apply_surface_material_preserving_items(&self.world.definition(), table, body)?;
                    self.world.set_surface_material_only(Arc::new(updated))?;
                }
                if e.take_world_saved() {
                    if let Some(w) = st.world_watch.as_mut() {
                        w.note_saved();
                    }
                }
                if e.take_capture_repro() {
                    let flight = planet_frame::viewer::camera_at(self.cameras, st.viewer.clock.time_s(now_ms));
                    st.viewer.command(Command::SaveRepro, now_ms, &flight);
                }
            }
            let jump = st.edit.as_mut().and_then(|e| e.take_jump_pose(&|d| field.height(d))).or_else(|| {
                let id = st.edit.as_mut().and_then(|e| e.take_fly())?;
                st.edit.as_ref().and_then(|e| e.fly_pose(id, &|d| field.height(d)))
            });
            if let Some(pose) = jump {
                let flight = planet_frame::viewer::camera_at(self.cameras, st.viewer.clock.time_s(now_ms));
                if !st.viewer.is_free() {
                    st.viewer.command(Command::ToggleCamera, now_ms, &flight);
                }
                st.viewer.mode = planet_frame::viewer::CameraMode::Free(pose);
                st.viewer.mouse.release();
                apply_grab(&mut st);
                if let Some(e) = st.edit.as_mut() {
                    e.stats.flights += 1;
                }
            }
            match presented {
                Presented::Yes => {
                    st.presented += 1;
                    // The first lit frame presented with a reloaded look: the time from the file modification to here (LOOK-014).
                    if let Some(modified) = if drew_lit { st.look_reloads.pending.take() } else { None } {
                        st.look_reloads.count += 1;
                        if let Some(ms) =
                            modified.and_then(|m| std::time::SystemTime::now().duration_since(m).ok()).map(|d| d.as_secs_f64() * 1e3)
                        {
                            st.look_reloads.worst_ms = st.look_reloads.worst_ms.max(ms);
                        }
                    }
                    if drew_lit {
                        st.counts.lit_presented += 1;
                    } else {
                        st.counts.debug_presented += 1;
                    }
                }
                Presented::Skipped(why) => st.skipped = Some(why),
            }
            st.frames += 1;
            if st.frames == 1 {
                crate::stall::phase_mark("first frame");
            }
            if cfg.smoke {
                // The editing script starts once the camera rests, so the run waits for it (at most until the give-up frame).
                let editing_done = !cfg.edit || st.edit.as_ref().is_none_or(|e| e.smoke_finished()) || st.frames >= SMOKE_GIVE_UP;
                let gate_done = st.gate.as_ref().is_none_or(|g| g.finished(st.frames, now_ms));
                // A scripted look edit is waited for until its reload is presented or its refusal is seen; none by the give-up frame fails (LOOK-014).
                let look_edit_wanted = std::env::var_os(SMOKE_LOOK_EDIT_ENV).is_some();
                let look_edit_seen = st.look_reloads.count > 0 || st.look_reloads.refused > 0;
                if look_edit_wanted && !look_edit_seen && st.frames >= SMOKE_GIVE_UP {
                    return Err(format!(
                        "smoke: the scripted look edit ({SMOKE_LOOK_EDIT_ENV}) was neither reloaded nor refused in {SMOKE_GIVE_UP} frames"
                    ));
                }
                let editing_done = editing_done && (look_edit_seen || !look_edit_wanted);
                if st.gate.is_some() && st.frames > GATE_GIVE_UP {
                    return Err(format!(
                        "gate: the run did not finish in {GATE_GIVE_UP} frames (edit script done at {:?})",
                        st.gate.as_ref().and_then(|g| g.edit_done_at)
                    ));
                }
                if st.frames >= cfg.smoke_frames.max(SMOKE_FRAMES) && st.presented > 0 && editing_done && gate_done {
                    // The verdict is on counts: lit frames with the atmosphere drawn and presented, the debug path too, an exposure
                    // reading, and the renderer's own account that the passes ran. No wall-clock (VIEW-005).
                    crate::stall::phase_mark("last frame");
                    // A reload that changed the atmosphere flag leaves lit frames with and without it: those clauses are skipped (LOOK-014).
                    let atmosphere_wanted = if st.look_reloads.flag_changes > 0 { None } else { Some(cfg.atmosphere) };
                    planet_frame::viewer::smoke_verdict_with(&st.counts, atmosphere_wanted)?;
                    if cfg.edit {
                        if let Some(e) = st.edit.as_ref() {
                            e.smoke_verdict()?;
                        }
                    }
                    if let Some(g) = st.gate.as_ref() {
                        gate_finish(g)?;
                    }
                    quit = true;
                } else if st.presented == 0 && st.frames >= SMOKE_GIVE_UP {
                    return Err(format!(
                        "smoke: {} frames and nothing presented (last skip: {}); a window that is never shown is not a pass",
                        st.frames,
                        st.skipped.unwrap_or("none")
                    ));
                }
            }
            Ok(quit)
        })();
        self.state = Some(st);
        self.note_stall();
        result
    }

    /// A frame that took a second or more (VIEW-056): the phases, the locks the main thread waited on and the jobs in flight go to a report
    /// (at most one in ten seconds, the others to the log) and the title says so.
    fn note_stall(&mut self) {
        let Some(st) = self.state.as_mut() else { return };
        st.stall.mark("the rest of the frame");
        let stall = st.stall.end();
        if let Some(g) = st.gate.as_mut() {
            let c = &st.last_counts;
            g.gate.counts(c.resident, c.uploaded, c.evicted, c.upload_bytes);
            g.gate.frame(st.frames, &st.stall.phases_ms(), &st.stall.main_decodes());
        }
        let Some(stall) = stall else { return };
        let c = st.last_counts;
        let mut extra = format!(
            "jobs in flight in the tile streamer: {} in flight, {} queued, {} dispatched this frame, {} blocked; resident {}, slots in use {}\n",
            c.in_flight, c.queued, c.dispatched, c.blocked, c.resident, c.slots_in_use
        );
        {
            // A refresh that waits shows here (edit-stale-diagnostics): held by the settle window, or queued per class.
            let streamer = st.rig.managed.manager().streamer();
            extra += &format!(
                "refreshes held by the settle window: {}; requests queued draw/residency/prefetch: {:?}\n",
                streamer.held_refreshes(),
                streamer.queued_by_class()
            );
        }
        extra += &format!("stalls so far: {}\n", st.stall.stalls);
        let text = stall.text(&extra);
        let now_ms = self.clock.now_ms();
        if st.stall.report_due() {
            crate::crash::set_path_text(st.path.to_text());
            let report = crate::crash::snapshot("stall (the window went on)", &text);
            let shown = report.map_or_else(|| stall.notice(), |p| format!("{}, report {}", stall.notice(), p.display()));
            st.notice = Some((shown, now_ms + NOTICE_MS));
        } else {
            crate::crash::note(&format!("warning: {}", stall.notice()));
        }
    }

    /// The editor mode is on.
    fn edit_on(&self) -> bool {
        self.state.as_ref().and_then(|s| s.edit.as_ref()).is_some_and(|e| e.on)
    }

    /// A mouse button in the editor mode: the left one edits (a press in the world presses, a release always releases), the right one looks
    /// around while it is held.
    fn edit_mouse(&mut self, state: ElementState, button: MouseButton, world: bool) {
        let viewport = Viewport { width_px: f64::from(self.size.0), height_px: f64::from(self.size.1) };
        let limits = PickLimits::new(self.cfg.radius_m, self.lod.max_height_m);
        let field = self.field.as_ref();
        let Some(st) = self.state.as_mut() else { return };
        match edit_mouse_action(button, state, world, st.viewer.mouse.captured(), st.edit_down) {
            Some(EditMouse::Press) => {
                let camera = st.last_camera;
                if let Some(e) = st.edit.as_mut() {
                    let mods = crate::editwin::Mods { shift: st.shift, ctrl: st.ctrl };
                    e.press_with(&camera, viewport, st.cursor, &limits, field, mods);
                    st.edit_down = true;
                }
            }
            Some(EditMouse::Release) => {
                if st.edit_down {
                    if let Some(e) = st.edit.as_mut() {
                        e.release();
                    }
                }
                st.edit_down = false;
            }
            Some(EditMouse::StartLook) => {
                let free = st.viewer.is_free();
                st.viewer.mouse.click(free);
                apply_grab(st);
            }
            Some(EditMouse::EndLook) => {
                st.viewer.mouse.release();
                apply_grab(st);
            }
            None => {}
        }
    }

    fn command(&mut self, cmd: Command) -> bool {
        let now = self.clock.now_ms();
        let Some(st) = self.state.as_mut() else { return false };
        let cam = planet_frame::viewer::camera_at(self.cameras, st.viewer.clock.time_s(now));
        let was_vsync = st.viewer.vsync;
        if cmd == Command::ToggleGlobe {
            // A press in progress belongs to the overview that is going away, or to none.
            st.press.cancel();
        }
        let quit = st.viewer.command(cmd, now, &cam);
        if st.viewer.vsync != was_vsync {
            st.surface.set_vsync(&st.ctx, st.viewer.vsync);
        }
        if cmd == Command::NextView {
            st.views_seen += 1;
        }
        quit
    }
}

/// The markers of `--marker LAT,LON[,RADIUS_M]` (degrees; the footprint radius defaults to 1,000 m), numbered from 1 in the order given.
pub fn parse_markers(texts: &[String]) -> Result<Vec<Marker>, String> {
    texts
        .iter()
        .enumerate()
        .map(|(i, text)| {
            let parts: Vec<&str> = text.split(',').map(str::trim).collect();
            let number = |s: &str| {
                s.parse::<f64>().ok().filter(|v| v.is_finite()).ok_or_else(|| format!("--marker '{text}': '{s}' is not a number"))
            };
            let usage = || format!("--marker '{text}': expected LAT,LON[,RADIUS_M]");
            let (lat, lon, radius_m) = match parts.as_slice() {
                [lat, lon] => (number(lat)?, number(lon)?, 1_000.0),
                [lat, lon, r] => (number(lat)?, number(lon)?, number(r)?),
                _ => return Err(usage()),
            };
            if !(-90.0..=90.0).contains(&lat) {
                return Err(format!("--marker '{text}': latitude {lat} is outside -90..90"));
            }
            if radius_m <= 0.0 {
                return Err(format!("--marker '{text}': the radius {radius_m} m must be positive"));
            }
            let (la, lo) = (lat.to_radians(), lon.to_radians());
            let dir = planet_core::Vec3::from_lat_lon(la, lo);
            Ok(Marker { id: i as u64 + 1, dir, radius_m })
        })
        .collect()
}

/// The smoke run drives the globe overview as the mouse would: a drag and a wheel step, then a click on the marker it put under the camera.
fn smoke_globe(st: &mut Running, camera: &Camera, viewport: Viewport, radius_m: f64, max_height_m: f64, field: &dyn HeightField) {
    match st.frames {
        40 => {
            if let Some(g) = st.viewer.globe.as_mut() {
                g.drag(10.0, 5.0, camera.fov_y_rad, viewport.height_px);
                g.zoom(0.9);
            }
        }
        42 => {
            let limits = planet_frame::pick::PickLimits::new(radius_m, max_height_m);
            let seen = visible_markers(camera, &st.markers, radius_m, viewport);
            if let Some(m) = seen.iter().find(|m| m.id == 1000) {
                st.cursor = m.pixel;
                let height = |d: planet_core::Vec3| field.height(d);
                if let Some(g) = st.viewer.globe.as_mut() {
                    if g.click(m.pixel, camera, viewport, &st.markers, &limits, &height).is_some() {
                        st.globe_stats.flights += 1;
                    }
                }
            }
        }
        _ => {}
    }
}

/// The local solar time at the camera as the Keys tab shows it (`HH:MM`), for a moved sun.
fn sun_time_text(sun: [f32; 3], camera: planet_core::Vec3) -> String {
    let t = planet_frame::viewer::local_solar_hours(sun, camera);
    let minutes = (t * 60.0).round() as u32 % 1440;
    format!("{:02}:{:02} local solar time", minutes / 60, minutes % 60)
}

/// What the title adds for the shade view and the moved sun (VIEW-054): empty at the start.
pub fn lit_extras_text(v: &ViewerState, sun: [f32; 3], camera: planet_core::Vec3) -> String {
    let mut out = String::new();
    if v.shade_view != planet_frame::look::shading::ShadeView::Lit {
        out += &format!(" | shade view {}", v.shade_view.name());
    }
    if v.sun_offset_h != 0.0 && !v.editing_light {
        let t = planet_frame::viewer::local_solar_hours(sun, camera);
        let minutes = (t * 60.0).round() as u32 % 1440;
        out += &format!(" | sun {:02}:{:02} local solar time", minutes / 60, minutes % 60);
    }
    out
}

/// What the title carried before the overlay (VIEW-085): the statistics of the last report (zero before the first), the state and the
/// readiness.
fn title_info(st: &Running, now_ms: u64) -> TitleInfo {
    let (fps, cpu_ms) = st.report.map_or((0.0, 0.0), |r| (r.fps, r.cpu_ms));
    TitleInfo {
        fps,
        cpu_ms,
        gpu_ms: st.gpu_ms,
        vsync: st.viewer.vsync,
        present_mode: st.surface.present_mode_name(),
        view: mode_label(st.viewer.lit, st.atmosphere, TerrainView::ALL[st.viewer.view_index].name()),
        free: st.viewer.is_free(),
        paused: st.viewer.clock.is_paused(),
        flight_s: st.viewer.clock.time_s(now_ms),
        altitude_m: st.altitude_m,
        exposure: st.exposure.filter(|_| st.viewer.lit),
        readiness: st.readiness,
    }
}

/// The rest of the former title: the input, the switches, the world, the lens and the hints. The overlay shows it.
fn title_input(st: &Running) -> String {
    let mut input = planet_frame::viewer::input_text(&st.viewer.held, st.viewer.mouse.captured(), st.viewer.globe.is_some());
    let refused = st.rig.managed.pipeline().refused_plans();
    if refused > 0 {
        input += &format!(" | plans refused x{refused}");
    }
    if st.viewer.editing_light {
        input += " | editing light";
    }
    if st.viewer.lit {
        input += &lit_extras_text(&st.viewer, st.sun_dir, st.camera_position);
    }
    input += &format!(" | detail {}", st.viewer.ground_detail.name());
    if st.viewer.look_choice != planet_frame::look::materials::LookChoice::default() {
        input += &format!(" | look {}", st.viewer.look_choice.name());
    }
    input += &format!(" | {}", st.world_label);
    if st.viewer.scale_refs {
        input += " | scale references";
    }
    if let Some(lens) = st.viewer.coupled_lens {
        input += &format!(" | {}", crate::coupledworld::lens_status(lens, &st.coupled_standing));
    }
    // The hover hint of the overview: only where a click acts (VIEW-045).
    if let Some(hint) = st.click_target.and_then(planet_frame::globe::ClickTarget::hint) {
        input += &format!(" | {hint}");
    }
    if st.viewer.overlay == planet_frame::look::Overlay::Stale {
        input += &format!(" | {}", planet_frame::viewer::state_title(st.tile_states));
    }
    input
}

/// The notice of an F9 capture while it is shown.
fn live_notice(st: &Running, now_ms: u64) -> Option<&str> {
    st.notice.as_ref().filter(|(_, until)| now_ms < *until).map(|(text, _)| text.as_str())
}

/// The debug overlay is on the screen: it is on, the shell's egui runs and the editor mode's panels are not in its place (VIEW-085).
fn overlay_shown(st: &Running) -> bool {
    st.viewer.debug_overlay && st.ui.is_some() && !st.edit.as_ref().is_some_and(|e| e.on)
}

/// The text of the window title now (VIEW-085): the variant label and the frame rate, and the notice of a capture while it is shown. Where no
/// overlay is on the screen (`--no-ui`, the editor mode, F2 off) the rest of what the title carried follows ([`overlay_lines_now`] has it
/// otherwise).
fn title_text(st: &Running, now_ms: u64) -> String {
    let Some(r) = st.report else { return String::new() };
    let notice = live_notice(st, now_ms);
    if overlay_shown(st) {
        planet_frame::overlay::short_title(&st.label, r.fps, notice)
    } else {
        let full = planet_frame::viewer::title(&title_info(st, now_ms));
        planet_frame::overlay::long_title(&st.label, &full, &title_input(st), notice)
    }
}

/// Writes F9's two pictures of frame `n` into `dir` (VIEW-085): `frame-<n>-clean.png`, the scene as read back, first, then `frame-<n>.png`
/// with the overlay's `lines` drawn in. The notice says what was written; a failed write is said there and never loses the clean picture.
fn write_frame_pictures(dir: &std::path::Path, n: u64, mut scene: planet_render::RgbaFrame, lines: &[String]) -> String {
    let clean_path = dir.join(format!("frame-{n}-clean.png"));
    let png_path = dir.join(format!("frame-{n}.png"));
    if let Err(e) = scene.write_png(&clean_path) {
        return format!("; the screenshot was not written: {e}");
    }
    draw_overlay_lines(&mut scene, lines);
    match scene.write_png(&png_path) {
        Ok(()) => format!("; frame-{n}.png (the scene with the overlay's lines), frame-{n}-clean.png (the scene without)"),
        Err(e) => format!("; frame-{n}-clean.png (the scene without the overlay) but not frame-{n}.png: {e}"),
    }
}

/// Draws the overlay's `lines` into the top left of `img` (VIEW-085): the label at twice the size of the others, white with a black outline
/// (`planet_render::annotate::draw_text`). The glyph size grows with the picture so a line reads at 1440p and at 4k alike.
fn draw_overlay_lines(img: &mut planet_render::RgbaFrame, lines: &[String]) {
    let s = (img.height / 500).max(1);
    let (x, mut y) = (i64::from(2 * s), i64::from(2 * s));
    for (k, line) in lines.iter().enumerate() {
        let scale = if k == 0 { 2 * s } else { s };
        planet_render::annotate::draw_text(img, x, y, line, scale);
        y += i64::from(10 * scale);
    }
}

/// The lines of the debug overlay now (VIEW-085): the label, the build, the statistics, the altitude, the stream and bake status, what the
/// title carried before and, with `with_notice`, the notice of a capture.
fn overlay_lines_now(st: &Running, now_ms: u64, with_notice: bool) -> Vec<String> {
    let info = title_info(st, now_ms);
    let status = format!("{} | {}", planet_frame::viewer::title_status(&info), title_input(st));
    let readiness = info.readiness.summary();
    planet_frame::overlay::overlay_lines(&planet_frame::overlay::OverlayInfo {
        label: &st.label,
        build: &st.build,
        stats: st.report,
        gpu_ms: info.gpu_ms,
        altitude_m: info.altitude_m,
        readiness: &readiness,
        status: &status,
        notice: if with_notice { live_notice(st, now_ms) } else { None },
    })
}

/// The environment variable that names the text a smoke run writes over its look file at [`SMOKE_LOOK_EDIT_FRAME`] (LOOK-014): the edit a
/// person makes in an editor, written as an editor writes it (new content, a new modification time).
const SMOKE_LOOK_EDIT_ENV: &str = "PLANET_SMOKE_LOOK_EDIT";

fn smoke_look_edit(st: &mut Running) -> Result<(), String> {
    if st.frames != SMOKE_LOOK_EDIT_FRAME {
        return Ok(());
    }
    let Some(src) = std::env::var_os(SMOKE_LOOK_EDIT_ENV) else { return Ok(()) };
    let target = st
        .look_watch
        .as_ref()
        .ok_or_else(|| format!("{SMOKE_LOOK_EDIT_ENV} needs --look or --world: there is no look file to edit"))?
        .path()
        .to_path_buf();
    let text = std::fs::read(&src).map_err(|e| format!("{SMOKE_LOOK_EDIT_ENV}: reading {}: {e}", Path::new(&src).display()))?;
    std::fs::write(&target, text).map_err(|e| format!("{SMOKE_LOOK_EDIT_ENV}: writing {}: {e}", target.display()))
}

/// The keys the smoke run presses, by frame: the view cycle, vsync off and on, pause and resume, the free camera with W held,
/// back to the flight, restart. They go through [`ViewerState::command`] as the keyboard's do.
fn smoke_keys(st: &mut Running, cameras: &[Camera], now_ms: u64) -> Result<bool, String> {
    let cam = planet_frame::viewer::camera_at(cameras, st.viewer.clock.time_s(now_ms));
    let press = |st: &mut Running, c: Command| {
        let was = st.viewer.vsync;
        st.viewer.command(c, now_ms, &cam);
        if st.viewer.vsync != was {
            st.surface.set_vsync(&st.ctx, st.viewer.vsync);
        }
    };
    match st.frames {
        // The window starts lit: V does nothing there, L goes to the debug path, V cycles a debug view, L comes back.
        4 => press(st, Command::NextView),
        6 => press(st, Command::ToggleLit),
        8 => press(st, Command::NextView),
        10 => press(st, Command::ToggleLit),
        12 => press(st, Command::ToggleVsync),
        14 => press(st, Command::ToggleVsync),
        16 => press(st, Command::TogglePause),
        20 => press(st, Command::TogglePause),
        24 => {
            press(st, Command::ToggleCamera);
            st.viewer.held.forward = true;
        }
        32 => {
            st.viewer.held = Held::default();
            press(st, Command::ToggleCamera);
        }
        // The overlay cycles off, tiles, mesh, regions, off; the coarse LOD is on from key 29 to key 34, over the mesh, regions and off frames.
        // The globe overview: G shows it over the point under the camera with a marker there (the frame loop drags, zooms and clicks it), G
        // again at the end of the run.
        38 => {
            press(st, Command::ToggleGlobe);
            if let Some(g) = st.viewer.globe {
                st.markers.push(Marker { id: 1000, dir: g.view.center, radius_m: 2_000.0 });
            }
        }
        26 => press(st, Command::CycleOverlay),
        28 => press(st, Command::CycleOverlay),
        29 => press(st, Command::ToggleCoarseLod),
        31 => press(st, Command::CycleOverlay),
        33 => press(st, Command::CycleOverlay),
        34 => press(st, Command::ToggleCoarseLod),
        // The fourth F3 press (key 33) showed the stale-tile overlay (VIEW-044); this one is back to off.
        35 => press(st, Command::CycleOverlay),
        36 => press(st, Command::Restart),
        // The editing light is on from key 41 to key 45, over lit frames of the restarted flight (VIEW-042).
        41 => press(st, Command::ToggleEditingLight),
        45 => press(st, Command::ToggleEditingLight),
        // F9 writes files: the run presses it only where a directory for them was named.
        40 if std::env::var_os("PLANET_REPRO_DIR").is_some() => press(st, Command::SaveRepro),
        _ => {}
    }
    Ok(false)
}

impl ApplicationHandler for App<'_> {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.state.is_none() {
            if let Err(e) = self.start(el) {
                self.fail(el, e);
            } else if let Some(st) = &self.state {
                st.window.request_redraw();
            }
        }
    }

    /// The raw relative motion of the pointer (VIEW-010): counts, used only while the mouse is captured.
    fn device_event(&mut self, _el: &ActiveEventLoop, _id: DeviceId, event: DeviceEvent) {
        if let (DeviceEvent::MouseMotion { delta: (dx, dy) }, Some(st)) = (event, self.state.as_mut()) {
            st.viewer.mouse.motion(dx, dy);
        }
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        // The editor UI sees every window event first (VIEW-011); `world` says whether the camera and the commands may have it. While the
        // mouse is captured the pointer belongs to the camera: egui gets no pointer event then.
        let mut world = true;
        if let Some(st) = self.state.as_mut() {
            let pointer = matches!(
                event,
                WindowEvent::MouseInput { .. }
                    | WindowEvent::CursorMoved { .. }
                    | WindowEvent::CursorEntered { .. }
                    | WindowEvent::CursorLeft { .. }
                    | WindowEvent::MouseWheel { .. }
                    | WindowEvent::Touch(_)
            );
            if let Some(ui) = st.ui.as_mut().filter(|_| !(pointer && st.viewer.mouse.captured())) {
                world = ui.window_event(&st.window, &event);
            }
        }
        match event {
            WindowEvent::CloseRequested => {
                self.closing = self.state.as_ref().map(|st| {
                    format!(
                        "{}
{}
{}",
                        st.residency.line(self.cfg.resident_cap),
                        st.gpu_start,
                        crate::gpumem::line(&st.ctx, "at the end")
                    )
                });
                el.exit()
            }
            WindowEvent::ModifiersChanged(m) => {
                if let Some(st) = self.state.as_mut() {
                    st.ctrl = m.state().control_key();
                    st.shift = m.state().shift_key();
                }
            }
            WindowEvent::Resized(size) => {
                if let Some(st) = self.state.as_mut() {
                    st.surface.resize(&st.ctx, (size.width, size.height));
                }
                // The 3D target follows the window once the size holds (dragging an edge sends a stream of sizes); a minimised window (0) keeps it.
                self.pending_resize = on_resized(self.pending_resize, size.width, size.height, self.clock.now_ms());
            }
            WindowEvent::KeyboardInput { event, is_synthetic, .. } if !self.cfg.smoke => {
                let PhysicalKey::Code(code) = event.physical_key else { return };
                let down = event.state == ElementState::Pressed;
                // A press winit makes up when the window gains the focus for a key that is still down (Alt+Tab back in holds Tab) is no
                // key press of the user: it toggles nothing and commands nothing (VIEW-022).
                if !key_press_counts(down, is_synthetic) {
                    return;
                }
                if let Some(st) = self.state.as_mut() {
                    // A key the UI took (a text field has the focus): the camera and the commands get no press. A release still lets go
                    // of a held key, so none stays down. Esc with the mouse captured is the camera's.
                    if !key_goes_to_world(world, st.viewer.mouse.captured()) && down {
                        return;
                    }
                    // Esc with the mouse captured releases it and does not quit (VIEW-010).
                    if down && !event.repeat && code == KeyCode::Escape && st.viewer.mouse.escape() {
                        apply_grab(st);
                        return;
                    }
                    // The editor mode (VIEW-022): Tab turns it on and off; while it is on its keys come first and Esc steps back in it.
                    if down && !event.repeat {
                        if code == KeyCode::Tab {
                            if let Some(e) = st.edit.as_mut() {
                                e.toggle();
                                st.edit_down = false;
                                st.end_overview = e.on;
                            }
                            return;
                        }
                        let logical = match &event.logical_key {
                            winit::keyboard::Key::Character(c) => Some(c.to_string()),
                            _ => None,
                        };
                        if let (Some(e), Some(k)) =
                            (st.edit.as_mut().filter(|e| e.on), edit_key(code, logical.as_deref(), st.ctrl, st.shift))
                        {
                            e.key(k);
                            return;
                        }
                    }
                    if set_held(&mut st.viewer.held, code, down) {
                        return;
                    }
                }
                if down && !event.repeat {
                    if let Some(cmd) = key_command(code) {
                        if self.edit_on() && editor_mode_blocks(cmd) {
                            return;
                        }
                        if self.command(cmd) {
                            el.exit();
                        }
                    }
                }
            }
            // The globe overview (VIEW-013): the cursor drags it while the left button is down, the wheel zooms, and a press and release that
            // stay within a few pixels are a click on a marker or the surface.
            WindowEvent::CursorMoved { position, .. } => {
                if let Some(st) = self.state.as_mut() {
                    let inner = st.window.inner_size();
                    let (sx, sy) =
                        (f64::from(self.size.0) / f64::from(inner.width.max(1)), f64::from(self.size.1) / f64::from(inner.height.max(1)));
                    let now = [position.x * sx, position.y * sy];
                    // A press only counts while the overview is shown; otherwise it is stale.
                    if st.viewer.globe.is_none() {
                        st.press.cancel();
                    }
                    let d = [now[0] - st.cursor[0], now[1] - st.cursor[1]];
                    if world && st.press.moved_by(libm::hypot(d[0], d[1])) {
                        if let Some(g) = st.viewer.globe.as_mut() {
                            g.drag(d[0], d[1], self.cameras[0].fov_y_rad, f64::from(self.size.1));
                        }
                    }
                    st.cursor = now;
                    if world && st.edit_down {
                        let viewport = Viewport { width_px: f64::from(self.size.0), height_px: f64::from(self.size.1) };
                        let limits = PickLimits::new(self.cfg.radius_m, self.lod.max_height_m);
                        let camera = st.last_camera;
                        if let Some(e) = st.edit.as_mut() {
                            e.moved(&camera, viewport, now, &limits, self.field.as_ref());
                        }
                    }
                }
            }
            WindowEvent::MouseInput { state, button: MouseButton::Left, .. }
                if !self.cfg.smoke && self.state.as_ref().is_some_and(|s| s.viewer.globe.is_some()) =>
            {
                let mut clicked = false;
                if let Some(st) = self.state.as_mut() {
                    match (state, world) {
                        (ElementState::Pressed, true) => st.press.press(),
                        // A release ends the press wherever it lands (over a panel too); only one the overview owns is a click.
                        (ElementState::Pressed, false) => {
                            st.press.cancel();
                            st.notice = Some(("click ignored: the cursor is over a panel".to_string(), self.clock.now_ms() + NOTICE_MS));
                        }
                        (ElementState::Released, _) => clicked = st.press.release() && world,
                    }
                }
                if clicked {
                    self.globe_click();
                }
            }
            WindowEvent::MouseInput { state, button, .. }
                if !self.cfg.smoke && self.edit_on() && self.state.as_ref().is_some_and(|s| s.viewer.globe.is_none()) =>
            {
                self.edit_mouse(state, button, world);
            }
            WindowEvent::MouseWheel { delta, .. } if world => {
                let lines = match delta {
                    MouseScrollDelta::LineDelta(_, y) => f64::from(y),
                    MouseScrollDelta::PixelDelta(p) => p.y / 50.0,
                };
                if let Some(st) = self.state.as_mut() {
                    // A brush tool takes the wheel for its radius (Shift: strength); without one the wheel zooms the overview as before (VIEW-041).
                    if st.viewer.globe.is_none() && st.edit.as_mut().is_some_and(|e| e.wheel(lines, st.shift)) {
                        return;
                    }
                    if let Some(g) = st.viewer.globe.as_mut() {
                        g.zoom(wheel_zoom_factor(lines));
                    }
                }
            }
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Left, .. }
                if !self.cfg.smoke && world && !self.edit_on() && self.state.as_ref().is_some_and(|s| s.viewer.globe.is_none()) =>
            {
                if let Some(st) = self.state.as_mut() {
                    let free = st.viewer.is_free();
                    st.viewer.mouse.click(free);
                    apply_grab(st);
                }
            }
            WindowEvent::Focused(false) => {
                if let Some(st) = self.state.as_mut() {
                    st.press.cancel();
                    st.viewer.focus_lost();
                    if let Some(e) = st.edit.as_mut() {
                        e.cancel_drag();
                    }
                    st.edit_down = false;
                    apply_grab(st);
                }
            }
            WindowEvent::RedrawRequested => {
                self.update_click_target();
                let drawn = self.frame();
                match drawn {
                    Ok(true) => {
                        self.summary = self.state.as_ref().map(smoke_summary);
                        self.closing = self.state.as_ref().map(|st| {
                            format!(
                                "{}
{}
{}",
                                st.residency.line(self.cfg.resident_cap),
                                st.gpu_start,
                                crate::gpumem::line(&st.ctx, "at the end")
                            )
                        });
                        el.exit();
                    }
                    Ok(false) => {
                        if let Some(st) = &self.state {
                            st.window.request_redraw();
                        }
                    }
                    Err(e) => self.fail(el, e),
                }
            }
            _ => {}
        }
    }
}

/// Apply the grab change the mouse look asked for (VIEW-010): a capture grabs the pointer, `Locked` first and `Confined` when the platform
/// refuses it, and hides the cursor; a release shows it and lets it go. A capture neither mode allows is released again.
fn apply_grab(st: &mut Running) {
    let change = st.viewer.mouse.take_grab_change();
    // egui gets no pointer events while the pointer is captured: it is told the buttons are up when the capture starts and when it ends.
    if change.is_some() {
        if let Some(ui) = st.ui.as_mut() {
            ui.release_buttons();
        }
    }
    match change {
        Some(GrabChange::Capture) => {
            // A field that kept the focus would take the movement keys of the look that starts now.
            if let Some(ui) = st.ui.as_mut() {
                ui.release_keyboard_focus();
            }
            let mode = |g: &Grab| match g {
                Grab::Locked => CursorGrabMode::Locked,
                Grab::Confined => CursorGrabMode::Confined,
            };
            if GRAB_ORDER.iter().any(|g| st.window.set_cursor_grab(mode(g)).is_ok()) {
                st.window.set_cursor_visible(false);
            } else {
                st.viewer.mouse.release();
            }
        }
        Some(GrabChange::Release) => {
            let _ = st.window.set_cursor_grab(CursorGrabMode::None);
            st.window.set_cursor_visible(true);
        }
        None => {}
    }
}

fn smoke_summary(st: &Running) -> String {
    let ui = st.ui.as_ref().map_or(String::new(), |u| {
        format!(
            "
  ui: {} frames with the editor UI, {:.3} ms mean CPU per frame (egui run and tessellation), pointer events to the UI {} and to the world {}",
            u.frames,
            u.cpu_ms / u.frames.max(1) as f64,
            u.ui_pointer,
            u.world_pointer
        )
    });
    let edit = st.edit.as_ref().filter(|e| e.stats.frames > 0 || e.on).map_or(String::new(), |e| {
        format!(
            "
  edit: {} ({})",
            e.summary(),
            if e.on { "mode on" } else { "mode off" }
        )
    });
    let shadow = st.shadow.as_ref().map_or(String::new(), |_| {
        format!(
            "
  shadow pass: {} frames resolved",
            st.rig.renderer.shadow_frames_run()
        )
    });
    // The F9 files of the run, when the script pressed it (`PLANET_REPRO_DIR` set).
    let repro = if st.repro_files > 0 {
        format!(
            "
  repro: {} F9 write(s) to {}, the camera path holds {} poses",
            st.repro_files,
            repro_dir().display(),
            st.path.len()
        )
    } else {
        String::new()
    };
    let mut looks = String::new();
    if st.look_reloads.count > 0 {
        looks += &format!("\n  look reloads: {} (worst edit to frame {:.0} ms)", st.look_reloads.count, st.look_reloads.worst_ms);
    }
    if st.look_reloads.refused > 0 {
        looks += &format!("\n  look refusals: {}", st.look_reloads.refused);
    }
    // The fine-channel atlas's plans on the frame thread (CON-22, STRM-090): with `--channels on` only.
    if let Some(a) = st.atlas_slots.as_ref() {
        if let Some((n, median, p99, max)) = a.time_summary() {
            looks += &format!(
                "\n  atlas plans: {n}, median {median:.3} ms, p99 {p99:.3} ms, largest {max:.3} ms on the frame thread; {} slots written, up to {} atlas nodes and {} waiting for their image in a frame",
                a.built_total, a.nodes_max, a.pending_max
            );
        }
    }
    let globe = format!(
        "
  globe: {} frames of the overview, up to {} markers shown, {} flights started, {} landings",
        st.globe_stats.frames, st.globe_stats.markers_shown_max, st.globe_stats.flights, st.globe_stats.landings
    );
    format!(
        "{} frames drawn ({} lit, {} with the atmosphere, {} with water, {} debug, {} with an overlay ({} the mesh), {} coarse LOD, {} refused, {} stale-tile overlay, {} editing light), {} presented ({} lit, {} debug), {} exposure reading(s), {} view change(s), present mode {}, {}
  last title: {}",
        st.frames,
        st.counts.lit_frames,
        st.counts.atmosphere_frames,
        st.counts.water_frames,
        st.counts.debug_frames,
        st.counts.overlay_frames,
        st.counts.mesh_overlay_frames,
        st.counts.coarse_lod_frames,
        st.counts.coarse_lod_refusals,
        st.counts.stale_overlay_frames,
        st.counts.editing_light_frames,
        st.presented,
        st.counts.lit_presented,
        st.counts.debug_presented,
        st.counts.exposure_readings,
        st.views_seen.max(usize::from(st.viewer.view_index != 0)),
        st.surface.present_mode_name(),
        st.adapter_line,
        st.last_title
    ) + &ui
        + &edit
        + &shadow
        + &globe
        + &repro
        + &looks
}

/// `planet editor`: open the window and run the flight until it is closed (or, for `--smoke`, for a few dozen frames).
/// The world part of the window's title (VIEW-065): where the world comes from, its field source (`class source` or `legacy source`) and `+ erosion layer` when the layer is on.
pub fn title_world_label(store: Option<&std::path::Path>, global_res: u32, source: &str, erosion: bool) -> String {
    let mut label = match store {
        Some(dir) => format!("store {}", dir.display()),
        None => format!("preview bake {global_res} cells"),
    };
    label += &format!(", {source}");
    if erosion {
        label += " + erosion layer";
    }
    label
}

pub fn run_window(o: &Options, out: &mut dyn Write) -> Result<(), String> {
    crate::stall::phase_mark("start");
    crate::worldfield::check_options(o)?;
    if o.edit && o.no_ui {
        return Err("--edit needs the editor UI: drop --no-ui".into());
    }
    // The adapter policy: the application runs on a discrete GPU only; the software adapters are the test and CI mode.
    let policy = if o.smoke || std::env::var_os("PLANET_SWEEP").is_some() {
        o.adapter.unwrap_or_else(AdapterPolicy::from_env)
    } else {
        if o.adapter == Some(AdapterPolicy::Software) {
            return Err("--adapter software is the test and CI mode: the window runs on a discrete GPU (software adapters are used by `editor --smoke` and the `PLANET_SWEEP` run only)".into());
        }
        AdapterPolicy::HighPerformance
    };
    // A smoke run on the discrete GPU is NOT RUN while the Windows session is locked (TEST-073, owner 2026-10-30): the present and acquire calls stall for
    // seconds and the device is lost, so the result would say nothing about the code. Reported, never a pass; the marker is counted by `cargo xtask`.
    if o.smoke && matches!(policy, AdapterPolicy::HighPerformance) {
        if let planet_perf::desktop::Desktop::Locked(reason) = planet_perf::desktop::detect() {
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
            planet_perf::desktop::report("editor --smoke", &reason, now, now, false, planet_perf::desktop::marker_dir().as_deref());
            return Ok(());
        }
    }
    // The display first: a machine without one is told so before any world is baked.
    let event_loop = EventLoop::new().map_err(|e| format!("{NO_DISPLAY}the event loop could not start: {e}"))?;
    crate::stall::phase_mark("event loop");

    // The production store when one is configured or found (VIEW-052); otherwise the in-memory preview bake, which the title says.
    crate::check_commit_options(o)?;
    let root = std::env::current_dir().map_err(|e| e.to_string())?;
    let store = viewer_store(o, &root, std::env::var_os("PLANET_STORE").map(PathBuf::from));
    let default_store = o.store.is_none() && store.is_some();
    if store.is_none() && (o.class_source || o.legacy_source) {
        return Err(
            "--class-source and --legacy-source choose between the bakes of a stored world: they need --store (or a default store)".into(),
        );
    }
    // Capture the world file's initial stamp before loading it so an edit between startup and load is read on the first poll.
    let world_watch = crate::worldload::WorldWatcher::for_options(o);
    let world = Arc::new(
        match (&o.commit, &store) {
            (Some(commit), _) => {
                let def = match &o.world {
                    Some(p) => crate::worldfield::load_world(p)?,
                    None => crate::worldfield::default_world(o.seed, crate::skeleton::RADIUS_M),
                };
                let threads = planet_streaming::topology::bake_threads(o.threads)?.0;
                WorldTerrain::open_commit_in_memory_with(def, commit, threads, o.channels)?
            }
            (None, Some(dir)) => {
                let res = if o.given.contains("--global-res") { o.global_res } else { crate::streamperf::PRODUCTION_BAKE_RES };
                let def = match &o.world {
                    Some(p) => crate::worldfield::load_world(p)?,
                    None => crate::worldfield::default_world(o.seed, crate::skeleton::RADIUS_M),
                };
                WorldTerrain::open_store_as(def, dir, res, o.field_source_choice()?).map_err(|e| {
                    if default_store {
                        format!("{e}\n{}", default_store_ways_out(dir))
                    } else {
                        e
                    }
                })?
            }
            // `--world` and the region boxes open over the class-source base computed in memory, the base `bake-region` bakes against (VIEW-052, VIEW-077).
            (None, None) if class_base_res(o).is_some() => {
                let def = match &o.world {
                    Some(p) => crate::worldfield::load_world(p)?,
                    None => crate::worldfield::default_world(o.seed, crate::skeleton::RADIUS_M),
                };
                // Every ready region of the regions file opens over the base (VIEW-079); a stale or unbaked one drops out until it is baked.
                let regions = crate::regionedit::resolve_path(o.regions.as_ref(), o.world.as_ref())
                    .filter(|p| p.is_file() && !o.given.contains("--global-res"));
                let ready = match &regions {
                    Some(path) => {
                        let (ready, not) = crate::regionedit::ready_commits(
                            path,
                            &planet_cache::regions_file::RegionLayout::PRODUCTION,
                            &def,
                            o.items.as_deref(),
                            o.rivers,
                        )?;
                        for (name, state) in &not {
                            let _ = writeln!(out, "region {name}: {} (not opened)", state.id());
                        }
                        ready
                    }
                    None => Vec::new(),
                };
                if ready.is_empty() {
                    WorldTerrain::open_class(def, class_base_res(o).unwrap_or(crate::worldfield::MAX_RUN_BAKE_RES))?
                } else {
                    let threads = planet_streaming::topology::bake_threads(o.threads)?.0;
                    let dirs: Vec<PathBuf> = ready.iter().map(|(_, d)| d.clone()).collect();
                    let (world, seconds) = WorldTerrain::open_regions_in_memory_with(def, &dirs, threads, o.channels)?;
                    for ((name, _), s) in ready.iter().zip(&seconds) {
                        let _ = writeln!(out, "region {name}: opened, {s:.1} s");
                    }
                    world
                }
            }
            (None, None) => WorldTerrain::of_perf_options(o, crate::skeleton::RADIUS_M)?,
        }
        .with_erosion_if(o)?
        .with_rain_map(o.rain_map)
        // The viewer's plans keep the tiles whose water the view sees even where their terrain is culled (ADR 0053).
        .bounding_water(),
    );
    // The title names the world's field source (class or legacy) and whether the layer is on, so a screenshot says which world it shows (VIEW-065); the log prints the description.
    let world_label = match &o.commit {
        // The title says the base is computed in memory (VIEW-069).
        Some(dir) => format!("commit {} over the base computed in memory, not a stored bake", dir.display()),
        None if world.commit_region().is_some() => "the ready regions over the base computed in memory, not a stored bake".to_string(),
        None => title_world_label(store.as_deref(), class_base_res(o).unwrap_or(o.global_res), world.field_source_name(), o.erosion),
    };
    let _ = writeln!(out, "{}", world.describe());
    // The rain map is read or made here, not by the first lit frame (CON-22).
    let _ = world.rain_map();
    crate::stall::phase_mark("world");
    let field = crate::framestep::timed_field(&world)?;
    crate::stall::phase_mark("field");
    let radius_m = world.radius_m();
    let size = o.size.unwrap_or((1280, 720));
    // The same viewport-to-tolerance ratio as the 1440p runs (the plan's steepness check depends on it).
    let tau = o.tau * f64::from(size.1) / 1440.0;
    let lod = LodParams {
        cells: o.cells,
        viewport_h_px: f64::from(size.1),
        tau_px: tau,
        max_level: o.finest_level_for(o.cells),
        radius_m,
        max_height_m: LodParams::earth_1080p().max_height_m.max(field.max_abs_height_m()),
        ..LodParams::earth_1080p()
    };
    lod.validate().map_err(|e| format!("--cells {} --tau {}: {e}", o.cells, tau))?;
    let site = descent_site(o.site, &world, field.as_ref(), radius_m);
    let aspect = f64::from(size.0) / f64::from(size.1);
    let water_level_m =
        world.definition().sea(planet_world_def::BodyId::PLANET).map_err(|e| format!("the sea of the definition: {e}"))?.level_m;
    // A commit opened in memory starts over its region, held still at the start pose (VIEW-069): the dive of the default site lies
    // outside the region, over the coarse base.
    let cameras = match world.start_region() {
        Some(region) => {
            let anchor = commit_start_anchor(region, o.site).ok_or("--commit: the commit holds no tile")?;
            let fov = planet_frame::litscenes::FOV_DEG.to_radians();
            let camera =
                crate::stills::pose_camera(anchor, &commit_start_pose(), &|d| field.height(d), radius_m, water_level_m, aspect, fov);
            let (lat, lon) = anchor.lat_lon();
            let (eye_lat, eye_lon) = camera.position.0.lat_lon();
            let _ = writeln!(
                out,
                "start: the commit's region, looking at {:.4} {:.4} ({}) from {:.4} {:.4}, {:.1} km from the planet's surface; {}",
                lat.to_degrees(),
                lon.to_degrees(),
                if o.site.is_some() { "--site" } else { "the centre of its tiles" },
                eye_lat.to_degrees(),
                eye_lon.to_degrees(),
                (camera.position.0.length() - radius_m) / 1000.0,
                region_text(region, camera.position.0)
            );
            vec![camera]
        }
        None => build_script_at(site, StreamScene::Dive, radius_m, aspect, field.as_ref(), field.seed()).cameras,
    };
    let views: Vec<&str> = TerrainView::ALL.iter().map(|v| v.name()).collect();
    // A flight shows the relief view unless `--view` says otherwise (the flat-colour views are one colour at 1 m).
    let view_name = if o.given.contains("--view") { o.view.as_str() } else { "relief" };
    let initial_view = views
        .iter()
        .position(|v| *v == view_name)
        .ok_or_else(|| format!("--view must be one of {}, got '{view_name}'", views.join(", ")))?;
    let (bake_done, bake_total) = world.bake_blocks();
    let (prefill_done, prefill_total) = if store.is_some() {
        let levels = o.prefill_levels.unwrap_or(planet_cache::meshpack::DEFAULT_PREFILL_LEVELS);
        world.prefill_present(o.floor_for(o.cells), levels, o.cells, o.finest_level_for(o.cells)).map(|(p, t)| (p as u64, t as u64))?
    } else {
        (0, 0)
    };
    // The lit path draws the body's look (VIEW-007); a look whose atmosphere does not fit the body (a radius too small for it) leaves the
    // lit path without the atmosphere, and the run says so.
    // The watcher takes its stamp first, so an edit between the stamp and the load is read at the first poll (LOOK-014).
    let look_watch = crate::lookload::LookWatcher::for_options(o);
    let look_set = crate::lookload::load(o)?;
    let look_file = look_set.file().clone();
    let look_save_path = o.look.clone().or_else(|| o.world.as_deref().map(crate::lookload::beside_world));
    let look = look_set.params(planet_world_def::BodyId::PLANET);
    let atmosphere_note = crate::lookload::atmosphere_fit(&look, radius_m);
    let atmosphere = atmosphere_note.is_none();
    // The pack the window binds (REND-091) and its folder, which an F9 bundle records (VIEW-071).
    let (ground, ground_folder) = match crate::ground_pack_and_folder(o, true)? {
        Some((pack, dir)) => (Some(pack), Some(dir)),
        None => (None, None),
    };
    let launch = launch_record(o, ground_folder.as_deref());
    let cfg = Config {
        size,
        cover: crate::cover_wanted(o),
        lod,
        seed: field.seed(),
        smoke: o.smoke,
        preview_l1: o.preview_l1,
        ui: !o.no_ui,
        edit: o.edit,
        site_descent: site_descent_wanted(o.edit, o.site.is_some(), o.smoke),
        items: o.items.clone(),
        bookmarks: crate::resolve_bookmarks_path(
            o.bookmarks.as_ref(),
            std::env::var_os("PLANET_BOOKMARKS_FILE").as_deref(),
            o.items.as_ref(),
            o.smoke,
        ),
        regions: if o.smoke { None } else { crate::regionedit::resolve_path(o.regions.as_ref(), o.world.as_ref()) },
        regions_given: o.regions.is_some(),
        world_args: crate::regionedit::WorldArgs { world: o.world.clone(), seed: o.seed, items: o.items.clone(), rivers: o.rivers },
        layout: match &o.editor_layout {
            Some(p) => Layout::from_toml(&std::fs::read_to_string(p).map_err(|e| format!("--editor-layout {}: {e}", p.display()))?)
                .map_err(|e| format!("--editor-layout {}: {e}", p.display()))?,
            None => Layout::default(),
        },
        smoke_frames: if o.given.contains("--frames") {
            o.frames as u64
        } else if o.smoke && o.edit {
            SMOKE_EDIT_FRAMES
        } else {
            SMOKE_FRAMES
        },
        vsync: !o.no_vsync,
        shadow_march: o.shadow_march,
        policy,
        gen: o.gen_workers(),
        resident_cap: o.resident_cap.unwrap_or(crate::pipelined::VIEWER_RESIDENT_CAP),
        ground,
        open_commit: o.commit.as_ref().map(|p| std::path::absolute(p).unwrap_or_else(|_| p.clone()).to_string_lossy().into_owned()),
        open_site: o.site.map(|(la, lo)| format!("{la},{lo}")),
        open_regions: launch.open_regions,
        open_rivers: launch.open_rivers,
        open_look: launch.open_look,
        open_ground_pack: launch.open_ground_pack,
        initial_view,
        world_label,
        base_readiness: Readiness { bake_done, bake_total, prefill_done, prefill_total, view: ViewCoverage::default() },
        radius_m,
        water_level_m,
        draw: o.draw,
        upload: o.upload,
        look,
        look_file,
        look_save_path,
        atmosphere,
        look_watch,
        world_path: o.world.clone(),
        world_watch,
        liquids: world.definition().liquids().map_err(|e| format!("the liquid table of the definition: {e}"))?,
        markers: parse_markers(&o.markers)?,
    };
    writeln!(out, "planet editor: {} ({})", if o.smoke { "smoke test" } else { "viewer" }, world.describe()).map_err(err)?;
    writeln!(out, "keys: {}", *KEYS_HELP).map_err(err)?;
    if !o.no_ui {
        writeln!(out, "{}", *EDIT_KEYS_HELP).map_err(err)?;
    }
    writeln!(
        out,
        "view: the lit path with {} (the look's sun, adaptive exposure); L switches to the debug path",
        if atmosphere { "the atmosphere" } else { "no atmosphere" }
    )
    .map_err(err)?;
    if let Some(why) = atmosphere_note {
        writeln!(out, "atmosphere off: {why}").map_err(err)?;
    }
    let mut app = App {
        cfg: &cfg,
        world: &world,
        field,
        field_stage: world.field_stage(),
        geometry_epoch: world.geometry_epoch(),
        lod: cfg.lod.clone(),
        cameras: &cameras,
        size: cfg.size,
        pending_resize: None,
        clock: Arc::new(SystemClock::new()),
        params: ControllerParams::for_radius(radius_m),
        state: None,
        error: None,
        summary: None,
        closing: None,
    };
    event_loop.run_app(&mut app).map_err(|e| format!("{NO_DISPLAY}the event loop failed: {e}"))?;
    if std::env::var_os("PLANET_TIMING").is_some() {
        writeln!(out, "planet editor [timing]: {}", crate::stall::phase_report()).map_err(err)?;
    }
    if let Some(e) = app.error {
        return Err(e);
    }
    if let Some(st) = &app.state {
        writeln!(out, "{}", st.adapter_line).map_err(err)?;
    }
    // A normal flight says what the residency did, the evidence of the cap (VIEW-070).
    if let Some(line) = &app.closing {
        writeln!(out, "{line}").map_err(err)?;
    }
    match app.summary {
        Some(s) => writeln!(out, "planet editor [smoke ok]: {s}").map_err(err),
        None => writeln!(out, "planet editor: window closed").map_err(err),
    }
}

/// The gate's verdict at the end of the run (TEST-061): the counters line to stdout and to the report file, and an error naming every failed
/// counter when the run fails.
fn gate_finish(g: &GateRun) -> Result<(), String> {
    let panics = crate::gate::panics();
    let line = g.gate.report(0, panics);
    println!("{line}");
    if let Some(p) = &g.report {
        std::fs::write(p, format!("{line}\n")).map_err(|e| format!("gate report {}: {e}", p.display()))?;
    }
    let failures = g.gate.failures(0, false, panics, std::env::var_os("PLANET_GATE_SOFTWARE").is_none());
    if failures.is_empty() {
        Ok(())
    } else if crate::gate::measure_mode() {
        // A replay that measures (`cargo xtask repro --window`, BUILD-054) has no verdict to fail: the counters are the result, and the run ends like any other.
        println!("gate (measure, not judged):\n  {}", failures.join("\n  "));
        Ok(())
    } else {
        Err(format!("gate FAILED:\n  {}", failures.join("\n  ")))
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    // spec: VIEW-022
    // spec: VIEW-052
    // spec: VIEW-077
    #[test]
    fn region_boxes_open_the_base_in_memory_never_a_default_store_and_the_default_stores_refusal_names_the_ways_out() {
        let root = std::env::temp_dir().join(format!("planet-viewer-store-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("target/accept/global16384")).unwrap();
        let args = |a: &[&str]| crate::parse_args(&a.iter().map(|s| s.to_string()).collect::<Vec<_>>()).unwrap();
        // A default store on disk is what a bare run opens.
        assert_eq!(viewer_store(&args(&["editor", "--seed", "14"]), &root, None), Some(root.join("target/accept/global16384")));
        // `--seed 14 --regions F` never does: the base is computed in memory, as for `--commit`.
        assert_eq!(viewer_store(&args(&["editor", "--seed", "14", "--regions", "r.toml"]), &root, None), None);
        assert_eq!(viewer_store(&args(&["editor", "--seed", "14", "--commit", "c"]), &root, None), None);
        // A store given is still opened.
        let given = args(&["editor", "--seed", "14", "--regions", "r.toml", "--store", "s"]);
        assert_eq!(viewer_store(&given, &root, None), Some(PathBuf::from("s")));
        // `--regions` or `--world` without a store: the class-source base in memory at the 1,024 cells `--commit` reads outside its tiles; `--global-res N` sets N.
        let res = crate::worldfield::MAX_RUN_BAKE_RES;
        assert_eq!(class_base_res(&args(&["editor", "--seed", "14", "--regions", "r.toml"])), Some(res));
        assert_eq!(class_base_res(&args(&["editor", "--world", "w/world.toml"])), Some(res));
        assert_eq!(viewer_store(&args(&["editor", "--world", "w/world.toml"]), &root, None), None, "--world never opens the default store");
        assert_eq!(class_base_res(&args(&["editor", "--seed", "14", "--regions", "r.toml", "--global-res", "64"])), Some(64));
        assert_eq!(class_base_res(&args(&["editor", "--seed", "14"])), None, "a bare run keeps its store or preview bake");
        assert_eq!(
            class_base_res(&args(&["editor", "--seed", "14", "--commit", "c", "--regions", "r.toml"])),
            None,
            "a commit opens its own base"
        );
        assert_eq!(class_base_res(&args(&["editor", "--seed", "14", "--regions", "r.toml", "--store", "s"])), None);
        assert_eq!(title_world_label(None, 1024, "class source", false), "preview bake 1024 cells, class source");
        // The editor mode starts on with region boxes to edit.
        let beside = root.join("regions.toml");
        assert!(!editor_starts_on(false, false, Some(&beside)), "no file beside the world yet");
        std::fs::write(&beside, "format_version = 1\n").unwrap();
        assert!(
            editor_starts_on(false, false, Some(&beside)) && editor_starts_on(false, true, None) && editor_starts_on(true, false, None)
        );
        assert!(!editor_starts_on(false, false, None));
        let why = default_store_ways_out(&root.join("target/accept/global16384"));
        assert!(why.contains("--commit DIR") && why.contains("--global-res N") && why.contains("cargo xtask store"), "{why}");
        let _ = std::fs::remove_dir_all(&root);
    }

    // spec: VIEW-052, VIEW-069
    #[test]
    fn preview_cli_command_round_trips_through_parse_and_option_checks() {
        use planet_editor::polyline::GeoPoint;
        use planet_editor::world_explorer::{preview_cli_command, WorldDraft};
        use planet_world_def::toml_io::to_toml;
        use planet_world_def::{BodyId, WorldDefinition};

        let root = std::env::temp_dir().join(format!("planet-preview-cli-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("target/accept/global16384")).unwrap();
        let def = WorldDefinition::single_planet(6_371_000.0, 14);
        let draft = WorldDraft::from_definition(&def, BodyId::PLANET).unwrap();
        let world_file = root.join("world.toml");
        std::fs::write(&world_file, to_toml(&def).unwrap()).unwrap();
        let focus = GeoPoint::new(46.5, 10.0);

        let parse_cli = |cmd: &str| {
            let tail = cmd.strip_prefix("cargo run --release -p planet -- ").expect("cargo run prefix");
            let args: Vec<String> = tail.split_whitespace().map(str::to_string).collect();
            crate::parse_args(&args).unwrap_or_else(|e| panic!("failed to parse `{cmd}`: {e}"))
        };

        // 1. Seed-only 3D preview CLI passes check_options + check_commit_options and skips any default store.
        let seed_cmd = preview_cli_command(None, &draft, Some(focus));
        let seed_opts = parse_cli(&seed_cmd);
        crate::worldfield::check_options(&seed_opts).unwrap_or_else(|e| panic!("seed CLI refused: {e} ({seed_cmd})"));
        crate::check_commit_options(&seed_opts).unwrap();
        assert_eq!(viewer_store(&seed_opts, &root, None), None, "seed-only 3D preview must not open default store");

        // 2. --world 3D preview CLI also passes check_options + check_commit_options and skips any default store.
        let world_cmd = preview_cli_command(Some(&world_file), &draft, Some(focus));
        let world_opts = parse_cli(&world_cmd);
        crate::worldfield::check_options(&world_opts).unwrap_or_else(|e| panic!("world CLI refused: {e} ({world_cmd})"));
        crate::check_commit_options(&world_opts).unwrap();
        assert_eq!(viewer_store(&world_opts, &root, None), None);

        // 3. Non-editor / --repro / --commit uses of --global-res stay refused.
        let args = |a: &[&str]| crate::parse_args(&a.iter().map(|s| s.to_string()).collect::<Vec<_>>()).unwrap();
        assert!(crate::worldfield::check_options(&args(&["test-render", "--scene", "terrain", "--seed", "14", "--global-res", "1024"]))
            .is_err());
        assert!(crate::worldfield::check_options(&args(&["editor", "--repro", "bundle.json", "--global-res", "1024"])).is_err());
        assert!(crate::check_commit_options(&args(&["editor", "--commit", "c", "--global-res", "1024"])).is_err());

        let _ = std::fs::remove_dir_all(&root);
    }

    /// The tiles of the R3a commit's region: face 1, tiles 83..=90 by 7..=14 of 768 cells on a 98,304-cell face.
    fn r3a_like_region() -> crate::worldfield::CommitRegion {
        crate::worldfield::CommitRegion::new(98_304, 768, (83..=90).flat_map(|ti| (7..=14).map(move |tj| (1u8, ti, tj))))
    }

    // spec: VIEW-069
    #[test]
    fn the_viewer_starts_over_a_commits_region_and_the_title_says_whether_the_camera_is_inside_it() {
        let region = r3a_like_region();
        let centre = region.centre().expect("a region with tiles has a centre");
        let (lat, lon) = centre.lat_lon();
        assert!((lat.to_degrees() + 36.6).abs() < 0.5 && (lon.to_degrees() + 164.1).abs() < 0.5, "centre {lat} {lon}");
        assert!(region.contains(centre), "the centre of the tiles is over them");
        assert_eq!(region_text(&region, centre * 6_400_000.0), "inside the region", "the camera's direction counts, not its height");
        // The dive of the default site (20 N 30 E) lies far outside the region: the coarse base.
        let default_site = planet_core::Vec3::from_lat_lon(20f64.to_radians(), 30f64.to_radians());
        assert_eq!(region_text(&region, default_site * 6_400_000.0), "outside the region: coarse base");
        assert!(!crate::worldfield::CommitRegion::new(98_304, 768, []).contains(centre), "an empty commit holds nothing");
        assert_eq!(crate::worldfield::CommitRegion::new(98_304, 768, []).centre(), None);
        // The anchor: the centre of the tiles, or --site (the E1 cluster of three lakes).
        assert_eq!(commit_start_anchor(&region, None), Some(centre));
        let cluster = commit_start_anchor(&region, Some((-36.7498, -162.2827))).unwrap();
        let (clat, clon) = cluster.lat_lon();
        assert!((clat.to_degrees() + 36.7498).abs() < 1e-9 && (clon.to_degrees() + 162.2827).abs() < 1e-9);
        assert!(region.contains(cluster), "the cluster lies in the region");
        // The start pose: 25 km over the ground, 20 km behind the anchor, inside the region.
        let pose = commit_start_pose();
        assert_eq!((pose.altitude_m, pose.back_m, pose.heading_deg, pose.pitch_deg), (25_000.0, 20_000.0, 0.0, 50.0));
        let radius = 6_371_000.0;
        let cam = crate::stills::pose_camera(cluster, &pose, &|_| 100.0, radius, 0.0, 16.0 / 9.0, 1.0);
        assert!(((cam.position.0.length() - radius) - 25_100.0).abs() < 1e-3, "25 km over the ground");
        assert!((cam.position.0.normalized().angle_to(cluster) * radius - 20_000.0).abs() < 1e-3, "20 km behind the anchor");
        assert_eq!(region_text(&region, cam.position.0), "inside the region");
    }

    // spec: VIEW-013
    #[test]
    fn markers_are_given_as_lat_lon_and_an_optional_radius_numbered_from_one() {
        let ms = parse_markers(&["48.1,11.6".to_string(), " 0 , -90 , 250.5 ".to_string(), "-33,151,10".to_string()]).unwrap();
        assert_eq!(ms.iter().map(|m| m.id).collect::<Vec<_>>(), [1, 2, 3]);
        assert_eq!(ms[0].radius_m, 1_000.0);
        assert_eq!(ms[1].radius_m, 250.5);
        for m in &ms {
            assert!((m.dir.length() - 1.0).abs() < 1e-12);
        }
        // 0 N, 90 W is the -y axis; 90 N would be +z.
        assert!((ms[1].dir.y + 1.0).abs() < 1e-12 && ms[1].dir.x.abs() < 1e-12);
        assert!((parse_markers(&["90,0".to_string()]).unwrap()[0].dir.z - 1.0).abs() < 1e-12);
        assert!(parse_markers(&[]).unwrap().is_empty());
        for bad in ["", "1", "1,2,3,4", "x,2", "91,0", "0,0,0", "0,0,-5", "nan,0", "0,inf"] {
            let e = parse_markers(&[bad.to_string()]).unwrap_err();
            assert!(e.contains("--marker"), "{bad:?}: {e}");
        }
    }

    /// Whether `help` names `label` as a word of its own (not as part of a longer word or number such as `F1` inside `F12`).
    fn names_key(help: &str, label: &str) -> bool {
        let word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric());
        help.match_indices(label).any(|(i, _)| {
            let after = help[i + label.len()..].chars().next();
            let before = help[..i].chars().next_back();
            // A one-character label is a key where it stands apart: `8 raise`, `- flatten`, `Q/E`, not the 8 of `1280`.
            !(word(before) && label.chars().next().is_some_and(char::is_alphanumeric))
                && !(word(after) && label.chars().last().is_some_and(char::is_alphanumeric))
        })
    }

    // spec: VIEW-022
    #[test]
    fn the_help_text_of_the_editor_names_every_key_the_window_binds() {
        // Every key code the window can bind, with the label the help names it by; a key that binds and has no label here fails the test
        // (add it, and name it in `EDIT_KEYS_HELP`).
        let labels: &[(KeyCode, &str)] = &[
            (KeyCode::Digit1, "1"),
            (KeyCode::Digit2, "2"),
            (KeyCode::Digit3, "3"),
            (KeyCode::Digit4, "4"),
            (KeyCode::Digit5, "5"),
            (KeyCode::Digit6, "6"),
            (KeyCode::Digit7, "7"),
            (KeyCode::Digit8, "8"),
            (KeyCode::Digit9, "9"),
            (KeyCode::Digit0, "0"),
            (KeyCode::Minus, "-"),
            (KeyCode::Delete, "Delete"),
            (KeyCode::Backspace, "Backspace"),
            (KeyCode::Enter, "Enter"),
            (KeyCode::NumpadEnter, "Enter"),
            (KeyCode::F1, "F1"),
            (KeyCode::F3, "F3"),
            (KeyCode::F4, "F4"),
            (KeyCode::F6, "F6"),
            (KeyCode::F7, "F7"),
            (KeyCode::F8, "F8"),
            (KeyCode::F9, "F9"),
            (KeyCode::Escape, "Esc"),
            (KeyCode::Tab, "Tab"),
            (KeyCode::KeyP, "P"),
            (KeyCode::Space, "Space"),
            (KeyCode::KeyR, "R"),
            (KeyCode::KeyV, "V"),
            (KeyCode::KeyT, "T"),
            (KeyCode::KeyC, "C"),
            (KeyCode::KeyL, "L"),
            (KeyCode::KeyG, "G"),
            (KeyCode::KeyH, "H"),
            (KeyCode::KeyK, "K"),
            (KeyCode::KeyJ, "J"),
            (KeyCode::BracketLeft, "["),
            (KeyCode::BracketRight, "]"),
            (KeyCode::Backslash, "Backslash"),
            (KeyCode::KeyW, "WASD"),
            (KeyCode::KeyA, "WASD"),
            (KeyCode::KeyS, "WASD"),
            (KeyCode::KeyD, "WASD"),
            (KeyCode::KeyQ, "WASD/QE"),
            (KeyCode::KeyE, "WASD/QE"),
            (KeyCode::ArrowLeft, "arrows"),
            (KeyCode::ArrowRight, "arrows"),
            (KeyCode::ArrowUp, "arrows"),
            (KeyCode::ArrowDown, "arrows"),
            (KeyCode::ShiftLeft, "Shift"),
            (KeyCode::ShiftRight, "Shift"),
        ];
        // The codes the window might bind: the labelled ones and every letter, digit and function key, so a new binding cannot hide.
        let others = [
            KeyCode::KeyB,
            KeyCode::KeyF,
            KeyCode::KeyI,
            KeyCode::KeyM,
            KeyCode::KeyN,
            KeyCode::KeyO,
            KeyCode::KeyU,
            KeyCode::KeyX,
            KeyCode::KeyY,
            KeyCode::KeyZ,
            KeyCode::F5,
            KeyCode::F10,
            KeyCode::F11,
            KeyCode::F12,
            KeyCode::Equal,
            KeyCode::Slash,
            KeyCode::Insert,
            KeyCode::Home,
            KeyCode::End,
            KeyCode::PageUp,
            KeyCode::PageDown,
            KeyCode::Comma,
            KeyCode::Period,
        ];
        let bound = |code: KeyCode| {
            edit_key(code, None, false, false).is_some()
                || key_command(code).is_some()
                || set_held(&mut Held::default(), code, true)
                || code == KeyCode::Tab
        };
        for code in others {
            assert!(!bound(code), "{code:?} is bound but has no label in this test (add it, and name it in EDIT_KEYS_HELP)");
        }
        for (code, label) in labels {
            assert!(bound(*code), "{code:?} is labelled {label} but the window does not bind it");
            assert!(names_key(&EDIT_KEYS_HELP, label), "EDIT_KEYS_HELP does not name {label} ({code:?}): {}", *EDIT_KEYS_HELP);
        }
        // The chords and the mouse, which have no key code of their own.
        for word in [
            "Ctrl+Z",
            "Ctrl+Y",
            "Ctrl+Shift+Z",
            "Shift+click",
            "Ctrl+click",
            "right mouse button",
            "?",
            "radius",
            "strength",
            "inspector",
            "flatten",
        ] {
            assert!(EDIT_KEYS_HELP.contains(word), "EDIT_KEYS_HELP does not name {word}");
        }
        assert!(!names_key("the 1280 pixels", "8") && names_key("8 raise", "8") && names_key("- flatten", "-"));
    }

    // spec: VIEW-085, TEST-186
    #[test]
    fn f9s_overlay_lines_are_drawn_in_the_top_left_and_leave_the_rest_of_the_picture_alone() {
        for (w, h) in [(640u32, 360u32), (2560, 1369)] {
            let plain = planet_render::RgbaFrame { width: w, height: h, rgba: [40u8, 90, 60, 255].repeat((w * h) as usize) };
            let mut img = planet_render::RgbaFrame { width: w, height: h, rgba: plain.rgba.clone() };
            let lines =
                vec!["e3p".to_string(), "build 012345678 on spike/o3-upscale".to_string(), "60 fps | cpu 4.26 ms | gpu n/a".to_string()];
            draw_overlay_lines(&mut img, &lines);
            let scale = (h / 500).max(1);
            // Three lines: the label at twice the size, then two of the plain size, each ten glyph rows tall, from two glyph pixels in.
            let bottom = 2 * scale + 10 * 2 * scale + 2 * 10 * scale + 2 * scale;
            let right = 2 * scale + 6 * scale * 40;
            let mut changed = 0usize;
            for y in 0..h {
                for x in 0..w {
                    let i = 4 * (y * w + x) as usize;
                    if img.rgba[i..i + 4] != plain.rgba[i..i + 4] {
                        changed += 1;
                        assert!(y < bottom && x < right, "({x}, {y}) is outside the top left block ({right} x {bottom}) at {w} x {h}");
                    }
                }
            }
            assert!(changed > 200, "{changed} pixels drawn at {w} x {h}");
            // No lines draw nothing.
            let mut none = planet_render::RgbaFrame { width: w, height: h, rgba: plain.rgba.clone() };
            draw_overlay_lines(&mut none, &[]);
            assert_eq!(none.rgba, plain.rgba);
        }
    }

    // spec: VIEW-085, TEST-186
    #[test]
    fn f9_writes_the_clean_scene_and_the_scene_with_the_lines_and_the_notice_names_both() {
        let dir = std::env::temp_dir().join(format!("planet-f9-pictures-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (w, h) = (320u32, 180u32);
        let scene = planet_render::RgbaFrame { width: w, height: h, rgba: [40u8, 90, 60, 255].repeat((w * h) as usize) };
        let lines = vec!["e3p".to_string(), "build 012345678 on main".to_string()];
        let said = write_frame_pictures(&dir, 7, scene.clone(), &lines);
        assert!(said.contains("frame-7.png") && said.contains("frame-7-clean.png"), "{said}");
        let (clean, lined) = (std::fs::read(dir.join("frame-7-clean.png")).unwrap(), std::fs::read(dir.join("frame-7.png")).unwrap());
        let alone = dir.join("alone.png");
        scene.write_png(&alone).unwrap();
        assert_eq!(clean, std::fs::read(&alone).unwrap(), "the clean file is the scene as it was read back");
        assert_ne!(lined, clean, "the other file has the lines drawn in");
        // A directory where the clean file should go: nothing is written and the notice says so.
        std::fs::create_dir_all(dir.join("frame-9-clean.png")).unwrap();
        let said = write_frame_pictures(&dir, 9, scene, &lines);
        assert!(said.contains("not written") && !dir.join("frame-9.png").exists(), "{said}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // spec: VIEW-003
    #[test]
    fn every_documented_key_is_bound_and_nothing_else_is() {
        // The help text names what the table binds.
        for (code, cmd) in [
            (KeyCode::KeyP, Command::TogglePause),
            (KeyCode::Space, Command::TogglePause),
            (KeyCode::KeyR, Command::Restart),
            (KeyCode::KeyV, Command::NextView),
            (KeyCode::KeyT, Command::ToggleVsync),
            (KeyCode::KeyC, Command::ToggleCamera),
            (KeyCode::KeyL, Command::ToggleLit),
            (KeyCode::F2, Command::ToggleDebugOverlay),
            (KeyCode::F3, Command::CycleOverlay),
            (KeyCode::F4, Command::ToggleCoarseLod),
            (KeyCode::F6, Command::CycleGroundDetail),
            (KeyCode::F7, Command::ToggleScaleRefs),
            (KeyCode::F8, Command::CycleLook),
            (KeyCode::KeyH, Command::ToggleEditingLight),
            (KeyCode::KeyJ, Command::CycleShadeView),
            (KeyCode::BracketLeft, Command::SunEarlier),
            (KeyCode::BracketRight, Command::SunLater),
            (KeyCode::Backslash, Command::SunReset),
            (KeyCode::F9, Command::SaveRepro),
            (KeyCode::KeyG, Command::ToggleGlobe),
            (KeyCode::Escape, Command::Quit),
        ] {
            assert_eq!(key_command(code), Some(cmd), "{code:?}");
        }
        for code in [KeyCode::KeyW, KeyCode::KeyA, KeyCode::KeyX, KeyCode::Enter, KeyCode::F5] {
            assert_eq!(key_command(code), None, "{code:?} is not a command");
        }
        for ch in [
            "pause",
            "restart",
            "debug view",
            "vsync",
            "free camera",
            "WASD",
            "Esc",
            "lit",
            "atmosphere",
            "overlay",
            "coarse LOD",
            "ground detail",
            "globe overview",
            "shade view",
            "local solar time",
        ] {
            assert!(KEYS_HELP.to_lowercase().contains(&ch.to_lowercase()), "the help names {ch}: {}", *KEYS_HELP);
        }
    }

    // spec: VIEW-054, VIEW-080
    #[test]
    fn the_title_names_the_shade_view_and_the_moved_sun() {
        use planet_frame::look::shading::{sun_direction, ShadeView};
        let at = planet_core::Vec3::new(6_371_000.0, 0.0, 0.0);
        let sun = sun_direction(12.0, 0.0);
        let mut v = ViewerState::new(0, 3, 0, false);
        assert_eq!(lit_extras_text(&v, sun, at), "", "nothing at the start");
        v.shade_view = ShadeView::Shadow;
        v.sun_offset_h = 6.0;
        let moved = planet_frame::viewer::sun_with_offset(sun, v.sun_offset_h);
        let text = lit_extras_text(&v, moved, at);
        assert!(text.contains("shade view shadow") && text.contains("sun 18:00 local solar time"), "{text}");
        v.editing_light = true;
        assert!(!lit_extras_text(&v, moved, at).contains("sun 18:00"), "the editing light wins, the title does not claim the time");
    }

    /// The keys a person can press that the window might bind: the letters, digits, function keys, arrows and the punctuation and editing keys.
    fn candidate_codes() -> Vec<KeyCode> {
        use KeyCode::*;
        vec![
            KeyA,
            KeyB,
            KeyC,
            KeyD,
            KeyE,
            KeyF,
            KeyG,
            KeyH,
            KeyI,
            KeyJ,
            KeyK,
            KeyL,
            KeyM,
            KeyN,
            KeyO,
            KeyP,
            KeyQ,
            KeyR,
            KeyS,
            KeyT,
            KeyU,
            KeyV,
            KeyW,
            KeyX,
            KeyY,
            KeyZ,
            Digit0,
            Digit1,
            Digit2,
            Digit3,
            Digit4,
            Digit5,
            Digit6,
            Digit7,
            Digit8,
            Digit9,
            F1,
            F2,
            F3,
            F4,
            F5,
            F6,
            F7,
            F8,
            F9,
            F10,
            F11,
            F12,
            ArrowLeft,
            ArrowRight,
            ArrowUp,
            ArrowDown,
            Space,
            Tab,
            Enter,
            NumpadEnter,
            Escape,
            Backspace,
            Delete,
            Insert,
            Home,
            End,
            PageUp,
            PageDown,
            Minus,
            Equal,
            Slash,
            Backslash,
            BracketLeft,
            BracketRight,
            Comma,
            Period,
            Semicolon,
            Quote,
            Backquote,
            ShiftLeft,
            ShiftRight,
            ControlLeft,
            ControlRight,
            AltLeft,
            AltRight,
        ]
    }

    // spec: VIEW-055, VIEW-081
    #[test]
    fn a_key_the_window_handles_is_in_the_key_table_and_a_key_the_table_lists_is_handled() {
        use planet_frame::keytable::{Action, KEYS};
        let handled = |code: KeyCode| {
            key_command(code).is_some()
                || edit_key(code, None, false, false).is_some()
                || set_held(&mut Held::default(), code, true)
                || code == KeyCode::Tab
        };
        let names: Vec<String> = candidate_codes().iter().map(|c| key_name(*c)).collect();
        for code in candidate_codes() {
            let name = key_name(code);
            let listed = KEYS.iter().any(|d| d.codes.contains(&name.as_str()));
            assert_eq!(
                handled(code),
                listed,
                "{name}: handled {} but listed {listed} (add it to or take it out of the key table)",
                handled(code)
            );
        }
        // Every name the table lists is a key the window can bind (a misspelt name is caught), and the keys of a command are the ones the lookup finds.
        for d in KEYS {
            for code in d.codes {
                assert!(names.iter().any(|n| n == code), "the table lists {code}, which is no key of the candidate list: a misspelt name?");
            }
            if let Action::View(c) = d.action {
                for code in d.codes {
                    let key = candidate_codes().into_iter().find(|k| key_name(*k) == *code).unwrap();
                    assert_eq!(key_command(key), Some(c), "{code}");
                }
            }
        }
        // The chords and `?` are the editor's, taken by the character of the key: they are listed as entries without a code.
        assert_eq!(edit_key(KeyCode::KeyZ, Some("z"), true, false), Some(EditKey::Undo));
        assert_eq!(edit_key(KeyCode::KeyY, Some("y"), true, false), Some(EditKey::Redo));
        assert_eq!(edit_key(KeyCode::Slash, Some("?"), false, true), Some(EditKey::Help));
        for label in ["Ctrl+Z", "Ctrl+Y or Ctrl+Shift+Z", "F1 or ?"] {
            assert!(KEYS.iter().any(|d| d.label == label), "{label}");
        }
    }

    // spec: VIEW-004
    #[test]
    fn the_held_keys_are_wasd_qe_arrows_and_shift() {
        let mut h = Held::default();
        for code in [
            KeyCode::KeyW,
            KeyCode::KeyS,
            KeyCode::KeyA,
            KeyCode::KeyD,
            KeyCode::KeyQ,
            KeyCode::KeyE,
            KeyCode::ArrowLeft,
            KeyCode::ArrowRight,
            KeyCode::ArrowUp,
            KeyCode::ArrowDown,
            KeyCode::ShiftLeft,
        ] {
            assert!(set_held(&mut h, code, true), "{code:?}");
        }
        assert_eq!(
            h,
            Held {
                forward: true,
                back: true,
                left: true,
                right: true,
                down: true,
                up: true,
                look_left: true,
                look_right: true,
                look_up: true,
                look_down: true,
                boost: true
            }
        );
        assert!(set_held(&mut h, KeyCode::KeyW, false));
        assert!(!h.forward);
        assert!(!set_held(&mut h, KeyCode::KeyP, true), "P is a command, not a held key");
        assert!(!set_held(&mut h, KeyCode::Space, true));
    }

    // spec: VIEW-022
    #[test]
    fn the_keys_of_the_editor_mode_are_the_numbers_ctrl_z_and_y_delete_and_escape_by_the_letter_on_the_key() {
        use EditKey::*;
        let k = |code, logical: Option<&str>, ctrl, shift| edit_key(code, logical, ctrl, shift);
        assert_eq!(k(KeyCode::Digit1, None, false, false), Some(Tool(1)));
        assert_eq!(k(KeyCode::Digit4, None, false, false), Some(Tool(4)));
        assert_eq!(k(KeyCode::Delete, None, false, false), Some(Delete));
        // Backspace takes the last point of a line being drawn back and never deletes an edit; Delete does.
        assert_eq!(k(KeyCode::Backspace, None, false, false), Some(Back));
        assert_eq!(k(KeyCode::Escape, None, false, false), Some(Escape));
        // The line and region tools, finishing, and the key list (VIEW-031).
        assert_eq!(k(KeyCode::Digit5, None, false, false), Some(Tool(5)));
        assert_eq!(k(KeyCode::Digit7, None, false, false), Some(Tool(7)));
        // spec: VIEW-035
        assert_eq!(
            [KeyCode::Digit8, KeyCode::Digit9, KeyCode::Digit0, KeyCode::Minus].map(|c| k(c, None, false, false)),
            [Some(Tool(8)), Some(Tool(9)), Some(Tool(10)), Some(Tool(11))]
        );
        assert_eq!(k(KeyCode::Enter, None, false, false), Some(Finish));
        assert_eq!(k(KeyCode::NumpadEnter, None, false, false), Some(Finish));
        assert_eq!(k(KeyCode::F1, None, false, false), Some(Help));
        assert_eq!(k(KeyCode::Slash, Some("?"), false, true), Some(Help), "the key that types a question mark, on any layout");
        // QWERTY: the physical Z key is labelled z.
        assert_eq!(k(KeyCode::KeyZ, Some("z"), true, false), Some(Undo));
        assert_eq!(k(KeyCode::KeyZ, Some("Z"), true, true), Some(Redo));
        assert_eq!(k(KeyCode::KeyY, Some("y"), true, false), Some(Redo));
        // QWERTZ: the key labelled Z is the physical KeyY, and the key labelled Y is KeyZ.
        assert_eq!(k(KeyCode::KeyY, Some("z"), true, false), Some(Undo), "Ctrl+Z undoes on a German keyboard");
        assert_eq!(k(KeyCode::KeyZ, Some("y"), true, false), Some(Redo), "Ctrl+Y redoes on a German keyboard");
        // Without a character the QWERTY keys stand in; without Ctrl neither letter is a command.
        assert_eq!(k(KeyCode::KeyZ, None, true, false), Some(Undo));
        assert_eq!(k(KeyCode::KeyY, None, true, false), Some(Redo));
        assert_eq!(k(KeyCode::KeyZ, Some("z"), false, false), None);
        assert_eq!(k(KeyCode::KeyY, Some("y"), false, true), None);
        // The fly keys are not the editor's: W, S and the rest stay the camera's.
        for code in [
            KeyCode::KeyW,
            KeyCode::KeyA,
            KeyCode::KeyS,
            KeyCode::KeyD,
            KeyCode::KeyQ,
            KeyCode::KeyE,
            KeyCode::Space,
            KeyCode::KeyG,
            KeyCode::KeyC,
        ] {
            assert_eq!(k(code, None, false, false), None, "{code:?}");
        }
    }

    // spec: VIEW-022
    #[test]
    fn the_mouse_in_the_editor_mode_presses_in_the_world_releases_anywhere_and_looks_with_the_right_button() {
        use EditMouse::*;
        use ElementState::{Pressed, Released};
        let a = edit_mouse_action;
        // The left button: a press in the world edits, one over a panel or while the pointer is captured does nothing, any release releases.
        assert_eq!(a(MouseButton::Left, Pressed, true, false, false), Some(Press));
        assert_eq!(a(MouseButton::Left, Pressed, false, false, false), None, "over a panel");
        assert_eq!(a(MouseButton::Left, Pressed, true, true, false), None, "the pointer is captured: the cursor is stale");
        for (world, captured, holding) in [(true, false, true), (false, false, true), (true, true, false), (false, true, false)] {
            assert_eq!(a(MouseButton::Left, Released, world, captured, holding), Some(Release), "released wherever it lands");
        }
        // The right button: held, it looks around; it waits while the left button holds an edit; its release always ends the look.
        assert_eq!(a(MouseButton::Right, Pressed, true, false, false), Some(StartLook));
        assert_eq!(a(MouseButton::Right, Pressed, true, false, true), None, "a handle is held");
        assert_eq!(a(MouseButton::Right, Pressed, false, false, false), None, "over a panel");
        for holding in [false, true] {
            assert_eq!(a(MouseButton::Right, Released, false, true, holding), Some(EndLook));
        }
        // Other buttons are not the editor's.
        assert_eq!(a(MouseButton::Middle, Pressed, true, false, false), None);
        assert_eq!(a(MouseButton::Back, Released, true, false, false), None);
    }

    // spec: VIEW-022
    #[test]
    fn the_editor_mode_leaves_the_camera_and_the_overview_alone() {
        assert!(
            editor_mode_blocks(Command::ToggleCamera) && !editor_mode_blocks(Command::ToggleGlobe),
            "C is the editor mode's, G shows the overview"
        );
        for cmd in [
            Command::TogglePause,
            Command::Restart,
            Command::NextView,
            Command::ToggleLit,
            Command::ToggleVsync,
            Command::CycleOverlay,
            Command::ToggleCoarseLod,
            Command::CycleGroundDetail,
            Command::CycleLook,
            Command::ToggleScaleRefs,
            Command::ToggleDebugOverlay,
            Command::ToggleEditingLight,
            Command::CycleShadeView,
            Command::SunEarlier,
            Command::SunLater,
            Command::SunReset,
            Command::SaveRepro,
        ] {
            assert!(!editor_mode_blocks(cmd), "{cmd:?}");
        }
        // The keys that reach them: C and G map to those commands, and Esc to quit (which the editor's Esc takes first).
        assert_eq!(key_command(KeyCode::KeyC), Some(Command::ToggleCamera));
        assert_eq!(key_command(KeyCode::KeyG), Some(Command::ToggleGlobe));
        // spec: VIEW-034
        // A key goes to the camera when no text field has the focus, and always while the pointer is captured for looking around.
        assert_eq!(
            [(true, false), (true, true), (false, true), (false, false)].map(|(world, captured)| key_goes_to_world(world, captured)),
            [true, true, true, false]
        );
        assert_eq!(edit_key(KeyCode::Escape, None, false, false), Some(EditKey::Escape));
    }

    // spec: VIEW-039
    #[test]
    fn a_press_winit_makes_up_on_a_focus_gain_is_no_key_press_but_a_release_always_counts() {
        assert!(key_press_counts(true, false), "the user's press");
        assert!(!key_press_counts(true, true), "Alt+Tab back in: Tab is still down, winit repeats its press");
        assert!(key_press_counts(false, true) && key_press_counts(false, false), "a release lets go of the key either way");
    }

    // spec: VIEW-022
    #[test]
    fn turning_the_mode_on_ends_the_overview_once_and_takes_the_free_camera_and_g_shows_the_overview_again() {
        // (end_overview, edit_on, globe, free) -> (end the overview, take the free camera)
        assert_eq!(mode_camera_steps(true, true, true, false), (true, true), "Tab with the overview up: it ends and the free camera comes");
        assert_eq!(mode_camera_steps(true, true, true, true), (true, false), "already free: only the overview ends");
        assert_eq!(mode_camera_steps(true, true, false, false), (false, true), "no overview to end");
        // Later frames: no request any more. The overview shown with G stays and the camera is its own.
        assert_eq!(mode_camera_steps(false, true, true, false), (false, false), "G in the mode: the overview stays");
        assert_eq!(mode_camera_steps(false, true, true, true), (false, false));
        assert_eq!(mode_camera_steps(false, true, false, false), (false, true), "the overview gone: the free camera again");
        assert_eq!(mode_camera_steps(false, true, false, true), (false, false));
        // The mode off leaves the camera alone.
        for globe in [false, true] {
            for free in [false, true] {
                assert_eq!(mode_camera_steps(false, false, globe, free), (false, false));
            }
        }
    }
}

#[cfg(test)]
mod site_tests {
    use super::*;
    use planet_world_def::WorldDefinition;

    const R: f64 = 6_371_000.0;

    fn world(seed: u64, site: Option<(f64, f64)>) -> WorldTerrain {
        let mut def = WorldDefinition::single_planet(R, seed);
        if let Some((lat, lon)) = site {
            def.set_site(lat, lon);
        }
        WorldTerrain::open(def, 256).expect("the world opens").bounding_water()
    }

    // spec: GEN-108
    #[test]
    fn the_option_wins_then_the_worlds_site_then_a_land_default_found_by_the_shore_walk() {
        let w = world(5, Some((10.0946, -26.2573)));
        let field = w.field().unwrap();
        assert_eq!(descent_site(Some((1.0, 2.0)), &w, field.as_ref(), R), (1.0, 2.0), "--site wins over the world's site");
        assert_eq!(descent_site(None, &w, field.as_ref(), R), (10.0946, -26.2573), "the world's site wins over the default");
        // No site anywhere: land in every seed tried (the default itself where it is land, else the first land of the walk), the same on a second call.
        let (mut moved, mut kept) = (0, 0);
        for seed in 1..=6 {
            let w = world(seed, None);
            let field = w.field().unwrap();
            let site = descent_site(None, &w, field.as_ref(), R);
            assert_eq!(site, descent_site(None, &w, field.as_ref(), R), "seed {seed}: deterministic");
            let d = planet_core::Vec3::from_lat_lon(site.0.to_radians(), site.1.to_radians());
            if site == (SITE_LAT_DEG, SITE_LON_DEG) {
                kept += 1;
            } else {
                moved += 1;
                assert!(field.height(d) > 0.0, "seed {seed}: the snapped site {site:?} is land ({} m)", field.height(d));
            }
        }
        eprintln!("default site: {kept} seeds kept 20,30 and {moved} moved to a shore");
        assert_eq!(kept + moved, 6);
        assert!(moved >= 1, "at least one seed has sea at 20 N 30 E, so the snap is exercised");
    }
}

#[cfg(test)]
mod resize_tests {
    use super::*;

    // spec: VIEW-006
    #[test]
    fn a_window_size_that_has_held_becomes_the_target_size_and_one_that_has_not_waits() {
        let now = 10_000;
        assert_eq!(resize_due((1280, 720), None, now), None, "nothing pending");
        assert_eq!(resize_due((1280, 720), Some(((1920, 1080), now - 10)), now), None, "still being dragged");
        assert_eq!(resize_due((1280, 720), Some(((1920, 1080), now - RESIZE_SETTLE_MS)), now), Some((1920, 1080)), "it has held");
        assert_eq!(resize_due((1280, 720), Some(((1280, 720), now - 5_000)), now), None, "back to the current size: nothing to do");
        assert_eq!(resize_due((1280, 720), Some(((1920, 1080), now + 5)), now), None, "a clock that stepped back waits");
    }

    // spec: VIEW-006
    #[test]
    fn the_projection_aspect_is_the_targets() {
        assert!((aspect_of((1920, 1080)) - 16.0 / 9.0).abs() < 1e-12);
        assert!((aspect_of((800, 800)) - 1.0).abs() < 1e-12);
        assert_eq!(aspect_of((640, 0)), 640.0, "a zero height is read as one pixel, never a division by zero");
    }

    // spec: VIEW-006
    #[test]
    fn a_drag_of_sizes_waits_for_the_last_and_a_minimised_window_changes_nothing() {
        let mut pending = None;
        for (i, (w, h)) in [(900, 600), (950, 620), (1000, 640)].into_iter().enumerate() {
            pending = on_resized(pending, w, h, 1_000 + 10 * i as u64);
        }
        assert_eq!(pending, Some(((1000, 640), 1_020)), "the last size of the drag, at its time");
        assert_eq!(resize_due((1280, 720), pending, 1_030), None, "10 ms after the last size: still dragging");
        assert_eq!(resize_due((1280, 720), pending, 1_020 + RESIZE_SETTLE_MS), Some((1000, 640)));
        assert_eq!(on_resized(pending, 0, 0, 5_000), pending, "a minimised window keeps what was pending");
        assert_eq!(on_resized(None, 0, 480, 5_000), None);
    }

    // spec: VIEW-006
    #[test]
    fn the_plan_parameters_of_a_grown_window_are_those_of_a_window_opened_at_that_size() {
        let base = LodParams { cells: 16, viewport_h_px: 720.0, tau_px: 2.5, max_level: 26, ..LodParams::earth_1080p() };
        let raised = LodParams { max_height_m: base.max_height_m + 500.0, ..base.clone() };
        let tall = resized_lod(&base, &raised, 1080);
        assert_eq!((tall.viewport_h_px, tall.tau_px, tall.max_height_m), (1080.0, 3.75, raised.max_height_m));
        // A second resize starts from the start's parameters again: no rounding gathers, and the way back is exact.
        assert_eq!(resized_lod(&base, &tall, 720), raised);
        assert!(
            resized_lod(&base, &raised, 20).validate().is_ok(),
            "a window 20 px high keeps the start's ratio, so its parameters stay valid"
        );
    }
}
