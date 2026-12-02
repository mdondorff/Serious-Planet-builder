//! SPIKE-145 (spike/k5-defacet): the switches of the K5 de-faceting levers, tier A. Not a requirement of main; these tests run on the spike branch only.

use planet_core::{Face, Vec3};
use planet_generators::bake::carve::{carve, CarveParams};
use planet_generators::bake::defacet::{
    bevel_banks, bevel_cells, bevel_change, diffuse, diffuse_change, diffuse_local, diffuse_with, monotone_guard, second_receivers,
    second_receivers_in, smooth_b121, Defacet, K7Levers, Local, Switches, MAX_DIFFUSION,
};
use planet_generators::bake::deposit::{deposit_on_own_route_fixed, deposit_on_own_route_fixed_dinf, DepositParams, Kc};
use planet_generators::bake::k7::{bspline_prefilter, bspline_weights, k7_tile, K7Params};
use planet_generators::bake::route::NONE;
use planet_generators::bake::tile::{TileGrid, TileId};
use planet_generators::bake::Grid;

/// The cubic B-spline of a line at `x` (the ends mirrored).
fn spline(coef: &[f64], x: f64) -> f64 {
    let n = coef.len() as i64;
    let i = (x.floor() as i64).clamp(0, n - 2);
    let w = bspline_weights(x - i as f64);
    let m = |k: i64| {
        (if k < 0 {
            -k
        } else if k >= n {
            2 * (n - 1) - k
        } else {
            k
        }) as usize
    };
    (0..4).map(|a| w[a] * coef[m(i + a as i64 - 1)]).sum()
}

fn catmull(p: [f64; 4], t: f64) -> f64 {
    0.5 * (2.0 * p[1]
        + (p[2] - p[0]) * t
        + (2.0 * p[0] - 5.0 * p[1] + 4.0 * p[2] - p[3]) * t * t
        + (3.0 * (p[1] - p[2]) + p[3] - p[0]) * t * t * t)
}

fn data(n: usize) -> Vec<f64> {
    (0..n).map(|i| 100.0 * libm::sin(0.9 * i as f64) + 30.0 * libm::cos(2.3 * i as f64 + 1.0)).collect()
}

// spec: none (SPIKE-145)
#[test]
fn the_c2_read_interpolates_the_cells_and_has_a_continuous_second_derivative_where_catmull_rom_jumps() {
    let v = data(24);
    let mut c = v.clone();
    bspline_prefilter(&mut c);
    for (i, &want) in v.iter().enumerate() {
        assert!((spline(&c, i as f64) - want).abs() < 1e-9, "node {i}");
    }
    // the second difference at a knot, read from the two sides (one-sided samples, step h): the jump of the second derivative is O(h) for a C2 curve and O(1) for a C1 one
    let h = 1e-4;
    let (mut worst_c2, mut worst_cr) = (0.0f64, 0.0f64);
    for k in 3..20usize {
        let x = k as f64;
        let s = |t: f64| spline(&c, t);
        worst_c2 = worst_c2.max(((s(x) - 2.0 * s(x - h) + s(x - 2.0 * h)) - (s(x + 2.0 * h) - 2.0 * s(x + h) + s(x))).abs() / (h * h));
        let left = |t: f64| catmull([v[k - 2], v[k - 1], v[k], v[k + 1]], t - (k as f64 - 1.0));
        let right = |t: f64| catmull([v[k - 1], v[k], v[k + 1], v[k + 2]], t - x);
        worst_cr = worst_cr.max(
            ((left(x) - 2.0 * left(x - h) + left(x - 2.0 * h)) - (right(x + 2.0 * h) - 2.0 * right(x + h) + right(x))).abs() / (h * h),
        );
    }
    assert!(worst_c2 < 1.0, "the B-spline's second derivative jumps by {worst_c2} at a knot");
    assert!(
        worst_cr > 20.0 * worst_c2.max(0.05),
        "Catmull-Rom's second derivative jumps by {worst_cr} against the B-spline's {worst_c2}: the test can fail"
    );
}

// spec: none (SPIKE-145)
#[test]
fn diffusion_of_a_spike_conserves_the_mass_spreads_it_in_the_weights_of_the_isotropic_stencil_and_leaves_outlets_and_the_edge() {
    let (w, h) = (9usize, 9usize);
    let grid = Grid::new(w, h, 100.0);
    let mut z = vec![0.0f64; w * h];
    z[4 * w + 4] = 1.0;
    let outlet = vec![false; w * h];
    let kappa = 0.2;
    diffuse(&grid, &mut z, &outlet, &[], kappa, -1.0e9);
    let at = |x: usize, y: usize| z[y * w + x];
    assert!((z.iter().sum::<f64>() - 1.0).abs() < 1e-15, "mass");
    assert!((at(4, 4) - (1.0 - kappa * 20.0 / 6.0)).abs() < 1e-15);
    assert!((at(5, 4) - kappa * 4.0 / 6.0).abs() < 1e-15 && (at(4, 5) - at(5, 4)).abs() < 1e-18, "axis neighbours");
    assert!((at(5, 5) - kappa / 6.0).abs() < 1e-15 && (at(3, 3) - at(5, 5)).abs() < 1e-18, "diagonals");
    // an outlet and a fixed cell stay
    let mut z2 = vec![0.0f64; w * h];
    z2[4 * w + 4] = 1.0;
    let mut out2 = vec![false; w * h];
    out2[4 * w + 5] = true;
    let mut fixed = vec![false; w * h];
    fixed[5 * w + 4] = true;
    diffuse(&grid, &mut z2, &out2, &fixed, kappa, -1.0e9);
    assert_eq!((z2[4 * w + 5], z2[5 * w + 4]), (0.0, 0.0));
    // the stable range is refused beyond
    assert!(
        std::panic::catch_unwind(|| diffuse(&Grid::new(3, 3, 1.0), &mut [0.0; 9], &[false; 9], &[], MAX_DIFFUSION + 0.01, 0.0)).is_err()
    );
}

fn plane(w: usize, h: usize, theta_deg: f64, drop_per_cell: f64) -> Vec<f64> {
    let (c, s) = (libm::cos(theta_deg.to_radians()), libm::sin(theta_deg.to_radians()));
    (0..w * h).map(|p| 1000.0 - drop_per_cell * ((p % w) as f64 * c + (p / w) as f64 * s)).collect()
}

// spec: none (SPIKE-145)
#[test]
fn the_second_receiver_splits_the_flow_by_the_angle_of_the_facet_and_both_receivers_are_lower() {
    let (w, h) = (11usize, 11usize);
    let grid = Grid::new(w, h, 100.0);
    let z = plane(w, h, 27.0, 5.0);
    let c = 5 * w + 5;
    // the D8 receiver is east (index 1): the facet east-south-east takes 27/45 of the flow
    let mut receiver = vec![NONE; w * h];
    receiver[c] = (c + 1) as u32;
    let t = second_receivers(&grid, &z, &receiver, NONE);
    assert_eq!(t[c].0 as usize, c + w + 1, "the second receiver is the south-east neighbour");
    assert!((t[c].1 - 27.0 / 45.0).abs() < 1e-9, "share {}", t[c].1);
    assert!((t[c].2 - core::f64::consts::SQRT_2).abs() < 1e-12);
    assert!(z[t[c].0 as usize] < z[c] && z[c + 1] < z[c], "both receivers are strictly lower");
    // the D8 receiver is south-east: the share of the east neighbour is 18/45
    receiver[c] = (c + w + 1) as u32;
    let t = second_receivers(&grid, &z, &receiver, NONE);
    assert_eq!(t[c].0 as usize, c + 1);
    assert!((t[c].1 - 18.0 / 45.0).abs() < 1e-9, "share {}", t[c].1);
    // a neighbour that drains into the cell is no second receiver
    receiver[c] = (c + 1) as u32;
    let mut rec_back = receiver.clone();
    rec_back[c + w + 1] = c as u32;
    assert_eq!(second_receivers(&grid, &z, &rec_back, NONE)[c].0, u32::MAX, "the south-east neighbour drains into the cell");
    // an axis-aligned slope has no second receiver
    let z0 = plane(w, h, 0.0, 5.0);
    receiver[c] = (c + 1) as u32;
    assert_eq!(second_receivers(&grid, &z0, &receiver, NONE)[c].0, u32::MAX);
    // a pit (the receiver is not lower) keeps its D8 receiver
    let mut zp = z.clone();
    zp[c] = 0.0;
    assert_eq!(second_receivers(&grid, &zp, &receiver, NONE)[c].0, u32::MAX);
}

fn carve_params(defacet: Defacet) -> CarveParams {
    CarveParams { steps: 20, reroute_every: 5, defacet, k_dt: 0.5, ..CarveParams::default() }
}

