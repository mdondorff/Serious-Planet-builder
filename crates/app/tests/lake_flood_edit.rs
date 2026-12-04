//! Tier B, REND-065 and TEST-187: a lake over the editor's real edit path. A world with a stub lake (a disc of baked water) takes an edit the way the viewer does it: `WorldTerrain::set_definition`, the live flood
//! (`WorldTerrain::refresh_flood`), the water plan's `forget` and the next plan over the world's field. A bay dug into the bank floods from the lake, ground the edit did not touch stays dry though it lies under the
//! level, an island raised in the water dries, and the plan's lake masks follow.

use std::sync::Arc;

use planet::worldfield::WorldTerrain;
use planet_core::cube::TangentWarp;
use planet_core::{Face, PlanetFixed, Vec3};
use planet_frame::look::water::WaterLook;
use planet_frame::water::{plan_water, WaterPlan, WaterRequest, WaterTileCache, WaterView};
use planet_frame::{plan_terrain_threaded, Camera, LodParams, SelectionCache, TerrainRequest, TerrainView};
use planet_generators::global::ReadError;
use planet_generators::lake_flood::{cell_direction, flood_edited, FloodDisc};
use planet_generators::lake_water::{LakeCell, LakeMaskSource};
use planet_world_def::stamp::{Stamp, StampKind};
use planet_world_def::{BodyId, ItemSpec, LiquidTable, WorldDefinition};

const R: f64 = 6_371_000.0;
const RES: u32 = 128;
/// The lake grid: 65,536 cells a face edge, about 153 m a cell.
const N: i64 = 65_536;

/// The baked water of a lake: every cell within `radius_m` of `centre` (a disc), at `level_m`.
struct Disc {
    centre: Vec3,
    radius_m: f64,
    level_m: f64,
}

impl LakeMaskSource for Disc {
    fn cells(&self) -> usize {
        N as usize
    }
    fn lake_at(&self, face: Face, i: i64, j: i64) -> Result<Option<LakeCell>, ReadError> {
        if !(0..N).contains(&i) || !(0..N).contains(&j) {
            return Ok(None);
        }
        let d = cell_direction(&TangentWarp, N, face, i, j);
        Ok((d.angle_to(self.centre) * R <= self.radius_m).then_some(LakeCell { face: Face(0), index: 7, level_m: self.level_m }))
    }
    /// The one lake of the stub (exact, as every source of the viewer answers).
    fn highest_level(&self) -> Result<Option<f64>, ReadError> {
        Ok(Some(self.level_m))
    }
}

fn world() -> WorldTerrain {
    WorldTerrain::open(WorldDefinition::single_planet(R, 5), RES).expect("the world opens")
}

/// `dir` moved `east_m` and `north_m` along the tangent plane (a direction on the sphere).
fn offset(dir: Vec3, east_m: f64, north_m: f64) -> Vec3 {
    let (e1, e2) = dir.tangent_basis();
    (dir * R + e1 * east_m + e2 * north_m).normalized()
}

/// An inland place and a level above every height within 4.5 km of it: a lake of that level over a disc of the ground is under the level everywhere.
fn site(w: &WorldTerrain) -> (Vec3, f64) {
    let field = w.field().unwrap();
    for k in 0..4000u64 {
        let u = |i: u64| planet_core::hash::unit_f64(planet_core::hash::hash_u64s(31, &[k, i])) - 0.5;
        let p = Vec3::new(u(0), u(1), u(2)).normalized();
        let mut hs = Vec::new();
        for a in -9..=9 {
            for b in -9..=9 {
                hs.push(field.height(offset(p, f64::from(a) * 500.0, f64::from(b) * 500.0)));
            }
        }
        let (lo, hi) = (hs.iter().cloned().fold(f64::INFINITY, f64::min), hs.iter().cloned().fold(f64::NEG_INFINITY, f64::max));
        if lo > 100.0 && hi - lo < 400.0 {
            return (p, hi + 1.0);
        }
    }
    panic!("no inland site in 4000 tries");
}

