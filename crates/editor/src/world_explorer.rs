//! Pure-CPU World Generator & Seed Explorer model (`1O-1`): validated world-definition editing,
//! deterministic seed exploration, canonical TOML round-trip & atomic saves (`CON-05`), and
//! equirectangular global map projection, area-weighted summary stats, and deterministic layer
//! colorization (`CON-11`, `CON-14`).
//!
//! GPU-free and independent of `planet-generators`: `1O-2` feeds sampled [`WorldSampleCell`] grids
//! from a background worker into [`WorldMapPreview`], and `panels.rs` renders layers and handles
//! click-to-fly / hover inspection via [`equirect_uv_to_geo`], [`geo_to_equirect_uv`], and
//! [`WorldMapPreview::cell_at_uv`].

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use planet_core::surface::DEG_TO_RAD;
use planet_core::Vec3;
use planet_world_def::toml_io::{parse_definition, to_toml};
use planet_world_def::{
    body_radius_path, body_relief_scale_path, body_sea_level_path, body_sea_min_area_path, valid_implementation_id, BodyId, GenContext,
    NodeValue, WorldDefinition, DEFAULT_SEA_LEVEL_M, EARTH_OCEAN_MIN_AREA_FRACTION, RELIEF_SCALE_RANGE,
};

use crate::polyline::GeoPoint;

/// Minimum allowed planetary radius in metres.
pub const MIN_RADIUS_M: f64 = 1_000.0;
/// Maximum allowed planetary radius in metres (respects `GEN-222`'s `6.0e7` max break-up radius).
pub const MAX_RADIUS_M: f64 = 60_000_000.0;
/// Minimum allowed sea level offset in metres.
pub const MIN_SEA_LEVEL_M: f64 = -9_000.0;
/// Maximum allowed sea level offset in metres.
pub const MAX_SEA_LEVEL_M: f64 = 9_000.0;
/// Minimum allowed sea minimum-area fraction (`WDEF-006`).
pub const MIN_SEA_MIN_AREA_FRACTION: f64 = 0.0;
/// Maximum allowed sea minimum-area fraction (`WDEF-006`).
pub const MAX_SEA_MIN_AREA_FRACTION: f64 = 1.0;
/// Minimum allowed relief scale factor (`WDEF-017`, `RELIEF_SCALE_RANGE.0`).
pub const MIN_RELIEF_SCALE: f64 = RELIEF_SCALE_RANGE.0;
/// Maximum allowed relief scale factor (`WDEF-017`, `RELIEF_SCALE_RANGE.1`).
pub const MAX_RELIEF_SCALE: f64 = RELIEF_SCALE_RANGE.1;
/// Maximum width or height accepted by [`WorldMapPreview::from_cells`].
pub const MAX_PREVIEW_DIM: usize = 512;

/// Canonical relief class display names in `GEN-093` index order (`0..8`).
pub const RELIEF_CLASS_NAMES: [&str; 8] =
    ["plain", "rolling plain", "hills", "mountains", "high mountains", "plateau", "badlands", "sand sea"];

/// Canonical relief class RGB palette matching `GEN-103` preview sheets (`0..8`).
pub const RELIEF_CLASS_COLORS: [[u8; 3]; 8] =
    [[120, 170, 90], [175, 195, 100], [205, 175, 100], [140, 100, 70], [235, 235, 245], [225, 140, 60], [190, 60, 50], [240, 220, 120]];

const OCEAN_RGB: [u8; 3] = [18, 36, 70];
/// Reference active-belt uplift (`U_BELT` in `GEN-123`) for saturating the uplift color ramp.
const UPLIFT_RAMP_MAX: f64 = 70.0;

fn clean_zero(v: f64) -> f64 {
    if v == 0.0 {
        0.0
    } else {
        v
    }
}

fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

/// Returns a copy of `def` with all authored items removed so `toml_io::to_toml` always succeeds,
/// while preserving all nodes, `height_field`, `site`, `surface_material`, and `relief` tables.
fn strip_items(def: &WorldDefinition) -> Result<WorldDefinition, String> {
    let mut clean = WorldDefinition::empty();
    for (path, value) in def.nodes() {
        clean.set(path, value);
    }
    if let Some(id) = def.height_field() {
        clean.set_height_field(id);
    }
    if let Some((lat, lon)) = def.site() {
        clean.set_site(lat, lon);
    }
    for body in def.surface_material_bodies() {
        if let Some(table) = def.explicit_surface_material(body) {
            clean.set_surface_material(body, table.clone())?;
        }
    }
    for body in def.relief_bodies() {
        if let Some(table) = def.relief(body) {
            clean.set_relief(body, table.clone());
        }
    }
    Ok(clean)
}

