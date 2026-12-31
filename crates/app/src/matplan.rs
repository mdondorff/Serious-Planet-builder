//! The surface material part of a lit frame's plan (REND-080): the body's table (WDEF-021), the look's appearances (LOOK-015), the on flag, the body's
//! radius, and per node the surface-type rule of the region at its origin (chosen on the CPU, the lead 2026-12-09) and the water level the water plan
//! gives it. The renderer uploads what the part says (CON-03).

use planet_core::cube::TangentWarp;
use planet_core::TileId;
use planet_frame::look::file::SurfaceMaterialLook;
use planet_frame::look::shading::ShadeView;
use planet_frame::one_material::{apply_one_material_flags, AtlasCellRanges, Iv, TileDriverRanges};
use planet_frame::rain_map::RainMapPart;
use planet_frame::surface_material::build_part;
use planet_frame::TerrainPlan;
use planet_generators::compact::compact_tile_field;
use planet_generators::height::HeightField;
use planet_generators::rain_map::{RainMap, RAIN_MAP_MAX_LEVEL};
use planet_world_def::{BodyId, WorldDefinition};
use std::collections::HashMap;
use std::sync::Arc;

/// Whether a frame carries the part: the look turns the function on, or the frame draws one of the function's two views (drawn whether or not it is on).
pub fn wanted(look: &SurfaceMaterialLook, view: ShadeView) -> bool {
    look.on || matches!(view, ShadeView::SurfaceMaterial | ShadeView::SurfaceWeights)
}

/// Per tile the surface type of the region that holds its origin direction, kept while the definition is the same one (an edit of a region gives a new
/// definition, and the cache starts over). Also caches tile driver ranges and fine-channel atlas cell ranges for the per-tile one-material flag (REND-094).
#[derive(Default)]
pub struct MaterialRules {
    def: Option<Arc<WorldDefinition>>,
    by_tile: HashMap<TileId, Option<usize>>,
    tile_ranges: HashMap<(TileId, u32), TileDriverRanges>,
    atlas_ranges: HashMap<TileId, AtlasCellRanges>,
    last_types: Vec<Option<usize>>,
    /// The geometry epoch the caller bound ([`MaterialRules::bind_geometry`]): while it is the same, a new definition that only swapped the table
    /// keeps the three caches (WDEF-022). `None`: the caches follow the definition's identity.
    geometry_epoch: Option<u64>,
    /// How often the three caches were started over (a counter for the tests and the drag timing).
    pub cache_clears: u64,
    /// The epoch the caches were filled under.
    bound_epoch: Option<u64>,
    /// Water nodes of the last part past the uniform's distinct levels (drawn with no liquid, never with another node's level).
    pub dropped: usize,
    /// Far nodes of the last plan whose tile was built from other rain than the map's (REND-097): they read their own.
    pub rain_stale: usize,
    /// Whether a stale far node was reported already (once a run is enough to see it).
    rain_reported: bool,
    /// Nodes flagged one-material on the last `attach_with_*` call (REND-094).
    pub one_material_flagged: usize,
}

/// The cache's tile count at which it starts over (a long flight visits more tiles than any frame draws).
const MAX_TILES: usize = 65_536;

/// Sets the rain map part of a lit plan (REND-097): the map, and the far nodes whose tile holds other rain than the map (`lookup` gives the tile's fingerprint; a tile it does not
/// know is not stale). Without a map the part is `None`, and every tile reads its own rain.
pub fn attach_rain(rain: Option<&Arc<RainMap>>, plan: &mut TerrainPlan, mut lookup: impl FnMut(TileId) -> Option<TileDriverRanges>) {
    plan.rain = rain.filter(|_| plan.lit.is_some()).map(|map| {
        let mut part = RainMapPart::new(map);
        for (i, n) in plan.nodes.iter().enumerate().filter(|(_, n)| n.tile.level() <= RAIN_MAP_MAX_LEVEL) {
            if lookup(n.tile).is_some_and(|r| map.agrees(n.tile, r.rain) == Some(false)) {
                part.stale.push(i as u32);
            }
        }
        part
    });
}

