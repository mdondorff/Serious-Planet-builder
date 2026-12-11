//! Tier A: the surface material's per-pixel liquid depth (REND-092, TEST-233). `liquid_depth` is the CPU function (the authority); `node_liquid`
//! reads it through a node's word and the part's level slots as the shader does. Fixtures put two nodes side by side and read the same ground points of
//! their shared edge through each: a step is a difference of more than 1e-3 m (TEST-233). Heights, levels and fills are f32, as the shader sees them.

use planet_frame::look::water::WaterLook;
use planet_frame::surface_material::{
    build_part, build_part_liquid, lake_liquid, liquid_depth, liquid_levels, node_liquid, node_liquid_masked, sea_levels, with_lake_mask_slot, NodeLiquid,
    SurfaceMaterialPart, LAKE_MASK_WET, NODE_LAKE_BIT, NODE_MASK_NONE, NODE_MASK_SHIFT, NODE_SEA_BIT,
};
use planet_frame::water::{empty_water_plan, WaterNode, WaterPlan};
use planet_world_def::surface_material::SurfaceMaterialTable;

/// TEST-233's step: the liquid depths of one ground point through the two nodes of an edge differ by more than this.
const STEP_M: f32 = 1e-3;

fn node(index: u32, level_m: f32, lake: bool) -> WaterNode {
    WaterNode { node: index, level_m, liquid: 0, phases: [0.0; 4], spacing_m: 1.0, mask: None, lake }
}

/// The part of a plan of `nodes` nodes whose water plan holds `water` (as the material plan builds it: `sea_levels`, then `build_part`).
fn part_of(nodes: usize, water: &WaterPlan) -> SurfaceMaterialPart {
    let t = SurfaceMaterialTable::earth();
    let appearance = vec![[0.5, 0.5, 0.5, 0.5]; t.materials.len()];
    let (part, dropped) = build_part(&t, &appearance, true, 6.371e6, &vec![None; nodes], &sea_levels(Some(water), nodes)).unwrap();
    assert_eq!(dropped, 0);
    part
}

fn water(nodes: Vec<WaterNode>) -> WaterPlan {
    let mut w = empty_water_plan(&WaterLook::EARTH);
    w.nodes = nodes;
    w
}

/// The edge points of a fixture as (height, fill depth), and the steps read through nodes 0 and 1 of `part`.
fn steps(part: &SurfaceMaterialPart, edge: &[(f32, f32)]) -> Vec<(f32, f32, f32, f32)> {
    edge.iter()
        .map(|&(h, fill)| (h, fill, node_liquid(part, 0, h, fill), node_liquid(part, 1, h, fill)))
        .filter(|&(_, _, a, b)| (a - b).abs() > STEP_M)
        .collect()
}

// spec: REND-092, TEST-233
#[test]
fn the_liquid_depth_is_the_sea_on_a_sea_node_and_the_fill_everywhere_and_a_dry_basin_off_the_sea_stays_dry() {
    // The sea: W_sea - h below the level on a sea node, 0 above.
    assert_eq!(liquid_depth(Some(0.0), -12.5, 0.0), 12.5);
    assert_eq!(liquid_depth(Some(0.0), 3.0, 0.0), 0.0);
    // The fill depth everywhere, the larger of the two where both apply.
    assert_eq!(liquid_depth(None, 240.0, 4.25), 4.25);
    assert_eq!(liquid_depth(Some(0.0), -2.0, 6.0), 6.0);
    assert_eq!(liquid_depth(Some(0.0), -9.0, 6.0), 9.0);
    // A dry basin below the sea in a node that is not sea: dry (the owner's canon, frame 11912).
    assert_eq!(liquid_depth(None, -40.0, 0.0), 0.0);
    // The known limit: the same basin inside a sea node reads the sea (ADR 0051 option 1).
    assert_eq!(liquid_depth(Some(0.0), -40.0, 0.0), 40.0);
    // A level of -0 is the level +0 the part stores (`build_part`): the same bits through the word.
    let zero = part_of(1, &water(vec![node(0, -0.0, false)]));
    assert_eq!(liquid_depth(Some(-0.0), 0.0, 0.0).to_bits(), node_liquid(&zero, 0, 0.0, 0.0).to_bits());
    assert_eq!(liquid_depth(Some(-0.0), 0.0, 0.0).to_bits(), 0.0f32.to_bits());
    // f32 throughout: the subtraction is the shader's, one rounding.
    let (w, h) = (0.1f32, -0.3f32);
    assert_eq!(liquid_depth(Some(w), h, 0.0).to_bits(), (w - h).to_bits());
}

