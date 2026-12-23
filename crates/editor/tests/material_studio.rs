//! Tier A unit tests for World Authoring O2 (`planet_editor::material_studio` + `MaterialLookEditor` CRUD/history helpers).

use planet_editor::material_look::MaterialLookEditor;
use planet_editor::material_studio::{
    add_material, clone_material, delete_material, drag_response_corner, drag_trapezoid_corner, linear_channel_to_srgb,
    linear_rgb_to_srgb_u8, material_role, region_overrides_for_material, rename_material, set_fallback_material, slope_cos_to_deg,
    slope_deg_to_cos, srgb_channel_to_linear, srgb_u8_to_linear_rgb, sweep_1d_slope_deg, trapezoid_cos_to_deg, trapezoid_deg_to_cos,
    trapezoid_handle_coords, MaterialHistory, MaterialRole, MaterialSnapshot, SLOPE_COS_CHANNEL,
};
use planet_frame::look::file::LookFile;
use planet_world_def::surface_material::SurfaceMaterialTable;
use planet_world_def::BodyId;

// spec: LOOK-015, CON-14
#[test]
fn srgb_u8_and_linear_rgb_round_trip_exactly_for_every_byte() {
    for b in 0u8..=255 {
        let lin = srgb_u8_to_linear_rgb([b, b, b]);
        assert!(lin.iter().all(|v| v.is_finite() && (0.0..=1.0).contains(v)));
        let back = linear_rgb_to_srgb_u8(lin);
        assert_eq!(back, [b, b, b], "exact 8-bit sRGB round-trip failed for {b}");
    }
    assert_eq!(linear_channel_to_srgb(0.0), 0.0);
    assert_eq!(linear_channel_to_srgb(1.0), 1.0);
    assert_eq!(srgb_channel_to_linear(0.0), 0.0);
    assert_eq!(srgb_channel_to_linear(1.0), 1.0);
    // Mid-gray 0.5 sRGB maps to ~0.214 linear (not 0.5).
    let mid_lin = srgb_channel_to_linear(0.5);
    assert!((mid_lin - 0.214_041).abs() < 1e-4, "expected ~0.214 linear, got {mid_lin}");
    assert!((linear_channel_to_srgb(mid_lin) - 0.5).abs() < 1e-12);
}

// spec: WDEF-021, CON-14
#[test]
fn slope_deg_and_slope_cos_trapezoids_round_trip_and_preserve_open_ends() {
    assert_eq!(slope_cos_to_deg(1.0), 0.0);
    assert_eq!(slope_cos_to_deg(0.0), 90.0);
    assert_eq!(slope_deg_to_cos(0.0), 1.0);
    assert_eq!(slope_deg_to_cos(90.0), 0.0);
    for deg in [0.0, 5.0, 15.0, 30.0, 45.0, 60.0, 75.0, 89.5, 90.0] {
        let back = slope_cos_to_deg(slope_deg_to_cos(deg));
        assert!((back - deg).abs() < 1e-11, "slope round-trip drift at {deg}: {back}");
    }

    // Grass: flat ground open on right in slope_cos -> open on left in slope_deg.
    let grass_cos = [0.80, 0.88, f64::INFINITY, f64::INFINITY];
    let grass_deg = trapezoid_cos_to_deg(grass_cos);
    assert!(grass_deg[0].is_infinite() && grass_deg[0].is_sign_negative());
    assert!(grass_deg[1].is_infinite() && grass_deg[1].is_sign_negative());
    assert!(grass_deg[2] < grass_deg[3] && grass_deg[2] > 28.0 && grass_deg[3] < 37.0);
    let grass_back = trapezoid_deg_to_cos(grass_deg);
    assert!((grass_back[0] - 0.80).abs() < 1e-12);
    assert!((grass_back[1] - 0.88).abs() < 1e-12);
    assert!(grass_back[2].is_infinite() && grass_back[2].is_sign_positive());
    assert!(grass_back[3].is_infinite() && grass_back[3].is_sign_positive());

    // Rock: steep cliffs open on left in slope_cos -> open on right in slope_deg.
    let rock_cos = [f64::NEG_INFINITY, f64::NEG_INFINITY, 0.70, 0.80];
    let rock_deg = trapezoid_cos_to_deg(rock_cos);
    assert!(rock_deg[0] < rock_deg[1] && rock_deg[0] > 36.0 && rock_deg[1] < 46.0);
    assert!(rock_deg[2].is_infinite() && rock_deg[2].is_sign_positive());
    assert!(rock_deg[3].is_infinite() && rock_deg[3].is_sign_positive());
    let rock_back = trapezoid_deg_to_cos(rock_deg);
    assert!(rock_back[0].is_infinite() && rock_back[0].is_sign_negative());
    assert!(rock_back[1].is_infinite() && rock_back[1].is_sign_negative());
    assert!((rock_back[2] - 0.70).abs() < 1e-12);
    assert!((rock_back[3] - 0.80).abs() < 1e-12);

    // Scree: 4 finite knees reverse monotonically and round-trip.
    let scree_cos = [0.70, 0.78, 0.84, 0.90];
    let scree_deg = trapezoid_cos_to_deg(scree_cos);
    assert!(scree_deg[0] < scree_deg[1] && scree_deg[1] < scree_deg[2] && scree_deg[2] < scree_deg[3]);
    let scree_back = trapezoid_deg_to_cos(scree_deg);
    for i in 0..4 {
        assert!((scree_back[i] - scree_cos[i]).abs() < 1e-12);
    }
}

