//! Pure-CPU World Definition & Region Status Inspector (`1G`): summarizes a [`WorldDefinition`]
//! (hashes, schema, generator settings, liquids, `[surface_material.*]`, `[relief.*]`, authored
//! items/layers, and actionable health notes) and projects `regions.toml` boxes onto the
//! equirectangular global map with bake-readiness counts, spherical area estimates, antimeridian-
//! safe outline polylines, and exact `cargo xtask bake-region` / `planet editor --regions` CLI
//! command builders (`CON-02`, `CON-05`, `CON-11`, `WDEF-019`, `WDEF-021`, `WDEF-023`).
//!
//! GPU-free and independent of `planet-cache` and `planet-generators`.

use std::collections::BTreeMap;
use std::path::Path;

use planet_core::cube::face_to_direction;
use planet_core::{Face, TangentWarp, Vec3};
use planet_world_def::relief::Method;
use planet_world_def::toml_io::SCHEMA_VERSION;
use planet_world_def::{
    body_radius_path, body_relief_scale_path, body_sea_level_path, body_sea_liquid_path, body_sea_min_area_path, BodyId, GenContext,
    LiquidKindId, WorldDefinition, DEFAULT_SEA_LEVEL_M, EARTH_OCEAN_MIN_AREA_FRACTION, LAYER_STACK,
};

use crate::polyline::GeoPoint;
use crate::world_explorer::{equirect_uv_to_geo, geo_to_equirect_uv, MapViewport};

/// Samples per L-tile edge when projecting a region box outline to equirectangular `[u, v]`.
pub const MAP_SAMPLES_PER_TILE: usize = 4;

/// Severity of an automated world-definition health note.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HealthSeverity {
    Info,
    Warning,
}

/// One actionable diagnostic or configuration note produced by [`WorldDefSummary::from_definition`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorldHealthNote {
    pub severity: HealthSeverity,
    pub code: &'static str,
    pub message: String,
}

/// Pure-CPU snapshot of a [`WorldDefinition`] for authoring inspection (`1G`).
#[derive(Clone, Debug, PartialEq)]
pub struct WorldDefSummary {
    pub schema_version: u32,
    pub body: BodyId,
    pub seed: Option<u64>,
    pub radius_m: Option<f64>,
    pub base_hash: u64,
    pub definition_hash: u64,
    pub height_field: Option<String>,
    pub site: Option<(f64, f64)>,
    pub sea_level_m: f64,
    pub sea_min_area_fraction: f64,
    pub sea_liquid_id: u32,
    pub relief_scale: f64,
    pub liquid_count: usize,
    pub liquids_explicit: bool,
    pub surface_material_explicit: bool,
    pub surface_material_count: usize,
    pub surface_material_substrate_count: usize,
    pub surface_material_overlay_count: usize,
    pub surface_material_rule_count: usize,
    pub relief_table_present: bool,
    pub relief_blend_power: Option<u32>,
    pub relief_recipes: Vec<String>,
    pub authored_item_count: usize,
    pub authored_region_count: usize,
    pub authored_layers: Vec<(String, usize)>,
    pub custom_node_count: usize,
    pub health_notes: Vec<WorldHealthNote>,
}

impl Default for WorldDefSummary {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            body: BodyId::PLANET,
            seed: None,
            radius_m: None,
            base_hash: 0,
            definition_hash: 0,
            height_field: None,
            site: None,
            sea_level_m: DEFAULT_SEA_LEVEL_M,
            sea_min_area_fraction: EARTH_OCEAN_MIN_AREA_FRACTION,
            sea_liquid_id: LiquidKindId::WATER.0,
            relief_scale: 1.0,
            liquid_count: 1,
            liquids_explicit: false,
            surface_material_explicit: false,
            surface_material_count: 0,
            surface_material_substrate_count: 0,
            surface_material_overlay_count: 0,
            surface_material_rule_count: 0,
            relief_table_present: false,
            relief_blend_power: None,
            relief_recipes: Vec::new(),
            authored_item_count: 0,
            authored_region_count: 0,
            authored_layers: Vec::new(),
            custom_node_count: 0,
            health_notes: Vec::new(),
        }
    }
}

