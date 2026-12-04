//! Tier A: per-cell and hierarchical quadtree height-delta bound aggregates (`WDEF-020`, `TEST-193`, `SPIKE-29`).

use planet_core::{Face, TangentWarp, TileId, Vec3};
use planet_world_def::cells;
use planet_world_def::footprint::Cap;
use planet_world_def::item::{Anchor, Item, ItemStroke};
use planet_world_def::stamp::{BrushKind, Stamp, StampKind};
use planet_world_def::{BodyId, CellBound, ItemSpec, WorldDefinition, DEFAULT_ITEM_LAYER};
use std::collections::BTreeMap;

const R: f64 = 6_371_000.0;

fn unit(lat_deg: f64, lon_deg: f64) -> Vec3 {
    let (la, lo) = (lat_deg.to_radians(), lon_deg.to_radians());
    Vec3::new(libm::cos(la) * libm::cos(lo), libm::cos(la) * libm::sin(lo), libm::sin(la))
}

fn stamp_spec(id: u128, layer: &str, priority: i32, at: Vec3, reach_m: f64, max_delta_m: f64, stamp: Stamp) -> ItemSpec {
    ItemSpec { id, layer: layer.into(), priority, dir: at, content_hash: 0, reach_m, max_delta_m, stamp: None }.with_stamp(stamp)
}

fn opaque_spec(id: u128, layer: &str, at: Vec3, reach_m: f64, max_delta_m: f64) -> ItemSpec {
    ItemSpec { id, layer: layer.into(), priority: 0, dir: at, content_hash: id, reach_m, max_delta_m, stamp: None }
}

fn brush_spec(id: u128, layer: &str, lat: f64, lon: f64, strokes: Vec<ItemStroke>) -> ItemSpec {
    let item = Item {
        id,
        body: BodyId::PLANET,
        surface: "sphere".into(),
        layer: layer.into(),
        priority: 0,
        kind: "brush".into(),
        anchor: Anchor { latitude_deg: lat, longitude_deg: lon, height_m: 0.0, heading_deg: 0.0 },
        reach_m: 8_000.0,
        max_delta_m: 200.0,
        params: BTreeMap::new(),
        base_hash: 1,
        generator_version: 1,
        stage_version: 1,
        name: None,
        notes: None,
        points: Vec::new(),
        group: None,
        part: None,
        mask_layer: None,
        strokes,
    };
    item.spec()
}

fn line_points(lat: f64, lon: f64, dlat: f64, dlon: f64) -> Vec<Vec3> {
    vec![unit(lat, lon), unit(lat + dlat, lon + dlon)]
}

fn region_points(lat: f64, lon: f64, d: f64) -> Vec<Vec3> {
    vec![unit(lat, lon), unit(lat + d, lon), unit(lat + d, lon + d), unit(lat, lon + d)]
}

fn bound_bits(b: CellBound) -> (usize, usize, [u64; 9]) {
    (
        b.item_count,
        b.stroke_count,
        [
            b.additive_lo_m.to_bits(),
            b.additive_hi_m.to_bits(),
            b.ridge_hi_m.to_bits(),
            b.channel_lo_m.to_bits(),
            b.seek_min_target_m.to_bits(),
            b.seek_max_target_m.to_bits(),
            b.seek_max_delta_m.to_bits(),
            b.max_reach_m.to_bits(),
            b.max_delta_sum_m.to_bits(),
        ],
    )
}