/// Applies `draft` for `body` onto `base`, preserving all other bodies, liquids, custom nodes,
/// `[surface_material.*]`, and `[relief.*]`, stripping authored items, and omitting optional
/// nodes when absent in `base` and still equal to their defaults so unchanged worlds keep the
/// exact same `base_hash()`.
fn apply_draft_to_definition(base: &WorldDefinition, body: BodyId, draft: &WorldDraft) -> Result<WorldDefinition, String> {
    draft.validate()?;
    let radius_path = body_radius_path(body);
    let sea_level_path = body_sea_level_path(body);
    let sea_min_area_path = body_sea_min_area_path(body);
    let relief_scale_path = body_relief_scale_path(body);

    let had_sea_level = base.get(&sea_level_path).is_some();
    let had_sea_min_area = base.get(&sea_min_area_path).is_some();
    let had_relief_scale = base.get(&relief_scale_path).is_some();

    let mut out = WorldDefinition::empty();
    for (path, value) in base.nodes() {
        if path == WorldDefinition::SEED_PATH
            || path == radius_path
            || path == sea_level_path
            || path == sea_min_area_path
            || path == relief_scale_path
        {
            continue;
        }
        out.set(path, value);
    }

    out.set(WorldDefinition::SEED_PATH, NodeValue::U64(draft.seed));
    out.set(&radius_path, NodeValue::F64(draft.radius_m));

    if had_sea_level || draft.sea_level_m != DEFAULT_SEA_LEVEL_M {
        out.set(&sea_level_path, NodeValue::F64(draft.sea_level_m));
    }
    if had_sea_min_area || draft.sea_min_area_fraction.to_bits() != EARTH_OCEAN_MIN_AREA_FRACTION.to_bits() {
        out.set(&sea_min_area_path, NodeValue::F64(draft.sea_min_area_fraction));
    }
    if had_relief_scale || draft.relief_scale != 1.0 {
        out.set(&relief_scale_path, NodeValue::F64(draft.relief_scale));
    }

    if let Some(ref id) = draft.height_field {
        out.set_height_field(id);
    }
    if let Some((lat, lon)) = draft.site {
        out.set_site(lat, lon);
    }

    for b in base.surface_material_bodies() {
        if let Some(table) = base.explicit_surface_material(b) {
            out.set_surface_material(b, table.clone())?;
        }
    }
    for b in base.relief_bodies() {
        if let Some(table) = base.relief(b) {
            out.set_relief(b, table.clone());
        }
    }

    Ok(out)
}

/// Editable generator parameters for one body in a [`WorldDefinition`].
#[derive(Clone, Debug, PartialEq)]
pub struct WorldDraft {
    pub seed: u64,
    pub radius_m: f64,
    pub sea_level_m: f64,
    pub sea_min_area_fraction: f64,
    pub relief_scale: f64,
    pub height_field: Option<String>,
    pub site: Option<(f64, f64)>,
}

impl WorldDraft {
    /// Extracts the editable world generator settings for `body` from `def` and validates them.
    pub fn from_definition(def: &WorldDefinition, body: BodyId) -> Result<WorldDraft, String> {
        let ctx = GenContext::new(def);
        let seed = ctx.world_seed().map_err(|e| e.to_string())?;
        let radius_m = ctx.body_radius_m(body).map_err(|e| e.to_string())?;
        let sea = def.sea(body).map_err(|e| e.to_string())?;
        let relief_scale = ctx.relief_scale(body).map_err(|e| e.to_string())?;
        let draft = WorldDraft {
            seed,
            radius_m,
            sea_level_m: sea.level_m,
            sea_min_area_fraction: sea.min_area_fraction,
            relief_scale,
            height_field: def.height_field().map(str::to_string),
            site: def.site(),
        };
        draft.validate()?;
        Ok(draft)
    }

