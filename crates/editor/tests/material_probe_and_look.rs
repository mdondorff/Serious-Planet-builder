use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use planet_editor::material_look::MaterialLookEditor;
use planet_editor::material_probe::{evaluate_trapezoid, EntryRole, MaterialProbe, ResponseState};
use planet_frame::look::file::{parse_look, LookFile, LookParams, MaterialPbr, SetName, SurfaceMaterialLook, SURFACE_APPEARANCES};
use planet_world_def::region::surface_type_index;
use planet_world_def::surface_material::{Entry, Response, SurfaceMaterialTable, DRIVER_CHANNELS};
use planet_world_def::BodyId;

fn unique_test_dir(tag: &str) -> PathBuf {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("planet_editor_{tag}_{}_{}", std::process::id(), n));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create test scratch dir");
    dir
}

/// Helper to build an 11-channel driver vector in canonical `DRIVER_CHANNELS` order:
/// `[slope_cos, height_m, liquid_depth_m, temperature_c, precipitation_mm, soil_depth_m, moisture, insolation, fill_depth_m, erosion_depth_m, breakup]`
fn drivers(
    slope_cos: f64,
    height_m: f64,
    liquid_depth_m: f64,
    temperature_c: f64,
    precipitation_mm: f64,
    moisture: f64,
    breakup: f64,
) -> [f64; 11] {
    [slope_cos, height_m, liquid_depth_m, temperature_c, precipitation_mm, 0.5, moisture, 0.5, 0.0, 0.0, breakup]
}

fn weight_of(probe: &MaterialProbe, name: &str) -> f64 {
    probe.weights.iter().find(|r| r.name == name).map_or(0.0, |r| r.weight)
}

fn assert_weights_sum_to_one(probe: &MaterialProbe) {
    let sum: f64 = probe.weights.iter().map(|r| r.weight).sum();
    assert!((sum - 1.0).abs() < 1e-12, "weights must sum to 1.0, got {sum} ({:?})", probe.weights);
}

