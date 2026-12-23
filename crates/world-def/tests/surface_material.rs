//! Tier A: the surface material table of a body (WDEF-021), the words of its hash (WDEF-022) and the region content-hash rule (WDEF-012), TEST-224.
//! The expected values are written here from the spec's tables, not taken from the code under test.

use planet_core::{TangentWarp, TileId, Vec3};
use planet_world_def::item::{Anchor, Item};
use planet_world_def::surface_material::{channel_index, Entry, Response, SurfaceMaterialTable, SurfaceTypeRule, DRIVER_CHANNELS};
use planet_world_def::toml_io::{parse_definition, to_toml, LoadError, SCHEMA_VERSION};
use planet_world_def::{footprint_hash, BodyId, GenContext, WorldDefinition};
use std::collections::BTreeMap;

const R: f64 = 6_371_000.0;
const NI: f64 = f64::NEG_INFINITY;
const PI: f64 = f64::INFINITY;

fn ch(name: &str) -> usize {
    DRIVER_CHANNELS.iter().position(|c| *c == name).expect("a channel named in the spec")
}

// spec: WDEF-021
#[test]
fn the_driver_vector_has_the_eleven_channels_of_the_spec_in_order() {
    assert_eq!(
        DRIVER_CHANNELS,
        [
            "slope_cos",
            "height_m",
            "liquid_depth_m",
            "temperature_c",
            "precipitation_mm",
            "soil_depth_m",
            "moisture",
            "insolation",
            "fill_depth_m",
            "erosion_depth_m",
            "breakup"
        ]
    );
    assert_eq!((channel_index("breakup"), channel_index("albedo")), (Some(10), None));
}

// spec: WDEF-021
#[test]
fn the_version_3_earth_preset_is_the_former_table_of_the_spec_entry_by_entry() {
    let t = SurfaceMaterialTable::earth_v3();
    let names: Vec<(u16, &str)> = t.materials.iter().map(|(i, n)| (*i, n.as_str())).collect();
    assert_eq!(
        names,
        [(1, "rock"), (2, "scree"), (3, "soil"), (4, "grass"), (5, "sand"), (6, "shore"), (7, "seabed"), (8, "wet"), (9, "snow")]
    );
    assert_eq!(t.fallback, 3);
    let resp = |c: &str, at: [f64; 4], k: f64| Response { channel: ch(c), at, breakup: k };
    let want_substrates = vec![
        Entry { material: 1, responses: vec![resp("slope_cos", [NI, NI, 0.70, 0.80], 0.06)] },
        Entry { material: 2, responses: vec![resp("slope_cos", [0.70, 0.78, 0.84, 0.90], 0.04)] },
        Entry {
            material: 4,
            responses: vec![
                resp("slope_cos", [0.80, 0.88, PI, PI], 0.04),
                resp("precipitation_mm", [250.0, 500.0, PI, PI], 150.0),
                resp("temperature_c", [-4.0, 2.0, PI, PI], 2.0),
                resp("liquid_depth_m", [NI, NI, 0.0, 0.25], 0.0),
            ],
        },
        Entry {
            material: 5,
            responses: vec![
                resp("slope_cos", [0.82, 0.90, PI, PI], 0.0),
                resp("precipitation_mm", [NI, NI, 200.0, 350.0], 100.0),
                resp("liquid_depth_m", [NI, NI, 0.0, 0.25], 0.0),
            ],
        },
        Entry {
            material: 6,
            responses: vec![
                resp("height_m", [-0.5, 0.0, 1.5, 3.0], 1.0),
                resp("slope_cos", [0.85, 0.92, PI, PI], 0.0),
                resp("liquid_depth_m", [NI, NI, 0.0, 0.25], 0.0),
            ],
        },
        Entry { material: 7, responses: vec![resp("liquid_depth_m", [0.25, 1.0, PI, PI], 0.0)] },
    ];
    assert_eq!(t.substrates, want_substrates);
    let want_overlays = vec![
        Entry { material: 8, responses: vec![resp("moisture", [0.65, 0.85, PI, PI], 0.1), resp("slope_cos", [0.90, 0.96, PI, PI], 0.0)] },
        Entry { material: 9, responses: vec![resp("temperature_c", [NI, NI, -4.0, 0.0], 2.0)] },
    ];
    assert_eq!(t.overlays, want_overlays);
    // The rules by WDEF-012's index: rock 0, sand 1, grass 2, snow 3, forest 4, ice 5, desert 6, wetland 7, urban 8.
    let rule = |bias: &[(&str, f64)], scale: &[(u16, f64)]| SurfaceTypeRule {
        bias: bias.iter().map(|(c, v)| (ch(c), *v)).collect(),
        scale: scale.iter().copied().collect(),
    };
    let want_rules = BTreeMap::from([
        (0, rule(&[], &[(1, 3.0), (2, 2.0)])),
        (1, rule(&[], &[(5, 3.0), (6, 2.0)])),
        (2, rule(&[], &[(4, 3.0)])),
        (3, rule(&[("temperature_c", -8.0)], &[])),
        (4, rule(&[("moisture", 0.2)], &[(4, 2.0)])),
        (5, rule(&[("temperature_c", -15.0)], &[])),
        (6, rule(&[("precipitation_mm", -300.0)], &[(5, 2.0)])),
        (7, rule(&[("moisture", 0.4)], &[(8, 2.0)])),
        (8, rule(&[], &[(4, 0.3)])),
    ]);
    assert_eq!(t.rules, want_rules);
    assert_eq!(t.refusal(), None);
}

