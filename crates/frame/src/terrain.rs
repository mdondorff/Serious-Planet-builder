//! Terrain part of the FramePlan: the nodes to draw, their camera-relative origins, morph intervals and the camera matrix.
//! Everything the terrain renderer needs is decided here (CON-03).

use crate::camera::Camera;
use crate::lod::{select_nodes_in_view_cached_par, LodParams, SelectionCache};
use crate::plan::{face_mapping_by_id, PlanError, CLEAR_COLOR, HEIGHT_RANGE};
use planet_core::hash::hash_u64s;
use planet_core::{PlanetFixed, TileId, Vec3};
use planet_generators::dump::FACE_COLORS;
use planet_generators::height::HeightField;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TerrainView {
    Face,
    TileId,
    Level,
    Morph,
    Height,
    Normals,
    Depth,
    /// Fixed-sun hillshade with a height tint, an adaptive metric grid and fine contours: stays readable from orbit down
    /// to 1 m, where the flat-colour views are a single colour. Appended last so the other views keep their shader index.
    Relief,
    /// Grey ramp of the height the shader morphs to minus the vertex's own height, over the plan's height range used as the
    /// delta window (a test or a human sets a narrow range to see centimetres): the observable of the height geomorph.
    MorphHeight,
}

impl TerrainView {
    pub const ALL: [TerrainView; 9] = [
        TerrainView::Face,
        TerrainView::TileId,
        TerrainView::Level,
        TerrainView::Morph,
        TerrainView::Height,
        TerrainView::Normals,
        TerrainView::Depth,
        TerrainView::Relief,
        TerrainView::MorphHeight,
    ];

    pub fn name(self) -> &'static str {
        match self {
            TerrainView::Face => "face",
            TerrainView::TileId => "tile-id",
            TerrainView::Level => "level",
            TerrainView::Morph => "morph",
            TerrainView::Height => "height",
            TerrainView::Normals => "normals",
            TerrainView::Depth => "depth",
            TerrainView::Relief => "relief",
            TerrainView::MorphHeight => "morph-height",
        }
    }

    pub fn parse(s: &str) -> Option<TerrainView> {
        TerrainView::ALL.into_iter().find(|v| v.name() == s)
    }
}

/// The draw order of a plan's nodes (REND-089): nearest first by `keys` (one per node, metres from the camera to the node's bounds),
/// equal distances by TileId ascending (the owner's tie-break, 2026-12-10). The picture does not depend on the order (each pixel keeps the nearest fragment); the
/// fragment stage runs about once a pixel instead of once per covering node, because early depth rejects what nearer tiles already hid.
pub fn order_front_to_back(nodes: Vec<TerrainDraw>, keys: &[f64]) -> Vec<TerrainDraw> {
    assert_eq!(nodes.len(), keys.len(), "one order key per node");
    // A sort of compact keys, then one gather: the nodes are large, so moving or reading them in the sort costs more than the comparisons
    // (TEST-230's bound).
    // The index is the last tie, so the order is total and the same for the same input.
    let mut order: Vec<(f64, TileId, u32)> = nodes.iter().zip(keys).enumerate().map(|(i, (n, &k))| (k, n.tile, i as u32)).collect();
    order.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
    order.into_iter().map(|(_, _, i)| nodes[i as usize]).collect()
}

