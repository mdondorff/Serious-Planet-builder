//! The editor mode of the window (VIEW-022): the session over the item store, the pointer and the keys turned into session calls, the
//! panels' data each frame, and the camera flight to an edit. The window (`window.rs`) is glue around this: it hands over the camera, the
//! cursor and the events, and draws what comes back. Nothing here names a window or a GPU type, so the flows are tested without either.

use crate::panels::{BookmarkRow, Event, MaterialsView, PanelData, PanelState, ReproRow, SitesView, WorldView};
use crate::regionedit::{Placing, RegionEditor, RegionLine, RegionsView, WorldArgs};
use crate::worldpreview::{
    PreviewRequest, WorldPreviewWorker, DEFAULT_PREVIEW_HEIGHT, DEFAULT_PREVIEW_WIDTH, REGION_ZOOM_PREVIEW_HEIGHT,
    REGION_ZOOM_PREVIEW_WIDTH,
};
use planet_core::{PlanetFixed, TileId, Vec3};
use planet_editor::bookmarks::{parse_jump_target, Bookmark, BookmarkShelf, CameraReadout, MIN_ALTITUDE_M};
use planet_editor::commands::{Affected, Editor};
use planet_editor::curve_studio::{earth_relief_table, material_axis_spec, sample_relief_table, MaterialCurveStudio, ReliefCurveStudio};
use planet_editor::ids::IdMaker;
use planet_editor::interaction::{Interaction, PointerView, Pressed};
use planet_editor::layout::{Layout, Tab};
use planet_editor::lists::{LayerGroup, Row};
use planet_editor::material_look::MaterialLookEditor;
use planet_editor::material_probe::MaterialProbe;
use planet_editor::material_studio::{add_material, clone_material, delete_material, MaterialHistory, MaterialSnapshot};
use planet_editor::overlay::{self, BrushOverlay, DraftOverlay, OverlayItem};
use planet_editor::params::{kind_title, Inspector, STAMP_KINDS};
use planet_editor::polyline::GeoPoint;
use planet_editor::preview_overlay::{self, PreviewData, PreviewOverlay, PreviewState};
use planet_editor::relevance::ViewState;
use planet_editor::repro_shelf::ReproShelf;
use planet_editor::ruler::{self, CursorReadout, RulerOverlay, RulerState, TransectProfile};
use planet_editor::session::{Session, SessionError, Tool, LINE_KINDS};
use planet_editor::shape::{self, Handle};
use planet_editor::world_explorer::{MapViewport, WorldDraft, WorldExplorer, WorldMapPreview};
use planet_editor::world_inspector::{RegionBakeState, RegionBoxInput, RegionCommandContext, RegionStatusSummary, WorldDefSummary};
use planet_frame::freecam::FreePose;
use planet_frame::globe::{faces_camera, project, Marker, Viewport};
use planet_frame::pick::{cursor_ray, pick_surface, PickLimits, SurfaceHit};
use planet_frame::preview::{brush_chain, preview_delta_on, PreviewStamp};
use planet_frame::Camera;
use planet_generators::height::HeightField;
use planet_world_def::footprint::{Cap, FootprintItem};
use planet_world_def::item::Item;
use planet_world_def::item_store::{ItemStore, LooseFileStore, MemoryStore, StoreError};
use planet_world_def::stamp::BrushKind;
use planet_world_def::{BodyId, ItemId, WorldDefinition};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The first id of the markers the edits have on the globe overview; the markers of `--marker` are numbered from 1 and the smoke run's
/// own is 1000.
pub const EDIT_MARKER_BASE: u64 = 1_000_000;

/// The stage version new edits are authored against (the stamp stage of the generators takes it from the item).
pub const EDIT_STAGE_VERSION: u32 = planet_generators::stamp::STAMP_STAGE_VERSION;

/// The refresh settle window of the editor in milliseconds (STRM-031, ADR 0072): a tile that edits keep re-keying is refreshed once, after the
/// edits have been quiet for this long.
pub const REFRESH_SETTLE_MS: u64 = 25;

/// Where the items go: memory (lost with the window) or one file each in a directory.
pub enum EditStore {
    Memory(MemoryStore),
    Files(LooseFileStore),
}

impl ItemStore for EditStore {
    fn put(&mut self, item: &Item) -> Result<(), StoreError> {
        match self {
            EditStore::Memory(s) => s.put(item),
            EditStore::Files(s) => s.put(item),
        }
    }

    fn delete(&mut self, body: BodyId, id: ItemId) -> Result<bool, StoreError> {
        match self {
            EditStore::Memory(s) => s.delete(body, id),
            EditStore::Files(s) => s.delete(body, id),
        }
    }

    fn get(&self, body: BodyId, id: ItemId) -> Result<Option<Item>, StoreError> {
        match self {
            EditStore::Memory(s) => s.get(body, id),
            EditStore::Files(s) => s.get(body, id),
        }
    }

    fn load_all(&self, body: BodyId) -> Result<Vec<Item>, StoreError> {
        match self {
            EditStore::Memory(s) => s.load_all(body),
            EditStore::Files(s) => s.load_all(body),
        }
    }
}

/// What the editor mode did in the run (the smoke summary reports it).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EditStats {
    pub frames: u64,
    pub placed: u64,
    pub selected: u64,
    pub dragged: u64,
    pub typed: u64,
    pub deleted: u64,
    pub undone: u64,
    pub redone: u64,
    pub flights: u64,
    pub refused: u64,
    /// The most edits the camera showed in one frame.
    pub shown_max: usize,
    /// The resident tiles the footprint find sent to refresh, summed over the commands (the terrain follows once the definition is live).
    pub refresh_tiles: u64,
    /// The times the definition was handed to the generator.
    pub published: u64,
    /// The previews set with at least one stamp (VIEW-023).
    pub previews: u64,
    /// The previews that ended because the exact tiles were in (VIEW-023).
    pub previews_ended: u64,
    /// The most nodes a frame drew previewed.
    pub previewed_max: usize,
}

/// A key the editor mode takes (the key table's, VIEW-055).
pub use planet_frame::keytable::EditKey;

/// The modifier keys held at a press: Shift adds a point on the outline of the selected line or region, Ctrl removes the point whose
/// handle is under the cursor.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mods {
    pub shift: bool,
    pub ctrl: bool,
}

/// The lists the panels show this frame.
#[derive(Default)]
struct Lists {
    near: Vec<Row>,
    found: Vec<Row>,
    groups: Vec<LayerGroup>,
    chain: Vec<Row>,
    problems: Vec<planet_editor::problems::Problem>,
    hidden: Vec<ItemId>,
    inspector: Option<Inspector>,
}

/// The cursor in render pixels and whether it is over a panel.
#[derive(Clone, Copy, Debug)]
pub struct Pointer {
    pub cursor: [f64; 2],
    pub over_ui: bool,
}

/// The most ground heights kept for the outlines before the cache starts over.
const GROUND_CACHE_MAX: usize = 1 << 16;
/// Frames between two reads of the region boxes' commits (VIEW-077): about two seconds at 60 frames a second.
const REGION_REFRESH_FRAMES: u64 = 120;

/// The editor mode.
pub struct EditRuntime {
    pub session: Session<EditStore>,
    pub interaction: Interaction,
    pub panels: PanelState,
    pub layout: Layout,
    /// The mode is on: the panels and the outlines show and the pointer edits.
    pub on: bool,
    pub stats: EditStats,
    saved: String,
    radius_m: f64,
    shown: Vec<ItemId>,
    /// The ground height under the outlines, by direction, for the field's item revision it was read at (a height of a field with thousands of items
    /// costs a millisecond, and the outlines of an unchanged world are asked for every frame, VIEW-051).
    ground: std::cell::RefCell<(u64, std::collections::HashMap<[u64; 3], f64>)>,
    overlay: Vec<OverlayItem>,
    /// The level-1 preview of the edit being made (VIEW-067): the accepted one and the tickets of a drag, and what the frame draws of it.
    preview: PreviewState,
    preview_overlay: Option<PreviewOverlay>,
    /// The producer of the previews and the footprint hash of the last edit it was asked for (`--preview-l1`, VIEW-068); none without the flag.
    preview_worker: Option<crate::previewjob::PreviewWorker>,
    preview_asked: Option<u64>,
    /// The line or region being drawn, on the screen.
    draft: DraftOverlay,
    /// The brush tool on the screen: the stroke being painted and the ring under the cursor.
    brush: BrushOverlay,
    handles: Vec<(Handle, [f64; 2])>,
    /// The smoke script: the camera of the last step, how many steps in a row it has not moved, and the frame the script started at (it
    /// starts once the camera has rested, never before `SMOKE_FIRST_FRAME`: the flight and the globe flight run on the wall clock).
    smoke_last: Option<Vec3>,
    smoke_rest: u32,
    smoke_start: Option<u64>,
    smoke_done: bool,
    lists: Lists,
    /// The rows of the Keys tab, set by the window each frame (VIEW-057).
    keys: Vec<planet_frame::keytable::KeyRow>,
    camera_position: Vec3,
    /// An edit the camera is to fly to (set by a double click or Fly to; the window takes it).
    fly: Option<ItemId>,
    /// The places the commands of this frame changed, for the footprint find of the tiles (`take_affected`).
    affected: Vec<Affected>,
    /// The revision of the editor's definition the generator was last given (zero: the one the window opened with).
    published: u64,
    /// The preview of the edit in flight (VIEW-023).
    feed: PreviewFeed,
    /// The next refresh is every resident tile (the definition changed with no command: items loaded at the start).
    refresh_all: bool,
    /// The transient preview of a brush stroke was given to the loop and has not been cleared since.
    transient_shown: bool,
    /// The edits the last [`globe_markers`](EditRuntime::globe_markers) made markers of, by marker number minus [`EDIT_MARKER_BASE`].
    marker_ids: Vec<ItemId>,
    /// The tiles the last plan holds back (ADR 0074, `TileState::Capped`), given by the window before each update: the edits over them are
    /// listed as problems (VIEW-047).
    capped_tiles: Vec<TileId>,
    /// The no-degradation gate is on (TEST-061): the smoke script places the large hill and keeps it, and the update finds which held-back tiles an edit reaches.
    gate: bool,
    capped_under_edit: Vec<TileId>,
    /// The hover pick on a thread of its own (VIEW-059); none in the tests that pick on the spot.
    hover: Option<crate::hoverpick::HoverPicker>,
    /// Saved camera bookmarks, stored outside `WorldDefinition` (VIEW-073, VIEW-075).
    bookmarks: BookmarkShelf,
    bookmarks_file: Option<PathBuf>,
    /// Scanned F9 repro bundles in `PLANET_REPRO_DIR` (VIEW-074, VIEW-075).
    repros: ReproShelf,
    repros_dir: Option<PathBuf>,
    sites_view: SitesView,
    camera_pose: Option<FreePose>,
    camera_altitude_m: Option<f64>,
    last_altitude_m: f64,
    pending_jump: Option<PendingJump>,
    capture_repro: bool,
    /// Off-thread or on-spot live cursor terrain readout (VIEW-076).
    cursor_readout: Option<CursorReadout>,
    /// The region boxes of the regions file (VIEW-077), their lines this frame, the panel's view, and the last open command asked for.
    regions: RegionEditor,
    region_lines: Vec<RegionLine>,
    regions_view: RegionsView,
    region_open: Option<String>,
    /// Interactive two-point surface ruler state (VIEW-076).
    ruler: RulerState,
    /// Cached transect profile keyed by `(item_revision, start, end)`.
    ruler_profile: Option<(u64, GeoPoint, GeoPoint, TransectProfile)>,
    /// Live rubber-band preview profile while point A is anchored.
    ruler_rubber_profile: Option<TransectProfile>,
    /// Projected 3D ruler overlay drawn over the viewport.
    ruler_overlay: RulerOverlay,
    /// Latest off-thread live cursor surface-material probe (GEN-221).
    cursor_material: Option<MaterialProbe>,
    /// Interactive `.look.toml` surface-material look editor (LOOK-015, LOOK-016).
    material_look: MaterialLookEditor,
    /// Texture set names available from the bound ground pack.
    material_sets: Vec<String>,
    /// Last save or validation notice shown in the Materials tab.
    material_status: String,
    /// Cached Materials tab view data.
    materials_view: MaterialsView,
    /// Pending live `SurfaceMaterialLook` update for the viewer's next lit frame (zero terrain re-bake).
    look_changed: bool,
    /// Pending self-save signal so `LookWatcher::note_saved()` suppresses a redundant self-reload.
    look_saved: bool,
    /// Optional `--world` file path associated with this session (for live reload and atomic saves).
    world_path: Option<PathBuf>,
    /// Interactive `WDEF-021` surface-material trapezoid curve studio state.
    material_curves: MaterialCurveStudio,
    /// Bounded unified Undo / Redo snapshot history over `(SurfaceMaterialTable, LookFile)` (`world-authoring` O2).
    material_history: MaterialHistory,
    /// Interactive `WDEF-023` relief recipe trapezoid curve studio state (`None` if world has no `[relief.0]` and sample not loaded).
    relief_curves: Option<ReliefCurveStudio>,
    /// True when `relief_curves` currently holds the unloaded sample `[relief.0]` table.
    relief_is_sample: bool,
    /// Last Curve Studio validation error, live-apply, or save notice.
    curve_status: String,
    /// Pending live `SurfaceMaterialTable` hot-swap for `window.rs` (zero terrain re-bake).
    live_surface_material_changed: Option<planet_world_def::surface_material::SurfaceMaterialTable>,
    /// Pending live `ReliefTable` swap for `window.rs` (incremental visible-tile reload, zero erosion re-bake).
    live_relief_changed: Option<planet_world_def::relief::ReliefTable>,
    /// Pending self-save signal so `WorldWatcher::note_saved()` suppresses a redundant self-reload.
    world_saved: bool,
    /// Interactive World Generator & Seed Explorer draft state (`Tab::World`, never mutates live `WorldDefinition`).
    world_explorer: WorldExplorer,
    /// Lazily spawned off-thread equirectangular world preview worker (`CON-22`).
    world_preview_worker: WorldPreviewWorker,
    /// Latest finished global preview grid.
    world_preview: Option<WorldMapPreview>,
    /// Monotonic ticket of the latest preview request.
    world_preview_ticket: u64,
    /// Monotonic ticket of the latest finished preview stored in `world_preview` (invalidates UI texture on material Refresh).
    world_preview_rendered_ticket: u64,
    /// Draft for which the latest preview request was dispatched.
    world_preview_requested_draft: Option<WorldDraft>,
    /// Active geographic viewport for the 2D map preview in `Tab::World` (`world-authoring` O6).
    world_viewport: MapViewport,
    /// Viewport for which the latest preview request was dispatched.
    world_preview_requested_viewport: Option<MapViewport>,
    /// Cached canonical TOML of the current `world_explorer` draft (refreshed on draft changes only).
    world_toml: String,
    /// Last World Explorer validation error, jump, or save notice.
    world_status: String,
    /// Cached World tab view data.
    world_view: WorldView,
}

#[derive(Clone, Copy, Debug)]
enum PendingJump {
    Pose(FreePose),
    Geo { lat_deg: f64, lon_deg: f64, altitude_m: f64, yaw_deg: f64, pitch_deg: f64 },
}

/// The footprint items of the whole body, layer by layer in stack order (the order the stamp stages are stacked in, ADR 0007): what the
/// preview compares. Only stamps that differ count, so the whole body gives the same list as a neighbourhood of the edit.
fn body_items(def: &WorldDefinition) -> Vec<FootprintItem> {
    let all = Cap { centre: Vec3::new(1.0, 0.0, 0.0), angle: core::f64::consts::PI };
    def.stamp_layers(BodyId::PLANET)
        .iter()
        .flat_map(|layer| def.footprint_items_cap(BodyId::PLANET, layer, all).unwrap_or_default())
        .collect()
}

/// What the preview of an edit in flight needs (VIEW-023): the definition the generator was last given, and while an edit is in flight the
/// items of the oldest definition any resident tile was built from and the current items.
struct PreviewFeed {
    handed_over: Arc<WorldDefinition>,
    oldest: Option<Vec<FootprintItem>>,
    current: Vec<FootprintItem>,
}

impl PreviewFeed {
    fn new(handed_over: Arc<WorldDefinition>) -> PreviewFeed {
        PreviewFeed { handed_over, oldest: None, current: Vec::new() }
    }
}

/// The frame is exact with nothing substituted and the loop has nothing in flight: no unfinished tile job, no busy plan worker, no pending
/// upload (every refreshed tile is in; the end of the preview of VIEW-023 and of the edit-latency scene).
pub fn exact_and_idle(managed: &planet_frame::managed::ManagedLoop, frame: &planet_frame::managed::ManagedFrame) -> bool {
    frame.pipeline.draw.kind == planet_frame::pipeline::DrawKind::Exact
        && frame.pipeline.draw.substituted == 0
        && managed.manager().streamer().unfinished_jobs() == 0
        && managed.manager().streamer().held_refreshes() == 0
        && !managed.pipeline().worker().busy()
        && managed.pending().is_empty()
}

/// Whether the key of `tile` reads its region summary in `def` (WDEF-008): a root always does; any other tile when an item of a stamp layer
/// touches it with the stage's halo (a tile with an empty footprint keeps the base's key, `StampStage::passes_through`). The predicate of
/// `planet_editor::feed::edited_tiles_reading`.
pub fn reads_summary(def: &WorldDefinition, body: BodyId, tile: TileId) -> bool {
    tile.level() == 0
        || def
            .stamp_layers(body)
            .iter()
            .any(|l| def.footprint_items(body, l, tile, planet_generators::stamp::STAGE_HALO).is_ok_and(|v| !v.is_empty()))
}

fn open_store(dir: Option<&Path>) -> (EditStore, String) {
    match dir {
        Some(d) => (EditStore::Files(LooseFileStore::new(d)), format!("saved in {}", d.display())),
        None => (EditStore::Memory(MemoryStore::new()), "not saved (start with --items DIR)".to_string()),
    }
}

impl EditRuntime {
    /// The editor mode over a copy of the world's definition. With a directory the items in it are loaded and every command writes its file.
    pub fn new(def: WorldDefinition, radius_m: f64, items: Option<&PathBuf>, layout: Layout) -> Result<EditRuntime, String> {
        EditRuntime::with_ids(def, radius_m, items, layout, IdMaker::system())
    }

    /// [`new`](EditRuntime::new) with the clock and entropy of the ids given (tests).
    pub fn with_ids(
        def: WorldDefinition,
        radius_m: f64,
        items: Option<&PathBuf>,
        layout: Layout,
        ids: IdMaker,
    ) -> Result<EditRuntime, String> {
        let (store, saved) = open_store(items.map(PathBuf::as_path));
        let mut editor = Editor::new(def, store, ids, planet_generators::GENERATOR_VERSION, EDIT_STAGE_VERSION);
        // What the generator has is the definition as it was given, before the items of the directory are loaded into the editor's copy.
        let published = editor.revision();
        let feed = PreviewFeed::new(Arc::new(editor.definition().clone()));
        let report = editor.load_report(BodyId::PLANET).map_err(|e| format!("loading the items: {e}"))?;
        let loaded = report.loaded;
        let mut session = Session::new(editor, BodyId::PLANET, radius_m);
        session.set_status(match (loaded, report.restaged.len()) {
            (0, _) => String::new(),
            (n, 0) => format!("{n} edits loaded"),
            (n, k) => format!("{n} edits loaded, {k} re-keyed under the current stage version"),
        });
        let material_table = session.editor().definition().surface_material(BodyId::PLANET).into_owned();
        let material_curves = MaterialCurveStudio::new(material_table.clone());
        let relief_curves = session.editor().definition().relief(BodyId::PLANET).cloned().map(ReliefCurveStudio::new);
        let material_look =
            MaterialLookEditor::new(BodyId::PLANET, material_table, planet_frame::look::file::LookFile::empty(), Vec::new(), None);
        let world_explorer = WorldExplorer::from_definition(session.editor().definition(), BodyId::PLANET, None)?;
        let world_toml = world_explorer.to_toml().unwrap_or_default();
        let mut rt = EditRuntime {
            interaction: Interaction::new(layout.handle_hit_px),
            panels: PanelState::new(&layout),
            session,
            layout,
            on: false,
            stats: EditStats::default(),
            saved,
            radius_m,
            shown: Vec::new(),
            ground: std::cell::RefCell::new((0, std::collections::HashMap::new())),
            overlay: Vec::new(),
            preview: PreviewState::default(),
            preview_overlay: None,
            preview_worker: None,
            preview_asked: None,
            draft: DraftOverlay::default(),
            brush: BrushOverlay::default(),
            transient_shown: false,
            handles: Vec::new(),
            smoke_last: None,
            smoke_rest: 0,
            smoke_start: None,
            smoke_done: false,
            lists: Lists::default(),
            keys: Vec::new(),
            camera_position: Vec3::new(radius_m, 0.0, 0.0),
            fly: None,
            affected: Vec::new(),
            published,
            feed,
            refresh_all: false,
            marker_ids: Vec::new(),
            capped_tiles: Vec::new(),
            gate: false,
            hover: None,
            capped_under_edit: Vec::new(),
            bookmarks: BookmarkShelf::new(),
            bookmarks_file: None,
            repros: ReproShelf::default(),
            repros_dir: None,
            sites_view: SitesView::default(),
            camera_pose: None,
            camera_altitude_m: None,
            last_altitude_m: MIN_ALTITUDE_M,
            pending_jump: None,
            capture_repro: false,
            cursor_readout: None,
            regions: RegionEditor::open(None, WorldArgs::default())?,
            region_lines: Vec::new(),
            regions_view: RegionsView::default(),
            region_open: None,
            ruler: RulerState::Idle,
            ruler_profile: None,
            ruler_rubber_profile: None,
            ruler_overlay: RulerOverlay::default(),
            cursor_material: None,
            material_look,
            material_sets: Vec::new(),
            material_status: String::new(),
            materials_view: MaterialsView::default(),
            look_changed: false,
            look_saved: false,
            world_path: None,
            material_curves,
            material_history: MaterialHistory::default(),
            relief_curves,
            relief_is_sample: false,
            curve_status: String::new(),
            live_surface_material_changed: None,
            live_relief_changed: None,
            world_saved: false,
            world_explorer,
            world_preview_worker: WorldPreviewWorker::new(),
            world_preview: None,
            world_preview_ticket: 0,
            world_preview_rendered_ticket: 0,
            world_preview_requested_draft: None,
            world_viewport: MapViewport::GLOBAL,
            world_preview_requested_viewport: None,
            world_toml,
            world_status: String::new(),
            world_view: WorldView::default(),
        };
        rt.rebuild_sites_view();
        rt.rebuild_materials_view();
        rt.rebuild_world_view();
        Ok(rt)
    }

    fn bookmarks_where_label(file: Option<&Path>) -> String {
        match file {
            Some(p) => format!("saved in {}", p.display()),
            None => "in memory (start with --bookmarks FILE or --items DIR)".to_string(),
        }
    }

    fn rebuild_sites_view(&mut self) {
        let readout = self.camera_pose.map(|p| CameraReadout::from_pose(&p, self.last_altitude_m));
        let bookmarks = self
            .bookmarks
            .list()
            .iter()
            .map(|b| BookmarkRow {
                id: b.id,
                name: b.name.clone(),
                summary: b.summary(),
                site_arg: b.site_arg(),
                distance_m: b.distance_m(self.camera_position, self.radius_m),
            })
            .collect();
        let def = self.session.editor().definition();
        let world_seed = match def.get(WorldDefinition::SEED_PATH) {
            Some(planet_world_def::NodeValue::U64(s)) => s,
            _ => 0,
        };
        let world_hash = def.hash();
        let repros = self
            .repros
            .entries
            .iter()
            .enumerate()
            .map(|(index, entry)| ReproRow {
                index,
                stem: entry.stem.clone(),
                summary: entry.summary(),
                compatibility: entry.compatibility(world_seed, world_hash),
                has_path: entry.path_file.is_some(),
                path_samples: entry.path_samples,
                has_png: entry.png_path.is_some(),
                replay_cmd: entry.replay_command(),
            })
            .collect();
        self.sites_view = SitesView {
            readout,
            bookmarks,
            bookmarks_where: Self::bookmarks_where_label(self.bookmarks_file.as_deref()),
            repros,
            repros_dir: self.repros_dir.as_ref().map(|p| p.display().to_string()).unwrap_or_default(),
            broken_repros: self.repros.broken.len(),
        };
    }

    fn save_bookmarks(&mut self) -> bool {
        if let Some(path) = &self.bookmarks_file {
            if let Err(why) = self.bookmarks.save_file(path) {
                self.stats.refused += 1;
                self.session.set_status(why);
                return false;
            }
        }
        true
    }

    /// Configures the persistent TOML path for site bookmarks outside `WorldDefinition` (VIEW-073, VIEW-075).
    pub fn set_bookmarks_file(&mut self, path: Option<PathBuf>) -> Result<(), String> {
        self.bookmarks = match &path {
            Some(p) => BookmarkShelf::load_file(p)?,
            None => BookmarkShelf::new(),
        };
        self.bookmarks_file = path;
        self.rebuild_sites_view();
        Ok(())
    }

    /// Opens the regions file the Sites tab edits (VIEW-077): `None`, no file (the panel says how to name one).
    pub fn set_regions(&mut self, path: Option<PathBuf>, world: WorldArgs) -> Result<(), String> {
        self.regions = RegionEditor::open(path, world)?;
        self.region_open = None;
        self.rebuild_world_view();
        Ok(())
    }

    pub fn regions(&self) -> &RegionEditor {
        &self.regions
    }

    /// The region lines of the last frame (VIEW-077).
    pub fn region_lines(&self) -> &[RegionLine] {
        &self.region_lines
    }

    /// Sets the directory scanned by the F9 repro shelf without scanning immediately (VIEW-075).
    pub fn set_repros_dir(&mut self, dir: PathBuf) {
        self.repros_dir = Some(dir);
        self.rebuild_sites_view();
    }

    /// Rescans the configured repro directory for F9 `.bundle` captures (VIEW-074, VIEW-075).
    pub fn refresh_repros(&mut self) {
        let Some(dir) = &self.repros_dir else {
            self.session.set_status("repro directory is not configured");
            return;
        };
        match ReproShelf::scan_dir(dir) {
            Ok(shelf) => {
                let count = shelf.entries.len();
                let broken = shelf.broken.len();
                self.repros = shelf;
                self.rebuild_sites_view();
                if broken > 0 {
                    self.session.set_status(format!("{count} repro(s), {broken} unreadable skipped"));
                }
            }
            Err(why) => {
                self.stats.refused += 1;
                self.session.set_status(why);
            }
        }
    }

    /// Passes the viewer's off-thread ground clearance altitude so bookmark readouts avoid extra terrain reads (VIEW-061).
    pub fn set_camera_altitude(&mut self, altitude_m: f64) {
        self.camera_altitude_m = Some(altitude_m);
    }

    /// Consumes a queued bookmark, coordinate, or repro camera jump once and resolves it to a roll-free pose.
    pub fn take_jump_pose(&mut self, ground_m: &dyn Fn(Vec3) -> f64) -> Option<FreePose> {
        let jump = self.pending_jump.take()?;
        Some(match jump {
            PendingJump::Pose(pose) => pose,
            PendingJump::Geo { lat_deg, lon_deg, altitude_m, yaw_deg, pitch_deg } => {
                let b = Bookmark { id: 1, name: "_".to_string(), lat_deg, lon_deg, altitude_m, yaw_deg, pitch_deg, notes: None };
                let g = ground_m(b.direction());
                b.pose(self.radius_m, g)
            }
        })
    }

    /// Consumes a queued F9 capture request raised from the Sites tab.
    pub fn take_capture_repro(&mut self) -> bool {
        std::mem::take(&mut self.capture_repro)
    }

    pub fn bookmarks(&self) -> &BookmarkShelf {
        &self.bookmarks
    }

    pub fn repros(&self) -> &ReproShelf {
        &self.repros
    }