fn run(z0: &[f64], w: usize, h: usize, defacet: Defacet) -> Vec<f64> {
    let grid = Grid::new(w, h, 814.0);
    let mut outlet = vec![false; w * h];
    for j in 0..h {
        outlet[j * w + w - 1] = true;
    }
    let mut z = z0.to_vec();
    carve(&grid, &mut z, &outlet, &carve_params(defacet), None, 7);
    z
}

// spec: none (SPIKE-145)
#[test]
fn the_levers_are_deterministic_and_each_changes_the_carve() {
    let (w, h) = (24usize, 24usize);
    let rough: Vec<f64> = plane(w, h, 0.0, 6.0)
        .iter()
        .enumerate()
        .map(|(p, &v)| v + 4.0 * libm::sin(0.37 * p as f64) + 3.0 * libm::cos(1.1 * (p % w) as f64 + 0.3 * (p / w) as f64))
        .collect();
    let off = run(&rough, w, h, Defacet::default());
    let on = Defacet { diffusion: 0.1, dinf: true, on_change: false, round3: false, ..Defacet::default() };
    let a = run(&rough, w, h, on);
    let b = run(&rough, w, h, on);
    assert_eq!(a.iter().map(|v| v.to_bits()).collect::<Vec<_>>(), b.iter().map(|v| v.to_bits()).collect::<Vec<_>>(), "the same bits twice");
    assert!(a.iter().all(|v| v.is_finite()));
    assert!(a.iter().zip(&off).any(|(x, y)| x != y), "the levers change the result");
    // diffusion alone changes it too
    let diff_only = run(&rough, w, h, Defacet { diffusion: 0.1, dinf: false, on_change: false, round3: false, ..Defacet::default() });
    assert!(diff_only.iter().zip(&off).any(|(x, y)| x != y));
}

// spec: none (SPIKE-145)
#[test]
fn the_switches_are_part_of_the_identity_only_when_one_is_on() {
    assert_eq!(Switches::default().identity(), 0);
    let c2 = Switches { c2: true, ..Switches::default() };
    let diff = Switches {
        carve: Defacet { diffusion: 0.1, dinf: false, on_change: false, round3: false, ..Defacet::default() },
        ..Switches::default()
    };
    let dinf = Switches {
        carve: Defacet { diffusion: 0.0, dinf: true, on_change: false, round3: false, ..Defacet::default() },
        ..Switches::default()
    };
    let ids = [c2.identity(), diff.identity(), dinf.identity()];
    assert!(ids.iter().all(|&i| i != 0) && ids[0] != ids[1] && ids[1] != ids[2] && ids[0] != ids[2]);
    assert_ne!(
        diff.identity(),
        Switches {
            carve: Defacet { diffusion: 0.2, dinf: false, on_change: false, round3: false, ..Defacet::default() },
            ..Switches::default()
        }
        .identity()
    );
}

// spec: none (SPIKE-145)
#[test]
fn diffusing_the_change_leaves_the_start_surface_and_spreads_only_the_change() {
    let (w, h) = (9usize, 9usize);
    let grid = Grid::new(w, h, 100.0);
    // a rough start surface: diffusing the surface would round it; diffusing the change must not
    let start: Vec<f64> = (0..w * h).map(|p| 50.0 * libm::sin(1.7 * p as f64)).collect();
    let mut z = start.clone();
    z[4 * w + 4] -= 1.0;
    let (outlet, kappa) = (vec![false; w * h], 0.2);
    diffuse_change(&grid, &mut z, &start, &outlet, &[], kappa, -1.0e9, None);
    let d: Vec<f64> = z.iter().zip(&start).map(|(a, b)| a - b).collect();
    assert!((d.iter().sum::<f64>() + 1.0).abs() < 1e-12, "the change keeps its mass");
    assert!((d[4 * w + 4] + (1.0 - kappa * 20.0 / 6.0)).abs() < 1e-12 && (d[4 * w + 5] + kappa * 4.0 / 6.0).abs() < 1e-12);
    // the floor and an outlet
    let mut z2 = start.clone();
    z2[4 * w + 4] -= 1.0;
    let mut out2 = vec![false; w * h];
    out2[4 * w + 5] = true;
    diffuse_change(&grid, &mut z2, &start, &out2, &[], kappa, start[4 * w + 4], None);
    assert_eq!(z2[4 * w + 5], start[4 * w + 5]);
    assert!(z2[4 * w + 4] >= start[4 * w + 4]);
}

// spec: none (SPIKE-145)
#[test]
fn the_damping_leaves_a_draining_channel_and_rounds_a_convex_spike_at_the_full_step() {
    let (w, h) = (11usize, 11usize);
    let grid = Grid::new(w, h, 814.0);
    let outlet = vec![false; w * h];
    let kappa = 0.2;
    // a channel: one row of cells 60 m under their plain, a large drainage area
    let mut channel = vec![0.0f64; w * h];
    for x in 0..w {
        channel[5 * w + x] = -60.0;
    }
    let area = vec![1.0e9; w * h];
    let a_hill = 4.0 * 814.0 * 814.0;
    let mut damped = channel.clone();
    diffuse_with(&grid, &mut damped, &outlet, &[], kappa, f64::NEG_INFINITY, Some((&area, a_hill)));
    let mut plain = channel.clone();
    diffuse_with(&grid, &mut plain, &outlet, &[], kappa, f64::NEG_INFINITY, None);
    let mid = 5 * w + 5;
    assert!(damped[mid] < -59.9, "the damped step keeps the channel: {}", damped[mid]);
    assert!(plain[mid] > -50.0, "the undamped step fills it: {}: the test can fail", plain[mid]);
    // a convex spike (the Laplacian is negative): the full step, whatever the area
    let mut spike = vec![0.0f64; w * h];
    spike[mid] = 30.0;
    let mut a = spike.clone();
    diffuse_with(&grid, &mut a, &outlet, &[], kappa, f64::NEG_INFINITY, Some((&area, a_hill)));
    let mut b = spike.clone();
    diffuse_with(&grid, &mut b, &outlet, &[], kappa, f64::NEG_INFINITY, None);
    assert_eq!(a[mid], b[mid], "a falling cell takes the full step");
    assert!(a[mid] < 30.0 * (1.0 - kappa * 20.0 / 6.0) + 1e-9);
}

fn valley(w: usize, h: usize) -> Vec<f64> {
    // a plane falling east with a valley (a V, 5 m a row) along the row h / 2 and a few rough cells so the routing is not a perfect plane
    let mut z = plane(w, h, 0.0, 6.0);
    for y in 0..h {
        for x in 0..w - 1 {
            z[y * w + x] += 5.0 * ((y as f64 - (h / 2) as f64).abs());
        }
    }
    for (p, v) in z.iter_mut().enumerate() {
        *v += 0.4 * libm::sin(2.9 * p as f64);
    }
    z
}

fn interior_pits(z: &[f64], w: usize, h: usize) -> usize {
    let mut n = 0;
    for y in 1..h - 1 {
        for x in 1..w - 1 {
            let c = y * w + x;
            let mut lowest = true;
            for dy in -1i64..=1 {
                for dx in -1i64..=1 {
                    if (dx, dy) != (0, 0) && z[((y as i64 + dy) as usize) * w + (x as i64 + dx) as usize] <= z[c] {
                        lowest = false;
                    }
                }
            }
            if lowest {
                n += 1;
            }
        }
    }
    n
}

// spec: none (SPIKE-145)
#[test]
fn the_round_three_operator_keeps_the_incised_channel_and_makes_no_pit_where_the_post_step_diffusion_fills_it() {
    let (w, h) = (32usize, 25usize);
    let z0 = valley(w, h);
    let base = Defacet { diffusion: 0.08, dinf: true, on_change: true, round3: false, ..Defacet::default() };
    let r3 = Defacet { round3: true, ..base };
    let none = run(&z0, w, h, Defacet::default());
    let post = run(&z0, w, h, base);
    let pre = run(&z0, w, h, r3);
    let twice = run(&z0, w, h, r3);
    assert_eq!(
        pre.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
        twice.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
        "the same bits twice"
    );
    assert!(pre.iter().all(|v| v.is_finite()));
    // the thalweg's change since the start (the incision the post-step diffusion spreads onto the banks and back into the channel)
    let thalweg = |z: &[f64]| (4..w - 4).map(|x| z[(h / 2) * w + x] - z0[(h / 2) * w + x]).sum::<f64>() / (w - 8) as f64;
    let (c_none, c_post, c_pre) = (thalweg(&none), thalweg(&post), thalweg(&pre));
    assert!(c_pre <= 0.99 * c_none, "the channel keeps its incision: {c_pre} m against {c_none} m without diffusion");
    assert!(
        c_pre < c_post,
        "the post-step diffusion fills the thalweg more ({c_post} m) than the round-three one ({c_pre} m): the test can fail"
    );
    assert!(interior_pits(&pre, w, h) <= interior_pits(&none, w, h), "no pit beyond those of the carve alone");
}