    /// Validates every field against its allowed finite bounds, naming the field and range on error.
    pub fn validate(&self) -> Result<(), String> {
        if !self.radius_m.is_finite() || !(MIN_RADIUS_M..=MAX_RADIUS_M).contains(&self.radius_m) {
            return Err(format!("radius_m must be finite and within [{MIN_RADIUS_M}, {MAX_RADIUS_M}], got {}", self.radius_m));
        }
        if !self.sea_level_m.is_finite() || !(MIN_SEA_LEVEL_M..=MAX_SEA_LEVEL_M).contains(&self.sea_level_m) {
            return Err(format!("sea_level_m must be finite and within [{MIN_SEA_LEVEL_M}, {MAX_SEA_LEVEL_M}], got {}", self.sea_level_m));
        }
        if !self.sea_min_area_fraction.is_finite()
            || !(MIN_SEA_MIN_AREA_FRACTION..=MAX_SEA_MIN_AREA_FRACTION).contains(&self.sea_min_area_fraction)
        {
            return Err(format!(
                "sea_min_area_fraction must be finite and within [{MIN_SEA_MIN_AREA_FRACTION}, {MAX_SEA_MIN_AREA_FRACTION}], got {}",
                self.sea_min_area_fraction
            ));
        }
        if !self.relief_scale.is_finite() || !(MIN_RELIEF_SCALE..=MAX_RELIEF_SCALE).contains(&self.relief_scale) {
            return Err(format!(
                "relief_scale must be finite and within [{MIN_RELIEF_SCALE}, {MAX_RELIEF_SCALE}], got {}",
                self.relief_scale
            ));
        }
        if let Some(ref id) = self.height_field {
            if !valid_implementation_id(id) {
                return Err(format!(
                    "height_field must be a non-empty implementation id of ASCII letters, digits, '_' and '-', got '{id}'"
                ));
            }
        }
        if let Some((lat_deg, lon_deg)) = self.site {
            if !lat_deg.is_finite() || !(-90.0..=90.0).contains(&lat_deg) {
                return Err(format!("site latitude must be finite and within [-90, 90], got {lat_deg}"));
            }
            if !lon_deg.is_finite() || !(-180.0..=180.0).contains(&lon_deg) {
                return Err(format!("site longitude must be finite and within [-180, 180], got {lon_deg}"));
            }
        }
        Ok(())
    }
}

/// Pure-CPU stateful editor over a body's world generator parameters and `world.toml` persistence.
#[derive(Clone, Debug)]
pub struct WorldExplorer {
    body: BodyId,
    baseline_def: WorldDefinition,
    baseline: WorldDraft,
    current: WorldDraft,
    save_path: Option<PathBuf>,
    dirty: bool,
    reroll_step: u64,
}

impl WorldExplorer {
    /// Creates an explorer bound to `body` from `def` and an optional `save_path`.
    /// Any authored items present in `def` are stripped from the stored baseline definition so
    /// canonical TOML serialization always succeeds (`LoadError::ItemsNotSupported`).
    pub fn from_definition(def: &WorldDefinition, body: BodyId, save_path: Option<PathBuf>) -> Result<Self, String> {
        let draft = WorldDraft::from_definition(def, body)?;
        let baseline_def = strip_items(def)?;
        Ok(Self { body, baseline_def, baseline: draft.clone(), current: draft, save_path, dirty: false, reroll_step: 0 })
    }

    pub fn body(&self) -> BodyId {
        self.body
    }

    pub fn draft(&self) -> &WorldDraft {
        &self.current
    }