// spec: GEN-221
#[test]
fn material_probe_earth_canonical_biomes_and_unit_sum() {
    let table = SurfaceMaterialTable::earth();

    // 1. Grass: flat, warm, moderate rainfall, dry surface, neutral breakup.
    let p_grass = MaterialProbe::from_drivers(&table, drivers(0.98, 200.0, 0.0, 15.0, 950.0, 0.3, 0.5), None);
    assert_weights_sum_to_one(&p_grass);
    assert_eq!(p_grass.dominant_name, "grass");
    assert_eq!(p_grass.dominant_id, 4);
    assert!((p_grass.dominant_weight - 1.0).abs() < 1e-12);
    assert!(!p_grass.fallback_active);
    assert_eq!(p_grass.summary(), "grass 100%");

    // 2. Rock: steep cliff (`slope_cos = 0.5` -> 60°), warm, dry.
    let p_rock = MaterialProbe::from_drivers(&table, drivers(0.50, 1200.0, 0.0, 10.0, 800.0, 0.1, 0.5), None);
    assert_weights_sum_to_one(&p_rock);
    assert_eq!(p_rock.dominant_name, "rock");
    assert_eq!(p_rock.dominant_id, 1);
    assert!((p_rock.dominant_weight - 1.0).abs() < 1e-12);
    assert!(!p_rock.fallback_active);

    // 3. Sand: flat, hot, arid (`precip = 100 mm/yr`), above shore band.
    let p_sand = MaterialProbe::from_drivers(&table, drivers(0.98, 300.0, 0.0, 30.0, 100.0, 0.05, 0.5), None);
    assert_weights_sum_to_one(&p_sand);
    assert_eq!(p_sand.dominant_name, "sand");
    assert_eq!(p_sand.dominant_id, 5);
    assert!((p_sand.dominant_weight - 1.0).abs() < 1e-12);

    // 4. Shore: coastal elevation `height_m = 0.5`, flat, arid-ish or moderate rain -> shore competes with grass/sand.
    // With `precip = 575` (midpoint of sand/grass) and `height_m = 0.5`: shore=1, grass=0.5, sand=0.5 -> shore 50%, grass 25%, sand 25%.
    let p_shore = MaterialProbe::from_drivers(&table, drivers(0.98, 0.5, 0.0, 18.0, 575.0, 0.2, 0.5), None);
    assert_weights_sum_to_one(&p_shore);
    assert_eq!(p_shore.dominant_name, "shore");
    assert_eq!(p_shore.dominant_id, 6);
    assert!((weight_of(&p_shore, "shore") - 0.5).abs() < 1e-12);
    assert!((weight_of(&p_shore, "grass") - 0.25).abs() < 1e-12);
    assert!((weight_of(&p_shore, "sand") - 0.25).abs() < 1e-12);

    // 5. Seabed: underwater (`liquid_depth_m = 10.0`, `height_m = -10.0`, neutral moisture so wet overlay stays off).
    let p_seabed = MaterialProbe::from_drivers(&table, drivers(0.98, -10.0, 10.0, 12.0, 800.0, 0.2, 0.5), None);
    assert_weights_sum_to_one(&p_seabed);
    assert_eq!(p_seabed.dominant_name, "seabed");
    assert_eq!(p_seabed.dominant_id, 7);
    assert!((weight_of(&p_seabed, "seabed") - 1.0).abs() < 1e-12);

    // 6. Snow overlay: freezing temperature (`-12 °C`) on flat ground covers substrates completely.
    let p_snow = MaterialProbe::from_drivers(&table, drivers(0.95, 2500.0, 0.0, -12.0, 900.0, 0.2, 0.5), None);
    assert_weights_sum_to_one(&p_snow);
    assert_eq!(p_snow.dominant_name, "snow");
    assert_eq!(p_snow.dominant_id, 9);
    assert!((weight_of(&p_snow, "snow") - 1.0).abs() < 1e-12);
    let snow_row = p_snow.weights.iter().find(|r| r.id == 9).unwrap();
    assert_eq!(snow_row.role, EntryRole::Overlay);

    // 7. Forest: flat, warm, wet climate (`precip = 2400 mm/yr`).
    let p_forest = MaterialProbe::from_drivers(&table, drivers(0.96, 400.0, 0.0, 14.0, 2400.0, 0.4, 0.5), None);
    assert_weights_sum_to_one(&p_forest);
    assert_eq!(p_forest.dominant_name, "forest");
    assert_eq!(p_forest.dominant_id, 10);
    assert!((weight_of(&p_forest, "forest") - 1.0).abs() < 1e-12);
}

// spec: GEN-221
#[test]
fn material_probe_fallback_active_and_summary() {
    let earth = SurfaceMaterialTable::earth();
    // At high elevation (`height_m = 500`), shallow water `liquid_depth_m = 0.25`:
    // grass/sand/forest need liquid < 0.25 (0), shore needs height <= 3.0 (0), seabed has liquid [0, 1] -> 0.25.
    // Total substrate suitability s = 0.25 < 1.0, so fallback `soil` (id 3) takes 0.75.
    let p_partial = MaterialProbe::from_drivers(&earth, drivers(0.98, 500.0, 0.25, 15.0, 800.0, 0.2, 0.5), None);
    assert_weights_sum_to_one(&p_partial);
    assert!(p_partial.fallback_active);
    assert_eq!(p_partial.fallback_id, 3);
    assert!((p_partial.fallback_weight - 0.75).abs() < 1e-12);
    assert_eq!(p_partial.dominant_name, "soil");
    assert!((weight_of(&p_partial, "seabed") - 0.25).abs() < 1e-12);
    assert_eq!(p_partial.summary(), "soil 75% (fallback) · seabed 25%");

    // Custom table where no substrate matches at all -> 100% fallback (`rock`).
    let minimal = SurfaceMaterialTable {
        materials: vec![(1, "rock".to_string()), (2, "grass".to_string())],
        substrates: vec![Entry {
            material: 2,
            responses: vec![Response { channel: 0, at: [0.9, 0.95, f64::INFINITY, f64::INFINITY], breakup: 0.0 }],
        }],
        overlays: vec![],
        fallback: 1,
        rules: BTreeMap::new(),
    };
    let p_full_fb = MaterialProbe::from_drivers(&minimal, drivers(0.4, 100.0, 0.0, 15.0, 800.0, 0.2, 0.5), None);
    assert_weights_sum_to_one(&p_full_fb);
    assert!(p_full_fb.fallback_active);
    assert_eq!(p_full_fb.fallback_id, 1);
    assert!((p_full_fb.fallback_weight - 1.0).abs() < 1e-12);
    assert_eq!(p_full_fb.dominant_id, 1);
    assert_eq!(p_full_fb.summary(), "rock 100% (fallback)");
}