fn mixed_specs() -> Vec<ItemSpec> {
    let a = unit(20.0, 30.0);
    let b = unit(20.1, 30.15);
    let c = unit(-12.5, 110.0);
    // Near a cube face edge (45 deg longitude) to exercise cross-face queries.
    let seam = unit(10.0, 44.98);
    vec![
        stamp_spec(1, DEFAULT_ITEM_LAYER, 1, a, 4_000.0, 180.0, Stamp::new(StampKind::Hill, [150.0, 0.0, 0.0])),
        stamp_spec(2, DEFAULT_ITEM_LAYER, -1, a, 3_000.0, 90.0, Stamp::new(StampKind::Hill, [-75.0, 0.0, 0.0])),
        stamp_spec(3, DEFAULT_ITEM_LAYER, 0, b, 5_000.0, 120.0, Stamp::new(StampKind::Crater, [110.0, 0.0, 0.0])),
        stamp_spec(4, DEFAULT_ITEM_LAYER, 2, a, 4_500.0, 200.0, Stamp::new(StampKind::Plateau, [420.0, 0.0, 0.0])),
        stamp_spec(5, DEFAULT_ITEM_LAYER, 3, b, 4_500.0, 140.0, Stamp::new(StampKind::Plateau, [-120.0, 0.0, 0.0])),
        stamp_spec(
            6,
            DEFAULT_ITEM_LAYER,
            0,
            a,
            8_000.0,
            300.0,
            Stamp::new(StampKind::Ridge, [260.0, 400.0, 0.0]).with_points(&line_points(20.0, 30.0, 0.02, 0.02)),
        ),
        stamp_spec(
            7,
            DEFAULT_ITEM_LAYER,
            0,
            b,
            8_000.0,
            190.0,
            Stamp::new(StampKind::Ridge, [175.0, 300.0, 0.0]).with_points(&line_points(20.1, 30.15, 0.02, 0.0)),
        ),
        stamp_spec(
            8,
            DEFAULT_ITEM_LAYER,
            0,
            a,
            8_000.0,
            220.0,
            Stamp::new(StampKind::Channel, [210.0, 350.0, 0.0]).with_points(&line_points(20.0, 30.0, -0.02, 0.01)),
        ),
        stamp_spec(
            9,
            DEFAULT_ITEM_LAYER,
            0,
            b,
            8_000.0,
            95.0,
            Stamp::new(StampKind::Channel, [80.0, 250.0, 0.0]).with_points(&line_points(20.1, 30.15, 0.0, -0.02)),
        ),
        stamp_spec(
            10,
            DEFAULT_ITEM_LAYER,
            0,
            a,
            8_000.0,
            0.0,
            Stamp::new(StampKind::Region, [0.0, 2.0, 0.0]).with_points(&region_points(20.0, 30.0, 0.01)),
        ),
        brush_spec(
            11,
            DEFAULT_ITEM_LAYER,
            20.05,
            30.05,
            vec![
                ItemStroke { kind: BrushKind::Raise, radius_m: 100.0, strength_m: 35.0, target_m: None, points: vec![(20.05, 30.05)] },
                ItemStroke { kind: BrushKind::Lower, radius_m: 100.0, strength_m: 25.0, target_m: None, points: vec![(20.051, 30.05)] },
                ItemStroke { kind: BrushKind::Smooth, radius_m: 120.0, strength_m: 15.0, target_m: None, points: vec![(20.05, 30.051)] },
                ItemStroke {
                    kind: BrushKind::Flatten,
                    radius_m: 90.0,
                    strength_m: 40.0,
                    target_m: Some(250.0),
                    points: vec![(20.051, 30.051)],
                },
            ],
        ),
        opaque_spec(12, DEFAULT_ITEM_LAYER, seam, 6_000.0, 50.0),
        stamp_spec(13, "other", 0, c, 5_000.0, 999.0, Stamp::new(StampKind::Hill, [999.0, 0.0, 0.0])),
    ]
}