/// The fallback order key of a node whose tile the cached bounds do not hold (a viewer's cover, REND-089): the distance from the camera
/// to the sphere of the level's radius bound around the node's origin, metres (0 inside).
pub fn cover_order_key(camera: &Camera, lod: &LodParams, d: &TerrainDraw) -> f64 {
    ((d.origin.0 - camera.position.0).length() - lod.node_radius_bound(d.level)).max(0.0)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TerrainDraw {
    pub tile: TileId,
    pub level: u8,
    pub origin: PlanetFixed,
    /// `origin - camera`, float64 difference rounded once to f32.
    pub camera_relative_origin: [f32; 3],
    /// Selection-level morph (0..1) of the node centre as the CPU selection computed it: a diagnostic carried in the
    /// plan text and snapshots. The renderer does not upload it; the shader derives the per-vertex morph from the
    /// interval below.
    pub morph: f32,
    /// Vertex distances (metres) between which a vertex morphs to the parent grid.
    pub morph_start_m: f32,
    pub morph_end_m: f32,
    /// Flat colour of the face, tile-id and level views.
    pub color: [u8; 4],
    /// Key of the mesh this draw expects ([`planet_generators::mesh::mesh_key`]): a resident buffer with another key is
    /// stale and must not be drawn.
    pub mesh_key: u64,
    /// The node is drawn from a stale resident tile that a preview stamp touches (REND-033): the vertex stage adds the preview's delta.
    /// A runtime flag of the draw plan; the recorded text form does not carry it.
    pub preview: bool,
    /// With `preview`: the node is exact and only a transient preview stamp touches it (VIEW-036), or it is stale and no stamp of the edit's
    /// delta touches it: the vertex stage applies only the transient stamps (the ones after the delta's in the table), because an exact
    /// tile already holds the edit the delta stands for. A runtime flag of the draw plan.
    pub transient_only: bool,
    /// The node is a tile kept from splitting because the tiles under it are too steep to morph (ADR 0074). A runtime flag of the draw plan;
    /// the recorded text form does not carry it.
    pub capped: bool,
    /// The edges of the tile that face a capped leaf one level coarser (ADR 0074): bit `k` is the side `Side::ALL[k]` (East, West, North,
    /// South). On the vertices of these edges the vertex stage morphs fully to the parent grid, whatever the distance, so that they lie on the
    /// capped neighbour's edge. A runtime flag of the draw plan, 0 where no neighbour is capped; the recorded text form does not carry it.
    pub stitch: u8,
    /// The edges of a capped tile that face finer leaves (same encoding): the vertex stage keeps them at the tile's own grid, whatever the
    /// distance, so that the finer neighbour's vertices meet them.
    pub fine: u8,
    /// The quadrants of the tile that are drawn (STRM-016): bit `k` is the child `k` of [`planet_core::TileId::children`], `0b1111` the
    /// whole tile. A tile that stands in for children that are not resident is drawn over their quadrants only; the fragment stage
    /// discards the rest. The text form carries it only when it is not the whole tile.
    pub quadrants: u8,
    /// How the node stands against the current definition (VIEW-044): set by the draw plan, [`TileState::Exact`] in a plan made by the
    /// planner. The stale-tile overlay colours by it; the text form does not carry it.
    pub state: TileState,
}

/// The state of a drawn node against the current definition (VIEW-044).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum TileState {
    /// A resident tile with the key the plan expects.
    #[default]
    Exact,
    /// A resident tile of another version, drawn while its refresh is pending (an edit changed what it reads).
    Stale,
    /// A coarser ancestor drawn over the quadrants of the nodes that are not resident yet.
    StandIn,
    /// Drawn with a preview stamp's displacement over it (REND-033, VIEW-036): the shape is not the tile's own.
    Previewed,
    /// A leaf held back from splitting because the tiles under it are too steep to morph (ADR 0074): set by the planner for a plan node that is
    /// exact otherwise; a stale, stand-in or previewed node keeps that state.
    Capped,
}

impl TileState {
    pub const ALL: [TileState; 5] = [TileState::Exact, TileState::Stale, TileState::StandIn, TileState::Previewed, TileState::Capped];

    /// The code the node record carries (the tile's level plus 32 times it; the level is under 32).
    pub fn code(self) -> u32 {
        self as u32
    }

