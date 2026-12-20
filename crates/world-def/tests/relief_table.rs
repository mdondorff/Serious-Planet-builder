//! Tier A: the relief recipe table of a body (WDEF-023) and the faults GEN-232 lists. The expected values are written here from the spec's Detail and the
//! fixtures, not taken from the code under test.

use planet_world_def::relief::{Basis, Method, ReliefTable, MAX_RECIPES};
use planet_world_def::toml_io::{parse_definition, to_toml, LoadError};
use planet_world_def::{BodyId, WorldDefinition};

const NOISE: &str = include_str!("fixtures/relief_r2_noise.toml");
const STAMPS: &str = include_str!("fixtures/relief_r2_stamps.toml");
const PLAIN: &str = include_str!("fixtures/v5_single_planet.toml");

fn load(text: &str) -> WorldDefinition {
    parse_definition(text).unwrap_or_else(|e| panic!("the fixture loads: {e}"))
}

fn refused(text: &str) -> String {
    match parse_definition(text) {
        Err(LoadError::Relief { why, .. }) => why,
        Err(other) => other.to_string(),
        Ok(_) => panic!("the table was accepted"),
    }
}

/// The noise fixture with `from` replaced by `to` once.
fn edit(from: &str, to: &str) -> String {
    assert!(NOISE.contains(from), "the fixture holds `{from}`");
    NOISE.replacen(from, to, 1)
}

// spec: WDEF-023, GEN-232
#[test]
fn the_noise_fixture_loads_with_the_values_of_the_spike_s_recipes() {
    let def = load(NOISE);
    let t = def.relief(BodyId(0)).expect("body 0 holds a table");
    assert_eq!(t.blend_power, 3);
    assert_eq!(t.recipes.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(), ["rock", "meadow"]);
    let rock = &t.recipes[0];
    assert!(!rock.fallback && t.recipes[1].fallback);
    assert_eq!(rock.amplitude_m, 3.0);
    assert_eq!(rock.slope_floor, 0.6);
    assert_eq!(rock.slope_max_deg, 90.0, "the default limit is none");
    assert_eq!(rock.response_slope_deg, Some([20.0, 45.0, 90.0, 91.0]));
    assert_eq!(rock.response_height_over_sea_m, None);
    // the weight's trapezoids come out in the canonical driver order: the point drivers, then the node drivers
    assert_eq!(rock.when.iter().map(|(d, _)| *d).collect::<Vec<_>>(), ["slope_deg", "curvature", "hardness"]);
    match &rock.method {
        Method::Noise(n) => {
            assert_eq!(n.basis, Basis::Perlin);
            assert_eq!((n.wavelength_m, n.min_wavelength_m, n.lacunarity, n.gain), (64.0, 12.0, 1.93, 0.55));
            assert_eq!((n.damping, n.warp_m, n.warp_wavelength_m), (4.0, 22.0, 150.0));
            assert_eq!((n.gully_m, n.gully_wavelength_m, n.gully_octaves, n.gully_slope_deg), (2.5, 44.0, 1, [8.0, 30.0]));
        }
        Method::Stamps(_) => panic!("the rock of this fixture is noise"),
    }
}

// spec: WDEF-023, GEN-232
#[test]
fn the_mixed_fixture_holds_a_stamp_recipe_and_a_noise_recipe_in_one_table() {
    let t = load(STAMPS).relief(BodyId(0)).cloned().expect("a table");
    match &t.recipes[0].method {
        Method::Stamps(s) => assert_eq!((s.stamp.as_str(), s.cell_m, s.texel_m), ("rock", 112.0, 2.0)),
        Method::Noise(_) => panic!("the rock of this fixture is a stamp recipe"),
    }
    assert!(matches!(t.recipes[1].method, Method::Noise(_)));
}