    pub fn baseline(&self) -> &WorldDraft {
        &self.baseline
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    pub fn save_path(&self) -> Option<&Path> {
        self.save_path.as_deref()
    }

    pub fn set_save_path(&mut self, path: Option<PathBuf>) {
        self.save_path = path;
    }

    /// Replaces both baseline and current state after an external reload, clearing `dirty`.
    /// Leaves state untouched if `def` fails validation.
    pub fn sync_external(&mut self, def: &WorldDefinition) -> Result<(), String> {
        let draft = WorldDraft::from_definition(def, self.body)?;
        let baseline_def = strip_items(def)?;
        self.baseline_def = baseline_def;
        self.baseline = draft.clone();
        self.current = draft;
        self.dirty = false;
        self.reroll_step = 0;
        Ok(())
    }

    /// Restores the current draft to `baseline` and clears `dirty`.
    pub fn reset(&mut self) {
        self.current = self.baseline.clone();
        self.dirty = false;
    }

    fn commit(&mut self, candidate: WorldDraft) -> Result<(), String> {
        candidate.validate()?;
        self.current = candidate;
        self.dirty = self.current != self.baseline;
        Ok(())
    }

    pub fn set_seed(&mut self, seed: u64) {
        self.current.seed = seed;
        self.dirty = self.current != self.baseline;
    }

    /// Advances the seed by 1 (wrapping at `u64::MAX`) and returns the new seed.
    pub fn next_seed(&mut self) -> u64 {
        let next = self.current.seed.wrapping_add(1);
        self.set_seed(next);
        next
    }

    /// Deterministically generates a fresh well-distributed seed via SplitMix64 mixing
    /// `(current.seed, reroll_step)` and returns it.
    pub fn reroll_seed(&mut self) -> u64 {
        self.reroll_step = self.reroll_step.wrapping_add(1);
        let mixed = splitmix64(self.current.seed ^ splitmix64(self.reroll_step));
        let next = if mixed == self.current.seed { mixed.wrapping_add(1) } else { mixed };
        self.set_seed(next);
        next
    }

    pub fn set_radius_m(&mut self, radius_m: f64) -> Result<(), String> {
        let mut next = self.current.clone();
        next.radius_m = clean_zero(radius_m);
        self.commit(next)
    }

    pub fn set_sea_level_m(&mut self, sea_level_m: f64) -> Result<(), String> {
        let mut next = self.current.clone();
        next.sea_level_m = clean_zero(sea_level_m);
        self.commit(next)
    }

    pub fn set_sea_min_area_fraction(&mut self, frac: f64) -> Result<(), String> {
        let mut next = self.current.clone();
        next.sea_min_area_fraction = clean_zero(frac);
        self.commit(next)
    }

    pub fn set_relief_scale(&mut self, scale: f64) -> Result<(), String> {
        let mut next = self.current.clone();
        next.relief_scale = clean_zero(scale);
        self.commit(next)
    }

    pub fn set_site(&mut self, site: Option<(f64, f64)>) -> Result<(), String> {
        let mut next = self.current.clone();
        next.site = site.map(|(lat, lon)| (clean_zero(lat), clean_zero(lon)));
        self.commit(next)
    }

    pub fn set_height_field(&mut self, id: Option<String>) -> Result<(), String> {
        let mut next = self.current.clone();
        next.height_field = id;
        self.commit(next)
    }

    /// Materializes a [`WorldDefinition`] from `baseline_def` with the current draft applied.
    pub fn to_definition(&self) -> Result<WorldDefinition, String> {
        apply_draft_to_definition(&self.baseline_def, self.body, &self.current)
    }

    /// Serializes the materialized definition to canonical TOML and verifies `parse_definition`
    /// round-trip equality.
    pub fn to_toml(&self) -> Result<String, String> {
        let def = self.to_definition()?;
        serialize_verified(&def)
    }

    /// Atomically saves the current draft to `path`. If `path` already exists on disk, reads and
    /// parses it first so external edits (such as `[surface_material.*]` or `[relief.*]`) are
    /// preserved, applies the current draft fields, verifies canonical TOML round-trip equality,
    /// writes via hidden `.tmp` + `sync_all()` + rename, and updates baseline/dirty/save_path.
    pub fn save_to(&mut self, path: &Path) -> Result<(), String> {
        static COUNTER: AtomicU64 = AtomicU64::new(0);

        self.current.validate()?;
        let base = if path.exists() {
            let existing = std::fs::read_to_string(path).map_err(|e| format!("reading {}: {e}", path.display()))?;
            parse_definition(&existing).map_err(|e| format!("parsing {}: {e}", path.display()))?
        } else {
            self.baseline_def.clone()
        };

        let merged = apply_draft_to_definition(&base, self.body, &self.current)?;
        let text = serialize_verified(&merged)?;

        let parent = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or_else(|| Path::new("."));
        std::fs::create_dir_all(parent).map_err(|e| format!("creating {}: {e}", parent.display()))?;
        let fname = path.file_name().and_then(|s| s.to_str()).unwrap_or("world.toml");
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let temp = parent.join(format!(".{fname}.{}.{n}.tmp", std::process::id()));

        let write_and_swap = || -> Result<(), String> {
            {
                let mut file = std::fs::File::create(&temp).map_err(|e| format!("creating {}: {e}", temp.display()))?;
                file.write_all(text.as_bytes()).map_err(|e| format!("writing {}: {e}", temp.display()))?;
                file.sync_all().map_err(|e| format!("flushing {}: {e}", temp.display()))?;
            }
            std::fs::rename(&temp, path).map_err(|e| format!("moving {} into {}: {e}", temp.display(), path.display()))
        };
        if let Err(err) = write_and_swap() {
            let _ = std::fs::remove_file(&temp);
            return Err(err);
        }

        self.baseline_def = merged;
        self.baseline = self.current.clone();
        self.dirty = false;
        self.save_path = Some(path.to_path_buf());
        Ok(())
    }

    /// Atomically saves to the configured `save_path`, returning the saved path.
    pub fn save(&mut self) -> Result<PathBuf, String> {
        let path = self.save_path.clone().ok_or_else(|| "no save path configured for world definition".to_string())?;
        self.save_to(&path)?;
        Ok(path)
    }
}

fn serialize_verified(def: &WorldDefinition) -> Result<String, String> {
    let text = to_toml(def).map_err(|e| format!("serializing world definition: {e}"))?;
    let parsed = parse_definition(&text).map_err(|e| format!("world definition failed round-trip parse check: {e}"))?;
    if parsed != *def {
        return Err("world definition failed round-trip equality check".to_string());
    }
    Ok(text)
}

/// Visual layers rendered by [`WorldMapPreview::render_layer`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WorldMapLayer {
    #[default]
    Elevation,
    Continents,
    ReliefClass,
    Temperature,
    Precipitation,
    Hardness,
    Uplift,
    DominantMaterial,
}