// spec: GEN-221
#[test]
fn material_probe_region_surface_type_rule_bias_and_scale() {
    let table = SurfaceMaterialTable::earth();
    let forest_idx = surface_type_index("forest").expect("forest surface type");

    // In the transition zone between grass and forest (`precip = 1600 mm/yr`: grass = 0.5, forest = 0.5).
    // Flat ground (`slope_cos = 0.98`, on plateau of `wet`'s slope response `[0.90, 0.96, inf, inf]`).
    // Without region rule: grass 0.5, forest 0.5 (tie broken by lower id: grass id 4 < forest id 10).
    let d = drivers(0.98, 300.0, 0.0, 15.0, 1600.0, 0.55, 0.5);
    let without_rule = MaterialProbe::from_drivers(&table, d, None);
    assert_weights_sum_to_one(&without_rule);
    assert_eq!(without_rule.surface_type_name, None);
    assert_eq!(without_rule.dominant_id, 4); // tie broken by ascending id
    assert!((weight_of(&without_rule, "grass") - 0.5).abs() < 1e-12);
    assert!((weight_of(&without_rule, "forest") - 0.5).abs() < 1e-12);
    assert_eq!(without_rule.drivers[6].bias, 0.0);

    // With `forest` region rule: moisture bias = +0.2 (effective moisture = 0.75 -> wet overlay 0.5!),
    // forest (id 10) scale = 2.0 (forest raw = 1.0, grass raw = 0.5, s = 1.5 -> forest gets 2/3 of remaining 0.5 = 1/3, grass gets 1/6).
    let with_rule = MaterialProbe::from_drivers(&table, d, Some(forest_idx));
    assert_weights_sum_to_one(&with_rule);
    assert_eq!(with_rule.surface_type_name.as_deref(), Some("forest"));
    assert!((with_rule.drivers[6].bias - 0.2).abs() < 1e-12);

    let wet_row = with_rule.weights.iter().find(|r| r.name == "wet").unwrap();
    assert!((wet_row.raw_response - 0.5).abs() < 1e-12);
    assert!((wet_row.weight - 0.5).abs() < 1e-12);
    assert!((wet_row.responses[0].effective_x - 0.75).abs() < 1e-12);
    assert_eq!(wet_row.responses[0].state, ResponseState::Rising);

    let forest_row = with_rule.weights.iter().find(|r| r.name == "forest").unwrap();
    assert!((forest_row.rule_scale - 2.0).abs() < 1e-12);
    assert!((forest_row.raw_response - 1.0).abs() < 1e-12);
    assert!((forest_row.weight - (1.0 / 3.0)).abs() < 1e-12);

    let grass_row = with_rule.weights.iter().find(|r| r.name == "grass").unwrap();
    assert!((grass_row.rule_scale - 1.0).abs() < 1e-12);
    assert!((grass_row.weight - (1.0 / 6.0)).abs() < 1e-12);
}

