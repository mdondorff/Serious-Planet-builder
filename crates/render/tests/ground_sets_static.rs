//! TEST-232 (S-GroundTex-5 E1, REND-091), tier A: the product pipelines' sources hold none of REND-091's code (the static check of TEST-226's off
//! path), and the plan's set names resolve against the bound pack into the uniform's regions, a name the pack lacks refused naming it.

use planet_frame::surface_material::{build_part, SurfaceMaterialTable, NO_LAYER, SET_AUX_VEC4, SLOT_AUX_VEC4};
use planet_render::groundpack::PackSet;

// spec: TEST-232
#[test]
fn the_product_sources_hold_none_of_rend_091s_code() {
    for (name, source, ground_sets) in planet_render::terrain::ground_sets_sources(32) {
        for symbol in ["fn ground_sets(", "fn m2_nr(", "albedo_height", "fn ground_detail_full("] {
            assert_eq!(source.contains(symbol), ground_sets, "{name}: {symbol}");
        }
    }
}

fn set(name: &str, period_u: i32, bedded: bool) -> PackSet {
    PackSet {
        name: name.to_string(),
        period_m: f64::from(period_u) / 32.0,
        period_u,
        bedded,
        mean_roughness: 0.6,
        mean_luminance: 0.25,
        mean_g: 0.9,
    }
}

fn f(t: &[u8], vec4: usize, lane: usize) -> f32 {
    let o = 16 * vec4 + 4 * lane;
    f32::from_le_bytes(t[o..o + 4].try_into().unwrap())
}

// spec: REND-091, TEST-232
#[test]
fn the_plans_set_names_resolve_against_the_pack_and_a_name_it_lacks_is_refused() {
    let t = SurfaceMaterialTable::earth();
    let app: Vec<[f32; 4]> = (0..t.materials.len()).map(|_| [0.5, 0.5, 0.5, 0.5]).collect();
    let (mut part, _) = build_part(&t, &app, true, 6.371e6, &[None], &[None]).unwrap();
    part.pbr = vec![(Some("Rock030".to_string()), 0.045, 0.25), (None, 0.02, 0.0), (Some("Grass004".to_string()), 0.04, 0.0)];
    let pack = (64u32, vec![set("Grass004", 90, false), set("Rock030", 60, true)]);
    let table = planet_render::terrain::ground_sets_table(&part, &pack).unwrap();
    assert_eq!(u32::from_le_bytes(table[20..24].try_into().unwrap()), 64, "flags.y holds the pack's size");
    assert_eq!([f(&table, SLOT_AUX_VEC4, 2), f(&table, SLOT_AUX_VEC4 + 1, 2), f(&table, SLOT_AUX_VEC4 + 2, 2)], [1.0, NO_LAYER, 0.0]);
    assert_eq!([f(&table, SLOT_AUX_VEC4, 0), f(&table, SLOT_AUX_VEC4, 1)], [0.045, 0.25]);
    assert_eq!([f(&table, SET_AUX_VEC4 + 1, 0), f(&table, SET_AUX_VEC4 + 1, 1)], [0.25, 0.6]);
    part.pbr[0].0 = Some("Sand001".to_string());
    let e = planet_render::terrain::ground_sets_table(&part, &pack).unwrap_err();
    assert!(e.contains("\"Sand001\"") && e.contains("Grass004, Rock030"), "{e}");
}
