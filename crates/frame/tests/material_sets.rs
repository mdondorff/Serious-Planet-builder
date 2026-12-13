//! TEST-232 tier A: the CPU twin of REND-091's set sums and blend (S-GroundTex-5 E1): the scenarios, the weights' sum, the continuity bound the
//! tier-B oracle judges the shader by, and the refusals.
use planet_frame::material_sets::{layer_sums, ranks, set_blend, MAX_LAYERS};

fn sums(v: &[f64]) -> [f64; MAX_LAYERS] {
    let mut s = [0.0; MAX_LAYERS];
    s[..v.len()].copy_from_slice(v);
    s
}

// spec: REND-091
#[test]
fn a_set_leaves_where_the_second_and_third_tie() {
    let b = set_blend(&sums(&[0.5, 0.25, 0.25]));
    assert_eq!((b.first, b.second), (0, 1), "the lower layer first on a tie");
    assert_eq!(b.weight[1], 0.0);
    assert!(!b.sample_second);
    assert!((b.weight[0] - 0.25 / 0.27).abs() < 1e-15, "{}", b.weight[0]);
    assert!((b.flat - (1.0 - 0.25 / 0.27)).abs() < 1e-15);
}

// spec: REND-091
#[test]
fn three_equal_sets_take_the_flat_level() {
    let b = set_blend(&sums(&[0.3, 0.3, 0.3, 0.1]));
    assert_eq!(b.weight, [0.0; MAX_LAYERS]);
    assert_eq!(b.flat, 1.0);
    assert!(!b.sample_second);
}

// spec: REND-091
#[test]
fn the_weights_and_the_flat_share_sum_to_one_and_are_never_negative() {
    let mut x = 0x2545f491u64;
    let mut rnd = || {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        (x >> 11) as f64 / (1u64 << 53) as f64
    };
    for _ in 0..20_000 {
        let raw: Vec<f64> = (0..5).map(|_| rnd()).collect();
        let t: f64 = raw.iter().sum();
        // a share of the weight on materials without a set, as LOOK-016's shore and seabed
        let textured = rnd();
        let b = set_blend(&sums(&raw.iter().map(|v| textured * v / t).collect::<Vec<_>>()));
        let total: f64 = b.weight.iter().sum::<f64>() + b.flat;
        assert!((total - 1.0).abs() < 1e-12, "{total}");
        assert!(b.weight.iter().all(|w| *w >= 0.0) && b.flat >= 0.0, "{b:?}");
    }
}

// spec: TEST-232
#[test]
fn every_layer_weight_obeys_the_continuity_bound_through_crossings_and_a_three_way_tie() {
    // Paths in the sums (the shader's inputs), steps of 1e-3: the second and third crossing, the first and second crossing (the swap), and
    // through a three-way tie, and the first and second crossing near the third (s1 - s3 = 0.018: numerics review 2026-12-12, where a fade on the
    // second's share alone jumps) and within 1e-6 of it (s1 - s3 = 4.4e-7: where a ratio floor of 1e-6 jumps by up to 2.2e-5). Each layer's weight moves by at most C ds / (D_min + 0.02) + 8 ds between neighbouring steps, C = 3 + 3 FADE_HI /
    // (FADE_HI - FADE_LO) (TEST-232: the shares' partials and the ratio fade's slope).
    use planet_frame::material_sets::{FADE_HI, FADE_LO};
    let coefficient = 3.0 + 3.0 * FADE_HI / (FADE_HI - FADE_LO);
    let paths: [&dyn Fn(f64) -> [f64; MAX_LAYERS]; 5] = [
        &|t| sums(&[0.6, 0.2 + 0.1 * t, 0.2 - 0.1 * t]),
        &|t| sums(&[0.4 + 0.1 * t, 0.4 - 0.1 * t, 0.2]),
        &|t| sums(&[0.3393 + 1e-4 * t, 0.3393 - 1e-4 * t, 0.3213]),
        &|t| sums(&[0.3213 + 4.4e-7 + 3e-8 * t, 0.3213 + 4.4e-7 - 3e-8 * t, 0.3213]),
        &|t| sums(&[1.0 / 3.0 + 0.1 * t, 1.0 / 3.0 - 0.05 * t, 1.0 / 3.0 - 0.05 * t]),
    ];
    for (k, path) in paths.iter().enumerate() {
        let mut prev = None;
        let mut t = -1.0;
        while t <= 1.0 + 1e-12 {
            let s = path(t);
            let b = set_blend(&s);
            let [a, bb, c] = ranks(&s);
            let d = s[a] + s[bb] - 2.0 * s[c];
            if let Some((ps, pb, pd)) = prev {
                let ps: [f64; MAX_LAYERS] = ps;
                let pb: planet_frame::material_sets::SetBlend = pb;
                let ds = (0..MAX_LAYERS).map(|i| (s[i] - ps[i]).abs()).fold(0.0, f64::max);
                let bound = coefficient * ds / (f64::min(d, pd) + 0.02) + 8.0 * ds + 1e-6;
                for i in 0..MAX_LAYERS {
                    let dw = (b.weight[i] - pb.weight[i]).abs();
                    assert!(dw <= bound, "path {k}, t {t:.3}, layer {i}: the weight moved {dw:.3e} over the bound {bound:.3e}");
                }
            }
            prev = Some((s, b, d));
            t += 1e-3;
        }
    }
}