// spec: WDEF-021
#[test]
fn the_version_4_earth_preset_is_version_3_with_today_s_ramps_forest_and_snow_by_the_slope() {
    let (t, v3) = (SurfaceMaterialTable::earth_v4(), SurfaceMaterialTable::earth_v3());
    let resp = |c: &str, at: [f64; 4], k: f64| Response { channel: ch(c), at, breakup: k };
    let mut materials = v3.materials.clone();
    materials.push((10, "forest".to_string()));
    assert_eq!(t.materials, materials, "forest is id 10, after version 3's nine");
    assert_eq!((t.fallback, &t.rules), (v3.fallback, &v3.rules), "the fallback and the surface-type rules are version 3's");
    let entry = |list: &[Entry], m: u16| list.iter().find(|e| e.material == m).cloned().expect("an entry");
    let mut grass = entry(&v3.substrates, 4);
    grass.responses[1] = resp("precipitation_mm", [250.0, 900.0, 1000.0, 2200.0], 150.0);
    let mut sand = entry(&v3.substrates, 5);
    sand.responses[1] = resp("precipitation_mm", [NI, NI, 250.0, 900.0], 100.0);
    let forest = Entry {
        material: 10,
        responses: vec![
            resp("slope_cos", [0.80, 0.88, PI, PI], 0.04),
            resp("precipitation_mm", [1000.0, 2200.0, PI, PI], 150.0),
            resp("temperature_c", [-4.0, 2.0, PI, PI], 2.0),
            resp("liquid_depth_m", [NI, NI, 0.0, 0.25], 0.0),
        ],
    };
    let want: Vec<Entry> = v3
        .substrates
        .iter()
        .map(|e| match e.material {
            4 => grass.clone(),
            5 => sand.clone(),
            _ => e.clone(),
        })
        .chain([forest])
        .collect();
    assert_eq!(t.substrates, want, "the substrates in version 3's order, forest last");
    let mut snow = entry(&v3.overlays, 9);
    snow.responses[0] = resp("temperature_c", [NI, NI, -8.0, -1.0], 2.0);
    snow.responses.push(resp("slope_cos", [0.55, 0.80, PI, PI], 0.0));
    assert_eq!(t.overlays, vec![entry(&v3.overlays, 8), snow]);
    assert_eq!(t.refusal(), None);
    assert_ne!(t.words(), v3.words(), "the two presets hash apart");
}

