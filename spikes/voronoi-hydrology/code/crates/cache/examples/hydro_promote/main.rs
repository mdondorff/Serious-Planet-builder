//! Promotable multi-scale Voronoi + River-Graph prototype runner (`hydro_promote`).
//!
//! Runs:
//!   1. Automated promotion-gate invariant tests: CON-14 (1T == 4T bit-exact), CON-30 (tile seam 0 ULP),
//!      GEN-189 (`river_graph::validate` 0 violations + canonical parse round-trip), WDEF-003 hash.
//!   2. Part A: 4-scale M3b production cascade (`9.77 km -> 814 m -> 204 m -> 102 m K7 + e3p + sub-cell RG`).
//!   3. Part B: Real 24-scenario continental Basin Budget / Donor-Lock dataset for interactive UI preview.

mod basin_budget;
mod cascade;
mod export;
mod graph_bridge;
mod primer;
mod voronoi;

use std::env;
use std::path::PathBuf;

fn main() {
    let args: Vec<String> = env::args().collect();
    let threads = 4usize;
    if let Some(pos) = args.iter().position(|a| a == "--export") {
        let out_dir = args
            .get(pos + 1)
            .map(PathBuf::from)
            .unwrap_or_else(|| cascade::data_dir().join("study_export"));
        export::export_all_study_data(&out_dir, threads);
        return;
    }
    let only_invariants = args.iter().any(|a| a == "--invariants");
    let only_cascade = args.iter().any(|a| a == "--cascade");
    let only_budget = args.iter().any(|a| a == "--budget");
    let run_all = !only_invariants && !only_cascade && !only_budget;

    if run_all || only_invariants {
        voronoi::verify_con14_and_con30().expect("CON-14 / CON-30 promotion gate failed");
    }
    if run_all || only_cascade || only_budget {
        let cont = cascade::load_or_build_continent(threads);
        if run_all || only_cascade {
            cascade::run_multiscale_m3b_cascade(&cont, threads);
        }
        if run_all || only_budget {
            basin_budget::generate_basin_budget_dataset(&cont);
        }
    }
}
