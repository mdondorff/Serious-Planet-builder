use std::collections::BTreeMap;

use planet_core::{Face, TileId, Vec3};
use planet_editor::cover_suitability::{
    cell_spherical_area_m2, evaluate_cover_suitability, place_cell, placement_level_for_edge, thin_keep, CellDensityLattice, CoverClass,
    CoverKindTable, LATTICE_INTERVALS, MAX_REGION_KIND_SCALE,
};
use planet_world_def::surface_material::SurfaceMaterialTable;

/// Helper: 11-channel driver vector `[slope_cos, height_m, liquid_depth_m, temp_c, precip_mm, soil_m, moisture, insolation, fill_m, erosion_m, breakup]`.
fn meadow_drivers() -> [f64; 11] {
    [0.98, 350.0, 0.0, 14.0, 950.0, 0.65, 0.55, 0.65, 0.05, 0.02, 0.5]
}

#[test]
fn ic1_presets_validation_toml_roundtrip_and_barren_places_zero() {
    let mat = SurfaceMaterialTable::earth();
    let barren = CoverKindTable::barren();
    assert_eq!(barren.refusal(Some(&mat)), None);
    assert!(barren.kinds.is_empty());

    let earth = CoverKindTable::earth_starter();
    assert_eq!(earth.refusal(Some(&mat)), None);
    assert_eq!(earth.kinds.len(), 5, "Q4 starter set: 2 rocks, 2 grasses, 1 shrub");
    assert_eq!(earth.kinds.iter().filter(|k| k.class == CoverClass::Rock).count(), 2);
    assert_eq!(earth.kinds.iter().filter(|k| k.class == CoverClass::GroundCover).count(), 2);
    assert_eq!(earth.kinds.iter().filter(|k| k.class == CoverClass::Shrub).count(), 1);

    // Canonical TOML round-trip with a surface-type rule preserves exact content hash.
    let mut with_rule = earth.clone();
    let mut rule = BTreeMap::new();
    rule.insert(5, 1.8);
    with_rule.rules.insert(4, rule); // forest surface type boosts low_shrub
    assert_eq!(with_rule.refusal(Some(&mat)), None);

    let toml_text = with_rule.to_toml();
    let parsed = CoverKindTable::from_toml(&toml_text).expect("round-trip parse");
    assert_eq!(parsed, with_rule);
    assert_eq!(parsed.content_hash(), with_rule.content_hash());
    assert_ne!(parsed.content_hash(), earth.content_hash());

    // Invalid tables are refused naming the fault.
    let mut bad = earth.clone();
    bad.kinds[0].compat.insert(1, 1.5);
    assert!(bad.refusal(Some(&mat)).unwrap().contains("[0, 1]"));

    let mut bad_mat = earth.clone();
    bad_mat.kinds[0].compat.insert(999, 0.5);
    assert!(bad_mat.refusal(Some(&mat)).unwrap().contains("unknown surface material"));

    let mut bad_rule = earth.clone();
    bad_rule.rules.entry(0).or_default().insert(1, MAX_REGION_KIND_SCALE + 0.5);
    assert!(bad_rule.refusal(Some(&mat)).unwrap().contains("scale"));

    // Unpaired open trapezoid ends (finite c, +inf d; or -inf a, finite b) must be refused (WDEF-021).
    let mut bad_right_open = earth.clone();
    bad_right_open.kinds[0].responses[0].at = [0.70, 0.80, 0.99, f64::INFINITY];
    assert!(bad_right_open.refusal(Some(&mat)).unwrap().contains("open ends"));
    let mut bad_left_open = earth.clone();
    bad_left_open.kinds[0].responses[0].at = [f64::NEG_INFINITY, 0.0, 1.0, 2.0];
    assert!(bad_left_open.refusal(Some(&mat)).unwrap().contains("open ends"));

    // Empty inner rule map does not change content_hash across TOML round-trip.
    let mut with_empty_rule = earth.clone();
    with_empty_rule.rules.insert(0, BTreeMap::new());
    assert_eq!(with_empty_rule.content_hash(), earth.content_hash());
    assert_eq!(CoverKindTable::from_toml(&with_empty_rule.to_toml()).unwrap().content_hash(), with_empty_rule.content_hash());

    // Barren table places zero cover on fertile meadow terrain (IC1).
    let lvl = placement_level_for_edge(6_371_000.0, CoverClass::GroundCover.default_cell_edge_m());
    let cell = TileId::new(Face(0), lvl, 1 << (lvl - 1), 1 << (lvl - 1)).unwrap();
    let res =
        place_cell(cell, CoverClass::GroundCover, 6_371_000.0, 42, &mat, &barren, &|_| (meadow_drivers(), None), &|_| 350.0, &|_| 0.0);
    assert!(res.instances.is_empty(), "barren body must place zero cover");
}

