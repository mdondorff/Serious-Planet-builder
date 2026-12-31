//! REND-097: the rain map part of a lit plan: the word of a node, the text and what makes two parts equal.

use planet_core::{Face, TileId};
use planet_frame::rain_map::{RainMapPart, RAIN_WORD_READ};
use planet_generators::rain_map::RainMap;
use std::sync::Arc;

fn part(stale: &[u32]) -> RainMapPart {
    let map = Arc::new(RainMap::from_codes(4, vec![0x4000; 6 * 25]).unwrap());
    RainMapPart { stale: stale.to_vec(), ..RainMapPart::new(&map) }
}

fn id(face: u8, level: u8, x: u32, y: u32) -> TileId {
    TileId::new(Face(face), level, x, y).unwrap()
}

// spec: REND-097
#[test]
fn a_nodes_word_holds_its_tile_and_the_size_of_the_map_and_is_0_for_a_tile_that_reads_its_own_rain() {
    let p = part(&[3, 7]);
    let w = p.word(0, id(5, 5, 31, 17), 512);
    assert_eq!((w & 31, (w >> 5) & 31, (w >> 10) & 7, (w >> 13) & 7, (w >> 17) & 511), (31, 17, 5, 5, 511));
    assert_eq!(w & RAIN_WORD_READ, RAIN_WORD_READ);
    assert_eq!(w >> 26, 0);
    assert_eq!(p.word(1, id(0, 0, 0, 0), 1), RAIN_WORD_READ, "a map of one cell and the root tile of face 0");
    assert_eq!(p.word(0, id(5, 6, 31, 17), 512), 0, "finer than the map's levels");
    assert_eq!([2, 3, 7, 8].map(|n| p.word(n, id(1, 3, 2, 2), 512) == 0), [false, true, true, false], "the stale nodes read their own");
}

// spec: REND-097
#[test]
fn the_part_round_trips_through_its_text_without_the_map_and_is_equal_by_its_key_and_its_stale_nodes() {
    for stale in [&[][..], &[0], &[3, 7, 40]] {
        let p = part(stale);
        let text = p.to_text();
        let tokens: Vec<&str> = text.split_whitespace().collect();
        assert_eq!(tokens[0], "rain");
        let back = RainMapPart::from_tokens(&tokens[1..]).unwrap();
        assert_eq!(back, p);
        assert!(back.map.is_none(), "the text names the map, the renderer holds it");
    }
    assert_ne!(part(&[1]), part(&[]));
    for bad in [&[][..], &["xyz"], &["00ff", "two"], &["00ff", "4", "4"], &["00ff", "4", "2"]] {
        assert!(RainMapPart::from_tokens(bad).unwrap_err().starts_with("rain:"), "{bad:?}");
    }
}

// spec: REND-097, REND-009
#[test]
fn a_plans_text_has_the_rain_line_only_with_the_part_and_its_hash_names_the_map() {
    let camera = planet_frame::Camera::looking_at_centre(
        planet_core::PlanetFixed(planet_core::Vec3::new(1.2e7, 0.0, 0.0)),
        planet_core::Vec3::new(0.0, 0.0, 1.0),
        1.0,
        1.0,
        1.0,
    );
    let lit = planet_frame::viewer::viewer_lit_plan(&planet_frame::look::file::LookParams::default(), 6.371e6, 0.0, true, false).unwrap();
    let without = planet_frame::viewer::lit_warm_plan(camera, (64, 64), 16, lit);
    assert_eq!(without.rain, None);
    assert!(!without.to_text().lines().any(|l| l.starts_with("rain")));
    let mut with = without.clone();
    with.rain = Some(part(&[]));
    let back = planet_frame::TerrainPlan::from_text(&with.to_text()).unwrap();
    assert_eq!(back.rain, with.rain);
    let mut other = with.clone();
    other.rain.as_mut().unwrap().key ^= 1;
    assert!(with.plan_hash() != without.plan_hash() && other.plan_hash() != with.plan_hash());
}
