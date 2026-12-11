//! REND-091 (ground-pack-source): the ground pack comes from `--ground-pack DIR` alone (owner, 2026-12-11), parsed on every mode that draws and
//! loaded before a device opens; a folder without a loadable pack refuses the run, naming it.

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
        assert_eq!(o.ground_pack, None, "{mode}: no pack without the option");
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
