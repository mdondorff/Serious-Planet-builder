//! BUILD-093: the composed WGSL of the terrain's shader modules, written as the renderer hands them to wgpu, for `cargo xtask shader-stats`.
//! Off unless `test-render` or the editor is started with `--shader-dump DIR` (never from the environment). It writes files only: no frame, plan or
//! pipeline depends on it.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

static DUMP: OnceLock<Mutex<Option<PathBuf>>> = OnceLock::new();

fn slot() -> &'static Mutex<Option<PathBuf>> {
    DUMP.get_or_init(|| Mutex::new(None))
}

/// Write every terrain module's composed source into `dir` from now on (created if missing); `None` stops it.
pub fn set_shader_dump(dir: Option<&Path>) -> Result<(), String> {
    if let Some(d) = dir {
        std::fs::create_dir_all(d).map_err(|e| format!("--shader-dump {}: {e}", d.display()))?;
    }
    *slot().lock().map_err(|_| "the shader dump lock is poisoned".to_string())? = dir.map(Path::to_path_buf);
    Ok(())
}

/// The file a module's source is written to: its label and the FNV-1a 64 hash of the source (so the product and a material or measurement
/// variant of one label sit side by side, and the same source is written once).
pub fn dump_file_name(label: &str, source: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in source.bytes() {
        h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
    }
    format!("{label}-{h:016x}.wgsl")
}

/// Write `source` as `<dir>/<label>-<hash>.wgsl` and add a line `<label> <file> <bytes>` to `<dir>/index.txt` when the dump is on and the file
/// is new. A write error is printed, never raised: the dump is a diagnostic and must not stop a render.
pub(crate) fn dump(label: &str, source: &str) {
    let Ok(guard) = slot().lock() else { return };
    let Some(dir) = guard.as_ref() else { return };
    let name = dump_file_name(label, source);
    let path = dir.join(&name);
    if path.exists() {
        return;
    }
    let write = || -> std::io::Result<()> {
        std::fs::write(&path, source)?;
        use std::io::Write;
        let mut index = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("index.txt"))?;
        writeln!(index, "{label} {name} {}", source.len())
    };
    if let Err(e) = write() {
        eprintln!("shader dump: {}: {e}", path.display());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // the spike copy of change/shader-stats (its requirement lives there)
    #[test]
    fn dump_writes_each_source_once_and_indexes_it() {
        let dir = std::env::temp_dir().join(format!("planet-shaderdump-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        set_shader_dump(Some(&dir)).unwrap();
        dump("terrain-a", "fn a() {}");
        dump("terrain-a", "fn a() {}");
        dump("terrain-a", "fn b() {}");
        set_shader_dump(None).unwrap();
        dump("terrain-a", "fn c() {}");
        let index = std::fs::read_to_string(dir.join("index.txt")).unwrap();
        assert_eq!(index.lines().count(), 2, "{index}");
        assert_eq!(std::fs::read_to_string(dir.join(dump_file_name("terrain-a", "fn b() {}"))).unwrap(), "fn b() {}");
        assert!(!dir.join(dump_file_name("terrain-a", "fn c() {}")).exists());
        // FNV-1a 64 of "a": `cargo xtask shader-stats` prints the same hash for a dumped file (BUILD-093)
        assert_eq!(dump_file_name("x", "a"), "x-af63dc4c8601ec8c.wgsl");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