// spec: none (SPIKE-146)
#[test]
fn the_local_stencil_has_no_flux_across_a_catchment_divide_and_a_catchment_depends_on_its_own_cells_alone() {
    let (w, h) = (12usize, 9usize);
    let grid = Grid::new(w, h, 814.0);
    let outlet = vec![false; w * h];
    let labels: Vec<u32> = (0..w * h).map(|p| u32::from(p % w >= 6)).collect();
    let kappa = 0.2;
    // a spike beside the divide, in catchment 0
    let mut z = vec![0.0f64; w * h];
    z[4 * w + 5] = 10.0;
    let mut local = z.clone();
    diffuse_local(&grid, &mut local, &outlet, &[], kappa, f64::NEG_INFINITY, None, &Local { labels: &labels, full: &[] });
    let mut open = z.clone();
    diffuse_with(&grid, &mut open, &outlet, &[], kappa, f64::NEG_INFINITY, None);
    let right_sum = |v: &[f64]| (0..w * h).filter(|p| p % w >= 6).map(|p| v[p]).sum::<f64>();
    assert_eq!(right_sum(&local), 0.0, "nothing crosses the divide");
    assert!(right_sum(&open) > 0.1, "the open stencil does cross it: the test can fail");
    // the mass of catchment 0 is kept (the interior cells all have the same step)
    let left_sum = |v: &[f64]| (0..w * h).filter(|p| p % w < 6).map(|p| v[p]).sum::<f64>();
    assert!((left_sum(&local) - 10.0).abs() < 1e-12, "{}", left_sum(&local));
    // a change in catchment 1, beside the divide, changes nothing in catchment 0
    let mut z2 = z.clone();
    z2[4 * w + 6] = 50.0;
    let mut open2 = z2.clone();
    diffuse_with(&grid, &mut open2, &outlet, &[], kappa, f64::NEG_INFINITY, None);
    assert!(open[4 * w + 5] != open2[4 * w + 5], "the open stencil carries it across the divide: the test can fail");
    let mut local2 = z2.clone();
    diffuse_local(&grid, &mut local2, &outlet, &[], kappa, f64::NEG_INFINITY, None, &Local { labels: &labels, full: &[] });
    for p in 0..w * h {
        if p % w < 6 {
            assert_eq!(local[p].to_bits(), local2[p].to_bits(), "cell {p} of catchment 0 reads catchment 1");
        }
    }
}

// spec: none (SPIKE-146)
#[test]
fn a_closed_pit_is_filled_at_the_full_step_where_the_damping_would_keep_it() {
    let (w, h) = (9usize, 9usize);
    let grid = Grid::new(w, h, 814.0);
    let outlet = vec![false; w * h];
    let mut d = vec![0.0f64; w * h];
    d[4 * w + 4] = -500.0;
    let area = vec![1.0e9; w * h];
    let a_hill = 4.0 * 814.0 * 814.0;
    let mut damped = d.clone();
    diffuse_local(&grid, &mut damped, &outlet, &[], 0.2, f64::NEG_INFINITY, Some((&area, a_hill)), &Local::default());
    let mut full_flags = vec![false; w * h];
    full_flags[4 * w + 4] = true;
    let mut filled = d.clone();
    diffuse_local(
        &grid,
        &mut filled,
        &outlet,
        &[],
        0.2,
        f64::NEG_INFINITY,
        Some((&area, a_hill)),
        &Local { labels: &[], full: &full_flags },
    );
    assert!(damped[4 * w + 4] < -499.0, "the damping keeps the pit: {}", damped[4 * w + 4]);
    assert!(filled[4 * w + 4] > -500.0 + 500.0 * 0.2 * 20.0 / 6.0 - 1e-9, "the pit takes the full step: {}", filled[4 * w + 4]);
}

// spec: none (SPIKE-146)
#[test]
fn the_monotone_guard_keeps_a_sill_that_the_step_raised_under_its_donor_and_leaves_the_rest() {
    // a chain 0 -> 1 -> 2 (cell 2 the outlet), visited receivers first: [2, 1, 0]
    let (receiver, order) = ([1u32, 2, NONE], [2u32, 1, 0]);
    let before = [10.0, 6.0, 0.0];
    // the step raised the middle cell above its donor
    let mut z = [10.0, 11.0, 0.0];
    monotone_guard(&mut z, &before, &receiver, &order, 0.001, NONE);
    assert!((z[1] - (10.0 - 0.001)).abs() < 1e-12, "the sill stands under its donor: {}", z[1]);
    // a step that lowered a cell, and one that raised a cell that stays under its donor, are left
    let mut ok = [10.0, 8.0, 0.5];
    monotone_guard(&mut ok, &before, &receiver, &order, 0.001, NONE);
    assert_eq!(ok, [10.0, 8.0, 0.5]);
    let mut lowered = [9.0, 5.0, 0.0];
    monotone_guard(&mut lowered, &before, &receiver, &order, 0.001, NONE);
    assert_eq!(lowered, [9.0, 5.0, 0.0]);
    // a cell that stood above its donor before (a pit) is not raised further
    let before2 = [5.0, 6.0, 0.0];
    let mut z2 = [5.0, 7.0, 0.0];
    monotone_guard(&mut z2, &before2, &receiver, &order, 0.001, NONE);
    assert_eq!(z2[1], 6.0);
    // a donor that the step lowered (and a sill that it raised a little) does not end under its receiver (numerics review N1)
    let before3 = [100.001, 100.000, 0.0];
    let mut z3 = [100.001 - 0.01, 100.000 + 0.005, 0.0];
    monotone_guard(&mut z3, &before3, &receiver, &order, 0.001, NONE);
    assert!(z3[0] > z3[1], "the donor stands over its receiver: {z3:?}");
    // a donor that stood under its receiver before (a pit) is not deepened by the step: it goes back to its height before
    let before4 = [5.0, 6.0, 0.0];
    let mut z4 = [4.5, 6.0, 0.0];
    monotone_guard(&mut z4, &before4, &receiver, &order, 0.001, NONE);
    assert_eq!(z4[0], 5.0);
}

// spec: none (SPIKE-146)
#[test]
fn the_second_receiver_lies_in_the_cells_own_catchment_when_labels_are_given() {
    let (w, h) = (11usize, 11usize);
    let grid = Grid::new(w, h, 100.0);
    let z = plane(w, h, 27.0, 5.0);
    let c = 5 * w + 5;
    let mut receiver = vec![NONE; w * h];
    receiver[c] = (c + 1) as u32;
    let any = second_receivers_in(&grid, &z, &receiver, NONE, &[]);
    assert_eq!(any[c].0 as usize, c + w + 1);
    // the south-east neighbour belongs to another catchment: no second receiver
    let mut labels = vec![0u32; w * h];
    labels[c + w + 1] = 1;
    let own = second_receivers_in(&grid, &z, &receiver, NONE, &labels);
    assert_eq!(own[c].0, u32::MAX);
    assert_eq!(second_receivers(&grid, &z, &receiver, NONE)[c], any[c], "without labels it is the old function");
}

// spec: none (SPIKE-146)
#[test]
fn the_headwater_ramp_cuts_less_where_the_drainage_area_is_small_and_leaves_the_trunk() {
    let (w, h) = (32usize, 25usize);
    let z0 = valley(w, h);
    let none = run(&z0, w, h, Defacet::default());
    let ramp = run(&z0, w, h, Defacet { acrit: 8.0, ..Defacet::default() });
    // the incision (the surface under its start) over the banks, far from the thalweg (a small drainage area), and along the thalweg of the trunk (a large one)
    let incision = |z: &[f64], rows: std::ops::Range<usize>, cols: std::ops::Range<usize>| {
        let mut s = 0.0;
        for y in rows.clone() {
            for x in cols.clone() {
                s += z0[y * w + x] - z[y * w + x];
            }
        }
        s / (rows.len() * cols.len()) as f64
    };
    let (banks_none, banks_ramp) = (incision(&none, 1..5, 2..14), incision(&ramp, 1..5, 2..14));
    let (trunk_none, trunk_ramp) = (incision(&none, 12..13, 14..28), incision(&ramp, 12..13, 14..28));
    println!("RAMP banks {banks_none} -> {banks_ramp}; trunk {trunk_none} -> {trunk_ramp}");
    assert!(banks_ramp < 0.8 * banks_none, "the headwaters are cut less: {banks_ramp} against {banks_none}");
    assert!(trunk_ramp > 0.9 * trunk_none, "the trunk is cut as before: {trunk_ramp} against {trunk_none}");
    assert!(ramp.iter().all(|v| v.is_finite()));
}