// spec: WDEF-023, GEN-232
#[test]
fn a_table_round_trips_and_its_canonical_bytes_are_stable() {
    for text in [NOISE, STAMPS] {
        let def = load(text);
        let table = def.relief(BodyId(0)).unwrap().clone();
        let canonical = table.canonical_bytes("0");
        assert_eq!(table.canonical_bytes("0"), canonical, "the same table gives the same bytes");
        // through the definition file: written, read back, written again
        let written = to_toml(&def).expect("written");
        let again = load(&written);
        assert_eq!(again.relief(BodyId(0)), Some(&table), "parse(canonical(x)) == x");
        assert_eq!(to_toml(&again).unwrap(), written, "the text is a fixed point");
        assert_eq!(def.relief_canonical_bytes(BodyId(0)).unwrap(), canonical, "the definition's accessor gives the table's bytes");
        // the section's text alone
        let section = String::from_utf8(canonical).unwrap();
        assert!(section.contains("[relief.0]") && section.contains("[[relief.0.recipe]]"));
        assert!(written.ends_with(&section), "the section is the last thing the file writes");
    }
}

// spec: WDEF-023, GEN-232
#[test]
fn two_texts_with_the_same_canonical_form_give_one_set_of_bytes() {
    // key order, spacing, integer against float literals and a negative zero do not matter
    let a = edit("min_wavelength_m = 12\nlacunarity = 1.93", "lacunarity = 1.93\nmin_wavelength_m    = 12.0");
    let b = edit("warp_m = 22\n", "warp_m = 22.0\n");
    let c = edit("gully_m = 0.0", "gully_m = -0.0");
    let base = load(NOISE).relief_canonical_bytes(BodyId(0)).unwrap();
    for text in [&a, &b, &c] {
        assert_eq!(load(text).relief_canonical_bytes(BodyId(0)).unwrap(), base);
    }
}

// spec: WDEF-023, GEN-232
#[test]
fn a_changed_value_or_recipe_order_changes_the_canonical_bytes() {
    let base = load(NOISE).relief_canonical_bytes(BodyId(0)).unwrap();
    let value = load(&edit("gain = 0.55", "gain = 0.56")).relief_canonical_bytes(BodyId(0)).unwrap();
    assert_ne!(value, base);
    let mut table = load(NOISE).relief(BodyId(0)).cloned().unwrap();
    table.recipes.reverse();
    assert_ne!(table.canonical_bytes("0"), base, "the recipe order is part of the table");
    let mut power = load(NOISE).relief(BodyId(0)).cloned().unwrap();
    power.blend_power = 2;
    assert_ne!(power.canonical_bytes("0"), base);
}

// spec: WDEF-023
#[test]
fn a_definition_without_the_section_parses_and_hashes_as_it_always_did_and_the_table_moves_no_hash() {
    let plain = load(PLAIN);
    assert!(plain.relief(BodyId(0)).is_none() && plain.relief_canonical_bytes(BodyId(0)).is_none());
    let text = to_toml(&plain).unwrap();
    assert!(!text.contains("relief"), "a table-less definition writes no relief text");
    // the schema version stays: the section is optional
    assert!(text.starts_with("schema_version = 5\n"), "{}", text.lines().next().unwrap_or(""));
    // the same world with a table: the definition hash and the base hash are the same bits
    let with = {
        let mut d = load(PLAIN);
        d.set_relief(BodyId(0), load(NOISE).relief(BodyId(0)).cloned().unwrap());
        d
    };
    assert_eq!(with.hash(), plain.hash());
    assert_eq!(with.base_hash(), plain.base_hash());
    // and a file of the fixture's world without the section hashes as the file with it
    let fixture_plain = {
        let cut = NOISE.find("[relief.0]").expect("the section");
        load(&NOISE[..cut])
    };
    assert_eq!(fixture_plain.hash(), load(NOISE).hash());
}

