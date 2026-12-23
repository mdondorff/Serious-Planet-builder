//! The editor panels (VIEW-021): the tool rail, the tabs of nearby edits, layers and chain, the inspector with typed metric values, the
//! status bar, and the outlines and handles drawn over the planet. egui draws them; the layout (widths, side, tabs) is the data of
//! `planet_editor::layout::Layout`. The panels hold no editing state: they read plain data and return [`Event`]s, which the window turns
//! into session calls, so every flow is tested here without a window.

use planet_editor::layout::{Layout, Side, Tab};
use planet_editor::lists::{LayerGroup, Row};
use planet_editor::overlay::OverlayItem;
use planet_editor::params::{format_metres, Inspector, STAMP_KINDS};
use planet_editor::session::Tool;
use planet_editor::session::LINE_KINDS;
use planet_editor::shape::Handle;
use planet_world_def::stamp::BrushKind;
use planet_world_def::ItemId;
use std::collections::BTreeMap;
use std::sync::Arc;

use crate::curvecache::{Memo, SwatchImage};

const AMBER: egui::Color32 = egui::Color32::from_rgb(240, 169, 59);
const BLUE: egui::Color32 = egui::Color32::from_rgb(76, 141, 246);
const LIGHT: egui::Color32 = egui::Color32::from_rgb(232, 230, 225);
const ORANGE: egui::Color32 = egui::Color32::from_rgb(214, 126, 60);
const TEAL: egui::Color32 = egui::Color32::from_rgb(70, 170, 200);
const GREEN: egui::Color32 = egui::Color32::from_rgb(110, 190, 100);
const BRUSH_COLOUR: egui::Color32 = egui::Color32::from_rgb(200, 130, 220);

/// What the panels ask for.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// A tool was picked in the rail.
    Tool(Tool),
    /// An edit was picked in a list.
    Select(ItemId),
    /// An edit was double-clicked in a list, or Fly to was pressed: the camera goes there.
    FlyTo(ItemId),
    Deselect,
    Undo,
    Redo,
    /// Delete the selected edit.
    Delete,
    /// A value was typed for a parameter of the selected edit.
    Param {
        key: String,
        text: String,
    },
    /// The selected edit was renamed.
    Rename(String),
    /// The checkbox of an edit in the layer list.
    ToggleHidden(ItemId),
    /// The problems list (VIEW-047): reduce the strengths of a brush, merge its stack of strokes, delete the edit.
    Reduce(ItemId),
    Merge(ItemId),
    DeleteItem(ItemId),
    /// The `?` button or the help key: show or hide the list of keys.
    ToggleHelp,
    /// The brush radius, strength or flatten height was typed (metres; the flatten height may be empty or "auto").
    BrushRadius(String),
    BrushStrength(String),
    BrushTarget(String),
    /// The surface type of the selected region was picked (an index of the table).
    SurfaceType(usize),
    /// The mask of the selected region was set: clip `layer` inside its outline, or (not `inside`) only label.
    Mask {
        inside: bool,
        layer: Option<String>,
    },
    /// Save current camera view as a bookmark (VIEW-073, VIEW-075).
    SaveBookmark {
        name: String,
    },
    /// Fly camera to a saved bookmark by id.
    JumpBookmark(u64),
    /// Rename an existing bookmark.
    RenameBookmark {
        id: u64,
        name: String,
    },
    /// Delete a saved bookmark by id.
    DeleteBookmark(u64),
    /// Jump camera to typed `LAT,LON[,ALT]` coordinates.
    JumpCoords(String),
    /// Trigger an F9 repro bundle capture from the Sites tab (VIEW-074, VIEW-075).
    CaptureRepro,
    /// Re-scan the repro directory for `.bundle` captures.
    RefreshRepros,
    /// Jump camera to the exact pose of repro entry `index`.
    JumpRepro(usize),
    /// Promote repro entry `index` into a persistent bookmark.
    BookmarkRepro(usize),
    /// Arm the placement of a new region box under `name` (empty: `region-<n>`, VIEW-077).
    PlaceRegion {
        name: String,
    },
    /// The side of a new region box in L tiles.
    RegionSize {
        width: u32,
        height: u32,
    },
    /// Arm the re-placement of the named region box.
    MoveRegion(String),
    /// Select the named region box (its face's margin is drawn).
    SelectRegion(String),
    /// Fly the free camera above the centre of the named region box (VIEW-077).
    FlyToRegion(String),
    /// Set the named region box's side in L tiles.
    ResizeRegion {
        name: String,
        width: u32,
        height: u32,
    },
    /// Delete the named region box.
    DeleteRegion(String),
    /// Print the command that opens the named box's commit (VIEW-069).
    OpenRegion(String),
    /// Swap A and B endpoints of the pinned ruler transect (VIEW-076).
    SwapRuler,
    /// Clear the active ruler anchor/measurement (VIEW-076).
    ClearRuler,
    /// Toggle surface-material shading on/off in `.look.toml` (LOOK-015).
    MaterialToggleOn(bool),
    /// Update fallback albedo and roughness in `.look.toml` (LOOK-015).
    MaterialSetFallback {
        albedo: [f32; 3],
        roughness: f32,
    },
    /// Update linear RGB albedo for material `id` (LOOK-015).
    MaterialSetAlbedo {
        id: u16,
        albedo: [f32; 3],
    },
    /// Update roughness for material `id` (LOOK-015).
    MaterialSetRoughness {
        id: u16,
        roughness: f32,
    },
    /// Update dielectric F0 for material `id` (LOOK-016).
    MaterialSetF0 {
        id: u16,
        f0: f32,
    },
    /// Update metallic factor for material `id` (LOOK-016).
    MaterialSetMetallic {
        id: u16,
        metallic: f32,
    },
    /// Bind or clear the texture pack set name for material `id` (LOOK-016).
    MaterialSetTextureSet {
        id: u16,
        set: Option<String>,
    },
    /// Reset material `id` back to its baseline look entry (LOOK-015).
    MaterialReset(u16),
    /// Reset all surface-material look edits back to baseline (LOOK-015).
    MaterialResetAll,
    /// Add a new substrate or overlay material with auto-allocated id (`WDEF-021`, world-authoring O2).
    MaterialAdd {
        name: String,
        role: planet_editor::material_studio::MaterialRole,
    },
    /// Clone an existing material and its look/responses under a new id (`WDEF-021`, world-authoring O2).
    MaterialClone(u16),
    /// Delete a non-fallback material from table, rules, and look (`WDEF-021`, world-authoring O2).
    MaterialDelete(u16),
    /// Undo the last material table / look edit (`WDEF-021`, `LOOK-015`, world-authoring O2).
    MaterialUndo,
    /// Redo the last undone material table / look edit (`WDEF-021`, `LOOK-015`, world-authoring O2).
    MaterialRedo,
    /// Atomically save the current `.look.toml` to disk (LOOK-015, CON-05).
    MaterialSaveLook,
    /// Update one surface-material trapezoid response (`WDEF-021`) with live zero-rebake application.
    CurveMaterialSetResponse {
        kind: planet_editor::curve_studio::MaterialListKind,
        entry_idx: usize,
        response_idx: usize,
        at: [f64; 4],
        breakup: f64,
    },
    /// Append a new trapezoid response on `channel` to a surface-material entry (`WDEF-021`).
    CurveMaterialAddResponse {
        kind: planet_editor::curve_studio::MaterialListKind,
        entry_idx: usize,
        channel: usize,
    },
    /// Remove a trapezoid response from a surface-material entry (`WDEF-021`).
    CurveMaterialRemoveResponse {
        kind: planet_editor::curve_studio::MaterialListKind,
        entry_idx: usize,
        response_idx: usize,
    },
    /// Reset surface-material curves back to baseline.
    CurveMaterialReset,
    /// Atomically save `[surface_material.0]` to the active `--world` TOML file (`CON-05`).
    CurveMaterialSaveWorld,
    /// Load the shipped Earth preset `[relief.0]` recipe table into `Tab::Relief` (`GEN-238`, `WDEF-023`).
    CurveReliefLoadEarth,
    /// Load the validated sample `[relief.0]` recipe table into `Tab::Relief` (`WDEF-023`).
    CurveReliefLoadSample,
    /// Update `[relief.0]` `blend_power` in `1..=4` (`WDEF-023`).
    CurveReliefSetBlendPower(u32),
    /// Insert or update a `when` driver trapezoid on a relief recipe (`WDEF-023`).
    CurveReliefSetWhen {
        recipe_idx: usize,
        driver: &'static str,
        at: [f64; 4],
    },
    /// Remove a `when` driver trapezoid from a relief recipe (`WDEF-023`).
    CurveReliefRemoveWhen {
        recipe_idx: usize,
        driver: String,
    },
    /// Set or clear (`0.0`) a `when_breakup` gain (`GEN-239`) on a relief recipe driver.
    CurveReliefSetWhenBreakup {
        recipe_idx: usize,
        driver: &'static str,
        gain: f64,
    },
    /// Set or clear `response_slope_deg` on a relief recipe (`WDEF-023`).
    CurveReliefSetResponseSlope {
        recipe_idx: usize,
        at: Option<[f64; 4]>,
    },
    /// Set or clear `response_height_over_sea_m` on a relief recipe (`WDEF-023`).
    CurveReliefSetResponseHeight {
        recipe_idx: usize,
        at: Option<[f64; 4]>,
    },
    /// Set `response_slope_breakup` and `response_height_breakup` (`GEN-239`) on a relief recipe.
    CurveReliefSetResponseBreakup {
        recipe_idx: usize,
        slope_breakup: f64,
        height_breakup: f64,
    },
    /// Update `slope_floor`, `amplitude_m`, and `slope_max_deg` on a relief recipe (`WDEF-023`).
    CurveReliefSetParams {
        recipe_idx: usize,
        slope_floor: f64,
        amplitude_m: f64,
        slope_max_deg: f64,
    },
    /// Update `NoiseTerms` on a `Method::Noise` relief recipe (`WDEF-023`).
    CurveReliefSetNoiseTerms {
        recipe_idx: usize,
        terms: planet_world_def::relief::NoiseTerms,
    },
    /// Update `StampTerms` on a `Method::Stamps` relief recipe (`WDEF-023`).
    CurveReliefSetStampTerms {
        recipe_idx: usize,
        terms: planet_world_def::relief::StampTerms,
    },
    /// Switch a relief recipe between `Noise` and `Stamps` (`WDEF-023`).
    CurveReliefSetMethod {
        recipe_idx: usize,
        method: planet_world_def::relief::Method,
    },
    /// Reset relief curves back to baseline.
    CurveReliefReset,
    /// Atomically save `[relief.0]` to the active `--world` TOML file (`CON-05`).
    CurveReliefSaveWorld,
    /// Set a driver-channel bias on a region surface-type rule (`WDEF-021`).
    RuleSetBias {
        surface_type: usize,
        channel: usize,
        bias: f64,
    },
    /// Remove a driver-channel bias from a region surface-type rule (`WDEF-021`).
    RuleRemoveBias {
        surface_type: usize,
        channel: usize,
    },
    /// Set a material weight scale multiplier on a region surface-type rule (`WDEF-021`).
    RuleSetScale {
        surface_type: usize,
        material_id: u16,
        scale: f64,
    },
    /// Remove a material weight scale multiplier from a region surface-type rule (`WDEF-021`).
    RuleRemoveScale {
        surface_type: usize,
        material_id: u16,
    },
    /// Clear all biases and scale multipliers on a region surface-type rule (`WDEF-021`).
    RuleClear(usize),
    /// Set the draft world generator seed in `Tab::World` (`1O-2`, never mutates live `WorldDefinition`).
    WorldSetSeed(u64),
    /// Advance the draft world generator seed by 1 (`Tab::World`).
    WorldNextSeed,
    /// Deterministically reroll the draft world generator seed (`Tab::World`).
    WorldRerollSeed,
    /// Set the draft planetary radius in metres (`Tab::World`).
    WorldSetRadiusM(f64),
    /// Set the draft sea level offset in metres (`Tab::World`).
    WorldSetSeaLevelM(f64),
    /// Set the draft sea minimum-area fraction (`Tab::World`).
    WorldSetSeaMinArea(f64),
    /// Set the draft relief scale factor (`Tab::World`).
    WorldSetReliefScale(f64),
    /// Set or clear the draft `[world] site` descent coordinate (`Tab::World`).
    WorldSetSite(Option<(f64, f64)>),
    /// Reset all draft world generator fields back to the baseline definition (`Tab::World`).
    WorldReset,
    /// Force a fresh off-thread global or zoomed preview render (`Tab::World`).
    WorldRefreshPreview,
    /// Set the active geographic viewport for the 2D preview in `Tab::World` (`world-authoring` O6).
    WorldSetViewport(planet_editor::world_explorer::MapViewport),
    /// Atomically save the draft world generator parameters to `world.toml` (`CON-05`, `Tab::World`).
    WorldSave,
    /// Fly camera over the geographic coordinate clicked on the global preview map (`Tab::World`).
    WorldClickMap {
        lat_deg: f64,
        lon_deg: f64,
    },
}

/// The keys of the editor mode as the help window lists them: the key, what it does.
pub const HELP_KEYS: [(&str, &str); 18] = [
    ("Tab", "editor on / off"),
    ("1", "select"),
    ("2  3  4", "place a crater / hill / plateau"),
    ("5  6", "draw a ridge / a channel"),
    ("7", "draw a region"),
    ("8  9  0  -", "brush: raise / lower / smooth / flatten"),
    ("drag (brush)", "paint a stroke; the release puts it, one undo takes it back"),
    ("click", "add a point (line and region tools), else select"),
    ("Enter", "finish the line or region"),
    ("Backspace", "take the last point back (drawing)"),
    ("Esc", "cancel the drag, the draft, the tool, the selection"),
    ("drag a handle", "move a point, the radius, the height"),
    ("Shift + click", "add a point on the outline of the selected line or region"),
    ("Ctrl + click", "remove the point under the cursor"),
    ("Delete", "delete the selected edit"),
    ("Ctrl+Z  Ctrl+Y", "undo / redo"),
    ("right mouse, WASD QE", "look around and fly"),
    ("F1  ?", "this list"),
];

/// Focused sub-view of the Sites tab (VIEW-075): show every section or focus Bookmarks / Repros.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SitesSection {
    #[default]
    All,
    Bookmarks,
    Repros,
}

/// Optional derived-state filter for the Regions shelf inside `Tab::World -> Regions` (VIEW-077).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RegionStateFilter {
    #[default]
    All,
    Ready,
    Stale,
    Unbaked,
}

/// Sub-view of the Materials tab (`Tab::Materials`): live probe & look editor, visual trapezoid Curve Studio (`WDEF-021`), or Region `SurfaceTypeRule` authoring (`WDEF-021`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MaterialsSection {
    #[default]
    ProbeLook,
    CurveStudio,
    RegionRules,
}

/// Sub-view of `Tab::World`: interactive Seed & Map Explorer, Regions bake manager (`VIEW-077`), or World Def & Region Status Inspector (`1G`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WorldSection {
    #[default]
    Explorer,
    Regions,
    Inspector,
}

/// Explicit invalidation-contract badge shown on every editable section (`docs/design/world-authoring.md` §3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InvalidationBadge {
    /// Instant GPU uniform update (`*.look.toml`, `[surface_material.0]`, mode-0 region).
    Live,
    /// Live incremental visible-tile rebuild (`[relief.0]`, local height items); zero erosion re-bake.
    TileReload,
    /// Moves `base_hash` (`world.toml` base parameters); requires `cargo xtask bake-region` + reopen.
    NeedsBake,
}

type Drivers = [f64; planet_editor::curve_studio::MATERIAL_AXIS_COUNT];

/// The inputs of a surface-material sweep.
pub struct MatSweepKey {
    table: planet_world_def::surface_material::SurfaceMaterialTable,
    axis: usize,
    drivers: Drivers,
    surface_type: Option<usize>,
    slope_deg: bool,
}

/// The inputs of a surface-material swatch.
pub struct MatSwatchKey {
    sweep: MatSweepKey,
    y_axis: usize,
    palette: Vec<(u16, [f32; 3])>,
    fallback: [f32; 3],
}

/// The inputs of a relief sweep.
pub struct ReliefSweepKey {
    table: planet_world_def::relief::ReliefTable,
    axis: usize,
    drivers: Drivers,
}

/// The inputs of a relief swatch.
pub struct ReliefSwatchKey {
    sweep: ReliefSweepKey,
    y_axis: usize,
}

#[derive(Clone, PartialEq)]
struct WorldMapTexKey {
    preview_ticket: u64,
    draft: planet_editor::world_explorer::WorldDraft,
    viewport: planet_editor::world_explorer::MapViewport,
    width: usize,
    height: usize,
    layer: planet_editor::world_explorer::WorldMapLayer,
}

/// The four answers the Curve Studio keeps between frames: a frame with the last frame's table, axes and drivers builds none of them again.
#[derive(Default)]
pub struct CurveMemo {
    mat_sweep: Memo<MatSweepKey, Arc<planet_editor::curve_studio::MaterialSweep>>,
    mat_swatch: Memo<MatSwatchKey, SwatchImage>,
    relief_sweep: Memo<ReliefSweepKey, Arc<planet_editor::curve_studio::ReliefSweep>>,
    relief_swatch: Memo<ReliefSwatchKey, SwatchImage>,
}

impl CurveMemo {
    /// How often each answer was built, in the order material sweep, material swatch, relief sweep, relief swatch.
    pub fn rebuilds(&self) -> [u64; 4] {
        [self.mat_sweep.rebuilds, self.mat_swatch.rebuilds, self.relief_sweep.rebuilds, self.relief_swatch.rebuilds]
    }
}

/// What the panels remember between frames.
pub struct PanelState {
    pub tab: Tab,
    pub query: String,
    /// The kind the nearby tab is restricted to.
    pub kind: Option<String>,
    /// The text of the inspector's fields while they are edited.
    typed: BTreeMap<(ItemId, String), String>,
    name: Option<(ItemId, String)>,
    /// The rectangles of the named widgets in the last pass, in points (the tests click them; the window reads `covered`).
    pub marks: Vec<(String, egui::Rect)>,
    /// The rectangles the panels cover in the last pass, in points.
    pub covered: Vec<egui::Rect>,
    /// The list of keys is shown.
    pub help: bool,
    /// The text of the brush fields while they are edited, by field name.
    brush_text: BTreeMap<&'static str, String>,
    /// Draft label for creating a new site bookmark.
    pub bookmark_name: String,
    /// Draft name of a new region box (VIEW-077).
    pub region_name: String,
    /// Draft coordinate jump string (`LAT,LON[,ALT]`).
    pub jump_text: String,
    /// Active inline rename buffer for an existing bookmark `(id, text)`.
    bookmark_rename: Option<(u64, String)>,
    /// Normalized fraction `0..=1` hovered on the ruler transect chart (VIEW-076).
    pub ruler_scrub: Option<f64>,
    /// Focused sub-view of `Tab::Sites` (`All` shows all sections).
    pub sites_section: SitesSection,
    /// Unified live case-insensitive filter across Regions, Bookmarks, and Repros in `Tab::Sites`.
    pub sites_query: String,
    /// Disclosure state of each `Tab::Sites` section when `sites_section == SitesSection::All`.
    pub sites_open_camera: bool,
    pub sites_open_bookmarks: bool,
    pub sites_open_regions: bool,
    pub sites_open_repros: bool,
    /// Live case-insensitive filter in `Tab::World -> Regions`.
    pub world_regions_query: String,
    /// Optional state filter applied to the Regions list.
    pub region_filter: RegionStateFilter,
    /// Material id selected in `Tab::Materials` for look editing and response inspection.
    pub selected_material: Option<u16>,
    /// Draft name for adding a new substrate or overlay material in `Tab::Materials` (world-authoring O2).
    pub material_add_name: String,
    /// When true, renders the Material Curve Studio inside a wider floating resizable window (world-authoring O2).
    pub curve_popout: bool,
    /// When true (default), displays and edits `slope_cos` material curves in slope degrees `0°..90°` (world-authoring O2).
    pub curve_slope_in_deg: bool,
    /// Active dragged trapezoid corner index (`0..=3`) on the 1D material curve plot (world-authoring O2).
    pub curve_drag_handle: Option<usize>,
    /// Disclosure states of `Tab::Materials` sections.
    pub materials_open_probe: bool,
    pub materials_open_drivers: bool,
    pub materials_open_look: bool,
    /// Active sub-view inside `Tab::Materials` (`Probe & Look` vs `Curve Studio` vs `Region Rules`).
    pub materials_section: MaterialsSection,
    /// Swept X driver channel index (`0..11`) for surface-material curves (`slope_cos` default).
    pub curve_mat_axis: usize,
    /// Secondary Y driver channel index (`0..11`) for the 2D surface-material swatch (`height_m` default).
    pub curve_mat_y_axis: usize,
    /// Active surface-material entry list (`Substrate` vs `Overlay`).
    pub curve_mat_list: planet_editor::curve_studio::MaterialListKind,
    /// Selected surface-material entry index inside `curve_mat_list`.
    pub curve_mat_entry: usize,
    /// Selected trapezoid response index inside the selected surface-material entry.
    pub curve_mat_response: usize,
    /// Swept X driver index (`0..11`) for relief curves (`slope_deg` default).
    pub curve_relief_axis: usize,
    /// Secondary Y driver index (`0..11`) for the 2D relief swatch (`height_over_sea_m` default).
    pub curve_relief_y_axis: usize,
    /// Selected relief recipe index inside `ReliefTable::recipes`.
    pub curve_relief_recipe: usize,
    /// Buffered stamp-id text input `(recipe_idx, synced_orig, buf)` for `Method::Stamps` in `Tab::Relief`.
    pub relief_stamp_text: Option<(usize, String, String)>,
    /// When true and a live cursor probe exists, hold non-swept drivers at the probed cursor values.
    pub curve_use_probe_drivers: bool,
    /// Disclosure state of the collapsible 2D synthetic blend swatch.
    pub curve_show_swatch: bool,
    /// The Curve Studio's sweeps and swatches of the last frame, reused while their inputs are the same (WDEF-021, WDEF-023).
    pub curve_memo: CurveMemo,
    /// Selected surface-type index (`0..SURFACE_TYPES.len()`) in the Region Rules sub-view.
    pub rule_surface_type: usize,
    /// Driver channel selected for `+ Add bias` in the Region Rules sub-view.
    pub rule_add_channel: usize,
    /// Material id selected for `+ Add scale` in the Region Rules sub-view (`0` auto-picks first unmapped).
    pub rule_add_material: u16,
    /// Active visual layer shown on the global preview map in `Tab::World`.
    pub world_layer: planet_editor::world_explorer::WorldMapLayer,
    /// Active sub-view inside `Tab::World` (`Explorer` vs `Inspector`, `1G`).
    pub world_section: WorldSection,
    /// Whether `regions.toml` footprints are drawn over the `Tab::World` equirectangular map (`1G`).
    pub world_show_regions_on_map: bool,
    /// Editable seed text box in `Tab::World`, synced whenever `draft.seed` changes externally.
    pub world_seed_text: String,
    /// Last `draft.seed` synced into `world_seed_text`.
    world_seed_synced: Option<u64>,
    /// Cached single-quad texture for the `Tab::World` 2D map preview (global `96×48` or zoomed `128×128`).
    world_map_tex: Option<(WorldMapTexKey, egui::TextureHandle)>,
    /// Number of times `world_map_tex` was uploaded (for cache hit / invalidation verification).
    world_map_tex_uploads: u64,
}

impl PanelState {
    pub fn new(layout: &Layout) -> PanelState {
        PanelState {
            tab: layout.tabs[0],
            query: String::new(),
            kind: None,
            typed: BTreeMap::new(),
            name: None,
            marks: Vec::new(),
            covered: Vec::new(),
            help: false,
            brush_text: BTreeMap::new(),
            bookmark_name: String::new(),
            region_name: String::new(),
            jump_text: String::new(),
            bookmark_rename: None,
            ruler_scrub: None,
            sites_section: SitesSection::All,
            sites_query: String::new(),
            sites_open_camera: true,
            sites_open_bookmarks: true,
            sites_open_regions: true,
            sites_open_repros: true,
            world_regions_query: String::new(),
            region_filter: RegionStateFilter::All,
            selected_material: None,
            material_add_name: String::new(),
            curve_popout: false,
            curve_slope_in_deg: true,
            curve_drag_handle: None,
            materials_open_probe: true,
            materials_open_drivers: false,
            materials_open_look: true,
            materials_section: MaterialsSection::ProbeLook,
            curve_mat_axis: 0,
            curve_mat_y_axis: 1,
            curve_mat_list: planet_editor::curve_studio::MaterialListKind::Substrate,
            curve_mat_entry: 0,
            curve_mat_response: 0,
            curve_relief_axis: 0,
            curve_relief_y_axis: 2,
            curve_relief_recipe: 0,
            relief_stamp_text: None,
            curve_use_probe_drivers: true,
            curve_show_swatch: true,
            curve_memo: CurveMemo::default(),
            rule_surface_type: 0,
            rule_add_channel: 0,
            rule_add_material: 0,
            world_layer: planet_editor::world_explorer::WorldMapLayer::Elevation,
            world_section: WorldSection::Explorer,
            world_show_regions_on_map: true,
            world_seed_text: String::new(),
            world_seed_synced: None,
            world_map_tex: None,
            world_map_tex_uploads: 0,
        }
    }

    /// The rectangle of a named widget in the last pass.
    pub fn mark(&self, name: &str) -> Option<egui::Rect> {
        self.marks.iter().find(|(n, _)| n == name).map(|(_, r)| *r)
    }

    /// Whether a point (in points) is over a panel.
    pub fn covers(&self, p: egui::Pos2) -> bool {
        self.covered.iter().any(|r| r.contains(p))
    }
}

/// One saved bookmark row shown in the Sites tab (VIEW-075).
#[derive(Clone, Debug, PartialEq)]
pub struct BookmarkRow {
    pub id: u64,
    pub name: String,
    pub summary: String,
    pub site_arg: String,
    pub distance_m: f64,
}

/// One scanned F9 repro entry shown in the Sites tab (VIEW-074, VIEW-075).
#[derive(Clone, Debug, PartialEq)]
pub struct ReproRow {
    pub index: usize,
    pub stem: String,
    pub summary: String,
    pub compatibility: planet_editor::repro_shelf::ReproCompatibility,
    pub has_path: bool,
    pub path_samples: Option<usize>,
    pub has_png: bool,
    pub replay_cmd: String,
}

/// Plain data backing the Sites & Repros tab (`Tab::Sites`, VIEW-075).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SitesView {
    pub readout: Option<planet_editor::bookmarks::CameraReadout>,
    pub bookmarks: Vec<BookmarkRow>,
    pub bookmarks_where: String,
    pub repros: Vec<ReproRow>,
    pub repros_dir: String,
    pub broken_repros: usize,
}

/// Plain data backing the Materials tab (`Tab::Materials`, GEN-221, LOOK-015, LOOK-016, WDEF-021, WDEF-023).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MaterialsView {
    pub probe: Option<planet_editor::material_probe::MaterialProbe>,
    pub look_on: bool,
    pub fallback_albedo: [f32; 3],
    pub fallback_roughness: f32,
    pub rows: Vec<planet_editor::material_look::MaterialLookRow>,
    pub available_sets: Vec<String>,
    pub dirty: bool,
    pub save_path: Option<String>,
    pub status: String,
    pub material_table: Option<planet_world_def::surface_material::SurfaceMaterialTable>,
    pub material_curves_dirty: bool,
    pub relief_table: Option<planet_world_def::relief::ReliefTable>,
    pub relief_curves_dirty: bool,
    pub relief_is_sample: bool,
    pub world_path: Option<String>,
    pub curve_status: String,
    pub selected_region_surface_type: Option<usize>,
    pub can_undo: bool,
    pub can_redo: bool,
    pub undo_count: usize,
    pub redo_count: usize,
}

/// Plain data backing the World Generator & Seed Explorer tab (`Tab::World`, `1O-2`, `1G`).
#[derive(Clone, Debug, PartialEq)]
pub struct WorldView {
    pub draft: planet_editor::world_explorer::WorldDraft,
    pub viewport: planet_editor::world_explorer::MapViewport,
    pub dirty: bool,
    pub preview: Option<planet_editor::world_explorer::WorldMapPreview>,
    pub preview_ticket: u64,
    pub preview_busy: bool,
    pub preview_stale: bool,
    pub world_path: Option<String>,
    pub world_toml: String,
    pub status: String,
    pub camera_geo: Option<planet_editor::polyline::GeoPoint>,
    pub material_names: Vec<(u16, String)>,
    pub summary: planet_editor::world_inspector::WorldDefSummary,
    pub regions_summary: planet_editor::world_inspector::RegionStatusSummary,
}

impl Default for WorldView {
    fn default() -> Self {
        Self {
            draft: planet_editor::world_explorer::WorldDraft {
                seed: 0,
                radius_m: 6_371_000.0,
                sea_level_m: planet_world_def::DEFAULT_SEA_LEVEL_M,
                sea_min_area_fraction: planet_world_def::EARTH_OCEAN_MIN_AREA_FRACTION,
                relief_scale: 1.0,
                height_field: None,
                site: None,
            },
            viewport: planet_editor::world_explorer::MapViewport::GLOBAL,
            dirty: false,
            preview: None,
            preview_ticket: 0,
            preview_busy: false,
            preview_stale: false,
            world_path: None,
            world_toml: String::new(),
            status: String::new(),
            camera_geo: None,
            material_names: Vec::new(),
            summary: planet_editor::world_inspector::WorldDefSummary::default(),
            regions_summary: planet_editor::world_inspector::RegionStatusSummary::default(),
        }
    }
}

/// What the panels show.
pub struct PanelData<'a> {
    pub layout: &'a Layout,
    pub tool: &'a Tool,
    /// The brush's numbers while a brush tool is on.
    pub brush: Option<planet_editor::session::BrushSettings>,
    pub selected: Option<ItemId>,
    /// The edits the camera shows, nearest first.
    pub near: &'a [Row],
    /// The search results (planet-wide), nearest first; used when the query or a kind filter is set.
    pub found: &'a [Row],
    pub groups: &'a [LayerGroup],
    pub chain: &'a [Row],
    /// The problems list (VIEW-047), the steepest first.
    pub problems: &'a [planet_editor::problems::Problem],
    pub hidden: &'a [ItemId],
    pub inspector: Option<&'a Inspector>,
    pub can_undo: bool,
    pub can_redo: bool,
    pub undo_depth: usize,
    pub status: &'a str,
    pub edit_count: usize,
    /// Where the edits are saved (a directory), or a note that they are not.
    pub saved: &'a str,
    /// The window's own status line (path, overlay).
    pub view_status: &'a str,
    /// The rows of the Keys tab (VIEW-057): the keys the window accepts now, by group, with their state.
    pub keys: &'a [planet_frame::keytable::KeyRow],
    /// The item store's count and load time against the revisit trigger of ADR 0066 point 6 (AUTH-006); `None` where there is no editor.
    pub store: Option<&'a planet_editor::store_watch::StoreWatch>,
    /// Live camera readout, site bookmarks, and F9 repro captures for the Sites tab (VIEW-075).
    pub sites: &'a SitesView,
    /// The region boxes of the regions file (VIEW-077).
    pub regions: &'a crate::regionedit::RegionsView,
    /// Live cursor coordinates, elevation, and local slope readout (VIEW-076).
    pub cursor: Option<planet_editor::ruler::CursorReadout>,
    /// Active two-point ruler transect (or rubber-band preview while anchored, VIEW-076).
    pub ruler: Option<&'a planet_editor::ruler::TransectProfile>,
    /// True while `ruler` is a live rubber-band preview (point B not pinned yet).
    pub ruler_rubber: bool,
    /// Live cursor material probe and surface-material `.look.toml` editor data (`Tab::Materials`).
    pub materials: &'a MaterialsView,
    /// Interactive World Generator & Seed Explorer draft, preview, and stats (`Tab::World`).
    pub world: &'a WorldView,
}

fn kind_color(kind: &str) -> egui::Color32 {
    match kind {
        "crater" | "hill" | "plateau" => AMBER,
        "ridge" => ORANGE,
        "channel" => TEAL,
        "region" => GREEN,
        "brush" => BRUSH_COLOUR,
        _ => BLUE,
    }
}

/// The text of a tool's button.
pub fn tool_label(tool: &Tool) -> String {
    match tool {
        Tool::Select => "Select  [1]".to_string(),
        Tool::Stamp(k) => {
            let n = STAMP_KINDS.iter().position(|s| s == k).map_or(0, |i| i + 2);
            format!("{}  [{n}]", planet_editor::params::kind_title(k))
        }
        Tool::Line(k) => {
            let n = 2 + STAMP_KINDS.len() + LINE_KINDS.iter().position(|s| s == k).unwrap_or(0);
            format!("{} (draw)  [{n}]", planet_editor::params::kind_title(k))
        }
        Tool::Region => format!("Region (draw)  [{}]", 2 + STAMP_KINDS.len() + LINE_KINDS.len()),
        Tool::Brush(k) => {
            let at = BrushKind::ALL.iter().position(|b| b == k).unwrap_or(0);
            let key = ["8", "9", "0", "-"][at];
            format!("{} brush  [{key}]", planet_editor::params::kind_title(k.name()))
        }
        Tool::Ruler => "Ruler".to_string(),
    }
}

/// The text of a row: the label, the kind and, when the row has one, its detail (the parts of a split line, the strokes of a brush, the
/// points of a line or a region, VIEW-016).
pub fn row_text(row: &Row) -> String {
    let kind = planet_editor::params::kind_title(&row.kind);
    match row.detail() {
        d if d.is_empty() => format!("{}  ({kind})", row.label),
        d => format!("{}  ({kind}) · {d}", row.label),
    }
}

fn row_button(ui: &mut egui::Ui, st: &mut PanelState, ev: &mut Vec<Event>, row: &Row, selected: bool, name: &str) {
    ui.horizontal(|ui| {
        ui.colored_label(kind_color(&row.kind), "●");
        let r = ui.selectable_label(selected, &row.label);
        st.marks.push((format!("{name}:{}", row.label), r.rect));
        if r.double_clicked() {
            ev.push(Event::FlyTo(row.id));
        } else if r.clicked() {
            ev.push(Event::Select(row.id));
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.weak(format_metres(row.distance_m));
        });
    });
    let detail = row.detail();
    let detail = if detail.is_empty() { String::new() } else { format!(" · {detail}") };
    ui.small(format!("{} · reach {}{detail}", planet_editor::params::kind_title(&row.kind), format_metres(row.reach_m)));
    if row.steep {
        let r = ui.colored_label(AMBER, format!("⚠ {}", planet_editor::slope::WARNING));
        st.marks.push((format!("steep:{}", row.label), r.rect));
    }
}

fn rail(ui: &mut egui::Ui, st: &mut PanelState, d: &PanelData, ev: &mut Vec<Event>) {
    let mut tools = vec![Tool::Select];
    tools.extend(STAMP_KINDS.iter().map(|k| Tool::Stamp((*k).to_string())));
    tools.extend(LINE_KINDS.iter().map(|k| Tool::Line((*k).to_string())));
    tools.push(Tool::Region);
    tools.extend(BrushKind::ALL.iter().map(|k| Tool::Brush(*k)));
    tools.push(Tool::Ruler);
    for t in tools {
        let on = d.tool == &t;
        let r = ui.add(egui::Button::new(tool_label(&t)).selected(on));
        st.marks.push((format!("tool:{}", tool_label(&t)), r.rect));
        if r.clicked() {
            ev.push(Event::Tool(t));
        }
    }
}

/// How Up and Down step a value field (VIEW-041).
#[derive(Clone, Copy, Debug)]
pub struct FieldStep {
    pub value: f64,
    pub step: f64,
    pub unit: planet_editor::params::Unit,
    pub range: Option<(f64, f64)>,
}

/// A numeric field of the inspector or the brush (VIEW-041): the text is typed and committed on Enter or when the focus leaves, Enter keeps the
/// focus in the field, and Up and Down (Shift: ten times) step the value and commit it at once. Returns the response and the text to commit now.
pub fn value_field(ui: &mut egui::Ui, buf: &mut String, current: &str, step: FieldStep) -> (egui::Response, Option<String>) {
    use planet_editor::params::{format_value, parse_value, stepped};
    let r = ui.add(egui::TextEdit::singleline(buf).desired_width(110.0));
    let mut commit = None;
    if r.has_focus() {
        // Shift first: egui matches Shift logically, so the plain key would also take the shifted press.
        let key = |ui: &mut egui::Ui, k: egui::Key| {
            ui.input_mut(|i| {
                if i.consume_key(egui::Modifiers::SHIFT, k) {
                    Some(true)
                } else if i.consume_key(egui::Modifiers::NONE, k) {
                    Some(false)
                } else {
                    None
                }
            })
        };
        let pressed = key(ui, egui::Key::ArrowUp).map(|s| (true, s)).or_else(|| key(ui, egui::Key::ArrowDown).map(|s| (false, s)));
        if let Some((up, shift)) = pressed {
            let base = if buf.trim() == current { step.value } else { parse_value(buf, step.unit).unwrap_or(step.value) };
            let text = format_value(stepped(base, step.step, step.range, up, shift), step.unit);
            *buf = text.clone();
            commit = Some(text);
        }
    }
    if r.lost_focus() {
        let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
        if commit.is_none() && buf.trim() != current {
            commit = Some(buf.trim().to_string());
        }
        if enter {
            // Enter keeps the focus in the field: the next number can be typed or stepped at once.
            r.request_focus();
        }
    }
    (r, commit)
}

/// The brush's numbers: the radius and the strength in metres (typed like any value) and, for a flatten, the height it levels towards
/// ("auto": the terrain height under the start of the stroke).
fn brush_section(ui: &mut egui::Ui, st: &mut PanelState, b: &planet_editor::session::BrushSettings, flatten: bool, ev: &mut Vec<Event>) {
    ui.weak("Brush");
    type Field<'a> = (&'static str, &'a str, String, fn(String) -> Event);
    let fields: [Field; 3] = [
        ("brush-radius", "Radius", format_metres(b.radius_m), Event::BrushRadius),
        ("brush-strength", "Strength", format_metres(b.strength_m), Event::BrushStrength),
        ("brush-target", "Flatten height", b.target_m.map_or("auto".to_string(), format_metres), Event::BrushTarget),
    ];
    egui::Grid::new("brush-fields").num_columns(2).show(ui, |ui| {
        for (name, label, current, make) in fields {
            if name == "brush-target" && !flatten {
                continue;
            }
            ui.label(label);
            let buf = st.brush_text.entry(name).or_insert_with(|| current.clone());
            // A brush number is metres; the field steps by 1 % of it, at least a metre.
            let value = planet_editor::params::parse_value(&current, planet_editor::params::Unit::Metres).unwrap_or(0.0);
            let range = match name {
                "brush-radius" => Some(planet_editor::brush::RADIUS_RANGE_M),
                "brush-strength" => Some(planet_editor::brush::STRENGTH_RANGE_M),
                _ => None,
            };
            let step = FieldStep {
                value,
                step: if name == "brush-strength" { 0.1 } else { 1.0 },
                unit: planet_editor::params::Unit::Metres,
                range,
            };
            let (r, commit) = value_field(ui, buf, &current, step);
            st.marks.push((name.to_string(), r.rect));
            if let Some(text) = commit {
                ev.push(make(text));
            }
            let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
            if r.lost_focus() && !enter {
                st.brush_text.remove(name);
            } else if !r.has_focus() && !r.lost_focus() {
                *buf = current;
            }
            ui.end_row();
        }
    });
    ui.small("Metres; the strength is the largest height change at the stroke's centre line.");
    ui.separator();
}

fn left_panel(ui: &mut egui::Ui, st: &mut PanelState, d: &PanelData, ev: &mut Vec<Event>) {
    // Keep wide labels wrapped to the current (resizable) panel width so switching tabs never auto-inflates the dock.
    ui.set_max_width(ui.available_width());
    ui.horizontal_wrapped(|ui| {
        for tab in &d.layout.tabs {
            let title = if *tab == Tab::Problems && !d.problems.is_empty() {
                format!("{} ({})", tab.title(), d.problems.len())
            } else {
                tab.title().to_string()
            };
            let r = ui.selectable_value(&mut st.tab, *tab, title);
            st.marks.push((format!("tab:{}", tab.key()), r.rect));
        }
    });
    ui.separator();
    if !d.layout.tabs.contains(&st.tab) {
        st.tab = d.layout.tabs[0];
    }
    let panel_w = ui.available_width();
    egui::ScrollArea::both().max_width(panel_w).auto_shrink([false, false]).show(ui, |ui| match st.tab {
        Tab::Near => {
            let r =
                ui.add(egui::TextEdit::singleline(&mut st.query).hint_text("Search edits by name or type").desired_width(f32::INFINITY));
            st.marks.push(("search".to_string(), r.rect));
            ui.horizontal_wrapped(|ui| {
                let mut kinds = vec![None];
                kinds.extend(STAMP_KINDS.iter().map(|k| Some((*k).to_string())));
                for k in kinds {
                    let title = k.as_deref().map_or("All".to_string(), planet_editor::params::kind_title);
                    let r = ui.selectable_label(st.kind == k, &title);
                    st.marks.push((format!("kind:{title}"), r.rect));
                    if r.clicked() {
                        st.kind = k;
                    }
                }
            });
            let searching = !st.query.trim().is_empty() || st.kind.is_some();
            let rows = if searching { d.found } else { d.near };
            ui.label(
                egui::RichText::new(if searching { "Matching, nearest to the camera" } else { "Nearest to the camera" }).small().weak(),
            );
            for row in rows {
                row_button(ui, st, ev, row, d.selected == Some(row.id), "row");
            }
            if rows.is_empty() {
                ui.weak(if searching {
                    "No edit matches. Clear the search or the filter."
                } else {
                    "No edit in view. Pick a stamp tool and click the planet."
                });
            }
        }
        Tab::Layers => {
            ui.label(egui::RichText::new("Apply order: bottom to top").small().weak());
            for g in d.groups {
                ui.strong(&g.layer);
                for row in &g.rows {
                    ui.horizontal(|ui| {
                        let mut shown = !d.hidden.contains(&row.id);
                        let c = ui.checkbox(&mut shown, "");
                        st.marks.push((format!("show:{}", row.label), c.rect));
                        if c.changed() {
                            ev.push(Event::ToggleHidden(row.id));
                        }
                        row_button_inline(ui, st, ev, row, d.selected == Some(row.id));
                    });
                }
            }
            ui.separator();
            ui.weak("Procedural base: locked, generator pinned");
        }
        Tab::Problems => problems_tab(ui, st, d, ev),
        Tab::Sites => sites_tab(ui, st, d, ev),
        Tab::Materials => materials_tab(ui, st, d, ev),
        Tab::Relief => relief_tab(ui, st, d, ev),
        Tab::World => world_tab(ui, st, d, ev),
        Tab::Keys => keys_tab(ui, st, d),
        Tab::Graph => {
            ui.label(egui::RichText::new("Chain, top applies first").small().weak());
            ui.group(|ui| {
                ui.weak("Procedural base");
            });
            for row in d.chain {
                ui.label("↓");
                row_button(ui, st, ev, row, d.selected == Some(row.id), "chain");
            }
            ui.label("↓");
            ui.group(|ui| {
                ui.weak("Tiles: regenerated where the edits touch");
            });
        }
    });
}

/// Case-insensitive multi-word substring match used by the Sites tab unified filter.
fn sites_query_matches(query: &str, haystacks: &[&str]) -> bool {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return true;
    }
    let lowered: Vec<String> = haystacks.iter().map(|s| s.to_ascii_lowercase()).collect();
    trimmed.split_ascii_whitespace().all(|tok| {
        let needle = tok.to_ascii_lowercase();
        lowered.iter().any(|h| h.contains(&needle))
    })
}

/// Disclosure header for one Sites tab section, returning whether its body should be shown.
fn sites_section_header(
    ui: &mut egui::Ui,
    st: &mut PanelState,
    key: &str,
    title: &str,
    open: &mut bool,
    collapsible: bool,
    badges: impl FnOnce(&mut egui::Ui),
) -> bool {
    let shown = !collapsible || *open;
    ui.horizontal_wrapped(|ui| {
        let label = if collapsible { format!("{} {title}", if shown { "▾" } else { "▸" }) } else { title.to_string() };
        let r = ui.selectable_label(false, egui::RichText::new(label).strong());
        st.marks.push((format!("sites:toggle:{key}"), r.rect));
        if collapsible && r.clicked() {
            *open = !*open;
        }
        badges(ui);
    });
    !collapsible || *open
}

/// Draws a color-coded invalidation-contract pill (`Live` / `Tile Reload` / `Needs Bake`) with hover tooltip.
fn invalidation_badge(ui: &mut egui::Ui, st: &mut PanelState, mark_key: &str, kind: InvalidationBadge) {
    let (label, color, tip) = match kind {
        InvalidationBadge::Live => ("Live", GREEN, "Instant GPU uniform update · zero tile rebuild · zero bake invalidation"),
        InvalidationBadge::TileReload => ("Tile Reload", TEAL, "Rebuilds visible tiles incrementally in viewport · zero erosion re-bake"),
        InvalidationBadge::NeedsBake => ("Needs Bake", AMBER, "Moves base_hash · run cargo xtask bake-region and reopen editor"),
    };
    let r = ui.label(egui::RichText::new(format!("[{label}]")).small().strong().color(color)).on_hover_text(tip);
    st.marks.push((mark_key.to_string(), r.rect));
}

/// The Sites tab (VIEW-075): sub-view switcher, unified filter, collapsible Camera & Jump, Bookmarks, and F9 Repro Shelf.
fn sites_tab(ui: &mut egui::Ui, st: &mut PanelState, d: &PanelData, ev: &mut Vec<Event>) {
    use planet_editor::repro_shelf::ReproCompatibility;

    // Compact sub-view switcher for Bookmarks & Repros; Regions live under World -> Regions (VIEW-077).
    ui.horizontal_wrapped(|ui| {
        let sections = [
            (SitesSection::All, "all", "All".to_string()),
            (SitesSection::Bookmarks, "bookmarks", format!("Bookmarks ({})", d.sites.bookmarks.len())),
            (SitesSection::Repros, "repros", format!("Repros ({})", d.sites.repros.len())),
        ];
        for (sec, key, label) in sections {
            let r = ui.selectable_value(&mut st.sites_section, sec, label);
            st.marks.push((format!("sites:section:{key}"), r.rect));
        }
        let go_reg =
            ui.small_button(format!("Regions ({}) →", d.regions.rows.len())).on_hover_text("Manage region bake boxes in World → Regions");
        st.marks.push(("sites:goto_world_regions".to_string(), go_reg.rect));
        if go_reg.clicked() {
            st.tab = Tab::World;
            st.world_section = WorldSection::Regions;
        }
    });

    // Unified live filter across Bookmarks and F9 Repros.
    ui.horizontal(|ui| {
        let filter_w = if st.sites_query.is_empty() { ui.available_width() } else { (ui.available_width() - 28.0).max(80.0) };
        let fr = ui.add(egui::TextEdit::singleline(&mut st.sites_query).hint_text("Filter bookmarks, repros…").desired_width(filter_w));
        st.marks.push(("sites:filter".to_string(), fr.rect));
        if !st.sites_query.is_empty() {
            let clr = ui.small_button("×").on_hover_text("Clear Sites filter");
            st.marks.push(("sites:filter-clear".to_string(), clr.rect));
            if clr.clicked() {
                st.sites_query.clear();
            }
        }
    });

    let all_view = st.sites_section == SitesSection::All;
    let query = st.sites_query.clone();
    let filtering = !query.trim().is_empty();

    if all_view {
        ui.separator();
        let mut open = st.sites_open_camera;
        let show = sites_section_header(ui, st, "camera", "Camera", &mut open, true, |_| {});
        st.sites_open_camera = open;
        if show {
            if let Some(readout) = &d.sites.readout {
                let r = ui.label(readout.summary());
                st.marks.push(("site:readout".to_string(), r.rect));
                let flag = readout.site_flag();
                ui.horizontal_wrapped(|ui| {
                    ui.monospace(&flag);
                    let cp = ui.small_button("Copy").on_hover_text("Copy --site flag to clipboard");
                    st.marks.push(("site:copy-flag".to_string(), cp.rect));
                    if cp.clicked() {
                        ui.ctx().copy_text(flag.clone());
                    }
                });
            } else {
                let r = ui.weak("No camera pose yet.");
                st.marks.push(("site:readout".to_string(), r.rect));
            }
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                let jr = ui.add(egui::TextEdit::singleline(&mut st.jump_text).hint_text("LAT, LON[, ALT]").desired_width(180.0));
                st.marks.push(("site:jump-input".to_string(), jr.rect));
                let enter = jr.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                let go = ui.button("Go");
                st.marks.push(("site:jump-go".to_string(), go.rect));
                if enter || go.clicked() {
                    ev.push(Event::JumpCoords(st.jump_text.trim().to_string()));
                }
            });
        }
    }

    if all_view || st.sites_section == SitesSection::Bookmarks {
        ui.separator();
        let matched_bookmarks: Vec<&BookmarkRow> =
            d.sites.bookmarks.iter().filter(|b| sites_query_matches(&query, &[&b.name, &b.summary, &b.site_arg])).collect();
        let total_bm = d.sites.bookmarks.len();
        let shown_bm = matched_bookmarks.len();
        let mut open = st.sites_open_bookmarks;
        let show = sites_section_header(ui, st, "bookmarks", "Bookmarks", &mut open, all_view, |ui| {
            let count = if filtering { format!("{shown_bm}/{total_bm}") } else { format!("{total_bm}") };
            ui.weak(count);
        });
        st.sites_open_bookmarks = open;
        if show {
            if !d.sites.bookmarks_where.is_empty() {
                ui.label(egui::RichText::new(&d.sites.bookmarks_where).small().weak());
            }
            ui.horizontal(|ui| {
                let nr = ui.add(egui::TextEdit::singleline(&mut st.bookmark_name).hint_text("Site name (optional)").desired_width(165.0));
                st.marks.push(("site:new-name".to_string(), nr.rect));
                let enter = nr.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                let save = ui.button("Save view");
                st.marks.push(("site:save".to_string(), save.rect));
                if enter || save.clicked() {
                    ev.push(Event::SaveBookmark { name: std::mem::take(&mut st.bookmark_name) });
                }
            });

            if d.sites.bookmarks.is_empty() {
                ui.weak("No saved sites yet.");
            } else if matched_bookmarks.is_empty() {
                ui.weak("No bookmark matches the filter.");
            }
            for b in matched_bookmarks {
                ui.push_id(b.id, |ui| {
                    ui.group(|ui| {
                        ui.horizontal(|ui| {
                            let current = st
                                .bookmark_rename
                                .as_ref()
                                .filter(|(id, _)| *id == b.id)
                                .map(|(_, s)| s.clone())
                                .unwrap_or_else(|| b.name.clone());
                            let mut edited = current;
                            let r = ui.add(egui::TextEdit::singleline(&mut edited).desired_width(145.0));
                            st.marks.push((format!("bookmark:name:{}", b.id), r.rect));
                            if r.has_focus() || r.lost_focus() {
                                st.bookmark_rename = Some((b.id, edited.clone()));
                            }
                            if r.lost_focus() {
                                let trimmed = edited.trim().to_string();
                                if !trimmed.is_empty() && trimmed != b.name {
                                    ev.push(Event::RenameBookmark { id: b.id, name: trimmed });
                                }
                                st.bookmark_rename = None;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.weak(format_metres(b.distance_m));
                            });
                        });
                        ui.label(egui::RichText::new(&b.summary).small().weak());
                        ui.horizontal_wrapped(|ui| {
                            let jump = ui.button("Jump");
                            st.marks.push((format!("bookmark:jump:{}", b.id), jump.rect));
                            if jump.clicked() {
                                ev.push(Event::JumpBookmark(b.id));
                            }
                            let del =
                                ui.add(egui::Button::new(egui::RichText::new("Delete").color(egui::Color32::from_rgb(242, 179, 179))));
                            st.marks.push((format!("bookmark:delete:{}", b.id), del.rect));
                            if del.clicked() {
                                ev.push(Event::DeleteBookmark(b.id));
                            }
                            let site_flag = format!("--site {}", b.site_arg);
                            let cp = ui.small_button("Copy").on_hover_text("Copy --site flag to clipboard");
                            st.marks.push((format!("bookmark:copy:{}", b.id), cp.rect));
                            if cp.clicked() {
                                ui.ctx().copy_text(site_flag.clone());
                            }
                            ui.monospace(site_flag);
                        });
                    });
                });
            }
        }
    }

    if all_view || st.sites_section == SitesSection::Repros {
        ui.separator();
        let matched_repros: Vec<&ReproRow> =
            d.sites.repros.iter().filter(|r| sites_query_matches(&query, &[&r.stem, &r.summary, &r.replay_cmd])).collect();
        let total_rp = d.sites.repros.len();
        let shown_rp = matched_repros.len();
        let mut open = st.sites_open_repros;
        let show = sites_section_header(ui, st, "repros", "F9 Repro Shelf", &mut open, all_view, |ui| {
            let count = if filtering { format!("{shown_rp}/{total_rp}") } else { format!("{total_rp}") };
            ui.weak(count);
            if d.sites.broken_repros > 0 {
                ui.colored_label(ORANGE, format!("⚠ {}", d.sites.broken_repros));
            }
        });
        st.sites_open_repros = open;
        if show {
            ui.horizontal(|ui| {
                let cap = ui.button("Capture F9");
                st.marks.push(("repro:capture".to_string(), cap.rect));
                if cap.clicked() {
                    ev.push(Event::CaptureRepro);
                }
                let ref_btn = ui.button("Refresh");
                st.marks.push(("repro:refresh".to_string(), ref_btn.rect));
                if ref_btn.clicked() {
                    ev.push(Event::RefreshRepros);
                }
            });
            if !d.sites.repros_dir.is_empty() {
                ui.label(egui::RichText::new(&d.sites.repros_dir).small().weak());
            }
            if d.sites.broken_repros > 0 {
                ui.colored_label(ORANGE, format!("⚠ {} unreadable .bundle file(s) skipped", d.sites.broken_repros));
            }
            if d.sites.repros.is_empty() {
                ui.weak("No F9 repro bundles found yet.");
            } else if matched_repros.is_empty() {
                ui.weak("No repro bundle matches the filter.");
            }
            for r in matched_repros {
                ui.push_id(&r.stem, |ui| {
                    ui.group(|ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.strong(&r.stem);
                            let (badge, color) = match r.compatibility {
                                ReproCompatibility::MatchesWorld => ("match", GREEN),
                                ReproCompatibility::DifferentDefinition => ("diff world", AMBER),
                                ReproCompatibility::DifferentSeed => ("seed !=", ORANGE),
                            };
                            ui.colored_label(color, badge);
                            if let Some(samples) = r.path_samples {
                                ui.weak(format!("path ({samples})"));
                            } else if r.has_path {
                                ui.weak("path");
                            }
                            if r.has_png {
                                ui.weak("png");
                            }
                        });
                        ui.label(egui::RichText::new(&r.summary).small().weak());
                        ui.horizontal_wrapped(|ui| {
                            let jump = ui.button("Jump");
                            st.marks.push((format!("repro:jump:{}", r.stem), jump.rect));
                            if jump.clicked() {
                                ev.push(Event::JumpRepro(r.index));
                            }
                            let bm = ui.button("Bookmark");
                            st.marks.push((format!("repro:bookmark:{}", r.stem), bm.rect));
                            if bm.clicked() {
                                ev.push(Event::BookmarkRepro(r.index));
                            }
                            let cp = ui.small_button("Copy").on_hover_text("Copy replay command to clipboard");
                            st.marks.push((format!("repro:copy:{}", r.stem), cp.rect));
                            if cp.clicked() {
                                ui.ctx().copy_text(r.replay_cmd.clone());
                            }
                        });
                        ui.label(egui::RichText::new(&r.replay_cmd).monospace().small());
                    });
                });
            }
        }
    }
}

/// The sRGB colour of a cell whose bytes are linear RGB (the material swatch's cells).
fn linear_rgb_bytes(c: [u8; 3]) -> egui::Color32 {
    linear_rgb_swatch([f32::from(c[0]) / 255.0, f32::from(c[1]) / 255.0, f32::from(c[2]) / 255.0])
}

/// Converts linear RGB (`0.0..=1.0`) to an sRGB `egui::Color32` for material swatches.
fn linear_rgb_swatch(rgb: [f32; 3]) -> egui::Color32 {
    egui::Rgba::from_rgb(rgb[0].clamp(0.0, 1.0), rgb[1].clamp(0.0, 1.0), rgb[2].clamp(0.0, 1.0)).into()
}

fn draw_swatch(ui: &mut egui::Ui, color: egui::Color32, size: f32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::hover());
    ui.painter().rect_filled(rect, 2.0, color);
    ui.painter().rect_stroke(rect, 2.0, egui::Stroke::new(1.0, egui::Color32::from_gray(90)), egui::StrokeKind::Inside);
}

fn material_swatch_color(rows: &[planet_editor::material_look::MaterialLookRow], id: u16, fallback: [f32; 3]) -> egui::Color32 {
    let rgb = rows.iter().find(|r| r.id == id).map_or(fallback, |r| [r.albedo[0] as f32, r.albedo[1] as f32, r.albedo[2] as f32]);
    linear_rgb_swatch(rgb)
}

fn materials_section_header(
    ui: &mut egui::Ui,
    st: &mut PanelState,
    key: &str,
    title: &str,
    open: &mut bool,
    badges: impl FnOnce(&mut egui::Ui),
) -> bool {
    let shown = *open;
    ui.horizontal_wrapped(|ui| {
        let label = format!("{} {title}", if shown { "▾" } else { "▸" });
        let r = ui.selectable_label(false, egui::RichText::new(label).strong());
        st.marks.push((format!("materials:toggle:{key}"), r.rect));
        if r.clicked() {
            *open = !*open;
        }
        badges(ui);
    });
    *open
}

/// The Materials tab (GEN-221, LOOK-015, LOOK-016, WDEF-021): live probe + `.look.toml` editor, interactive surface-material Curve Studio, and Region Rules.
fn materials_tab(ui: &mut egui::Ui, st: &mut PanelState, d: &PanelData, ev: &mut Vec<Event>) {
    use planet_editor::material_probe::{EntryRole, ResponseState};

    let m = d.materials;
    ui.spacing_mut().slider_width = 128.0;

    // Compact 3-button sub-view switcher + Live invalidation badge (VIEW-057, world-authoring O3).
    ui.horizontal_wrapped(|ui| {
        let probe_r = ui.selectable_value(&mut st.materials_section, MaterialsSection::ProbeLook, "Probe & Look");
        st.marks.push(("materials:section:probe".to_string(), probe_r.rect));
        let curves_label = if m.material_curves_dirty { "Curve Studio *" } else { "Curve Studio" };
        let curves_r = ui.selectable_value(&mut st.materials_section, MaterialsSection::CurveStudio, curves_label);
        st.marks.push(("materials:section:curves".to_string(), curves_r.rect));
        let rules_label = if m.material_curves_dirty { "Region Rules *" } else { "Region Rules" };
        let rules_r = ui.selectable_value(&mut st.materials_section, MaterialsSection::RegionRules, rules_label);
        st.marks.push(("materials:section:rules".to_string(), rules_r.rect));
        invalidation_badge(ui, st, "badge:live:materials", InvalidationBadge::Live);
    });
    // Compact Undo / Redo + Pop-out Curve Studio bar (world-authoring O2).
    ui.horizontal_wrapped(|ui| {
        let undo_lbl = if m.undo_count > 0 { format!("Undo ({})", m.undo_count) } else { "Undo".to_string() };
        let undo_r = ui.add_enabled(m.can_undo, egui::Button::new(undo_lbl).small());
        st.marks.push(("materials:undo".to_string(), undo_r.rect));
        if undo_r.clicked() {
            ev.push(Event::MaterialUndo);
        }
        let redo_lbl = if m.redo_count > 0 { format!("Redo ({})", m.redo_count) } else { "Redo".to_string() };
        let redo_r = ui.add_enabled(m.can_redo, egui::Button::new(redo_lbl).small());
        st.marks.push(("materials:redo".to_string(), redo_r.rect));
        if redo_r.clicked() {
            ev.push(Event::MaterialRedo);
        }
        let pop_lbl = if st.curve_popout { "Dock Studio" } else { "Pop out Studio" };
        let pop_r = ui.add(egui::Button::new(pop_lbl).small().selected(st.curve_popout));
        st.marks.push(("curves:mat:popout".to_string(), pop_r.rect));
        if pop_r.clicked() {
            st.curve_popout = !st.curve_popout;
        }
    });
    ui.separator();

    match st.materials_section {
        MaterialsSection::CurveStudio => {
            if st.curve_popout {
                ui.weak("Curve Studio is open in the floating window.");
                if ui.button("Dock Curve Studio").clicked() {
                    st.curve_popout = false;
                }
            } else {
                curve_studio_tab(ui, st, d, ev);
            }
            return;
        }
        MaterialsSection::RegionRules => {
            region_rules_tab(ui, st, d, ev);
            return;
        }
        MaterialsSection::ProbeLook => {}
    }

    // 1. Live Cursor Probe
    let mut open_probe = st.materials_open_probe;
    let show_probe = materials_section_header(ui, st, "probe", "Live Cursor Probe", &mut open_probe, |ui| {
        if let Some(p) = &m.probe {
            ui.weak(format!("{} {:.0}%", p.dominant_name, p.dominant_weight * 100.0));
        }
    });
    st.materials_open_probe = open_probe;
    if show_probe {
        if let Some(p) = &m.probe {
            let dom_col = material_swatch_color(&m.rows, p.dominant_id, m.fallback_albedo);
            ui.horizontal_wrapped(|ui| {
                draw_swatch(ui, dom_col, 13.0);
                ui.strong(format!("{} {:.0}%", p.dominant_name, p.dominant_weight * 100.0));
                if p.fallback_active && p.dominant_id == p.fallback_id {
                    ui.colored_label(AMBER, "(fallback)");
                }
                if let Some(st_name) = &p.surface_type_name {
                    ui.colored_label(TEAL, format!("region: {st_name}"));
                }
            });
            let sum_r = ui.label(egui::RichText::new(p.summary()).small().weak());
            st.marks.push(("materials:probe:summary".to_string(), sum_r.rect));

            let mut shown_weights: Vec<&planet_editor::material_probe::MaterialWeightRow> =
                p.weights.iter().filter(|w| w.weight > 0.001).take(6).collect();
            if shown_weights.is_empty() {
                if let Some(first) = p.weights.first() {
                    shown_weights.push(first);
                }
            }
            for w in shown_weights {
                let col = material_swatch_color(&m.rows, w.id, m.fallback_albedo);
                let role_tag = match w.role {
                    EntryRole::Substrate => "",
                    EntryRole::Overlay => " [ovl]",
                    EntryRole::Fallback => " [fb]",
                };
                ui.horizontal(|ui| {
                    draw_swatch(ui, col, 10.0);
                    let is_sel = st.selected_material == Some(w.id);
                    let label = format!("{} {:.1}%{role_tag}", w.name, w.weight * 100.0);
                    let r = ui.selectable_label(is_sel, label);
                    st.marks.push((format!("materials:probe:row:{}", w.id), r.rect));
                    if r.clicked() {
                        st.selected_material = Some(w.id);
                    }
                });
                let bar_w = ui.available_width().max(60.0);
                let (bar_rect, _) = ui.allocate_exact_size(egui::vec2(bar_w, 4.0), egui::Sense::hover());
                let painter = ui.painter();
                painter.rect_filled(bar_rect, 1.5, egui::Color32::from_gray(36));
                let fill_w = (bar_rect.width() * (w.weight as f32).clamp(0.0, 1.0)).max(0.0);
                if fill_w > 0.0 {
                    let fill_rect = egui::Rect::from_min_size(bar_rect.min, egui::vec2(fill_w, bar_rect.height()));
                    painter.rect_filled(fill_rect, 1.5, col);
                }
            }

            ui.add_space(4.0);
            let mut open_drivers = st.materials_open_drivers;
            let show_drivers = materials_section_header(ui, st, "drivers", "Drivers & Responses", &mut open_drivers, |ui| {
                ui.weak(format!("{}", p.drivers.len()));
            });
            st.materials_open_drivers = open_drivers;
            if show_drivers {
                let grid_r = egui::Grid::new("materials-drivers-grid").num_columns(3).spacing([6.0, 2.0]).show(ui, |ui| {
                    for dr in &p.drivers {
                        ui.small(dr.label);
                        ui.label(egui::RichText::new(&dr.formatted).monospace().small());
                        if dr.bias != 0.0 {
                            ui.colored_label(TEAL, egui::RichText::new(format!("{:+.2}", dr.bias)).monospace().small());
                        } else {
                            ui.label("");
                        }
                        ui.end_row();
                    }
                });
                st.marks.push(("materials:drivers:table".to_string(), grid_r.response.rect));

                let target_id = st.selected_material.filter(|id| p.weights.iter().any(|w| w.id == *id)).unwrap_or(p.dominant_id);
                if let Some(row) = p.weights.iter().find(|w| w.id == target_id) {
                    ui.add_space(3.0);
                    ui.label(
                        egui::RichText::new(format!("Responses: #{} {} (scale {:.2})", row.id, row.name, row.rule_scale)).small().strong(),
                    );
                    if row.responses.is_empty() {
                        ui.weak("No response rules (fallback or unconstrained).");
                    } else {
                        for tr in &row.responses {
                            let (tag, color) = match tr.state {
                                ResponseState::Plateau => ("plateau", GREEN),
                                ResponseState::Rising => ("rising", TEAL),
                                ResponseState::Falling => ("falling", AMBER),
                                ResponseState::ZeroBelow => ("zero<", ORANGE),
                                ResponseState::ZeroAbove => ("zero>", ORANGE),
                            };
                            ui.horizontal_wrapped(|ui| {
                                ui.colored_label(color, egui::RichText::new(tag).monospace().small());
                                ui.label(
                                    egui::RichText::new(format!(
                                        "{} x={:.2} [{:.1},{:.1},{:.1},{:.1}] -> {:.2}",
                                        tr.channel_name, tr.effective_x, tr.at[0], tr.at[1], tr.at[2], tr.at[3], tr.value
                                    ))
                                    .monospace()
                                    .small(),
                                );
                            });
                        }
                    }
                }
            }
        } else {
            let r = ui.weak("Hover over the planet to inspect live materials and drivers.");
            st.marks.push(("materials:probe:empty".to_string(), r.rect));
        }
    }

    ui.separator();

    // 2. Surface-Material Look (LOOK-015 / LOOK-016)
    let mut open_look = st.materials_open_look;
    let show_look = materials_section_header(ui, st, "look", "Surface-Material Look", &mut open_look, |ui| {
        if m.dirty {
            ui.colored_label(AMBER, "modified");
        } else {
            ui.weak("saved");
        }
    });
    st.materials_open_look = open_look;
    if show_look {
        let mut on = m.look_on;
        let on_r = ui.checkbox(&mut on, "Surface materials on");
        st.marks.push(("materials:on".to_string(), on_r.rect));
        if on_r.changed() {
            ev.push(Event::MaterialToggleOn(on));
        }

        ui.add_space(2.0);
        ui.horizontal(|ui| {
            draw_swatch(ui, linear_rgb_swatch(m.fallback_albedo), 12.0);
            ui.label(egui::RichText::new("Fallback").small().strong());
        });
        let mut fb_albedo = m.fallback_albedo;
        let mut fb_rough = m.fallback_roughness;
        let mut fb_changed = false;
        egui::Grid::new("materials-fallback-grid").num_columns(2).spacing([6.0, 2.0]).show(ui, |ui| {
            for (ch, (label, mark)) in
                [("R", "materials:fallback_r"), ("G", "materials:fallback_g"), ("B", "materials:fallback_b")].into_iter().enumerate()
            {
                ui.small(label);
                let r = ui.add(egui::Slider::new(&mut fb_albedo[ch], 0.0..=1.0).fixed_decimals(3));
                st.marks.push((mark.to_string(), r.rect));
                fb_changed |= r.changed();
                ui.end_row();
            }
            ui.small("Rough");
            let r = ui.add(egui::Slider::new(&mut fb_rough, 0.02..=1.0).fixed_decimals(3));
            st.marks.push(("materials:fallback_roughness".to_string(), r.rect));
            fb_changed |= r.changed();
            ui.end_row();
        });
        if fb_changed {
            ev.push(Event::MaterialSetFallback { albedo: fb_albedo, roughness: fb_rough });
        }

        ui.separator();

        // Keep selection valid against the active table.
        if st.selected_material.is_none_or(|id| !m.rows.iter().any(|r| r.id == id)) {
            st.selected_material = m.rows.first().map(|r| r.id);
        }

        if m.rows.is_empty() {
            ui.weak("No materials in body table.");
        } else {
            use planet_editor::curve_studio::{material_axis_spec, MaterialListKind};
            use planet_editor::material_studio::{
                linear_rgb_to_srgb_u8, material_role, region_overrides_for_material, srgb_u8_to_linear_rgb, trapezoid_cos_to_deg,
                MaterialRole, SLOPE_COS_CHANNEL,
            };

            ui.label(egui::RichText::new("Materials").small().weak());
            // Material CRUD add bar (world-authoring O2).
            ui.horizontal_wrapped(|ui| {
                let name_r = ui.add(egui::TextEdit::singleline(&mut st.material_add_name).hint_text("new_material").desired_width(104.0));
                st.marks.push(("materials:add_name".to_string(), name_r.rect));
                let can_add = !st.material_add_name.trim().is_empty();
                let add_sub = ui.add_enabled(can_add, egui::Button::new("+ Sub").small()).on_hover_text("Add new Substrate material");
                st.marks.push(("materials:add_substrate".to_string(), add_sub.rect));
                if add_sub.clicked() {
                    let name = std::mem::take(&mut st.material_add_name);
                    ev.push(Event::MaterialAdd { name, role: MaterialRole::Substrate });
                }
                let add_ov = ui.add_enabled(can_add, egui::Button::new("+ Ovl").small()).on_hover_text("Add new Overlay material");
                st.marks.push(("materials:add_overlay".to_string(), add_ov.rect));
                if add_ov.clicked() {
                    let name = std::mem::take(&mut st.material_add_name);
                    ev.push(Event::MaterialAdd { name, role: MaterialRole::Overlay });
                }
            });
            for row in &m.rows {
                let col = linear_rgb_swatch([row.albedo[0] as f32, row.albedo[1] as f32, row.albedo[2] as f32]);
                ui.horizontal(|ui| {
                    draw_swatch(ui, col, 11.0);
                    let r = ui.selectable_label(st.selected_material == Some(row.id), format!("#{} {}", row.id, row.name));
                    st.marks.push((format!("materials:select:{}", row.id), r.rect));
                    if r.clicked() {
                        st.selected_material = Some(row.id);
                    }
                    if row.modified {
                        ui.colored_label(AMBER, "*");
                    }
                    if row.uses_fallback {
                        ui.weak("fb");
                    }
                    if let Some(set) = &row.set {
                        ui.colored_label(TEAL, egui::RichText::new(set).small());
                    }
                });
            }

            if let Some(row) = st.selected_material.and_then(|id| m.rows.iter().find(|r| r.id == id)) {
                ui.separator();
                let mut albedo = [row.albedo[0] as f32, row.albedo[1] as f32, row.albedo[2] as f32];
                let mut roughness = row.roughness as f32;
                let mut f0 = row.f0 as f32;
                let mut metallic = row.metallic as f32;
                let role = m.material_table.as_ref().and_then(|t| material_role(t, row.id));
                let is_table_fallback = m.material_table.as_ref().is_some_and(|t| t.fallback == row.id);
                ui.horizontal_wrapped(|ui| {
                    draw_swatch(ui, linear_rgb_swatch(albedo), 13.0);
                    ui.strong(format!("#{} {}", row.id, row.name));
                    if let Some(r_kind) = role {
                        ui.weak(format!("[{}]", r_kind.label()));
                    } else if row.uses_fallback {
                        ui.weak("(fallback)");
                    }
                    let clone_r = ui.small_button("Clone").on_hover_text("Duplicate material look & curves");
                    st.marks.push(("materials:clone".to_string(), clone_r.rect));
                    if clone_r.clicked() {
                        ev.push(Event::MaterialClone(row.id));
                    }
                    let del_r = ui
                        .add_enabled(!is_table_fallback && m.rows.len() > 1, egui::Button::new("Delete").small())
                        .on_disabled_hover_text("Cannot delete the active fallback material");
                    st.marks.push(("materials:delete".to_string(), del_r.rect));
                    if del_r.clicked() {
                        ev.push(Event::MaterialDelete(row.id));
                    }
                });

                // sRGB color picker transparently mapped to linear albedo (world-authoring O2, CON-14).
                let mut albedo_changed = false;
                let mut srgb_u8 = linear_rgb_to_srgb_u8(row.albedo);
                ui.horizontal(|ui| {
                    ui.small("sRGB Color");
                    let picker_r = ui.color_edit_button_srgb(&mut srgb_u8);
                    st.marks.push(("materials:srgb_picker".to_string(), picker_r.rect));
                    if picker_r.changed() {
                        let lin = srgb_u8_to_linear_rgb(srgb_u8);
                        albedo = [lin[0] as f32, lin[1] as f32, lin[2] as f32];
                        albedo_changed = true;
                    }
                    ui.weak(format!("#{:02X}{:02X}{:02X}", srgb_u8[0], srgb_u8[1], srgb_u8[2]));
                });

                egui::Grid::new("materials-edit-grid").num_columns(2).spacing([6.0, 3.0]).show(ui, |ui| {
                    for (ch, (label, mark)) in
                        [("Albedo R", "materials:albedo_r"), ("Albedo G", "materials:albedo_g"), ("Albedo B", "materials:albedo_b")]
                            .into_iter()
                            .enumerate()
                    {
                        ui.small(label);
                        let r = ui.add(egui::Slider::new(&mut albedo[ch], 0.0..=1.0).fixed_decimals(3));
                        st.marks.push((mark.to_string(), r.rect));
                        albedo_changed |= r.changed();
                        ui.end_row();
                    }
                    ui.small("Roughness");
                    let r = ui.add(egui::Slider::new(&mut roughness, 0.02..=1.0).fixed_decimals(3));
                    st.marks.push(("materials:roughness".to_string(), r.rect));
                    if r.changed() {
                        ev.push(Event::MaterialSetRoughness { id: row.id, roughness });
                    }
                    ui.end_row();

                    ui.small("F0");
                    let r = ui.add(egui::Slider::new(&mut f0, 0.0..=1.0).fixed_decimals(3));
                    st.marks.push(("materials:f0".to_string(), r.rect));
                    if r.changed() {
                        ev.push(Event::MaterialSetF0 { id: row.id, f0 });
                    }
                    ui.end_row();

                    ui.small("Metallic");
                    let r = ui.add(egui::Slider::new(&mut metallic, 0.0..=1.0).fixed_decimals(3));
                    st.marks.push(("materials:metallic".to_string(), r.rect));
                    if r.changed() {
                        ev.push(Event::MaterialSetMetallic { id: row.id, metallic });
                    }
                    ui.end_row();

                    ui.small("Texture set");
                    let current_set = row.set.as_deref().unwrap_or("None");
                    let combo = egui::ComboBox::from_id_salt("materials-texture-set").selected_text(current_set).show_ui(ui, |ui| {
                        let none_r = ui.selectable_label(row.set.is_none(), "None");
                        st.marks.push(("materials:set:none".to_string(), none_r.rect));
                        if none_r.clicked() && row.set.is_some() {
                            ev.push(Event::MaterialSetTextureSet { id: row.id, set: None });
                        }
                        for name in &m.available_sets {
                            let is_cur = row.set.as_deref() == Some(name.as_str());
                            let resp = ui.selectable_label(is_cur, name);
                            st.marks.push((format!("materials:set:{name}"), resp.rect));
                            if resp.clicked() && !is_cur {
                                ev.push(Event::MaterialSetTextureSet { id: row.id, set: Some(name.clone()) });
                            }
                        }
                        if let Some(cur) = &row.set {
                            if !m.available_sets.iter().any(|s| s == cur) {
                                let resp = ui.selectable_label(true, format!("{cur} (custom)"));
                                st.marks.push((format!("materials:set:{cur}"), resp.rect));
                            }
                        }
                    });
                    st.marks.push(("materials:texture_set".to_string(), combo.response.rect));
                    ui.end_row();
                });
                if albedo_changed {
                    ev.push(Event::MaterialSetAlbedo { id: row.id, albedo });
                }
                if m.available_sets.is_empty() {
                    ui.label(egui::RichText::new("No ground pack bound (--ground-pack DIR).").small().weak());
                }

                // Inline unified card: response curves (with slope in degrees) + region overrides for this material.
                if let Some(table) = &m.material_table {
                    ui.add_space(4.0);
                    let entry_match = table
                        .substrates
                        .iter()
                        .enumerate()
                        .find(|(_, e)| e.material == row.id)
                        .map(|(idx, e)| (MaterialListKind::Substrate, idx, e))
                        .or_else(|| {
                            table
                                .overlays
                                .iter()
                                .enumerate()
                                .find(|(_, e)| e.material == row.id)
                                .map(|(idx, e)| (MaterialListKind::Overlay, idx, e))
                        });
                    ui.horizontal_wrapped(|ui| {
                        ui.label(egui::RichText::new("Response Curves").small().strong());
                        if let Some((kind, idx, entry)) = entry_match {
                            let jump = ui.small_button("Edit curves");
                            st.marks.push(("materials:edit_curves".to_string(), jump.rect));
                            if jump.clicked() {
                                st.curve_mat_list = kind;
                                st.curve_mat_entry = idx;
                                st.curve_mat_response = 0;
                                if let Some(first) = entry.responses.first() {
                                    st.curve_mat_axis = first.channel;
                                }
                                st.materials_section = MaterialsSection::CurveStudio;
                            }
                        }
                    });
                    if let Some((_, _, entry)) = entry_match {
                        for resp in &entry.responses {
                            let (ch_lbl, at_disp, unit) = if resp.channel == SLOPE_COS_CHANNEL {
                                ("slope_deg", trapezoid_cos_to_deg(resp.at), "°")
                            } else {
                                (material_axis_spec(resp.channel).map_or("?", |s| s.key), resp.at, "")
                            };
                            let fmt_corner = |v: f64| {
                                if v.is_infinite() {
                                    if v.is_sign_negative() {
                                        "-∞".to_string()
                                    } else {
                                        "+∞".to_string()
                                    }
                                } else {
                                    format!("{}{unit}", curve_format_num(v))
                                }
                            };
                            ui.label(
                                egui::RichText::new(format!(
                                    "· {ch_lbl}: [{}, {}, {}, {}] k={}",
                                    fmt_corner(at_disp[0]),
                                    fmt_corner(at_disp[1]),
                                    fmt_corner(at_disp[2]),
                                    fmt_corner(at_disp[3]),
                                    curve_format_num(resp.breakup),
                                ))
                                .monospace()
                                .small(),
                            );
                        }
                    } else if is_table_fallback {
                        ui.weak("Active fallback substrate (fills any gap below 1.0).");
                    }

                    let overrides = region_overrides_for_material(table, row.id);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(egui::RichText::new("Region Overrides").small().strong());
                        let r_jump = ui.small_button("Region Rules");
                        st.marks.push(("materials:goto_rules".to_string(), r_jump.rect));
                        if r_jump.clicked() {
                            if let Some((ty, _, _)) = overrides.first() {
                                st.rule_surface_type = *ty;
                            }
                            st.materials_section = MaterialsSection::RegionRules;
                        }
                    });
                    if overrides.is_empty() {
                        ui.weak("None (no surface-type rule scales this material).");
                    } else {
                        ui.horizontal_wrapped(|ui| {
                            for (_, name, scale) in &overrides {
                                ui.colored_label(TEAL, egui::RichText::new(format!("{name} ×{scale:.2}")).small());
                            }
                        });
                    }
                }

                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    let reset = ui.button("Reset");
                    st.marks.push(("materials:reset".to_string(), reset.rect));
                    if reset.clicked() {
                        ev.push(Event::MaterialReset(row.id));
                    }
                    let reset_all = ui.button("Reset all");
                    st.marks.push(("materials:reset_all".to_string(), reset_all.rect));
                    if reset_all.clicked() {
                        ev.push(Event::MaterialResetAll);
                    }
                });
            }
        }

        ui.separator();
        ui.label(egui::RichText::new(m.save_path.as_deref().unwrap_or("no look file path (--look or --world)")).small().weak());
        ui.horizontal_wrapped(|ui| {
            if m.dirty {
                ui.colored_label(AMBER, "modified");
            } else {
                ui.weak("saved");
            }
            let save = ui.add_enabled(m.save_path.is_some(), egui::Button::new("Save .look.toml"));
            st.marks.push(("materials:save".to_string(), save.rect));
            if save.clicked() {
                ev.push(Event::MaterialSaveLook);
            }
        });
        if !m.status.is_empty() {
            let r = ui.label(egui::RichText::new(&m.status).small());
            st.marks.push(("materials:status".to_string(), r.rect));
        }
    }
}

const RELIEF_PALETTE: [[f32; 3]; 8] = [
    [0.90, 0.45, 0.25],
    [0.30, 0.72, 0.85],
    [0.42, 0.78, 0.40],
    [0.88, 0.74, 0.28],
    [0.72, 0.48, 0.88],
    [0.92, 0.48, 0.68],
    [0.52, 0.64, 0.92],
    [0.76, 0.72, 0.56],
];

fn relief_recipe_color(index: usize) -> egui::Color32 {
    let rgb = RELIEF_PALETTE[index % RELIEF_PALETTE.len()];
    egui::Color32::from_rgb((rgb[0] * 255.0) as u8, (rgb[1] * 255.0) as u8, (rgb[2] * 255.0) as u8)
}

fn curve_axis_title(spec: planet_editor::curve_studio::DriverAxisSpec) -> String {
    if spec.unit.is_empty() {
        spec.label.to_string()
    } else {
        format!("{} ({})", spec.label, spec.unit)
    }
}

fn curve_format_num(v: f64) -> String {
    let abs = v.abs();
    if abs >= 100.0 {
        format!("{v:.0}")
    } else if abs >= 10.0 {
        format!("{v:.1}")
    } else {
        format!("{v:.2}")
    }
}

fn default_interior_trapezoid(range: [f64; 2]) -> [f64; 4] {
    let span = (range[1] - range[0]).max(1e-6);
    [range[0] + 0.15 * span, range[0] + 0.30 * span, range[0] + 0.70 * span, range[0] + 0.85 * span]
}

fn probe_material_drivers(
    probe: Option<&planet_editor::material_probe::MaterialProbe>,
    use_probe: bool,
) -> ([f64; planet_editor::curve_studio::MATERIAL_AXIS_COUNT], Option<usize>) {
    let mut drivers = planet_editor::curve_studio::default_material_drivers();
    let mut surface_type = None;
    if use_probe {
        if let Some(p) = probe {
            for dr in &p.drivers {
                if dr.index < drivers.len() && dr.value.is_finite() {
                    drivers[dr.index] = dr.value;
                }
            }
            if let Some(name) = p.surface_type_name.as_deref() {
                surface_type = planet_world_def::region::SURFACE_TYPES.iter().position(|s| s.name == name);
            }
        }
    }
    (drivers, surface_type)
}

/// Maps shared live cursor probe channels into the 11-channel `WDEF-023` relief driver vector.
fn probe_relief_channel(probe: &planet_editor::material_probe::MaterialProbe, relief_axis: usize) -> Option<f64> {
    let val = match relief_axis {
        0 => probe.drivers.first().map(|d| libm::acos(d.value.clamp(-1.0, 1.0)).to_degrees()),
        2 => probe.drivers.get(1).map(|d| d.value),
        3 => probe.drivers.get(3).map(|d| d.value),
        4 => probe.drivers.get(4).map(|d| d.value),
        6 => probe.drivers.get(5).map(|d| d.value),
        7 => probe.drivers.get(6).map(|d| d.value),
        8 => probe.drivers.get(9).map(|d| d.value),
        9 => probe.drivers.get(8).map(|d| d.value),
        _ => None,
    };
    val.filter(|v| v.is_finite())
}

fn probe_relief_drivers(
    probe: Option<&planet_editor::material_probe::MaterialProbe>,
    use_probe: bool,
) -> [f64; planet_editor::curve_studio::RELIEF_AXIS_COUNT] {
    let mut drivers = planet_editor::curve_studio::default_relief_drivers();
    if use_probe {
        if let Some(p) = probe {
            for (idx, dst) in drivers.iter_mut().enumerate() {
                if let Some(v) = probe_relief_channel(p, idx) {
                    *dst = v;
                }
            }
        }
    }
    drivers
}

fn draw_curve_plot_frame(
    ui: &mut egui::Ui,
    st: &mut PanelState,
    mark: &str,
    range: [f64; 2],
    dead_zones: &[planet_editor::curve_studio::DeadZone],
) -> (egui::Rect, egui::Rect) {
    let (rect, plot, _) = draw_curve_plot_frame_interactive(ui, st, mark, range, dead_zones);
    (rect, plot)
}

fn draw_curve_plot_frame_interactive(
    ui: &mut egui::Ui,
    st: &mut PanelState,
    mark: &str,
    range: [f64; 2],
    dead_zones: &[planet_editor::curve_studio::DeadZone],
) -> (egui::Rect, egui::Rect, egui::Response) {
    let w = ui.available_width().clamp(160.0, 720.0);
    let h = 148.0_f32;
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, h), egui::Sense::click_and_drag());
    st.marks.push((mark.to_string(), rect));

    let plot =
        egui::Rect::from_min_max(egui::pos2(rect.left() + 2.0, rect.top() + 10.0), egui::pos2(rect.right() - 2.0, rect.bottom() - 14.0));
    let painter = ui.painter();
    painter.rect_filled(rect, 2.0, egui::Color32::from_gray(24));
    painter.rect_stroke(rect, 2.0, egui::Stroke::new(1.0, egui::Color32::from_gray(55)), egui::StrokeKind::Inside);

    let span = (range[1] - range[0]).max(1e-9);
    let x_of = |x: f64| plot.left() + (((x - range[0]) / span).clamp(0.0, 1.0) as f32) * plot.width();

    // Shade fallback dead-zone spans in translucent amber.
    let dz_fill = egui::Color32::from_rgba_unmultiplied(240, 169, 59, 45);
    for dz in dead_zones {
        let x0 = x_of(dz.start_x);
        let x1 = x_of(dz.end_x).max(x0 + 2.0).min(plot.right());
        painter.rect_filled(egui::Rect::from_min_max(egui::pos2(x0, plot.top()), egui::pos2(x1, plot.bottom())), 0.0, dz_fill);
    }

    // Horizontal reference lines at 0.0, 0.5, 1.0.
    let grid_stroke = egui::Stroke::new(0.8, egui::Color32::from_gray(58));
    for (lvl, label) in [(1.0_f32, "1.0"), (0.5_f32, "0.5"), (0.0_f32, "0.0")] {
        let y = plot.bottom() - lvl * plot.height();
        painter.hline(plot.x_range(), y, grid_stroke);
        painter.text(
            egui::pos2(plot.right() - 2.0, y),
            egui::Align2::RIGHT_CENTER,
            label,
            egui::FontId::monospace(8.5),
            egui::Color32::from_gray(135),
        );
    }

    // Bottom axis range labels.
    painter.text(
        egui::pos2(rect.left() + 4.0, rect.bottom() - 1.0),
        egui::Align2::LEFT_BOTTOM,
        curve_format_num(range[0]),
        egui::FontId::monospace(9.0),
        egui::Color32::from_gray(170),
    );
    painter.text(
        egui::pos2(rect.right() - 4.0, rect.bottom() - 1.0),
        egui::Align2::RIGHT_BOTTOM,
        curve_format_num(range[1]),
        egui::FontId::monospace(9.0),
        egui::Color32::from_gray(170),
    );

    (rect, plot, resp)
}

fn draw_curve_polyline(
    painter: &egui::Painter,
    plot: egui::Rect,
    range: [f64; 2],
    x_values: &[f64],
    weights: &[f64],
    stroke: egui::Stroke,
    dashed: bool,
) {
    let span = (range[1] - range[0]).max(1e-9);
    let pt = |x: f64, w: f64| {
        let px = plot.left() + (((x - range[0]) / span).clamp(0.0, 1.0) as f32) * plot.width();
        let py = plot.bottom() - (w.clamp(0.0, 1.0) as f32) * plot.height();
        egui::pos2(px, py)
    };
    for (i, pair) in x_values.windows(2).enumerate() {
        if dashed && (i % 2 == 1) {
            continue;
        }
        let p0 = pt(pair[0], weights[i]);
        let p1 = pt(pair[1], weights[i + 1]);
        painter.line_segment([p0, p1], stroke);
    }
}

fn draw_curve_overlays(
    painter: &egui::Painter,
    rect: egui::Rect,
    plot: egui::Rect,
    range: [f64; 2],
    cursor_x: Option<f64>,
    corners: Option<[f64; 4]>,
) {
    let span = (range[1] - range[0]).max(1e-9);
    let x_of = |x: f64| plot.left() + (((x - range[0]) / span).clamp(0.0, 1.0) as f32) * plot.width();

    if let Some(cx) = cursor_x {
        if cx.is_finite() && cx >= range[0] && cx <= range[1] {
            let px = x_of(cx);
            painter.vline(px, plot.y_range(), egui::Stroke::new(1.2, TEAL));
            let align = if px > rect.center().x { egui::Align2::RIGHT_TOP } else { egui::Align2::LEFT_TOP };
            let tx = if px > rect.center().x { px - 3.0 } else { px + 3.0 };
            painter.text(
                egui::pos2(tx, rect.top() + 1.0),
                align,
                format!("cursor {}", curve_format_num(cx)),
                egui::FontId::monospace(9.0),
                TEAL,
            );
        }
    }

    if let Some(at) = corners {
        let labels = ["a", "b", "c", "d"];
        for (idx, &val) in at.iter().enumerate() {
            if !val.is_finite() || val < range[0] || val > range[1] {
                continue;
            }
            let px = x_of(val);
            let top_edge = idx == 1 || idx == 2;
            let py = if top_edge { plot.top() + 2.0 } else { plot.bottom() - 2.0 };
            painter.circle(egui::pos2(px, py), 3.2, AMBER, egui::Stroke::new(1.0, egui::Color32::BLACK));
            let label_pos = egui::pos2(px, if top_edge { py + 5.0 } else { py - 5.0 });
            let align = if top_edge { egui::Align2::CENTER_TOP } else { egui::Align2::CENTER_BOTTOM };
            painter.text(label_pos, align, labels[idx], egui::FontId::monospace(8.5), AMBER);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_swatch_2d(
    ui: &mut egui::Ui,
    st: &mut PanelState,
    mark: &str,
    image: &SwatchImage,
    x_spec: planet_editor::curve_studio::DriverAxisSpec,
    y_spec: planet_editor::curve_studio::DriverAxisSpec,
    cursor_xy: Option<(f64, f64)>,
    name_of_id: impl Fn(u16) -> String,
) {
    let swatch = &*image.swatch;
    let w = ui.available_width().clamp(144.0, 360.0);
    let h = (w * (swatch.height as f32) / (swatch.width.max(1) as f32)).clamp(84.0, 200.0);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, h), egui::Sense::hover());
    st.marks.push((mark.to_string(), rect));

    let painter = ui.painter();
    // One image of the cells, the swatch's bottom row last in the texture (its row 0 is the bottom).
    painter.image(image.texture.id(), rect, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
    painter.rect_stroke(rect, 1.0, egui::Stroke::new(1.0, egui::Color32::from_gray(75)), egui::StrokeKind::Inside);

    if let Some((cx, cy)) = cursor_xy {
        let x_span = (swatch.x_range[1] - swatch.x_range[0]).max(1e-9);
        let y_span = (swatch.y_range[1] - swatch.y_range[0]).max(1e-9);
        if cx.is_finite()
            && cy.is_finite()
            && cx >= swatch.x_range[0]
            && cx <= swatch.x_range[1]
            && cy >= swatch.y_range[0]
            && cy <= swatch.y_range[1]
        {
            let px = rect.left() + (((cx - swatch.x_range[0]) / x_span).clamp(0.0, 1.0) as f32) * rect.width();
            let py = rect.bottom() - (((cy - swatch.y_range[0]) / y_span).clamp(0.0, 1.0) as f32) * rect.height();
            painter.circle(egui::pos2(px, py), 4.0, LIGHT, egui::Stroke::new(1.5, egui::Color32::BLACK));
        }
    }

    if let Some(pos) = resp.hover_pos() {
        let fx = f64::from((pos.x - rect.left()) / rect.width().max(1.0)).clamp(0.0, 1.0);
        let fy = f64::from((rect.bottom() - pos.y) / rect.height().max(1.0)).clamp(0.0, 1.0);
        let ix = ((fx * (swatch.width.saturating_sub(1) as f64)).round() as usize).min(swatch.width.saturating_sub(1));
        let iy = ((fy * (swatch.height.saturating_sub(1) as f64)).round() as usize).min(swatch.height.saturating_sub(1));
        let dom_id = swatch.dominant_ids[iy * swatch.width + ix];
        let x_val = swatch.x_range[0] + fx * (swatch.x_range[1] - swatch.x_range[0]);
        let y_val = swatch.y_range[0] + fy * (swatch.y_range[1] - swatch.y_range[0]);
        resp.on_hover_text(format!(
            "{} = {}, {} = {}\nDominant: {}",
            x_spec.key,
            curve_format_num(x_val),
            y_spec.key,
            curve_format_num(y_val),
            name_of_id(dom_id)
        ));
    }
}

fn dead_zone_badge(ui: &mut egui::Ui, st: &mut PanelState, mark: &str, zones: &[planet_editor::curve_studio::DeadZone]) {
    if zones.is_empty() {
        let r = ui.colored_label(GREEN, egui::RichText::new("No fallback dead zones").small());
        st.marks.push((mark.to_string(), r.rect));
    } else {
        let details: Vec<String> = zones
            .iter()
            .map(|z| format!("[{}..{}] (fb {:.0}%)", curve_format_num(z.start_x), curve_format_num(z.end_x), z.max_fallback * 100.0))
            .collect();
        let r =
            ui.colored_label(AMBER, egui::RichText::new(format!("Dead zones: {}", zones.len())).small()).on_hover_text(details.join("\n"));
        st.marks.push((mark.to_string(), r.rect));
    }
}

/// Interactive visual trapezoid Curve Studio inside `Tab::Materials` (`WDEF-021` surface materials).
fn curve_studio_tab(ui: &mut egui::Ui, st: &mut PanelState, d: &PanelData, ev: &mut Vec<Event>) {
    curve_studio_materials(ui, st, d, ev);

    if !d.materials.curve_status.is_empty() {
        ui.add_space(3.0);
        let r = ui.label(egui::RichText::new(&d.materials.curve_status).small());
        st.marks.push(("curves:status".to_string(), r.rect));
    }
}

fn curve_studio_materials(ui: &mut egui::Ui, st: &mut PanelState, d: &PanelData, ev: &mut Vec<Event>) {
    use planet_editor::curve_studio::{material_axis_spec, MaterialCurveStudio, MaterialListKind, MATERIAL_AXIS_COUNT};
    use planet_editor::material_studio::{
        drag_response_corner, slope_cos_to_deg, sweep_1d_slope_deg, trapezoid_cos_to_deg, trapezoid_deg_to_cos, trapezoid_handle_coords,
        SLOPE_COS_CHANNEL,
    };

    let m = d.materials;
    let Some(table) = &m.material_table else {
        ui.weak("No surface-material table loaded.");
        return;
    };

    st.curve_mat_axis = st.curve_mat_axis.min(MATERIAL_AXIS_COUNT - 1);
    st.curve_mat_y_axis = st.curve_mat_y_axis.min(MATERIAL_AXIS_COUNT - 1);
    let axis = st.curve_mat_axis;
    let spec = material_axis_spec(axis).expect("valid material axis");
    let slope_deg_mode = axis == SLOPE_COS_CHANNEL && st.curve_slope_in_deg;
    let axis_display_label = if slope_deg_mode { "Slope (deg)".to_string() } else { curve_axis_title(spec) };

    // Sweep axis selector, slope degree toggle & cursor driver toggle.
    ui.horizontal_wrapped(|ui| {
        ui.small("Axis");
        let combo = egui::ComboBox::from_id_salt("curves-mat-axis").selected_text(axis_display_label).show_ui(ui, |ui| {
            for ch in 0..MATERIAL_AXIS_COUNT {
                if let Some(s) = material_axis_spec(ch) {
                    let lbl =
                        if ch == SLOPE_COS_CHANNEL && st.curve_slope_in_deg { "Slope (deg)".to_string() } else { curve_axis_title(s) };
                    let r = ui.selectable_value(&mut st.curve_mat_axis, ch, lbl);
                    st.marks.push((format!("curves:mat:axis:{}", s.key), r.rect));
                }
            }
        });
        st.marks.push(("curves:mat:axis".to_string(), combo.response.rect));
        if st.curve_mat_axis == SLOPE_COS_CHANNEL {
            let deg_r = ui.checkbox(&mut st.curve_slope_in_deg, "Degrees (0–90°)");
            st.marks.push(("curves:mat:slope_deg".to_string(), deg_r.rect));
        }
    });
    if m.probe.is_some() {
        let chk = ui.checkbox(&mut st.curve_use_probe_drivers, "Use cursor drivers");
        st.marks.push(("curves:mat:use_probe".to_string(), chk.rect));
    }

    let axis = st.curve_mat_axis.min(MATERIAL_AXIS_COUNT - 1);
    let spec = material_axis_spec(axis).expect("valid material axis");
    let slope_deg_mode = axis == SLOPE_COS_CHANNEL && st.curve_slope_in_deg;
    let range = spec.default_range;
    let plot_range = if slope_deg_mode { [0.0, 90.0] } else { range };
    let (base_drivers, surface_type) = probe_material_drivers(m.probe.as_ref(), st.curve_use_probe_drivers);

    let entries = match st.curve_mat_list {
        MaterialListKind::Substrate => &table.substrates,
        MaterialListKind::Overlay => &table.overlays,
    };
    if !entries.is_empty() {
        st.curve_mat_entry = st.curve_mat_entry.min(entries.len() - 1);
    } else {
        st.curve_mat_entry = 0;
    }
    let selected_entry_idx = st.curve_mat_entry;
    let selected_entry = entries.get(selected_entry_idx);
    let selected_mat_id = selected_entry.map(|e| e.material);
    let selected_resp = selected_entry.and_then(|e| {
        if e.responses.is_empty() {
            return None;
        }
        let r_idx = st.curve_mat_response.min(e.responses.len() - 1);
        let resp = &e.responses[r_idx];
        (resp.channel == axis).then_some((r_idx, *resp))
    });
    let selected_display_corners = selected_resp.map(|(_, resp)| if slope_deg_mode { trapezoid_cos_to_deg(resp.at) } else { resp.at });

    let sweep = st.curve_memo.mat_sweep.get(
        |k| {
            k.table == *table
                && k.axis == axis
                && k.drivers == base_drivers
                && k.surface_type == surface_type
                && k.slope_deg == slope_deg_mode
        },
        |_| {
            let sweep = if slope_deg_mode {
                sweep_1d_slope_deg(table, [0.0, 90.0], 96, &base_drivers, surface_type, 0.5)?
            } else {
                MaterialCurveStudio::new(table.clone()).sweep_1d(axis, range, 96, &base_drivers, surface_type, 0.5)?
            };
            Ok((
                MatSweepKey { table: table.clone(), axis, drivers: base_drivers, surface_type, slope_deg: slope_deg_mode },
                Arc::new(sweep),
            ))
        },
    );
    match sweep {
        Ok(sweep) => {
            let (rect, plot, plot_resp) = draw_curve_plot_frame_interactive(ui, st, "curves:mat:plot", plot_range, &sweep.dead_zones);
            let painter = ui.painter();
            for s in &sweep.series {
                let is_sel = selected_mat_id == Some(s.id);
                let active = is_sel || s.is_fallback || s.weights.iter().any(|&w| w > 0.001);
                if !active {
                    continue;
                }
                let mut col = material_swatch_color(&m.rows, s.id, m.fallback_albedo);
                let (width, dashed) = if s.is_fallback {
                    col = col.gamma_multiply(0.85);
                    (1.2, true)
                } else if is_sel {
                    (2.5, false)
                } else {
                    (1.5, false)
                };
                draw_curve_polyline(painter, plot, plot_range, &sweep.x_values, &s.weights, egui::Stroke::new(width, col), dashed);
            }
            let cursor_x =
                m.probe.as_ref().and_then(|p| p.drivers.get(axis)).map(
                    |dr| {
                        if slope_deg_mode {
                            slope_cos_to_deg(dr.value)
                        } else {
                            dr.value
                        }
                    },
                );
            draw_curve_overlays(painter, rect, plot, plot_range, cursor_x, None);

            // Interactive draggable trapezoid handles [a, b, c, d] directly on the 1D plot (world-authoring O2).
            if let (Some((r_idx, resp)), Some(disp_corners)) = (selected_resp, selected_display_corners) {
                let span = (plot_range[1] - plot_range[0]).max(1e-9);
                let x_of = |x: f64| plot.left() + (((x - plot_range[0]) / span).clamp(0.0, 1.0) as f32) * plot.width();
                let y_of = |y: f64| plot.bottom() - (y.clamp(0.0, 1.0) as f32) * plot.height();
                let handles = trapezoid_handle_coords(disp_corners, plot_range[0], plot_range[1]);
                let labels = ["a", "b", "c", "d"];

                // Hit-test pointer press origin so fast drags never miss the handle before egui's drag threshold.
                let down_on = plot_resp.is_pointer_button_down_on() || plot_resp.drag_started();
                if st.curve_drag_handle.is_none() && down_on {
                    let origin = ui.input(|i| i.pointer.press_origin()).or_else(|| plot_resp.interact_pointer_pos());
                    if let Some(pos) = origin {
                        let mut best: Option<(usize, f32)> = None;
                        for (idx, &(hx, hy, draggable)) in handles.iter().enumerate() {
                            if !draggable {
                                continue;
                            }
                            let center = egui::pos2(x_of(hx), y_of(hy));
                            let dist = center.distance(pos);
                            if dist <= 16.0 && best.is_none_or(|(_, d)| dist < d) {
                                best = Some((idx, dist));
                            }
                        }
                        st.curve_drag_handle = best.map(|(i, _)| i);
                    }
                }
                if plot_resp.dragged() {
                    if let (Some(h_idx), Some(pos)) = (st.curve_drag_handle, plot_resp.interact_pointer_pos()) {
                        let frac = f64::from(((pos.x - plot.left()) / plot.width().max(1.0)).clamp(0.0, 1.0));
                        let new_disp_x = plot_range[0] + frac * span;
                        let updated_at =
                            drag_response_corner(resp.channel, resp.at, h_idx, new_disp_x, plot_range[0], plot_range[1], slope_deg_mode);
                        if updated_at != resp.at {
                            ev.push(Event::CurveMaterialSetResponse {
                                kind: st.curve_mat_list,
                                entry_idx: selected_entry_idx,
                                response_idx: r_idx,
                                at: updated_at,
                                breakup: resp.breakup,
                            });
                        }
                    }
                }
                if plot_resp.drag_stopped() || (!plot_resp.dragged() && !plot_resp.is_pointer_button_down_on()) {
                    st.curve_drag_handle = None;
                }

                // Draw draggable handle circles and push test marks.
                for (idx, &(hx, hy, draggable)) in handles.iter().enumerate() {
                    if !draggable {
                        continue;
                    }
                    let center = egui::pos2(x_of(hx), y_of(hy));
                    let active = st.curve_drag_handle == Some(idx);
                    let fill = if active { TEAL } else { AMBER };
                    let radius = if active { 6.0 } else { 4.8 };
                    painter.circle(center, radius, fill, egui::Stroke::new(1.2, egui::Color32::WHITE));
                    let label_pos = egui::pos2(center.x, if hy > 0.5 { center.y + 7.5 } else { center.y - 7.5 });
                    let align = if hy > 0.5 { egui::Align2::CENTER_TOP } else { egui::Align2::CENTER_BOTTOM };
                    painter.text(label_pos, align, labels[idx], egui::FontId::monospace(8.5), fill);
                    st.marks.push((format!("curves:mat:handle:{idx}"), egui::Rect::from_center_size(center, egui::vec2(14.0, 14.0))));
                }
            } else {
                st.curve_drag_handle = None;
            }

            dead_zone_badge(ui, st, "curves:mat:deadzones", &sweep.dead_zones);
            ui.horizontal_wrapped(|ui| {
                for s in &sweep.series {
                    if !s.is_fallback && selected_mat_id != Some(s.id) && !s.weights.iter().any(|&w| w > 0.01) {
                        continue;
                    }
                    let col = material_swatch_color(&m.rows, s.id, m.fallback_albedo);
                    draw_swatch(ui, col, 8.0);
                    let suffix = if s.is_fallback { " [fb]" } else { "" };
                    ui.small(format!("{}{suffix}", s.name));
                }
            });
        }
        Err(why) => {
            ui.colored_label(AMBER, why);
        }
    }

    ui.separator();

    // Entry list switcher, entry selector, and response controls.
    ui.horizontal_wrapped(|ui| {
        let sub_r = ui.selectable_label(st.curve_mat_list == MaterialListKind::Substrate, "Substrates");
        st.marks.push(("curves:mat:list:substrate".to_string(), sub_r.rect));
        if sub_r.clicked() && st.curve_mat_list != MaterialListKind::Substrate {
            st.curve_mat_list = MaterialListKind::Substrate;
            st.curve_mat_entry = 0;
            st.curve_mat_response = 0;
        }
        let ov_r = ui.selectable_label(st.curve_mat_list == MaterialListKind::Overlay, "Overlays");
        st.marks.push(("curves:mat:list:overlay".to_string(), ov_r.rect));
        if ov_r.clicked() && st.curve_mat_list != MaterialListKind::Overlay {
            st.curve_mat_list = MaterialListKind::Overlay;
            st.curve_mat_entry = 0;
            st.curve_mat_response = 0;
        }
    });

    let entries = match st.curve_mat_list {
        MaterialListKind::Substrate => &table.substrates,
        MaterialListKind::Overlay => &table.overlays,
    };
    if entries.is_empty() {
        ui.weak("No entries in this list.");
    } else {
        st.curve_mat_entry = st.curve_mat_entry.min(entries.len() - 1);
        let entry_idx = st.curve_mat_entry;
        let entry = &entries[entry_idx];
        let entry_label = format!("#{} {}", entry.material, table.name(entry.material).unwrap_or("?"));
        ui.horizontal_wrapped(|ui| {
            ui.small("Entry");
            let combo = egui::ComboBox::from_id_salt("curves-mat-entry").selected_text(entry_label).show_ui(ui, |ui| {
                for (idx, e) in entries.iter().enumerate() {
                    let lbl = format!("#{} {}", e.material, table.name(e.material).unwrap_or("?"));
                    let r = ui.selectable_label(idx == st.curve_mat_entry, lbl);
                    st.marks.push((format!("curves:mat:entry:{idx}"), r.rect));
                    if r.clicked() {
                        st.curve_mat_entry = idx;
                        st.curve_mat_response = 0;
                    }
                }
            });
            st.marks.push(("curves:mat:entry".to_string(), combo.response.rect));
        });

        let entry_idx = st.curve_mat_entry.min(entries.len() - 1);
        let entry = &entries[entry_idx];
        if !entry.responses.is_empty() {
            st.curve_mat_response = st.curve_mat_response.min(entry.responses.len() - 1);
        } else {
            st.curve_mat_response = 0;
        }

        ui.horizontal_wrapped(|ui| {
            for (r_idx, resp) in entry.responses.iter().enumerate() {
                let ch_name = material_axis_spec(resp.channel).map_or("?", |s| s.key);
                let r = ui.selectable_label(st.curve_mat_response == r_idx, format!("{r_idx}:{ch_name}"));
                st.marks.push((format!("curves:mat:resp:{r_idx}"), r.rect));
                if r.clicked() {
                    st.curve_mat_response = r_idx;
                    st.curve_mat_axis = resp.channel;
                }
            }
            let add_r = ui.small_button("+ Add response").on_hover_text(format!("Add response on {}", spec.key));
            st.marks.push(("curves:mat:add".to_string(), add_r.rect));
            if add_r.clicked() {
                ev.push(Event::CurveMaterialAddResponse { kind: st.curve_mat_list, entry_idx, channel: axis });
            }
            let rem_r = ui.add_enabled(!entry.responses.is_empty(), egui::Button::new("Remove").small());
            st.marks.push(("curves:mat:remove".to_string(), rem_r.rect));
            if rem_r.clicked() && !entry.responses.is_empty() {
                ev.push(Event::CurveMaterialRemoveResponse { kind: st.curve_mat_list, entry_idx, response_idx: st.curve_mat_response });
            }
        });

        if let Some(resp) = entry.responses.get(st.curve_mat_response) {
            let r_spec = material_axis_spec(resp.channel).unwrap_or(spec);
            let resp_in_deg = resp.channel == SLOPE_COS_CHANNEL && st.curve_slope_in_deg;
            let edit_range = if resp_in_deg { [0.0, 90.0] } else { r_spec.default_range };
            let r_span = (edit_range[1] - edit_range[0]).max(1e-3);
            let drag_speed = if resp_in_deg { 0.25 } else { (r_span / 200.0).max(0.001) };

            let mut at = if resp_in_deg { trapezoid_cos_to_deg(resp.at) } else { resp.at };
            let mut breakup = resp.breakup;
            let mut open_low = at[0] == f64::NEG_INFINITY && at[1] == f64::NEG_INFINITY;
            let mut open_high = at[2] == f64::INFINITY && at[3] == f64::INFINITY;
            let mut changed = false;

            ui.horizontal_wrapped(|ui| {
                let low_lbl = if resp_in_deg { "Open low (0° flat)" } else { "Open low (-∞)" };
                let low_r = ui.checkbox(&mut open_low, low_lbl);
                st.marks.push(("curves:mat:open_low".to_string(), low_r.rect));
                if low_r.changed() {
                    if open_low {
                        at[0] = f64::NEG_INFINITY;
                        at[1] = f64::NEG_INFINITY;
                    } else {
                        let [lo, hi] = edit_range;
                        let cap = if at[2].is_finite() { at[2] } else { hi };
                        let b = cap.min(lo + 0.30 * r_span);
                        let a = (b - 0.15 * r_span).min(b);
                        at[0] = a;
                        at[1] = b;
                    }
                    changed = true;
                }
                let high_lbl = if resp_in_deg { "Open high (90° steep)" } else { "Open high (+∞)" };
                let high_r = ui.checkbox(&mut open_high, high_lbl);
                st.marks.push(("curves:mat:open_high".to_string(), high_r.rect));
                if high_r.changed() {
                    if open_high {
                        at[2] = f64::INFINITY;
                        at[3] = f64::INFINITY;
                    } else {
                        let lo = edit_range[0];
                        let floor = if at[1].is_finite() { at[1] } else { lo };
                        let c = floor.max(lo + 0.70 * r_span);
                        let d_val = (c + 0.15 * r_span).max(c).min(edit_range[1]);
                        at[2] = c;
                        at[3] = d_val;
                    }
                    changed = true;
                }
            });

            let add_corner_drag = |ui: &mut egui::Ui, val: &mut f64| {
                if resp_in_deg {
                    ui.add(egui::DragValue::new(val).speed(drag_speed).range(0.0..=90.0).max_decimals(1).suffix("°"))
                } else {
                    ui.add(egui::DragValue::new(val).speed(drag_speed).max_decimals(3))
                }
            };

            egui::Grid::new("curves-mat-corners").num_columns(4).spacing([6.0, 2.0]).show(ui, |ui| {
                ui.small("a");
                if open_low {
                    ui.monospace(if resp_in_deg { "0°" } else { "-∞" });
                } else {
                    let r = add_corner_drag(ui, &mut at[0]);
                    st.marks.push(("curves:mat:corner:a".to_string(), r.rect));
                    if r.changed() {
                        if at[1].is_finite() && at[0] > at[1] {
                            at[1] = at[0];
                        }
                        if at[2].is_finite() && at[1] > at[2] {
                            at[2] = at[1];
                        }
                        if at[3].is_finite() && at[2] > at[3] {
                            at[3] = at[2];
                        }
                        changed = true;
                    }
                }
                ui.small("b");
                if open_low {
                    ui.monospace(if resp_in_deg { "0°" } else { "-∞" });
                } else {
                    let r = add_corner_drag(ui, &mut at[1]);
                    st.marks.push(("curves:mat:corner:b".to_string(), r.rect));
                    if r.changed() {
                        if at[0].is_finite() && at[1] < at[0] {
                            at[0] = at[1];
                        }
                        if at[2].is_finite() && at[1] > at[2] {
                            at[2] = at[1];
                        }
                        if at[3].is_finite() && at[2] > at[3] {
                            at[3] = at[2];
                        }
                        changed = true;
                    }
                }
                ui.end_row();

                ui.small("c");
                if open_high {
                    ui.monospace(if resp_in_deg { "90°" } else { "+∞" });
                } else {
                    let r = add_corner_drag(ui, &mut at[2]);
                    st.marks.push(("curves:mat:corner:c".to_string(), r.rect));
                    if r.changed() {
                        if at[1].is_finite() && at[2] < at[1] {
                            at[1] = at[2];
                        }
                        if at[0].is_finite() && at[1] < at[0] {
                            at[0] = at[1];
                        }
                        if at[3].is_finite() && at[2] > at[3] {
                            at[3] = at[2];
                        }
                        changed = true;
                    }
                }
                ui.small("d");
                if open_high {
                    ui.monospace(if resp_in_deg { "90°" } else { "+∞" });
                } else {
                    let r = add_corner_drag(ui, &mut at[3]);
                    st.marks.push(("curves:mat:corner:d".to_string(), r.rect));
                    if r.changed() {
                        if at[2].is_finite() && at[3] < at[2] {
                            at[2] = at[3];
                        }
                        if at[1].is_finite() && at[2] < at[1] {
                            at[1] = at[2];
                        }
                        if at[0].is_finite() && at[1] < at[0] {
                            at[0] = at[1];
                        }
                        changed = true;
                    }
                }
                ui.end_row();

                ui.small("breakup");
                let r = ui.add(egui::DragValue::new(&mut breakup).speed(0.005).max_decimals(3));
                st.marks.push(("curves:mat:breakup".to_string(), r.rect));
                changed |= r.changed();
                ui.label("");
                ui.label("");
                ui.end_row();
            });

            if changed {
                let raw_at = if resp_in_deg { trapezoid_deg_to_cos(at) } else { at };
                ev.push(Event::CurveMaterialSetResponse {
                    kind: st.curve_mat_list,
                    entry_idx,
                    response_idx: st.curve_mat_response,
                    at: raw_at,
                    breakup,
                });
            }
        }
    }

    ui.separator();

    // Collapsible 2D synthetic blend swatch (< 1 ms CPU).
    let sw_toggle = ui.checkbox(&mut st.curve_show_swatch, "2D Blend Swatch");
    st.marks.push(("curves:mat:swatch_toggle".to_string(), sw_toggle.rect));
    if st.curve_show_swatch {
        let y_axis = st.curve_mat_y_axis.min(MATERIAL_AXIS_COUNT - 1);
        let y_spec = material_axis_spec(y_axis).expect("valid material y axis");
        ui.horizontal_wrapped(|ui| {
            ui.small("Y axis");
            let combo = egui::ComboBox::from_id_salt("curves-mat-y-axis").selected_text(curve_axis_title(y_spec)).show_ui(ui, |ui| {
                for ch in 0..MATERIAL_AXIS_COUNT {
                    if let Some(s) = material_axis_spec(ch) {
                        ui.selectable_value(&mut st.curve_mat_y_axis, ch, curve_axis_title(s));
                    }
                }
            });
            st.marks.push(("curves:mat:swatch_y".to_string(), combo.response.rect));
        });
        let y_axis = st.curve_mat_y_axis.min(MATERIAL_AXIS_COUNT - 1);
        let y_spec = material_axis_spec(y_axis).expect("valid material y axis");
        let palette: Vec<(u16, [f32; 3])> =
            m.rows.iter().map(|r| (r.id, [r.albedo[0] as f32, r.albedo[1] as f32, r.albedo[2] as f32])).collect();
        let ctx = ui.ctx().clone();
        let swatch = st.curve_memo.mat_swatch.get(
            |k| {
                k.sweep.table == *table
                    && k.sweep.axis == axis
                    && k.y_axis == y_axis
                    && k.sweep.drivers == base_drivers
                    && k.sweep.surface_type == surface_type
                    && k.palette == palette
                    && k.fallback == m.fallback_albedo
            },
            |prev| {
                let swatch = MaterialCurveStudio::new(table.clone()).swatch_2d(
                    axis,
                    range,
                    y_axis,
                    y_spec.default_range,
                    36,
                    24,
                    &base_drivers,
                    surface_type,
                    &palette,
                    m.fallback_albedo,
                )?;
                let key = MatSwatchKey {
                    sweep: MatSweepKey { table: table.clone(), axis, drivers: base_drivers, surface_type, slope_deg: false },
                    y_axis,
                    palette: palette.clone(),
                    fallback: m.fallback_albedo,
                };
                Ok((key, SwatchImage::new(&ctx, "curves:mat:swatch", prev, swatch, linear_rgb_bytes)))
            },
        );
        match swatch {
            Ok(swatch) => {
                let cursor_xy = m.probe.as_ref().and_then(|p| {
                    let cx = p.drivers.get(axis)?.value;
                    let cy = p.drivers.get(y_axis)?.value;
                    Some((cx, cy))
                });
                draw_swatch_2d(ui, st, "curves:mat:swatch", &swatch, spec, y_spec, cursor_xy, |id| {
                    table.name(id).map(str::to_string).unwrap_or_else(|| format!("#{id}"))
                });
            }
            Err(why) => {
                ui.colored_label(AMBER, why);
            }
        }
    }

    ui.separator();

    // Export / Save footer.
    ui.label(egui::RichText::new(m.world_path.as_deref().unwrap_or("no --world file (use Copy TOML)")).small().weak());
    ui.horizontal_wrapped(|ui| {
        let reset_r = ui.add_enabled(m.material_curves_dirty, egui::Button::new("Reset"));
        st.marks.push(("curves:mat:reset".to_string(), reset_r.rect));
        if reset_r.clicked() {
            ev.push(Event::CurveMaterialReset);
        }
        let copy_r = ui.button("Copy TOML");
        st.marks.push(("curves:mat:copy".to_string(), copy_r.rect));
        if copy_r.clicked() {
            ui.ctx().copy_text(MaterialCurveStudio::new(table.clone()).to_toml_section(planet_world_def::BodyId::PLANET));
        }
        let save_r = ui.add_enabled(m.world_path.is_some(), egui::Button::new("Save to world.toml"));
        st.marks.push(("curves:mat:save".to_string(), save_r.rect));
        if save_r.clicked() {
            ev.push(Event::CurveMaterialSaveWorld);
        }
    });
}

/// Dedicated `Tab::Relief` (`WDEF-023`, `GEN-232`, `GEN-238`, `GEN-239`, world-authoring O3):
/// full `[relief.0]` recipe authoring with live incremental visible-tile reload (no reopen).
fn relief_tab(ui: &mut egui::Ui, st: &mut PanelState, d: &PanelData, ev: &mut Vec<Event>) {
    ui.horizontal_wrapped(|ui| {
        let heading = if d.materials.relief_curves_dirty { "Local Relief *" } else { "Local Relief" };
        ui.strong(heading);
        invalidation_badge(ui, st, "badge:tile_reload:relief", InvalidationBadge::TileReload);
    });
    ui.separator();
    curve_studio_relief(ui, st, d, ev);
    if !d.materials.curve_status.is_empty() {
        ui.add_space(3.0);
        let r = ui.label(egui::RichText::new(&d.materials.curve_status).small());
        st.marks.push(("relief:status".to_string(), r.rect));
    }
}

fn relief_trapezoid_grid(ui: &mut egui::Ui, id: &str, at: &mut [f64; 4], step: f64) -> bool {
    let mut changed = false;
    egui::Grid::new(id).num_columns(4).spacing([4.0, 2.0]).show(ui, |ui| {
        for (c_idx, lbl) in ["a", "b", "c", "d"].into_iter().enumerate() {
            ui.small(lbl);
            let r = ui.add(egui::DragValue::new(&mut at[c_idx]).speed(step).max_decimals(3));
            if r.changed() {
                for prev in (0..c_idx).rev() {
                    if at[prev] > at[prev + 1] {
                        at[prev] = at[prev + 1];
                    }
                }
                for next in (c_idx + 1)..4 {
                    if at[next] < at[next - 1] {
                        at[next] = at[next - 1];
                    }
                }
                changed = true;
            }
            if c_idx == 1 || c_idx == 3 {
                ui.end_row();
            }
        }
    });
    changed
}

fn curve_studio_relief(ui: &mut egui::Ui, st: &mut PanelState, d: &PanelData, ev: &mut Vec<Event>) {
    use planet_editor::curve_studio::{
        default_noise_terms, default_stamp_terms, relief_axis_index, relief_axis_spec, ReliefCurveStudio, RELIEF_AXIS_COUNT,
    };
    use planet_world_def::relief::{Basis, Method};

    let m = d.materials;
    let Some(table) = &m.relief_table else {
        ui.weak("This world defines no [relief.0] recipe table yet.");
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            let earth_r = ui.button("Load Earth defaults");
            st.marks.push(("relief:load_earth".to_string(), earth_r.rect));
            if earth_r.clicked() {
                ev.push(Event::CurveReliefLoadEarth);
            }
            let load_r = ui.button("Load sample relief table");
            st.marks.push(("curves:relief:load_sample".to_string(), load_r.rect));
            if load_r.clicked() {
                ev.push(Event::CurveReliefLoadSample);
            }
        });
        return;
    };

    if m.relief_is_sample {
        ui.colored_label(TEAL, egui::RichText::new("Sample [relief.0] table active live (Save writes to world.toml)").small());
    }

    // Pinned action bar at top of Tab::Relief so Save / Copy TOML / Reset are always reachable without scrolling.
    ui.horizontal_wrapped(|ui| {
        let reset_r = ui.add_enabled(m.relief_curves_dirty, egui::Button::new("Reset"));
        st.marks.push(("curves:relief:reset".to_string(), reset_r.rect));
        if reset_r.clicked() {
            ev.push(Event::CurveReliefReset);
        }
        let copy_r = ui.button("Copy TOML");
        st.marks.push(("curves:relief:copy".to_string(), copy_r.rect));
        if copy_r.clicked() {
            ui.ctx().copy_text(ReliefCurveStudio::new(table.clone()).to_toml_section(planet_world_def::BodyId::PLANET));
        }
        let save_r = ui.add_enabled(m.world_path.is_some(), egui::Button::new("Save to world.toml"));
        st.marks.push(("curves:relief:save".to_string(), save_r.rect));
        if save_r.clicked() {
            ev.push(Event::CurveReliefSaveWorld);
        }
    });
    ui.label(egui::RichText::new("Edits reload visible tiles live; Save persists [relief.0] to world.toml.").small().weak());
    ui.separator();

    // Blend power selector (1..=4).
    ui.horizontal_wrapped(|ui| {
        ui.small("Blend power");
        let mut power = table.blend_power;
        let combo = egui::ComboBox::from_id_salt("curves-relief-power").selected_text(format!("{power}")).show_ui(ui, |ui| {
            for p in 1..=4u32 {
                let r = ui.selectable_value(&mut power, p, format!("{p}"));
                st.marks.push((format!("curves:relief:power:{p}"), r.rect));
            }
        });
        st.marks.push(("curves:relief:power".to_string(), combo.response.rect));
        if power != table.blend_power {
            ev.push(Event::CurveReliefSetBlendPower(power));
        }
    });

    st.curve_relief_axis = st.curve_relief_axis.min(RELIEF_AXIS_COUNT - 1);
    st.curve_relief_y_axis = st.curve_relief_y_axis.min(RELIEF_AXIS_COUNT - 1);
    let axis = st.curve_relief_axis;
    let spec = relief_axis_spec(axis).expect("valid relief axis");

    ui.horizontal_wrapped(|ui| {
        ui.small("Axis");
        let combo = egui::ComboBox::from_id_salt("curves-relief-axis").selected_text(curve_axis_title(spec)).show_ui(ui, |ui| {
            for idx in 0..RELIEF_AXIS_COUNT {
                if let Some(s) = relief_axis_spec(idx) {
                    let r = ui.selectable_value(&mut st.curve_relief_axis, idx, curve_axis_title(s));
                    st.marks.push((format!("curves:relief:axis:{}", s.key), r.rect));
                }
            }
        });
        st.marks.push(("curves:relief:axis".to_string(), combo.response.rect));
    });
    if m.probe.is_some() {
        let chk = ui.checkbox(&mut st.curve_use_probe_drivers, "Use cursor drivers");
        st.marks.push(("curves:relief:use_probe".to_string(), chk.rect));
    }

    let axis = st.curve_relief_axis.min(RELIEF_AXIS_COUNT - 1);
    let spec = relief_axis_spec(axis).expect("valid relief axis");
    let range = spec.default_range;
    let base_drivers = probe_relief_drivers(m.probe.as_ref(), st.curve_use_probe_drivers);

    if !table.recipes.is_empty() {
        st.curve_relief_recipe = st.curve_relief_recipe.min(table.recipes.len() - 1);
    } else {
        st.curve_relief_recipe = 0;
    }
    let recipe_idx = st.curve_relief_recipe;
    let selected_corners = table.recipes.get(recipe_idx).and_then(|r| r.when.iter().find(|(d, _)| *d == spec.key).map(|(_, at)| *at));

    let sweep = st.curve_memo.relief_sweep.get(
        |k| k.table == *table && k.axis == axis && k.drivers == base_drivers,
        |_| {
            let sweep = ReliefCurveStudio::new(table.clone()).sweep_1d(axis, range, 96, &base_drivers, 0.5)?;
            Ok((ReliefSweepKey { table: table.clone(), axis, drivers: base_drivers }, Arc::new(sweep)))
        },
    );
    match sweep {
        Ok(sweep) => {
            let (rect, plot) = draw_curve_plot_frame(ui, st, "curves:relief:plot", range, &sweep.dead_zones);
            let painter = ui.painter();
            for (idx, s) in sweep.series.iter().enumerate() {
                let mut col = relief_recipe_color(idx);
                let (width, dashed) = if s.is_fallback {
                    col = col.gamma_multiply(0.85);
                    (1.3, true)
                } else if idx == recipe_idx {
                    (2.5, false)
                } else {
                    (1.5, false)
                };
                draw_curve_polyline(painter, plot, range, &sweep.x_values, &s.weights, egui::Stroke::new(width, col), dashed);
            }
            let cursor_x = m.probe.as_ref().and_then(|p| probe_relief_channel(p, axis));
            draw_curve_overlays(painter, rect, plot, range, cursor_x, selected_corners);

            ui.horizontal_wrapped(|ui| {
                dead_zone_badge(ui, st, "curves:relief:deadzones", &sweep.dead_zones);
                if let Some(sel) = sweep.series.get(recipe_idx) {
                    let peak_amp = sel.effective_amplitudes_m.iter().copied().fold(0.0_f64, f64::max);
                    ui.weak(format!("· peak eff. amp {:.1} m", peak_amp));
                }
            });
            ui.horizontal_wrapped(|ui| {
                for (idx, s) in sweep.series.iter().enumerate() {
                    draw_swatch(ui, relief_recipe_color(idx), 8.0);
                    let suffix = if s.is_fallback { " [fb]" } else { "" };
                    ui.small(format!("{}{suffix}", s.name));
                }
            });
        }
        Err(why) => {
            ui.colored_label(AMBER, why);
        }
    }

    ui.separator();

    // Recipe selector & editable parameters.
    if let Some(recipe) = table.recipes.get(recipe_idx) {
        let recipe_label = if recipe.fallback { format!("{} [fallback]", recipe.name) } else { recipe.name.clone() };
        ui.horizontal_wrapped(|ui| {
            ui.small("Recipe");
            let combo = egui::ComboBox::from_id_salt("curves-relief-recipe").selected_text(recipe_label).show_ui(ui, |ui| {
                for (idx, r) in table.recipes.iter().enumerate() {
                    let lbl = if r.fallback { format!("{} [fallback]", r.name) } else { r.name.clone() };
                    let resp = ui.selectable_value(&mut st.curve_relief_recipe, idx, lbl);
                    st.marks.push((format!("curves:relief:recipe:{idx}"), resp.rect));
                }
            });
            st.marks.push(("curves:relief:recipe".to_string(), combo.response.rect));
        });

        let recipe_idx = st.curve_relief_recipe.min(table.recipes.len() - 1);
        let recipe = &table.recipes[recipe_idx];

        let mut slope_floor = recipe.slope_floor;
        let mut amplitude_m = recipe.amplitude_m;
        let mut slope_max_deg = recipe.slope_max_deg;
        let mut params_changed = false;

        egui::Grid::new("curves-relief-params").num_columns(2).spacing([6.0, 2.0]).show(ui, |ui| {
            ui.small("slope_floor");
            let r = ui.add(egui::DragValue::new(&mut slope_floor).speed(0.01).range(0.0..=1.0).max_decimals(3));
            st.marks.push(("curves:relief:slope_floor".to_string(), r.rect));
            params_changed |= r.changed();
            ui.end_row();

            ui.small("amplitude_m");
            let r = ui.add(egui::DragValue::new(&mut amplitude_m).speed(0.5).range(0.01..=5000.0).max_decimals(2));
            st.marks.push(("curves:relief:amplitude_m".to_string(), r.rect));
            params_changed |= r.changed();
            ui.end_row();

            ui.small("slope_max_deg");
            let r = ui.add(egui::DragValue::new(&mut slope_max_deg).speed(0.5).range(1.0..=90.0).max_decimals(1));
            st.marks.push(("curves:relief:slope_max_deg".to_string(), r.rect));
            params_changed |= r.changed();
            ui.end_row();
        });
        if params_changed {
            ev.push(Event::CurveReliefSetParams { recipe_idx, slope_floor, amplitude_m, slope_max_deg });
        }

        // Method switcher & full WDEF-023 NoiseTerms / StampTerms controls.
        ui.add_space(3.0);
        let is_noise = matches!(recipe.method, Method::Noise(_));
        ui.horizontal_wrapped(|ui| {
            ui.small("Method");
            let noise_r = ui.selectable_label(is_noise, "Noise");
            st.marks.push(("relief:method:noise".to_string(), noise_r.rect));
            if noise_r.clicked() && !is_noise {
                ev.push(Event::CurveReliefSetMethod { recipe_idx, method: Method::Noise(default_noise_terms()) });
            }
            let stamps_r = ui.selectable_label(!is_noise, "Stamps");
            st.marks.push(("relief:method:stamps".to_string(), stamps_r.rect));
            if stamps_r.clicked() && is_noise {
                ev.push(Event::CurveReliefSetMethod { recipe_idx, method: Method::Stamps(default_stamp_terms()) });
            }
        });

        match &recipe.method {
            Method::Noise(orig) => {
                let mut t = orig.clone();
                let mut changed = false;
                egui::Grid::new(("relief-noise-terms", recipe_idx)).num_columns(2).spacing([6.0, 2.0]).show(ui, |ui| {
                    ui.small("basis");
                    let combo =
                        egui::ComboBox::from_id_salt(("relief-noise-basis", recipe_idx)).selected_text(t.basis.name()).show_ui(ui, |ui| {
                            for b in [Basis::Perlin, Basis::Billow, Basis::Ridged] {
                                let r = ui.selectable_value(&mut t.basis, b, b.name());
                                st.marks.push((format!("relief:noise:basis:{}", b.name()), r.rect));
                                changed |= r.clicked();
                            }
                        });
                    st.marks.push(("relief:noise:basis".to_string(), combo.response.rect));
                    ui.end_row();

                    ui.small("wavelength_m");
                    let r = ui.add(egui::DragValue::new(&mut t.wavelength_m).speed(1.0).range(0.5..=10_000.0).max_decimals(2));
                    st.marks.push(("relief:noise:wavelength_m".to_string(), r.rect));
                    if r.changed() {
                        if t.min_wavelength_m > t.wavelength_m {
                            t.min_wavelength_m = t.wavelength_m;
                        }
                        changed = true;
                    }
                    ui.end_row();

                    ui.small("min_wavelength_m");
                    let max_min = t.wavelength_m.max(0.1);
                    let r = ui.add(egui::DragValue::new(&mut t.min_wavelength_m).speed(0.1).range(0.1..=max_min).max_decimals(2));
                    st.marks.push(("relief:noise:min_wavelength_m".to_string(), r.rect));
                    changed |= r.changed();
                    ui.end_row();

                    ui.small("lacunarity");
                    let r = ui.add(egui::DragValue::new(&mut t.lacunarity).speed(0.02).range(1.05..=4.0).max_decimals(3));
                    st.marks.push(("relief:noise:lacunarity".to_string(), r.rect));
                    changed |= r.changed();
                    ui.end_row();

                    ui.small("gain");
                    let r = ui.add(egui::DragValue::new(&mut t.gain).speed(0.01).range(0.01..=1.0).max_decimals(3));
                    st.marks.push(("relief:noise:gain".to_string(), r.rect));
                    changed |= r.changed();
                    ui.end_row();

                    ui.small("damping");
                    let r = ui.add(egui::DragValue::new(&mut t.damping).speed(0.01).range(0.0..=2.0).max_decimals(3));
                    st.marks.push(("relief:noise:damping".to_string(), r.rect));
                    changed |= r.changed();
                    ui.end_row();

                    ui.small("warp_m");
                    let r = ui.add(egui::DragValue::new(&mut t.warp_m).speed(0.5).range(0.0..=2_000.0).max_decimals(2));
                    st.marks.push(("relief:noise:warp_m".to_string(), r.rect));
                    changed |= r.changed();
                    ui.end_row();

                    ui.small("warp_wavelength_m");
                    let r = ui.add(egui::DragValue::new(&mut t.warp_wavelength_m).speed(1.0).range(1.0..=10_000.0).max_decimals(2));
                    st.marks.push(("relief:noise:warp_wavelength_m".to_string(), r.rect));
                    changed |= r.changed();
                    ui.end_row();

                    ui.small("gully_m");
                    let r = ui.add(egui::DragValue::new(&mut t.gully_m).speed(0.1).range(0.0..=500.0).max_decimals(2));
                    st.marks.push(("relief:noise:gully_m".to_string(), r.rect));
                    changed |= r.changed();
                    ui.end_row();

                    ui.small("gully_wavelength_m");
                    let r = ui.add(egui::DragValue::new(&mut t.gully_wavelength_m).speed(1.0).range(1.0..=5_000.0).max_decimals(2));
                    st.marks.push(("relief:noise:gully_wavelength_m".to_string(), r.rect));
                    changed |= r.changed();
                    ui.end_row();

                    ui.small("gully_octaves");
                    let r = ui.add(egui::DragValue::new(&mut t.gully_octaves).speed(0.1).range(1..=4));
                    st.marks.push(("relief:noise:gully_octaves".to_string(), r.rect));
                    changed |= r.changed();
                    ui.end_row();

                    ui.small("gully_slope_deg");
                    ui.horizontal(|ui| {
                        let r0 = ui.add(egui::DragValue::new(&mut t.gully_slope_deg[0]).speed(0.5).range(0.5..=88.0).max_decimals(1));
                        let r1 = ui.add(egui::DragValue::new(&mut t.gully_slope_deg[1]).speed(0.5).range(1.0..=90.0).max_decimals(1));
                        st.marks.push(("relief:noise:gully_slope_0".to_string(), r0.rect));
                        st.marks.push(("relief:noise:gully_slope_1".to_string(), r1.rect));
                        if r0.changed() || r1.changed() {
                            if t.gully_slope_deg[1] <= t.gully_slope_deg[0] {
                                t.gully_slope_deg[1] = (t.gully_slope_deg[0] + 0.5).min(90.0);
                            }
                            changed = true;
                        }
                    });
                    ui.end_row();
                });
                if changed {
                    ev.push(Event::CurveReliefSetNoiseTerms { recipe_idx, terms: t });
                }
            }
            Method::Stamps(orig) => {
                let mut t = orig.clone();
                let mut changed = false;
                let (synced_orig, stamp_buf) = match &mut st.relief_stamp_text {
                    Some((idx, synced, text)) if *idx == recipe_idx => (synced, text),
                    slot => {
                        *slot = Some((recipe_idx, orig.stamp.clone(), orig.stamp.clone()));
                        let (_, synced, text) = slot.as_mut().unwrap();
                        (synced, text)
                    }
                };
                if *synced_orig != orig.stamp && *stamp_buf == *synced_orig {
                    *synced_orig = orig.stamp.clone();
                    *stamp_buf = orig.stamp.clone();
                }
                egui::Grid::new(("relief-stamp-terms", recipe_idx)).num_columns(2).spacing([6.0, 2.0]).show(ui, |ui| {
                    ui.small("stamp");
                    let r = ui.add(egui::TextEdit::singleline(stamp_buf).desired_width(110.0));
                    st.marks.push(("relief:stamps:stamp".to_string(), r.rect));
                    if !r.has_focus() && *synced_orig != orig.stamp {
                        *synced_orig = orig.stamp.clone();
                        *stamp_buf = orig.stamp.clone();
                    }
                    let enter = r.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if (r.lost_focus() || enter) && stamp_buf.trim() != orig.stamp && !stamp_buf.trim().is_empty() {
                        t.stamp = stamp_buf.trim().to_string();
                        changed = true;
                    }
                    ui.end_row();

                    ui.small("cell_m");
                    let r = ui.add(egui::DragValue::new(&mut t.cell_m).speed(1.0).range(1.0..=10_000.0).max_decimals(2));
                    st.marks.push(("relief:stamps:cell_m".to_string(), r.rect));
                    changed |= r.changed();
                    ui.end_row();

                    ui.small("texel_m");
                    let r = ui.add(egui::DragValue::new(&mut t.texel_m).speed(0.1).range(0.05..=500.0).max_decimals(2));
                    st.marks.push(("relief:stamps:texel_m".to_string(), r.rect));
                    changed |= r.changed();
                    ui.end_row();
                });
                if changed {
                    ev.push(Event::CurveReliefSetStampTerms { recipe_idx, terms: t });
                }
            }
        }

        // Amplitude response trapezoids & GEN-239 breakup gains.
        ui.add_space(3.0);
        egui::CollapsingHeader::new(egui::RichText::new("Amplitude responses & break-up").small().strong())
            .id_salt(("relief-responses", recipe_idx))
            .default_open(false)
            .show(ui, |ui| {
                // response_slope_deg
                let mut has_slope = recipe.response_slope_deg.is_some();
                let slope_chk = ui.checkbox(&mut has_slope, "response_slope_deg");
                st.marks.push(("relief:resp_slope:toggle".to_string(), slope_chk.rect));
                if slope_chk.changed() {
                    ev.push(Event::CurveReliefSetResponseSlope { recipe_idx, at: has_slope.then_some([10.0, 30.0, 90.0, 91.0]) });
                }
                if let Some(mut at) = recipe.response_slope_deg {
                    if relief_trapezoid_grid(ui, "relief-resp-slope-grid", &mut at, 0.5) {
                        ev.push(Event::CurveReliefSetResponseSlope { recipe_idx, at: Some(at) });
                    }
                }

                // response_height_over_sea_m
                let mut has_height = recipe.response_height_over_sea_m.is_some();
                let height_chk = ui.checkbox(&mut has_height, "response_height_over_sea_m");
                st.marks.push(("relief:resp_height:toggle".to_string(), height_chk.rect));
                if height_chk.changed() {
                    ev.push(Event::CurveReliefSetResponseHeight { recipe_idx, at: has_height.then_some([0.0, 500.0, 4000.0, 6000.0]) });
                }
                if let Some(mut at) = recipe.response_height_over_sea_m {
                    if relief_trapezoid_grid(ui, "relief-resp-height-grid", &mut at, 10.0) {
                        ev.push(Event::CurveReliefSetResponseHeight { recipe_idx, at: Some(at) });
                    }
                }

                let mut sb = recipe.response_slope_breakup;
                let mut hb = recipe.response_height_breakup;
                let mut bu_changed = false;
                egui::Grid::new(("relief-resp-breakup", recipe_idx)).num_columns(2).spacing([6.0, 2.0]).show(ui, |ui| {
                    ui.small("resp_slope_breakup");
                    let r = ui.add_enabled(
                        recipe.response_slope_deg.is_some(),
                        egui::DragValue::new(&mut sb).speed(0.1).range(0.0..=90.0).max_decimals(2),
                    );
                    st.marks.push(("relief:resp_slope_breakup".to_string(), r.rect));
                    bu_changed |= r.changed();
                    ui.end_row();
                    ui.small("resp_height_breakup");
                    let r = ui.add_enabled(
                        recipe.response_height_over_sea_m.is_some(),
                        egui::DragValue::new(&mut hb).speed(5.0).range(0.0..=5000.0).max_decimals(1),
                    );
                    st.marks.push(("relief:resp_height_breakup".to_string(), r.rect));
                    bu_changed |= r.changed();
                    ui.end_row();
                });
                if bu_changed {
                    ev.push(Event::CurveReliefSetResponseBreakup { recipe_idx, slope_breakup: sb, height_breakup: hb });
                }
            });

        ui.add_space(3.0);
        if recipe.fallback {
            ui.small("Fallback recipe activates where other recipes sum below 1.0.");
        } else {
            ui.horizontal_wrapped(|ui| {
                ui.label(egui::RichText::new("When trapezoids").small().strong());
                let has_current = recipe.when.iter().any(|(d, _)| *d == spec.key);
                if !has_current {
                    let add_r = ui.small_button(format!("+ Add when ({})", spec.key));
                    st.marks.push(("curves:relief:when_add".to_string(), add_r.rect));
                    if add_r.clicked() {
                        ev.push(Event::CurveReliefSetWhen {
                            recipe_idx,
                            driver: spec.key,
                            at: default_interior_trapezoid(spec.default_range),
                        });
                    }
                }
            });
            for &(driver_name, orig_at) in &recipe.when {
                let d_spec = relief_axis_index(driver_name).and_then(relief_axis_spec).unwrap_or(spec);
                let step = ((d_spec.default_range[1] - d_spec.default_range[0]) / 200.0).max(0.001);
                let mut at = orig_at;
                let mut changed = false;
                let orig_bu = recipe.when_breakup.iter().find(|(d, _)| *d == driver_name).map_or(0.0, |(_, k)| *k);
                let mut bu = orig_bu;
                let mut bu_changed = false;
                ui.push_id((recipe_idx, driver_name), |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.small(driver_name);
                        let rem = ui.small_button("Remove");
                        st.marks.push((format!("curves:relief:when_remove:{driver_name}"), rem.rect));
                        if rem.clicked() {
                            ev.push(Event::CurveReliefRemoveWhen { recipe_idx, driver: driver_name.to_string() });
                        }
                    });
                    changed = relief_trapezoid_grid(ui, "when-corners", &mut at, step);
                    ui.horizontal(|ui| {
                        ui.small("breakup k");
                        let r = ui.add(egui::DragValue::new(&mut bu).speed(step).range(0.0..=5000.0).max_decimals(3));
                        st.marks.push((format!("curves:relief:when_breakup:{driver_name}"), r.rect));
                        bu_changed = r.changed();
                    });
                });
                if changed {
                    ev.push(Event::CurveReliefSetWhen { recipe_idx, driver: driver_name, at });
                }
                if bu_changed {
                    ev.push(Event::CurveReliefSetWhenBreakup { recipe_idx, driver: driver_name, gain: bu });
                }
            }
        }
    }

    ui.separator();

    // Collapsible 2D Relief Blend Swatch.
    let sw_toggle = ui.checkbox(&mut st.curve_show_swatch, "2D Relief Swatch");
    st.marks.push(("curves:relief:swatch_toggle".to_string(), sw_toggle.rect));
    if st.curve_show_swatch {
        let y_axis = st.curve_relief_y_axis.min(RELIEF_AXIS_COUNT - 1);
        let y_spec = relief_axis_spec(y_axis).expect("valid relief y axis");
        ui.horizontal_wrapped(|ui| {
            ui.small("Y axis");
            let combo = egui::ComboBox::from_id_salt("curves-relief-y-axis").selected_text(curve_axis_title(y_spec)).show_ui(ui, |ui| {
                for idx in 0..RELIEF_AXIS_COUNT {
                    if let Some(s) = relief_axis_spec(idx) {
                        ui.selectable_value(&mut st.curve_relief_y_axis, idx, curve_axis_title(s));
                    }
                }
            });
            st.marks.push(("curves:relief:swatch_y".to_string(), combo.response.rect));
        });
        let y_axis = st.curve_relief_y_axis.min(RELIEF_AXIS_COUNT - 1);
        let y_spec = relief_axis_spec(y_axis).expect("valid relief y axis");
        let palette: Vec<[f32; 3]> = (0..table.recipes.len()).map(|i| RELIEF_PALETTE[i % RELIEF_PALETTE.len()]).collect();
        let ctx = ui.ctx().clone();
        let swatch = st.curve_memo.relief_swatch.get(
            |k| k.sweep.table == *table && k.sweep.axis == axis && k.y_axis == y_axis && k.sweep.drivers == base_drivers,
            |prev| {
                let swatch = ReliefCurveStudio::new(table.clone()).swatch_2d(
                    axis,
                    range,
                    y_axis,
                    y_spec.default_range,
                    36,
                    24,
                    &base_drivers,
                    &palette,
                )?;
                let key = ReliefSwatchKey { sweep: ReliefSweepKey { table: table.clone(), axis, drivers: base_drivers }, y_axis };
                Ok((key, SwatchImage::new(&ctx, "curves:relief:swatch", prev, swatch, |c| egui::Color32::from_rgb(c[0], c[1], c[2]))))
            },
        );
        match swatch {
            Ok(swatch) => {
                let cursor_xy = m.probe.as_ref().and_then(|p| {
                    let cx = probe_relief_channel(p, axis)?;
                    let cy = probe_relief_channel(p, y_axis)?;
                    Some((cx, cy))
                });
                draw_swatch_2d(ui, st, "curves:relief:swatch", &swatch, spec, y_spec, cursor_xy, |id| {
                    table.recipes.get(usize::from(id).saturating_sub(1)).map(|r| r.name.clone()).unwrap_or_else(|| format!("recipe #{id}"))
                });
            }
            Err(why) => {
                ui.colored_label(AMBER, why);
            }
        }
    }

    ui.separator();
    ui.label(egui::RichText::new(m.world_path.as_deref().unwrap_or("no --world file (use Copy TOML)")).small().weak());
}

fn rule_bias_step_and_default(channel: usize) -> (f64, f64, [f64; 2]) {
    match channel {
        0 | 6 | 7 | 10 => (0.01, 0.1, [-1.0, 1.0]),
        1 => (10.0, 100.0, [-10_000.0, 10_000.0]),
        2 | 5 | 8 | 9 => (0.1, 0.5, [-100.0, 100.0]),
        3 => (1.0, 5.0, [-100.0, 100.0]),
        4 => (10.0, 100.0, [-3_000.0, 3_000.0]),
        _ => (0.1, 0.1, [-1_000.0, 1_000.0]),
    }
}

/// Interactive `SurfaceTypeRule` bias & scale authoring sub-view inside `Tab::Materials` (`WDEF-021`, `ADR 0138`).
fn region_rules_tab(ui: &mut egui::Ui, st: &mut PanelState, d: &PanelData, ev: &mut Vec<Event>) {
    use planet_editor::curve_studio::{material_axis_spec, MaterialCurveStudio, MATERIAL_AXIS_COUNT};
    use planet_world_def::region::{surface_type_index, SURFACE_TYPES};

    let m = d.materials;
    let Some(table) = &m.material_table else {
        ui.weak("No surface-material table loaded.");
        return;
    };

    st.rule_surface_type = st.rule_surface_type.min(SURFACE_TYPES.len() - 1);
    let probe_surface_type = m.probe.as_ref().and_then(|p| p.surface_type_name.as_deref()).and_then(surface_type_index);
    let selected_region_st = m.selected_region_surface_type.filter(|&idx| idx < SURFACE_TYPES.len());

    // 1. Surface-Type Selector Chips across all 9 WDEF-012 surface types.
    ui.label(egui::RichText::new("Surface type").small().weak());
    ui.horizontal_wrapped(|ui| {
        let text_color = ui.visuals().text_color();
        let weak_color = ui.visuals().weak_text_color();
        for (idx, st_def) in SURFACE_TYPES.iter().enumerate() {
            let entry_count = table.rules.get(&idx).map_or(0, |r| r.bias.len() + r.scale.len());
            let tint = egui::Color32::from_rgb(st_def.tint[0], st_def.tint[1], st_def.tint[2]);
            let mut job = egui::text::LayoutJob::default();
            job.append("● ", 0.0, egui::TextFormat::simple(egui::FontId::proportional(11.0), tint));
            job.append(st_def.name, 0.0, egui::TextFormat::simple(egui::FontId::proportional(12.0), text_color));
            if entry_count > 0 {
                job.append(&format!(" ({entry_count})"), 0.0, egui::TextFormat::simple(egui::FontId::proportional(10.5), weak_color));
            }
            let is_cur = st.rule_surface_type == idx;
            let matches_cursor = probe_surface_type == Some(idx);
            let matches_selected = selected_region_st == Some(idx);
            let mut resp = ui.selectable_label(is_cur, job);
            if matches_selected {
                ui.painter().rect_stroke(resp.rect, 2.0, egui::Stroke::new(1.2, GREEN), egui::StrokeKind::Inside);
                resp = resp.on_hover_text("Matches selected region edit");
            } else if matches_cursor {
                ui.painter().rect_stroke(resp.rect, 2.0, egui::Stroke::new(1.2, TEAL), egui::StrokeKind::Inside);
                resp = resp.on_hover_text("Matches live cursor region");
            }
            st.marks.push((format!("rules:type:{}", st_def.name), resp.rect));
            if resp.clicked() && st.rule_surface_type != idx {
                st.rule_surface_type = idx;
                st.rule_add_channel = 0;
                st.rule_add_material = 0;
            }
        }
    });

    if selected_region_st.is_some_and(|idx| idx != st.rule_surface_type)
        || probe_surface_type.is_some_and(|idx| idx != st.rule_surface_type)
    {
        ui.horizontal_wrapped(|ui| {
            if let Some(sel_idx) = selected_region_st.filter(|&idx| idx != st.rule_surface_type) {
                let btn = ui.small_button(format!("Use selected region ({})", SURFACE_TYPES[sel_idx].name));
                st.marks.push(("rules:use_selected_region".to_string(), btn.rect));
                if btn.clicked() {
                    st.rule_surface_type = sel_idx;
                    st.rule_add_channel = 0;
                    st.rule_add_material = 0;
                }
            }
            if let Some(cur_idx) = probe_surface_type.filter(|&idx| idx != st.rule_surface_type) {
                let btn = ui.small_button(format!("Use cursor region ({})", SURFACE_TYPES[cur_idx].name));
                st.marks.push(("rules:use_cursor_region".to_string(), btn.rect));
                if btn.clicked() {
                    st.rule_surface_type = cur_idx;
                    st.rule_add_channel = 0;
                    st.rule_add_material = 0;
                }
            }
        });
    }

    let surface_type = st.rule_surface_type.min(SURFACE_TYPES.len() - 1);
    let active_st = &SURFACE_TYPES[surface_type];
    ui.add_space(2.0);
    ui.horizontal_wrapped(|ui| {
        draw_swatch(ui, egui::Color32::from_rgb(active_st.tint[0], active_st.tint[1], active_st.tint[2]), 12.0);
        ui.strong(active_st.name);
        if selected_region_st == Some(surface_type) {
            ui.colored_label(GREEN, egui::RichText::new("selected region").small());
        }
        if probe_surface_type == Some(surface_type) {
            ui.colored_label(TEAL, egui::RichText::new("cursor region").small());
        }
    });

    ui.separator();

    let rule = table.rules.get(&surface_type);

    // 2. Driver Biases (bias) Section.
    ui.label(egui::RichText::new("Driver biases").small().strong());
    if let Some(r) = rule.filter(|r| !r.bias.is_empty()) {
        egui::Grid::new("rules-bias-grid").num_columns(3).spacing([6.0, 2.0]).show(ui, |ui| {
            for (&ch, &val) in &r.bias {
                let spec = material_axis_spec(ch);
                let (step, _, [lo, hi]) = rule_bias_step_and_default(ch);
                let key = spec.map_or("?", |s| s.key);
                let label = spec.map_or_else(|| format!("ch {ch}"), curve_axis_title);
                ui.small(label);
                let mut edited = val;
                let drag = ui.add(egui::DragValue::new(&mut edited).speed(step).range(lo..=hi).max_decimals(3));
                st.marks.push((format!("rules:bias:val:{key}"), drag.rect));
                if drag.changed() {
                    ev.push(Event::RuleSetBias { surface_type, channel: ch, bias: edited });
                }
                let rem = ui.small_button("×").on_hover_text(format!("Remove {key} bias"));
                st.marks.push((format!("rules:bias:remove:{key}"), rem.rect));
                if rem.clicked() {
                    ev.push(Event::RuleRemoveBias { surface_type, channel: ch });
                }
                ui.end_row();
            }
        });
    } else {
        ui.weak("No driver biases on this surface type.");
    }

    let avail_channels: Vec<usize> = (0..MATERIAL_AXIS_COUNT).filter(|ch| rule.is_none_or(|r| !r.bias.contains_key(ch))).collect();
    if !avail_channels.is_empty() {
        if !avail_channels.contains(&st.rule_add_channel) {
            st.rule_add_channel = avail_channels[0];
        }
        let sel_ch = st.rule_add_channel;
        let sel_title = material_axis_spec(sel_ch).map_or_else(|| format!("ch {sel_ch}"), curve_axis_title);
        ui.horizontal_wrapped(|ui| {
            let combo = egui::ComboBox::from_id_salt("rules-bias-add-ch").selected_text(sel_title).show_ui(ui, |ui| {
                for &ch in &avail_channels {
                    if let Some(s) = material_axis_spec(ch) {
                        let resp = ui.selectable_value(&mut st.rule_add_channel, ch, curve_axis_title(s));
                        st.marks.push((format!("rules:bias:add_ch:{}", s.key), resp.rect));
                    }
                }
            });
            st.marks.push(("rules:bias:add_combo".to_string(), combo.response.rect));
            let add_r = ui.small_button("+ Add bias");
            st.marks.push(("rules:bias:add".to_string(), add_r.rect));
            if add_r.clicked() {
                let (_, default_bias, _) = rule_bias_step_and_default(st.rule_add_channel);
                ev.push(Event::RuleSetBias { surface_type, channel: st.rule_add_channel, bias: default_bias });
            }
        });
    }

    ui.separator();

    // 3. Material Weight Multipliers (scale) Section.
    ui.label(egui::RichText::new("Material weight multipliers").small().strong());
    if let Some(r) = rule.filter(|r| !r.scale.is_empty()) {
        egui::Grid::new("rules-scale-grid").num_columns(3).spacing([6.0, 2.0]).show(ui, |ui| {
            for (&mat_id, &val) in &r.scale {
                let mat_name = table.name(mat_id).unwrap_or("?");
                let col = material_swatch_color(&m.rows, mat_id, m.fallback_albedo);
                ui.horizontal(|ui| {
                    draw_swatch(ui, col, 10.0);
                    ui.small(format!("#{mat_id} {mat_name}"));
                });
                let mut edited = val;
                let drag = ui.add(egui::DragValue::new(&mut edited).speed(0.05).range(0.0..=5.0).max_decimals(2).prefix("×"));
                st.marks.push((format!("rules:scale:val:{mat_id}"), drag.rect));
                if drag.changed() {
                    ev.push(Event::RuleSetScale { surface_type, material_id: mat_id, scale: edited });
                }
                let rem = ui.small_button("×").on_hover_text(format!("Remove #{mat_id} {mat_name} scale"));
                st.marks.push((format!("rules:scale:remove:{mat_id}"), rem.rect));
                if rem.clicked() {
                    ev.push(Event::RuleRemoveScale { surface_type, material_id: mat_id });
                }
                ui.end_row();
            }
        });
    } else {
        ui.weak("No material scale multipliers on this surface type.");
    }

    let avail_mats: Vec<(u16, &str)> = table
        .materials
        .iter()
        .filter(|(id, _)| *id != table.fallback && rule.is_none_or(|r| !r.scale.contains_key(id)))
        .map(|(id, name)| (*id, name.as_str()))
        .collect();
    if !avail_mats.is_empty() {
        if !avail_mats.iter().any(|(id, _)| *id == st.rule_add_material) {
            st.rule_add_material = avail_mats[0].0;
        }
        let sel_mat = st.rule_add_material;
        let sel_name = table.name(sel_mat).unwrap_or("?");
        ui.horizontal_wrapped(|ui| {
            let combo =
                egui::ComboBox::from_id_salt("rules-scale-add-mat").selected_text(format!("#{sel_mat} {sel_name}")).show_ui(ui, |ui| {
                    for &(id, name) in &avail_mats {
                        let resp = ui.selectable_value(&mut st.rule_add_material, id, format!("#{id} {name}"));
                        st.marks.push((format!("rules:scale:add_mat:{id}"), resp.rect));
                    }
                });
            st.marks.push(("rules:scale:add_combo".to_string(), combo.response.rect));
            let add_r = ui.small_button("+ Add scale");
            st.marks.push(("rules:scale:add".to_string(), add_r.rect));
            if add_r.clicked() {
                ev.push(Event::RuleSetScale { surface_type, material_id: st.rule_add_material, scale: 1.5 });
            }
        });
    }

    ui.separator();

    // 4. Live Before -> After Probe Delta Preview.
    let using_probe = m.probe.is_some() && st.curve_use_probe_drivers;
    ui.horizontal_wrapped(|ui| {
        ui.label(egui::RichText::new("Before → After").small().strong());
        ui.weak(if using_probe { "Drivers: live cursor" } else { "Drivers: Earth neutral" });
    });
    if m.probe.is_some() {
        let chk = ui.checkbox(&mut st.curve_use_probe_drivers, "Use cursor drivers");
        st.marks.push(("rules:use_probe".to_string(), chk.rect));
    }

    let (drivers, _) = probe_material_drivers(m.probe.as_ref(), st.curve_use_probe_drivers);
    let studio = MaterialCurveStudio::new(table.clone());
    match studio.probe_rule_delta(surface_type, &drivers) {
        Ok(delta) => {
            let dom_changed = delta.before_dominant_id != delta.after_dominant_id;
            let dom_resp = ui.horizontal_wrapped(|ui| {
                ui.small("Dominant:");
                ui.small(&delta.before_dominant_name);
                ui.small("→");
                if dom_changed {
                    ui.colored_label(GREEN, egui::RichText::new(&delta.after_dominant_name).small().strong());
                } else {
                    ui.small(&delta.after_dominant_name);
                }
            });
            st.marks.push(("rules:delta:dominant".to_string(), dom_resp.response.rect));

            let mut shown: Vec<&planet_editor::curve_studio::MaterialWeightDelta> =
                delta.rows.iter().filter(|r| r.before > 0.005 || r.after > 0.005 || r.delta.abs() > 0.001).collect();
            if shown.is_empty() {
                if let Some(first) = delta.rows.first() {
                    shown.push(first);
                }
            }
            let grid_r = egui::Grid::new("rules-delta-grid").num_columns(4).spacing([6.0, 2.0]).show(ui, |ui| {
                ui.label(egui::RichText::new("Material").small().weak());
                ui.label(egui::RichText::new("Before").small().weak());
                ui.label(egui::RichText::new("After").small().weak());
                ui.label(egui::RichText::new("Δ").small().weak());
                ui.end_row();
                for row in shown {
                    let col = material_swatch_color(&m.rows, row.id, m.fallback_albedo);
                    ui.horizontal(|ui| {
                        draw_swatch(ui, col, 9.0);
                        ui.small(&row.name);
                    });
                    ui.label(egui::RichText::new(format!("{:.1}%", row.before * 100.0)).monospace().small());
                    ui.label(egui::RichText::new(format!("{:.1}%", row.after * 100.0)).monospace().small());
                    let dp = row.delta * 100.0;
                    if dp > 0.05 {
                        ui.colored_label(GREEN, egui::RichText::new(format!("+{dp:.1}%")).monospace().small());
                    } else if dp < -0.05 {
                        ui.colored_label(ORANGE, egui::RichText::new(format!("{dp:.1}%")).monospace().small());
                    } else {
                        ui.label(egui::RichText::new("0.0%").monospace().small().weak());
                    }
                    ui.end_row();
                }
            });
            st.marks.push(("rules:delta:table".to_string(), grid_r.response.rect));
        }
        Err(why) => {
            ui.colored_label(AMBER, why);
        }
    }

    ui.separator();

    // 5. Action Footer.
    let has_rule = rule.is_some_and(|r| !r.bias.is_empty() || !r.scale.is_empty());
    ui.label(egui::RichText::new(m.world_path.as_deref().unwrap_or("no --world file (use Copy rule TOML)")).small().weak());
    ui.horizontal_wrapped(|ui| {
        let clear_r = ui.add_enabled(has_rule, egui::Button::new("Clear rule"));
        st.marks.push(("rules:clear".to_string(), clear_r.rect));
        if clear_r.clicked() {
            ev.push(Event::RuleClear(surface_type));
        }
        let reset_r = ui.add_enabled(m.material_curves_dirty, egui::Button::new("Reset"));
        st.marks.push(("rules:reset".to_string(), reset_r.rect));
        if reset_r.clicked() {
            ev.push(Event::CurveMaterialReset);
        }
        let copy_r = ui.button("Copy rule TOML");
        st.marks.push(("rules:copy".to_string(), copy_r.rect));
        if copy_r.clicked() {
            if let Ok(snippet) = studio.rule_to_toml(planet_world_def::BodyId::PLANET, surface_type) {
                ui.ctx().copy_text(snippet);
            }
        }
        let save_r = ui.add_enabled(m.world_path.is_some(), egui::Button::new("Save to world.toml"));
        st.marks.push(("rules:save".to_string(), save_r.rect));
        if save_r.clicked() {
            ev.push(Event::CurveMaterialSaveWorld);
        }
    });

    if !m.curve_status.is_empty() {
        ui.add_space(3.0);
        let r = ui.label(egui::RichText::new(&m.curve_status).small());
        st.marks.push(("rules:status".to_string(), r.rect));
    }
}

/// Short chip label for each [`planet_editor::world_explorer::WorldMapLayer`] so all 8 fit in two compact rows.
fn world_layer_chip(layer: planet_editor::world_explorer::WorldMapLayer) -> &'static str {
    use planet_editor::world_explorer::WorldMapLayer;
    match layer {
        WorldMapLayer::Elevation => "Elev",
        WorldMapLayer::Continents => "Cont",
        WorldMapLayer::ReliefClass => "Class",
        WorldMapLayer::Temperature => "Temp",
        WorldMapLayer::Precipitation => "Rain",
        WorldMapLayer::Hardness => "Hard",
        WorldMapLayer::Uplift => "Uplift",
        WorldMapLayer::DominantMaterial => "Mat",
    }
}

fn world_material_name(names: &[(u16, String)], id: u16) -> String {
    names.iter().find(|(k, _)| *k == id).map(|(_, n)| n.clone()).unwrap_or_else(|| format!("#{id}"))
}

fn region_bake_state_color(state: planet_editor::world_inspector::RegionBakeState) -> egui::Color32 {
    use planet_editor::world_inspector::RegionBakeState;
    match state {
        RegionBakeState::Ready => GREEN,
        RegionBakeState::Stale => AMBER,
        RegionBakeState::Unbaked => egui::Color32::from_gray(175),
    }
}

/// The World tab (`Tab::World`, `1O-2`, `1G`): sub-view switcher between the interactive
/// Seed & Map Explorer (with color-coded `regions.toml` map footprints) and the World Def &
/// Region Status Inspector.
fn world_tab(ui: &mut egui::Ui, st: &mut PanelState, d: &PanelData, ev: &mut Vec<Event>) {
    use planet_editor::polyline::GeoPoint;
    use planet_editor::world_explorer::{
        geo_to_equirect_uv, preview_cli_command, MapViewport, WorldMapLayer, MAX_RADIUS_M, MAX_RELIEF_SCALE, MAX_SEA_LEVEL_M,
        MAX_SEA_MIN_AREA_FRACTION, MIN_RADIUS_M, MIN_RELIEF_SCALE, MIN_SEA_LEVEL_M, MIN_SEA_MIN_AREA_FRACTION, RELIEF_CLASS_NAMES,
    };

    let w = d.world;

    // Compact 3-button sub-view switcher (Explorer | Regions | Inspector), single home for Regions (VIEW-077, O3).
    ui.horizontal_wrapped(|ui| {
        let exp_label = if w.dirty { "Explorer *" } else { "Explorer" };
        let exp_r = ui.selectable_value(&mut st.world_section, WorldSection::Explorer, exp_label);
        st.marks.push(("world:section:explorer".to_string(), exp_r.rect));

        let reg_label = format!("Regions ({})", d.regions.rows.len());
        let reg_r = ui.selectable_value(&mut st.world_section, WorldSection::Regions, reg_label);
        st.marks.push(("world:section:regions".to_string(), reg_r.rect));

        let pending = w.regions_summary.pending_count();
        let warns = w.summary.warning_count();
        let insp_label = if warns > 0 {
            format!("Inspector (!{warns})")
        } else if pending > 0 {
            format!("Inspector ({pending})")
        } else {
            "Inspector".to_string()
        };
        let insp_r = ui.selectable_value(&mut st.world_section, WorldSection::Inspector, insp_label);
        st.marks.push(("world:section:inspector".to_string(), insp_r.rect));

        if w.preview_busy {
            ui.colored_label(TEAL, "Computing...");
        } else if w.preview_stale && st.world_section == WorldSection::Explorer {
            ui.colored_label(AMBER, "Updating...");
        }
    });
    ui.separator();

    match st.world_section {
        WorldSection::Regions => {
            ui.horizontal(|ui| {
                let filter_w =
                    if st.world_regions_query.is_empty() { ui.available_width() } else { (ui.available_width() - 28.0).max(80.0) };
                let fr =
                    ui.add(egui::TextEdit::singleline(&mut st.world_regions_query).hint_text("Filter regions…").desired_width(filter_w));
                st.marks.push(("world:regions:filter".to_string(), fr.rect));
                if !st.world_regions_query.is_empty() {
                    let clr = ui.small_button("×").on_hover_text("Clear Regions filter");
                    st.marks.push(("world:regions:filter-clear".to_string(), clr.rect));
                    if clr.clicked() {
                        st.world_regions_query.clear();
                    }
                }
            });
            ui.add_space(2.0);
            let q = st.world_regions_query.clone();
            regions_section(ui, st, d, ev, &q, false);
            return;
        }
        WorldSection::Inspector => {
            world_inspector_tab(ui, st, w, ev);
            return;
        }
        WorldSection::Explorer => {}
    }

    // 1. Seed & Base Parameters Card (Needs Bake badge)
    ui.group(|ui| {
        ui.horizontal_wrapped(|ui| {
            ui.strong("Base Parameters");
            invalidation_badge(ui, st, "badge:needs_bake:world", InvalidationBadge::NeedsBake);
        });
        if st.world_seed_synced != Some(w.draft.seed) {
            st.world_seed_text = w.draft.seed.to_string();
            st.world_seed_synced = Some(w.draft.seed);
        }
        ui.horizontal(|ui| {
            ui.small("Seed");
            let sr = ui.add(egui::TextEdit::singleline(&mut st.world_seed_text).desired_width(108.0));
            st.marks.push(("world:seed_input".to_string(), sr.rect));
            let commit_seed = sr.lost_focus() || (sr.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)));
            if commit_seed {
                if let Ok(parsed) = st.world_seed_text.trim().parse::<u64>() {
                    if parsed != w.draft.seed {
                        ev.push(Event::WorldSetSeed(parsed));
                    }
                    st.world_seed_text = parsed.to_string();
                    st.world_seed_synced = Some(parsed);
                } else {
                    st.world_seed_text = w.draft.seed.to_string();
                }
            }
            let next_btn = ui.small_button("+1").on_hover_text("Next seed (+1)");
            st.marks.push(("world:seed_next".to_string(), next_btn.rect));
            if next_btn.clicked() {
                ev.push(Event::WorldNextSeed);
            }
            let reroll_btn = ui.small_button("Reroll").on_hover_text("Deterministic SplitMix64 reroll");
            st.marks.push(("world:seed_reroll".to_string(), reroll_btn.rect));
            if reroll_btn.clicked() {
                ev.push(Event::WorldRerollSeed);
            }
        });

        egui::Grid::new("world-params-grid").num_columns(2).spacing([6.0, 2.0]).show(ui, |ui| {
            ui.small("Sea level (m)");
            let mut sea_level = w.draft.sea_level_m;
            let r = ui.add(egui::DragValue::new(&mut sea_level).range(MIN_SEA_LEVEL_M..=MAX_SEA_LEVEL_M).speed(10.0).fixed_decimals(0));
            st.marks.push(("world:sea_level".to_string(), r.rect));
            if r.changed() {
                ev.push(Event::WorldSetSeaLevelM(sea_level));
            }
            ui.end_row();

            ui.small("Relief scale");
            let mut relief_scale = w.draft.relief_scale;
            let r =
                ui.add(egui::DragValue::new(&mut relief_scale).range(MIN_RELIEF_SCALE..=MAX_RELIEF_SCALE).speed(0.05).fixed_decimals(2));
            st.marks.push(("world:relief_scale".to_string(), r.rect));
            if r.changed() {
                ev.push(Event::WorldSetReliefScale(relief_scale));
            }
            ui.end_row();

            ui.small("Radius (km)");
            let mut radius_km = w.draft.radius_m / 1000.0;
            let r = ui.add(
                egui::DragValue::new(&mut radius_km).range((MIN_RADIUS_M / 1000.0)..=(MAX_RADIUS_M / 1000.0)).speed(50.0).fixed_decimals(1),
            );
            st.marks.push(("world:radius_km".to_string(), r.rect));
            if r.changed() {
                ev.push(Event::WorldSetRadiusM(radius_km * 1000.0));
            }
            ui.end_row();

            ui.small("Sea min area");
            let mut sea_min_area = w.draft.sea_min_area_fraction;
            let r = ui.add(
                egui::DragValue::new(&mut sea_min_area)
                    .range(MIN_SEA_MIN_AREA_FRACTION..=MAX_SEA_MIN_AREA_FRACTION)
                    .speed(0.005)
                    .fixed_decimals(3),
            );
            st.marks.push(("world:sea_min_area".to_string(), r.rect));
            if r.changed() {
                ev.push(Event::WorldSetSeaMinArea(sea_min_area));
            }
            ui.end_row();
        });

        ui.horizontal_wrapped(|ui| {
            ui.small("Site:");
            match w.draft.site {
                Some((lat, lon)) => {
                    ui.monospace(format!("{lat:.2}°, {lon:.2}°"));
                }
                None => {
                    ui.weak("auto");
                }
            }
            let use_cam = ui
                .add_enabled(w.camera_geo.is_some(), egui::Button::new("Use camera").small())
                .on_hover_text("Set [world] site to current camera lat/lon");
            st.marks.push(("world:site_camera".to_string(), use_cam.rect));
            if use_cam.clicked() {
                if let Some(cam) = w.camera_geo {
                    ev.push(Event::WorldSetSite(Some((cam.lat_deg, cam.lon_deg))));
                }
            }
            if w.draft.site.is_some() {
                let clr = ui.small_button("Clear").on_hover_text("Clear [world] site");
                st.marks.push(("world:site_clear".to_string(), clr.rect));
                if clr.clicked() {
                    ev.push(Event::WorldSetSite(None));
                }
            }
        });
    });

    // 2. Global Map Preview Card
    ui.group(|ui| {
        ui.horizontal(|ui| {
            ui.small("Global map");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let ref_btn = ui.small_button("Refresh").on_hover_text("Re-sample global preview off-thread");
                st.marks.push(("world:refresh".to_string(), ref_btn.rect));
                if ref_btn.clicked() {
                    ev.push(Event::WorldRefreshPreview);
                }
                if !w.regions_summary.footprints.is_empty() {
                    let tog = ui
                        .selectable_label(st.world_show_regions_on_map, "Regions")
                        .on_hover_text("Toggle regions.toml footprints on the global map");
                    st.marks.push(("world:map:toggle_regions".to_string(), tog.rect));
                    if tog.clicked() {
                        st.world_show_regions_on_map = !st.world_show_regions_on_map;
                    }
                }
            });
        });

        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            ui.spacing_mut().item_spacing.y = 2.0;
            for layer in WorldMapLayer::ALL {
                let r = ui.selectable_value(&mut st.world_layer, layer, world_layer_chip(layer)).on_hover_text(layer.title());
                st.marks.push((format!("world:layer:{}", layer.key()), r.rect));
            }
        });

        // Region-Zoom toolbar (`world-authoring` O6): Global / + / - / Region / Site / Camera.
        ui.horizontal_wrapped(|ui| {
            let is_global = w.viewport.is_global();
            let glob_btn = ui
                .add_enabled(!is_global, egui::Button::new("Global").small())
                .on_hover_text("Reset 2D map to full globe (96×48)");
            st.marks.push(("world:zoom:global".to_string(), glob_btn.rect));
            if glob_btn.clicked() {
                ev.push(Event::WorldSetViewport(MapViewport::GLOBAL));
            }
            let zin_btn = ui.small_button("+").on_hover_text("Zoom in 2× around viewport center (128×128)");
            st.marks.push(("world:zoom:in".to_string(), zin_btn.rect));
            if zin_btn.clicked() {
                ev.push(Event::WorldSetViewport(w.viewport.zoom_around(w.viewport.center(), 0.5)));
            }
            let zout_btn = ui.add_enabled(!is_global, egui::Button::new("−").small()).on_hover_text("Zoom out 2×");
            st.marks.push(("world:zoom:out".to_string(), zout_btn.rect));
            if zout_btn.clicked() {
                ev.push(Event::WorldSetViewport(w.viewport.zoom_around(w.viewport.center(), 2.0)));
            }
            if let Some((lat, lon)) = w.draft.site {
                let zsite = ui.small_button("Site").on_hover_text("Zoom 12°×12° around [world] site");
                st.marks.push(("world:zoom:site".to_string(), zsite.rect));
                if zsite.clicked() {
                    let vp = MapViewport { lat_min_deg: -6.0, lat_max_deg: 6.0, lon_min_deg: -6.0, lon_span_deg: 12.0 }
                        .zoom_around(GeoPoint::new(lat, lon), 1.0);
                    ev.push(Event::WorldSetViewport(vp));
                }
            }
            if let Some(cam) = w.camera_geo {
                let zcam = ui.small_button("Cam").on_hover_text("Zoom 12°×12° around camera");
                st.marks.push(("world:zoom:camera".to_string(), zcam.rect));
                if zcam.clicked() {
                    let vp = MapViewport { lat_min_deg: -6.0, lat_max_deg: 6.0, lon_min_deg: -6.0, lon_span_deg: 12.0 }
                        .zoom_around(cam, 1.0);
                    ev.push(Event::WorldSetViewport(vp));
                }
            }
            if !w.regions_summary.footprints.is_empty() {
                let active_label = w
                    .regions_summary
                    .footprints
                    .iter()
                    .find(|fp| fp.viewport == w.viewport)
                    .map_or("Zoom region…", |fp| fp.name.as_str());
                let combo = egui::ComboBox::from_id_salt("world-zoom-region").selected_text(active_label).show_ui(ui, |ui| {
                    if ui.selectable_label(is_global, "Global (whole planet)").clicked() && !is_global {
                        ev.push(Event::WorldSetViewport(MapViewport::GLOBAL));
                    }
                    for fp in &w.regions_summary.footprints {
                        let sel = fp.viewport == w.viewport;
                        let r = ui.selectable_label(sel, format!("{} ({})", fp.name, fp.tiles_label));
                        st.marks.push((format!("world:zoom:region:{}", fp.name), r.rect));
                        if r.clicked() {
                            ev.push(Event::WorldSetViewport(fp.viewport));
                        }
                    }
                });
                st.marks.push(("world:zoom:region_combo".to_string(), combo.response.rect));
            }
        });

        let map_w = ui.available_width().clamp(160.0, 720.0);
        let map_h = if w.viewport.is_global() { (map_w * 0.5).max(80.0) } else { (map_w * 0.85).clamp(140.0, 360.0) };
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(map_w, map_h), egui::Sense::click_and_drag());
        st.marks.push(("world:map".to_string(), rect));

        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 2.0, egui::Color32::from_rgb(16, 22, 34));

        let mut hover_line: Option<String> = None;
        if let Some(preview) = &w.preview {
            let vp = preview.viewport;
            // Render the sampled grid as one cached NEAREST texture quad (fast for both 96×48 and 128×128).
            let tex_key = WorldMapTexKey {
                preview_ticket: w.preview_ticket,
                draft: preview.draft.clone(),
                viewport: vp,
                width: preview.width,
                height: preview.height,
                layer: st.world_layer,
            };
            let tex_id = match &mut st.world_map_tex {
                Some((k, tex)) if *k == tex_key => tex.id(),
                slot => {
                    let rgb = preview.render_layer(st.world_layer);
                    let pixels: Vec<egui::Color32> = rgb.into_iter().map(|[r, g, b]| egui::Color32::from_rgb(r, g, b)).collect();
                    let image = egui::ColorImage::new([preview.width, preview.height], pixels);
                    let handle = match slot.take() {
                        Some((_, mut old)) if old.size() == image.size => {
                            old.set(image, egui::TextureOptions::NEAREST);
                            old
                        }
                        _ => ui.ctx().load_texture("world:map:tex", image, egui::TextureOptions::NEAREST),
                    };
                    let id = handle.id();
                    *slot = Some((tex_key, handle));
                    st.world_map_tex_uploads += 1;
                    id
                }
            };
            painter.image(tex_id, rect, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);

            // Equator and prime meridian hairlines when inside the active viewport.
            let grid_stroke = egui::Stroke::new(1.0, egui::Color32::from_white_alpha(48));
            if let Some([_, eq_v]) = vp.geo_to_uv(GeoPoint::new(0.0, vp.center().lon_deg)) {
                let y = rect.min.y + eq_v as f32 * rect.height();
                painter.line_segment([egui::pos2(rect.min.x, y), egui::pos2(rect.max.x, y)], grid_stroke);
            }
            if let Some([pm_u, _]) = vp.geo_to_uv(GeoPoint::new(vp.center().lat_deg, 0.0)) {
                let x = rect.min.x + pm_u as f32 * rect.width();
                painter.line_segment([egui::pos2(x, rect.min.y), egui::pos2(x, rect.max.y)], grid_stroke);
            }

            // Region box footprints overlay (`1G`, O6), projected cleanly into `vp`.
            if st.world_show_regions_on_map {
                for fp in &w.regions_summary.footprints {
                    let col = region_bake_state_color(fp.state);
                    let width = if fp.selected { 2.0 } else { 1.3 };
                    let stroke = egui::Stroke::new(width, col);
                    for seg in fp.outline_segments_in_viewport(vp) {
                        let pts: Vec<egui::Pos2> = seg
                            .iter()
                            .map(|[u, v]| egui::pos2(rect.min.x + *u as f32 * rect.width(), rect.min.y + *v as f32 * rect.height()))
                            .collect();
                        painter.add(egui::Shape::line(pts, stroke));
                    }
                    if let Some([cu, cv]) = vp.geo_to_uv(fp.centre) {
                        let c = egui::pos2(rect.min.x + cu as f32 * rect.width(), rect.min.y + cv as f32 * rect.height());
                        painter.circle_filled(c, if fp.selected { 2.8 } else { 2.0 }, col);
                        if fp.selected || !vp.is_global() {
                            painter.text(
                                c + egui::vec2(4.0, -4.0),
                                egui::Align2::LEFT_BOTTOM,
                                &fp.name,
                                egui::FontId::proportional(9.5),
                                col,
                            );
                        }
                    }
                }
            }

            // Descent site marker (amber diamond).
            if let Some((lat, lon)) = w.draft.site {
                if let Some([u, v]) = vp.geo_to_uv(GeoPoint::new(lat, lon)) {
                    let cx = rect.min.x + u as f32 * rect.width();
                    let cy = rect.min.y + v as f32 * rect.height();
                    let r = 4.0_f32;
                    let pts = vec![egui::pos2(cx, cy - r), egui::pos2(cx + r, cy), egui::pos2(cx, cy + r), egui::pos2(cx - r, cy)];
                    painter.add(egui::Shape::convex_polygon(pts, AMBER, egui::Stroke::new(1.2, egui::Color32::BLACK)));
                }
            }

            // Current camera position marker (cyan dot).
            if let Some(cam) = w.camera_geo {
                if let Some([u, v]) = vp.geo_to_uv(cam) {
                    let pt = egui::pos2(rect.min.x + u as f32 * rect.width(), rect.min.y + v as f32 * rect.height());
                    painter.circle(pt, 3.8, TEAL, egui::Stroke::new(1.2, egui::Color32::BLACK));
                }
            }

            // Hover inspection tooltip + inline readout bar.
            if let Some(pos) = resp.hover_pos() {
                let u = f64::from((pos.x - rect.min.x) / rect.width()).clamp(0.0, 1.0);
                let v = f64::from((pos.y - rect.min.y) / rect.height()).clamp(0.0, 1.0);
                if let Some((geo, cell)) = preview.cell_at_uv(u, v) {
                    let cls_name = RELIEF_CLASS_NAMES[(cell.relief_class as usize).min(RELIEF_CLASS_NAMES.len() - 1)];
                    let mat_name = world_material_name(&w.material_names, cell.dominant_material_id);
                    let kind = if cell.is_land { "land" } else { "sea" };
                    hover_line = Some(format!(
                        "{:.2}°, {:.2}° · {:.0} m ({kind}) · {:.1} °C · {:.0} mm · {cls_name} · {mat_name}",
                        geo.lat_deg, geo.lon_deg, cell.elevation_m, cell.temperature_c, cell.precipitation_mm,
                    ));
                    let mut tip = format!(
                        "{:.2}°, {:.2}°  ({kind})\nElev: {:.0} m  |  Class: {cls_name}\nTemp: {:.1} °C  |  Rain: {:.0} mm/yr\nHardness: {:.2}  |  Uplift: {:.1}\nMaterial: {mat_name}",
                        geo.lat_deg,
                        geo.lon_deg,
                        cell.elevation_m,
                        cell.temperature_c,
                        cell.precipitation_mm,
                        cell.hardness,
                        cell.uplift,
                    );
                    if st.world_show_regions_on_map {
                        let [gu, gv] = geo_to_equirect_uv(geo);
                        if let Some(fp) = w.regions_summary.footprint_near_uv(gu, gv, 0.035) {
                            tip.push_str(&format!("\nRegion: {} ({}, {})", fp.name, fp.state.label(), fp.tiles_label));
                        }
                    }
                    resp.clone().on_hover_text_at_pointer(tip);
                }
            }

            // Click-to-fly (or Shift+click to set descent site), mapped through the active viewport.
            if resp.clicked() {
                if let Some(pos) = resp.interact_pointer_pos() {
                    let u = f64::from((pos.x - rect.min.x) / rect.width()).clamp(0.0, 1.0);
                    let v = f64::from((pos.y - rect.min.y) / rect.height()).clamp(0.0, 1.0);
                    let geo = vp.uv_to_geo(u, v);
                    if ui.input(|i| i.modifiers.shift) {
                        ev.push(Event::WorldSetSite(Some((geo.lat_deg, geo.lon_deg))));
                    } else {
                        ev.push(Event::WorldClickMap { lat_deg: geo.lat_deg, lon_deg: geo.lon_deg });
                    }
                }
            }
        } else {
            painter.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                "Click Refresh or open World tab\nto compute global preview.",
                egui::FontId::proportional(11.0),
                egui::Color32::from_gray(165),
            );
        }

        painter.rect_stroke(rect, 2.0, egui::Stroke::new(1.0, egui::Color32::from_gray(75)), egui::StrokeKind::Inside);
        if let Some(line) = hover_line {
            let hr = ui.label(egui::RichText::new(line).small());
            st.marks.push(("world:map:hover".to_string(), hr.rect));
        } else if !w.viewport.is_global() {
            let c = w.viewport.center();
            let vr = ui.label(
                egui::RichText::new(format!(
                    "Zoomed: {:.2}°, {:.2}° · span {:.2}°×{:.2}° (128×128)",
                    c.lat_deg,
                    c.lon_deg,
                    w.viewport.lat_span_deg(),
                    w.viewport.lon_span_deg
                ))
                .small()
                .weak(),
            );
            st.marks.push(("world:map:viewport_info".to_string(), vr.rect));
        }
        ui.label(egui::RichText::new("Click map to fly · Shift+click to set site").small().weak());
    });

    // 3. Global or Regional Summary Stats
    if let Some(preview) = &w.preview {
        let stats = &preview.stats;
        ui.group(|ui| {
            let scope = if preview.viewport.is_global() { "Global" } else { "Region" };
            let mean_land = stats.mean_land_elevation_m.map_or_else(|| "—".to_string(), |m| format!("{m:.0} m"));
            let r = ui.label(
                egui::RichText::new(format!(
                    "{scope}: Land {:.1}% · Elev {:.0}..{:.0} m (land avg {mean_land})",
                    stats.land_fraction * 100.0,
                    stats.min_elevation_m,
                    stats.max_elevation_m
                ))
                .small(),
            );
            st.marks.push(("world:stats".to_string(), r.rect));
            ui.label(
                egui::RichText::new(format!("Climate {:.1} °C · {:.0} mm/yr", stats.mean_temperature_c, stats.mean_precipitation_mm))
                    .small()
                    .weak(),
            );
            if !stats.top_classes.is_empty() {
                let classes: Vec<String> = stats
                    .top_classes
                    .iter()
                    .map(|(cls, share)| {
                        let name = RELIEF_CLASS_NAMES[(*cls as usize).min(RELIEF_CLASS_NAMES.len() - 1)];
                        format!("{name} {:.0}%", share * 100.0)
                    })
                    .collect();
                ui.label(egui::RichText::new(format!("Classes: {}", classes.join(", "))).small().weak());
            }
            if !stats.top_materials.is_empty() {
                let mats: Vec<String> = stats
                    .top_materials
                    .iter()
                    .map(|(id, share)| format!("{} {:.0}%", world_material_name(&w.material_names, *id), share * 100.0))
                    .collect();
                ui.label(egui::RichText::new(format!("Materials: {}", mats.join(", "))).small().weak());
            }
        });
    }

    // 4. Export / Save Footer + 3D Unbaked Preview Launcher (`VIEW-069`)
    ui.group(|ui| {
        ui.horizontal_wrapped(|ui| {
            let reset_btn = ui.add_enabled(w.dirty, egui::Button::new("Reset"));
            st.marks.push(("world:reset".to_string(), reset_btn.rect));
            if reset_btn.clicked() {
                ev.push(Event::WorldReset);
            }
            let copy_btn = ui.add_enabled(!w.world_toml.is_empty(), egui::Button::new("Copy world.toml"));
            st.marks.push(("world:copy".to_string(), copy_btn.rect));
            if copy_btn.clicked() {
                ui.ctx().copy_text(w.world_toml.clone());
            }
            let save_btn = ui.add_enabled(w.world_path.is_some(), egui::Button::new("Save world.toml"));
            st.marks.push(("world:save".to_string(), save_btn.rect));
            if save_btn.clicked() {
                ev.push(Event::WorldSave);
            }
            let preview_btn =
                ui.button("Copy 3D preview CLI").on_hover_text("Copy planet editor command to preview this unbaked base in 3D (VIEW-069)");
            st.marks.push(("world:copy_3d_preview".to_string(), preview_btn.rect));
            if preview_btn.clicked() {
                let focus = (!w.viewport.is_global()).then(|| w.viewport.center());
                let cmd = preview_cli_command(w.world_path.as_deref().map(std::path::Path::new), &w.draft, focus);
                ui.ctx().copy_text(cmd);
            }
        });
        match &w.world_path {
            Some(path) => {
                ui.label(egui::RichText::new(format!("{path} (reopen to apply base changes)")).small().weak());
            }
            None => {
                ui.label(egui::RichText::new("No --world file open (use Copy world.toml)").small().weak());
            }
        }
        if !w.status.is_empty() {
            let sr = ui.label(egui::RichText::new(&w.status).small());
            st.marks.push(("world:status".to_string(), sr.rect));
        }
    });

    // 5. Compact Region Readiness Strip (quick jump into Inspector when regions exist).
    if !w.regions_summary.footprints.is_empty() {
        let rs = &w.regions_summary;
        ui.horizontal_wrapped(|ui| {
            ui.small(format!("Regions ({}):", rs.footprints.len()));
            if rs.ready_count > 0 {
                ui.colored_label(GREEN, egui::RichText::new(format!("{} ready", rs.ready_count)).small());
            }
            if rs.stale_count > 0 {
                ui.colored_label(AMBER, egui::RichText::new(format!("{} stale", rs.stale_count)).small());
            }
            if rs.unbaked_count > 0 {
                ui.label(egui::RichText::new(format!("{} unbaked", rs.unbaked_count)).small().weak());
            }
            let jump = ui.small_button("Inspect →");
            st.marks.push(("world:regions_inspect".to_string(), jump.rect));
            if jump.clicked() {
                st.world_section = WorldSection::Inspector;
            }
        });
    }
}

/// World Def & Region Status Inspector sub-view of `Tab::World` (`1G`): displays live
/// `WorldDefinition` hashes, schema, surface-material & local-relief configuration, authored
/// layer breakdown, health notes, and `regions.toml` bake readiness with one-click Fly & CLI copy.
fn world_inspector_tab(ui: &mut egui::Ui, st: &mut PanelState, w: &WorldView, ev: &mut Vec<Event>) {
    use planet_editor::world_inspector::{HealthSeverity, WorldDefSummary};

    let s = &w.summary;
    let rs = &w.regions_summary;

    // 1. World Definition Card
    ui.group(|ui| {
        ui.horizontal_wrapped(|ui| {
            ui.strong("World Definition");
            ui.label(egui::RichText::new(format!("schema v{} · body.{}", s.schema_version, s.body.0)).small().weak());
        });

        let base_hex = WorldDefSummary::format_hash(s.base_hash);
        let def_hex = WorldDefSummary::format_hash(s.definition_hash);
        egui::Grid::new("world-inspector-def-grid").num_columns(2).spacing([6.0, 2.0]).show(ui, |ui| {
            ui.small("Base hash");
            ui.label(egui::RichText::new(&base_hex).monospace().small());
            ui.end_row();

            ui.small("Def hash");
            if s.definition_hash == s.base_hash {
                ui.label(egui::RichText::new("same as base").small().weak());
            } else {
                ui.label(egui::RichText::new(&def_hex).monospace().small());
            }
            ui.end_row();

            ui.small("Seed / Radius");
            let seed_txt = s.seed.map_or_else(|| "missing".to_string(), |v| v.to_string());
            let rad_txt = s.radius_m.map_or_else(|| "missing".to_string(), |r| format!("{:.1} km", r / 1000.0));
            ui.small(format!("{seed_txt} · {rad_txt}"));
            ui.end_row();

            ui.small("Height field");
            ui.small(s.height_field.as_deref().unwrap_or("default"));
            ui.end_row();

            ui.small("Sea / Liquids");
            let liq_mode = if s.liquids_explicit { "custom" } else { "Earth" };
            ui.small(format!("{:.0} m · {} liquid(s) ({liq_mode})", s.sea_level_m, s.liquid_count));
            ui.end_row();

            ui.small("Materials");
            let mat_mode = if s.surface_material_explicit { "explicit" } else { "Earth preset" };
            ui.small(format!(
                "{mat_mode} · {} mats ({} sub, {} ovl, {} rules)",
                s.surface_material_count,
                s.surface_material_substrate_count,
                s.surface_material_overlay_count,
                s.surface_material_rule_count
            ));
            ui.end_row();

            ui.small("Local relief");
            if s.relief_table_present {
                let bp = s.relief_blend_power.map_or_else(String::new, |p| format!("p={p} · "));
                let rec = if s.relief_recipes.is_empty() { "empty".to_string() } else { s.relief_recipes.join(", ") };
                ui.small(format!("{bp}{rec}"));
            } else {
                ui.weak("none");
            }
            ui.end_row();

            ui.small("Authored");
            if s.authored_item_count == 0 {
                ui.weak("0 items");
            } else {
                let layers: Vec<String> = s.authored_layers.iter().map(|(l, n)| format!("{l}:{n}")).collect();
                ui.small(format!("{} item(s), {} region(s) [{}]", s.authored_item_count, s.authored_region_count, layers.join(", ")));
            }
            ui.end_row();

            if s.custom_node_count > 0 {
                ui.small("Custom nodes");
                ui.small(format!("{}", s.custom_node_count));
                ui.end_row();
            }
        });

        ui.horizontal_wrapped(|ui| {
            let copy_hashes = ui.small_button("Copy hashes").on_hover_text("Copy base_hash and definition_hash to clipboard");
            st.marks.push(("world:inspector:copy_hashes".to_string(), copy_hashes.rect));
            if copy_hashes.clicked() {
                ui.ctx().copy_text(format!("base_hash={base_hex} definition_hash={def_hex}"));
            }
        });

        if !s.health_notes.is_empty() {
            ui.separator();
            ui.label(egui::RichText::new("Notes").small().strong());
            for note in &s.health_notes {
                match note.severity {
                    HealthSeverity::Warning => {
                        let r = ui.colored_label(AMBER, egui::RichText::new(format!("⚠ {}", note.message)).small());
                        st.marks.push((format!("world:inspector:note:{}", note.code), r.rect));
                    }
                    HealthSeverity::Info => {
                        let r = ui.label(egui::RichText::new(format!("• {}", note.message)).small().weak());
                        st.marks.push((format!("world:inspector:note:{}", note.code), r.rect));
                    }
                }
            }
        }
    });

    // 2. Region Bake Readiness Card
    ui.group(|ui| {
        ui.horizontal_wrapped(|ui| {
            ui.strong("Region Status");
            ui.label(egui::RichText::new(format!("{} box(es)", rs.footprints.len())).small().weak());
        });
        match &rs.regions_path {
            Some(path) => {
                ui.label(egui::RichText::new(path).small().weak());
            }
            None => {
                ui.label(egui::RichText::new("No regions file (start with --world F or --regions FILE)").small().weak());
            }
        }

        if !rs.footprints.is_empty() {
            let counts_r = ui.horizontal_wrapped(|ui| {
                ui.colored_label(GREEN, egui::RichText::new(format!("{} ready", rs.ready_count)).small().strong());
                ui.colored_label(AMBER, egui::RichText::new(format!("{} stale", rs.stale_count)).small().strong());
                ui.label(egui::RichText::new(format!("{} unbaked", rs.unbaked_count)).small().weak());
                ui.label(egui::RichText::new(format!("· {} L-tiles (~{:.0} km²)", rs.total_tiles, rs.total_area_km2)).small().weak());
            });
            st.marks.push(("world:inspector:region_counts".to_string(), counts_r.response.rect));

            ui.horizontal_wrapped(|ui| {
                let batch_btn = ui
                    .add_enabled(rs.batch_bake_command.is_some(), egui::Button::new("Copy bake-region (pending)").small())
                    .on_hover_text("Copy cargo xtask bake-region command for all stale/unbaked boxes");
                st.marks.push(("world:inspector:copy_batch_bake".to_string(), batch_btn.rect));
                if batch_btn.clicked() {
                    if let Some(cmd) = &rs.batch_bake_command {
                        ui.ctx().copy_text(cmd.clone());
                    }
                }

                let open_btn = ui
                    .add_enabled(rs.open_ready_command.is_some(), egui::Button::new("Copy open (ready)").small())
                    .on_hover_text("Copy planet editor --regions command to open all ready boxes");
                st.marks.push(("world:inspector:copy_open_ready".to_string(), open_btn.rect));
                if open_btn.clicked() {
                    if let Some(cmd) = &rs.open_ready_command {
                        ui.ctx().copy_text(cmd.clone());
                    }
                }
            });

            ui.separator();
            for fp in &rs.footprints {
                ui.push_id(&fp.name, |ui| {
                    ui.group(|ui| {
                        ui.horizontal_wrapped(|ui| {
                            if fp.selected {
                                ui.colored_label(TEAL, egui::RichText::new(&fp.name).strong());
                            } else {
                                ui.strong(&fp.name);
                            }
                            ui.colored_label(region_bake_state_color(fp.state), egui::RichText::new(fp.state.label()).small());
                            ui.label(egui::RichText::new(format!("face {}", fp.face)).small().weak());
                        });
                        ui.label(
                            egui::RichText::new(format!(
                                "{} ({} tiles · ~{:.0} km²) · {:.2}°, {:.2}°",
                                fp.tiles_label, fp.tile_count, fp.approx_area_km2, fp.centre.lat_deg, fp.centre.lon_deg
                            ))
                            .small()
                            .weak(),
                        );
                        ui.horizontal_wrapped(|ui| {
                            let fly_r = ui.small_button("Fly").on_hover_text("Fly camera above this region box");
                            st.marks.push((format!("world:inspector:region_fly:{}", fp.name), fly_r.rect));
                            if fly_r.clicked() {
                                ev.push(Event::FlyToRegion(fp.name.clone()));
                            }
                            let sel_r = ui.small_button("Select").on_hover_text("Select this region box");
                            st.marks.push((format!("world:inspector:region_sel:{}", fp.name), sel_r.rect));
                            if sel_r.clicked() {
                                ev.push(Event::SelectRegion(fp.name.clone()));
                            }
                            let zoom_r = ui
                                .small_button("Zoom 2D")
                                .on_hover_text("Open Explorer zoomed 128×128 onto this region box (world-authoring O6)");
                            st.marks.push((format!("world:inspector:region_zoom:{}", fp.name), zoom_r.rect));
                            if zoom_r.clicked() {
                                st.world_section = WorldSection::Explorer;
                                ev.push(Event::WorldSetViewport(fp.viewport));
                            }
                            if let Some(cmd) = &fp.bake_command {
                                let bake_r = ui.small_button("Copy bake").on_hover_text("Copy single-region bake-region command");
                                st.marks.push((format!("world:inspector:region_bake:{}", fp.name), bake_r.rect));
                                if bake_r.clicked() {
                                    ui.ctx().copy_text(cmd.clone());
                                }
                            }
                        });
                    });
                });
            }
        } else {
            ui.weak("No region boxes defined yet (place them in World → Regions).");
        }
    });
}

/// The Keys tab (VIEW-057): the keys the window accepts, by group, each with what it does and the state it is in.
fn keys_tab(ui: &mut egui::Ui, st: &mut PanelState, d: &PanelData) {
    if d.keys.is_empty() {
        ui.weak("No keys listed.");
        return;
    }
    for group in planet_frame::keytable::Group::ALL {
        let rows: Vec<_> = d.keys.iter().filter(|r| r.group == group).collect();
        if rows.is_empty() {
            continue;
        }
        ui.strong(group.title());
        for row in rows {
            ui.horizontal_wrapped(|ui| {
                let key = ui.monospace(row.label);
                st.marks.push((format!("key:{}", row.label), key.rect));
                if let Some(state) = &row.state {
                    ui.label(egui::RichText::new(format!("[{state}]")).weak());
                }
            });
            ui.label(egui::RichText::new(row.help).small().weak());
        }
        ui.separator();
    }
}

/// The problems tab (VIEW-047): each edit the engine cannot draw fully or that costs more than it should, what is wrong, and what to do:
/// fly there, reduce the strengths of a brush, merge its stack of strokes into one, delete it.
fn problems_tab(ui: &mut egui::Ui, st: &mut PanelState, d: &PanelData, ev: &mut Vec<Event>) {
    if d.problems.is_empty() {
        ui.weak("No problem: every edit can be drawn fully.");
        return;
    }
    ui.label(egui::RichText::new("Edits the engine cannot draw fully, or that cost more than they should").small().weak());
    for p in d.problems {
        ui.group(|ui| {
            let row = &p.row;
            ui.horizontal(|ui| {
                ui.colored_label(kind_color(&row.kind), "●");
                let r = ui.selectable_label(d.selected == Some(row.id), &row.label);
                st.marks.push((format!("problem:{}", row.label), r.rect));
                if r.clicked() {
                    ev.push(Event::Select(row.id));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.weak(format_metres(row.distance_m));
                });
            });
            for issue in &p.issues {
                let r = ui.colored_label(AMBER, format!("⚠ {}", issue.text()));
                st.marks.push((format!("issue:{}", row.label), r.rect));
            }
            ui.horizontal_wrapped(|ui| {
                let mut button = |ui: &mut egui::Ui, name: &str, text: &str, enabled: bool, hover: &str, event: Event| {
                    let r = ui.add_enabled(enabled, egui::Button::new(text)).on_hover_text(hover);
                    st.marks.push((format!("{name}:{}", row.label), r.rect));
                    if r.clicked() {
                        ev.push(event);
                    }
                };
                button(ui, "fly", "Fly to", true, "Put the camera where it sees this edit", Event::FlyTo(row.id));
                button(
                    ui,
                    "reduce",
                    "Reduce",
                    p.can_reduce,
                    "Cut the strengths of its raises and lowers so that it can be drawn fully",
                    Event::Reduce(row.id),
                );
                button(
                    ui,
                    "merge",
                    "Merge strokes",
                    p.can_merge,
                    "Replace the stack of overlapping strokes of one kind by one stroke of the summed strength along the first one's path",
                    Event::Merge(row.id),
                );
                button(ui, "delete", "Delete", true, "Delete this edit (Ctrl+Z takes it back)", Event::DeleteItem(row.id));
            });
        });
    }
}

fn row_button_inline(ui: &mut egui::Ui, st: &mut PanelState, ev: &mut Vec<Event>, row: &Row, selected: bool) {
    let r = ui.selectable_label(selected, row_text(row));
    st.marks.push((format!("layer-row:{}", row.label), r.rect));
    if r.double_clicked() {
        ev.push(Event::FlyTo(row.id));
    } else if r.clicked() {
        ev.push(Event::Select(row.id));
    }
}

/// The rows of a region: its surface type (a combo box over the table) and its mask (does it remove the edits of another layer inside its
/// outline, and which layer; [`planet_editor::params::MASK_CUT_LABEL`]). Keeping them only inside (the mask mode 1) is not offered: the world
/// definition refuses it for now.
fn region_rows(ui: &mut egui::Ui, st: &mut PanelState, r: &planet_editor::params::RegionRows, ev: &mut Vec<Event>) {
    egui::Grid::new("region-rows").num_columns(2).show(ui, |ui| {
        ui.label("Surface type");
        let current = r.surface_names.get(r.surface_type).copied().unwrap_or("?");
        let combo = egui::ComboBox::from_id_salt("surface-type").selected_text(current).show_ui(ui, |ui| {
            for (index, name) in r.surface_names.iter().enumerate() {
                let resp = ui.selectable_label(index == r.surface_type, *name);
                st.marks.push((format!("surface:{name}"), resp.rect));
                if resp.clicked() {
                    ev.push(Event::SurfaceType(index));
                }
            }
        });
        st.marks.push(("surface-type".to_string(), combo.response.rect));
        ui.end_row();
        ui.label("Mask");
        let mut inside = r.clips_inside;
        let check = ui.checkbox(&mut inside, planet_editor::params::MASK_CUT_LABEL).on_hover_text(planet_editor::params::MASK_CUT_HINT);
        st.marks.push(("mask-inside".to_string(), check.rect));
        if check.changed() {
            // Switching it on picks the layer it had, else the first other layer; with none to choose the session says so.
            let layer = r.mask_layer.clone().or_else(|| r.layers.first().cloned());
            ev.push(Event::Mask { inside, layer });
        }
        ui.end_row();
        if r.clips_inside {
            ui.label("Layer cut");
            let shown = r.mask_layer.clone().unwrap_or_default();
            let combo = egui::ComboBox::from_id_salt("mask-layer").selected_text(shown.clone()).show_ui(ui, |ui| {
                for layer in &r.layers {
                    let resp = ui.selectable_label(*layer == shown, layer);
                    st.marks.push((format!("layer:{layer}"), resp.rect));
                    if resp.clicked() {
                        ev.push(Event::Mask { inside: true, layer: Some(layer.clone()) });
                    }
                }
            });
            st.marks.push(("mask-layer".to_string(), combo.response.rect));
            ui.end_row();
        }
    });
}

fn draw_transect_plot(ui: &mut egui::Ui, st: &mut PanelState, p: &planet_editor::ruler::TransectProfile) {
    let w = ui.available_width().clamp(160.0, 290.0);
    let total_h = 148.0_f32;
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, total_h), egui::Sense::hover());
    st.marks.push(("ruler-plot".to_string(), rect));
    st.ruler_scrub = resp.hover_pos().map(|pos| f64::from((pos.x - rect.left()) / rect.width().max(1.0)).clamp(0.0, 1.0));

    let elev_rect = egui::Rect::from_min_max(rect.min, egui::pos2(rect.max.x, rect.min.y + 84.0));
    let slope_rect = egui::Rect::from_min_max(egui::pos2(rect.min.x, rect.min.y + 94.0), rect.max);
    let painter = ui.painter();
    let bg = egui::Color32::from_gray(24);
    let border = egui::Stroke::new(1.0, egui::Color32::from_gray(55));
    painter.rect_filled(elev_rect, 2.0, bg);
    painter.rect_stroke(elev_rect, 2.0, border, egui::StrokeKind::Inside);
    painter.rect_filled(slope_rect, 2.0, bg);
    painter.rect_stroke(slope_rect, 2.0, border, egui::StrokeKind::Inside);

    let pad = ((p.max_height_m - p.min_height_m) * 0.08).max(1.0);
    let (h_min, h_max) = (p.min_height_m - pad, p.max_height_m + pad);
    let h_span = (h_max - h_min).max(1.0);
    let x_of = |f: f64| rect.left() + (f.clamp(0.0, 1.0) as f32) * rect.width();
    let y_elev = |h: f64| elev_rect.bottom() - (((h - h_min) / h_span).clamp(0.0, 1.0) as f32) * elev_rect.height();

    if h_min <= 0.0 && h_max >= 0.0 {
        let y0 = y_elev(0.0);
        painter.hline(elev_rect.x_range(), y0, egui::Stroke::new(1.0, egui::Color32::from_gray(80)));
        painter.text(
            egui::pos2(elev_rect.right() - 4.0, y0 - 2.0),
            egui::Align2::RIGHT_BOTTOM,
            "0 m",
            egui::FontId::monospace(9.5),
            egui::Color32::from_gray(145),
        );
    }

    let slope_top = p.max_slope_deg.max(60.0).max(p.slope_limit_deg + 10.0);
    let y_slope = |deg: f64| slope_rect.bottom() - ((deg / slope_top).clamp(0.0, 1.0) as f32) * slope_rect.height();
    let y_lim = y_slope(p.slope_limit_deg);
    let limit_stroke = egui::Stroke::new(1.0, AMBER.gamma_multiply(0.8));
    let mut x = slope_rect.left();
    while x < slope_rect.right() {
        let x2 = (x + 5.0).min(slope_rect.right());
        painter.line_segment([egui::pos2(x, y_lim), egui::pos2(x2, y_lim)], limit_stroke);
        x += 9.0;
    }
    painter.text(
        egui::pos2(slope_rect.right() - 4.0, (y_lim - 2.0).max(slope_rect.top() + 10.0)),
        egui::Align2::RIGHT_BOTTOM,
        format!("{:.0}° ADR 0091", p.slope_limit_deg),
        egui::FontId::monospace(9.5),
        AMBER,
    );

    for (i, w_pair) in p.samples.windows(2).enumerate() {
        let steep = libm::fabs(p.interval_slope_deg(i)) > p.slope_limit_deg;
        let col = if steep { AMBER } else { TEAL };
        let (x0, x1) = (x_of(w_pair[0].fraction), x_of(w_pair[1].fraction));
        painter.line_segment(
            [egui::pos2(x0, y_elev(w_pair[0].height_m)), egui::pos2(x1, y_elev(w_pair[1].height_m))],
            egui::Stroke::new(1.8, col),
        );
        painter.line_segment(
            [egui::pos2(x0, y_slope(w_pair[0].slope_deg)), egui::pos2(x1, y_slope(w_pair[1].slope_deg))],
            egui::Stroke::new(1.5, col),
        );
    }

    painter.text(
        elev_rect.left_top() + egui::vec2(4.0, 2.0),
        egui::Align2::LEFT_TOP,
        format!("{:.0} m", p.max_height_m),
        egui::FontId::monospace(9.5),
        LIGHT,
    );
    painter.text(
        elev_rect.left_bottom() + egui::vec2(4.0, -2.0),
        egui::Align2::LEFT_BOTTOM,
        format!("{:.0} m", p.min_height_m),
        egui::FontId::monospace(9.5),
        LIGHT,
    );

    if let Some(f) = st.ruler_scrub {
        let xs = x_of(f);
        let cross = egui::Stroke::new(1.0, LIGHT.gamma_multiply(0.65));
        painter.vline(xs, elev_rect.y_range(), cross);
        painter.vline(xs, slope_rect.y_range(), cross);
        if let Some(s) = p.sample_at_fraction(f) {
            ui.small(format!("at {} · h {:.1} m · slope {:.1}°", format_metres(s.distance_m), s.height_m, s.slope_deg));
        }
    }
}

fn ruler_section(ui: &mut egui::Ui, st: &mut PanelState, d: &PanelData, ev: &mut Vec<Event>) {
    ui.strong("Ruler & Transect");
    if let Some(c) = &d.cursor {
        let text = c.summary();
        if c.over_limit {
            ui.colored_label(AMBER, text);
        } else {
            ui.small(text);
        }
    }
    let Some(p) = d.ruler else {
        ui.small("Click point A on the planet, then point B to sample a surface elevation and slope transect.");
        return;
    };
    egui::Grid::new("ruler-metrics").num_columns(2).spacing([8.0, 3.0]).show(ui, |ui| {
        ui.weak("Surface arc");
        ui.label(format_metres(p.arc_distance_m));
        ui.end_row();
        ui.weak("3D chord");
        ui.label(format_metres(p.chord_distance_m));
        ui.end_row();
        ui.weak("Elevation Δh");
        ui.label(format!("{:+.1} m ({:.0} -> {:.0} m)", p.delta_height_m, p.start_height_m, p.end_height_m));
        ui.end_row();
        ui.weak("Net slope");
        ui.label(format!("{:+.1}° ({:+.1}%)", p.net_slope_deg, p.net_grade * 100.0));
        ui.end_row();
        if !d.ruler_rubber {
            ui.weak("Elev range");
            ui.label(format!("{:.0} to {:.0} m", p.min_height_m, p.max_height_m));
            ui.end_row();
            ui.weak("Max slope");
            let max_text = format!("{:.1}° ({:.0}% > {:.0}°)", p.max_slope_deg, p.steep_fraction * 100.0, p.slope_limit_deg);
            let r = if p.max_slope_deg > p.slope_limit_deg { ui.colored_label(AMBER, max_text) } else { ui.label(max_text) };
            st.marks.push(("ruler-steep".to_string(), r.rect));
            ui.end_row();
        }
    });
    if !d.ruler_rubber {
        ui.add_space(4.0);
        draw_transect_plot(ui, st, p);
    } else {
        st.ruler_scrub = None;
    }
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        let swap = ui.add_enabled(!d.ruler_rubber, egui::Button::new("Swap A↔B"));
        st.marks.push(("ruler-swap".to_string(), swap.rect));
        if swap.clicked() {
            ev.push(Event::SwapRuler);
        }
        let clear = ui.button("Clear ruler");
        st.marks.push(("ruler-clear".to_string(), clear.rect));
        if clear.clicked() {
            ev.push(Event::ClearRuler);
        }
    });
}

fn inspector(ui: &mut egui::Ui, st: &mut PanelState, d: &PanelData, ev: &mut Vec<Event>) {
    if let (Some(b), Tool::Brush(kind)) = (&d.brush, d.tool) {
        brush_section(ui, st, b, *kind == BrushKind::Flatten, ev);
    }
    if d.tool == &Tool::Ruler || d.ruler.is_some() {
        ruler_section(ui, st, d, ev);
        if d.inspector.is_none() {
            return;
        }
        ui.separator();
    }
    let Some(i) = d.inspector else {
        ui.weak("Inspector");
        ui.label("Nothing selected. Click an edit on the planet or pick one from the list. Choose a stamp tool on the left and click the planet to place one.");
        return;
    };
    ui.horizontal_wrapped(|ui| {
        ui.weak(format!("{} · {}", i.kind, i.layer));
        // Per ADR 0138 Maintained erratum: only mode-0 regions leave height tiles untouched (`Live`);
        // mode-2 clipping regions (`clips_inside`) cut heights (`TileReload`).
        let (mark, badge) = if i.region.as_ref().is_some_and(|r| !r.clips_inside) {
            ("badge:inspector:live", InvalidationBadge::Live)
        } else {
            ("badge:inspector:tile_reload", InvalidationBadge::TileReload)
        };
        invalidation_badge(ui, st, mark, badge);
    });
    if let Some(w) = &i.warning {
        let r = ui.colored_label(AMBER, format!("⚠ {w}"));
        st.marks.push(("steep-warning".to_string(), r.rect));
    }
    // The name, edited in place.
    let current = st.name.as_ref().filter(|(id, _)| *id == i.id).map(|(_, s)| s.clone()).unwrap_or_else(|| i.title.clone());
    let mut name = current;
    let r = ui.add(egui::TextEdit::singleline(&mut name).font(egui::TextStyle::Heading).desired_width(f32::INFINITY));
    st.marks.push(("name".to_string(), r.rect));
    if r.has_focus() || r.lost_focus() {
        st.name = Some((i.id, name.clone()));
    }
    if r.lost_focus() {
        if name.trim() != i.title {
            ev.push(Event::Rename(name.trim().to_string()));
        }
        st.name = None;
    }
    ui.small(&i.id_text);
    ui.add_space(4.0);
    egui::Grid::new("facts").num_columns(2).show(ui, |ui| {
        ui.weak("Anchor");
        ui.label(format!("{} · {}", i.latitude, i.longitude));
        ui.end_row();
        ui.weak("Distance");
        ui.label(format!("{} from the camera", i.distance));
        ui.end_row();
        ui.weak("Order");
        ui.label(&i.order);
        ui.end_row();
        ui.weak("Reach");
        ui.label(&i.reach);
        ui.end_row();
    });
    ui.add_space(4.0);
    ui.label(egui::RichText::new("Shape (type a value, or drag the handles on the planet)").small().weak());
    egui::Grid::new("params").num_columns(2).show(ui, |ui| {
        for p in &i.params {
            ui.label(&p.label);
            let key = (i.id, p.key.clone());
            let buf = st.typed.entry(key.clone()).or_insert_with(|| p.text.clone());
            let (r, commit) = value_field(ui, buf, &p.text, FieldStep { value: p.value, step: p.step, unit: p.unit, range: p.range });
            st.marks.push((format!("param:{}", p.key), r.rect));
            if let Some(text) = commit {
                ev.push(Event::Param { key: p.key.clone(), text });
            }
            let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
            if r.lost_focus() && !enter {
                st.typed.remove(&key);
            } else if !r.has_focus() && !r.lost_focus() {
                // Not being typed in: follow the value (a drag on the planet changes it).
                *buf = p.text.clone();
            }
            if let Some((lo, hi)) = p.range {
                ui.weak(format!(
                    "{} to {}",
                    planet_editor::params::format_value(lo, p.unit),
                    planet_editor::params::format_value(hi, p.unit)
                ));
            }
            ui.end_row();
        }
    });
    if let Some(r) = &i.region {
        ui.add_space(6.0);
        region_rows(ui, st, r, ev);
    }
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        let r = ui.button("Fly to");
        st.marks.push(("fly".to_string(), r.rect));
        if r.clicked() {
            ev.push(Event::FlyTo(i.id));
        }
        let r = ui.button("Deselect");
        st.marks.push(("deselect".to_string(), r.rect));
        if r.clicked() {
            ev.push(Event::Deselect);
        }
        let r = ui.add(egui::Button::new(egui::RichText::new("Delete").color(egui::Color32::from_rgb(242, 179, 179))));
        st.marks.push(("delete".to_string(), r.rect));
        if r.clicked() {
            ev.push(Event::Delete);
        }
    });
}

/// The diagnostics line of the item store (AUTH-006): the largest body's item count and the last load time with their limits, empty without one.
pub fn store_line(d: &PanelData) -> String {
    d.store.map_or(String::new(), |w| w.summary())
}

/// The right-hand text of the status bar: the count of edits, the undo depth, where the edits are saved and the window's own status.
pub fn counts_line(d: &PanelData) -> String {
    format!("{} edits · undo {} · {} · {}", d.edit_count, d.undo_depth, d.saved, d.view_status)
}

fn status_bar(ui: &mut egui::Ui, st: &mut PanelState, d: &PanelData, ev: &mut Vec<Event>) {
    ui.horizontal(|ui| {
        let r = ui.add_enabled(d.can_undo, egui::Button::new("Undo  Ctrl+Z"));
        st.marks.push(("undo".to_string(), r.rect));
        if r.clicked() {
            ev.push(Event::Undo);
        }
        let r = ui.add_enabled(d.can_redo, egui::Button::new("Redo  Ctrl+Y"));
        st.marks.push(("redo".to_string(), r.rect));
        if r.clicked() {
            ev.push(Event::Redo);
        }
        let r = ui.add(egui::Button::new("?").selected(st.help));
        st.marks.push(("help".to_string(), r.rect));
        if r.clicked() {
            ev.push(Event::ToggleHelp);
        }
        ui.separator();
        ui.label(if d.status.is_empty() { "Ready" } else { d.status });
        if let Some(c) = &d.cursor {
            ui.separator();
            let text = c.summary();
            let r = if c.over_limit { ui.colored_label(AMBER, text) } else { ui.weak(text) };
            st.marks.push(("cursor-readout".to_string(), r.rect));
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.weak(counts_line(d));
            let store = store_line(d);
            if !store.is_empty() {
                ui.separator();
                ui.weak(store);
            }
        });
    });
}

/// Run the panels in `ui` (the root of an egui pass): the rail and the left panel, the inspector on the layout's side, the status bar.
/// Returns what was asked for; the covered rectangles are in the state.
pub fn show(ui: &mut egui::Ui, st: &mut PanelState, d: &PanelData) -> Vec<Event> {
    let mut ev = Vec::new();
    st.marks.clear();
    st.covered.clear();
    let l = d.layout;
    if l.status_bar {
        let r = egui::Panel::bottom("editor-status").show(ui, |ui| status_bar(ui, st, d, &mut ev));
        st.covered.push(r.response.rect);
    }
    if l.rail_width > 0.0 {
        let r =
            egui::Panel::left("editor-rail").exact_size(l.rail_width.max(110.0)).resizable(false).show(ui, |ui| rail(ui, st, d, &mut ev));
        st.covered.push(r.response.rect);
    }
    if l.inspector_side == Side::Left {
        let r = egui::Panel::left("editor-inspector")
            .exact_size(l.inspector_width)
            .resizable(false)
            .show(ui, |ui| inspector(ui, st, d, &mut ev));
        st.covered.push(r.response.rect);
    }
    let r = egui::Panel::left("editor-left")
        .default_size(l.left_width)
        .size_range(120.0..=800.0)
        .resizable(true)
        .show(ui, |ui| left_panel(ui, st, d, &mut ev));
    st.covered.push(r.response.rect);
    if st.curve_popout {
        let mut keep_open = true;
        let win =
            egui::Window::new("Material Curve Studio").open(&mut keep_open).default_width(520.0).resizable(true).show(ui.ctx(), |ui| {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    curve_studio_tab(ui, st, d, &mut ev);
                });
            });
        if !keep_open {
            st.curve_popout = false;
        }
        if let Some(r) = win {
            st.marks.push(("curves:mat:popout_window".to_string(), r.response.rect));
            st.covered.push(r.response.rect);
        }
    }
    if st.help {
        let r = egui::Window::new("Editor keys").collapsible(false).resizable(false).show(ui.ctx(), |ui| {
            egui::Grid::new("editor-keys").num_columns(2).spacing([16.0, 3.0]).show(ui, |ui| {
                for (key, what) in HELP_KEYS {
                    ui.strong(key);
                    ui.label(what);
                    ui.end_row();
                }
            });
            if ui.button("Close  (F1)").clicked() {
                ev.push(Event::ToggleHelp);
            }
        });
        if let Some(r) = r {
            st.covered.push(r.response.rect);
        }
    }
    if l.inspector_side == Side::Right {
        let r = egui::Panel::right("editor-inspector")
            .exact_size(l.inspector_width)
            .resizable(false)
            .show(ui, |ui| inspector(ui, st, d, &mut ev));
        st.covered.push(r.response.rect);
    }
    ev
}

/// Draw the line or region being drawn: the path through its points, the points, and a thin line to the cursor where the next goes.
pub fn draw_draft(ui: &egui::Ui, draft: &planet_editor::overlay::DraftOverlay, to_points: impl Fn([f64; 2]) -> egui::Pos2) {
    if draft.points.is_empty() {
        return;
    }
    let painter = ui.painter();
    let stroke = egui::Stroke::new(2.5, LIGHT);
    for w in draft.path.windows(2) {
        if let (Some(a), Some(b)) = (w[0], w[1]) {
            painter.line_segment([to_points(a), to_points(b)], stroke);
        }
    }
    if let (Some(Some(last)), Some(cursor)) = (draft.points.last(), draft.rubber) {
        painter.line_segment([to_points(*last), to_points(cursor)], egui::Stroke::new(1.0, LIGHT.gamma_multiply(0.6)));
    }
    for p in draft.points.iter().flatten() {
        painter.circle(to_points(*p), 5.0, AMBER, egui::Stroke::new(1.5, egui::Color32::BLACK));
    }
}

/// Draw the brush tool: the stroke being painted and the ring of the radius under the cursor.
pub fn draw_brush(ui: &egui::Ui, brush: &planet_editor::overlay::BrushOverlay, to_points: impl Fn([f64; 2]) -> egui::Pos2) {
    let painter = ui.painter();
    for w in brush.path.windows(2) {
        if let (Some(a), Some(b)) = (w[0], w[1]) {
            painter.line_segment([to_points(a), to_points(b)], egui::Stroke::new(2.5, AMBER));
        }
    }
    let n = brush.ring.len();
    for k in 0..n {
        if let (Some(a), Some(b)) = (brush.ring[k], brush.ring[(k + 1) % n]) {
            painter.line_segment([to_points(a), to_points(b)], egui::Stroke::new(1.5, LIGHT));
        }
    }
}

/// Draw the 3D viewport ruler overlay: surface transect segments (amber above `ADR 0091` 45°), A/B endpoints,
/// callout label, and chart hover scrub marker (`VIEW-076`).
pub fn draw_ruler(ui: &egui::Ui, r: &planet_editor::ruler::RulerOverlay, to_points: impl Fn([f64; 2]) -> egui::Pos2) {
    let painter = ui.painter();
    let width = if r.is_rubber_band { 1.8 } else { 2.6 };
    let alpha = if r.is_rubber_band { 0.7 } else { 1.0 };
    for seg in &r.segments {
        let base = if seg.over_limit { AMBER } else { TEAL };
        painter.line_segment([to_points(seg.a), to_points(seg.b)], egui::Stroke::new(width, base.gamma_multiply(alpha)));
    }
    if let Some(a) = r.start.map(&to_points) {
        painter.circle(a, 5.5, TEAL, egui::Stroke::new(1.5, egui::Color32::BLACK));
        painter.text(a + egui::vec2(0.0, -10.0), egui::Align2::CENTER_BOTTOM, "A", egui::FontId::proportional(12.0), LIGHT);
    }
    if let Some(b) = r.end.map(&to_points) {
        painter.circle(b, 5.5, AMBER, egui::Stroke::new(1.5, egui::Color32::BLACK));
        painter.text(b + egui::vec2(0.0, -10.0), egui::Align2::CENTER_BOTTOM, "B", egui::FontId::proportional(12.0), LIGHT);
    }
    if let (Some(mid), Some(label)) = (r.midpoint.map(&to_points), r.label.as_deref()) {
        let at = mid + egui::vec2(0.0, -16.0);
        let text = painter.text(at, egui::Align2::CENTER_BOTTOM, label, egui::FontId::proportional(12.5), LIGHT);
        painter.rect_filled(text.expand(3.0), 3.0, egui::Color32::from_black_alpha(190));
        painter.text(at, egui::Align2::CENTER_BOTTOM, label, egui::FontId::proportional(12.5), LIGHT);
    }
    if let Some(scrub) = r.scrub.map(&to_points) {
        painter.circle(scrub, 5.0, LIGHT, egui::Stroke::new(1.5, egui::Color32::BLACK));
    }
}

/// The level-1 preview over the planet (VIEW-067): the trunk rivers as lines coloured by the watershed they drain to (the lines the edit changed thicker and brighter, the big rivers thicker),
/// and a label marking it as a preview that is not committed.
pub fn draw_preview_overlay(ui: &egui::Ui, p: &planet_editor::preview_overlay::PreviewOverlay, to_points: impl Fn([f64; 2]) -> egui::Pos2) {
    let painter = ui.painter();
    let heavy = p.lines.len() / 10;
    for (k, l) in p.lines.iter().enumerate() {
        let hue = planet_editor::preview_overlay::watershed_hue(l.watershed) / 360.0;
        let colour: egui::Color32 = egui::ecolor::Hsva::new(hue, 0.65, 0.95, 1.0).into();
        let width = if k < heavy { 2.4 } else { 1.1 };
        let (width, strength) = if l.changed { (width + 0.8, 1.0) } else { (width, 0.7) };
        painter.line_segment([to_points(l.a), to_points(l.b)], egui::Stroke::new(width, colour.gamma_multiply(strength)));
    }
    let at = ui.max_rect().left_top() + egui::vec2(14.0, 52.0);
    let text = painter.text(at, egui::Align2::LEFT_TOP, &p.label, egui::FontId::proportional(13.0), LIGHT);
    painter.rect_filled(text.expand(3.0), 3.0, egui::Color32::from_black_alpha(190));
    painter.text(at, egui::Align2::LEFT_TOP, &p.label, egui::FontId::proportional(13.0), LIGHT);
}

/// The Regions section of the Sites tab (VIEW-077): collapsible header with status badges, state filter chips, placement, resize, move, fly-to, delete, and open.
fn regions_section(ui: &mut egui::Ui, st: &mut PanelState, d: &PanelData, ev: &mut Vec<Event>, query: &str, collapsible: bool) {
    use planet_cache::regions_file::{RegionState, MAX_TILES, MIN_TILES};
    let r = d.regions;
    let ready_n = r.rows.iter().filter(|row| row.state == RegionState::Ready).count();
    let stale_n = r.rows.iter().filter(|row| row.state == RegionState::Stale).count();
    let unbaked_n = r.rows.iter().filter(|row| row.state == RegionState::Unbaked).count();

    let mut open = st.sites_open_regions;
    let show = sites_section_header(ui, st, "regions", "Regions", &mut open, collapsible, |ui| {
        if r.rows.is_empty() {
            ui.weak("0");
        } else {
            if ready_n > 0 {
                ui.colored_label(GREEN, format!("{ready_n} ready"));
            }
            if stale_n > 0 {
                ui.colored_label(AMBER, format!("{stale_n} stale"));
            }
            if unbaked_n > 0 {
                ui.weak(format!("{unbaked_n} unbaked"));
            }
        }
    });
    st.sites_open_regions = open;
    if !show {
        return;
    }

    ui.label(egui::RichText::new(&r.where_label).small().weak());
    if !r.has_file {
        return;
    }
    ui.horizontal(|ui| {
        let nr = ui.add(egui::TextEdit::singleline(&mut st.region_name).hint_text("Box name (optional)").desired_width(120.0));
        st.marks.push(("region:new-name".to_string(), nr.rect));
        let place = ui.button("Place");
        st.marks.push(("region:place".to_string(), place.rect));
        if place.clicked() {
            ev.push(Event::PlaceRegion { name: std::mem::take(&mut st.region_name) });
        }
    });
    ui.horizontal(|ui| {
        ui.label("new box");
        for (axis, value) in [("w", r.size.0), ("h", r.size.1)] {
            let less = ui.small_button(format!("{axis}-"));
            st.marks.push((format!("region:size:{axis}-"), less.rect));
            ui.monospace(format!("{axis} {value}"));
            let more = ui.small_button(format!("{axis}+"));
            st.marks.push((format!("region:size:{axis}+"), more.rect));
            let step = if less.clicked() {
                -1
            } else if more.clicked() {
                1
            } else {
                0
            };
            if step != 0 {
                let v = (value as i64 + step).clamp(i64::from(MIN_TILES), i64::from(MAX_TILES)) as u32;
                if v == value {
                    continue;
                }
                let (width, height) = if axis == "w" { (v, r.size.1) } else { (r.size.0, v) };
                ev.push(Event::RegionSize { width, height });
            }
        }
        ui.weak("L tiles");
    });
    if let Some(p) = &r.placing {
        ui.colored_label(AMBER, p);
    }
    if r.rows.is_empty() {
        ui.weak("No region boxes yet.");
    } else {
        ui.horizontal_wrapped(|ui| {
            let filters = [
                (RegionStateFilter::All, "all", format!("All ({})", r.rows.len())),
                (RegionStateFilter::Ready, "ready", format!("Ready ({ready_n})")),
                (RegionStateFilter::Stale, "stale", format!("Stale ({stale_n})")),
                (RegionStateFilter::Unbaked, "unbaked", format!("Unbaked ({unbaked_n})")),
            ];
            for (flt, key, label) in filters {
                let resp = ui.selectable_value(&mut st.region_filter, flt, label);
                st.marks.push((format!("region:filter:{key}"), resp.rect));
            }
        });
    }
    let filtered_rows: Vec<&crate::regionedit::RegionRow> = r
        .rows
        .iter()
        .filter(|row| {
            let state_ok = match st.region_filter {
                RegionStateFilter::All => true,
                RegionStateFilter::Ready => row.state == RegionState::Ready,
                RegionStateFilter::Stale => row.state == RegionState::Stale,
                RegionStateFilter::Unbaked => row.state == RegionState::Unbaked,
            };
            if !state_ok {
                return false;
            }
            let state_word = match row.state {
                RegionState::Ready => "ready",
                RegionState::Stale => "stale",
                RegionState::Unbaked => "unbaked",
            };
            let face_text = format!("face {}", row.face);
            sites_query_matches(query, &[&row.name, &row.tiles, &face_text, state_word])
        })
        .collect();
    if !r.rows.is_empty() && filtered_rows.is_empty() {
        ui.weak("No region box matches the filter.");
    }
    for row in filtered_rows {
        ui.push_id(&row.name, |ui| {
            ui.group(|ui| {
                ui.horizontal_wrapped(|ui| {
                    let name = ui.selectable_label(row.selected, egui::RichText::new(&row.name).strong());
                    st.marks.push((format!("region:select:{}", row.name), name.rect));
                    if name.clicked() {
                        ev.push(Event::SelectRegion(row.name.clone()));
                    }
                    let (badge, colour) = match row.state {
                        RegionState::Ready => ("ready", GREEN),
                        RegionState::Stale => ("stale", AMBER),
                        RegionState::Unbaked => ("unbaked", LIGHT),
                    };
                    let b = ui.colored_label(colour, badge);
                    st.marks.push((format!("region:state:{}", row.name), b.rect));
                    ui.weak(format!("face {}  {}x{}  {}", row.face, row.width, row.height, row.tiles));
                });
                ui.horizontal_wrapped(|ui| {
                    for (label, w, h) in [("w-", -1, 0), ("w+", 1, 0), ("h-", 0, -1), ("h+", 0, 1)] {
                        let b = ui.small_button(label);
                        st.marks.push((format!("region:{label}:{}", row.name), b.rect));
                        if b.clicked() {
                            ev.push(Event::ResizeRegion {
                                name: row.name.clone(),
                                width: (row.width as i64 + w).max(0) as u32,
                                height: (row.height as i64 + h).max(0) as u32,
                            });
                        }
                    }
                    let fly = ui.button("Fly to");
                    st.marks.push((format!("region:fly:{}", row.name), fly.rect));
                    if fly.clicked() {
                        ev.push(Event::FlyToRegion(row.name.clone()));
                    }
                    if let Some(fp) = d.world.regions_summary.footprints.iter().find(|f| f.name == row.name) {
                        let zoom = ui.button("Zoom 2D").on_hover_text("Open World Explorer zoomed 128×128 onto this region box");
                        st.marks.push((format!("world:regions:zoom:{}", row.name), zoom.rect));
                        if zoom.clicked() {
                            st.world_section = WorldSection::Explorer;
                            ev.push(Event::WorldSetViewport(fp.viewport));
                        }
                    }
                    let mv = ui.button("Move");
                    st.marks.push((format!("region:move:{}", row.name), mv.rect));
                    if mv.clicked() {
                        ev.push(Event::MoveRegion(row.name.clone()));
                    }
                    let del = ui.add(egui::Button::new(egui::RichText::new("Delete").color(egui::Color32::from_rgb(242, 179, 179))));
                    st.marks.push((format!("region:delete:{}", row.name), del.rect));
                    if del.clicked() {
                        ev.push(Event::DeleteRegion(row.name.clone()));
                    }
                    if row.state == RegionState::Ready {
                        let open = ui.button("Open");
                        st.marks.push((format!("region:open:{}", row.name), open.rect));
                        if open.clicked() {
                            // The command goes to the clipboard, as the status says (VIEW-077).
                            if let Some(cmd) = &row.open_command {
                                ui.ctx().copy_text(cmd.clone());
                            }
                            ev.push(Event::OpenRegion(row.name.clone()));
                        }
                    }
                });
            });
        });
    }
    if let Some(cmd) = &r.open_command {
        ui.horizontal_wrapped(|ui| {
            let copy = ui.small_button("Copy");
            st.marks.push(("region:copy".to_string(), copy.rect));
            if copy.clicked() {
                ui.ctx().copy_text(cmd.clone());
            }
            ui.label(egui::RichText::new(cmd).monospace().small());
        });
    }
}

/// Draw the region boxes, the placement box and the face-edge margin on the ground (VIEW-077).
pub fn draw_regions(ui: &egui::Ui, lines: &[crate::regionedit::RegionLine], to_points: impl Fn([f64; 2]) -> egui::Pos2) {
    use crate::regionedit::LineKind;
    use planet_cache::regions_file::RegionState;
    let painter = ui.painter();
    for l in lines {
        let stroke = match l.kind {
            LineKind::Box { state, selected } => {
                let colour = match state {
                    RegionState::Ready => GREEN,
                    RegionState::Stale => AMBER,
                    RegionState::Unbaked => LIGHT,
                };
                egui::Stroke::new(if selected { 3.0 } else { 1.8 }, colour)
            }
            LineKind::Preview { ok } => {
                egui::Stroke::new(2.2, if ok { egui::Color32::from_rgb(110, 220, 240) } else { egui::Color32::from_rgb(240, 90, 90) })
            }
            LineKind::Margin => egui::Stroke::new(1.2, egui::Color32::from_gray(150).gamma_multiply(0.8)),
        };
        let n = l.points.len();
        for k in 0..n {
            if let (Some(a), Some(b)) = (l.points[k], l.points[(k + 1) % n]) {
                painter.line_segment([to_points(a), to_points(b)], stroke);
            }
        }
    }
}

/// Draw the outlines, the names and the handles over the planet. `to_points` turns the overlay's pixels into points (the window's scale).
pub fn draw_overlay(ui: &egui::Ui, items: &[OverlayItem], to_points: impl Fn([f64; 2]) -> egui::Pos2) {
    let painter = ui.painter();
    for o in items {
        let colour = kind_color(&o.kind);
        let (width, strength) = if o.selected {
            (2.5_f32, 1.0_f32)
        } else if o.hovered {
            (2.5, 0.9)
        } else {
            (1.5, 0.67)
        };
        let stroke = egui::Stroke::new(width, colour.gamma_multiply(strength));
        let pts: Vec<Option<egui::Pos2>> = o.outline.iter().map(|p| p.map(&to_points)).collect();
        // A ring around a stamp is convex and filled when selected; a line or a region is a path (a region may be concave: no fill).
        let is_path = matches!(o.kind.as_str(), "ridge" | "channel" | "region");
        if pts.iter().all(Option::is_some) && o.selected && !is_path {
            let ring: Vec<egui::Pos2> = pts.iter().flatten().copied().collect();
            painter.add(egui::Shape::convex_polygon(ring, colour.gamma_multiply(0.18), stroke));
        } else {
            let segments = if o.closed { pts.len() } else { pts.len().saturating_sub(1) };
            for k in 0..segments {
                if let (Some(a), Some(b)) = (pts[k], pts[(k + 1) % pts.len()]) {
                    painter.line_segment([a, b], stroke);
                }
            }
        }
        if o.selected || o.hovered {
            if let Some(c) = o.centre.map(&to_points) {
                let galley_pos = c + egui::vec2(0.0, -16.0);
                let text = painter.text(galley_pos, egui::Align2::CENTER_BOTTOM, &o.label, egui::FontId::proportional(13.0), LIGHT);
                painter.rect_filled(text.expand(3.0), 3.0, egui::Color32::from_black_alpha(190));
                painter.text(galley_pos, egui::Align2::CENTER_BOTTOM, &o.label, egui::FontId::proportional(13.0), LIGHT);
            }
        }
        if o.selected {
            let at = |h: Handle| o.handles.iter().find(|(x, _)| *x == h).and_then(|(_, p)| p.map(&to_points));
            if let (Some(a), Some(b)) = (at(Handle::Move), at(Handle::Height)) {
                painter.line_segment([a, b], egui::Stroke::new(1.0, LIGHT.gamma_multiply(0.7)));
            }
            for (h, p) in &o.handles {
                let Some(p) = p.map(&to_points) else { continue };
                match h {
                    Handle::Move => {
                        painter.circle(p, 6.0, AMBER, egui::Stroke::new(1.5, egui::Color32::BLACK));
                    }
                    Handle::Radius => {
                        painter.rect_filled(egui::Rect::from_center_size(p, egui::vec2(11.0, 11.0)), 1.0, LIGHT);
                    }
                    Handle::Height => {
                        painter.circle(p, 5.5, LIGHT, egui::Stroke::new(1.5, egui::Color32::BLACK));
                    }
                    Handle::Point(_) => {
                        painter.circle(p, 5.0, AMBER, egui::Stroke::new(1.5, egui::Color32::BLACK));
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event as Raw, Modifiers, PointerButton, Pos2};
    use planet_core::Vec3;
    use planet_editor::commands::Editor;
    use planet_editor::ids::{FixedClock, IdMaker, SeededEntropy};
    use planet_editor::overlay::OverlayItem;
    use planet_editor::session::Session;
    use planet_world_def::item_store::MemoryStore;
    use planet_world_def::{BodyId, WorldDefinition};

    const R: f64 = 6_371_000.0;
    const SIZE: (f32, f32) = (1920.0, 1080.0);

    /// A session with two stamps, the hill selected.
    struct Fixture {
        s: Session<MemoryStore>,
        ids: Vec<ItemId>,
        cam: Vec3,
    }

    fn fixture() -> Fixture {
        let ids = IdMaker::new(Box::new(FixedClock(1_760_000_000_000)), Box::new(SeededEntropy(3)));
        let mut s = Session::new(Editor::new(WorldDefinition::single_planet(R, 7), MemoryStore::new(), ids, 4, 2), BodyId::PLANET, R);
        let dir = |lat: f64, lon: f64| {
            let (la, lo) = (lat.to_radians(), lon.to_radians());
            Vec3::from_lat_lon(la, lo)
        };
        let (a, _) = s.place("hill", dir(47.2, 8.55)).unwrap();
        let (b, _) = s.place("crater", dir(47.3, 8.6)).unwrap();
        s.select(a);
        Fixture { s, ids: vec![a, b], cam: dir(47.2, 8.55) * (R + 2_400.0) }
    }

    struct Rig {
        ctx: egui::Context,
        st: PanelState,
        t: f64,
        /// The texts the panels put on the clipboard.
        copied: Vec<String>,
    }

    impl Rig {
        fn new(layout: &Layout) -> Rig {
            let ctx = egui::Context::default();
            ctx.set_fonts(crate::ui::fonts());
            Rig { ctx, st: PanelState::new(layout), t: 0.0, copied: Vec::new() }
        }

        fn pass(&mut self, d: &PanelData, events: Vec<egui::Event>) -> Vec<Event> {
            self.t += 0.05;
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, egui::vec2(SIZE.0, SIZE.1))),
                time: Some(self.t),
                events,
                ..Default::default()
            };
            let st = &mut self.st;
            let mut got = Vec::new();
            let mut out = self.ctx.run_ui(input, |ui| got = show(ui, st, d));
            out.textures_delta.clear();
            for c in &out.platform_output.commands {
                if let egui::OutputCommand::CopyText(t) = c {
                    self.copied.push(t.clone());
                }
            }
            got
        }

        fn settle(&mut self, d: &PanelData) {
            for _ in 0..4 {
                self.pass(d, vec![]);
            }
        }

        /// A press and a release at `p`, in separate passes; the events of all of them.
        fn click(&mut self, d: &PanelData, p: Pos2) -> Vec<Event> {
            let button = |down| Raw::PointerButton { pos: p, button: PointerButton::Primary, pressed: down, modifiers: Modifiers::NONE };
            let mut all = self.pass(d, vec![Raw::PointerMoved(p)]);
            all.extend(self.pass(d, vec![button(true)]));
            all.extend(self.pass(d, vec![button(false)]));
            all.extend(self.pass(d, vec![]));
            all
        }

        fn mark(&self, name: &str) -> Pos2 {
            self.st
                .mark(name)
                .unwrap_or_else(|| panic!("no widget '{name}' in {:?}", self.st.marks.iter().map(|m| &m.0).collect::<Vec<_>>()))
                .center()
        }
    }

    struct Held {
        layout: Layout,
        tool: Tool,
        near: Vec<Row>,
        found: Vec<Row>,
        groups: Vec<LayerGroup>,
        chain: Vec<Row>,
        problems: Vec<planet_editor::problems::Problem>,
        inspector: Option<Inspector>,
        selected: Option<ItemId>,
        can_undo: bool,
        brush: Option<planet_editor::session::BrushSettings>,
        sites: SitesView,
        regions: crate::regionedit::RegionsView,
        cursor: Option<planet_editor::ruler::CursorReadout>,
        ruler: Option<planet_editor::ruler::TransectProfile>,
        ruler_rubber: bool,
        materials: MaterialsView,
        world: WorldView,
    }

    fn held(f: &Fixture, layout: Layout) -> Held {
        Held {
            layout,
            tool: Tool::Select,
            near: f.s.near(&f.ids, f.cam),
            found: f.s.search("crater", None, f.cam),
            groups: f.s.layer_groups(f.cam),
            chain: f.s.chain(f.cam),
            problems: Vec::new(),
            inspector: f.s.inspector(f.cam),
            selected: f.s.selected(),
            can_undo: true,
            brush: None,
            sites: SitesView::default(),
            regions: crate::regionedit::RegionsView::default(),
            cursor: None,
            ruler: None,
            ruler_rubber: false,
            materials: MaterialsView::default(),
            world: WorldView::default(),
        }
    }

    fn data(h: &Held) -> PanelData<'_> {
        PanelData {
            layout: &h.layout,
            tool: &h.tool,
            brush: h.brush,
            selected: h.selected,
            near: &h.near,
            found: &h.found,
            groups: &h.groups,
            chain: &h.chain,
            problems: &h.problems,
            hidden: &[],
            inspector: h.inspector.as_ref(),
            can_undo: h.can_undo,
            can_redo: false,
            undo_depth: 2,
            status: "Hill 1 placed",
            edit_count: 2,
            saved: "not saved",
            view_status: "",
            keys: &[],
            store: None,
            sites: &h.sites,
            regions: &h.regions,
            cursor: h.cursor,
            ruler: h.ruler.as_ref(),
            ruler_rubber: h.ruler_rubber,
            materials: &h.materials,
            world: &h.world,
        }
    }

    // spec: AUTH-006
    #[test]
    fn the_status_bar_has_a_store_line_with_both_values_only_when_the_editor_has_a_store() {
        let f = fixture();
        let h = held(&f, Layout::default());
        assert_eq!(store_line(&data(&h)), "", "no editor, no line");
        let mut w = planet_editor::store_watch::StoreWatch::default();
        w.record_load(planet_world_def::BodyId(0), 20_001, std::time::Duration::from_millis(2_100));
        let d = PanelData { store: Some(&w), ..data(&h) };
        let line = store_line(&d);
        assert!(
            line.contains("20001 items (limit 20000)") && line.contains("last load 2100 ms (limit 2000 ms)") && line.contains("REVISIT"),
            "{line}"
        );
    }

    // spec: VIEW-021
    #[test]
    fn the_panels_sit_where_the_layout_says_and_the_pointer_over_one_is_covered() {
        let f = fixture();
        let layout = Layout::default();
        let h = held(&f, layout.clone());
        let mut rig = Rig::new(&layout);
        rig.settle(&data(&h));
        assert_eq!(rig.st.covered.len(), 4, "status bar, rail, left panel, inspector");
        let right =
            rig.st.covered.iter().find(|r| (r.max.x - SIZE.0).abs() < 1.0 && r.width() < 500.0).expect("the inspector is on the right");
        assert!((right.width() - layout.inspector_width).abs() < 2.0, "{right:?}");
        let left = rig.st.covered.iter().find(|r| (r.width() - layout.left_width).abs() < 2.0).expect("the left panel has its width");
        assert!(rig.st.covers(left.center()) && rig.st.covers(right.center()));
        assert!(!rig.st.covers(Pos2::new(SIZE.0 / 2.0, SIZE.1 / 2.0)), "the middle of the window is the planet's");
        // Another layout: the inspector on the left, no rail, no status bar, one tab.
        let l2 = Layout::from_toml("inspector_side = \"left\"\nrail_width = 0\nstatus_bar = false\nleft_width = 360\ntabs = [\"graph\"]\n")
            .unwrap();
        let h2 = held(&f, l2.clone());
        let mut rig2 = Rig::new(&l2);
        rig2.settle(&data(&h2));
        assert_eq!(rig2.st.covered.len(), 2);
        assert!(rig2.st.mark("tool:Select  [1]").is_none() && rig2.st.mark("undo").is_none(), "no rail, no status bar");
        assert!(rig2.st.covered.iter().any(|r| r.min.x < 1.0), "a panel at the left edge");
        assert!(rig2.st.covered.iter().all(|r| r.max.x < 800.0), "nothing on the right");
        assert_eq!(rig2.st.tab, Tab::Graph, "the first tab of the layout");
        assert!(rig2.st.mark("tab:near").is_none());
    }

    // spec: VIEW-034
    #[test]
    fn a_text_field_keeps_the_keyboard_until_it_is_let_go_of_and_then_the_keys_are_the_cameras() {
        let f = fixture();
        let layout = Layout::default();
        let h = held(&f, layout.clone());
        let mut rig = Rig::new(&layout);
        rig.settle(&data(&h));
        // A click into the name field gives it the keyboard; a button does not.
        let p = rig.mark("fly");
        rig.click(&data(&h), p);
        assert!(!rig.ctx.egui_wants_keyboard_input(), "a button takes no keyboard focus");
        let p = rig.mark("name");
        rig.click(&data(&h), p);
        assert!(rig.ctx.egui_wants_keyboard_input(), "a text field keeps the focus after the click");
        // What the window does when the pointer is captured for looking around (`Ui::release_keyboard_focus` calls this).
        crate::ui::release_focus(&rig.ctx);
        rig.settle(&data(&h));
        assert!(!rig.ctx.egui_wants_keyboard_input(), "the focus is gone: the movement keys are the camera's");
    }

    // spec: VIEW-033
    #[test]
    fn a_region_in_the_inspector_has_a_surface_type_and_a_mask_and_the_mask_asks_for_a_layer_to_clip() {
        let f = fixture();
        let layout = Layout::default();
        let mut h = held(&f, layout.clone());
        let rows = |clips: bool, layer: Option<&str>| planet_editor::params::RegionRows {
            surface_names: vec!["rock", "sand", "grass"],
            surface_type: 1,
            clips_inside: clips,
            mask_layer: layer.map(String::from),
            layers: vec!["stamps".to_string(), "water".to_string()],
        };
        h.inspector.as_mut().unwrap().region = Some(rows(false, None));
        let mut rig = Rig::new(&layout);
        rig.settle(&data(&h));
        assert!(rig.st.mark("surface-type").is_some() && rig.st.mark("mask-inside").is_some());
        assert!(rig.st.mark("badge:inspector:live").is_some(), "mode-0 region displays Live badge");
        assert!(rig.st.mark("mask-layer").is_none(), "no layer to choose while it clips nothing");
        // Switching the mask on picks the first other layer.
        let p = rig.mark("mask-inside");
        assert_eq!(rig.click(&data(&h), p), vec![Event::Mask { inside: true, layer: Some("stamps".into()) }]);
        // Clipping: the layer chooser shows, and switching it off asks for labelling only.
        h.inspector.as_mut().unwrap().region = Some(rows(true, Some("water")));
        rig.settle(&data(&h));
        assert!(rig.st.mark("mask-layer").is_some());
        assert!(rig.st.mark("badge:inspector:tile_reload").is_some(), "mode-2 clipping region displays Tile Reload badge");
        let p = rig.mark("mask-inside");
        assert_eq!(rig.click(&data(&h), p), vec![Event::Mask { inside: false, layer: Some("water".into()) }]);
        // The surface type combo opens on a click and offers every type.
        let p = rig.mark("surface-type");
        rig.click(&data(&h), p);
        assert!(
            ["rock", "sand", "grass"].iter().all(|n| rig.st.mark(&format!("surface:{n}")).is_some()),
            "{:?}",
            rig.st.marks.iter().map(|m| &m.0).collect::<Vec<_>>()
        );
        let p = rig.mark("surface:grass");
        assert_eq!(rig.click(&data(&h), p), vec![Event::SurfaceType(2)]);
    }

    // spec: VIEW-033
    #[test]
    fn the_mask_label_says_what_the_stage_does_the_edits_are_removed_inside_the_outline_and_stay_outside_it() {
        use planet_core::Vec3;
        use planet_generators::height::{HeightField, Reference};
        use planet_generators::stamp::{ItemReader, StampStage};
        use planet_world_def::stamp::{Stamp, StampKind};
        use planet_world_def::{BodyId, ItemSpec, WorldDefinition};
        const R: f64 = 6_371_000.0;
        let unit = |lat: f64, lon: f64| {
            let (la, lo) = (lat.to_radians(), lon.to_radians());
            Vec3::from_lat_lon(la, lo)
        };
        // A hill of the layer "stamps" reaches across a square region of mode 2 that names "stamps".
        let centre = unit(20.0, 30.0);
        let hill = ItemSpec {
            id: 1,
            layer: "stamps".into(),
            priority: 0,
            dir: centre,
            content_hash: 0,
            reach_m: 6_000.0,
            max_delta_m: 50.0,
            stamp: None,
        }
        .with_stamp(Stamp::new(StampKind::Hill, [50.0, 0.0, 0.0]));
        let corners: Vec<Vec3> =
            [(19.98, 29.98), (19.98, 30.02), (20.02, 30.02), (20.02, 29.98)].iter().map(|(a, b)| unit(*a, *b)).collect();
        let region = ItemSpec {
            id: 2,
            layer: "stamps".into(),
            priority: 0,
            dir: corners[0],
            content_hash: 0,
            reach_m: 8_000.0,
            max_delta_m: 0.0,
            stamp: None,
        }
        .with_stamp(Stamp::new(StampKind::Region, [2.0, 2.0, 0.0]).with_points(&corners));
        let mut def = WorldDefinition::single_planet(R, 1);
        def.put_item_spec(BodyId::PLANET, hill).unwrap();
        def.put_item_spec(BodyId::PLANET, region).unwrap();
        let def = std::sync::Arc::new(def);
        let stage =
            StampStage::new(std::sync::Arc::new(Reference(1)), def as std::sync::Arc<dyn ItemReader>, BodyId::PLANET, "stamps", 0, 3)
                .unwrap();
        let base = Reference(1);
        let inside = unit(20.0, 30.0);
        let outside = unit(20.0, 30.04);
        assert_eq!(stage.height(inside).to_bits(), base.height(inside).to_bits(), "inside the outline the layer's edit is removed");
        assert!(stage.height(outside) > base.height(outside) + 1.0, "outside it the edit stays");
        // The words say so: removes, inside, stay, outside; and nothing that reads as keeping the edits inside.
        let (label, hint) = (planet_editor::params::MASK_CUT_LABEL.to_lowercase(), planet_editor::params::MASK_CUT_HINT.to_lowercase());
        assert!(label.contains("removes") && label.contains("inside"), "{label}");
        assert!(hint.contains("cut away inside") && hint.contains("stay outside"), "{hint}");
        for wrong in ["only inside the outline", "clips another layer", "keeps the edits inside"] {
            assert!(!label.contains(wrong) && !hint.replace("keeping them only inside is not offered yet", "").contains(wrong), "{wrong}");
        }
    }

    // spec: VIEW-043
    #[test]
    fn an_item_over_the_brush_slope_limit_wears_the_warning_in_its_row_and_in_the_inspector() {
        let f = fixture();
        let layout = Layout::default();
        let mut h = held(&f, layout.clone());
        let mut rig = Rig::new(&layout);
        rig.settle(&data(&h));
        assert!(rig.st.marks.iter().all(|m| !m.0.starts_with("steep")), "no warning on an item within the limit");
        let label = h.near[0].label.clone();
        h.near[0].steep = true;
        h.inspector.as_mut().unwrap().warning = Some(planet_editor::slope::WARNING.to_string());
        rig.settle(&data(&h));
        assert!(rig.st.mark(&format!("steep:{label}")).is_some(), "the row carries the warning");
        assert!(rig.st.mark("steep-warning").is_some(), "the inspector carries it");
    }

    // spec: VIEW-057
    #[test]
    fn the_keys_tab_lists_every_key_the_editor_accepts_by_group_with_its_state() {
        use planet_frame::keytable::{rows, Group};
        let f = fixture();
        let layout = Layout::default();
        assert_eq!(layout.tabs.last(), Some(&Tab::Keys), "the tab is last in the default layout");
        let h = held(&f, layout.clone());
        let mut viewer = planet_frame::viewer::ViewerState::new(0, 3, 0, true);
        viewer.lit = true;
        let listed = rows(true, &viewer, None);
        assert!(
            !listed.is_empty() && Group::ALL.iter().all(|g| listed.iter().any(|r| r.group == *g)),
            "every group has keys in the editor mode"
        );
        let mut rig = Rig::new(&layout);
        // Without rows the tab says so; with the window's rows every key is listed once, and a key with a state shows it.
        rig.settle(&data(&h));
        rig.click(&data(&h), rig.mark("tab:keys"));
        assert_eq!(rig.st.tab, Tab::Keys);
        assert!(rig.st.marks.iter().all(|m| !m.0.starts_with("key:")));
        rig.settle(&PanelData { keys: &listed, ..data(&h) });
        for r in &listed {
            assert!(rig.st.mark(&format!("key:{}", r.label)).is_some(), "the key {} is listed", r.label);
        }
        assert_eq!(rig.st.marks.iter().filter(|m| m.0.starts_with("key:")).count(), listed.len(), "each key once");
        assert!(listed.iter().any(|r| r.state.is_some()), "some keys carry a state");
    }

    // spec: VIEW-047
    #[test]
    fn the_problems_tab_lists_each_flagged_edit_with_what_is_wrong_and_asks_for_fly_to_the_fixes_and_delete() {
        use planet_editor::problems::{Issue, Problem};
        let f = fixture();
        let layout = Layout::default();
        assert!(layout.tabs.contains(&Tab::Problems), "the tab is in the default layout");
        let mut h = held(&f, layout.clone());
        let mut rig = Rig::new(&layout);
        // No problem: the tab says so and has no row.
        rig.settle(&data(&h));
        rig.click(&data(&h), rig.mark("tab:problems"));
        assert_eq!(rig.st.tab, Tab::Problems);
        assert!(rig.st.marks.iter().all(|m| !m.0.starts_with("problem:")));
        // Two problems: a brush that is steep and stacked (both fixes), an edit near capped tiles (no fix but fly to and delete).
        let (a, b) = (h.near[0].clone(), h.near[1].clone());
        h.problems = vec![
            Problem {
                row: a.clone(),
                issues: vec![Issue::TooSteep, Issue::Stacked { depth: 9, strokes: 12 }],
                can_reduce: true,
                can_merge: true,
            },
            Problem { row: b.clone(), issues: vec![Issue::TilesCapped], can_reduce: false, can_merge: false },
        ];
        rig.settle(&data(&h));
        for r in [&a, &b] {
            for name in ["problem", "issue", "fly", "reduce", "merge", "delete"] {
                assert!(rig.st.mark(&format!("{name}:{}", r.label)).is_some(), "{name}:{}", r.label);
            }
        }
        // Each button asks for its event.
        let ev = rig.click(&data(&h), rig.mark(&format!("fly:{}", b.label)));
        assert_eq!(ev, vec![Event::FlyTo(b.id)]);
        let ev = rig.click(&data(&h), rig.mark(&format!("reduce:{}", a.label)));
        assert_eq!(ev, vec![Event::Reduce(a.id)]);
        let ev = rig.click(&data(&h), rig.mark(&format!("merge:{}", a.label)));
        assert_eq!(ev, vec![Event::Merge(a.id)]);
        let ev = rig.click(&data(&h), rig.mark(&format!("delete:{}", b.label)));
        assert_eq!(ev, vec![Event::DeleteItem(b.id)]);
        let ev = rig.click(&data(&h), rig.mark(&format!("problem:{}", a.label)));
        assert_eq!(ev, vec![Event::Select(a.id)]);
        // A fix that does not apply is disabled: clicking it asks for nothing.
        assert!(rig.click(&data(&h), rig.mark(&format!("reduce:{}", b.label))).is_empty());
        assert!(rig.click(&data(&h), rig.mark(&format!("merge:{}", b.label))).is_empty());
    }

    // spec: VIEW-031
    #[test]
    fn the_rail_has_the_line_and_region_tools_and_the_question_mark_opens_the_list_of_keys() {
        let f = fixture();
        let layout = Layout::default();
        let h = held(&f, layout.clone());
        let mut rig = Rig::new(&layout);
        rig.settle(&data(&h));
        // The rail: ridge [5], channel [6], region [7] pick their tools.
        for (label, tool) in [
            ("tool:Ridge (draw)  [5]", Tool::Line("ridge".into())),
            ("tool:Channel (draw)  [6]", Tool::Line("channel".into())),
            ("tool:Region (draw)  [7]", Tool::Region),
        ] {
            let p = rig.mark(label);
            assert_eq!(rig.click(&data(&h), p), vec![Event::Tool(tool)], "{label}");
        }
        // The question mark asks for the list; shown, it covers a rectangle and its close button asks to hide it.
        let covered = rig.st.covered.len();
        let p = rig.mark("help");
        assert_eq!(rig.click(&data(&h), p), vec![Event::ToggleHelp]);
        rig.st.help = true;
        rig.settle(&data(&h));
        assert_eq!(rig.st.covered.len(), covered + 1, "the key list covers part of the window");
        assert_eq!(HELP_KEYS.len(), 18);
        assert!(HELP_KEYS.iter().any(|(k, w)| *k == "Enter" && w.contains("finish")));
        assert!(HELP_KEYS.iter().any(|(k, _)| *k == "Shift + click") && HELP_KEYS.iter().any(|(k, _)| *k == "Ctrl + click"));
    }

    // spec: VIEW-021
    #[test]
    fn the_rail_picks_a_tool_and_the_tabs_switch_without_asking_for_anything() {
        let f = fixture();
        let layout = Layout::default();
        let h = held(&f, layout.clone());
        let mut rig = Rig::new(&layout);
        rig.settle(&data(&h));
        let ev = rig.click(&data(&h), rig.mark("tool:Crater  [2]"));
        assert_eq!(ev, vec![Event::Tool(Tool::Stamp("crater".into()))]);
        let ev = rig.click(&data(&h), rig.mark("tool:Select  [1]"));
        assert_eq!(ev, vec![Event::Tool(Tool::Select)]);
        let ev = rig.click(&data(&h), rig.mark("tab:layers"));
        assert!(ev.is_empty() && rig.st.tab == Tab::Layers);
        assert!(
            rig.st.mark("row:Hill 1").is_none() && rig.st.mark("layer-row:Hill 1").is_some(),
            "the layers tab lists the edits by layer"
        );
        rig.click(&data(&h), rig.mark("tab:graph"));
        assert_eq!(rig.st.tab, Tab::Graph);
        assert!(rig.st.mark("chain:Hill 1").is_some() && rig.st.mark("chain:Crater 1").is_some());
        rig.click(&data(&h), rig.mark("tab:near"));
        assert_eq!(rig.st.tab, Tab::Near);
    }

    // spec: VIEW-016
    #[test]
    fn the_layers_tab_has_a_row_for_a_split_line_a_region_and_a_brush_with_their_details_and_the_row_selects_and_hides_the_item() {
        use planet_editor::session::Tool as T;
        use planet_world_def::stamp::BrushKind;
        let mut f = fixture();
        let (la, lo) = (47.2f64.to_radians(), 8.55f64.to_radians());
        let at = |m_east: f64, m_north: f64| {
            let (dla, dlo) = (m_north / R, m_east / R / libm::cos(la));
            Vec3::from_lat_lon(la + dla, lo + dlo)
        };
        // A ridge of 150 km (split into parts), a region and a brush stroke.
        f.s.set_tool(T::Line("ridge".into()));
        for k in 0..=16 {
            f.s.add_draft_point(at(f64::from(k) * 9_000.0, 20_000.0)).unwrap();
        }
        let (ridge, _) = f.s.finish_draft().unwrap();
        f.s.set_tool(T::Region);
        for (e, n) in [(0.0, 40_000.0), (8_000.0, 40_000.0), (4_000.0, 46_000.0)] {
            f.s.add_draft_point(at(e, n)).unwrap();
        }
        f.s.finish_draft().unwrap();
        f.s.set_tool(T::Brush(BrushKind::Raise));
        f.s.begin_stroke(at(0.0, -20_000.0), 0.0).unwrap();
        f.s.extend_stroke(at(300.0, -20_000.0));
        f.s.end_stroke().unwrap();
        f.s.set_tool(T::Select);
        let layout = Layout::default();
        let mut h = held(&f, layout.clone());
        h.groups = f.s.layer_groups(f.cam);
        let rows: Vec<planet_editor::lists::Row> = h.groups.iter().flat_map(|g| g.rows.clone()).collect();
        let by_kind = |k: &str| rows.iter().find(|r| r.kind == k).unwrap_or_else(|| panic!("no {k} row")).clone();
        let (r_ridge, r_region, r_brush) = (by_kind("ridge"), by_kind("region"), by_kind("brush"));
        assert_eq!(rows.iter().filter(|r| r.kind == "ridge").count(), 1, "a split line is one row");
        assert!(row_text(&r_ridge).contains(" parts") && row_text(&r_ridge).starts_with(&r_ridge.label), "{}", row_text(&r_ridge));
        assert_eq!(row_text(&r_region), format!("{}  (Region) · 3 points", r_region.label));
        assert_eq!(row_text(&r_brush), format!("{}  (Brush) · 1 stroke", r_brush.label));
        assert_eq!(r_ridge.id, f.s.editor().line_items(ridge).unwrap()[0], "the row is the first part");
        let mut rig = Rig::new(&layout);
        rig.settle(&data(&h));
        rig.click(&data(&h), rig.mark("tab:layers"));
        for row in [&r_ridge, &r_region, &r_brush] {
            assert!(rig.st.mark(&format!("layer-row:{}", row.label)).is_some(), "a layers row for {}", row.label);
            assert!(rig.st.mark(&format!("show:{}", row.label)).is_some(), "a show box for {}", row.label);
        }
        // A click selects the item of the row; the check box hides it (the session hides the whole group).
        let p = rig.mark(&format!("layer-row:{}", r_brush.label));
        assert_eq!(rig.click(&data(&h), p), vec![Event::Select(r_brush.id)]);
        let p = rig.mark(&format!("show:{}", r_ridge.label));
        assert_eq!(rig.click(&data(&h), p), vec![Event::ToggleHidden(r_ridge.id)]);
    }

    // spec: VIEW-021
    #[test]
    fn a_click_on_a_row_selects_a_double_click_flies_and_the_layer_checkbox_hides() {
        let f = fixture();
        let layout = Layout::default();
        let h = held(&f, layout.clone());
        let mut rig = Rig::new(&layout);
        rig.settle(&data(&h));
        let ev = rig.click(&data(&h), rig.mark("row:Crater 1"));
        assert_eq!(ev, vec![Event::Select(f.ids[1])]);
        // A double click: two presses at one place within the double-click time.
        let p = rig.mark("row:Crater 1");
        let d = data(&h);
        let button = |down| Raw::PointerButton { pos: p, button: PointerButton::Primary, pressed: down, modifiers: Modifiers::NONE };
        rig.pass(&d, vec![Raw::PointerMoved(p)]);
        let mut all = Vec::new();
        for _ in 0..2 {
            all.extend(rig.pass(&d, vec![button(true)]));
            all.extend(rig.pass(&d, vec![button(false)]));
        }
        assert!(all.contains(&Event::FlyTo(f.ids[1])), "{all:?}");
        rig.click(&data(&h), rig.mark("tab:layers"));
        let ev = rig.click(&data(&h), rig.mark("show:Hill 1"));
        assert_eq!(ev, vec![Event::ToggleHidden(f.ids[0])]);
    }

    // spec: VIEW-021
    #[test]
    fn the_search_box_and_the_kind_filter_switch_the_list_to_the_planet_wide_results() {
        let f = fixture();
        let layout = Layout::default();
        let h = held(&f, layout.clone());
        let mut rig = Rig::new(&layout);
        rig.settle(&data(&h));
        assert!(rig.st.mark("row:Hill 1").is_some(), "the nearby list at first");
        let p = rig.mark("search");
        rig.click(&data(&h), p);
        rig.pass(&data(&h), vec![Raw::Text("crater".into())]);
        rig.settle(&data(&h));
        assert_eq!(rig.st.query, "crater");
        assert!(
            rig.st.mark("row:Crater 1").is_some() && rig.st.mark("row:Hill 1").is_none(),
            "only the results (the fixture's search answers `crater`)"
        );
        rig.st.query.clear();
        rig.click(&data(&h), rig.mark("kind:Hill"));
        assert_eq!(rig.st.kind.as_deref(), Some("hill"));
        rig.click(&data(&h), rig.mark("kind:All"));
        assert_eq!(rig.st.kind, None);
    }

    fn key(k: egui::Key, modifiers: Modifiers) -> Raw {
        Raw::Key { key: k, physical_key: Some(k), pressed: true, repeat: false, modifiers }
    }

    // spec: VIEW-021
    #[test]
    fn a_typed_value_is_asked_for_when_the_field_is_left_and_only_if_it_changed() {
        let f = fixture();
        let layout = Layout::default();
        let h = held(&f, layout.clone());
        let mut rig = Rig::new(&layout);
        rig.settle(&data(&h));
        let field = rig.mark("param:radius_m");
        // Focus the field and click elsewhere without a change: nothing is asked.
        rig.click(&data(&h), field);
        let ev = rig.click(&data(&h), Pos2::new(SIZE.0 / 2.0, SIZE.1 / 2.0));
        assert!(!ev.iter().any(|e| matches!(e, Event::Param { .. })), "{ev:?}");
        // Focus, select all, type, Enter.
        rig.click(&data(&h), field);
        let all = Modifiers { ctrl: true, command: true, ..Modifiers::NONE };
        rig.pass(&data(&h), vec![key(egui::Key::A, all)]);
        rig.pass(&data(&h), vec![Raw::Text("1.5 km".into())]);
        let mut got = rig.pass(&data(&h), vec![key(egui::Key::Enter, Modifiers::NONE)]);
        got.extend(rig.pass(&data(&h), vec![]));
        assert!(got.contains(&Event::Param { key: "radius_m".into(), text: "1.5 km".into() }), "{got:?}");
        // Enter keeps the focus in the field (VIEW-041); leaving it ends the typing.
        rig.click(&data(&h), Pos2::new(SIZE.0 / 2.0, SIZE.1 / 2.0));
        // The fields follow the value when they are not being typed in.
        let mut h2 = held(&f, layout.clone());
        if let Some(i) = h2.inspector.as_mut() {
            i.params[0].text = "777 m".into();
        }
        rig.settle(&data(&h2));
        rig.settle(&data(&h2));
        assert_eq!(rig.st.typed.get(&(f.ids[0], "radius_m".into())).map(String::as_str), Some("777 m"));
    }

    // spec: VIEW-035
    #[test]
    fn the_rail_has_the_four_brushes_and_their_radius_strength_and_flatten_height_are_typed_in_metres() {
        use planet_editor::session::BrushSettings;
        use planet_world_def::stamp::BrushKind;
        let f = fixture();
        let layout = Layout::default();
        let mut h = held(&f, layout.clone());
        let mut rig = Rig::new(&layout);
        rig.settle(&data(&h));
        assert!(rig.st.mark("brush-radius").is_none(), "no brush fields while no brush is on");
        for (label, kind) in [
            ("Raise brush  [8]", BrushKind::Raise),
            ("Lower brush  [9]", BrushKind::Lower),
            ("Smooth brush  [0]", BrushKind::Smooth),
            ("Flatten brush  [-]", BrushKind::Flatten),
        ] {
            let p = rig.mark(&format!("tool:{label}"));
            assert_eq!(rig.click(&data(&h), p), vec![Event::Tool(Tool::Brush(kind))], "{label}");
        }
        // A raise shows the radius and the strength; a flatten also the height it levels towards.
        h.tool = Tool::Brush(BrushKind::Raise);
        h.brush = Some(BrushSettings::default());
        rig.settle(&data(&h));
        assert!(rig.st.mark("brush-radius").is_some() && rig.st.mark("brush-strength").is_some());
        assert!(rig.st.mark("brush-target").is_none());
        h.tool = Tool::Brush(BrushKind::Flatten);
        rig.settle(&data(&h));
        assert!(rig.st.mark("brush-target").is_some());
        // Typing 250 in the radius field and leaving it asks for it; leaving it unchanged asks for nothing.
        let field = rig.mark("brush-radius");
        let ev = {
            rig.click(&data(&h), field);
            rig.click(&data(&h), Pos2::new(SIZE.0 / 2.0, SIZE.1 / 2.0))
        };
        assert!(!ev.iter().any(|e| matches!(e, Event::BrushRadius(_))), "{ev:?}");
        rig.click(&data(&h), field);
        let all = Modifiers { ctrl: true, command: true, ..Modifiers::NONE };
        rig.pass(&data(&h), vec![key(egui::Key::A, all)]);
        rig.pass(&data(&h), vec![Raw::Text("250".into())]);
        let mut got = rig.pass(&data(&h), vec![key(egui::Key::Enter, Modifiers::NONE)]);
        got.extend(rig.pass(&data(&h), vec![]));
        assert!(got.contains(&Event::BrushRadius("250".into())), "{got:?}");
        // Enter keeps the focus in the field (VIEW-041); leaving it ends the typing.
        rig.click(&data(&h), Pos2::new(SIZE.0 / 2.0, SIZE.1 / 2.0));
        // The fields show the settings in metres, the flatten height "auto" until one is typed.
        h.brush = Some(BrushSettings { radius_m: 250.0, strength_m: 7.5, target_m: Some(1_200.0) });
        rig.settle(&data(&h));
        rig.settle(&data(&h));
        assert_eq!(rig.st.brush_text.get("brush-radius").map(String::as_str), Some("250 m"));
        assert_eq!(rig.st.brush_text.get("brush-target").map(String::as_str), Some("1.2 km"));
        assert_eq!(rig.st.brush_text.get("brush-strength").map(String::as_str), Some("7.5 m"));
    }

    // spec: VIEW-021
    #[test]
    fn the_buttons_ask_for_undo_redo_delete_deselect_and_fly_and_a_disabled_one_asks_for_nothing() {
        let f = fixture();
        let layout = Layout::default();
        let mut h = held(&f, layout.clone());
        let mut rig = Rig::new(&layout);
        rig.settle(&data(&h));
        assert_eq!(rig.click(&data(&h), rig.mark("undo")), vec![Event::Undo]);
        assert!(rig.click(&data(&h), rig.mark("redo")).is_empty(), "nothing to redo, the button is disabled");
        assert_eq!(rig.click(&data(&h), rig.mark("delete")), vec![Event::Delete]);
        assert_eq!(rig.click(&data(&h), rig.mark("deselect")), vec![Event::Deselect]);
        assert_eq!(rig.click(&data(&h), rig.mark("fly")), vec![Event::FlyTo(f.ids[0])]);
        h.can_undo = false;
        rig.settle(&data(&h));
        assert!(rig.click(&data(&h), rig.mark("undo")).is_empty());
        // Without a selection the inspector is a hint and has none of these.
        h.inspector = None;
        h.selected = None;
        rig.settle(&data(&h));
        assert!(rig.st.mark("delete").is_none() && rig.st.mark("param:radius_m").is_none());
    }

    // spec: VIEW-021
    #[test]
    fn the_overlay_draws_outlines_names_and_handles_and_skips_what_is_off_the_screen() {
        let ring = |r: f64| -> Vec<Option<[f64; 2]>> {
            (0..64).map(|k| Some([500.0 + r * libm::cos(k as f64 * 0.098), 400.0 + r * libm::sin(k as f64 * 0.098)])).collect()
        };
        let mut half = ring(50.0);
        for p in half.iter_mut().take(20) {
            *p = None;
        }
        let item = |id, label: &str, kind: &str, selected, hovered, outline, centre, handles| OverlayItem {
            id,
            label: label.into(),
            kind: kind.into(),
            selected,
            hovered,
            outline,
            closed: true,
            centre,
            handles,
        };
        let items = vec![
            item(1, "Hill 1", "hill", false, false, ring(80.0), Some([500.0, 400.0]), vec![]),
            item(2, "Crater 1", "crater", false, true, half, Some([500.0, 400.0]), vec![]),
            item(
                3,
                "Plateau 1",
                "plateau",
                true,
                false,
                ring(120.0),
                Some([500.0, 400.0]),
                vec![(Handle::Move, Some([500.0, 400.0])), (Handle::Radius, Some([620.0, 400.0])), (Handle::Height, None)],
            ),
            item(4, "Gone", "hill", false, false, vec![None; 64], None, vec![]),
        ];
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::ui::fonts());
        let count = |items: &[OverlayItem], ppp: f32| {
            ctx.set_pixels_per_point(ppp);
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, egui::vec2(1920.0 / ppp, 1080.0 / ppp))),
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| draw_overlay(ui, items, |p| Pos2::new(p[0] as f32 / ppp, p[1] as f32 / ppp)));
            let n = out.shapes.len();
            out.textures_delta.clear();
            n
        };
        assert!(count(&items, 1.0) >= 8, "outlines, names, handles");
        assert_eq!(count(&items[3..], 1.0), 0, "an edit with nothing on the screen draws nothing");
        assert!(count(&items[..1], 1.0) > 0 && count(&items, 1.5) >= 8, "at another scale too");
    }

    // spec: VIEW-067
    #[test]
    fn the_level_1_preview_draws_its_lines_and_its_label_and_nothing_when_there_is_none() {
        use planet_editor::preview_overlay::{DrawnLine, PreviewOverlay};
        let lines: Vec<DrawnLine> = (0..20)
            .map(|k| DrawnLine {
                a: [100.0 + 10.0 * k as f64, 200.0],
                b: [110.0 + 10.0 * k as f64, 260.0],
                watershed: k % 3,
                changed: k % 5 == 0,
                weight: 100.0 - k as f64,
            })
            .collect();
        let p = PreviewOverlay { id: 9, label: "preview (not committed): 20 trunk cells, 4 changed".into(), lines, dropped: 0 };
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::ui::fonts());
        let count = |p: &PreviewOverlay, ppp: f32| {
            ctx.set_pixels_per_point(ppp);
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, egui::vec2(1920.0 / ppp, 1080.0 / ppp))),
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| draw_preview_overlay(ui, p, |q| Pos2::new(q[0] as f32 / ppp, q[1] as f32 / ppp)));
            let n = out.shapes.len();
            out.textures_delta.clear();
            n
        };
        assert!(count(&p, 1.0) > 20, "a line for each trunk line and the label");
        let empty = PreviewOverlay { lines: Vec::new(), ..p.clone() };
        assert!(count(&empty, 1.0) >= 1 && count(&empty, 1.0) < count(&p, 1.0), "no lines: the label only");
        assert!(count(&p, 1.5) > 20, "at another scale too");
    }

    // spec: VIEW-021
    #[test]
    fn a_name_typed_in_the_inspector_is_asked_for_when_the_field_is_left_and_the_counts_line_says_where_things_are() {
        let f = fixture();
        let layout = Layout::default();
        let h = held(&f, layout.clone());
        let mut rig = Rig::new(&layout);
        rig.settle(&data(&h));
        let field = rig.mark("name");
        rig.click(&data(&h), field);
        let all = Modifiers { ctrl: true, command: true, ..Modifiers::NONE };
        rig.pass(&data(&h), vec![key(egui::Key::A, all)]);
        rig.pass(&data(&h), vec![Raw::Text("Old Man".into())]);
        let mut got = rig.pass(&data(&h), vec![key(egui::Key::Enter, Modifiers::NONE)]);
        got.extend(rig.pass(&data(&h), vec![]));
        assert!(got.contains(&Event::Rename("Old Man".into())), "{got:?}");
        // Left unchanged it asks for nothing.
        rig.click(&data(&h), field);
        let ev = rig.click(&data(&h), Pos2::new(SIZE.0 / 2.0, SIZE.1 / 2.0));
        assert!(!ev.iter().any(|e| matches!(e, Event::Rename(_))), "{ev:?}");
        let d = data(&h);
        assert_eq!(counts_line(&d), "2 edits · undo 2 · not saved · ");
        let d = PanelData { saved: "saved in edits", view_status: "Place Hill", edit_count: 7, undo_depth: 12, ..data(&h) };
        assert_eq!(counts_line(&d), "7 edits · undo 12 · saved in edits · Place Hill");
    }

    // spec: VIEW-041
    #[test]
    fn enter_keeps_the_focus_in_a_value_field_and_up_and_down_step_it_and_shift_steps_ten_times() {
        use planet_editor::params::Unit;
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::ui::fonts());
        let step = FieldStep { value: 400.0, step: 10.0, unit: Unit::Metres, range: Some((50.0, 2_000.0)) };
        let mut buf = String::from("400 m");
        let mut t = 0.0;
        let mut id = None;
        let mut commits = Vec::new();
        let mut pass = |events: Vec<Raw>, buf: &mut String, id: &mut Option<egui::Id>, commits: &mut Vec<String>| {
            t += 0.05;
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, egui::vec2(400.0, 300.0))),
                time: Some(t),
                events,
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| {
                let (r, commit) = value_field(ui, buf, "400 m", step);
                *id = Some(r.id);
                commits.extend(commit);
            });
            out.textures_delta.clear();
        };
        let key = |k: egui::Key, mods: Modifiers| Raw::Key { key: k, physical_key: Some(k), pressed: true, repeat: false, modifiers: mods };
        pass(vec![], &mut buf, &mut id, &mut commits);
        ctx.memory_mut(|m| m.request_focus(id.unwrap()));
        pass(vec![], &mut buf, &mut id, &mut commits);
        assert!(ctx.memory(|m| m.has_focus(id.unwrap())), "the field has the focus");
        // Up: one step (the larger of 10 m and 1 % of 400 m), committed at once, the focus stays.
        pass(vec![key(egui::Key::ArrowUp, Modifiers::NONE)], &mut buf, &mut id, &mut commits);
        assert_eq!((commits.as_slice(), buf.as_str()), (&["410 m".to_string()][..], "410 m"));
        // Shift+Down from the typed text: ten steps.
        pass(vec![key(egui::Key::ArrowDown, Modifiers::SHIFT)], &mut buf, &mut id, &mut commits);
        assert_eq!(commits.last().map(String::as_str), Some("310 m"), "{commits:?}");
        // Enter commits what was typed and keeps the focus.
        buf = "500".to_string();
        pass(vec![key(egui::Key::Enter, Modifiers::NONE)], &mut buf, &mut id, &mut commits);
        pass(vec![], &mut buf, &mut id, &mut commits);
        assert_eq!(commits.last().map(String::as_str), Some("500"), "{commits:?}");
        assert!(ctx.memory(|m| m.has_focus(id.unwrap())), "Enter leaves the focus in the field");
    }

    // spec: VIEW-077
    // spec: TEST-166
    #[test]
    fn the_sites_tabs_regions_section_places_resizes_moves_deletes_and_opens_boxes() {
        use crate::regionedit::{RegionRow, RegionsView};
        use planet_cache::regions_file::RegionState;
        let f = fixture();
        let layout = Layout::default();
        let mut h = held(&f, layout.clone());
        let row = |name: &str, state| RegionRow {
            name: name.into(),
            face: 2,
            tiles: "60..=61 x 60..=61".into(),
            width: 2,
            height: 2,
            state,
            selected: false,
            open_command: (state == RegionState::Ready)
                .then(|| format!("cargo run --release -p planet -- editor --seed 14 --commit w/regions/{name}")),
        };
        h.regions = RegionsView {
            rows: vec![row("grt", RegionState::Ready), row("new", RegionState::Unbaked)],
            where_label: "saved in w/regions.toml".into(),
            has_file: true,
            placing: Some("click the ground to place a new box".into()),
            size: (2, 2),
            open_command: Some("cargo run --release -p planet -- editor --seed 14 --commit w/regions/grt".into()),
        };
        let mut rig = Rig::new(&layout);
        rig.settle(&data(&h));
        rig.click(&data(&h), rig.mark("tab:world"));
        rig.settle(&data(&h));
        rig.click(&data(&h), rig.mark("world:section:regions"));
        rig.settle(&data(&h));

        rig.click(&data(&h), rig.mark("region:new-name"));
        rig.pass(&data(&h), vec![Raw::Text("ridge".into())]);
        let ev = rig.click(&data(&h), rig.mark("region:place"));
        assert!(ev.contains(&Event::PlaceRegion { name: "ridge".into() }), "{ev:?}");
        let p = rig.mark("region:size:w+");
        assert_eq!(rig.click(&data(&h), p), vec![Event::RegionSize { width: 3, height: 2 }]);
        let p = rig.mark("region:size:h-");
        assert!(rig.click(&data(&h), p).is_empty(), "a side does not go under 2");
        let p = rig.mark("region:w+:grt");
        assert_eq!(rig.click(&data(&h), p), vec![Event::ResizeRegion { name: "grt".into(), width: 3, height: 2 }]);
        let p = rig.mark("region:h-:grt");
        assert_eq!(rig.click(&data(&h), p), vec![Event::ResizeRegion { name: "grt".into(), width: 2, height: 1 }]);
        let p = rig.mark("region:move:grt");
        assert_eq!(rig.click(&data(&h), p), vec![Event::MoveRegion("grt".into())]);
        let p = rig.mark("region:select:new");
        assert_eq!(rig.click(&data(&h), p), vec![Event::SelectRegion("new".into())]);
        let p = rig.mark("region:open:grt");
        assert_eq!(rig.click(&data(&h), p), vec![Event::OpenRegion("grt".into())]);
        assert_eq!(
            rig.copied.last().map(String::as_str),
            Some("cargo run --release -p planet -- editor --seed 14 --commit w/regions/grt"),
            "Open copies the command"
        );
        assert!(rig.st.mark("region:open:new").is_none(), "only a ready box opens");
        assert!(rig.st.mark("region:copy").is_some());
        let p = rig.mark("region:delete:new");
        assert_eq!(rig.click(&data(&h), p), vec![Event::DeleteRegion("new".into())]);

        // Without a file the section only says how to name one.
        h.regions = RegionsView { where_label: "no regions file".into(), ..RegionsView::default() };
        rig.settle(&data(&h));
        assert!(rig.st.mark("region:place").is_none());
    }

    // spec: VIEW-075
    #[test]
    fn the_sites_tab_drives_coordinate_jumps_bookmarks_and_repro_shelf_events() {
        use planet_editor::bookmarks::CameraReadout;
        use planet_editor::repro_shelf::ReproCompatibility;

        let f = fixture();
        let layout = Layout::default();
        assert!(layout.tabs.contains(&Tab::Sites), "Sites tab is in default layout");
        assert_eq!(layout.tabs.last(), Some(&Tab::Keys), "Keys tab stays last (VIEW-057)");

        let mut h = held(&f, layout.clone());
        h.sites = SitesView {
            readout: Some(CameraReadout { lat_deg: 47.2, lon_deg: 8.55, altitude_m: 1_500.0, yaw_deg: 45.0, pitch_deg: -35.0 }),
            bookmarks: vec![BookmarkRow {
                id: 1,
                name: "Ridge Overlook".into(),
                summary: "47.20000° N, 8.55000° E · alt 1.5 km · hdg 045.0° · pitch -35.0°".into(),
                site_arg: "47.20000,8.55000".into(),
                distance_m: 2_400.0,
            }],
            bookmarks_where: "saved in bookmarks.toml".into(),
            repros: vec![ReproRow {
                index: 0,
                stem: "frame-42".into(),
                summary: "seed 7 · relief · 20.00000° N, 30.00000° E · alt 2 km · hdg 000.0° · pitch -25.0°".into(),
                compatibility: ReproCompatibility::MatchesWorld,
                has_path: true,
                path_samples: Some(12),
                has_png: true,
                replay_cmd: "cargo xtask repro target/review/frame-42-path.txt --window".into(),
            }],
            repros_dir: "target/review".into(),
            broken_repros: 1,
        };

        let mut rig = Rig::new(&layout);
        rig.settle(&data(&h));
        rig.click(&data(&h), rig.mark("tab:sites"));
        assert_eq!(rig.st.tab, Tab::Sites);
        assert!(rig.st.mark("site:readout").is_some());

        // Type coordinate jump and click Go.
        rig.click(&data(&h), rig.mark("site:jump-input"));
        rig.pass(&data(&h), vec![Raw::Text("-12.5, 40.0, 2 km".into())]);
        let ev = rig.click(&data(&h), rig.mark("site:jump-go"));
        assert!(ev.contains(&Event::JumpCoords("-12.5, 40.0, 2 km".into())), "{ev:?}");

        // Type optional bookmark name and click Save view.
        rig.click(&data(&h), rig.mark("site:new-name"));
        rig.pass(&data(&h), vec![Raw::Text("Basin Rim".into())]);
        let ev = rig.click(&data(&h), rig.mark("site:save"));
        assert!(ev.contains(&Event::SaveBookmark { name: "Basin Rim".into() }), "{ev:?}");

        // Jump and delete on existing bookmark row.
        let p = rig.mark("bookmark:jump:1");
        assert_eq!(rig.click(&data(&h), p), vec![Event::JumpBookmark(1)]);
        let p = rig.mark("bookmark:delete:1");
        assert_eq!(rig.click(&data(&h), p), vec![Event::DeleteBookmark(1)]);

        // Repro shelf capture, refresh, jump, and bookmark promotion.
        let p = rig.mark("repro:capture");
        assert_eq!(rig.click(&data(&h), p), vec![Event::CaptureRepro]);
        let p = rig.mark("repro:refresh");
        assert_eq!(rig.click(&data(&h), p), vec![Event::RefreshRepros]);
        let p = rig.mark("repro:jump:frame-42");
        assert_eq!(rig.click(&data(&h), p), vec![Event::JumpRepro(0)]);
        let p = rig.mark("repro:bookmark:frame-42");
        assert_eq!(rig.click(&data(&h), p), vec![Event::BookmarkRepro(0)]);
    }

    // spec: VIEW-076
    #[test]
    fn ruler_tool_button_cursor_readout_and_inline_transect_plot_fire_ruler_events() {
        use planet_core::surface::RAD_TO_DEG;
        use planet_editor::polyline::GeoPoint;
        use planet_editor::ruler::{CursorReadout, TransectProfile, HEIGHTFIELD_SLOPE_LIMIT_DEG};

        let f = fixture();
        let layout = Layout::default();
        let mut h = held(&f, layout.clone());
        let mut rig = Rig::new(&layout);
        rig.settle(&data(&h));

        // Rail Ruler button emits Event::Tool(Tool::Ruler) and help keys count stays intact (18).
        assert_eq!(HELP_KEYS.len(), 18);
        let p = rig.mark("tool:Ruler");
        assert_eq!(rig.click(&data(&h), p), vec![Event::Tool(Tool::Ruler)]);

        // Activate Ruler with live steep cursor readout and sampled transect profile exceeding 45°.
        h.tool = Tool::Ruler;
        h.inspector = None;
        h.cursor =
            Some(CursorReadout { point: GeoPoint::new(47.2, 8.55), height_m: 1_240.0, gradient: 1.2, slope_deg: 50.2, over_limit: true });
        let a = GeoPoint::new(0.0, 0.0);
        let b = GeoPoint::new(0.0, 1_000.0 / R * RAD_TO_DEG);
        let profile =
            TransectProfile::sample(a, b, R, 17, HEIGHTFIELD_SLOPE_LIMIT_DEG, &|d| 1_200.0 * (R * d.y).clamp(0.0, 1_000.0) / 1_000.0);
        assert!(profile.max_slope_deg > HEIGHTFIELD_SLOPE_LIMIT_DEG);
        h.ruler = Some(profile);

        rig.settle(&data(&h));
        assert!(rig.st.mark("cursor-readout").is_some(), "status bar shows cursor readout");
        assert!(rig.st.mark("ruler-steep").is_some(), "inspector marks steep >45° summary");
        let plot_pos = rig.mark("ruler-plot");
        let right = rig.st.covered.iter().find(|r| (r.max.x - SIZE.0).abs() < 1.0 && r.width() < 500.0).expect("inspector panel");
        assert!((right.width() - layout.inspector_width).abs() < 2.0, "inspector stayed within exact width: {right:?}");

        // Hovering over the inline transect plot sets ruler_scrub cleanly.
        rig.pass(&data(&h), vec![Raw::PointerMoved(plot_pos)]);
        let scrub = rig.st.ruler_scrub.expect("plot hover sets scrub fraction");
        assert!((scrub - 0.5).abs() < 0.05, "scrub={scrub}");

        // Swap and Clear buttons emit Event::SwapRuler / Event::ClearRuler.
        let p = rig.mark("ruler-swap");
        assert_eq!(rig.click(&data(&h), p), vec![Event::SwapRuler]);
        let p = rig.mark("ruler-clear");
        assert_eq!(rig.click(&data(&h), p), vec![Event::ClearRuler]);
    }

    // spec: VIEW-075
    // spec: VIEW-077
    #[test]
    fn sites_tab_declutter_supports_subview_switching_collapsing_filtering_flyto_and_copy() {
        use crate::regionedit::{RegionRow, RegionsView};
        use planet_cache::regions_file::RegionState;
        use planet_editor::bookmarks::CameraReadout;
        use planet_editor::repro_shelf::ReproCompatibility;

        let f = fixture();
        let layout = Layout::default();
        let mut h = held(&f, layout.clone());
        let region_row = |name: &str, face: u8, state| RegionRow {
            name: name.into(),
            face,
            tiles: "60..=61 x 60..=61".into(),
            width: 2,
            height: 2,
            state,
            selected: false,
            open_command: (state == RegionState::Ready)
                .then(|| "cargo run --release -p planet -- editor --seed 14 --regions w/regions.toml".to_string()),
        };
        h.regions = RegionsView {
            rows: vec![
                region_row("alpine", 2, RegionState::Ready),
                region_row("hills", 3, RegionState::Stale),
                region_row("coast", 4, RegionState::Unbaked),
            ],
            where_label: "saved in w/regions.toml".into(),
            has_file: true,
            placing: None,
            size: (2, 2),
            open_command: None,
        };
        h.sites = SitesView {
            readout: Some(CameraReadout { lat_deg: 47.2, lon_deg: 8.55, altitude_m: 1_500.0, yaw_deg: 45.0, pitch_deg: -35.0 }),
            bookmarks: vec![
                BookmarkRow {
                    id: 1,
                    name: "Alpine Pass".into(),
                    summary: "47.20000° N, 8.55000° E · alt 1.5 km".into(),
                    site_arg: "47.20000,8.55000".into(),
                    distance_m: 2_400.0,
                },
                BookmarkRow {
                    id: 2,
                    name: "Coast Harbor".into(),
                    summary: "12.00000° N, 30.00000° E · alt 500 m".into(),
                    site_arg: "12.00000,30.00000".into(),
                    distance_m: 8_000.0,
                },
            ],
            bookmarks_where: "saved in bookmarks.toml".into(),
            repros: vec![ReproRow {
                index: 0,
                stem: "frame-99".into(),
                summary: "alpine ridge pose".into(),
                compatibility: ReproCompatibility::MatchesWorld,
                has_path: true,
                path_samples: Some(8),
                has_png: true,
                replay_cmd: "cargo xtask repro target/review/frame-99-path.txt --window".into(),
            }],
            repros_dir: "target/review".into(),
            broken_repros: 0,
        };

        let mut rig = Rig::new(&layout);
        rig.settle(&data(&h));
        rig.click(&data(&h), rig.mark("tab:sites"));
        rig.settle(&data(&h));

        // Left panel respects exact width.
        let left = rig.st.covered.iter().find(|r| (r.width() - layout.left_width).abs() < 2.0).expect("left panel");
        assert!((left.width() - layout.left_width).abs() < 2.0, "{left:?}");

        // Copy camera flag and bookmark flag to clipboard.
        let p = rig.mark("site:copy-flag");
        rig.click(&data(&h), p);
        assert!(rig.copied.last().is_some_and(|s| s.starts_with("--site ")), "{:?}", rig.copied);
        let p = rig.mark("bookmark:copy:1");
        rig.click(&data(&h), p);
        assert_eq!(rig.copied.last().map(String::as_str), Some("--site 47.20000,8.55000"));

        // Sites tab provides a direct jump button to World -> Regions (single Regions home, O3).
        let p = rig.mark("sites:goto_world_regions");
        rig.click(&data(&h), p);
        rig.settle(&data(&h));
        assert_eq!(rig.st.tab, Tab::World);
        assert_eq!(rig.st.world_section, WorldSection::Regions);
        assert!(rig.st.mark("region:select:alpine").is_some());
        assert!(rig.st.mark("bookmark:jump:1").is_none(), "bookmarks hidden in World -> Regions view");
        assert!(rig.st.mark("repro:jump:frame-99").is_none(), "repros hidden in World -> Regions view");

        // FlyToRegion emits Event::FlyToRegion.
        let p = rig.mark("region:fly:alpine");
        assert_eq!(rig.click(&data(&h), p), vec![Event::FlyToRegion("alpine".into())]);

        // Region state filter chips filter Ready vs Stale vs All.
        let p = rig.mark("region:filter:stale");
        rig.click(&data(&h), p);
        rig.settle(&data(&h));
        assert!(rig.st.mark("region:select:hills").is_some());
        assert!(rig.st.mark("region:select:alpine").is_none());
        assert!(rig.st.mark("region:select:coast").is_none());
        let p = rig.mark("region:filter:all");
        rig.click(&data(&h), p);
        rig.settle(&data(&h));
        assert!(rig.st.mark("region:select:alpine").is_some() && rig.st.mark("region:select:coast").is_some());

        // Filter Regions inside World -> Regions.
        rig.click(&data(&h), rig.mark("world:regions:filter"));
        rig.pass(&data(&h), vec![Raw::Text("alpine".into())]);
        rig.settle(&data(&h));
        assert!(rig.st.mark("region:select:alpine").is_some());
        assert!(rig.st.mark("region:select:hills").is_none());
        let p = rig.mark("world:regions:filter-clear");
        rig.click(&data(&h), p);
        rig.settle(&data(&h));
        assert!(rig.st.world_regions_query.is_empty());

        // Switch back to Sites -> Repros view isolates repro shelf and copies replay command.
        rig.click(&data(&h), rig.mark("tab:sites"));
        rig.settle(&data(&h));
        let p = rig.mark("sites:section:repros");
        rig.click(&data(&h), p);
        rig.settle(&data(&h));
        assert!(rig.st.mark("bookmark:jump:1").is_none());
        let p = rig.mark("repro:copy:frame-99");
        rig.click(&data(&h), p);
        assert_eq!(rig.copied.last().map(String::as_str), Some("cargo xtask repro target/review/frame-99-path.txt --window"));

        // Return to All view, verify unified search filters Bookmarks & Repros and clear restores.
        let p = rig.mark("sites:section:all");
        rig.click(&data(&h), p);
        rig.settle(&data(&h));
        rig.click(&data(&h), rig.mark("sites:filter"));
        rig.pass(&data(&h), vec![Raw::Text("alpine".into())]);
        rig.settle(&data(&h));
        assert!(rig.st.mark("bookmark:jump:1").is_some());
        assert!(rig.st.mark("bookmark:jump:2").is_none());
        assert!(rig.st.mark("repro:jump:frame-99").is_some());
        let p = rig.mark("sites:filter-clear");
        rig.click(&data(&h), p);
        rig.settle(&data(&h));
        assert!(rig.st.sites_query.is_empty());
        assert!(rig.st.mark("bookmark:jump:2").is_some());

        // Collapsing Bookmarks hides bookmark rows while keeping header toggle mark.
        let p = rig.mark("sites:toggle:bookmarks");
        rig.click(&data(&h), p);
        rig.settle(&data(&h));
        assert!(!rig.st.sites_open_bookmarks);
        assert!(rig.st.mark("bookmark:jump:1").is_none());
        let p = rig.mark("sites:toggle:bookmarks");
        rig.click(&data(&h), p);
        rig.settle(&data(&h));
        assert!(rig.st.sites_open_bookmarks && rig.st.mark("bookmark:jump:1").is_some());
    }

    // spec: GEN-221, LOOK-015, LOOK-016
    #[test]
    fn materials_tab_renders_live_probe_drivers_and_emits_look_edit_events() {
        use planet_editor::material_look::MaterialLookEditor;
        use planet_editor::material_probe::MaterialProbe;
        use planet_frame::look::file::LookFile;
        use planet_world_def::surface_material::SurfaceMaterialTable;

        let f = fixture();
        let layout = Layout::default();
        assert!(layout.tabs.contains(&Tab::Materials), "Materials tab is in default layout");
        assert_eq!(layout.tabs.last(), Some(&Tab::Keys), "Keys tab stays last (VIEW-057)");

        let table = SurfaceMaterialTable::earth();
        let probe = MaterialProbe::from_drivers(&table, [0.98, 250.0, 0.0, 12.0, 1100.0, 0.5, 0.6, 0.5, 0.0, 0.0, 0.5], Some(0));
        let editor = MaterialLookEditor::new(
            BodyId::PLANET,
            table.clone(),
            LookFile::empty(),
            vec!["grass_pack".into(), "rock_pack".into()],
            Some(std::path::PathBuf::from("world.look.toml")),
        );
        let (fb_albedo, fb_rough, _) = editor.fallback();
        let rows = editor.rows();
        assert!(rows.len() >= 2, "default table has multiple materials");
        let second_id = rows[1].id;
        let probed_id = probe.weights.iter().find(|w| w.weight > 0.001).map(|w| w.id).unwrap_or(probe.dominant_id);

        let mut h = held(&f, layout.clone());
        h.materials = MaterialsView {
            probe: Some(probe),
            look_on: false,
            fallback_albedo: [fb_albedo[0] as f32, fb_albedo[1] as f32, fb_albedo[2] as f32],
            fallback_roughness: fb_rough as f32,
            rows,
            available_sets: vec!["grass_pack".into(), "rock_pack".into()],
            dirty: true,
            save_path: Some("world.look.toml".into()),
            status: "edited".into(),
            ..MaterialsView::default()
        };

        let mut rig = Rig::new(&layout);
        rig.settle(&data(&h));
        rig.click(&data(&h), rig.mark("tab:materials"));
        rig.settle(&data(&h));
        assert_eq!(rig.st.tab, Tab::Materials);

        // Live probe summary and weight rows render; Drivers & Responses starts collapsed and expands on click.
        assert!(rig.st.mark("materials:probe:summary").is_some());
        assert!(rig.st.mark("materials:drivers:table").is_none(), "drivers table starts collapsed");
        let p = rig.mark("materials:toggle:drivers");
        rig.click(&data(&h), p);
        rig.settle(&data(&h));
        assert!(rig.st.materials_open_drivers && rig.st.mark("materials:drivers:table").is_some());
        // Collapse drivers again so lower look controls stay within the 1080p viewport without scrolling.
        let p = rig.mark("materials:toggle:drivers");
        rig.click(&data(&h), p);
        rig.settle(&data(&h));

        // Clicking a probed material row selects it in the Look Editor.
        let p = rig.mark(&format!("materials:probe:row:{probed_id}"));
        rig.click(&data(&h), p);
        rig.settle(&data(&h));
        assert_eq!(rig.st.selected_material, Some(probed_id));

        // Clicking a material in the selector list selects it too.
        let p = rig.mark(&format!("materials:select:{second_id}"));
        rig.click(&data(&h), p);
        rig.settle(&data(&h));
        assert_eq!(rig.st.selected_material, Some(second_id));

        // Master on/off toggle emits MaterialToggleOn.
        let p = rig.mark("materials:on");
        assert_eq!(rig.click(&data(&h), p), vec![Event::MaterialToggleOn(true)]);

        // Adjusting roughness and albedo sliders emits MaterialSetRoughness / MaterialSetAlbedo.
        let drag_slider = |rig: &mut Rig, d: &PanelData, mark: &str, to_x_offset: f32| -> Vec<Event> {
            let rect = rig.st.mark(mark).unwrap_or_else(|| panic!("missing slider {mark}"));
            let p0 = Pos2::new(rect.left() + 8.0, rect.center().y);
            let p1 = Pos2::new((rect.left() + to_x_offset).min(rect.right() - 4.0), rect.center().y);
            let btn = |pos, down| Raw::PointerButton { pos, button: PointerButton::Primary, pressed: down, modifiers: Modifiers::NONE };
            let mut ev = rig.pass(d, vec![Raw::PointerMoved(p0)]);
            ev.extend(rig.pass(d, vec![btn(p0, true)]));
            ev.extend(rig.pass(d, vec![Raw::PointerMoved(p1)]));
            ev.extend(rig.pass(d, vec![btn(p1, false)]));
            ev.extend(rig.pass(d, vec![]));
            ev
        };

        let ev = drag_slider(&mut rig, &data(&h), "materials:roughness", 80.0);
        assert!(
            ev.iter().any(|e| matches!(e, Event::MaterialSetRoughness { id, .. } if *id == second_id)),
            "roughness slider drag emits MaterialSetRoughness: {ev:?}"
        );

        let ev = drag_slider(&mut rig, &data(&h), "materials:albedo_r", 96.0);
        assert!(
            ev.iter().any(|e| matches!(e, Event::MaterialSetAlbedo { id, .. } if *id == second_id)),
            "albedo slider drag emits MaterialSetAlbedo: {ev:?}"
        );

        // Texture set combo box opens and emits MaterialSetTextureSet.
        let p = rig.mark("materials:texture_set");
        rig.click(&data(&h), p);
        let p = rig.mark("materials:set:grass_pack");
        let ev = rig.click(&data(&h), p);
        assert!(
            ev.contains(&Event::MaterialSetTextureSet { id: second_id, set: Some("grass_pack".into()) }),
            "texture set selection emits MaterialSetTextureSet: {ev:?}"
        );

        // Reset, Reset all, and Save .look.toml emit their respective events.
        let p = rig.mark("materials:reset");
        assert_eq!(rig.click(&data(&h), p), vec![Event::MaterialReset(second_id)]);
        let p = rig.mark("materials:reset_all");
        assert_eq!(rig.click(&data(&h), p), vec![Event::MaterialResetAll]);
        let p = rig.mark("materials:save");
        assert_eq!(rig.click(&data(&h), p), vec![Event::MaterialSaveLook]);
    }

    // spec: WDEF-021, VIEW-015
    #[test]
    fn the_curve_studio_builds_its_sweep_and_swatch_once_per_table_and_not_once_per_frame() {
        use planet_editor::material_look::MaterialLookEditor;
        use planet_editor::material_probe::MaterialProbe;
        use planet_frame::look::file::LookFile;
        use planet_world_def::surface_material::SurfaceMaterialTable;

        let f = fixture();
        let layout = Layout::default();
        let table = SurfaceMaterialTable::earth();
        let probe = MaterialProbe::from_drivers(&table, [0.92, 350.0, 0.0, 12.0, 950.0, 0.5, 0.55, 0.6, 0.0, 0.0, 0.5], Some(0));
        let editor = MaterialLookEditor::new(BodyId::PLANET, table.clone(), LookFile::empty(), Vec::new(), None);
        let (fb_albedo, fb_rough, _) = editor.fallback();
        let mut h = held(&f, layout.clone());
        h.materials = MaterialsView {
            probe: Some(probe),
            look_on: true,
            fallback_albedo: [fb_albedo[0] as f32, fb_albedo[1] as f32, fb_albedo[2] as f32],
            fallback_roughness: fb_rough as f32,
            rows: editor.rows(),
            material_table: Some(table.clone()),
            world_path: Some("worlds/demo.toml".into()),
            ..MaterialsView::default()
        };
        let mut rig = Rig::new(&layout);
        rig.settle(&data(&h));
        rig.click(&data(&h), rig.mark("tab:materials"));
        rig.settle(&data(&h));
        rig.click(&data(&h), rig.mark("materials:section:curves"));
        rig.settle(&data(&h));
        assert!(rig.st.mark("curves:mat:swatch").is_some(), "the swatch is drawn");
        assert_eq!(rig.st.curve_memo.rebuilds(), [1, 1, 0, 0], "one sweep and one swatch for the table, however many frames drew them");
        for _ in 0..10 {
            rig.pass(&data(&h), vec![]);
        }
        assert_eq!(rig.st.curve_memo.rebuilds(), [1, 1, 0, 0], "ten more frames of the same table build nothing");

        // A drag tick: another table, built once, on the frame it arrives.
        let mut dragged = table.clone();
        let at = dragged.substrates[0].responses.iter_mut().flat_map(|r| r.at.iter_mut()).find(|a| a.is_finite()).expect("a finite corner");
        *at += 0.01;
        h.materials.material_table = Some(dragged);
        for _ in 0..3 {
            rig.pass(&data(&h), vec![]);
        }
        assert_eq!(rig.st.curve_memo.rebuilds(), [2, 2, 0, 0], "the new table gives one new sweep and one new swatch");

        // Another axis for the swatch's Y rebuilds the swatch only.
        rig.st.curve_mat_y_axis = 3;
        rig.pass(&data(&h), vec![]);
        assert_eq!(rig.st.curve_memo.rebuilds(), [2, 3, 0, 0]);
        assert!(rig.st.mark("curves:mat:swatch").is_some());
    }

    // spec: WDEF-021, WDEF-023, GEN-221, GEN-232
    #[test]
    fn curve_studio_subview_renders_material_and_relief_plots_and_emits_events() {
        use planet_editor::curve_studio::{sample_relief_table, MaterialListKind};
        use planet_editor::material_look::MaterialLookEditor;
        use planet_editor::material_probe::MaterialProbe;
        use planet_frame::look::file::LookFile;
        use planet_world_def::surface_material::SurfaceMaterialTable;

        let f = fixture();
        let layout = Layout::default();
        assert_eq!(layout.tabs.last(), Some(&Tab::Keys), "Keys tab stays last (VIEW-057)");

        let table = SurfaceMaterialTable::earth();
        let probe = MaterialProbe::from_drivers(&table, [0.92, 350.0, 0.0, 12.0, 950.0, 0.5, 0.55, 0.6, 0.0, 0.0, 0.5], Some(0));
        let editor = MaterialLookEditor::new(BodyId::PLANET, table.clone(), LookFile::empty(), Vec::new(), None);
        let (fb_albedo, fb_rough, _) = editor.fallback();

        let mut h = held(&f, layout.clone());
        h.materials = MaterialsView {
            probe: Some(probe),
            look_on: true,
            fallback_albedo: [fb_albedo[0] as f32, fb_albedo[1] as f32, fb_albedo[2] as f32],
            fallback_roughness: fb_rough as f32,
            rows: editor.rows(),
            material_table: Some(table),
            material_curves_dirty: true,
            relief_table: None,
            relief_curves_dirty: false,
            relief_is_sample: false,
            world_path: Some("worlds/demo.toml".into()),
            curve_status: String::new(),
            ..MaterialsView::default()
        };

        let mut rig = Rig::new(&layout);
        rig.settle(&data(&h));
        rig.click(&data(&h), rig.mark("tab:materials"));
        rig.settle(&data(&h));
        assert_eq!(rig.st.materials_section, MaterialsSection::ProbeLook);

        // Switch into Curve Studio sub-view (Surface Materials only + Live badge).
        let p = rig.mark("materials:section:curves");
        rig.click(&data(&h), p);
        rig.settle(&data(&h));
        assert_eq!(rig.st.materials_section, MaterialsSection::CurveStudio);
        assert!(rig.st.mark("badge:live:materials").is_some(), "Materials tab shows Live invalidation badge");

        // 1D material curve plot, dead-zone badge, and 2D swatch render.
        assert!(rig.st.mark("curves:mat:plot").is_some(), "1D material curve plot rendered");
        assert!(rig.st.mark("curves:mat:deadzones").is_some(), "dead-zone badge rendered");
        assert!(rig.st.mark("curves:mat:swatch").is_some(), "2D material swatch rendered");

        // Trigger Add response, Remove response, Copy TOML, Reset, and Save to world.toml.
        let p = rig.mark("curves:mat:add");
        assert_eq!(
            rig.click(&data(&h), p),
            vec![Event::CurveMaterialAddResponse { kind: MaterialListKind::Substrate, entry_idx: 0, channel: 0 }]
        );
        let p = rig.mark("curves:mat:remove");
        assert_eq!(
            rig.click(&data(&h), p),
            vec![Event::CurveMaterialRemoveResponse { kind: MaterialListKind::Substrate, entry_idx: 0, response_idx: 0 }]
        );
        let p = rig.mark("curves:mat:copy");
        rig.click(&data(&h), p);
        assert!(
            rig.copied.last().is_some_and(|s| s.contains("[surface_material.0]")),
            "Copy TOML copies canonical [surface_material.0]: {:?}",
            rig.copied
        );
        let p = rig.mark("curves:mat:reset");
        assert_eq!(rig.click(&data(&h), p), vec![Event::CurveMaterialReset]);
        let p = rig.mark("curves:mat:save");
        assert_eq!(rig.click(&data(&h), p), vec![Event::CurveMaterialSaveWorld]);

        // Switch to dedicated Tab::Relief: Tile Reload badge + Load Earth defaults / Load sample relief table.
        assert!(layout.tabs.contains(&Tab::Relief), "Relief tab is in default layout");
        let p = rig.mark("tab:relief");
        rig.click(&data(&h), p);
        rig.settle(&data(&h));
        assert_eq!(rig.st.tab, Tab::Relief);
        assert!(rig.st.mark("badge:tile_reload:relief").is_some(), "Relief tab shows Tile Reload invalidation badge");
        let p = rig.mark("relief:load_earth");
        assert_eq!(rig.click(&data(&h), p), vec![Event::CurveReliefLoadEarth]);
        let p = rig.mark("curves:relief:load_sample");
        assert_eq!(rig.click(&data(&h), p), vec![Event::CurveReliefLoadSample]);

        // Populate relief table and verify 1D plot, WDEF-023 method/noise knobs, 2D swatch, Copy TOML, Reset, and Save.
        h.materials.relief_table = Some(sample_relief_table());
        h.materials.relief_curves_dirty = true;
        h.materials.relief_is_sample = true;
        rig.settle(&data(&h));
        assert!(rig.st.mark("curves:relief:plot").is_some(), "1D relief plot rendered");
        assert!(rig.st.mark("curves:relief:deadzones").is_some(), "relief dead-zone badge rendered");
        assert!(rig.st.mark("curves:relief:swatch").is_some(), "2D relief swatch rendered");
        assert!(rig.st.mark("relief:noise:wavelength_m").is_some(), "WDEF-023 noise wavelength knob rendered");
        assert!(rig.st.mark("relief:noise:min_wavelength_m").is_some(), "WDEF-023 min_wavelength knob rendered");
        assert!(rig.st.mark("relief:noise:gain").is_some(), "WDEF-023 gain knob rendered");
        assert!(rig.st.mark("relief:noise:gully_m").is_some(), "WDEF-023 gully knob rendered");
        let p = rig.mark("relief:method:stamps");
        let ev_method = rig.click(&data(&h), p);
        assert!(
            matches!(
                ev_method.as_slice(),
                [Event::CurveReliefSetMethod { recipe_idx: 0, method: planet_world_def::relief::Method::Stamps(_) }]
            ),
            "switching method emits CurveReliefSetMethod: {ev_method:?}"
        );

        let p = rig.mark("curves:relief:copy");
        rig.click(&data(&h), p);
        assert!(rig.copied.last().is_some_and(|s| s.contains("[relief.0]")), "Copy TOML copies canonical [relief.0]: {:?}", rig.copied);
        let p = rig.mark("curves:relief:reset");
        assert_eq!(rig.click(&data(&h), p), vec![Event::CurveReliefReset]);
        let p = rig.mark("curves:relief:save");
        assert_eq!(rig.click(&data(&h), p), vec![Event::CurveReliefSaveWorld]);

        // Verify World -> Explorer displays Needs Bake invalidation badge.
        rig.click(&data(&h), rig.mark("tab:world"));
        rig.settle(&data(&h));
        assert!(rig.st.mark("badge:needs_bake:world").is_some(), "World Explorer shows Needs Bake badge");
    }

    // spec: WDEF-021, WDEF-022, GEN-221
    #[test]
    fn region_rules_subview_renders_delta_and_emits_bias_scale_events() {
        use planet_editor::material_look::MaterialLookEditor;
        use planet_editor::material_probe::MaterialProbe;
        use planet_frame::look::file::LookFile;
        use planet_world_def::region::SURFACE_TYPES;
        use planet_world_def::surface_material::SurfaceMaterialTable;

        let f = fixture();
        let layout = Layout::default();
        assert_eq!(layout.tabs.last(), Some(&Tab::Keys), "Keys tab stays last (VIEW-057)");

        let table = SurfaceMaterialTable::earth();
        let probe = MaterialProbe::from_drivers(&table, [0.95, 350.0, 0.0, 1.0, 800.0, 0.5, 0.4, 0.6, 0.0, 0.0, 0.5], Some(3));
        let editor = MaterialLookEditor::new(BodyId::PLANET, table.clone(), LookFile::empty(), Vec::new(), None);
        let (fb_albedo, fb_rough, _) = editor.fallback();

        let mut h = held(&f, layout.clone());
        h.materials = MaterialsView {
            probe: Some(probe),
            look_on: true,
            fallback_albedo: [fb_albedo[0] as f32, fb_albedo[1] as f32, fb_albedo[2] as f32],
            fallback_roughness: fb_rough as f32,
            rows: editor.rows(),
            material_table: Some(table),
            material_curves_dirty: true,
            world_path: Some("worlds/demo.toml".into()),
            curve_status: String::new(),
            selected_region_surface_type: Some(4), // forest
            ..MaterialsView::default()
        };

        let mut rig = Rig::new(&layout);
        rig.settle(&data(&h));
        rig.click(&data(&h), rig.mark("tab:materials"));
        rig.settle(&data(&h));
        assert_eq!(rig.st.materials_section, MaterialsSection::ProbeLook);

        // Switch into Region Rules sub-view.
        let p = rig.mark("materials:section:rules");
        rig.click(&data(&h), p);
        rig.settle(&data(&h));
        assert_eq!(rig.st.materials_section, MaterialsSection::RegionRules);
        assert_eq!(rig.st.rule_surface_type, 0);

        // Left panel stays within exact layout width.
        let left = rig.st.covered.iter().find(|r| (r.width() - layout.left_width).abs() < 2.0).expect("left panel");
        assert!((left.width() - layout.left_width).abs() < 2.0, "{left:?}");

        // Every WDEF-012 surface-type chip is rendered.
        for st_def in SURFACE_TYPES {
            assert!(rig.st.mark(&format!("rules:type:{}", st_def.name)).is_some(), "missing chip for {}", st_def.name);
        }

        // Quick-jump to selected region (forest = 4) works.
        let p = rig.mark("rules:use_selected_region");
        rig.click(&data(&h), p);
        rig.settle(&data(&h));
        assert_eq!(rig.st.rule_surface_type, 4);

        // Switch to snow (index 3), which has temperature_c bias and empty scale.
        let p = rig.mark("rules:type:snow");
        rig.click(&data(&h), p);
        rig.settle(&data(&h));
        assert_eq!(rig.st.rule_surface_type, 3);

        // Before -> After delta renders dominant line and delta table.
        assert!(rig.st.mark("rules:delta:dominant").is_some(), "dominant delta rendered");
        assert!(rig.st.mark("rules:delta:table").is_some(), "delta table rendered");

        // Remove existing bias, add a new bias, and add a scale multiplier.
        let p = rig.mark("rules:bias:remove:temperature_c");
        assert_eq!(rig.click(&data(&h), p), vec![Event::RuleRemoveBias { surface_type: 3, channel: 3 }]);
        let p = rig.mark("rules:bias:add");
        assert_eq!(rig.click(&data(&h), p), vec![Event::RuleSetBias { surface_type: 3, channel: 0, bias: 0.1 }]);
        let p = rig.mark("rules:scale:add");
        assert_eq!(rig.click(&data(&h), p), vec![Event::RuleSetScale { surface_type: 3, material_id: 1, scale: 1.5 }]);

        // Switch to rock (index 0) and test scale remove, Copy rule TOML, Clear rule, Reset, and Save.
        let p = rig.mark("rules:type:rock");
        rig.click(&data(&h), p);
        rig.settle(&data(&h));
        assert_eq!(rig.st.rule_surface_type, 0);

        let p = rig.mark("rules:scale:remove:1");
        assert_eq!(rig.click(&data(&h), p), vec![Event::RuleRemoveScale { surface_type: 0, material_id: 1 }]);
        let p = rig.mark("rules:copy");
        rig.click(&data(&h), p);
        assert!(
            rig.copied.last().is_some_and(|s| s.starts_with("[surface_material.0.surface_type.rock]\n")),
            "Copy rule TOML copies canonical single-rule table: {:?}",
            rig.copied
        );
        let p = rig.mark("rules:clear");
        assert_eq!(rig.click(&data(&h), p), vec![Event::RuleClear(0)]);
        let p = rig.mark("rules:reset");
        assert_eq!(rig.click(&data(&h), p), vec![Event::CurveMaterialReset]);
        let p = rig.mark("rules:save");
        assert_eq!(rig.click(&data(&h), p), vec![Event::CurveMaterialSaveWorld]);
    }

    // spec: VIEW-018, VIEW-057
    #[test]
    fn world_tab_renders_map_stats_and_emits_explorer_events() {
        use planet_editor::polyline::GeoPoint;
        use planet_editor::world_explorer::{WorldExplorer, WorldMapLayer, WorldMapPreview, WorldSampleCell};
        use planet_world_def::WorldDefinition;

        let f = fixture();
        let layout = Layout::default();
        assert_eq!(layout.tabs.last(), Some(&Tab::Keys), "Keys tab stays last (VIEW-057)");
        assert_eq!(layout.tabs[layout.tabs.len() - 2], Tab::World, "World tab sits immediately before Keys");

        let def = WorldDefinition::single_planet(6_371_000.0, 42);
        let mut explorer =
            WorldExplorer::from_definition(&def, BodyId::PLANET, Some(std::path::PathBuf::from("worlds/demo.toml"))).unwrap();
        explorer.set_sea_level_m(150.0).unwrap();
        let draft = explorer.draft().clone();
        let canonical_toml = explorer.to_toml().unwrap();

        let cells = vec![
            WorldSampleCell {
                continent: 0.4,
                elevation_m: 850.0,
                is_land: true,
                temperature_c: 14.0,
                precipitation_mm: 900.0,
                relief_class: 2,
                hardness: 0.65,
                uplift: 32.0,
                dominant_material_id: 2,
                dominant_material_rgb: [90, 140, 80],
            };
            8 * 4
        ];
        let preview = WorldMapPreview::from_cells(draft.clone(), 8, 4, cells).unwrap();

        let mut h = held(&f, layout.clone());
        h.world = WorldView {
            draft,
            dirty: true,
            preview: Some(preview),
            preview_busy: false,
            preview_stale: false,
            world_path: Some("worlds/demo.toml".into()),
            world_toml: canonical_toml,
            status: "ready".into(),
            camera_geo: Some(GeoPoint::new(20.0, 30.0)),
            material_names: vec![(1, "rock".into()), (2, "grass".into())],
            ..WorldView::default()
        };

        let mut rig = Rig::new(&layout);
        rig.settle(&data(&h));
        rig.click(&data(&h), rig.mark("tab:world"));
        rig.settle(&data(&h));
        assert_eq!(rig.st.tab, Tab::World);

        // Left panel stays within exact layout width.
        let left = rig.st.covered.iter().find(|r| (r.width() - layout.left_width).abs() < 2.0).expect("left panel");
        assert!((left.width() - layout.left_width).abs() < 2.0, "{left:?}");

        // Map canvas, layer chips, and stats render.
        assert!(rig.st.mark("world:map").is_some(), "equirectangular map canvas rendered");
        assert!(rig.st.mark("world:stats").is_some(), "global summary stats rendered");
        for layer in WorldMapLayer::ALL {
            assert!(rig.st.mark(&format!("world:layer:{}", layer.key())).is_some(), "layer chip {} rendered", layer.key());
        }

        // Switch map layer chip.
        let p = rig.mark("world:layer:temperature");
        rig.click(&data(&h), p);
        rig.settle(&data(&h));
        assert_eq!(rig.st.world_layer, WorldMapLayer::Temperature);

        // Seed buttons, Refresh, Reset, Copy world.toml, Save world.toml.
        assert_eq!(rig.click(&data(&h), rig.mark("world:seed_next")), vec![Event::WorldNextSeed]);
        assert_eq!(rig.click(&data(&h), rig.mark("world:seed_reroll")), vec![Event::WorldRerollSeed]);
        assert_eq!(rig.click(&data(&h), rig.mark("world:refresh")), vec![Event::WorldRefreshPreview]);
        assert_eq!(rig.click(&data(&h), rig.mark("world:reset")), vec![Event::WorldReset]);
        assert_eq!(rig.click(&data(&h), rig.mark("world:save")), vec![Event::WorldSave]);
        assert_eq!(rig.click(&data(&h), rig.mark("world:site_camera")), vec![Event::WorldSetSite(Some((20.0, 30.0)))]);

        rig.click(&data(&h), rig.mark("world:copy"));
        assert!(rig.copied.last().is_some_and(|s| s.contains("seed = 42")), "Copy world.toml copies canonical TOML: {:?}", rig.copied);

        // Clicking center of the equirectangular map emits WorldClickMap near (0°, 0°).
        let center = rig.mark("world:map");
        let events = rig.click(&data(&h), center);
        assert_eq!(events.len(), 1);
        match events[0] {
            Event::WorldClickMap { lat_deg, lon_deg } => {
                assert!(lat_deg.abs() < 5.0 && lon_deg.abs() < 5.0, "center click near equator/meridian: ({lat_deg}, {lon_deg})");
            }
            ref other => panic!("expected WorldClickMap, got {other:?}"),
        }
    }

    // spec: VIEW-018, VIEW-057, VIEW-077
    #[test]
    fn world_inspector_subview_renders_def_summary_regions_map_overlay_and_cli_copy() {
        use std::path::Path;

        use planet_editor::curve_studio::sample_relief_table;
        use planet_editor::world_explorer::{WorldExplorer, WorldMapPreview, WorldSampleCell};
        use planet_editor::world_inspector::{RegionBakeState, RegionBoxInput, RegionCommandContext, RegionStatusSummary, WorldDefSummary};
        use planet_world_def::WorldDefinition;

        let f = fixture();
        let layout = Layout::default();
        assert_eq!(layout.tabs.last(), Some(&Tab::Keys), "Keys tab stays last (VIEW-057)");

        let mut def = WorldDefinition::single_planet(6_371_000.0, 42);
        def.set_relief(BodyId::PLANET, sample_relief_table());
        let explorer = WorldExplorer::from_definition(&def, BodyId::PLANET, Some("worlds/demo/world.toml".into())).unwrap();
        let draft = explorer.draft().clone();
        let summary = WorldDefSummary::from_definition(&def, BodyId::PLANET);

        let boxes = vec![
            RegionBoxInput {
                name: "alps".into(),
                face: 0,
                tiles_per_edge: 128,
                i0: 60,
                j0: 60,
                i1: 61,
                j1: 61,
                state: RegionBakeState::Ready,
                selected: true,
            },
            RegionBoxInput {
                name: "fjord".into(),
                face: 1,
                tiles_per_edge: 128,
                i0: 60,
                j0: 60,
                i1: 61,
                j1: 61,
                state: RegionBakeState::Stale,
                selected: false,
            },
        ];
        let ctx = RegionCommandContext {
            world: Some(Path::new("worlds/demo/world.toml")),
            seed: 42,
            regions_path: Some(Path::new("worlds/demo/regions.toml")),
            items: None,
            rivers_override: None,
        };
        let regions_summary = RegionStatusSummary::from_boxes(&boxes, 6_371_000.0, &ctx);

        let cells = vec![
            WorldSampleCell {
                continent: 0.4,
                elevation_m: 850.0,
                is_land: true,
                temperature_c: 14.0,
                precipitation_mm: 900.0,
                relief_class: 2,
                hardness: 0.65,
                uplift: 32.0,
                dominant_material_id: 2,
                dominant_material_rgb: [90, 140, 80],
            };
            8 * 4
        ];
        let preview = WorldMapPreview::from_cells(draft.clone(), 8, 4, cells).unwrap();

        let mut h = held(&f, layout.clone());
        h.world = WorldView {
            draft,
            preview: Some(preview),
            world_path: Some("worlds/demo/world.toml".into()),
            world_toml: explorer.to_toml().unwrap(),
            summary,
            regions_summary,
            ..WorldView::default()
        };

        let mut rig = Rig::new(&layout);
        rig.settle(&data(&h));
        rig.click(&data(&h), rig.mark("tab:world"));
        rig.settle(&data(&h));
        assert_eq!(rig.st.world_section, WorldSection::Explorer);

        // Explorer shows map region overlay toggle and readiness strip quick jump.
        assert!(rig.st.world_show_regions_on_map);
        rig.click(&data(&h), rig.mark("world:map:toggle_regions"));
        rig.settle(&data(&h));
        assert!(!rig.st.world_show_regions_on_map);

        // Jump straight to Inspector via the readiness strip button.
        rig.click(&data(&h), rig.mark("world:regions_inspect"));
        rig.settle(&data(&h));
        assert_eq!(rig.st.world_section, WorldSection::Inspector);

        // Left panel stays within exact layout width.
        let left = rig.st.covered.iter().find(|r| (r.width() - layout.left_width).abs() < 2.0).expect("left panel");
        assert!((left.width() - layout.left_width).abs() < 2.0, "{left:?}");

        // Copy hashes copies base_hash and definition_hash.
        rig.click(&data(&h), rig.mark("world:inspector:copy_hashes"));
        assert!(
            rig.copied.last().is_some_and(|s| s.contains("base_hash=") && s.contains("definition_hash=")),
            "expected copied hashes, got {:?}",
            rig.copied
        );

        // Batch bake and open-ready buttons copy exact CLI commands.
        assert!(rig.st.mark("world:inspector:region_counts").is_some());
        rig.click(&data(&h), rig.mark("world:inspector:copy_batch_bake"));
        assert!(
            rig.copied.last().is_some_and(|s| s.starts_with("cargo xtask bake-region --world worlds/demo/world.toml")),
            "expected batch bake command, got {:?}",
            rig.copied
        );
        rig.click(&data(&h), rig.mark("world:inspector:copy_open_ready"));
        assert!(
            rig.copied
                .last()
                .is_some_and(|s| s.contains("planet -- editor --world worlds/demo/world.toml --regions worlds/demo/regions.toml")),
            "expected open command, got {:?}",
            rig.copied
        );

        // Per-region Fly, Select, and single-region Copy bake work.
        assert_eq!(rig.click(&data(&h), rig.mark("world:inspector:region_fly:alps")), vec![Event::FlyToRegion("alps".into())]);
        assert_eq!(rig.click(&data(&h), rig.mark("world:inspector:region_sel:fjord")), vec![Event::SelectRegion("fjord".into())]);
        rig.click(&data(&h), rig.mark("world:inspector:region_bake:fjord"));
        assert!(rig.copied.last().is_some_and(|s| s.contains("--name fjord")), "expected single-region bake command, got {:?}", rig.copied);
    }

    // spec: WDEF-021, LOOK-015, VIEW-018
    #[test]
    fn unified_material_ui_popout_srgb_picker_degree_handles_and_crud_buttons() {
        use planet_editor::material_look::MaterialLookEditor;
        use planet_frame::look::file::LookFile;
        use planet_world_def::surface_material::SurfaceMaterialTable;
        use planet_world_def::BodyId;

        let layout = Layout::default();
        let f = fixture();
        let table = SurfaceMaterialTable::earth();
        let look = MaterialLookEditor::new(BodyId::PLANET, table.clone(), LookFile::default(), Vec::new(), None);
        let mut h = held(&f, layout.clone());
        h.materials = MaterialsView {
            look_on: true,
            fallback_albedo: [0.35, 0.30, 0.25],
            fallback_roughness: 0.75,
            rows: look.rows(),
            material_table: Some(table.clone()),
            can_undo: true,
            undo_count: 2,
            ..MaterialsView::default()
        };

        let mut rig = Rig::new(&layout);
        rig.settle(&data(&h));
        rig.click(&data(&h), rig.mark("tab:materials"));
        rig.settle(&data(&h));

        // Left panel is resizable while defaulting to exact layout.left_width on settle (VIEW-018 120..=800).
        let left = rig.st.covered.iter().find(|r| (r.width() - layout.left_width).abs() < 2.0).expect("left panel");
        assert!((left.width() - layout.left_width).abs() < 2.0);
        // Valid VIEW-018 boundary widths (e.g. 160 px and 700 px) are honored unclamped.
        let narrow_layout = Layout { left_width: 160.0, ..Layout::default() };
        let mut narrow_h = held(&f, narrow_layout.clone());
        narrow_h.materials = h.materials.clone();
        let mut narrow_rig = Rig::new(&narrow_layout);
        narrow_rig.settle(&data(&narrow_h));
        assert!(narrow_rig.st.covered.iter().any(|r| (r.width() - 160.0).abs() < 2.0), "160 px VIEW-018 width honored");

        // Undo/Redo, Pop-out, CRUD bar, sRGB picker, and unified card buttons all exist.
        assert_eq!(rig.click(&data(&h), rig.mark("materials:undo")), vec![Event::MaterialUndo]);
        assert!(rig.st.mark("materials:redo").is_some());
        assert!(rig.st.mark("materials:add_name").is_some());
        assert!(rig.st.mark("materials:add_substrate").is_some());
        assert!(rig.st.mark("materials:add_overlay").is_some());
        assert!(rig.st.mark("materials:srgb_picker").is_some());
        assert!(rig.st.mark("materials:goto_rules").is_some());

        // Selected material defaults to #1 (rock); Clone & Delete buttons emit matching events.
        assert_eq!(rig.click(&data(&h), rig.mark("materials:clone")), vec![Event::MaterialClone(1)]);
        assert_eq!(rig.click(&data(&h), rig.mark("materials:delete")), vec![Event::MaterialDelete(1)]);

        // "Edit curves" jumps into Curve Studio with Slope (deg) active and draggable handles on rock's curve.
        rig.click(&data(&h), rig.mark("materials:edit_curves"));
        rig.settle(&data(&h));
        assert_eq!(rig.st.materials_section, MaterialsSection::CurveStudio);
        assert!(rig.st.curve_slope_in_deg);
        assert!(rig.st.mark("curves:mat:slope_deg").is_some());
        let h0 = rig.mark("curves:mat:handle:0");
        assert!(rig.st.mark("curves:mat:handle:1").is_some());

        // Drag handle 0 left by 20 px on the 1D plot -> emits live Event::CurveMaterialSetResponse with changed slope_cos.
        let dst = Pos2::new((h0.x - 20.0).max(0.0), h0.y);
        let mut drag_ev = rig.pass(&data(&h), vec![Raw::PointerMoved(h0)]);
        drag_ev.extend(rig.pass(
            &data(&h),
            vec![Raw::PointerButton { pos: h0, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE }],
        ));
        drag_ev.extend(rig.pass(&data(&h), vec![Raw::PointerMoved(dst)]));
        drag_ev.extend(rig.pass(
            &data(&h),
            vec![Raw::PointerButton { pos: dst, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE }],
        ));
        let orig_at = table.substrates[0].responses[0].at;
        let dragged = drag_ev.iter().find_map(|e| match e {
            Event::CurveMaterialSetResponse { at, .. } => Some(*at),
            _ => None,
        });
        assert!(dragged.is_some_and(|at| at != orig_at && at[3] > orig_at[3]), "expected handle drag to move slope_cos: {drag_ev:?}");

        // Pop-out Studio opens a floating window covered rect and avoids duplicating docked studio.
        rig.click(&data(&h), rig.mark("curves:mat:popout"));
        rig.settle(&data(&h));
        assert!(rig.st.curve_popout);
        let win_rect = rig.st.mark("curves:mat:popout_window").expect("popout Curve Studio window rendered");
        assert!(rig.st.covered.contains(&win_rect));
    }

    // spec: VIEW-069, CON-14
    #[test]
    fn world_tab_region_zoom_controls_single_texture_and_3d_preview_cli() {
        use std::path::Path;

        use planet_editor::world_explorer::{MapViewport, WorldExplorer, WorldMapPreview, WorldSampleCell};
        use planet_editor::world_inspector::{RegionBakeState, RegionBoxInput, RegionCommandContext, RegionStatusSummary, WorldDefSummary};
        use planet_world_def::WorldDefinition;

        let f = fixture();
        let layout = Layout::default();
        let def = WorldDefinition::single_planet(6_371_000.0, 14);
        let explorer = WorldExplorer::from_definition(&def, BodyId::PLANET, Some("worlds/demo/world.toml".into())).unwrap();
        let draft = explorer.draft().clone();
        let summary = WorldDefSummary::from_definition(&def, BodyId::PLANET);
        let boxes = vec![RegionBoxInput {
            name: "alps".into(),
            face: 0,
            tiles_per_edge: 128,
            i0: 60,
            j0: 60,
            i1: 62,
            j1: 62,
            state: RegionBakeState::Ready,
            selected: true,
        }];
        let ctx = RegionCommandContext {
            world: Some(Path::new("worlds/demo/world.toml")),
            seed: 14,
            regions_path: Some(Path::new("worlds/demo/regions.toml")),
            items: None,
            rivers_override: None,
        };
        let regions_summary = RegionStatusSummary::from_boxes(&boxes, 6_371_000.0, &ctx);
        let alps_vp = regions_summary.footprints[0].viewport;

        let cell = WorldSampleCell {
            continent: 0.5,
            elevation_m: 1200.0,
            is_land: true,
            temperature_c: 10.0,
            precipitation_mm: 900.0,
            relief_class: 3,
            hardness: 0.7,
            uplift: 40.0,
            dominant_material_id: 1,
            dominant_material_rgb: [120, 120, 120],
        };
        let preview = WorldMapPreview::from_cells_in_viewport(draft.clone(), alps_vp, 8, 8, vec![cell; 64]).unwrap();

        let mut h = held(&f, layout.clone());
        h.world = WorldView {
            draft,
            viewport: alps_vp,
            preview: Some(preview),
            preview_ticket: 1,
            world_path: Some("worlds/demo/world.toml".into()),
            world_toml: explorer.to_toml().unwrap(),
            summary,
            regions_summary,
            ..WorldView::default()
        };
        h.regions.has_file = true;
        h.regions.rows.push(crate::regionedit::RegionRow {
            name: "alps".into(),
            face: 0,
            width: 3,
            height: 3,
            tiles: "60..=62 x 60..=62".into(),
            state: planet_cache::regions_file::RegionState::Ready,
            selected: true,
            open_command: None,
        });

        let mut rig = Rig::new(&layout);
        rig.settle(&data(&h));
        rig.click(&data(&h), rig.mark("tab:world"));
        rig.settle(&data(&h));

        // Cached map texture uploads once across idle settles and invalidates when preview_ticket advances (material Refresh).
        assert_eq!(rig.st.world_map_tex_uploads, 1, "single upload for unchanged preview");
        rig.settle(&data(&h));
        assert_eq!(rig.st.world_map_tex_uploads, 1, "idle frames reuse cached texture");
        h.world.preview_ticket = 2;
        rig.settle(&data(&h));
        assert_eq!(rig.st.world_map_tex_uploads, 2, "advancing preview_ticket re-uploads texture");

        // Zoom controls emit WorldSetViewport events cleanly.
        assert!(rig.st.mark("world:zoom:region_combo").is_some());
        assert!(rig.st.mark("world:map:viewport_info").is_some());
        let zoom_in = rig.click(&data(&h), rig.mark("world:zoom:in"));
        assert!(matches!(zoom_in.as_slice(), [Event::WorldSetViewport(vp)] if vp.lat_span_deg() < alps_vp.lat_span_deg()));
        let zoom_glob = rig.click(&data(&h), rig.mark("world:zoom:global"));
        assert_eq!(zoom_glob, vec![Event::WorldSetViewport(MapViewport::GLOBAL)]);

        // Clicking the center of the zoomed map emits WorldClickMap at the zoomed viewport's center (not 0°, 0°!).
        let map_center = rig.mark("world:map");
        let click_ev = rig.click(&data(&h), map_center);
        let expected_c = alps_vp.center();
        assert!(
            matches!(
                click_ev.as_slice(),
                [Event::WorldClickMap { lat_deg, lon_deg }]
                    if (lat_deg - expected_c.lat_deg).abs() < 0.5 && (lon_deg - expected_c.lon_deg).abs() < 0.5
            ),
            "expected zoomed click near {expected_c:?}, got {click_ev:?}"
        );

        // Copy 3D preview CLI copies the unbaked preview command focused on the zoomed viewport center.
        rig.click(&data(&h), rig.mark("world:copy_3d_preview"));
        assert!(
            rig.copied
                .last()
                .is_some_and(|s| s.starts_with("cargo run --release -p planet -- editor --world worlds/demo/world.toml --site")),
            "expected 3D preview CLI, got {:?}",
            rig.copied
        );

        // Inspector "Zoom 2D" button switches back to Explorer and emits WorldSetViewport(alps_vp).
        rig.click(&data(&h), rig.mark("world:section:inspector"));
        rig.settle(&data(&h));
        let insp_zoom = rig.click(&data(&h), rig.mark("world:inspector:region_zoom:alps"));
        assert_eq!(insp_zoom, vec![Event::WorldSetViewport(alps_vp)]);
        assert_eq!(rig.st.world_section, WorldSection::Explorer);

        // World -> Regions "Zoom 2D" button also switches back to Explorer and emits WorldSetViewport(alps_vp).
        rig.click(&data(&h), rig.mark("world:section:regions"));
        rig.settle(&data(&h));
        let reg_zoom = rig.click(&data(&h), rig.mark("world:regions:zoom:alps"));
        assert_eq!(reg_zoom, vec![Event::WorldSetViewport(alps_vp)]);
        assert_eq!(rig.st.world_section, WorldSection::Explorer);
    }
}
