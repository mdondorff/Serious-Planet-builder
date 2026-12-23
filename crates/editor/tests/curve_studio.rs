use planet_editor::curve_studio::{
    default_material_drivers, default_relief_drivers, evaluate_relief_weights, material_axis_spec, relief_axis_index, relief_axis_spec,
    sample_relief_table, MaterialCurveStudio, MaterialListKind, ReliefCurveStudio, MATERIAL_AXIS_COUNT, RELIEF_AXIS_COUNT,
};
use planet_editor::material_probe::MaterialProbe;
use planet_world_def::region::SURFACE_TYPES;
use planet_world_def::relief::{driver_names, ReliefTable};
use planet_world_def::surface_material::{SurfaceMaterialTable, DRIVER_CHANNELS};
use planet_world_def::BodyId;

#[test]
fn axis_specs_and_defaults_align_with_world_def() {
    assert_eq!(DRIVER_CHANNELS.len(), MATERIAL_AXIS_COUNT);
    let mat_defaults = default_material_drivers();
    for (i, &ch) in DRIVER_CHANNELS.iter().enumerate() {
        let spec = material_axis_spec(i).expect("material axis spec exists");
        assert_eq!(spec.index, i);
        assert_eq!(spec.key, ch);
        assert!(!spec.label.is_empty());
        assert!(spec.default_range[0].is_finite() && spec.default_range[1].is_finite());
        assert!(spec.default_range[0] < spec.default_range[1]);
        assert_eq!(mat_defaults[i], spec.default_value);
        assert!(spec.default_value >= spec.default_range[0] && spec.default_value <= spec.default_range[1]);
    }
    assert!(material_axis_spec(MATERIAL_AXIS_COUNT).is_none());

    let relief_names: Vec<&str> = driver_names().collect();
    assert_eq!(relief_names.len(), RELIEF_AXIS_COUNT);
    let relief_defaults = default_relief_drivers();
    for (i, &name) in relief_names.iter().enumerate() {
        let spec = relief_axis_spec(i).expect("relief axis spec exists");
        assert_eq!(spec.index, i);
        assert_eq!(spec.key, name);
        assert_eq!(relief_axis_index(name), Some(i));
        assert!(!spec.label.is_empty());
        assert!(spec.default_range[0].is_finite() && spec.default_range[1].is_finite());
        assert!(spec.default_range[0] < spec.default_range[1]);
        assert_eq!(relief_defaults[i], spec.default_value);
        assert!(spec.default_value >= spec.default_range[0] && spec.default_value <= spec.default_range[1]);
    }
    assert!(relief_axis_spec(RELIEF_AXIS_COUNT).is_none());
    assert!(relief_axis_index("unknown_driver").is_none());
}

#[test]
fn material_sweep_1d_matches_material_probe_and_sums_to_one() {
    let table = SurfaceMaterialTable::earth();
    let studio = MaterialCurveStudio::new(table.clone());
    let base = default_material_drivers();

    for (channel, range, surface_type) in [
        (0, [0.5, 1.0], None),       // slope_cos
        (1, [-5.0, 10.0], None),     // height_m
        (3, [-20.0, 25.0], Some(3)), // temperature_c with snow surface-type rule
    ] {
        let sweep = studio.sweep_1d(channel, range, 65, &base, surface_type, 0.5).expect("valid 1D sweep");
        assert_eq!(sweep.channel, channel);
        assert_eq!(sweep.x_values.len(), 65);
        assert_eq!(sweep.fallback_id, table.fallback);
        assert_eq!(sweep.x_values[0], range[0]);
        assert_eq!(sweep.x_values[64], range[1]);

        for (i, &x) in sweep.x_values.iter().enumerate() {
            let mut drivers = base;
            drivers[channel] = x;
            let probe = MaterialProbe::from_drivers(&table, drivers, surface_type);

            let mut total = 0.0;
            for s in &sweep.series {
                let expected = probe.weights.iter().find(|r| r.id == s.id).map_or(0.0, |r| r.weight);
                assert!(
                    (s.weights[i] - expected).abs() < 1e-12,
                    "channel {channel} sample {i} (x={x}) material {} mismatch: got {}, expected {expected}",
                    s.name,
                    s.weights[i]
                );
                total += s.weights[i];
            }
            assert!((total - 1.0).abs() < 1e-12, "channel {channel} sample {i}: weights sum to {total}, expected 1.0");
        }
    }

    // Invalid sweep arguments return descriptive errors.
    assert!(studio.sweep_1d(11, [0.0, 1.0], 10, &base, None, 0.5).is_err());
    assert!(studio.sweep_1d(0, [1.0, 0.0], 10, &base, None, 0.5).is_err());
    assert!(studio.sweep_1d(0, [f64::NAN, 1.0], 10, &base, None, 0.5).is_err());
    assert!(studio.sweep_1d(0, [0.0, 1.0], 1, &base, None, 0.5).is_err());
    assert!(studio.sweep_1d(0, [0.0, 1.0], 10, &base, None, 0.0).is_err());
    assert!(studio.sweep_1d(0, [0.0, 1.0], 10, &base, None, 1.1).is_err());
}

