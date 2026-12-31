//! Tier A tests for REND-094 (per-tile one-material flag), TEST-238 (CPU interval bounds + CPU fuzz 0 violations),
//! and WDEF-021 / TEST-239 (Earth preset v5 shallow-water overlap, sand k=150, forest rule id 10).

use planet_core::cube::TangentWarp;
use planet_core::TileId;
use planet_frame::one_material::{one_material_bits, trap_range, weight_bounds, Iv, TileDriverRanges};
use planet_frame::surface_material::{
    ramp_width_refusal, NODE_ONE_MATERIAL_BIT, NODE_ONE_MATERIAL_MASK, NODE_ONE_MATERIAL_SHIFT, ONE_MATERIAL_EPS,
};
use planet_generators::compact::{compact_tile_field, oct_decode, unpack_normal, CompactTile};
use planet_generators::drivers::{decode_depth, decode_soil, decode_unit, unpack_channel_word, unpack_driver_word, DriverParams};
use planet_generators::height::Reference;
use planet_generators::surface_material::material_weights;
use planet_world_def::surface_material::SurfaceMaterialTable;

const R: f64 = 6_371_000.0;

// spec: REND-094, TEST-238
#[test]
fn a_trapezoids_range_over_an_interval_is_exact_at_its_ends_and_plateau() {
    let at = [0.0, 1.0, 2.0, 3.0];
    let r = trap_range(at, Iv(0.5, 2.5));
    assert_eq!((r.0, r.1), (0.5, 1.0));
    let r = trap_range(at, Iv(2.2, 2.8));
    assert!((r.0 - 0.2).abs() < 1e-12 && (r.1 - 0.8).abs() < 1e-12);
    let r = trap_range(at, Iv(4.0, 5.0));
    assert_eq!((r.0, r.1), (0.0, 0.0));
    let r = trap_range([f64::NEG_INFINITY, f64::NEG_INFINITY, 0.0, 1.0], Iv(-10.0, 0.25));
    assert!((r.0 - 0.75).abs() < 1e-12 && (r.1 - 1.0).abs() < 1e-12);
}

// spec: REND-094, TEST-238
#[test]
fn the_interval_weights_hold_the_point_weights_across_all_earth_rules() {
    let table = SurfaceMaterialTable::earth();
    let samples: [[f64; 11]; 4] = [
        [0.95, 300.0, 0.0, 8.0, 900.0, 1.0, 0.5, 0.5, 0.0, 0.0, 0.4],
        [0.62, 1200.0, 0.0, -5.0, 1400.0, 0.4, 0.8, 0.6, 0.0, 0.1, 0.85],
        [0.97, -0.4, 0.4, 15.0, 600.0, 1.0, 0.5, 0.5, 0.0, 0.0, 0.2],
        [0.86, 50.0, 0.0, 20.0, 1800.0, 1.5, 0.75, 0.4, 0.0, 0.0, 0.5],
    ];
    let rules: Vec<Option<usize>> = std::iter::once(None).chain(table.rules.keys().copied().map(Some)).collect();
    for v in &samples {
        let point: [Iv; 11] = v.map(|x| Iv(x, x));
        let wide: [Iv; 11] = v.map(|x| Iv(x - 0.01 * x.abs() - 0.01, x + 0.01 * x.abs() + 0.01));
        for &rule in &rules {
            let w = material_weights(&table, v, rule);
            let bp = weight_bounds(&table, &point, rule);
            let bw = weight_bounds(&table, &wide, rule);
            for ((bi, bwi), (_, wi)) in bp.iter().zip(&bw).zip(&w) {
                assert!((bi.0 - wi).abs() < 1e-9 && (bi.1 - wi).abs() < 1e-9, "point mismatch: {bi:?} vs {wi}");
                assert!(bwi.0 <= wi + 1e-12 && *wi <= bwi.1 + 1e-12, "wide bound missed point: {bwi:?} vs {wi}");
            }
        }
    }
}