    fn rebuild_materials_view(&mut self) {
        let (fb_albedo, fb_roughness, _) = self.material_look.fallback();
        let selected_region_surface_type = self.session.selected_item().and_then(|item| {
            if item.kind != "region" {
                return None;
            }
            let idx = item.params.get("surface_type").copied().unwrap_or(0.0).max(0.0) as usize;
            (idx < planet_world_def::region::SURFACE_TYPES.len()).then_some(idx)
        });
        self.materials_view = MaterialsView {
            probe: self.cursor_material.clone(),
            look_on: self.material_look.on(),
            fallback_albedo: [fb_albedo[0] as f32, fb_albedo[1] as f32, fb_albedo[2] as f32],
            fallback_roughness: fb_roughness as f32,
            rows: self.material_look.rows(),
            available_sets: self.material_sets.clone(),
            dirty: self.material_look.is_dirty(),
            save_path: self.material_look.save_path().map(|p| p.display().to_string()),
            status: self.material_status.clone(),
            material_table: Some(self.material_curves.table().clone()),
            material_curves_dirty: self.material_curves.is_dirty(),
            relief_table: self.relief_curves.as_ref().map(|r| r.table().clone()),
            relief_curves_dirty: self.relief_curves.as_ref().is_some_and(ReliefCurveStudio::is_dirty),
            relief_is_sample: self.relief_is_sample,
            world_path: self.world_path.as_ref().map(|p| p.display().to_string()),
            curve_status: self.curve_status.clone(),
            selected_region_surface_type,
            can_undo: self.material_history.can_undo(),
            can_redo: self.material_history.can_redo(),
            undo_count: self.material_history.undo_len(),
            redo_count: self.material_history.redo_len(),
        };
    }

    fn material_snapshot(&self) -> MaterialSnapshot {
        MaterialSnapshot { table: self.material_curves.table().clone(), look: self.material_look.file().clone() }
    }

    /// Binds the full `.look.toml` file and optional save path for the Materials tab (LOOK-015, LOOK-016).
    pub fn set_look_file(&mut self, file: planet_frame::look::file::LookFile, save_path: Option<PathBuf>) {
        let table = self.session.editor().definition().surface_material(BodyId::PLANET).into_owned();
        self.material_look = MaterialLookEditor::new(BodyId::PLANET, table, file, self.material_sets.clone(), save_path);
        self.material_history.clear();
        self.look_changed = false;
        self.look_saved = false;
        self.material_status.clear();
        self.rebuild_materials_view();
    }

    /// Syncs the Materials tab baseline and current look state after an external `.look.toml` reload (LOOK-014).
    pub fn sync_external_look(&mut self, file: &planet_frame::look::file::LookFile) {
        self.material_look.sync_external(file.clone());
        self.material_history.clear();
        self.look_changed = false;
        self.material_status.clear();
        self.rebuild_materials_view();
    }

    /// Sets the `--world` TOML path associated with this editor session.
    pub fn set_world_path(&mut self, path: Option<PathBuf>) {
        self.world_explorer.set_save_path(path.clone());
        self.world_path = path;
        self.rebuild_materials_view();
        self.rebuild_world_view();
    }

    /// Syncs an external `world.toml` base-definition change into the World Explorer without mutating
    /// the live session's [`WorldDefinition`] or triggering any tile refresh (`CON-19`).
    pub fn sync_external_world_base(&mut self, def: &WorldDefinition) -> Result<(), String> {
        self.world_explorer.sync_external(def)?;
        self.world_preview_requested_draft = None;
        self.world_status.clear();
        self.refresh_world_toml();
        self.rebuild_world_view();
        Ok(())
    }

    fn linear_to_srgb_unit(rgb: [f64; 3]) -> [f32; 3] {
        let c: egui::Color32 =
            egui::Rgba::from_rgb((rgb[0] as f32).clamp(0.0, 1.0), (rgb[1] as f32).clamp(0.0, 1.0), (rgb[2] as f32).clamp(0.0, 1.0)).into();
        [f32::from(c.r()) / 255.0, f32::from(c.g()) / 255.0, f32::from(c.b()) / 255.0]
    }

    fn refresh_world_toml(&mut self) {
        self.world_toml = self.world_explorer.to_toml().unwrap_or_default();
    }

    fn dispatch_world_preview(&mut self) {
        self.world_preview_ticket += 1;
        let draft = self.world_explorer.draft().clone();
        let viewport = self.world_viewport;
        let (width, height) = if viewport.is_global() {
            (DEFAULT_PREVIEW_WIDTH, DEFAULT_PREVIEW_HEIGHT)
        } else {
            (REGION_ZOOM_PREVIEW_WIDTH, REGION_ZOOM_PREVIEW_HEIGHT)
        };
        let table = self.material_curves.table().clone();
        let palette: Vec<(u16, [f32; 3])> =
            self.material_look.rows().into_iter().map(|row| (row.id, Self::linear_to_srgb_unit(row.albedo))).collect();
        let (fb_albedo, _, _) = self.material_look.fallback();
        let fallback_rgb = Self::linear_to_srgb_unit(fb_albedo);
        self.world_preview_requested_draft = Some(draft.clone());
        self.world_preview_requested_viewport = Some(viewport);
        self.world_preview_worker.request(PreviewRequest {
            ticket: self.world_preview_ticket,
            draft,
            viewport,
            table,
            palette,
            fallback_rgb,
            width,
            height,
        });
    }

    fn drive_world_preview(&mut self) {
        if let Some((ticket, answer)) = self.world_preview_worker.poll() {
            match answer {
                Ok(preview) => {
                    self.world_preview = Some(preview);
                    self.world_preview_rendered_ticket = ticket;
                    if ticket == self.world_preview_ticket && self.world_status.starts_with("preview:") {
                        self.world_status.clear();
                    }
                }
                Err(err) => {
                    if ticket == self.world_preview_ticket {
                        self.world_status = format!("preview: {err}");
                    }
                }
            }
        }
        if self.panels.tab == Tab::World
            && (self.world_preview_requested_draft.as_ref() != Some(self.world_explorer.draft())
                || self.world_preview_requested_viewport != Some(self.world_viewport))
        {
            self.dispatch_world_preview();
        }
    }

    fn rebuild_world_view(&mut self) {
        let draft = self.world_explorer.draft().clone();
        let viewport = self.world_viewport;
        let preview_stale = self.world_preview.as_ref().is_none_or(|p| p.draft != draft || p.viewport != viewport);
        let camera_geo = self.camera_pose.map(|p| GeoPoint::of_dir(p.up()).canonical());
        let def = self.session.editor().definition();
        let summary = WorldDefSummary::from_definition(def, BodyId::PLANET);
        let region_id = self.regions.inputs_for(def);
        let boxes: Vec<RegionBoxInput> = self
            .regions
            .regions()
            .iter()
            .map(|e| {
                let state = match region_id.map(|id| self.regions.state(e, id)) {
                    Some(planet_cache::regions_file::RegionState::Ready) => RegionBakeState::Ready,
                    Some(planet_cache::regions_file::RegionState::Stale) => RegionBakeState::Stale,
                    _ => RegionBakeState::Unbaked,
                };
                RegionBoxInput {
                    name: e.name.clone(),
                    face: e.face,
                    tiles_per_edge: e.tiles_per_edge,
                    i0: e.i0,
                    j0: e.j0,
                    i1: e.i1,
                    j1: e.j1,
                    state,
                    selected: self.regions.selected.as_deref() == Some(e.name.as_str()),
                }
            })
            .collect();
        let wa = self.regions.world_args();
        let rivers_override = (wa.rivers != planet_cache::regions_file::RIVERS_DEFAULT).then_some(wa.rivers);
        let cmd_ctx = RegionCommandContext {
            world: wa.world.as_deref().or(self.world_path.as_deref()),
            seed: summary.seed.unwrap_or(wa.seed),
            regions_path: self.regions.path(),
            items: wa.items.as_deref(),
            rivers_override,
        };
        let regions_summary = RegionStatusSummary::from_boxes(&boxes, self.radius_m, &cmd_ctx);
        self.world_view = WorldView {
            draft,
            viewport,
            dirty: self.world_explorer.is_dirty(),
            preview: self.world_preview.clone(),
            preview_ticket: self.world_preview_rendered_ticket,
            preview_busy: self.world_preview_worker.busy(),
            preview_stale,
            world_path: self.world_explorer.save_path().map(|p| p.display().to_string()),
            world_toml: self.world_toml.clone(),
            status: self.world_status.clone(),
            camera_geo,
            material_names: self.material_curves.table().materials.clone(),
            summary,
            regions_summary,
        };
    }

    /// The `--world` TOML path associated with this editor session, if any.
    pub fn world_path(&self) -> Option<&Path> {
        self.world_path.as_deref()
    }

    /// Syncs an external `world.toml` `[surface_material.*]` reload into the editor's definition and
    /// Materials tab without triggering an unnecessary tile refresh when no item edits are pending.
    pub fn sync_external_surface_material(
        &mut self,
        table: planet_world_def::surface_material::SurfaceMaterialTable,
    ) -> Result<(), String> {
        let was_synced = self.published == self.session.editor().revision();
        self.session.editor_mut().set_surface_material(BodyId::PLANET, table.clone())?;
        if was_synced {
            self.published = self.session.editor().revision();
        }
        self.material_look.set_table(table.clone());
        self.material_curves.sync_external(table);
        self.material_history.clear();
        self.live_surface_material_changed = None;
        self.curve_status.clear();
        self.cursor_material = None;
        self.rebuild_materials_view();
        Ok(())
    }

    /// Syncs an external `world.toml` `[relief.*]` table into the editor's definition metadata and
    /// Curve Studio without triggering a tile refresh (`WDEF-023`).
    pub fn sync_external_relief(&mut self, table: Option<planet_world_def::relief::ReliefTable>) {
        if let Some(table) = table {
            let was_synced = self.published == self.session.editor().revision();
            self.session.editor_mut().set_relief(BodyId::PLANET, table.clone());
            if was_synced {
                self.published = self.session.editor().revision();
            }
            match self.relief_curves.as_mut() {
                Some(studio) => studio.sync_external(table),
                None => self.relief_curves = Some(ReliefCurveStudio::new(table)),
            }
        } else {
            self.relief_curves = None;
        }
        self.live_relief_changed = None;
        self.relief_is_sample = false;
        self.rebuild_materials_view();
        self.rebuild_world_view();
    }

    /// Syncs an external `world.toml` `[cover.*]` reload into the editor's definition without
    /// triggering an unnecessary tile refresh when no item edits are pending (`WDEF-024`).
    pub fn sync_external_cover(&mut self, table: planet_world_def::cover::CoverKindTable) -> Result<(), String> {
        let was_synced = self.published == self.session.editor().revision();
        self.session.editor_mut().set_cover(BodyId::PLANET, table)?;
        if was_synced {
            self.published = self.session.editor().revision();
        }
        Ok(())
    }

    /// Queues a validated Relief tab (`WDEF-023`) edit for live `GEN-232` compilation and
    /// incremental visible-tile reload without mutating `session.editor()` until the terrain
    /// accepts it (`confirm_live_relief_applied`).
    fn apply_live_relief_change(&mut self, notice: Option<String>) {
        if let Some(table) = self.relief_curves.as_ref().map(|r| r.table().clone()) {
            self.live_relief_changed = Some(table);
            self.curve_status = notice.unwrap_or_default();
        }
        self.rebuild_materials_view();
    }

    /// Consumes a pending live `ReliefTable` edit once for incremental visible-tile reload.
    pub fn take_live_relief_table(&mut self) -> Option<planet_world_def::relief::ReliefTable> {
        self.live_relief_changed.take()
    }

    /// Commits a live `ReliefTable` edit into `session.editor()` only after
    /// `WorldTerrain::try_set_relief_definition` has compiled and accepted it (`GEN-232`, `CON-05`).
    pub fn confirm_live_relief_applied(&mut self, table: planet_world_def::relief::ReliefTable) {
        let was_synced = self.published == self.session.editor().revision();
        self.session.editor_mut().set_relief(BodyId::PLANET, table);
        if was_synced {
            self.published = self.session.editor().revision();
        }
        self.rebuild_world_view();
    }

    /// Surfaces a `GEN-232` relief-compilation refusal in `Tab::Relief` and the editor status line.
    pub fn note_relief_refused(&mut self, msg: String) {
        self.curve_status = msg.clone();
        self.session.set_status(msg);
        self.rebuild_materials_view();
    }

    /// Applies a validated Curve Studio surface-material edit into the editor definition and live
    /// viewer hot-swap slot without triggering a terrain tile republish or re-bake (`WDEF-021`, `CON-19`).
    fn apply_live_material_curve_change(&mut self) {
        let table = self.material_curves.table().clone();
        let was_synced = self.published == self.session.editor().revision();
        if let Err(msg) = self.session.editor_mut().set_surface_material(BodyId::PLANET, table.clone()) {
            self.curve_status = msg;
            self.rebuild_materials_view();
            return;
        }
        if was_synced {
            self.published = self.session.editor().revision();
        }
        self.material_look.set_table(table.clone());
        self.live_surface_material_changed = Some(table);
        self.cursor_material = None;
        self.curve_status.clear();
        self.rebuild_materials_view();
        self.rebuild_world_view();
    }

    /// Consumes a pending live `SurfaceMaterialTable` edit once for instant zero-rebake viewer hot-swap.
    pub fn take_live_surface_material_table(&mut self) -> Option<planet_world_def::surface_material::SurfaceMaterialTable> {
        self.live_surface_material_changed.take()
    }

    /// Consumes a pending self-save notification so `WorldWatcher::note_saved()` suppresses a redundant reload.
    pub fn take_world_saved(&mut self) -> bool {
        std::mem::take(&mut self.world_saved)
    }

    /// Sets the texture pack set names offered by the Materials tab (`GroundPack::sets()`).
    pub fn set_available_material_sets(&mut self, sets: Vec<String>) {
        self.material_sets = sets;
        self.rebuild_materials_view();
    }

    /// Consumes a pending live `SurfaceMaterialLook` edit once for the viewer's next lit frame (zero re-bake).
    pub fn take_live_surface_material_look(&mut self) -> Option<planet_frame::look::file::SurfaceMaterialLook> {
        std::mem::take(&mut self.look_changed).then(|| self.material_look.surface_look())
    }

    /// Consumes a pending self-save notification so `LookWatcher::note_saved()` suppresses a redundant reload.
    pub fn take_look_saved(&mut self) -> bool {
        std::mem::take(&mut self.look_saved)
    }

    /// Latest off-thread live cursor surface-material probe.
    pub fn cursor_material(&self) -> Option<&MaterialProbe> {
        self.cursor_material.as_ref()
    }

    /// The tiles the last plan holds back, for the problems list (VIEW-047); call before [`update`](EditRuntime::update).
    pub fn set_capped_tiles(&mut self, tiles: Vec<TileId>) {
        self.capped_tiles = tiles;
    }

    /// Turns the gate on (TEST-061): the smoke script places a 400 m hill of 400 m radius and leaves it, and the update records which held-back tiles an edit reaches.
    pub fn set_gate(&mut self) {
        self.gate = true;
    }

    /// The held-back tiles of the last update that an edit reaches (empty unless the gate is on).
    pub fn capped_under_edit(&self) -> &[TileId] {
        &self.capped_under_edit
    }

    pub fn edit_count(&self) -> usize {
        self.session.editor().items().count()
    }

    /// The edit mode on or off. Leaving it abandons a drag.
    pub fn toggle(&mut self) {
        self.on = !self.on;
        if !self.on {
            // The edit of an abandoned drag goes back, and its places are still to refresh.
            self.cancel_drag();
            self.session.set_hover(None);
            self.cursor_material = None;
            self.rebuild_materials_view();
        }
    }

    /// The mouse wheel while a brush tool is on (VIEW-041): `lines` of wheel set the brush radius in geometric steps of 10 % (Shift: the strength,
    /// the same steps), inside the ranges the brush accepts. Returns whether the wheel was used: with no brush tool, or the mode off, it is
    /// left to the overview's zoom.
    pub fn wheel(&mut self, lines: f64, shift: bool) -> bool {
        if !self.on || !matches!(self.session.tool(), Tool::Brush(_)) || lines == 0.0 || !lines.is_finite() {
            return false;
        }
        let b = self.session.brush_settings();
        if shift {
            let v = wheel_value(b.strength_m, lines, planet_editor::brush::STRENGTH_RANGE_M);
            let r = self.session.set_brush_strength(v);
            self.note(r);
        } else {
            let v = wheel_value(b.radius_m, lines, planet_editor::brush::RADIUS_RANGE_M);
            let r = self.session.set_brush_radius(v);
            self.note(r);
        }
        true
    }

    fn note(&mut self, r: Result<(), SessionError>) {
        if let Err(e) = r {
            self.stats.refused += 1;
            self.session.set_status(e.to_string());
        }
    }

    /// The places the commands since the last call changed.
    pub fn take_affected(&mut self) -> Vec<Affected> {
        // An edit was committed, undone or redone: the preview of the edit in the making is gone (VIEW-067).
        if !self.affected.is_empty() {
            self.preview.clear();
        }
        std::mem::take(&mut self.affected)
    }

    /// Turns the level-1 preview on (`--preview-l1`, VIEW-068): a thread builds the base of an H0 grid of `n` cells a face edge from the default class source at its first ask. Off, nothing runs.
    pub fn enable_preview(&mut self, n: usize, seed: u64) {
        let threads = std::thread::available_parallelism().map_or(1, |k| k.get());
        let least_ocean = self
            .session
            .editor()
            .definition()
            .sea(BodyId::PLANET)
            .map_or(planet_world_def::EARTH_OCEAN_MIN_AREA_FRACTION, |s| s.min_area_fraction);
        self.enable_preview_with(Box::new(move || {
            planet_generators::bake::preview::PreviewBase::from_class_source(n, seed, least_ocean, threads)
        }));
    }

    /// [`enable_preview`](EditRuntime::enable_preview) with the base built by `source` (tests).
    pub fn enable_preview_with(&mut self, source: crate::previewjob::BaseSource) {
        self.preview_worker = Some(crate::previewjob::PreviewWorker::new(source));
    }

    /// One frame of the producer: takes the answer that finished, and while a handle is held asks for the preview of the definition's stamps when they changed since the last ask.
    fn drive_preview(&mut self) {
        let Some(w) = &self.preview_worker else { return };
        if let Some((ticket, answer)) = w.poll() {
            match answer {
                Ok(data) => {
                    self.preview.accept(ticket, data);
                }
                Err(e) => self.session.set_status(format!("level-1 preview: {e}")),
            }
        }
        if self.session.dragging().is_none() {
            self.preview_asked = None;
            return;
        }
        let edit = crate::previewjob::edit_of(self.session.editor().definition(), planet_world_def::BodyId::PLANET);
        let h = planet_world_def::footprint_hash(&edit.stamps);
        if self.preview_asked != Some(h) {
            self.preview_asked = Some(h);
            let ticket = self.preview.submit();
            w.request(ticket, edit);
        }
    }

    /// An edit asks for a level-1 preview: the ticket of its result (VIEW-067).
    pub fn submit_preview(&mut self) -> u64 {
        self.preview.submit()
    }

    /// A preview result arrives: shown when its ticket is the newest, dropped otherwise (VIEW-067). Returns whether it was taken.
    pub fn accept_preview(&mut self, ticket: u64, data: PreviewData) -> bool {
        self.preview.accept(ticket, data)
    }

    /// The preview the frame draws, if any.
    pub fn preview_overlay(&self) -> Option<&PreviewOverlay> {
        self.preview_overlay.as_ref()
    }

    /// Draw the outlines, names and handles over the planet and the panels; returns what the panels asked for. `scale` is window pixels per
    /// render pixel on each axis (the overlay is projected in render pixels).
    pub fn draw(&mut self, ui: &mut egui::Ui, view_status: &str, scale: [f64; 2]) -> Vec<Event> {
        let ppp = f64::from(ui.ctx().pixels_per_point());
        let to_points = |p: [f64; 2]| egui::pos2((p[0] * scale[0] / ppp) as f32, (p[1] * scale[1] / ppp) as f32);
        crate::panels::draw_overlay(ui, &self.overlay, to_points);
        if let Some(p) = &self.preview_overlay {
            crate::panels::draw_preview_overlay(ui, p, to_points);
        }
        crate::panels::draw_draft(ui, &self.draft, to_points);
        crate::panels::draw_brush(ui, &self.brush, to_points);
        crate::panels::draw_ruler(ui, &self.ruler_overlay, to_points);
        crate::panels::draw_regions(ui, &self.region_lines, to_points);
        // The panels read the lists and write their own state: take the state out for the call.
        let mut panels = std::mem::replace(&mut self.panels, PanelState::new(&self.layout));
        let events = crate::panels::show(ui, &mut panels, &self.panel_data(view_status));
        self.panels = panels;
        events
    }

    /// The definition to hand to the generator when it differs from the one it was last given (once per change): the editor's copy as a
    /// shared snapshot (STRM-028). The commands that made the change have named the places to refresh; a change with no command (the items
    /// loaded at the start) refreshes every resident tile.
    pub fn take_changed_definition(&mut self) -> Option<std::sync::Arc<WorldDefinition>> {
        let revision = self.session.editor().revision();
        if revision == self.published {
            return None;
        }
        self.published = revision;
        self.refresh_all |= self.affected.is_empty();
        self.stats.published += 1;
        Some(std::sync::Arc::new(self.session.editor().definition().clone()))
    }

    /// The generator took `def` (VIEW-023): the preview of the edit in flight now runs from the oldest state a resident tile shows to `def`.
    /// The first hand-over since the preview ended records the items of the definition it replaces; the next ones keep them, so a drag in
    /// many steps is one delta from its first state.
    pub fn preview_begin(&mut self, def: &Arc<WorldDefinition>) {
        let before = std::mem::replace(&mut self.feed.handed_over, Arc::clone(def));
        if self.feed.oldest.is_none() {
            self.feed.oldest = Some(body_items(&before));
        }
        self.feed.current = body_items(def);
    }

    /// The stamps to give `ManagedLoop::set_preview` for the camera at `camera` (planet-fixed); empty when no edit is in flight. Counted.
    pub fn preview_stamps(&mut self, camera: Vec3) -> Vec<PreviewStamp> {
        self.preview_list(camera).stamps
    }

    /// [`EditRuntime::preview_stamps`] with the stamps the delta left out at the cap, for `ManagedLoop::set_preview_list`.
    pub fn preview_list(&mut self, camera: Vec3) -> planet_frame::preview::PreviewList {
        let Some(oldest) = &self.feed.oldest else { return Default::default() };
        let list = preview_delta_on(oldest, &self.feed.current, camera, self.radius_m);
        self.stats.previews += u64::from(!list.stamps.is_empty());
        list
    }

    /// The transient preview of the brush stroke under the pointer (VIEW-036), for `ManagedLoop::set_transient_preview`: the chain of the
    /// stroke so far while it is painted; once, an empty list when it has ended (the delta of the put stroke takes over); else `None`.
    pub fn transient_preview(&mut self) -> Option<Vec<PreviewStamp>> {
        match self.session.stroke_in_progress() {
            Some(s) => {
                let stroke = planet_world_def::stamp::Stroke {
                    kind: s.kind,
                    radius_m: s.radius_m,
                    strength_m: s.strength_m,
                    target_m: s.target_m,
                    points: s.points.iter().map(|p| p.dir()).collect(),
                };
                self.transient_shown = true;
                Some(brush_chain(&stroke, 1, self.radius_m))
            }
            None => std::mem::take(&mut self.transient_shown).then(Vec::new),
        }
    }

    /// True while an edit is in flight: the preview is set and the exact tiles are not all in.
    pub fn preview_active(&self) -> bool {
        self.feed.oldest.is_some()
    }

    /// The exact tiles are in: the preview ends and the oldest state is forgotten.
    pub fn preview_end(&mut self) {
        self.feed.oldest = None;
        self.stats.previews_ended += 1;
    }

    /// The tiles of `resident` the commands since the last call changed (the footprint find, `planet_editor::feed`), counted; every
    /// resident tile after a change with no command. The window gives them to `ManagedLoop::edit` after it has handed over the definition.
    pub fn refresh_tiles(&mut self, resident: &[TileId]) -> Vec<TileId> {
        let affected = self.take_affected();
        if std::mem::take(&mut self.refresh_all) {
            self.stats.refresh_tiles += resident.len() as u64;
            return resident.to_vec();
        }
        if affected.is_empty() {
            return Vec::new();
        }
        let def = self.session.editor().definition();
        let tiles = planet_editor::feed::edited_tiles_reading(
            &affected,
            BodyId::PLANET,
            resident,
            self.radius_m,
            &planet_core::cube::TangentWarp,
            &|t| reads_summary(def, BodyId::PLANET, t),
        );
        self.stats.refresh_tiles += tiles.len() as u64;
        tiles
    }

    /// The region polygons the regions overlay tints with (VIEW-030): the region items of the editor's definition (every layer) nearest
    /// `camera_position`, at most [`planet_frame::regions::MAX_REGIONS`].
    pub fn region_list(&self, camera_position: Vec3) -> planet_frame::regions::RegionList {
        planet_frame::regions::region_list(&body_items(self.session.editor().definition()), camera_position, self.radius_m)
    }

    /// The markers of the edits the camera shows (VIEW-015: the footprint find over the `wanted` tiles and the size of the reach on the
    /// screen, the selected edit always) for the globe overview, numbered from [`EDIT_MARKER_BASE`], sized by the outline radius. The edits
    /// do not have to be in the editor mode for this.
    pub fn globe_markers(&mut self, camera: &Camera, viewport: Viewport, wanted: &[TileId]) -> Vec<Marker> {
        let view = self.view(camera, viewport);
        let shown = self.session.shown(wanted, &view).unwrap_or_default();
        self.marker_ids = shown.iter().copied().filter(|id| self.session.item(*id).is_some()).collect();
        self.marker_ids
            .iter()
            .enumerate()
            .filter_map(|(k, id)| {
                let it = self.session.item(*id)?;
                Some(Marker { id: EDIT_MARKER_BASE + k as u64, dir: it.direction(), radius_m: shape::outline_radius_m(it).max(1.0) })
            })
            .collect()
    }

    /// The labels of the markers of the last [`globe_markers`](EditRuntime::globe_markers): the names of the edits.
    pub fn marker_labels(&self) -> HashMap<u64, String> {
        self.marker_ids
            .iter()
            .enumerate()
            .filter_map(|(k, id)| Some((EDIT_MARKER_BASE + k as u64, planet_editor::lists::label_of(self.session.item(*id)?))))
            .collect()
    }

    /// A click on the marker `marker`: the edit it stands for is selected. `false` for a marker that is not an edit's.
    pub fn select_marker(&mut self, marker: u64) -> bool {
        let Some(id) = marker.checked_sub(EDIT_MARKER_BASE).and_then(|k| self.marker_ids.get(k as usize)).copied() else { return false };
        self.session.select(id);
        self.stats.selected += 1;
        true
    }

    /// The edit the camera is to fly to, once.
    pub fn take_fly(&mut self) -> Option<ItemId> {
        self.fly.take()
    }

    fn view(&self, camera: &Camera, viewport: Viewport) -> ViewState {
        ViewState { camera: *camera, viewport, radius_m: self.radius_m }
    }

    /// The surface under a cursor (render pixels).
    pub fn hit_at(
        camera: &Camera,
        viewport: Viewport,
        cursor: [f64; 2],
        limits: &PickLimits,
        field: &dyn HeightField,
    ) -> Option<SurfaceHit> {
        let ray = cursor_ray(camera, cursor[0], cursor[1], viewport.width_px, viewport.height_px);
        pick_surface(&ray, limits, &|d| field.height(d))
    }

