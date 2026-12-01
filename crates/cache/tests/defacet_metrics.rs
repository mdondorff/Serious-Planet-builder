//! TEST-177: X8 and the lattice pull, calibrated through TEST-155's harness (S-Erosion-2 E3, BUILD-069).
use planet_cache::crc32c::crc32c;
use planet_cache::metric_calibration::{
    calibrate, for_each_case_on, judge, lattice_excess, lattice_excess_at, lattice_excess_convex, registered, unregistered, Background,
    Calibration, Case, Floor, GeometricMetric, LatticePull, Profile, Reading, Verdict, X8Concave, X8Convex, ANGLES_DEG, FACET_M, FLOORS_X8,
    N, SAW_PERIOD, X8,
};

/// R1h's S0 crop (TEST-155's Detail).
const S0: &[u8] = include_bytes!("support/s0-r1h-river-256.f32");
/// Pinned CRC32C of X8 convex's readings on the fBm background.
const X8C_FBM_CRC32C: u32 = 0x2550_a111;
/// Pinned CRC32C of X8 concave's readings on the fBm background.
const X8CC_FBM_CRC32C: u32 = 0x71ca_76ac;
/// Pinned CRC32C of X8's readings on the fBm background (little-endian f64 bits).
const X8_FBM_CRC32C: u32 = 0x3a6c_a3e8;

fn s0() -> Background {
    Background::from_f32_le("s0", S0).expect("the S0 fixture")
}

fn read(metric: &dyn GeometricMetric, bgs: &[Background]) -> Calibration {
    calibrate(&[metric], bgs).remove(0)
}

fn value(c: &Calibration, background: &str, floor: Floor, angle: f64) -> f64 {
    c.readings
        .iter()
        .find(|r| r.background == background && r.floor == floor && r.profile == Profile::V && r.angle_deg == angle)
        .expect("a reading")
        .value
}

// spec: TEST-177
#[test]
fn x8_passes_its_calibration_and_reads_the_lattice_free_surfaces_far_below_its_bar() {
    let cal = read(&X8, &[Background::flat(), Background::fbm(), s0()]);
    assert_eq!(cal.verdict, Verdict::Pass, "{}", cal.table());
    assert_eq!(cal.band, Some((-1.0, 0.10)));
    assert!(registered().iter().any(|m| m.name() == "x8"), "BUILD-069: X8 is registered");
    let (mut smooth_max, mut facet_min) = (0.0f64, f64::INFINITY);
    for r in cal.readings.iter().filter(|r| r.background != "s0") {
        if r.floor == Floor::Smooth {
            smooth_max = smooth_max.max(r.value);
        } else {
            facet_min = facet_min.min(r.value);
        }
    }
    // the owner's bar (E4's gate, 0.10) lies above the lattice-free noise of a 256 x 256 grid and far below the facet
    assert!(smooth_max < 0.05, "the lattice-free surfaces read up to {smooth_max}, half the bar at most");
    assert!(facet_min > 0.8, "the facet reads at least {facet_min}");
    // S0 carries the 814 m pyramids (SPIKE-143: X8 0.74 to 1.07 on the windows): every case on it is a defect and reads out
    for r in cal.readings.iter().filter(|r| r.background == "s0") {
        assert!(r.defect && r.value > 0.8, "s0 {} {} at {}: {}", r.profile.name(), r.floor.name(), r.angle_deg, r.value);
    }
}

// spec: TEST-177
#[test]
fn x8_reads_the_surface_outside_the_valley_so_that_the_valleys_angle_does_not_matter() {
    let cal = read(&X8, &[Background::fbm()]);
    // the smooth valley adds nothing outside its zone: the profile is inside the zone, the reading is the background's
    let of =
        |p: Profile| -> Vec<f64> { cal.readings.iter().filter(|r| r.floor == Floor::Smooth && r.profile == p).map(|r| r.value).collect() };
    let (v, round) = (of(Profile::V), of(Profile::Round));
    assert_eq!(v, round, "the profile is inside the zone");
    // (the zone's mask moves with the angle, so the readings differ a little: not by a lattice)
    assert!(v.iter().all(|x| (0.0..0.06).contains(x)), "{v:?}");
    // the same run, bit for bit, twice, and pinned across platforms (CON-14)
    let again = read(&X8, &[Background::fbm()]);
    let bits = |c: &Calibration| c.readings.iter().flat_map(|r| r.value.to_bits().to_le_bytes()).collect::<Vec<u8>>();
    assert_eq!(bits(&cal), bits(&again));
    assert_eq!(crc32c(&bits(&cal)), X8_FBM_CRC32C, "X8's readings on fBm");
}