impl WorldMapLayer {
    /// All map layers in canonical UI order.
    pub const ALL: [WorldMapLayer; 8] = [
        WorldMapLayer::Elevation,
        WorldMapLayer::Continents,
        WorldMapLayer::ReliefClass,
        WorldMapLayer::Temperature,
        WorldMapLayer::Precipitation,
        WorldMapLayer::Hardness,
        WorldMapLayer::Uplift,
        WorldMapLayer::DominantMaterial,
    ];

    /// Stable machine-readable key for persistence and diagnostics.
    pub fn key(self) -> &'static str {
        match self {
            WorldMapLayer::Elevation => "elevation",
            WorldMapLayer::Continents => "continents",
            WorldMapLayer::ReliefClass => "relief_class",
            WorldMapLayer::Temperature => "temperature",
            WorldMapLayer::Precipitation => "precipitation",
            WorldMapLayer::Hardness => "hardness",
            WorldMapLayer::Uplift => "uplift",
            WorldMapLayer::DominantMaterial => "dominant_material",
        }
    }

    /// Human-readable display title.
    pub fn title(self) -> &'static str {
        match self {
            WorldMapLayer::Elevation => "Elevation",
            WorldMapLayer::Continents => "Continents",
            WorldMapLayer::ReliefClass => "Relief Class",
            WorldMapLayer::Temperature => "Temperature",
            WorldMapLayer::Precipitation => "Precipitation",
            WorldMapLayer::Hardness => "Hardness",
            WorldMapLayer::Uplift => "Uplift",
            WorldMapLayer::DominantMaterial => "Dominant Material",
        }
    }
}

/// Returns `(lat_deg, lon_deg)` at the center of cell `(col, row)` in a `width × height`
/// equirectangular grid with north at the top (`row = 0`) and west at the left (`col = 0`).
pub fn equirect_lat_lon(col: usize, row: usize, width: usize, height: usize) -> (f64, f64) {
    if width == 0 || height == 0 {
        return (0.0, 0.0);
    }
    let u = (col as f64 + 0.5) / width as f64;
    let v = (row as f64 + 0.5) / height as f64;
    let lat_deg = 90.0 - v * 180.0;
    let lon_deg = -180.0 + u * 360.0;
    (clean_zero(lat_deg), clean_zero(lon_deg))
}

/// Returns the unit direction on the sphere for cell `(col, row)` in a `width × height`
/// equirectangular grid, matching [`Vec3::from_lat_lon`] using `libm` (`CON-11`, `CON-14`).
pub fn equirect_direction(col: usize, row: usize, width: usize, height: usize) -> Vec3 {
    let (lat_deg, lon_deg) = equirect_lat_lon(col, row, width, height);
    let lat_rad = lat_deg * DEG_TO_RAD;
    let lon_rad = lon_deg * DEG_TO_RAD;
    let cos_lat = libm::cos(lat_rad);
    Vec3::new(cos_lat * libm::cos(lon_rad), cos_lat * libm::sin(lon_rad), libm::sin(lat_rad))
}