// spec: GEN-221
#[test]
fn material_probe_response_states_breakup_and_driver_formatting() {
    // All 5 trapezoid states on finite trapezoid [10, 20, 30, 40].
    let trap = [10.0, 20.0, 30.0, 40.0];
    assert_eq!(evaluate_trapezoid(trap, 5.0), (0.0, ResponseState::ZeroBelow));
    assert_eq!(evaluate_trapezoid(trap, 10.0), (0.0, ResponseState::ZeroBelow));
    let (v_rise, s_rise) = evaluate_trapezoid(trap, 12.5);
    assert_eq!(s_rise, ResponseState::Rising);
    assert!((v_rise - 0.25).abs() < 1e-12);
    assert_eq!(evaluate_trapezoid(trap, 20.0), (1.0, ResponseState::Plateau));
    assert_eq!(evaluate_trapezoid(trap, 25.0), (1.0, ResponseState::Plateau));
    assert_eq!(evaluate_trapezoid(trap, 30.0), (1.0, ResponseState::Plateau));
    let (v_fall, s_fall) = evaluate_trapezoid(trap, 37.5);
    assert_eq!(s_fall, ResponseState::Falling);
    assert!((v_fall - 0.25).abs() < 1e-12);
    assert_eq!(evaluate_trapezoid(trap, 40.0), (0.0, ResponseState::ZeroAbove));
    assert_eq!(evaluate_trapezoid(trap, 50.0), (0.0, ResponseState::ZeroAbove));

    // Breakup shift + driver formatting (including slope cosine -> degrees via `libm::acos`).
    let table = SurfaceMaterialTable::earth();
    // slope_cos = 0.5 -> 60.0°, breakup = 1.0 shifts rock's slope response by +0.06 * (1.0 - 0.5) = +0.03.
    let probe = MaterialProbe::from_drivers(&table, drivers(0.5, 420.5, 0.0, 18.25, 640.0, 0.42, 1.0), None);
    assert_eq!(probe.drivers.len(), DRIVER_CHANNELS.len());
    for (idx, reading) in probe.drivers.iter().enumerate() {
        assert_eq!(reading.index, idx);
        assert_eq!(reading.name, DRIVER_CHANNELS[idx]);
    }
    assert_eq!(probe.drivers[0].formatted, "0.500 (60.0°)");
    assert_eq!(probe.drivers[1].formatted, "420.5 m");
    assert_eq!(probe.drivers[2].formatted, "0.00 m");
    assert_eq!(probe.drivers[3].formatted, "18.2 °C");
    assert_eq!(probe.drivers[4].formatted, "640 mm/yr");
    assert_eq!(probe.drivers[5].formatted, "0.50 m");
    assert_eq!(probe.drivers[6].formatted, "0.420");
    assert_eq!(probe.drivers[10].formatted, "1.000");

    // Verify breakup shift on rock's slope_cos response trace (`0.5 + 0.06 * (1.0 - 0.5) = 0.53`).
    let rock = probe.weights.iter().find(|r| r.id == 1).unwrap();
    assert_eq!(rock.responses.len(), 1);
    assert!((rock.responses[0].effective_x - 0.53).abs() < 1e-12);
    assert_eq!(rock.responses[0].state, ResponseState::Plateau);

    // Verify deterministic sorting on a tie with non-adjacent ids.
    let tie_table = SurfaceMaterialTable {
        materials: vec![(1, "alpha".into()), (5, "beta".into()), (9, "gamma".into())],
        substrates: vec![
            Entry { material: 9, responses: vec![Response { channel: 0, at: [0.0, 0.0, 1.0, 1.0], breakup: 0.0 }] },
            Entry { material: 5, responses: vec![Response { channel: 0, at: [0.0, 0.0, 1.0, 1.0], breakup: 0.0 }] },
        ],
        overlays: vec![],
        fallback: 1,
        rules: BTreeMap::new(),
    };
    let tie_probe = MaterialProbe::from_drivers(&tie_table, drivers(0.5, 0.0, 0.0, 10.0, 500.0, 0.2, 0.5), None);
    let ids: Vec<u16> = tie_probe.weights.iter().map(|r| r.id).collect();
    assert_eq!(ids, vec![5, 9, 1]);
    assert_eq!(tie_probe.dominant_id, 5);
}

