//! BUILD-093: `cargo xtask shader-stats` runs the shader statistics tool, the `planet-render` example `shader_stats` (ADR 0142): ash and naga
//! stay render's dependencies (ADR 0004), so xtask keeps no graphics crate. WGSL file arguments are made absolute against the caller's folder.
use crate::util::{self, Res};
use std::path::Path;

/// The example's arguments: every relative `.wgsl` file made absolute against `cwd`, the rest as given.
pub fn example_args(cwd: &Path, args: &[String]) -> Vec<String> {
    args.iter()
        .map(|a| if a.ends_with(".wgsl") && Path::new(a).is_relative() { cwd.join(a).to_string_lossy().into_owned() } else { a.clone() })
        .collect()
}

pub fn run(root: &Path, args: &[String]) -> Res {
    let cwd = std::env::current_dir().map_err(|e| format!("current folder: {e}"))?;
    let rest = example_args(&cwd, args);
    let mut a = vec!["run", "-q", "--release", "-p", "planet-render", "--example", "shader_stats", "--"];
    a.extend(rest.iter().map(String::as_str));
    util::run(root, "cargo", &a, &[])
}

#[cfg(test)]
mod tests {
    use super::*;

    // spec: BUILD-093, TEST-236
    #[test]
    fn wgsl_files_are_made_absolute_and_options_pass_through() {
        let cwd = Path::new("C:/work");
        let a = example_args(cwd, &["--fragment".into(), "fs".into(), "dump/a.wgsl".into(), "--raw".into()]);
        assert_eq!(a[..2], ["--fragment".to_string(), "fs".to_string()]);
        assert_eq!(Path::new(&a[2]), cwd.join("dump/a.wgsl"));
        assert_eq!(a[3], "--raw");
    }
}