// spec: WDEF-021
#[test]
fn drag_trapezoid_corner_clamps_monotonically_and_preserves_open_ends() {
    let at = [10.0, 20.0, 40.0, 50.0];
    let handles = trapezoid_handle_coords(at, 0.0, 90.0);
    assert_eq!(handles, [(10.0, 0.0, true), (20.0, 1.0, true), (40.0, 1.0, true), (50.0, 0.0, true)]);

    // Dragging corner 1 past corner 2 clamps at corner 2.
    assert_eq!(drag_trapezoid_corner(at, 1, 60.0, 0.0, 90.0), [10.0, 40.0, 40.0, 50.0]);
    // Dragging corner 1 below corner 0 clamps at corner 0.
    assert_eq!(drag_trapezoid_corner(at, 1, 2.0, 0.0, 90.0), [10.0, 10.0, 40.0, 50.0]);
    // Dragging corner 0 below plot lo clamps at lo.
    assert_eq!(drag_trapezoid_corner(at, 0, -5.0, 0.0, 90.0), [0.0, 20.0, 40.0, 50.0]);

    // Open-end corners are non-draggable and stay ±inf.
    let open = [f64::NEG_INFINITY, f64::NEG_INFINITY, 25.0, 40.0];
    let open_handles = trapezoid_handle_coords(open, 0.0, 90.0);
    assert!(!open_handles[0].2 && !open_handles[1].2 && open_handles[2].2 && open_handles[3].2);
    assert_eq!(drag_trapezoid_corner(open, 0, 15.0, 0.0, 90.0), open);
    assert_eq!(drag_trapezoid_corner(open, 2, 30.0, 0.0, 90.0), [f64::NEG_INFINITY, f64::NEG_INFINITY, 30.0, 40.0]);

    // Dragging a slope_cos response in degree space updates the matching slope_cos corner cleanly.
    let grass_cos = [0.80, 0.88, f64::INFINITY, f64::INFINITY];
    // Corner 2 in degree space is `acos(0.88) ≈ 28.36°`; drag it to `20.0°`.
    let updated_cos = drag_response_corner(SLOPE_COS_CHANNEL, grass_cos, 2, 20.0, 0.0, 90.0, true);
    assert!((updated_cos[0] - 0.80).abs() < 1e-12);
    assert!((updated_cos[1] - slope_deg_to_cos(20.0)).abs() < 1e-12);
    assert!(updated_cos[2].is_infinite() && updated_cos[2].is_sign_positive());
}

// spec: WDEF-021, LOOK-015
#[test]
fn material_crud_validates_fallback_guard_clones_and_prunes_rules() {
    let base = SurfaceMaterialTable::earth();
    assert_eq!(material_role(&base, base.fallback), Some(MaterialRole::Fallback));
    assert_eq!(material_role(&base, 1), Some(MaterialRole::Substrate));
    assert_eq!(material_role(&base, 8), Some(MaterialRole::Overlay));
    assert!(!region_overrides_for_material(&base, 1).is_empty(), "rock is scaled by rock region rule");

    // Add substrate & overlay.
    let (t1, moss_id) = add_material(&base, "moss", MaterialRole::Substrate).expect("add substrate");
    assert_eq!(material_role(&t1, moss_id), Some(MaterialRole::Substrate));
    assert!(t1.refusal().is_none());
    let (t2, frost_id) = add_material(&t1, "frost", MaterialRole::Overlay).expect("add overlay");
    assert_eq!(material_role(&t2, frost_id), Some(MaterialRole::Overlay));
    assert!(t2.refusal().is_none());
    assert!(add_material(&t2, "moss", MaterialRole::Substrate).is_err(), "duplicate name refused");
    assert!(add_material(&t2, "bad name!", MaterialRole::Substrate).is_err(), "invalid name refused");

    // Clone substrate (rock = 1) copies responses with unique name.
    let (t3, rock_copy_id) = clone_material(&t2, 1).expect("clone rock");
    assert_eq!(t3.name(rock_copy_id), Some("rock_copy"));
    assert_eq!(material_role(&t3, rock_copy_id), Some(MaterialRole::Substrate));
    let orig_rock = t3.substrates.iter().find(|e| e.material == 1).unwrap();
    let cloned_rock = t3.substrates.iter().find(|e| e.material == rock_copy_id).unwrap();
    assert_eq!(orig_rock.responses, cloned_rock.responses);

    // Rename & fallback reassignment.
    let t4 = rename_material(&t3, rock_copy_id, "granite").expect("rename");
    assert_eq!(t4.name(rock_copy_id), Some("granite"));
    assert!(delete_material(&t4, t4.fallback).is_err(), "deleting active fallback refused");
    let t5 = set_fallback_material(&t4, rock_copy_id).expect("reassign fallback");
    assert_eq!(t5.fallback, rock_copy_id);
    assert_eq!(material_role(&t5, rock_copy_id), Some(MaterialRole::Fallback));
    assert!(t5.refusal().is_none());

    // Deleting rock (id 1) removes it from materials, substrates, and region rule scales cleanly.
    let t6 = delete_material(&t5, 1).expect("delete rock");
    assert!(t6.name(1).is_none());
    assert!(region_overrides_for_material(&t6, 1).is_empty());
    assert!(t6.refusal().is_none());

    // Look editor appearance copy/remove/restore stay valid.
    let mut look = MaterialLookEditor::new(BodyId::PLANET, t3.clone(), LookFile::default(), Vec::new(), None);
    look.set_albedo(1, [0.4, 0.3, 0.2]).unwrap();
    look.set_roughness(1, 0.77).unwrap();
    look.copy_material_appearance(1, rock_copy_id).unwrap();
    let rows = look.rows();
    let copy_row = rows.iter().find(|r| r.id == rock_copy_id).unwrap();
    assert_eq!(copy_row.albedo, [0.4, 0.3, 0.2]);
    assert_eq!(copy_row.roughness, 0.77);
    look.remove_material_appearance(rock_copy_id);
    let copy_row_after = look.rows().into_iter().find(|r| r.id == rock_copy_id).unwrap();
    assert!(copy_row_after.uses_fallback);
}