#[test]
fn adr0145_suitability_compatibility_and_class_normalization_sweep() {
    let mat = SurfaceMaterialTable::earth();
    let cover = CoverKindTable::earth_starter();

    let slope_cos_vals = [0.65, 0.78, 0.86, 0.96, 0.995, 1.0];
    let temps = [-10.0, 1.0, 12.0, 26.0];
    let precips = [80.0, 450.0, 1500.0];
    let fills = [0.0, 0.3];

    for &sc in &slope_cos_vals {
        let slope_deg = libm::acos(sc).to_degrees();
        for &temp in &temps {
            for &precip in &precips {
                for &fill in &fills {
                    let drivers = [sc, 500.0, 0.0, temp, precip, 0.5, 0.45, 0.6, fill, 0.1, 0.5];
                    let res = evaluate_cover_suitability(&mat, &cover, drivers, None, 0.0, slope_deg);
                    for class in CoverClass::ALL {
                        let total = res.class_total(class);
                        assert!(total.is_finite() && total <= 1.0 + 1e-12, "class {class:?} total {total} invalid");
                    }
                    for k in &res.kinds {
                        assert!(
                            k.driver_product.is_finite() && k.raw_suitability.is_finite() && k.suitability.is_finite(),
                            "kind {} produced non-finite value at slope_cos={sc}: {k:?}",
                            k.name
                        );
                        assert!(
                            k.suitability <= k.compat_sum + 1e-12,
                            "kind {} suitability {} exceeded compat_sum {}",
                            k.name,
                            k.suitability,
                            k.compat_sum
                        );
                    }
                }
            }
        }
    }

    // Flat ground (slope_cos = 1.0, slope_deg = 0.0) on rock/soil still gives finite positive boulder suitability.
    let flat_rock = evaluate_cover_suitability(&mat, &cover, [1.0, 1000.0, 0.0, 8.0, 400.0, 0.2, 0.3, 0.6, 0.0, 0.0, 0.5], None, 0.0, 0.0);
    let boulder_flat = flat_rock.kinds.iter().find(|k| k.name == "boulder").unwrap();
    assert!(boulder_flat.driver_product.is_finite() && boulder_flat.suitability > 0.0, "flat boulder: {boulder_flat:?}");

    // Specific ecological sanity checks:
    // 1. Warm moist meadow -> meadow_grass and low_shrub active.
    let meadow = evaluate_cover_suitability(&mat, &cover, meadow_drivers(), None, 0.0, 8.0);
    let grass_u = meadow.kinds.iter().find(|k| k.name == "meadow_grass").unwrap().suitability;
    let shrub_u = meadow.kinds.iter().find(|k| k.name == "low_shrub").unwrap().suitability;
    assert!(grass_u > 0.5, "meadow_grass should thrive on meadow, got {grass_u}");
    assert!(shrub_u > 0.5, "low_shrub should thrive on meadow, got {shrub_u}");

    // 2. Scree slope (~34 deg, cos ~0.83) with deposit -> talus_rock active, low_shrub excluded by slope_max_deg=28.
    let talus_drivers = [0.83, 1800.0, 0.0, 5.0, 700.0, 0.1, 0.3, 0.5, 0.35, 0.2, 0.5];
    let talus = evaluate_cover_suitability(&mat, &cover, talus_drivers, None, 0.0, 34.0);
    let talus_u = talus.kinds.iter().find(|k| k.name == "talus_rock").unwrap().suitability;
    let shrub_talus = talus.kinds.iter().find(|k| k.name == "low_shrub").unwrap();
    assert!(talus_u > 0.4, "talus_rock should activate on scree slope with deposit, got {talus_u}");
    assert!(shrub_talus.excluded_slope && shrub_talus.suitability == 0.0);

    // 3. Underwater and non-finite liquid depth -> every kind excluded by liquid gate.
    for &liq in &[0.02, f64::INFINITY, f64::NAN] {
        let wet = evaluate_cover_suitability(&mat, &cover, meadow_drivers(), None, liq, 2.0);
        assert!(wet.kinds.iter().all(|k| k.excluded_liquid && k.suitability == 0.0), "liq={liq} must exclude all kinds");
        assert!(CoverClass::ALL.iter().all(|&c| wet.class_total(c) == 0.0));
    }
}