#[test]
fn material_sweep_1d_flags_dead_zones_when_substrates_leave_a_gap() {
    let table = SurfaceMaterialTable::earth();
    let mut studio = MaterialCurveStudio::new(table);

    // Narrow scree (index 1 in earth substrates, material id 2) so there is a clear gap between
    // rock (ends at 0.80) and grass (starts at 0.80) when we push rock down to [−∞, −∞, 0.55, 0.60]
    // and scree to [0.65, 0.68, 0.70, 0.72].
    studio.set_response(MaterialListKind::Substrate, 0, 0, [f64::NEG_INFINITY, f64::NEG_INFINITY, 0.55, 0.60], 0.0).expect("narrow rock");
    studio.set_response(MaterialListKind::Substrate, 1, 0, [0.65, 0.68, 0.70, 0.72], 0.0).expect("narrow scree");
    // Also remove breakup on grass slope_cos so boundaries are exact at breakup=0.5 anyway.
    let mut base = default_material_drivers();
    base[10] = 0.5; // neutral breakup

    let sweep = studio.sweep_1d(0, [0.50, 0.90], 41, &base, None, 0.5).expect("sweep");
    // With 41 samples on [0.50, 0.90], step = 0.01:
    // - gap 1: rock ends at 0.60, scree starts at 0.65 -> fallback = 1.0 on [0.60, 0.65] (and >=0.5 at 0.58..=0.66)
    // - gap 2: scree ends at 0.72, grass starts at 0.80 -> fallback = 1.0 on [0.72, 0.80]
    assert_eq!(sweep.dead_zones.len(), 2, "expected two disjoint dead zones, got {:?}", sweep.dead_zones);

    let z0 = &sweep.dead_zones[0];
    assert!(z0.start_x >= 0.57 && z0.start_x <= 0.60, "unexpected first dead zone start: {z0:?}");
    assert!(z0.end_x >= 0.65 && z0.end_x <= 0.67, "unexpected first dead zone end: {z0:?}");
    assert!((z0.max_fallback - 1.0).abs() < 1e-12);

    let z1 = &sweep.dead_zones[1];
    assert!(z1.start_x >= 0.70 && z1.start_x <= 0.73, "unexpected second dead zone start: {z1:?}");
    assert!(z1.end_x >= 0.80 && z1.end_x <= 0.85, "unexpected second dead zone end: {z1:?}");
    assert!((z1.max_fallback - 1.0).abs() < 1e-12);
}

#[test]
fn material_studio_validation_rollback_open_ends_and_lifecycle() {
    let table = SurfaceMaterialTable::earth();
    let mut studio = MaterialCurveStudio::new(table.clone());
    assert!(!studio.is_dirty());
    assert_eq!(studio.table(), &table);
    assert_eq!(studio.baseline(), &table);

    // Non-monotonic corners rejected with rollback.
    assert!(studio.set_response(MaterialListKind::Substrate, 1, 0, [0.80, 0.70, 0.85, 0.90], 0.04).is_err());
    assert!(!studio.is_dirty());
    assert_eq!(studio.table(), &table);

    // NaN corner or breakup rejected with rollback.
    assert!(studio.set_response(MaterialListKind::Substrate, 1, 0, [f64::NAN, 0.78, 0.84, 0.90], 0.04).is_err());
    assert!(studio.set_response(MaterialListKind::Substrate, 1, 0, [0.70, 0.78, 0.84, 0.90], f64::NAN).is_err());
    assert!(studio.set_response(MaterialListKind::Substrate, 1, 0, [0.70, 0.78, 0.84, 0.90], f64::INFINITY).is_err());
    assert!(!studio.is_dirty());

    // Half-open infinity (not WDEF-021's a=b=-inf or c=d=+inf) rejected with rollback.
    assert!(studio.set_response(MaterialListKind::Substrate, 0, 0, [f64::NEG_INFINITY, 0.5, 0.7, 0.8], 0.06).is_err());
    assert!(studio.set_response(MaterialListKind::Substrate, 0, 0, [0.1, 0.2, 0.7, f64::INFINITY], 0.06).is_err());
    assert!(!studio.is_dirty());

    // Out-of-range channel / entry / response indices rejected.
    assert!(studio.add_response(MaterialListKind::Substrate, 0, 11, [0.0, 0.2, 0.8, 1.0], 0.0).is_err());
    assert!(studio.set_response(MaterialListKind::Substrate, 99, 0, [0.0, 0.2, 0.8, 1.0], 0.0).is_err());
    assert!(studio.set_response(MaterialListKind::Overlay, 99, 0, [0.0, 0.2, 0.8, 1.0], 0.0).is_err());
    assert!(studio.set_response(MaterialListKind::Substrate, 0, 99, [0.0, 0.2, 0.8, 1.0], 0.0).is_err());
    assert!(studio.remove_response(MaterialListKind::Substrate, 0, 99).is_err());

    // Removing the only response of a substrate is refused by WDEF-021 and leaves state untouched.
    assert!(studio.remove_response(MaterialListKind::Substrate, 0, 0).is_err());
    assert!(!studio.is_dirty());
    assert_eq!(studio.table(), &table);

    // Valid open ends (-inf, -inf, c, d) and (a, b, +inf, +inf) succeed.
    studio
        .set_response(MaterialListKind::Substrate, 0, 0, [f64::NEG_INFINITY, f64::NEG_INFINITY, 0.68, 0.78], 0.05)
        .expect("open low end valid");
    assert!(studio.is_dirty());
    let added_idx = studio
        .add_response(MaterialListKind::Overlay, 0, 6, [0.60, 0.80, f64::INFINITY, f64::INFINITY], 0.05)
        .expect("open high end valid on overlay");
    assert_eq!(added_idx, 2);
    studio.remove_response(MaterialListKind::Overlay, 0, added_idx).expect("remove newly added overlay response");

    // Reset restores baseline and clears dirty.
    studio.reset();
    assert!(!studio.is_dirty());
    assert_eq!(studio.table(), &table);

    // External sync replaces baseline and clears dirty.
    let mut modified = table.clone();
    modified.substrates[1].responses[0].breakup = 0.02;
    studio.sync_external(modified.clone());
    assert!(!studio.is_dirty());
    assert_eq!(studio.baseline(), &modified);
    assert_eq!(studio.table(), &modified);
}

