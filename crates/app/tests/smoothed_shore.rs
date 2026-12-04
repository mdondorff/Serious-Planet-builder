//! Tier A, GEN-205 and GEN-204 (S-Erosion-7 E1): the smoothed layer read beside a lake over the editor's real edit path. A world with a synthetic layer at the production geometry (98,304 cells a face
//! edge) and a stub lake takes a dug bay and a long dug channel the way the viewer does it (`WorldTerrain::set_definition`, which grows the lakes over the touched ground). At the baked shore the drawn ground is
//! the plain read's; far from it, along the channel too, it is the smoothed read's; and the flood is decided on the drawn surface, so every flooded cell is under the level on it and the water pass's answer
//! (CON-28) agrees with the lake mask wherever it is read, the long channel's far end included.

use std::sync::Arc;

use planet::worldfield::WorldTerrain;
use planet_core::cube::{direction_to_face, TangentWarp};
use planet_core::hash::hash_u64s;
use planet_core::{Face, Vec3};
use planet_generators::bake::tile::{TileGrid, TileId as PassTile, TileResult, TileStats};
use planet_generators::erosion_layer::{ErosionLayer, LayerSource, LayerTile};
use planet_generators::global::ReadError;
use planet_generators::height_fields::ErosionSwitch;
use planet_generators::lake_flood::cell_direction;
use planet_generators::lake_water::{LakeCell, LakeMaskSource};
use planet_generators::water_halo::WaterHalo;
use planet_world_def::stamp::{Stamp, StampKind};
use planet_world_def::{BodyId, ItemSpec, WorldDefinition};

const R: f64 = 6_371_000.0;
const RES: u32 = 128;
/// The lake grid: 65,536 cells a face edge, about 153 m a cell.
const N: i64 = 65_536;
/// The layer's grid: the production face of 98,304 cells, about 102 m a cell.
const LAYER_CELLS: usize = 98_304;

/// The baked water of a lake: every cell within `radius_m` of `centre` (a disc), at `level_m`.
struct Disc {
    centre: Vec3,
    radius_m: f64,
    level_m: f64,
}

impl LakeMaskSource for Disc {
    fn identity(&self) -> u64 {
        0 // a source with no identity (a test source)
    }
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
}

/// A layer of hashed cell noise of +-20 m at the production geometry, each tile made on demand: the smoothed read differs from the plain one by metres anywhere.
struct SynthLayer {
    grid: TileGrid,
    held: std::sync::Mutex<std::collections::HashMap<(u8, u32, u32), Arc<LayerTile>>>,
}

impl LayerSource for SynthLayer {
    fn grid(&self) -> &TileGrid {
        &self.grid
    }
    fn tile(&self, face: Face, ti: u32, tj: u32) -> Result<Option<Arc<LayerTile>>, String> {
        if let Some(t) = self.held.lock().unwrap().get(&(face.0, ti, tj)) {
            return Ok(Some(Arc::clone(t)));
        }
        let t = self.grid.tile;
        let value = |i: usize, j: usize| {
            let h = (hash_u64s(0x05e1_e189, &[u64::from(face.0), i as u64, j as u64]) >> 11) as f64 / (1u64 << 53) as f64;
            (40.0 * h - 20.0) as f32
        };
        let core: Vec<f32> = (0..t * t).map(|k| value(ti as usize * t + k % t, tj as usize * t + k / t)).collect();
        let stats = TileStats {
            land_cells: 0,
            thermal_passes: 0,
            thermal_moving_at_cap: 0,
            eroded_m3: 0.0,
            deposited_m3: 0.0,
            exported_m3: 0.0,
            clamped_cells: 0,
        };
        let result = Arc::new(TileResult {
            id: PassTile { face, ti, tj },
            core,
            deposited: Vec::new(),
            fill: Vec::new(),
            heights: Vec::new(),
            stats,
        });
        let made = Arc::new(LayerTile::new(result, t)?);
        self.held.lock().unwrap().insert((face.0, ti, tj), Arc::clone(&made));
        Ok(Some(made))
    }
    fn global_range(&self) -> (f64, f64) {
        (-20.0, 20.0)
    }
    fn id(&self) -> u64 {
        0x05e1_e189
    }
}