/// The driver ranges of `tile` with the rain the map gives it, for the one-material flag (REND-094): the tile's own points do not bound what the map shows between them.
fn with_map_rain(mut r: TileDriverRanges, rain: Option<&Arc<RainMap>>, tile: TileId) -> TileDriverRanges {
    if let Some((lo, hi)) = rain.and_then(|m| m.range(tile)) {
        r.prec_mm = r.prec_mm.union(Iv(f64::from(lo), f64::from(hi)));
    }
    r
}

impl MaterialRules {
    /// Counts the stale far nodes of `plan` and reports the first.
    fn note_rain(&mut self, plan: &TerrainPlan) {
        self.rain_stale = plan.rain.as_ref().map_or(0, |r| r.stale.len());
        if self.rain_stale > 0 && !self.rain_reported {
            self.rain_reported = true;
            eprintln!(
                "warning: {} far tiles hold other rain than the planet's rain map and draw their own (REND-097): the map or the tiles are of an older rain",
                self.rain_stale
            );
        }
    }

    /// Names the geometry the next `attach*` calls read: a new definition with the same `epoch` differs in the surface-material table alone (the
    /// caller's promise, kept by `WorldTerrain::set_surface_material_only`), so the per-tile region types and ranges stay valid. Without a call the
    /// caches start over on every new definition, as before.
    pub fn bind_geometry(&mut self, epoch: u64) {
        self.geometry_epoch = Some(epoch);
    }

    fn record_atlas_ranges(&mut self, plan: &TerrainPlan) {
        if self.atlas_ranges.len() > MAX_TILES {
            self.atlas_ranges.clear();
        }
        let Some(atlas) = plan.channel_atlas.as_ref() else {
            return;
        };
        for an in &atlas.nodes {
            if let (Some(texels), Some(node)) = (an.texels.as_ref(), plan.nodes.get(an.node as usize)) {
                if let Some(r) = AtlasCellRanges::from_atlas_texels(texels) {
                    self.atlas_ranges.insert(node.tile, r);
                } else {
                    self.atlas_ranges.remove(&node.tile);
                }
            }
        }
    }

    /// Sets `plan.surface_material` for a lit plan whose look or view wants it (else `None`, so the frame is what it was before the function existed).
    /// A table beyond the GPU's room or a body beyond the break-up's range is an error naming it.
    pub fn attach(
        &mut self,
        def: &Arc<WorldDefinition>,
        body: BodyId,
        look: &SurfaceMaterialLook,
        plan: &mut TerrainPlan,
    ) -> Result<(), String> {
        self.one_material_flagged = 0;
        self.last_types.clear();
        let Some(view) = plan.lit.as_ref().map(|l| l.view) else {
            plan.surface_material = None;
            return Ok(());
        };
        if !wanted(look, view) {
            plan.surface_material = None;
            return Ok(());
        }
        // The caches hold what the regions and the tiles' fields say, not the table: with a bound epoch they follow the epoch, else the definition.
        let first_fill = self.def.is_none();
        let same = match (self.geometry_epoch, self.bound_epoch) {
            (Some(e), Some(b)) => e == b,
            _ => self.def.as_ref().is_some_and(|d| Arc::ptr_eq(d, def)),
        };
        if first_fill || !same || self.by_tile.len() > MAX_TILES {
            self.by_tile.clear();
            self.tile_ranges.clear();
            self.atlas_ranges.clear();
            self.cache_clears += 1;
        }
        self.def = Some(Arc::clone(def));
        self.bound_epoch = self.geometry_epoch;
        let table = def.surface_material(body);
        let radius_m = def.body_radius(body).map_err(|e| e.to_string())?;
        if radius_m > planet_generators::surface_material::MAX_BREAKUP_RADIUS_M {
            return Err(format!(
                "the radius {radius_m} m of body {} is above the break-up's range of {} m (GEN-222)",
                body.0,
                planet_generators::surface_material::MAX_BREAKUP_RADIUS_M
            ));
        }
        let mut types = Vec::with_capacity(plan.nodes.len());
        for n in &plan.nodes {
            let t = match self.by_tile.get(&n.tile) {
                Some(t) => *t,
                None => {
                    let t = def.region_surface_type_at(body, n.origin.0.normalized()).map_err(|e| e.to_string())?;
                    self.by_tile.insert(n.tile, t);
                    t
                }
            };
            types.push(t);
        }
        // The sea's level on sea nodes only; a lake's liquid is the fragment's fill depth (REND-092).
        let levels = planet_frame::surface_material::sea_levels(plan.water.as_ref(), plan.nodes.len());
        let (mut part, dropped) = build_part(&table, &look.appearance_for(&table), look.on, radius_m, &types, &levels)?;
        // REND-091: each slot's texture set, f0 and metallic (LOOK-016); the renderer resolves the names against its bound pack
        part.pbr =
            look.pbr_for(&table).iter().map(|m| (m.set.as_ref().map(|s| s.as_str().to_string()), m.f0 as f32, m.metallic as f32)).collect();
        self.dropped = dropped;
        self.last_types = types;
        plan.surface_material = Some(part);
        Ok(())
    }