// spec: GEN-221
#[test]
fn material_probe_stacked_overlays_attenuate_top_down() {
    let table = SurfaceMaterialTable::earth();
    // Flat ground (`slope_cos = 0.98`), cold enough for half-snow (`temp = -4.5 °C`: `(-1 - -4.5)/(-1 - -8) = 0.5`),
    // wet enough for 0.75 wet overlay (`moisture = 0.80`: `(0.80 - 0.65)/(0.85 - 0.65) = 0.75`),
    // dry precipitation (`precip = 100`) so `sand` substrate has suitability 1.0 underneath.
    // Expected weights:
    //   snow (top overlay) = 0.5
    //   wet (lower overlay) = 0.75 * (1 - 0.5) = 0.375
    //   sand (substrate) = 1.0 * (1 - 0.5) * (1 - 0.75) = 0.125
    let probe = MaterialProbe::from_drivers(&table, drivers(0.98, 500.0, 0.0, -4.5, 100.0, 0.80, 0.5), None);
    assert_weights_sum_to_one(&probe);
    assert_eq!(probe.dominant_name, "snow");
    assert!((weight_of(&probe, "snow") - 0.5).abs() < 1e-12);
    assert!((weight_of(&probe, "wet") - 0.375).abs() < 1e-12);
    assert!((weight_of(&probe, "sand") - 0.125).abs() < 1e-12);
    assert!(!probe.fallback_active);
    let wet = probe.weights.iter().find(|r| r.name == "wet").unwrap();
    assert!((wet.raw_response - 0.75).abs() < 1e-12);
    assert_eq!(probe.summary(), "snow 50% · wet 38% · sand 12%");
}