    pub fn name(self) -> &'static str {
        match self {
            TileState::Exact => "exact",
            TileState::Stale => "stale",
            TileState::StandIn => "stand-in",
            TileState::Previewed => "previewed",
            TileState::Capped => "capped",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TerrainPlan {
    pub size: (u32, u32),
    pub view: TerrainView,
    pub camera: Camera,
    /// Column-major, camera-relative, reversed-Z infinite far (f32).
    pub view_projection: [f32; 16],
    pub clear_color: [u8; 4],
    pub height_range: [f32; 2],
    pub cells: u32,
    /// The growth of the albedo's seabed-to-shore ramp with the distance of the fragment from the camera, `LodParams::shore_ramp_per_m()`
    /// (REND-030): the lit shader's ramp at a fragment is `max(shore_blend_m, min(this * distance, 8 m))`, whichever node draws it. The text
    /// form carries it as a plan-level line when it is not zero; a recorded plan without it ramps by the look's blend alone.
    pub shore_ramp_per_m: f32,
    pub nodes: Vec<TerrainDraw>,
    /// The lit path of this frame (ADR 0042 points 1 and 3): `None` keeps the debug path, whose goldens do not change.
    pub lit: Option<crate::look::LitPlan>,
    /// The water of this frame (ADR 0041 points 4 to 6, lit path only): `None` draws none, and the plan's text and hash are what they were
    /// before the water pass existed.
    pub water: Option<crate::water::WaterPlan>,
    /// The river coverage of this frame (REND-059, lit path only): `None` draws none, and the plan's text and hash are what they were before the rivers existed.
    pub rivers: Option<crate::river::RiverPlan>,
    /// The fine-channel atlas of this frame (STRM-090, lit path only): `None` has no node read the atlas, and the plan's text and hash are what they were before the atlas existed.
    pub channel_atlas: Option<crate::channel_atlas::ChannelAtlasPlan>,
    /// The surface material of this frame (REND-080, lit path only): the body's table, the appearances, the on flag and each node's rule and water word;
    /// `None` draws what the plan drew before the function existed, and the plan's text and hash are what they were.
    pub surface_material: Option<crate::surface_material::SurfaceMaterialPart>,
    /// The cover of this frame (ADR 0145 point 11, REND-096, lit path only): the resident placement cells to draw and their light; `None` draws none, and the plan's
    /// text and hash are what they were before the part existed.
    pub cover: Option<crate::cover::CoverPlan>,
    /// The planet's rain map of this frame (REND-097, lit path only): the far tiles read their rain from it; `None` has every tile read its own 9 x 9 points, and the plan's text
    /// and hash are what they were before the part existed.
    pub rain: Option<crate::rain_map::RainMapPart>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TerrainRequest {
    pub camera: Camera,
    pub size: (u32, u32),
    pub view: TerrainView,
    pub lod: LodParams,
    pub face_mapping: String,
    /// Generator seed: tile origins sit at their centre terrain height, so the plan needs the height function.
    pub seed: u64,
}

pub fn level_color(level: u8) -> [u8; 4] {
    let l = u32::from(level);
    [(55 + (l * 53) % 200) as u8, (55 + (l * 97 + 30) % 200) as u8, (55 + (l * 31 + 10) % 200) as u8, 255]
}

/// Flat colour of a node in `view` (the debug views that colour per tile; the others are shaded).
pub(crate) fn node_color(view: TerrainView, tile: TileId) -> [u8; 4] {
    match view {
        TerrainView::Face => FACE_COLORS[tile.face().0 as usize],
        TerrainView::TileId => tile_id_color(tile),
        TerrainView::Level => level_color(tile.level()),
        _ => [0, 0, 0, 255],
    }
}

/// The origin heights of the nodes of `selection`, in node order (LOD-009, GEN-020). A tile's height at its centre is a pure
/// function of the tile; the ones `cache` lacks (all of them for a field that reads authored cells, which nothing is reused
/// for) are evaluated as ONE batch, `HeightField::heights_threaded` on `threads` threads, so a field over a block store reads
/// the distinct blocks of the whole selection once each instead of once per node in tree order (a cold plan at altitude: tens
/// of nodes over hundreds of blocks). The batch returns exactly what `height` returns per direction, so the plan equals the
/// per-node evaluation for every thread count (CON-14). A finite height is memoised; a non-finite one never is.
fn origin_heights(
    selection: &crate::lod::NodeSelection,
    map: &(dyn planet_core::cube::FaceMapping + Sync),
    field: &dyn HeightField,
    cache: &mut SelectionCache,
    par: &dyn planet_core::par::Par,
) -> Vec<f64> {
    let reuse = !field.reads_cells() || cache.tracks_items();
    let mut heights = vec![f64::NAN; selection.nodes.len()];
    let mut missing: Vec<usize> = Vec::new();
    for (i, n) in selection.nodes.iter().enumerate() {
        match reuse.then(|| cache.origin_height_if_known(n.tile)).flatten() {
            Some(h) => heights[i] = h,
            None => missing.push(i),
        }
    }
    if missing.is_empty() {
        return heights;
    }
    // One batch for the whole plan (LOD-009, GEN-020).
    let dirs: Vec<planet_core::Vec3> = missing.iter().map(|&i| selection.nodes[i].tile.center_direction(map)).collect();
    // Invariant: a batch that was stopped (`heights_until`, `heights_threaded_until`) returns 0.0 for the directions it did not
    // finish, so a caller that can cancel MUST discard the results of a stopped batch (never memoise them). This call has no stop
    // flag, so its batch is complete; a field whose wrapper cancels is checked by the plan worker before it uses the plan.
    let batch = field.heights_threaded(&dirs, par);
    for (&i, h) in missing.iter().zip(batch) {
        heights[i] = if reuse { cache.origin_height(selection.nodes[i].tile, || h) } else { h };
    }
    heights
}

fn tile_id_color(id: TileId) -> [u8; 4] {
    crate::plan::tile_id_color(id)
}

pub fn plan_terrain(req: &TerrainRequest) -> Result<TerrainPlan, PlanError> {
    plan_terrain_field(req, &planet_generators::height::Reference(req.seed))
}

/// [`plan_terrain`] with tile origins and mesh keys from `field` (stress tests). `field.seed()` must equal `req.seed`,
/// and the field's height bound must fit `req.lod.max_height_m` (horizon and frustum padding).
pub fn plan_terrain_field(req: &TerrainRequest, field: &dyn HeightField) -> Result<TerrainPlan, PlanError> {
    plan_terrain_cached(req, field, &mut SelectionCache::new())
}

/// [`plan_terrain_field`] reusing the per-tile selection work of earlier plans in `cache` (a renderer plans every frame;
/// the plan is identical to the uncached one).
pub fn plan_terrain_cached(req: &TerrainRequest, field: &dyn HeightField, cache: &mut SelectionCache) -> Result<TerrainPlan, PlanError> {
    plan_terrain_keyed(req, field, cache, None, &1usize)
}

/// [`plan_terrain_cached`] with the origin heights of the nodes the cache does not hold yet evaluated as ONE batch on `threads` threads, each block read once (LOD-009, GEN-020; STRM-016,
/// ADR 0032 point 5: a cold plan of an unseen place is dominated by them). A height is a pure function of the tile, so the
/// plan is identical for every thread count (CON-14); `threads` of 0 or 1 evaluates on the calling thread.
pub fn plan_terrain_threaded(
    req: &TerrainRequest,
    field: &dyn HeightField,
    cache: &mut SelectionCache,
    threads: usize,
) -> Result<TerrainPlan, PlanError> {
    plan_terrain_keyed(req, field, cache, None, &threads)
}

/// [`plan_terrain_threaded`] with the threads of an injected [`Par`](planet_core::par::Par): the job system's share, so the plan job's helpers are counted (BUDG-009).
pub fn plan_terrain_par(
    req: &TerrainRequest,
    field: &dyn HeightField,
    cache: &mut SelectionCache,
    par: &dyn planet_core::par::Par,
) -> Result<TerrainPlan, PlanError> {
    plan_terrain_keyed(req, field, cache, None, par)
}

/// The first node whose morph interval is empty (it starts after 95 % of its length: no room for a crack-free morph), if any. The
/// leaves at the render `floor` are roots with the interval `[1e30, 1e30]` and are exempt, and only those (LOD-011): the same interval
/// on a leaf above the floor is an empty one.
pub fn first_empty_morph_interval(nodes: &[crate::lod::SelectedNode], floor: u8) -> Option<&crate::lod::SelectedNode> {
    nodes.iter().find(|n| n.tile.level() > floor && !crate::lod::morph_room(n.morph_start_m, n.morph_end_m, 0.0))
}

/// [`plan_terrain_cached`] with an optional replacement for the per-tile mesh key derivation (`None`: the production
/// `MeshKeyer`). A test hook: the reference and eroded keyers hash constants per tile and touch no field, so a counting
/// keyer is the only observable of the mesh-key memo (LOD-009).
pub(crate) fn plan_terrain_keyed(
    req: &TerrainRequest,
    field: &dyn HeightField,
    cache: &mut SelectionCache,
    key_override: Option<&dyn Fn(TileId) -> u64>,
    par: &dyn planet_core::par::Par,
) -> Result<TerrainPlan, PlanError> {
    if field.seed() != req.seed {
        return Err(PlanError::HeightField(format!("field seed {} differs from request seed {}", field.seed(), req.seed)));
    }
    if field.max_abs_height_m() > req.lod.max_height_m {
        return Err(PlanError::HeightField(format!(
            "heights up to {} m exceed max_height_m {} m used for horizon and frustum padding",
            field.max_abs_height_m(),
            req.lod.max_height_m
        )));
    }
    let map = face_mapping_by_id(&req.face_mapping).ok_or_else(|| PlanError::UnknownFaceMapping(req.face_mapping.clone()))?;
    if req.size.0 == 0 || req.size.1 == 0 {
        return Err(PlanError::FrameTooSmall { size: req.size, tiles: 0 });
    }
    req.lod.validate().map_err(PlanError::InvalidLod)?;
    let selection = select_nodes_in_view_cached_par(map.as_ref(), &req.camera, field, &req.lod, cache, par);
    // A morph interval that cannot be crack-free (the neighbourhood's height extent leaves no room) is an error, never a
    // narrowed interval: relief this steep at this tile size needs a larger viewport_h_px / tau_px or fewer cells.
    if let Some(n) = first_empty_morph_interval(&selection.nodes, req.lod.floor_level()) {
        return Err(PlanError::InvalidLod(format!(
            "tile {:?} (level {}): morph interval [{:.1}, {:.1}] m is empty because the height extent of its neighbourhood leaves no room; \
             this terrain is too steep for cells {} and viewport_h_px / tau_px {:.0}: raise viewport_h_px / tau_px or reduce cells",
            n.tile,
            n.tile.level(),
            n.morph_start_m,
            n.morph_end_m,
            req.lod.cells,
            req.lod.viewport_h_px / req.lod.tau_px
        )));
    }
    // A field that reads authored items keys its tiles by their reads: what the cache holds of a tile whose reads changed is dropped (STRM-027).
    cache.verify_tiles(selection.nodes.iter().map(|n| n.tile), map.as_ref(), field);
    let heights = origin_heights(&selection, map.as_ref(), field, cache, par);
    let keyer = planet_generators::mesh::MeshKeyer::new(field, map.as_ref(), req.lod.cells, req.lod.radius_m);
    let derive_key = |tile: TileId| key_override.map_or_else(|| keyer.key(tile), |f| f(tile));
    let mut nodes: Vec<TerrainDraw> = selection
        .nodes
        .iter()
        .zip(heights)
        .map(|(n, height)| {
            let centre = n.tile.center_direction(map.as_ref());
            // Origin height and mesh key are pure functions of the tile: computed once, reused by every later plan (LOD-009).
            // A field that reads authored cells declares reads per tile at plan time (WDEF-005): an edit changes heights and
            // keys without changing the field's identity, so nothing is reused for it. A non-finite height (a failed bake
            // read) is never kept.
            let reuse = !field.reads_cells() || cache.tracks_items();
            let origin = PlanetFixed(centre * (req.lod.radius_m + height));
            let rel = origin.0 - req.camera.position.0;
            let color = node_color(req.view, n.tile);
            TerrainDraw {
                tile: n.tile,
                level: n.tile.level(),
                origin,
                camera_relative_origin: [rel.x as f32, rel.y as f32, rel.z as f32],
                morph: n.morph,
                morph_start_m: n.morph_start_m as f32,
                morph_end_m: n.morph_end_m as f32,
                color,
                mesh_key: if reuse {
                    cache.mesh_key(n.tile, req.lod.cells, req.lod.max_level, || derive_key(n.tile))
                } else {
                    derive_key(n.tile)
                },
                preview: false,
                transient_only: false,
                capped: n.capped,
                stitch: 0,
                fine: 0,
                quadrants: crate::lod::ALL_QUADRANTS,
                // A leaf held back by a tile too steep to morph (ADR 0074) shows in its own colour in the overlays.
                state: if n.capped { TileState::Capped } else { TileState::Exact },
            }
        })
        .collect();
    edge_masks(&mut nodes, map.as_ref());
    // The draw order (REND-089): nearest first by the selection's distance to each node's volume, so early depth rejects what the near
    // tiles hide.
    let keys: Vec<f64> = selection.nodes.iter().map(|n| n.distance_m).collect();
    let nodes = order_front_to_back(nodes, &keys);
    Ok(TerrainPlan {
        size: req.size,
        view: req.view,
        camera: req.camera,
        view_projection: req.camera.view_projection(),
        clear_color: CLEAR_COLOR,
        height_range: HEIGHT_RANGE,
        cells: req.lod.cells,
        shore_ramp_per_m: req.lod.shore_ramp_per_m() as f32,
        nodes,
        lit: None,
        water: None,
        rivers: None,
        channel_atlas: None,
        surface_material: None,
        rain: None,
        cover: None,
    })
}

/// The bit of `side` in the edge masks of a draw ([`TerrainDraw::stitch`], [`TerrainDraw::fine`]): the index in `Side::ALL`.
pub fn side_bit(side: planet_core::Side) -> u8 {
    1 << planet_core::Side::ALL.iter().position(|s| *s == side).expect("a side")
}

/// Set the edge masks of the leaves of a plan (ADR 0074): where a capped leaf has finer leaves across an edge, the capped leaf's edge is `fine`
/// and the edges of the finer leaves that face it are `stitch`. Both depend on the plan's leaves alone, never on the camera, so a reused plan
/// stays crack-free; a plan with no capped leaf has no mask. A leaf's neighbour across an edge is one level finer when the neighbour tile of
/// the leaf's level is split into leaves, and a finer leaf faces the capped leaf when its neighbour tile's parent is the capped leaf.
pub fn edge_masks(nodes: &mut [TerrainDraw], map: &dyn planet_core::cube::FaceMapping) {
    if !nodes.iter().any(|n| n.capped) {
        return;
    }
    let index: std::collections::HashMap<TileId, usize> = nodes.iter().enumerate().map(|(i, n)| (n.tile, i)).collect();
    for i in 0..nodes.len() {
        let tile = nodes[i].tile;
        if tile.level() == 0 {
            continue;
        }
        for side in planet_core::Side::ALL {
            // A neighbour tile of the leaf's level that a capped leaf is the parent of: the leaf is finer than it and faces it.
            let across = tile.neighbor(map, side);
            let Some(&j) = across.parent().and_then(|p| index.get(&p)) else { continue };
            if !nodes[j].capped {
                continue;
            }
            nodes[i].stitch |= side_bit(side);
            // The capped leaf's own edge that this leaf faces: the side whose neighbour tile (at the capped leaf's level) holds this leaf.
            let capped_tile = nodes[j].tile;
            for s2 in planet_core::Side::ALL {
                if tile.parent() == Some(capped_tile.neighbor(map, s2)) {
                    nodes[j].fine |= side_bit(s2);
                }
            }
        }
    }
}

/// Counts a plan implies, derived from the plan alone so that tier A can assert budgets on any machine and tier C can
/// check that the renderer matches them (TEST-011, CON-20).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlanCounts {
    pub draw_calls: u32,
    pub triangles: u64,
    /// Distinct tiles that must be resident to draw the plan.
    pub resident_tiles: u32,
    /// Slot bytes uploaded to draw the plan from a cold start (one compact slot per resident tile, GEN-025; 10,968 B at cells 32 since MESH_VERSION 12, 9,812 B before).
    pub upload_bytes: u64,
}

/// Upper limits for [`PlanCounts`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CountBudget {
    pub max_draw_calls: u32,
    pub max_triangles: u64,
    pub max_resident_tiles: u32,
    pub max_upload_bytes: u64,
}

impl CountBudget {
    /// Budget for the 1440p production-like workload (cells 32, tau 6 px; ADR 0013): the measured worst case is 8,687 draws at
    /// 1 m above the terrain (LOD-008: 5,108 while selection mistook the terrain height for altitude), so 10,000 leaves
    /// headroom without hiding a doubling.
    pub const REFERENCE_1440P: CountBudget = CountBudget {
        max_draw_calls: 10_000,
        max_triangles: 10_000 * 2_304,
        max_resident_tiles: 10_000,
        max_upload_bytes: 10_000 * planet_generators::compact::slot_bytes(32),
    };
}

impl PlanCounts {
    /// `Err` names every exceeded count with its value and budget.
    pub fn check(&self, budget: &CountBudget) -> Result<(), String> {
        let mut over = Vec::new();
        if self.draw_calls > budget.max_draw_calls {
            over.push(format!("draw calls {} > budget {}", self.draw_calls, budget.max_draw_calls));
        }
        if self.triangles > budget.max_triangles {
            over.push(format!("triangles {} > budget {}", self.triangles, budget.max_triangles));
        }
        if self.resident_tiles > budget.max_resident_tiles {
            over.push(format!("resident tiles {} > budget {}", self.resident_tiles, budget.max_resident_tiles));
        }
        if self.upload_bytes > budget.max_upload_bytes {
            over.push(format!("upload bytes {} > budget {}", self.upload_bytes, budget.max_upload_bytes));
        }
        if over.is_empty() {
            Ok(())
        } else {
            Err(over.join("; "))
        }
    }
}

impl TerrainPlan {
    /// The deterministic counts this plan implies: one draw call and one index set per node, one vertex buffer per
    /// distinct tile.
    pub fn counts(&self) -> PlanCounts {
        let per_tile_triangles = (planet_generators::mesh::grid_indices(self.cells).len() / 3) as u64;
        let tiles: std::collections::BTreeSet<_> = self.nodes.iter().map(|n| n.tile).collect();
        PlanCounts {
            draw_calls: self.nodes.len() as u32,
            triangles: self.nodes.len() as u64 * per_tile_triangles,
            resident_tiles: tiles.len() as u32,
            upload_bytes: tiles.len() as u64 * planet_generators::compact::slot_bytes(self.cells),
        }
    }