// spec: GEN-232
#[test]
fn a_fault_is_refused_naming_the_body_the_recipe_and_the_key() {
    let cases: Vec<(String, &str, &str)> = vec![
        (edit("gain = 0.55", "gain = nan"), "rock", "gain"),
        (edit("gain = 0.55", "gain = inf"), "rock", "gain"),
        (edit("gain = 0.55", "gain = 0"), "rock", "gain"),
        (edit("gain = 0.55", "gain = -0.1"), "rock", "gain"),
        (edit("lacunarity = 1.93", "lacunarity = 1"), "rock", "lacunarity"),
        (edit("lacunarity = 1.93", "lacunarity = 0.5"), "rock", "lacunarity"),
        (edit("damping = 4.0", "damping = -0.5"), "rock", "damping"),
        (edit("warp_m = 22", "warp_m = -1"), "rock", "warp_m"),
        (edit("gully_m = 2.5", "gully_m = -1"), "rock", "gully_m"),
        (edit("gully_slope_deg = [8, 30]", "gully_slope_deg = [0, 30]"), "rock", "gully_slope_deg"),
        (edit("gully_slope_deg = [8, 30]", "gully_slope_deg = [-2, 30]"), "rock", "gully_slope_deg"),
        (edit("amplitude_m = 3.0", "amplitude_m = 0"), "rock", "amplitude_m"),
        (edit("wavelength_m = 64", "wavelength_m = 0"), "rock", "wavelength_m"),
        (
            edit("min_wavelength_m = 12\nlacunarity = 1.93\ngain = 0.55", "min_wavelength_m = 70\nlacunarity = 1.93\ngain = 0.55"),
            "rock",
            "min_wavelength_m",
        ),
        (edit("slope_floor = 0.6", "slope_floor = 1.5"), "rock", "slope_floor"),
        (edit("when = { slope_deg = [22, 34, 90, 91]", "when = { slope_deg = [34, 22, 90, 91]"), "rock", "when.slope_deg"),
        (edit("when = { slope_deg = [22, 34, 90, 91]", "when = { slope_dg = [22, 34, 90, 91]"), "rock", "when.slope_dg"),
        (edit("basis = \"perlin\"\nwavelength_m = 64", "basis = \"simplex\"\nwavelength_m = 64"), "rock", "basis"),
        (edit("method = \"noise\"\nwhen", "method = \"voronoi\"\nwhen"), "rock", "method"),
        (edit("blend_power = 3", "blend_power = 5"), "", "blend_power"),
        (edit("blend_power = 3", "blend_power = 0"), "", "blend_power"),
        (edit("blend_power = 3", "blend_power = 2.0"), "", "blend_power"),
        (edit("amplitude_m = 3.0", "amplitude_m = 3.0\nslope_max_deg = 0"), "rock", "slope_max_deg"),
        (edit("amplitude_m = 3.0", "amplitude_m = 3.0\nslope_max_deg = 91"), "rock", "slope_max_deg"),
        (edit("amplitude_m = 3.0", "amplitude_m = 3.0\nmystery = 1"), "rock", "mystery"),
    ];
    for (text, recipe, key) in cases {
        let why = refused(&text);
        assert!(why.contains("relief.0"), "names the body: {why}");
        assert!(why.contains(key), "names the key `{key}`: {why}");
        if !recipe.is_empty() {
            assert!(why.contains(recipe), "names the recipe `{recipe}`: {why}");
        }
    }
}

// spec: GEN-232
#[test]
fn a_table_needs_exactly_one_fallback_at_most_eight_recipes_and_a_stamp_id() {
    let none = edit("fallback = true\n", "");
    assert!(refused(&none).contains("fallback"));
    let two = edit("method = \"noise\"\nwhen", "method = \"noise\"\nfallback = true\nwhen");
    assert!(refused(&two).contains("fallback"));
    // nine recipes
    let recipe = |i: usize| format!("\n[[relief.0.recipe]]\nname = \"extra{i}\"\nmethod = \"noise\"\namplitude_m = 1\nwavelength_m = 10\n");
    let mut nine = String::from(NOISE);
    for i in 0..(MAX_RECIPES - 1) {
        nine.push_str(&recipe(i));
    }
    let why = refused(&nine);
    assert!(why.contains("recipe") && why.contains('8'), "{why}");
    // exactly eight is fine
    let mut eight = String::from(NOISE);
    for i in 0..(MAX_RECIPES - 2) {
        eight.push_str(&recipe(i));
    }
    assert_eq!(load(&eight).relief(BodyId(0)).unwrap().recipes.len(), MAX_RECIPES);
    // a stamp recipe without a stamp id, with a non-positive cell or texel
    let no_id = STAMPS.replacen("stamp = \"rock\"\n", "", 1);
    let why = refused(&no_id);
    assert!(why.contains("rock") && why.contains("stamp"), "{why}");
    assert!(refused(&STAMPS.replacen("cell_m = 112", "cell_m = 0", 1)).contains("cell_m"));
    assert!(refused(&STAMPS.replacen("texel_m = 2", "texel_m = -2", 1)).contains("texel_m"));
    // a name used twice
    assert!(refused(&edit("name = \"meadow\"", "name = \"rock\"")).contains("name"));
    // a noise key on a stamp recipe is unknown
    assert!(refused(&STAMPS.replacen("texel_m = 2", "texel_m = 2\ngain = 0.5", 1)).contains("gain"));
}

