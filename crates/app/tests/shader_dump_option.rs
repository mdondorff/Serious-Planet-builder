//! BUILD-093: `--shader-dump DIR` writes the terrain's composed WGSL on the modes that draw; `generate` refuses it.

fn args(a: &[&str]) -> Vec<String> {
    a.iter().map(|s| s.to_string()).collect()
}

// spec: BUILD-093, TEST-236
#[test]
fn the_shader_dump_option_parses_on_every_mode_that_draws() {
    for mode in ["editor", "test-render"] {
        let o = planet::parse_args(&args(&[mode, "--shader-dump", "some/dir"])).unwrap();
        assert_eq!(o.shader_dump, Some(std::path::PathBuf::from("some/dir")), "{mode}");
        assert_eq!(planet::parse_args(&args(&[mode])).unwrap().shader_dump, None, "{mode}: no dump without the option");
    }
    let e = planet::parse_args(&args(&["test-render", "--shader-dump"])).unwrap_err();
    assert!(e.contains("--shader-dump"), "{e}");
}

// spec: BUILD-093, TEST-236
#[test]
fn generate_refuses_the_shader_dump() {
    let mut out = Vec::new();
    let e = planet::run(&args(&["generate", "--tile", "0,0,0,0", "--shader-dump", "some/dir"]), &mut out).unwrap_err();
    assert!(e.contains("--shader-dump only applies to `editor` and `test-render`"), "{e}");
}