/// Evaluate exact bilinear normal + parent morph + climate + drivers + channels at `(u, v, morph)` of `t`, matching `compact.rs`.
fn sample_tile_drivers(t: &CompactTile, u: f64, v: f64, morph: f64, water_level_m: f64, sea: Option<f64>, breakup: f64) -> [f64; 11] {
    let map = &TangentWarp;
    let cells = t.cells as usize;
    let n = cells + 1;
    let fx = u.clamp(0.0, 1.0) * cells as f64;
    let fy = v.clamp(0.0, 1.0) * cells as f64;
    let a = (fx.floor() as usize).min(cells - 1);
    let b = (fy.floor() as usize).min(cells - 1);
    let wx = fx - a as f64;
    let wy = fy - b as f64;
    let bilerp3 = |p00: [f32; 3], p10: [f32; 3], p01: [f32; 3], p11: [f32; 3], wx: f64, wy: f64| -> [f64; 3] {
        let mut o = [0.0; 3];
        for c in 0..3 {
            let top = f64::from(p00[c]) * (1.0 - wx) + f64::from(p10[c]) * wx;
            let bot = f64::from(p01[c]) * (1.0 - wx) + f64::from(p11[c]) * wx;
            o[c] = top * (1.0 - wy) + bot * wy;
        }
        let l = libm::sqrt(o[0] * o[0] + o[1] * o[1] + o[2] * o[2]).max(1e-12);
        [o[0] / l, o[1] / l, o[2] / l]
    };
    let k00 = b * n + a;
    let own_n = bilerp3(
        oct_decode(t.normal_components(k00)),
        oct_decode(t.normal_components(k00 + 1)),
        oct_decode(t.normal_components(k00 + n)),
        oct_decode(t.normal_components(k00 + n + 1)),
        wx,
        wy,
    );
    let half = cells / 2;
    let pn = half + 1;
    let pfx = u.clamp(0.0, 1.0) * half as f64;
    let pfy = v.clamp(0.0, 1.0) * half as f64;
    let pa = (pfx.floor() as usize).min(half - 1);
    let pb = (pfy.floor() as usize).min(half - 1);
    let pwx = pfx - pa as f64;
    let pwy = pfy - pb as f64;
    let pk00 = pb * pn + pa;
    let par_n = bilerp3(
        oct_decode(unpack_normal(t.parent_words[pk00])),
        oct_decode(unpack_normal(t.parent_words[pk00 + 1])),
        oct_decode(unpack_normal(t.parent_words[pk00 + pn])),
        oct_decode(unpack_normal(t.parent_words[pk00 + pn + 1])),
        pwx,
        pwy,
    );
    let m = morph.clamp(0.0, 1.0);
    let raw = [0, 1, 2].map(|c| own_n[c] * (1.0 - m) + par_n[c] * m);
    let rl = libm::sqrt(raw[0] * raw[0] + raw[1] * raw[1] + raw[2] * raw[2]).max(1e-12);
    let nrm = [raw[0] / rl, raw[1] / rl, raw[2] / rl];
    // Direction `up` at `(u, v)`
    let d00 = t.id.sample_direction(map, t.cells, a as u32, b as u32);
    let d10 = t.id.sample_direction(map, t.cells, (a + 1) as u32, b as u32);
    let d01 = t.id.sample_direction(map, t.cells, a as u32, (b + 1) as u32);
    let d11 = t.id.sample_direction(map, t.cells, (a + 1) as u32, (b + 1) as u32);
    let up = bilerp3(
        [d00.x as f32, d00.y as f32, d00.z as f32],
        [d10.x as f32, d10.y as f32, d10.z as f32],
        [d01.x as f32, d01.y as f32, d01.z as f32],
        [d11.x as f32, d11.y as f32, d11.z as f32],
        wx,
        wy,
    );
    let slope_cos = nrm[0] * up[0] + nrm[1] * up[1] + nrm[2] * up[2];
    let h00 = f64::from(t.h_origin) + f64::from(t.rel_height(a, b));
    let h10 = f64::from(t.h_origin) + f64::from(t.rel_height(a + 1, b));
    let h01 = f64::from(t.h_origin) + f64::from(t.rel_height(a, b + 1));
    let h11 = f64::from(t.h_origin) + f64::from(t.rel_height(a + 1, b + 1));
    let h = (h00 * (1.0 - wx) + h10 * wx) * (1.0 - wy) + (h01 * (1.0 - wx) + h11 * wx) * wy;
    let cx = u.clamp(0.0, 1.0) * 8.0;
    let cy = v.clamp(0.0, 1.0) * 8.0;
    let ca = (cx.floor() as usize).min(7);
    let cb = (cy.floor() as usize).min(7);
    let cwx = cx - ca as f64;
    let cwy = cy - cb as f64;
    let climate = t.climate();
    let (t00, p00) = climate.texel(ca, cb);
    let (t10, p10) = climate.texel(ca + 1, cb);
    let (t01, p01) = climate.texel(ca, cb + 1);
    let (t11, p11) = climate.texel(ca + 1, cb + 1);
    let t0 =
        (f64::from(t00) * (1.0 - cwx) + f64::from(t10) * cwx) * (1.0 - cwy) + (f64::from(t01) * (1.0 - cwx) + f64::from(t11) * cwx) * cwy;
    let prec =
        (f64::from(p00) * (1.0 - cwx) + f64::from(p10) * cwx) * (1.0 - cwy) + (f64::from(p01) * (1.0 - cwx) + f64::from(p11) * cwx) * cwy;
    let temp = t0 - planet_generators::global::lapse_c(h);
    let params = DriverParams::default();
    let bilerp_d = |f: &dyn Fn(usize) -> f64| {
        let i00 = cb * 9 + ca;
        (f(i00) * (1.0 - cwx) + f(i00 + 1) * cwx) * (1.0 - cwy) + (f(i00 + 9) * (1.0 - cwx) + f(i00 + 10) * cwx) * cwy
    };
    let soil = bilerp_d(&|i| decode_soil(unpack_driver_word(t.driver_words[i]).0[0], &params));
    let moist = bilerp_d(&|i| decode_unit(unpack_driver_word(t.driver_words[i]).0[1]));
    let insol = bilerp_d(&|i| decode_unit(unpack_driver_word(t.driver_words[i]).0[2]));
    let fill = bilerp_d(&|i| decode_depth(unpack_channel_word(t.channel_words[i])[0]));
    let erosion = bilerp_d(&|i| decode_depth(unpack_channel_word(t.channel_words[i])[1]));
    let sea_d = sea.map_or(0.0, |w| (w - h).max(0.0));
    let liquid = sea_d.max(fill);
    [slope_cos, h - water_level_m, liquid, temp, prec, soil, moist, insol, fill, erosion, breakup]
}