// spec: WDEF-023
#[test]
fn the_section_is_read_per_body_and_a_bad_body_index_is_refused() {
    let t: ReliefTable = load(NOISE).relief(BodyId(0)).cloned().unwrap();
    let mut def = load(PLAIN);
    def.set_relief(BodyId(0), t.clone());
    def.set_relief(BodyId(3), t.clone());
    let text = to_toml(&def).unwrap();
    let back = load(&text);
    assert_eq!(back.relief_bodies().collect::<Vec<_>>(), [BodyId(0), BodyId(3)]);
    assert_eq!(back.relief(BodyId(3)), Some(&t));
    let bad = NOISE.replace("[relief.0]", "[relief.00]").replace("[[relief.0.recipe]]", "[[relief.00.recipe]]");
    assert!(parse_definition(&bad).is_err());
}

// spec: GEN-232
#[test]
fn the_remaining_refusals_of_the_detail_are_each_named() {
    let cases: Vec<(String, &str)> = vec![
        // non-finite values in a trapezoid and in the gully ramp
        (edit("response_slope_deg = [20, 45, 90, 91]", "response_slope_deg = [20, 45, 90, inf]"), "response_slope_deg"),
        (edit("gully_slope_deg = [8, 30]", "gully_slope_deg = [8, nan]"), "gully_slope_deg"),
        // decreasing corners of both responses
        (edit("response_slope_deg = [20, 45, 90, 91]", "response_slope_deg = [45, 20, 90, 91]"), "response_slope_deg"),
        (edit("amplitude_m = 3.0", "amplitude_m = 3.0\nresponse_height_over_sea_m = [0, 10, 5, 20]"), "response_height_over_sea_m"),
        // the gully ramp's second corner, octave count, wavelengths
        (edit("gully_slope_deg = [8, 30]", "gully_slope_deg = [8, 8]"), "gully_slope_deg"),
        (edit("gully_octaves = 1\ngully_slope_deg = [8, 30]", "gully_octaves = 5\ngully_slope_deg = [8, 30]"), "gully_octaves"),
        (edit("gully_wavelength_m = 44", "gully_wavelength_m = 0"), "gully_wavelength_m"),
        (edit("warp_wavelength_m = 150", "warp_wavelength_m = -3"), "warp_wavelength_m"),
        (
            edit("min_wavelength_m = 12\nlacunarity = 1.93\ngain = 0.55", "min_wavelength_m = 0\nlacunarity = 1.93\ngain = 0.55"),
            "min_wavelength_m",
        ),
        // the weight table is a table, and its trapezoid has four numbers
        (
            edit(
                "when = { slope_deg = [22, 34, 90, 91], curvature",
                "when = [1, 2]\nwhen_unused = { slope_deg = [22, 34, 90, 91], curvature",
            ),
            "when",
        ),
        (edit("when = { slope_deg = [22, 34, 90, 91]", "when = { slope_deg = [22, 34, 90]"), "when.slope_deg"),
        // a key of the table that is not one
        (edit("blend_power = 3", "blend_power = 3\nfoo = 1"), "foo"),
    ];
    for (text, key) in cases {
        let why = refused(&text);
        assert!(why.contains("relief.0") && why.contains(key), "`{key}` not named: {why}");
    }
    // a stamp id with a character outside letters, digits, - and _
    let why = refused(&STAMPS.replacen("stamp = \"rock\"", "stamp = \"rock pack\"", 1));
    assert!(why.contains("rock") && why.contains("stamp"), "{why}");
}