fn stamp(id: u128, dir: Vec3, reach_m: f64, amount_m: f64) -> ItemSpec {
    ItemSpec { id, layer: "stamps".into(), priority: 0, dir, content_hash: 0, reach_m, max_delta_m: amount_m.abs() + 1.0, stamp: None }
        .with_stamp(Stamp::new(StampKind::Hill, [amount_m, 0.0, 0.0]))
}

/// The wet mask samples of a plan, summed over its lake masks.
fn wet_samples(p: &WaterPlan) -> usize {
    p.masks.iter().map(|m| m.codes.iter().filter(|&&c| c >= 128).count()).sum()
}

fn water_at(w: &WorldTerrain, d: Vec3) -> Option<f64> {
    let field = w.field().unwrap();
    let surface = |x: Vec3| field.height(x);
    w.with_water_over(Some(&surface), |wf| wf.water_at(d)).unwrap().unwrap().unwrap().map(|s| s.level_m)
}

/// The viewer's plan of the water over `w` with a camera 8 km over `p`.
fn plan(w: &WorldTerrain, p: Vec3, cache: &mut WaterTileCache) -> (WaterPlan, Vec<planet_core::TileId>) {
    let field = w.field().unwrap();
    let surface = |x: Vec3| field.height(x);
    let lod = LodParams { cells: 16, viewport_h_px: 96.0, tau_px: 2.5, max_level: 26, max_height_m: 12_000.0, ..LodParams::earth_1080p() };
    let ground = field.height(p);
    let camera = Camera::at_surface_point(PlanetFixed(p * (R + ground + 8_000.0)), offset(p, 1.0, 0.0) - p, 1.45, 1.0, 4.0 / 3.0, 1.0);
    let terrain = plan_terrain_threaded(
        &TerrainRequest { camera, size: (128, 96), view: TerrainView::Level, lod: lod.clone(), face_mapping: "tangent-v1".into(), seed: 5 },
        field.as_ref(),
        &mut SelectionCache::new(),
        2,
    )
    .unwrap();
    let tiles: Vec<_> = terrain.nodes.iter().map(|n| n.tile).collect();
    let (table, look) = (LiquidTable::earth(), WaterLook::EARTH);
    let water = w
        .with_water_over(Some(&surface), |wf| {
            let req = WaterRequest {
                source: wf,
                map: &TangentWarp,
                liquids: &table,
                look: &look,
                lod: &lod,
                time_s: 1.0,
                view: WaterView::Lit,
                cut: Some(field.as_ref()),
                lakes: w.lake_masks(),
            };
            plan_water(&req, cache, &terrain)
        })
        .unwrap()
        .expect("the world has water")
        .unwrap();
    (water, tiles)
}

/// What the viewer does after an edit: swap the definition (`set_definition` grows the lakes over the touched ground), and a plan that kept water answers asks again when the flood moved.
fn edit(w: &WorldTerrain, def: WorldDefinition, cache: &mut WaterTileCache) {
    let before = w.flood_revision();
    w.set_definition(Arc::new(def)).unwrap();
    if w.flood_revision() != before {
        cache.forget_answers();
    }
}