// spec: WDEF-020, TEST-193
#[test]
fn summary_bounds_are_bit_identical_across_insertion_order_removal_and_reindex() {
    let specs = mixed_specs();
    let mut forward = WorldDefinition::single_planet(R, 7);
    for s in &specs {
        forward.put_item_spec(BodyId::PLANET, s.clone()).unwrap();
    }

    let mut reversed = WorldDefinition::single_planet(R, 7);
    for s in specs.iter().rev() {
        reversed.put_item_spec(BodyId::PLANET, s.clone()).unwrap();
    }
    assert_eq!(forward, reversed);
    assert_eq!(
        bound_bits(forward.layer_bound(BodyId::PLANET, DEFAULT_ITEM_LAYER).unwrap()),
        bound_bits(reversed.layer_bound(BodyId::PLANET, DEFAULT_ITEM_LAYER).unwrap()),
    );

    // Removing and re-inserting items leaves identical summary bounds; removing every item empties every node.
    let mut edited = forward.clone();
    assert!(edited.remove_item(BodyId::PLANET, 4));
    assert!(edited.remove_item(BodyId::PLANET, 11));
    edited.put_item_spec(BodyId::PLANET, specs[3].clone()).unwrap();
    edited.put_item_spec(BodyId::PLANET, specs[10].clone()).unwrap();
    assert_eq!(
        bound_bits(forward.layer_bound(BodyId::PLANET, DEFAULT_ITEM_LAYER).unwrap()),
        bound_bits(edited.layer_bound(BodyId::PLANET, DEFAULT_ITEM_LAYER).unwrap()),
    );
    let query_cap = Cap { centre: unit(20.05, 30.05), angle: 0.03 };
    assert_eq!(
        bound_bits(forward.cap_bound(BodyId::PLANET, DEFAULT_ITEM_LAYER, query_cap).unwrap()),
        bound_bits(edited.cap_bound(BodyId::PLANET, DEFAULT_ITEM_LAYER, query_cap).unwrap()),
    );

    // Radius change triggers reindex across cell levels and restores exact bounds when set back.
    edited.set_body_radius(BodyId::PLANET, R * 0.5);
    assert_eq!(edited.layer_bound(BodyId::PLANET, DEFAULT_ITEM_LAYER).unwrap().item_count, 12);
    edited.set_body_radius(BodyId::PLANET, R);
    assert_eq!(
        bound_bits(forward.layer_bound(BodyId::PLANET, DEFAULT_ITEM_LAYER).unwrap()),
        bound_bits(edited.layer_bound(BodyId::PLANET, DEFAULT_ITEM_LAYER).unwrap()),
    );

    // Removing every item of the default layer leaves every summary node empty while preserving the "other" layer.
    for s in &specs {
        if s.layer == DEFAULT_ITEM_LAYER {
            assert!(edited.remove_item(BodyId::PLANET, s.id));
        }
    }
    assert!(edited.layer_bound(BodyId::PLANET, DEFAULT_ITEM_LAYER).unwrap().is_empty());
    assert_eq!(edited.layer_bound(BodyId::PLANET, "other").unwrap().item_count, 1);
    let root = TileId::new(Face(0), 0, 0, 0).unwrap();
    assert_eq!(edited.summary_bound(BodyId::PLANET, DEFAULT_ITEM_LAYER, root).unwrap(), CellBound::EMPTY);
}