// spec: TEST-177
#[test]
fn the_facet_floor_adds_a_pyramid_on_the_814_m_lattice_and_is_a_defect_at_every_angle() {
    type Surfaces = Vec<(f64, Profile, Vec<f64>)>;
    let (mut smooth, mut facets): (Surfaces, Surfaces) = (Vec::new(), Vec::new());
    for_each_case_on(&FLOORS_X8, &[Background::flat()], |c| {
        let list = if c.floor == Floor::Smooth { &mut smooth } else { &mut facets };
        list.push((c.angle_deg, c.profile, c.surface.clone()));
        assert_eq!(c.is_defect(), c.floor == Floor::Facet814, "{} at {}", c.floor.name(), c.angle_deg);
    });
    assert_eq!(facets.len(), ANGLES_DEG.len() * 2);
    for ((a, p, s), (fa, fp, f)) in smooth.iter().zip(&facets) {
        assert_eq!((a, p), (fa, fp));
        for k in 0..N * N {
            let (x, y) = (k % N, k / N);
            let d = f[k] - s[k];
            assert!((0.0..=FACET_M + 1e-9).contains(&d), "cell ({x}, {y}): {d}");
            if x % SAW_PERIOD == SAW_PERIOD / 2 && y % SAW_PERIOD == SAW_PERIOD / 2 {
                assert!((d - FACET_M).abs() < 1e-9, "the apex at ({x}, {y}): {d}");
            }
            if x % SAW_PERIOD == 0 || y % SAW_PERIOD == 0 {
                assert!(d.abs() < 1e-9, "the lattice lines are at the base: ({x}, {y}): {d}");
            }
        }
    }
}

// spec: TEST-177
#[test]
fn the_lattice_excess_reads_a_flat_surface_zero_a_lattice_free_one_near_zero_and_a_pyramid_high() {
    let mask = vec![true; N * N];
    assert_eq!(lattice_excess(&vec![5.0; N * N], &mask, 8), 0.0, "no energy, no lattice");
    let fbm = Background::fbm();
    let free = lattice_excess(&fbm.z, &mask, 8);
    assert!((0.0..0.05).contains(&free), "fBm: {free}");
    let tent = |i: usize| 1.0 - (2.0 * (i % 8) as f64 / 8.0 - 1.0).abs();
    let pyramid: Vec<f64> = (0..N * N).map(|k| 4.0 * tent(k % N) * tent(k / N)).collect();
    let a = lattice_excess(&pyramid, &mask, 8);
    assert!(a > 0.9, "a pyramid: {a}");
    // the lattice's phase does not enter: the same pyramid with its creases moved by 3 and 5 cells reads the same (to the grid edge's partial period)
    let moved: Vec<f64> = (0..N * N).map(|k| 4.0 * tent(k % N + 3) * tent(k / N + 5)).collect();
    let b = lattice_excess(&moved, &mask, 8);
    assert!(b > 0.9 && (b - a).abs() < 0.05, "moved {b} against {a}");
    // a measurement that counted nothing, or met a NaN, is not a pass (numerics review)
    assert!(lattice_excess(&pyramid, &vec![false; N * N], 8).is_nan(), "an empty mask");
    assert!(lattice_excess_at(&[1.0, 2.0], 2, 1, &[true; 2], 8).is_nan(), "a grid too small for a second difference");
    let mut with_nan = pyramid.clone();
    with_nan[100 * N + 100] = f64::NAN;
    assert!(lattice_excess(&with_nan, &mask, 8).is_nan(), "a NaN height");
    // a grid of another shape reads too
    assert_eq!(a, lattice_excess_at(&pyramid, N, N, &mask, 8));
    let (w, h) = (40usize, 24usize);
    let small: Vec<f64> = (0..w * h).map(|k| 4.0 * tent(k % w) * tent(k / w)).collect();
    assert!(lattice_excess_at(&small, w, h, &vec![true; w * h], 8) > 0.8);
    // cells outside the mask are not read
    let half: Vec<bool> = (0..N * N).map(|k| (k % N) < N / 2).collect();
    assert!(lattice_excess(&pyramid, &half, 8) > 0.9);
}

