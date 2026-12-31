//! Tier A, GEN-103 (the default class source, ADR 0089 decisions 1 to 3 and 10): the weights sum, the same bytes on any thread count, continuity across a cube
//! edge, the memberships of GEN-095 and the blended `k` of GEN-097.

use planet_core::cube::{face_to_direction, TangentWarp};
use planet_core::{Face, Vec3};
use planet_generators::classes::*;

const SEED: u64 = 1;

fn lattice_bytes(l: &ClassLattice) -> Vec<u8> {
    let n = l.cells();
    let mut out = Vec::new();
    for f in 0..6u8 {
        for j in 0..=n {
            for i in 0..=n {
                out.extend_from_slice(&l.point(Face(f), i, j));
            }
        }
    }
    out
}

// spec: GEN-103
#[test]
fn every_lattice_point_sums_to_255_and_the_bytes_do_not_depend_on_the_thread_count() {
    let source = ClassSource::new(SEED);
    let one = ClassLattice::build_with(&source, 16, 1);
    let eight = ClassLattice::build_with(&source, 16, 8);
    let a = lattice_bytes(&one);
    assert_eq!(a, lattice_bytes(&eight), "the lattice differs between 1 and 8 threads");
    assert_eq!(a, lattice_bytes(&ClassLattice::build_with(&ClassSource::new(SEED), 16, 3)), "a second source of the same seed differs");
    for point in a.chunks(CLASS_COUNT) {
        assert_eq!(point.iter().map(|&v| u32::from(v)).sum::<u32>(), 255, "{point:?}");
    }
    assert_ne!(a, lattice_bytes(&ClassLattice::build_with(&ClassSource::new(2), 16, 1)), "two seeds give the same weights");
}