// spec: WDEF-020, TEST-193
#[test]
fn cap_and_tile_bounds_contain_every_stamp_combination_and_never_miss_touching_items() {
    let specs = mixed_specs();
    let mut def = WorldDefinition::single_planet(R, 11);
    for s in &specs {
        def.put_item_spec(BodyId::PLANET, s.clone()).unwrap();
    }

    // Verify layer_bound semantics: ridges take max (260, not 260+175), channels take min (-210, not -210-80), region adds 0.
    let lb = def.layer_bound(BodyId::PLANET, DEFAULT_ITEM_LAYER).unwrap();
    assert_eq!(lb.item_count, 12);
    assert_eq!(lb.stroke_count, 4);
    assert_eq!(lb.ridge_hi_m, 260.0);
    assert_eq!(lb.channel_lo_m, -210.0);
    // additive_hi: hill(+150) + crater(+110) + raise(+35) + smooth(+15) + opaque(+50) = 360.0
    assert_eq!(lb.additive_hi_m, 360.0);
    // additive_lo: hill(-75) + crater(-110) + lower(-25) + smooth(-15) + opaque(-50) = -275.0
    assert_eq!(lb.additive_lo_m, -275.0);
    assert_eq!(lb.seek_min_target_m, -120.0);
    assert_eq!(lb.seek_max_target_m, 420.0);
    assert_eq!(lb.seek_max_delta_m, 200.0 + 140.0 + 40.0);

    // Every touching item returned by footprint_items_cap is accounted for, and every simulated height lies inside apply_to_base.
    let caps = [
        Cap { centre: unit(20.0, 30.0), angle: 0.005 },
        Cap { centre: unit(20.05, 30.08), angle: 0.02 },
        Cap { centre: unit(10.0, 45.02), angle: 0.002 }, // across face edge from opaque item at lon 44.98
        Cap { centre: unit(-45.0, -90.0), angle: 0.01 }, // empty ground
    ];
    for cap in caps {
        let touching = def.footprint_items_cap(BodyId::PLANET, DEFAULT_ITEM_LAYER, cap).unwrap();
        let cb = def.cap_bound(BodyId::PLANET, DEFAULT_ITEM_LAYER, cap).unwrap();
        assert!(cb.item_count >= touching.len(), "cap {cap:?}: bound missed items ({} < {})", cb.item_count, touching.len());
        let direct = CellBound::from_items(&touching);
        for (base_lo, base_hi) in [(-500.0, 100.0), (0.0, 0.0), (300.0, 900.0)] {
            let (b_lo, b_hi) = cb.apply_to_base(base_lo, base_hi);
            let (d_lo, d_hi) = direct.apply_to_base(base_lo, base_hi);
            assert!(b_lo <= d_lo + 1e-9 && b_hi >= d_hi - 1e-9, "cap bound [{b_lo}, {b_hi}] must contain direct [{d_lo}, {d_hi}]");
            // Adversarially simulate extreme orders of additive, seek, ridge and channel steps.
            for &h0 in &[base_lo, 0.5 * (base_lo + base_hi), base_hi] {
                let mut h_up = h0;
                let mut h_dn = h0;
                // Seek first, then additive + ridge/channel.
                if direct.has_seek() && direct.seek_max_delta_m > 0.0 {
                    let up_step = (direct.seek_max_target_m - h_up).clamp(-direct.seek_max_delta_m, direct.seek_max_delta_m);
                    h_up += up_step.max(0.0);
                    let dn_step = (direct.seek_min_target_m - h_dn).clamp(-direct.seek_max_delta_m, direct.seek_max_delta_m);
                    h_dn += dn_step.min(0.0);
                }
                h_up += direct.additive_hi_m + direct.ridge_hi_m;
                h_dn += direct.additive_lo_m + direct.channel_lo_m;
                assert!(h_up <= b_hi && h_dn >= b_lo, "simulated [{h_dn}, {h_up}] escaped [{b_lo}, {b_hi}]");

                // Additive first, then seek, then ridge/channel.
                let mut h_up2 = h0 + direct.additive_hi_m;
                let mut h_dn2 = h0 + direct.additive_lo_m;
                if direct.has_seek() && direct.seek_max_delta_m > 0.0 {
                    let up_step = (direct.seek_max_target_m - h_up2).clamp(-direct.seek_max_delta_m, direct.seek_max_delta_m);
                    h_up2 += up_step.max(0.0);
                    let dn_step = (direct.seek_min_target_m - h_dn2).clamp(-direct.seek_max_delta_m, direct.seek_max_delta_m);
                    h_dn2 += dn_step.min(0.0);
                }
                h_up2 += direct.ridge_hi_m;
                h_dn2 += direct.channel_lo_m;
                assert!(h_up2 <= b_hi && h_dn2 >= b_lo, "reverse simulated [{h_dn2}, {h_up2}] escaped [{b_lo}, {b_hi}]");
            }
        }
    }

    // tile_bound covers every item returned by footprint_items for both coarse and fine tiles.
    for level in [3u8, cells::cell_level(R), 12] {
        let tile = TileId::from_direction(&TangentWarp, unit(20.05, 30.05), level);
        let touching = def.footprint_items(BodyId::PLANET, DEFAULT_ITEM_LAYER, tile, 0.25).unwrap();
        let tb = def.tile_bound(BodyId::PLANET, DEFAULT_ITEM_LAYER, tile, 0.25).unwrap();
        assert!(tb.item_count >= touching.len(), "level {level}: {} < {}", tb.item_count, touching.len());
    }
}