// spec: WDEF-021, TEST-239
#[test]
fn the_earth_preset_v5_adds_shallow_water_overlap_sand_k150_and_forest_rule_id_10() {
    let (t, v4) = (SurfaceMaterialTable::earth(), SurfaceMaterialTable::earth_v4());
    let resp = |c: &str, at: [f64; 4], k: f64| Response { channel: ch(c), at, breakup: k };
    assert_eq!(t.materials, v4.materials);
    assert_eq!(t.fallback, v4.fallback);
    assert_eq!(t.overlays, v4.overlays);
    let entry = |list: &[Entry], m: u16| list.iter().find(|e| e.material == m).cloned().expect("an entry");
    let mut sand = entry(&v4.substrates, 5);
    sand.responses[1] = resp("precipitation_mm", [NI, NI, 250.0, 900.0], 150.0);
    let mut shore = entry(&v4.substrates, 6);
    shore.responses[0] = resp("height_m", [-2.0, -1.5, 1.5, 3.0], 1.0);
    shore.responses[2] = resp("liquid_depth_m", [NI, NI, 0.0, 1.0], 0.0);
    let seabed = Entry { material: 7, responses: vec![resp("liquid_depth_m", [0.0, 1.0, PI, PI], 0.0)] };
    let want: Vec<Entry> = v4
        .substrates
        .iter()
        .map(|e| match e.material {
            5 => sand.clone(),
            6 => shore.clone(),
            7 => seabed.clone(),
            _ => e.clone(),
        })
        .collect();
    assert_eq!(t.substrates, want);
    let mut want_rules = v4.rules.clone();
    // surface type index 4 is `forest` (WDEF-012): scales forest (id 10) by 2 instead of grass (id 4)
    let forest_rule = want_rules.get_mut(&4).unwrap();
    forest_rule.scale.clear();
    forest_rule.scale.insert(10, 2.0);
    assert_eq!(t.rules, want_rules);
    assert_eq!(t.refusal(), None);
    assert_ne!(t.words(), v4.words(), "v5 hashes apart from v4");
}

// spec: WDEF-021
#[test]
fn a_body_without_a_table_has_the_earth_preset_and_an_explicit_preset_hashes_the_same() {
    let def = WorldDefinition::single_planet(R, 42);
    assert!(def.explicit_surface_material(BodyId::PLANET).is_none());
    assert_eq!(*def.surface_material(BodyId::PLANET), SurfaceMaterialTable::earth());
    let mut explicit = def.clone();
    explicit.set_surface_material(BodyId::PLANET, SurfaceMaterialTable::earth()).unwrap();
    assert_eq!(explicit.surface_material_words(BodyId::PLANET), def.surface_material_words(BodyId::PLANET));
    // The table is beside the nodes: no node, the definition hash or the base hash moves.
    assert_eq!((explicit.hash(), explicit.base_hash()), (def.hash(), def.base_hash()));
    assert!(explicit.nodes().eq(def.nodes()));
    // Written and read back, the explicit table is the same table.
    let back = parse_definition(&to_toml(&explicit).unwrap()).unwrap();
    assert_eq!(back, explicit);
}

/// A table with open ends, integer corners, break-up amplitudes, two overlays and three rules.
fn custom_text() -> &'static str {
    r#"schema_version = 3

[world]
seed = 1

[body.0]
radius_m = 1737400.0

[surface_material.0]
fallback = "dust"

[[surface_material.0.material]]
id = 20
name = "dust"

[[surface_material.0.material]]
id = 7
name = "basalt"

[[surface_material.0.material]]
id = 9
name = "frost"

[[surface_material.0.material]]
id = 12
name = "glass"

[[surface_material.0.substrate]]
material = "basalt"
response = [{ channel = "slope_cos", at = [-inf, -inf, 1, 2], breakup = 0.1 }, { channel = "soil_depth_m", at = [-inf, -inf, 0, 1] }]

[[surface_material.0.overlay]]
material = "glass"
response = [{ channel = "erosion_depth_m", at = [0, 0.5, inf, inf] }]

[[surface_material.0.overlay]]
material = "frost"
response = [{ channel = "temperature_c", at = [-200, -150, -100, -90], breakup = 5 }]

[surface_material.0.surface_type.rock]
scale = { basalt = 2 }

[surface_material.0.surface_type.snow]
bias = { temperature_c = -20 }

[surface_material.0.surface_type.ice]
bias = { temperature_c = -30, moisture = 0.5 }
scale = { frost = 1.5 }
"#
}