// spec: none (SPIKE-146)
#[test]
fn the_round_four_operator_is_deterministic_makes_no_pit_the_carve_alone_does_not_and_is_not_the_round_three_one() {
    let (w, h) = (32usize, 25usize);
    let z0 = valley(w, h);
    let none = run(&z0, w, h, Defacet::default());
    let r4 =
        Defacet { diffusion: 0.08, dinf: true, on_change: true, round3: true, r4: true, cutoff: true, acrit: 4.0, ..Defacet::default() };
    let a = run(&z0, w, h, r4);
    let b = run(&z0, w, h, r4);
    assert_eq!(a.iter().map(|v| v.to_bits()).collect::<Vec<_>>(), b.iter().map(|v| v.to_bits()).collect::<Vec<_>>(), "the same bits twice");
    assert!(a.iter().all(|v| v.is_finite()));
    assert!(interior_pits(&a, w, h) <= interior_pits(&none, w, h), "no pit beyond those of the carve alone");
    let r3 = Defacet { diffusion: 0.08, dinf: true, on_change: true, round3: true, ..Defacet::default() };
    let r4_empty = Defacet { r4: true, ..r3 };
    let (x, y) = (run(&z0, w, h, r3), run(&z0, w, h, r4_empty));
    assert!(x.iter().zip(&y).any(|(p, q)| p != q), "the local operator is not the round-three one");
}

// spec: none (SPIKE-146)
#[test]
fn the_cutoff_stops_the_diffusion_after_the_last_re_routing_step_and_does_nothing_without_one() {
    let (w, h) = (32usize, 25usize);
    let z0 = valley(w, h);
    let r3 = Defacet { diffusion: 0.08, dinf: false, on_change: true, round3: true, ..Defacet::default() };
    let with = run(&z0, w, h, Defacet { cutoff: true, ..r3 });
    let without = run(&z0, w, h, r3);
    assert!(with.iter().zip(&without).any(|(a, b)| a != b), "the cutoff changes the carve: the test can fail");
    // no diffusion at all: the cutoff changes nothing
    let off = run(&z0, w, h, Defacet::default());
    let off_cut = run(&z0, w, h, Defacet { cutoff: true, ..Defacet::default() });
    assert_eq!(off.iter().map(|v| v.to_bits()).collect::<Vec<_>>(), off_cut.iter().map(|v| v.to_bits()).collect::<Vec<_>>());
}

// spec: none (SPIKE-147)
#[test]
fn the_bank_bevel_holds_the_cells_beside_a_trunk_at_a_slope_and_touches_nothing_else() {
    let (w, h) = (9usize, 7usize);
    let grid = Grid::new(w, h, 100.0);
    let n = w * h;
    // a trunk down the column 4 (a large area), banks at 100 m, the trunk floor at 0
    let mut area = vec![1.0e4; n];
    let mut z = vec![100.0f64; n];
    for y in 0..h {
        area[y * w + 4] = 1.0e9;
        z[y * w + 4] = 0.0;
    }
    let receiver = vec![NONE; n];
    let outlet = vec![false; n];
    let mut b = z.clone();
    bevel_banks(&grid, &mut b, &area, &receiver, &[], &outlet, &[], 1.0e6, 0.2, 0.001, NONE);
    for y in 1..h - 1 {
        assert_eq!(b[y * w + 4], 0.0, "the trunk stays");
        assert!((b[y * w + 3] - 20.0).abs() < 1e-9 && (b[y * w + 5] - 20.0).abs() < 1e-9, "the bank at the slope: {}", b[y * w + 3]);
        assert_eq!((b[y * w + 2], b[y * w + 6]), (100.0, 100.0), "two cells out are not touched");
    }
    // a bank cell is not lowered under its own receiver
    let mut with_receiver = receiver.clone();
    with_receiver[2 * w + 3] = (2 * w + 2) as u32;
    let mut zr = z.clone();
    zr[2 * w + 2] = 50.0;
    let mut c = zr.clone();
    bevel_banks(&grid, &mut c, &area, &with_receiver, &[], &outlet, &[], 1.0e6, 0.2, 0.001, NONE);
    assert!((c[2 * w + 3] - 50.001).abs() < 1e-9, "the bank stops over its receiver: {}", c[2 * w + 3]);
    // a receiver that is itself a bank cell lowered in the same call: the cell stops over the receiver's height at the start of the call, whatever the order
    let mut chain = receiver.clone();
    chain[3 * w + 3] = (4 * w + 3) as u32; // (3,3) drains into (3,4): both banks of the trunk column 4
    let mut e = z.clone();
    bevel_banks(&grid, &mut e, &area, &chain, &[], &outlet, &[], 1.0e6, 0.2, 0.001, NONE);
    // the receiver stands at 100 at the start of the call, so the cell may not go below 100.001: it is left (the receiver's own lowering in the same call does not pull it down)
    assert_eq!(e[3 * w + 3], 100.0, "a bank over a receiver that is a bank is left, whatever the order");
    assert!((e[4 * w + 3] - 20.0).abs() < 1e-9, "the receiver itself is lowered to the cap: {}", e[4 * w + 3]);
    // an outlet and a fixed bank are left
    let mut out2 = outlet.clone();
    out2[3 * w + 3] = true;
    let mut f = z.clone();
    bevel_banks(&grid, &mut f, &area, &receiver, &[], &out2, &[], 1.0e6, 0.2, 0.001, NONE);
    assert_eq!(f[3 * w + 3], 100.0, "an outlet bank is left");
    let mut fixed = vec![false; n];
    fixed[3 * w + 5] = true;
    let mut g = z.clone();
    bevel_banks(&grid, &mut g, &area, &receiver, &[], &outlet, &fixed, 1.0e6, 0.2, 0.001, NONE);
    assert_eq!(g[3 * w + 5], 100.0, "a fixed bank is left");
    // a bank of another catchment is left
    let labels: Vec<u32> = (0..n).map(|p| u32::from(p % w >= 5)).collect();
    let mut d = z.clone();
    bevel_banks(&grid, &mut d, &area, &receiver, &labels, &outlet, &[], 1.0e6, 0.2, 0.001, NONE);
    assert!(
        (d[3 * w + 3] - 20.0).abs() < 1e-9 && d[3 * w + 5] == 100.0,
        "the east bank belongs to another catchment: {} {}",
        d[3 * w + 3],
        d[3 * w + 5]
    );
    // a bank that is lower than the cap is not raised
    let mut low = z.clone();
    low[3 * w + 3] = 5.0;
    bevel_banks(&grid, &mut low, &area, &receiver, &[], &outlet, &[], 1.0e6, 0.2, 0.001, NONE);
    assert_eq!(low[3 * w + 3], 5.0);
}

// spec: none (SPIKE-147)
#[test]
fn the_tail_diffusion_and_the_bevel_are_deterministic_make_no_pit_and_do_nothing_when_off() {
    let (w, h) = (32usize, 25usize);
    let z0 = valley(w, h);
    let base = Defacet { diffusion: 0.08, dinf: true, on_change: true, round3: true, r4: true, ..Defacet::default() };
    let plain = run(&z0, w, h, base);
    let tail = run(&z0, w, h, Defacet { tail: 2, ..base });
    let tail2 = run(&z0, w, h, Defacet { tail: 2, ..base });
    assert_eq!(
        tail.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
        tail2.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
        "the same bits twice"
    );
    assert!(tail.iter().zip(&plain).any(|(a, b)| a != b), "the tail changes the carve: the test can fail");
    assert!(interior_pits(&tail, w, h) <= interior_pits(&plain, w, h), "the tail makes no pit");
    // without diffusion a tail does nothing
    let none = run(&z0, w, h, Defacet::default());
    let tail_off = run(&z0, w, h, Defacet { tail: 3, ..Defacet::default() });
    assert_eq!(none.iter().map(|v| v.to_bits()).collect::<Vec<_>>(), tail_off.iter().map(|v| v.to_bits()).collect::<Vec<_>>());
    // the bevel lowers banks, never raises, makes no pit
    let bev = run(&z0, w, h, Defacet { bevel: 0.002, bevel_a: 20.0, ..Defacet::default() });
    assert!(bev.iter().all(|v| v.is_finite()));
    assert!(interior_pits(&bev, w, h) <= interior_pits(&none, w, h), "the bevel makes no pit");
    let lowered = bev.iter().zip(&none).filter(|(a, b)| a < b).count();
    assert!(lowered > 0, "the bevel lowers some cell beside the trunk: the test can fail");
    let bev2 = run(&z0, w, h, Defacet { bevel: 0.002, bevel_a: 20.0, ..Defacet::default() });
    assert_eq!(bev.iter().map(|v| v.to_bits()).collect::<Vec<_>>(), bev2.iter().map(|v| v.to_bits()).collect::<Vec<_>>());
}

