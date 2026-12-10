//! `cargo xtask look-compare` (BUILD-085): N variants of one pose file drawn through the production path (`test-render --scene capture-stills`), put on one sheet a pose with a diff panel of
//! each variant against the first (the `look_compare` example of `planet-cache`), and, for a variant with a crop store, its step rows (`look-sheet --steps [--scale M]`). It composes pictures and
//! picks nothing. Std only: this module plans the commands and writes `variants.txt`; the pictures are made by the examples and the binary.

use crate::util::{run, Res};
use std::path::{Path, PathBuf};

const USAGE: &str = "usage: cargo xtask look-compare --poses FILE [--scene capture-stills|material-bench] [--size WxH] [--seed N] [--adapter software|hardware] [--run NAME] [--scale M] \
--variant NAME [--bin EXE] [--commit DIR | --store DIR] [--env KEY=VALUE]... [--look FILE] [--what TEXT] [--crops DIR] --variant NAME ...  (two or more variants; the options after a --variant are that variant's)";

/// One variant: how its stills are drawn.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Variant {
    pub name: String,
    pub what: String,
    /// The binary; empty: this checkout's release build of `planet`.
    pub bin: String,
    /// `--commit DIR` or `--store DIR`, as the flag and its value.
    pub world: Option<(String, String)>,
    pub env: Vec<(String, String)>,
    pub crops: String,
    /// spike/sgt4-e4: the variant's look file (`test-render --look`); empty: none.
    pub look: String,
}

/// The parsed command line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Opts {
    pub poses: String,
    /// The scene that draws the stills: `capture-stills` (a world, the default) or `material-bench` (the synthetic bench of REND-073, no world; spike/e5-gpu, S-GroundTex-3 E5).
    pub scene: String,
    pub size: Option<String>,
    pub seed: Option<String>,
    pub adapter: String,
    pub run: String,
    pub scale: Option<String>,
    pub variants: Vec<Variant>,
}