impl WorldDefSummary {
    /// Inspects `def` for `body` without mutating it or altering any hash.
    pub fn from_definition(def: &WorldDefinition, body: BodyId) -> Self {
        let ctx = GenContext::new(def);
        let seed = ctx.world_seed().ok();
        let radius_m = def.body_radius(body).ok();
        let base_hash = def.base_hash();
        let definition_hash = def.hash();
        let height_field = def.height_field().map(str::to_string);
        let site = def.site();

        let (sea_level_m, sea_min_area_fraction, sea_liquid_id, sea_err) = match def.sea(body) {
            Ok(sea) => (sea.level_m, sea.min_area_fraction, sea.liquid.0, None),
            Err(e) => (DEFAULT_SEA_LEVEL_M, EARTH_OCEAN_MIN_AREA_FRACTION, LiquidKindId::WATER.0, Some(e)),
        };

        let (relief_scale, relief_scale_err) = match ctx.relief_scale(body) {
            Ok(s) => (s, None),
            Err(e) => (1.0, Some(e.to_string())),
        };

        let liquids_explicit = def.nodes().any(|(path, _)| path.starts_with("liquid."));
        let (liquid_count, liquids_err) = match def.liquids() {
            Ok(tbl) => (tbl.len(), None),
            Err(e) => (0, Some(e)),
        };

        let surface_material_explicit = def.explicit_surface_material(body).is_some();
        let mat_table = def.surface_material(body);
        let surface_material_count = mat_table.materials.len();
        let surface_material_substrate_count = mat_table.substrates.len();
        let surface_material_overlay_count = mat_table.overlays.len();
        let surface_material_rule_count = mat_table.rules.len();

        let (relief_table_present, relief_blend_power, relief_recipes) = match def.relief(body) {
            Some(rt) => {
                let names = rt
                    .recipes
                    .iter()
                    .map(|r| {
                        let method = match &r.method {
                            Method::Noise(_) => "noise",
                            Method::Stamps(_) => "stamps",
                        };
                        if r.fallback {
                            format!("{} ({method}, fallback)", r.name)
                        } else {
                            format!("{} ({method})", r.name)
                        }
                    })
                    .collect();
                (true, Some(rt.blend_power), names)
            }
            None => (false, None, Vec::new()),
        };

        let item_ids = def.item_ids(body);
        let authored_item_count = item_ids.len();
        let authored_region_count = def.regions(body).len();
        let mut layer_counts: BTreeMap<String, usize> = BTreeMap::new();
        for id in item_ids {
            if let Some(layer) = def.item_layer(body, id) {
                *layer_counts.entry(layer).or_insert(0) += 1;
            }
        }
        let mut authored_layers: Vec<(String, usize)> = layer_counts.into_iter().collect();
        authored_layers.sort_by(|a, b| {
            let rank = |l: &str| LAYER_STACK.iter().position(|s| *s == l).unwrap_or(LAYER_STACK.len());
            (rank(&a.0), a.0.as_str()).cmp(&(rank(&b.0), b.0.as_str()))
        });

        let radius_path = body_radius_path(body);
        let sea_level_path = body_sea_level_path(body);
        let sea_min_area_path = body_sea_min_area_path(body);
        let sea_liquid_path = body_sea_liquid_path(body);
        let relief_scale_path = body_relief_scale_path(body);
        let custom_node_count = def
            .nodes()
            .filter(|(path, _)| {
                *path != WorldDefinition::SEED_PATH
                    && *path != radius_path
                    && *path != sea_level_path
                    && *path != sea_min_area_path
                    && *path != sea_liquid_path
                    && *path != relief_scale_path
                    && !path.starts_with("liquid.")
            })
            .count();

        let mut health_notes = Vec::new();
        if seed.is_none() {
            health_notes.push(WorldHealthNote {
                severity: HealthSeverity::Warning,
                code: "missing_seed",
                message: "world.seed node is missing or invalid".to_string(),
            });
        }
        if radius_m.is_none() {
            health_notes.push(WorldHealthNote {
                severity: HealthSeverity::Warning,
                code: "missing_radius",
                message: format!("{radius_path} is missing or not finite positive"),
            });
        }
        if let Some(err) = sea_err {
            health_notes.push(WorldHealthNote {
                severity: HealthSeverity::Warning,
                code: "invalid_sea",
                message: format!("sea configuration error: {err}"),
            });
        }
        if let Some(err) = liquids_err {
            health_notes.push(WorldHealthNote {
                severity: HealthSeverity::Warning,
                code: "invalid_liquids",
                message: format!("liquid table error: {err}"),
            });
        }
        if let Some(err) = relief_scale_err {
            health_notes.push(WorldHealthNote {
                severity: HealthSeverity::Warning,
                code: "invalid_relief_scale",
                message: format!("relief_scale error: {err}"),
            });
        } else if (relief_scale - 1.0).abs() > 1e-9 {
            health_notes.push(WorldHealthNote {
                severity: HealthSeverity::Info,
                code: "non_default_relief_scale",
                message: format!("relief_scale is {relief_scale:.2}× (default is 1.00×)"),
            });
        }
        if site.is_none() {
            health_notes.push(WorldHealthNote {
                severity: HealthSeverity::Info,
                code: "no_site",
                message: "No [world] site set; viewer opens over an auto-selected descent site".to_string(),
            });
        }
        if !relief_table_present {
            health_notes.push(WorldHealthNote {
                severity: HealthSeverity::Info,
                code: "no_relief_table",
                message: format!("No [relief.{}] local-relief table attached", body.0),
            });
        }
        if authored_item_count > 0 {
            health_notes.push(WorldHealthNote {
                severity: HealthSeverity::Info,
                code: "external_items",
                message: format!("{authored_item_count} authored item(s) live in --items (not stored inside world.toml)"),
            });
        }

        Self {
            schema_version: SCHEMA_VERSION,
            body,
            seed,
            radius_m,
            base_hash,
            definition_hash,
            height_field,
            site,
            sea_level_m,
            sea_min_area_fraction,
            sea_liquid_id,
            relief_scale,
            liquid_count,
            liquids_explicit,
            surface_material_explicit,
            surface_material_count,
            surface_material_substrate_count,
            surface_material_overlay_count,
            surface_material_rule_count,
            relief_table_present,
            relief_blend_power,
            relief_recipes,
            authored_item_count,
            authored_region_count,
            authored_layers,
            custom_node_count,
            health_notes,
        }
    }