    /// [`attach`](MaterialRules::attach) plus REND-094's per-tile one-material flag using a caller-supplied tile-range lookup (e.g., from
    /// `TerrainRenderer::tile_driver_ranges` in the live viewer so zero tiles are rebuilt on the frame thread).
    pub fn attach_with_ranges(
        &mut self,
        def: &Arc<WorldDefinition>,
        body: BodyId,
        look: &SurfaceMaterialLook,
        rain: Option<&Arc<RainMap>>,
        plan: &mut TerrainPlan,
        mut lookup: impl FnMut(TileId) -> Option<TileDriverRanges>,
    ) -> Result<(), String> {
        self.attach(def, body, look, plan)?;
        attach_rain(rain, plan, &mut lookup);
        self.note_rain(plan);
        if plan.surface_material.is_none() || !look.on {
            return Ok(());
        }
        self.record_atlas_ranges(plan);
        let table = def.surface_material(body);
        let atlas_ranges = &self.atlas_ranges;
        let (flagged, _) = apply_one_material_flags(
            &table,
            plan,
            &self.last_types,
            |tile| lookup(tile).map(|r| with_map_rain(r, rain, tile)),
            |tile| atlas_ranges.get(&tile).copied(),
        );
        self.one_material_flagged = flagged;
        Ok(())
    }

    /// [`attach`](MaterialRules::attach) plus REND-094's per-tile one-material flag, computing and caching tile ranges on demand from `field`
    /// (for offscreen stills, perf scenes, and benches where tiles upload after planning).
    #[allow(clippy::too_many_arguments)]
    pub fn attach_with_field(
        &mut self,
        def: &Arc<WorldDefinition>,
        body: BodyId,
        look: &SurfaceMaterialLook,
        field: &dyn HeightField,
        radius_m: f64,
        rain: Option<&Arc<RainMap>>,
        plan: &mut TerrainPlan,
    ) -> Result<(), String> {
        self.attach(def, body, look, plan)?;
        let cells = plan.cells;
        if self.tile_ranges.len() > MAX_TILES {
            self.tile_ranges.clear();
        }
        // Without the material part the caches were not checked against the definition: the map is taken as it is.
        let checked = plan.surface_material.is_some();
        let tile_ranges = &mut self.tile_ranges;
        let mut lookup = |tile: TileId| {
            Some(*tile_ranges.entry((tile, cells)).or_insert_with(|| {
                let ct = compact_tile_field(field, &TangentWarp, tile, cells, radius_m);
                TileDriverRanges::from_compact_tile(&ct)
            }))
        };
        attach_rain(rain, plan, |tile| if checked { lookup(tile) } else { None });
        self.note_rain(plan);
        if plan.surface_material.is_none() || !look.on {
            return Ok(());
        }
        self.record_atlas_ranges(plan);
        let table = def.surface_material(body);
        let tile_ranges = &mut self.tile_ranges;
        let atlas_ranges = &self.atlas_ranges;
        let (flagged, _) = apply_one_material_flags(
            &table,
            plan,
            &self.last_types,
            |tile| {
                Some(*tile_ranges.entry((tile, cells)).or_insert_with(|| {
                    let ct = compact_tile_field(field, &TangentWarp, tile, cells, radius_m);
                    TileDriverRanges::from_compact_tile(&ct)
                }))
                .map(|r| with_map_rain(r, rain, tile))
            },
            |tile| atlas_ranges.get(&tile).copied(),
        );
        self.one_material_flagged = flagged;
        Ok(())
    }
}