#[test]
fn material_swatch_2d_is_deterministic_and_matches_probe_blending() {
    let table = SurfaceMaterialTable::earth();
    let studio = MaterialCurveStudio::new(table.clone());
    let base = default_material_drivers();
    let palette: Vec<(u16, [f32; 3])> = vec![
        (1, [0.40, 0.38, 0.36]),  // rock
        (2, [0.55, 0.50, 0.45]),  // scree
        (4, [0.20, 0.55, 0.18]),  // grass
        (5, [0.85, 0.78, 0.55]),  // sand
        (9, [0.95, 0.96, 1.00]),  // snow
        (10, [0.10, 0.35, 0.12]), // forest
    ];
    let fallback_rgb = [0.50, 0.35, 0.25];

    let swatch_a = studio.swatch_2d(0, [0.5, 1.0], 3, [-15.0, 25.0], 17, 13, &base, None, &palette, fallback_rgb).expect("valid swatch");
    let swatch_b =
        studio.swatch_2d(0, [0.5, 1.0], 3, [-15.0, 25.0], 17, 13, &base, None, &palette, fallback_rgb).expect("deterministic swatch");
    assert_eq!(swatch_a, swatch_b);
    assert_eq!(swatch_a.dominant_ids.len(), 17 * 13);
    assert_eq!(swatch_a.rgb.len(), 17 * 13);

    // Verify every single cell matches direct MaterialProbe evaluation and palette blending.
    for iy in 0..13 {
        let y = -15.0 + 40.0 * (iy as f64 / 12.0);
        for ix in 0..17 {
            let x = 0.5 + 0.5 * (ix as f64 / 16.0);
            let mut drivers = base;
            drivers[3] = y;
            drivers[0] = x;
            let probe = MaterialProbe::from_drivers(&table, drivers, None);
            let cell = iy * 17 + ix;
            assert_eq!(swatch_a.dominant_ids[cell], probe.dominant_id, "dominant mismatch at ({ix}, {iy})");

            let mut expected = [0.0f64; 3];
            for row in &probe.weights {
                let c = palette.iter().find(|(id, _)| *id == row.id).map(|(_, rgb)| *rgb).unwrap_or(fallback_rgb);
                expected[0] += row.weight * f64::from(c[0]);
                expected[1] += row.weight * f64::from(c[1]);
                expected[2] += row.weight * f64::from(c[2]);
            }
            let expected_u8 = [
                libm::round(expected[0].clamp(0.0, 1.0) * 255.0) as u8,
                libm::round(expected[1].clamp(0.0, 1.0) * 255.0) as u8,
                libm::round(expected[2].clamp(0.0, 1.0) * 255.0) as u8,
            ];
            assert_eq!(swatch_a.rgb[cell], expected_u8, "rgb mismatch at ({ix}, {iy})");
        }
    }

    // 1x1 swatch allowed; 0 or >256 rejected.
    let single = studio.swatch_2d(0, [0.5, 1.0], 3, [-10.0, 20.0], 1, 1, &base, None, &palette, fallback_rgb).expect("1x1 valid");
    assert_eq!(single.rgb.len(), 1);
    assert!(studio.swatch_2d(0, [0.5, 1.0], 3, [-10.0, 20.0], 0, 8, &base, None, &palette, fallback_rgb).is_err());
    assert!(studio.swatch_2d(0, [0.5, 1.0], 3, [-10.0, 20.0], 257, 8, &base, None, &palette, fallback_rgb).is_err());
    assert!(studio.swatch_2d(11, [0.5, 1.0], 3, [-10.0, 20.0], 8, 8, &base, None, &palette, fallback_rgb).is_err());
}

#[test]
fn material_to_toml_section_round_trips_cleanly() {
    let mut studio = MaterialCurveStudio::new(SurfaceMaterialTable::earth());
    studio.set_response(MaterialListKind::Substrate, 1, 0, [0.68, 0.76, 0.85, 0.91], 0.03).expect("valid edit");
    let text = studio.to_toml_section(BodyId::PLANET);
    let doc: toml::Table = text.parse().expect("TOML parses");
    let parsed = SurfaceMaterialTable::from_value("0", &doc["surface_material"]["0"]).expect("WDEF-021 parses");
    assert_eq!(&parsed, studio.table());
}