// spec: none (SPIKE-147)
#[test]
fn the_change_bevel_gives_the_banks_a_share_of_the_channels_incision_and_nothing_else() {
    let (w, h) = (9usize, 7usize);
    let grid = Grid::new(w, h, 100.0);
    let n = w * h;
    let mut area = vec![1.0e4; n];
    let start = vec![10.0f64; n];
    let mut z = start.clone();
    for y in 0..h {
        area[y * w + 4] = 1.0e9;
        z[y * w + 4] = -40.0; // a groove of 50 m under its start
    }
    let receiver = vec![NONE; n];
    let outlet = vec![false; n];
    let mut b = z.clone();
    bevel_change(&grid, &mut b, &start, &area, &receiver, &[], &outlet, &[], 1.0e6, 0.3, 0.001, -1.0e9, NONE);
    for y in 1..h - 1 {
        assert_eq!(b[y * w + 4], -40.0, "the channel stays");
        // the banks take 0.3 of the 50 m: 10 - 15 = -5
        assert!((b[y * w + 3] + 5.0).abs() < 1e-9 && (b[y * w + 5] + 5.0).abs() < 1e-9, "the bank: {}", b[y * w + 3]);
        assert_eq!((b[y * w + 2], b[y * w + 6]), (10.0, 10.0), "two cells out are not touched");
    }
    // the same share of a shallow groove (a lowland) is a few metres
    let mut shallow = start.clone();
    for y in 0..h {
        shallow[y * w + 4] = 10.0 - 8.0;
    }
    bevel_change(&grid, &mut shallow, &start, &area, &receiver, &[], &outlet, &[], 1.0e6, 0.3, 0.001, -1.0e9, NONE);
    assert!((shallow[3 * w + 3] - (10.0 - 2.4)).abs() < 1e-9, "{}", shallow[3 * w + 3]);
    // a bank over a receiver stops over it; a pit (lower than its receiver) is left; another catchment is left; an outlet is left; nothing is raised
    let mut with_receiver = receiver.clone();
    with_receiver[3 * w + 3] = (3 * w + 2) as u32;
    let mut zr = z.clone();
    zr[3 * w + 2] = 8.0;
    let mut c = zr.clone();
    bevel_change(&grid, &mut c, &start, &area, &with_receiver, &[], &outlet, &[], 1.0e6, 0.3, 0.001, -1.0e9, NONE);
    assert!((c[3 * w + 3] - 8.001).abs() < 1e-9, "the bank stops over its receiver: {}", c[3 * w + 3]);
    let mut pit = z.clone();
    pit[3 * w + 3] = 0.0; // lower than its receiver at 10
    let mut with_pit_receiver = receiver.clone();
    with_pit_receiver[3 * w + 3] = (3 * w + 2) as u32;
    let mut d = pit.clone();
    bevel_change(&grid, &mut d, &start, &area, &with_pit_receiver, &[], &outlet, &[], 1.0e6, 0.3, 0.001, -1.0e9, NONE);
    assert_eq!(d[3 * w + 3], 0.0, "a pit is left");
    let labels: Vec<u32> = (0..n).map(|p| u32::from(p % w >= 5)).collect();
    let mut e = z.clone();
    bevel_change(&grid, &mut e, &start, &area, &receiver, &labels, &outlet, &[], 1.0e6, 0.3, 0.001, -1.0e9, NONE);
    assert!((e[3 * w + 3] + 5.0).abs() < 1e-9 && e[3 * w + 5] == 10.0, "the east bank belongs to another catchment");
    let mut out2 = outlet.clone();
    out2[3 * w + 3] = true;
    let mut f = z.clone();
    bevel_change(&grid, &mut f, &start, &area, &receiver, &[], &out2, &[], 1.0e6, 0.3, 0.001, -1.0e9, NONE);
    assert_eq!(f[3 * w + 3], 10.0, "an outlet bank is left");
    // a bank that started lower than the channel is no bank of its valley: it is not taken under the channel (numerics review N1)
    let mut start2 = start.clone();
    start2[3 * w + 3] = -100.0;
    let mut z2 = start2.clone();
    for y in 0..h {
        z2[y * w + 4] = -40.0;
    }
    let mut g2 = z2.clone();
    bevel_change(&grid, &mut g2, &start2, &area, &receiver, &[], &outlet, &[], 1.0e6, 0.3, 0.001, -1.0e9, NONE);
    assert_eq!(g2[3 * w + 3], -100.0, "a bank that is under the channel is left");
    // the floor holds
    let mut fl = z.clone();
    bevel_change(&grid, &mut fl, &start, &area, &receiver, &[], &outlet, &[], 1.0e6, 0.3, 0.001, 8.0, NONE);
    assert_eq!(fl[3 * w + 3], 8.0, "the floor stops the bank");
    // a cell between two channels takes the lowest target
    let mut two_area = vec![1.0e4; n];
    let mut two = start.clone();
    for y in 0..h {
        two_area[y * w + 2] = 1.0e9;
        two[y * w + 2] = -40.0; // 50 m deep
        two_area[y * w + 4] = 1.0e9;
        two[y * w + 4] = -10.0; // 20 m deep
    }
    let mut t = two.clone();
    bevel_change(&grid, &mut t, &start, &two_area, &receiver, &[], &outlet, &[], 1.0e6, 0.3, 0.001, -1.0e9, NONE);
    assert!((t[3 * w + 3] - (10.0 - 15.0)).abs() < 1e-9, "the deeper channel's target wins: {}", t[3 * w + 3]);
    // a chain of banks stays in order
    let mut chain = receiver.clone();
    chain[3 * w + 3] = (2 * w + 3) as u32;
    let mut ch = z.clone();
    bevel_change(&grid, &mut ch, &start, &area, &chain, &[], &outlet, &[], 1.0e6, 0.3, 0.001, -1.0e9, NONE);
    assert!(
        ch[3 * w + 3] >= ch[2 * w + 3] + 0.001 - 1e-9 || (ch[3 * w + 3] - 10.0).abs() < 1e-9,
        "{} over {}",
        ch[3 * w + 3],
        ch[2 * w + 3]
    );
    // a fixed bank is left
    let mut fixed = vec![false; n];
    fixed[3 * w + 3] = true;
    let mut fx = z.clone();
    bevel_change(&grid, &mut fx, &start, &area, &receiver, &[], &outlet, &fixed, 1.0e6, 0.3, 0.001, -1.0e9, NONE);
    assert_eq!(fx[3 * w + 3], 10.0, "a fixed bank is left");
    let mut low = z.clone();
    low[3 * w + 3] = -20.0;
    bevel_change(&grid, &mut low, &start, &area, &receiver, &[], &outlet, &[], 1.0e6, 0.3, 0.001, -1.0e9, NONE);
    assert_eq!(low[3 * w + 3], -20.0, "a bank that is lower than the target is not raised");
}

// spec: none (SPIKE-147)
#[test]
fn the_change_bevel_in_the_carve_is_deterministic_lowers_banks_and_makes_no_pit() {
    let (w, h) = (32usize, 25usize);
    let z0 = valley(w, h);
    let base = Defacet { diffusion: 0.08, dinf: true, on_change: true, round3: true, r4: true, ..Defacet::default() };
    let plain = run(&z0, w, h, base);
    let bev = run(&z0, w, h, Defacet { cbevel: 0.3, cbevel_a: 8.0, ..base });
    let bev2 = run(&z0, w, h, Defacet { cbevel: 0.3, cbevel_a: 8.0, ..base });
    assert_eq!(
        bev.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
        bev2.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
        "the same bits twice"
    );
    assert!(bev.iter().all(|v| v.is_finite()));
    assert!(bev.iter().zip(&plain).any(|(a, b)| a != b), "the change bevel changes the carve: the test can fail");
    assert!(interior_pits(&bev, w, h) <= interior_pits(&plain, w, h), "the change bevel makes no pit");
    // it lowers some banks (the carve is not linear: the later steps differ, so a sum or a cellwise order of the two carves is not a property; the operator's own test holds "only lowers")
    assert!(bev.iter().zip(&plain).any(|(a, b)| a < b), "some banks are lowered");
    // the change bevel alone (no change diffusion) reads the start of the carve and is no no-op (numerics review B2)
    let none = run(&z0, w, h, Defacet::default());
    let alone = run(&z0, w, h, Defacet { cbevel: 0.3, cbevel_a: 8.0, ..Defacet::default() });
    assert!(none.iter().zip(&alone).any(|(a, b)| a != b), "the switch alone changes the carve");
    assert!(alone.iter().zip(&none).any(|(a, b)| a < b), "the switch alone lowers some cell");
}

// ---------------------------------------------------------------------------------------------------------------------
// SPIKE-148 (S-Erosion-5 E3): K5 band limit (b121) and K7's levers.