// spec: WDEF-021
#[test]
fn a_table_round_trips_canonically_bit_for_bit() {
    let def = parse_definition(custom_text()).unwrap();
    let t = def.explicit_surface_material(BodyId::PLANET).expect("the file's table");
    // The materials by id, whatever the file's order; the entries in the file's order.
    assert_eq!(t.materials.iter().map(|(i, _)| *i).collect::<Vec<_>>(), [7, 9, 12, 20]);
    assert_eq!(t.fallback, 20);
    assert_eq!(t.substrates.len(), 1);
    assert_eq!(t.substrates[0].responses[0], Response { channel: 0, at: [NI, NI, 1.0, 2.0], breakup: 0.1 });
    assert_eq!(t.substrates[0].responses[1], Response { channel: 5, at: [NI, NI, 0.0, 1.0], breakup: 0.0 });
    assert_eq!(t.overlays.iter().map(|e| e.material).collect::<Vec<_>>(), [12, 9], "lowest first, as written");
    assert_eq!(t.rules[&5].bias, BTreeMap::from([(3, -30.0), (6, 0.5)]));
    let text = to_toml(&def).unwrap();
    let again = parse_definition(&text).unwrap();
    assert_eq!(again, def);
    assert_eq!(to_toml(&again).unwrap(), text, "the written text is canonical");
    assert!(text.starts_with(&format!("schema_version = {SCHEMA_VERSION}\n")));
}

fn refused(text: &str, want: &str) {
    match parse_definition(text) {
        Ok(_) => panic!("loaded a table that should be refused ({want}):\n{text}"),
        Err(e) => {
            assert!(matches!(e, LoadError::Material { .. }), "a material error: {e}");
            let m = e.to_string();
            assert!(m.contains("surface_material.0") && m.contains(want), "the error names the body and `{want}`: {m}");
        }
    }
}

/// The custom text with `from` replaced by `to` once.
fn with(from: &str, to: &str) -> String {
    let t = custom_text();
    assert_eq!(t.matches(from).count(), 1, "`{from}` is in the text once");
    t.replacen(from, to, 1)
}

// spec: WDEF-021
#[test]
fn every_fault_of_the_spec_is_refused_naming_the_body_the_entry_and_the_fault() {
    refused(&with("id = 7\n", "id = 9\n"), "repeated");
    refused(&with("name = \"frost\"", "name = \"basalt\""), "repeated");
    refused(&with("id = 20\n", "id = 0\n"), "outside 1 to 65535");
    refused(&with("id = 20\n", "id = 70000\n"), "outside 1 to 65535");
    refused(&with("name = \"glass\"", "name = \"gl ass\""), "letters, digits");
    refused(&with("material = \"glass\"", "material = \"obsidian\""), "not in the table");
    refused(&with("material = \"glass\"", "material = \"basalt\""), "used twice");
    refused(&with("material = \"glass\"\n", "material = \"dust\"\n"), "fallback `dust` is also");
    refused(&with("fallback = \"dust\"", "fallback = \"basalt\""), "also a substrate or an overlay");
    refused(&with("fallback = \"dust\"\n", ""), "fallback");
    refused(&with("channel = \"erosion_depth_m\"", "channel = \"albedo\""), "unknown channel");
    refused(&with("at = [0, 0.5, inf, inf]", "at = [0.5, 0, inf, inf]"), "not in order");
    refused(&with("at = [0, 0.5, inf, inf]", "at = [0, 0.5, 1, inf]"), "open ends");
    refused(&with("at = [0, 0.5, inf, inf]", "at = [0, nan, inf, inf]"), "not a number");
    refused(&with("breakup = 5", "breakup = inf"), "break-up amplitude");
    refused(&with("[surface_material.0.surface_type.rock]", "[surface_material.0.surface_type.lava]"), "WDEF-012");
    refused(&with("bias = { temperature_c = -20 }", "bias = { albedo = -20 }"), "unknown channel");
    refused(&with("scale = { basalt = 2 }", "scale = { basalt = -2 }"), "at least 0");
    refused(&with("scale = { basalt = 2 }", "scale = { obsidian = 2 }"), "not a material of the table");
    refused(&with("scale = { basalt = 2 }", "scale = { dust = 2 }"), "fallback");
    refused(&with("material = \"basalt\"\nresponse", "material = \"basalt\"\nresponse = []\nx"), "unknown key");
    // A substrate without responses, more than 16 responses, more than 64 materials, no material at all.
    refused(
        &with(", { channel = \"soil_depth_m\", at = [-inf, -inf, 0, 1] }]", "]").replacen(
            "response = [{ channel = \"slope_cos\", at = [-inf, -inf, 1, 2], breakup = 0.1 }]",
            "response = []",
            1,
        ),
        "needs a response",
    );
    let many: Vec<String> = (0..17).map(|_| "{ channel = \"moisture\", at = [0, 1, 2, 3] }".to_string()).collect();
    refused(
        &with("response = [{ channel = \"erosion_depth_m\", at = [0, 0.5, inf, inf] }]", &format!("response = [{}]", many.join(", "))),
        "at most 16",
    );
    let mats: String = (100..165).map(|i| format!("\n[[surface_material.0.material]]\nid = {i}\nname = \"m{i}\"\n")).collect();
    refused(&format!("{}{mats}", custom_text()), "at most 64");
    refused("schema_version = 3\n\n[surface_material.0]\nfallback = \"x\"\n", "no material");
    // A table in a file older than version 3 was not written by a build that knew it.
    let old = custom_text().replacen("schema_version = 3", "schema_version = 2", 1);
    let e = parse_definition(&old).unwrap_err();
    assert!(e.to_string().contains("schema version 3"), "{e}");
}

