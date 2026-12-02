//! TEST-182: the gate's lattice reads (X8 by sign) on real terrain and on main's B + L, and the one-cell trench's floor sharpness.
use planet_cache::metric_calibration::{
    calibrate, floor_sharpness_at, lattice_excess, lattice_excess_concave, lattice_excess_convex, registered, unregistered, Background,
    FloorSharpness, GeometricMetric, LatticeShare, Verdict, X8Concave, X8Convex, N, X8,
};

/// Main's B + L at the S0 fixture's place (R1h, global L (65936, 8056) on face 1): `bl_dump r1h 1 14 8056,8675,760,1379 --margin 391`.
const BL: &[u8] = include_bytes!("support/bl-main-r1h-256.f32");
/// Copernicus GLO-30 N40 W078 at 100 m (spikes/b-plus-l-reads/results/code/glo30_fixture.py): real terrain, no 814 m lattice.
const GLO30: &[u8] = include_bytes!("support/glo30-n40w078-256.f32");

fn bl() -> Background {
    Background::from_f32_le("bl", BL).expect("the B + L fixture")
}

fn glo30() -> Background {
    Background::from_f32_le("glo30", GLO30).expect("the GLO-30 fixture")
}

/// The table of one metric on one fixture, beside the harness's own (`target/review/metric-calibration/`).
fn write_table(background: &str, metric: &str, table: &str) {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/review/metric-calibration");
    std::fs::create_dir_all(&dir).expect("the folder");
    std::fs::write(dir.join(format!("{metric}-on-{background}.txt")), table).expect("the table");
}

fn tent(i: usize) -> f64 {
    let u = (i % 8) as f64 / 8.0;
    1.0 - (2.0 * u - 1.0).abs()
}

/// The three lattice reads of `z` over the box (the grid less 16 cells at each edge).
fn reads(z: &[f64]) -> (f64, f64, f64) {
    let mask: Vec<bool> = (0..N * N).map(|k| k % N >= 16 && k % N < N - 16 && k / N >= 16 && k / N < N - 16).collect();
    (lattice_excess(z, &mask, 8), lattice_excess_convex(z, &mask, 8), lattice_excess_concave(z, &mask, 8))
}

// spec: TEST-182
#[test]
fn x8_by_sign_cannot_be_calibrated_on_real_terrain_where_the_4_m_facet_is_inside_every_band() {
    let ms: [&dyn GeometricMetric; 3] = [&X8, &X8Convex, &X8Concave];
    let cals = calibrate(&ms, &[glo30()]);
    for c in &cals {
        write_table("glo30", &c.name, &c.table());
        // the smooth valleys read inside (real terrain is lattice-free) and the facet of TEST-177 (4 m) is read as well: it misses its defect
        assert!(matches!(c.verdict, Verdict::MissesItsDefect(_)), "{}: {:?}", c.name, c.verdict);
        let smooth_max = c.readings.iter().filter(|r| !r.defect).map(|r| r.value).fold(0.0, f64::max);
        let band = c.band.expect("a band").1;
        assert!(smooth_max < band, "{}: the smooth cases read up to {smooth_max} inside {band}", c.name);
    }
    // the facet's amplitude on the same terrain: X8 sees it from 16 m (0.121 against 0.10), the convex part from 16 m (0.509; 0.242 at 8 m against 0.30), the concave part from 16 m (0.428; 0.177 at 8 m against 0.19)
    let g = glo30();
    let at = |a: f64| {
        let z: Vec<f64> = g.z.iter().enumerate().map(|(c, v)| v + a * tent(c % N) * tent(c / N)).collect();
        reads(&z)
    };
    let (r8, r16) = (at(8.0), at(16.0));
    assert!(r8.0 < 0.10 && r8.1 < 0.30 && r8.2 < 0.19, "8 m: {r8:?}");
    assert!(r16.0 > 0.10 && r16.1 > 0.30 && r16.2 > 0.19, "16 m: {r16:?}");
    let r0 = at(0.0);
    assert!(r0.0 < 0.05 && r0.1 < 0.10 && r0.2 < 0.12, "no facet: {r0:?}");
}