// spec: TEST-177
#[test]
fn the_lattice_pull_separates_staircase_floors_on_flat_and_fbm_but_not_on_s0_so_it_stays_unregistered() {
    let flat_fbm = [Background::flat(), Background::fbm()];
    let cal = read(&LatticePull, &flat_fbm);
    assert_eq!(cal.band, Some((-0.15, 0.15)));
    assert_eq!(cal.verdict, Verdict::Pass, "{}", cal.table());
    // the margins: smooth at most 0.03 in size (the round profile at 22.5 degrees), staircases at least 0.27
    for r in &cal.readings {
        if r.defect {
            assert!(r.value > 0.27, "{} {} at {}: {}", r.background, r.floor.name(), r.angle_deg, r.value);
        } else if r.floor == Floor::Smooth {
            assert!(r.value.abs() < 0.03, "{} at {}: {}", r.background, r.angle_deg, r.value);
        }
    }
    // S0's own relief: its smooth valleys read -0.13 to 0.13 and a round staircase reads inside the band at 67.5 degrees: no band passes, so TEST-155 refuses the registration
    let on_s0 = read(&LatticePull, &[s0()]);
    assert!(matches!(on_s0.verdict, Verdict::MissesItsDefect(_)), "{}", on_s0.table());
    // pinned: S0's smooth readings stay within 0.14 in size, and the round staircases at 22.5 (stair8) and 67.5 degrees read inside the band
    let (lo, hi) = (-0.15, 0.15);
    let on_s0_round = |floor: Floor, angle: f64| {
        on_s0.readings.iter().find(|r| r.profile == Profile::Round && r.floor == floor && r.angle_deg == angle).expect("a reading").value
    };
    assert!(on_s0.readings.iter().filter(|r| r.floor == Floor::Smooth).all(|r| r.value.abs() < 0.14), "{}", on_s0.table());
    for (floor, angle) in [(Floor::Stair8, 22.5), (Floor::Stair4, 67.5), (Floor::Stair8, 67.5)] {
        let v = on_s0_round(floor, angle);
        assert!(lo <= v && v <= hi, "s0 round {} at {angle}: {v}", floor.name());
    }
    assert!(unregistered().iter().any(|m| m.name() == "lattice-pull"));
    assert!(registered().iter().all(|m| m.name() != "lattice-pull"));
}

// spec: TEST-177
#[test]
fn the_absolute_chord_share_cannot_be_angle_invariant_and_is_reported_only() {
    let share = unregistered().into_iter().find(|m| m.name() == "chord-lattice-share").expect("the entry");
    assert_eq!(share.band(), None);
    let cal = read(share.as_ref(), &[Background::flat()]);
    assert_eq!(cal.verdict, Verdict::ReportOnly);
    // a smooth valley along a lattice direction reads 1 and one between two reads 0: SPIKE-108's share is a property of a population of valleys, not of one
    assert!(value(&cal, "none", Floor::Smooth, 0.0) > 0.99);
    assert!(value(&cal, "none", Floor::Smooth, 45.0) > 0.99);
    assert!(value(&cal, "none", Floor::Smooth, 22.5) < 0.01);
    assert!(value(&cal, "none", Floor::Smooth, 67.5) < 0.01);
}

// spec: TEST-177
#[test]
fn a_round_window_has_no_axis_and_the_lattice_pull_reads_it_zero() {
    // numerics review: atan2(0, 0) = 0 would read a bowl as lattice-aligned
    let bowl: Vec<f64> = (0..N * N)
        .map(|k| {
            let (dx, dy) = ((k % N) as f64 - 128.0, (k / N) as f64 - 128.0);
            dx * dx + dy * dy
        })
        .collect();
    let case = Case {
        angle_deg: 0.0,
        profile: Profile::V,
        floor: Floor::Smooth,
        background: "bowl".into(),
        reference: vec![0.0; N * N],
        surface: bowl,
        zone: vec![true; N * N],
        inside: vec![true; N * N],
        channel: vec![128 * N + 128],
    };
    assert_eq!(LatticePull.measure(&planet_cache::metric_calibration::grid(), &case), 0.0);
}