    /// Formats a 64-bit content hash as fixed-width lowercase hex (`016x`).
    pub fn format_hash(hash: u64) -> String {
        format!("{hash:016x}")
    }

    /// Number of warning-severity health notes.
    pub fn warning_count(&self) -> usize {
        self.health_notes.iter().filter(|n| n.severity == HealthSeverity::Warning).count()
    }
}

/// Derived bake state of one `regions.toml` box (`planet-cache`-free mirror of `RegionState`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RegionBakeState {
    Ready,
    Stale,
    Unbaked,
}

impl RegionBakeState {
    pub const fn label(self) -> &'static str {
        match self {
            RegionBakeState::Ready => "ready",
            RegionBakeState::Stale => "stale",
            RegionBakeState::Unbaked => "unbaked",
        }
    }
}

/// Plain geometry and derived state input for one `regions.toml` entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RegionBoxInput {
    pub name: String,
    pub face: u8,
    pub tiles_per_edge: u32,
    pub i0: u32,
    pub j0: u32,
    pub i1: u32,
    pub j1: u32,
    pub state: RegionBakeState,
    pub selected: bool,
}

/// Context needed to format exact `cargo xtask bake-region` and `planet editor --regions` commands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RegionCommandContext<'a> {
    pub world: Option<&'a Path>,
    pub seed: u64,
    pub regions_path: Option<&'a Path>,
    pub items: Option<&'a Path>,
    /// Explicit `--rivers on|off` flag when different from the default, or `None` to omit.
    pub rivers_override: Option<bool>,
}

/// Geographic projection, area estimate, and single-region bake CLI for one `regions.toml` box.
#[derive(Clone, Debug, PartialEq)]
pub struct RegionFootprint {
    pub name: String,
    pub face: u8,
    pub tiles_label: String,
    pub width_tiles: u32,
    pub height_tiles: u32,
    pub tile_count: u32,
    pub state: RegionBakeState,
    pub selected: bool,
    pub centre: GeoPoint,
    pub centre_uv: [f64; 2],
    pub approx_area_km2: f64,
    /// Closed outline sampled along the 4 edges of the cube-face box in equirectangular `[u, v]`.
    pub outline_uv: Vec<[f64; 2]>,
    /// Tight antimeridian-safe geographic viewport framing this region box with 25% context margin (`world-authoring` O6).
    pub viewport: MapViewport,
    /// Per-region `cargo xtask bake-region ... --name <name>` command when a regions file is bound.
    pub bake_command: Option<String>,
}