fn plain(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Parses the command line (see [`USAGE`]). Refuses an option it does not know, a value that is missing, fewer than two variants, a name that is not a plain word or is given twice, an option
/// of a variant before the first `--variant`, `--commit` together with `--store`, and a `--scale` when no variant has crops.
pub fn parse(args: &[String]) -> Result<Opts, String> {
    let mut o = Opts {
        poses: String::new(),
        scene: "capture-stills".into(),
        size: None,
        seed: None,
        adapter: "hardware".into(),
        run: String::new(),
        scale: None,
        variants: Vec::new(),
    };
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut value = |what: &str| -> Result<String, String> {
            it.next().filter(|v| !v.starts_with("--")).cloned().ok_or(format!("{what} needs a value ({USAGE})"))
        };
        match a.as_str() {
            "--poses" => o.poses = value(a)?,
            "--size" => o.size = Some(value(a)?),
            "--seed" => o.seed = Some(value(a)?),
            "--adapter" => {
                o.adapter = value(a)?;
                if o.adapter != "software" && o.adapter != "hardware" {
                    return Err(format!("--adapter is software or hardware, not `{}` ({USAGE})", o.adapter));
                }
            }
            "--run" => o.run = value(a)?,
            "--scene" => {
                o.scene = value(a)?;
                if o.scene != "capture-stills" && o.scene != "material-bench" {
                    return Err(format!("--scene is capture-stills or material-bench, not `{}` ({USAGE})", o.scene));
                }
            }
            "--scale" => o.scale = Some(value(a)?),
            "--variant" => {
                let name = value(a)?;
                if !plain(&name) {
                    return Err(format!("variant name `{name}`: letters, digits, - and _ ({USAGE})"));
                }
                if o.variants.iter().any(|v| v.name == name) {
                    return Err(format!("variant {name} given twice ({USAGE})"));
                }
                o.variants.push(Variant { name, ..Variant::default() });
            }
            "--bin" | "--commit" | "--store" | "--env" | "--what" | "--crops" | "--look" => {
                let v = value(a)?;
                let cur = o.variants.last_mut().ok_or(format!("{a} comes before any --variant ({USAGE})"))?;
                match a.as_str() {
                    "--bin" => cur.bin = v,
                    "--what" => {
                        if v.chars().any(char::is_control) {
                            return Err(format!("--what is one line ({USAGE})"));
                        }
                        cur.what = v;
                    }
                    "--crops" => cur.crops = v,
                    "--look" => cur.look = v,
                    "--env" => {
                        let (k, val) = v.split_once('=').ok_or(format!("--env wants KEY=VALUE, not `{v}` ({USAGE})"))?;
                        if k.is_empty() {
                            return Err(format!("--env wants KEY=VALUE, not `{v}` ({USAGE})"));
                        }
                        cur.env.push((k.to_string(), val.to_string()));
                    }
                    flag => {
                        if cur.world.is_some() {
                            return Err(format!("variant {}: one of --commit and --store, once ({USAGE})", cur.name));
                        }
                        cur.world = Some((flag.to_string(), v));
                    }
                }
            }
            other => return Err(format!("unknown option '{other}' ({USAGE})")),
        }
    }
    if o.poses.is_empty() {
        return Err(format!("--poses FILE is required ({USAGE})"));
    }
    if o.variants.len() < 2 {
        return Err(format!("a comparison needs two or more variants, not {} ({USAGE})", o.variants.len()));
    }
    if o.scene == "capture-stills" {
        if let Some(v) = o.variants.iter().find(|v| v.world.is_none()) {
            return Err(format!("variant {}: --commit DIR or --store DIR is required ({USAGE})", v.name));
        }
    } else if let Some(v) = o.variants.iter().find(|v| v.world.is_some()) {
        return Err(format!("variant {}: the material bench draws no world: no --commit or --store ({USAGE})", v.name));
    }
    if o.scale.is_some() && o.variants.iter().all(|v| v.crops.is_empty()) {
        return Err(format!("--scale sets the step column's scale: it needs a variant with --crops ({USAGE})"));
    }
    if let Some(s) = &o.scale {
        if !s.parse::<f64>().is_ok_and(|x| x.is_finite() && x > 0.0) {
            return Err(format!("--scale `{s}`: a positive number of metres ({USAGE})"));
        }
    }
    Ok(o)
}

/// Where a run's files go: `target/review/look-compare/<run>/`; the run's name defaults to the poses file's stem.
pub fn run_dir(root: &Path, o: &Opts) -> PathBuf {
    let name = if o.run.is_empty() {
        Path::new(&o.poses).file_stem().map_or("run".to_string(), |s| s.to_string_lossy().into_owned())
    } else {
        o.run.clone()
    };
    root.join("target/review/look-compare").join(name)
}

/// The arguments of `<bin> test-render ...` for one variant: the scene `capture-stills` over the variant's commit or store, its stills in `<out>/stills/<name>/`.
pub fn still_args(o: &Opts, v: &Variant, out: &Path) -> Vec<String> {
    let mut a: Vec<String> = ["test-render", "--scene", &o.scene, "--adapter", &o.adapter].iter().map(|s| s.to_string()).collect();
    if let Some((flag, dir)) = &v.world {
        a.extend([flag.clone(), dir.clone()]);
    }
    a.extend([
        "--poses".to_string(),
        o.poses.clone(),
        "--out-dir".to_string(),
        out.join("stills").join(&v.name).to_string_lossy().replace('\\', "/"),
    ]);
    if let Some(s) = &o.size {
        a.extend(["--size".to_string(), s.clone()]);
    }
    if let Some(s) = &o.seed {
        a.extend(["--seed".to_string(), s.clone()]);
    }
    if !v.look.is_empty() {
        a.extend(["--look".to_string(), v.look.clone()]);
    }
    // Every still prints its variant (VIEW-069's `--note`): `<name> - <what>`, or the name alone when the variant says nothing of itself. The bench prints its own label and takes no note.
    if o.scene == "capture-stills" {
        a.extend(["--note".to_string(), if v.what.is_empty() { v.name.clone() } else { format!("{} - {}", v.name, v.what) }]);
    }
    a
}

