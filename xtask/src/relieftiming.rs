//! `cargo xtask relief-timing` (TEST-248, S-Erosion-10 E2-2): quiet tile-generation timing harness comparing `main` (crease band)
//! against `recipes-r2` local relief (`noise`, `stamps` mixed, and `stamps-all` with meadow stamps for D2) over levels 12-17 and
//! 14-17 separately, at 1 thread and N threads (default 20), taking the least of 3 interleaved rounds. CPU only.
//! The work is the `relief_timing` example of `planet`; this file parses options, checks inputs, formats/evaluates deterministic
//! summary tables in unit tests, and invokes the release binary under the exclusive heavy lock (or shared slot for `--smoke`).

use crate::util::{run, Res};
use std::path::Path;

/// Default four-region bench file matching SPIKE-166 (`alpine`, `hills`, `piedmont`, `coast`).
pub const DEFAULT_REGIONS: &str = "C:/DEV/SeriousPlanetData/tmp/ag2/sgt7-rebake/regions.toml";
/// Default `recipes-r2` noise fixture (rock=noise, meadow=noise).
pub const DEFAULT_NOISE: &str = "crates/world-def/tests/fixtures/relief_r2_noise.toml";
/// Default `recipes-r2` stamps fixture (rock=stamps, meadow=noise).
pub const DEFAULT_STAMPS: &str = "crates/world-def/tests/fixtures/relief_r2_stamps.toml";
pub const OUT_BASE: &str = "target/review/relief-timing";
pub const DEFAULT_THREADS: usize = 20;
pub const DEFAULT_ROUNDS: usize = 3;
pub const DEFAULT_CELLS: u32 = 32;
pub const DEFAULT_GLOBAL_RES: u32 = 128;
/// Sprint E2 tile-generation overhead gate (`<= +25 %` on 12-17 and 14-17, 1T and 20T).
pub const OVERHEAD_GATE_PCT: f64 = 25.0;

const KNOWN: &str = "--regions FILE, --allow-memory-bake, --global-res N, --noise FILE, --stamps FILE, --threads N, --rounds N, --cells N, --out DIR, --smoke";

#[derive(Debug, Clone, PartialEq)]
pub struct Opts {
    pub regions: Option<String>,
    pub allow_memory_bake: bool,
    pub global_res: u32,
    pub noise: String,
    pub stamps: String,
    pub threads: usize,
    pub rounds: usize,
    pub cells: u32,
    pub out: String,
    pub smoke: bool,
}