fn switch(plain_read: bool) -> ErosionSwitch {
    let grid = TileGrid { cells: LAYER_CELLS, tile: 64, halo: 8, radius_m: R };
    let layer = Arc::new(ErosionLayer::new(Arc::new(SynthLayer { grid, held: Default::default() })).unwrap());
    ErosionSwitch { relief: None, layer, sea_level_m: 0.0, channels: None, halo: Arc::new(WaterHalo::sea_only()), plain_read }
}

/// The world over a synthetic layer, with the lake `lake` if given; `plain_read` reads the layer as GEN-188's plain read alone.
fn world(plain_read: bool, lake: Option<Disc>) -> WorldTerrain {
    let w = WorldTerrain::open(WorldDefinition::single_planet(R, 5), RES).expect("the world opens").with_erosion_switch(switch(plain_read));
    match lake {
        Some(l) => w.with_lake_masks(Arc::new(l)),
        None => w,
    }
}

/// `dir` moved `east_m` and `north_m` along the tangent plane (a direction on the sphere).
fn offset(dir: Vec3, east_m: f64, north_m: f64) -> Vec3 {
    let (e1, e2) = dir.tangent_basis();
    (dir * R + e1 * east_m + e2 * north_m).normalized()
}

/// An inland place and a level above every height within 4.5 km of it, over `w`'s own surface.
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

fn water_at(w: &WorldTerrain, d: Vec3) -> Option<f64> {
    let field = w.field().unwrap();
    let surface = |x: Vec3| field.height(x);
    w.with_water_over(Some(&surface), |wf| wf.water_at(d)).unwrap().unwrap().unwrap().map(|s| s.level_m)
}