// spec: TEST-182
#[test]
fn main_b_plus_l_at_the_river_carries_the_lattice_so_every_smooth_case_on_it_reads_outside_the_bands() {
    let ms: [&dyn GeometricMetric; 3] = [&X8, &X8Convex, &X8Concave];
    for c in calibrate(&ms, &[bl()]) {
        write_table("bl", &c.name, &c.table());
        assert!(matches!(c.verdict, Verdict::NotAngleInvariant(_)), "{}: {:?}", c.name, c.verdict);
        let smooth_min = c.readings.iter().filter(|r| !r.defect).map(|r| r.value).fold(f64::INFINITY, f64::min);
        let band = c.band.expect("a band").1;
        assert!(smooth_min > band, "{}: the smooth cases read from {smooth_min}, above {band}", c.name);
    }
    // the crop's own reading, without any valley: X8 0.23, convex 0.54, concave 0.52 (the whole R1h box of B + L reads 0.034: K7's texture dilutes it)
    let (x, cx, cv) = reads(&bl().z);
    assert!((0.20..0.27).contains(&x) && (0.45..0.60).contains(&cx) && (0.45..0.60).contains(&cv), "{x} {cx} {cv}");
}

// spec: TEST-182
#[test]
fn the_floor_sharpness_reads_a_one_cell_trench_on_flat_and_fbm_but_not_on_rough_terrain_so_it_stays_unregistered() {
    let flat_fbm = calibrate(&[&FloorSharpness], &[Background::flat(), Background::fbm()]).remove(0);
    assert_eq!(flat_fbm.band, Some((-1000.0, 0.0)));
    assert_eq!(flat_fbm.verdict, Verdict::Pass, "{}", flat_fbm.table());
    let smooth_max = flat_fbm.readings.iter().filter(|r| !r.defect).map(|r| r.value).fold(f64::NEG_INFINITY, f64::max);
    let trench_min = flat_fbm.readings.iter().filter(|r| r.defect).map(|r| r.value).fold(f64::INFINITY, f64::min);
    assert!(smooth_max < -1.5 && trench_min > 1.0, "smooth up to {smooth_max}, the 6 m trench from {trench_min}");
    // on S0 the trench reads inside the smooth band; on B + L it reads above the smooth valleys but they read outside the band at some angles; on real terrain a smooth valley reads above it: no one band passes
    for bg in [glo30(), bl(), Background::from_f32_le("s0", include_bytes!("support/s0-r1h-river-256.f32")).unwrap()] {
        let c = calibrate(&[&FloorSharpness], std::slice::from_ref(&bg)).remove(0);
        write_table(&bg.name, &c.name, &c.table());
        assert_ne!(c.verdict, Verdict::Pass, "{}: {}", bg.name, c.table());
    }
    assert!(unregistered().iter().any(|m| m.name() == "floor-sharpness"));
    assert!(registered().iter().all(|m| m.name() != "floor-sharpness"));
}