/// Parses `cargo xtask relief-timing` CLI arguments; `date` names the default output directory.
pub fn parse_args(args: &[String], date: &str) -> Res<Opts> {
    let mut regions_explicit = false;
    let mut global_res_explicit = false;
    let mut threads_explicit = false;
    let mut rounds_explicit = false;
    let mut o = Opts {
        regions: Some(DEFAULT_REGIONS.into()),
        allow_memory_bake: false,
        global_res: DEFAULT_GLOBAL_RES,
        noise: DEFAULT_NOISE.into(),
        stamps: DEFAULT_STAMPS.into(),
        threads: DEFAULT_THREADS,
        rounds: DEFAULT_ROUNDS,
        cells: DEFAULT_CELLS,
        out: format!("{OUT_BASE}/{date}"),
        smoke: false,
    };
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut value = || it.next().cloned().ok_or_else(|| format!("{a} needs a value"));
        match a.as_str() {
            "--regions" => {
                o.regions = Some(value()?);
                regions_explicit = true;
            }
            "--allow-memory-bake" => {
                o.allow_memory_bake = true;
            }
            "--global-res" => {
                let s = value()?;
                o.global_res = s.parse::<u32>().map_err(|_| format!("--global-res must be a positive integer, got '{s}'"))?;
                if o.global_res < 16 || !o.global_res.is_power_of_two() {
                    return Err(format!("--global-res must be a power of two >= 16, got {}", o.global_res));
                }
                global_res_explicit = true;
            }
            "--noise" => o.noise = value()?,
            "--stamps" => o.stamps = value()?,
            "--threads" => {
                let s = value()?;
                o.threads = s.parse::<usize>().map_err(|_| format!("--threads must be a positive integer, got '{s}'"))?;
                if o.threads == 0 {
                    return Err("--threads must be >= 1".into());
                }
                threads_explicit = true;
            }
            "--rounds" => {
                let s = value()?;
                o.rounds = s.parse::<usize>().map_err(|_| format!("--rounds must be a positive integer, got '{s}'"))?;
                if o.rounds == 0 {
                    return Err("--rounds must be >= 1".into());
                }
                rounds_explicit = true;
            }
            "--cells" => {
                let s = value()?;
                o.cells = s.parse::<u32>().map_err(|_| format!("--cells must be an integer, got '{s}'"))?;
                if !(4..=64).contains(&o.cells) || !o.cells.is_power_of_two() {
                    return Err(format!("--cells must be a power of two in 4..=64, got {}", o.cells));
                }
            }
            "--out" => o.out = value()?,
            "--smoke" => o.smoke = true,
            other => return Err(format!("unknown relief-timing option '{other}' (known: {KNOWN})")),
        }
    }
    if o.allow_memory_bake && regions_explicit {
        return Err("--regions and --allow-memory-bake are mutually exclusive".into());
    }
    if o.allow_memory_bake {
        o.regions = None;
    } else if o.smoke && !regions_explicit {
        // `--smoke` is a fast sanity check, never a measurement: default to in-memory bake if no `--regions` was given.
        o.allow_memory_bake = true;
        o.regions = None;
    }
    if o.smoke {
        if !threads_explicit {
            o.threads = 4;
        }
        if !rounds_explicit {
            o.rounds = 1;
        }
        if !global_res_explicit {
            o.global_res = 64;
        }
    }
    if global_res_explicit && !o.allow_memory_bake {
        return Err("--global-res applies only with --allow-memory-bake or --smoke".into());
    }
    Ok(o)
}

/// Builds the `cargo` command line that runs the release `relief_timing` example with every option explicit.
pub fn cargo_args(o: &Opts) -> Vec<String> {
    let mut v: Vec<String> =
        ["run", "--release", "-p", "planet", "--example", "relief_timing", "--"].iter().map(|s| s.to_string()).collect();
    if let Some(ref r) = o.regions {
        v.push("--regions".into());
        v.push(r.clone());
    } else {
        v.push("--allow-memory-bake".into());
        v.push("--global-res".into());
        v.push(o.global_res.to_string());
    }
    v.extend([
        "--noise".into(),
        o.noise.clone(),
        "--stamps".into(),
        o.stamps.clone(),
        "--threads".into(),
        o.threads.to_string(),
        "--rounds".into(),
        o.rounds.to_string(),
        "--cells".into(),
        o.cells.to_string(),
        "--out".into(),
        o.out.clone(),
    ]);
    if o.smoke {
        v.push("--smoke".into());
    }
    v
}

/// Refuses missing recipe fixtures or a missing `--regions` file by name before compiling or taking measurements.
pub fn check_inputs(root: &Path, o: &Opts) -> Res {
    let at = |p: &str| if Path::new(p).is_absolute() { Path::new(p).to_path_buf() } else { root.join(p) };
    if let Some(ref regions) = o.regions {
        if !at(regions).is_file() {
            return Err(format!(
                "the regions file {} does not exist; point --regions FILE at a baked regions.toml or pass --allow-memory-bake for a non-production sanity check",
                regions
            ));
        }
    }
    if !at(&o.noise).is_file() {
        return Err(format!("the noise recipe file {} does not exist; point --noise FILE at a relief_r2_noise.toml", o.noise));
    }
    if !at(&o.stamps).is_file() {
        return Err(format!("the stamps recipe file {} does not exist; point --stamps FILE at a relief_r2_stamps.toml", o.stamps));
    }
    Ok(())
}

/// One variant's measured tile-generation figures (ms/tile, least of rounds) for summary formatting and gate checking.
#[derive(Debug, Clone, PartialEq)]
pub struct VariantRow {
    pub name: String,
    pub ms_12_17_1t: f64,
    pub ms_12_17_nt: f64,
    pub ms_14_17_1t: f64,
    pub ms_14_17_nt: f64,
    pub bit_equal: bool,
}