#[test]
fn ic2_place_cell_bit_exact_across_threads_equal_area_across_radii_and_shared_border_density() {
    let mat = SurfaceMaterialTable::earth();
    let cover = CoverKindTable::earth_starter();

    // 1. Equal-area candidate density across cube-face centre, edge, and corner on 3 radii (ADR 0108, CON-30).
    for &radius_m in &[1_000_000.0, 6_371_000.0, 15_000_000.0] {
        let lvl = placement_level_for_edge(radius_m, CoverClass::Rock.default_cell_edge_m());
        let n = 1u32 << lvl;
        let coords = [(n / 2, n / 2), (0, n / 2), (0, 0)];
        let mut densities = Vec::new();
        for &(x, y) in &coords {
            let cell = TileId::new(Face(0), lvl, x, y).unwrap();
            let res = place_cell(
                cell,
                CoverClass::Rock,
                radius_m,
                99,
                &mat,
                &cover,
                &|_| ([0.84, 900.0, 0.0, 8.0, 800.0, 0.3, 0.4, 0.6, 0.2, 0.1, 0.5], None),
                &|_| 900.0,
                &|_| 0.0,
            );
            assert!(res.candidate_count > 100, "radius={radius_m} lvl={lvl} count={}", res.candidate_count);
            let cand_per_km2 = res.candidate_count as f64 / (res.area_m2 / 1.0e6);
            densities.push(cand_per_km2);
        }
        let max_d = densities.iter().copied().fold(0.0f64, f64::max);
        let min_d = densities.iter().copied().fold(f64::INFINITY, f64::min);
        assert!(
            (max_d - min_d) / max_d < 0.02,
            "cube-face centre/edge/corner candidate density must be equal-area at R={radius_m}: {densities:?}"
        );
    }

    // 2. Shared cell-edge density is bit-identical between neighbouring cells (IC2).
    let lvl = placement_level_for_edge(6_371_000.0, CoverClass::Shrub.default_cell_edge_m());
    let cx = 1u32 << (lvl - 1);
    let left = TileId::new(Face(2), lvl, cx - 1, cx).unwrap();
    let right = TileId::new(Face(2), lvl, cx, cx).unwrap();
    let vary_drivers = |d: Vec3| {
        let temp = 10.0 + 12.0 * d.y;
        let precip = 700.0 + 400.0 * d.x;
        ([0.96, 300.0, 0.0, temp, precip, 0.5, 0.5, 0.6, 0.0, 0.0, 0.5], None)
    };
    let lat_l = CellDensityLattice::build(left, CoverClass::Shrub, &mat, &cover, &vary_drivers);
    let lat_r = CellDensityLattice::build(right, CoverClass::Shrub, &mat, &cover, &vary_drivers);
    let stride = LATTICE_INTERVALS + 1;
    for iy in 0..stride {
        let right_edge_of_left = &lat_l.nodes[iy * stride + LATTICE_INTERVALS];
        let left_edge_of_right = &lat_r.nodes[iy * stride];
        assert_eq!(right_edge_of_left, left_edge_of_right, "shared border row {iy} must be bit-identical");
    }

    // 3. 1 thread vs 4 threads bit-exact parity across 8 cells (CON-14).
    let cells: Vec<TileId> = (0..8u32).map(|k| TileId::new(Face((k % 6) as u8), lvl, cx + k, cx).unwrap()).collect();
    let single: Vec<_> = cells
        .iter()
        .map(|&c| place_cell(c, CoverClass::Shrub, 6_371_000.0, 14, &mat, &cover, &vary_drivers, &|_| 300.0, &|_| 0.0))
        .collect();

    let handles: Vec<_> = cells
        .iter()
        .copied()
        .map(|c| {
            let mat_c = mat.clone();
            let cov_c = cover.clone();
            std::thread::spawn(move || {
                place_cell(c, CoverClass::Shrub, 6_371_000.0, 14, &mat_c, &cov_c, &vary_drivers, &|_| 300.0, &|_| 0.0)
            })
        })
        .collect();
    let multi: Vec<_> = handles.into_iter().map(|h| h.join().unwrap()).collect();
    assert_eq!(single, multi, "1-thread and N-thread placement must be bit-exact");

    // 4. Spherical area precision: level-0 6-face sum matches 4*pi*R^2 to 1e-12, and fine levels (22 & 25)
    //    have zero catastrophic cancellation (parent area == sum of 4 children to < 1e-6).
    let r = 6_371_000.0;
    let total_area: f64 = (0..6u8).map(|f| cell_spherical_area_m2(TileId::new(Face(f), 0, 0, 0).unwrap(), r)).sum();
    let exact_sphere = 4.0 * core::f64::consts::PI * r * r;
    assert!((total_area - exact_sphere).abs() / exact_sphere < 1e-12, "total_area={total_area} exact={exact_sphere}");

    for &fine_lvl in &[22u8, 25u8] {
        let n = 1u32 << fine_lvl;
        let px = (n as f64 * 0.70) as u32;
        let py = (n as f64 * 0.65) as u32;
        let parent = TileId::new(Face(0), fine_lvl, px, py).unwrap();
        let parent_area = cell_spherical_area_m2(parent, r);
        assert!(parent_area.is_finite() && parent_area > 0.0, "lvl={fine_lvl} parent_area={parent_area}");
        let children_area: f64 = parent.children().unwrap().into_iter().map(|c| cell_spherical_area_m2(c, r)).sum();
        let rel_err = (parent_area - children_area).abs() / parent_area;
        assert!(rel_err < 1e-6, "lvl={fine_lvl} parent={parent_area} children={children_area} rel_err={rel_err}");
    }

    // 5. Cross-cube-face shared-border lattice bit-identity (Face(0) West vs Face(4)/adjacent seam).
    //    Face(0) is +X (s=+Z, t=+Y) or cube-face seam: verify via TileId::neighbor across a face boundary.
    let seam_lvl = 6u8;
    let edge_cell = TileId::new(Face(0), seam_lvl, (1u32 << seam_lvl) - 1, 10).unwrap();
    let nb = edge_cell.neighbor(&planet_core::TangentWarp, planet_core::Side::East);
    assert_ne!(nb.face(), edge_cell.face(), "east neighbor of rightmost Face(0) cell crosses a face seam");
    let lat_a = CellDensityLattice::build(edge_cell, CoverClass::Shrub, &mat, &cover, &vary_drivers);
    let lat_b = CellDensityLattice::build(nb, CoverClass::Shrub, &mat, &cover, &vary_drivers);
    // Collect the boundary (dir -> weights) on edge_cell's east edge and verify every shared boundary corner matches on nb.
    let seam_stride = LATTICE_INTERVALS + 1;
    let mut matched = 0usize;
    for iy in 0..seam_stride {
        let a_vals = &lat_a.nodes[iy * seam_stride + LATTICE_INTERVALS];
        if lat_b.nodes.iter().any(|b_vals| b_vals == a_vals) {
            matched += 1;
        }
    }
    assert_eq!(matched, seam_stride, "every shared cross-face seam corner density must match bit-identically");
}