// spec: REND-065, GEN-204, TEST-187
#[test]
fn a_bay_dug_into_the_bank_floods_through_the_real_edit_path_and_untouched_ground_beside_it_and_an_island_do_not() {
    let (p, level) = site(&world());
    let lake = Disc { centre: p, radius_m: 1_500.0, level_m: level };
    let w = Arc::new(world().with_lake_masks(Arc::new(lake)));
    let (e, e2) = (offset(p, 1_650.0, 0.0), offset(p, 2_150.0, 0.0)); // outside the disc, on the bank
    let (far, ring) = (offset(p, 3_800.0, 0.0), offset(p, -1_900.0, 0.0)); // far from any edit; untouched ground under the level
                                                                           // Before an edit: the lake is its disc, the bank and the untouched ring are dry (the unedited world floods nothing).
    assert_eq!(water_at(&w, p), Some(level), "the baked water is the lake's");
    for d in [e, e2, far, ring] {
        assert_eq!(water_at(&w, d), None, "dry before the edit");
    }
    let mut cache = WaterTileCache::new();
    let (before, _) = plan(&w, p, &mut cache);
    let wet_before = wet_samples(&before);
    assert!(wet_before > 0, "the lake's nodes carry a mask");

    // The editor digs a bay: a hollow of 1.2 km reach at the bank: the definition swaps, the lakes flood, the plan forgets what the edit changed.
    let mut dug = (*w.definition()).clone();
    dug.put_item_spec(BodyId::PLANET, stamp(1, offset(p, 1_900.0, 0.0), 1_200.0, -80.0)).unwrap();
    edit(&w, dug.clone(), &mut cache);
    assert_eq!(water_at(&w, e), Some(level), "the bay beside the lake floods");
    assert_eq!(water_at(&w, e2), Some(level), "and further in, through the edited cells");
    let e3 = offset(p, 2_800.0, 0.0); // the far end of the bay
    assert_eq!(water_at(&w, e3), Some(level), "to the far end of the bay");
    for d in [far, ring] {
        assert_eq!(water_at(&w, d), None, "ground the edit did not touch stays dry though it lies under the level");
    }
    let (_, tiles) = plan(&w, p, &mut WaterTileCache::new());
    cache.forget(&tiles);
    cache.forget_heights();
    let (after, _) = plan(&w, p, &mut cache);
    let wet_dug = wet_samples(&after);
    assert!(wet_dug > wet_before, "the plan's masks follow the bay: {wet_dug} wet samples against {wet_before}");

    // A ridge raised over the bay and its contact with the lake (a hill of 3 km reach and 900 m, over the level): the flood shrinks and the plan asks again.
    let mut cut = dug.clone();
    cut.put_item_spec(BodyId::PLANET, stamp(3, offset(p, 1_700.0, 0.0), 3_000.0, 900.0)).unwrap();
    edit(&w, cut, &mut cache);
    assert_eq!(water_at(&w, e2), None, "the ground the ridge raised dries");
    assert_eq!(water_at(&w, e3), None, "and the far end of the bay with it");
    let _ = plan(&w, p, &mut cache); // the plan over the world after the second edit runs (`forget_answers` is checked in `water_lake`)
    edit(&w, dug.clone(), &mut cache);
    assert_eq!(water_at(&w, e3), Some(level), "taking the ridge back floods the bay again");

    // An island raised in the water: the ground over the level dries, the lake around it stays.
    let inside = offset(p, -600.0, 0.0);
    let mut both = dug;
    both.put_item_spec(BodyId::PLANET, stamp(2, p, 500.0, 400.0)).unwrap();
    edit(&w, both, &mut cache);
    assert_eq!(water_at(&w, p), None, "the island dries");
    assert_eq!(water_at(&w, inside), Some(level), "the lake round it stays");
    assert_eq!(water_at(&w, e), Some(level), "the bay is still flooded");
    // Taking the edits back dries the bay.
    edit(&w, WorldDefinition::single_planet(R, 5), &mut cache);
    assert_eq!(water_at(&w, e), None, "an undone edit dries the bay");
    assert_eq!(water_at(&w, p), Some(level));
}

// spec: REND-065, GEN-204, TEST-187, CON-29
#[test]
fn a_world_that_opens_with_the_items_in_its_definition_floods_as_an_edited_one_does() {
    let (p, level) = site(&world());
    let mut with_items = WorldDefinition::single_planet(R, 5);
    with_items.put_item_spec(BodyId::PLANET, stamp(1, offset(p, 1_900.0, 0.0), 1_200.0, -80.0)).unwrap();
    let opened = WorldTerrain::open(with_items.clone(), RES).unwrap().with_lake_masks(Arc::new(Disc {
        centre: p,
        radius_m: 1_500.0,
        level_m: level,
    }));
    let edited = world().with_lake_masks(Arc::new(Disc { centre: p, radius_m: 1_500.0, level_m: level }));
    edited.set_definition(Arc::new(with_items)).unwrap();
    for d in [offset(p, 1_650.0, 0.0), offset(p, 2_150.0, 0.0), offset(p, 3_800.0, 0.0), offset(p, -1_900.0, 0.0), p] {
        assert_eq!(water_at(&opened, d), water_at(&edited, d), "a fresh world and an edited one give the same lakes");
    }
    assert_eq!(water_at(&opened, offset(p, 1_650.0, 0.0)), Some(level), "the bay is flooded in the world that opened with it");
    assert_eq!(opened.flood_revision(), edited.flood_revision());
}

