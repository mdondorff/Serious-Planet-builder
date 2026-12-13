//! REND-091 (ground-pack-source): the ground pack comes from `--ground-pack DIR`, parsed on every mode that draws and loaded before a device opens; a
//! folder without a loadable pack refuses the run, naming it. Without the option the viewer binds the largest `ground-<N>` under the
//! data root's `library/packs/` (owner's D2, S-GroundTex-5; the lead, 2026-12-12) and `test-render` none.

fn args(a: &[&str]) -> Vec<String> {
    a.iter().map(|s| s.to_string()).collect()
}

// spec: REND-091
#[test]
fn the_ground_pack_option_parses_on_every_mode_that_draws() {
    for mode in ["editor", "test-render"] {
        let o = planet::parse_args(&args(&[mode, "--ground-pack", "some/pack"])).unwrap();
        assert_eq!(o.ground_pack, Some(std::path::PathBuf::from("some/pack")), "{mode}");
        let o = planet::parse_args(&args(&[mode])).unwrap();
        assert_eq!(o.ground_pack, None, "{mode}: none parsed without the option (the viewer discovers one when it loads)");
    }
    let e = planet::parse_args(&args(&["test-render", "--ground-pack"])).unwrap_err();
    assert!(e.contains("--ground-pack"), "{e}");
}

// spec: REND-091
#[test]
fn a_folder_without_a_loadable_pack_is_refused_before_a_device_opens() {
    let dir = std::env::temp_dir().join(format!("planet-no-pack-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // A run that opened a device prints its `adapter:` line first; the refusal must come before it.
    let mut out = Vec::new();
    let e = planet::run(
        &args(&["test-render", "--scene", "material-bench", "--adapter", "software", "--ground-pack", dir.to_str().unwrap()]),
        &mut out,
    )
    .unwrap_err();
    assert!(e.contains(dir.to_str().unwrap()) && e.contains("pack.toml"), "{e}");
    assert!(!String::from_utf8_lossy(&out).contains("adapter:"), "the run opened a device before refusing the pack");
}

// spec: REND-091
#[test]
fn generate_refuses_the_ground_pack() {
    let mut out = Vec::new();
    let e = planet::run(&args(&["generate", "--tile", "0,0,0,0", "--ground-pack", "some/pack"]), &mut out).unwrap_err();
    assert!(e.contains("--ground-pack only applies to `editor` and `test-render`"), "{e}");
}

/// A temporary folder of the test's own, emptied first.
fn scratch(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("planet-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

// spec: REND-091
#[test]
fn the_viewer_discovers_the_largest_ground_pack_under_the_nearest_data_root_and_logs_its_choice() {
    let root = scratch("pack-discovery");
    let deep = root.join("repo").join(".claude").join("worktrees").join("w");
    std::fs::create_dir_all(&deep).unwrap();
    let discover = |starts: &[std::path::PathBuf]| planet::discover_ground_pack(starts).unwrap();
    // The nearest data root wins: an empty packs folder of its own gives no pack, though a data root further up (this machine's, when the temporary
    // folder lies under one) may hold packs.
    let packs = root.join("SeriousPlanetData").join("library").join("packs");
    std::fs::create_dir_all(&packs).unwrap();
    assert_eq!(discover(std::slice::from_ref(&deep)), (None, Vec::new()));
    // A folder not named ground-<N> and a file: ignored, each with a log line; no pack.
    std::fs::create_dir_all(packs.join("experiments")).unwrap();
    std::fs::write(packs.join("ground-4096"), "a file, not a pack").unwrap();
    let (none, log) = discover(std::slice::from_ref(&deep));
    assert_eq!(none, None);
    assert_eq!(log.iter().filter(|l| l.contains("ignored")).count(), 2, "{log:?}");
    // One pack: that one, found from any depth below the data root's parent, its choice logged.
    std::fs::create_dir_all(packs.join("ground-1024")).unwrap();
    let (one, log) = discover(std::slice::from_ref(&deep));
    assert_eq!(one, Some(packs.join("ground-1024")));
    assert!(log.iter().any(|l| l.contains("bound") && l.contains("ground-1024")), "{log:?}");
    // Several: the largest N (numerically, not by name), the others logged as skipped.
    std::fs::create_dir_all(packs.join("ground-512")).unwrap();
    std::fs::create_dir_all(packs.join("ground-2048")).unwrap();
    let (big, log) = discover(std::slice::from_ref(&deep));
    assert_eq!(big, Some(packs.join("ground-2048")));
    for skipped in ["ground-1024", "ground-512"] {
        assert!(log.iter().any(|l| l.contains("skipped") && l.contains(skipped)), "{skipped}: {log:?}");
    }
    // The first start with a data root wins, a later one is not read: two separate data roots, each start under its own.
    let other = scratch("pack-discovery-other");
    let other_packs = other.join("SeriousPlanetData").join("library").join("packs");
    std::fs::create_dir_all(other_packs.join("ground-64")).unwrap();
    assert_eq!(discover(&[deep.clone(), other.clone()]).0, Some(packs.join("ground-2048")));
    assert_eq!(discover(&[other.clone(), deep]).0, Some(other_packs.join("ground-64")));
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&other);
}

// spec: REND-091
#[test]
fn only_the_viewer_window_discovers_its_pack() {
    // The viewer window discovers; its offscreen, no-window, smoke and repro runs and test-render bind none without the option.
    let o = |a: &[&str]| planet::parse_args(&args(a)).unwrap();
    assert!(planet::discovers_ground_pack(&o(&["editor"])));
    for a in [
        &["editor", "--offscreen"][..],
        &["editor", "--no-window"][..],
        &["editor", "--smoke"][..],
        &["editor", "--repro", "some.bundle"][..],
        &["test-render", "--scene", "material-bench"][..],
    ] {
        assert!(!planet::discovers_ground_pack(&o(a)), "{a:?}");
    }
}

// spec: REND-091
#[test]
fn test_render_binds_no_pack_without_the_option_whatever_the_machine_holds() {
    // The scenes' pixels never depend on the data a machine holds: without `--ground-pack` a test-render run binds none, here even below a data
    // root of this machine.
    let o = planet::parse_args(&args(&["test-render", "--scene", "material-bench"])).unwrap();
    assert!(planet::ground_pack(&o).unwrap().is_none());
}