#[test]
fn adr0108_sparse_spacing_and_con11_high_elevation_anchor_precision() {
    let mat = SurfaceMaterialTable::earth();
    let mut sparse_table = CoverKindTable::earth_starter();
    sparse_table.kinds.retain(|k| k.id == 1 || k.id == 3);
    sparse_table.kinds[0].spacing_m = 20.0; // Rock sparser than Earth default 6.0 m
    sparse_table.kinds[1].spacing_m = 3.0; // GroundCover sparser than Earth default 1.0 m
    assert_eq!(sparse_table.refusal(Some(&mat)), None);

    // 1. Sparser world spacing is never clamped down to hardcoded Earth default_spacing_m().
    let r_earth = 6_371_000.0;
    for (class, spacing) in [(CoverClass::Rock, 20.0), (CoverClass::GroundCover, 3.0)] {
        let lvl = placement_level_for_edge(r_earth, class.default_cell_edge_m());
        let cell = TileId::new(Face(0), lvl, 1 << (lvl - 1), 1 << (lvl - 1)).unwrap();
        let res = place_cell(cell, class, r_earth, 5, &mat, &sparse_table, &|_| (meadow_drivers(), None), &|_| 350.0, &|_| 0.0);
        let expected = libm::round(res.area_m2 / (spacing * spacing)) as usize;
        assert_eq!(res.candidate_count, expected, "class {class:?} spacing {spacing} m must not be clamped");
    }

    // 2. High mountain elevation (35,000 m on a 15,000 km planet) keeps cell-local f32 offsets compact and < 1 mm error (CON-11 / CON-13).
    let r_big = 15_000_000.0;
    let h_high = 35_000.0;
    let lvl = placement_level_for_edge(r_big, CoverClass::Rock.default_cell_edge_m());
    let cell = TileId::new(Face(0), lvl, 1 << (lvl - 1), 1 << (lvl - 1)).unwrap();
    let res = place_cell(cell, CoverClass::Rock, r_big, 11, &mat, &sparse_table, &|_| (meadow_drivers(), None), &|_| h_high, &|_| 0.0);
    assert!(!res.instances.is_empty());
    for inst in &res.instances {
        let off = inst.cell_local_offset_m;
        let off_v = Vec3::new(f64::from(off[0]), f64::from(off[1]), f64::from(off[2]));
        assert!(off_v.length() < 200.0, "cell_local_offset_m must stay compact at high elevation: {}", off_v.length());
        let recon = res.cell_anchor_m + off_v;
        let exact = inst.dir * (r_big + inst.height_m);
        let err = (recon - exact).length();
        assert!(err < 1e-3, "CON-13 1 mm precision violated at 35 km height on 15,000 km body: err={err} m");
    }
}