/// Maps normalized `[0, 1] × [0, 1]` preview widget coordinates `(u, v)` (top-left `(0, 0)` =
/// `(+90°, -180°)`) to a canonical [`GeoPoint`].
pub fn equirect_uv_to_geo(u: f64, v: f64) -> GeoPoint {
    let uc = if u.is_finite() { u.clamp(0.0, 1.0) } else { 0.5 };
    let vc = if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.5 };
    let lat_deg = 90.0 - vc * 180.0;
    let lon_deg = -180.0 + uc * 360.0;
    GeoPoint::new(lat_deg, lon_deg).canonical()
}

/// Inverse of [`equirect_uv_to_geo`]: maps a [`GeoPoint`] to normalized `[u, v]` in `[0, 1]²`
/// for placing camera or descent-site markers on an equirectangular map widget.
pub fn geo_to_equirect_uv(point: GeoPoint) -> [f64; 2] {
    let lat = if point.lat_deg.is_finite() { point.lat_deg.clamp(-90.0, 90.0) } else { 0.0 };
    let lon = if point.lon_deg.is_finite() { point.lon_deg.clamp(-180.0, 180.0) } else { 0.0 };
    let u = ((lon + 180.0) / 360.0).clamp(0.0, 1.0);
    let v = ((90.0 - lat) / 180.0).clamp(0.0, 1.0);
    [clean_zero(u), clean_zero(v)]
}

/// One sampled cell of an equirectangular world preview grid.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WorldSampleCell {
    pub continent: f32,
    pub elevation_m: f32,
    pub is_land: bool,
    pub temperature_c: f32,
    pub precipitation_mm: f32,
    pub relief_class: u8,
    pub hardness: f32,
    pub uplift: f32,
    pub dominant_material_id: u16,
    pub dominant_material_rgb: [u8; 3],
}

/// Area-weighted (`cos(lat)`) global summary statistics derived from a [`WorldMapPreview`].
#[derive(Clone, Debug, PartialEq)]
pub struct WorldMapStats {
    pub land_fraction: f64,
    pub min_elevation_m: f64,
    pub max_elevation_m: f64,
    pub mean_land_elevation_m: Option<f64>,
    pub mean_temperature_c: f64,
    pub mean_precipitation_mm: f64,
    /// Top 3 relief classes by area share on land, sorted descending.
    pub top_classes: Vec<(u8, f64)>,
    /// Top 4 materials by global area share, sorted descending.
    pub top_materials: Vec<(u16, f64)>,
}

/// Sampled equirectangular global preview grid with area-weighted summary stats and pure-CPU
/// colorization for all [`WorldMapLayer`] variants.
#[derive(Clone, Debug, PartialEq)]
pub struct WorldMapPreview {
    pub draft: WorldDraft,
    pub width: usize,
    pub height: usize,
    pub cells: Vec<WorldSampleCell>,
    pub stats: WorldMapStats,
}

impl WorldMapPreview {
    /// Builds a preview grid from row-major `cells` (length `width * height`, dimensions in
    /// `1..=512`), computing cosine-latitude area-weighted [`WorldMapStats`].
    pub fn from_cells(draft: WorldDraft, width: usize, height: usize, cells: Vec<WorldSampleCell>) -> Result<Self, String> {
        draft.validate()?;
        if !(1..=MAX_PREVIEW_DIM).contains(&width) || !(1..=MAX_PREVIEW_DIM).contains(&height) {
            return Err(format!("preview dimensions must be within 1..={MAX_PREVIEW_DIM}, got {width}x{height}"));
        }
        let expected = width.checked_mul(height).ok_or_else(|| "preview dimensions overflow".to_string())?;
        if cells.len() != expected {
            return Err(format!("expected {expected} cells for {width}x{height} preview, got {}", cells.len()));
        }
        let stats = compute_stats(width, height, &cells);
        Ok(Self { draft, width, height, cells, stats })
    }

    /// Deterministically renders `layer` into a row-major RGB buffer of length `width * height`.
    pub fn render_layer(&self, layer: WorldMapLayer) -> Vec<[u8; 3]> {
        let sea_level = self.draft.sea_level_m;
        self.cells.iter().map(|cell| colorize_cell(cell, layer, sea_level)).collect()
    }

