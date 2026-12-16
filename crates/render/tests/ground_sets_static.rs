//! TEST-232 (S-GroundTex-5 E1, REND-091), tier A: the product pipelines' sources hold none of REND-091's code (the static check of TEST-226's off
//! path), and the plan's set names resolve against the bound pack into the uniform's regions, a name the pack lacks refused naming it.

use planet_frame::surface_material::{build_part, SurfaceMaterialTable, NO_LAYER, SET_AUX2_VEC4, SET_AUX_VEC4, SLOT_AUX_VEC4};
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

// spec: REND-091, TEST-232
#[test]
fn both_lit_entries_shade_with_the_normal_material_lit_returns() {
    // Numerics review B2: the light takes M2's normal in the lit entry and in the lit entry with the atmosphere, so the light is formed after
    // `material_lit` in both; the climate albedo it forms again cancels against the multiplier's (S2).
    for (name, source, ground_sets) in planet_render::terrain::ground_sets_sources(32) {
        let (entry, shade) = if name.contains("atmosphere") {
            ("fn fs_lit_atmo_view(", "atm_shade_lit_parts(g.mode.x, g.albedo, gd.normal,")
        } else {
            ("fn fs_lit_view(", "shade_lit(g.mode.x, g.albedo, gd.normal,")
        };
        let body = &source[source.find(entry).unwrap_or_else(|| panic!("{name}: {entry}"))..];
        let ml = body.find("let ml = material_lit(").unwrap_or_else(|| panic!("{name}: material_lit"));
        let normal = body.find("gd.normal = ml.normal;").unwrap_or_else(|| panic!("{name}: the normal taken"));
        let lit = body.find(shade).unwrap_or_else(|| panic!("{name}: {shade}"));
        assert!(ml < normal && normal < lit, "{name}: the light is formed before material_lit's normal");
        if ground_sets {
            assert!(
                source.contains("return MaterialLit(gs.albedo / gbase, gs.rough, gs.normal, gs.diffuse / max(gs.gnorm, 1e-3));"),
                "{name}: the multiplier divides by the shaded normal's albedo and passes diffuse/gnorm separately"
            );
            if name.contains("atmosphere") {
                assert!(
                    source.contains("var amb = parts.amb * dm;") && source.contains("var dir = parts.dir * (dm * ml.diffuse);"),
                    "{name}: ambient takes no diffuse factor, direct takes ml.diffuse"
                );
            } else {
                assert!(
                    source.contains("let mul = select(ml.mul, ml.mul * ml.diffuse, g.mode.x == 0u);"),
                    "{name}: direct lit takes ml.diffuse, albedo view takes ml.mul"
                );
            }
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
        mean_height: 0.45,
        far_g: 0.72,
    }
}

struct SurfaceMaterialPartLike;

impl SurfaceMaterialPartLike {
    /// The part without its set names, as a plan text without `smats` lines reads back.
    fn bare(p: &planet_frame::surface_material::SurfaceMaterialPart) -> planet_frame::surface_material::SurfaceMaterialPart {
        let mut b = p.clone();
        b.pbr.clear();
        b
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
    assert_eq!([f(&table, SET_AUX2_VEC4 + 1, 0), f(&table, SET_AUX2_VEC4 + 1, 1)], [0.45, 0.72]);
    // The generated `sm_mean` bakes the layers of the uniform's table (numerics review B1): slot 0's layer 1 is a one-hot mask there, and the plan's
    // raw table (no layers written) holds none.
    let one_hot_1 = "vec4<f32>(0.0, 1.0, 0.0, 0.0)";
    assert!(planet_render::material::generated_sm_mean(&table).contains(one_hot_1), "the sets' table bakes slot 0's layer 1");
    assert!(!planet_render::material::generated_sm_mean(&part.table).contains(one_hot_1), "the raw table has no layers");
    assert_ne!(planet_render::material::sm_gen_key(&table), planet_render::material::sm_gen_key(&part.table));
    // A part with no set names (a plan text without `smats` lines): every slot adds to no layer (numerics review S3).
    let bare = SurfaceMaterialPartLike::bare(&part);
    let t2 = planet_render::terrain::ground_sets_table(&bare, &pack).unwrap();
    for slot in 0..8 {
        assert_eq!(f(&t2, SLOT_AUX_VEC4 + slot, 2), NO_LAYER, "slot {slot} of a part without set names");
    }
    part.pbr[0].0 = Some("Sand001".to_string());
    let e = planet_render::terrain::ground_sets_table(&part, &pack).unwrap_err();
    assert!(e.contains("\"Sand001\"") && e.contains("Grass004, Rock030"), "{e}");
}

// spec: REND-091
#[test]
fn the_renderer_reads_no_ground_pack_from_the_environment() {
    // ground-pack-source (owner, 2026-12-11): the pack comes from the command line alone (CON-04), never PLANET_GROUND_PACK.
    let crates = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut dirs = vec![crates.join("render").join("src"), crates.join("app").join("src")];
    let mut files = 0;
    while let Some(d) = dirs.pop() {
        for f in std::fs::read_dir(&d).unwrap().flatten() {
            let path = f.path();
            if path.is_dir() {
                dirs.push(path);
                continue;
            }
            files += 1;
            let text = std::fs::read_to_string(&path).unwrap_or_default();
            assert!(!text.contains("PLANET_GROUND_PACK"), "{} reads the ground pack from the environment", path.display());
        }
    }
    assert!(files > 20, "the check read {files} files: the crates' sources were not found");
}

// spec: REND-091, TEST-232
#[test]
fn the_sources_fade_the_second_set_over_the_twins_shares() {
    // The shader writes the fade's corners and the ratio's floor as literals; the CPU twin names them (`FADE_LO`, `FADE_HI`, `RATIO_FLOOR`): the same numbers.
    let (lo, hi) = (planet_frame::material_sets::FADE_LO, planet_frame::material_sets::FADE_HI);
    let floor = planet_frame::material_sets::RATIO_FLOOR;
    let fade = format!("let wb = tw * smoothstep({lo:?}, {hi:?}, (s2 - s3) / max(s1 - s3, {floor:?})) * w2;");
    let mut seen = 0;
    for (name, source, ground_sets) in planet_render::terrain::ground_sets_sources(32) {
        if ground_sets {
            assert!(source.contains(&fade), "{name}: the second set's fade is not `{fade}`");
            seen += 1;
        }
    }
    assert!(seen > 0, "no source draws the ground sets");
}
