//! Tier B (spike/sm-spillfree, S-GroundTex-4 E1; the package `spikes/sm-spillfree/results/results.md`): the spill-free function's compute entries against the
//! CPU. SM-O4: `sm_mean` against GEN-221's weights (the mean appearance within 1e-3, the top two weights within 1e-4, their slots equal where the gap to the next
//! exceeds 2e-4, never one slot twice) on the Earth preset under every rule and none, the corners hit, and the narrowest-ramp table. SM-O5: `sm_trap` bit-equal
//! to the CPU twin `trap_eval` at the same encoded words and inputs. Bounds set in the package before the code.

use planet_frame::surface_material::{trap_encode, trap_eval, SurfaceMaterialTable};
use planet_generators::surface_material::material_weights;
use planet_render::ground_probe::{probe_sm_mean_with, probe_sm_trap};
use planet_render::{AdapterPolicy, GpuContext};
use planet_world_def::surface_material::{Entry, Response};

fn rng(seed: u64) -> impl FnMut() -> f64 {
    let mut s = seed;
    move || {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        (s >> 11) as f64 / (1u64 << 53) as f64
    }
}

fn ctx() -> GpuContext {
    GpuContext::new(AdapterPolicy::from_env()).expect("adapter")
}

fn random_vector(next: &mut impl FnMut() -> f64) -> [f32; 11] {
    let mut v = [0.0f32; 11];
    v[0] = next() as f32;
    v[1] = ((next() - 0.3) * 5_000.0) as f32;
    v[2] = if next() < 0.3 { (next() * 2.0) as f32 } else { 0.0 };
    v[3] = ((next() - 0.5) * 70.0) as f32;
    v[4] = (next() * 3_000.0) as f32;
    v[5] = (next() * 8.0) as f32;
    v[6] = next() as f32;
    v[7] = next() as f32;
    v[8] = (next() * 20.0) as f32;
    v[9] = (next() * 20.0) as f32;
    v[10] = next() as f32;
    v
}

/// SM-O4's bounds over `cases`: returns (worst mean, worst weight, slots compared).
#[allow(clippy::needless_range_loop)] // lanes of four arrays at once
fn check(
    ctx: &GpuContext,
    table: &SurfaceMaterialTable,
    cases: &[([f32; 11], Option<usize>)],
    what: &str,
    generated: bool,
) -> (f64, f64, usize) {
    let app: Vec<[f32; 4]> =
        (0..table.materials.len()).map(|m| [0.1 * m as f32, 1.0 - 0.1 * m as f32, 0.05 * m as f32, 0.2 + 0.08 * m as f32]).collect();
    let got = probe_sm_mean_with(ctx, table, &app, cases, generated).expect("a table the GPU holds");
    let (mut worst_mean, mut worst_w, mut decided) = (0.0f64, 0.0f64, 0usize);
    for (k, ((v, rule), g)) in cases.iter().zip(&got).enumerate() {
        let w = material_weights(table, &v.map(f64::from), *rule);
        let mut mean = [0.0f64; 4];
        for (m, (_, x)) in w.iter().enumerate() {
            for c in 0..4 {
                mean[c] += x * f64::from(app[m][c]);
            }
        }
        for c in 0..4 {
            let e = (f64::from(g.acc[c]) - mean[c]).abs();
            worst_mean = worst_mean.max(e);
            assert!(e <= 1e-3, "{what} {k}: lane {c} of the mean {} against {}", g.acc[c], mean[c]);
        }
        let mut order: Vec<(usize, f64)> = w.iter().enumerate().map(|(m, (_, x))| (m, *x)).collect();
        order.sort_by(|a, b| b.1.total_cmp(&a.1));
        order.push((usize::MAX, -1.0));
        for i in 0..2 {
            let gw = f64::from(g.top[i].1.max(0.0));
            let e = (gw - order[i].1.max(0.0)).abs();
            worst_w = worst_w.max(e);
            assert!(e <= 1e-4, "{what} {k}: weight {i} {} against {} at {v:?}, rule {rule:?}", g.top[i].1, order[i].1);
            let apart_below = order[i].1 - order[i + 1].1 > 2e-4;
            let apart_above = i == 0 || order[i - 1].1 - order[i].1 > 2e-4;
            if apart_below && apart_above && order[i].1 > 0.0 {
                assert_eq!(g.top[i].0 as usize, order[i].0, "{what} {k}: the slot of place {i}");
                decided += 1;
            }
        }
        assert!(g.top[0].0 != g.top[1].0 || g.top[1].0 == u32::MAX, "{what} {k}: one slot twice");
    }
    (worst_mean, worst_w, decided)
}

