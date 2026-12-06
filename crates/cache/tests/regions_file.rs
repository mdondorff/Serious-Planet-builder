//! The regions file (WDEF-019) and the options of `bake-region` (BUILD-078): the format, its refusals, the shared box rule against `RegionSpec::check`, the paths and the plan.

use std::path::{Path, PathBuf};

use planet_cache::regions_file::*;

fn entry(name: &str, face: u8, b: (u32, u32, u32, u32)) -> RegionEntry {
    RegionEntry { name: name.into(), face, tiles_per_edge: 128, i0: b.0, j0: b.1, i1: b.2, j1: b.3 }
}

fn s(v: &[&str]) -> Vec<String> {
    v.iter().map(|x| x.to_string()).collect()
}

// spec: WDEF-019
#[test]
fn the_file_round_trips_and_reads_the_owners_format() {
    let text = "format_version = 1\n\n[[region]]\nname = \"alps\"\nface = 1\ntiles_per_edge = 128\ni0 = 40\nj0 = 50\ni1 = 43\nj1 = 52\n";
    let f = RegionsFile::parse(text).unwrap();
    assert_eq!(f.regions, vec![entry("alps", 1, (40, 50, 43, 52))]);
    assert_eq!(f.to_toml(), text);
    let two = RegionsFile { regions: vec![entry("a", 0, (3, 3, 4, 4)), entry("b-2_x", 5, (120, 120, 124, 123))] };
    assert_eq!(RegionsFile::parse(&two.to_toml()).unwrap(), two);
    assert_eq!(RegionsFile::parse("format_version = 1\n").unwrap(), RegionsFile::default());
}

// spec: WDEF-019
#[test]
fn the_file_refuses_what_it_does_not_define_naming_it() {
    let ok = "[[region]]\nname = \"a\"\nface = 1\ntiles_per_edge = 128\ni0 = 4\nj0 = 4\ni1 = 5\nj1 = 5\n";
    for (text, want) in [
        (ok.to_string(), "no format_version"),
        (format!("format_version = 2\n{ok}"), "format_version 2"),
        (format!("format_version = \"1\"\n{ok}"), "not an integer"),
        (format!("format_version = 1\nextra = 3\n{ok}"), "unknown key 'extra'"),
        (format!("format_version = 1\n{}", ok.replace("j1 = 5", "j1 = 5\nstatus = \"ready\"")), "unknown key 'status'"),
        (format!("format_version = 1\n{}", ok.replace("i0 = 4\n", "")), "i0 is missing"),
        (format!("format_version = 1\n{}", ok.replace("i0 = 4", "i0 = -1")), "i0 = -1"),
        (format!("format_version = 1\n{}", ok.replace("face = 1", "face = 1.5")), "face is a float"),
        (format!("format_version = 1\n{}", ok.replace("\"a\"", "\"Big Name\"")), "'Big Name'"),
        (format!("format_version = 1\n{ok}\n{ok}"), "region 'a' twice"),
        ("format_version = 1\nregion = 3\n".to_string(), "not an array"),
        ("format_version = = 1".to_string(), "the regions file"),
    ] {
        let e = RegionsFile::parse(&text).unwrap_err();
        assert!(e.contains(want), "{want:?} not in {e:?}");
    }
}