    /// The frame: which edits the camera shows (the footprint find over the `wanted` tiles), their outlines and handles on the screen,
    /// the hover, and the lists the panels show. `over_ui` is whether the cursor is over a panel (no hover then).
    pub fn update(
        &mut self,
        camera: &Camera,
        viewport: Viewport,
        wanted: &[TileId],
        field: &dyn HeightField,
        limits: &PickLimits,
        pointer: Pointer,
    ) {
        let Pointer { cursor, over_ui } = pointer;
        if !self.on {
            return;
        }
        self.stats.frames += 1;
        self.camera_position = camera.position.0;
        let pose = FreePose::from_camera(camera);
        self.camera_pose = Some(pose);
        let view = self.view(camera, viewport);
        self.shown = match self.session.shown(wanted, &view) {
            Ok(ids) => ids,
            Err(e) => {
                self.session.set_status(format!("the edits in view could not be found: {e}"));
                Vec::new()
            }
        };
        self.stats.shown_max = self.stats.shown_max.max(self.shown.len());
        self.drive_preview();
        self.drive_world_preview();
        // The outlines read the ground at each edit: the heights are kept while the field's items are the same.
        let ground = |d: Vec3| -> f64 {
            let mut cache = self.ground.borrow_mut();
            let revision = field.item_revision();
            if cache.0 != revision || cache.1.len() > GROUND_CACHE_MAX {
                *cache = (revision, std::collections::HashMap::new());
            }
            let key = [d.x.to_bits(), d.y.to_bits(), d.z.to_bits()];
            *cache.1.entry(key).or_insert_with(|| field.height(d))
        };
        self.overlay = overlay::build(&self.session, &self.shown, &view, &ground);
        self.preview_overlay = self.preview.current().map(|d| preview_overlay::build(d, &view, &ground, preview_overlay::MAX_LINES));
        self.handles = overlay::handle_pixels(&self.overlay);
        self.draft = overlay::draft(&self.session, &view, &|d| field.height(d), (!over_ui).then_some(cursor));
        // The hover pick finds the ground along the whole ray: its first read of a bake block nobody has touched decodes it, so with a source it runs on its own
        // thread and the frame takes the last pick that finished (VIEW-059, CON-22).
        let (hit, readout, material) = match (over_ui, self.hover.as_mut()) {
            (true, Some(h)) => {
                h.clear();
                (None, None, None)
            }
            (true, None) => (None, None, None),
            (false, Some(h)) => {
                let ray = cursor_ray(camera, cursor[0], cursor[1], viewport.width_px, viewport.height_px);
                match h.poll_sample((ray, *limits)) {
                    Some(sample) => (Some(sample.hit), Some(sample.readout), sample.material),
                    None => (None, None, None),
                }
            }
            (false, None) => {
                let hit = Self::hit_at(camera, viewport, cursor, limits, field);
                let readout = hit.map(|h| ruler::cursor_readout(h.dir, h.height_m, self.radius_m, &|d| field.height(d)));
                (hit, readout, None)
            }
        };
        self.cursor_readout = readout;
        self.cursor_material = material;
        self.brush = overlay::brush(&self.session, &view, &|d| field.height(d), hit.map(|h| h.dir));
        // The region boxes on the ground, the placement box under the cursor and the margin of its face (VIEW-077).
        let see = |d: Vec3| -> Option<[f64; 2]> {
            faces_camera(view.camera.position.0, d, view.radius_m)
                .then(|| project(&view.camera, d * (view.radius_m + ground(d)), view.viewport))
                .flatten()
        };
        // The states are read from the commits again every so often, so a bake that finished shows (VIEW-077).
        if self.stats.frames.is_multiple_of(REGION_REFRESH_FRAMES) {
            self.regions.refresh_states();
        }
        let region_id = self.regions.inputs_for(self.session.editor().definition());
        self.region_lines = self.regions.lines(region_id, if over_ui { None } else { hit.map(|h| h.dir) }, &see);
        self.regions_view = self.regions.view(region_id, self.region_open.clone());
        if !over_ui {
            let mpp = self.height_mpp(camera, viewport);
            let v = PointerView { cursor, hit, shown: &self.shown, handles: &self.handles, metres_per_pixel: mpp };
            self.interaction.hover(&mut self.session, &v);
        } else if self.session.dragging().is_none() {
            self.session.set_hover(None);
        }
        // Hover and selection show in the outlines of this frame's overlay.
        for o in &mut self.overlay {
            o.hovered = self.session.hovered() == Some(o.id);
        }
        let cam = self.camera_position;
        let s = &self.session;
        let q = self.panels.query.trim();
        let kind = self.panels.kind.as_deref();
        // The edits over the tiles the plan holds back: the footprint find over those tiles.
        let capped: Vec<ItemId> =
            if self.capped_tiles.is_empty() { Vec::new() } else { s.items_over(&self.capped_tiles, &view).unwrap_or_default() };
        self.capped_under_edit = if self.gate && !self.capped_tiles.is_empty() {
            self.capped_tiles.iter().copied().filter(|t| s.items_over(&[*t], &view).is_ok_and(|items| !items.is_empty())).collect()
        } else {
            Vec::new()
        };
        self.lists = Lists {
            problems: s.problems(&capped, cam),
            near: s.near(&self.shown, cam),
            found: if q.is_empty() && kind.is_none() { Vec::new() } else { s.search(q, kind, cam) },
            groups: s.layer_groups(cam),
            chain: s.chain(cam),
            hidden: s.editor().items().filter(|i| s.is_hidden(i.id)).map(|i| i.id).collect(),
            inspector: s.inspector(cam),
        };
        let alt = self.camera_altitude_m.unwrap_or_else(|| (cam.length() - (self.radius_m + ground(pose.up()))).max(MIN_ALTITUDE_M));
        self.last_altitude_m = if alt.is_finite() { alt.max(MIN_ALTITUDE_M) } else { MIN_ALTITUDE_M };
        self.update_ruler(&view, hit, field);
        self.rebuild_sites_view();
        self.rebuild_materials_view();
        self.rebuild_world_view();
    }

    /// Run the hover pick on a thread of its own: `source` makes the field and picks against it.
    pub fn set_hover_source(&mut self, source: crate::hoverpick::PickSource) {
        self.hover = Some(crate::hoverpick::HoverPicker::new(source));
    }

    /// Run the hover pick on a thread of its own, including off-thread local slope estimation (VIEW-076).
    pub fn set_hover_sample_source(&mut self, source: crate::hoverpick::SampleSource) {
        self.hover = Some(crate::hoverpick::HoverPicker::with_samples(source));
    }

    /// Metres one pixel spans at the selected edit's height handle.
    fn height_mpp(&self, camera: &Camera, viewport: Viewport) -> f64 {
        let at = self.session.handles(0.0).into_iter().find(|(h, _)| *h == Handle::Height).map(|(_, p)| p);
        at.map_or(1.0, |p| shape::metres_per_pixel(camera, viewport.height_px, p))
    }

    /// The overlay to draw this frame.
    pub fn overlay(&self) -> &[OverlayItem] {
        &self.overlay
    }

    /// The rows the Keys tab lists this frame: the window's key table with the state of each key (VIEW-057).
    pub fn set_keys(&mut self, rows: Vec<planet_frame::keytable::KeyRow>) {
        self.keys = rows;
    }

    /// The data the panels show this frame.
    pub fn panel_data<'a>(&'a self, view_status: &'a str) -> PanelData<'a> {
        let s = &self.session;
        PanelData {
            layout: &self.layout,
            tool: s.tool(),
            brush: matches!(s.tool(), Tool::Brush(_)).then(|| s.brush_settings()),
            selected: s.selected(),
            near: &self.lists.near,
            found: &self.lists.found,
            groups: &self.lists.groups,
            chain: &self.lists.chain,
            problems: &self.lists.problems,
            hidden: &self.lists.hidden,
            inspector: self.lists.inspector.as_ref(),
            can_undo: s.editor().can_undo(),
            can_redo: s.editor().can_redo(),
            undo_depth: s.editor().undo_depth(),
            status: s.status(),
            edit_count: self.edit_count(),
            saved: &self.saved,
            view_status,
            keys: &self.keys,
            store: Some(s.editor().store_watch()),
            sites: &self.sites_view,
            regions: &self.regions_view,
            cursor: self.cursor_readout,
            ruler: self.ruler_profile.as_ref().map(|(_, _, _, p)| p).or(self.ruler_rubber_profile.as_ref()),
            ruler_rubber: self.ruler_rubber_profile.is_some(),
            materials: &self.materials_view,
            world: &self.world_view,
        }
    }

    fn clear_ruler(&mut self) {
        self.ruler.clear();
        self.ruler_profile = None;
        self.ruler_rubber_profile = None;
        self.ruler_overlay = RulerOverlay::default();
        self.panels.ruler_scrub = None;
    }

    fn update_ruler(&mut self, view: &ViewState, hit: Option<SurfaceHit>, field: &dyn HeightField) {
        match self.ruler {
            RulerState::Idle => {
                self.ruler_profile = None;
                self.ruler_rubber_profile = None;
                self.ruler_overlay = RulerOverlay::default();
            }
            RulerState::Anchored { start, start_height_m } => {
                self.ruler_profile = None;
                if let Some(h) = hit {
                    let end = GeoPoint::of_dir(h.dir).canonical();
                    let p = TransectProfile::rubber_band(
                        start,
                        start_height_m,
                        end,
                        h.height_m,
                        self.radius_m,
                        ruler::HEIGHTFIELD_SLOPE_LIMIT_DEG,
                    );
                    self.ruler_overlay = ruler::build_overlay(&p, view, true, None);
                    self.ruler_rubber_profile = Some(p);
                } else {
                    self.ruler_rubber_profile = None;
                    self.ruler_overlay = RulerOverlay::default();
                }
            }
            RulerState::Measured { start, end } => {
                self.ruler_rubber_profile = None;
                let rev = field.item_revision();
                let stale = !matches!(&self.ruler_profile, Some((r, s, e, _)) if *r == rev && *s == start && *e == end);
                if stale {
                    let profile = TransectProfile::sample(
                        start,
                        end,
                        self.radius_m,
                        ruler::DEFAULT_TRANSECT_SAMPLES,
                        ruler::HEIGHTFIELD_SLOPE_LIMIT_DEG,
                        &|d| field.height(d),
                    );
                    self.ruler_profile = Some((rev, start, end, profile));
                }
                if let Some((_, _, _, profile)) = &self.ruler_profile {
                    self.ruler_overlay = ruler::build_overlay(profile, view, false, self.panels.ruler_scrub);
                }
            }
        }
    }

    /// The primary button went down in the world at `cursor`.
    pub fn press(&mut self, camera: &Camera, viewport: Viewport, cursor: [f64; 2], limits: &PickLimits, field: &dyn HeightField) {
        self.press_with(camera, viewport, cursor, limits, field, Mods::default());
    }

    /// The primary button went down with `mods` held: Shift on the outline of the selected line or region adds a point there; Ctrl on one
    /// of its point handles removes that point; otherwise it is a plain press.
    pub fn press_with(
        &mut self,
        camera: &Camera,
        viewport: Viewport,
        cursor: [f64; 2],
        limits: &PickLimits,
        field: &dyn HeightField,
        mods: Mods,
    ) {
        if !self.on {
            return;
        }
        let hit = Self::hit_at(camera, viewport, cursor, limits, field);
        // Placing a region box (VIEW-077): the press puts it at the ground under the cursor, and does nothing else.
        if self.regions.placing.is_some() && !mods.shift && !mods.ctrl {
            match hit {
                Some(h) => match self.regions.press(h.dir) {
                    Ok(name) => self.session.set_status(format!("region '{name}' saved")),
                    Err(why) => {
                        self.stats.refused += 1;
                        self.session.set_status(why);
                    }
                },
                None => self.session.set_status("that is not a place on the planet"),
            }
            return;
        }
        if mods.shift != mods.ctrl {
            if mods.shift {
                match (hit, self.session.selected()) {
                    (Some(h), Some(id)) => {
                        let tolerance = self.session.outline_tolerance_m(id, h.distance_m);
                        match self.session.insert_point_at(h.dir, tolerance) {
                            Ok((_, affected)) => self.affected.extend(affected),
                            Err(e) => self.note(Err(e)),
                        }
                    }
                    (None, _) => self.session.set_status("that is not a place on the planet"),
                    (_, None) => self.session.set_status("select a line or a region first"),
                }
                return;
            }
            let (shown, handles) = (self.shown.clone(), self.handles.clone());
            let v = PointerView { cursor, hit, shown: &shown, handles: &handles, metres_per_pixel: 1.0 };
            if let Some(Handle::Point(i)) = self.interaction.handle_under(&v) {
                match self.session.remove_point(i) {
                    Ok(affected) => self.affected.extend(affected),
                    Err(e) => self.note(Err(e)),
                }
                return;
            }
            // A Ctrl press that finds no handle does nothing: it must not place a stamp or add a point by accident.
            self.session.set_status("no point here to remove");
            return;
        }
        // The view borrows the lists and the interaction needs the session mutably: it works on copies.
        let (shown, handles, mpp) = (self.shown.clone(), self.handles.clone(), self.height_mpp(camera, viewport));
        let v = PointerView { cursor, hit, shown: &shown, handles: &handles, metres_per_pixel: mpp };
        match self.interaction.press(&mut self.session, &v) {
            Ok((Pressed::Placed(_), affected)) => {
                self.stats.placed += 1;
                self.affected.extend(affected);
            }
            Ok((Pressed::Selected(_), _)) => self.stats.selected += 1,
            Ok((Pressed::RulerPoint, _)) => {
                if let Some(h) = hit {
                    if self.ruler.click(h.dir, h.height_m) {
                        match self.ruler {
                            RulerState::Anchored { .. } => {
                                self.ruler_profile = None;
                                self.panels.ruler_scrub = None;
                                self.session.set_status("Point A anchored — click point B to measure");
                            }
                            RulerState::Measured { start, end } => {
                                self.ruler_rubber_profile = None;
                                let profile = TransectProfile::sample(
                                    start,
                                    end,
                                    self.radius_m,
                                    ruler::DEFAULT_TRANSECT_SAMPLES,
                                    ruler::HEIGHTFIELD_SLOPE_LIMIT_DEG,
                                    &|d| field.height(d),
                                );
                                self.session.set_status(profile.callout_label());
                                self.ruler_profile = Some((field.item_revision(), start, end, profile));
                            }
                            RulerState::Idle => {}
                        }
                    } else {
                        self.session.set_status("click a distinct second point for the transect");
                    }
                }
            }
            Ok(_) => {}
            Err(e) => self.note(Err(e)),
        }
    }

    /// The pointer moved with the primary button down.
    pub fn moved(&mut self, camera: &Camera, viewport: Viewport, cursor: [f64; 2], limits: &PickLimits, field: &dyn HeightField) {
        if !self.on || (self.session.dragging().is_none() && self.session.stroke_in_progress().is_none()) {
            return;
        }
        let hit = Self::hit_at(camera, viewport, cursor, limits, field);
        let (shown, handles, mpp) = (self.shown.clone(), self.handles.clone(), self.height_mpp(camera, viewport));
        let v = PointerView { cursor, hit, shown: &shown, handles: &handles, metres_per_pixel: mpp };
        match self.interaction.moved(&mut self.session, &v) {
            Ok(a) => self.affected.extend(a),
            Err(e) => self.note(Err(e)),
        }
    }

    /// The primary button went up.
    pub fn release(&mut self) {
        match self.interaction.release(&mut self.session) {
            Ok(Some(a)) => {
                self.stats.dragged += 1;
                self.affected.extend(a);
            }
            Ok(None) => {}
            Err(e) => self.note(Err(e)),
        }
    }

    /// The window lost the focus or a drag was abandoned.
    pub fn cancel_drag(&mut self) {
        match self.interaction.cancel(&mut self.session) {
            Ok(Some(a)) => self.affected.extend(a),
            Ok(None) => {}
            Err(e) => self.note(Err(e)),
        }
    }

    /// A key of the editor mode.
    pub fn key(&mut self, k: EditKey) {
        if !self.on {
            return;
        }
        match k {
            EditKey::Tool(n) => self.apply(vec![Event::Tool(tool_number(n))]),
            EditKey::Undo => self.apply(vec![Event::Undo]),
            EditKey::Redo => self.apply(vec![Event::Redo]),
            EditKey::Delete => self.apply(vec![Event::Delete]),
            EditKey::Help => self.apply(vec![Event::ToggleHelp]),
            EditKey::Finish => match self.session.finish_draft() {
                Ok((_, affected)) => {
                    self.stats.placed += 1;
                    self.affected.extend(affected);
                }
                Err(e) => self.note(Err(e)),
            },
            EditKey::Back => {
                if self.session.undo_draft_point().is_err() {
                    self.session.set_status("no point to take back (Delete deletes the selected edit)");
                }
            }
            EditKey::Escape => {
                if self.session.dragging().is_some() || self.session.stroke_in_progress().is_some() {
                    self.cancel_drag();
                } else if self.regions.placing.is_some() {
                    self.regions.placing = None;
                    self.session.set_status("placing the region box cancelled");
                } else if !self.session.draft().is_empty() {
                    self.session.cancel_draft();
                } else if !self.ruler.is_idle() {
                    self.clear_ruler();
                    self.session.set_status("ruler cleared");
                } else if self.session.tool() != &Tool::Select {
                    self.session.set_tool(Tool::Select);
                } else {
                    self.session.deselect();
                }
            }
        }
    }