    /// Returns the geographic coordinate and sampled cell under normalized widget coordinate
    /// `(u, v)` in `[0, 1] × [0, 1]`, or `None` if outside bounds or non-finite.
    pub fn cell_at_uv(&self, u: f64, v: f64) -> Option<(GeoPoint, WorldSampleCell)> {
        if !u.is_finite() || !v.is_finite() || !(0.0..=1.0).contains(&u) || !(0.0..=1.0).contains(&v) {
            return None;
        }
        let col = (libm::floor(u * self.width as f64) as usize).min(self.width - 1);
        let row = (libm::floor(v * self.height as f64) as usize).min(self.height - 1);
        let geo = equirect_uv_to_geo(u, v);
        Some((geo, self.cells[row * self.width + col]))
    }
}

fn compute_stats(width: usize, height: usize, cells: &[WorldSampleCell]) -> WorldMapStats {
    let mut total_weight = 0.0;
    let mut land_weight = 0.0;
    let mut land_elev_sum = 0.0;
    let mut temp_sum = 0.0;
    let mut precip_sum = 0.0;
    let mut min_elevation_m = f64::INFINITY;
    let mut max_elevation_m = f64::NEG_INFINITY;
    let mut class_weights: BTreeMap<u8, f64> = BTreeMap::new();
    let mut material_weights: BTreeMap<u16, f64> = BTreeMap::new();

    for row in 0..height {
        let (lat_deg, _) = equirect_lat_lon(0, row, width, height);
        let w = libm::cos(lat_deg * DEG_TO_RAD).max(0.0);
        let row_start = row * width;
        for cell in &cells[row_start..row_start + width] {
            let elev = f64::from(cell.elevation_m);
            if elev.is_finite() {
                if elev < min_elevation_m {
                    min_elevation_m = elev;
                }
                if elev > max_elevation_m {
                    max_elevation_m = elev;
                }
            }
            total_weight += w;
            let temp = f64::from(cell.temperature_c);
            if temp.is_finite() {
                temp_sum += w * temp;
            }
            let precip = f64::from(cell.precipitation_mm);
            if precip.is_finite() {
                precip_sum += w * precip;
            }
            if cell.is_land {
                land_weight += w;
                if elev.is_finite() {
                    land_elev_sum += w * elev;
                }
                *class_weights.entry(cell.relief_class).or_insert(0.0) += w;
            }
            *material_weights.entry(cell.dominant_material_id).or_insert(0.0) += w;
        }
    }

    if !min_elevation_m.is_finite() {
        min_elevation_m = 0.0;
    }
    if !max_elevation_m.is_finite() {
        max_elevation_m = 0.0;
    }

    let land_fraction = if total_weight > 0.0 { land_weight / total_weight } else { 0.0 };
    let mean_land_elevation_m = if land_weight > 0.0 { Some(land_elev_sum / land_weight) } else { None };
    let mean_temperature_c = if total_weight > 0.0 { temp_sum / total_weight } else { 0.0 };
    let mean_precipitation_mm = if total_weight > 0.0 { precip_sum / total_weight } else { 0.0 };

    let mut top_classes: Vec<(u8, f64)> =
        if land_weight > 0.0 { class_weights.into_iter().map(|(c, cw)| (c, cw / land_weight)).collect() } else { Vec::new() };
    top_classes.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    top_classes.truncate(3);

    let mut top_materials: Vec<(u16, f64)> =
        if total_weight > 0.0 { material_weights.into_iter().map(|(m, mw)| (m, mw / total_weight)).collect() } else { Vec::new() };
    top_materials.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    top_materials.truncate(4);

    WorldMapStats {
        land_fraction,
        min_elevation_m,
        max_elevation_m,
        mean_land_elevation_m,
        mean_temperature_c,
        mean_precipitation_mm,
        top_classes,
        top_materials,
    }
}

fn to_rgb_u8(c: [f64; 3]) -> [u8; 3] {
    [libm::round(c[0].clamp(0.0, 255.0)) as u8, libm::round(c[1].clamp(0.0, 255.0)) as u8, libm::round(c[2].clamp(0.0, 255.0)) as u8]
}

fn sample_ramp(stops: &[(f64, [f64; 3])], x: f64) -> [u8; 3] {
    if !x.is_finite() || x <= stops[0].0 {
        return to_rgb_u8(stops[0].1);
    }
    for w in stops.windows(2) {
        let (x0, c0) = w[0];
        let (x1, c1) = w[1];
        if x <= x1 {
            let t = ((x - x0) / (x1 - x0)).clamp(0.0, 1.0);
            return to_rgb_u8([c0[0] + (c1[0] - c0[0]) * t, c0[1] + (c1[1] - c0[1]) * t, c0[2] + (c1[2] - c0[2]) * t]);
        }
    }
    to_rgb_u8(stops[stops.len() - 1].1)
}