/// The `variants.txt` of a run (`planet_cache::look_compare::parse_variants` reads it back).
pub fn variants_text(o: &Opts) -> String {
    let mut t = String::from("look-variants 1\n");
    for v in &o.variants {
        t.push_str(&format!("variant {}\n", v.name));
        if !v.what.is_empty() {
            t.push_str(&format!("what {}\n", v.what));
        }
        if let Some((_, dir)) = &v.world {
            t.push_str(&format!("world {dir}\n"));
        }
        t.push_str(&format!("bin {}\n", if v.bin.is_empty() { "target/release/planet (this checkout)" } else { &v.bin }));
        for (k, val) in &v.env {
            t.push_str(&format!("env {k}={val}\n"));
        }
        if !v.crops.is_empty() {
            t.push_str(&format!("crops {}\n", v.crops));
        }
    }
    t
}

/// The `look-sheet --steps` arguments of a variant with crops: its step rows in `<out>/steps/<name>/`.
pub fn step_args(o: &Opts, v: &Variant, out: &Path) -> Vec<String> {
    let mut a = vec![v.crops.clone(), "--steps".to_string()];
    if let Some(s) = &o.scale {
        a.extend(["--scale".to_string(), s.clone()]);
    }
    a.extend(["--out".to_string(), out.join("steps").join(&v.name).to_string_lossy().replace('\\', "/")]);
    a
}

fn exe_name() -> &'static str {
    if cfg!(windows) {
        "planet.exe"
    } else {
        "planet"
    }
}

/// The files the command names, relative paths read from `root` (the commands run there): the pose file and each named binary must exist.
pub fn check_files(root: &Path, o: &Opts) -> Res {
    for v in &o.variants {
        if !v.bin.is_empty() && !root.join(&v.bin).is_file() {
            return Err(format!("variant {}: the binary {} does not exist", v.name, v.bin));
        }
    }
    if !root.join(&o.poses).is_file() {
        return Err(format!("--poses {}: no such file", o.poses));
    }
    Ok(())
}