#[test]
fn relief_studio_editing_validation_and_round_trip() {
    let sample = sample_relief_table();
    assert_eq!(sample.recipes.len(), 3);
    assert_eq!(sample.recipes.iter().filter(|r| r.fallback).count(), 1);

    let mut studio = ReliefCurveStudio::new(sample.clone());
    assert!(!studio.is_dirty());

    // Invalid edits fail and leave state untouched.
    assert!(studio.set_blend_power(0).is_err());
    assert!(studio.set_blend_power(5).is_err());
    assert!(studio.set_when_trapezoid(0, "not_a_driver", [0.0, 1.0, 2.0, 3.0]).is_err());
    assert!(studio.set_when_trapezoid(0, "hardness", [0.5, 0.4, 0.8, 0.9]).is_err());
    assert!(studio.set_when_trapezoid(0, "hardness", [0.0, f64::NAN, 0.8, 0.9]).is_err());
    assert!(studio.set_when_trapezoid(0, "hardness", [f64::NEG_INFINITY, 0.0, 0.8, 0.9]).is_err());
    assert!(studio.set_when_trapezoid(9, "hardness", [0.0, 0.2, 0.8, 0.9]).is_err());
    assert!(studio.remove_when_trapezoid(0, "hardness").is_err());
    assert!(studio.remove_when_trapezoid(0, "bogus").is_err());
    assert!(studio.set_response_slope(0, Some([20.0, 10.0, 30.0, 40.0])).is_err());
    assert!(studio.set_response_height(0, Some([0.0, 100.0, f64::INFINITY, f64::INFINITY])).is_err());
    assert!(studio.set_recipe_params(0, -0.1, 20.0, 60.0).is_err());
    assert!(studio.set_recipe_params(0, 1.1, 20.0, 60.0).is_err());
    assert!(studio.set_recipe_params(0, 0.2, 0.0, 60.0).is_err());
    assert!(studio.set_recipe_params(0, 0.2, 20.0, 0.0).is_err());
    assert!(studio.set_recipe_params(0, 0.2, 20.0, 91.0).is_err());
    assert!(!studio.is_dirty());
    assert_eq!(studio.table(), &sample);

    // Valid edits: blend_power, canonical `when` ordering, responses, params.
    studio.set_blend_power(3).expect("blend_power 3");
    studio.set_when_trapezoid(0, "hardness", [0.4, 0.6, 1.0, 1.0]).expect("add hardness");
    studio.set_when_trapezoid(0, "curvature", [-0.2, 0.0, 1.0, 1.0]).expect("add curvature");
    // Verify canonical driver_names() order: slope_deg (0), curvature (1), height_over_sea_m (2), hardness (5).
    let keys: Vec<&str> = studio.table().recipes[0].when.iter().map(|(d, _)| *d).collect();
    assert_eq!(keys, vec!["slope_deg", "curvature", "height_over_sea_m", "hardness"]);

    // Update existing `when` entry and remove another.
    studio.set_when_trapezoid(0, "hardness", [0.3, 0.5, 1.0, 1.0]).expect("update hardness");
    studio.remove_when_trapezoid(0, "curvature").expect("remove curvature");
    studio.set_response_slope(0, Some([5.0, 20.0, 85.0, 90.0])).expect("set response_slope");
    studio.set_response_height(1, None).expect("clear response_height");
    studio.set_recipe_params(1, 0.25, 22.5, 60.0).expect("set params");
    assert!(studio.is_dirty());

    // Canonical TOML round-trip through WDEF-023 ReliefTable::from_value.
    let text = studio.to_toml_section(BodyId::PLANET);
    let doc: toml::Table = text.parse().expect("relief TOML parses");
    let parsed = ReliefTable::from_value("0", &doc["relief"]["0"]).expect("WDEF-023 parses");
    assert_eq!(&parsed, studio.table());

    // Reset and sync_external.
    studio.reset();
    assert!(!studio.is_dirty());
    assert_eq!(studio.table(), &sample);

    studio.sync_external(parsed.clone());
    assert!(!studio.is_dirty());
    assert_eq!(studio.baseline(), &parsed);
    assert_eq!(studio.table(), &parsed);
}

