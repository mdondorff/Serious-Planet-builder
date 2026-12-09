//! The endpoint views of the ground shading (REND-075, TEST-216) at tier A: the views are appended to `ShadeView` (the indices of the others stay), their names parse, and the false colours are what the requirement says.

use planet_frame::look::shading::{
    endpoint_view_colour, terrain_radiance, AlbedoParams, ShadeView, FOOTPRINT_VIEW_DECADES, FOOTPRINT_VIEW_START_M, MATERIAL_VIEW_COLOURS,
};

// spec: REND-075, TEST-216
#[test]
fn the_endpoint_views_are_appended_and_the_indices_of_the_others_do_not_move() {
    let old = ["lit", "albedo", "lighting", "temperature", "precipitation", "shadow", "soil", "moisture", "insolation", "fill", "erosion"];
    for (k, name) in old.iter().enumerate() {
        assert_eq!(ShadeView::parse(name).map(ShadeView::index), Some(k as u32), "the view {name} keeps its shader index");
    }
    for (k, name) in ["material", "normal", "footprint"].iter().enumerate() {
        assert_eq!(ShadeView::parse(name).map(ShadeView::index), Some(11 + k as u32), "the view {name} is appended at {}", 11 + k);
    }
    // The surface material views (REND-080) are appended after them, so the indices above stay.
    for (k, name) in ["surface-material", "surface-weights"].iter().enumerate() {
        assert_eq!(ShadeView::parse(name).map(ShadeView::index), Some(14 + k as u32), "the view {name} is appended at {}", 14 + k);
    }
    assert_eq!(ShadeView::ALL.len(), 16);
}

// spec: REND-075, TEST-216
#[test]
fn the_material_view_shows_the_dominant_material_the_first_of_equal_weights_and_black_where_none_is_on() {
    for k in 0..6 {
        let mut w = [0.1; 6];
        w[k] = 0.5;
        assert_eq!(endpoint_view_colour(ShadeView::Material, w, [0.0, 0.0, 1.0], 1.0), MATERIAL_VIEW_COLOURS[k], "material {k} dominates");
    }
    assert_eq!(
        endpoint_view_colour(ShadeView::Material, [0.3, 0.3, 0.1, 0.1, 0.1, 0.1], [0.0; 3], 1.0),
        MATERIAL_VIEW_COLOURS[0],
        "the first of equal weights wins"
    );
    assert_eq!(endpoint_view_colour(ShadeView::Material, [0.0, 0.2, 0.2, 0.0, 0.0, 0.0], [0.0; 3], 1.0), MATERIAL_VIEW_COLOURS[1]);
    assert_eq!(endpoint_view_colour(ShadeView::Material, [0.0; 6], [0.0; 3], 1.0), [0.0; 3], "no material, no colour");
    for (a, one) in MATERIAL_VIEW_COLOURS.iter().enumerate() {
        for other in &MATERIAL_VIEW_COLOURS[a + 1..] {
            assert_ne!(one, other, "two materials share a colour");
        }
    }
}

// spec: REND-075, TEST-216
#[test]
fn the_normal_view_is_the_unit_normal_halved_and_shifted_and_the_footprint_view_runs_from_one_millimetre_to_one_kilometre() {
    let n = endpoint_view_colour(ShadeView::ShadingNormal, [0.0; 6], [0.0, 0.0, 2.0], 1.0);
    assert_eq!(n, [0.5, 0.5, 1.0], "a normal along +z, whatever its length");
    let n = endpoint_view_colour(ShadeView::ShadingNormal, [0.0; 6], [-3.0, 0.0, 0.0], 1.0);
    assert_eq!(n, [0.0, 0.5, 0.5]);
    let at = |f: f64| endpoint_view_colour(ShadeView::Footprint, [0.0; 6], [0.0, 0.0, 1.0], f);
    let (lo, hi) = (at(FOOTPRINT_VIEW_START_M), at(FOOTPRINT_VIEW_START_M * libm::pow(10.0, FOOTPRINT_VIEW_DECADES)));
    assert_eq!(lo, [0.05, 0.10, 0.45], "1 mm is the dark blue end");
    for k in 0..3 {
        assert!((hi[k] - [0.95, 0.90, 0.20][k]).abs() < 1e-9, "1 km is the yellow end");
    }
    assert_eq!(at(0.0), lo, "a zero footprint clamps to the start");
    assert_eq!(at(1.0e9), hi, "a footprint over the end clamps to it");
    // one decade in, a sixth of the way
    let mid = at(FOOTPRINT_VIEW_START_M * 10.0);
    for k in 0..3 {
        let want = lo[k] + (hi[k] - lo[k]) / FOOTPRINT_VIEW_DECADES;
        assert!((mid[k] - want).abs() < 1e-9, "a decade is a sixth of the scale: {mid:?}");
    }
}

// spec: REND-075, TEST-216
#[test]
fn the_cpu_reference_of_the_radiance_gives_the_endpoint_views_their_neutral_colour() {
    // the weights and the footprint are the ground detail's: the reference has none (no material), so it shows black for the material view and the normal it was given for the normal view
    let table = AlbedoParams::EARTH;
    let up = [0.0, 0.0, 1.0];
    let m = terrain_radiance(&table, ShadeView::Material, up, up, 10.0, 500.0, 100.0, [0.0, 0.0, 1.0]);
    assert_eq!(m, [0.0; 3]);
    let n = terrain_radiance(&table, ShadeView::ShadingNormal, up, up, 10.0, 500.0, 100.0, [0.0, 0.0, 1.0]);
    for k in 0..3 {
        assert!((n[k] - [0.5, 0.5, 1.0][k] / core::f64::consts::PI).abs() < 1e-12);
    }
}