    /// What the panels asked for.
    pub fn apply(&mut self, events: Vec<Event>) {
        for e in events {
            match e {
                Event::Tool(t) => self.session.set_tool(t),
                Event::Select(id) => {
                    self.session.select(id);
                    self.stats.selected += 1;
                    self.rebuild_materials_view();
                }
                Event::FlyTo(id) => {
                    self.session.select(id);
                    self.fly = Some(id);
                    self.rebuild_materials_view();
                }
                Event::Deselect => {
                    self.session.deselect();
                    self.rebuild_materials_view();
                }
                Event::Undo => match self.session.undo() {
                    Ok(Some(a)) => {
                        self.stats.undone += 1;
                        self.affected.extend(a);
                    }
                    Ok(None) => self.session.set_status("nothing to undo"),
                    Err(e) => self.note(Err(e)),
                },
                Event::Redo => match self.session.redo() {
                    Ok(Some(a)) => {
                        self.stats.redone += 1;
                        self.affected.extend(a);
                    }
                    Ok(None) => self.session.set_status("nothing to redo"),
                    Err(e) => self.note(Err(e)),
                },
                Event::Delete => match self.session.delete_selected() {
                    Ok(a) => {
                        self.stats.deleted += 1;
                        self.affected.extend(a);
                    }
                    Err(e) => self.note(Err(e)),
                },
                Event::Param { key, text } => match self.session.set_param_text(&key, &text) {
                    Ok(a) => {
                        self.stats.typed += 1;
                        self.affected.extend(a);
                    }
                    Err(e) => self.note(Err(e)),
                },
                Event::Rename(name) => match self.session.rename_selected(&name) {
                    Ok(a) => self.affected.extend(a),
                    Err(e) => self.note(Err(e)),
                },
                Event::ToggleHidden(id) => self.session.toggle_hidden(id),
                Event::Reduce(id) => match self.session.reduce_item(id) {
                    Ok((_, a)) => self.affected.extend(a),
                    Err(e) => self.note(Err(e)),
                },
                Event::Merge(id) => match self.session.merge_item(id) {
                    Ok((_, a)) => self.affected.extend(a),
                    Err(e) => self.note(Err(e)),
                },
                Event::DeleteItem(id) => {
                    self.session.select(id);
                    match self.session.delete_selected() {
                        Ok(a) => {
                            self.stats.deleted += 1;
                            self.affected.extend(a);
                        }
                        Err(e) => self.note(Err(e)),
                    }
                }
                Event::ToggleHelp => self.panels.help = !self.panels.help,
                Event::BrushRadius(text) => {
                    let r = parse_metres(&text).and_then(|v| self.session.set_brush_radius(v).map_err(|e| e.to_string()));
                    self.note(r.map_err(SessionError::Refused));
                }
                Event::BrushStrength(text) => {
                    let r = parse_metres(&text).and_then(|v| self.session.set_brush_strength(v).map_err(|e| e.to_string()));
                    self.note(r.map_err(SessionError::Refused));
                }
                // Empty or "auto": the terrain height under the start of each stroke.
                Event::BrushTarget(text) => {
                    let t = text.trim();
                    let value = if t.is_empty() || t.eq_ignore_ascii_case("auto") { Ok(None) } else { parse_metres(t).map(Some) };
                    let r = value.and_then(|v| self.session.set_brush_target(v).map_err(|e| e.to_string()));
                    self.note(r.map_err(SessionError::Refused));
                }
                Event::SurfaceType(index) => match self.session.set_surface_type(index) {
                    Ok(a) => {
                        self.affected.extend(a);
                        self.rebuild_materials_view();
                    }
                    Err(e) => self.note(Err(e)),
                },
                Event::Mask { inside, layer } => match self.session.set_mask(inside, layer.as_deref()) {
                    Ok(a) => self.affected.extend(a),
                    Err(e) => self.note(Err(e)),
                },
                Event::SaveBookmark { name } => match self.camera_pose {
                    None => {
                        self.stats.refused += 1;
                        self.session.set_status("camera pose is not ready yet");
                    }
                    Some(pose) => match self.bookmarks.add_from_pose(&name, &pose, self.last_altitude_m, None) {
                        Ok(id) => {
                            let saved_name = self.bookmarks.get(id).map(|b| b.name.clone()).unwrap_or_default();
                            if self.save_bookmarks() {
                                self.session.set_status(format!("saved site '{saved_name}'"));
                            }
                            self.rebuild_sites_view();
                        }
                        Err(why) => {
                            self.stats.refused += 1;
                            self.session.set_status(why);
                        }
                    },
                },
                Event::JumpBookmark(id) => match self.bookmarks.get(id) {
                    Some(b) => {
                        self.pending_jump = Some(PendingJump::Geo {
                            lat_deg: b.lat_deg,
                            lon_deg: b.lon_deg,
                            altitude_m: b.altitude_m,
                            yaw_deg: b.yaw_deg,
                            pitch_deg: b.pitch_deg,
                        });
                        self.session.set_status(format!("jumped to '{}'", b.name));
                    }
                    None => {
                        self.stats.refused += 1;
                        self.session.set_status(format!("bookmark {id} was not found"));
                    }
                },
                Event::RenameBookmark { id, name } => match self.bookmarks.rename(id, &name) {
                    Ok(()) => {
                        let _ = self.save_bookmarks();
                        self.rebuild_sites_view();
                    }
                    Err(why) => {
                        self.stats.refused += 1;
                        self.session.set_status(why);
                    }
                },
                Event::DeleteBookmark(id) => {
                    if self.bookmarks.remove(id) {
                        if self.save_bookmarks() {
                            self.session.set_status("deleted site bookmark");
                        }
                        self.rebuild_sites_view();
                    }
                }
                Event::PlaceRegion { name } => {
                    self.regions.placing = Some(Placing::New(name));
                    self.session.set_status("click the ground to place the box (Esc cancels)");
                }
                Event::RegionSize { width, height } => {
                    let side = |x: u32| x.clamp(planet_cache::regions_file::MIN_TILES, planet_cache::regions_file::MAX_TILES);
                    self.regions.size = (side(width), side(height));
                }
                Event::MoveRegion(name) => {
                    self.regions.selected = Some(name.clone());
                    self.regions.placing = Some(Placing::Move(name));
                    self.session.set_status("click the ground to move the box (Esc cancels)");
                }
                Event::SelectRegion(name) => {
                    self.regions.selected = Some(name);
                    self.rebuild_world_view();
                }
                Event::FlyToRegion(name) => match self.regions.centre_geo(&name, self.radius_m) {
                    Some((lat_deg, lon_deg, altitude_m)) => {
                        self.regions.selected = Some(name.clone());
                        self.pending_jump = Some(PendingJump::Geo { lat_deg, lon_deg, altitude_m, yaw_deg: 0.0, pitch_deg: -60.0 });
                        self.session.set_status(format!("flying to region '{name}'"));
                        self.rebuild_world_view();
                    }
                    None => {
                        self.stats.refused += 1;
                        self.session.set_status(format!("no box '{name}'"));
                    }
                },
                Event::ResizeRegion { name, width, height } => match self.regions.resize(&name, width, height) {
                    Ok(()) => {
                        self.session.set_status(format!("region '{name}' is {width} x {height} L tiles"));
                        self.rebuild_world_view();
                    }
                    Err(why) => {
                        self.stats.refused += 1;
                        self.session.set_status(why);
                    }
                },
                Event::DeleteRegion(name) => match self.regions.delete(&name) {
                    Ok(()) => {
                        self.session.set_status(format!("region '{name}' deleted"));
                        self.rebuild_world_view();
                    }
                    Err(why) => {
                        self.stats.refused += 1;
                        self.session.set_status(why);
                    }
                },
                Event::OpenRegion(name)
                    if {
                        let id = self.regions.inputs_for(self.session.editor().definition());
                        id.and_then(|id| self.regions.state_of(&name, id)) != Some(planet_cache::regions_file::RegionState::Ready)
                    } =>
                {
                    self.session.set_status(format!("region '{name}' is not ready: bake it first (cargo xtask bake-region --name {name})"));
                }
                Event::OpenRegion(name) => match self.regions.open_command(&name) {
                    // The world is built once at the start: a ready box reopens by its command (the sprint's park path, VIEW-069).
                    Ok(cmd) => {
                        println!("open region '{name}': {cmd}");
                        self.session.set_status(format!("to open '{name}', run (copied to the clipboard): {cmd}"));
                        self.region_open = Some(cmd);
                    }
                    Err(why) => self.session.set_status(why),
                },
                Event::JumpCoords(text) => match parse_jump_target(&text) {
                    Ok(t) => {
                        self.pending_jump = Some(PendingJump::Geo {
                            lat_deg: t.lat_deg,
                            lon_deg: t.lon_deg,
                            altitude_m: t.altitude_m,
                            yaw_deg: t.yaw_deg,
                            pitch_deg: t.pitch_deg,
                        });
                        self.session.set_status(format!("jumped to {}", t.site_arg()));
                    }
                    Err(why) => {
                        self.stats.refused += 1;
                        self.session.set_status(why);
                    }
                },
                Event::CaptureRepro => {
                    self.capture_repro = true;
                }
                Event::RefreshRepros => {
                    self.refresh_repros();
                }
                Event::JumpRepro(index) => match self.repros.entries.get(index) {
                    Some(entry) => {
                        self.pending_jump = Some(PendingJump::Pose(entry.free_pose()));
                        self.session.set_status(format!("jumped to {}.bundle", entry.stem));
                    }
                    None => {
                        self.stats.refused += 1;
                        self.session.set_status("repro entry no longer available");
                    }
                },
                Event::BookmarkRepro(index) => match self.repros.entries.get(index).cloned() {
                    Some(entry) => {
                        let bm = entry.to_bookmark(0, 0.0);
                        match self.bookmarks.insert(bm) {
                            Ok(id) => {
                                let name = self.bookmarks.get(id).map(|b| b.name.clone()).unwrap_or_default();
                                if self.save_bookmarks() {
                                    self.session.set_status(format!("bookmarked '{name}' from repro"));
                                }
                                self.rebuild_sites_view();
                            }
                            Err(why) => {
                                self.stats.refused += 1;
                                self.session.set_status(why);
                            }
                        }
                    }
                    None => {
                        self.stats.refused += 1;
                        self.session.set_status("repro entry no longer available");
                    }
                },
                Event::SwapRuler => {
                    if self.ruler.swap() {
                        self.ruler_profile = None;
                        self.panels.ruler_scrub = None;
                        self.session.set_status("ruler A and B swapped");
                    }
                }
                Event::ClearRuler => {
                    self.clear_ruler();
                    self.session.set_status("ruler cleared");
                }
                Event::MaterialToggleOn(on) => {
                    let before = self.material_snapshot();
                    self.material_look.set_on(on);
                    self.material_history.record(before);
                    self.look_changed = true;
                    self.material_status.clear();
                    self.rebuild_materials_view();
                }
                Event::MaterialSetFallback { albedo, roughness } => {
                    let before = self.material_snapshot();
                    let (_, _, pbr) = self.material_look.fallback();
                    match self.material_look.set_fallback(
                        [f64::from(albedo[0]), f64::from(albedo[1]), f64::from(albedo[2])],
                        f64::from(roughness),
                        pbr,
                    ) {
                        Ok(()) => {
                            self.material_history.record_coalesced(before, 0x0100_0000);
                            self.look_changed = true;
                            self.material_status.clear();
                        }
                        Err(msg) => self.material_status = msg,
                    }
                    self.rebuild_materials_view();
                }
                Event::MaterialSetAlbedo { id, albedo } => {
                    let before = self.material_snapshot();
                    match self.material_look.set_albedo(id, [f64::from(albedo[0]), f64::from(albedo[1]), f64::from(albedo[2])]) {
                        Ok(()) => {
                            self.material_history.record_coalesced(before, 0x0200_0000 | u64::from(id));
                            self.look_changed = true;
                            self.material_status.clear();
                        }
                        Err(msg) => self.material_status = msg,
                    }
                    self.rebuild_materials_view();
                }
                Event::MaterialSetRoughness { id, roughness } => {
                    let before = self.material_snapshot();
                    match self.material_look.set_roughness(id, f64::from(roughness)) {
                        Ok(()) => {
                            self.material_history.record_coalesced(before, 0x0300_0000 | u64::from(id));
                            self.look_changed = true;
                            self.material_status.clear();
                        }
                        Err(msg) => self.material_status = msg,
                    }
                    self.rebuild_materials_view();
                }
                Event::MaterialSetF0 { id, f0 } => {
                    let before = self.material_snapshot();
                    match self.material_look.set_f0(id, f64::from(f0)) {
                        Ok(()) => {
                            self.material_history.record_coalesced(before, 0x0400_0000 | u64::from(id));
                            self.look_changed = true;
                            self.material_status.clear();
                        }
                        Err(msg) => self.material_status = msg,
                    }
                    self.rebuild_materials_view();
                }
                Event::MaterialSetMetallic { id, metallic } => {
                    let before = self.material_snapshot();
                    match self.material_look.set_metallic(id, f64::from(metallic)) {
                        Ok(()) => {
                            self.material_history.record_coalesced(before, 0x0500_0000 | u64::from(id));
                            self.look_changed = true;
                            self.material_status.clear();
                        }
                        Err(msg) => self.material_status = msg,
                    }
                    self.rebuild_materials_view();
                }
                Event::MaterialSetTextureSet { id, set } => {
                    let before = self.material_snapshot();
                    match self.material_look.set_texture_set(id, set.as_deref()) {
                        Ok(()) => {
                            self.material_history.record(before);
                            self.look_changed = true;
                            self.material_status.clear();
                        }
                        Err(msg) => self.material_status = msg,
                    }
                    self.rebuild_materials_view();
                }
                Event::MaterialReset(id) => {
                    let before = self.material_snapshot();
                    self.material_look.reset_material(id);
                    self.material_history.record(before);
                    self.look_changed = true;
                    self.material_status.clear();
                    self.rebuild_materials_view();
                }
                Event::MaterialResetAll => {
                    let before = self.material_snapshot();
                    self.material_look.reset_all();
                    self.material_history.record(before);
                    self.look_changed = true;
                    self.material_status.clear();
                    self.rebuild_materials_view();
                }
                Event::MaterialAdd { name, role } => {
                    let before = self.material_snapshot();
                    match add_material(self.material_curves.table(), &name, role)
                        .and_then(|(next, id)| self.material_curves.replace_table(next).map(|()| id))
                    {
                        Ok(new_id) => {
                            self.material_history.record(before);
                            self.panels.selected_material = Some(new_id);
                            self.material_status = format!("added material #{new_id} ({})", role.label());
                            self.apply_live_material_curve_change();
                        }
                        Err(msg) => {
                            self.material_status = msg;
                            self.rebuild_materials_view();
                        }
                    }
                }
                Event::MaterialClone(source_id) => {
                    let before = self.material_snapshot();
                    match clone_material(self.material_curves.table(), source_id)
                        .and_then(|(next, new_id)| self.material_curves.replace_table(next).map(|()| new_id))
                    {
                        Ok(new_id) => {
                            self.material_history.record(before);
                            let _ = self.material_look.copy_material_appearance(source_id, new_id);
                            self.look_changed = true;
                            self.panels.selected_material = Some(new_id);
                            self.material_status = format!("cloned material #{source_id} -> #{new_id}");
                            self.apply_live_material_curve_change();
                        }
                        Err(msg) => {
                            self.material_status = msg;
                            self.rebuild_materials_view();
                        }
                    }
                }
                Event::MaterialDelete(id) => {
                    let before = self.material_snapshot();
                    match delete_material(self.material_curves.table(), id).and_then(|next| self.material_curves.replace_table(next)) {
                        Ok(()) => {
                            self.material_history.record(before);
                            self.material_look.remove_material_appearance(id);
                            self.look_changed = true;
                            if self.panels.selected_material == Some(id) {
                                self.panels.selected_material = self.material_curves.table().materials.first().map(|(m, _)| *m);
                            }
                            self.material_status = format!("deleted material #{id}");
                            self.apply_live_material_curve_change();
                        }
                        Err(msg) => {
                            self.material_status = msg;
                            self.rebuild_materials_view();
                        }
                    }
                }
                Event::MaterialUndo => {
                    let current = self.material_snapshot();
                    if let Some(prev) = self.material_history.undo(current) {
                        if let Err(msg) = self.material_curves.replace_table(prev.table) {
                            self.material_status = msg;
                            self.rebuild_materials_view();
                        } else {
                            self.material_look.restore_file(prev.look);
                            self.look_changed = true;
                            self.material_status = "undid material edit".to_string();
                            self.apply_live_material_curve_change();
                        }
                    }
                }
                Event::MaterialRedo => {
                    let current = self.material_snapshot();
                    if let Some(next) = self.material_history.redo(current) {
                        if let Err(msg) = self.material_curves.replace_table(next.table) {
                            self.material_status = msg;
                            self.rebuild_materials_view();
                        } else {
                            self.material_look.restore_file(next.look);
                            self.look_changed = true;
                            self.material_status = "redid material edit".to_string();
                            self.apply_live_material_curve_change();
                        }
                    }
                }
                Event::MaterialSaveLook => {
                    match self.material_look.save() {
                        Ok(path) => {
                            self.look_saved = true;
                            self.material_status = format!("saved {}", path.display());
                            self.session.set_status(self.material_status.clone());
                        }
                        Err(msg) => self.material_status = msg,
                    }
                    self.rebuild_materials_view();
                }
                Event::CurveMaterialSetResponse { kind, entry_idx, response_idx, at, breakup } => {
                    let before = self.material_snapshot();
                    match self.material_curves.set_response(kind, entry_idx, response_idx, at, breakup) {
                        Ok(()) => {
                            let list_bit = match kind {
                                planet_editor::curve_studio::MaterialListKind::Substrate => 0u64,
                                planet_editor::curve_studio::MaterialListKind::Overlay => 1u64,
                            };
                            let tag = 0x1000_0000 | (list_bit << 20) | ((entry_idx as u64) << 8) | (response_idx as u64);
                            self.material_history.record_coalesced(before, tag);
                            self.apply_live_material_curve_change();
                        }
                        Err(msg) => {
                            self.curve_status = msg;
                            self.rebuild_materials_view();
                        }
                    }
                }
                Event::CurveMaterialAddResponse { kind, entry_idx, channel } => {
                    let before = self.material_snapshot();
                    let at = material_axis_spec(channel).map_or([0.0, 0.25, 0.75, 1.0], |s| {
                        let [lo, hi] = s.default_range;
                        let span = (hi - lo).max(1e-6);
                        [lo + 0.15 * span, lo + 0.30 * span, lo + 0.70 * span, lo + 0.85 * span]
                    });
                    match self.material_curves.add_response(kind, entry_idx, channel, at, 0.0) {
                        Ok(new_idx) => {
                            self.material_history.record(before);
                            self.panels.curve_mat_response = new_idx;
                            self.apply_live_material_curve_change();
                        }
                        Err(msg) => {
                            self.curve_status = msg;
                            self.rebuild_materials_view();
                        }
                    }
                }
                Event::CurveMaterialRemoveResponse { kind, entry_idx, response_idx } => {
                    let before = self.material_snapshot();
                    match self.material_curves.remove_response(kind, entry_idx, response_idx) {
                        Ok(()) => {
                            self.material_history.record(before);
                            self.panels.curve_mat_response = self.panels.curve_mat_response.saturating_sub(1);
                            self.apply_live_material_curve_change();
                        }
                        Err(msg) => {
                            self.curve_status = msg;
                            self.rebuild_materials_view();
                        }
                    }
                }
                Event::CurveMaterialReset => {
                    let before = self.material_snapshot();
                    self.material_curves.reset();
                    self.material_history.record(before);
                    self.apply_live_material_curve_change();
                }
                Event::CurveMaterialSaveWorld => {
                    if let Some(path) = self.world_path.clone() {
                        let table = self.material_curves.table().clone();
                        match crate::worldload::save_world_surface_material(&path, BodyId::PLANET, table.clone()) {
                            Ok(()) => {
                                self.material_curves.sync_external(table);
                                self.world_saved = true;
                                self.curve_status = format!("saved [surface_material.0] to {}", path.display());
                                self.session.set_status(self.curve_status.clone());
                            }
                            Err(msg) => self.curve_status = msg,
                        }
                    } else {
                        self.curve_status = "no --world file to save to (use Copy TOML)".to_string();
                    }
                    self.rebuild_materials_view();
                }
                Event::CurveReliefLoadEarth => {
                    self.relief_curves = Some(ReliefCurveStudio::new(earth_relief_table()));
                    self.relief_is_sample = false;
                    self.panels.curve_relief_recipe = 0;
                    self.apply_live_relief_change(Some("loaded Earth [relief.0] defaults (rebuilding visible tiles)".to_string()));
                }
                Event::CurveReliefLoadSample => {
                    self.relief_curves = Some(ReliefCurveStudio::new(sample_relief_table()));
                    self.relief_is_sample = true;
                    self.panels.curve_relief_recipe = 0;
                    self.apply_live_relief_change(Some("loaded sample [relief.0] table (rebuilding visible tiles)".to_string()));
                }
                Event::CurveReliefSetBlendPower(power) => match self.relief_curves.as_mut() {
                    Some(studio) => match studio.set_blend_power(power) {
                        Ok(()) => self.apply_live_relief_change(None),
                        Err(msg) => {
                            self.curve_status = msg;
                            self.rebuild_materials_view();
                        }
                    },
                    None => {
                        self.curve_status = "no relief table loaded".to_string();
                        self.rebuild_materials_view();
                    }
                },
                Event::CurveReliefSetWhen { recipe_idx, driver, at } => match self.relief_curves.as_mut() {
                    Some(studio) => match studio.set_when_trapezoid(recipe_idx, driver, at) {
                        Ok(()) => self.apply_live_relief_change(None),
                        Err(msg) => {
                            self.curve_status = msg;
                            self.rebuild_materials_view();
                        }
                    },
                    None => {
                        self.curve_status = "no relief table loaded".to_string();
                        self.rebuild_materials_view();
                    }
                },
                Event::CurveReliefRemoveWhen { recipe_idx, driver } => match self.relief_curves.as_mut() {
                    Some(studio) => match studio.remove_when_trapezoid(recipe_idx, &driver) {
                        Ok(()) => self.apply_live_relief_change(None),
                        Err(msg) => {
                            self.curve_status = msg;
                            self.rebuild_materials_view();
                        }
                    },
                    None => {
                        self.curve_status = "no relief table loaded".to_string();
                        self.rebuild_materials_view();
                    }
                },
                Event::CurveReliefSetWhenBreakup { recipe_idx, driver, gain } => match self.relief_curves.as_mut() {
                    Some(studio) => match studio.set_when_breakup(recipe_idx, driver, gain) {
                        Ok(()) => self.apply_live_relief_change(None),
                        Err(msg) => {
                            self.curve_status = msg;
                            self.rebuild_materials_view();
                        }
                    },
                    None => {
                        self.curve_status = "no relief table loaded".to_string();
                        self.rebuild_materials_view();
                    }
                },
                Event::CurveReliefSetResponseSlope { recipe_idx, at } => match self.relief_curves.as_mut() {
                    Some(studio) => match studio.set_response_slope(recipe_idx, at) {
                        Ok(()) => self.apply_live_relief_change(None),
                        Err(msg) => {
                            self.curve_status = msg;
                            self.rebuild_materials_view();
                        }
                    },
                    None => {
                        self.curve_status = "no relief table loaded".to_string();
                        self.rebuild_materials_view();
                    }
                },
                Event::CurveReliefSetResponseHeight { recipe_idx, at } => match self.relief_curves.as_mut() {
                    Some(studio) => match studio.set_response_height(recipe_idx, at) {
                        Ok(()) => self.apply_live_relief_change(None),
                        Err(msg) => {
                            self.curve_status = msg;
                            self.rebuild_materials_view();
                        }
                    },
                    None => {
                        self.curve_status = "no relief table loaded".to_string();
                        self.rebuild_materials_view();
                    }
                },
                Event::CurveReliefSetResponseBreakup { recipe_idx, slope_breakup, height_breakup } => match self.relief_curves.as_mut() {
                    Some(studio) => match studio.set_response_breakup(recipe_idx, slope_breakup, height_breakup) {
                        Ok(()) => self.apply_live_relief_change(None),
                        Err(msg) => {
                            self.curve_status = msg;
                            self.rebuild_materials_view();
                        }
                    },
                    None => {
                        self.curve_status = "no relief table loaded".to_string();
                        self.rebuild_materials_view();
                    }
                },
                Event::CurveReliefSetParams { recipe_idx, slope_floor, amplitude_m, slope_max_deg } => match self.relief_curves.as_mut() {
                    Some(studio) => match studio.set_recipe_params(recipe_idx, slope_floor, amplitude_m, slope_max_deg) {
                        Ok(()) => self.apply_live_relief_change(None),
                        Err(msg) => {
                            self.curve_status = msg;
                            self.rebuild_materials_view();
                        }
                    },
                    None => {
                        self.curve_status = "no relief table loaded".to_string();
                        self.rebuild_materials_view();
                    }
                },
                Event::CurveReliefSetNoiseTerms { recipe_idx, terms } => match self.relief_curves.as_mut() {
                    Some(studio) => match studio.set_noise_terms(recipe_idx, terms) {
                        Ok(()) => self.apply_live_relief_change(None),
                        Err(msg) => {
                            self.curve_status = msg;
                            self.rebuild_materials_view();
                        }
                    },
                    None => {
                        self.curve_status = "no relief table loaded".to_string();
                        self.rebuild_materials_view();
                    }
                },
                Event::CurveReliefSetStampTerms { recipe_idx, terms } => match self.relief_curves.as_mut() {
                    Some(studio) => match studio.set_stamp_terms(recipe_idx, terms) {
                        Ok(()) => self.apply_live_relief_change(None),
                        Err(msg) => {
                            self.curve_status = msg;
                            self.rebuild_materials_view();
                        }
                    },
                    None => {
                        self.curve_status = "no relief table loaded".to_string();
                        self.rebuild_materials_view();
                    }
                },
                Event::CurveReliefSetMethod { recipe_idx, method } => match self.relief_curves.as_mut() {
                    Some(studio) => match studio.set_recipe_method(recipe_idx, method) {
                        Ok(()) => self.apply_live_relief_change(None),
                        Err(msg) => {
                            self.curve_status = msg;
                            self.rebuild_materials_view();
                        }
                    },
                    None => {
                        self.curve_status = "no relief table loaded".to_string();
                        self.rebuild_materials_view();
                    }
                },
                Event::CurveReliefReset => {
                    if let Some(studio) = self.relief_curves.as_mut() {
                        studio.reset();
                        self.apply_live_relief_change(None);
                    } else {
                        self.rebuild_materials_view();
                    }
                }
                Event::CurveReliefSaveWorld => {
                    match (self.world_path.clone(), self.relief_curves.as_mut()) {
                        (Some(path), Some(studio)) => {
                            let table = studio.table().clone();
                            match crate::worldload::save_world_relief(&path, BodyId::PLANET, table.clone()) {
                                Ok(()) => {
                                    studio.sync_external(table);
                                    self.world_saved = true;
                                    self.relief_is_sample = false;
                                    self.curve_status = format!("saved [relief.0] to {} (live terrain updated)", path.display());
                                    self.session.set_status(self.curve_status.clone());
                                }
                                Err(msg) => self.curve_status = msg,
                            }
                        }
                        (None, _) => self.curve_status = "no --world file to save to (use Copy TOML)".to_string(),
                        (_, None) => self.curve_status = "no relief table loaded".to_string(),
                    }
                    self.rebuild_materials_view();
                }
                Event::RuleSetBias { surface_type, channel, bias } => {
                    let before = self.material_snapshot();
                    match self.material_curves.set_rule_bias(surface_type, channel, bias) {
                        Ok(()) => {
                            let tag = 0x2000_0000 | ((surface_type as u64) << 8) | (channel as u64);
                            self.material_history.record_coalesced(before, tag);
                            self.apply_live_material_curve_change();
                        }
                        Err(msg) => {
                            self.curve_status = msg;
                            self.rebuild_materials_view();
                        }
                    }
                }
                Event::RuleRemoveBias { surface_type, channel } => {
                    let before = self.material_snapshot();
                    match self.material_curves.remove_rule_bias(surface_type, channel) {
                        Ok(()) => {
                            self.material_history.record(before);
                            self.apply_live_material_curve_change();
                        }
                        Err(msg) => {
                            self.curve_status = msg;
                            self.rebuild_materials_view();
                        }
                    }
                }
                Event::RuleSetScale { surface_type, material_id, scale } => {
                    let before = self.material_snapshot();
                    match self.material_curves.set_rule_scale(surface_type, material_id, scale) {
                        Ok(()) => {
                            let tag = 0x3000_0000 | ((surface_type as u64) << 16) | u64::from(material_id);
                            self.material_history.record_coalesced(before, tag);
                            self.apply_live_material_curve_change();
                        }
                        Err(msg) => {
                            self.curve_status = msg;
                            self.rebuild_materials_view();
                        }
                    }
                }
                Event::RuleRemoveScale { surface_type, material_id } => {
                    let before = self.material_snapshot();
                    match self.material_curves.remove_rule_scale(surface_type, material_id) {
                        Ok(()) => {
                            self.material_history.record(before);
                            self.apply_live_material_curve_change();
                        }
                        Err(msg) => {
                            self.curve_status = msg;
                            self.rebuild_materials_view();
                        }
                    }
                }
                Event::RuleClear(surface_type) => {
                    let before = self.material_snapshot();
                    match self.material_curves.clear_rule(surface_type) {
                        Ok(()) => {
                            self.material_history.record(before);
                            self.apply_live_material_curve_change();
                        }
                        Err(msg) => {
                            self.curve_status = msg;
                            self.rebuild_materials_view();
                        }
                    }
                }
                Event::WorldSetSeed(seed) => {
                    self.world_explorer.set_seed(seed);
                    self.world_status.clear();
                    self.refresh_world_toml();
                    self.rebuild_world_view();
                }
                Event::WorldNextSeed => {
                    self.world_explorer.next_seed();
                    self.world_status.clear();
                    self.refresh_world_toml();
                    self.rebuild_world_view();
                }
                Event::WorldRerollSeed => {
                    self.world_explorer.reroll_seed();
                    self.world_status.clear();
                    self.refresh_world_toml();
                    self.rebuild_world_view();
                }
                Event::WorldSetRadiusM(radius_m) => {
                    match self.world_explorer.set_radius_m(radius_m) {
                        Ok(()) => {
                            self.world_status.clear();
                            self.refresh_world_toml();
                        }
                        Err(msg) => self.world_status = msg,
                    }
                    self.rebuild_world_view();
                }
                Event::WorldSetSeaLevelM(sea_level_m) => {
                    match self.world_explorer.set_sea_level_m(sea_level_m) {
                        Ok(()) => {
                            self.world_status.clear();
                            self.refresh_world_toml();
                        }
                        Err(msg) => self.world_status = msg,
                    }
                    self.rebuild_world_view();
                }
                Event::WorldSetSeaMinArea(frac) => {
                    match self.world_explorer.set_sea_min_area_fraction(frac) {
                        Ok(()) => {
                            self.world_status.clear();
                            self.refresh_world_toml();
                        }
                        Err(msg) => self.world_status = msg,
                    }
                    self.rebuild_world_view();
                }
                Event::WorldSetReliefScale(scale) => {
                    match self.world_explorer.set_relief_scale(scale) {
                        Ok(()) => {
                            self.world_status.clear();
                            self.refresh_world_toml();
                        }
                        Err(msg) => self.world_status = msg,
                    }
                    self.rebuild_world_view();
                }
                Event::WorldSetSite(site) => {
                    match self.world_explorer.set_site(site) {
                        Ok(()) => {
                            self.world_status.clear();
                            self.refresh_world_toml();
                        }
                        Err(msg) => self.world_status = msg,
                    }
                    self.rebuild_world_view();
                }
                Event::WorldReset => {
                    self.world_explorer.reset();
                    self.world_status.clear();
                    self.refresh_world_toml();
                    self.rebuild_world_view();
                }
                Event::WorldRefreshPreview => {
                    self.world_status.clear();
                    self.dispatch_world_preview();
                    self.rebuild_world_view();
                }
                Event::WorldSetViewport(vp) => {
                    match vp.validate() {
                        Ok(()) => {
                            self.world_viewport = vp;
                            self.world_status.clear();
                            if self.panels.tab == Tab::World {
                                self.dispatch_world_preview();
                            }
                        }
                        Err(msg) => self.world_status = msg,
                    }
                    self.rebuild_world_view();
                }
                Event::WorldSave => {
                    match self.world_explorer.save() {
                        Ok(path) => {
                            self.world_saved = true;
                            self.world_status = format!("saved {} (reopen to apply base changes)", path.display());
                            self.session.set_status(self.world_status.clone());
                            self.refresh_world_toml();
                        }
                        Err(msg) => self.world_status = msg,
                    }
                    self.rebuild_world_view();
                }
                Event::WorldClickMap { lat_deg, lon_deg } => {
                    if lat_deg.is_finite() && lon_deg.is_finite() {
                        let lat = lat_deg.clamp(-90.0, 90.0);
                        let lon = lon_deg.clamp(-180.0, 180.0);
                        self.pending_jump = Some(PendingJump::Geo {
                            lat_deg: lat,
                            lon_deg: lon,
                            altitude_m: self.last_altitude_m.max(25_000.0),
                            yaw_deg: 0.0,
                            pitch_deg: -60.0,
                        });
                        self.world_status = format!("flying to {lat:.2}°, {lon:.2}°");
                        self.session.set_status(self.world_status.clone());
                        self.rebuild_world_view();
                    }
                }
            }
        }
    }

    /// The camera pose that looks at an edit from the south, `2.5` outline radii away and `1.2` up (at least 150 m and 80 m), pitched
    /// down at it. `ground_m` is the height of the ground at a direction.
    pub fn fly_pose(&self, id: ItemId, ground_m: &dyn Fn(Vec3) -> f64) -> Option<FreePose> {
        let it = self.session.item(id)?;
        let dir = it.direction();
        let radius = shape::outline_radius_m(it);
        let (back, up) = ((2.5 * radius).max(150.0), (1.2 * radius).max(80.0));
        let from = shape::point_at(dir, 180.0, back, self.radius_m);
        let position = from * (self.radius_m + ground_m(dir).max(ground_m(from)) + up);
        let north = shape::tangent_frame(from).0;
        Some(FreePose::new(PlanetFixed(position), north, -libm::atan2(up, back)))
    }
}

/// The keys of the editor mode, for the usage text and the log: made from the key table (VIEW-055).
pub use planet_frame::keytable::EDIT_KEYS_HELP;

/// The first frame of the smoke run's editing script.
pub const SMOKE_FIRST_FRAME: u64 = 60;
/// The frames a smoke run with the editing script drives.
pub const SMOKE_EDIT_FRAMES: u64 = 90;
/// The steps in a row the camera must not have moved before the editing script starts.
pub const SMOKE_REST_FRAMES: u32 = 3;

impl EditRuntime {
    /// A pixel on the vertical line through the middle of the view where the mouse ray meets the surface, from the lower part up.
    fn surface_pixel(camera: &Camera, viewport: Viewport, limits: &PickLimits, field: &dyn HeightField) -> Option<[f64; 2]> {
        (1..=9)
            .rev()
            .map(|k| [viewport.width_px / 2.0, viewport.height_px * f64::from(k) / 10.0])
            .find(|c| Self::hit_at(camera, viewport, *c, limits, field).is_some())
    }

    /// One frame of the smoke run's editing script, driven through the same calls as the pointer and the keys: the mode on, a hill placed
    /// where the view meets the surface, its move handle dragged, a value typed, undo, redo, delete, undo. Frames other than the script's
    /// do nothing.
    pub fn smoke_step(
        &mut self,
        frame: u64,
        camera: &Camera,
        viewport: Viewport,
        limits: &PickLimits,
        field: &dyn HeightField,
    ) -> Result<(), String> {
        // The script starts once the camera has stood still for `SMOKE_REST_FRAMES` steps: on a fast adapter the wall-clock flight (a globe
        // flight that lands the free camera) is still moving at frame `SMOKE_FIRST_FRAME`, and a stamp placed in one view is off the next.
        self.smoke_rest = if self.smoke_last == Some(camera.position.0) { self.smoke_rest + 1 } else { 0 };
        self.smoke_last = Some(camera.position.0);
        if self.smoke_start.is_none() && frame >= SMOKE_FIRST_FRAME && self.smoke_rest >= SMOKE_REST_FRAMES {
            self.smoke_start = Some(frame);
        }
        let Some(start) = self.smoke_start else { return Ok(()) };
        // The script's own frame number: `SMOKE_FIRST_FRAME` at its start.
        let frame = frame - start + SMOKE_FIRST_FRAME;
        match frame {
            f if f == SMOKE_FIRST_FRAME => {
                if !self.on {
                    self.toggle();
                }
                self.key(EditKey::Tool(3));
            }
            f if f == SMOKE_FIRST_FRAME + 2 => {
                let c = Self::surface_pixel(camera, viewport, limits, field).ok_or("edit smoke: no pixel of the view meets the surface")?;
                self.press(camera, viewport, c, limits, field);
                self.release();
                if self.stats.placed == 0 {
                    return Err(format!("edit smoke: the click at {c:?} placed nothing ({})", self.session.status()));
                }
            }
            // The gate places the hill and sets its size: the drag of the handle is the editing smoke's, and a handle can be off the screen at a high site.
            f if self.gate && f == SMOKE_FIRST_FRAME + 4 => {}
            f if f == SMOKE_FIRST_FRAME + 4 => {
                let dbg = || {
                    let sel = self
                        .overlay
                        .iter()
                        .filter(|o| o.selected)
                        .map(|o| format!("{} handles {:?} centre {:?}", o.label, o.handles, o.centre))
                        .collect::<Vec<_>>();
                    format!(
                        "shown {} overlay {} selected {:?} camera alt {:.0} m, session selected {:?}",
                        self.shown.len(),
                        self.overlay.len(),
                        sel,
                        camera.position.0.length() - planet_core::EARTH_RADIUS_M,
                        self.session.selected()
                    )
                };
                let h = self
                    .handles
                    .iter()
                    .find(|(k, _)| *k == Handle::Move)
                    .map(|(_, p)| *p)
                    .ok_or_else(|| format!("edit smoke: the placed stamp has no move handle on the screen: {}", dbg()))?;
                // The whole gesture in one step: a window event between two frames (the focus moving to another test's window on a busy CI
                // runner, `Focused(false)` abandoning the drag) cannot cut it in two.
                self.press(camera, viewport, h, limits, field);
                if self.session.dragging().is_none() {
                    return Err(format!("edit smoke: the press at the move handle {h:?} did not start a drag ({})", self.session.status()));
                }
                self.moved(camera, viewport, [h[0] + 12.0, h[1]], limits, field);
                self.release();
            }
            // The gate keeps a large hill (400 m high, 400 m radius) on the ground and ends the script there.
            f if self.gate && f == SMOKE_FIRST_FRAME + 8 => {
                self.apply(vec![
                    Event::Param { key: "radius_m".to_string(), text: "400".to_string() },
                    Event::Param { key: "height_m".to_string(), text: "400".to_string() },
                ]);
                self.smoke_done = true;
            }
            f if f == SMOKE_FIRST_FRAME + 8 => self.apply(vec![Event::Param { key: "radius_m".to_string(), text: "300".to_string() }]),
            f if f == SMOKE_FIRST_FRAME + 10 => self.key(EditKey::Undo),
            f if f == SMOKE_FIRST_FRAME + 12 => self.key(EditKey::Redo),
            f if f == SMOKE_FIRST_FRAME + 14 => self.key(EditKey::Delete),
            f if f == SMOKE_FIRST_FRAME + 16 => {
                self.key(EditKey::Undo);
                self.smoke_done = true;
            }
            _ => {}
        }
        Ok(())
    }

    /// Whether the editing script has driven its last step (it starts only once the camera rests, so the run waits for it).
    pub fn smoke_finished(&self) -> bool {
        self.smoke_done
    }