// spec: WDEF-002, WDEF-021, TEST-239
#[test]
fn the_version_2_3_and_4_fixtures_migrate_to_the_current_version_preserving_their_presets_and_hashes() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let v2 = std::fs::read_to_string(dir.join("v2_single_planet.toml")).unwrap();
    let v3 = std::fs::read_to_string(dir.join("v3_single_planet.toml")).unwrap();
    let v4 = std::fs::read_to_string(dir.join("v4_single_planet.toml")).unwrap();
    let v5 = std::fs::read_to_string(dir.join("v5_single_planet.toml")).unwrap();
    let (a, b) = (parse_definition(&v2).unwrap(), parse_definition(&v3).unwrap());
    assert_eq!(a, b);
    // The step from 3 writes version 3's preset, which step 4 -> 5 leaves intact.
    assert_eq!(a.explicit_surface_material(BodyId::PLANET), Some(&SurfaceMaterialTable::earth_v3()), "the version-3 preset is written in");
    let mut kept_v3 = WorldDefinition::single_planet(R, 42);
    kept_v3.set_surface_material(BodyId::PLANET, SurfaceMaterialTable::earth_v3()).unwrap();
    // The step from 5 writes the Earth cover table only into a body whose material table names the materials it uses: version 3's preset has no forest (WDEF-024).
    assert_eq!(a, kept_v3);
    assert!(a.explicit_cover(BodyId::PLANET).is_none(), "a version-3 body has no cover table");
    assert_eq!(a.surface_material_words(BodyId::PLANET), kept_v3.surface_material_words(BodyId::PLANET));
    // The step from 4 writes version 4's preset into table-less version-4 bodies.
    let c = parse_definition(&v4).unwrap();
    assert_eq!(c.explicit_surface_material(BodyId::PLANET), Some(&SurfaceMaterialTable::earth_v4()), "the version-4 preset is written in");
    let mut kept_v4 = WorldDefinition::single_planet(R, 42);
    kept_v4.set_surface_material(BodyId::PLANET, SurfaceMaterialTable::earth_v4()).unwrap();
    kept_v4.set_cover(BodyId::PLANET, planet_world_def::cover::CoverKindTable::earth()).unwrap();
    assert_eq!(c, kept_v4);
    assert_eq!(c.surface_material_words(BodyId::PLANET), kept_v4.surface_material_words(BodyId::PLANET));
    let built = WorldDefinition::single_planet(R, 42);
    assert_ne!(a.surface_material_words(BodyId::PLANET), built.surface_material_words(BodyId::PLANET));
    assert_ne!(c.surface_material_words(BodyId::PLANET), built.surface_material_words(BodyId::PLANET));
    assert_eq!((a.hash(), a.base_hash()), (built.hash(), built.base_hash()));
    assert_eq!((c.hash(), c.base_hash()), (built.hash(), built.base_hash()));
    assert!(c.nodes().eq(built.nodes()));
    let text = to_toml(&c).unwrap();
    assert!(
        text.starts_with("schema_version = 6\n") && text.contains("[surface_material.0]"),
        "written back, the migrated v4 file is the current version with the v4 table: {text}"
    );
    assert_eq!(parse_definition(&text).unwrap(), c, "and reads back the same");
    // A version-5 file without a table has the version-5 preset.
    let d5 = parse_definition(&v5).unwrap();
    let mut built_with_cover = built.clone();
    built_with_cover.set_cover(BodyId::PLANET, planet_world_def::cover::CoverKindTable::earth()).unwrap();
    assert_eq!(d5, built_with_cover);
    assert!(d5.nodes().eq(built.nodes()) && d5.hash() == built.hash(), "the cover table moves no node and no hash");
    assert_eq!(*d5.surface_material(BodyId::PLANET), SurfaceMaterialTable::earth());
    // A build that reads only version 4 refuses a version-5 file, naming the version.
    let older = planet_world_def::toml_io::parse_with(&v5, 4, &planet_world_def::toml_io::MIGRATIONS[..3]).unwrap_err();
    assert!(older.to_string().contains("newer"), "{older}");
}

