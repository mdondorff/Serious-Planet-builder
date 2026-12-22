//! `cargo xtask look-compare` (BUILD-085), the composing half: `look_compare RUN` reads `RUN/variants.txt` and the stills `RUN/stills/<variant>/<pose>.png` that `test-render --scene capture-stills`
//! wrote, writes a sheet a pose (`sheet-<pose>.png`: the variants side by side, then the diff of each later variant against the first) and `RUN/index.md`.

use std::path::{Path, PathBuf};

use planet_cache::look_compare::{index_text, parse_ground_pack, parse_variants, write_sheets};

fn main() -> Result<(), String> {
    let run = PathBuf::from(std::env::args().nth(1).ok_or("usage: look_compare RUN")?);
    let vp = run.join("variants.txt");
    let text = std::fs::read_to_string(&vp).map_err(|e| format!("{}: {e}", vp.display()))?;
    let variants = parse_variants(&text)?;
    let pack = parse_ground_pack(&text);
    let names: Vec<String> = variants.iter().map(|v| v.name.clone()).collect();
    let reports = write_sheets(&run, &names)?;
    let run_name = run.file_name().map_or("run".to_string(), |n| n.to_string_lossy().into_owned());
    let index = run.join("index.md");
    std::fs::write(&index, index_text(&run_name, pack.as_deref(), &variants, &reports)).map_err(|e| format!("{}: {e}", index.display()))?;
    for r in &reports {
        println!("look-compare: {} ({} x {} px)", r.path.display(), r.size.0, r.size.1);
    }
    println!("look-compare: {}", Path::new(&index).display());
    Ok(())
}