/// Runs the command: the stills of each variant one after another (one heavy slot for the whole run, taken by `main`), the step rows, then the sheets and `index.md`.
pub fn run_cmd(root: &Path, args: &[String]) -> Res {
    let o = parse(args)?;
    check_files(root, &o)?;
    let out = run_dir(root, &o);
    // a rerun into the same folder draws every picture again: nothing of an earlier run stays in a sheet
    for sub in ["stills", "steps"] {
        let d = out.join(sub);
        if d.is_dir() {
            std::fs::remove_dir_all(&d).map_err(|e| format!("{}: {e}", d.display()))?;
        }
    }
    if let Ok(rd) = std::fs::read_dir(&out) {
        for e in rd.flatten().filter(|e| e.file_name().to_string_lossy().starts_with("sheet-")) {
            std::fs::remove_file(e.path()).map_err(|er| format!("{}: {er}", e.path().display()))?;
        }
    }
    std::fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;
    std::fs::write(out.join("variants.txt"), variants_text(&o)).map_err(|e| format!("{}: {e}", out.join("variants.txt").display()))?;
    let own = root.join("target/release").join(exe_name());
    if o.variants.iter().any(|v| v.bin.is_empty()) {
        run(root, "cargo", &["build", "--release", "-p", "planet"], &[])?;
    }
    for v in &o.variants {
        let bin = if v.bin.is_empty() { own.to_string_lossy().into_owned() } else { v.bin.clone() };
        let a = still_args(&o, v, &out);
        let refs: Vec<&str> = a.iter().map(String::as_str).collect();
        let env: Vec<(&str, &str)> = v.env.iter().map(|(k, val)| (k.as_str(), val.as_str())).collect();
        eprintln!("look-compare: variant {} ({} switch(es))", v.name, env.len());
        run(root, &bin, &refs, &env)?;
    }
    for v in o.variants.iter().filter(|v| !v.crops.is_empty()) {
        let a = crate::looksheet::plan(&step_args(&o, v, &out))?;
        let refs: Vec<&str> = a.iter().map(String::as_str).collect();
        run(root, "cargo", &refs, &[])?;
    }
    let out_s = out.to_string_lossy().replace('\\', "/");
    run(root, "cargo", &["run", "--release", "-q", "-p", "planet-cache", "--example", "look_compare", "--", &out_s], &[])?;
    println!("look-compare: {} (sheets and index.md; the lead and the owner look at every sheet)", out.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    fn two() -> Vec<String> {
        s(&[
            "--poses",
            "p.toml",
            "--size",
            "2560x1440",
            "--seed",
            "14",
            "--variant",
            "A",
            "--bin",
            "old.exe",
            "--commit",
            "c/a",
            "--what",
            "main",
            "--variant",
            "B",
            "--commit",
            "c/b",
            "--env",
            "K=1",
            "--env",
            "L=a=b",
        ])
    }

    // spec: BUILD-085, TEST-175
    #[test]
    fn the_options_after_a_variant_are_that_variants_and_the_defaults_are_the_gpu() {
        let o = parse(&two()).unwrap();
        assert_eq!((o.adapter.as_str(), o.variants.len()), ("hardware", 2));
        assert_eq!((o.variants[0].bin.as_str(), o.variants[0].what.as_str()), ("old.exe", "main"));
        assert_eq!(o.variants[0].world, Some(("--commit".to_string(), "c/a".to_string())));
        assert_eq!(o.variants[1].env, vec![("K".to_string(), "1".to_string()), ("L".to_string(), "a=b".to_string())]);
        assert!(o.variants[1].bin.is_empty(), "no --bin: this checkout's build");
        let mut st = two();
        st.extend(s(&["--adapter", "software"]));
        assert_eq!(parse(&st).unwrap().adapter, "software");
    }

    // spec: BUILD-085, TEST-175
    #[test]
    fn a_still_is_drawn_by_the_scene_capture_stills_through_the_production_path() {
        let o = parse(&two()).unwrap();
        let out = Path::new("target/review/look-compare/r");
        assert_eq!(
            still_args(&o, &o.variants[1], out),
            s(&[
                "test-render",
                "--scene",
                "capture-stills",
                "--adapter",
                "hardware",
                "--commit",
                "c/b",
                "--poses",
                "p.toml",
                "--out-dir",
                "target/review/look-compare/r/stills/B",
                "--size",
                "2560x1440",
                "--seed",
                "14",
                "--note",
                "B"
            ])
        );
        // Each still names its variant: the label is the name, and the name and what the variant is when it says (BUILD-085).
        let a = still_args(&o, &o.variants[0], out);
        assert_eq!(a[a.len() - 2..], s(&["--note", "A - main"]), "{a:?}");
        let t = variants_text(&o);
        assert!(t.starts_with("look-variants 1\nvariant A\nwhat main\nworld c/a\nbin old.exe\nvariant B\nworld c/b\nbin target/release/planet (this checkout)\nenv K=1\nenv L=a=b\n"), "{t}");
        assert_eq!(run_dir(Path::new("/r"), &o), Path::new("/r/target/review/look-compare/p"), "the run is named after the poses file");
    }

    // spec: BUILD-085, TEST-175
    #[test]
    fn step_rows_follow_a_variants_crop_store_at_the_given_scale() {
        let mut a = two();
        a.extend(s(&["--crops", "crops/B", "--scale", "200"]));
        let o = parse(&a).unwrap();
        assert_eq!(step_args(&o, &o.variants[1], Path::new("o")), s(&["crops/B", "--steps", "--scale", "200", "--out", "o/steps/B"]));
        let plan = crate::looksheet::plan(&step_args(&o, &o.variants[1], Path::new("o"))).unwrap();
        assert_eq!(
            &plan[8..],
            &s(&["crops/B", "--steps", "--scale", "200", "--out", "o/steps/B"])[..],
            "look-sheet takes the same arguments"
        );
    }

    // spec: BUILD-085, TEST-175
    #[test]
    fn a_missing_binary_or_poses_file_is_refused_before_anything_runs() {
        let root = std::env::temp_dir().join(format!("look-compare-files-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let o = parse(&two()).unwrap();
        assert!(check_files(&root, &o).unwrap_err().contains("variant A: the binary old.exe does not exist"));
        std::fs::write(root.join("old.exe"), b"x").unwrap();
        assert!(check_files(&root, &o).unwrap_err().contains("--poses p.toml: no such file"));
        std::fs::write(root.join("p.toml"), b"x").unwrap();
        assert!(check_files(&root, &o).is_ok(), "relative paths are read from the root the commands run in");
        let _ = std::fs::remove_dir_all(&root);
    }

    // spec: BUILD-085, TEST-175
    #[test]
    fn what_cannot_be_compared_is_refused_with_the_reason() {
        let e = |a: &[&str]| parse(&s(a)).unwrap_err();
        assert!(e(&["--variant", "A", "--commit", "c"]).contains("--poses FILE is required"));
        assert!(e(&["--poses", "p", "--variant", "A", "--commit", "c"]).contains("two or more variants, not 1"));
        assert!(e(&["--poses", "p", "--commit", "c"]).contains("comes before any --variant"));
        assert!(e(&["--poses", "p", "--variant", "A", "--commit", "c", "--variant", "A", "--commit", "d"]).contains("given twice"));
        assert!(e(&["--poses", "p", "--variant", "a b", "--commit", "c"]).contains("letters, digits"));
        assert!(e(&["--poses", "p", "--variant", "A", "--commit", "c", "--store", "s", "--variant", "B", "--commit", "d"])
            .contains("one of --commit and --store"));
        assert!(e(&["--poses", "p", "--variant", "A", "--commit", "c", "--variant", "B"])
            .contains("variant B: --commit DIR or --store DIR is required"));
        assert!(
            e(&["--poses", "p", "--variant", "A", "--commit", "c", "--env", "K", "--variant", "B", "--commit", "d"]).contains("KEY=VALUE")
        );
        assert!(e(&["--poses", "p", "--variant", "A", "--commit", "c", "--variant", "B", "--commit", "d", "--scale", "5"])
            .contains("needs a variant with --crops"));
        assert!(e(&["--poses", "p", "--adapter", "gpu"]).contains("software or hardware"));
        assert!(e(&["--poses", "p", "--colour", "red"]).contains("unknown option '--colour'"));
        assert!(e(&["--poses"]).contains("needs a value"));
        assert!(e(&["--poses", "p", "--variant", "A", "--what", "a\u{0a}b"]).contains("one line"));
    }

    // spec: BUILD-085
    #[test]
    fn the_material_bench_scene_draws_variants_without_a_world_and_without_a_note() {
        let a =
            s(&["--poses", "p.toml", "--scene", "material-bench", "--variant", "today", "--variant", "m1", "--env", "PLANET_SPIKE_E5=m1"]);
        let o = parse(&a).unwrap();
        assert_eq!(o.scene, "material-bench");
        let args = still_args(&o, &o.variants[1], Path::new("target/r"));
        assert_eq!(&args[..3], &["test-render", "--scene", "material-bench"]);
        assert!(!args.contains(&"--note".to_string()), "the bench takes no note: {args:?}");
        assert!(args.windows(2).any(|w| w[0] == "--out-dir" && w[1] == "target/r/stills/m1"));
        let mut with_world = a.clone();
        with_world.extend(s(&["--commit", "c/x"]));
        assert!(parse(&with_world).unwrap_err().contains("draws no world"));
        assert!(parse(&s(&["--poses", "p", "--scene", "bench", "--variant", "A", "--variant", "B"])).unwrap_err().contains("--scene"));
        // the default scene still needs a world
        assert!(parse(&s(&["--poses", "p", "--variant", "A", "--variant", "B"])).unwrap_err().contains("--commit DIR or --store DIR"));
    }
}