impl RegionFootprint {
    /// Splits [`outline_uv`](Self::outline_uv) into contiguous polylines that do not cross the
    /// ±180° antimeridian (`|u_next - u_prev| <= 0.5`), preventing cross-map streaks when rendered.
    pub fn outline_segments_uv(&self) -> Vec<Vec<[f64; 2]>> {
        if self.outline_uv.len() < 2 {
            return Vec::new();
        }
        let mut segments: Vec<Vec<[f64; 2]>> = Vec::new();
        let mut current: Vec<[f64; 2]> = vec![self.outline_uv[0]];
        let n = self.outline_uv.len();
        for idx in 1..=n {
            let prev = self.outline_uv[idx - 1];
            let next = self.outline_uv[idx % n];
            if (next[0] - prev[0]).abs() > 0.5 {
                if current.len() >= 2 {
                    segments.push(current);
                }
                current = vec![next];
            } else {
                current.push(next);
            }
        }
        if current.len() >= 2 {
            segments.push(current);
        }
        segments
    }

    /// Projects [`outline_uv`](Self::outline_uv) into normalized `[0, 1]²` polylines inside `vp`,
    /// breaking cleanly across viewport edges and antimeridian seams (`world-authoring` O6).
    pub fn outline_segments_in_viewport(&self, vp: MapViewport) -> Vec<Vec<[f64; 2]>> {
        if vp.is_global() {
            return self.outline_segments_uv();
        }
        if self.outline_uv.len() < 2 {
            return Vec::new();
        }
        let n = self.outline_uv.len();
        let projected: Vec<Option<[f64; 2]>> = self.outline_uv.iter().map(|&[u, v]| vp.geo_to_uv(equirect_uv_to_geo(u, v))).collect();
        let mut segments: Vec<Vec<[f64; 2]>> = Vec::new();
        let mut current: Vec<[f64; 2]> = Vec::new();
        for idx in 0..=n {
            match projected[idx % n] {
                Some(pt) => {
                    if let Some(prev) = current.last() {
                        if (pt[0] - prev[0]).abs() > 0.5 || (pt[1] - prev[1]).abs() > 0.5 {
                            if current.len() >= 2 {
                                segments.push(std::mem::take(&mut current));
                            } else {
                                current.clear();
                            }
                        }
                    }
                    current.push(pt);
                }
                None => {
                    if current.len() >= 2 {
                        segments.push(std::mem::take(&mut current));
                    } else {
                        current.clear();
                    }
                }
            }
        }
        if current.len() >= 2 {
            segments.push(current);
        }
        segments
    }
}

/// Aggregated bake-readiness and geographic footprint summary over all `regions.toml` boxes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RegionStatusSummary {
    pub has_file: bool,
    pub regions_path: Option<String>,
    pub ready_count: usize,
    pub stale_count: usize,
    pub unbaked_count: usize,
    pub total_tiles: u32,
    pub total_area_km2: f64,
    pub footprints: Vec<RegionFootprint>,
    /// Exact `cargo xtask bake-region` command to bake all non-ready regions, or `None` when none pending or no file.
    pub batch_bake_command: Option<String>,
    /// Exact `cargo run --release -p planet -- editor ... --regions ...` command when at least one region is ready.
    pub open_ready_command: Option<String>,
}