// spec: WDEF-023, GEN-232, GEN-238, GEN-239
#[test]
fn relief_studio_edits_all_wdef023_noise_stamp_and_breakup_knobs() {
    use planet_editor::curve_studio::{default_noise_terms, default_stamp_terms, earth_relief_table};
    use planet_world_def::relief::{Basis, Method, NoiseTerms, StampTerms};

    let earth = earth_relief_table();
    assert_eq!(earth, ReliefTable::earth());
    let mut studio = ReliefCurveStudio::new(earth.clone());

    // Invalid noise, stamp, and breakup edits are refused and leave state untouched.
    let mut bad_noise = default_noise_terms();
    bad_noise.min_wavelength_m = bad_noise.wavelength_m + 1.0;
    assert!(studio.set_noise_terms(1, bad_noise).is_err());

    let mut bad_lac = default_noise_terms();
    bad_lac.lacunarity = 1.0;
    assert!(studio.set_noise_terms(1, bad_lac).is_err());

    let mut bad_oct = default_noise_terms();
    bad_oct.gully_octaves = 5;
    assert!(studio.set_noise_terms(1, bad_oct).is_err());

    let mut bad_gully = default_noise_terms();
    bad_gully.gully_slope_deg = [20.0, 20.0];
    assert!(studio.set_noise_terms(1, bad_gully).is_err());

    assert!(studio.set_stamp_terms(0, StampTerms { stamp: "".into(), cell_m: 100.0, texel_m: 2.0 }).is_err());
    assert!(studio.set_stamp_terms(0, StampTerms { stamp: "rock".into(), cell_m: 0.0, texel_m: 2.0 }).is_err());
    assert!(studio.set_stamp_terms(0, StampTerms { stamp: "rock".into(), cell_m: 100.0, texel_m: -1.0 }).is_err());
    assert!(studio.set_when_breakup(0, "slope_deg", -0.5).is_err());
    assert!(studio.set_when_breakup(0, "bogus", 1.0).is_err());
    assert!(studio.set_response_breakup(0, -1.0, 0.0).is_err());
    assert!(studio.set_response_breakup(0, 0.0, f64::NAN).is_err());
    assert!(!studio.is_dirty());
    assert_eq!(studio.table(), &earth);

    // Valid edits: stamp terms, noise terms, breakup gains, and method switching.
    let updated_stamps = StampTerms { stamp: "rock".into(), cell_m: 96.0, texel_m: 1.5 };
    studio.set_stamp_terms(0, updated_stamps.clone()).expect("stamp terms");
    assert_eq!(studio.table().recipes[0].method, Method::Stamps(updated_stamps));

    let updated_noise = NoiseTerms {
        basis: Basis::Ridged,
        wavelength_m: 64.0,
        min_wavelength_m: 2.0,
        lacunarity: 2.05,
        gain: 0.52,
        damping: 0.12,
        warp_m: 18.0,
        warp_wavelength_m: 140.0,
        gully_m: 3.5,
        gully_wavelength_m: 48.0,
        gully_octaves: 2,
        gully_slope_deg: [8.0, 28.0],
    };
    studio.set_noise_terms(1, updated_noise.clone()).expect("noise terms");
    assert_eq!(studio.table().recipes[1].method, Method::Noise(updated_noise));

    studio.set_when_breakup(0, "hardness", 0.15).expect("add hardness breakup");
    studio.set_when_breakup(0, "slope_deg", 6.5).expect("update slope breakup");
    assert_eq!(studio.table().recipes[0].when_breakup, vec![("slope_deg", 6.5), ("hardness", 0.15)]);
    studio.set_when_breakup(0, "hardness", 0.0).expect("clear hardness breakup");
    assert_eq!(studio.table().recipes[0].when_breakup, vec![("slope_deg", 6.5)]);

    // Setting response_height_breakup without response_height_over_sea_m is refused by WDEF-023.
    assert!(studio.set_response_breakup(0, 3.0, 120.0).is_err());
    studio.set_response_height(0, Some([0.0, 500.0, 4000.0, 6000.0])).expect("enable height response");
    studio.set_response_breakup(0, 3.0, 120.0).expect("response breakup");
    assert_eq!(studio.table().recipes[0].response_slope_breakup, 3.0);
    assert_eq!(studio.table().recipes[0].response_height_breakup, 120.0);
    // Clearing response_height_over_sea_m automatically clears its breakup gain.
    studio.set_response_height(0, None).expect("clear height response");
    assert_eq!(studio.table().recipes[0].response_height_breakup, 0.0);
    // Clearing response_slope_deg automatically clears response_slope_breakup.
    studio.set_response_slope(0, None).expect("clear slope response");
    assert_eq!(studio.table().recipes[0].response_slope_breakup, 0.0);
    // Removing a `when` driver automatically clears its matching `when_breakup`.
    studio.remove_when_trapezoid(0, "slope_deg").expect("remove slope_deg when");
    assert!(studio.table().recipes[0].when_breakup.iter().all(|(d, _)| *d != "slope_deg"));

    // Switch recipe 0 from Stamps -> Noise -> Stamps.
    studio.set_recipe_method(0, Method::Noise(default_noise_terms())).expect("switch to noise");
    assert!(matches!(studio.table().recipes[0].method, Method::Noise(_)));
    studio.set_recipe_method(0, Method::Stamps(default_stamp_terms())).expect("switch back to stamps");
    assert!(matches!(studio.table().recipes[0].method, Method::Stamps(_)));

    // Canonical TOML round-trip.
    let text = studio.to_toml_section(BodyId::PLANET);
    let doc: toml::Table = text.parse().expect("relief TOML parses");
    let parsed = ReliefTable::from_value("0", &doc["relief"]["0"]).expect("WDEF-023 parses");
    assert_eq!(&parsed, studio.table());
}