/// Overhead percentage of `value` relative to `baseline` (`(value / baseline - 1.0) * 100.0`).
pub fn overhead_pct(value: f64, baseline: f64) -> f64 {
    if baseline <= 0.0 {
        return f64::NAN;
    }
    (value / baseline - 1.0) * 100.0
}

/// Evaluates whether `row` meets the `<= +25 %` gate against `main` across 12-17 and 14-17 at both 1T and NT (plus bit-equality).
pub fn row_passes_gate(row: &VariantRow, main: &VariantRow) -> bool {
    if !row.bit_equal {
        return false;
    }
    [
        overhead_pct(row.ms_12_17_1t, main.ms_12_17_1t),
        overhead_pct(row.ms_12_17_nt, main.ms_12_17_nt),
        overhead_pct(row.ms_14_17_1t, main.ms_14_17_1t),
        overhead_pct(row.ms_14_17_nt, main.ms_14_17_nt),
    ]
    .into_iter()
    .all(|p| p.is_finite() && p <= OVERHEAD_GATE_PCT)
}

/// Formats deterministic markdown summary tables for levels 12-17 and 14-17 against `main`.
pub fn format_summary_table(rows: &[VariantRow], threads: usize) -> Res<String> {
    let main = rows.first().ok_or("at least one baseline row (main) is required")?;
    let mut out = String::new();
    out.push_str(&format!(
        "| variant | 12-17 1T (ms/tile) | 12-17 {threads}T (ms/tile) | vs main 12-17 (1T / {threads}T) | 14-17 1T (ms/tile) | 14-17 {threads}T (ms/tile) | vs main 14-17 (1T / {threads}T) | bit-equal | gate <= +{:.0} % |\n",
        OVERHEAD_GATE_PCT
    ));
    out.push_str("|---|---|---|---|---|---|---|---|---|\n");
    for r in rows {
        let d12_1 = overhead_pct(r.ms_12_17_1t, main.ms_12_17_1t);
        let d12_n = overhead_pct(r.ms_12_17_nt, main.ms_12_17_nt);
        let d14_1 = overhead_pct(r.ms_14_17_1t, main.ms_14_17_1t);
        let d14_n = overhead_pct(r.ms_14_17_nt, main.ms_14_17_nt);
        let gate = if r.name == main.name {
            "baseline"
        } else if row_passes_gate(r, main) {
            "PASS"
        } else {
            "FAIL"
        };
        out.push_str(&format!(
            "| {} | {:.3} | {:.3} | {:+.1} % / {:+.1} % | {:.3} | {:.3} | {:+.1} % / {:+.1} % | {} | {} |\n",
            r.name,
            r.ms_12_17_1t,
            r.ms_12_17_nt,
            d12_1,
            d12_n,
            r.ms_14_17_1t,
            r.ms_14_17_nt,
            d14_1,
            d14_n,
            if r.bit_equal { "yes" } else { "NO" },
            gate
        ));
    }
    Ok(out)
}

/// Parses the `timing.tsv` emitted by `relief_timing` (`name\t12_17_1t\t12_17_nt\t14_17_1t\t14_17_nt\tbit_equal`).
pub fn parse_tsv_rows(text: &str) -> Res<Vec<VariantRow>> {
    let mut rows = Vec::new();
    for (idx, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let cols: Vec<&str> = line.split('\t').collect();
        if cols.len() != 6 {
            return Err(format!("timing.tsv line {}: expected 6 columns, got {}", idx + 1, cols.len()));
        }
        let f = |col: usize| {
            cols[col].parse::<f64>().map_err(|_| format!("timing.tsv line {} col {}: invalid float '{}'", idx + 1, col + 1, cols[col]))
        };
        let bit_equal = match cols[5] {
            "true" => true,
            "false" => false,
            other => return Err(format!("timing.tsv line {}: invalid bit_equal '{}'", idx + 1, other)),
        };
        rows.push(VariantRow {
            name: cols[0].to_string(),
            ms_12_17_1t: f(1)?,
            ms_12_17_nt: f(2)?,
            ms_14_17_1t: f(3)?,
            ms_14_17_nt: f(4)?,
            bit_equal,
        });
    }
    if rows.is_empty() {
        return Err("timing.tsv contained no rows".into());
    }
    Ok(rows)
}