// spec: GEN-239, TEST-251
#[test]
fn relief_breakup_round_trips_omits_zero_and_refuses_invalid_gains() {
    let base = load(NOISE).relief(BodyId(0)).cloned().expect("noise fixture");
    let base_text = base.to_text("0");
    assert!(!base_text.contains("when_breakup"));
    assert!(!base_text.contains("response_slope_breakup"));
    assert!(!base_text.contains("response_height_breakup"));

    // k = 0 and -0.0 are bit-equal to absent in canonical bytes and parsed table.
    let zero_toml = edit(
        "when = { slope_deg = [22, 34, 90, 91], curvature",
        "when_breakup = { slope_deg = 0.0, curvature = -0.0 }\nresponse_slope_breakup = 0.0\nresponse_height_breakup = -0.0\nwhen = { slope_deg = [22, 34, 90, 91], curvature",
    );
    let zero_parsed = load(&zero_toml).relief(BodyId(0)).cloned().expect("zero breakup parses");
    assert_eq!(zero_parsed, base);
    assert_eq!(zero_parsed.canonical_bytes("0"), base.canonical_bytes("0"));

    // Non-zero gains round-trip cleanly without altering WorldDefinition::hash() (WDEF-023).
    let active_toml = edit(
        "when = { slope_deg = [22, 34, 90, 91], curvature = [-1, -1, 0.0015, 0.006], hardness = [0.0, 0.3, 2, 3] }",
        "when = { slope_deg = [22, 34, 90, 91], curvature = [-1, -1, 0.0015, 0.006], hardness = [0.0, 0.3, 2, 3] }\nwhen_breakup = { hardness = 0.2, slope_deg = 8.0 }\nresponse_slope_breakup = 6.0\nresponse_height_over_sea_m = [0, 200, 9000, 10000]\nresponse_height_breakup = 100.0",
    );
    let active_def = load(&active_toml);
    let plain_hash = WorldDefinition::single_planet(6_371_000.0, 14).hash();
    assert_eq!(active_def.hash(), plain_hash);
    let active = active_def.relief(BodyId(0)).cloned().expect("active breakup parses");
    assert_eq!(active.recipes[0].when_breakup, vec![("slope_deg", 8.0), ("hardness", 0.2)]);
    assert_eq!(active.recipes[0].response_slope_breakup, 6.0);
    assert_eq!(active.recipes[0].response_height_breakup, 100.0);
    assert_ne!(active.canonical_bytes("0"), base.canonical_bytes("0"));
    let reparsed = parse_definition(&to_toml(&active_def).unwrap()).unwrap().relief(BodyId(0)).cloned().unwrap();
    assert_eq!(reparsed, active);

    // Invalid gains are refused naming relief.0 and the offending key.
    for (text, key) in [
        (edit("when = {", "when_breakup = { slope_deg = -1.0 }\nwhen = {"), "when_breakup.slope_deg"),
        (edit("when = {", "when_breakup = { slope_deg = nan }\nwhen = {"), "when_breakup.slope_deg"),
        (edit("when = {", "when_breakup = { soil_depth_m = 0.5 }\nwhen = {"), "when_breakup.soil_depth_m"),
        (edit("when = {", "when_breakup = { bogus = 0.5 }\nwhen = {"), "when_breakup.bogus"),
        (edit("amplitude_m = 3.0", "amplitude_m = 3.0\nresponse_slope_breakup = -0.1"), "response_slope_breakup"),
        (edit("amplitude_m = 3.0", "amplitude_m = 3.0\nresponse_slope_breakup = nan"), "response_slope_breakup"),
        (edit("amplitude_m = 3.0", "amplitude_m = 3.0\nresponse_height_breakup = inf"), "response_height_breakup"),
        (edit("amplitude_m = 3.0", "amplitude_m = 3.0\nresponse_height_breakup = 10.0"), "response_height_breakup"),
        (edit("when = {", "when_breakup = { slope_deg = inf }\nwhen = {"), "when_breakup.slope_deg"),
        (edit("response_slope_deg = [20, 45, 90, 91]", "response_slope_breakup = 4.0"), "response_slope_breakup"),
    ] {
        let why = refused(&text);
        assert!(why.contains("relief.0") && why.contains(key), "`{key}` not named: {why}");
    }
}