    /// The verdict of the editing script: everything it drove happened and nothing was refused.
    pub fn smoke_verdict(&self) -> Result<(), String> {
        let s = &self.stats;
        if self.gate {
            return if s.placed >= 1 && s.refused == 0 && s.published >= 1 && self.edit_count() == 1 {
                Ok(())
            } else {
                Err(format!("edit gate: the hill was not placed and published: {}", self.summary()))
            };
        }
        let ok = s.placed >= 1
            && s.dragged >= 1
            && s.typed >= 1
            && s.undone >= 2
            && s.redone >= 1
            && s.deleted >= 1
            && s.refused == 0
            && s.shown_max >= 1
            && s.published >= 1;
        if ok && self.edit_count() == 1 {
            Ok(())
        } else {
            Err(format!("edit smoke: the script did not complete: {} (one edit expected, {} there)", self.summary(), self.edit_count()))
        }
    }

    /// The counts of the run, one line.
    pub fn summary(&self) -> String {
        let s = &self.stats;
        format!(
            "{} frames in the editor mode, {} placed, {} selected, {} dragged, {} typed, {} deleted, {} undone, {} redone, {} flights, {} refused, up to {} edits shown, {} tiles sent to refresh, {} definitions handed to the generator, {} previews set, {} previews ended on the exact tiles, up to {} nodes previewed",
            s.frames, s.placed, s.selected, s.dragged, s.typed, s.deleted, s.undone, s.redone, s.flights, s.refused, s.shown_max, s.refresh_tiles, s.published, s.previews, s.previews_ended, s.previewed_max
        )
    }
}

/// The tool a number key picks: 1 select, then the stamp kinds in the order of the rail (2 to 4), the line kinds (5 ridge, 6 channel)
/// and the region (7).
pub fn tool_number(n: usize) -> Tool {
    let stamps = STAMP_KINDS.len();
    match n {
        0 | 1 => Tool::Select,
        n if n < 2 + stamps => Tool::Stamp(STAMP_KINDS[n - 2].to_string()),
        n if n < 2 + stamps + LINE_KINDS.len() => Tool::Line(LINE_KINDS[n - 2 - stamps].to_string()),
        n if n == 2 + stamps + LINE_KINDS.len() => Tool::Region,
        // The brushes follow the region: raise, lower, smooth, flatten.
        n if (3 + stamps + LINE_KINDS.len()..3 + stamps + LINE_KINDS.len() + BrushKind::ALL.len()).contains(&n) => {
            Tool::Brush(BrushKind::ALL[n - 3 - stamps - LINE_KINDS.len()])
        }
        _ => Tool::Select,
    }
}

/// The status line of the editor mode in the window.
pub fn mode_status(e: &EditRuntime) -> String {
    match e.session.tool() {
        Tool::Select => "Select".to_string(),
        Tool::Stamp(k) => format!("Place {}", kind_title(k)),
        Tool::Line(k) => format!("Draw {}", kind_title(k)),
        Tool::Region => "Draw region".to_string(),
        Tool::Brush(k) => format!("Brush: {}", k.name()),
        Tool::Ruler => "Ruler".to_string(),
    }
}

/// A brush number after `lines` of wheel: 10 % a line, geometric, kept inside `range`.
pub fn wheel_value(current: f64, lines: f64, range: (f64, f64)) -> f64 {
    (current * libm::pow(1.1, lines)).clamp(range.0, range.1)
}

/// A length typed in metres (`250`, `1.2 km`) for the brush fields.
fn parse_metres(text: &str) -> Result<f64, String> {
    planet_editor::params::parse_value(text, planet_editor::params::Unit::Metres)
}

#[cfg(test)]
mod tests {
    use super::*;
    use planet_core::cube::TangentWarp;
    use planet_world_def::cells::cell_of;

    const R: f64 = 6_371_000.0;
    const VIEWPORT: Viewport = Viewport { width_px: 1000.0, height_px: 1000.0 };

    /// A bare sphere.
    struct Flat;

