//! Tier A: the surface material part of the plan (REND-080, TEST-226): the table packed for the uniform and refused beyond its room, the node words (rule,
//! water and level slot), the break-up anchor against the CPU break-up's own cells, the fragment's offset formula against f64, and the text form.

use planet_core::Vec3;
use planet_frame::surface_material::{
    build_part, material_anchor, pack_table, rule_word, SurfaceMaterialPart, GPU_LEVELS, GPU_RESPONSES, MATERIAL_TABLE_BYTES,
    NODE_LEVEL_SHIFT, NODE_RULE_MASK, NODE_SEA_BIT,
};
use planet_world_def::surface_material::{Entry, Response, SurfaceMaterialTable};

fn word_at(bytes: &[u8], vec4: usize, lane: usize) -> u32 {
    let at = 16 * vec4 + 4 * lane;
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

fn grey(n: usize) -> Vec<[f32; 4]> {
    (0..n).map(|k| [0.1 * k as f32, 0.2, 0.3, 0.5]).collect()
}

// spec: REND-080, TEST-226
#[test]
fn the_table_is_packed_for_the_uniform_and_a_table_beyond_the_room_is_refused_naming_the_counts() {
    let t = SurfaceMaterialTable::earth();
    let app = grey(t.materials.len());
    let (bytes, slots) = pack_table(&t, &app, true).unwrap();
    assert_eq!(bytes.len(), MATERIAL_TABLE_BYTES);
    let entries = t.substrates.len() + t.overlays.len();
    assert_eq!(
        [word_at(&bytes, 0, 0), word_at(&bytes, 0, 1), word_at(&bytes, 0, 3)],
        [entries as u32, t.materials.len() as u32, t.rules.len() as u32]
    );
    let fallback = t.materials.iter().position(|(m, _)| *m == t.fallback).unwrap() as u32;
    assert_eq!(word_at(&bytes, 0, 2), fallback, "the fallback by its slot");
    assert_eq!(word_at(&bytes, 1, 0), 1, "on");
    assert_eq!(word_at(&pack_table(&t, &app, false).unwrap().0, 1, 0), 0, "off");
    // The first entry: its material's slot, its first response, its count, a substrate.
    let e0 = &t.substrates[0];
    let slot0 = t.materials.iter().position(|(m, _)| *m == e0.material).unwrap() as u32;
    assert_eq!(
        [word_at(&bytes, 2, 0), word_at(&bytes, 2, 1), word_at(&bytes, 2, 2), word_at(&bytes, 2, 3)],
        [slot0, 0, e0.responses.len() as u32, 0]
    );
    // The rule slots name the surface types in the rules' order; a type with no rule is none.
    assert_eq!(slots, t.rules.keys().copied().collect::<Vec<_>>());
    assert_eq!(rule_word(&slots, Some(slots[2])), 3);
    assert_eq!(rule_word(&slots, None), 0);
    assert_eq!(rule_word(&slots, Some(9_999)), 0, "a surface type the table has no rule for");
    // Beyond the room: 129 responses.
    let mut big = t.clone();
    let r = Response { channel: 0, at: [0.0, 0.1, 0.9, 1.0], breakup: 0.0 };
    big.substrates = (0..9).map(|_| Entry { material: 1, responses: vec![r; 15] }).collect();
    let n: usize = big.substrates.iter().chain(&big.overlays).map(|e| e.responses.len()).sum();
    assert!(n > GPU_RESPONSES);
    let e = pack_table(&big, &app, true).unwrap_err();
    assert!(e.contains(&format!("{n} responses")) && e.contains("REND-080"), "{e}");
    assert!(pack_table(&t, &app[1..], true).unwrap_err().contains("appearances"));
}

// spec: REND-080, REND-092, TEST-226
#[test]
fn a_node_word_holds_its_rule_and_a_sea_node_its_level_slot_and_levels_past_the_room_draw_no_sea() {
    let t = SurfaceMaterialTable::earth();
    let app = grey(t.materials.len());
    let (_, slots) = pack_table(&t, &app, false).unwrap();
    let types = [None, Some(slots[0]), Some(slots[1]), None];
    let levels = [Some(0.0f32), None, Some(312.5), Some(0.0)];
    let (part, dropped) = build_part(&t, &app, false, 6.371e6, &types, &levels).unwrap();
    assert_eq!(dropped, 0);
    assert_eq!(part.node_words[0], NODE_SEA_BIT, "the sea: level slot 0, no rule");
    assert_eq!(part.node_words[1], 1, "a rule, no water");
    assert_eq!(part.node_words[2], 2 | NODE_SEA_BIT | (1 << NODE_LEVEL_SHIFT), "a second sea level: its own slot");
    assert_eq!(part.node_words[3], NODE_SEA_BIT, "an equal level shares the slot");
    assert!(part.node_words.iter().all(|w| w & NODE_RULE_MASK <= 16));
    // The levels sit in the uniform's last 64 vec4, by slot.
    // The encoded trapezoids (one vec4 a response) follow the levels, then REND-091's per-slot and per-set regions.
    let levels0 = planet_frame::surface_material::SLOT_AUX_VEC4 - planet_frame::surface_material::GPU_RESPONSES - GPU_LEVELS / 4;
    assert_eq!(f32::from_bits(word_at(&part.table, levels0, 1)), 312.5);
    // 300 distinct levels: the first 256 take slots, the rest draw no liquid and are counted.
    let many: Vec<Option<f32>> = (0..300).map(|k| Some(k as f32)).collect();
    let (p, dropped) = build_part(&t, &app, true, 6.371e6, &vec![None; 300], &many).unwrap();
    assert_eq!(dropped, 300 - GPU_LEVELS);
    assert_eq!(p.levels_dropped as usize, dropped, "the plan's diagnostic counts them");
    let text = p.to_text();
    let lines: Vec<Vec<&str>> = text.lines().map(|l| l.split_whitespace().collect()).collect();
    assert!(lines.iter().any(|l| l.as_slice() == ["smatd", "44"]), "the text carries the count");
    assert_eq!(SurfaceMaterialPart::from_lines(&lines, 300).unwrap(), p);
    assert_eq!(p.node_words[255], NODE_SEA_BIT | (255 << NODE_LEVEL_SHIFT));
    assert_eq!(p.node_words[256], 0, "past the room: no water bit, never another node's level");
    assert!(build_part(&t, &app, true, 6.371e6, &[None], &[]).is_err(), "one level per node");
    assert!(build_part(&t, &app, true, f64::NAN, &[None], &[None]).is_err());
    assert!(build_part(&t, &app, true, 7.0e7, &[None], &[None]).unwrap_err().contains("GEN-222"), "a body beyond the break-up's cells");
    assert!(build_part(&t, &app, true, 6.371e6, &[None], &[Some(f32::NAN)]).unwrap_err().contains("finite"));
    let (p, _) = build_part(&t, &app, true, 6.371e6, &[None, None], &[Some(-0.0), Some(0.0)]).unwrap();
    assert_eq!(p.node_words, vec![NODE_SEA_BIT; 2], "-0 and +0 share a slot");
}

// spec: REND-080, GEN-222, TEST-226
#[test]
fn the_anchor_cells_are_the_cpu_break_ups_own_cells_and_the_fractions_round_once() {
    for radius in [1.737e6, 6.371e6] {
        let mut s = 0x9e37_79b9_7f4a_7c15u64;
        let mut next = || {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            (s >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0
        };
        for k in 0..2_000 {
            let d = Vec3::new(next(), next(), next()).normalized();
            let h0 = [-11_000.0, 0.0, 8_848.0][k % 3];
            let o = d * (radius + h0);
            let (cells, frac, rho) = material_anchor([o.x, o.y, o.z], radius);
            // The CPU break-up's cells and fractions of the same direction (GEN-222: `32 R d`), from the normalised origin.
            let u = Vec3::new(o.x, o.y, o.z).normalized();
            let q = [u.x * radius * 32.0, u.y * radius * 32.0, u.z * radius * 32.0];
            for a in 0..3 {
                assert_eq!(i64::from(cells[a]), libm::floor(q[a]) as i64, "{d:?} axis {a}");
                let f = q[a] - libm::floor(q[a]);
                assert!((f64::from(frac[a]) - f).abs() <= 6e-8, "one rounding of the fraction: {} against {f}", frac[a]);
            }
            assert_eq!(rho, (radius / (radius + h0)) as f32);
        }
    }
}

/// The shader's offset (WGSL `material_offset`) in f32 with the same operations: `32 R (u - u0)` from tile-local numbers.
fn offset_f32(up0: [f32; 3], k: f32, rho: f32, l: [f32; 3]) -> [f32; 3] {
    let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let lu = dot(l, up0);
    let ll = dot(l, l);
    let s = (1.0 + 2.0 * k * lu + k * k * ll).sqrt();
    let r_delta = 2.0 * rho * lu + rho * k * ll;
    let a = -r_delta / (s * (1.0 + s));
    [0, 1, 2].map(|i| 32.0 * (up0[i] * a + l[i] * (rho / s)))
}

// spec: REND-080, TEST-226
#[test]
fn the_fragment_offset_formula_is_within_two_hundredths_of_a_cell_of_f64_at_two_kilometres() {
    let mut worst = 0.0f64;
    for radius in [1.737e6, 6.371e6] {
        for (k, lat) in [0.3f64, 37.0, -61.0, 89.9].iter().enumerate() {
            let lon = 17.0 + 40.0 * k as f64;
            let (la, lo) = (lat.to_radians(), lon.to_radians());
            let d = Vec3::new(libm::cos(la) * libm::cos(lo), libm::cos(la) * libm::sin(lo), libm::sin(la));
            for h0 in [-11_000.0, 0.0, 8_848.0] {
                let o = d * (radius + h0);
                let len = libm::sqrt(o.x * o.x + o.y * o.y + o.z * o.z);
                let (_, _, rho) = material_anchor([o.x, o.y, o.z], radius);
                let up0 = [(o.x / len) as f32, (o.y / len) as f32, (o.z / len) as f32];
                let inv = (1.0 / len) as f32;
                for l in [[2_000.0, 0.0, 0.0], [0.0, -2_000.0, 0.0], [700.0, 1_300.0, -900.0], [0.0, 0.0, 2_000.0], [0.5, -0.25, 0.125]] {
                    let l64 = Vec3::new(l[0], l[1], l[2]);
                    let p = o + l64;
                    let u = p.normalized();
                    let exact = [(u.x - d.x) * radius * 32.0, (u.y - d.y) * radius * 32.0, (u.z - d.z) * radius * 32.0];
                    let got = offset_f32(up0, inv, rho, l.map(|v| v as f32));
                    for a in 0..3 {
                        worst = worst.max((f64::from(got[a]) - exact[a]).abs());
                    }
                }
            }
        }
    }
    // At 2 km the offset is 64,000 cells, where an f32 step is 3.9e-3 cells; the formula rounds about five times at that magnitude (TEST-226).
    assert!(worst <= 2e-2, "the offset is {worst} cells off f64 (bound 2e-2 cells, TEST-226)");
}

// spec: REND-080, TEST-226
#[test]
fn the_part_reads_back_from_its_text_and_a_table_of_the_wrong_size_is_refused() {
    let t = SurfaceMaterialTable::earth();
    let app = grey(t.materials.len());
    let (part, _) =
        build_part(&t, &app, true, 6.371e6, &[None, Some(t.rules.keys().copied().next().unwrap()), None], &[None, Some(-3.5), None])
            .unwrap();
    let text = part.to_text();
    let lines: Vec<Vec<&str>> = text.lines().map(|l| l.split_whitespace().collect()).collect();
    assert_eq!(SurfaceMaterialPart::from_lines(&lines, 3).unwrap(), part);
    assert_eq!(lines.len(), 2, "only the node with a word other than 0 has a line");
    let short = format!("smat {:016x} 00", 6.371e6f64.to_bits());
    let lines: Vec<Vec<&str>> = short.lines().map(|l| l.split_whitespace().collect()).collect();
    assert!(SurfaceMaterialPart::from_lines(&lines, 3).unwrap_err().contains("hex digits"));
}

// spec: REND-091, TEST-232
#[test]
fn the_parts_texture_sets_read_back_from_its_text_with_a_material_without_a_set() {
    let t = SurfaceMaterialTable::earth();
    let app = grey(t.materials.len());
    let (mut part, _) = build_part(&t, &app, true, 6.371e6, &[None], &[None]).unwrap();
    part.pbr = vec![(Some("Grass004".to_string()), 0.04, 0.0), (None, 0.02, 0.0), (Some("Rock030".to_string()), 0.045, 0.25)];
    let text = part.to_text();
    let lines: Vec<Vec<&str>> = text.lines().map(|l| l.split_whitespace().collect()).collect();
    assert_eq!(SurfaceMaterialPart::from_lines(&lines, 1).unwrap(), part);
    assert_eq!(lines.iter().filter(|l| l[0] == "smats").count(), 3, "one smats line per slot");
}

// spec: REND-080, TEST-226
#[test]
fn every_preset_table_meets_the_ramp_width_of_the_weight_bound() {
    // REND-080's weight bound of 1e-4 holds on a table whose every ramp is at least 1/64 of its larger corner's magnitude wide; a new preset that breaks it
    // fails here instead of loosening the bound silently.
    // One entry per preset of WDEF-021 (a new preset is one more entry).
    #[allow(clippy::single_element_loop)]
    for (name, t) in [("earth", SurfaceMaterialTable::earth())] {
        assert_eq!(planet_frame::surface_material::ramp_width_refusal(&t), None, "the {name} preset");
    }
    // A ramp narrower than that is named.
    let mut narrow = SurfaceMaterialTable::earth();
    narrow.substrates[0].responses[0].at = [5_000.3, 5_000.8, f64::INFINITY, f64::INFINITY];
    let why = planet_frame::surface_material::ramp_width_refusal(&narrow).expect("a narrow ramp");
    assert!(why.contains("5000.3") && why.contains("1/64"), "{why}");
}