#[test]
fn relief_sweep_1d_blend_power_sharpening_and_swatch_2d() {
    let mut studio = ReliefCurveStudio::new(sample_relief_table());
    let mut base = default_relief_drivers();
    base[2] = 1800.0; // height_over_sea_m inside overlap of foothills and alpine_rock

    // Check blend_power sharpening at a mixed point where alpine_rock leads foothills.
    let mut mixed = base;
    mixed[0] = 33.0; // slope_deg: alpine_rock = 13/15, foothills = 7/12
    mixed[2] = 1900.0; // height_over_sea_m: alpine_rock = 7/8, foothills = 5/8
    let mut alpine_weights = Vec::new();
    let mut foothills_weights = Vec::new();
    for p in 1..=4 {
        studio.set_blend_power(p).expect("valid blend power");
        let eval = evaluate_relief_weights(studio.table(), &mixed);
        let sum: f64 = eval.iter().map(|(_, _, w, _)| *w).sum();
        assert!((sum - 1.0).abs() < 1e-12, "power {p}: weights sum to {sum}");
        let alpine = eval.iter().find(|(n, _, _, _)| n == "alpine_rock").unwrap().2;
        let foothills = eval.iter().find(|(n, _, _, _)| n == "foothills").unwrap().2;
        alpine_weights.push(alpine);
        foothills_weights.push(foothills);
    }
    assert!(
        alpine_weights[0] < alpine_weights[1] && alpine_weights[1] < alpine_weights[2] && alpine_weights[2] < alpine_weights[3],
        "expected blend_power 1..=4 to sharpen leading recipe weight, got {alpine_weights:?}"
    );
    assert!(
        foothills_weights[0] > foothills_weights[1]
            && foothills_weights[1] > foothills_weights[2]
            && foothills_weights[2] > foothills_weights[3],
        "expected blend_power 1..=4 to suppress trailing recipe weight, got {foothills_weights:?}"
    );

    // 1D sweep across slope_deg: weights sum to 1.0, low slope triggers fallback dead zone.
    studio.set_blend_power(2).expect("blend_power 2");
    let sweep = studio.sweep_1d(0, [0.0, 60.0], 61, &base, 0.5).expect("valid relief sweep");
    assert_eq!(sweep.driver_index, 0);
    assert_eq!(sweep.x_values.len(), 61);
    assert_eq!(sweep.series.len(), 3);
    assert!(!sweep.dead_zones.is_empty(), "expected meadow fallback dead zone at low slope");
    assert_eq!(sweep.dead_zones[0].start_x, 0.0);
    assert!((sweep.dead_zones[0].max_fallback - 1.0).abs() < 1e-12);

    for i in 0..61 {
        let sum: f64 = sweep.series.iter().map(|s| s.weights[i]).sum();
        assert!((sum - 1.0).abs() < 1e-12, "sample {i}: relief weights sum to {sum}");
        for s in &sweep.series {
            assert!(s.effective_amplitudes_m[i].is_finite() && s.effective_amplitudes_m[i] >= 0.0);
        }
    }

    // Verify effective amplitude respects slope_floor when response_slope_deg evaluates to 0.
    let mut flat = default_relief_drivers();
    flat[0] = 0.0; // below alpine_rock response_slope_deg [10, 25, 90, 90]
    flat[2] = 2000.0; // inside alpine_rock response_height_over_sea_m [800, 1500, 9000, 9000] plateau
    let eval_flat = evaluate_relief_weights(studio.table(), &flat);
    let alpine_amp = eval_flat[0].3;
    // amplitude_m = 45.0, slope_floor = 0.2, slope_trap = 0.0, height_trap = 1.0 -> 45.0 * 0.2 = 9.0
    assert!((alpine_amp - 9.0).abs() < 1e-12, "expected floored amplitude 9.0, got {alpine_amp}");

    // 2D swatch determinism and cell-by-cell parity with evaluate_relief_weights.
    let palette = [[0.75, 0.72, 0.70], [0.55, 0.65, 0.40], [0.25, 0.60, 0.22]];
    let swatch_a = studio.swatch_2d(0, [0.0, 50.0], 2, [0.0, 3000.0], 11, 9, &base, &palette).expect("relief swatch");
    let swatch_b = studio.swatch_2d(0, [0.0, 50.0], 2, [0.0, 3000.0], 11, 9, &base, &palette).expect("deterministic relief swatch");
    assert_eq!(swatch_a, swatch_b);
    assert_eq!(swatch_a.dominant_ids.len(), 99);
    assert_eq!(swatch_a.rgb.len(), 99);

    for iy in 0..9 {
        let y = 3000.0 * (iy as f64 / 8.0);
        for ix in 0..11 {
            let x = 50.0 * (ix as f64 / 10.0);
            let mut drivers = base;
            drivers[2] = y;
            drivers[0] = x;
            let eval = evaluate_relief_weights(studio.table(), &drivers);
            let mut best_idx = 0usize;
            let mut best_w = -1.0;
            let mut expected = [0.0f64; 3];
            for (k, (_, _, w, _)) in eval.iter().enumerate() {
                expected[0] += w * f64::from(palette[k][0]);
                expected[1] += w * f64::from(palette[k][1]);
                expected[2] += w * f64::from(palette[k][2]);
                if *w > best_w {
                    best_w = *w;
                    best_idx = k;
                }
            }
            let cell = iy * 11 + ix;
            assert_eq!(swatch_a.dominant_ids[cell], (best_idx + 1) as u16);
            let expected_u8 = [
                libm::round(expected[0].clamp(0.0, 1.0) * 255.0) as u8,
                libm::round(expected[1].clamp(0.0, 1.0) * 255.0) as u8,
                libm::round(expected[2].clamp(0.0, 1.0) * 255.0) as u8,
            ];
            assert_eq!(swatch_a.rgb[cell], expected_u8);
        }
    }

    assert!(studio.swatch_2d(0, [0.0, 50.0], 2, [0.0, 3000.0], 0, 8, &base, &palette).is_err());
    assert!(studio.swatch_2d(0, [0.0, 50.0], 2, [0.0, 3000.0], 8, 257, &base, &palette).is_err());
    assert!(studio.swatch_2d(11, [0.0, 50.0], 2, [0.0, 3000.0], 8, 8, &base, &palette).is_err());
}