impl RegionStatusSummary {
    /// Builds a deterministic summary and equirectangular footprint overlays from `boxes` on a planet of `radius_m`.
    pub fn from_boxes(boxes: &[RegionBoxInput], radius_m: f64, ctx: &RegionCommandContext<'_>) -> Self {
        let has_file = ctx.regions_path.is_some();
        let regions_path = ctx.regions_path.map(|p| p.display().to_string());
        let mut ready_count = 0usize;
        let mut stale_count = 0usize;
        let mut unbaked_count = 0usize;
        let mut total_tiles = 0u32;
        let mut total_area_km2 = 0.0f64;
        let mut footprints = Vec::with_capacity(boxes.len());

        for b in boxes {
            match b.state {
                RegionBakeState::Ready => ready_count += 1,
                RegionBakeState::Stale => stale_count += 1,
                RegionBakeState::Unbaked => unbaked_count += 1,
            }
            let width_tiles = b.i1.saturating_sub(b.i0).saturating_add(1);
            let height_tiles = b.j1.saturating_sub(b.j0).saturating_add(1);
            let tile_count = width_tiles.saturating_mul(height_tiles);
            total_tiles = total_tiles.saturating_add(tile_count);

            let (centre, approx_area_km2, outline_uv) = project_box(b, radius_m);
            total_area_km2 += approx_area_km2;
            let centre_uv = geo_to_equirect_uv(centre);
            let viewport =
                MapViewport::from_region_box(b.face, b.tiles_per_edge, b.i0, b.j0, b.i1, b.j1, 0.25).unwrap_or(MapViewport::GLOBAL);
            let bake_command = ctx.regions_path.map(|rp| build_bake_region_command(ctx, rp, Some(&b.name)));

            footprints.push(RegionFootprint {
                name: b.name.clone(),
                face: b.face,
                tiles_label: format!("{}..={} × {}..={}", b.i0, b.i1, b.j0, b.j1),
                width_tiles,
                height_tiles,
                tile_count,
                state: b.state,
                selected: b.selected,
                centre,
                centre_uv,
                approx_area_km2,
                outline_uv,
                viewport,
                bake_command,
            });
        }

        let pending = stale_count + unbaked_count;
        let batch_bake_command = if pending > 0 { ctx.regions_path.map(|rp| build_bake_region_command(ctx, rp, None)) } else { None };
        let open_ready_command = if ready_count > 0 { ctx.regions_path.map(|rp| build_open_regions_command(ctx, rp)) } else { None };

        Self {
            has_file,
            regions_path,
            ready_count,
            stale_count,
            unbaked_count,
            total_tiles,
            total_area_km2,
            footprints,
            batch_bake_command,
            open_ready_command,
        }
    }

    /// Number of boxes that are `Stale` or `Unbaked`.
    pub fn pending_count(&self) -> usize {
        self.stale_count + self.unbaked_count
    }

    /// Returns the first footprint whose projected centre lies within `max_uv_dist` of `[u, v]` (wrapping in `u`),
    /// prioritizing the closest centre so map hover tooltips can name regions under the cursor.
    pub fn footprint_near_uv(&self, u: f64, v: f64, max_uv_dist: f64) -> Option<&RegionFootprint> {
        let mut best: Option<(f64, &RegionFootprint)> = None;
        for fp in &self.footprints {
            let du_raw = (fp.centre_uv[0] - u).abs();
            let du = du_raw.min(1.0 - du_raw);
            let dv = (fp.centre_uv[1] - v).abs();
            let dist = (du * du + dv * dv).sqrt();
            if dist <= max_uv_dist && best.is_none_or(|(b, _)| dist < b) {
                best = Some((dist, fp));
            }
        }
        best.map(|(_, fp)| fp)
    }
}

/// Formats a path for shell copy-paste: quotes paths containing ASCII whitespace.
pub fn shell_quote_path(p: &Path) -> String {
    let text = p.display().to_string();
    if text.chars().any(char::is_whitespace) {
        format!("\"{text}\"")
    } else {
        text
    }
}

/// Builds a `cargo xtask bake-region` command matching `planet_cache::regions_file::BakeArgs`.
pub fn build_bake_region_command(ctx: &RegionCommandContext<'_>, regions_path: &Path, name: Option<&str>) -> String {
    let mut cmd = String::from("cargo xtask bake-region");
    match ctx.world {
        Some(w) => {
            cmd.push_str(" --world ");
            cmd.push_str(&shell_quote_path(w));
            let default_regions = w.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new(".")).join("regions.toml");
            if regions_path != default_regions {
                cmd.push_str(" --regions ");
                cmd.push_str(&shell_quote_path(regions_path));
            }
        }
        None => {
            cmd.push_str(&format!(" --seed {} --regions {}", ctx.seed, shell_quote_path(regions_path)));
        }
    }
    if let Some(items) = ctx.items {
        cmd.push_str(" --items ");
        cmd.push_str(&shell_quote_path(items));
    }
    if let Some(n) = name {
        cmd.push_str(" --name ");
        cmd.push_str(n);
    }
    if let Some(rivers) = ctx.rivers_override {
        cmd.push_str(if rivers { " --rivers on" } else { " --rivers off" });
    }
    cmd
}

