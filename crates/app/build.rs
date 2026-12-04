//! Records the commit and the branch of the working tree this binary is compiled in (VIEW-085) as `PLANET_BUILD_COMMIT` and
//! `PLANET_BUILD_BRANCH`: `git rev-parse HEAD` (`+dirty` appended where tracked files of the build differ from it) and the current branch.
//! A tree with no git, or git missing, records `unknown`. Run again when HEAD, the current branch or a crate's sources change.

use std::path::{Path, PathBuf};
use std::process::Command;

/// The trimmed standard output of `git <args>` run in `dir`; `None` when git is missing or the command fails.
fn git(dir: &Path, args: &[&str]) -> Option<String> {
    let out = Command::new("git").args(args).current_dir(dir).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// Asks for a rerun when `path` changes; a path that does not exist (a ref that lives in `packed-refs`, a crate with no `assets`) is left out,
/// because Cargo takes a missing path as always changed and would rerun the script on every build.
fn rerun_if_exists(path: &Path) {
    if path.exists() {
        println!("cargo:rerun-if-changed={}", path.display());
    }
}

fn main() {
    let dir = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").expect("cargo sets CARGO_MANIFEST_DIR"));
    let commit = git(&dir, &["rev-parse", "HEAD"]).filter(|c| !c.is_empty());
    let branch_ref = git(&dir, &["symbolic-ref", "-q", "HEAD"]).filter(|b| !b.is_empty());
    let branch = match (&commit, &branch_ref) {
        (None, _) => "unknown".to_string(),
        (Some(_), Some(r)) => r.strip_prefix("refs/heads/").unwrap_or(r).to_string(),
        (Some(_), None) => "detached".to_string(),
    };
    let top = git(&dir, &["rev-parse", "--show-toplevel"]).map_or_else(|| dir.clone(), PathBuf::from);
    // Tracked files of the build only: the crates, the workspace manifest and its lock. A note or an untracked file does not make a build dirty.
    let dirty = commit.is_some()
        && git(&top, &["--no-optional-locks", "status", "--porcelain", "--untracked-files=no", "--", "crates", "Cargo.toml", "Cargo.lock"])
            .is_some_and(|s| !s.is_empty());
    let commit = match commit {
        Some(c) if dirty => format!("{c}+dirty"),
        Some(c) => c,
        None => "unknown".to_string(),
    };
    println!("cargo:rustc-env=PLANET_BUILD_COMMIT={commit}");
    println!("cargo:rustc-env=PLANET_BUILD_BRANCH={branch}");

    // Rerun when the commit moves (HEAD, the branch's ref) or a crate changes (the dirty mark).
    for path in ["HEAD", "packed-refs"] {
        if let Some(p) = git(&dir, &["rev-parse", "--git-path", path]) {
            rerun_if_exists(&dir.join(p));
        }
    }
    if let Some(r) = &branch_ref {
        if let Some(p) = git(&dir, &["rev-parse", "--git-path", r]) {
            rerun_if_exists(&dir.join(p));
        }
    }
    rerun_if_exists(&top.join("Cargo.toml"));
    rerun_if_exists(&top.join("Cargo.lock"));
    if let Ok(crates) = std::fs::read_dir(top.join("crates")) {
        for entry in crates.flatten() {
            for part in ["src", "Cargo.toml", "assets", "data"] {
                rerun_if_exists(&entry.path().join(part));
            }
        }
    }
}
