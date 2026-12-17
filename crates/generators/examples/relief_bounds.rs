//! E1 step 0b (spike/local-relief, never merged): the proven term bounds of a recipe file's recipes (noise and stamps) and the stamp exemplars'
//! extremes for a seed. `cargo run --release -p planet-generators --example relief_bounds -- RECIPES [seed]`

use planet_generators::local_relief::{
    exemplars, gully_profile_min, noise_bounds, noise_plan, parse_recipes, stamp_bounds, PERLIN_BOUND, PERLIN_SCALE,
};

fn main() {
    let mut a = std::env::args().skip(1);
    let path = a.next().unwrap_or("spikes/local-relief/recipes-r2.txt".into());
    let seed: u64 = a.next().and_then(|v| v.parse().ok()).unwrap_or(14);
    let text = std::fs::read_to_string(&path).expect("recipes");
    let file = parse_recipes(&text).expect("parse");
    println!("PERLIN_SCALE {PERLIN_SCALE}, noise bound N = {PERLIN_BOUND:.4}, gully profile min {:.5}", gully_profile_min());
    let ex = exemplars(seed);
    for (k, fam) in ex.iter().enumerate() {
        for (i, e) in fam.iter().enumerate() {
            let lo = e.h.iter().fold(f32::INFINITY, |a, v| a.min(*v));
            let hi = e.h.iter().fold(f32::NEG_INFINITY, |a, v| a.max(*v));
            let rms = (e.h.iter().map(|v| f64::from(*v) * f64::from(*v)).sum::<f64>() / e.h.len() as f64).sqrt();
            println!("exemplar kind {k} #{i}: min {lo:.3} max {hi:.3} rms {rms:.3}");
        }
    }
    println!("| recipe | octaves (cell m: a) | sum a | 1/sqrt(sum a^2) | hard factor 2 sum a / sqrt(sum a^2) | noise neg / pos m | stamp neg / pos m |");
    println!("|---|---|---|---|---|---|---|");
    for (i, r) in file.recipes.iter().enumerate() {
        let plan = noise_plan(seed, i, r, None);
        let oct: Vec<String> = plan.octaves.iter().map(|t| format!("{:.1}: {:.4}", t.cell_m, t.a)).collect();
        let sa: f64 = plan.octaves.iter().map(|t| t.a).sum();
        let (nn, np) = noise_bounds(r, &plan);
        let fam = &ex[(r.stamp_kind as usize).min(ex.len() - 1)];
        let (sn, sp) = stamp_bounds(r, fam);
        println!(
            "| {} | {} | {sa:.4} | {:.4} | {:.4} | {nn:.3} / {np:.3} | {sn:.3} / {sp:.3} |",
            r.name,
            oct.join(", "),
            plan.inv_norm,
            2.0 * sa * plan.inv_norm
        );
    }
}