// spec: REND-065, GEN-204, TEST-187
#[test]
fn the_flood_reads_the_live_field_and_its_own_baked_field_so_an_item_free_world_floods_nothing() {
    let (p, level) = site(&world());
    let w = Arc::new(world().with_lake_masks(Arc::new(Disc { centre: p, radius_m: 1_500.0, level_m: level })));
    // With no item the field is its own baked field: the live and the baked surface agree everywhere, nothing is touched.
    let field = w.field().unwrap();
    let below = planet_generators::lake_flood::field_below_items(field.as_ref());
    for k in 0..20 {
        let d = offset(p, f64::from(k) * 211.0 - 2_000.0, f64::from(k) * 97.0);
        assert_eq!(field.height(d).to_bits(), below.height(d).to_bits());
    }
    let disc = FloodDisc { dir: p, reach_m: 3_000.0 };
    let lakes = w.lake_masks().unwrap();
    let live = |d: Vec3| field.height(d);
    let o = flood_edited(lakes, &TangentWarp, R, &live, &live, &[disc]).unwrap();
    assert!(o.is_empty(), "no ground differs, so nothing is flooded");
}

// spec: REND-071, TEST-188
#[test]
fn the_frustum_cut_of_the_viewers_world_keeps_a_lakes_level_near_the_lake_and_the_seas_level_elsewhere() {
    let (p, level) = site(&world());
    let w = world().with_lake_masks(Arc::new(Disc { centre: p, radius_m: 1_500.0, level_m: level })).bounding_water();
    let field = w.field().unwrap();
    let sea = field.water_cull_level().expect("a world with water bounds the cut at the sea");
    assert!(level > sea + 50.0, "the lake stands well over the sea: {level} against {sea}");
    // A tile of a hundred metres over the lake, and one on its shore: the volume reaches up to the lake.
    for (name, d) in [("centre", p), ("inside", offset(p, 1_000.0, 0.0)), ("shore", offset(p, 1_550.0, 0.0))] {
        assert_eq!(field.water_cull_level_at(d, 100.0 / R), Some(level), "{name}");
    }
    // Five kilometres from it, and a tile of the same size over nothing: the sea's level alone.
    assert_eq!(field.water_cull_level_at(offset(p, 5_000.0, 0.0), 100.0 / R), Some(sea), "away from the lake");
    assert_eq!(field.water_cull_level_at(offset(p, 0.0, -300_000.0), 100.0 / R), Some(sea), "far from the lake");
    // A cap wider than the lookup's reach takes the highest level of the source, so the levels nest: the inner caps above name the lake's level too.
    assert_eq!(field.water_cull_level_at(p, 0.1), Some(level), "a coarse tile");
    assert_eq!(field.water_cull_level_at(offset(p, 0.0, -300_000.0), 0.1), Some(level), "a coarse tile far from the lake");
    // A world without lakes names the sea's level everywhere.
    let plain = world().bounding_water();
    let f = plain.field().unwrap();
    assert_eq!(f.water_cull_level_at(p, 100.0 / R), f.water_cull_level());
}

/// The baked water of [`Disc`] and a bowl round it: every cell within `bowl_m` of the centre is the lake's bowl (the basin above the baked water, up to the rim).
struct BowlDisc {
    disc: Disc,
    bowl_m: f64,
}