/// Runs `cargo xtask relief-timing ...`; caller holds the appropriate heavy lock.
pub fn run_cmd(root: &Path, args: &[String]) -> Res {
    let date = crate::accept::utc_date(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()));
    let o = parse_args(args, &date)?;
    check_inputs(root, &o)?;
    let started = std::time::Instant::now();
    let a = cargo_args(&o);
    let refs: Vec<&str> = a.iter().map(String::as_str).collect();
    run(root, "cargo", &refs, &[])?;
    let out_dir = if Path::new(&o.out).is_absolute() { Path::new(&o.out).to_path_buf() } else { root.join(&o.out) };
    let tsv = std::fs::read_to_string(out_dir.join("timing.tsv")).map_err(|e| format!("reading {}/timing.tsv: {e}", out_dir.display()))?;
    let rows = parse_tsv_rows(&tsv)?;
    let summary = format_summary_table(&rows, o.threads)?;
    println!("\nrelief-timing: xtask summary ({}/timing.md, {:.1} s incl. build)\n{summary}", o.out, started.elapsed().as_secs_f64());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    // spec: TEST-248
    #[test]
    fn defaults_and_cargo_args_target_release_example_with_20t_3_rounds() {
        let o = parse_args(&[], "2026-12-19").unwrap();
        assert_eq!(o.regions.as_deref(), Some(DEFAULT_REGIONS));
        assert!(!o.allow_memory_bake);
        assert_eq!((o.threads, o.rounds, o.cells, o.smoke), (20, 3, 32, false));
        assert_eq!(o.out, "target/review/relief-timing/2026-12-19");
        let c = cargo_args(&o);
        assert_eq!(&c[..7], &a(&["run", "--release", "-p", "planet", "--example", "relief_timing", "--"])[..]);
        assert!(c.windows(2).any(|w| w == ["--regions", DEFAULT_REGIONS]));
        assert!(c.windows(2).any(|w| w == ["--threads", "20"]));
        assert!(c.windows(2).any(|w| w == ["--rounds", "3"]));
        assert!(c.windows(2).any(|w| w == ["--cells", "32"]));
    }

    // spec: TEST-248
    #[test]
    fn smoke_mode_defaults_to_fast_in_memory_sanity_run_and_explicit_overrides_stick() {
        let s = parse_args(&a(&["--smoke"]), "2026-12-19").unwrap();
        assert!(s.smoke && s.allow_memory_bake && s.regions.is_none());
        assert_eq!((s.threads, s.rounds, s.global_res), (4, 1, 64));
        let c = cargo_args(&s);
        assert!(c.contains(&"--smoke".to_string()));
        assert!(c.contains(&"--allow-memory-bake".to_string()));

        let custom = parse_args(&a(&["--smoke", "--threads", "2", "--rounds", "2", "--global-res", "32"]), "2026-12-19").unwrap();
        assert_eq!((custom.threads, custom.rounds, custom.global_res), (2, 2, 32));
    }

    // spec: TEST-248
    #[test]
    fn invalid_arguments_and_missing_inputs_are_refused_by_name() {
        assert!(parse_args(&a(&["--bogus"]), "2026-12-19").unwrap_err().contains("--bogus"));
        assert!(parse_args(&a(&["--threads"]), "2026-12-19").unwrap_err().contains("needs a value"));
        assert!(parse_args(&a(&["--threads", "0"]), "2026-12-19").unwrap_err().contains(">= 1"));
        assert!(parse_args(&a(&["--rounds", "0"]), "2026-12-19").unwrap_err().contains(">= 1"));
        assert!(parse_args(&a(&["--cells", "24"]), "2026-12-19").unwrap_err().contains("power of two"));
        assert!(parse_args(&a(&["--regions", "r.toml", "--allow-memory-bake"]), "2026-12-19").unwrap_err().contains("mutually exclusive"));
        assert!(parse_args(&a(&["--global-res", "64"]), "2026-12-19").unwrap_err().contains("--allow-memory-bake"));

        let root = std::env::temp_dir().join(format!("xtask-relief-timing-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&root);
        let missing = parse_args(&a(&["--regions", "nope-regions.toml"]), "2026-12-19").unwrap();
        let err = check_inputs(&root, &missing).unwrap_err();
        assert!(err.contains("nope-regions.toml") && err.contains("--regions"), "{err}");

        let mem = parse_args(&a(&["--allow-memory-bake", "--noise", "nope-noise.toml"]), "2026-12-19").unwrap();
        let err = check_inputs(&root, &mem).unwrap_err();
        assert!(err.contains("nope-noise.toml") && err.contains("--noise"), "{err}");

        let ok_noise = root.join("ok-noise.toml");
        std::fs::write(&ok_noise, "").unwrap();
        let missing_stamps =
            parse_args(&a(&["--allow-memory-bake", "--noise", "ok-noise.toml", "--stamps", "nope-stamps.toml"]), "2026-12-19").unwrap();
        let err = check_inputs(&root, &missing_stamps).unwrap_err();
        assert!(err.contains("nope-stamps.toml") && err.contains("--stamps"), "{err}");
        let _ = std::fs::remove_dir_all(&root);
    }

    // spec: TEST-248
    #[test]
    fn summary_table_formatting_and_25_percent_gate_are_deterministic() {
        let rows = vec![
            VariantRow {
                name: "main".into(),
                ms_12_17_1t: 5.000,
                ms_12_17_nt: 1.000,
                ms_14_17_1t: 5.000,
                ms_14_17_nt: 1.000,
                bit_equal: true,
            },
            VariantRow {
                name: "stamps".into(),
                ms_12_17_1t: 5.500,
                ms_12_17_nt: 1.150,
                ms_14_17_1t: 6.000,
                ms_14_17_nt: 1.240,
                bit_equal: true,
            },
            VariantRow {
                name: "noise".into(),
                ms_12_17_1t: 6.000,
                ms_12_17_nt: 1.200,
                ms_14_17_1t: 6.300,
                ms_14_17_nt: 1.260,
                bit_equal: true,
            },
            VariantRow {
                name: "broken".into(),
                ms_12_17_1t: 5.000,
                ms_12_17_nt: 1.000,
                ms_14_17_1t: 5.000,
                ms_14_17_nt: 1.000,
                bit_equal: false,
            },
        ];
        assert!(row_passes_gate(&rows[1], &rows[0]));
        assert!(!row_passes_gate(&rows[2], &rows[0]));
        assert!(!row_passes_gate(&rows[3], &rows[0]));
        let a = format_summary_table(&rows, 20).unwrap();
        let b = format_summary_table(&rows, 20).unwrap();
        assert_eq!(a, b);
        assert!(a.contains("| main | 5.000 | 1.000 | +0.0 % / +0.0 % | 5.000 | 1.000 | +0.0 % / +0.0 % | yes | baseline |"), "{a}");
        assert!(a.contains("| stamps | 5.500 | 1.150 | +10.0 % / +15.0 % | 6.000 | 1.240 | +20.0 % / +24.0 % | yes | PASS |"), "{a}");
        assert!(a.contains("| noise | 6.000 | 1.200 | +20.0 % / +20.0 % | 6.300 | 1.260 | +26.0 % / +26.0 % | yes | FAIL |"), "{a}");
        assert!(a.contains("| broken | 5.000 | 1.000 | +0.0 % / +0.0 % | 5.000 | 1.000 | +0.0 % / +0.0 % | NO | FAIL |"), "{a}");
    }

    // spec: TEST-248
    #[test]
    fn tsv_parser_round_trips_rows_and_refuses_corrupt_input() {
        let raw = "main\t5.000000\t1.000000\t5.000000\t1.000000\ttrue\nstamps\t5.500000\t1.100000\t5.800000\t1.150000\ttrue\n";
        let rows = parse_tsv_rows(raw).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].name, "main");
        assert!(row_passes_gate(&rows[1], &rows[0]));
        assert!(parse_tsv_rows("").unwrap_err().contains("no rows"));
        assert!(parse_tsv_rows("bad\t1.0\n").unwrap_err().contains("expected 6 columns"));
        assert!(parse_tsv_rows("main\t1\t2\t3\t4\tmaybe\n").unwrap_err().contains("invalid bit_equal"));
    }
}
