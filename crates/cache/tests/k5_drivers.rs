//! Tier A, GEN-211 and TEST-201: K5's regional solve reads the climate and rock drivers. On the fixture face of the region bake tests (a ridge that falls to the sea) the solve of a spec with the drivers is run through
//! `solve_region_with`: an arid region (a small runoff weight) erodes materially less than a humid one, the exponent 0 of the erodibility is the uniform K of 1 bit for bit, the thread count enters no bit, and a spec and a
//! call that disagree about the drivers are refused.

use planet_cache::region_bake::{solve_region_exponent, solve_region_with, K5Rock, RegionSolve, RegionSpec};
use planet_core::{Face, Vec3};
use planet_generators::bake::carve::CarveParams;
use planet_generators::runoff::{k5_erodibility, K5_K_EXPONENT};

/// The erodibility of a fixture's rock at a direction and a height.
type KFn<'a> = &'a (dyn Fn(Vec3, f64) -> f64 + Sync);

const R: f64 = 6_371_000.0;

fn spec(threads: usize) -> RegionSpec {
    RegionSpec {
        seed: 3,
        face: Face(2),
        radius_m: R,
        regional: 64,
        region: (16, 39, 16, 39),
        margin: 6,
        tile: 64,
        halo: 24,
        rounds: 2,
        threads,
        res: 64,
        base_id: 7,
        inputs_id: 11,
        height_bounds: (-11_000.0, 9_000.0),
        keep_channels: false,
        rivers: false,
        holes: false,
        k5_drivers: true,
        body: planet_cache::region_bake::BODY_PLANET,
        sea_level_m: planet_cache::region_bake::DEFAULT_SEA_LEVEL_M,
    }
}

/// A ridge on the face's upper side that falls to the sea on the other, with a little relief across it.
fn base(d: Vec3) -> f64 {
    500.0 - 2400.0 * (d.x - 0.1) + 120.0 * libm::sin(40.0 * d.z)
}

/// The erodibility of the fixture's rock: varies across the face (a soft and a hard side), always above 0.
fn varying_k(d: Vec3, _z: f64) -> f64 {
    0.4 + 1.6 * (0.5 + 0.5 * libm::sin(9.0 * d.y + 2.0 * d.z))
}

fn uplift(_: Vec3) -> f32 {
    CarveParams::default().u_over_k as f32
}

fn weight(w: f64) -> impl Fn(Vec3) -> (f64, f64, f64) + Sync {
    move |_| (1.0e-8, 0.0, w)
}

/// The volume the solve lowered the surface by, in metres summed over the cells (the cells whose height fell).
fn lowered(s: &RegionSolve) -> f64 {
    s.zb.iter().zip(&s.zs).map(|(b, z)| (b - z).max(0.0)).sum()
}

// spec: GEN-211, TEST-201
#[test]
fn an_arid_region_erodes_materially_less_than_a_humid_one() {
    let rock = K5Rock { k: &varying_k, uplift: &uplift };
    let (arid, humid) = (weight(0.07), weight(2.0));
    let a = solve_region_with(&spec(2), &base, Some(&rock), Some(&arid)).expect("the arid solve");
    let h = solve_region_with(&spec(2), &base, Some(&rock), Some(&humid)).expect("the humid solve");
    let (la, lh) = (lowered(&a), lowered(&h));
    eprintln!("lowered volume: arid {la:.1} m, humid {lh:.1} m");
    assert!(lh > 0.0, "the humid solve lowers nothing: the fixture does not erode");
    assert!(la < 0.7 * lh, "arid {la:.0} m, humid {lh:.0} m of lowering summed over the cells: the arid region does not erode materially less (the discharge enters the stream power as Q^m)");
}