impl LakeMaskSource for BowlDisc {
    fn cells(&self) -> usize {
        N as usize
    }
    fn lake_at(&self, face: Face, i: i64, j: i64) -> Result<Option<LakeCell>, ReadError> {
        self.disc.lake_at(face, i, j)
    }
    fn bowl_at(&self, face: Face, i: i64, j: i64) -> Result<Option<LakeCell>, ReadError> {
        if !(0..N).contains(&i) || !(0..N).contains(&j) {
            return Ok(None);
        }
        let d = cell_direction(&TangentWarp, N, face, i, j);
        Ok((d.angle_to(self.disc.centre) * R <= self.bowl_m).then_some(LakeCell { face: Face(0), index: 7, level_m: self.disc.level_m }))
    }
    fn highest_level(&self) -> Result<Option<f64>, ReadError> {
        self.disc.highest_level()
    }
}

// spec: REND-065, GEN-207, TEST-194, CON-29
#[test]
fn a_bowl_cell_under_the_live_surface_that_joins_the_lake_is_wet_through_the_real_edit_path_a_raised_one_is_dry_and_a_fresh_world_is_the_edited_one() {
    let (p, level) = site(&world());
    let source = || BowlDisc { disc: Disc { centre: p, radius_m: 1_500.0, level_m: level }, bowl_m: 4_000.0 };
    let w = world().with_lake_masks(Arc::new(source()));
    let (bowl_a, bowl_b, outside) = (offset(p, 2_600.0, 0.0), offset(p, -3_200.0, 900.0), offset(p, 4_400.0, 0.0));
    // The baked wet mask is dry there, the bowl holds it and the ground stands under the level: the lake's (the regression of frame-55698: a lake whose water the baked mask lost).
    assert_eq!(water_at(&w, p), Some(level), "the baked water");
    assert_eq!(water_at(&w, bowl_a), Some(level), "a cell of the bowl under the level that joins the baked water");
    assert_eq!(water_at(&w, bowl_b), Some(level), "and on the other side of the lake");
    assert_eq!(water_at(&w, outside), None, "a cell outside the bowl is dry though it lies under the level");
    // A hill raised over one bowl cell above the level (the 27391 case): the cell is dry, the others are unchanged.
    let mut raised = (*w.definition()).clone();
    raised.put_item_spec(BodyId::PLANET, stamp(1, bowl_a, 600.0, 900.0)).unwrap();
    let r0 = w.flood_revision();
    w.set_definition(Arc::new(raised.clone())).unwrap();
    // The plan keeps its answers until the revision moves (`forget_answers`): an edit that holds cells of the bowl moves it though nothing is flooded.
    let r1 = w.flood_revision();
    assert_ne!(r1, r0, "an edit over a bowl moves the revision though it floods nothing");
    assert_eq!(water_at(&w, bowl_a), None, "a bowl cell the edit raised above the level is dry");
    assert_eq!(water_at(&w, bowl_b), Some(level), "the other cells of the bowl are unchanged");
    assert_eq!(water_at(&w, p), Some(level));
    // A world that opens with the hill gives the lakes of the edited one (CON-29), and taking the hill back gives the bowl cell back.
    let opened = WorldTerrain::open(raised.clone(), RES).unwrap().with_lake_masks(Arc::new(source()));
    for k in 0..24 {
        let d = offset(p, f64::from(k) * 311.0 - 3_600.0, f64::from(k) * 137.0 - 1_500.0);
        assert_eq!(water_at(&opened, d), water_at(&w, d), "a fresh world and an edited one give the same lakes at probe {k}");
    }
    // The same item with another amount (the same anchor and reach) is another surface: the revision moves again.
    let mut weaker = raised.clone();
    weaker.put_item_spec(BodyId::PLANET, stamp(1, bowl_a, 600.0, 500.0)).unwrap();
    w.set_definition(Arc::new(weaker)).unwrap();
    let r2 = w.flood_revision();
    assert_ne!(r2, r1, "an item changed in place moves the revision");
    w.set_definition(Arc::new(WorldDefinition::single_planet(R, 5))).unwrap();
    assert_ne!(w.flood_revision(), r2, "taking the last item away moves it too, though no cell was flooded");
    assert_eq!(water_at(&w, bowl_a), Some(level), "an undone edit gives the bowl cell back");
}