// spec: REND-092, TEST-233
#[test]
fn a_node_word_reads_the_sea_level_only_for_a_sea_node_and_a_lake_node_carries_no_level() {
    let w = water(vec![node(0, 0.0, false), node(1, 312.5, true), node(3, 0.0, false)]);
    let part = part_of(4, &w);
    // Node 0 and 3: the sea; node 1 a lake: no level in its word; node 2 no water.
    assert_eq!(node_liquid(&part, 0, -5.0, 0.0), 5.0);
    assert_eq!(node_liquid(&part, 3, -5.0, 0.0), 5.0);
    assert_eq!(node_liquid(&part, 1, 300.0, 0.0), 0.0, "a lake node's ground below the lake's level outside the lake is dry");
    assert_eq!(node_liquid(&part, 1, 300.0, 12.5), 12.5, "the lake is the fill depth at the pixel");
    assert_eq!(node_liquid(&part, 2, -5.0, 0.0), 0.0);
    // Every node reads the fill.
    for k in 0..4 {
        assert_eq!(node_liquid(&part, k, 1_000.0, 2.0), 2.0, "node {k}");
    }
}

// spec: REND-092, TEST-233
#[test]
fn a_lake_edge_across_two_nodes_has_no_step() {
    // Node 0 a lake node of the water plan at 100 m, node 1 dry. The edge runs from the lake through its shore and over a sill to a pit below the
    // lake's level that the lake does not reach (fill 0): REND-080 read 100 - h there through node 0 and 0 through node 1.
    let part = part_of(2, &water(vec![node(0, 100.0, true)]));
    let mut edge = Vec::new();
    for k in 0..=200 {
        let h = 90.0 + k as f32 * 0.1; // 90 m to 110 m
        edge.push((h, (100.0 - h).max(0.0))); // in the lake: the fill is the lake's depth
        edge.push((h, 0.0)); // past the sill: below the level, no fill
    }
    let s = steps(&part, &edge);
    assert!(s.is_empty(), "{} steps on the lake edge, e.g. {:?}", s.len(), &s[..s.len().min(5)]);
}

// spec: REND-092, TEST-233
#[test]
fn an_ocean_edge_has_no_step_and_a_dry_basin_off_the_sea_is_the_known_limit_only_against_a_sea_node() {
    // Node 0 a sea node at 0 m, node 1 not water. At the coast the ground of the edge is at or above the sea on the dry side's samples (the water
    // plan marks a tile wet where a sample is the sea): no step.
    let part = part_of(2, &water(vec![node(0, 0.0, false)]));
    let coast: Vec<(f32, f32)> = (0..=100).map(|k| (k as f32 * 0.25, 0.0)).collect();
    let s = steps(&part, &coast);
    assert!(s.is_empty(), "{} steps on the ocean edge, e.g. {:?}", s.len(), &s[..s.len().min(5)]);
    // A dry basin below the sea reaching the edge: the sea node reads it wet, the other node dry. That is ADR 0051 option 1's known limit, and
    // only there: counted exactly, every such point below the sea with no fill.
    let basin: Vec<(f32, f32)> = (0..=40).map(|k| (-(k as f32) * 0.5, 0.0)).collect();
    let s = steps(&part, &basin);
    assert_eq!(s.len(), 40, "the points below the sea (not 0 m itself) are the known limit");
    assert!(s.iter().all(|&(h, fill, a, b)| h < 0.0 && fill == 0.0 && a == -h && b == 0.0), "{s:?}");
    // Two nodes that are not sea: the basin is dry through both.
    let dry = part_of(2, &water(vec![]));
    assert!(steps(&dry, &basin).is_empty());
    assert!(basin.iter().all(|&(h, f)| node_liquid(&dry, 0, h, f) == 0.0));
}

// spec: REND-092
#[test]
fn the_lake_flag_survives_the_text_form_and_an_older_line_with_a_mask_reads_as_a_lake() {
    let mut w = water(vec![node(0, 0.0, false), node(1, 312.5, true), node(2, 40.0, true)]);
    w.nodes[1].mask = Some(0);
    w.masks.push(planet_frame::water::WaterMask { size: 3, codes: vec![0; 9] });
    let text = w.to_text();
    let read = |t: &str| {
        let lines: Vec<Vec<&str>> = t.lines().map(|l| l.split_whitespace().collect()).collect();
        WaterPlan::from_lines(&lines).unwrap()
    };
    assert_eq!(read(&text), w);
    assert_eq!(text.matches(" lake").count(), 2, "{text}");
    // A plan written before REND-092 has no token: a node with a mask is a lake, one without the sea.
    let older = text.replace(" lake", "");
    let lakes: Vec<bool> = read(&older).nodes.iter().map(|n| n.lake).collect();
    assert_eq!(lakes, [false, true, false]);
}

/// The part of a plan of `nodes` nodes as the material plan builds it with lakes (`liquid_levels`, then `build_part_liquid`).
fn lake_part_of(nodes: usize, water: &WaterPlan) -> SurfaceMaterialPart {
    let t = SurfaceMaterialTable::earth();
    let appearance = vec![[0.5, 0.5, 0.5, 0.5]; t.materials.len()];
    let (part, dropped) = build_part_liquid(&t, &appearance, true, 6.371e6, &vec![None; nodes], &liquid_levels(Some(water), nodes)).unwrap();
    assert_eq!(dropped, 0);
    part
}

