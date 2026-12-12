//! REND-091 (ground-pack-source): the ground pack comes from `--ground-pack DIR`, parsed on every mode that draws and loaded before a device opens; a
//! folder without a loadable pack refuses the run, naming it. Without the option the viewer binds the one pack under the data root's
//! `library/packs/` (owner's D2, S-GroundTex-5) and `test-render` none.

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
fn the_viewer_discovers_the_one_pack_under_the_data_root_and_refuses_several() {
    let root = scratch("pack-discovery");
    let deep = root.join("repo").join(".claude").join("worktrees").join("w");
    std::fs::create_dir_all(&deep).unwrap();
    // The nearest data root wins: an empty packs folder of its own gives no pack, though a data root further up (this machine's, when the temporary
    // folder lies under one) may hold packs.
    let packs = root.join("SeriousPlanetData").join("library").join("packs");
    std::fs::create_dir_all(&packs).unwrap();
    assert_eq!(planet::discover_ground_pack(&[deep.clone()]).unwrap(), None);
    // One pack folder: that one, found from any depth below the data root's parent (a file beside it is no pack).
    std::fs::create_dir_all(packs.join("ground-1024")).unwrap();
    std::fs::write(packs.join("README.txt"), "not a pack").unwrap();
    assert_eq!(planet::discover_ground_pack(&[deep.clone()]).unwrap(), Some(packs.join("ground-1024")));
    // The first start with a data root wins; a later one is not read.
    assert_eq!(planet::discover_ground_pack(&[root.join("nowhere"), deep.clone()]).unwrap(), Some(packs.join("ground-1024")));
    // Several: refused, naming each and the option.
    std::fs::create_dir_all(packs.join("ground-2048")).unwrap();
    let e = planet::discover_ground_pack(&[deep]).unwrap_err();
    assert!(e.contains("ground-1024") && e.contains("ground-2048") && e.contains("--ground-pack"), "{e}");
    let _ = std::fs::remove_dir_all(&root);
}

// spec: REND-091
#[test]
fn test_render_binds_no_pack_without_the_option_whatever_the_machine_holds() {
    // The scenes' pixels never depend on the data a machine holds: without `--ground-pack` a test-render run binds none, here even below a data
    // root of this machine.
    let o = planet::parse_args(&args(&["test-render", "--scene", "material-bench"])).unwrap();
    assert!(planet::ground_pack(&o).unwrap().is_none());
}
