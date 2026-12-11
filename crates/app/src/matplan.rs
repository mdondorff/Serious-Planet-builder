//! The surface material part of a lit frame's plan (REND-080): the body's table (WDEF-021), the look's appearances (LOOK-015), the on flag, the body's
//! radius, and per node the surface-type rule of the region at its origin (chosen on the CPU, the lead 2026-12-09) and the water level the water plan
//! gives it. The renderer uploads what the part says (CON-03).

use planet_core::TileId;
use planet_frame::look::file::SurfaceMaterialLook;
use planet_frame::look::shading::ShadeView;
use planet_frame::surface_material::build_part;
use planet_frame::TerrainPlan;
use planet_world_def::{BodyId, WorldDefinition};
use std::collections::HashMap;
use std::sync::Arc;

/// Whether a frame carries the part: the look turns the function on, or the frame draws one of the function's two views (drawn whether or not it is on).
pub fn wanted(look: &SurfaceMaterialLook, view: ShadeView) -> bool {
    look.on || matches!(view, ShadeView::SurfaceMaterial | ShadeView::SurfaceWeights)
}

/// Per tile the surface type of the region that holds its origin direction, kept while the definition is the same one (an edit of a region gives a new
/// definition, and the cache starts over).
#[derive(Default)]
pub struct MaterialRules {
    def: Option<Arc<WorldDefinition>>,
    by_tile: HashMap<TileId, Option<usize>>,
    /// Water nodes of the last part past the uniform's distinct levels (drawn with no liquid, never with another node's level).
    pub dropped: usize,
}

/// The cache's tile count at which it starts over (a long flight visits more tiles than any frame draws).
const MAX_TILES: usize = 65_536;

impl MaterialRules {
    /// Sets `plan.surface_material` for a lit plan whose look or view wants it (else `None`, so the frame is what it was before the function existed).
    /// A table beyond the GPU's room or a body beyond the break-up's range is an error naming it.
    pub fn attach(
        &mut self,
        def: &Arc<WorldDefinition>,
        body: BodyId,
        look: &SurfaceMaterialLook,
        plan: &mut TerrainPlan,
    ) -> Result<(), String> {
        let Some(view) = plan.lit.as_ref().map(|l| l.view) else {
            plan.surface_material = None;
            return Ok(());
        };
        if !wanted(look, view) {
            plan.surface_material = None;
            return Ok(());
        }
        if !self.def.as_ref().is_some_and(|d| Arc::ptr_eq(d, def)) || self.by_tile.len() > MAX_TILES {
            self.def = Some(Arc::clone(def));
            self.by_tile.clear();
        }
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
        let mut levels = vec![None; plan.nodes.len()];
        if let Some(w) = &plan.water {
            for n in &w.nodes {
                if let Some(l) = levels.get_mut(n.node as usize) {
                    *l = Some(n.level_m);
                }
            }
        }
        let (mut part, dropped) = build_part(&table, &look.appearance_for(&table), look.on, radius_m, &types, &levels)?;
        // REND-091: each slot's texture set, f0 and metallic (LOOK-016); the renderer resolves the names against its bound pack
        part.pbr =
            look.pbr_for(&table).iter().map(|m| (m.set.as_ref().map(|s| s.as_str().to_string()), m.f0 as f32, m.metallic as f32)).collect();
        self.dropped = dropped;
        plan.surface_material = Some(part);
        Ok(())
    }
}