// spec: REND-092
#[test]
fn a_lake_node_takes_the_lake_mark_with_its_level_and_the_renderer_writes_its_mask_slot() {
    let w = water(vec![node(0, 0.0, false), node(1, 312.5, true), node(3, 0.0, false)]);
    assert_eq!(liquid_levels(Some(&w), 4), [NodeLiquid::Sea(0.0), NodeLiquid::Lake(312.5), NodeLiquid::None, NodeLiquid::Sea(0.0)]);
    let part = lake_part_of(4, &w);
    let words = &part.node_words;
    assert_eq!(words[0] & (NODE_SEA_BIT | NODE_LAKE_BIT), NODE_SEA_BIT);
    assert_eq!(words[1] & (NODE_SEA_BIT | NODE_LAKE_BIT), NODE_LAKE_BIT);
    assert_eq!((words[1] >> NODE_MASK_SHIFT) & NODE_MASK_NONE, NODE_MASK_NONE, "no mask slot until the renderer uploads the mask");
    assert_eq!(words[2] & (NODE_SEA_BIT | NODE_LAKE_BIT), 0);
    // The renderer's slot goes into a lake node's word only, and keeps the rule and the level slot.
    let with = with_lake_mask_slot(words[1], 2049);
    assert_eq!((with >> NODE_MASK_SHIFT) & NODE_MASK_NONE, 2049);
    assert_eq!(with & !(NODE_MASK_NONE << NODE_MASK_SHIFT), words[1] & !(NODE_MASK_NONE << NODE_MASK_SHIFT));
    assert_eq!(with_lake_mask_slot(words[0], 2049), words[0]);
    assert_eq!(with_lake_mask_slot(words[2], 2049), words[2]);
    assert_eq!(with_lake_mask_slot(words[1], NODE_MASK_NONE), words[1], "a slot outside the field is none");
    // Without a mask the sea and the fill read as before (`node_liquid` is unchanged for every node).
    assert_eq!(node_liquid(&part, 0, -5.0, 0.0), 5.0);
    assert_eq!(node_liquid(&part, 1, 300.0, 0.0), 0.0);
    assert_eq!(node_liquid(&part, 1, 300.0, 12.5), 12.5);
}

// spec: REND-092, TEST-233
#[test]
fn a_lake_node_with_its_mask_wet_reads_the_seabed_under_the_lake_and_with_the_mask_dry_is_unchanged() {
    // Node 0 a lake node at 312.5 m whose baked fill does not hold the lake (the lake stage's lakes are not in the fill: frame 65416, I1/I2).
    let mut part = lake_part_of(2, &water(vec![node(0, 312.5, true)]));
    part.node_words[0] = with_lake_mask_slot(part.node_words[0], 2048);
    let ground: Vec<f32> = (0..=400).map(|k| 280.0 + k as f32 * 0.1).collect(); // 280 m to 320 m
    for &h in &ground {
        for fill in [0.0f32, 4.0] {
            // Wet: the lake's depth over the ground, W_lake - h below the level (the seabed under the water), the fill where it is deeper.
            let wet = node_liquid_masked(&part, 0, h, fill, 1.0);
            assert_eq!(wet.to_bits(), ((312.5f32 - h).max(0.0)).max(fill).to_bits(), "h {h} fill {fill}");
            // Dry: unchanged, the fill alone (as `node_liquid` reads it).
            assert_eq!(node_liquid_masked(&part, 0, h, fill, 0.0).to_bits(), node_liquid(&part, 0, h, fill).to_bits(), "h {h} fill {fill}");
            assert_eq!(node_liquid(&part, 0, h, fill), fill);
            // A node that is not a lake ignores the mask.
            assert_eq!(node_liquid_masked(&part, 1, h, fill, 1.0), fill);
        }
    }
    // The mask's bilinear read at the shore: wet from one half, where the water pass draws the lake (REND-065), dry below.
    assert_eq!(lake_liquid(312.5, LAKE_MASK_WET, 300.0), 12.5);
    assert_eq!(lake_liquid(312.5, 0.75, 300.0), 12.5);
    assert_eq!(lake_liquid(312.5, 0.4999, 300.0), 0.0);
    assert_eq!(lake_liquid(0.1, 1.0, -0.3).to_bits(), (0.1f32 - -0.3f32).to_bits(), "one f32 subtraction, as the shader forms it");
    assert_eq!(lake_liquid(312.5, 1.0, 320.0), 0.0, "ground above the level stays dry under a wet mask");
    // A lake node without a mask slot reads the fill whatever the mask.
    let plain = lake_part_of(1, &water(vec![node(0, 312.5, true)]));
    assert_eq!(node_liquid_masked(&plain, 0, 300.0, 0.0, 1.0), 0.0);
    // The edge to a dry neighbour, where the lake's mask is dry: no step (TEST-233).
    let edge: Vec<(f32, f32)> = ground.iter().map(|&h| (h, 0.0)).collect();
    assert!(edge.iter().all(|&(h, f)| (node_liquid_masked(&part, 0, h, f, 0.0) - node_liquid_masked(&part, 1, h, f, 0.0)).abs() <= STEP_M));
}