// spec: GEN-103
#[test]
fn the_quantised_weights_sum_to_255_and_ties_go_to_the_earlier_class() {
    let third = [1.0 / 3.0, 1.0 / 3.0, 1.0 / 3.0, 0.0, 0.0, 0.0, 0.0, 0.0];
    assert_eq!(quantize_weights(&third), [85, 85, 85, 0, 0, 0, 0, 0]);
    let half = [0.5, 0.5, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
    assert_eq!(quantize_weights(&half), [128, 127, 0, 0, 0, 0, 0, 0], "the odd unit goes to the earlier class");
    let mut one = [0.0; CLASS_COUNT];
    one[HIGH_MOUNTAINS] = 1.0;
    assert_eq!(quantize_weights(&one)[HIGH_MOUNTAINS], 255);
}

// spec: GEN-103
#[test]
fn the_source_is_continuous_across_cube_edges_and_corners_and_reads_the_same_bits_twice() {
    let source = ClassSource::new(SEED);
    let eps = 1e-12;
    // Points straddling cube edges (two of |x|, |y|, |z| equal and largest), several along each of the edges, and the corners.
    let mut pairs: Vec<(Vec3, Vec3)> = Vec::new();
    for sx in [-1.0, 1.0] {
        for sy in [-1.0, 1.0] {
            for z in [-0.8, -0.2, 0.0, 0.45, 0.8] {
                let on_edge = |x: f64, y: f64, z: f64| Vec3::new(sx * x, sy * y, z);
                // The edge |x| = |y|: step across it along the in-plane normal.
                let p = on_edge(1.0, 1.0, z).normalized();
                let n = Vec3::new(sx, -sy, 0.0).normalized();
                pairs.push(((p + n * eps).normalized(), (p - n * eps).normalized()));
                // The edge |x| = |z| and the edge |y| = |z|, on the faces whose coordinates stay on the larger axis.
                let q = Vec3::new(sx * 1.0, z, 1.0).normalized();
                let m = Vec3::new(sx, 0.0, -1.0).normalized();
                pairs.push(((q + m * eps).normalized(), (q - m * eps).normalized()));
                let r = Vec3::new(z, sy * 1.0, 1.0).normalized();
                let k = Vec3::new(0.0, sy, -1.0).normalized();
                pairs.push(((r + k * eps).normalized(), (r - k * eps).normalized()));
            }
            let corner = Vec3::new(sx, sy, 1.0).normalized();
            let (e1, _) = corner.tangent_basis();
            pairs.push(((corner + e1 * eps).normalized(), (corner - e1 * eps).normalized()));
        }
    }
    for (a, b) in pairs {
        let (pa, pb) = (source.eval(a), source.eval(b));
        assert_eq!(pa, source.eval(a), "not pure");
        let (ta, tb) = (pa.terms, pb.terms);
        for (name, x, y) in [
            ("margin_km", ta.margin_km / 1000.0, tb.margin_km / 1000.0),
            ("convergence", ta.convergence, tb.convergence),
            ("core", ta.core, tb.core),
            ("flank", ta.flank, tb.flank),
            ("old margin", ta.old_margin, tb.old_margin),
            ("back-arc", ta.back_arc, tb.back_arc),
            ("plateau", ta.plateau_field, tb.plateau_field),
            ("e0", pa.e0 / 1000.0, pb.e0 / 1000.0),
        ] {
            // The terms are bounded by 1e-9 over the 2e-12 rad of the pair (13 micrometres). In the sea e0 (in km) steps by its slope times that: the continental slope's steepest is 1.5 x 4,370 m
            // over 90 km, about 0.073, so 1e-8 km clears it with a margin; land keeps 1e-9.
            let tolerance = if name == "e0" && pa.land_depth < 0.0 { 1e-8 } else { 1e-9 };
            assert!((x - y).abs() < tolerance, "{name} jumps across a cube edge at {a:?}: {x} against {y}");
        }
        for c in 0..CLASS_COUNT {
            assert!((pa.weights[c] - pb.weights[c]).abs() < 1e-9, "class {c} jumps across a cube edge at {a:?}");
        }
    }
}

// spec: GEN-103
#[test]
fn a_core_over_high_ground_is_high_mountains_and_a_plateau_field_is_plateau() {
    let none = MaskTerms {
        margin_km: 500.0,
        convergence: 0.0,
        core: 0.0,
        flank: 0.0,
        old_margin: 0.0,
        back_arc: 0.0,
        plateau_field: 0.0,
        hilly: 0.0,
        strike: 1.0,
        plate: 0,
    };
    let core = MaskTerms { core: 1.0, ..none };
    let w = quantize_weights(&class_weights(&core, 5500.0, 0.0));
    assert_eq!(w[HIGH_MOUNTAINS], 255, "{w:?}");
    let w = quantize_weights(&class_weights(&core, 800.0, 0.0));
    assert_eq!(w[MOUNTAINS], 255, "a core below 1 km is plain mountains: {w:?}");
    let plateau = MaskTerms { plateau_field: 1.0, ..none };
    assert_eq!(quantize_weights(&class_weights(&plateau, 900.0, 0.0))[PLATEAU], 255);
    let w = quantize_weights(&class_weights(&none, 100.0, 1.0));
    assert_eq!(w[ROLLING], 255, "rolling noise 1 on empty ground is rolling plain: {w:?}");
    assert_eq!(quantize_weights(&class_weights(&none, 100.0, 0.0))[PLAIN], 255);
    // Every case sums to 1 before rounding, and badlands and the sand sea stay at zero.
    for terms in [none, core, plateau, MaskTerms { flank: 0.4, ..none }] {
        let w = class_weights(&terms, 2500.0, 0.3);
        assert!((w.iter().sum::<f64>() - 1.0).abs() < 1e-12);
        assert_eq!((w[6], w[7]), (0.0, 0.0));
    }
}

// spec: GEN-103
#[test]
fn the_blended_k_is_the_weighted_mean_of_the_class_values() {
    let mut w = [0.0; CLASS_COUNT];
    w[HILLS] = 128.0 / 255.0;
    w[MOUNTAINS] = 127.0 / 255.0;
    assert!((blended_k(&w) - (128.0 * 5.0 + 127.0 * 6.0) / 255.0).abs() < 1e-12);
    assert!(
        (hill_amplitude_for_k(1.0) - 30.0).abs() < 1e-9
            && (hill_amplitude_for_k(5.0) - 175.0).abs() < 1e-9
            && (hill_amplitude_for_k(7.5) - 825.0).abs() < 1e-9
    );
}

// spec: GEN-103
#[test]
fn the_lattice_reads_bilinearly_between_points_and_is_the_same_at_a_shared_face_edge() {
    let source = ClassSource::new(SEED);
    let lattice = ClassLattice::build_with(&source, 8, 2);
    let map = TangentWarp;
    for t in [-0.5, 0.25] {
        let a = lattice.weights_at(face_to_direction(&map, Face(0), 1.0, t));
        let b = lattice.weights_at(face_to_direction(&map, Face(2), -1.0, t));
        for c in 0..CLASS_COUNT {
            assert!((a[c] - b[c]).abs() < 1e-9, "class {c} differs across the edge at t {t}: {} against {}", a[c], b[c]);
        }
    }
    let d = Vec3::new(0.3, -0.4, 0.5).normalized();
    let w = lattice.weights_at(d);
    assert!((w.iter().sum::<f64>() - 1.0).abs() < 1e-9);
}

// spec: GEN-103
#[test]
fn the_preview_images_are_the_same_bytes_for_the_same_seed_on_any_thread_count() {
    use planet_generators::preview::{compute, render};
    let a = render(&compute(SEED, 128, 64, 8, 1));
    let b = render(&compute(SEED, 128, 64, 8, 6));
    assert_eq!(
        a.len(),
        9,
        "land-sea, elevation, elevation-today, elevation-compare, plate-mask, plateau-backarc, classes-argmax, classes-blend, k"
    );
    for ((na, ia), (nb, ib)) in a.iter().zip(&b) {
        assert_eq!(na, nb);
        assert_eq!(ia, ib, "{na} differs between 1 and 6 threads");
    }
    let other = render(&compute(2, 128, 64, 8, 1));
    assert!(a.iter().zip(&other).any(|((_, x), (_, y))| x != y), "two seeds draw the same images");
}

// spec: GEN-103
#[test]
fn the_mask_has_no_jump_where_the_nearest_or_the_second_plate_changes() {
    let source = ClassSource::new(SEED);
    // Walk great-circle arcs in steps of about 13 km; where a term moves by more than 0.08 between two samples, bisect on the larger difference and compare
    // the two sides about 1e-12 rad apart. A smooth change shrinks with the step, a jump does not.
    let terms = |d: Vec3| {
        let p = source.eval(d);
        [p.terms.core, p.terms.flank, p.terms.old_margin, p.terms.back_arc, p.terms.plateau_field, p.e0 / 1000.0]
    };
    let (mut candidates, mut plate_changes) = (0, 0);
    for k in 0..90u32 {
        let (a, b) = (
            Vec3::new(f64::from(k % 7) - 3.1, f64::from(k % 11) - 5.2, f64::from(k % 5) - 2.3).normalized(),
            Vec3::new(f64::from((k * 3) % 13) - 6.1, f64::from((k * 5) % 7) - 3.3, f64::from((k * 7) % 9) - 4.4).normalized(),
        );
        let at = |t: f64| (a * (1.0 - t) + b * t).normalized();
        let n = 1500;
        let mut prev = (terms(at(0.0)), source.eval(at(0.0)).terms.plate);
        for s in 1..=n {
            let t1 = f64::from(s) / f64::from(n);
            let cur = (terms(at(t1)), source.eval(at(t1)).terms.plate);
            let diff = |x: &[f64; 6], y: &[f64; 6]| x.iter().zip(y).map(|(u, v)| (u - v).abs()).fold(0.0, f64::max);
            if cur.1 != prev.1 {
                plate_changes += 1;
            }
            if diff(&prev.0, &cur.0) > 0.08 {
                candidates += 1;
                let (mut lo, mut hi) = (f64::from(s - 1) / f64::from(n), t1);
                for _ in 0..50 {
                    let mid = 0.5 * (lo + hi);
                    let (left, right) = (diff(&terms(at(lo)), &terms(at(mid))), diff(&terms(at(mid)), &terms(at(hi))));
                    // A smooth change has halved below the jump limit's tenth within a few steps (a jump of 1e-4 would show in one half): stop there.
                    if left.max(right) < 1e-5 {
                        break;
                    }
                    if left > right {
                        hi = mid;
                    } else {
                        lo = mid;
                    }
                }
                let jump = diff(&terms(at(lo)), &terms(at(hi)));
                assert!(jump < 1e-4, "a term jumps by {jump} at t {lo} of arc {k}: {:?} against {:?}", terms(at(lo)), terms(at(hi)));
            }
            prev = cur;
        }
    }
    assert!(plate_changes >= 8, "only {plate_changes} changes of the nearest plate on the arcs");
    println!("{candidates} steep steps examined, {plate_changes} changes of the nearest plate");
}

// spec: GEN-103
#[test]
fn the_class_source_version_goes_with_its_output() {
    // Bump CLASS_SOURCE_VERSION whenever this fingerprint changes (the preview images and the stored fields carry the version).
    let source = ClassSource::new(SEED);
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for k in 0..24u32 {
        let d = Vec3::new(f64::from(k % 5) - 2.2, f64::from(k % 7) - 3.1, f64::from(k % 3) - 1.3).normalized();
        let p = source.eval(d);
        let k = planet_generators::classes::blended_k(&p.weights);
        for v in [
            p.terms.core,
            p.terms.flank,
            p.terms.old_margin,
            p.terms.back_arc,
            p.terms.plateau_field,
            p.terms.hilly,
            p.terms.strike,
            p.e0,
            source.elevation_m(d, &p, k),
        ] {
            for byte in v.to_bits().to_le_bytes() {
                hash = (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3);
            }
        }
    }
    // and 64 lattice nodes of seed 14's alpine window (GEN-215's valley floors: the land floor's damping acts on part of them; the seed-1 points above do not reach a damped valley)
    let alpine = ClassSource::new(14);
    for kj in (0..128).step_by(16) {
        for ki in (0..128).step_by(16) {
            let (i, j) = (11_264 + ki, 1_152 + kj);
            let d = face_to_direction(&TangentWarp, Face(1), 2.0 * i as f64 / 16_384.0 - 1.0, 2.0 * j as f64 / 16_384.0 - 1.0);
            let p = alpine.eval(d);
            let k = planet_generators::classes::blended_k(&p.weights);
            for byte in alpine.elevation_m(d, &p, k).to_bits().to_le_bytes() {
                hash = (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3);
            }
        }
    }
    assert_eq!(
        (CLASS_SOURCE_VERSION, hash),
        (12, FINGERPRINT),
        "the default source's output changed: bump CLASS_SOURCE_VERSION and record the new fingerprint"
    );
}

// Re-pinned 2026-11-19 by `gen140-default` (GEN-140, owner 2026-11-19: the turned lattice is the default).
// Re-pinned 2026-12-07 by `e1-valley-relief` (GEN-215: 64 alpine nodes of seed 14 added to the hashed points, CLASS_SOURCE_VERSION 11).
// Re-pinned 2026-12-31 by `island-shelves` (GEN-118, GEN-136: the shelf by island size and the dry floor, CLASS_SOURCE_VERSION 12): ground below sea level moved.
const FINGERPRINT: u64 = 15020015983704332655;

// spec: GEN-103
#[test]
fn the_shape_metrics_find_a_ring_a_long_band_and_two_land_masses_on_a_synthetic_grid() {
    use planet_generators::shape::{shape_metrics, Grid};
    let (w, h) = (360usize, 180usize);
    let mut land = vec![false; w * h];
    let mut high = vec![false; w * h];
    // Two land blocks (lon 40..100 and 200..260, lat rows 50..130) and a ring of high ground round a hole in the first.
    for y in 50..130 {
        for x in (40..100).chain(200..260) {
            land[y * w + x] = true;
        }
    }
    for y in 60..120 {
        for x in 50..90 {
            let edge = !(64..116).contains(&y) || !(54..86).contains(&x);
            high[y * w + x] = edge;
        }
    }
    let m = shape_metrics(&Grid { width: w, height: h, land: &land, high: &high });
    assert_eq!(m.land_masses.len(), 2, "{:?}", m.land_masses);
    assert!((m.largest_share - 0.5).abs() < 0.05, "{}", m.largest_share);
    assert!(m.enclosed_mkm2 > 0.0, "the ring encloses land the high ground does not cover: {}", m.enclosed_mkm2);
    assert!(!m.longest_spans_km.is_empty() && m.longest_spans_km[0] > 2000.0);
    assert!(m.width_median_km > 0.0 && m.width_p10_km <= m.width_median_km);
}

// spec: GEN-103
#[test]
fn the_lattice_reports_the_largest_k_step_and_where_and_the_share_of_steps_over_a_limit() {
    let source = ClassSource::new(SEED);
    let lattice = ClassLattice::build_with(&source, 16, 2);
    let (step, face, i, j) = lattice.largest_k_step_at();
    assert_eq!(step, lattice.largest_k_step());
    assert!(i <= 16 && j <= 16 && face.0 < 6);
    let over_half = lattice.k_steps_over(step / 2.0);
    assert!(over_half > 0.0 && over_half <= 1.0, "{over_half}");
    assert_eq!(lattice.k_steps_over(step + 1e-9), 0.0, "no step is over the largest step");
}

// spec: GEN-103
#[test]
fn a_world_of_one_small_island_has_all_its_land_in_the_largest_mass() {
    use planet_generators::shape::{shape_metrics, Grid};
    let (w, h) = (360usize, 180usize);
    let mut land = vec![false; w * h];
    for y in 88..92 {
        for x in 100..104 {
            land[y * w + x] = true;
        }
    }
    let m = shape_metrics(&Grid { width: w, height: h, land: &land, high: &vec![false; w * h] });
    assert!(m.land_masses.is_empty(), "under 1 Mkm2");
    assert!((m.largest_share - 1.0).abs() < 1e-9, "{}", m.largest_share);
}

// spec: GEN-103
#[test]
fn the_mask_has_no_step_at_the_latitudes_where_a_tangent_basis_would_change() {
    let source = ClassSource::new(SEED);
    // The tangent basis of Vec3 switches its helper axis at |z| = 0.9; the estimate of the coast distance must not.
    let at = |phi: f64, z: f64| {
        let r = libm::sqrt(1.0 - z * z);
        Vec3::new(r * libm::cos(phi), r * libm::sin(phi), z).normalized()
    };
    for sign in [-1.0, 1.0] {
        for k in 0..400u32 {
            let phi = f64::from(k) * 0.01571;
            let (a, b) = (source.eval(at(phi, sign * (0.9 - 1e-13))), source.eval(at(phi, sign * (0.9 + 1e-13))));
            for (name, x, y) in [
                ("core", a.terms.core, b.terms.core),
                ("flank", a.terms.flank, b.terms.flank),
                ("old margin", a.terms.old_margin, b.terms.old_margin),
                ("plateau", a.terms.plateau_field, b.terms.plateau_field),
                ("e0", a.e0 / 1000.0, b.e0 / 1000.0),
            ] {
                assert!((x - y).abs() < 1e-6, "{name} steps at z = {} and longitude {phi}: {x} against {y}", sign * 0.9);
            }
        }
    }
}

// spec: GEN-094
#[test]
fn no_belt_stands_in_the_sea_and_the_plates_of_a_retry_are_the_same_on_every_build() {
    let source = ClassSource::new(3);
    let golden = core::f64::consts::PI * (3.0 - libm::sqrt(5.0));
    let n = 6000;
    let (mut sea, mut belts_on_land) = (0, 0);
    for i in 0..n {
        let z = 1.0 - 2.0 * (f64::from(i) + 0.5) / f64::from(n);
        let r = libm::sqrt((1.0 - z * z).max(0.0));
        let d = Vec3::new(r * libm::cos(golden * f64::from(i)), r * libm::sin(golden * f64::from(i)), z);
        let p = source.eval(d);
        if p.land_depth <= 0.0 {
            sea += 1;
            assert_eq!((p.terms.core, p.terms.flank, p.terms.old_margin), (0.0, 0.0, 0.0), "a belt term over the sea at {d:?}");
        } else if p.terms.core > 0.0 {
            belts_on_land += 1;
        }
    }
    assert!(sea > 3000, "most of the sphere is sea: {sea}");
    assert!(belts_on_land > 50, "the retried plates put belts on the land: {belts_on_land} of the land points");
}

// spec: GEN-095
#[test]
fn the_flank_of_a_belt_is_mountains_before_its_core_is_high_enough_to_count() {
    let none = MaskTerms {
        margin_km: 500.0,
        convergence: 0.0,
        core: 0.0,
        flank: 0.0,
        old_margin: 0.0,
        back_arc: 0.0,
        plateau_field: 0.0,
        hilly: 0.0,
        strike: 1.0,
        plate: 0,
    };
    let on_flank = MaskTerms { flank: 0.2, ..none };
    let w = class_weights(&on_flank, 400.0, 0.0);
    assert!(w[MOUNTAINS] > 0.3 && w[MOUNTAINS] < 1.0, "a flank of 0.2 is partly mountains: {w:?}");
    let faint = class_weights(&MaskTerms { flank: 0.05, ..none }, 400.0, 0.0);
    assert!(faint[MOUNTAINS] < w[MOUNTAINS] && faint[MOUNTAINS] < 0.1, "the membership rises smoothly from the belt's edge: {faint:?}");
}

// spec: GEN-097
#[test]
fn the_k_step_quantile_runs_from_the_smallest_to_the_largest_step_and_is_monotone() {
    let lattice = ClassLattice::build_with(&ClassSource::new(SEED), 16, 2);
    let largest = lattice.largest_k_step();
    assert_eq!(lattice.k_step_quantile(1.0), largest, "the 1.0 quantile is the largest step");
    let qs: Vec<f64> = [0.0, 0.5, 0.9, 0.99, 1.0].iter().map(|&q| lattice.k_step_quantile(q)).collect();
    assert!(qs.windows(2).all(|w| w[0] <= w[1]), "the quantiles of the steps are monotone: {qs:?}");
    // A hand-made lattice of one cell per face: plain everywhere except one point of mountains, so the steps are 0 and 5 only.
    let mut bytes = vec![0u8; 6 * 4 * CLASS_COUNT];
    for p in bytes.as_chunks_mut::<CLASS_COUNT>().0 {
        p[PLAIN] = 255;
    }
    bytes[MOUNTAINS..=MOUNTAINS].copy_from_slice(&[255]);
    bytes[PLAIN] = 0;
    let tiny = ClassLattice::from_bytes(1, &bytes).expect("a lattice of one cell per face");
    assert_eq!(tiny.k_step_quantile(1.0), 5.0, "plain k 1, mountains k 6");
    assert_eq!(tiny.k_step_quantile(0.0), 0.0);
}

// spec: GEN-098
#[test]
fn the_mountain_band_is_ridged_four_and_a_half_times_as_high_and_centred() {
    let source = ClassSource::new(SEED);
    let (mut sum, mut max, mut min, mut amp_sum, mut count) = (0.0f64, f64::MIN, f64::MAX, 0.0f64, 0u32);
    for i in 0..60_000u32 {
        // A golden-angle spiral over the sphere: deterministic, evenly spread.
        let z = 1.0 - 2.0 * (f64::from(i) + 0.5) / 60_000.0;
        let r = libm::sqrt(1.0 - z * z);
        let phi = f64::from(i) * 2.399_963_229_728_653;
        let d = Vec3::new(r * libm::cos(phi), r * libm::sin(phi), z);
        let p = source.eval(d);
        let wm = p.weights[MOUNTAINS] + p.weights[HIGH_MOUNTAINS];
        if wm < 0.99 || p.land_depth < 0.2 || p.e0 > 8000.0 {
            continue;
        }
        let k = blended_k(&p.weights);
        let amp = hill_amplitude_for_k(k) * (1.0 + (MOUNTAIN_BAND_SCALE - 1.0) * wm);
        let band = source.elevation_m(d, &p, k) - p.e0;
        sum += band / amp;
        amp_sum += amp;
        // The residual weight (1 - wm) of the plain hill noise adds at most (1 - wm) of the amplitude.
        max = max.max(band / amp - (1.0 - wm));
        min = min.min(band / amp);
        count += 1;
    }
    assert!(count > 500, "only {count} mountain points");
    let mean = sum / f64::from(count);
    assert!(amp_sum / f64::from(count) > 2000.0, "the mountain band is x4.5: mean amplitude {} m", amp_sum / f64::from(count));
    assert!(mean.abs() < 0.05, "the band is centred: mean {mean} of the amplitude");
    assert!(
        max <= 1.0 - MOUNTAIN_BAND_CENTRE + 1e-9 && min >= -MOUNTAIN_BAND_CENTRE - 1e-9,
        "the band lies in [-0.45, 0.55] of its amplitude: {min}..{max}"
    );
}

// ---- GEN-215, TEST-205: the land floor under a negative band follows the base

/// The rule before GEN-215: `e0 + band` clamped from below at `min(e0, MIN_LAND_M)`.
fn old_floor(e0: f64, band: f64) -> f64 {
    (e0 + band).max(e0.min(MIN_LAND_M))
}

/// The class source's deepest band: `-0.45 x 4.5 x 825` m (GEN-098), what `depth_ref` is at full mountains on the steepest class.
const DEEPEST_BAND_M: f64 = 1670.0;

// spec: GEN-215, TEST-205
#[test]
fn the_land_floor_is_the_old_rule_where_the_band_is_not_deep_and_where_the_base_is_at_or_under_the_floor() {
    let mut rng = planet_core::hash::SplitMix64(215);
    for _ in 0..20_000 {
        let e0 = rng.next_f64() * 900.0 - 5.0;
        let depth_ref = rng.next_f64() * DEEPEST_BAND_M;
        // a band the source can give: not deeper than its reference depth
        let band = if rng.next_f64() < 0.3 { rng.next_f64() * 700.0 } else { -rng.next_f64() * depth_ref };
        let got = land_elevation(e0, band, depth_ref);
        let room = LAND_FLOOR_SHARE * (e0 - MIN_LAND_M).max(0.0);
        if band >= 0.0 {
            assert_eq!(got.to_bits(), (e0 + band).to_bits(), "e0 {e0} band {band}");
        } else if e0 <= MIN_LAND_M {
            assert_eq!(got.to_bits(), old_floor(e0, band).to_bits(), "a base at the floor keeps the old rule: e0 {e0} band {band}");
        } else if room >= depth_ref {
            assert_eq!(
                got.to_bits(),
                (e0 + band).to_bits(),
                "where the room holds the deepest band the band is untouched: e0 {e0} band {band} depth_ref {depth_ref}"
            );
        }
        // never under the old value and never under the room; never under the band's own value
        assert!(got >= old_floor(e0, band) - 1e-9, "e0 {e0} band {band}: {got} under the old rule's {}", old_floor(e0, band));
        assert!(got >= e0 - room - 1e-9, "e0 {e0} band {band} depth_ref {depth_ref}: {got} under the room");
        if e0 > MIN_LAND_M {
            assert!(got >= e0 + band.min(0.0) - 1e-9 && got > 0.0, "e0 {e0} band {band}: {got} is under the band or under the sea");
        }
    }
}

// spec: GEN-215, TEST-205
#[test]
fn a_deep_valley_is_never_flat_keeps_its_shape_and_the_floor_follows_the_base() {
    // The floor of the old rule was one value; the new one follows the base (a valley of 450 m of base keeps 10 % of its height above the floor) and the bands deeper than the room are still ordered:
    // a deeper band is a lower point, to the last bit of the f64, down to the band's own minimum (-1,670 m), and it keeps a share of its slope (the valley does not turn into a plain).
    for e0 in [450.0, 50.0, 5.0] {
        let floor_level = e0 - LAND_FLOOR_SHARE * (e0 - MIN_LAND_M);
        let mut last = f64::INFINITY;
        for k in 0..=835 {
            let band = -f64::from(k) * 2.0;
            let e = land_elevation(e0, band, DEEPEST_BAND_M);
            assert!(e < last || k == 0, "e0 {e0}, band {band}: {e} is not under the shallower band's {last}");
            assert!(e > floor_level - 1e-9, "e0 {e0}, band {band}: {e} under the floor level {floor_level}");
            last = e;
        }
    }
    // a valley of 450 m of base keeps a slope in the band over its whole depth: 100 m of band at -1,000 m move the floor by at least 5 m (the knee-and-bend floor of the first GEN-215 moved it by 0.4 m)
    let (shallow, deep) = (land_elevation(450.0, -1000.0, DEEPEST_BAND_M), land_elevation(450.0, -1100.0, DEEPEST_BAND_M));
    assert!(shallow - deep > 5.0, "the floor is flat at depth: {shallow} and {deep}");
    // the floor of two bases differs by what the bases differ: a valley floor rises inland
    let (deep, far) = (land_elevation(450.0, -1670.0, DEEPEST_BAND_M), land_elevation(650.0, -1670.0, DEEPEST_BAND_M));
    eprintln!("valley floors under a band of -1,670 m: base 450 m -> {deep:.2} m, base 650 m -> {far:.2} m (old rule: {} m)", MIN_LAND_M);
    assert!(far - deep > 15.0 && deep > 10.0, "the floors follow the base: {deep} and {far}");
    // the deepest band stands at the room: `h(depth_ref) = room` in both branches of the damping (r above and below q), bases from 3 to 3,000 m
    for depth_ref in [50.0, 700.0, 1670.0] {
        for e0 in [3.0, 20.0, 450.0, 1000.0, 3000.0] {
            let room = LAND_FLOOR_SHARE * (e0 - MIN_LAND_M);
            if room < depth_ref {
                let got = land_elevation(e0, -depth_ref, depth_ref);
                assert!(
                    (got - (e0 - room)).abs() < 1e-9,
                    "e0 {e0} depth_ref {depth_ref}: the deepest band stands at {got}, not at e0 - room {}",
                    e0 - room
                );
            }
        }
    }
    // a depth beyond the reference depth, which the class source does not give, is held at the room: flat at `e0 - room`, never under it
    let room_floor = 450.0 - LAND_FLOOR_SHARE * (450.0 - MIN_LAND_M);
    for band in [-1700.0, -1800.0, -3000.0] {
        let e = land_elevation(450.0, band, DEEPEST_BAND_M);
        assert!((e - room_floor).abs() < 1e-9, "band {band} beyond the reference depth stands at {e}, not the room's {room_floor}");
    }
    // the same band under a smaller reference depth is damped less: a valley that the class gives a shallower band keeps more of it
    let (e0, band) = (450.0, -500.0);
    assert!(land_elevation(e0, band, 600.0) < land_elevation(e0, band, DEEPEST_BAND_M), "a smaller reference depth damps less");
    // C1 in the band at 0: the slope is 1 on both sides (the damping starts with slope 1)
    let (e0, depth_ref) = (450.0, 700.0);
    let slope = |band: f64| (land_elevation(e0, band + 1e-6, depth_ref) - land_elevation(e0, band - 1e-6, depth_ref)) / 2e-6;
    let (below, above) = (slope(-1e-3), slope(1e-3));
    assert!((below - 1.0).abs() < 1e-3 && (above - 1.0).abs() < 1e-3, "the slope across a band of 0: {below} then {above}");
    // the value is continuous in the base where the room reaches the reference depth (r = 1, at e0 = 1 + depth_ref / 0.9) and where the damping changes its form (r = q = w / (1 + w) with `LAND_DAMP_WIDTH`)
    for depth_ref in [600.0, 1670.0] {
        let q = LAND_DAMP_WIDTH / (1.0 + LAND_DAMP_WIDTH);
        for e_edge in [1.0 + depth_ref / LAND_FLOOR_SHARE, 1.0 + depth_ref / (LAND_FLOOR_SHARE / q)] {
            for band in [-0.9 * depth_ref, -depth_ref] {
                let (a, b) = (land_elevation(e_edge - 1e-9, band, depth_ref), land_elevation(e_edge + 1e-9, band, depth_ref));
                assert!((a - b).abs() < 1e-6, "e0 {e_edge} band {band} depth_ref {depth_ref}: {a} against {b}");
            }
        }
    }
}

// spec: GEN-215, TEST-212
#[test]
fn the_class_sources_band_never_passes_its_reference_depth_and_the_land_stays_above_the_sea() {
    // `elevation_m_with` hands `land_elevation` the lower bound `-MOUNTAIN_BAND_CENTRE wm amp` of the band as its reference depth; a band deeper than it would be damped against its own depth. On a window of
    // seed 14 over the alpine range (and one of seed 3) the band is within it, and a base above the floor stands at or above `e0 - room`, above the sea.
    for seed in [14u64, 3] {
        let source = ClassSource::new(seed);
        let (mut land, mut deepest) = (0u32, 0.0f64);
        for ku in 0..80 {
            for kv in 0..80 {
                let (u, v) = (0.355 + f64::from(ku) * 2.4e-4, -0.895 + f64::from(kv) * 2.4e-4);
                let d = face_to_direction(&TangentWarp, Face(1), u, v);
                let p = source.eval(d);
                let k = blended_k(&p.weights);
                let e = source.elevation_m(d, &p, k);
                if p.land_depth > 0.0 && e > 0.0 {
                    land += 1;
                    let wm = p.weights[MOUNTAINS] + p.weights[HIGH_MOUNTAINS];
                    let depth_ref = MOUNTAIN_BAND_CENTRE * wm * hill_amplitude_for_k(k) * (1.0 + (MOUNTAIN_BAND_SCALE - 1.0) * wm);
                    let mut high = p;
                    high.e0 = 5000.0;
                    let band = source.elevation_m(d, &high, k) - 5000.0;
                    assert!(band >= -depth_ref - 1e-6, "seed {seed} u {u} v {v}: band {band} under -depth_ref {depth_ref}");
                    if depth_ref > 1.0 {
                        deepest = deepest.min(band / depth_ref);
                    }
                    if p.e0 > MIN_LAND_M && e < 8000.0 {
                        assert!(
                            e >= p.e0 - LAND_FLOOR_SHARE * (p.e0 - MIN_LAND_M) - 1e-9,
                            "seed {seed}: {e} under the room of e0 {}",
                            p.e0
                        );
                    }
                }
            }
        }
        assert!(land > 500, "seed {seed}: the window holds land ({land})");
        if seed == 14 {
            assert!(
                deepest < -0.6,
                "the check is tight: the deepest band of the window is {deepest} of its reference depth (it must come near -1)"
            );
        }
    }
}

// spec: GEN-215, TEST-212
#[test]
fn the_valley_floors_keep_their_relief_against_the_old_rule_and_the_first_floor_fails_the_bar() {
    // The valley-relief bar on lattice nodes of seed 14's alpine range (face 1, nodes 11,264 to 11,391 x 1,152 to 1,279 of 16,384: the valley of the owner's 2026-12-07 look): over the nodes where the first floor
    // moved the band (`e0 + band` differs from it by over 0.01 m: the "bent" valley floors of the owner's look), the median relief of 3 x 3 and 5 x 5 nodes (1.2 and 2.4 km) is at least 0.8 of the old rule's, and the same fixture under the
    // knee-and-bend floor of the first GEN-215 (computed below) does not reach it. The bench's bar on the final surface (K5 and K7 included, 9 x 9 and 33 x 33 cells, the alpine region) is 0.9 and 0.75 of
    // pre-E1 (the owner's bar of 2026-12-07) and is measured by the bench, not here.
    let source = ClassSource::new(14);
    const N: usize = 128;
    let first_floor = |e0: f64, band: f64| {
        let room = 0.9 * (e0 - MIN_LAND_M).max(0.0);
        if band >= 0.0 {
            return e0 + band;
        }
        if room <= 0.0 {
            return e0;
        }
        let (depth, knee) = (-band, 0.85 * room);
        if depth <= knee {
            return e0 + band;
        }
        let (width, x) = (room - knee, (depth - knee) / (room - knee));
        e0 - (knee + width * x / (1.0 + x))
    };
    // per node: the old rule, the new floor, the first floor, and whether the first floor moved the node (the valley floors the first GEN-215 flattened)
    let (mut old, mut new, mut first) = (vec![0.0f64; N * N], vec![0.0f64; N * N], vec![0.0f64; N * N]);
    let mut bent = vec![false; N * N];
    for kj in 0..N {
        for ki in 0..N {
            let (i, j) = (11_264 + ki, 1_152 + kj);
            let d = face_to_direction(&TangentWarp, Face(1), 2.0 * i as f64 / 16_384.0 - 1.0, 2.0 * j as f64 / 16_384.0 - 1.0);
            let p = source.eval(d);
            let k = blended_k(&p.weights);
            let mut high = p;
            high.e0 = 5000.0;
            let land = p.land_depth > 0.0;
            let band = if land { source.elevation_m(d, &high, k) - 5000.0 } else { 0.0 };
            let value = source.elevation_m(d, &p, k);
            let n = kj * N + ki;
            old[n] = old_floor(p.e0, band);
            new[n] = value;
            first[n] = first_floor(p.e0, band);
            bent[n] = land && (first[n] - (p.e0 + band)).abs() > 0.01;
            if land && p.e0 > MIN_LAND_M {
                assert!(value > 0.0, "node ({i}, {j}): a land node at {value} m, base {} m", p.e0);
            }
        }
    }
    let relief = |values: &[f64], half: usize| -> f64 {
        let mut r: Vec<f64> = Vec::new();
        for kj in half..N - half {
            for ki in half..N - half {
                if !bent[kj * N + ki] {
                    continue;
                }
                let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
                for dj in 0..=2 * half {
                    for di in 0..=2 * half {
                        let v = values[(kj + dj - half) * N + ki + di - half];
                        lo = lo.min(v);
                        hi = hi.max(v);
                    }
                }
                r.push(hi - lo);
            }
        }
        assert!(r.len() > 100, "the window holds {} bent nodes", r.len());
        r.sort_by(f64::total_cmp);
        r[r.len() / 2]
    };
    for half in [1usize, 2] {
        let (o, n, f) = (relief(&old, half), relief(&new, half), relief(&first, half));
        let (size, rn, rf) = (2 * half + 1, n / o, f / o);
        eprintln!("{size} x {size} nodes: old rule {o:.1} m, new {n:.1} m ({rn:.2}), first floor {f:.1} m ({rf:.2})");
        assert!(
            n >= 0.8 * o,
            "{0} x {0} nodes: the median relief of the bent nodes is {n:.1} m against the old rule's {o:.1} m (bar 0.8)",
            2 * half + 1
        );
        assert!(
            f < 0.8 * o,
            "the first floor passes the bar the new one is held to ({f:.1} against {o:.1} m): the test cannot tell them apart"
        );
    }
}

// spec: GEN-215, TEST-205
#[test]
fn on_a_real_seed_no_land_stands_in_a_flat_floor_of_one_metre() {
    // Seed 14's alpine range (face 1 near (0.378, -0.857): the floor of SPIKE-154's pocket 5, 40 km of it): count the points whose elevation is within 0.1 m of the old floor. The old rule left a
    // whole valley floor at exactly 1.0 m there (alpine 30,463 cells of 101.8 m in the region box); the new one has none.
    let source = ClassSource::new(14);
    let (mut land, mut flat) = (0u32, 0u32);
    for ku in 0..300 {
        for kv in 0..300 {
            let (u, v) = (0.370 + f64::from(ku) * 4e-5, -0.865 + f64::from(kv) * 4e-5);
            let d = face_to_direction(&TangentWarp, Face(1), u, v);
            let p = source.eval(d);
            let k = blended_k(&p.weights);
            let e = source.elevation_m(d, &p, k);
            if e > 0.0 {
                land += 1;
                flat += u32::from((0.9..=1.1).contains(&e) && p.e0 > 5.0);
            }
        }
    }
    eprintln!("{flat} of {land} land points at the old floor");
    assert!(land > 1000, "the window holds land ({land})");
    assert_eq!(flat, 0, "{flat} of {land} land points stand at the old floor of 1.0 m under a base above 5 m");
}

// spec: GEN-094
#[test]
fn the_rounded_foot_starts_level_and_leaves_the_slope_above_it() {
    for foot in [0.0, 0.15, BELT_FOOT_ROUNDED, 0.5] {
        for k in -1000..=1000 {
            let t = f64::from(k) / 1000.0;
            let v = footed(t, foot);
            if foot == 0.0 || t >= foot {
                assert_eq!(v.to_bits(), t.max(0.0).to_bits(), "t {t} at a foot of {foot}");
            } else {
                assert!(v >= t.max(0.0) && v <= t.max(0.0) + 0.25 * foot + 1e-15, "t {t} at a foot of {foot}: {v}");
            }
        }
        // The slope from one side of each end of the parabola to the other.
        for end in if foot > 0.0 { vec![-foot, foot] } else { vec![] } {
            let slope = |a: f64, b: f64| (footed(b, foot) - footed(a, foot)) / (b - a);
            let (below, above) = (slope(end - 1e-4, end), slope(end, end + 1e-4));
            assert!((below - above).abs() < 1e-3, "the slope turns from {below} to {above} at {end}");
        }
    }
}

// spec: GEN-094
#[test]
fn a_belts_rounded_foot_softens_its_edge_and_keeps_its_crest() {
    let hard = ClassSource::new(14).with_belt_foot(0.0);
    let round = ClassSource::new(14).with_belt_foot(BELT_FOOT_ROUNDED);
    let terms = |s: &ClassSource, lon: f64, lat: f64| {
        let (lo, la) = (lon.to_radians(), lat.to_radians());
        s.eval(Vec3::new(libm::cos(la) * libm::cos(lo), libm::cos(la) * libm::sin(lo), libm::sin(la))).terms
    };
    // From the crest of the belt at 24.6 S to the plain east of it, a step of about 5 km: seed 14's widest belt.
    let line = |s: &ClassSource| {
        (0..200).map(|k| terms(s, 80.2 + 0.05 * f64::from(k), -24.62)).map(|t| (t.core, t.flank)).unzip::<f64, f64, Vec<f64>, Vec<f64>>()
    };
    let ((h, hard_flank), (r, round_flank)) = (line(&hard), line(&round));
    assert_eq!(hard_flank, round_flank, "the flank keeps its hard foot");
    let turn = |v: &[f64]| v.windows(21).map(|w| ((w[20] - w[10]) - (w[10] - w[0])).abs()).fold(0.0, f64::max);
    assert!(h[0] > 0.4 && h[199] == 0.0 && r[199] == 0.0, "the line runs from the crest ({}) to the plain ({}, {})", h[0], h[199], r[199]);
    assert_eq!(h[0].to_bits(), r[0].to_bits(), "the crest keeps its bits");
    assert!(h.iter().zip(&r).all(|(h, r)| r >= h), "nothing is lowered");
    assert!(
        turn(&r[20..]) < 0.5 * turn(&h[20..]),
        "the sharpest turn of the slope over 50 km: {} rounded, {} hard",
        turn(&r[20..]),
        turn(&h[20..])
    );
    // A coastal belt's foot is rounded as well: here (57.67 S, 19.72 E) the core comes from the coast's term; the margin's belt alone would leave it at 0.009.
    let (h, r) = (terms(&hard, 19.7246, -57.6666).core, terms(&round, 19.7246, -57.6666).core);
    assert!(h < 0.012 && r > 2.0 * h, "the coastal belt's core: {h} hard, {r} rounded");
    // Nowhere on the planet does the flank change, and nowhere is the core lowered.
    for k in 0..3000 {
        let z = 1.0 - 2.0 * (f64::from(k) + 0.5) / 3000.0;
        let (lon, lat) = ((f64::from(k) * 137.507_764).rem_euclid(360.0), libm::asin(z).to_degrees());
        let (h, r) = (terms(&hard, lon, lat), terms(&round, lon, lat));
        assert!(h.flank.to_bits() == r.flank.to_bits() && r.core >= h.core, "at {lat} N {lon} E: {h:?} against {r:?}");
    }
    assert_eq!(
        BELT_FOOT == 0.0,
        planet_generators::orography::MONSOON_LAND == planet_generators::orography::MonsoonLand::Lattice,
        "one switch for both"
    );
}