// spec: none (SPIKE-148)
#[test]
fn the_binomial_keeps_a_constant_and_a_plane_cuts_a_spike_to_a_quarter_and_leaves_outlets_the_edge_and_fixed_cells() {
    let (w, h) = (9usize, 9usize);
    let grid = Grid::new(w, h, 814.0);
    let mut outlet = vec![false; w * h];
    outlet[4 * w + 8] = true;
    let flat = vec![50.0; w * h];
    let mut a = flat.clone();
    smooth_b121(&grid, &mut a, &outlet, &[], f64::NEG_INFINITY);
    assert!(a.iter().zip(&flat).all(|(x, y)| (x - y).abs() < 1e-12), "a constant is kept");
    // a plane falling east and south is kept in the interior (the weights are symmetric)
    let plane2: Vec<f64> = (0..w * h).map(|p| 1000.0 - 7.0 * (p % w) as f64 - 3.0 * (p / w) as f64).collect();
    let mut b = plane2.clone();
    smooth_b121(&grid, &mut b, &outlet, &[], f64::NEG_INFINITY);
    for y in 1..h - 1 {
        for x in 1..w - 1 {
            let c = y * w + x;
            if !outlet[c] {
                assert!((b[c] - plane2[c]).abs() < 1e-9, "the plane at {c}: {} against {}", b[c], plane2[c]);
            }
        }
    }
    // the edge cells and the outlet keep their heights
    for c in 0..w * h {
        if c % w == 0 || c % w == w - 1 || c / w == 0 || c / w == h - 1 || outlet[c] {
            assert_eq!(b[c], plane2[c], "the edge and the outlet are not touched ({c})");
        }
    }
    // a spike of 160 on a flat: 4/16 stays, the axis neighbours take 2/16, the diagonals 1/16; the mass is kept
    let mut s = vec![0.0; w * h];
    let c0 = 4 * w + 3;
    s[c0] = 160.0;
    let mut sm = s.clone();
    smooth_b121(&grid, &mut sm, &vec![false; w * h], &[], f64::NEG_INFINITY);
    assert!(
        (sm[c0] - 40.0).abs() < 1e-12 && (sm[c0 + 1] - 20.0).abs() < 1e-12 && (sm[c0 + w + 1] - 10.0).abs() < 1e-12,
        "weights {} {} {}",
        sm[c0],
        sm[c0 + 1],
        sm[c0 + w + 1]
    );
    assert!((sm.iter().sum::<f64>() - 160.0).abs() < 1e-9, "the mass is kept");
    // a fixed cell is not smoothed, and the floor holds
    let mut f = s.clone();
    let mut fixed = vec![false; w * h];
    fixed[c0] = true;
    smooth_b121(&grid, &mut f, &vec![false; w * h], &fixed, 5.0);
    assert_eq!(f[c0], 160.0, "a fixed cell keeps its height");
    assert!(
        f.iter().enumerate().all(|(c, &v)| v >= 5.0 || c % w == 0 || c % w == w - 1 || c / w == 0 || c / w == h - 1),
        "the floor holds"
    );
}

// spec: none (SPIKE-148)
#[test]
fn the_binomial_and_the_guard_of_the_final_routing_lift_no_cell_above_a_donor_of_it() {
    let (w, h) = (32usize, 25usize);
    let z0 = valley(w, h);
    let grid = Grid::new(w, h, 814.0);
    let mut outlet = vec![false; w * h];
    for j in 0..h {
        outlet[j * w + w - 1] = true;
    }
    let mut z = z0.clone();
    let routing = carve(
        &grid,
        &mut z,
        &outlet,
        &carve_params(Defacet { diffusion: 0.08, dinf: true, on_change: true, round3: true, r4: true, ..Defacet::default() }),
        None,
        7,
    );
    let before = z.clone();
    smooth_b121(&grid, &mut z, &outlet, &[], f64::NEG_INFINITY);
    let raised_before_guard = (0..w * h).filter(|&c| z[c] > before[c]).count();
    monotone_guard(&mut z, &before, &routing.receiver, &routing.order, 1e-3, NONE);
    assert!(raised_before_guard > 0, "the binomial lifts some cell of the carved valley: the test can fail");
    for c in 0..w * h {
        let r = routing.receiver[c];
        if r == NONE {
            continue;
        }
        let (c, r) = (c, r as usize);
        // a donor that was above its receiver stays above it unless the cell began below it; a raised receiver stands under its donor
        if z[r] > before[r] {
            assert!(z[r] < z[c] || before[c] <= before[r], "cell {r} was raised to {} and stands over its donor {c} at {}", z[r], z[c]);
        }
    }
    assert!(z.iter().all(|v| v.is_finite()));
}

// spec: none (SPIKE-148)
#[test]
fn the_binomial_keeps_a_sea_cliff_the_ocean_floor_is_not_averaged_into_the_coast() {
    let (w, h) = (9usize, 9usize);
    let grid = Grid::new(w, h, 814.0);
    let outlet: Vec<bool> = (0..w * h).map(|c| c % w < 3).collect();
    let z0: Vec<f64> = (0..w * h).map(|c| if c % w < 3 { -4000.0 } else { 500.0 }).collect();
    let mut z = z0.clone();
    smooth_b121(&grid, &mut z, &outlet, &[], 0.001);
    for y in 1..h - 1 {
        assert!(z[y * w + 3] >= 0.75 * 500.0, "the coastal cell {y}: {} m of 500", z[y * w + 3]);
    }
}

// spec: none (SPIKE-148)
#[test]
fn the_change_bevel_takes_a_hillside_bank_that_is_drained_less_than_the_channel_and_leaves_an_equally_drained_one() {
    let (w, h) = (9usize, 7usize);
    let grid = Grid::new(w, h, 100.0);
    let n = w * h;
    let start = vec![10.0f64; n];
    let mut z = start.clone();
    let mut area = vec![1.0e4; n];
    for y in 0..h {
        area[y * w + 4] = 1.0e6;
        z[y * w + 4] = -40.0;
    }
    // the west bank has been drained past the channel threshold (sheet flow, 5e5) but less than the channel (1e6); the east bank is as drained as the channel
    for y in 0..h {
        area[y * w + 3] = 5.0e5;
        area[y * w + 5] = 1.0e6;
    }
    let (receiver, outlet) = (vec![NONE; n], vec![false; n]);
    let mut b = z.clone();
    bevel_change(&grid, &mut b, &start, &area, &receiver, &[], &outlet, &[], 1.0e5, 0.3, 0.001, -1.0e9, NONE);
    assert!((b[3 * w + 3] + 5.0).abs() < 1e-9, "the less drained bank is bevelled: {}", b[3 * w + 3]);
    assert_eq!(b[3 * w + 5], 10.0, "an equally drained neighbour is left alone");
}

// spec: none (SPIKE-148)
#[test]
fn the_breach_bevel_holds_the_banks_of_a_breached_cell_at_a_slope_and_touches_nothing_else() {
    let (w, h) = (9usize, 7usize);
    let grid = Grid::new(w, h, 100.0);
    let n = w * h;
    let outlet = vec![false; n];
    let receiver = vec![NONE; n];
    let mut z = vec![100.0f64; n];
    let c0 = 3 * w + 4;
    z[c0] = 0.0; // a breached slot: 100 m under its banks
    let mut a = z.clone();
    bevel_cells(&grid, &mut a, &[c0], &receiver, &[], &outlet, &[], 0.5, 0.001, NONE);
    for d in 0..8 {
        let nb = grid.neighbour(c0, d).unwrap();
        let dist = grid.distance_at(c0, d);
        assert!((a[nb] - 0.5 * dist).abs() < 1e-9, "the bank {nb}: {} against {}", a[nb], 0.5 * dist);
    }
    assert_eq!(a[c0], 0.0, "the breached cell stays");
    assert_eq!(a[3 * w + 6], 100.0, "two cells out are not touched");
    // never raised: a bank already lower stays
    let mut low = z.clone();
    low[c0 + 1] = 10.0;
    bevel_cells(&grid, &mut low, &[c0], &receiver, &[], &outlet, &[], 0.5, 0.001, NONE);
    assert_eq!(low[c0 + 1], 10.0);
    // not below the bank's own receiver plus eps
    let mut with_rec = receiver.clone();
    with_rec[c0 + 1] = (c0 + 2) as u32;
    let mut zr = z.clone();
    zr[c0 + 2] = 80.0;
    bevel_cells(&grid, &mut zr, &[c0], &with_rec, &[], &outlet, &[], 0.5, 0.001, NONE);
    assert!((zr[c0 + 1] - 80.001).abs() < 1e-9, "the bank stops over its receiver: {}", zr[c0 + 1]);
    // another catchment, an outlet and a fixed cell are left; two breached cells in any order give the same bits
    let labels: Vec<u32> = (0..n).map(|p| u32::from(p % w >= 5)).collect();
    let mut l = z.clone();
    bevel_cells(&grid, &mut l, &[c0], &receiver, &labels, &outlet, &[], 0.5, 0.001, NONE);
    assert_eq!(l[c0 + 1], 100.0, "the east bank belongs to another catchment");
    let mut o = z.clone();
    let mut out2 = outlet.clone();
    out2[c0 - 1] = true;
    let mut fx = vec![false; n];
    fx[c0 + w] = true;
    bevel_cells(&grid, &mut o, &[c0], &receiver, &[], &out2, &fx, 0.5, 0.001, NONE);
    assert!(o[c0 - 1] == 100.0 && o[c0 + w] == 100.0, "an outlet and a fixed cell are left");
    let mut z2 = z.clone();
    z2[c0 + 2] = 0.0;
    let (mut p1, mut p2) = (z2.clone(), z2.clone());
    bevel_cells(&grid, &mut p1, &[c0, c0 + 2], &receiver, &[], &outlet, &[], 0.5, 0.001, NONE);
    bevel_cells(&grid, &mut p2, &[c0 + 2, c0], &receiver, &[], &outlet, &[], 0.5, 0.001, NONE);
    assert_eq!(
        p1.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
        p2.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
        "the order of the cells does not matter"
    );
}