// spec: WDEF-002, WDEF-021, TEST-239
#[test]
fn the_step_from_4_writes_v4_preset_into_table_less_bodies_and_keeps_explicit_tables() {
    let mut own = SurfaceMaterialTable::earth_v4();
    own.rules.clear();
    let text = format!(
        "schema_version = 4\n[world]\nseed = 7\n[body.1]\nradius_m = 1737400.0\n[body.2]\nradius_m = 3389500.0\n{}",
        own.to_text("2")
    );
    let d = parse_definition(&text).unwrap();
    for b in [0u32, 1] {
        assert_eq!(d.explicit_surface_material(BodyId(b)), Some(&SurfaceMaterialTable::earth_v4()), "body {b} gets version 4's preset");
    }
    assert_eq!(d.explicit_surface_material(BodyId(2)), Some(&own), "an explicit table is kept as it was");
}

// spec: WDEF-002, WDEF-021
#[test]
fn the_step_from_3_writes_the_former_preset_into_every_body_without_a_table_and_keeps_an_explicit_one() {
    // Body 0 left out of the file, body 1 listed, body 2 with a table of its own (version 3's preset without its surface-type rules).
    let mut own = SurfaceMaterialTable::earth_v3();
    own.rules.clear();
    let text = format!(
        "schema_version = 3\n[world]\nseed = 7\n[body.1]\nradius_m = 1737400.0\n[body.2]\nradius_m = 3389500.0\n{}",
        own.to_text("2")
    );
    let d = parse_definition(&text).unwrap();
    for b in [0u32, 1] {
        assert_eq!(d.explicit_surface_material(BodyId(b)), Some(&SurfaceMaterialTable::earth_v3()), "body {b} gets version 3's preset");
    }
    assert_eq!(d.explicit_surface_material(BodyId(2)), Some(&own), "an explicit table is kept as it was");
}

fn unit(lat_deg: f64, lon_deg: f64) -> Vec3 {
    let (la, lo) = (lat_deg.to_radians(), lon_deg.to_radians());
    Vec3::new(libm::cos(la) * libm::cos(lo), libm::cos(la) * libm::sin(lo), libm::sin(la))
}

/// A region item over a square of about 4 km a side at (20, 30).
fn region(id: u128, layer: &str, points: &[(f64, f64)], surface: f64, mode: f64, mask_layer: Option<&str>) -> Item {
    Item {
        id,
        body: BodyId::PLANET,
        surface: "sphere".into(),
        layer: layer.into(),
        priority: 0,
        kind: "region".into(),
        anchor: Anchor { latitude_deg: points[0].0, longitude_deg: points[0].1, height_m: 0.0, heading_deg: 0.0 },
        reach_m: 20_000.0,
        max_delta_m: 0.0,
        params: BTreeMap::from([("surface_type".to_string(), surface), ("mask_mode".to_string(), mode)]),
        base_hash: 1,
        generator_version: 1,
        stage_version: 1,
        name: None,
        notes: None,
        points: points.to_vec(),
        group: None,
        part: None,
        mask_layer: mask_layer.map(str::to_string),
        strokes: Vec::new(),
    }
}

fn square() -> Vec<(f64, f64)> {
    vec![(19.98, 29.98), (19.98, 30.02), (20.02, 30.02), (20.02, 29.98)]
}

/// The definition with `items`, its hashes, the footprint hash of the tile under the square on `layer`, and the material words.
fn state(items: &[Item], layer: &str) -> ((u64, u64), u64, Vec<u64>) {
    let mut def = WorldDefinition::single_planet(R, 7);
    for i in items {
        i.put_into(&mut def).unwrap();
    }
    let tile = TileId::from_direction(&TangentWarp, unit(20.0, 30.0), 13);
    let ctx = GenContext::new(&def);
    let fp = footprint_hash(&ctx.query_footprint(BodyId::PLANET, layer, tile, 0.25).unwrap());
    ((def.hash(), def.base_hash()), fp, def.surface_material_words(BodyId::PLANET))
}

