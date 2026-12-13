//! Tier A: the surface material part a lit frame carries (REND-080, TEST-226): only when the look turns the function on or the view is one of its two;
//! each node's rule from the region that holds its origin direction (application order, two layers); its water level from the water plan; an edit of a
//! region gives a new definition and new rules.

use planet::matplan::{wanted, MaterialRules};
use planet_core::{PlanetFixed, TileId, Vec3};
use planet_frame::look::file::{LookParams, SurfaceMaterialLook};
use planet_frame::look::shading::ShadeView;
use planet_frame::look::water::WAVES;
use planet_frame::surface_material::{pack_table, rule_word, NODE_SEA_BIT};
use planet_frame::terrain::{TerrainDraw, TileState};
use planet_frame::water::{empty_water_plan, WaterNode};
use planet_frame::{Camera, TerrainPlan};
use planet_world_def::footprint::angle_between;
use planet_world_def::stamp::{Stamp, StampKind};
use planet_world_def::surface_material::SurfaceMaterialTable;
use planet_world_def::{BodyId, ItemSpec, WorldDefinition};
use std::sync::Arc;

const R: f64 = 6.371e6;

fn unit(lat_deg: f64, lon_deg: f64) -> Vec3 {
    let (la, lo) = (lat_deg.to_radians(), lon_deg.to_radians());
    Vec3::new(libm::cos(la) * libm::cos(lo), libm::cos(la) * libm::sin(lo), libm::sin(la))
}

fn region(id: u128, layer: &str, surface: usize, mode: f64) -> ItemSpec {
    let dirs: Vec<Vec3> = [(19.98, 29.98), (19.98, 30.02), (20.02, 30.02), (20.02, 29.98)].iter().map(|(la, lo)| unit(*la, *lo)).collect();
    assert!(dirs.iter().all(|d| angle_between(dirs[0], *d) * R < 9_000.0));
    ItemSpec { id, layer: layer.into(), priority: 0, dir: dirs[0], content_hash: 0, reach_m: 10_000.0, max_delta_m: 0.0, stamp: None }
        .with_stamp(Stamp::new(StampKind::Region, [surface as f64, mode, 0.0]).with_points(&dirs))
}

fn world(items: &[ItemSpec]) -> Arc<WorldDefinition> {
    let mut d = WorldDefinition::single_planet(R, 1);
    for i in items {
        d.put_item_spec(BodyId::PLANET, i.clone()).unwrap();
    }
    Arc::new(d)
}

fn node(tile: TileId, d: Vec3) -> TerrainDraw {
    TerrainDraw {
        tile,
        level: tile.level(),
        origin: PlanetFixed(d * (R + 120.0)),
        camera_relative_origin: [0.0; 3],
        morph: 0.0,
        morph_start_m: 0.0,
        morph_end_m: 0.0,
        color: [0; 4],
        mesh_key: 0,
        preview: false,
        transient_only: false,
        capped: false,
        stitch: 0,
        fine: 0,
        quadrants: 0b1111,
        state: TileState::Exact,
    }
}

/// A lit plan of three nodes: the region's centre, outside it, and the centre again (a second tile).
fn plan(view: ShadeView) -> TerrainPlan {
    let camera = Camera::looking_at_centre(PlanetFixed(unit(20.0, 30.0) * (R + 5_000.0)), Vec3::new(0.0, 0.0, 1.0), 1.0, 1.0, 1.0);
    let mut lit = planet_frame::viewer::viewer_lit_plan(&LookParams::default(), R, 0.0, true, false).unwrap();
    lit.view = view;
    let mut p = planet_frame::viewer::lit_warm_plan(camera, (64, 64), 16, lit);
    let t = |x| TileId::new(planet_core::Face(0), 12, x, 0).unwrap();
    p.nodes = vec![node(t(0), unit(20.0, 30.0)), node(t(1), unit(20.1, 30.0)), node(t(2), unit(20.0, 30.0))];
    p
}

// spec: REND-080, TEST-226
#[test]
fn a_frame_carries_the_part_only_when_the_look_turns_it_on_or_the_view_is_one_of_the_functions_two() {
    // On by default since the owner's D2 (LOOK-015); off is a look that writes `on = false`.
    let on = SurfaceMaterialLook::default();
    assert!(on.on, "the switch's default is on");
    let off = SurfaceMaterialLook { on: false, ..on };
    assert!(!wanted(&off, ShadeView::Lit));
    assert!(wanted(&on, ShadeView::Lit));
    assert!(wanted(&off, ShadeView::SurfaceMaterial) && wanted(&off, ShadeView::SurfaceWeights));
    let def = world(&[]);
    let mut rules = MaterialRules::default();
    let mut p = plan(ShadeView::Lit);
    rules.attach(&def, BodyId::PLANET, &off, &mut p).unwrap();
    assert_eq!(p.surface_material, None, "off and the lit view: the frame is what it was");
    rules.attach(&def, BodyId::PLANET, &on, &mut p).unwrap();
    let part = p.surface_material.clone().expect("on");
    assert_eq!(part.radius_m, R);
    assert_eq!(part.node_words, vec![0; 3], "no region, no water");
    let mut debug = plan(ShadeView::SurfaceMaterial);
    debug.lit = None;
    rules.attach(&def, BodyId::PLANET, &on, &mut debug).unwrap();
    assert_eq!(debug.surface_material, None, "the debug path carries none");
}

// spec: REND-080, REND-092, TEST-226
#[test]
fn a_nodes_rule_is_the_region_last_in_application_order_at_its_origin_and_its_water_level_the_water_plans() {
    let table = SurfaceMaterialTable::earth();
    let (_, slots) = pack_table(&table, &vec![[0.5; 4]; table.materials.len()], false).unwrap();
    let (a, b) = (slots[0], slots[1]);
    // A mode-0 label on `regions` and a mode-2 clip on `stamps`: the label is applied last (GEN-221's test of the CPU function), so it sets the rule.
    let def = world(&[region(1, "regions", a, 0.0), region(2, "stamps", b, 2.0)]);
    assert_eq!(def.region_surface_type_at(BodyId::PLANET, unit(20.0, 30.0)).unwrap(), Some(a));
    let mut rules = MaterialRules::default();
    let mut p = plan(ShadeView::SurfaceWeights);
    let mut water = empty_water_plan(&LookParams::default().water);
    let wn = |node, level_m, lake| WaterNode { node, level_m, liquid: 0, phases: [0.0; WAVES], spacing_m: 1.0, mask: None, lake };
    water.nodes = vec![wn(1, 0.0, false), wn(2, 142.5, true)];
    p.water = Some(water);
    rules.attach(&def, BodyId::PLANET, &SurfaceMaterialLook::default(), &mut p).unwrap();
    let words = p.surface_material.as_ref().unwrap().node_words.clone();
    assert_eq!(words[0], rule_word(&slots, Some(a)), "the label's rule, no water");
    assert_eq!(words[1], NODE_SEA_BIT, "outside every region; the sea in slot 0");
    assert_eq!(words[2], rule_word(&slots, Some(a)), "a lake carries no level: its liquid is the fill depth (REND-092)");
    assert_eq!(rules.dropped, 0);
    // An edit that takes the label away gives a new definition: the clip's rule now, not the cached one.
    let edited = world(&[region(2, "stamps", b, 2.0)]);
    rules.attach(&edited, BodyId::PLANET, &SurfaceMaterialLook::default(), &mut p).unwrap();
    assert_eq!(p.surface_material.as_ref().unwrap().node_words[0], rule_word(&slots, Some(b)));
}
