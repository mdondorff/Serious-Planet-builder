//! The perf preflight scene (TEST-040): `cargo xtask perf preflight`, or `test-render --perf --scene preflight`. It measures the host for
//! about 70 s (the readiness gate, three CPU calibrations 30 s apart, the load of the whole period) and lets
//! `planet_perf::preflight::decide` say whether a perf window may start. It renders nothing and writes no perf log.

use crate::{err, Options};
use planet_perf::preflight::{decide, PreflightFacts, ROUNDS, ROUND_SPACING_S};
use planet_render::GpuContext;
use std::io::Write;

pub const SCENE: &str = "preflight";

pub fn is_preflight_scene(name: &str) -> bool {
    name == SCENE
}

/// The report's place for `--out` (TEST-040, TEST-174): `None` without `--out`; a path that is not a directory (a file name other than `preflight.md`) is refused; the directory is made. A pure check of the
/// option and the file system: it needs no adapter and no world, so a bad `--out` is refused at once whatever the load.
pub fn report_path(o: &Options) -> Result<Option<std::path::PathBuf>, String> {
    let Some(dir) = &o.out else { return Ok(None) };
    let path = crate::streamperf::out_log_path(dir, "preflight.md")?;
    if path.file_name().is_none_or(|n| n != "preflight.md") {
        return Err(format!("--out {}: give a directory (the report is written there as preflight.md)", dir.display()));
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    Ok(Some(path))
}

/// The refusal `test_render` makes before it asks for an adapter (TEST-174): a preflight run with a bad `--out` is refused here, with no adapter, no world and no measurement set up.
pub fn early_refusal(o: &Options) -> Result<(), String> {
    if is_preflight_scene(&o.scene) && (o.perf || o.perf_smoke) {
        report_path(o)?;
    }
    Ok(())
}

/// Measure, decide, print, and refuse (an `Err`) unless the machine is fit, the run is a smoke run or the owner overrode the gate.
pub fn perf_preflight(o: &Options, ctx: &GpuContext, out: &mut dyn Write) -> Result<(), String> {
    let smoke = o.perf_smoke;
    let rounds = if smoke { 1 } else { ROUNDS };
    if smoke {
        writeln!(out, "SMOKE RUN: one calibration round on any adapter; the preflight never refuses and is no measurement").map_err(err)?;
    }
    // The report's place is checked and made before the measurement: a bad `--out` must not cost the run (and `test_render` has already refused it before the adapter, [`early_refusal`]).
    let report_path = report_path(o)?;
    writeln!(out, "preflight: sampling the machine for about {} s ...", 10 + (rounds as u64 - 1) * ROUND_SPACING_S + 2).map_err(err)?;
    let sampler = planet_perf::load::LoadSampler::start(1);
    // The gate samples the machine for its own 10 s window; the calibration rounds follow it.
    let machine = planet_perf::gate::measure_machine(crate::facts(ctx));
    let gate = planet_perf::gate::readiness(&machine);
    let threads = crate::litperf::calibration_threads();
    let mut calibrations = Vec::new();
    for round in 0..rounds {
        if round > 0 {
            std::thread::sleep(std::time::Duration::from_secs(ROUND_SPACING_S));
        }
        calibrations.push(planet_perf::streaming::calibrate_cpu(threads));
    }
    let load = sampler.stop();
    let facts = PreflightFacts {
        gate,
        ac_power: machine.ac_power,
        power_plan: machine.power_scheme.clone(),
        calibrations,
        top: load.top_over_case(),
        reference_machine: planet_perf::check_reference_adapter(&machine.adapter).is_ok(),
    };
    let verdict = decide(&facts);
    for l in &verdict.report {
        writeln!(out, "{l}").map_err(err)?;
    }
    if let Some(path) = &report_path {
        let text = format!("# Perf preflight\n\n```\n{}\n```\n", verdict.report.join("\n"));
        std::fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))?;
        writeln!(out, "report written to {}", path.display()).map_err(err)?;
    }
    if verdict.passed() || smoke {
        return Ok(());
    }
    if o.machine_ready {
        writeln!(out, "preflight FAILED (owner override --machine-ready): the window may start on the owner's word").map_err(err)?;
        return Ok(());
    }
    Err(format!("the preflight refuses the window:\n  {}", verdict.failures.join("\n  ")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options(out: Option<&std::path::Path>) -> Options {
        let mut a: Vec<String> = ["test-render", "--perf-smoke", "--scene", "preflight"].iter().map(|s| s.to_string()).collect();
        if let Some(p) = out {
            a.extend(["--out".to_string(), p.to_str().unwrap().to_string()]);
        }
        crate::parse_args(&a).expect("the options parse")
    }

    // spec: TEST-174, TEST-040
    #[test]
    fn a_report_path_that_is_not_a_directory_is_refused_and_one_that_is_gets_made_without_any_adapter() {
        let started = std::time::Instant::now();
        let e = report_path(&options(Some(std::path::Path::new("report.json")))).unwrap_err();
        assert!(e.contains("give a directory"), "{e}");
        assert!(started.elapsed().as_millis() < 500, "the refusal is a path check, not a setup: {:?}", started.elapsed());
        assert_eq!(report_path(&options(None)).unwrap(), None, "no --out, no report file");
        let dir = std::env::temp_dir().join(format!("planet-preflight-path-{}", std::process::id())).join("made");
        let p = report_path(&options(Some(&dir))).unwrap().expect("a directory gives the report's path");
        assert_eq!(p, dir.join("preflight.md"));
        assert!(dir.is_dir(), "the directory is made now, before the measurement");
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    // spec: TEST-174
    #[test]
    fn the_preflight_scene_refuses_a_bad_out_before_the_adapter_is_asked_for() {
        // `test_render` asks for the adapter only after the options are checked: with an adapter policy that no machine can satisfy the bad `--out` is still the error that comes back.
        let a: Vec<String> = ["test-render", "--perf-smoke", "--scene", "preflight", "--adapter", "software", "--out", "report.json"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let o = crate::parse_args(&a).unwrap();
        assert!(early_refusal(&o).unwrap_err().contains("give a directory"));
        let fine = crate::parse_args(&["test-render".to_string(), "--scene".into(), "hello-triangle".into()]).unwrap();
        assert!(early_refusal(&fine).is_ok(), "other scenes are not checked here");
    }
}