// spec: WDEF-021, WDEF-022
#[test]
fn region_rule_mutations_pruning_and_validation_rollbacks() {
    let table = SurfaceMaterialTable::earth();
    let mut studio = MaterialCurveStudio::new(table.clone());
    assert!(!studio.is_dirty());

    // Invalid inputs fail with rollback leaving table and dirty state untouched.
    assert!(studio.set_rule_bias(SURFACE_TYPES.len(), 0, 0.1).is_err());
    assert!(studio.remove_rule_bias(SURFACE_TYPES.len(), 0).is_err());
    assert!(studio.set_rule_bias(0, DRIVER_CHANNELS.len(), 0.1).is_err());
    assert!(studio.remove_rule_bias(0, DRIVER_CHANNELS.len()).is_err());
    assert!(studio.set_rule_bias(0, 3, f64::NAN).is_err());
    assert!(studio.set_rule_bias(0, 3, f64::INFINITY).is_err());
    assert!(studio.set_rule_bias(0, 3, f64::NEG_INFINITY).is_err());

    assert!(studio.set_rule_scale(SURFACE_TYPES.len(), 1, 2.0).is_err());
    assert!(studio.remove_rule_scale(SURFACE_TYPES.len(), 1).is_err());
    assert!(studio.set_rule_scale(0, 999, 2.0).is_err());
    assert!(studio.remove_rule_scale(0, 999).is_err());
    assert!(studio.set_rule_scale(0, 1, -0.01).is_err());
    assert!(studio.set_rule_scale(0, 1, f64::NAN).is_err());
    assert!(studio.set_rule_scale(0, 1, f64::INFINITY).is_err());
    // WDEF-021 forbids scaling the fallback material (soil, id 3).
    assert!(studio.set_rule_scale(0, table.fallback, 2.0).is_err());

    assert!(studio.clear_rule(SURFACE_TYPES.len()).is_err());
    assert!(!studio.is_dirty());
    assert_eq!(studio.table(), &table);

    // Clear snow rule (index 3) and verify removal.
    studio.clear_rule(3).expect("clear snow rule");
    assert!(studio.is_dirty());
    assert!(!studio.table().rules.contains_key(&3));

    // Add a bias and a zero-scale (normalizing -0.0 -> 0.0).
    studio.set_rule_bias(3, 3, -6.5).expect("set temperature bias");
    studio.set_rule_scale(3, 4, -0.0).expect("set zero scale normalized from -0.0");
    let snow_rule = studio.table().rules.get(&3).expect("snow rule exists");
    assert_eq!(snow_rule.bias.get(&3), Some(&-6.5));
    let zero_scale = *snow_rule.scale.get(&4).expect("scale entry present");
    assert_eq!(zero_scale, 0.0);
    assert!(!zero_scale.is_sign_negative(), "-0.0 normalized to +0.0");

    // Setting bias to -0.0 removes only that channel; scale keeps rule alive.
    studio.set_rule_bias(3, 3, -0.0).expect("remove bias via -0.0");
    let snow_rule = studio.table().rules.get(&3).expect("rule kept while scale non-empty");
    assert!(snow_rule.bias.is_empty());
    assert_eq!(snow_rule.scale.get(&4), Some(&0.0));

    // Setting scale to exact 1.0 removes the scale and prunes the now-empty rule completely.
    studio.set_rule_scale(3, 4, 1.0).expect("remove scale via 1.0");
    assert!(!studio.table().rules.contains_key(&3), "empty rule pruned from map");

    // Explicit remove_rule_bias / remove_rule_scale also prune empty rules.
    studio.set_rule_bias(3, 6, 0.25).expect("add moisture bias");
    studio.set_rule_scale(3, 9, 1.75).expect("add snow scale");
    studio.remove_rule_bias(3, 6).expect("remove moisture bias");
    assert!(studio.table().rules.contains_key(&3));
    studio.remove_rule_scale(3, 9).expect("remove snow scale");
    assert!(!studio.table().rules.contains_key(&3), "rule pruned after removing last scale");

    // Reset restores baseline and clears dirty.
    studio.reset();
    assert!(!studio.is_dirty());
    assert_eq!(studio.table(), &table);
}