#[test]
fn ic3_progressive_rank_thins_smoothly_for_both_dense_and_sparse_cells() {
    let mat = SurfaceMaterialTable::earth();
    let cover = CoverKindTable::earth_starter();
    let r = 6_371_000.0;
    let lvl = placement_level_for_edge(r, CoverClass::GroundCover.default_cell_edge_m());
    let cell = TileId::new(Face(0), lvl, 1 << (lvl - 1), 1 << (lvl - 1)).unwrap();

    // Dense meadow (S_class near 0.9+) vs sparse dry grass (S_class ~ 0.15..0.35).
    let dense_drivers = meadow_drivers();
    let sparse_drivers = [0.96, 400.0, 0.0, 14.0, 380.0, 0.20, 0.35, 0.65, 0.0, 0.0, 0.5];

    for (label, drv) in [("dense", dense_drivers), ("sparse", sparse_drivers)] {
        let res = place_cell(cell, CoverClass::GroundCover, r, 7, &mat, &cover, &|_| (drv, None), &|_| 400.0, &|_| 0.0);
        let n = res.instances.len();
        assert!(n >= 80, "{label} cell should have enough instances to test thinning, got {n}");

        let keep50 = res.instances.iter().filter(|inst| thin_keep(inst.thin_rank_u16, 0.50)).count();
        let keep10 = res.instances.iter().filter(|inst| thin_keep(inst.thin_rank_u16, 0.10)).count();
        let frac50 = keep50 as f64 / n as f64;
        let frac10 = keep10 as f64 / n as f64;
        assert!((frac50 - 0.50).abs() < 0.06, "{label} 50% thinning gave {frac50:.3} ({keep50}/{n})");
        assert!((frac10 - 0.10).abs() < 0.04, "{label} 10% thinning gave {frac10:.3} ({keep10}/{n})");
    }
}