// spec: REND-094, TEST-238
#[test]
fn the_spherical_cone_slope_bound_encloses_sharp_ridge_and_parent_morphs() {
    // A synthetic sharp ridge where left texels tilt -35 deg and right texels tilt +35 deg:
    // every vertex normal has slope_cos = cos(35 deg) = 0.819, but the bilinear midpoint normal points straight up (slope_cos = 1.0).
    let field = Reference(1);
    let tile_id = TileId::new(planet_core::Face(0), 14, 100, 100).expect("valid tile id");
    let mut ct = compact_tile_field(&field, &TangentWarp, tile_id, 16, R);
    let up = tile_id.center_direction(&TangentWarp);
    let east = planet_core::Vec3::new(0.0, 0.0, 1.0).cross(up).normalized();
    let angle = 35f64.to_radians();
    let n_left = (up * libm::cos(angle) - east * libm::sin(angle)).normalized();
    let n_right = (up * libm::cos(angle) + east * libm::sin(angle)).normalized();
    let pack_n = |v: planet_core::Vec3| planet_generators::compact::pack_normal(planet_generators::compact::oct_encode(v));
    let n_side = (ct.cells + 1) as usize;
    for j in 0..n_side {
        for i in 0..n_side {
            let p = if i < n_side / 2 { pack_n(n_left) } else { pack_n(n_right) };
            ct.texels[j * n_side + i][1] = p;
        }
    }
    let pn = (ct.cells / 2 + 1) as usize;
    for j in 0..pn {
        for i in 0..pn {
            ct.parent_words[j * pn + i] = if i < pn / 2 { pack_n(n_left) } else { pack_n(n_right) };
        }
    }
    let ranges = TileDriverRanges::from_compact_tile(&ct);
    assert!(ranges.slope_cos.1 >= 0.999_999, "cone bound must enclose midpoint slope_cos = 1.0 on a sharp ridge: {:?}", ranges.slope_cos);
    assert!(ranges.slope_cos.0 <= libm::cos(angle), "cone bound lower end must enclose vertex slope_cos: {:?}", ranges.slope_cos);
    // Lake and previewed tiles are never flagged even if one material holds 100%.
    let table = SurfaceMaterialTable::earth();
    assert_eq!(one_material_bits(&table, &ranges, None, 0.0, None, true, false, None), 0, "lake node stays unflagged");
    assert_eq!(one_material_bits(&table, &ranges, None, 0.0, None, false, true, None), 0, "previewed node stays unflagged");
}

