//! WDEF-024: the cover kind table of a body (ADR 0145 point 4, ADR 0147): the file form, the schema step from version 5, the refusals and the hash isolation.

use planet_world_def::cover::{Affinity, CoverClass, CoverKindTable, MaskSource};
use planet_world_def::toml_io::{parse_definition, to_toml, LoadError, SCHEMA_VERSION};
use planet_world_def::{BodyId, WorldDefinition};

const R: f64 = 6_371_000.0;

fn with_earth() -> WorldDefinition {
    let mut d = WorldDefinition::single_planet(R, 42);
    d.set_cover(BodyId::PLANET, CoverKindTable::earth()).unwrap();
    d
}

// spec: WDEF-024, WDEF-002
#[test]
fn the_earth_table_round_trips_through_the_file_bit_for_bit_and_a_barren_body_writes_nothing() {
    let d = with_earth();
    let text = to_toml(&d).unwrap();
    assert!(
        text.starts_with(&format!("schema_version = {SCHEMA_VERSION}\n"))
            && text.contains("[cover.0]")
            && text.contains("[[cover.0.kind]]"),
        "{text}"
    );
    assert!(
        text.contains("name = \"rock_shrub\"") && text.contains("source = \"complement\"") && text.contains("targets = [\"rock\"]"),
        "{text}"
    );
    let back = parse_definition(&text).unwrap();
    assert_eq!(back, d, "the table reads back equal");
    assert_eq!(back.explicit_cover(BodyId::PLANET).unwrap().words(), CoverKindTable::earth().words(), "bit for bit");
    assert_eq!(to_toml(&back).unwrap(), text, "equal definitions give equal text");
    let barren = WorldDefinition::single_planet(R, 42);
    assert!(!to_toml(&barren).unwrap().contains("cover"), "a body without a table writes no cover text");
    assert!(barren.cover(BodyId::PLANET).is_barren() && barren.explicit_cover(BodyId::PLANET).is_none());
}

// spec: WDEF-024
#[test]
fn the_earth_preset_is_pinned_and_the_table_moves_no_node_and_no_hash() {
    let t = CoverKindTable::earth();
    assert_eq!(t.refusal(Some(&planet_world_def::surface_material::SurfaceMaterialTable::earth())), None);
    assert_eq!(t.kinds.iter().map(|k| k.name.as_str()).collect::<Vec<_>>(), ["boulder", "scree", "grass_clump"]);
    assert_eq!(t.tiers().len(), 2, "rock above ground cover");
    // The preset's identity: an edit of any of its numbers is a new table (and a new key of every cell: ADR 0145 point 7(a)).
    eprintln!("earth cover table hash {:#018x}", t.content_hash());
    assert_eq!(t.content_hash(), 0x6043_ac9e_87e4_b226, "the Earth cover preset changed: bump it on purpose");
    let (with, without) = (with_earth(), WorldDefinition::single_planet(R, 42));
    assert!(with.nodes().eq(without.nodes()) && with.hash() == without.hash() && with.base_hash() == without.base_hash());
    assert_ne!(with, without);
}

// spec: WDEF-024, WDEF-002
#[test]
fn a_version_5_file_gets_the_earth_cover_where_its_materials_have_the_names_and_none_where_they_do_not() {
    let v5 = "schema_version = 5\n[world]\nseed = 42\n[body.0]\nradius_m = 6371000.0\n";
    let d = parse_definition(v5).unwrap();
    assert_eq!(
        d.explicit_cover(BodyId::PLANET),
        Some(&CoverKindTable::earth()),
        "a body without a materials table has the Earth preset's names"
    );
    // A body whose own materials table lacks `forest` (the cover table names it) gets none.
    let mut materials = planet_world_def::surface_material::SurfaceMaterialTable::earth();
    materials.materials.retain(|(_, n)| n != "forest");
    let kept = materials.materials.clone();
    materials.substrates.retain(|e| kept.iter().any(|(i, _)| *i == e.material));
    materials.overlays.retain(|e| kept.iter().any(|(i, _)| *i == e.material));
    materials.rules.clear();
    if materials.refusal().is_none() {
        let mut def = WorldDefinition::single_planet(R, 42);
        def.set_surface_material(BodyId::PLANET, materials).unwrap();
        let text = to_toml(&def).unwrap().replacen(&format!("schema_version = {SCHEMA_VERSION}"), "schema_version = 5", 1);
        assert!(parse_definition(&text).unwrap().explicit_cover(BodyId::PLANET).is_none(), "{text}");
    }
    // A file of version 5 that already has a cover table was not written by a build that knew it; a version 7 file is newer than this build.
    let with = to_toml(&with_earth()).unwrap();
    let old = with.replacen(&format!("schema_version = {SCHEMA_VERSION}"), "schema_version = 5", 1);
    assert!(matches!(parse_definition(&old), Err(LoadError::BadPath { path, .. }) if path == "cover"));
    let newer = with.replacen(&format!("schema_version = {SCHEMA_VERSION}"), &format!("schema_version = {}", SCHEMA_VERSION + 1), 1);
    assert!(matches!(parse_definition(&newer), Err(LoadError::NewerSchema { .. })));
}

// spec: WDEF-024
#[test]
fn a_table_that_cannot_be_one_is_refused_naming_the_body_the_kind_and_the_fault() {
    let text = to_toml(&with_earth()).unwrap();
    let bad = |from: &str, to: &str| -> String {
        assert!(text.contains(from), "the text has no `{from}`");
        match parse_definition(&text.replacen(from, to, 1)) {
            Err(e) => e.to_string(),
            Ok(_) => panic!("`{to}` was accepted"),
        }
    };
    assert!(bad("g = 0.8\n", "g = 1.5\n").contains("cover.0") && bad("g = 0.8\n", "g = 1.5\n").contains("boulder"));
    assert!(bad("class = \"rock\"", "class = \"boulders\"").contains("class"));
    assert!(bad("[[cover.0.kind]]\nid = 1\n", "[[cover.0.kind]]\nextra = 1\nid = 1\n").contains("unknown key `extra`"));
    assert!(bad("name = \"rock_shrub\"", "name = \"Rock\"").contains("mask group"));
    assert!(bad("group = \"rock_shrub\"", "group = \"missing\"").contains("missing"));
    assert!(bad("sand = ", "unobtainium = ").contains("not a surface material"));
    assert!(bad("targets = [\"rock\"]", "targets = [\"ground_cover\"]").contains("does not rank above"));
    assert!(bad("footprint_m = 1.5", "footprint_m = 9.0").contains("footprint"));
    // The WorldDefinition itself refuses a table with a fault.
    let mut def = WorldDefinition::single_planet(R, 42);
    let mut t = CoverKindTable::earth();
    t.kinds[2].dist.affinity = Some(Affinity { alpha: -1.0, width_m: 2.5, targets: CoverClass::Rock.bit() });
    let e = def.set_cover(BodyId::PLANET, t).unwrap_err();
    assert!(e.contains("cover.0") && e.contains("grass_clump"), "{e}");
    assert!(def.explicit_cover(BodyId::PLANET).is_none(), "a refused table changes nothing");
    let mut t = CoverKindTable::earth();
    t.kinds[1].dist.mask = MaskSource::Own(match t.kinds[1].dist.mask {
        MaskSource::Own(p) => planet_world_def::cover::MaskParams { salt: 0x7273, ..p },
        _ => unreachable!(),
    });
    assert!(def.set_cover(BodyId::PLANET, t).unwrap_err().contains("share a salt"));
}