// spec: GEN-211, TEST-201
#[test]
fn the_exponent_zero_is_the_uniform_erodibility_bit_for_bit() {
    // the function: 1 for any K at q = 0, K itself at q = 1, K^q between, 0 for no K
    for k in [0.0, 1e-9, 0.19, 1.0, 2.04, 1e6] {
        assert_eq!(k5_erodibility(k, 0.0).to_bits(), 1.0f64.to_bits(), "q 0, K {k}");
        assert_eq!(k5_erodibility(k, 1.0).to_bits(), k.to_bits(), "q 1, K {k}");
    }
    assert_eq!(k5_erodibility(0.0, K5_K_EXPONENT), 0.0);
    assert!(k5_erodibility(f64::NAN, K5_K_EXPONENT).is_nan(), "a NaN K must not read as a cell that does not erode");
    assert!((k5_erodibility(0.19, 0.1) - 0.8468).abs() < 1e-3 && (k5_erodibility(2.04, 0.1) - 1.0738).abs() < 1e-3);
    // the solve: the varying rock at q = 0 and a rock of K 1 at any q are the same surface
    let ones_k = |_: Vec3, _: f64| 1.0;
    let (varying, ones): (KFn, KFn) = (&varying_k, &ones_k);
    let c = weight(0.5);
    let q0 = solve_region_exponent(&spec(2), &base, Some(&K5Rock { k: varying, uplift: &uplift }), Some(&c), 0.0).expect("q 0");
    let k1 = solve_region_exponent(&spec(2), &base, Some(&K5Rock { k: ones, uplift: &uplift }), Some(&c), 1.0).expect("K 1");
    let (bits0, bits1): (Vec<u64>, Vec<u64>) = (q0.zs.iter().map(|z| z.to_bits()).collect(), k1.zs.iter().map(|z| z.to_bits()).collect());
    assert_eq!(bits0, bits1, "the exponent 0 differs from the uniform K of 1");
    // and the exponent of the preset changes the surface (the rock is read)
    let preset = solve_region_with(&spec(2), &base, Some(&K5Rock { k: varying, uplift: &uplift }), Some(&c)).expect("the preset");
    assert_ne!(preset.zs.iter().map(|z| z.to_bits()).collect::<Vec<_>>(), bits0, "the preset exponent {K5_K_EXPONENT} changed nothing");
}

// spec: GEN-211, TEST-201, CON-28
#[test]
fn the_thread_count_enters_no_bit_of_the_solve_with_the_drivers() {
    let rock = K5Rock { k: &varying_k, uplift: &uplift };
    let c = weight(0.3);
    let one = solve_region_with(&spec(1), &base, Some(&rock), Some(&c)).expect("1 thread");
    let eight = solve_region_with(&spec(8), &base, Some(&rock), Some(&c)).expect("8 threads");
    assert!(
        one.zs.iter().zip(&eight.zs).all(|(a, b)| a.to_bits() == b.to_bits()),
        "the solve with the drivers differs between 1 and 8 threads"
    );
    // a window of more than one chunk of the fill (16,384 cells): the join of the chunks reads the same at any thread count
    let wide = |threads: usize| RegionSpec { regional: 256, region: (64, 190, 64, 190), ..spec(threads) };
    let side = 190 - 64 + 1 + 2 * wide(1).margin;
    assert!(side * side > 16_384, "the window must span several chunks of the fill");
    let (one, eight) = (
        solve_region_with(&wide(1), &base, Some(&rock), Some(&c)).expect("1 thread, wide"),
        solve_region_with(&wide(8), &base, Some(&rock), Some(&c)).expect("8 threads, wide"),
    );
    assert!(
        one.zs.iter().zip(&eight.zs).all(|(a, b)| a.to_bits() == b.to_bits()),
        "the wide solve with the drivers differs between 1 and 8 threads"
    );
}

// spec: GEN-211, TEST-201, WDEF-019
#[test]
fn a_spec_with_the_drivers_is_another_identity_and_a_call_that_disagrees_is_refused() {
    let with = spec(1);
    let without = RegionSpec { k5_drivers: false, ..with };
    assert_ne!(with.effective_inputs_id(), without.effective_inputs_id(), "the identity does not say whether the solve read the drivers");
    let rock = K5Rock { k: &varying_k, uplift: &uplift };
    let c = weight(1.0);
    let e = solve_region_with(&with, &base, None, None).map(|_| ()).expect_err("a spec with the drivers and no rock is refused");
    assert!(e.contains("K5 drivers"), "{e}");
    let e = solve_region_with(&without, &base, Some(&rock), Some(&c))
        .map(|_| ())
        .expect_err("a spec without the drivers and a rock is refused");
    assert!(e.contains("K5 drivers"), "{e}");
    // a spec without the drivers solves as it did before (the uniform solve)
    solve_region_with(&without, &base, None, None).expect("the uniform solve");
}