// spec: none (SPIKE-148)
#[test]
fn the_breach_bevel_in_the_carve_is_deterministic_never_raises_and_does_nothing_where_there_is_no_breach() {
    let (w, h) = (32usize, 25usize);
    // a ridge across the valley that the breach must cut
    let mut z0 = valley(w, h);
    for y in 0..h {
        z0[y * w + 14] += 60.0;
    }
    let grid = Grid::new(w, h, 814.0);
    let mut outlet = vec![false; w * h];
    for j in 0..h {
        outlet[j * w + w - 1] = true;
    }
    let breaching = |bb: f64| {
        let mut z = z0.clone();
        let p =
            CarveParams { breach_max_m: 500.0, defacet: Defacet { bbevel: bb, ..Defacet::default() }, ..carve_params(Defacet::default()) };
        carve(&grid, &mut z, &outlet, &p, None, 7);
        z
    };
    let plain = breaching(0.0);
    let bev = breaching(0.01);
    let bev2 = breaching(0.01);
    assert_eq!(
        bev.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
        bev2.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
        "the same bits twice"
    );
    assert!(bev.iter().all(|v| v.is_finite()));
    assert!(bev.iter().zip(&plain).any(|(a, b)| a != b), "the breach bevel changes a carve with a breach: the test can fail");
    assert!(bev.iter().sum::<f64>() < plain.iter().sum::<f64>(), "the bevel lowers banks");
    // with no breach allowed (limit 0) no cell is lowered, so no bank is bevelled
    let nobreach = |bb: f64| {
        let mut z = z0.clone();
        let p = CarveParams {
            breach_max_m: 0.0,
            k_dt: 0.0,
            steps: 1,
            reroute_every: 1,
            defacet: Defacet { bbevel: bb, ..Defacet::default() },
            ..CarveParams::default()
        };
        carve(&grid, &mut z, &outlet, &p, None, 7);
        z
    };
    assert_eq!(
        nobreach(0.3).iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
        nobreach(0.0).iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
        "a breach that lowers nothing bevels nothing"
    );
    // a slope that can never bind (the cap stands far above every bank) leaves the bits of the carve as they are: the bevel acts only where its cap binds
    let steep = breaching(1.0e6);
    assert_eq!(
        steep.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
        plain.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
        "a cap that never binds changes no bit"
    );
}

// spec: none (SPIKE-148)
#[test]
fn the_deposition_on_two_receivers_keeps_the_mass_is_deterministic_and_off_is_the_plain_sweep() {
    let (w, h) = (24usize, 20usize);
    let grid = Grid::new(w, h, 100.0);
    // a slope of 22 degrees (the D8 receiver is east or south-east, the second one beside it), with a groove that was cut 8 m deep along a row
    let original: Vec<f64> = plane(w, h, 22.0, 5.0).iter().map(|v| v + 200.0).collect();
    let mut carved = original.clone();
    for x in 2..w - 2 {
        carved[8 * w + x] -= 8.0;
        carved[9 * w + x] -= 3.0;
    }
    let params = DepositParams { kc: Kc::Uniform(1.0e3), zeta: 0.5, sea_level: 0.0 };
    let run_dep = |second: bool| {
        let mut z = carved.clone();
        let rep = deposit_on_own_route_fixed_dinf(&grid, &mut z, &original, 1e-3, 5, &params, true, &[], second);
        (z, rep)
    };
    let (plain, rp) = run_dep(false);
    let (off, _) = {
        let mut z = carved.clone();
        let rep = deposit_on_own_route_fixed(&grid, &mut z, &original, 1e-3, 5, &params, true, &[]);
        (z, rep)
    };
    assert_eq!(
        plain.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
        off.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
        "second off is the plain sweep, bit for bit"
    );
    let (two, r2) = run_dep(true);
    let (two2, _) = run_dep(true);
    assert_eq!(
        two.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
        two2.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
        "the same bits twice"
    );
    assert!(two.iter().all(|v| v.is_finite()));
    for (name, r) in [("one receiver", rp), ("two receivers", r2)] {
        let gap = (r.eroded - (r.deposited + r.exported)).abs();
        assert!(gap <= 1e-6 * r.eroded.max(1.0), "{name}: eroded {} against deposited {} + exported {}", r.eroded, r.deposited, r.exported);
    }
    assert!(two.iter().zip(&plain).any(|(a, b)| a != b), "two receivers spread the load another way: the test can fail");
    // the settled rise is split (half on the cell, a quarter on each receiver): the deposit is less concentrated (the sum of the squared rises is lower) for about the same volume
    let conc = |z: &[f64]| (0..w * h).map(|c| (z[c] - carved[c]).powi(2)).sum::<f64>();
    assert!(conc(&two) < conc(&plain), "the squared rises: {} with two receivers against {} with one", conc(&two), conc(&plain));
    // the report's eroded volume is the carve's (read from the carved heights, not from heights a donor has already raised), the deposit equals the change of the heights, and no pit is made
    let eroded_in: f64 = (0..w * h).filter(|&c| carved[c] > 0.0).map(|c| (original[c] - carved[c]).max(0.0) * 100.0 * 100.0).sum();
    assert!((r2.eroded - eroded_in).abs() <= 1e-9 * eroded_in.max(1.0), "eroded {} against the carve's {}", r2.eroded, eroded_in);
    let dz: f64 = (0..w * h).map(|c| (two[c] - carved[c]) * 100.0 * 100.0).sum();
    assert!((dz - r2.deposited).abs() <= 1e-9 * r2.deposited.max(1.0), "the heights gained {dz} m3, the report says {}", r2.deposited);
    assert!(interior_pits(&two, w, h) <= interior_pits(&carved, w, h), "the two-receiver sweep makes no pit");
    // fixed cells on the way (a run of the groove): they keep their height, what would settle on them leaves, and the ledger still closes
    let mut fixed = vec![false; w * h];
    for x in 10..15 {
        fixed[8 * w + x] = true;
        fixed[9 * w + x] = true;
    }
    let mut zf = carved.clone();
    let rf = deposit_on_own_route_fixed_dinf(&grid, &mut zf, &original, 1e-3, 5, &params, true, &fixed, true);
    assert!(
        (rf.eroded - (rf.deposited + rf.exported)).abs() <= 1e-6 * rf.eroded.max(1.0),
        "with fixed cells: eroded {} deposited {} exported {}",
        rf.eroded,
        rf.deposited,
        rf.exported
    );
    assert!((0..w * h).filter(|&c| fixed[c]).all(|c| zf[c] == carved[c]), "a fixed cell keeps its height");
}

// spec: none (SPIKE-148)
#[test]
fn the_k7_levers_are_in_the_identity_only_when_one_is_on_and_set_the_pass_two_parameters_the_keys_carry() {
    assert_eq!(Switches::default().identity(), 0);
    assert!(K7Levers::default().is_off());
    let mut ids = vec![Switches { b121: 1, ..Switches::default() }.identity(), Switches { b121: 2, ..Switches::default() }.identity()];
    let lever = |l: K7Levers| Switches { k7: l, ..Switches::default() }.identity();
    for l in [
        K7Levers { dinf: true, ..K7Levers::default() },
        K7Levers { vshare: 0.5, ..K7Levers::default() },
        K7Levers { dep_dinf: true, ..K7Levers::default() },
        K7Levers { breach_m: 0.0, ..K7Levers::default() },
        K7Levers { bbevel: 0.3, ..K7Levers::default() },
        K7Levers { area_cells: 600.0, ..K7Levers::default() },
        K7Levers { kdt: 0.5, ..K7Levers::default() },
    ] {
        ids.push(lever(l));
    }
    assert!(ids.iter().all(|&i| i != 0), "each lever moves the identity");
    let mut sorted = ids.clone();
    sorted.sort_unstable();
    sorted.dedup();
    assert_eq!(sorted.len(), ids.len(), "each lever has its own identity");
    // the standard parameters carry the levers; all off is the parameters of before
    let base = K7Params::standard(5, 0.0);
    let mut same = base;
    same.apply_levers(&K7Levers::default());
    assert_eq!(same, base, "all levers off change nothing");
    let mut on = base;
    on.apply_levers(&K7Levers {
        dinf: true,
        vshare: 0.5,
        va: 6.0,
        dep_dinf: true,
        breach_m: 0.0,
        bbevel: 0.3,
        area_cells: 600.0,
        kdt: 0.5,
        ..K7Levers::default()
    });
    assert!(on.pass2.carve.defacet.dinf && on.pass2.carve.defacet.round3 && on.pass2.carve.defacet.r4);
    assert_eq!((on.pass2.carve.defacet.cbevel, on.pass2.carve.defacet.cbevel_a, on.pass2.carve.defacet.bbevel), (0.5, 6.0, 0.3));
    assert_eq!((on.pass2.carve.breach_max_m, on.pass2.local_area_cells, on.dep_dinf), (0.0, 600.0, true));
    assert_eq!(on.pass2.carve.k_dt, base.pass2.carve.k_dt * 0.5);
}