    /// Compact text for snapshots: node count, per-level counts and a hash over everything numeric in the plan.
    pub fn summary(&self) -> String {
        let mut hist = [0usize; 29];
        let mut v: Vec<u64> = self.view_projection.iter().map(|f| u64::from(f.to_bits())).collect();
        for n in &self.nodes {
            hist[n.level as usize] += 1;
            v.push(n.tile.raw());
            v.extend(n.camera_relative_origin.iter().map(|f| u64::from(f.to_bits())));
            v.extend([n.morph, n.morph_start_m, n.morph_end_m].map(|f| u64::from(f.to_bits())));
        }
        let levels: Vec<String> = hist.iter().enumerate().filter(|(_, c)| **c > 0).map(|(l, c)| format!("L{l}:{c}")).collect();
        format!("nodes {} [{}] hash {:016x}", self.nodes.len(), levels.join(" "), hash_u64s(0x7465_7272, &v))
    }
}

/// Point `h` metres above the terrain of the generator with `seed` (not above the reference sphere) at a latitude and
/// longitude in degrees. Shared by the scripted views and the flight.
pub(crate) fn above_terrain(radius_m: f64, field: &dyn HeightField, lat_deg: f64, lon_deg: f64, h: f64) -> PlanetFixed {
    let (la, lo) = (lat_deg.to_radians(), lon_deg.to_radians());
    let dir = Vec3::from_lat_lon(la, lo);
    PlanetFixed(dir * (radius_m + field.height(dir) + h))
}

/// Ten scripted cameras (orbit down to 1 m, poles, a cube corner and a face edge), shared by golden tests,
/// the performance harness and manual review (report §16). Looking direction is horizontal-north pitched down,
/// except at orbit where the camera looks at the planet centre.
pub fn scripted_views(radius_m: f64, aspect: f64, seed: u64) -> Vec<(&'static str, Camera)> {
    scripted_views_field(radius_m, aspect, &planet_generators::height::Reference(seed))
}

/// [`scripted_views`] with camera heights measured above `field` (stress tests).
pub fn scripted_views_field(radius_m: f64, aspect: f64, field: &dyn HeightField) -> Vec<(&'static str, Camera)> {
    let fov = 60f64.to_radians();
    let at = |lat: f64, lon: f64, h: f64| above_terrain(radius_m, field, lat, lon, h);
    let north = Vec3::new(0.0, 0.0, 1.0);
    let near = 0.1;
    let surf = |lat, lon, h, pitch_deg: f64| Camera::at_surface_point(at(lat, lon, h), north, pitch_deg.to_radians(), fov, aspect, near);
    vec![
        ("orbit-20000km", Camera::looking_at_centre(at(20.0, 30.0, 2.0e7), north, fov, aspect, near)),
        ("high-2000km", surf(20.0, 30.0, 2.0e6, 70.0)),
        ("aerial-200km", surf(20.0, 30.0, 2.0e5, 45.0)),
        ("aerial-20km", surf(20.0, 30.0, 2.0e4, 30.0)),
        ("low-2km", surf(20.0, 30.0, 2.0e3, 20.0)),
        ("ground-200m", surf(20.0, 30.0, 200.0, 12.0)),
        ("ground-1m", surf(20.0, 30.0, 1.0, 8.0)),
        ("north-pole-1km", surf(90.0, 0.0, 1000.0, 15.0)),
        ("cube-corner-1km", surf(35.264_389_682_754_654, 45.0, 1000.0, 15.0)),
        ("face-edge-1km", surf(0.0, 45.0, 1000.0, 15.0)),
    ]
}

/// Altitude at the start of [`flight_path`] (above the terrain).
pub const FLIGHT_START_M: f64 = 2.0e7;
/// Altitude of the final glide of [`flight_path`] (above the terrain).
pub const FLIGHT_END_M: f64 = 1.0;
/// Distance per frame during the final glide, measured on the reference sphere (at the camera's radius the step is
/// longer by (R + terrain + 1 m) / R, below 1e-3 relative): small enough that vertex swimming shows between frames.
pub const FLIGHT_GLIDE_STEP_M: f64 = 0.05;

/// The scripted flight for the real-GPU jitter review (tier D): `frames` cameras, the first 80 % diving from
/// [`FLIGHT_START_M`] to [`FLIGHT_END_M`] above the terrain at 20° N 30° E (log-spaced altitude, pitch from 85° to 8°,
/// heading north), the rest gliding north at [`FLIGHT_END_M`] by [`FLIGHT_GLIDE_STEP_M`] per frame. Pure and
/// deterministic. `frames` must be at least 10.
pub fn flight_path(radius_m: f64, aspect: f64, seed: u64, frames: usize) -> Vec<Camera> {
    flight_path_field(radius_m, aspect, &planet_generators::height::Reference(seed), frames)
}

/// [`flight_path`] with the camera heights measured above `field`.
pub fn flight_path_field(radius_m: f64, aspect: f64, field: &dyn HeightField, frames: usize) -> Vec<Camera> {
    assert!(frames >= 10, "a flight needs at least 10 frames, got {frames}");
    let fov = 60f64.to_radians();
    let north = Vec3::new(0.0, 0.0, 1.0);
    let at = |lat: f64, lon: f64, h: f64| above_terrain(radius_m, field, lat, lon, h);
    let dive = frames * 4 / 5;
    let ratio = FLIGHT_END_M / FLIGHT_START_M;
    (0..frames)
        .map(|i| {
            let (lat, h, pitch_deg) = if i < dive {
                let t = i as f64 / (dive - 1) as f64;
                (20.0, FLIGHT_START_M * libm::pow(ratio, t), 85.0 - 77.0 * t)
            } else {
                let s = (i - dive + 1) as f64 * FLIGHT_GLIDE_STEP_M;
                (20.0 + (s / radius_m).to_degrees(), FLIGHT_END_M, 8.0)
            };
            Camera::at_surface_point(at(lat, 30.0, h), north, pitch_deg.to_radians(), fov, aspect, 0.1)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scripted_views_field;
    use planet_generators::height::Reference;
    use std::cell::RefCell;
    use std::collections::HashMap;

    const R: f64 = 6_371_000.0;

    fn request(view: usize, cells: u32) -> TerrainRequest {
        let (_, camera) = scripted_views_field(R, 4.0 / 3.0, &Reference(1))[view];
        TerrainRequest {
            camera,
            size: (128, 96),
            view: TerrainView::Level,
            lod: LodParams { cells, viewport_h_px: 192.0, tau_px: 2.5, max_level: 26, ..LodParams::earth_1080p() },
            face_mapping: "tangent-v1".into(),
            seed: 1,
        }
    }

    /// Plans with a counting keyer standing in for `MeshKeyer`: returns the plan and how often each tile's key was derived.
    fn plan_counting(req: &TerrainRequest, cache: &mut SelectionCache) -> (TerrainPlan, HashMap<TileId, u32>) {
        let derived = RefCell::new(HashMap::new());
        let key = |t: TileId| {
            *derived.borrow_mut().entry(t).or_insert(0u32) += 1;
            hash_u64s(0x7465_7374, &[t.raw(), u64::from(req.lod.cells)])
        };
        let plan = plan_terrain_keyed(req, &Reference(1), cache, Some(&key), &1usize).unwrap();
        (plan, derived.into_inner())
    }

    // spec: LOD-009
    #[test]
    fn a_warm_plan_derives_no_mesh_key_and_a_moved_camera_only_the_new_tiles() {
        let a = request(6, 16);
        let mut cache = SelectionCache::new();
        let (cold, first) = plan_counting(&a, &mut cache);
        assert_eq!(first.len(), cold.nodes.len(), "the cold plan derives the key of every tile");
        assert!(first.values().all(|&n| n == 1), "each key once: {first:?}");
        let (warm, none) = plan_counting(&a, &mut cache);
        assert!(none.is_empty(), "a warm plan of unchanged tiles derives no mesh key, it derived {}", none.len());
        assert_eq!(warm, cold);

        let mut b = a.clone();
        b.camera.position = PlanetFixed(b.camera.position.0 + b.camera.forward * 30.0);
        let (moved, new) = plan_counting(&b, &mut cache);
        let seen: std::collections::HashSet<TileId> = cold.nodes.iter().map(|n| n.tile).collect();
        let fresh: Vec<TileId> = moved.nodes.iter().map(|n| n.tile).filter(|t| !seen.contains(t)).collect();
        assert!(!fresh.is_empty() && fresh.len() < moved.nodes.len(), "the glide must keep some tiles and add some");
        let mut derived: Vec<TileId> = new.keys().copied().collect();
        let mut want = fresh;
        derived.sort_by_key(|t| t.raw());
        want.sort_by_key(|t| t.raw());
        assert_eq!(derived, want, "only the new tiles derive a key");

        // A changed cell count starts the keys over: every tile derives again, with the new count in its key.
        let c = request(6, 32);
        let (regrid, all) = plan_counting(&c, &mut cache);
        assert_eq!(all.len(), regrid.nodes.len());
        for n in &regrid.nodes {
            assert_eq!(n.mesh_key, hash_u64s(0x7465_7374, &[n.tile.raw(), 32]), "the key of {:?} is the one of 32 cells", n.tile);
        }
    }
}