// spec: LOOK-015, LOOK-016
#[test]
fn material_look_editor_sorted_insertion_mutations_and_validation() {
    let mut table = SurfaceMaterialTable::earth();
    // Add two extra custom materials not present in `SurfaceMaterialLook::default()` (which has ids 1..=10).
    table.materials.push((15, "basalt".to_string()));
    table.materials.push((30, "chalk".to_string()));
    table.materials.push((20, "clay".to_string()));
    table.materials.sort_by_key(|(id, _)| *id);

    let sets = vec!["Rock030".to_string(), "Grass004".to_string(), "Snow006".to_string()];
    let mut ed = MaterialLookEditor::new(BodyId(0), table, LookFile::empty(), sets.clone(), None);

    assert!(!ed.is_dirty());
    assert!(ed.on());
    assert_eq!(ed.available_sets(), sets.as_slice());
    assert_eq!(ed.save_path(), None);

    // Baseline rows: 1..=10 explicit, 15/20/30 use fallback.
    let initial_rows = ed.rows();
    assert_eq!(initial_rows.len(), 13);
    assert!(initial_rows.iter().all(|r| !r.modified));
    assert!(!initial_rows.iter().find(|r| r.id == 4).unwrap().uses_fallback);
    assert!(initial_rows.iter().find(|r| r.id == 15).unwrap().uses_fallback);
    assert!(initial_rows.iter().find(|r| r.id == 20).unwrap().uses_fallback);
    assert!(initial_rows.iter().find(|r| r.id == 30).unwrap().uses_fallback);

    // Insert new materials OUT of id order (30, 15, 20) and verify entries & pbr stay sorted by ascending id.
    ed.set_albedo(30, [0.85, 0.84, 0.80]).expect("set chalk albedo");
    ed.set_roughness(15, 0.65).expect("set basalt roughness");
    ed.set_f0(20, 0.08).expect("set clay f0");
    ed.set_metallic(20, 0.15).expect("set clay metallic");
    ed.set_texture_set(15, Some("Rock030")).expect("set basalt texture set");
    ed.set_texture_set(4, None).expect("clear grass texture set");
    assert!(ed.is_dirty());

    let sm = ed.surface_look();
    let ids: Vec<u16> = sm.listed().iter().map(|(id, _)| *id).collect();
    assert_eq!(ids, vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 15, 20, 30]);
    // Verify PBR alignment with sorted entries.
    let idx_15 = ids.iter().position(|&id| id == 15).unwrap();
    let idx_20 = ids.iter().position(|&id| id == 20).unwrap();
    let idx_4 = ids.iter().position(|&id| id == 4).unwrap();
    assert_eq!(sm.pbr[idx_15].set.as_ref().map(SetName::as_str), Some("Rock030"));
    assert!((sm.pbr[idx_20].f0 - 0.08).abs() < 1e-12);
    assert!((sm.pbr[idx_20].metallic - 0.15).abs() < 1e-12);
    assert_eq!(sm.pbr[idx_4].set, None);

    let rows = ed.rows();
    let row_15 = rows.iter().find(|r| r.id == 15).unwrap();
    assert!(!row_15.uses_fallback);
    assert!(row_15.modified);
    assert_eq!(row_15.set.as_deref(), Some("Rock030"));
    assert!((row_15.roughness - 0.65).abs() < 1e-12);
    let row_1 = rows.iter().find(|r| r.id == 1).unwrap();
    assert!(!row_1.modified);

    // Invalid mutations must return Err and leave state completely unchanged.
    let snapshot_file = ed.file().clone();
    let snapshot_dirty = ed.is_dirty();

    assert!(ed.set_roughness(4, 0.019).is_err());
    assert!(ed.set_roughness(4, 1.01).is_err());
    assert!(ed.set_roughness(4, f64::NAN).is_err());
    assert!(ed.set_albedo(4, [1.05, 0.2, 0.2]).is_err());
    assert!(ed.set_albedo(4, [-0.01, 0.2, 0.2]).is_err());
    assert!(ed.set_albedo(4, [f64::NAN, 0.2, 0.2]).is_err());
    assert!(ed.set_f0(4, -0.1).is_err());
    assert!(ed.set_f0(4, 1.2).is_err());
    assert!(ed.set_f0(4, f64::INFINITY).is_err());
    assert!(ed.set_metallic(4, -0.01).is_err());
    assert!(ed.set_metallic(4, 1.5).is_err());
    assert!(ed.set_metallic(4, f64::NAN).is_err());
    assert!(ed.set_texture_set(4, Some("")).is_err());
    assert!(ed.set_texture_set(4, Some("Rock 030")).is_err());
    assert!(ed.set_texture_set(4, Some("Rock/030")).is_err());
    assert!(ed.set_texture_set(4, Some(&"A".repeat(33))).is_err());
    assert!(ed.set_albedo(0, [0.5, 0.5, 0.5]).is_err());
    assert!(ed.set_fallback([0.5, 0.5, 0.5], 0.01, MaterialPbr::default()).is_err());
    assert!(ed.set_fallback([1.5, 0.5, 0.5], 0.5, MaterialPbr::default()).is_err());

    assert_eq!(ed.file(), &snapshot_file);
    assert_eq!(ed.is_dirty(), snapshot_dirty);
}