// spec: REND-080
#[test]
fn sm_o4_the_one_pass_mean_and_top_two_of_the_shader_are_gen_221s_within_the_bounds() {
    let ctx = ctx();
    let earth = SurfaceMaterialTable::earth();
    let rules: Vec<usize> = earth.rules.keys().copied().collect();
    let mut next = rng(41);
    let mut cases: Vec<([f32; 11], Option<usize>)> = Vec::new();
    for k in 0..3_000 {
        cases.push((random_vector(&mut next), if k % 3 == 0 { None } else { Some(rules[k % rules.len()]) }));
    }
    // each response's corners exactly (the break-up at 0.5), under no rule and the first rule
    for e in earth.substrates.iter().chain(&earth.overlays) {
        for r in &e.responses {
            for &x in &r.at {
                let mut v = random_vector(&mut next);
                v[10] = 0.5;
                v[r.channel] = if x.is_finite() { x as f32 } else { (x.signum() * 1e30) as f32 };
                cases.push((v, None));
                cases.push((v, Some(rules[0])));
            }
        }
    }
    for generated in [false, true] {
        let (m, w, d) = check(&ctx, &earth, &cases, "earth", generated);
        assert!(d > 2_000, "only {d} slots compared");
        eprintln!(
            "SM-O4 earth (generated {generated}, {} cases): mean worst {m:e}, top-two weights worst {w:e}, {d} slots compared",
            cases.len()
        );
    }
    // the narrowest ramps of REND-080's precondition (1/64 of their corners) at magnitudes 0.7 and 5,000
    let inf = f64::INFINITY;
    let up = |c: usize, a: f64| Response {
        channel: c,
        at: [a, if a > 0.0 { a * 64.0 / 63.0 } else { a + a.abs() / 64.0 }, inf, inf],
        breakup: 0.0,
    };
    let narrow = SurfaceMaterialTable {
        materials: vec![(1, "a".into()), (2, "b".into()), (3, "f".into()), (4, "o".into())],
        substrates: vec![
            Entry { material: 1, responses: vec![up(0, 0.7), up(1, 5_000.0), up(3, -20.0)] },
            Entry { material: 2, responses: vec![up(4, 900.0)] },
        ],
        overlays: vec![Entry { material: 4, responses: vec![up(6, 0.5)] }],
        fallback: 3,
        rules: Default::default(),
    };
    let mut nc = Vec::new();
    for _ in 0..2_000 {
        let mut v = [0.0f32; 11];
        v[0] = (0.69 + next() * 0.05) as f32;
        v[1] = (4_990.0 + next() * 160.0) as f32;
        v[3] = (-20.5 + next() * 1.0) as f32;
        v[4] = (880.0 + next() * 50.0) as f32;
        v[6] = (0.49 + next() * 0.03) as f32;
        v[10] = 0.5;
        nc.push((v, None));
    }
    for generated in [false, true] {
        let (m, w, _) = check(&ctx, &narrow, &nc, "narrow", generated);
        eprintln!("SM-O4 narrowest ramps (generated {generated}): mean worst {m:e}, top-two weights worst {w:e}");
    }
}

// spec: REND-080
#[test]
fn sm_o5_the_shaders_trapezoid_is_the_cpu_twin_bit_for_bit() {
    let ctx = ctx();
    let inf = f64::INFINITY;
    let mut next = rng(43);
    let mut cases: Vec<([f32; 4], f32)> = Vec::new();
    let shapes: Vec<[f64; 4]> = vec![
        [0.7, 0.7, 1.0, 1.0],
        [-inf, -inf, 0.70, 0.80],
        [0.80, 0.88, inf, inf],
        [-0.5, 0.0, 1.5, 3.0],
        [250.0, 500.0, inf, inf],
        [-4.0, 2.0, inf, inf],
        [0.25, 0.25, 0.25, 0.25],
    ];
    for at in &shapes {
        let t = trap_encode(*at);
        for c in at.iter().filter(|c| c.is_finite()) {
            let mut x = (*c as f32).next_down().next_down();
            for _ in 0..5 {
                cases.push((t, x));
                x = x.next_up();
            }
        }
        for _ in 0..200 {
            cases.push((t, ((next() - 0.5) * 2.0 * 1_000.0) as f32));
        }
    }
    // Steps at 0 (numerics review S1), at the normal inputs round 0 (the GPU may flush subnormals, so none is probed): GEN-221's value, finite.
    for at in [[0.0, 0.0, inf, inf], [-inf, -inf, 0.0, 0.0]] {
        let t = trap_encode(at);
        for x in [-1.0, -2.0 * f32::MIN_POSITIVE, -0.0, 0.0, 2.0 * f32::MIN_POSITIVE, 1.0] {
            cases.push((t, x));
        }
    }
    let got = probe_sm_trap(&ctx, &cases);
    for ((t, x), g) in cases.iter().zip(&got) {
        let want = trap_eval(*t, *x);
        assert_eq!(g.to_bits(), want.to_bits(), "{t:?} at {x:e}: GPU {g} against the twin {want}");
    }
    eprintln!("SM-O5: {} trapezoid evaluations bit-equal", cases.len());
}