// spec: TEST-177
#[test]
fn a_smooth_case_on_a_defect_background_is_judged_on_detection_only() {
    let r = |value: f64, defect: bool| Reading {
        background: "s0".into(),
        profile: Profile::V,
        floor: Floor::Smooth,
        angle_deg: 22.5,
        value,
        defect,
    };
    // a smooth reading flagged as a defect (a defect background) inside the band is a miss, outside it a detection
    assert!(matches!(judge(Some((0.0, 1.0)), &[r(0.5, true)]), Verdict::MissesItsDefect(_)));
    assert_eq!(judge(Some((0.0, 1.0)), &[r(5.0, true)]), Verdict::Pass);
    // and the same reading unflagged is judged for angle-invariance
    assert!(matches!(judge(Some((0.0, 1.0)), &[r(5.0, false)]), Verdict::NotAngleInvariant(_)));
}

// spec: TEST-179
#[test]
fn x8_convex_passes_its_calibration_with_a_band_of_twice_the_lattice_free_noise() {
    let cal = read(&X8Convex, &[Background::flat(), Background::fbm(), s0()]);
    assert_eq!(cal.verdict, Verdict::Pass, "{}", cal.table());
    assert_eq!(cal.band, Some((-1.0, 0.30)));
    assert!(registered().iter().any(|m| m.name() == "x8-convex"), "BUILD-069: X8 convex is registered");
    let (mut smooth_max, mut facet_min, mut s0_min) = (0.0f64, f64::INFINITY, f64::INFINITY);
    for r in &cal.readings {
        match (r.background.as_str(), r.floor) {
            ("s0", _) => s0_min = s0_min.min(r.value),
            (_, Floor::Smooth) => smooth_max = smooth_max.max(r.value),
            _ => facet_min = facet_min.min(r.value),
        }
    }
    // the band's rule: about twice the largest lattice-free reading of the 256 x 256 grid (0.155 on fBm: half the second differences are convex, so it is noisier than X8)
    assert!((0.15..0.16).contains(&smooth_max), "the lattice-free surfaces read up to {smooth_max}");
    assert!(0.30 / smooth_max > 1.9 && 0.30 / smooth_max < 2.1, "the band is about twice the noise");
    assert!(facet_min > 2.7, "the facet's creases are all at one phase: {facet_min}");
    assert!(s0_min > 1.0, "S0 carries the pyramids and reads out: {s0_min}");
    // pinned across platforms (CON-14)
    let fbm = read(&X8Convex, &[Background::fbm()]);
    let bits: Vec<u8> = fbm.readings.iter().flat_map(|r| r.value.to_bits().to_le_bytes()).collect();
    assert_eq!(crc32c(&bits), X8C_FBM_CRC32C, "X8 convex's readings on fBm");
    // the table is written beside the others
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/review/metric-calibration");
    cal.write(&dir).expect("the table");
}