// spec: LOOK-015, LOOK-016
#[test]
fn material_look_editor_resets_sync_capacity_and_atomic_save() {
    let mut table = SurfaceMaterialTable::earth();
    table.materials.push((12, "slate".to_string()));
    let mut ed = MaterialLookEditor::new(BodyId(0), table.clone(), LookFile::empty(), vec![], None);

    // Edit an existing material (4) and a fallback-backed material (12).
    ed.set_albedo(4, [0.15, 0.25, 0.10]).unwrap();
    ed.set_roughness(12, 0.45).unwrap();
    assert!(ed.is_dirty());
    assert!(!ed.rows().iter().find(|r| r.id == 12).unwrap().uses_fallback);

    // Resetting material 12 removes its explicit entry (returns to fallback); material 4 remains dirty.
    ed.reset_material(12);
    assert!(ed.is_dirty());
    let row_12 = ed.rows().into_iter().find(|r| r.id == 12).unwrap();
    assert!(row_12.uses_fallback);
    assert!(!row_12.modified);
    assert!(ed.rows().iter().find(|r| r.id == 4).unwrap().modified);

    // Resetting material 4 restores full equality with baseline and clears dirty.
    ed.reset_material(4);
    assert!(!ed.is_dirty());
    assert!(ed.rows().iter().all(|r| !r.modified));

    // `set_on`, `set_fallback`, and `reset_all`.
    ed.set_on(false);
    assert!(!ed.on());
    assert!(ed.is_dirty());
    let custom_fb_pbr = MaterialPbr { set: SetName::new("Rock030"), f0: 0.06, metallic: 0.1 };
    ed.set_fallback([0.22, 0.21, 0.20], 0.72, custom_fb_pbr).unwrap();
    assert_eq!(ed.fallback(), ([0.22, 0.21, 0.20], 0.72, custom_fb_pbr));
    ed.reset_all();
    assert!(!ed.is_dirty());
    assert!(ed.on());

    // `save()` without a save_path returns a clear error.
    assert!(ed.save().is_err());

    // Edit and round-trip via `to_toml()` + `parse_look()` + atomic `save_to()`.
    ed.set_albedo(4, [0.14, 0.22, 0.08]).unwrap();
    ed.set_f0(4, 0.05).unwrap();
    ed.set_metallic(12, 0.25).unwrap();
    ed.set_texture_set(12, Some("Rock030")).unwrap();

    let toml_text = ed.to_toml();
    let parsed = parse_look(&toml_text).expect("canonical to_toml must parse cleanly");
    assert_eq!(&parsed, ed.file());

    let dir = unique_test_dir("material_look_save");
    let nested_path = dir.join("nested").join("world.look.toml");
    let saved = ed.save_to(&nested_path).expect("atomic save_to succeeds");
    assert_eq!(saved, nested_path);
    assert!(!ed.is_dirty());
    assert_eq!(ed.save_path(), Some(nested_path.as_path()));

    let on_disk = std::fs::read_to_string(&nested_path).expect("read saved look file");
    assert_eq!(parse_look(&on_disk).expect("disk look file parses"), *ed.file());

    // Ensure no temp files remain in the save directory.
    let leftover_temps: Vec<_> = std::fs::read_dir(nested_path.parent().unwrap())
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
        .collect();
    assert!(leftover_temps.is_empty(), "no leftover temp files expected: {leftover_temps:?}");

    // Follow-up edit + `save()` using the remembered `save_path`.
    ed.set_roughness(4, 0.55).unwrap();
    assert!(ed.is_dirty());
    let saved_again = ed.save().expect("save to remembered path succeeds");
    assert_eq!(saved_again, nested_path);
    assert!(!ed.is_dirty());

    // `sync_external` replaces baseline & current and clears dirty.
    ed.set_roughness(4, 0.90).unwrap();
    assert!(ed.is_dirty());
    let mut external = LookFile::empty();
    let mut ext_params = LookParams::default();
    ext_params.surface_material.on = false;
    external.set_body(BodyId(0), ext_params).unwrap();
    ed.sync_external(external.clone());
    assert!(!ed.is_dirty());
    assert!(!ed.on());
    assert_eq!(ed.file(), &external);

    // Capacity cap (`SURFACE_APPEARANCES == 64`): filling all 64 slots succeeds, 65th is refused without mutating state.
    let mut full_sm = SurfaceMaterialLook {
        on: true,
        fallback: [0.18, 0.18, 0.18, 0.8],
        count: SURFACE_APPEARANCES,
        entries: [(0, [0.0; 4]); SURFACE_APPEARANCES],
        fallback_pbr: MaterialPbr::default(),
        pbr: [MaterialPbr::default(); SURFACE_APPEARANCES],
    };
    for i in 0..SURFACE_APPEARANCES {
        full_sm.entries[i] = ((i as u16) + 1, [0.2, 0.2, 0.2, 0.7]);
    }
    let full_params = LookParams { surface_material: full_sm, ..LookParams::default() };
    let mut full_file = LookFile::empty();
    full_file.set_body(BodyId(0), full_params).unwrap();
    let mut cap_ed = MaterialLookEditor::new(BodyId(0), table, full_file.clone(), vec![], None);
    assert!(cap_ed.set_albedo(100, [0.5, 0.5, 0.5]).is_err());
    assert_eq!(cap_ed.file(), &full_file);
    assert!(!cap_ed.is_dirty());

    let _ = std::fs::remove_dir_all(&dir);
}