// spec: WDEF-012, WDEF-022
#[test]
fn a_surface_type_or_a_label_s_point_moves_the_material_words_and_no_height_key() {
    // A label (mode 0): its surface type and a non-anchor point move the words, not the definition hash nor the footprint of its layer.
    let base = state(&[region(9, "regions", &square(), 2.0, 0.0, None)], "regions");
    let typed = state(&[region(9, "regions", &square(), 5.0, 0.0, None)], "regions");
    let mut moved = square();
    moved[2].1 = 30.03;
    let pointed = state(&[region(9, "regions", &moved, 2.0, 0.0, None)], "regions");
    for (what, s) in [("the surface type", &typed), ("a non-anchor point of a label", &pointed)] {
        assert_eq!((s.0, s.1), (base.0, base.1), "{what} changes no definition hash, base hash or footprint hash");
        assert_ne!(s.2, base.2, "{what} moves the material words");
    }
    // The region's content hash itself (the class inputs read only the nodes, which no item touches).
    let content = |i: Item| i.spec().content_hash;
    let label = content(region(9, "regions", &square(), 2.0, 0.0, None));
    assert_eq!(content(region(9, "regions", &square(), 5.0, 0.0, None)), label, "the surface type is out of a label's content hash");
    assert_eq!(content(region(9, "regions", &moved, 2.0, 0.0, None)), label, "a label's points are out of its content hash");
    // A clip (mode 2): its surface type is out of the footprint; its points, its mode and its mask layer stay in it.
    let clip = state(&[region(9, "regions", &square(), 2.0, 2.0, Some("stamps"))], "stamps");
    let clip_typed = state(&[region(9, "regions", &square(), 5.0, 2.0, Some("stamps"))], "stamps");
    assert_eq!((clip_typed.0, clip_typed.1), (clip.0, clip.1), "a clip's surface type is out of the height keys");
    assert_ne!(clip_typed.2, clip.2);
    let clip_moved = state(&[region(9, "regions", &moved, 2.0, 2.0, Some("stamps"))], "stamps");
    assert_ne!(clip_moved.1, clip.1, "a clip's point re-keys the tile it touches");
    assert_ne!(clip_moved.2, clip.2);
    assert_ne!(state(&[region(9, "regions", &square(), 2.0, 0.0, None)], "stamps").2, clip.2, "the mode is in the words");
}

// spec: WDEF-022
#[test]
fn every_entry_of_the_table_and_its_order_moves_the_material_words() {
    let words = |t: &SurfaceMaterialTable| {
        let mut def = WorldDefinition::single_planet(R, 7);
        def.set_surface_material(BodyId::PLANET, t.clone()).unwrap();
        def.surface_material_words(BodyId::PLANET)
    };
    let base = SurfaceMaterialTable::earth();
    let w = words(&base);
    let mut edits: Vec<(&str, SurfaceMaterialTable)> = Vec::new();
    let mut t = base.clone();
    t.substrates[0].responses[0].at[2] = 0.71;
    edits.push(("a corner", t));
    let mut t = base.clone();
    t.substrates[0].responses[0].breakup = 0.07;
    edits.push(("a break-up amplitude", t));
    let mut t = base.clone();
    t.rules.get_mut(&0).unwrap().scale.insert(1, 3.5);
    edits.push(("a scale", t));
    let mut t = base.clone();
    t.rules.get_mut(&3).unwrap().bias.insert(3, -9.0);
    edits.push(("a bias", t));
    let mut t = base.clone();
    t.overlays.swap(0, 1);
    edits.push(("the overlays' order", t));
    let mut t = base.clone();
    t.substrates.retain(|e| e.material != 2);
    t.rules.get_mut(&0).unwrap().scale.remove(&2);
    t.fallback = 2;
    edits.push(("the fallback", t));
    let mut t = base.clone();
    t.materials[0].1 = "stone".into();
    edits.push(("a name", t));
    for (what, t) in &edits {
        assert_eq!(t.refusal(), None, "{what}: still a table");
        assert_ne!(words(t), w, "{what} moves the words");
    }
}
