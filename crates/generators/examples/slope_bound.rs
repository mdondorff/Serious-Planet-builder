//! E1 Stop A (task 4.4, spike/local-relief, never merged): the inputs of the slope bound `S_i` of a recipe file's recipes, and the slope of `v_i`
//! (response 1, drivers frozen) measured by central differences at random points, to set beside the proven bound.
//! `cargo run --release -p planet-generators --example slope_bound -- RECIPES [seed] [points]`
//! Prints: per family the exemplars' range and largest adjacent texel difference (raw and after GEN-233's soft clip); per recipe the plan's
//! octaves; the measured maximum and p99.99 of `|grad v_i|` for noise (with and without the gullies) and stamps.

use planet_core::cube::{direction_to_face, face_to_direction, TangentWarp};
use planet_core::{Face, Vec3};
use planet_generators::local_relief::{
    exemplars, hash3, noise_plan, noise_relief_plan, parse_recipes, stamp_relief, unit, PointIn, EXEMPLAR_N, HEX_TURN_DEG,
};

const R: f64 = 6_371_000.0;

fn clip(e: f64) -> f64 {
    if e.abs() <= 2.5 {
        e
    } else {
        e.signum() * (2.5 + libm::tanh(e.abs() - 2.5))
    }
}

fn main() {
    let mut a = std::env::args().skip(1);
    let path = a.next().unwrap_or("spikes/local-relief/recipes-r2.txt".into());
    let seed: u64 = a.next().and_then(|v| v.parse().ok()).unwrap_or(14);
    let n_pts: usize = a.next().and_then(|v| v.parse().ok()).unwrap_or(200_000);
    let text = std::fs::read_to_string(&path).expect("recipes");
    let file = parse_recipes(&text).expect("parse");
    let ex = exemplars(seed);
    let n = EXEMPLAR_N;
    for (k, fam) in ex.iter().enumerate() {
        let (mut lo, mut hi, mut du, mut dv, mut cdu, mut cdv) = (f64::INFINITY, f64::NEG_INFINITY, 0.0f64, 0.0f64, 0.0f64, 0.0f64);
        for e in fam {
            let g = |i: usize, j: usize| f64::from(e.h[j * n + i]);
            for j in 0..n {
                for i in 0..n {
                    lo = lo.min(g(i, j));
                    hi = hi.max(g(i, j));
                    if i + 1 < n {
                        du = du.max((g(i + 1, j) - g(i, j)).abs());
                        cdu = cdu.max((clip(g(i + 1, j)) - clip(g(i, j))).abs());
                    }
                    if j + 1 < n {
                        dv = dv.max((g(i, j + 1) - g(i, j)).abs());
                        cdv = cdv.max((clip(g(i, j + 1)) - clip(g(i, j))).abs());
                    }
                }
            }
        }
        println!(
            "family {k}: range [{lo:.4}, {hi:.4}] clipped [{:.4}, {:.4}]; max adjacent difference u {du:.4} v {dv:.4}, clipped u {cdu:.4} v {cdv:.4}",
            clip(lo),
            clip(hi)
        );
    }
    for (i, r) in file.recipes.iter().enumerate() {
        let plan = noise_plan(seed, i, r, None);
        let oct: Vec<String> = plan.octaves.iter().map(|t| format!("{:.3}: {:.4}", t.cell_m, t.a)).collect();
        println!(
            "recipe {}: A {} basis {:?} k {} warp {} / {} gully {} / {} ({} oct), inv_norm {:.6}, inv_gully_norm {:.6}, octaves [{}]; stamps cell {} texel {}",
            r.name,
            r.amplitude_m,
            r.basis,
            r.erosion_k,
            r.warp_m,
            r.warp_wavelength_m,
            r.gully_m,
            r.gully_wavelength_m,
            plan.gully.len(),
            plan.inv_norm,
            plan.inv_gully_norm,
            oct.join(", "),
            r.stamp_cell_m,
            r.stamp_texel_m
        );
        // measured slope of v_i at response 1: central differences 0.05 m along two tangent axes, drivers (fall line, slope) frozen
        let h = 0.05;
        let mut noise_g: Vec<f64> = Vec::with_capacity(n_pts);
        let mut nogully_g: Vec<f64> = Vec::with_capacity(n_pts);
        let mut stamp_g: Vec<f64> = Vec::with_capacity(n_pts);
        let mut r0 = r.clone();
        r0.gully_m = 0.0;
        let plan0 = noise_plan(seed, i, &r0, None);
        let turn = HEX_TURN_DEG.to_radians();
        let (cs, sn) = (libm::cos(turn), libm::sin(turn));
        let k_plane = R * core::f64::consts::FRAC_PI_4;
        for q in 0..n_pts as i64 {
            let s = unit(hash3(q, 1, 0, 0x534c)) * 1.6 - 0.8;
            let t = unit(hash3(q, 2, 0, 0x534c)) * 1.6 - 0.8;
            let d = face_to_direction(&TangentWarp, Face(0), s, t);
            let ex1 = {
                let z = if d.z.abs() < 0.9 { Vec3::new(0.0, 0.0, 1.0) } else { Vec3::new(1.0, 0.0, 0.0) };
                (z - d * z.dot(d)).normalized()
            };
            let ex2 = d.cross(ex1).normalized();
            // a frozen pre-relief gradient of 40 deg (gully share 1 for rock's 8-30 deg ramp) in a hashed direction
            let ang = unit(hash3(q, 3, 0, 0x534c)) * core::f64::consts::TAU;
            let gdir = ex1 * libm::cos(ang) + ex2 * libm::sin(ang);
            let gm = libm::tan(40f64.to_radians());
            let grad = [gdir.x * gm, gdir.y * gm, gdir.z * gm];
            let pt_at = |dd: Vec3| {
                let (f, fs, ft) = direction_to_face(&TangentWarp, dd);
                let (x, y) = (fs * k_plane, ft * k_plane);
                PointIn {
                    p: [dd.x * R, dd.y * R, dd.z * R],
                    d: dd,
                    grad,
                    height_over_sea_m: 100.0,
                    recipe_weights: vec![1.0; file.recipes.len()],
                    face: f.0,
                    plane: [x * cs - y * sn, x * sn + y * cs],
                }
            };
            let fall = |_cell: f64, vi: i64, vj: i64| {
                let a = unit(hash3(vi, vj, 0, 0x6661)) * core::f64::consts::TAU;
                [libm::cos(a), libm::sin(a)]
            };
            let step = |e: Vec3, sgn: f64| (d + e * (sgn * h / R)).normalized();
            let fd = |v: &dyn Fn(&PointIn) -> f64| -> f64 {
                let g1 = (v(&pt_at(step(ex1, 1.0))) - v(&pt_at(step(ex1, -1.0)))) / (2.0 * h);
                let g2 = (v(&pt_at(step(ex2, 1.0))) - v(&pt_at(step(ex2, -1.0)))) / (2.0 * h);
                libm::sqrt(g1 * g1 + g2 * g2)
            };
            noise_g.push(fd(&|p: &PointIn| noise_relief_plan(r, &plan, p)));
            nogully_g.push(fd(&|p: &PointIn| noise_relief_plan(&r0, &plan0, p)));
            stamp_g.push(fd(&|p: &PointIn| stamp_relief(seed, i, r, &ex, p, &fall)));
        }
        for (name, v) in [("noise", &mut noise_g), ("noise without gullies", &mut nogully_g), ("stamps (raw exemplars)", &mut stamp_g)] {
            v.sort_by(f64::total_cmp);
            let mx = v[v.len() - 1];
            let p9999 = v[(v.len() as f64 * 0.9999) as usize];
            let p99 = v[(v.len() as f64 * 0.99) as usize];
            println!(
                "measured {} {name}: max {mx:.4} ({:.1} deg), p99.99 {p9999:.4}, p99 {p99:.4} ({:.1} deg) over {} points",
                r.name,
                libm::atan(mx).to_degrees(),
                libm::atan(p99).to_degrees(),
                v.len()
            );
        }
    }
}