// spec: TEST-232
#[test]
fn the_layer_sums_refuse_a_missing_layer_and_more_than_eight_layers() {
    let s = layer_sums(&[0.2, 0.3, 0.5], &[Some(0), Some(4), Some(4)], 5).unwrap();
    assert_eq!(&s[..5], &[0.2, 0.0, 0.0, 0.0, 0.8]);
    // a material without a set adds to no layer
    let s = layer_sums(&[0.2, 0.3, 0.5], &[Some(0), None, Some(4)], 5).unwrap();
    assert_eq!(&s[..5], &[0.2, 0.0, 0.0, 0.0, 0.5]);
    let e = layer_sums(&[0.2, 0.8], &[Some(0), Some(5)], 5).unwrap_err();
    assert!(e.contains("slot 1") && e.contains("layer 5") && e.contains("5 layers"), "{e}");
    let e = layer_sums(&[1.0], &[Some(0)], 9).unwrap_err();
    assert!(e.contains("9 layers") && e.contains("at most 8"), "{e}");
}

// spec: TEST-232
#[test]
fn the_uniform_takes_the_slots_layers_and_the_sets_constants_and_refuses_what_it_cannot_hold() {
    use planet_frame::surface_material::{put_sets, SetConstants, MATERIAL_TABLE_BYTES, SET_AUX2_VEC4, SET_AUX_VEC4, SLOT_AUX_VEC4};
    let mut t = vec![0u8; MATERIAL_TABLE_BYTES];
    let c = |l: f32, r: f32, p: i32| SetConstants {
        mean_luminance: l,
        mean_roughness: r,
        period_u: p,
        bedded: p == 90,
        mean_height: 0.5,
        far_g: 0.75,
    };
    let sets = [c(0.2, 0.7, 90), c(0.3, 0.55, 60)];
    put_sets(&mut t, &[(0.04, 0.0, Some(1)), (0.04, 0.0, Some(0)), (0.04, 0.0, None)], &sets).unwrap();
    let f = |vec4: usize, lane: usize| {
        let at = 16 * vec4 + 4 * lane;
        f32::from_le_bytes([t[at], t[at + 1], t[at + 2], t[at + 3]])
    };
    assert_eq!([f(SLOT_AUX_VEC4, 0), f(SLOT_AUX_VEC4, 2), f(SLOT_AUX_VEC4 + 1, 2), f(SLOT_AUX_VEC4 + 2, 2)], [0.04, 1.0, 0.0, 255.0]);
    assert_eq!([f(SET_AUX_VEC4 + 1, 0), f(SET_AUX_VEC4 + 1, 1), f(SET_AUX_VEC4 + 1, 2), f(SET_AUX_VEC4 + 1, 3)], [0.3, 0.55, 60.0, 0.0]);
    assert_eq!(f(SET_AUX_VEC4, 3), 1.0, "the bedded flag");
    assert_eq!([f(SET_AUX2_VEC4, 0), f(SET_AUX2_VEC4, 1)], [0.5, 0.75], "set_aux2 carries mean_height and far_g");
    assert_eq!(SET_AUX2_VEC4 + 8, MATERIAL_TABLE_BYTES / 16, "set_aux2 ends the uniform");
    let e = put_sets(&mut t, &[(0.04, 0.0, Some(2))], &sets).unwrap_err();
    assert!(e.contains("slot 0") && e.contains("layer 2"), "{e}");
    let e = put_sets(&mut t, &[], &[c(0.2, 0.5, 50)]).unwrap_err();
    assert!(e.contains("50/32") && e.contains("multiple of 15"), "{e}");
    let e = put_sets(&mut t, &[], &[c(0.2, 0.01, 60)]).unwrap_err();
    assert!(e.contains("mean roughness") && e.contains("0.01"), "{e}");
    let e = put_sets(&mut t, &[], &[c(0.005, 0.5, 60)]).unwrap_err();
    assert!(e.contains("set 0") && e.contains("0.005"), "{e}");
    let mut bad_h = c(0.2, 0.5, 60);
    bad_h.mean_height = 1.2;
    assert!(put_sets(&mut t, &[], &[bad_h]).unwrap_err().contains("mean height"));
    let mut bad_fg = c(0.2, 0.5, 60);
    bad_fg.far_g = 0.005;
    assert!(put_sets(&mut t, &[], &[bad_fg]).unwrap_err().contains("far_g"));
    let e = put_sets(&mut t, &[], &[c(0.2, 0.5, 60); 9]).unwrap_err();
    assert!(e.contains("9 layers"), "{e}");
}