// spec: WDEF-020, TEST-193
#[test]
fn dense_5000_item_cluster_queries_scale_with_quadtree_nodes_not_item_count() {
    let mut def = WorldDefinition::single_planet(R, 29);
    // 5,000 items packed into a ~25 km cluster (SPIKE-29 density).
    let mut expected_max_delta = 0.0f64;
    for i in 0..5_000u128 {
        let gx = (i % 100) as f64 / 100.0;
        let gy = (i / 100) as f64 / 50.0;
        let at = unit(20.0 + (gx - 0.5) * 0.2, 30.0 + (gy - 0.5) * 0.2);
        let h: f64 = if i % 2 == 0 { 12.0 } else { -8.0 };
        let spec = stamp_spec(i + 1, DEFAULT_ITEM_LAYER, 0, at, 300.0, h.abs(), Stamp::new(StampKind::Hill, [h, 0.0, 0.0]));
        def.put_item_spec(BodyId::PLANET, spec).unwrap();
        expected_max_delta += h.abs();
    }

    // 1. Far empty ground: prunes at coarse level with tiny visit count and zero items.
    let mut far_visits = 0;
    let far = def
        .cap_bound_with_visits(BodyId::PLANET, DEFAULT_ITEM_LAYER, Cap { centre: unit(-40.0, 100.0), angle: 0.05 }, Some(&mut far_visits))
        .unwrap();
    assert!(far.is_empty(), "empty ground far from cluster must report empty bound");
    assert!(far_visits <= 32, "expected O(log N) pruning on empty ground, visited {far_visits} nodes");

    // 2. Wide coarse cap covering the entire cluster: merges coarse summary nodes without scanning 5,000 items.
    let mut wide_visits = 0;
    let wide = def
        .cap_bound_with_visits(BodyId::PLANET, DEFAULT_ITEM_LAYER, Cap { centre: unit(20.0, 30.0), angle: 0.15 }, Some(&mut wide_visits))
        .unwrap();
    assert_eq!(wide.item_count, 5_000);
    assert!((wide.max_delta_sum_m - expected_max_delta).abs() < 1e-6);
    assert!(wide_visits <= 64, "wide cap over 5,000-item cluster should merge coarse nodes, visited {wide_visits}");

    // 3. Fine cap inside the cluster: bounded quadtree walk to leaf cell(s), never scanning individual items.
    let mut fine_visits = 0;
    let fine = def
        .cap_bound_with_visits(BodyId::PLANET, DEFAULT_ITEM_LAYER, Cap { centre: unit(20.0, 30.0), angle: 0.0005 }, Some(&mut fine_visits))
        .unwrap();
    assert!(fine.item_count > 0 && fine.item_count <= 5_000);
    assert!(fine_visits <= 64, "fine cap should only walk touching cells, visited {fine_visits}");

    // 4. Whole-sphere cap equals layer_bound in O(6) visits.
    let mut full_visits = 0;
    let full = def
        .cap_bound_with_visits(
            BodyId::PLANET,
            DEFAULT_ITEM_LAYER,
            Cap { centre: unit(0.0, 0.0), angle: core::f64::consts::PI },
            Some(&mut full_visits),
        )
        .unwrap();
    assert_eq!(full_visits, 6);
    assert_eq!(bound_bits(full), bound_bits(def.layer_bound(BodyId::PLANET, DEFAULT_ITEM_LAYER).unwrap()));
}

// spec: WDEF-020, TEST-193
#[test]
fn invalid_inputs_are_refused_and_zero_centre_falls_back_conservatively() {
    let mut def = WorldDefinition::new(1);
    let tile = TileId::new(Face(0), 0, 0, 0).unwrap();
    assert!(def.layer_bound(BodyId::PLANET, DEFAULT_ITEM_LAYER).is_err());
    assert!(def.summary_bound(BodyId::PLANET, DEFAULT_ITEM_LAYER, tile).is_err());
    assert!(def.cap_bound(BodyId::PLANET, DEFAULT_ITEM_LAYER, Cap { centre: unit(0.0, 0.0), angle: 0.1 }).is_err());
    assert!(def.tile_bound(BodyId::PLANET, DEFAULT_ITEM_LAYER, tile, 0.0).is_err());

    def.set_body_radius(BodyId::PLANET, R);
    def.put_item_spec(
        BodyId::PLANET,
        stamp_spec(1, DEFAULT_ITEM_LAYER, 0, unit(10.0, 20.0), 1_000.0, 50.0, Stamp::new(StampKind::Hill, [50.0, 0.0, 0.0])),
    )
    .unwrap();
    for bad_angle in [-0.1, core::f64::consts::PI + 0.01, f64::NAN, f64::INFINITY] {
        assert!(def.cap_bound(BodyId::PLANET, DEFAULT_ITEM_LAYER, Cap { centre: unit(0.0, 0.0), angle: bad_angle }).is_err());
    }
    for bad_halo in [-0.01, 1.01, f64::NAN] {
        assert!(def.tile_bound(BodyId::PLANET, DEFAULT_ITEM_LAYER, tile, bad_halo).is_err());
    }
    // Zero centre falls back to the conservative layer bound (matching ReachIndex::candidates).
    let mut visits = 0;
    let fallback = def
        .cap_bound_with_visits(BodyId::PLANET, DEFAULT_ITEM_LAYER, Cap { centre: Vec3::new(0.0, 0.0, 0.0), angle: 0.01 }, Some(&mut visits))
        .unwrap();
    assert_eq!(visits, 6);
    assert_eq!(fallback.item_count, 1);
    assert_eq!(fallback.additive_hi_m, 50.0);
}