    impl HeightField for Flat {
        fn height(&self, _dir: Vec3) -> f64 {
            0.0
        }
        fn seed(&self) -> u64 {
            1
        }
        fn implementation_id(&self) -> &'static str {
            "flat-test"
        }
        fn version(&self) -> u32 {
            1
        }
        fn max_abs_height_m(&self) -> f64 {
            0.0
        }
    }

    fn unit(lat_deg: f64, lon_deg: f64) -> Vec3 {
        let (lat, lon) = (lat_deg.to_radians(), lon_deg.to_radians());
        Vec3::from_lat_lon(lat, lon)
    }

    fn above(dir: Vec3, altitude_m: f64) -> Camera {
        Camera::at_surface_point(
            PlanetFixed(dir * (R + altitude_m)),
            Vec3::new(0.0, 0.0, 1.0),
            std::f64::consts::FRAC_PI_2,
            std::f64::consts::FRAC_PI_3,
            1.0,
            1.0,
        )
    }

    fn runtime(items: Option<&PathBuf>) -> EditRuntime {
        let ids = IdMaker::new(Box::new(planet_editor::ids::FixedClock(1_760_000_000_000)), Box::new(planet_editor::ids::SeededEntropy(5)));
        EditRuntime::with_ids(WorldDefinition::single_planet(R, 7), R, items, Layout::default(), ids).unwrap()
    }

    const CENTRE: [f64; 2] = [500.0, 500.0];

    fn limits() -> PickLimits {
        PickLimits::new(R, 9_000.0)
    }

    fn frame(e: &mut EditRuntime, cam: &Camera, over_ui: bool) {
        let tiles = [TileId::from_direction(&TangentWarp, cam.position.0.normalized(), 8), cell_of(R, cam.position.0.normalized())];
        e.update(cam, VIEWPORT, &tiles, &Flat, &limits(), Pointer { cursor: CENTRE, over_ui });
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("planet-editwin-{tag}-{}-{:?}", std::process::id(), std::thread::current().id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    // spec: VIEW-041
    #[test]
    fn the_wheel_sets_the_brush_radius_in_geometric_steps_shift_the_strength_and_without_a_brush_it_is_left_alone() {
        let mut e = runtime(None);
        assert!(!e.wheel(1.0, false), "the mode is off: the wheel is not the editor's");
        e.toggle();
        assert!(!e.wheel(1.0, false), "no brush tool: the wheel zooms the overview as before");
        e.key(EditKey::Tool(8));
        let (r0, s0) = (e.session.brush_settings().radius_m, e.session.brush_settings().strength_m);
        assert!(e.wheel(1.0, false) && e.wheel(1.0, false));
        let b = e.session.brush_settings();
        assert!((b.radius_m - r0 * 1.21).abs() < 1e-9 && b.strength_m == s0, "two lines up are two steps of 10 %: {b:?}");
        assert!(e.wheel(-2.0, false));
        assert!((e.session.brush_settings().radius_m - r0).abs() < 1e-9, "and two lines down undo them");
        assert!(e.wheel(1.0, true));
        let b = e.session.brush_settings();
        assert!((b.strength_m - s0 * 1.1).abs() < 1e-9 && (b.radius_m - r0).abs() < 1e-9, "Shift: the strength");
        // The ends of the ranges hold; a wheel there is used up but changes nothing past the end.
        for _ in 0..200 {
            e.wheel(1.0, false);
        }
        assert_eq!(e.session.brush_settings().radius_m, planet_editor::brush::RADIUS_RANGE_M.1);
        assert_eq!(e.stats.refused, 0, "the wheel never asks for a value the brush refuses");
    }

    /// A field that counts its height reads and has an item revision to change.
    struct Counted {
        reads: std::sync::atomic::AtomicUsize,
        revision: std::sync::atomic::AtomicU64,
    }

    impl HeightField for Counted {
        fn height(&self, _dir: Vec3) -> f64 {
            self.reads.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            0.0
        }
        fn seed(&self) -> u64 {
            1
        }
        fn implementation_id(&self) -> &'static str {
            "counted-test"
        }
        fn version(&self) -> u32 {
            1
        }
        fn max_abs_height_m(&self) -> f64 {
            0.0
        }
        fn item_revision(&self) -> u64 {
            self.revision.load(std::sync::atomic::Ordering::Relaxed)
        }
    }

    // spec: VIEW-068
    #[test]
    fn a_held_handle_asks_the_worker_for_a_preview_that_is_drawn_and_gone_when_the_edit_is_committed_and_without_the_flag_nothing_runs() {
        let at = unit(47.2, 8.55);
        let cam = above(at, 3_000.0);
        // Without the flag: no worker, no ask, no preview, whatever is dragged.
        let mut off = runtime(None);
        off.toggle();
        off.key(EditKey::Tool(2));
        off.press(&cam, VIEWPORT, CENTRE, &limits(), &Flat);
        frame(&mut off, &cam, false);
        off.press(&cam, VIEWPORT, off.handles[0].1, &limits(), &Flat);
        frame(&mut off, &cam, false);
        assert!(off.preview_worker.is_none() && off.preview_asked.is_none() && off.preview_overlay().is_none());
        // With it: a held handle asks once for the stamps as they are, the answer is accepted, and it is drawn.
        let mut e = runtime(None);
        e.enable_preview_with(crate::previewjob::test_source(12));
        e.toggle();
        e.key(EditKey::Tool(2));
        e.press(&cam, VIEWPORT, CENTRE, &limits(), &Flat);
        frame(&mut e, &cam, false);
        assert!(e.preview_asked.is_none(), "nothing is held yet: nothing is asked");
        e.press(&cam, VIEWPORT, e.handles[0].1, &limits(), &Flat);
        assert!(e.session.dragging().is_some());
        frame(&mut e, &cam, false);
        assert!(e.preview_asked.is_some(), "the held handle asked for the stamps' preview");
        let started = std::time::Instant::now();
        while e.preview.current().is_none() && started.elapsed() < std::time::Duration::from_secs(30) {
            std::thread::sleep(std::time::Duration::from_millis(10));
            frame(&mut e, &cam, false);
        }
        assert!(e.preview.current().is_some(), "the worker answered within 30 s");
        assert!(e.preview_overlay().is_some(), "and the frame draws it");
        // The edit is committed: the preview is gone.
        e.release();
        assert!(!e.take_affected().is_empty());
        frame(&mut e, &cam, false);
        assert!(e.preview_overlay().is_none() && e.preview_asked.is_none());
    }

    // spec: VIEW-067
    #[test]
    fn the_level_1_preview_is_replaced_by_a_newer_one_dropped_when_stale_and_gone_when_an_edit_is_committed_or_undone() {
        use planet_editor::preview_overlay::PreviewData;
        let at = unit(47.2, 8.55);
        let cam = above(at, 3_000.0);
        let mut e = runtime(None);
        e.toggle();
        let data = |id: u64| PreviewData { id, lines: Vec::new(), trunk_cells: 0, changed_cells: 0 };
        let (t1, t2) = (e.submit_preview(), e.submit_preview());
        assert!(!e.accept_preview(t1, data(1)), "the result of the first ask arrives after the second: dropped");
        assert!(e.accept_preview(t2, data(2)));
        frame(&mut e, &cam, false);
        assert_eq!(e.preview_overlay().map(|p| p.id), Some(2), "the frame draws the accepted preview");
        // A brush stroke is committed: its places are to refresh, and the preview is gone.
        e.key(EditKey::Tool(8));
        e.press(&cam, VIEWPORT, CENTRE, &limits(), &Flat);
        e.moved(&cam, VIEWPORT, [CENTRE[0] + 60.0, CENTRE[1]], &limits(), &Flat);
        e.moved(&cam, VIEWPORT, [CENTRE[0] + 120.0, CENTRE[1]], &limits(), &Flat);
        e.release();
        assert!(!e.take_affected().is_empty());
        frame(&mut e, &cam, false);
        assert!(e.preview_overlay().is_none(), "committed: no preview over the ground any more");
        // A preview of the next edit, then an undo of the stroke.
        let t3 = e.submit_preview();
        assert!(e.accept_preview(t3, data(3)));
        e.key(EditKey::Undo);
        assert!(!e.take_affected().is_empty());
        frame(&mut e, &cam, false);
        assert!(e.preview_overlay().is_none(), "undone: the preview is gone too");
        assert!(!e.accept_preview(t3, data(3)), "and a result of an earlier ask no longer lands");
    }

    // spec: STRM-036
    #[test]
    fn a_put_an_undo_and_a_redo_each_hand_over_a_definition_whose_difference_is_the_stamps_place() {
        let mut e = runtime(None);
        e.toggle();
        let mut previous = std::sync::Arc::new(WorldDefinition::single_planet(R, 7));
        let mut places = |e: &mut EditRuntime| {
            let def = e.take_changed_definition().expect("the editor handed over a definition");
            let found: Vec<(u64, u64, u64, u64)> = def
                .item_changes_from(&previous)
                .into_iter()
                .map(|(d, r)| (d.x.to_bits(), d.y.to_bits(), d.z.to_bits(), r.to_bits()))
                .collect();
            previous = def;
            found
        };
        e.session.place("hill", unit(30.0, 40.0)).unwrap();
        let put = places(&mut e);
        assert_eq!(put.len(), 1, "a put gives the place of the stamp once");
        e.key(EditKey::Undo);
        assert_eq!(places(&mut e), put, "the undo gives the same place");
        e.key(EditKey::Redo);
        assert_eq!(places(&mut e), put, "the redo gives the same place");
    }

    // spec: VIEW-051
    #[test]
    fn the_outlines_read_the_ground_once_while_the_fields_items_are_the_same() {
        let mut e = runtime(None);
        e.toggle();
        let at = unit(30.0, 40.0);
        for k in 0..5 {
            e.session.place("hill", unit(30.0, 40.0 + 0.0005 * f64::from(k))).unwrap();
        }
        e.session.deselect();
        let field = Counted { reads: Default::default(), revision: std::sync::atomic::AtomicU64::new(7) };
        let cam = above(at, 400.0);
        let tiles = [TileId::from_direction(&TangentWarp, at, 8), cell_of(R, at)];
        let frame_with = |e: &mut EditRuntime, cam: &Camera| {
            let before = field.reads.load(std::sync::atomic::Ordering::Relaxed);
            e.update(cam, VIEWPORT, &tiles, &field, &limits(), Pointer { cursor: CENTRE, over_ui: true });
            field.reads.load(std::sync::atomic::Ordering::Relaxed) - before
        };
        let first = frame_with(&mut e, &cam);
        assert!(
            e.overlay().len() >= 5 && first >= 5,
            "the outlines read the ground at their edits: {first} reads for {} outlines",
            e.overlay().len()
        );
        // The camera moves, nothing else: the same ground, no read.
        assert_eq!(frame_with(&mut e, &above(at, 380.0)), 0, "the heights are kept");
        // The field's items change (an edit reached it): the ground is read again.
        field.revision.store(8, std::sync::atomic::Ordering::Relaxed);
        assert!(frame_with(&mut e, &cam) >= 5, "a new revision reads the ground again");
    }

    // spec: VIEW-061
    #[test]
    fn the_hover_pick_on_its_own_thread_never_holds_the_frame() {
        let at = unit(47.2, 8.55);
        let cam = above(at, 3_000.0);
        let mut e = runtime(None);
        e.toggle();
        // The pick blocks until it is released after the frames; had a frame waited for it, it would have given up first (an order, not
        // a time: the 10 s only ends a pick that is never released).
        let (release, wait) = std::sync::mpsc::channel::<()>();
        let wait = std::sync::Mutex::new(wait);
        let gave_up = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag = Arc::clone(&gave_up);
        e.set_hover_source(Arc::new(move |_, _| {
            if wait.lock().unwrap().recv_timeout(std::time::Duration::from_secs(10)).is_err() {
                flag.store(true, std::sync::atomic::Ordering::SeqCst);
            }
            None
        }));
        frame(&mut e, &cam, false);
        frame(&mut e, &cam, false);
        release.send(()).unwrap();
        assert!(!gave_up.load(std::sync::atomic::Ordering::SeqCst), "the pick gave up before the frames returned: a frame waited for it");
        // A click still picks on the spot, on the exact surface.
        let field = Flat;
        let hit = EditRuntime::hit_at(&cam, VIEWPORT, CENTRE, &limits(), &field);
        assert!(hit.is_some(), "a click reads the surface itself");
    }

    // spec: VIEW-047
    #[test]
    fn the_edits_over_the_capped_tiles_and_the_steep_brushes_are_the_problems_and_the_panels_events_run_the_fixes_as_commands() {
        use planet_editor::brush::{BrushStroke, BRUSH_KIND, BRUSH_LAYER};
        use planet_editor::polyline::GeoPoint;
        use planet_editor::problems::Issue;
        let at = unit(47.2, 8.55);
        let cam = above(at, 3_000.0);
        let mut e = runtime(None);
        e.toggle();
        let (hill, _) = e.session.place("hill", at).unwrap();
        frame(&mut e, &cam, false);
        assert!(e.panel_data("").problems.is_empty(), "no tile is held back, nothing is steep");
        // A tile of the last plan that is held back, over the hill: the hill is listed. A tile on the far side is not.
        e.set_capped_tiles(vec![TileId::from_direction(&TangentWarp, unit(-40.0, 100.0), 8)]);
        frame(&mut e, &cam, false);
        assert!(e.panel_data("").problems.is_empty(), "a capped tile elsewhere is no problem of the hill");
        e.set_capped_tiles(vec![TileId::from_direction(&TangentWarp, at, 8)]);
        frame(&mut e, &cam, false);
        let listed = e.panel_data("").problems.iter().map(|p| (p.row.id, p.issues.clone())).collect::<Vec<_>>();
        assert_eq!(listed, vec![(hill, vec![Issue::TilesCapped])]);
        e.set_capped_tiles(Vec::new());
        // A brush stacked too steep, filed without the guard: listed first; the panels' events reduce it, merge it and delete the hill.
        let (lat, lon) = (47.2f64, 8.55f64);
        let piece =
            BrushStroke { kind: BrushKind::Raise, radius_m: 100.0, strength_m: 5.0, target_m: None, points: vec![GeoPoint::new(lat, lon)] };
        let template = planet_editor::commands::NewItem {
            body: BodyId::PLANET,
            surface: planet_world_def::item::DEFAULT_SURFACE.to_string(),
            layer: BRUSH_LAYER.to_string(),
            priority: 0,
            kind: BRUSH_KIND.to_string(),
            anchor: planet_world_def::item::Anchor { latitude_deg: lat, longitude_deg: lon, height_m: 0.0, heading_deg: 0.0 },
            reach_m: 1.0,
            max_delta_m: 0.0,
            params: Default::default(),
            name: Some("Pile".into()),
            notes: None,
            points: Vec::new(),
            group: None,
            part: None,
            mask_layer: None,
            strokes: Vec::new(),
        };
        let mut open = Vec::new();
        for _ in 0..40 {
            let (touched, _) = e.session.editor_mut().add_stroke(template.clone(), &piece, &open).unwrap();
            open = touched;
        }
        let pile = open[0];
        frame(&mut e, &cam, false);
        let list = &e.panel_data("").problems;
        assert_eq!(list[0].row.id, pile);
        assert!(list[0].issues.contains(&Issue::TooSteep) && list[0].can_reduce && list[0].can_merge);
        let depth = e.session.editor().undo_depth();
        e.apply(vec![Event::Reduce(pile)]);
        assert_eq!(e.session.editor().undo_depth(), depth + 1, "one command");
        assert!(!e.session.steep_items().contains(&pile), "no longer too steep");
        assert!(!e.affected.is_empty(), "the places to refresh are reported");
        e.apply(vec![Event::Merge(pile)]);
        assert_eq!(e.session.editor().undo_depth(), depth + 2);
        assert_eq!(e.session.editor().item(pile).unwrap().strokes.len(), 1, "the stack is one stroke");
        e.apply(vec![Event::Merge(pile)]);
        assert_eq!(e.session.editor().undo_depth(), depth + 2, "nothing left to merge: refused, nothing changed");
        assert!(e.session.status().contains("overlap"), "{}", e.session.status());
        e.apply(vec![Event::DeleteItem(hill)]);
        assert!(e.session.editor().item(hill).is_none(), "the problem's Delete deletes that edit, not the selection");
        e.apply(vec![Event::Undo]);
        assert!(e.session.editor().item(hill).is_some(), "and one undo brings it back");
    }

    // spec: VIEW-035
    #[test]
    fn a_brush_is_picked_with_the_keys_paints_with_the_pointer_and_takes_its_numbers_from_the_panel() {
        let at = unit(47.2, 8.55);
        let cam = above(at, 3_000.0);
        let mut e = runtime(None);
        e.toggle();
        // 8 9 0 - are the brushes, in the order of the rail.
        for (key, name) in [(8, "raise"), (9, "lower"), (10, "smooth"), (11, "flatten")] {
            e.key(EditKey::Tool(key));
            assert_eq!(mode_status(&e), format!("Brush: {name}"));
        }
        // The numbers come from the panel's events, in metres; a bad one is said in the status line and changes nothing.
        e.apply(vec![Event::BrushRadius("250".into()), Event::BrushStrength("1.5 m".into()), Event::BrushTarget("900".into())]);
        let b = e.session.brush_settings();
        assert_eq!((b.radius_m, b.strength_m, b.target_m), (250.0, 1.5, Some(900.0)));
        let refused = e.stats.refused;
        e.apply(vec![Event::BrushRadius("9 km".into())]);
        assert_eq!((e.stats.refused, e.session.brush_settings().radius_m), (refused + 1, 250.0));
        e.apply(vec![Event::BrushTarget("auto".into())]);
        assert_eq!(e.session.brush_settings().target_m, None);
        assert!(e.panel_data("").brush.is_some(), "the panel shows the brush fields while a brush is on");
        // A drag paints: press, move, release is one stroke, one undo; Esc in the middle puts nothing.
        let drag = |e: &mut EditRuntime, to: [f64; 2]| {
            e.press(&cam, VIEWPORT, CENTRE, &limits(), &Flat);
            e.moved(&cam, VIEWPORT, [(CENTRE[0] + to[0]) / 2.0, (CENTRE[1] + to[1]) / 2.0], &limits(), &Flat);
            e.moved(&cam, VIEWPORT, to, &limits(), &Flat);
        };
        let target = [CENTRE[0] + 120.0, CENTRE[1]];
        drag(&mut e, target);
        assert!(e.session.stroke_in_progress().is_some());
        e.key(EditKey::Escape);
        assert!(e.session.stroke_in_progress().is_none() && e.session.editor().items().count() == 0);
        assert_eq!(e.session.tool(), &Tool::Brush(BrushKind::Flatten), "Esc ended the stroke, not the tool");
        drag(&mut e, target);
        e.release();
        let items: Vec<_> = e.session.editor().items().filter(|i| i.kind == "brush").collect();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].strokes.len(), 1);
        assert_eq!(items[0].strokes[0].target_m, Some(f64::from(0.0f32)), "the typed height was cleared: the flat ground under the start");
        assert!(!e.take_affected().is_empty(), "the tiles around the stroke are refreshed");
        e.key(EditKey::Undo);
        assert_eq!(e.session.editor().items().count(), 0);
    }

    // spec: VIEW-033
    #[test]
    fn the_surface_type_and_the_mask_of_a_region_and_the_width_of_a_line_come_from_the_panels_as_events() {
        let at = unit(47.2, 8.55);
        let cam = above(at, 3_000.0);
        let mut e = runtime(None);
        e.toggle();
        let draw = |e: &mut EditRuntime, tool: usize, pixels: &[[f64; 2]]| {
            e.key(EditKey::Tool(tool));
            for p in pixels {
                e.press(&cam, VIEWPORT, *p, &limits(), &Flat);
                e.release();
            }
            e.key(EditKey::Finish);
            e.session.selected().expect("drawn and selected")
        };
        let line = draw(&mut e, 5, &[CENTRE, [CENTRE[0] + 150.0, CENTRE[1]]]);
        let region = draw(
            &mut e,
            7,
            &[[CENTRE[0], CENTRE[1] + 100.0], [CENTRE[0] + 150.0, CENTRE[1] + 100.0], [CENTRE[0] + 75.0, CENTRE[1] + 200.0]],
        );
        assert_eq!(e.session.item(region).unwrap().kind, "region");
        // The panels' events reach the session: surface type, then the mask (inside, a layer that exists), then labelling again.
        e.apply(vec![Event::SurfaceType(4)]);
        assert_eq!(e.session.item(region).unwrap().params["surface_type"], 4.0);
        e.apply(vec![Event::Mask { inside: true, layer: Some("stamps".into()) }]);
        assert_eq!(e.session.item(region).unwrap().mask_layer.as_deref(), Some("stamps"));
        frame(&mut e, &cam, false);
        let d = e.panel_data("");
        assert!(d.inspector.unwrap().region.as_ref().unwrap().clips_inside);
        e.apply(vec![Event::Mask { inside: false, layer: None }]);
        assert_eq!(e.session.item(region).unwrap().mask_layer, None);
        // A refusal (no layer chosen) is said in the status line and changes nothing.
        let refused = e.stats.refused;
        e.apply(vec![Event::Mask { inside: true, layer: None }]);
        assert_eq!(e.stats.refused, refused + 1);
        assert!(e.session.status().contains("choose the layer"), "{}", e.session.status());
        // The typed half-width of the line is a parameter event like any other and reaches the line.
        e.session.select(line);
        e.apply(vec![Event::Param { key: "width_m".into(), text: "350".into() }]);
        assert_eq!(e.session.item(line).unwrap().params["width_m"], 350.0);
    }

    // spec: VIEW-031
    #[test]
    fn a_line_is_drawn_with_the_keys_and_the_pointer_edited_with_shift_and_ctrl_and_the_key_list_toggles() {
        let at = unit(47.2, 8.55);
        let cam = above(at, 3_000.0);
        let mut e = runtime(None);
        e.toggle();
        // The ridge tool (5): three clicks, 100 px apart, the draft is on the screen with the cursor as its rubber band.
        e.key(EditKey::Tool(5));
        assert_eq!(e.session.tool(), &Tool::Line("ridge".into()));
        assert!(e.session.status().contains("Enter finishes"), "{}", e.session.status());
        for p in [CENTRE, [CENTRE[0] + 100.0, CENTRE[1]], [CENTRE[0] + 100.0, CENTRE[1] + 100.0]] {
            e.press(&cam, VIEWPORT, p, &limits(), &Flat);
            e.release();
        }
        assert_eq!(e.session.draft().len(), 3);
        frame(&mut e, &cam, false);
        assert_eq!((e.draft.points.len(), e.draft.rubber), (3, Some(CENTRE)));
        assert!(e.draft.path.len() > 3 && e.draft.path.iter().all(Option::is_some));
        // Backspace takes the last point back; with no draft it does nothing (Delete deletes).
        e.key(EditKey::Back);
        assert_eq!(e.session.draft().len(), 2);
        e.press(&cam, VIEWPORT, [CENTRE[0] + 100.0, CENTRE[1] + 100.0], &limits(), &Flat);
        e.release();
        // Esc drops the draft first and keeps the tool; the second Esc leaves the tool.
        e.key(EditKey::Escape);
        assert_eq!((e.session.draft().len(), e.session.tool().clone()), (0, Tool::Line("ridge".into())));
        e.key(EditKey::Escape);
        assert_eq!(e.session.tool(), &Tool::Select);

        // Draw again and finish with Enter: one command, the line is selected, its handles are its points.
        e.key(EditKey::Tool(5));
        for p in [CENTRE, [CENTRE[0] + 100.0, CENTRE[1]], [CENTRE[0] + 100.0, CENTRE[1] + 100.0]] {
            e.press(&cam, VIEWPORT, p, &limits(), &Flat);
            e.release();
        }
        let depth = e.session.editor().undo_depth();
        e.key(EditKey::Finish);
        let id = e.session.selected().expect("the line is selected");
        assert_eq!((e.session.editor().undo_depth(), e.stats.placed, e.edit_count()), (depth + 1, 1, 1));
        assert!(!e.take_affected().is_empty());
        frame(&mut e, &cam, false);
        let line = e.overlay().iter().find(|o| o.id == id).unwrap();
        assert!(!line.closed && line.outline.len() > 3, "an open path, not a ring");
        assert_eq!(e.handles.iter().filter(|(h, _)| matches!(h, Handle::Point(_))).count(), 3);

        // Shift + click on the outline between points 0 and 1 adds a point; Ctrl + click on a point's handle removes it.
        let on_segment = [CENTRE[0] + 50.0, CENTRE[1]];
        e.press_with(&cam, VIEWPORT, on_segment, &limits(), &Flat, Mods { shift: true, ctrl: false });
        assert_eq!(e.session.item(id).unwrap().points.len(), 4);
        frame(&mut e, &cam, false);
        let h1 = e.handles.iter().find(|(h, _)| *h == Handle::Point(1)).unwrap().1;
        e.press_with(&cam, VIEWPORT, h1, &limits(), &Flat, Mods { shift: false, ctrl: true });
        assert_eq!(e.session.item(id).unwrap().points.len(), 3);
        assert_eq!(e.session.dragging(), None, "a Ctrl press removes, it does not start a drag");
        // Shift off the outline adds nothing and says so.
        e.press_with(&cam, VIEWPORT, [CENTRE[0] - 300.0, CENTRE[1] + 300.0], &limits(), &Flat, Mods { shift: true, ctrl: false });
        assert_eq!(e.session.item(id).unwrap().points.len(), 3);
        assert!(e.session.status().contains("not on the outline"), "{}", e.session.status());
        // A Ctrl press that finds no handle does nothing; with the ridge tool on it adds no draft point either.
        e.key(EditKey::Tool(5));
        e.press_with(&cam, VIEWPORT, [CENTRE[0] - 300.0, CENTRE[1] - 300.0], &limits(), &Flat, Mods { shift: false, ctrl: true });
        assert_eq!((e.session.draft().len(), e.session.item(id).unwrap().points.len()), (0, 3));
        assert!(e.session.status().contains("no point here"), "{}", e.session.status());
        // Shift with nothing selected says so; Shift and Ctrl together are a plain press (a draft point with the tool on).
        e.session.deselect();
        frame(&mut e, &cam, false);
        e.press_with(&cam, VIEWPORT, on_segment, &limits(), &Flat, Mods { shift: true, ctrl: false });
        assert!(e.session.status().contains("select a line or a region first"), "{}", e.session.status());
        e.press_with(&cam, VIEWPORT, on_segment, &limits(), &Flat, Mods { shift: true, ctrl: true });
        assert_eq!(e.session.draft().len(), 1, "tool {:?}, status {}", e.session.tool(), e.session.status());
        e.key(EditKey::Escape);
        e.key(EditKey::Escape);
        e.session.select(id);
        // A plain press on a point handle starts the drag as before.
        frame(&mut e, &cam, false);
        let h0 = e.handles[0].1;
        e.press(&cam, VIEWPORT, h0, &limits(), &Flat);
        assert!(matches!(e.session.dragging(), Some(Handle::Point(_))));
        e.key(EditKey::Escape);

        // Backspace with no draft deletes nothing: the line is still there and the status says what Delete is for.
        let before = e.edit_count();
        e.key(EditKey::Back);
        assert_eq!(e.edit_count(), before);
        assert!(e.session.status().contains("Delete deletes"), "{}", e.session.status());

        // The region tool (7), and a click that selects the line by its outline.
        e.key(EditKey::Tool(7));
        assert_eq!(e.session.tool(), &Tool::Region);
        e.key(EditKey::Escape);
        e.session.deselect();
        frame(&mut e, &cam, false);
        e.press(&cam, VIEWPORT, [CENTRE[0] + 100.0, CENTRE[1] + 50.0], &limits(), &Flat);
        e.release();
        assert_eq!(e.session.selected(), Some(id), "a click on the line selects it");

        // The key list.
        assert!(!e.panels.help);
        e.key(EditKey::Help);
        assert!(e.panels.help);
        e.key(EditKey::Help);
        assert!(!e.panels.help);
    }

    // spec: VIEW-022
    #[test]
    fn nothing_happens_until_the_mode_is_on_and_leaving_it_abandons_a_drag() {
        let at = unit(47.2, 8.55);
        let cam = above(at, 3_000.0);
        let mut e = runtime(None);
        e.key(EditKey::Tool(2));
        e.press(&cam, VIEWPORT, CENTRE, &limits(), &Flat);
        frame(&mut e, &cam, false);
        assert_eq!((e.edit_count(), e.stats, e.overlay().len()), (0, EditStats::default(), 0), "off: nothing is placed, counted or drawn");
        e.toggle();
        assert!(e.on);
        e.key(EditKey::Tool(2));
        e.press(&cam, VIEWPORT, CENTRE, &limits(), &Flat);
        frame(&mut e, &cam, false);
        e.press(&cam, VIEWPORT, e.handles[0].1, &limits(), &Flat);
        assert!(e.session.dragging().is_some(), "the move handle of the new stamp is held");
        e.moved(&cam, VIEWPORT, [CENTRE[0] + 30.0, CENTRE[1]], &limits(), &Flat);
        let before = e.session.editor().hash();
        e.toggle();
        assert!(!e.on && e.session.dragging().is_none(), "leaving the mode abandons the drag");
        assert_ne!(e.session.editor().hash(), before, "and the edit goes back");
        assert_eq!(e.session.editor().undo_depth(), 1, "only the placement is recorded");
        assert!(!e.take_affected().is_empty(), "the places of the abandoned drag are still to refresh");
    }

    // spec: VIEW-022
    #[test]
    fn a_stamp_is_placed_dragged_typed_undone_redone_and_deleted_by_the_pointer_and_the_keys() {
        let at = unit(47.2, 8.55);
        let cam = above(at, 3_000.0);
        let mut e = runtime(None);
        e.toggle();
        frame(&mut e, &cam, false);
        assert!(e.panel_data("").near.is_empty());
        // Place a hill with the stamp tool at the centre of the view.
        e.key(EditKey::Tool(3));
        assert_eq!(e.session.tool(), &Tool::Stamp("hill".into()));
        e.press(&cam, VIEWPORT, CENTRE, &limits(), &Flat);
        let placed = e.take_affected();
        assert_eq!((e.stats.placed, e.edit_count(), placed.len()), (1, 1, 1));
        let id = e.session.selected().expect("the new stamp is selected");
        assert!(e.session.item(id).unwrap().direction().dot(at) > 1.0 - 1e-9, "placed under the cursor");
        frame(&mut e, &cam, false);
        assert_eq!(e.overlay().len(), 1);
        let d = e.panel_data("view");
        assert_eq!(
            (d.edit_count, d.near.len(), d.inspector.is_some(), d.saved, d.view_status),
            (1, 1, true, "not saved (start with --items DIR)", "view")
        );
        assert_eq!(mode_status(&e), "Select");
        // Drag the move handle 60 pixels right: one command.
        let depth = e.session.editor().undo_depth();
        let handle = e.handles.iter().find(|(h, _)| *h == Handle::Move).unwrap().1;
        e.press(&cam, VIEWPORT, handle, &limits(), &Flat);
        assert_eq!(e.session.dragging(), Some(Handle::Move));
        let before = e.session.item(id).unwrap().direction();
        for k in 1..=6 {
            e.moved(&cam, VIEWPORT, [handle[0] + 10.0 * f64::from(k), handle[1]], &limits(), &Flat);
        }
        e.release();
        assert_eq!((e.stats.dragged, e.session.editor().undo_depth()), (1, depth + 1));
        let after = e.session.item(id).unwrap().direction();
        let moved_m = R * before.angle_to(after);
        let want = 60.0 * 3_000.0 * 2.0 * libm::tan(std::f64::consts::FRAC_PI_6) / 1000.0;
        assert!((moved_m - want).abs() < 0.03 * want, "60 px at 3 km up is {want} m, moved {moved_m}");
        assert!(!e.take_affected().is_empty());
        // A typed value, a refused one, and the status that says why.
        e.apply(vec![Event::Param { key: "radius_m".into(), text: "1.2 km".into() }]);
        assert_eq!((e.stats.typed, e.session.item(id).unwrap().reach_m), (1, 1_200.0));
        e.apply(vec![Event::Param { key: "radius_m".into(), text: "9 km".into() }]);
        assert_eq!(e.stats.refused, 1);
        assert!(e.session.status().contains("Radius must be between"), "{}", e.session.status());
        // Undo, redo, delete through the keys; the places to refresh come out.
        let _ = e.take_affected();
        e.key(EditKey::Undo);
        e.key(EditKey::Redo);
        e.key(EditKey::Delete);
        assert_eq!((e.stats.undone, e.stats.redone, e.stats.deleted, e.edit_count()), (1, 1, 1, 0));
        assert_eq!(e.take_affected().len(), 2 + 2 + 1, "undo and redo of a change have two places each, a delete one");
        e.key(EditKey::Undo);
        e.key(EditKey::Undo);
        e.key(EditKey::Undo);
        e.key(EditKey::Undo);
        e.key(EditKey::Undo);
        assert_eq!(e.edit_count(), 0, "everything undone");
        e.key(EditKey::Undo);
        assert!(e.session.status().contains("nothing to undo"));
    }

    // spec: VIEW-022
    #[test]
    fn a_press_selects_the_edit_under_it_and_escape_steps_back_one_thing_at_a_time() {
        let at = unit(47.2, 8.55);
        let cam = above(at, 3_000.0);
        let mut e = runtime(None);
        e.toggle();
        e.key(EditKey::Tool(2));
        e.press(&cam, VIEWPORT, CENTRE, &limits(), &Flat);
        let id = e.session.selected().unwrap();
        e.session.deselect();
        frame(&mut e, &cam, false);
        assert_eq!(e.session.hovered(), Some(id), "the cursor is over it");
        e.press(&cam, VIEWPORT, CENTRE, &limits(), &Flat);
        assert_eq!((e.session.selected(), e.stats.selected), (Some(id), 1));
        e.release();
        // Over a panel there is no hover.
        frame(&mut e, &cam, true);
        assert_eq!(e.session.hovered(), None);
        frame(&mut e, &cam, false);
        // Esc: a drag first, then the tool, then the selection.
        let h = e.handles[0].1;
        e.press(&cam, VIEWPORT, h, &limits(), &Flat);
        e.key(EditKey::Escape);
        assert!(e.session.dragging().is_none() && e.session.selected().is_some());
        e.key(EditKey::Tool(2));
        e.key(EditKey::Escape);
        assert_eq!((e.session.tool().clone(), e.session.selected()), (Tool::Select, Some(id)));
        e.key(EditKey::Escape);
        assert_eq!(e.session.selected(), None);
        assert_eq!(tool_number(0), Tool::Select);
        assert_eq!(tool_number(1), Tool::Select);
        assert_eq!(tool_number(2), Tool::Stamp("crater".into()));
        assert_eq!(tool_number(4), Tool::Stamp("plateau".into()));
        assert_eq!(tool_number(5), Tool::Line("ridge".into()));
        assert_eq!(tool_number(6), Tool::Line("channel".into()));
        assert_eq!(tool_number(7), Tool::Region);
        assert_eq!(tool_number(8), Tool::Brush(BrushKind::Raise));
        assert_eq!(tool_number(11), Tool::Brush(BrushKind::Flatten));
        assert_eq!(tool_number(12), Tool::Select);
    }

    // spec: VIEW-022
    #[test]
    fn a_double_click_or_fly_to_takes_the_camera_to_the_edit_looking_at_it() {
        let at = unit(47.2, 8.55);
        let cam = above(at, 3_000.0);
        let mut e = runtime(None);
        e.toggle();
        e.key(EditKey::Tool(4));
        e.press(&cam, VIEWPORT, CENTRE, &limits(), &Flat);
        let id = e.session.selected().unwrap();
        assert_eq!(e.take_fly(), None);
        e.apply(vec![Event::FlyTo(id)]);
        assert_eq!(e.take_fly(), Some(id));
        assert_eq!(e.take_fly(), None, "once");
        let pose = e.fly_pose(id, &|_| 0.0).unwrap();
        let item_pos = e.session.item(id).unwrap().direction() * R;
        let view = (item_pos - pose.position.0).normalized();
        let camera = pose.camera(std::f64::consts::FRAC_PI_3, 1.0, 1.0);
        assert!(camera.forward.dot(view) > 0.99, "the camera looks at the edit: {}", camera.forward.dot(view));
        let altitude = pose.position.0.length() - R;
        let radius = shape::outline_radius_m(e.session.item(id).unwrap());
        assert!((altitude - 1.2 * radius).abs() < 0.01 * radius, "{altitude} vs {radius}");
        assert!(e.fly_pose(12345, &|_| 0.0).is_none());
        // A small stamp is flown to from at least 150 m away and 80 m up.
        e.key(EditKey::Tool(3));
        e.session.set_tool(Tool::Stamp("hill".into()));
        let (hill, _) = e.session.place("hill", unit(10.0, 10.0)).unwrap();
        e.session
            .editor_mut()
            .change(hill, |it| {
                it.reach_m = 50.0;
            })
            .unwrap();
        let p = e.fly_pose(hill, &|_| 0.0).unwrap();
        assert!((p.position.0.length() - R - 80.0).abs() < 1.0);
    }

    // spec: VIEW-022
    #[test]
    fn the_edits_are_written_to_the_directory_and_come_back_when_it_is_opened_again() {
        let dir = temp_dir("items");
        let at = unit(47.2, 8.55);
        let cam = above(at, 3_000.0);
        let mut e = runtime(Some(&dir));
        assert!(e.panel_data("").saved.starts_with("saved in "));
        e.toggle();
        e.key(EditKey::Tool(2));
        e.press(&cam, VIEWPORT, CENTRE, &limits(), &Flat);
        let id = e.session.selected().unwrap();
        e.apply(vec![Event::Param { key: "depth_m".into(), text: "400".into() }]);
        let files: Vec<_> =
            std::fs::read_dir(dir.join("0")).unwrap().map(|f| f.unwrap().file_name().to_string_lossy().to_string()).collect();
        assert_eq!(files, [format!("{}.toml", planet_world_def::item::ulid_text(id))]);
        let hash = e.session.editor().hash();
        drop(e);
        let again = runtime(Some(&dir));
        assert_eq!(again.edit_count(), 1);
        assert_eq!(again.session.item(id).unwrap().params["depth_m"], 400.0);
        assert_eq!(again.session.editor().hash(), hash, "the definition is the same");
        assert!(again.session.status().contains("1 edits loaded"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    // spec: VIEW-022
    #[test]
    fn the_search_lists_the_planet_and_the_nearby_list_the_shown_edits() {
        let at = unit(47.2, 8.55);
        let cam = above(at, 3_000.0);
        let mut e = runtime(None);
        e.toggle();
        e.key(EditKey::Tool(2));
        e.press(&cam, VIEWPORT, CENTRE, &limits(), &Flat);
        e.session.place("plateau", unit(-30.0, 120.0)).unwrap();
        e.session.deselect();
        frame(&mut e, &cam, false);
        assert_eq!(e.panel_data("").near.len(), 1, "only the crater is in view");
        assert!(e.panel_data("").found.is_empty(), "no search yet");
        e.panels.query = "plateau".into();
        frame(&mut e, &cam, false);
        let found = &e.panel_data("").found;
        assert_eq!(found.len(), 1);
        assert!(found[0].distance_m > 1_000_000.0, "planet-wide, from the other side");
        e.panels.query.clear();
        e.panels.kind = Some("crater".into());
        frame(&mut e, &cam, false);
        assert_eq!(e.panel_data("").found.len(), 1);
        assert_eq!(e.stats.shown_max, 1);
    }

    // spec: VIEW-022
    #[test]
    fn the_smoke_script_places_drags_types_undoes_redoes_and_deletes_and_its_verdict_says_so() {
        let at = unit(47.2, 8.55);
        let cam = above(at, 3_000.0);
        let mut e = runtime(None);
        assert!(e.smoke_verdict().is_err(), "nothing driven yet");
        for f in 0..SMOKE_EDIT_FRAMES {
            // The window hands a changed definition to the generator at the start of each frame.
            if e.take_changed_definition().is_some() {
                let _ = e.refresh_tiles(&[]);
            }
            e.smoke_step(f, &cam, VIEWPORT, &limits(), &Flat).unwrap_or_else(|why| panic!("frame {f}: {why}"));
            frame(&mut e, &cam, false);
        }
        e.smoke_verdict().unwrap();
        let s = e.stats;
        assert_eq!((s.placed, s.dragged, s.typed, s.deleted, s.undone, s.redone, s.refused), (1, 1, 1, 1, 2, 1, 0));
        assert!(e.summary().contains("1 placed") && e.summary().contains("2 undone"));
        // The same script over a sky: no pixel meets the surface and the step says so.
        let sky = Camera::at_surface_point(
            PlanetFixed(at * (R + 3_000.0)),
            Vec3::new(0.0, 0.0, 1.0),
            std::f64::consts::FRAC_PI_2,
            std::f64::consts::FRAC_PI_3,
            1.0,
            1.0,
        );
        let away = Camera { forward: sky.forward * -1.0, ..sky };
        let mut e2 = runtime(None);
        // (The script starts once the camera has rested for `SMOKE_REST_FRAMES` steps.)
        let err =
            (SMOKE_FIRST_FRAME..SMOKE_FIRST_FRAME + 8).find_map(|f| e2.smoke_step(f, &away, VIEWPORT, &limits(), &Flat).err()).unwrap();
        assert!(err.contains("no pixel"), "{err}");
    }

    // spec: VIEW-022
    #[test]
    fn the_smoke_script_waits_for_a_camera_that_is_still_flying_and_edits_once_it_rests() {
        // SPIKE (editor smoke on the discrete GPU): frames are fast there, the flight clock is wall-clock, so the camera still moves (a globe
        // flight lands the free camera) when the script starts at frame 60: placed at a pixel of one view, the stamp is off the next view and
        // "the placed stamp has no move handle on the screen". The script starts only when the camera has stood still for a few frames.
        let cam_of = |f: u64| -> Camera {
            // frames 0 to 54: over one place; 55 to 70: moving away every frame (the script must not start); from 71: at rest over another place
            match f {
                0..=54 => above(unit(47.2, 8.55), 3_000.0),
                55..=70 => above(unit(47.2, 8.55 + 5.0 * (f - 54) as f64), 3_000.0 + 1_000.0 * (f - 54) as f64),
                _ => above(unit(10.0, 120.0), 3_000.0),
            }
        };
        let mut e = runtime(None);
        for f in 0..(SMOKE_EDIT_FRAMES + 60) {
            if e.take_changed_definition().is_some() {
                let _ = e.refresh_tiles(&[]);
            }
            let cam = cam_of(f);
            e.smoke_step(f, &cam, VIEWPORT, &limits(), &Flat).unwrap_or_else(|why| panic!("frame {f}: {why}"));
            frame(&mut e, &cam, false);
        }
        e.smoke_verdict().unwrap();
    }

    // spec: VIEW-022
    #[test]
    fn a_focus_loss_between_any_two_frames_of_the_smoke_script_cannot_cost_it_its_drag() {
        // CI flake (windows WARP, tier C 2/2): "the script did not complete: 30 frames, 1 placed, 0 selected, 0 dragged". Several test windows
        // run at once and the focus moves between them; `Focused(false)` calls `cancel_drag` between two frames. The script's drag used to
        // press in one frame and release two frames later, so the cancel in between left no drag. The gesture is now one step.
        for cancel_at in SMOKE_FIRST_FRAME..SMOKE_FIRST_FRAME + 20 {
            let cam = above(unit(47.2, 8.55), 3_000.0);
            let mut e = runtime(None);
            for f in 0..SMOKE_EDIT_FRAMES {
                if e.take_changed_definition().is_some() {
                    let _ = e.refresh_tiles(&[]);
                }
                e.smoke_step(f, &cam, VIEWPORT, &limits(), &Flat).unwrap_or_else(|why| panic!("cancel at {cancel_at}, frame {f}: {why}"));
                frame(&mut e, &cam, false);
                if f == cancel_at {
                    e.cancel_drag();
                }
            }
            e.smoke_verdict().unwrap_or_else(|why| panic!("a focus loss after frame {cancel_at}: {why}"));
        }
    }

    // spec: VIEW-022
    #[test]
    fn the_commands_name_the_resident_tiles_to_refresh_and_count_them() {
        let at = unit(47.2, 8.55);
        let cam = above(at, 3_000.0);
        let mut e = runtime(None);
        e.toggle();
        e.key(EditKey::Tool(4));
        e.press(&cam, VIEWPORT, CENTRE, &limits(), &Flat);
        let level = 8;
        let near = TileId::from_direction(&TangentWarp, at, level);
        let far = TileId::from_direction(&TangentWarp, unit(-40.0, 100.0), level);
        let tiles = e.refresh_tiles(&[near, far]);
        assert_eq!(tiles, vec![near], "the plateau's reach touches the near tile and not the far one");
        assert_eq!(e.stats.refresh_tiles, 1);
        assert!(e.refresh_tiles(&[near, far]).is_empty(), "the places are taken once");
        assert_eq!(e.stats.refresh_tiles, 1);
    }

    // spec: VIEW-022
    #[test]
    fn a_changed_definition_is_handed_over_once_and_the_tiles_it_changed_are_refreshed() {
        let at = unit(47.2, 8.55);
        let cam = above(at, 3_000.0);
        let near = TileId::from_direction(&TangentWarp, at, 8);
        let far = TileId::from_direction(&TangentWarp, unit(-40.0, 100.0), 8);
        let mut e = runtime(None);
        assert!(e.take_changed_definition().is_none(), "nothing changed yet");
        e.toggle();
        e.key(EditKey::Tool(4));
        e.press(&cam, VIEWPORT, CENTRE, &limits(), &Flat);
        let def = e.take_changed_definition().expect("a placement changes the definition");
        assert_eq!(def.item_ids(BodyId::PLANET).len(), 1);
        assert!(e.take_changed_definition().is_none(), "once per change");
        assert_eq!(e.refresh_tiles(&[near, far]), vec![near], "the tiles the plateau's reach touches");
        e.key(EditKey::Undo);
        let back = e.take_changed_definition().expect("an undo changes it again");
        assert!(back.item_ids(BodyId::PLANET).is_empty());
        assert_eq!(e.refresh_tiles(&[near, far]), vec![near], "where the plateau was");
        assert_eq!(e.stats.published, 2);
    }

    /// What the window does after a change: hand the definition over and start or extend the preview.
    fn hand_over(e: &mut EditRuntime) -> Arc<WorldDefinition> {
        let def = e.take_changed_definition().expect("a change to hand over");
        e.preview_begin(&def);
        def
    }

    // spec: VIEW-023
    #[test]
    fn a_drag_in_many_steps_previews_as_one_delta_from_its_first_state() {
        let at = unit(47.2, 8.55);
        let cam = above(at, 3_000.0);
        let mut e = runtime(None);
        let base = Arc::new(WorldDefinition::single_planet(R, 7));
        assert!(e.preview_stamps(cam.position.0).is_empty(), "no edit in flight, no preview");
        assert!(!e.preview_active());
        e.toggle();
        e.key(EditKey::Tool(3));
        e.press(&cam, VIEWPORT, CENTRE, &limits(), &Flat);
        hand_over(&mut e);
        assert!(e.preview_active());
        let one = e.preview_stamps(cam.position.0);
        assert_eq!(one.len(), 1, "the hill is added once: {one:?}");
        // Two more steps of the same edit before any frame settles (the radius typed twice, as a drag changes it).
        e.session.set_param_text("radius_m", "333").unwrap();
        hand_over(&mut e);
        e.session.set_param_text("radius_m", "1234").unwrap();
        let last = hand_over(&mut e);
        let three = e.preview_stamps(cam.position.0);
        let from_first = preview_delta_on(&body_items(&base), &body_items(&last), cam.position.0, R).stamps;
        assert_eq!(three, from_first, "the delta runs from the state before the first hand-over to the last");
        assert_eq!(three.len(), 1, "one stamp, at its final size, nothing removed that the first step added");
        assert_eq!(e.stats.previews, 2, "the previews set with a stamp are counted");
    }

    // spec: VIEW-036
    #[test]
    fn a_brush_stroke_is_previewed_while_it_is_painted_and_by_the_delta_of_the_put_stroke_after_it() {
        use planet_world_def::stamp::BrushKind;
        let at = unit(47.2, 8.55);
        let cam = above(at, 3_000.0);
        let mut e = runtime(None);
        e.toggle();
        e.key(EditKey::Tool(8));
        assert!(e.transient_preview().is_none(), "no stroke, nothing to give the loop");
        e.press(&cam, VIEWPORT, CENTRE, &limits(), &Flat);
        e.moved(&cam, VIEWPORT, [CENTRE[0] + 100.0, CENTRE[1]], &limits(), &Flat);
        e.moved(&cam, VIEWPORT, [CENTRE[0] + 200.0, CENTRE[1]], &limits(), &Flat);
        // While the button is down the stroke so far is a chain of hills.
        let live = e.transient_preview().expect("a stroke is being painted");
        assert!(live.len() > 2 && live.iter().all(|s| s.kind == planet_world_def::stamp::StampKind::Hill && s.sign == 1), "{live:?}");
        let (reach, amount) = (live[0].reach_m, live[0].amount_m);
        assert!(reach > e.session.brush_settings().radius_m && amount > 0.0 && amount <= e.session.brush_settings().strength_m);
        // The release puts the stroke: the live chain is cleared once, and the delta of the put stroke is the same kind of chain.
        e.release();
        assert_eq!(e.transient_preview(), Some(Vec::new()), "the transient preview ends, once");
        assert!(e.transient_preview().is_none());
        let def = hand_over(&mut e);
        let stamps = e.preview_stamps(cam.position.0);
        assert!(
            !stamps.is_empty() && stamps.iter().all(|s| s.kind == planet_world_def::stamp::StampKind::Hill && s.sign == 1),
            "{stamps:?}"
        );
        let item = e.session.editor().items().find(|i| i.kind == "brush").unwrap().clone();
        assert_eq!(item.strokes[0].kind, BrushKind::Raise);
        let _ = def;
        // A smooth is not previewed, live or put.
        e.preview_end();
        e.key(EditKey::Tool(10));
        e.press(&cam, VIEWPORT, [CENTRE[0], CENTRE[1] + 80.0], &limits(), &Flat);
        e.moved(&cam, VIEWPORT, [CENTRE[0] + 150.0, CENTRE[1] + 80.0], &limits(), &Flat);
        assert_eq!(e.transient_preview(), Some(Vec::new()), "a smooth has no chain");
        e.key(EditKey::Escape);
    }

    // spec: VIEW-023
    #[test]
    fn the_preview_ends_when_the_exact_tiles_are_in_and_the_next_edit_starts_from_the_definition_it_replaces() {
        let at = unit(47.2, 8.55);
        let cam = above(at, 3_000.0);
        let mut e = runtime(None);
        e.toggle();
        e.key(EditKey::Tool(3));
        e.press(&cam, VIEWPORT, CENTRE, &limits(), &Flat);
        let first = hand_over(&mut e);
        assert!(e.preview_active());
        e.preview_end();
        assert!(!e.preview_active() && e.preview_stamps(cam.position.0).is_empty(), "ended: nothing to preview");
        assert!(e.stats.previews_ended == 1 && e.summary().contains(" 1 previews ended on the exact tiles"), "{}", e.summary());
        e.session.set_param_text("radius_m", "777").unwrap();
        let second = hand_over(&mut e);
        let stamps = e.preview_stamps(cam.position.0);
        let from_replaced = preview_delta_on(&body_items(&first), &body_items(&second), cam.position.0, R).stamps;
        assert_eq!(stamps, from_replaced, "the delta runs from the definition the second hand-over replaced, not from the empty world");
        assert_eq!(stamps.len(), 2, "the old size is taken out and the new one put in");
    }

    // spec: VIEW-022
    #[test]
    fn items_loaded_at_the_start_reach_the_generator_and_refresh_every_resident_tile() {
        let dir = temp_dir("publish-load");
        let at = unit(47.2, 8.55);
        let cam = above(at, 3_000.0);
        let near = TileId::from_direction(&TangentWarp, at, 8);
        let far = TileId::from_direction(&TangentWarp, unit(-40.0, 100.0), 8);
        let mut first = runtime(Some(&dir));
        first.toggle();
        first.key(EditKey::Tool(3));
        first.press(&cam, VIEWPORT, CENTRE, &limits(), &Flat);
        drop(first);
        let mut again = runtime(Some(&dir));
        let def = again.take_changed_definition().expect("the loaded item is not in the generator's definition");
        assert_eq!(def.item_ids(BodyId::PLANET).len(), 1);
        assert_eq!(again.refresh_tiles(&[near, far]), vec![near, far], "no command named a place: every resident tile");
        assert!(again.refresh_tiles(&[near, far]).is_empty(), "once");
        assert!(again.take_changed_definition().is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    // spec: VIEW-022
    #[test]
    fn the_edits_the_camera_shows_are_markers_of_the_overview_labelled_by_name_and_a_click_on_one_selects_it() {
        let at = unit(47.2, 8.55);
        let there = unit(47.25, 8.6);
        let low = above(at, 3_000.0);
        let mut e = runtime(None);
        e.toggle();
        e.key(EditKey::Tool(4));
        e.press(&low, VIEWPORT, CENTRE, &limits(), &Flat);
        let plateau = e.session.selected().unwrap();
        let (hill, _) = e.session.place("hill", there).unwrap();
        e.session.deselect();
        let tiles = [TileId::from_direction(&TangentWarp, at, 8), TileId::from_direction(&TangentWarp, there, 8)];
        // From 200 km up the plateau (15 km, about 65 pixels) is a marker and the hill (400 m, under 2 pixels) is not.
        let high = above(at, 200_000.0);
        let markers = e.globe_markers(&high, VIEWPORT, &tiles);
        assert_eq!(markers.len(), 1);
        assert_eq!((markers[0].id, markers[0].radius_m), (EDIT_MARKER_BASE, 15_000.0));
        assert!(markers[0].dir.dot(at) > 1.0 - 1e-9);
        assert_eq!(e.marker_labels(), HashMap::from([(EDIT_MARKER_BASE, "Plateau 1".to_string())]));
        // The selected edit is a marker whatever its size, and the markers follow the order of the ids.
        e.session.select(hill);
        let markers = e.globe_markers(&high, VIEWPORT, &tiles);
        assert_eq!(markers.iter().map(|m| m.id).collect::<Vec<_>>(), [EDIT_MARKER_BASE, EDIT_MARKER_BASE + 1]);
        assert_eq!(e.marker_labels()[&(EDIT_MARKER_BASE + 1)], "Hill 1");
        // Nothing in the view, no marker; a hidden edit is none unless it is the selected one.
        assert!(
            e.globe_markers(&high, VIEWPORT, &[]).iter().map(|m| m.id).eq([EDIT_MARKER_BASE]),
            "only the selected hill, outside every tile"
        );
        e.session.toggle_hidden(plateau);
        assert_eq!(e.globe_markers(&high, VIEWPORT, &tiles).len(), 1);
        e.session.toggle_hidden(plateau);
        // A click on a marker selects its edit; a number that is no edit's changes nothing.
        let markers = e.globe_markers(&high, VIEWPORT, &tiles);
        assert_eq!(markers.len(), 2);
        assert!(e.select_marker(EDIT_MARKER_BASE));
        assert_eq!(e.session.selected(), Some(plateau));
        assert!(e.select_marker(EDIT_MARKER_BASE + 1));
        assert_eq!(e.session.selected(), Some(hill));
        for not_an_edit in [0, 1, 1000, EDIT_MARKER_BASE - 1, EDIT_MARKER_BASE + 2, u64::MAX] {
            assert!(!e.select_marker(not_an_edit), "{not_an_edit}");
        }
        assert_eq!(e.session.selected(), Some(hill));
        // The markers do not need the editor mode.
        e.toggle();
        assert!(!e.on);
        assert_eq!(e.globe_markers(&high, VIEWPORT, &tiles).len(), 2);
    }

    // spec: VIEW-075
    #[test]
    fn sites_tab_persists_bookmarks_outside_definition_jumps_coordinates_and_scans_repros() {
        use planet_frame::plan::{DebugView, FramePlan, PlanRequest};
        use planet_frame::ReproBundle;

        let dir = temp_dir("sites");
        std::fs::create_dir_all(&dir).unwrap();
        let bm_file = dir.join("bookmarks.toml");
        let repro_dir = dir.join("repros");
        std::fs::create_dir_all(&repro_dir).unwrap();

        let mut e = runtime(None);
        let initial_def_hash = e.session.editor().definition().hash();
        e.set_bookmarks_file(Some(bm_file.clone())).unwrap();
        e.set_repros_dir(repro_dir.clone());
        e.toggle();

        let cam_dir = unit(47.2, 8.55);
        let (north, east) = shape::tangent_frame(cam_dir);
        let heading = (north * 0.8 + east * 0.6).normalized();
        let cam_pose = FreePose::new(PlanetFixed(cam_dir * (R + 2_200.0)), heading, (-25.0_f64).to_radians());
        let cam = cam_pose.camera(std::f64::consts::FRAC_PI_3, 1.5, 0.1);
        e.set_camera_altitude(2_200.0);
        frame(&mut e, &cam, false);

        // Saving a bookmark persists to TOML without touching WorldDefinition::hash().
        e.apply(vec![Event::SaveBookmark { name: "Pass Lookout".into() }]);
        assert_eq!(e.bookmarks().len(), 1);
        assert_eq!(e.session.editor().definition().hash(), initial_def_hash);
        assert!(bm_file.is_file());
        let saved_id = e.bookmarks().list()[0].id;

        // Reload into a fresh runtime and jump over ground of elevation 350 m.
        let mut reloaded = runtime(None);
        reloaded.set_bookmarks_file(Some(bm_file.clone())).unwrap();
        assert_eq!(reloaded.bookmarks().len(), 1);
        reloaded.apply(vec![Event::JumpBookmark(saved_id)]);
        let jumped = reloaded.take_jump_pose(&|_| 350.0).expect("bookmark jump queued");
        assert!((jumped.position.0.length() - (R + 350.0 + 2_200.0)).abs() < 1e-3);

        // Coordinate jump works and bad coordinates are refused & counted.
        e.apply(vec![Event::JumpCoords("-10.0, 20.0, 3 km".into())]);
        let coord_pose = e.take_jump_pose(&|_| 100.0).expect("coord jump queued");
        assert!((coord_pose.position.0.length() - (R + 3_100.0)).abs() < 1e-3);
        let refused_before = e.stats.refused;
        e.apply(vec![Event::JumpCoords("not coords".into())]);
        assert_eq!(e.stats.refused, refused_before + 1);
        assert!(e.take_jump_pose(&|_| 0.0).is_none());

        // Scanning a repro directory populates SitesView, supports exact pose jump and bookmark promotion.
        let bundle_cam = PlanetFixed(unit(20.0, 30.0) * (R + 50_000.0));
        let bundle = ReproBundle {
            generator_version: 1,
            implementation_id: "test".into(),
            seed: 7,
            res: 32,
            definition_hash: initial_def_hash,
            material_hash: None,
            cover_hash: None,
            build_hash: None,
            adapter: "test".into(),
            request: PlanRequest {
                tiles: vec![],
                camera: bundle_cam,
                size: (640, 480),
                view: DebugView::Height,
                radius_m: R,
                face_mapping: "tangent-v1".into(),
            },
            plan: FramePlan {
                size: (640, 480),
                view: DebugView::Height,
                camera: bundle_cam,
                clear_color: [0, 0, 0, 255],
                height_range: [-100.0, 100.0],
                draws: vec![],
            },
        };
        std::fs::write(repro_dir.join("frame-77.bundle"), bundle.to_text()).unwrap();
        e.apply(vec![Event::RefreshRepros]);
        assert_eq!(e.repros().entries.len(), 1);
        let data = e.panel_data("");
        assert_eq!(data.sites.repros.len(), 1);
        assert_eq!(data.sites.repros[0].stem, "frame-77");

        e.apply(vec![Event::JumpRepro(0)]);
        let repro_pose = e.take_jump_pose(&|_| 0.0).expect("repro jump queued");
        assert!((repro_pose.position.0 - bundle_cam.0).length() < 1e-6);

        e.apply(vec![Event::BookmarkRepro(0)]);
        assert_eq!(e.bookmarks().len(), 2);
        assert_eq!(e.session.editor().definition().hash(), initial_def_hash);

        e.apply(vec![Event::CaptureRepro]);
        assert!(e.take_capture_repro());
        assert!(!e.take_capture_repro());

        let _ = std::fs::remove_dir_all(&dir);
    }

    // spec: VIEW-077
    // spec: TEST-166
    #[test]
    fn a_region_box_is_placed_by_a_press_drawn_on_the_ground_and_edited_by_the_panels_events() {
        use crate::regionedit::{tile_of, LineKind};
        use planet_cache::regions_file::{check_box, RegionLayout, RegionState, RegionsFile};
        let dir = temp_dir("regions");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("regions.toml");
        let mut e = runtime(None);
        let hash = e.session.editor().definition().hash();
        e.set_regions(Some(path.clone()), WorldArgs { seed: 7, ..WorldArgs::default() }).unwrap();
        e.toggle();
        // 2,000 km up: a box of 78 km tiles is on the screen whole.
        let cam = above(unit(0.0, 0.0), 2_000_000.0);
        frame(&mut e, &cam, false);
        assert!(e.region_lines().is_empty(), "no box, not placing");

        // The side of a new box stops at 4; placing draws the box under the cursor and the margin of its face.
        e.apply(vec![Event::RegionSize { width: 3, height: 9 }]);
        assert_eq!(e.regions().size, (3, 4));
        e.apply(vec![Event::PlaceRegion { name: "centre".into() }]);
        frame(&mut e, &cam, false);
        let kinds: Vec<LineKind> = e.region_lines().iter().map(|l| l.kind).collect();
        assert_eq!(kinds, vec![LineKind::Margin, LineKind::Preview { ok: true }]);
        assert!(e.region_lines()[1].points.iter().all(Option::is_some), "the placement box is on the screen");
        assert!(e.panel_data("").regions.placing.is_some());

        // A press puts it at the ground under the cursor, inside the rule, in the file; the world is unchanged.
        let hit = EditRuntime::hit_at(&cam, VIEWPORT, CENTRE, &limits(), &Flat).unwrap();
        e.press(&cam, VIEWPORT, CENTRE, &limits(), &Flat);
        assert!(e.regions().placing.is_none());
        assert!(e.session.status().contains("saved"), "{}", e.session.status());
        let file = RegionsFile::read(&path).unwrap();
        assert_eq!(file.regions.len(), 1);
        let b = &file.regions[0];
        let (face, ci, cj) = tile_of(&RegionLayout::PRODUCTION, hit.dir);
        assert_eq!(b.face, face);
        assert!((b.i0..=b.i1).contains(&ci) && (b.j0..=b.j1).contains(&cj), "{b:?} holds the tile ({ci}, {cj})");
        assert_eq!((b.i1 - b.i0 + 1, b.j1 - b.j0 + 1), (3, 4));
        check_box(&RegionLayout::PRODUCTION, b.face, b.tiles_per_edge, b.i0, b.j0, b.i1, b.j1).unwrap();
        assert_eq!(e.session.editor().definition().hash(), hash, "the boxes live outside the definition");

        // Drawn on the ground, selected, unbaked; the panel lists it.
        frame(&mut e, &cam, false);
        let kinds: Vec<LineKind> = e.region_lines().iter().map(|l| l.kind).collect();
        assert_eq!(kinds, vec![LineKind::Box { state: RegionState::Unbaked, selected: true }, LineKind::Margin]);
        let row = e.panel_data("").regions.rows[0].clone();
        assert_eq!((row.name.as_str(), row.state, row.width, row.height), ("centre", RegionState::Unbaked, 3, 4));

        // Resized past 4: refused with the reason and the file unchanged; to 4 x 2 it is saved.
        let refused = e.stats.refused;
        e.apply(vec![Event::ResizeRegion { name: "centre".into(), width: 5, height: 2 }]);
        assert!(e.session.status().contains("2 to 4") && e.stats.refused == refused + 1, "{}", e.session.status());
        assert_eq!(RegionsFile::read(&path).unwrap(), file);
        e.apply(vec![Event::ResizeRegion { name: "centre".into(), width: 4, height: 2 }]);
        let b2 = RegionsFile::read(&path).unwrap().regions[0].clone();
        assert_eq!((b2.i0, b2.j0, b2.i1 - b2.i0 + 1, b2.j1 - b2.j0 + 1), (b.i0, b.j0, 4, 2));

        // Moved by a press elsewhere; Esc cancels a placement; a taken name is refused.
        e.apply(vec![Event::MoveRegion("centre".into())]);
        let far = [900.0, 500.0];
        let to = tile_of(&RegionLayout::PRODUCTION, EditRuntime::hit_at(&cam, VIEWPORT, far, &limits(), &Flat).unwrap().dir);
        e.press(&cam, VIEWPORT, far, &limits(), &Flat);
        let b3 = RegionsFile::read(&path).unwrap().regions[0].clone();
        assert!((b3.i0..=b3.i1).contains(&to.1) && (b3.j0..=b3.j1).contains(&to.2) && b3 != b2, "{b3:?} moved to {to:?}");
        e.apply(vec![Event::PlaceRegion { name: String::new() }]);
        e.key(EditKey::Escape);
        assert!(e.regions().placing.is_none());
        e.apply(vec![Event::PlaceRegion { name: "centre".into() }]);
        e.press(&cam, VIEWPORT, CENTRE, &limits(), &Flat);
        assert!(e.session.status().contains("already"), "{}", e.session.status());
        assert_eq!(RegionsFile::read(&path).unwrap().regions.len(), 1);
        e.key(EditKey::Escape);

        // FlyToRegion selects the box and resolves to a free-camera pose over its centre without mutating WorldDefinition; missing box is refused.
        let before_refused = e.stats.refused;
        e.apply(vec![Event::FlyToRegion("centre".into())]);
        assert_eq!(e.regions().selected.as_deref(), Some("centre"));
        let pose = e.take_jump_pose(&|_| 0.0).expect("FlyToRegion produces a jump pose");
        assert!(pose.position.0.length() > R && pose.heading.length().is_finite() && pose.pitch.is_finite());
        e.apply(vec![Event::FlyToRegion("missing".into())]);
        assert_eq!(e.stats.refused, before_refused + 1);
        assert!(e.take_jump_pose(&|_| 0.0).is_none());

        // Open on a box that is not baked says so and prints nothing (the model test opens a ready one); Delete empties the file.
        e.apply(vec![Event::OpenRegion("centre".into())]);
        frame(&mut e, &cam, false);
        assert!(e.session.status().contains("not ready") && e.panel_data("").regions.open_command.is_none(), "{}", e.session.status());
        e.apply(vec![Event::DeleteRegion("centre".into())]);
        assert!(RegionsFile::read(&path).unwrap().regions.is_empty());
        assert_eq!(e.session.editor().definition().hash(), hash);
        let _ = std::fs::remove_dir_all(&dir);
    }

    // spec: VIEW-076
    #[test]
    fn ruler_tool_measures_two_point_transect_updates_panel_data_and_preserves_world_hash() {
        // Sloped test heightfield raising along -z (screen +x under nadir above()) exceeding 45°.
        struct SteepSlope;
        impl HeightField for SteepSlope {
            fn height(&self, dir: Vec3) -> f64 {
                (-1.3 * R * dir.z).clamp(-8_000.0, 8_000.0)
            }
            fn seed(&self) -> u64 {
                7
            }
            fn implementation_id(&self) -> &'static str {
                "steep-slope-test"
            }
            fn version(&self) -> u32 {
                1
            }
            fn max_abs_height_m(&self) -> f64 {
                8_000.0
            }
        }

        let dir = unit(0.0, 0.0);
        let cam = above(dir, 10_000.0);
        let mut e = runtime(None);
        let hash_before = e.session.editor().definition().hash();
        e.toggle();
        e.apply(vec![Event::Tool(Tool::Ruler)]);
        assert_eq!(mode_status(&e), "Ruler");

        // Update feeds live cursor readout without modifying WorldDefinition.
        e.update(&cam, VIEWPORT, &[], &SteepSlope, &limits(), Pointer { cursor: CENTRE, over_ui: false });
        let pd0 = e.panel_data("");
        let readout = pd0.cursor.expect("cursor readout present");
        assert!(readout.slope_deg > 45.0 && readout.over_limit, "{readout:?}");
        assert!(pd0.ruler.is_none());

        // Click A on left half of viewport, verify rubber-band preview during hover, click B on right half.
        e.press(&cam, VIEWPORT, [350.0, 500.0], &limits(), &SteepSlope);
        e.update(&cam, VIEWPORT, &[], &SteepSlope, &limits(), Pointer { cursor: [650.0, 500.0], over_ui: false });
        {
            let pd1 = e.panel_data("");
            assert!(pd1.ruler.is_some() && pd1.ruler_rubber, "anchored shows rubber-band preview");
        }
        e.press(&cam, VIEWPORT, [650.0, 500.0], &limits(), &SteepSlope);
        e.update(&cam, VIEWPORT, &[], &SteepSlope, &limits(), Pointer { cursor: [650.0, 500.0], over_ui: false });

        let pd2 = e.panel_data("");
        let transect = pd2.ruler.expect("measured transect profile present");
        assert!(!pd2.ruler_rubber);
        assert!(transect.arc_distance_m > 1_000.0 && transect.delta_height_m > 1_000.0 && transect.max_slope_deg > 45.0);

        // Swapping reverses elevation delta cleanly.
        e.apply(vec![Event::SwapRuler]);
        e.update(&cam, VIEWPORT, &[], &SteepSlope, &limits(), Pointer { cursor: [650.0, 500.0], over_ui: false });
        assert!(e.panel_data("").ruler.unwrap().delta_height_m < -1_000.0);

        // First Escape clears active measurement while keeping Ruler tool; second Escape returns to Select.
        e.key(EditKey::Escape);
        e.update(&cam, VIEWPORT, &[], &SteepSlope, &limits(), Pointer { cursor: CENTRE, over_ui: false });
        assert!(e.panel_data("").ruler.is_none());
        assert_eq!(e.session.tool(), &Tool::Ruler);
        e.key(EditKey::Escape);
        assert_eq!(e.session.tool(), &Tool::Select);
        assert_eq!(e.session.editor().definition().hash(), hash_before);
    }

    // spec: LOOK-015, LOOK-016, CON-19
    #[test]
    fn material_look_events_update_live_look_preserve_other_sections_save_atomically_and_never_mutate_world_hash() {
        use planet_frame::look::file::{parse_look, LookFile, LookParams};

        let dir = temp_dir("materials-look");
        std::fs::create_dir_all(&dir).unwrap();
        let save_path = dir.join("world.look.toml");

        let mut file = LookFile::empty();
        let mut p0 = LookParams::default();
        p0.units.solar_illuminance_lux = 88_000.0;
        p0.atmosphere.mie_g = 0.72;
        file.set_body(BodyId::PLANET, p0).unwrap();
        let mut p1 = LookParams::default();
        p1.water.fresnel_f0 = 0.035;
        file.set_body(BodyId(1), p1).unwrap();

        let mut e = runtime(None);
        let hash_before = e.session.editor().definition().hash();
        let refused_before = e.stats.refused;
        e.set_available_material_sets(vec!["grass_pack".into(), "rock_pack".into()]);
        e.set_look_file(file, Some(save_path.clone()));
        assert!(e.take_live_surface_material_look().is_none());
        assert!(!e.take_look_saved());

        let first_id = e.panel_data("").materials.rows[0].id;
        e.apply(vec![
            Event::MaterialToggleOn(true),
            Event::MaterialSetFallback { albedo: [0.3, 0.35, 0.4], roughness: 0.75 },
            Event::MaterialSetAlbedo { id: first_id, albedo: [0.2, 0.5, 0.25] },
            Event::MaterialSetRoughness { id: first_id, roughness: 0.62 },
            Event::MaterialSetF0 { id: first_id, f0: 0.06 },
            Event::MaterialSetMetallic { id: first_id, metallic: 0.15 },
            Event::MaterialSetTextureSet { id: first_id, set: Some("grass_pack".into()) },
        ]);

        let live = e.take_live_surface_material_look().expect("live SurfaceMaterialLook updated");
        assert!(e.take_live_surface_material_look().is_none(), "consumed once");
        assert!(live.on);
        assert!((live.fallback[3] - 0.75).abs() < 1e-6);
        let idx = live.listed().iter().position(|(id, _)| *id == first_id).expect("edited material present");
        assert!((live.entries[idx].1[1] - 0.5).abs() < 1e-6);
        assert!((live.entries[idx].1[3] - 0.62).abs() < 1e-6);
        assert!((live.pbr[idx].f0 - 0.06).abs() < 1e-6);
        assert!((live.pbr[idx].metallic - 0.15).abs() < 1e-6);
        assert_eq!(live.pbr[idx].set.map(|s| s.as_str().to_string()), Some("grass_pack".into()));

        // Validation error surfaces in status without corrupting state or bumping stats.refused.
        e.apply(vec![Event::MaterialSetRoughness { id: first_id, roughness: 0.001 }]);
        assert!(!e.panel_data("").materials.status.is_empty(), "validation error surfaced");
        assert!(e.take_live_surface_material_look().is_none(), "invalid edit does not publish");
        assert_eq!(e.stats.refused, refused_before, "look validation does not mutate edit stats.refused");

        // Save writes valid canonical TOML preserving unrelated sections and other bodies, and sets take_look_saved.
        e.apply(vec![Event::MaterialSaveLook]);
        assert!(e.take_look_saved());
        assert!(!e.take_look_saved());
        assert!(!e.panel_data("").materials.dirty);
        let written = std::fs::read_to_string(&save_path).unwrap();
        let parsed = parse_look(&written).expect("saved look parses cleanly");
        assert_eq!(parsed.body(BodyId::PLANET).units.solar_illuminance_lux, 88_000.0);
        assert_eq!(parsed.body(BodyId::PLANET).atmosphere.mie_g, 0.72);
        assert_eq!(parsed.body(BodyId(1)).water.fresnel_f0, 0.035);
        assert!(parsed.body(BodyId::PLANET).surface_material.on);

        // Reset material and Reset all emit live updates; external sync replaces baseline and clears dirty.
        e.apply(vec![Event::MaterialSetRoughness { id: first_id, roughness: 0.9 }]);
        assert!(e.panel_data("").materials.dirty);
        e.apply(vec![Event::MaterialReset(first_id)]);
        assert!(e.take_live_surface_material_look().is_some());
        assert!(!e.panel_data("").materials.dirty);

        e.apply(vec![Event::MaterialToggleOn(false)]);
        assert!(e.panel_data("").materials.dirty);
        e.sync_external_look(&parsed);
        assert!(!e.panel_data("").materials.dirty);
        assert!(e.panel_data("").materials.look_on);
        assert!(e.take_live_surface_material_look().is_none(), "external sync does not echo back");

        assert_eq!(e.session.editor().definition().hash(), hash_before, "WorldDefinition::hash() is untouched (CON-19)");
        assert!(e.take_changed_definition().is_none(), "no terrain definition change published");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // spec: WDEF-021, WDEF-023, CON-19
    #[test]
    fn sync_external_surface_material_updates_look_rows_without_triggering_tile_republish_and_preserves_pending_edits() {
        use planet_frame::look::file::LookFile;
        use planet_world_def::relief::{Basis, Method, NoiseTerms, Recipe, ReliefTable};
        use planet_world_def::surface_material::SurfaceMaterialTable;

        let mut e = runtime(None);
        assert!(e.world_path().is_none());
        let world_file = PathBuf::from("worlds/demo.toml");
        e.set_world_path(Some(world_file.clone()));
        assert_eq!(e.world_path(), Some(world_file.as_path()));

        e.set_look_file(LookFile::empty(), Some(PathBuf::from("worlds/demo.look.toml")));
        let first_id = e.panel_data("").materials.rows[0].id;
        e.apply(vec![Event::MaterialSetRoughness { id: first_id, roughness: 0.42 }]);
        assert!(e.panel_data("").materials.dirty);
        assert!(e.take_changed_definition().is_none());

        // External surface_material reload updates Materials rows and editor def while keeping dirty/look overrides and NOT triggering tile republish.
        let mut renamed = SurfaceMaterialTable::earth();
        renamed.materials[0].1 = "granite".to_string();
        e.sync_external_surface_material(renamed).unwrap();
        assert!(e.take_changed_definition().is_none(), "synced reload must not trigger tile refresh");
        assert!(e.cursor_material().is_none());
        let mat_view = &e.panel_data("").materials;
        assert_eq!(mat_view.rows[0].name, "granite");
        assert!((mat_view.rows[0].roughness - 0.42).abs() < 1e-6);
        assert!(mat_view.dirty, "dirty look overrides are preserved");
        assert_eq!(e.session.editor().definition().surface_material(BodyId::PLANET).name(1), Some("granite"));

        // External relief metadata sync also avoids triggering tile republish.
        let relief = ReliefTable {
            blend_power: 1,
            recipes: vec![Recipe {
                name: "base".into(),
                fallback: true,
                when: Vec::new(),
                when_breakup: Vec::new(),
                response_slope_deg: None,
                response_height_over_sea_m: None,
                response_slope_breakup: 0.0,
                response_height_breakup: 0.0,
                slope_floor: 0.0,
                amplitude_m: 15.0,
                slope_max_deg: 90.0,
                method: Method::Noise(NoiseTerms {
                    basis: Basis::Perlin,
                    wavelength_m: 100.0,
                    min_wavelength_m: 2.0,
                    lacunarity: 2.0,
                    gain: 0.5,
                    damping: 0.0,
                    warp_m: 0.0,
                    warp_wavelength_m: 100.0,
                    gully_m: 0.0,
                    gully_wavelength_m: 50.0,
                    gully_octaves: 1,
                    gully_slope_deg: [8.0, 30.0],
                }),
            }],
        };
        e.sync_external_relief(Some(relief.clone()));
        assert!(e.take_changed_definition().is_none(), "relief metadata sync must not trigger tile refresh");
        assert_eq!(e.session.editor().definition().relief(BodyId::PLANET), Some(&relief));

        // When an unpublished stamp edit IS pending, sync_external_surface_material preserves the pending publish carrying the new surface material.
        e.toggle();
        let cam = above(unit(0.0, 0.0), 10_000.0);
        e.apply(vec![Event::Tool(Tool::Stamp("hill".to_string()))]);
        e.press(&cam, VIEWPORT, CENTRE, &limits(), &Flat);
        e.release();
        assert_eq!(e.edit_count(), 1);

        let mut renamed2 = SurfaceMaterialTable::earth();
        renamed2.materials[0].1 = "basalt".to_string();
        e.sync_external_surface_material(renamed2).unwrap();
        let published_def = e.take_changed_definition().expect("pending stamp edit still publishes");
        assert!(published_def.has_items());
        assert_eq!(published_def.surface_material(BodyId::PLANET).name(1), Some("basalt"));
        assert!(e.take_changed_definition().is_none());
    }

    // spec: WDEF-024, WDEF-022, CON-19
    #[test]
    fn sync_external_cover_updates_definition_without_republish_and_preserves_cover_across_stamp_edits() {
        use planet_world_def::cover::CoverKindTable;
        use planet_world_def::surface_material::SurfaceMaterialTable;

        let mut e = runtime(None);
        let hash_before = e.session.editor().definition().hash();
        let base_hash_before = e.session.editor().definition().base_hash();
        assert!(e.take_changed_definition().is_none());

        // 1. Syncing an external [cover.*] reload updates the editor definition without triggering a tile refresh
        //    and without moving the definition/base hashes.
        let mut edited_cover = CoverKindTable::earth();
        edited_cover.kinds[0].dist.g = 0.42;
        e.sync_external_cover(edited_cover.clone()).unwrap();
        assert!(e.take_changed_definition().is_none(), "synced cover reload must not trigger tile refresh");
        assert_eq!(e.session.editor().definition().hash(), hash_before);
        assert_eq!(e.session.editor().definition().base_hash(), base_hash_before);
        assert_eq!(e.session.editor().definition().cover(BodyId::PLANET).content_hash(), edited_cover.content_hash());

        // 2. A subsequent stamp edit publishes a definition that preserves the reloaded cover table (SL-002 follow-up).
        e.toggle();
        let cam = above(unit(0.0, 0.0), 10_000.0);
        e.apply(vec![Event::Tool(Tool::Stamp("hill".to_string()))]);
        e.press(&cam, VIEWPORT, CENTRE, &limits(), &Flat);
        e.release();
        assert_eq!(e.edit_count(), 1);
        let published_after = e.take_changed_definition().expect("new stamp edit publishes definition");
        assert!(published_after.has_items());
        assert_eq!(published_after.cover(BodyId::PLANET).content_hash(), edited_cover.content_hash());
        assert!(e.take_changed_definition().is_none());

        // 3. When a stamp edit is pending, sync_external_cover preserves the pending publish carrying the new cover table.
        e.apply(vec![Event::Tool(Tool::Stamp("hill".to_string()))]);
        e.press(&cam, VIEWPORT, [CENTRE[0] + 60.0, CENTRE[1]], &limits(), &Flat);
        e.release();
        assert_eq!(e.edit_count(), 2);
        let mut edited_cover2 = CoverKindTable::earth();
        edited_cover2.kinds[0].dist.g = 0.25;
        e.sync_external_cover(edited_cover2.clone()).unwrap();
        let published_pending = e.take_changed_definition().expect("pending stamp edit still publishes after cover sync");
        assert_eq!(published_pending.cover(BodyId::PLANET).content_hash(), edited_cover2.content_hash());
        assert!(e.take_changed_definition().is_none());

        // 4. Syncing surface_material before cover allows a cover table referencing a renamed/new material to validate,
        //    while an invalid cover table is refused without mutating the editor definition.
        let sm = SurfaceMaterialTable::earth();
        e.sync_external_surface_material(sm).unwrap();
        let mut invalid = CoverKindTable::earth();
        invalid.kinds[0].dist.g = 1.5; // > 1.0 is refused by WDEF-024 / GEN-240
        assert!(e.sync_external_cover(invalid).is_err());
        assert_eq!(
            e.session.editor().definition().cover(BodyId::PLANET).content_hash(),
            edited_cover2.content_hash(),
            "refused cover reload must leave the editor definition unchanged"
        );
        // Removing [cover.*] on disk reloads as barren.
        e.sync_external_cover(CoverKindTable::barren()).unwrap();
        assert_eq!(e.session.editor().definition().cover(BodyId::PLANET).content_hash(), CoverKindTable::barren().content_hash());
        assert!(e.take_changed_definition().is_none());
    }

    // spec: WDEF-021, WDEF-023, CON-19
    #[test]
    fn curve_studio_events_live_apply_materials_save_atomically_and_never_mutate_world_hash() {
        use planet_editor::curve_studio::MaterialListKind;
        use planet_world_def::toml_io::{parse_definition, to_toml};

        let dir = temp_dir("curve-studio-runtime");
        std::fs::create_dir_all(&dir).unwrap();
        let world_file = dir.join("world.toml");
        let initial_def = WorldDefinition::single_planet(R, 7);
        std::fs::write(&world_file, to_toml(&initial_def).unwrap()).unwrap();

        let mut e = runtime(None);
        e.set_world_path(Some(world_file.clone()));
        let hash_before = e.session.editor().definition().hash();
        let base_hash_before = e.session.editor().definition().base_hash();
        let refused_before = e.stats.refused;
        assert!(e.take_live_surface_material_table().is_none());
        assert!(!e.take_world_saved());
        assert!(e.panel_data("").materials.relief_table.is_none());

        // Valid surface-material curve edit hot-swaps live without triggering tile republish or hash mutation.
        let edited_at = [f64::NEG_INFINITY, f64::NEG_INFINITY, 0.65, 0.78];
        e.apply(vec![Event::CurveMaterialSetResponse {
            kind: MaterialListKind::Substrate,
            entry_idx: 0,
            response_idx: 0,
            at: edited_at,
            breakup: 0.05,
        }]);
        let live = e.take_live_surface_material_table().expect("live surface material table emitted");
        assert!(e.take_live_surface_material_table().is_none(), "consumed once");
        assert_eq!(live.substrates[0].responses[0].at, edited_at);
        assert_eq!(live.substrates[0].responses[0].breakup, 0.05);
        assert!(e.take_changed_definition().is_none(), "zero tile republish on surface_material curve edit");
        assert_eq!(e.session.editor().definition().hash(), hash_before);
        assert_eq!(e.session.editor().definition().base_hash(), base_hash_before);
        assert!(e.panel_data("").materials.material_curves_dirty);

        // Invalid trapezoid corners roll back cleanly, surface curve_status, and do not bump stats.refused.
        e.apply(vec![Event::CurveMaterialSetResponse {
            kind: MaterialListKind::Substrate,
            entry_idx: 0,
            response_idx: 0,
            at: [0.9, 0.5, 0.8, 1.0],
            breakup: 0.0,
        }]);
        assert!(e.take_live_surface_material_table().is_none(), "invalid edit must not emit live swap");
        assert!(!e.panel_data("").materials.curve_status.is_empty(), "validation refusal surfaced");
        assert_eq!(e.stats.refused, refused_before, "curve validation does not bump edit stats.refused");
        assert_eq!(e.panel_data("").materials.material_table.as_ref().unwrap().substrates[0].responses[0].at, edited_at);

        // Save [surface_material.0] atomically to world.toml and verify round-trip + take_world_saved().
        e.apply(vec![Event::CurveMaterialSaveWorld]);
        assert!(e.take_world_saved());
        assert!(!e.take_world_saved());
        assert!(!e.panel_data("").materials.material_curves_dirty);
        let parsed_after_sm = parse_definition(&std::fs::read_to_string(&world_file).unwrap()).unwrap();
        assert_eq!(parsed_after_sm.surface_material(BodyId::PLANET).substrates[0].responses[0].at, edited_at);
        assert_eq!(parsed_after_sm.base_hash(), base_hash_before);

        // Load sample relief table, edit blend_power + params + when trapezoid + noise/breakup, save atomically.
        e.apply(vec![
            Event::CurveReliefLoadSample,
            Event::CurveReliefSetBlendPower(3),
            Event::CurveReliefSetParams { recipe_idx: 0, slope_floor: 0.25, amplitude_m: 52.0, slope_max_deg: 72.0 },
            Event::CurveReliefSetWhen { recipe_idx: 0, driver: "slope_deg", at: [18.0, 32.0, 90.0, 90.0] },
            Event::CurveReliefSetWhenBreakup { recipe_idx: 0, driver: "slope_deg", gain: 4.5 },
        ]);
        assert!(e.take_changed_definition().is_none(), "relief curve edits use live relief slot, not item republish");
        assert!(e.take_live_surface_material_table().is_none());
        let live_relief = e.take_live_relief_table().expect("live relief table emitted for incremental tile reload");
        assert!(e.take_live_relief_table().is_none(), "live relief swap consumed once");
        assert_eq!(live_relief.blend_power, 3);
        assert_eq!(live_relief.recipes[0].amplitude_m, 52.0);
        assert_eq!(live_relief.recipes[0].when_breakup, vec![("slope_deg", 4.5)]);
        assert_eq!(e.session.editor().definition().relief(BodyId::PLANET), None, "editor def stays unmutated until world accepts relief");
        e.confirm_live_relief_applied(live_relief.clone());
        assert_eq!(e.session.editor().definition().relief(BodyId::PLANET), Some(&live_relief));
        assert!(e.take_changed_definition().is_none(), "confirm_live_relief_applied keeps published synced");
        assert!(e.panel_data("").materials.relief_curves_dirty);
        assert!(e.panel_data("").materials.relief_is_sample);

        e.apply(vec![Event::CurveReliefSaveWorld]);
        assert!(e.take_world_saved());
        assert!(!e.panel_data("").materials.relief_curves_dirty);
        assert!(!e.panel_data("").materials.relief_is_sample);
        let parsed_after_relief = parse_definition(&std::fs::read_to_string(&world_file).unwrap()).unwrap();
        let saved_relief = parsed_after_relief.relief(BodyId::PLANET).expect("saved [relief.0] round-trips");
        assert_eq!(saved_relief.blend_power, 3);
        assert_eq!(saved_relief.recipes[0].amplitude_m, 52.0);
        assert_eq!(saved_relief.recipes[0].slope_floor, 0.25);
        assert_eq!(saved_relief.recipes[0].slope_max_deg, 72.0);
        assert_eq!(parsed_after_relief.surface_material(BodyId::PLANET).substrates[0].responses[0].at, edited_at);
        assert_eq!(e.session.editor().definition().hash(), hash_before);
        assert_eq!(e.session.editor().definition().base_hash(), base_hash_before);
        assert!(e.take_changed_definition().is_none());

        let _ = std::fs::remove_dir_all(&dir);
    }

    // spec: WDEF-021, WDEF-022, CON-19
    #[test]
    fn region_rule_events_live_apply_save_atomically_and_never_mutate_world_hash() {
        use planet_world_def::toml_io::{parse_definition, to_toml};

        let dir = temp_dir("region-rules-runtime");
        std::fs::create_dir_all(&dir).unwrap();
        let world_file = dir.join("world.toml");
        let initial_def = WorldDefinition::single_planet(R, 7);
        std::fs::write(&world_file, to_toml(&initial_def).unwrap()).unwrap();

        let mut e = runtime(None);
        e.set_world_path(Some(world_file.clone()));
        let hash_before = e.session.editor().definition().hash();
        let base_hash_before = e.session.editor().definition().base_hash();
        let refused_before = e.stats.refused;
        assert!(e.take_live_surface_material_table().is_none());
        assert!(!e.take_world_saved());
        assert_eq!(e.panel_data("").materials.selected_region_surface_type, None);

        // RuleSetBias & RuleSetScale hot-swap live with zero tile republish and zero hash mutation.
        e.apply(vec![
            Event::RuleSetBias { surface_type: 3, channel: 3, bias: -12.5 },
            Event::RuleSetScale { surface_type: 3, material_id: 9, scale: 2.25 },
        ]);
        let live = e.take_live_surface_material_table().expect("live surface material table emitted");
        assert!(e.take_live_surface_material_table().is_none(), "consumed once");
        let snow_rule = live.rules.get(&3).expect("snow rule present");
        assert_eq!(snow_rule.bias.get(&3), Some(&-12.5));
        assert_eq!(snow_rule.scale.get(&9), Some(&2.25));
        assert!(e.take_changed_definition().is_none(), "zero tile republish on region rule edit");
        assert_eq!(e.session.editor().definition().hash(), hash_before);
        assert_eq!(e.session.editor().definition().base_hash(), base_hash_before);
        assert!(e.panel_data("").materials.material_curves_dirty);

        // Validation errors roll back cleanly, surface curve_status, emit no live swap, and keep stats.refused intact.
        e.apply(vec![
            Event::RuleSetBias { surface_type: 3, channel: 3, bias: f64::NAN },
            Event::RuleSetScale { surface_type: 3, material_id: 9, scale: -0.5 },
            Event::RuleSetScale { surface_type: 3, material_id: live.fallback, scale: 2.0 },
        ]);
        assert!(e.take_live_surface_material_table().is_none(), "invalid edits emit no live swap");
        assert!(!e.panel_data("").materials.curve_status.is_empty(), "validation refusal surfaced");
        assert_eq!(e.stats.refused, refused_before, "rule validation does not bump stats.refused");

        // RuleClear removes a rule live and prunes it from the table.
        e.apply(vec![Event::RuleClear(8)]); // urban
        let live_after_clear = e.take_live_surface_material_table().expect("RuleClear emits live swap");
        assert!(!live_after_clear.rules.contains_key(&8), "urban rule cleared");
        assert!(e.take_changed_definition().is_none());

        // RuleRemoveBias & RuleRemoveScale remove individual entries.
        e.apply(vec![Event::RuleRemoveScale { surface_type: 3, material_id: 9 }]);
        let live_after_rem = e.take_live_surface_material_table().expect("RuleRemoveScale emits live swap");
        assert!(!live_after_rem.rules[&3].scale.contains_key(&9));
        assert_eq!(live_after_rem.rules[&3].bias.get(&3), Some(&-12.5));

        // Save atomically to world.toml and verify round-trip + take_world_saved() + invariant base_hash.
        e.apply(vec![Event::CurveMaterialSaveWorld]);
        assert!(e.take_world_saved());
        assert!(!e.take_world_saved());
        assert!(!e.panel_data("").materials.material_curves_dirty);
        let parsed = parse_definition(&std::fs::read_to_string(&world_file).unwrap()).unwrap();
        let saved_sm = parsed.surface_material(BodyId::PLANET);
        assert_eq!(saved_sm.rules.get(&3).and_then(|r| r.bias.get(&3)), Some(&-12.5));
        assert!(!saved_sm.rules.contains_key(&8));
        assert_eq!(parsed.base_hash(), base_hash_before);
        assert_eq!(e.session.editor().definition().hash(), hash_before);
        assert_eq!(e.session.editor().definition().base_hash(), base_hash_before);
        assert!(e.take_changed_definition().is_none());

        // Selecting a region edit populates MaterialsView::selected_region_surface_type.
        e.toggle();
        e.apply(vec![Event::Tool(Tool::Region)]);
        e.session.add_draft_point(unit(10.0, 10.0)).unwrap();
        e.session.add_draft_point(unit(10.0, 10.05)).unwrap();
        e.session.add_draft_point(unit(10.05, 10.0)).unwrap();
        let (region_id, _) = e.session.finish_draft().unwrap();
        e.apply(vec![Event::Select(region_id)]);
        assert_eq!(e.panel_data("").materials.selected_region_surface_type, Some(0));
        e.apply(vec![Event::SurfaceType(4)]);
        assert_eq!(e.panel_data("").materials.selected_region_surface_type, Some(4));
        e.apply(vec![Event::Deselect]);
        assert_eq!(e.panel_data("").materials.selected_region_surface_type, None);

        let _ = std::fs::remove_dir_all(&dir);
    }

    // spec: CON-05, CON-19, CON-22
    #[test]
    fn world_explorer_events_update_draft_save_atomically_queue_jump_and_never_mutate_world_hash() {
        use planet_world_def::surface_material::SurfaceMaterialTable;
        use planet_world_def::toml_io::{parse_definition, to_toml};

        let dir = temp_dir("world-explorer-runtime");
        std::fs::create_dir_all(&dir).unwrap();
        let world_file = dir.join("world.toml");
        let mut initial_def = WorldDefinition::single_planet(R, 7);
        let mut custom_sm = SurfaceMaterialTable::earth();
        custom_sm.materials[0].1 = "granite".to_string();
        initial_def.set_surface_material(BodyId::PLANET, custom_sm).unwrap();
        std::fs::write(&world_file, to_toml(&initial_def).unwrap()).unwrap();

        let mut e = runtime(None);
        e.set_world_path(Some(world_file.clone()));
        let hash_before = e.session.editor().definition().hash();
        let base_hash_before = e.session.editor().definition().base_hash();
        let refused_before = e.stats.refused;
        assert!(!e.panel_data("").world.dirty);
        assert!(!e.take_world_saved());
        assert!(e.panel_data("").world.world_toml.contains("seed = 7"));

        // Draft edits mutate only WorldExplorer, never session WorldDefinition::hash() or base_hash().
        e.apply(vec![
            Event::WorldRerollSeed,
            Event::WorldSetSeaLevelM(250.0),
            Event::WorldSetReliefScale(1.75),
            Event::WorldSetSite(Some((22.5, 31.25))),
        ]);
        let rerolled_seed = e.panel_data("").world.draft.seed;
        assert_ne!(rerolled_seed, 7);
        assert!(e.panel_data("").world.dirty);
        assert_eq!(e.panel_data("").world.draft.sea_level_m, 250.0);
        assert_eq!(e.panel_data("").world.draft.relief_scale, 1.75);
        assert_eq!(e.panel_data("").world.draft.site, Some((22.5, 31.25)));
        assert_eq!(e.session.editor().definition().hash(), hash_before);
        assert_eq!(e.session.editor().definition().base_hash(), base_hash_before);
        assert!(e.take_changed_definition().is_none());

        // Invalid bounds roll back cleanly, surface status, and do not bump stats.refused.
        e.apply(vec![Event::WorldSetReliefScale(99.0)]);
        assert_eq!(e.panel_data("").world.draft.relief_scale, 1.75);
        assert!(!e.panel_data("").world.status.is_empty());
        assert_eq!(e.stats.refused, refused_before);

        // Click on the global map queues a geographic jump over the clicked point.
        e.apply(vec![Event::WorldClickMap { lat_deg: 15.0, lon_deg: 45.0 }]);
        let pose = e.take_jump_pose(&|_| 0.0).expect("WorldClickMap queues a camera jump");
        let geo = GeoPoint::of_dir(pose.up()).canonical();
        assert!((geo.lat_deg - 15.0).abs() < 0.05 && (geo.lon_deg - 45.0).abs() < 0.05, "jumped to {geo:?}");
        assert!(e.take_jump_pose(&|_| 0.0).is_none());

        // Save atomically writes canonical TOML, sets take_world_saved(), preserves [surface_material.0] on disk,
        // and leaves the live session WorldDefinition untouched.
        e.apply(vec![Event::WorldSave]);
        assert!(e.take_world_saved());
        assert!(!e.take_world_saved());
        assert!(!e.panel_data("").world.dirty);
        let parsed = parse_definition(&std::fs::read_to_string(&world_file).unwrap()).unwrap();
        let saved_draft = WorldDraft::from_definition(&parsed, BodyId::PLANET).unwrap();
        assert_eq!(saved_draft.seed, rerolled_seed);
        assert_eq!(saved_draft.sea_level_m, 250.0);
        assert_eq!(saved_draft.relief_scale, 1.75);
        assert_eq!(saved_draft.site, Some((22.5, 31.25)));
        assert_eq!(
            parsed.surface_material(BodyId::PLANET).name(1),
            Some("granite"),
            "[surface_material.0] already on disk is preserved across WorldSave"
        );
        assert_eq!(e.session.editor().definition().hash(), hash_before);
        assert_eq!(e.session.editor().definition().base_hash(), base_hash_before);
        assert!(e.take_changed_definition().is_none());

        // Reset after another edit restores the saved baseline.
        e.apply(vec![Event::WorldNextSeed]);
        assert_eq!(e.panel_data("").world.draft.seed, rerolled_seed.wrapping_add(1));
        assert!(e.panel_data("").world.dirty);
        e.apply(vec![Event::WorldReset]);
        assert_eq!(e.panel_data("").world.draft.seed, rerolled_seed);
        assert!(!e.panel_data("").world.dirty);

        // External base reload syncs WorldExplorer without touching session definition.
        let ext_def = WorldDefinition::single_planet(R, 999);
        e.sync_external_world_base(&ext_def).unwrap();
        assert_eq!(e.panel_data("").world.draft.seed, 999);
        assert!(!e.panel_data("").world.dirty);
        assert_eq!(e.session.editor().definition().hash(), hash_before);

        let _ = std::fs::remove_dir_all(&dir);
    }

    // spec: VIEW-077, CON-05
    #[test]
    fn world_inspector_populates_definition_summary_and_region_status_from_runtime() {
        use planet_cache::regions_file::{RegionEntry, RegionLayout, RegionsFile};
        use planet_editor::world_inspector::RegionBakeState;

        let dir = temp_dir("world-inspector-runtime");
        std::fs::create_dir_all(&dir).unwrap();
        let regions_path = dir.join("regions.toml");
        let n = RegionLayout::PRODUCTION.tiles_per_edge();
        let file = RegionsFile {
            regions: vec![
                RegionEntry { name: "alps".into(), face: 0, tiles_per_edge: n, i0: 60, j0: 60, i1: 61, j1: 61 },
                RegionEntry { name: "coast".into(), face: 2, tiles_per_edge: n, i0: 50, j0: 50, i1: 52, j1: 51 },
            ],
        };
        file.write(&regions_path).unwrap();

        let mut e = runtime(None);
        let world_file = dir.join("world.toml");
        e.set_world_path(Some(world_file.clone()));
        e.set_regions(Some(regions_path.clone()), WorldArgs { world: Some(world_file.clone()), seed: 7, items: None, rivers: false })
            .unwrap();

        let w = &e.panel_data("").world;
        assert_eq!(w.summary.seed, Some(7));
        assert_eq!(w.summary.base_hash, e.session.editor().definition().base_hash());
        assert_eq!(w.summary.definition_hash, e.session.editor().definition().hash());
        assert!(w.regions_summary.has_file);
        assert_eq!(w.regions_summary.footprints.len(), 2);
        assert_eq!(w.regions_summary.unbaked_count, 2);
        assert_eq!(w.regions_summary.total_tiles, 4 + 6);
        assert_eq!(w.regions_summary.footprints[0].state, RegionBakeState::Unbaked);
        assert!(w.regions_summary.batch_bake_command.as_deref().is_some_and(|c| c.contains("cargo xtask bake-region --world")));

        // Selecting and flying to a region updates selection in the inspector summary immediately.
        e.apply(vec![Event::SelectRegion("coast".into())]);
        assert!(e.panel_data("").world.regions_summary.footprints[1].selected);
        assert!(!e.panel_data("").world.regions_summary.footprints[0].selected);

        e.apply(vec![Event::FlyToRegion("alps".into())]);
        assert!(e.panel_data("").world.regions_summary.footprints[0].selected);
        assert!(e.take_jump_pose(&|_| 0.0).is_some(), "FlyToRegion queues jump pose");

        let _ = std::fs::remove_dir_all(&dir);
    }

    // spec: GEN-232, CON-05
    #[test]
    fn refused_live_relief_leaves_editor_definition_unchanged() {
        let mut e = runtime(None);
        let initial_hash = e.session.editor().definition().hash();
        assert!(e.session.editor().definition().relief(BodyId::PLANET).is_none());

        e.apply(vec![Event::CurveReliefLoadSample]);
        let candidate = e.take_live_relief_table().expect("live relief queued");
        assert_eq!(e.session.editor().definition().hash(), initial_hash, "queuing does not mutate editor def");
        assert!(e.session.editor().definition().relief(BodyId::PLANET).is_none());

        // Simulate GEN-232 refusal from WorldTerrain::try_set_relief_definition.
        e.note_relief_refused("relief refused (GEN-232): slope bound exceeded".to_string());
        assert_eq!(e.session.editor().definition().hash(), initial_hash, "refusal leaves editor def intact");
        assert!(e.session.editor().definition().relief(BodyId::PLANET).is_none());
        assert!(e.panel_data("").materials.curve_status.contains("GEN-232"));
        assert!(e.take_changed_definition().is_none());

        // Only after WorldTerrain accepts does confirm_live_relief_applied commit it.
        e.confirm_live_relief_applied(candidate.clone());
        assert_eq!(e.session.editor().definition().relief(BodyId::PLANET), Some(&candidate));
        assert!(e.take_changed_definition().is_none());
    }

    // spec: WDEF-021, LOOK-015, CON-19
    #[test]
    fn material_crud_and_unified_undo_redo_live_swap_without_world_hash_change() {
        use planet_editor::material_studio::MaterialRole;

        let mut e = runtime(None);
        let initial_hash = e.session.editor().definition().hash();
        let initial_base_hash = e.session.editor().definition().base_hash();
        let initial_count = e.panel_data("").materials.rows.len();
        assert!(!e.panel_data("").materials.can_undo);
        assert!(!e.panel_data("").materials.can_redo);

        // 1. Add a new Substrate material -> live hot-swap, zero terrain republish, world hash unchanged.
        e.apply(vec![Event::MaterialAdd { name: "moss".to_string(), role: MaterialRole::Substrate }]);
        let live_after_add = e.take_live_surface_material_table().expect("live surface_material table emitted on add");
        assert!(e.take_changed_definition().is_none());
        assert_eq!(e.session.editor().definition().hash(), initial_hash);
        assert_eq!(e.session.editor().definition().base_hash(), initial_base_hash);
        let moss_id = live_after_add.id("moss").expect("moss added");
        assert_eq!(e.panel_data("").materials.rows.len(), initial_count + 1);
        assert_eq!(e.panels.selected_material, Some(moss_id));
        assert_eq!(e.panel_data("").materials.undo_count, 1);

        // 2. Customize rock (id 1) albedo, then Clone rock -> copies both responses and look albedo.
        e.apply(vec![Event::MaterialSetAlbedo { id: 1, albedo: [0.33, 0.22, 0.11] }]);
        assert!(e.take_live_surface_material_look().is_some());
        e.apply(vec![Event::MaterialClone(1)]);
        let live_after_clone = e.take_live_surface_material_table().expect("live table emitted on clone");
        assert!(e.take_live_surface_material_look().is_some());
        let copy_id = live_after_clone.id("rock_copy").expect("rock_copy cloned");
        let copy_row = e.panel_data("").materials.rows.iter().find(|r| r.id == copy_id).unwrap().clone();
        assert!((copy_row.albedo[0] - 0.33).abs() < 1e-5);
        assert!((copy_row.albedo[1] - 0.22).abs() < 1e-5);
        assert!((copy_row.albedo[2] - 0.11).abs() < 1e-5);

        // 3. Attempting to delete the active fallback is refused cleanly.
        let fb_id = live_after_clone.fallback;
        let undo_before_refusal = e.panel_data("").materials.undo_count;
        e.apply(vec![Event::MaterialDelete(fb_id)]);
        assert!(e.panel_data("").materials.status.contains("fallback"));
        assert_eq!(e.panel_data("").materials.undo_count, undo_before_refusal);

        // 4. Delete moss cleanly.
        e.apply(vec![Event::MaterialDelete(moss_id)]);
        let live_after_del = e.take_live_surface_material_table().expect("live table emitted on delete");
        assert!(live_after_del.id("moss").is_none());

        // 5. Coalesced drag: 3 roughness edits on copy_id count as 1 Undo step.
        let undo_before_drag = e.panel_data("").materials.undo_count;
        e.apply(vec![
            Event::MaterialSetRoughness { id: copy_id, roughness: 0.40 },
            Event::MaterialSetRoughness { id: copy_id, roughness: 0.55 },
            Event::MaterialSetRoughness { id: copy_id, roughness: 0.72 },
        ]);
        assert_eq!(e.panel_data("").materials.undo_count, undo_before_drag + 1);

        // 6. Undo walks back through drag, delete, clone, albedo, add -> exact initial state!
        let steps = e.panel_data("").materials.undo_count;
        for _ in 0..steps {
            e.apply(vec![Event::MaterialUndo]);
        }
        assert!(!e.panel_data("").materials.can_undo);
        assert_eq!(e.panel_data("").materials.redo_count, steps);
        assert_eq!(e.panel_data("").materials.rows.len(), initial_count);
        assert!(e.panel_data("").materials.material_table.as_ref().unwrap().id("moss").is_none());
        assert!(e.panel_data("").materials.material_table.as_ref().unwrap().id("rock_copy").is_none());

        // 7. Redo all steps restores rock_copy with roughness 0.72 and moss deleted, and keeps world_view.material_names synced.
        for _ in 0..steps {
            e.apply(vec![Event::MaterialRedo]);
        }
        assert!(!e.panel_data("").materials.can_redo);
        let restored = e.panel_data("").materials.rows.iter().find(|r| r.id == copy_id).expect("rock_copy restored");
        assert!((restored.roughness - 0.72).abs() < 1e-5);
        assert!(e.panel_data("").world.material_names.iter().any(|(id, _)| *id == copy_id));
        assert_eq!(e.session.editor().definition().hash(), initial_hash);

        // 8. External reload clears material_history cleanly so stale snapshots cannot overwrite disk state.
        e.sync_external_surface_material(planet_world_def::surface_material::SurfaceMaterialTable::earth()).unwrap();
        assert!(!e.panel_data("").materials.can_undo);
        assert!(!e.panel_data("").materials.can_redo);
    }

    // spec: VIEW-069, CON-22
    #[test]
    fn world_explorer_region_zoom_updates_viewport_dispatches_high_res_and_preserves_world_hash() {
        let mut e = runtime(None);
        let initial_hash = e.session.editor().definition().hash();
        assert!(e.panel_data("").world.viewport.is_global());

        let alps = MapViewport::from_region_box(0, 128, 60, 60, 62, 62, 0.25).expect("valid region viewport");
        e.panels.tab = Tab::World;
        e.apply(vec![Event::WorldSetViewport(alps)]);
        assert_eq!(e.panel_data("").world.viewport, alps);
        assert_eq!(e.world_preview_requested_viewport, Some(alps));
        assert_eq!(e.session.editor().definition().hash(), initial_hash, "viewport zoom never mutates world hash");

        // Invalid viewport is refused cleanly without overwriting active viewport.
        let bad = MapViewport { lat_min_deg: 20.0, lat_max_deg: 10.0, lon_min_deg: 0.0, lon_span_deg: 10.0 };
        e.apply(vec![Event::WorldSetViewport(bad)]);
        assert_eq!(e.panel_data("").world.viewport, alps);
        assert!(!e.panel_data("").world.status.is_empty());

        // Reset back to global cleanly.
        e.apply(vec![Event::WorldSetViewport(MapViewport::GLOBAL)]);
        assert!(e.panel_data("").world.viewport.is_global());
    }
}
