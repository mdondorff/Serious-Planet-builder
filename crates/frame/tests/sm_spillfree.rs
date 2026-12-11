//! Tier A (spike/sm-spillfree, S-GroundTex-4 E1; the package `spikes/sm-spillfree/results/results.md`): the trapezoid encoding against GEN-221 (SM-O1), an f32
//! twin of the one-pass mean and top two against GEN-221's weights (SM-O2), and every preset's materials in at most one entry besides the fallback (SM-O3).

use planet_frame::surface_material::{trap_encode, trap_eval};
use planet_generators::surface_material::{material_weights, trapezoid};
use planet_world_def::surface_material::{Entry, Response, SurfaceMaterialTable};

fn rng(seed: u64) -> impl FnMut() -> f64 {
    let mut s = seed;
    move || {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        (s >> 11) as f64 / (1u64 << 53) as f64
    }
}

// spec: REND-080
#[test]
fn sm_o1_the_encoded_trapezoid_is_gen_221s_at_every_f32_for_steps_and_open_ends_and_within_the_ramp_bound() {
    let inf = f64::INFINITY;
    // Steps at corners that are and are not f32 numbers, open ends, mixed shapes.
    let exact: Vec<[f64; 4]> = vec![
        [0.7, 0.7, 1.0, 1.0],
        [0.5, 0.5, 2.25, 2.25],
        [-4.0, -4.0, 0.1, 0.1],
        [-inf, -inf, 0.70, 0.70],
        [0.25, 0.25, inf, inf],
        [-inf, -inf, inf, inf],
        [1.0e-3, 1.0e-3, 1.0e-3, 1.0e-3],
        [-0.3, -0.3, -0.3, -0.3],
        // steps at 0, the commonest depth on dry land (numerics review S1): every encoded word finite
        [0.0, 0.0, inf, inf],
        [-inf, -inf, 0.0, 0.0],
        [0.0, 0.0, 0.0, 0.0],
    ];
    for at in &exact {
        let t = trap_encode(*at);
        assert!(t.iter().all(|w| w.is_finite()), "{at:?}: an encoded word is not finite: {t:?}");
        // every f32 near each finite corner, and a spread of others
        let mut xs: Vec<f32> = vec![-1.0e30, -1.0e6, -1.0, 0.0, 1.0, 1.0e6, 1.0e30];
        for c in at.iter().filter(|c| c.is_finite()) {
            let mut x = *c as f32;
            for _ in 0..4 {
                x = x.next_down();
            }
            for _ in 0..9 {
                xs.push(x);
                x = x.next_up();
            }
        }
        for x in xs {
            // inputs within 2^-125 of 0 other than +-0 lie inside the 2^-126 ramp of a step at 0 (`trap_encode`); the GPU flushes the subnormal ones to 0
            if x != 0.0 && x.abs() < 2.0 * f32::MIN_POSITIVE {
                continue;
            }
            let want = trapezoid(*at, f64::from(x));
            let got = f64::from(trap_eval(t, x));
            assert_eq!(got, want, "{at:?} at {x:e} (encoded {t:?})");
        }
    }
    // Ramps at the precondition's narrowest width (1/64 of the larger corner) and wider, at magnitudes 0.7 to 5,000: within 1.5e-5.
    let mut next = rng(7);
    let mut worst = 0.0f64;
    for k in 0..2_000 {
        let m: f64 = [0.7, 3.0, 80.0, 900.0, 5_000.0][k % 5] * (if k % 2 == 0 { 1.0 } else { -1.0 });
        let w = m.abs() / 64.0 * (1.0 + 3.0 * next());
        let a = m;
        let b = a + w;
        let c = b + w * 2.0 * next();
        let d = c + w * (1.0 + next());
        let at = [a, b, c, d];
        let t = trap_encode(at);
        for _ in 0..20 {
            let x = (a - w + (d - a + 2.0 * w) * next()) as f32;
            let e = (f64::from(trap_eval(t, x)) - trapezoid(at, f64::from(x))).abs();
            worst = worst.max(e);
            assert!(e <= 1.5e-5, "{at:?} at {x}: |d| {e:e}");
        }
    }
    eprintln!("SM-O1 ramps: worst {worst:e} (bound 1.5e-5)");
}