// spec: GEN-238, GEN-239, WDEF-023
#[test]
fn earth_relief_preset_matches_provisional_wider_ramp_breakup_and_round_trips() {
    let earth = ReliefTable::earth();
    assert_eq!(earth.blend_power, 3);
    assert_eq!(earth.recipes.len(), 2);

    // Provisional E2 rock row: wider-ramp + GEN-239 slope break-up (k = 8.0 deg);
    // meadow adopts micro parameters (slope_floor = 0.5, min_wavelength_m = 1.5, gain = 0.55).
    let fixture = load(STAMPS).relief(BodyId(0)).cloned().expect("fixture holds relief.0");
    let rock = &earth.recipes[0];
    assert_eq!(rock.name, "rock");
    assert!(!rock.fallback);
    assert_eq!(rock.when[0], ("slope_deg", [16.0, 42.0, 90.0, 91.0]));
    assert_eq!(rock.when[1..], fixture.recipes[0].when[1..]);
    assert_eq!(rock.when_breakup, vec![("slope_deg", 8.0)]);
    assert_eq!(rock.response_slope_deg, Some([15.0, 55.0, 90.0, 91.0]));
    assert_eq!(rock.response_slope_breakup, 0.0);
    assert_eq!(rock.response_height_breakup, 0.0);
    assert_eq!(rock.slope_floor, 0.2);
    assert_eq!(rock.amplitude_m, 3.0);
    assert_eq!(rock.method, fixture.recipes[0].method);
    let meadow = &earth.recipes[1];
    assert_eq!(meadow.name, "meadow");
    assert!(meadow.fallback);
    assert_eq!(meadow.when, fixture.recipes[1].when);
    assert_eq!(meadow.when_breakup, fixture.recipes[1].when_breakup);
    assert_eq!(meadow.response_slope_deg, fixture.recipes[1].response_slope_deg);
    assert_eq!(meadow.response_height_over_sea_m, fixture.recipes[1].response_height_over_sea_m);
    assert_eq!(meadow.response_slope_breakup, fixture.recipes[1].response_slope_breakup);
    assert_eq!(meadow.response_height_breakup, fixture.recipes[1].response_height_breakup);
    assert_eq!(meadow.slope_floor, 0.5);
    assert_eq!(meadow.amplitude_m, fixture.recipes[1].amplitude_m);
    assert_eq!(meadow.slope_max_deg, fixture.recipes[1].slope_max_deg);
    match (&meadow.method, &fixture.recipes[1].method) {
        (Method::Noise(em), Method::Noise(fm)) => {
            assert_eq!(em.min_wavelength_m, 1.5);
            assert_eq!(em.gain, 0.55);
            assert_eq!(
                (
                    em.basis,
                    em.wavelength_m,
                    em.lacunarity,
                    em.damping,
                    em.warp_m,
                    em.warp_wavelength_m,
                    em.gully_m,
                    em.gully_wavelength_m,
                    em.gully_octaves,
                    em.gully_slope_deg
                ),
                (
                    fm.basis,
                    fm.wavelength_m,
                    fm.lacunarity,
                    fm.damping,
                    fm.warp_m,
                    fm.warp_wavelength_m,
                    fm.gully_m,
                    fm.gully_wavelength_m,
                    fm.gully_octaves,
                    fm.gully_slope_deg
                )
            );
        }
        other => panic!("expected noise meadow method, got {other:?}"),
    }
    assert_ne!(earth.canonical_bytes("0"), fixture.canonical_bytes("0"));

    // Round-trips cleanly through canonical TOML without altering the single-planet node hash (WDEF-023).
    let mut def = WorldDefinition::single_planet(6_371_000.0, 14);
    let plain_hash = def.hash();
    def.set_relief(BodyId(0), earth.clone());
    assert_eq!(def.hash(), plain_hash, "attaching ReliefTable::earth() must not change the definition node hash");
    let parsed = parse_definition(&to_toml(&def).unwrap()).unwrap();
    assert_eq!(parsed.relief(BodyId(0)), Some(&earth));
}