// spec: WDEF-021, GEN-221
#[test]
fn region_rule_probe_delta_matches_before_after_and_sorts_by_abs_delta() {
    let table = SurfaceMaterialTable::earth();
    let studio = MaterialCurveStudio::new(table.clone());

    // Cool temperate meadow: without rule grass dominates; with snow rule (-8 °C bias), snow takes over.
    let mut drivers = default_material_drivers();
    drivers[0] = 0.95; // slope_cos (flat)
    drivers[3] = 1.0; // temperature_c: +1 °C before -> -7 °C after snow rule
    drivers[4] = 800.0; // precipitation_mm

    let delta = studio.probe_rule_delta(3, &drivers).expect("valid snow delta");
    assert_eq!(delta.surface_type, 3);
    assert_eq!(delta.surface_type_name, "snow");
    assert_eq!(delta.before_dominant_name, "grass");
    assert_eq!(delta.after_dominant_name, "snow");
    assert_ne!(delta.before_dominant_id, delta.after_dominant_id);
    assert_eq!(delta.rows.len(), table.materials.len());

    let before_probe = MaterialProbe::from_drivers(&table, drivers, None);
    let after_probe = MaterialProbe::from_drivers(&table, drivers, Some(3));
    assert_eq!(delta.before_dominant_id, before_probe.dominant_id);
    assert_eq!(delta.after_dominant_id, after_probe.dominant_id);

    let mut sum_before = 0.0;
    let mut sum_after = 0.0;
    let mut sum_delta = 0.0;
    for row in &delta.rows {
        let exp_b = before_probe.weights.iter().find(|r| r.id == row.id).map_or(0.0, |r| r.weight);
        let exp_a = after_probe.weights.iter().find(|r| r.id == row.id).map_or(0.0, |r| r.weight);
        assert!((row.before - exp_b).abs() < 1e-12);
        assert!((row.after - exp_a).abs() < 1e-12);
        assert!((row.delta - (exp_a - exp_b)).abs() < 1e-12);
        sum_before += row.before;
        sum_after += row.after;
        sum_delta += row.delta;
    }
    assert!((sum_before - 1.0).abs() < 1e-12);
    assert!((sum_after - 1.0).abs() < 1e-12);
    assert!(sum_delta.abs() < 1e-12);

    // Verify descending |delta|, then descending after, then ascending id ordering.
    for pair in delta.rows.windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        let ord = b.delta.abs().total_cmp(&a.delta.abs()).then_with(|| b.after.total_cmp(&a.after)).then_with(|| a.id.cmp(&b.id));
        assert!(ord != std::cmp::Ordering::Greater, "rows out of order: {a:?} before {b:?}");
    }
    // Snow and grass should be the top two shifted rows.
    assert!(delta.rows[0].delta.abs() > 0.5);

    // Invalid surface_type or non-finite driver returns error.
    assert!(studio.probe_rule_delta(SURFACE_TYPES.len(), &drivers).is_err());
    let mut bad_drivers = drivers;
    bad_drivers[3] = f64::NAN;
    assert!(studio.probe_rule_delta(3, &bad_drivers).is_err());
}

// spec: WDEF-021
#[test]
fn region_rule_to_toml_matches_surface_material_table_to_text_verbatim() {
    let mut studio = MaterialCurveStudio::new(SurfaceMaterialTable::earth());
    let full = studio.to_toml_section(BodyId::PLANET);

    for (idx, st) in SURFACE_TYPES.iter().enumerate() {
        let snippet = studio.rule_to_toml(BodyId::PLANET, idx).expect("valid surface type");
        assert!(
            snippet.starts_with(&format!("[surface_material.0.surface_type.{}]\n", st.name)),
            "unexpected header for {}: {snippet}",
            st.name
        );
        assert!(
            full.contains(&snippet),
            "rule_to_toml for {} must match SurfaceMaterialTable::to_text verbatim:\n--- snippet ---\n{snippet}\n--- full ---\n{full}",
            st.name
        );
        let parsed: toml::Table = snippet.parse().expect("snippet parses as valid TOML");
        assert!(parsed["surface_material"]["0"]["surface_type"][st.name].is_table());
    }

    // Multiple biases and scales added in reverse alphabetical order still emit sorted canonical keys.
    studio.set_rule_bias(0, 3, -5.0).expect("add temperature_c bias");
    studio.set_rule_bias(0, 1, 250.0).expect("add height_m bias");
    studio.set_rule_scale(0, 9, 1.5).expect("add snow scale");
    let edited_snippet = studio.rule_to_toml(BodyId::PLANET, 0).expect("edited rock snippet");
    let edited_full = studio.to_toml_section(BodyId::PLANET);
    assert!(edited_full.contains(&edited_snippet), "edited snippet matches to_text verbatim");
    assert!(edited_snippet.contains("bias = { height_m = 250.0, temperature_c = -5.0 }\n"));
    assert!(edited_snippet.contains("scale = { rock = 3.0, scree = 2.0, snow = 1.5 }\n"));

    // Cleared rule emits empty bias/scale maps and still parses cleanly.
    studio.clear_rule(0).expect("clear rock");
    let cleared_snippet = studio.rule_to_toml(BodyId::PLANET, 0).expect("cleared snippet");
    assert_eq!(cleared_snippet, "[surface_material.0.surface_type.rock]\nbias = {  }\nscale = {  }\n");
    let parsed: toml::Table = cleared_snippet.parse().expect("empty rule snippet parses");
    assert!(parsed["surface_material"]["0"]["surface_type"]["rock"]["bias"].as_table().unwrap().is_empty());
    assert!(parsed["surface_material"]["0"]["surface_type"]["rock"]["scale"].as_table().unwrap().is_empty());

    assert!(studio.rule_to_toml(BodyId::PLANET, SURFACE_TYPES.len()).is_err());
}