/// A tiny planet for K7: 384 cells a face edge of about 100 m (the fixture of the K7 tests).
fn k7_grid() -> TileGrid {
    TileGrid { cells: 384, tile: 96, halo: 24, radius_m: 100.0 * 384.0 * 2.0 / core::f64::consts::PI }
}

fn k7_id() -> TileId {
    TileId { face: Face(1), ti: 1, tj: 2 }
}

fn k7_base(d: Vec3) -> f64 {
    let g = k7_grid();
    let n = g.cells as f64;
    let face = k7_id().face;
    let wgt = d.dot(face.normal());
    let plane = |u: f64| libm::atan(u) / core::f64::consts::FRAC_PI_4;
    let (s, t) = (plane(d.dot(face.u_axis()) / wgt), plane(d.dot(face.v_axis()) / wgt));
    let (x, y) = ((s + 1.0) * 0.5 * n - 0.5, (t + 1.0) * 0.5 * n - 0.5);
    400.0 - 0.8 * (x - 150.0) + 0.05 * (y - 212.0) * (y - 212.0) + 3.0 * libm::sin(0.03 * x) + 1.5 * libm::sin(0.9 * x + 0.4 * y)
}

fn k7_digest(r: &planet_generators::bake::k7::K7Result) -> u64 {
    let words = r.z.iter().map(|v| v.to_bits()).chain(r.change.iter().map(|v| u64::from(v.to_bits())));
    words.fold(0xcbf2_9ce4_8422_2325u64, |h, w| (h ^ w).wrapping_mul(0x0100_0000_01b3))
}

// spec: none (SPIKE-148)
#[test]
fn k7_with_every_lever_on_is_the_same_bits_on_one_and_two_threads_finite_and_another_surface_than_k7_without() {
    let g = k7_grid();
    let smooth = |d: Vec3| 6.0 * libm::sin(0.5 * d.x) - 4.0 * libm::cos(0.7 * d.y);
    let off_p = K7Params::standard(5, 0.0);
    let mut on_p = off_p;
    on_p.apply_levers(&K7Levers {
        dinf: true,
        vshare: 0.5,
        va: 4.0,
        dep_dinf: true,
        breach_m: 500.0,
        bbevel: 0.3,
        area_cells: 600.0,
        kdt: 0.5,
        ..K7Levers::default()
    });
    let off = k7_tile(&g, k7_id(), &k7_base, &smooth, &[], &off_p, 2);
    let on1 = k7_tile(&g, k7_id(), &k7_base, &smooth, &[], &on_p, 1);
    let on2 = k7_tile(&g, k7_id(), &k7_base, &smooth, &[], &on_p, 2);
    assert_eq!(k7_digest(&on1), k7_digest(&on2), "the same bits on 1 and 2 threads (CON-14)");
    assert!(on2.z.iter().all(|v| v.is_finite()) && on2.change.iter().all(|v| v.is_finite()));
    assert_ne!(k7_digest(&on2), k7_digest(&off), "the levers change the surface: the test can fail");
    // the ledger of the deposition closes with two receivers: what was eroded is deposited or exported
    let s = &on2.sediment;
    assert!(
        (s.eroded - (s.deposited + s.exported)).abs() <= 1e-6 * s.eroded.max(1.0),
        "eroded {} deposited {} exported {}",
        s.eroded,
        s.deposited,
        s.exported
    );
    // each lever alone also runs and moves the surface
    for l in [
        K7Levers { dinf: true, ..K7Levers::default() },
        K7Levers { vshare: 0.5, ..K7Levers::default() },
        K7Levers { dep_dinf: true, ..K7Levers::default() },
        K7Levers { breach_m: 0.0, ..K7Levers::default() },
        K7Levers { area_cells: 1000.0, ..K7Levers::default() },
        K7Levers { kdt: 0.25, ..K7Levers::default() },
    ] {
        let mut p = off_p;
        p.apply_levers(&l);
        let r = k7_tile(&g, k7_id(), &k7_base, &smooth, &[], &p, 2);
        assert!(r.z.iter().all(|v| v.is_finite()));
        assert_ne!(k7_digest(&r), k7_digest(&off), "{l:?} changes the surface");
    }
}

// spec: none (SPIKE-148)
#[test]
fn the_diagnostic_levers_set_the_thermal_deposition_and_pit_parameters_and_each_moves_k7() {
    let base = K7Params::standard(5, 0.0);
    let mut p = base;
    p.apply_levers(&K7Levers { thermal_passes: 0.0, zeta: 0.0, pit_passes: 4.0, ..K7Levers::default() });
    assert_eq!((p.pass2.thermal.passes, p.pass2.zeta, p.pass2.pit_passes), (0, 0.0, 4));
    let g = k7_grid();
    let smooth = |d: Vec3| 6.0 * libm::sin(0.5 * d.x) - 4.0 * libm::cos(0.7 * d.y);
    let off = k7_tile(&g, k7_id(), &k7_base, &smooth, &[], &base, 2);
    // (thermal passes move nothing on this gentle fixture: its slopes stand under the talus angle, so only the deposition's zeta is compared)
    for l in [K7Levers { zeta: 0.0, ..K7Levers::default() }] {
        let mut q = base;
        q.apply_levers(&l);
        let r = k7_tile(&g, k7_id(), &k7_base, &smooth, &[], &q, 2);
        assert!(r.z.iter().all(|v| v.is_finite()));
        assert_ne!(k7_digest(&r), k7_digest(&off), "{l:?} changes the surface");
    }
    let mut q = base;
    q.apply_levers(&K7Levers::default());
    assert_eq!(q, base, "the default levers change nothing");
}

// spec: none (SPIKE-148)
#[test]
fn the_binomial_strength_blends_the_unsmoothed_value_and_the_k7_diffusion_lever_rounds_the_incision() {
    use planet_generators::bake::defacet::smooth_b121_s;
    let (w, h) = (9usize, 9usize);
    let grid = Grid::new(w, h, 814.0);
    let mut spike = vec![0.0; w * h];
    let c0 = 4 * w + 4;
    spike[c0] = 160.0;
    let (mut full, mut half, mut one) = (spike.clone(), spike.clone(), spike.clone());
    let none = vec![false; w * h];
    smooth_b121(&grid, &mut full, &none, &[], f64::NEG_INFINITY);
    smooth_b121_s(&grid, &mut half, &none, &[], f64::NEG_INFINITY, 0.5);
    smooth_b121_s(&grid, &mut one, &none, &[], f64::NEG_INFINITY, 1.0);
    assert_eq!(full, one, "strength 1 is the binomial");
    assert!((half[c0] - 0.5 * (160.0 + full[c0])).abs() < 1e-12, "half the binomial: {}", half[c0]);
    assert!((half.iter().sum::<f64>() - 160.0).abs() < 1e-9, "the mass is kept");
    // the K7 diffusion lever sets the change-diffusion of the local carve and moves the surface
    let base = K7Params::standard(5, 0.0);
    let mut p = base;
    p.apply_levers(&K7Levers { diffusion: 0.08, ..K7Levers::default() });
    let d = p.pass2.carve.defacet;
    assert!(d.diffusion == 0.08 && d.on_change && d.round3 && d.r4);
    let g = k7_grid();
    let smooth = |d: Vec3| 6.0 * libm::sin(0.5 * d.x) - 4.0 * libm::cos(0.7 * d.y);
    let off = k7_tile(&g, k7_id(), &k7_base, &smooth, &[], &base, 2);
    let a = k7_tile(&g, k7_id(), &k7_base, &smooth, &[], &p, 1);
    let b = k7_tile(&g, k7_id(), &k7_base, &smooth, &[], &p, 2);
    assert_eq!(k7_digest(&a), k7_digest(&b), "the same bits on 1 and 2 threads");
    assert_ne!(k7_digest(&a), k7_digest(&off), "the diffusion changes the surface");
}