// spec: WDEF-021, LOOK-015
#[test]
fn material_history_coalesces_drags_bounds_depth_and_restores_bit_exact_snapshots() {
    let mut hist = MaterialHistory::new(3);
    assert!(!hist.can_undo() && !hist.can_redo());

    let t0 = SurfaceMaterialTable::earth();
    let l0 = LookFile::default();
    let s0 = MaterialSnapshot { table: t0.clone(), look: l0.clone() };

    let (t1, id1) = add_material(&t0, "slate", MaterialRole::Substrate).unwrap();
    let s1 = MaterialSnapshot { table: t1.clone(), look: l0.clone() };
    hist.record(s0.clone());

    // Simulate a 3-frame coalesced drag with the same tag -> only 1 undo step recorded.
    let mut l_drag = MaterialLookEditor::new(BodyId::PLANET, t1.clone(), l0.clone(), Vec::new(), None);
    for step in 1..=3 {
        let before = MaterialSnapshot { table: t1.clone(), look: l_drag.file().clone() };
        hist.record_coalesced(before, 42);
        l_drag.set_roughness(id1, 0.2 * f64::from(step)).unwrap();
    }
    let s_after_drag = MaterialSnapshot { table: t1.clone(), look: l_drag.file().clone() };
    assert_eq!(hist.undo_len(), 2, "add + 1 coalesced drag = 2 undo steps");

    // Undo once restores pre-drag s1, undo twice restores s0.
    let u1 = hist.undo(s_after_drag.clone()).expect("undo drag");
    assert_eq!(u1, s1);
    let u2 = hist.undo(u1).expect("undo add");
    assert_eq!(u2, s0);
    assert!(!hist.can_undo());
    assert_eq!(hist.redo_len(), 2);

    // Redo restores s1 then s_after_drag bit-for-bit.
    let r1 = hist.redo(u2).expect("redo add");
    assert_eq!(r1, s1);
    let r2 = hist.redo(r1).expect("redo drag");
    assert_eq!(r2, s_after_drag);
    assert!(!hist.can_redo());

    // Capacity cap (3) evicts oldest snapshot.
    hist.record(s0.clone());
    hist.record(s1.clone());
    assert_eq!(hist.undo_len(), 3);
}

// spec: WDEF-021, GEN-221
#[test]
fn sweep_1d_slope_deg_maps_flat_grass_to_steep_rock_monotonically() {
    let table = SurfaceMaterialTable::earth();
    let mut drivers = [0.0; 11];
    drivers[0] = 1.0;
    drivers[1] = 200.0;
    drivers[3] = 15.0; // temperature_c
    drivers[4] = 950.0; // precipitation_mm (above sand 900, below forest 1000)
    drivers[10] = 0.5; // breakup neutral
    let sweep = sweep_1d_slope_deg(&table, [0.0, 90.0], 91, &drivers, None, 0.5).expect("slope_deg sweep");
    assert_eq!(sweep.x_values.first(), Some(&0.0));
    assert_eq!(sweep.x_values.last(), Some(&90.0));
    let rock = sweep.series.iter().find(|s| s.name == "rock").unwrap();
    let grass = sweep.series.iter().find(|s| s.name == "grass").unwrap();
    assert!(grass.weights[0] > 0.9, "flat 0 deg should be grass, got {}", grass.weights[0]);
    assert!(rock.weights[0] < 0.01, "flat 0 deg should not be rock, got {}", rock.weights[0]);
    assert!(rock.weights[60] > 0.9, "steep 60 deg should be rock, got {}", rock.weights[60]);
    assert!(grass.weights[60] < 0.01, "steep 60 deg should not be grass, got {}", grass.weights[60]);
}