// spec: TEST-179
#[test]
fn the_convex_excess_leaves_out_valley_floors_and_their_banks_and_keeps_ridges() {
    let n = planet_cache::metric_calibration::N;
    let mask = vec![true; n * n];
    // a trench one cell wide along a column: its floor is concave and its two banks have a negative second difference too, which is the trench, not a ridge
    let trench: Vec<f64> = (0..n * n).map(|k| if k % n == 100 { 90.0 } else { 100.0 }).collect();
    assert_eq!(lattice_excess_convex(&trench, &mask, 8), 0.0, "no convex energy outside the banks");
    assert!(lattice_excess(&trench, &mask, 8) > 0.0, "the full measure counts the trench");
    // the same trench with one ridge line 5 m high at column 57 (phase 1): only the ridge counts, all at one phase
    let both: Vec<f64> = (0..n * n)
        .map(|k| {
            if k % n == 100 {
                90.0
            } else if k % n == 57 {
                105.0
            } else {
                100.0
            }
        })
        .collect();
    let v = lattice_excess_convex(&both, &mask, 8);
    assert!((v - 3.0).abs() < 1e-9, "one ridge phase reads 3: {v}");
    // a one-cell valley floor next to the grid's edge cannot be tested and is not excluded; NaN and no cell are NaN as in X8
    assert!(lattice_excess_convex(&both, &vec![false; n * n], 8).is_nan(), "an empty mask");
    let mut nan = both.clone();
    nan[50 * n + 50] = f64::NAN;
    assert!(lattice_excess_convex(&nan, &mask, 8).is_nan(), "a NaN height");
    // a -inf height poisons the reading like a NaN (the second difference at the cell is +inf, at its neighbours -inf)
    let mut inf = both.clone();
    inf[50 * n + 50] = f64::NEG_INFINITY;
    assert!(lattice_excess_convex(&inf, &mask, 8).is_nan(), "a -inf height");
    // a cell outside the mask does not decide a bank: with column 99 masked out the bank at 101 cannot be tested against the floor (it needs the cell two over), so its
    // convex second difference counts, at its one phase
    let mut outside = mask.clone();
    for y in 0..n {
        outside[y * n + 99] = false;
    }
    let v = lattice_excess_convex(&trench, &outside, 8);
    assert!((v - 3.0).abs() < 1e-9, "the untested bank counts: {v}");
    // a pure valley (concave everywhere) has no convex energy at all
    let bowl: Vec<f64> = (0..n * n)
        .map(|k| {
            let (dx, dy) = ((k % n) as f64 - 128.0, (k / n) as f64 - 128.0);
            dx * dx + dy * dy
        })
        .collect();
    assert_eq!(lattice_excess_convex(&bowl, &mask, 8), 0.0);
}

// spec: TEST-181
#[test]
fn x8_concave_passes_its_calibration_with_a_band_of_twice_the_lattice_free_noise() {
    let cal = read(&X8Concave, &[Background::flat(), Background::fbm(), s0()]);
    assert_eq!(cal.verdict, Verdict::Pass, "{}", cal.table());
    assert_eq!(cal.band, Some((-1.0, 0.19)));
    assert!(registered().iter().any(|m| m.name() == "x8-concave"), "BUILD-069: X8 concave is registered");
    let (mut smooth_max, mut facet_min, mut field_min, mut s0_min) = (0.0f64, f64::INFINITY, f64::INFINITY, f64::INFINITY);
    for r in &cal.readings {
        match (r.background.as_str(), r.floor, r.defect) {
            ("s0", _, _) => s0_min = s0_min.min(r.value),
            (_, Floor::Facet814, _) => facet_min = facet_min.min(r.value),
            (_, Floor::LatticeValleys, true) => field_min = field_min.min(r.value),
            (_, _, false) => smooth_max = smooth_max.max(r.value),
            _ => {}
        }
    }
    // the band's rule: about twice the largest lattice-free reading of the 256 x 256 grid (0.095 on fBm)
    assert!((0.09..0.10).contains(&smooth_max), "the lattice-free surfaces read up to {smooth_max}");
    assert!(0.19 / smooth_max > 1.9 && 0.19 / smooth_max < 2.1, "the band is about twice the noise");
    assert!(facet_min > 2.7, "the facet's creases are all at one phase: {facet_min}");
    assert!(field_min > 1.3, "a valley field registered to the lattice puts its floors on one phase: {field_min}");
    assert!(s0_min > 0.19, "S0 carries the valley floors on its cells and reads out: {s0_min}");
    // pinned across platforms (CON-14)
    let fbm = read(&X8Concave, &[Background::fbm()]);
    let bits: Vec<u8> = fbm.readings.iter().flat_map(|r| r.value.to_bits().to_le_bytes()).collect();
    assert_eq!(crc32c(&bits), X8CC_FBM_CRC32C, "X8 concave's readings on fBm");
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/review/metric-calibration");
    cal.write(&dir).expect("the table");
}