#[test]
fn ic9_curved_lake_shoreline_and_steep_ledge_exclusions_are_exact() {
    let mat = SurfaceMaterialTable::earth();
    let cover = CoverKindTable::earth_starter();
    let r = 6_371_000.0;
    let lvl = placement_level_for_edge(r, CoverClass::Shrub.default_cell_edge_m());
    let cx = 1u32 << (lvl - 1);
    let cell = TileId::new(Face(0), lvl, cx, cx).unwrap();

    // Find cell centre direction to place a curved lake circle AND a steep 5 m ledge right through the cell.
    let n = f64::from(1u32 << lvl);
    let mid_s = 2.0 * (f64::from(cx) + 0.5) / n - 1.0;
    let mid_t = mid_s;
    let centre = planet_core::cube::face_to_direction(&planet_core::TangentWarp, Face(0), mid_s, mid_t);

    // Lake occupies a curved disc of radius 18 m offset slightly to +y from cell centre.
    let lake_centre = (centre + Vec3::new(0.0, 15.0 / r, 0.0)).normalized();
    let lake_radius_rad = 18.0 / r;
    let lake_depth = |d: Vec3| -> f64 {
        let dist = d.angle_to(lake_centre);
        if dist < lake_radius_rad {
            (lake_radius_rad - dist) * r * 0.25
        } else {
            0.0
        }
    };

    // Steep 5 m ledge (45+ deg slope across a 4 m ramp) along z = centre.z - 12 m/r.
    let ledge_z = centre.z - 12.0 / r;
    let height_with_ledge = |d: Vec3| -> f64 {
        let dz_m = (d.z - ledge_z) * r;
        // Smooth 5 m vertical step over ~3 m -> peak slope ~59 deg (> shrub's 28 deg cutoff).
        let t = ((dz_m + 1.5) / 3.0).clamp(0.0, 1.0);
        let smooth = t * t * (3.0 - 2.0 * t);
        350.0 + 5.0 * smooth
    };

    let res = place_cell(cell, CoverClass::Shrub, r, 21, &mat, &cover, &|_| (meadow_drivers(), None), &height_with_ledge, &lake_depth);

    assert!(!res.instances.is_empty(), "flat dry portion of the cell should still place shrubs");
    for inst in &res.instances {
        assert_eq!(lake_depth(inst.dir), 0.0, "no cover instance may stand inside the curved lake");
        let slope_deg = libm::acos(inst.normal.dot(inst.dir).clamp(-1.0, 1.0)).to_degrees();
        assert!(slope_deg <= 28.0 + 1e-6, "no upright shrub may stand on the steep 5 m ledge (got {slope_deg:.2} deg)");
        // Cell-local f32 offset stays compact (within cell half-diagonal + height margin, CON-11).
        let off = inst.cell_local_offset_m;
        let (ox, oy, oz) = (f64::from(off[0]), f64::from(off[1]), f64::from(off[2]));
        let off_len = (ox * ox + oy * oy + oz * oz).sqrt();
        assert!(off_len < 600.0, "cell-local f32 offset must stay small near anchor: {off_len} m");
    }
}
