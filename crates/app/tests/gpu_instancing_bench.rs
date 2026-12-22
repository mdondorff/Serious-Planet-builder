// spec: REND-095, TEST-253
//! Tier-C CLI smoke tests for `planet test-render --scene instancing-bench` and `--perf-smoke --scene instancing-bench`.

use std::path::PathBuf;

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("planet-instancing-bench-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

// spec: REND-095, TEST-253
#[test]
fn test_render_instancing_bench_writes_all_outputs_and_perf_smoke_prints_cost_table() {
    let dir = temp_dir("cli");
    let mut out = Vec::new();
    let args = [
        "test-render".to_string(),
        "--scene".into(),
        "instancing-bench".into(),
        "--adapter".into(),
        "software".into(),
        "--size".into(),
        "160x90".into(),
        "--out-dir".into(),
        dir.to_string_lossy().into_owned(),
    ];
    planet::run(&args, &mut out).expect("instancing-bench render");
    for file in ["lit-geom.png", "lit-cards.png", "debug-kind.png", "ic8-backlit-on.png", "ic8-backlit-off.png", "bench.txt"] {
        let p = dir.join(file);
        assert!(p.is_file() && std::fs::metadata(&p).unwrap().len() > 0, "missing or empty {}", p.display());
    }
    let bench_txt = std::fs::read_to_string(dir.join("bench.txt")).expect("bench.txt");
    assert!(bench_txt.contains("geometry no-prepass") && bench_txt.contains("geometry prepass"));
    assert!(bench_txt.contains("alpha-cards no-prepass") && bench_txt.contains("alpha-cards prepass"));
    assert!(bench_txt.contains("ic8_upsample half_res") && bench_txt.contains("ic8_upsample quarter_res"));

    // `--perf-smoke --scene instancing-bench` runs cleanly on software and prints the cost table.
    let mut perf_out = Vec::new();
    let perf_txt = dir.join("perf-smoke.txt");
    let perf_args = [
        "test-render".to_string(),
        "--perf-smoke".into(),
        "--scene".into(),
        "instancing-bench".into(),
        "--adapter".into(),
        "software".into(),
        "--size".into(),
        "160x90".into(),
        "--out".into(),
        perf_txt.to_string_lossy().into_owned(),
    ];
    planet::run(&perf_args, &mut perf_out).expect("instancing-bench perf-smoke");
    let s = String::from_utf8(perf_out).expect("utf8");
    assert!(s.contains("SMOKE - NOT a measurement"), "{s}");
    assert!(s.contains("ms_per_M_tris") && s.contains("ms_per_M_frags"), "{s}");
    assert!(perf_txt.is_file(), "perf-smoke wrote --out file");

    let _ = std::fs::remove_dir_all(&dir);
}