/// The f32 twin of the WGSL one-pass function (the package's definitions): the mean appearance and the top two `(slot, weight)`.
fn one_pass(table: &SurfaceMaterialTable, app: &[[f32; 4]], v: [f32; 11], rule: Option<usize>) -> ([f32; 4], [(usize, f32); 2]) {
    let r = rule.and_then(|t| table.rules.get(&t));
    let slot = |id: u16| table.materials.iter().position(|(m, _)| *m == id).unwrap();
    let bias = |c: usize| r.and_then(|r| r.bias.get(&c)).copied().unwrap_or(0.0) as f32;
    let scale = |id: u16| r.and_then(|r| r.scale.get(&id)).copied().unwrap_or(1.0) as f32;
    let product = |e: &Entry| -> f32 {
        let mut p = scale(e.material);
        for resp in &e.responses {
            let x = (v[resp.channel] + bias(resp.channel)) + resp.breakup as f32 * (v[10] - 0.5);
            p *= trap_eval(trap_encode(resp.at), x);
        }
        p
    };
    let add = |acc: &mut [f32; 4], w: f32, a: [f32; 4]| {
        for i in 0..4 {
            acc[i] += w * a[i];
        }
    };
    let push = |top: &mut [(usize, f32); 2], id: usize, w: f32| {
        if w > top[0].1 {
            top[1] = top[0];
            top[0] = (id, w);
        } else if w > top[1].1 {
            top[1] = (id, w);
        }
    };
    let mut acc = [0.0f32; 4];
    let mut left = 1.0f32;
    let mut top_o = [(usize::MAX, -1.0f32); 2];
    for e in table.overlays.iter().rev() {
        let c = product(e).clamp(0.0, 1.0);
        let w = c * left;
        add(&mut acc, w, app[slot(e.material)]);
        push(&mut top_o, slot(e.material), w);
        left *= 1.0 - c;
    }
    let mut acc_s = [0.0f32; 4];
    let mut s = 0.0f32;
    let mut top_s = [(usize::MAX, -1.0f32); 2];
    for e in &table.substrates {
        let q = product(e);
        s += q;
        add(&mut acc_s, q, app[slot(e.material)]);
        push(&mut top_s, slot(e.material), q);
    }
    let ds = left / s.max(1.0);
    let fb = left * (1.0 - s).max(0.0);
    for i in 0..4 {
        acc[i] += acc_s[i] * ds + fb * app[slot(table.fallback)][i];
    }
    // the candidates merged, a repeated slot summed (no slot twice)
    let mut cand: Vec<(usize, f32)> = Vec::new();
    for (id, w) in top_s.iter().map(|(i, q)| (*i, q * ds)).chain([(slot(table.fallback), fb)]).chain(top_o) {
        if id == usize::MAX {
            continue;
        }
        match cand.iter_mut().find(|(i, _)| *i == id) {
            Some(c) => c.1 += w,
            None => cand.push((id, w)),
        }
    }
    let mut top = [(usize::MAX, -1.0f32); 2];
    for (id, w) in cand {
        push(&mut top, id, w);
    }
    (acc, top)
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

// spec: REND-080
#[test]
fn sm_o2_the_one_pass_mean_and_top_two_are_gen_221s_within_the_bounds() {
    let table = SurfaceMaterialTable::earth();
    let app: Vec<[f32; 4]> =
        (0..table.materials.len()).map(|m| [0.1 * m as f32, 1.0 - 0.1 * m as f32, 0.05 * m as f32, 0.2 + 0.08 * m as f32]).collect();
    let rules: Vec<usize> = table.rules.keys().copied().collect();
    let mut next = rng(11);
    let (mut worst_mean, mut worst_w, mut decided) = (0.0f64, 0.0f64, 0usize);
    for k in 0..20_000 {
        let v = random_vector(&mut next);
        let rule = if k % 3 == 0 { None } else { Some(rules[k % rules.len()]) };
        let (acc, top) = one_pass(&table, &app, v, rule);
        let w = material_weights(&table, &v.map(f64::from), rule);
        let mut mean = [0.0f64; 4];
        for (m, (_, x)) in w.iter().enumerate() {
            for c in 0..4 {
                mean[c] += x * f64::from(app[m][c]);
            }
        }
        for c in 0..4 {
            let e = (f64::from(acc[c]) - mean[c]).abs();
            worst_mean = worst_mean.max(e);
            assert!(e <= 1e-3, "case {k}: lane {c} mean {} against {}", acc[c], mean[c]);
        }
        let mut order: Vec<(usize, f64)> = w.iter().enumerate().map(|(m, (_, x))| (m, *x)).collect();
        order.sort_by(|a, b| b.1.total_cmp(&a.1));
        for i in 0..2 {
            let e = (f64::from(top[i].1) - order[i].1).abs();
            worst_w = worst_w.max(e);
            assert!(e <= 1e-4, "case {k}: weight {i} {} against {}", top[i].1, order[i].1);
            if order[i].1 - order[i + 1].1 > 2e-4 && (i == 0 || order[i - 1].1 - order[i].1 > 2e-4) {
                assert_eq!(top[i].0, order[i].0, "case {k}: the id of place {i}");
                decided += 1;
            }
        }
        assert!(top[0].0 != top[1].0 || top[1].0 == usize::MAX, "case {k}: one id twice");
    }
    // a coverage guard (the second place ties at 0 in many cases): enough places compared to show the ids
    assert!(decided > 15_000, "only {decided} places decided");
    eprintln!("SM-O2: mean worst {worst_mean:e}, top-two weights worst {worst_w:e}, {decided} ids compared");
}

// spec: REND-080
#[test]
fn sm_o3_every_preset_has_each_material_in_at_most_one_entry_besides_the_fallback() {
    // One entry per preset of WDEF-021 (a new preset is one more entry).
    #[allow(clippy::single_element_loop)]
    for (name, t) in [("earth", SurfaceMaterialTable::earth())] {
        let mut seen = std::collections::BTreeMap::new();
        for e in t.substrates.iter().chain(&t.overlays) {
            *seen.entry(e.material).or_insert(0) += 1;
        }
        assert!(seen.values().all(|n| *n == 1), "{name}: a material in two entries: {seen:?}");
        assert!(!seen.contains_key(&t.fallback), "{name}: the fallback is also an entry");
    }
    // the twin's limit, shown: a material in two entries can be under-ranked only when both are outside their group's top two; here they are summed
    let r = |c: usize| Response { channel: c, at: [-f64::INFINITY, -f64::INFINITY, f64::INFINITY, f64::INFINITY], breakup: 0.0 };
    let t = SurfaceMaterialTable {
        materials: vec![(1, "a".into()), (2, "b".into()), (3, "f".into())],
        substrates: vec![Entry { material: 1, responses: vec![r(0)] }],
        overlays: vec![Entry { material: 1, responses: vec![r(0)] }],
        fallback: 3,
        rules: Default::default(),
    };
    let (_, top) = one_pass(&t, &[[0.0; 4]; 3], [0.5; 11], None);
    assert_eq!(top[0], (0, 1.0), "the overlay covers all: one id, summed");
    // the GPU's packing refuses such a table, naming the material (the lead's check: no silent drift)
    let e = planet_frame::surface_material::pack_table(&t, &[[0.5; 4]; 3], true).unwrap_err();
    assert!(e.contains("material 1") && e.contains("SPIKE-161"), "{e}");
    let mut fb = SurfaceMaterialTable::earth();
    fb.fallback = fb.substrates[0].material;
    let n = fb.materials.len();
    assert!(planet_frame::surface_material::pack_table(&fb, &vec![[0.5; 4]; n], true).unwrap_err().contains("the fallback"));
}