fn colorize_cell(cell: &WorldSampleCell, layer: WorldMapLayer, sea_level_m: f64) -> [u8; 3] {
    match layer {
        WorldMapLayer::Elevation => {
            let rel = f64::from(cell.elevation_m) - sea_level_m;
            if rel < 0.0 {
                const SEA_STOPS: [(f64, [f64; 3]); 4] = [
                    (-6000.0, [14.0, 30.0, 64.0]),
                    (-2000.0, [24.0, 56.0, 108.0]),
                    (-200.0, [44.0, 96.0, 156.0]),
                    (0.0, [76.0, 140.0, 186.0]),
                ];
                sample_ramp(&SEA_STOPS, rel)
            } else {
                const LAND_STOPS: [(f64, [f64; 3]); 5] = [
                    (0.0, [64.0, 128.0, 68.0]),
                    (500.0, [144.0, 168.0, 82.0]),
                    (1500.0, [192.0, 152.0, 92.0]),
                    (3000.0, [142.0, 102.0, 82.0]),
                    (5500.0, [248.0, 248.0, 254.0]),
                ];
                sample_ramp(&LAND_STOPS, rel)
            }
        }
        WorldMapLayer::Continents => {
            let c = f64::from(cell.continent);
            if !cell.is_land {
                const SEA_CONT_STOPS: [(f64, [f64; 3]); 2] = [(-1.0, [16.0, 34.0, 68.0]), (0.0, [46.0, 92.0, 146.0])];
                sample_ramp(&SEA_CONT_STOPS, c)
            } else {
                const LAND_CONT_STOPS: [(f64, [f64; 3]); 2] = [(0.0, [118.0, 168.0, 96.0]), (1.0, [214.0, 188.0, 122.0])];
                sample_ramp(&LAND_CONT_STOPS, c)
            }
        }
        WorldMapLayer::ReliefClass => {
            if !cell.is_land {
                OCEAN_RGB
            } else {
                RELIEF_CLASS_COLORS[(cell.relief_class as usize).min(RELIEF_CLASS_COLORS.len() - 1)]
            }
        }
        WorldMapLayer::Temperature => {
            const TEMP_STOPS: [(f64, [f64; 3]); 7] = [
                (-40.0, [36.0, 56.0, 168.0]),
                (-15.0, [52.0, 136.0, 220.0]),
                (0.0, [96.0, 206.0, 214.0]),
                (12.0, [98.0, 188.0, 96.0]),
                (25.0, [238.0, 204.0, 74.0]),
                (35.0, [228.0, 114.0, 48.0]),
                (45.0, [184.0, 36.0, 36.0]),
            ];
            sample_ramp(&TEMP_STOPS, f64::from(cell.temperature_c))
        }
        WorldMapLayer::Precipitation => {
            const PRECIP_STOPS: [(f64, [f64; 3]); 5] = [
                (0.0, [216.0, 186.0, 126.0]),
                (250.0, [204.0, 198.0, 120.0]),
                (800.0, [116.0, 182.0, 118.0]),
                (1800.0, [46.0, 146.0, 162.0]),
                (3500.0, [24.0, 68.0, 152.0]),
            ];
            sample_ramp(&PRECIP_STOPS, f64::from(cell.precipitation_mm))
        }
        WorldMapLayer::Hardness => {
            if !cell.is_land {
                OCEAN_RGB
            } else {
                const HARDNESS_STOPS: [(f64, [f64; 3]); 4] =
                    [(0.0, [214.0, 192.0, 152.0]), (0.35, [168.0, 136.0, 108.0]), (0.7, [112.0, 96.0, 116.0]), (1.0, [54.0, 48.0, 72.0])];
                sample_ramp(&HARDNESS_STOPS, f64::from(cell.hardness))
            }
        }
        WorldMapLayer::Uplift => {
            if !cell.is_land {
                OCEAN_RGB
            } else {
                const UPLIFT_STOPS: [(f64, [f64; 3]); 3] =
                    [(0.0, [25.0, 35.0, 90.0]), (UPLIFT_RAMP_MAX * 0.5, [245.0, 215.0, 90.0]), (UPLIFT_RAMP_MAX, [200.0, 40.0, 30.0])];
                sample_ramp(&UPLIFT_STOPS, f64::from(cell.uplift))
            }
        }
        WorldMapLayer::DominantMaterial => cell.dominant_material_rgb,
    }
}
