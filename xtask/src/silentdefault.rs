//! BUILD-088 (S-Erosion-8 E3): a production source does not take silent default drivers. `Drivers::default()` and the wrappers that default them (`solve_rounds_uniform`, `gather_uniform`) are for tests, examples and the
//! rounds' own tests; a file under `crates/*/src` that names one is listed here with the reason, or the check names the file and the line. The list shrinks as the drivers are wired (S-Erosion-8 E1).

use std::path::{Path, PathBuf};

/// The production files that still name a silent default, with why (each a pending wiring, not a decision).
pub const ALLOWED: [(&str, &str); 3] = [
    ("crates/generators/src/bake/round.rs", "defines the uniform wrappers (`gather_uniform`, `solve_rounds_uniform`) that default the drivers"),
    ("crates/generators/src/bake/build.rs", "the resident world build plan (GEN-158) runs the rounds with uniform K, U and runoff: a named silent default; O8's bake must not use it with uniform drivers"),
    ("crates/cache/src/region_bake.rs", "`solve_region_with` takes `Drivers::default()` for a spec without `k5_drivers` (the uniform solve of the S-Erosion-6 bakes; a spec with them reads K, U and the runoff weight: S-Erosion-8 E1, GEN-211)"),
];

const NEEDLES: [&str; 3] = ["Drivers::default()", "solve_rounds_uniform(", "gather_uniform("];

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            rust_files(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

/// The lines of production sources (`crates/*/src`, not the tests inside a file below `#[cfg(test)]`) that name a silent default and are not allowed, as `file:line: text`.
pub fn problems(root: &Path) -> Vec<String> {
    let mut files = Vec::new();
    if let Ok(rd) = std::fs::read_dir(root.join("crates")) {
        for c in rd.flatten() {
            rust_files(&c.path().join("src"), &mut files);
        }
    }
    files.sort();
    let mut out = Vec::new();
    for f in files {
        let rel = f.strip_prefix(root).unwrap_or(&f).to_string_lossy().replace(std::path::MAIN_SEPARATOR, "/");
        if ALLOWED.iter().any(|(a, _)| *a == rel) {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&f) else { continue };
        // Code after the file's test module is not production code.
        let prod = text.split("#[cfg(test)]").next().unwrap_or("");
        for (i, l) in prod.lines().enumerate() {
            let code = l.split("//").next().unwrap_or("");
            if NEEDLES.iter().any(|n| code.contains(n)) {
                out.push(format!("{rel}:{}: {}", i + 1, l.trim()));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    // spec: BUILD-088, TEST-198
    #[test]
    fn no_production_source_outside_the_list_names_a_silent_default_driver() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let p = problems(&root);
        assert!(p.is_empty(), "a production file takes silent default drivers (wire them, or list the file in silentdefault::ALLOWED with the reason): {p:#?}");
    }

    // spec: BUILD-088, TEST-198
    #[test]
    fn the_scan_finds_a_default_in_a_production_file_and_ignores_comments_tests_and_the_list() {
        let root = std::env::temp_dir().join(format!("xtask-silentdefault-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let src = root.join("crates/a/src");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::write(src.join("lib.rs"), "fn f() { let d = Drivers::default(); }\n// Drivers::default() in a comment\n#[cfg(test)]\nmod t { fn g() { Drivers::default(); } }\n").unwrap();
        std::fs::write(src.join("ok.rs"), "fn f() { solve_rounds_uniform(1); }\n").unwrap();
        let p = problems(&root);
        assert_eq!(p.len(), 2, "{p:?}");
        assert!(
            p.iter().any(|l| l.starts_with("crates/a/src/lib.rs:1:")) && p.iter().any(|l| l.starts_with("crates/a/src/ok.rs:1:")),
            "{p:?}"
        );
        std::fs::remove_dir_all(&root).unwrap();
        // the list names files that exist
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        for (f, _) in ALLOWED {
            assert!(repo.join(f).is_file(), "{f} is listed but does not exist");
        }
    }
}