// spec: WDEF-019
#[test]
fn a_missing_file_is_empty_and_a_write_replaces_the_file_whole() {
    let dir = std::env::temp_dir().join(format!("planet-wdef019-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let path = default_path(&dir.join("world"));
    assert_eq!(path, dir.join("world").join("regions.toml"));
    assert_eq!(RegionsFile::read(&path).unwrap(), RegionsFile::default());
    let f = RegionsFile { regions: vec![entry("alps", 1, (40, 50, 43, 52))] };
    f.write(&path).unwrap();
    assert_eq!(RegionsFile::read(&path).unwrap(), f);
    let g = RegionsFile { regions: vec![entry("andes", 2, (60, 60, 61, 61))] };
    g.write(&path).unwrap();
    assert_eq!(RegionsFile::read(&path).unwrap(), g);
    let left: Vec<_> = std::fs::read_dir(path.parent().unwrap()).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert_eq!(left.len(), 1, "no temporary file is left: {left:?}");
    assert_eq!(commit_dir(&path, "alps"), dir.join("world").join("regions").join("alps"));
    let _ = std::fs::remove_dir_all(&dir);
}

// spec: WDEF-019
#[test]
fn every_box_the_shared_rule_accepts_passes_region_spec_check_and_its_neighbours_outside_do_not() {
    let l = RegionLayout::PRODUCTION;
    assert_eq!(l.tiles_per_edge(), 128);
    let (lo, hi) = l.allowed_tiles();
    assert_eq!((lo, hi), (3, 124), "the margin of {SOLVE_MARGIN_CELLS} regional cells in tiles of 96");
    let mut accepted = 0;
    for face in 0..6u8 {
        for w in MIN_TILES..=MAX_TILES {
            for h in MIN_TILES..=MAX_TILES {
                for (i0, j0) in [(lo, lo), (hi + 1 - w, hi + 1 - h), (lo, hi + 1 - h), (60, 61)] {
                    let (i1, j1) = (i0 + w - 1, j0 + h - 1);
                    check_box(&l, face, 128, i0, j0, i1, j1).unwrap_or_else(|e| panic!("({i0}, {j0}) {w}x{h}: {e}"));
                    let e = entry("r", face, (i0, j0, i1, j1));
                    e.check(&l).unwrap();
                    e.region_spec(&l, 14, 6_371_000.0, 4, 9, true).check().unwrap();
                    accepted += 1;
                    // One tile further out on any side is refused, and so is RegionSpec::check where the margin leaves the face.
                    for (a, b, c, d) in
                        [(i0 - 1, j0, i1 - 1, j1), (i0, j0 - 1, i1, j1 - 1), (i0 + 1, j0, i1 + 1, j1), (i0, j0 + 1, i1, j1 + 1)]
                    {
                        if a < lo || b < lo || c > hi || d > hi {
                            let err = check_box(&l, face, 128, a, b, c, d).unwrap_err();
                            assert!(err.contains("solve margin"), "{err}");
                        }
                    }
                }
            }
        }
    }
    assert_eq!(accepted, 6 * 9 * 4);
    // The tile just outside the band also fails RegionSpec::check itself: the band is the spec's, not stricter by a tile.
    let outside = entry("r", 0, (lo - 1, lo, lo, lo + 1)).region_spec(&l, 14, 6_371_000.0, 4, 9, true);
    assert!(outside.check().is_err(), "tile {} is outside the margin", lo - 1);
    for (b, want) in [((10, 10, 10, 11), "1 x 2"), ((10, 10, 14, 11), "5 x 2"), ((11, 10, 10, 11), "empty")] {
        let err = check_box(&l, 0, 128, b.0, b.1, b.2, b.3).unwrap_err();
        assert!(err.contains(want), "{want:?} not in {err}");
    }
    assert!(check_box(&l, 6, 128, 10, 10, 11, 11).unwrap_err().contains("face 6"));
    assert!(check_box(&l, 0, 64, 10, 10, 11, 11).unwrap_err().contains("128 a face edge"));
    assert!(entry("A", 0, (10, 10, 11, 11)).check(&l).unwrap_err().contains("'A'"));
}

// spec: WDEF-019
#[test]
fn the_box_rule_equals_region_spec_check_at_every_position_of_both_layouts() {
    let small = RegionLayout { regional: 128, tile: 64, halo: 24, margin: 6, rounds: 2, res: 1024, holes: false };
    for l in [RegionLayout::PRODUCTION, small] {
        let n = l.tiles_per_edge();
        let mut accepted = 0;
        for side in [MIN_TILES, MAX_TILES] {
            for j0 in 0..=n - side {
                for i0 in 0..=n - side {
                    let (i1, j1) = (i0 + side - 1, j0 + side - 1);
                    let rule = check_box(&l, 1, n, i0, j0, i1, j1).is_ok();
                    let spec = entry("r", 1, (i0, j0, i1, j1)).region_spec(&l, 14, 6_371_000.0, 2, 9, true).check().is_ok();
                    assert_eq!(rule, spec, "{l:?}: box ({i0}, {j0}) side {side}");
                    accepted += usize::from(rule);
                }
            }
        }
        let (lo, hi) = l.allowed_tiles();
        let span = (hi - lo + 1) as usize;
        assert_eq!(accepted, (span - 1).pow(2) + (span - 3).pow(2), "{l:?}: every position inside tiles {lo}..={hi}");
    }
    assert!(check_box(&RegionLayout::PRODUCTION, 0, 128, 0, 0, u32::MAX, 1).is_err(), "a huge box is refused, not an overflow");
}

// spec: WDEF-019
#[test]
fn a_layout_that_cannot_bake_a_box_is_refused_naming_why() {
    let p = RegionLayout::PRODUCTION;
    p.check().unwrap();
    for (l, want) in [
        (RegionLayout { tile: 4, ..p }, "tile of 4"),
        (RegionLayout { tile: 764, ..p }, "tile of 764"),
        (RegionLayout { halo: 384, ..p }, "halo of 384"),
        (RegionLayout { res: 1024, ..p }, "coarser"),
        (RegionLayout { margin: 96, ..p }, "margin of 96"),
    ] {
        let e = l.check().unwrap_err();
        assert!(e.contains(want), "{want:?} not in {e}");
        assert!(check_box(&l, 0, l.tiles_per_edge(), 40, 40, 41, 41).is_err());
    }
}

// spec: BUILD-078
#[test]
fn the_options_take_the_world_folder_or_a_seed_with_a_file() {
    let a = BakeArgs::parse(&s(&["--world", "w/def.toml", "--items", "w/items", "--name", "alps", "--force", "--threads", "3"])).unwrap();
    assert_eq!(a.regions, Path::new("w").join("regions.toml"));
    assert_eq!((a.items.clone(), a.name.as_deref(), a.force, a.threads), (Some(PathBuf::from("w/items")), Some("alps"), true, 3));
    let w = Path::new("w").join("regions.toml").display().to_string();
    let w = w.as_str();
    assert_eq!(a.open_command(), format!("cargo run --release -p planet -- editor --world w/def.toml --items w/items --regions {w}"));
    let b = BakeArgs::parse(&s(&["--world", "w/def.toml", "--regions", "x.toml"])).unwrap();
    assert_eq!(b.regions, PathBuf::from("x.toml"));
    let c = BakeArgs::parse(&s(&["--seed", "14", "--regions", "r.toml"])).unwrap();
    assert_eq!((c.seed, c.world.as_ref()), (Some(14), None));
    assert_eq!(c.open_command(), "cargo run --release -p planet -- editor --seed 14 --regions r.toml", "no --commit (D2)");
    for (args, want) in [
        (vec!["--seed", "14"], "--seed needs --regions"),
        (vec!["--seed", "14", "--world", "w.toml"], "exclude each other"),
        (vec![], "give --world F or --seed N"),
        (vec!["--world"], "--world needs"),
        (vec!["--world", "w.toml", "--bogus"], "unknown option '--bogus'"),
    ] {
        let e = BakeArgs::parse(&s(&args)).unwrap_err();
        assert!(e.contains(want) && e.contains("usage"), "{want:?} not in {e}");
    }
}

// spec: BUILD-078
#[test]
fn the_plan_checks_every_box_before_any_bake_and_skips_ready_regions_unless_forced() {
    let dir = std::env::temp_dir().join(format!("planet-build078-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let args = BakeArgs::parse(&s(&["--seed", "14", "--regions", dir.join("regions.toml").to_str().unwrap()])).unwrap();
    let l = RegionLayout::PRODUCTION;
    let f = RegionsFile { regions: vec![entry("a", 1, (40, 40, 41, 41)), entry("b", 1, (50, 50, 53, 53))] };
    let plan = bake_plan(&f, &args, &l, 7).unwrap();
    assert_eq!(
        plan.iter().map(|(e, s, b)| (e.name.as_str(), *s, *b)).collect::<Vec<_>>(),
        [("a", RegionState::Unbaked, true), ("b", RegionState::Unbaked, true)]
    );
    let one = BakeArgs { name: Some("b".into()), ..args.clone() };
    assert_eq!(bake_plan(&f, &one, &l, 7).unwrap().len(), 1);
    assert!(bake_plan(&f, &BakeArgs { name: Some("c".into()), ..args.clone() }, &l, 7).unwrap_err().contains("no region 'c'"));
    assert!(bake_plan(&RegionsFile::default(), &args, &l, 7).unwrap_err().contains("holds no region"));
    let bad = RegionsFile { regions: vec![entry("a", 1, (40, 40, 41, 41)), entry("edge", 1, (0, 40, 1, 41))] };
    assert!(
        bake_plan(&bad, &args, &l, 7).unwrap_err().contains("region 'edge'"),
        "a bad box anywhere stops the plan before the first bake"
    );
    let named = BakeArgs { name: Some("a".into()), ..args.clone() };
    assert!(bake_plan(&bad, &named, &l, 7).unwrap_err().contains("region 'edge'"), "also when --name picks another box");
    // An unreadable commit file is stale (a rebake replaces it), a missing one unbaked.
    let cdir = commit_dir(&args.regions, "a");
    std::fs::create_dir_all(&cdir).unwrap();
    assert_eq!(region_state(&f.regions[0], &l, &args.regions, 7), RegionState::Unbaked);
    std::fs::write(cdir.join(planet_cache::l_writer::COMMIT_FILE), "not a commit").unwrap();
    assert_eq!(region_state(&f.regions[0], &l, &args.regions, 7), RegionState::Stale);
    let _ = std::fs::remove_dir_all(&dir);
}

// spec: BUILD-078
#[test]
fn the_open_line_carries_the_regions_file_and_quotes_paths_with_a_space() {
    let a = BakeArgs::parse(&s(&["--world", "My World/def.toml", "--items", "My World/items"])).unwrap();
    let line = a.open_command();
    let regions = Path::new("My World").join("regions.toml").display().to_string();
    assert_eq!(
        line,
        format!("cargo run --release -p planet -- editor --world \"My World/def.toml\" --items \"My World/items\" --regions \"{regions}\"")
    );
    assert!(!line.contains("--commit"), "the editor opens every ready region of the file (D2)");
    // The one-commit form the editor's per-box Open prints (VIEW-069), quoted the same way.
    let commit = Path::new("My World").join("regions").join("alps").display().to_string();
    assert_eq!(
        a.open_commit_command(&commit_dir(&a.regions, "alps")),
        format!("cargo run --release -p planet -- editor --world \"My World/def.toml\" --items \"My World/items\" --commit \"{commit}\"")
    );
    assert_eq!(shell_path(Path::new("plain/path.toml")), "plain/path.toml");
    assert_eq!(shell_path(Path::new("a b")), "\"a b\"");
}

// spec: BUILD-078
#[test]
fn progress_lines_come_at_most_once_every_ten_seconds_with_the_step_percent_and_time_left() {
    let mut p = BakeProgress::new("alps");
    // Nothing in the first interval, however many steps arrive.
    assert_eq!(p.step(0.0, BakeStep::Base), None);
    assert_eq!(p.step(9.9, BakeStep::Front), None);
    // The first line at 10 s: the front, its percent and the estimate from the done fraction.
    let line = p.step(16.0, BakeStep::Tiles { done: 0, total: 16 }).expect("a line after 10 s");
    assert!(line.starts_with("region alps: L tiles 0/16, 26 % done, about 46 s left (16 s so far)"), "{line}");
    // Steps inside the next interval print nothing; the tiles' own rate gives the time left once a tile is done.
    let mut lines = vec![];
    for k in 1..=16 {
        let t = 16.0 + 5.0 * k as f64;
        if let Some(l) = p.step(t, BakeStep::Tiles { done: k, total: 16 }) {
            lines.push((t, l));
        }
    }
    assert_eq!(lines.iter().map(|(t, _)| *t).collect::<Vec<_>>(), [26.0, 36.0, 46.0, 56.0, 66.0, 76.0, 86.0, 96.0], "one line per 10 s");
    assert!(lines[0].1.contains("L tiles 2/16, 35 % done, about 1 min 10 s left (26 s so far)"), "{}", lines[0].1);
    assert!(lines[7].1.contains("L tiles 16/16, 100 % done, about 0 s left (1 min 36 s so far)"), "{}", lines[7].1);
    // A tick between steps prints only when due, and a bake with no step done yet has no estimate.
    let mut q = BakeProgress::new("b");
    q.step(0.0, BakeStep::Base);
    assert_eq!(q.tick(5.0), None);
    assert!(q.tick(10.0).unwrap().contains("base lattice, 0 % done, time left unknown (10 s so far)"));
    assert_eq!(q.tick(19.0), None);
    assert_eq!(BakeStep::Tiles { done: 16, total: 16 }.done_fraction(), 1.0);
}

// spec: WDEF-019, TEST-168
#[test]
fn the_inputs_id_holds_every_stage_version_and_moves_with_each() {
    use planet_cache::regions_file::{region_inputs_id, region_inputs_id_for, region_stage_versions};
    use planet_generators::bake::{hydro::H1_HYDRO_VERSION, BAKE_KERNEL_VERSION, PASS2_KERNEL_VERSION};
    let def = planet_world_def::WorldDefinition::single_planet(6_371_000.0, 14);
    let seed = 14;
    let versions = region_stage_versions();
    assert_eq!(region_inputs_id(&def, seed), region_inputs_id_for(&def, seed, &versions));
    let find =
        |name: &str| versions.iter().find(|(n, _)| n.starts_with(name)).unwrap_or_else(|| panic!("no stage {name} in {versions:?}")).1;
    assert_eq!(find("K5"), BAKE_KERNEL_VERSION, "K5 is the pass-1 kernels' version");
    assert_eq!(find("H1"), H1_HYDRO_VERSION);
    assert_eq!(find("K7"), PASS2_KERNEL_VERSION, "K7 is pass 2's version");
    assert_eq!(find("lakes"), planet_generators::bake::lakes::LAKES_VERSION);
    assert_eq!(find("region front"), planet_cache::region_bake::REGION_FRONT_VERSION);
    assert_eq!(find("graph build"), planet_generators::bake::channel_graph::GRAPH_BUILD_VERSION);
    assert_eq!(find("graph layout"), planet_cache::graph_store::GRAPH_VERSION);
    assert_eq!(find("channel lines"), planet_cache::regions_file::LEGACY_CHANNEL_LINES_VERSION);
    assert_eq!(find("C1 reader"), planet_generators::global::READER_C1_VERSION);
    assert_eq!(find("coarse generator"), planet_generators::global::GLOBAL_VERSION);
    assert_eq!(find("L codec"), u32::from(planet_cache::layer_l::L_CODEC_VERSION));
    assert_eq!(find("commit format"), planet_cache::l_writer::COMMIT_VERSION);
    assert_eq!(
        find("lake rims"),
        u32::from(planet_cache::layer_l::RIM_FLOORS_VERSION),
        "the lake rims stage is the L tile's rim version (GEN-206)"
    );
    assert_eq!(find("region lattice"), planet_cache::regions_file::REGION_LATTICE_VERSION);
    assert_eq!(versions.len(), 14, "a stage added to the list needs its line here");
    let base = region_inputs_id_for(&def, seed, &versions);
    for k in 0..versions.len() {
        let mut raised: Vec<(&str, u32)> = versions.to_vec();
        raised[k].1 += 1;
        assert_ne!(region_inputs_id_for(&def, seed, &raised), base, "raising the version of '{}' leaves the id as it was", versions[k].0);
    }
    let ids: std::collections::HashSet<u64> = (0..versions.len())
        .map(|k| {
            let mut raised: Vec<(&str, u32)> = versions.to_vec();
            raised[k].1 += 1;
            region_inputs_id_for(&def, seed, &raised)
        })
        .collect();
    assert_eq!(ids.len(), versions.len(), "two stages' bumps give the same id");
}

// spec: BUILD-078, TEST-168
#[test]
fn bake_region_takes_rivers_on_or_off() {
    use planet_cache::regions_file::RIVERS_DEFAULT;
    let a = |extra: &[&str]| {
        let mut v: Vec<String> = ["--seed", "14", "--regions", "r.toml"].iter().map(|s| s.to_string()).collect();
        v.extend(extra.iter().map(|s| s.to_string()));
        BakeArgs::parse(&v)
    };
    assert_eq!(a(&[]).unwrap().rivers, RIVERS_DEFAULT);
    assert!(a(&["--rivers", "on"]).unwrap().rivers);
    assert!(!a(&["--rivers", "off"]).unwrap().rivers);
    let e = a(&["--rivers", "maybe"]).unwrap_err();
    assert!(e.contains("on or off") && e.contains("usage:"), "{e}");
    assert!(a(&["--rivers"]).unwrap_err().contains("--rivers needs"));
}

// spec: WDEF-019, GEN-177, TEST-168
#[test]
fn a_commit_without_rivers_never_reads_as_one_with_them() {
    let l = RegionLayout::PRODUCTION;
    let e = entry("r", 0, (60, 61, 61, 62));
    let (on, off) = (e.region_spec(&l, 14, 6_371_000.0, 1, 9, true), e.region_spec(&l, 14, 6_371_000.0, 1, 9, false));
    assert!(on.rivers && !off.rivers);
    assert_ne!(on.effective_inputs_id(), off.effective_inputs_id(), "the commit's key identity holds the flag");
    assert_eq!(on.effective_inputs_id(), e.region_spec(&l, 14, 6_371_000.0, 4, 9, true).effective_inputs_id(), "the threads do not enter");
}

// spec: BUILD-078, VIEW-079, TEST-168
#[test]
fn the_open_line_names_a_rivers_mode_other_than_the_default() {
    let on_default = BakeArgs::parse(&s(&["--seed", "14", "--regions", "r.toml"])).unwrap();
    assert!(!on_default.open_command().contains("--rivers"), "the default mode is not named: {}", on_default.open_command());
    let other =
        BakeArgs::parse(&s(&["--seed", "14", "--regions", "r.toml", "--rivers", if RIVERS_DEFAULT { "off" } else { "on" }])).unwrap();
    let want = format!(" --rivers {}", if RIVERS_DEFAULT { "off" } else { "on" });
    assert!(other.open_command().ends_with(&want), "{}", other.open_command());
}

// spec: GEN-193, BUILD-078, TEST-169
#[test]
fn a_command_that_names_no_rivers_bakes_without_them_and_prints_the_mode_only_when_it_is_on() {
    use planet_cache::regions_file::RIVERS_DEFAULT;
    assert!(!std::hint::black_box(RIVERS_DEFAULT), "ADR 0132: rivers are off unless asked for");
    let none = BakeArgs::parse(&s(&["--seed", "14", "--regions", "r.toml"])).unwrap();
    assert!(!none.rivers, "no --rivers: off");
    assert!(!none.open_command().contains("--rivers"), "the default mode is not named: {}", none.open_command());
    let on = BakeArgs::parse(&s(&["--seed", "14", "--regions", "r.toml", "--rivers", "on"])).unwrap();
    assert!(on.rivers && on.open_command().ends_with(" --rivers on"), "{}", on.open_command());
    let off = BakeArgs::parse(&s(&["--seed", "14", "--regions", "r.toml", "--rivers", "off"])).unwrap();
    assert!(!off.rivers && !off.open_command().contains("--rivers"), "{}", off.open_command());
    // a regions file names no rivers (the format has no such key), so its entries take the default
    let e = entry("r", 0, (60, 61, 61, 62));
    let l = RegionLayout::PRODUCTION;
    let spec = e.region_spec(&l, 14, 6_371_000.0, 1, 9, none.rivers);
    assert!(!spec.rivers);
    assert_eq!(
        spec.effective_inputs_id(),
        e.region_spec(&l, 14, 6_371_000.0, 1, 9, off.rivers).effective_inputs_id(),
        "a flagless bake is a `--rivers off` bake"
    );
    assert_ne!(
        spec.effective_inputs_id(),
        e.region_spec(&l, 14, 6_371_000.0, 1, 9, true).effective_inputs_id(),
        "rivers on keeps its own identity"
    );
}

// spec: GEN-212, TEST-198
#[test]
fn the_height_bounds_of_a_region_spec_are_the_earth_presets() {
    let l = RegionLayout::PRODUCTION;
    let e = entry("r", 0, (60, 60, 61, 61));
    let spec = e.region_spec(&l, 14, 6_371_000.0, 1, 9, true);
    assert_eq!(spec.height_bounds, planet_cache::regions_file::EARTH_HEIGHT_BOUNDS);
    assert_eq!((spec.body, spec.sea_level_m), (planet_cache::region_bake::BODY_PLANET, planet_cache::region_bake::DEFAULT_SEA_LEVEL_M));
}