// spec: REND-094, TEST-238
#[test]
fn cpu_fuzz_no_point_of_a_flagged_tile_weighs_a_second_material_at_or_above_0p005() {
    let table = SurfaceMaterialTable::earth();
    let rules: Vec<Option<usize>> = std::iter::once(None).chain(table.rules.keys().copied().map(Some)).collect();
    let mut seed = 0x5677_e12f_u64;
    let mut next = || -> f64 {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 11) as f64 / (1u64 << 53) as f64
    };
    let mut tiles = Vec::new();
    for field_seed in [1u64, 14u64] {
        let field = Reference(field_seed);
        for level in [6u8, 10, 14, 17] {
            let max_xy = (1u32 << level) - 1;
            for face in 0u8..6 {
                for _ in 0..4 {
                    let x = ((next() * f64::from(max_xy)) as u32).min(max_xy);
                    let y = ((next() * f64::from(max_xy)) as u32).min(max_xy);
                    let id = TileId::new(planet_core::Face(face), level, x, y).expect("valid tile id");
                    tiles.push(compact_tile_field(&field, &TangentWarp, id, 16, R));
                }
            }
        }
    }
    let mut checked = 0usize;
    let mut flagged = 0usize;
    let mut sampled_points = 0usize;
    let mut violations = 0usize;
    for ct in &tiles {
        let ranges = TileDriverRanges::from_compact_tile(ct);
        for &sea in &[None, Some(0.0)] {
            for &rule in &rules {
                checked += 1;
                let bits = one_material_bits(&table, &ranges, None, 0.0, sea, false, false, rule);
                if bits & NODE_ONE_MATERIAL_BIT == 0 {
                    continue;
                }
                flagged += 1;
                let slot = ((bits >> NODE_ONE_MATERIAL_SHIFT) & NODE_ONE_MATERIAL_MASK) as usize;
                let expected_id = table.materials[slot].0;
                // Sample a dense grid of (u, v, morph, breakup) including corners, cell midpoints, and random points
                for m_idx in 0..3 {
                    let morph = f64::from(m_idx) * 0.5;
                    for br_idx in 0..3 {
                        let br = f64::from(br_idx) * 0.5;
                        for j in 0..=4 {
                            for i in 0..=4 {
                                let (u, v) = (f64::from(i) / 4.0, f64::from(j) / 4.0);
                                let drv = sample_tile_drivers(ct, u, v, morph, 0.0, sea, br);
                                let w = material_weights(&table, &drv, rule);
                                sampled_points += 1;
                                for &(id, wt) in &w {
                                    if id != expected_id && wt >= ONE_MATERIAL_EPS {
                                        violations += 1;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    println!(
        "TEST-238 CPU fuzz: {flagged}/{checked} tile-rule-sea cases flagged, {sampled_points} points sampled, {violations} violations"
    );
    assert!(flagged > 0, "expected some tiles to be flagged one-material (checked {checked})");
    assert_eq!(violations, 0, "flagged tiles must have 0 points with a second material >= {ONE_MATERIAL_EPS}");
}

// spec: WDEF-021, TEST-239
#[test]
fn earth_v5_shallow_water_overlap_has_zero_soil_fallback_and_sand_grass_sum_to_one() {
    let table = SurfaceMaterialTable::earth();
    assert_eq!(ramp_width_refusal(&table), None, "Earth preset v5 must satisfy REND-080's 1/64 ramp width bound");
    // 1. Shallow-water overlap across 0.0..1.0 m liquid depth at sea level (h = -d, gentle shore slope_cos = 0.96):
    // zero soil fallback (id 3) anywhere in [0.0, 1.0] for every break-up in [0, 1].
    for di in 0..=100 {
        let d = f64::from(di) / 100.0;
        for bi in 0..=10 {
            let br = f64::from(bi) / 10.0;
            let v = [0.96, -d, d, 15.0, 600.0, 1.0, 0.5, 0.5, 0.0, 0.0, br];
            let w = material_weights(&table, &v, None);
            let soil = w.iter().find(|(id, _)| *id == 3).map_or(0.0, |(_, x)| *x);
            let shore = w.iter().find(|(id, _)| *id == 6).map_or(0.0, |(_, x)| *x);
            let seabed = w.iter().find(|(id, _)| *id == 7).map_or(0.0, |(_, x)| *x);
            assert!(soil <= 1e-12, "shallow water d={d} br={br} leaked soil={soil} (shore={shore}, seabed={seabed})");
            assert!(shore + seabed >= 0.5, "shallow water d={d} br={br} shore={shore} seabed={seabed}");
        }
    }
    // 2. Sand (k=150) + grass (k=150) flat-ground dry transition over 250..900 mm: exact sum to 1, zero soil fallback at all breakup values.
    for pi in 0..=65 {
        let p = 250.0 + f64::from(pi) * 10.0;
        for bi in 0..=10 {
            let br = f64::from(bi) / 10.0;
            let v = [0.98, 200.0, 0.0, 15.0, p, 1.0, 0.5, 0.5, 0.0, 0.0, br];
            let w = material_weights(&table, &v, None);
            let soil = w.iter().find(|(id, _)| *id == 3).map_or(0.0, |(_, x)| *x);
            let grass = w.iter().find(|(id, _)| *id == 4).map_or(0.0, |(_, x)| *x);
            let sand = w.iter().find(|(id, _)| *id == 5).map_or(0.0, |(_, x)| *x);
            assert!(soil <= 1e-12, "sand/grass ramp p={p} br={br} leaked soil={soil} (grass={grass}, sand={sand})");
            assert!((grass + sand - 1.0).abs() < 1e-12, "p={p} br={br}: grass={grass} + sand={sand} != 1");
        }
    }
    // 3. `forest` surface-type rule scales forest (id 10) by 2 over grass (id 4) on the 1000..2200 mm ramp
    // (moisture = 0.3 so the +0.2 moisture bias stays below wet's 0.65 onset: 0.5 -> 2/3).
    let forest_ty = planet_world_def::region::SURFACE_TYPES.iter().position(|s| s.name == "forest").expect("forest surface type");
    let v_mid = [0.95, 200.0, 0.0, 15.0, 1600.0, 1.0, 0.3, 0.5, 0.0, 0.0, 0.5];
    let w_none = material_weights(&table, &v_mid, None);
    let w_forest = material_weights(&table, &v_mid, Some(forest_ty));
    let f_none = w_none.iter().find(|(id, _)| *id == 10).unwrap().1;
    let f_rule = w_forest.iter().find(|(id, _)| *id == 10).unwrap().1;
    assert!(
        (f_none - 0.5).abs() < 1e-12 && (f_rule - 2.0 / 3.0).abs() < 1e-12,
        "forest rule should boost forest (id 10) from 1/2 to 2/3: none={f_none}, rule={f_rule}"
    );
}

// spec: REND-094, REND-092, TEST-238
#[test]
fn apply_one_material_flags_decodes_sea_from_node_words_and_respects_preview_and_lake_bits() {
    use planet_core::{PlanetFixed, Vec3};
    use planet_frame::look::file::LookParams;
    use planet_frame::look::water::WaterLook;
    use planet_frame::one_material::apply_one_material_flags;
    use planet_frame::surface_material::{build_part, NODE_LAKE_BIT, NODE_SEA_BIT};
    use planet_frame::water::{WaterNode, WaterPlan, WaterView};
    use planet_frame::{plan_terrain_cached, Camera, LodParams, SelectionCache, TerrainRequest, TerrainView};

    let table = SurfaceMaterialTable::earth();
    let appearance = LookParams::default().surface_material.appearance_for(&table);
    let seabed_slot = table.materials.iter().position(|(id, _)| *id == 7).expect("seabed slot") as u32;
    let sand_slot = table.materials.iter().position(|(id, _)| *id == 5).expect("sand slot") as u32;

    let field = Reference(1);
    let up = Vec3::new(0.0, 0.0, 1.0);
    let camera = Camera::at_surface_point(PlanetFixed(up * (R + 2000.0)), Vec3::new(1.0, 0.0, 0.0), 0.2, 1.0, 1.0, 0.1);
    let mut plan = plan_terrain_cached(
        &TerrainRequest {
            camera,
            size: (128, 128),
            view: TerrainView::Level,
            lod: LodParams::earth_1080p(),
            face_mapping: "tangent-v1".into(),
            seed: 1,
        },
        &field,
        &mut SelectionCache::new(),
    )
    .expect("plan");
    let n = plan.nodes.len();
    assert!(n >= 4, "need at least 4 planned nodes, got {n}");
    // Synthetic submerged flat arid tile (h in [-50, -10] m, slope_cos = 1.0, temp = 20 C, prec = 50 mm -> 100% sand on dry land, 100% seabed when sea = 0 m).
    let submerged_ranges = TileDriverRanges {
        slope_cos: Iv(0.995, 1.0),
        height_m: Iv(-50.0, -10.0),
        temp_c: Iv(20.0, 20.0),
        prec_mm: Iv(50.0, 50.0),
        soil_m: Iv(1.0, 1.0),
        moisture: Iv(0.2, 0.2),
        insolation: Iv(0.5, 0.5),
        fill_m: Iv(0.0, 0.0),
        erosion_m: Iv(0.0, 0.0),
        rain: 0,
    };
    let rules = vec![None; n];
    // Case (i): plan.water has no entry for node 0, but node 0 has NODE_SEA_BIT set at level 0.0 in part.node_words -> must flag seabed (NOT sand!).
    let mut sea_levels = vec![None; n];
    sea_levels[0] = Some(0.0f32);
    let (mut part, _) = build_part(&table, &appearance, true, R, &rules, &sea_levels).expect("part");
    // Case (ii): node 1 has a sea WaterNode in plan.water, but NODE_SEA_BIT == 0 (simulating levels_dropped > 0) -> must NOT flag seabed (flags sand, matching GPU dry-land read).
    // Case (iii): node 2 has NODE_LAKE_BIT set in part.node_words -> must stay unflagged.
    part.node_words[2] |= NODE_LAKE_BIT;
    // Case (iv): node 3 has node.preview = true (live edit preview, even if state is Ready) -> must stay unflagged.
    plan.nodes[3].preview = true;
    plan.surface_material = Some(part);
    plan.water = Some(WaterPlan {
        look: WaterLook::EARTH,
        time_s: 0.0,
        view: WaterView::Lit,
        liquids: vec![],
        nodes: vec![WaterNode { node: 1, level_m: 0.0, liquid: 0, phases: [0.0; 4], spacing_m: 1.0, lake: false, mask: None }],
        masks: vec![],
        mask_dropped: 0,
    });
    assert_ne!(plan.surface_material.as_ref().unwrap().node_words[0] & NODE_SEA_BIT, 0);
    assert_eq!(plan.surface_material.as_ref().unwrap().node_words[1] & NODE_SEA_BIT, 0);

    apply_one_material_flags(&table, &mut plan, &rules, |_| Some(submerged_ranges), |_| None);
    let words = &plan.surface_material.as_ref().unwrap().node_words;
    // Node 0: sea bit set in part (plan.water has no entry for node 0) -> flagged as seabed!
    assert_ne!(words[0] & NODE_ONE_MATERIAL_BIT, 0, "node 0 with NODE_SEA_BIT should be flagged");
    assert_eq!((words[0] >> NODE_ONE_MATERIAL_SHIFT) & NODE_ONE_MATERIAL_MASK, seabed_slot, "node 0 must flag seabed, not land");
    // Node 1: sea bit 0 in part (dropped sea level, despite plan.water sea entry) -> GPU reads dry land -> flagged as sand, NOT seabed!
    assert_ne!(words[1] & NODE_ONE_MATERIAL_BIT, 0, "node 1 dry-land tile should be flagged");
    assert_eq!(
        (words[1] >> NODE_ONE_MATERIAL_SHIFT) & NODE_ONE_MATERIAL_MASK,
        sand_slot,
        "node 1 with dropped sea bit must not flag seabed"
    );
    // Node 2: NODE_LAKE_BIT set -> unflagged
    assert_eq!(words[2] & NODE_ONE_MATERIAL_BIT, 0, "node 2 with NODE_LAKE_BIT must stay unflagged");
    // Node 3: node.preview == true -> unflagged
    assert_eq!(words[3] & NODE_ONE_MATERIAL_BIT, 0, "node 3 with preview == true must stay unflagged");
}