// spec: TEST-182
#[test]
fn the_floor_sharpness_is_zero_across_a_v_negative_across_a_round_floor_and_the_notch_across_a_trench() {
    let (w, h) = (40usize, 40usize);
    let mask = vec![true; w * h];
    let build = |f: &dyn Fn(f64) -> f64, notch: f64| -> Vec<f64> {
        (0..w * h).map(|c| 500.0 + f(((c / w) as f64 - 20.0).abs()) - if c / w == 20 { notch } else { 0.0 }).collect()
    };
    // a V with walls of 12 m a cell: g1 = 12, g2 = 24, S = 0 exactly
    assert_eq!(floor_sharpness_at(&build(&|d| 12.0 * d, 0.0), w, h, &mask), 0.0);
    // the same V with a notch of 6 m on the floor row: S = 6
    assert_eq!(floor_sharpness_at(&build(&|d| 12.0 * d, 6.0), w, h, &mask), 6.0);
    // a rounded floor: reach sqrt(d^2 + 1) - 1: S = 2 (12 (sqrt 2 - 1)) - 12 (sqrt 5 - 1) = about -5
    let round = floor_sharpness_at(&build(&|d| 12.0 * (libm::sqrt(d * d + 1.0) - 1.0), 0.0), w, h, &mask);
    assert!((round + 5.0).abs() < 0.2, "{round}");
    // nothing measured: a flat surface has no floor cell, an empty mask none, a NaN height
    assert!(floor_sharpness_at(&vec![100.0; w * h], w, h, &mask).is_nan());
    assert!(floor_sharpness_at(&build(&|d| 12.0 * d, 0.0), w, h, &vec![false; w * h]).is_nan());
    let mut nan = build(&|d| 12.0 * d, 0.0);
    nan[5 * w + 5] = f64::NAN;
    assert!(floor_sharpness_at(&nan, w, h, &mask).is_nan());
}

// spec: TEST-182
#[test]
fn a_kink_off_the_cell_centre_reads_the_walls_rise_times_the_offset_below_zero() {
    let (w, h) = (40usize, 40usize);
    let mask = vec![true; w * h];
    // a V of 12 m a cell whose kink lies half a cell below row 20: S = -12 x 0.5 = -6 on both rows beside the kink
    let z: Vec<f64> = (0..w * h).map(|c| 500.0 + 12.0 * ((c / w) as f64 - 20.5).abs()).collect();
    assert_eq!(floor_sharpness_at(&z, w, h, &mask), -6.0);
}

// spec: TEST-182
#[test]
fn the_fine_bands_lattice_share_reads_a_comb_on_flat_and_fbm_but_no_band_holds_on_real_terrain_so_it_is_reported() {
    let s0 = Background::from_f32_le("s0", include_bytes!("support/s0-r1h-river-256.f32")).expect("the S0 fixture");
    let c = calibrate(&[&LatticeShare], &[Background::flat(), Background::fbm(), s0, glo30()]).remove(0);
    assert_eq!(c.band, Some((0.0, 0.30)));
    assert!(matches!(c.verdict, Verdict::NotAngleInvariant(_)), "{:?}", c.verdict);
    write_table("flat-fbm-s0-glo30", &c.name, &c.table());
    let read = |bg: &str, defect: bool| -> (f64, f64) {
        let v: Vec<f64> = c.readings.iter().filter(|r| r.background == bg && r.defect == defect).map(|r| r.value).collect();
        (v.iter().copied().fold(f64::INFINITY, f64::min), v.iter().copied().fold(f64::NEG_INFINITY, f64::max))
    };
    // no band energy reads 0 (the flat's smooth cases); a comb of 6 m reads 1 where the background is quiet
    assert_eq!(read("none", false), (0.0, 0.0));
    assert!(read("none", true).0 > 0.99 && read("fbm", true).0 > 0.99, "a comb on flat and fBm");
    assert!(read("s0", true).0 > 0.9, "a comb on S0");
    // the smooth cases of fBm, S0 and real terrain read from 0.32 to 0.67: the backgrounds' own ribs are not isotropic at 64 cells
    assert!(
        read("fbm", false).0 > 0.40 && read("s0", false).0 > 0.38 && read("glo30", false).0 > 0.32,
        "smooth readings above the target 0.30"
    );
    // and a comb of the size of real terrain's fine band hides in it: 0.37 to 0.47 on the GLO-30 crop
    let (lo, hi) = read("glo30", true);
    assert!(lo > 0.36 && hi < 0.48, "the comb on real terrain reads {lo} to {hi}");
    assert!(unregistered().iter().any(|m| m.name() == "fine-band-lattice-share"));
    assert!(registered().iter().all(|m| m.name() != "fine-band-lattice-share"));
}