// spec: GEN-205, GEN-204, REND-065, CON-28, TEST-189
#[test]
fn a_bay_and_a_long_channel_dug_beside_a_lake_flood_on_the_drawn_surface_and_the_baked_shore_is_the_plain_ground() {
    let (p, level) = site(&world(false, None));
    let lake = || Disc { centre: p, radius_m: 1_500.0, level_m: level };
    let (smooth, plain) = (world(false, Some(lake())), world(true, Some(lake())));
    let height = |w: &WorldTerrain, d: Vec3| w.field().unwrap().height(d);

    // The baked shore: from the middle of the water to a third of a kilometre beyond it (the water and the shore ring, and the halo's zero zone) the drawn ground is the plain read's, bit for bit.
    let mut shore = 0;
    for k in 0..40 {
        let d = offset(p, 1_000.0 + f64::from(k) * 15.0, f64::from(k % 5) * 40.0 - 80.0);
        assert_eq!(
            height(&smooth, d).to_bits(),
            height(&plain, d).to_bits(),
            "the baked shore at {} m: the plain read",
            1_000.0 + f64::from(k) * 15.0
        );
        shore += 1;
    }
    assert_eq!(shore, 40);
    // Beyond the halo (from 6 cells, a kilometre) the layer is read smoothed: the drawn ground is not the plain read's.
    let away = (0..40)
        .filter(|k| {
            (height(&smooth, offset(p, 4_600.0 + f64::from(*k) * 20.0, 700.0))
                - height(&plain, offset(p, 4_600.0 + f64::from(*k) * 20.0, 700.0)))
            .abs()
                > 0.05
        })
        .count();
    assert!(away > 30, "away from the water the smoothed ground differs from the plain read ({away} of 40)");

    // A bay at the bank and a long channel of overlapping hollows running on from it, 2.5 km beyond the baked water (the owner's long channel floods far from the baked water): the definition swaps on both worlds.
    let mut dug = (*smooth.definition()).clone();
    for k in 0..9u128 {
        dug.put_item_spec(BodyId::PLANET, stamp(10 + k, offset(p, 1_650.0 + 300.0 * k as f64, 0.0), 1_200.0, -80.0)).unwrap();
    }
    for w in [&smooth, &plain] {
        w.set_definition(Arc::new(dug.clone())).unwrap();
    }
    assert!(smooth.flood_revision() > 0, "the edit flooded something");
    let far_end = offset(p, 4_000.0, 0.0);
    assert_eq!(water_at(&smooth, offset(p, 1_900.0, 0.0)), Some(level), "the bay floods");
    assert_eq!(water_at(&smooth, offset(p, 2_800.0, 0.0)), Some(level), "the channel floods beyond the bay");
    assert_eq!(water_at(&smooth, far_end), Some(level), "to its far end, 2.5 km beyond the baked water");

    // The flood is decided on the drawn surface: every cell it added is under the level on it, and the water pass's answer at the cell agrees with the lake mask (CON-28), cell by cell over the whole region.
    let lakes = smooth.lake_masks().expect("the world has lakes");
    let (face, s, t) = direction_to_face(&TangentWarp, p);
    let to_cell = |u: f64| (((u + 1.0) * 0.5 * N as f64) as i64).clamp(0, N - 1);
    let (ci, cj) = (to_cell(s), to_cell(t));
    let baked = lake();
    let field = smooth.field().unwrap();
    let (mut flooded, mut wet, mut far_flooded) = (0usize, 0usize, 0usize);
    for dj in -50..=60i64 {
        for di in -50..=70i64 {
            let (i, j) = (ci + di, cj + dj);
            let c = cell_direction(&TangentWarp, N, face, i, j);
            let in_mask = lakes.lake_at(face, i, j).unwrap().is_some();
            let in_baked = baked.lake_at(face, i, j).unwrap().is_some();
            let h = field.height(c);
            if in_mask && !in_baked {
                flooded += 1;
                assert!(h < level, "a flooded cell is under the level on the drawn surface ({h} against {level}) at cell ({i}, {j})");
                far_flooded += usize::from(c.angle_to(p) * R > 2_200.0);
            }
            if in_mask {
                wet += 1;
                // the water pass answers the mask where the drawn surface is under the level, and nothing where it is not
                assert_eq!(water_at(&smooth, c).is_some(), h < level, "the water pass and the drawn surface agree at cell ({i}, {j})");
            }
        }
    }
    assert!(flooded > 100 && wet > flooded, "the bay and the channel flood ({flooded} cells, {wet} wet)");
    assert!(far_flooded > 50, "the flood reaches far from the baked water: {far_flooded} cells more than 2.2 km from the lake's middle");
    assert!(smooth.field().unwrap().height(far_end).is_finite());
    // On the dug ground more than a kilometre from the baked water the drawn ground is the smoothed read, not the plain one; at the baked shore it is still the plain read.
    let moved = (0..12)
        .filter(|k| {
            (height(&smooth, offset(p, 3_300.0 + f64::from(*k) * 50.0, 0.0))
                - height(&plain, offset(p, 3_300.0 + f64::from(*k) * 50.0, 0.0)))
            .abs()
                > 0.05
        })
        .count();
    assert!(moved > 8, "far along the channel the ground is the smoothed read ({moved} of 12)");
    for k in 0..12 {
        let d = offset(p, 1_100.0 + f64::from(k) * 40.0, -60.0);
        assert_eq!(height(&smooth, d).to_bits(), height(&plain, d).to_bits(), "the baked shore is still the plain read after the edit");
    }
    // Taking the edits back dries them and restores the world as it was: incremental equals fresh (CON-29).
    smooth.set_definition(Arc::new(WorldDefinition::single_planet(R, 5))).unwrap();
    let fresh = world(false, Some(lake()));
    for k in 0..30 {
        let d = offset(p, 500.0 + f64::from(k) * 170.0, f64::from(k % 7) * 90.0 - 270.0);
        assert_eq!(height(&smooth, d).to_bits(), height(&fresh, d).to_bits(), "an undone edit is the fresh world at {k}");
        assert_eq!(water_at(&smooth, d), water_at(&fresh, d));
    }
}