// spec: TEST-181
#[test]
fn x8_reads_a_smooth_valley_field_registered_to_the_lattice_above_its_bar_and_the_same_field_at_other_angles_inside_it() {
    use planet_cache::metric_calibration::{for_each_case_on, lattice_excess_concave, SAW_PERIOD};
    let n = planet_cache::metric_calibration::N;
    let (mut reg, mut other) = (Vec::new(), Vec::new());
    for_each_case_on(&[Floor::LatticeValleys], &[Background::flat(), Background::fbm()], |c| {
        let mask: Vec<bool> = (0..n * n).map(|k| c.inside[k] && !c.zone[k]).collect();
        assert!(c.zone.iter().all(|&z| !z), "the field is the surface under read: no zone is left out");
        let row = (
            lattice_excess(&c.surface, &mask, SAW_PERIOD),
            lattice_excess_convex(&c.surface, &mask, SAW_PERIOD),
            lattice_excess_concave(&c.surface, &mask, SAW_PERIOD),
        );
        if c.is_defect() {
            assert_eq!(c.angle_deg, 0.0, "only the valleys along an axis put their floors on one phase");
            reg.push(row);
        } else {
            other.push(row);
        }
    });
    assert_eq!((reg.len(), other.len()), (4, 16), "two backgrounds, two profiles; one angle registered, four not");
    let min = |v: &[(f64, f64, f64)], f: fn(&(f64, f64, f64)) -> f64| v.iter().map(f).fold(f64::INFINITY, f64::min);
    let max = |v: &[(f64, f64, f64)], f: fn(&(f64, f64, f64)) -> f64| v.iter().map(f).fold(0.0, f64::max);
    // X8 reads the registered field above its bar of 0.10, as both signs do; the same valleys at the other angles read at the lattice-free level
    assert!(min(&reg, |r| r.0) > 0.9, "X8 on the registered field: {reg:?}");
    assert!(min(&reg, |r| r.1) > 0.3, "X8 convex on the registered field: {reg:?}");
    assert!(min(&reg, |r| r.2) > 1.3, "X8 concave on the registered field: {reg:?}");
    assert!(
        max(&other, |r| r.0) < 0.02 && max(&other, |r| r.1) < 0.02 && max(&other, |r| r.2) < 0.02,
        "the field off the lattice: {other:?}"
    );
}

// spec: TEST-181
#[test]
fn the_concave_excess_counts_valley_floors_and_nothing_else_and_nothing_measured_reads_nan() {
    use planet_cache::metric_calibration::lattice_excess_concave;
    let n = planet_cache::metric_calibration::N;
    let mask = vec![true; n * n];
    // a flat surface has no energy; a one-cell ridge has concave flanks at two phases 2 apart, which no adjacent pair holds together: the pair holds half
    let flat = vec![100.0; n * n];
    assert_eq!(lattice_excess_concave(&flat, &mask, 8), 0.0);
    let ridge: Vec<f64> = (0..n * n).map(|k| if k % n == 57 { 105.0 } else { 100.0 }).collect();
    let v = lattice_excess_concave(&ridge, &mask, 8);
    assert!((v - 1.0).abs() < 1e-9, "the two flanks hold a half each: {v}");
    // a one-cell trench: its floor is concave at one phase and its banks are not counted
    let trench: Vec<f64> = (0..n * n).map(|k| if k % n == 100 { 90.0 } else { 100.0 }).collect();
    assert!((lattice_excess_concave(&trench, &mask, 8) - 3.0).abs() < 1e-9, "one floor phase reads 3");
    // a bowl is concave everywhere and reads alike at every phase
    let bowl: Vec<f64> = (0..n * n)
        .map(|k| {
            let (dx, dy) = ((k % n) as f64 - 128.0, (k / n) as f64 - 128.0);
            dx * dx + dy * dy
        })
        .collect();
    assert!(lattice_excess_concave(&bowl, &mask, 8).abs() < 0.2, "a bowl has no lattice");
    // a pure dome (convex everywhere) has no concave energy
    let dome: Vec<f64> = bowl.iter().map(|v| -v).collect();
    assert_eq!(lattice_excess_concave(&dome, &mask, 8), 0.0);
    // nothing measured: an empty mask, a NaN height, a -inf height
    assert!(lattice_excess_concave(&trench, &vec![false; n * n], 8).is_nan(), "an empty mask");
    let mut nan = trench.clone();
    nan[50 * n + 50] = f64::NAN;
    assert!(lattice_excess_concave(&nan, &mask, 8).is_nan(), "a NaN height");
    let mut inf = trench.clone();
    inf[50 * n + 50] = f64::NEG_INFINITY;
    assert!(lattice_excess_concave(&inf, &mask, 8).is_nan(), "a -inf height");
}