/// Builds a `planet editor --regions` command matching `BakeArgs::open_command`.
pub fn build_open_regions_command(ctx: &RegionCommandContext<'_>, regions_path: &Path) -> String {
    let mut cmd = String::from("cargo run --release -p planet -- editor");
    match ctx.world {
        Some(w) => {
            cmd.push_str(" --world ");
            cmd.push_str(&shell_quote_path(w));
        }
        None => {
            cmd.push_str(&format!(" --seed {}", ctx.seed));
        }
    }
    if let Some(items) = ctx.items {
        cmd.push_str(" --items ");
        cmd.push_str(&shell_quote_path(items));
    }
    cmd.push_str(" --regions ");
    cmd.push_str(&shell_quote_path(regions_path));
    if let Some(rivers) = ctx.rivers_override {
        cmd.push_str(if rivers { " --rivers on" } else { " --rivers off" });
    }
    cmd
}

fn edge_coord(k: u32, n: u32) -> f64 {
    2.0 * f64::from(k) / f64::from(n) - 1.0
}

fn spherical_triangle_area_unit(a: Vec3, b: Vec3, c: Vec3) -> f64 {
    // Oosterom-Strackee solid angle formula on the unit sphere (accurate for small & large triangles).
    let num = a.dot(b.cross(c)).abs();
    let den = 1.0 + a.dot(b) + b.dot(c) + c.dot(a);
    2.0 * libm::atan2(num, den.max(1e-15))
}

fn project_box(b: &RegionBoxInput, radius_m: f64) -> (GeoPoint, f64, Vec<[f64; 2]>) {
    let n = b.tiles_per_edge.max(1);
    let face = Face(b.face.min(5));
    let s0 = edge_coord(b.i0, n);
    let s1 = edge_coord(b.i1.saturating_add(1).min(n), n);
    let t0 = edge_coord(b.j0, n);
    let t1 = edge_coord(b.j1.saturating_add(1).min(n), n);

    let at = |s: f64, t: f64| face_to_direction(&TangentWarp, face, s, t);
    let mid_dir = at((s0 + s1) * 0.5, (t0 + t1) * 0.5);
    let centre = GeoPoint::of_dir(mid_dir).canonical();

    // Split quad into 2 spherical triangles for accurate area regardless of latitude/warp.
    let p00 = at(s0, t0);
    let p10 = at(s1, t0);
    let p11 = at(s1, t1);
    let p01 = at(s0, t1);
    let solid_angle = spherical_triangle_area_unit(p00, p10, p11) + spherical_triangle_area_unit(p00, p11, p01);
    let r_km = if radius_m.is_finite() && radius_m > 0.0 { radius_m / 1000.0 } else { 0.0 };
    let approx_area_km2 = solid_angle * r_km * r_km;

    let ns = (b.i1.saturating_sub(b.i0).saturating_add(1) as usize) * MAP_SAMPLES_PER_TILE;
    let nt = (b.j1.saturating_sub(b.j0).saturating_add(1) as usize) * MAP_SAMPLES_PER_TILE;
    let lerp = |a: f64, b: f64, k: usize, m: usize| a + (b - a) * (k as f64 / m.max(1) as f64);

    let mut outline_uv = Vec::with_capacity(2 * (ns + nt));
    for k in 0..ns {
        outline_uv.push(geo_to_equirect_uv(GeoPoint::of_dir(at(lerp(s0, s1, k, ns), t0)).canonical()));
    }
    for k in 0..nt {
        outline_uv.push(geo_to_equirect_uv(GeoPoint::of_dir(at(s1, lerp(t0, t1, k, nt))).canonical()));
    }
    for k in 0..ns {
        outline_uv.push(geo_to_equirect_uv(GeoPoint::of_dir(at(lerp(s1, s0, k, ns), t1)).canonical()));
    }
    for k in 0..nt {
        outline_uv.push(geo_to_equirect_uv(GeoPoint::of_dir(at(s0, lerp(t1, t0, k, nt))).canonical()));
    }

    (centre, approx_area_km2, outline_uv)
}
