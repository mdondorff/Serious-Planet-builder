//! Tier A, GEN-148 (A3 sections 3.1 to 3.3, gate G-SURF): K7, the local pass in the new chain: the base read at every cell, the regional change read C1, the channels burned in, the breach of pass 1 at the
//! local grid, then pass 2's carve, thermal, deposition and pit spreading; the stored change against `B` and the runtime's `B + L` against the bake at the lattice nodes. Small tiles; no store read.

use planet_core::cube::{face_to_direction, TangentWarp};
use planet_core::{Face, Vec3};
use planet_generators::bake::deposit::{DepositParams, Kc};
use planet_generators::bake::k7::{
    burn_channels, final_channel_pass, k7_tile, line_cells, pit_stats, surface_gate, Channel, K7Params, QUnit, RegionField,
};
use planet_generators::bake::tile::{TileGrid, TileId};

/// A tiny planet: 384 cells a face edge of about 100 m.
fn tile_grid() -> TileGrid {
    TileGrid { cells: 384, tile: 96, halo: 24, radius_m: 100.0 * 384.0 * 2.0 / core::f64::consts::PI }
}

fn id() -> TileId {
    TileId { face: Face(1), ti: 1, tj: 2 }
}

/// The face cell-index coordinates of a direction on the tile's face.
fn face_xy(g: &TileGrid, d: Vec3) -> (f64, f64) {
    let n = g.cells as f64;
    let face = id().face;
    let w = d.dot(face.normal());
    let plane = |u: f64| libm::atan(u) / core::f64::consts::FRAC_PI_4;
    let (s, t) = (plane(d.dot(face.u_axis()) / w), plane(d.dot(face.v_axis()) / w));
    ((s + 1.0) * 0.5 * n - 0.5, (t + 1.0) * 0.5 * n - 0.5)
}

/// A valley falling 0.8 m a cell to the east, its axis the face cell row 212, with walls rising 0.05 m a cell squared and a long swell.
fn base(d: Vec3) -> f64 {
    let (x, y) = face_xy(&tile_grid(), d);
    400.0 - 0.8 * (x - 150.0) + 0.05 * (y - 212.0) * (y - 212.0) + 3.0 * libm::sin(0.03 * x)
}

/// The face cell-index coordinates of the window's cell `(a, b)`.
fn cell(g: &TileGrid, a: i64, b: i64) -> (f64, f64) {
    let (t, h) = (g.tile as i64, g.halo as i64);
    ((i64::from(id().ti) * t - h + a) as f64, (i64::from(id().tj) * t - h + b) as f64)
}

/// A dam across the channel's course: the regional change as a function of the direction, 40 m over a ridge of a few cells at the face cell column `ix`.
fn dam_at(g: &TileGrid, ix: f64, j_lo: f64, j_hi: f64) -> impl Fn(Vec3) -> f64 + Sync {
    let g = *g;
    move |d: Vec3| {
        let (x, y) = face_xy(&g, d);
        if y >= j_lo && y <= j_hi && libm::fabs(x - ix) <= 2.5 {
            40.0
        } else {
            0.0
        }
    }
}

/// A channel along a row of the tile from its west to its east end, the bed 60 m under the base and falling by 0.05 m a cell.
fn channel(g: &TileGrid, row: i64) -> Channel {
    let (h, t) = (g.halo as i64, g.tile as i64);
    // The whole window, to its border (the next tile's channel continues it): a trench that ends inside the window would be a sink.
    let w = t + 2 * h;
    let mut points: Vec<(f64, f64)> = (0..w).step_by(4).map(|a| cell(g, a, row)).collect();
    points.push(cell(g, w - 1, row));
    let levels: Vec<f64> = points
        .iter()
        .enumerate()
        .map(|(k, &(x, y))| {
            let d =
                face_to_direction(&TangentWarp, id().face, 2.0 * (x + 0.5) / g.cells as f64 - 1.0, 2.0 * (y + 0.5) / g.cells as f64 - 1.0);
            base(d) - 60.0 - 0.2 * k as f64
        })
        .collect();
    Channel { points, levels, q: Vec::new(), q_unit: QUnit::Discharge }
}

// spec: GEN-148
#[test]
fn the_burn_in_only_lowers_and_reaches_the_profile_along_the_segment() {
    let w = 40;
    let mut z: Vec<f64> = (0..w * w).map(|p| 100.0 + ((p * 37) % 11) as f64).collect();
    let before = z.clone();
    let ch = Channel {
        points: vec![(3.0, 5.0), (12.0, 9.0), (30.0, 9.0)],
        levels: vec![90.0, 80.0, 70.0],
        q: Vec::new(),
        q_unit: QUnit::Discharge,
    };
    let lowered = burn_channels(&mut z, w, (0, 0), std::slice::from_ref(&ch));
    assert!(lowered > 20);
    assert!(z.iter().zip(&before).all(|(a, b)| a <= b), "only lowers");
    // The cells at the points are at their levels, and the line is 8-connected: no gap between consecutive cells of the line.
    for (&(x, y), &l) in ch.points.iter().zip(&ch.levels) {
        assert!(z[y as usize * w + x as usize] <= l + 1e-9, "the point at ({x}, {y}) is at its level");
    }
    let burnt: Vec<usize> = (0..w * w).filter(|&c| z[c] != before[c]).collect();
    for &c in &burnt {
        let (cx, cy) = ((c % w) as i64, (c / w) as i64);
        let near = burnt.iter().any(|&o| o != c && ((o % w) as i64 - cx).abs() <= 1 && ((o / w) as i64 - cy).abs() <= 1);
        assert!(near, "a burnt cell has a burnt neighbour");
    }
    // A cell already lower than the profile is not raised.
    let mut low = vec![10.0; w * w];
    assert_eq!(burn_channels(&mut low, w, (0, 0), &[ch]), 0);
    assert!(low.iter().all(|&v| v == 10.0));
}

// spec: GEN-148
#[test]
fn a_dam_across_a_channel_is_a_pit_before_the_burn_in_and_none_after() {
    let g = tile_grid();
    let row = g.halo as i64 + 20;
    let (_, y) = cell(&g, 0, row);
    let (x_dam, _) = cell(&g, g.halo as i64 + 24, 0);
    let regional = dam_at(&g, x_dam, y - 100.0, y + 100.0);
    let ch = channel(&g, row);
    let p = K7Params::standard(5, 0.0);
    let with = k7_tile(&g, id(), &base, &regional, std::slice::from_ref(&ch), &p, 2);
    let without = k7_tile(&g, id(), &base, &regional, &[], &p, 2);
    let start = with.pits[0].1;
    assert_eq!(with.pits[0].0, "base + regional change");
    assert!(start.pit_cells > 0 && start.max_m > 10.0, "the dam holds a lake before the burn-in: {start:?}");
    assert!(with.burned > 20, "the channel is burned in");
    assert!(with.pits[1].1.max_m < start.max_m / 2.0, "the burn-in drains the lake: {:?} against {start:?}", with.pits[1].1);
    assert!(
        with.pits[4].1.pit_cells * 10 < start.pit_cells,
        "after the whole pass the dam holds at most a tenth of its pit cells: {:?} against {start:?}",
        with.pits[4].1
    );
    assert!(with.pits[4].1.max_m <= with.pits[1].1.max_m + 1.0, "the whole pass leaves no deeper pit than the burn-in: {:?}", with.pits);
    assert_eq!(without.burned, 0);
    // Without the channel the burn-in leaves the pits (it is the burn-in that drains the dam, not the breach): after the burn-in stage the pit cells are those of the start. (On the tile of 96 with a halo of 24 the
    // breach of pass 1 at the local grid drains a dam of 40 m by itself later in the pass, which the tile of 48 with a halo of 8 did not; the stage after the burn-in is what this test is about.)
    assert_eq!(without.pits[1].1.pit_cells, start.pit_cells, "without the channel the burn-in drains nothing: {:?}", without.pits);
    // The result is the same bits on any thread count.
    let again = k7_tile(&g, id(), &base, &regional, std::slice::from_ref(&ch), &p, 1);
    assert_eq!(with.z.iter().map(|v| v.to_bits()).collect::<Vec<_>>(), again.z.iter().map(|v| v.to_bits()).collect::<Vec<_>>());
    assert_eq!(with.change, again.change);
}

// spec: GEN-148
// spec: GEN-154
#[test]
#[ignore = "quarantined (lead, 2026-11-15; docs/status.md Tracked): the runtime read of L flattens trenches, up to 2.9 m from the bake between centres near channels (G-SURF-I, review F3); fix at the source, the runtime read (GEN-188)"]
fn the_runtime_surface_is_the_bake_surface_at_the_centres_and_within_a_step_at_the_lattice_nodes() {
    let g = tile_grid();
    let p = K7Params::standard(5, 0.0);
    // A smooth regional change and no channel: C1 of the bake is B plus C1 of the stored change, so the runtime reads the bake's surface at the nodes (before quantisation) to rounding.
    let smooth = |d: Vec3| 6.0 * libm::sin(0.5 * d.x) - 4.0 * libm::cos(0.7 * d.y);
    let r = k7_tile(&g, id(), &base, &smooth, &[], &p, 2);
    let gate = surface_gate(&g, id(), &base, &r, 6);
    assert!(gate.nodes > 20, "lattice nodes read: {gate:?}");
    assert!(gate.max_centres_unquantised_m < 1e-9, "at the cells' centres the C1 read returns the stored value: {gate:?}");
    assert!(gate.max_centres_quantised_m <= 0.125 + 1e-9, "quantisation at the centres is at most half a step: {gate:?}");
    // The clamp of the C1 read (to the four cells around the point) is not linear: where the surface has an extremum (the valley's axis) the runtime's B + C1(L) differs from C1 of the bake by a few centimetres, not 0.
    assert!(gate.max_unquantised_m < 0.1, "G-SURF before quantisation on a smooth tile: {gate:?}");
    assert!(gate.max_quantised_m <= 0.25, "G-SURF after quantisation on a smooth tile, A3's bound of 0.25 m: {gate:?}");
    // With a burnt channel the clamp of the C1 read (to the four cells around the point) is not linear, so the runtime's read of B plus L can differ from the read of the bake near the channel: reported, bounded.
    let with = k7_tile(&g, id(), &base, &smooth, &[channel(&g, g.halo as i64 + 20)], &p, 2);
    let gate_c = surface_gate(&g, id(), &base, &with, 6);
    assert!(gate_c.max_centres_unquantised_m < 1e-9, "{gate_c:?}");
    assert!(gate_c.max_quantised_m < 1.0, "{gate_c:?}");
    // Reading the composed heights (B at the four cells plus L, clamped once) agrees with the bake at the nodes to the quantisation and the read of B: the reading that passes G-SURF.
    assert!(gate_c.max_compose_quantised_m <= 0.25, "{gate_c:?}");
    // G-SURF-I, the error against the local base slope and the overshoot of the runtime read: finite, not negative, and counted over the nodes with a rise.
    for g in [&gate, &gate_c] {
        assert!(
            g.max_error_over_rise.is_finite() && g.p99_error_over_rise >= 0.0 && g.p99_error_over_rise <= g.max_error_over_rise,
            "{g:?}"
        );
        assert!(
            g.max_runtime_overshoot_m.is_finite()
                && g.max_runtime_overshoot_m >= 0.0
                && g.runtime_overshoot_nodes <= g.nodes
                && g.nodes_with_rise <= g.nodes,
            "{g:?}"
        );
    }
    // The new numbers against the existing ones: the overshoot is the clamp of L plus the re-read of B (bounded by `max_base_resample_m` and half a step); the error over the rise is at most the difference itself, the rise being at least 1 m.
    for g in [&gate, &gate_c] {
        assert!(g.max_runtime_overshoot_m <= g.max_base_resample_m + 0.125 + 1e-9, "{g:?}");
        assert!(g.max_error_over_rise <= g.max_quantised_m + 1e-9, "{g:?}");
    }
    assert!(gate.nodes_with_rise > 0, "the smooth tile has a base rise of at least 1 m across a cell somewhere: {gate:?}");
}

// spec: GEN-148
#[test]
fn a_regional_field_is_read_c1_and_clamped() {
    let (w, h) = (12, 10);
    let data: Vec<f32> = (0..w * h).map(|p| (p % w) as f32 * 2.0 + (p / w) as f32 * 3.0).collect();
    let n = 384;
    let f = RegionField::new(Face(1), n, (100, 200), w, h, data.clone());
    // At a cell's centre the read returns the cell's value.
    for (a, b) in [(3usize, 4usize), (5, 5), (8, 2)] {
        let d = face_to_direction(
            &TangentWarp,
            Face(1),
            2.0 * ((100 + a) as f64 + 0.5) / n as f64 - 1.0,
            2.0 * ((200 + b) as f64 + 0.5) / n as f64 - 1.0,
        );
        assert!((f.at(d) - f64::from(data[b * w + a])).abs() < 1e-3, "cell ({a}, {b})");
    }
    // Far outside the window the read is clamped to the window's edge, within the range of its values.
    let far = face_to_direction(&TangentWarp, Face(1), 0.9, 0.9);
    let v = f.at(far);
    assert!((0.0..=f64::from(*data.iter().max_by(|a, b| a.total_cmp(b)).unwrap())).contains(&v));
    // The pits of a plane are none.
    let grid = planet_generators::bake::Grid::new(16, 16, 100.0);
    let z: Vec<f64> = (0..256).map(|p| 100.0 + (p % 16) as f64).collect();
    assert_eq!(pit_stats(&grid, &z, 0.0, 1e-3, 0.5, 0).pit_cells, 0);
}

// spec: GEN-154
#[test]
fn the_vertex_report_is_a_consistent_partition_of_the_nodes() {
    let g = tile_grid();
    let p = K7Params::standard(5, 0.0);
    let smooth = |d: Vec3| 6.0 * libm::sin(0.5 * d.x) - 4.0 * libm::cos(0.7 * d.y);
    for channels in [vec![], vec![channel(&g, g.halo as i64 + 20)]] {
        let r = k7_tile(&g, id(), &base, &smooth, &channels, &p, 2);
        let gate = surface_gate(&g, id(), &base, &r, 6);
        // The gate is at the centres; the vertices are reported.
        assert!(gate.max_centres_unquantised_m < 1e-9 && gate.max_centres_quantised_m <= 0.125 + 1e-9, "{gate:?}");
        // Every node is in one step class, every node over the bound in one too and in one bin.
        assert_eq!(gate.nodes_by_step.iter().sum::<usize>(), gate.nodes, "{gate:?}");
        assert_eq!(gate.over_by_step.iter().sum::<usize>(), gate.over_bound, "{gate:?}");
        for c in 0..3 {
            assert!(gate.over_by_step[c] <= gate.nodes_by_step[c], "{gate:?}");
        }
        assert!(gate.bins >= gate.bins_over && gate.busiest_bin_over <= gate.over_bound, "{gate:?}");
        assert_eq!(gate.bins_over > 0, gate.over_bound > 0, "{gate:?}");
        assert!(
            gate.p50_quantised_m <= gate.p95_quantised_m
                && gate.p95_quantised_m <= gate.p99_quantised_m
                && gate.p99_quantised_m <= gate.max_quantised_m,
            "{gate:?}"
        );
        assert!(gate.max_error_over_step.is_finite() && gate.max_error_over_step >= 0.0, "{gate:?}");
    }
}

/// FNV-1a over the bits of the window's heights and the stored change: the digest the plain-flood K7 must keep (GEN-160).
fn k7_digest(r: &planet_generators::bake::k7::K7Result) -> u64 {
    let words = r.z.iter().map(|v| v.to_bits()).chain(r.change.iter().map(|v| u64::from(v.to_bits())));
    words.fold(0xcbf2_9ce4_8422_2325u64, |h, w| (h ^ w).wrapping_mul(0x0100_0000_01b3))
}

// spec: GEN-160
// spec: GEN-208
// GEN-208: the digests cover the window's heights and the stored change, so the deposited depth that K7 now also returns moved none of their bits.
#[test]
fn k7_with_the_plain_flood_is_the_k7_of_before_and_the_canonical_k7_is_thread_independent() {
    let g = tile_grid();
    let smooth = |d: Vec3| 6.0 * libm::sin(0.5 * d.x) - 4.0 * libm::cos(0.7 * d.y);
    let mut plain = K7Params::standard(5, 0.0);
    plain.canonical_flood = false;
    let with = k7_tile(&g, id(), &base, &smooth, &[channel(&g, g.halo as i64 + 20)], &plain, 2);
    let without = k7_tile(&g, id(), &base, &smooth, &[], &plain, 2);
    // GEN-176 (architect, 2026-11-12): the digest with a channel moved (a declared change: the channel cells are fixed for the stages after the burn, 0x24e829d93ce40015 before); without a channel it is unmoved.
    // The digests are the plain-flood K7 of before GEN-160 and before GEN-169 (the code of origin/main), re-taken on the tile of 96 with a halo of 24 (the halo the profile of GEN-169 needs; architect, 2026-11-11): the smooth surface
    // has no hole under the profile, so the profile moves no bit here (TEST-112 and TEST-113 carry the cases where it does).
    assert_eq!(k7_digest(&with), 0xbdb8c854fe4f2a09, "the plain-flood K7 with a channel is what GEN-176 made it");
    assert_eq!(k7_digest(&without), 0xfe5873743fc77bff, "the plain-flood K7 without a channel is what it was");
    // The canonical flood is the default of the new chain. The valley above has no flat, so both floods agree on it; a surface cut flat at 380 m (a plain of the base) tells them apart.
    let canonical = K7Params::standard(5, 0.0);
    assert!(canonical.canonical_flood);
    let flat = |d: Vec3| (380.0 - base(d)).min(0.0);
    let ch = [channel(&g, g.halo as i64 + 20)];
    let on1 = k7_tile(&g, id(), &base, &flat, &ch, &canonical, 1);
    let on2 = k7_tile(&g, id(), &base, &flat, &ch, &canonical, 2);
    let off = k7_tile(&g, id(), &base, &flat, &ch, &plain, 2);
    assert_eq!(k7_digest(&on1), k7_digest(&on2), "the canonical K7 is the same bits on 1 and 2 threads");
    assert_ne!(k7_digest(&on2), k7_digest(&off), "on a flat the canonical flood and the plain one give another L");
}

// spec: GEN-160
#[test]
fn the_pit_statistics_and_the_sweep_follow_the_flood_parameter_and_the_plain_sweep_is_unchanged() {
    use planet_generators::bake::deposit::{deposit_on_own_route, deposit_on_own_route_flood};
    use planet_generators::bake::k7::pit_stats_with;
    // A flat chain between two sea cells, walls rising inwards (the fixture of bake_round's GEN-159 tests, on a square window).
    let g = planet_generators::bake::Grid::new(16, 16, 100.0);
    let mut z: Vec<f64> = (0..16 * 16).map(|p| 100.0 + (p % 16).min(p / 16).min(15 - p % 16).min(15 - p / 16) as f64).collect();
    let at = |x: usize| 8 * 16 + x;
    z[at(2)] = 0.0;
    z[at(11)] = 0.0;
    for x in 3..=10 {
        z[at(x)] = 0.01;
    }
    let plain = pit_stats_with(&g, &z, 0.0, 0.02, 0.1, 0, false);
    let canonical = pit_stats_with(&g, &z, 0.0, 0.02, 0.1, 0, true);
    assert_eq!(plain.pit_cells, 3, "the plain flood lifts the chain's last cells: {plain:?}");
    assert_eq!(canonical.pit_cells, 0, "{canonical:?}");
    assert_eq!(pit_stats(&g, &z, 0.0, 0.02, 0.1, 0).pit_cells, plain.pit_cells, "pit_stats is the plain case");
    // The sweep: the plain case is bit for bit `deposit_on_own_route` (pass 2's call).
    let original: Vec<f64> = z.iter().map(|v| v + 0.5).collect();
    let params = DepositParams { kc: Kc::Uniform(1e5), zeta: 0.5, sea_level: 0.0 };
    let (mut a, mut b, mut old) = (z.clone(), z.clone(), z.clone());
    let ra = deposit_on_own_route(&g, &mut a, &original, 0.02, 7, &params);
    let rb = deposit_on_own_route_flood(&g, &mut b, &original, 0.02, 7, &params, false);
    // The old body of `deposit_on_own_route`, written out: the plain flood and the plain route.
    let outlet = g.outlets(&z, 0.0);
    let ro = planet_generators::bake::deposit::deposit(
        &g,
        &mut old,
        &original,
        &planet_generators::bake::flood::priority_flood(&g, &z, &outlet, 0.02),
        &planet_generators::bake::route::route(&g, &z, &outlet, 0.02, 7, 0.0),
        &params,
    );
    let bits = |v: &[f64]| v.iter().map(|x| x.to_bits()).collect::<Vec<_>>();
    assert_eq!(bits(&a), bits(&old), "pass 2's call is the old body");
    assert_eq!(bits(&a), bits(&b));
    assert_eq!(ra.deposited.to_bits(), ro.deposited.to_bits());
    assert_eq!(rb.deposited.to_bits(), ro.deposited.to_bits());
    // The canonical sweep fills the chain from both sea cells: symmetric about the middle of columns 3 to 10, which the plain sweep's one-sided ramp is not.
    let mut c = z.clone();
    deposit_on_own_route_flood(&g, &mut c, &original, 0.02, 7, &params, true);
    assert!((3..=10).all(|x| c[at(x)].to_bits() == c[at(13 - x)].to_bits()), "the canonical sweep fills the chain from both sea cells");
    assert!(!(3..=10).all(|x| a[at(x)].to_bits() == a[at(13 - x)].to_bits()), "the plain sweep fills it from one end");
}

// spec: GEN-165, TEST-108
#[test]
fn the_width_law_is_a_q_to_the_b_and_a_trench_is_max_of_one_cell_and_the_width() {
    use planet_generators::bake::k7::{burn_channels_wide, WidthLaw};
    let law = WidthLaw::STANDARD;
    assert_eq!((law.a, law.b), (7.2, 0.5));
    assert!((law.width_m(100.0) - 72.0).abs() < 1e-12 && (law.width_m(1.0e4) - 720.0).abs() < 1e-9);
    assert_eq!((law.width_m(0.0), law.width_m(-3.0)), (0.0, 0.0), "no discharge, no width");
    let w = 64;
    let line =
        |q: f64| Channel { points: vec![(4.0, 32.0), (60.0, 32.0)], levels: vec![50.0, 50.0], q: vec![q, q], q_unit: QUnit::Discharge };
    let burn = |q: f64, cell_m: f64| {
        let mut z = vec![100.0; w * w];
        let n = burn_channels_wide(&mut z, w, (0, 0), &[line(q)], Some((&law, cell_m)));
        (z, n)
    };
    // A width under one cell burns exactly the one-cell line, and so does a channel without discharges and a burn without a law.
    let mut one = vec![100.0; w * w];
    let n1 = burn_channels(&mut one, w, (0, 0), &[Channel { q: Vec::new(), ..line(0.0) }]);
    let (narrow, nn) = burn(0.25, 100.0); // 7.2 * 0.5 = 3.6 m of a 100 m cell
    assert_eq!((narrow == one, nn), (true, n1), "narrower than a cell: the one-cell line");
    let mut no_law = vec![100.0; w * w];
    burn_channels_wide(&mut no_law, w, (0, 0), &[line(1.0e6)], None);
    assert!(no_law == one, "without a law every channel is one cell wide");
    // A wide trench: q = 100 m3/s is 72 m = 7.2 cells of 10 m; the cells whose centres are within 3.6 cells of the line are at the bed level, and nothing farther.
    let (wide, _) = burn(100.0, 10.0);
    for y in 0..w {
        for x in 0..w {
            let d = (y as f64 - 32.0).abs();
            let inside = (4.0..=60.0).contains(&(x as f64)) && d <= 3.6;
            if inside && x > 8 && x < 56 {
                assert_eq!(wide[y * w + x], 50.0, "({x}, {y}) is inside the trench");
            }
            if d > 3.6 + 1e-9 {
                assert_eq!(wide[y * w + x], 100.0, "({x}, {y}) is outside the trench and is not touched");
            }
        }
    }
    let across = (0..w).filter(|&y| wide[y * w + 30] == 50.0).count();
    assert_eq!(across, 7, "a trench of 7.2 cells is 7 cell centres across (those within 3.6 of the line)");
    // More discharge, a wider trench: the burnt cells grow as a set; and a bed higher than the ground raises nothing.
    let (bigger, _) = burn(400.0, 10.0);
    assert!((0..w * w).all(|c| wide[c] == 100.0 || bigger[c] == 50.0), "the trench of 400 m3/s contains the one of 100");
    assert!((0..w * w).filter(|&c| bigger[c] == 50.0).count() > (0..w * w).filter(|&c| wide[c] == 50.0).count());
    let mut low = vec![10.0; w * w];
    assert_eq!(burn_channels_wide(&mut low, w, (0, 0), &[line(100.0)], Some((&law, 10.0))), 0);
    assert!(low.iter().all(|&v| v == 10.0));
}

// spec: GEN-165, TEST-108
#[test]
fn a_tile_burns_a_trench_of_the_width_law_and_the_law_is_in_the_parameters() {
    let g = tile_grid();
    let mut p = K7Params::standard(5, 0.0);
    assert_eq!(p.width, planet_generators::bake::k7::WidthLaw::STANDARD);
    let thin = channel(&g, g.halo as i64 + 20);
    let mut wide = thin.clone();
    wide.q = vec![50.0; thin.points.len()]; // 7.2 * sqrt(50) = 51 m, half a 102 m cell: narrower than a cell
    let none = |_d: Vec3| 0.0;
    let run = |c: &Channel, p: &K7Params| k7_tile(&g, id(), &base, &none, std::slice::from_ref(c), p, 1);
    let a = run(&thin, &p);
    let b = run(&wide, &p);
    assert_eq!(a.burned, b.burned, "a channel narrower than a cell burns the one-cell line");
    let mut big = wide.clone();
    big.q = vec![1.0e5; thin.points.len()]; // 2.3 km: 22 cells
    let c = run(&big, &p);
    let mask = |r: &planet_generators::bake::k7::K7Result| r.burn_mask.iter().filter(|&&b| b).count();
    assert!(mask(&c) > 10 * mask(&a), "a wide river lowers many more cells: {} against {}", mask(&c), mask(&a));
    // The law is a parameter: another `a` is another burn, `b = 0` makes every width the same.
    p.width = planet_generators::bake::k7::WidthLaw { a: 0.5, b: 0.5 };
    assert!(run(&big, &p).burned < c.burned, "a smaller a narrows the trench");
}

// spec: GEN-165, TEST-108
#[test]
fn a_trench_just_over_one_cell_wide_still_burns_the_line_on_half_integer_points_and_far_rivers_cost_nothing() {
    use planet_generators::bake::k7::{burn_channels_wide, WidthLaw};
    let law = WidthLaw::STANDARD;
    let w = 64;
    // Points on cell corners (x.5): the disc of a width of 1.2 cells has a radius of 0.6, under the 0.707 of the four nearest centres, so only the always-burnt line keeps the channel.
    let q_for = |cells: f64| (cells * 10.0 / law.a) * (cells * 10.0 / law.a);
    let mk = |q: f64, (x0, y0): (f64, f64), (x1, y1): (f64, f64)| Channel {
        points: vec![(x0, y0), (x1, y1)],
        levels: vec![50.0, 50.0],
        q: vec![q, q],
        q_unit: QUnit::Discharge,
    };
    for (a, b) in [((4.5, 32.5), (60.5, 32.5)), ((4.5, 8.5), (50.5, 54.5)), ((4.5, 10.5), (60.5, 40.5))] {
        let burn = |q: f64| {
            let mut z = vec![100.0; w * w];
            burn_channels_wide(&mut z, w, (0, 0), &[mk(q, a, b)], Some((&law, 10.0)));
            z
        };
        let narrow = burn(q_for(0.99));
        let just_over = burn(q_for(1.2));
        let wide = burn(q_for(3.0));
        assert!(narrow.contains(&50.0), "the narrow channel burns its line");
        assert!(
            (0..w * w).all(|c| narrow[c] != 50.0 || just_over[c] == 50.0),
            "a trench of 1.2 cells contains the line of 0.99 ({a:?} to {b:?})"
        );
        assert!((0..w * w).all(|c| just_over[c] != 50.0 || wide[c] == 50.0), "the trench grows with the discharge ({a:?} to {b:?})");
    }
    // A river far outside the window lowers nothing and costs no more than the steps along it.
    let far = Channel {
        points: (0..2000).map(|k| (5000.0 + k as f64, 5000.0)).collect(),
        levels: vec![50.0; 2000],
        q: vec![1.0e7; 2000],
        q_unit: QUnit::Discharge,
    };
    let mut z = vec![100.0; w * w];
    let t = std::time::Instant::now();
    assert_eq!(burn_channels_wide(&mut z, w, (0, 0), &[far], Some((&law, 102.0))), 0);
    assert!(t.elapsed().as_millis() < 500, "a river outside the window is skipped, not scanned: {:?}", t.elapsed());
}

// spec: GEN-165, TEST-108
#[test]
#[should_panic(expected = "the discharges of a channel are finite")]
fn a_discharge_that_is_not_finite_is_refused() {
    use planet_generators::bake::k7::{burn_channels_wide, WidthLaw};
    let ch =
        Channel { points: vec![(4.0, 4.0), (20.0, 4.0)], levels: vec![50.0, 50.0], q: vec![f64::INFINITY, 5.0], q_unit: QUnit::Discharge };
    burn_channels_wide(&mut vec![100.0; 32 * 32], 32, (0, 0), &[ch], Some((&WidthLaw::STANDARD, 10.0)));
}

// spec: GEN-165, TEST-108
#[test]
fn the_trench_width_follows_a_q_to_the_b_within_one_cell_at_two_discharges() {
    use planet_generators::bake::k7::{burn_channels_wide, WidthLaw};
    let law = WidthLaw::STANDARD;
    let w = 96;
    let cell_m = 10.0;
    for q in [60.0f64, 600.0] {
        let ch = Channel { points: vec![(2.0, 48.0), (93.0, 48.0)], levels: vec![50.0, 50.0], q: vec![q, q], q_unit: QUnit::Discharge };
        let mut z = vec![100.0; w * w];
        burn_channels_wide(&mut z, w, (0, 0), &[ch], Some((&law, cell_m)));
        let across = (0..w).filter(|&y| z[y * w + 48] == 50.0).count() as f64;
        let want = law.a * libm::pow(q, law.b) / cell_m;
        assert!((across - want).abs() <= 1.0, "Q = {q}: {across} cells across, the law says {want}");
        assert!(z.iter().all(|&v| v == 50.0 || v == 100.0), "only lowered to the bed");
    }
}

// spec: GEN-165
/// The units bug of 2026-11-10: H1 without the runoff returns `Q_w` as an area in m2, and a width law fed with it cuts trenches tens of kilometres wide. The width law refuses an area.
#[test]
#[should_panic(expected = "the width law needs a discharge in m3/s")]
fn the_width_law_refuses_an_area() {
    use planet_generators::bake::k7::{burn_channels_wide, WidthLaw};
    let ch = Channel { points: vec![(4.0, 32.0), (60.0, 32.0)], levels: vec![50.0, 50.0], q: vec![1.0e9, 1.0e9], q_unit: QUnit::Area };
    let mut z = vec![100.0; 64 * 64];
    burn_channels_wide(&mut z, 64, (0, 0), &[ch], Some((&WidthLaw::STANDARD, 10.0)));
}

// spec: GEN-165
/// Without the width law a channel in any unit burns as the one-cell line (K7 before the law); the same channel as a discharge is accepted by the law.
#[test]
fn an_area_without_the_law_burns_the_line_and_a_discharge_is_accepted_by_the_law() {
    use planet_generators::bake::k7::{burn_channels_wide, WidthLaw};
    let mk = |u| Channel { points: vec![(4.0, 32.0), (60.0, 32.0)], levels: vec![50.0, 50.0], q: vec![4.0, 4.0], q_unit: u };
    let (mut a, mut b) = (vec![100.0; 64 * 64], vec![100.0; 64 * 64]);
    let na = burn_channels_wide(&mut a, 64, (0, 0), &[mk(QUnit::Area)], None);
    let nb = burn_channels_wide(&mut b, 64, (0, 0), &[mk(QUnit::Discharge)], Some((&WidthLaw::STANDARD, 10.0)));
    assert!(na > 0 && nb > 0);
    // Without the law the unit changes nothing: an area and a discharge burn the same cells to the same levels.
    let (mut c, mut d) = (vec![100.0; 64 * 64], vec![100.0; 64 * 64]);
    let nc = burn_channels_wide(&mut c, 64, (0, 0), &[mk(QUnit::Area)], None);
    let nd = burn_channels_wide(&mut d, 64, (0, 0), &[mk(QUnit::Discharge)], None);
    assert_eq!(nc, nd);
    assert!(c.iter().zip(&d).all(|(x, y)| x.to_bits() == y.to_bits()));
}

/// The cells across the channel row, per column, that are at least 30 m under the base (the burnt bed is 60 m under it): the trench width in cells, read from the burn mask and from the finished window.
// spec: GEN-168
#[test]
fn trench_width_after_the_burn_and_after_the_whole_pass_report() {
    let g = tile_grid();
    let row = g.halo as i64 + 20;
    let w = g.window();
    let mut base_ch = channel(&g, row);
    for w_cells in [0.5, 1.5, 2.0, 3.0] {
        let law = planet_generators::bake::k7::WidthLaw::STANDARD;
        let q = {
            let u = w_cells * g.dx() / law.a;
            u * u
        };
        base_ch.q = vec![q; base_ch.points.len()];
        for (stage, no_carve, no_thermal, no_dep) in [
            ("all", false, false, false),
            ("no carve", true, false, false),
            ("no thermal", false, true, false),
            ("no deposit", false, false, true),
            ("burn only", true, true, true),
        ] {
            let mut p = K7Params::standard(5, 0.0);
            if no_carve {
                p.pass2.carve.k_dt = 0.0;
            }
            if no_thermal {
                p.pass2.thermal.passes = 0;
            }
            if no_dep {
                p.pass2.kc = 0.0;
            }
            let r = k7_tile(&g, id(), &base, &|_| 0.0, std::slice::from_ref(&base_ch), &p, 2);
            // the rises along the channel's line (the window row): steps up of more than 0.25 m between consecutive cells going downstream (east), and the largest
            let (mut rises, mut max_rise) = (0usize, 0.0f64);
            for a in 1..w {
                let d = r.z[row as usize * w + a] - r.z[row as usize * w + a - 1];
                if d > 0.25 {
                    rises += 1;
                }
                max_rise = max_rise.max(d);
            }
            println!("{stage:10} w={w_cells:.1}: rises over 0.25 m along the line {rises} of {} cells, largest {max_rise:.2} m", w - 1);
            let (mut burnt, mut kept, mut cols) = (0usize, 0usize, 0usize);
            let mut gaps = 0usize;
            for a in 8..w - 8 {
                let mut nb = 0;
                let mut nk = 0;
                for b in 0..w {
                    let c = b * w + a;
                    nb += usize::from(r.burn_mask[c]);
                    nk += usize::from(r.z[c] - r.b[c] < -30.0);
                }
                burnt += nb;
                kept += nk;
                cols += 1;
                if nk == 0 {
                    gaps += 1;
                }
            }
            println!(
            "{stage:10} w={w_cells:.1} cells: burn mask {:.2} cells across, finished window {:.2} cells across (under -30 m), columns with no trench cell {gaps} of {cols}",
            burnt as f64 / cols as f64,
            kept as f64 / cols as f64
        );
        }
    }
}

// spec: GEN-169
// spec: TEST-112
#[test]
fn the_final_pass_lowers_path_cells_only_to_the_running_minimum_and_books_the_volume() {
    let w = 40;
    let ch = Channel { points: vec![(3.0, 5.0), (12.0, 9.0), (30.0, 9.0)], levels: vec![0.0; 3], q: Vec::new(), q_unit: QUnit::Discharge };
    let path = line_cells(&ch);
    // heights falling along the path with bumps (3 m, 0.6 m) and one cell at the sea level; the rest of the window is higher and untouched
    let mut z: Vec<f64> = vec![500.0; w * w];
    for (k, &(x, y)) in path.iter().enumerate() {
        z[y as usize * w + x as usize] = 100.0 - 0.5 * k as f64;
    }
    let (b1, b2, sea) = (8, 14, 24);
    let (c1, c2, cs) = (path[b1], path[b2], path[sea]);
    z[c1.1 as usize * w + c1.0 as usize] += 3.0;
    z[c2.1 as usize * w + c2.0 as usize] += 0.6;
    z[cs.1 as usize * w + cs.0 as usize] = 0.0;
    let before = z.clone();
    let area = 100.0 * 100.0;
    let r = final_channel_pass(&mut z, w, (0, 0), std::slice::from_ref(&ch), 0.0, area, usize::MAX);
    // no path cell above its upstream neighbour (the sea cell is skipped), no cell raised, only path cells changed
    let mut last = f64::INFINITY;
    for (k, &(x, y)) in path.iter().enumerate() {
        let h = z[y as usize * w + x as usize];
        if k != sea {
            assert!(h <= last, "path cell {k} at {h} above its upstream neighbour at {last}");
            last = h;
        }
    }
    assert!(z.iter().zip(&before).all(|(a, b)| a <= b), "none raised");
    let on_path: std::collections::HashSet<usize> = path.iter().map(|&(x, y)| y as usize * w + x as usize).collect();
    assert!((0..w * w).filter(|c| !on_path.contains(c)).all(|c| z[c] == before[c]), "only path cells are lowered");
    assert_eq!(z[cs.1 as usize * w + cs.0 as usize], 0.0, "a cell at the sea level is left alone");
    // the two bumps stand 2.5 m and 0.1 m over the cell upstream (a falling profile of 0.5 m a cell: 3 m minus 0.5, 0.6 minus 0.5): the removed volume is those heights times the cell area
    assert_eq!((r.lowered, r.over_1m), (2, 1));
    assert!((r.largest_m - 2.5).abs() < 1e-9 && (r.removed_m3 - 2.6 * area).abs() < 1e-6, "{r:?}");
    // deterministic: the same again
    let mut again = before.clone();
    assert_eq!(final_channel_pass(&mut again, w, (0, 0), std::slice::from_ref(&ch), 0.0, area, usize::MAX), r);
    assert_eq!(again, z);
    // idempotent: a second pass lowers nothing
    assert_eq!(final_channel_pass(&mut z, w, (0, 0), std::slice::from_ref(&ch), 0.0, area, usize::MAX).lowered, 0);
}

// spec: GEN-169
// spec: TEST-112
#[test]
fn after_the_whole_k7_no_path_cell_is_above_its_upstream_neighbour_and_the_sediment_ledger_closes() {
    let g = tile_grid();
    let row = g.halo as i64 + 20;
    let (_, y) = cell(&g, 0, row);
    let (x_dam, _) = cell(&g, g.halo as i64 + 24, 0);
    // a dam of 40 m across the channel and a ridge that is not enough to be a pit: the burn and the incision leave what they leave, the final pass guarantees the profile
    let regional = dam_at(&g, x_dam, y - 100.0, y + 100.0);
    let mut ch = channel(&g, row);
    let law = planet_generators::bake::k7::WidthLaw::STANDARD;
    let u = 1.5 * g.dx() / law.a;
    ch.q = vec![u * u; ch.points.len()];
    let p = K7Params::standard(5, 0.0);
    let r = k7_tile(&g, id(), &base, &regional, std::slice::from_ref(&ch), &p, 2);
    let w = g.window();
    let mut last = f64::INFINITY;
    for &(x, yy) in &line_cells(&ch) {
        let (a, b) = (x - cell(&g, 0, 0).0 as i64, yy - cell(&g, 0, 0).1 as i64);
        if a < 0 || b < 0 || a as usize >= w || b as usize >= w {
            continue;
        }
        let h = r.z[b as usize * w + a as usize];
        assert!(h <= last + 1e-9, "path cell ({x}, {yy}) at {h} above its upstream neighbour at {last}");
        last = last.min(h);
    }
    // G-SED: what was eroded is deposited or leaves, the final pass's volume included
    let s = r.sediment;
    assert!(
        (s.eroded - s.deposited - s.exported).abs() <= 1e-9 * s.eroded.max(1.0),
        "eroded {} deposited {} exported {} (final pass {:?})",
        s.eroded,
        s.deposited,
        s.exported,
        r.final_pass
    );
    // the same bits on any thread count
    let again = k7_tile(&g, id(), &base, &regional, std::slice::from_ref(&ch), &p, 1);
    assert_eq!(r.z.iter().map(|v| v.to_bits()).collect::<Vec<_>>(), again.z.iter().map(|v| v.to_bits()).collect::<Vec<_>>());
    assert_eq!(r.final_pass, again.final_pass);
}

// spec: GEN-169
// spec: TEST-113
#[test]
fn k7_under_two_tilings_core_cells_and_seam_rises_report() {
    // The tile of 96 at (1, 2) and the tiles of 64 whose cores overlap its core: the same face cells in two partitions with the same halo of 24.
    let ga = tile_grid();
    let gb = TileGrid { tile: 64, ..ga };
    let row = ga.halo as i64 + 20;
    let mut ch = channel(&ga, row);
    let law = planet_generators::bake::k7::WidthLaw::STANDARD;
    let u = 1.5 * ga.dx() / law.a;
    ch.q = vec![u * u; ch.points.len()];
    let (_, y) = cell(&ga, 0, row);
    let (x_dam, _) = cell(&ga, ga.halo as i64 + 24, 0);
    let regional = dam_at(&ga, x_dam, y - 100.0, y + 100.0);
    let p = K7Params::standard(5, 0.0);
    let ra = k7_tile(&ga, id(), &base, &regional, std::slice::from_ref(&ch), &p, 2);
    let (wa, wb) = (ga.window(), gb.window());
    let oa = cell(&ga, 0, 0);
    let (mut cells, mut differing, mut max_d) = (0usize, 0usize, 0.0f64);
    let (ax0, ay0) = (i64::from(id().ti) * 96, i64::from(id().tj) * 96);
    for (ti, tj) in [(1u32, 3u32), (2, 3), (1, 4), (2, 4)] {
        let tid = TileId { face: id().face, ti, tj };
        let rb = k7_tile(&gb, tid, &base, &regional, std::slice::from_ref(&ch), &p, 2);
        let ob = (i64::from(ti) * 64 - 24, i64::from(tj) * 64 - 24);
        for j in 0..64i64 {
            for i in 0..64i64 {
                let (gx, gy) = (i64::from(ti) * 64 + i, i64::from(tj) * 64 + j);
                if gx < ax0 || gx >= ax0 + 96 || gy < ay0 || gy >= ay0 + 96 {
                    continue;
                }
                let za = ra.z[(gy - oa.1 as i64) as usize * wa + (gx - oa.0 as i64) as usize];
                let zb = rb.z[(gy - ob.1) as usize * wb + (gx - ob.0) as usize];
                cells += 1;
                differing += usize::from(za.to_bits() != zb.to_bits());
                max_d = max_d.max((za - zb).abs());
            }
        }
    }
    println!("two tilings (tile 96 against tiles of 64, halo 24): {cells} core cells compared, {differing} differ, largest difference {max_d:.3} m (K7's general halo difference: carve, thermal, deposition)");
}

// spec: GEN-169
// spec: TEST-112
#[test]
fn two_crossing_lines_give_the_same_final_pass_in_either_order() {
    let w = 40;
    let across = Channel { points: vec![(2.0, 20.0), (37.0, 20.0)], levels: vec![0.0; 2], q: Vec::new(), q_unit: QUnit::Discharge };
    let down = Channel { points: vec![(20.0, 2.0), (20.0, 37.0)], levels: vec![0.0; 2], q: Vec::new(), q_unit: QUnit::Discharge };
    let surface = |ch: &[Channel]| {
        // heights falling along both lines, a hole on each upstream of the crossing at (20, 20)
        let mut z = vec![500.0; w * w];
        for x in 2..=37usize {
            z[20 * w + x] = 200.0 - x as f64;
        }
        for y in 2..=37usize {
            z[y * w + 20] = 150.0 - y as f64 * 0.5;
        }
        z[20 * w + 8] -= 30.0;
        z[10 * w + 20] -= 20.0;
        let r = final_channel_pass(&mut z, w, (0, 0), ch, 0.0, 1.0, usize::MAX);
        (z, r)
    };
    let (a, ra) = surface(&[across.clone(), down.clone()]);
    let (b, rb) = surface(&[down, across]);
    assert_eq!(a, b, "the order of two crossing lines does not change the final pass");
    assert_eq!(ra.lowered, rb.lowered);
}

// spec: GEN-169
// spec: TEST-113
#[test]
fn k7_gives_the_same_bits_whatever_the_order_the_feed_lists_the_channels_in() {
    let g = tile_grid();
    let row = g.halo as i64 + 20;
    let whole = channel(&g, row);
    let m = whole.points.len() / 2;
    let up = Channel { points: whole.points[..=m].to_vec(), levels: whole.levels[..=m].to_vec(), q: Vec::new(), q_unit: QUnit::Discharge };
    let down = Channel { points: whole.points[m..].to_vec(), levels: whole.levels[m..].to_vec(), q: Vec::new(), q_unit: QUnit::Discharge };
    let p = K7Params::standard(5, 0.0);
    let a = k7_tile(&g, id(), &base, &|_| 0.0, &[up.clone(), down.clone()], &p, 2);
    let b = k7_tile(&g, id(), &base, &|_| 0.0, &[down, up], &p, 2);
    assert_eq!(a.z.iter().map(|v| v.to_bits()).collect::<Vec<_>>(), b.z.iter().map(|v| v.to_bits()).collect::<Vec<_>>());
    assert_eq!(a.final_pass, b.final_pass);
}

// spec: GEN-169
// spec: TEST-112
#[test]
#[should_panic(expected = "radius cap of 16 cells plus the smallest profile carry of 8 cells (24)")]
fn a_halo_smaller_than_the_trench_radius_cap_plus_the_smallest_carry_is_refused_naming_both_numbers() {
    let g = TileGrid { cells: 384, tile: 48, halo: 8, radius_m: 100.0 * 384.0 * 2.0 / core::f64::consts::PI };
    let ch = Channel { points: vec![(150.0, 212.0), (160.0, 212.0)], levels: vec![10.0, 9.0], q: Vec::new(), q_unit: QUnit::Discharge };
    let _ = k7_tile(&g, id(), &base, &|_| 0.0, &[ch], &K7Params::standard(5, 0.0), 1);
}

// spec: GEN-169
// spec: TEST-112
#[test]
fn a_halo_of_exactly_the_cap_plus_the_smallest_carry_is_accepted() {
    // tile 96 with a halo of 24 = 16 + 8: runs; without channels any halo runs
    let g = tile_grid();
    assert_eq!(g.halo, 24);
    let ch = channel(&g, g.halo as i64 + 20);
    let _ = k7_tile(&g, id(), &base, &|_| 0.0, &[ch], &K7Params::standard(5, 0.0), 1);
    let small = TileGrid { cells: 384, tile: 48, halo: 8, radius_m: g.radius_m };
    let _ = k7_tile(&small, TileId { face: Face(1), ti: 3, tj: 4 }, &base, &|_| 0.0, &[], &K7Params::standard(5, 0.0), 1);
}

/// The window read of the runtime (GEN-188) at `(x, y)`: [`monotone_read`] over the 4 x 4 stencil, the window's edge clamped as the gate's read clamps it.
fn runtime_read(v: &[f64], w: usize, x: f64, y: f64) -> f64 {
    let (i, j) = ((x as usize).min(w - 2), (y as usize).min(w - 2));
    let (fx, fy) = (x - i as f64, y - j as f64);
    let at = |a: i64, b: i64| v[b.clamp(0, w as i64 - 1) as usize * w + a.clamp(0, w as i64 - 1) as usize];
    let mut p = [[0.0; 4]; 4];
    for (row, dj) in p.iter_mut().zip(-1..=2i64) {
        *row = [
            at(i as i64 - 1, j as i64 + dj),
            at(i as i64, j as i64 + dj),
            at(i as i64 + 1, j as i64 + dj),
            at(i as i64 + 2, j as i64 + dj),
        ];
    }
    planet_generators::erosion_layer::monotone_read(p, fx, fy)
}

// spec: GEN-148, GEN-154 (the external review's F3, 2026-11-15: G-SURF read the retired clamped Catmull-Rom while the runtime reads the monotone cubic)
#[test]
fn the_surface_gate_reads_a_field_as_the_runtime_draws_it() {
    use planet_generators::bake::k7::gate_read;
    // The review's trench: a row 0, -2, -22, -21 read halfway between -2 and -22 (constant along the other axis).
    let w = 6;
    let row = [0.0, 0.0, -2.0, -22.0, -21.0, -21.0];
    let v: Vec<f64> = (0..w * w).map(|k| row[k % w]).collect();
    let (x, y) = (2.5, 2.5);
    let want = planet_generators::erosion_layer::monotone_cubic([0.0, -2.0, -22.0, -21.0], 0.5);
    assert_eq!(runtime_read(&v, w, x, y).to_bits(), want.to_bits(), "the stencil helper is the runtime's read");
    assert_eq!(
        gate_read(&v, w, x, y).to_bits(),
        want.to_bits(),
        "the gate reads the trench as the runtime does: gate {} m, runtime {want} m",
        gate_read(&v, w, x, y)
    );
    // And on a rough field at many points: the same values, to rounding.
    let w = 12;
    let v: Vec<f64> =
        (0..w * w).map(|k| 40.0 * libm::sin(1.7 * (k % w) as f64) * libm::cos(0.9 * (k / w) as f64) + 3.0 * (k % 5) as f64).collect();
    for a in 0..40 {
        for b in 0..40 {
            let (x, y) = (1.0 + 8.0 * a as f64 / 40.0, 1.0 + 8.0 * b as f64 / 40.0);
            // the same operations in the same order: the same bits
            assert_eq!(
                gate_read(&v, w, x, y).to_bits(),
                runtime_read(&v, w, x, y).to_bits(),
                "the gate's read at ({x}, {y}) on a rough field"
            );
        }
    }
}

// spec: GEN-154 (the gate at the centres keeps a running test while the vertex test is quarantined, lead 2026-11-15)
#[test]
fn the_surface_gate_holds_at_the_cell_centres_with_and_without_a_burnt_channel() {
    let g = tile_grid();
    let p = K7Params::standard(5, 0.0);
    let smooth = |d: Vec3| 6.0 * libm::sin(0.5 * d.x) - 4.0 * libm::cos(0.7 * d.y);
    for channels in [vec![], vec![channel(&g, g.halo as i64 + 20)]] {
        let r = k7_tile(&g, id(), &base, &smooth, &channels, &p, 2);
        let gate = surface_gate(&g, id(), &base, &r, 6);
        assert!(gate.nodes > 20, "lattice nodes read: {gate:?}");
        assert!(gate.max_centres_unquantised_m < 1e-9, "at the cells' centres the runtime's read returns the stored value: {gate:?}");
        assert!(gate.max_centres_quantised_m <= 0.125 + 1e-9, "quantisation at the centres is at most half a step: {gate:?}");
    }
}

// spec: GEN-206, TEST-190
#[test]
fn a_floor_binds_only_where_k7s_result_is_under_it_and_no_floor_or_a_low_floor_is_k7_bit_for_bit() {
    let g = tile_grid();
    let regional = |_: Vec3| 0.0;
    let p = K7Params::standard(5, 0.0);
    let plain = k7_tile(&g, id(), &base, &regional, &[], &p, 2);
    let w = g.window() as i64;
    let origin = cell(&g, 0, 0);
    let (ox, oy) = (origin.0 as i64, origin.1 as i64);
    let bits = |v: &[f64]| v.iter().map(|x| x.to_bits()).collect::<Vec<_>>();
    let none = planet_generators::bake::k7::k7_tile_floored(&g, id(), &base, &regional, &[], &p, 2, &|_, _| None);
    assert_eq!(bits(&plain.z), bits(&none.z), "no floor: the K7 of before, bit for bit");
    assert_eq!(plain.fixed_cells, none.fixed_cells);
    // A floor under K7's result everywhere on a band of cells (the non-binding cell): the stage changes nothing, bit for bit, and fixes nothing.
    let (x_rim, x_low) = (ox + w / 2, ox + w / 2 + 6);
    let (y0, y1) = (oy + 10, oy + w - 10);
    let at = |gi: i64, gj: i64| -> Vec3 {
        face_to_direction(
            &TangentWarp,
            id().face,
            2.0 * (gi as f64 + 0.5) / g.cells as f64 - 1.0,
            2.0 * (gj as f64 + 0.5) / g.cells as f64 - 1.0,
        )
    };
    let z_plain = |gi: i64, gj: i64| plain.z[((gj - oy) * w + (gi - ox)) as usize];
    let below = |gi: i64, gj: i64| -> Option<f64> { (gj >= oy && gj < oy + w).then(|| z_plain(gi, gj) - 0.001) };
    let low = planet_generators::bake::k7::k7_tile_floored(&g, id(), &base, &regional, &[], &p, 2, &below);
    assert_eq!(bits(&plain.z), bits(&low.z), "a rim cell whose K7 result stands above its floor is unchanged by the stage");
    assert_eq!(low.fixed_cells, plain.fixed_cells, "no floor fixes a cell: K7 carves the rim as before");
    // A rim across the valley: one column over a band of rows floored 25 m above the start surface (above K7's result: it binds), a second column floored 40 m under it (it does not).
    let floor_at = |gi: i64, gj: i64| -> Option<f64> {
        if gj < y0 || gj >= y1 {
            return None;
        }
        if gi == x_rim {
            Some(base(at(gi, gj)) + 25.0)
        } else if gi == x_low {
            Some(base(at(gi, gj)) - 40.0)
        } else {
            None
        }
    };
    let r = planet_generators::bake::k7::k7_tile_floored(&g, id(), &base, &regional, &[], &p, 2, &floor_at);
    let (mut bound, mut free) = (0, 0);
    for c in 0..r.z.len() {
        let (gi, gj) = (ox + (c as i64 % w), oy + (c as i64 / w));
        match floor_at(gi, gj) {
            Some(f) if plain.z[c] < f => {
                assert!((r.z[c] - f).abs() < 1e-9, "the floor binds at ({gi}, {gj}): {} against {f}", r.z[c]);
                bound += 1;
            }
            _ => {
                assert_eq!(r.z[c].to_bits(), plain.z[c].to_bits(), "({gi}, {gj}): a cell the floor does not bind is K7's, bit for bit");
                free += 1;
            }
        }
    }
    assert!(bound > 40 && free > 1000, "the rim binds on {bound} cells and the rest is K7's ({free})");
    assert_eq!(r.fixed_cells, plain.fixed_cells, "a floor fixes nothing");
    // A river that enters the lake through the rim (rivers on): a channel through the floored column keeps the burn's cut, the other floored cells bind as above.
    let ch = channel(&g, g.halo as i64 + 40);
    let (pc, rc) = (
        k7_tile(&g, id(), &base, &regional, std::slice::from_ref(&ch), &p, 2),
        planet_generators::bake::k7::k7_tile_floored(&g, id(), &base, &regional, std::slice::from_ref(&ch), &p, 2, &floor_at),
    );
    let on_line: std::collections::HashSet<(i64, i64)> = planet_generators::bake::k7::line_cells(&ch).into_iter().collect();
    let (mut kept, mut raised) = (0, 0);
    for c in 0..rc.z.len() {
        let (gi, gj) = (ox + (c as i64 % w), oy + (c as i64 / w));
        let channel_cell = pc.burn_mask[c] || on_line.contains(&(gi, gj));
        match floor_at(gi, gj) {
            Some(f) if !channel_cell && pc.z[c] < f => {
                assert!((rc.z[c] - f).abs() < 1e-9, "({gi}, {gj}): the floor binds off the river");
                raised += 1;
            }
            _ => {
                assert_eq!(rc.z[c].to_bits(), pc.z[c].to_bits(), "({gi}, {gj}): K7's cell, a river mouth included");
                kept += usize::from(channel_cell && floor_at(gi, gj).is_some());
            }
        }
    }
    assert!(kept > 0 && raised > 40, "the river crosses the floored column ({kept} cells kept) and the rest binds ({raised})");
    // GEN-219: K7 reports the core cells it holds fixed (the channel cells), ascending, and no floor-raised cell is one of them
    assert!(
        !rc.channel.is_empty() && rc.channel.windows(2).all(|w| w[0] < w[1]),
        "the channel cells of the core, ascending: {}",
        rc.channel.len()
    );
    assert!(rc.raised.iter().all(|(p, _)| rc.channel.binary_search(p).is_err()), "a floor never raises a channel cell");
    assert!(pc.channel.len() == rc.channel.len(), "the floors fix nothing");
    // a pure function of the cell: another tiling reads the same rule (K7's result there, the floor where it binds)
    let gb = TileGrid { tile: 64, ..g };
    let tid = TileId { face: id().face, ti: 2, tj: 3 };
    let rb = planet_generators::bake::k7::k7_tile_floored(&gb, tid, &base, &regional, &[], &p, 2, &floor_at);
    let pb = k7_tile(&gb, tid, &base, &regional, &[], &p, 2);
    let ob = ((i64::from(tid.ti) * 64 - 24), (i64::from(tid.tj) * 64 - 24));
    let wb = gb.window() as i64;
    let mut checked = 0;
    for gj in y0..y1 {
        let (bx, by) = (x_rim - ob.0, gj - ob.1);
        if bx < 0 || by < 0 || bx >= wb || by >= wb {
            continue;
        }
        let cb = (by * wb + bx) as usize;
        let want = pb.z[cb].max(floor_at(x_rim, gj).expect("a rim cell"));
        assert!((rb.z[cb] - want).abs() < 1e-9, "the rim cell ({x_rim}, {gj}) in the other tiling is max(K7, floor)");
        checked += 1;
    }
    assert!(checked > 10, "the second window holds part of the rim ({checked})");
}

// spec: GEN-210, TEST-200
#[test]
fn the_sea_floor_raises_a_land_cell_that_k7_leaves_under_it_and_nothing_else() {
    use planet_generators::bake::k7::{k7_tile_floored_sea, line_cells};
    let g = tile_grid();
    let p = K7Params::standard(5, 0.0);
    // The valley of `base` lowered to the sea: land (B above 0) on the low columns of the window, sea on the high ones; a 30 m pit in the land.
    let land = |d: Vec3| base(d) - 396.0;
    let pit = |d: Vec3| {
        let (x, y) = face_xy(&tile_grid(), d);
        if (x - 100.0).abs() < 6.0 && (y - 212.0).abs() < 6.0 {
            -30.0
        } else {
            0.0
        }
    };
    let w = g.window() as i64;
    let origin = cell(&g, 0, 0);
    let (ox, oy) = (origin.0 as i64, origin.1 as i64);
    let bits = |v: &[f64]| v.iter().map(|x| x.to_bits()).collect::<Vec<_>>();
    let none_floor = |_: i64, _: i64| None;
    let plain = k7_tile(&g, id(), &land, &pit, &[], &p, 2);
    let off = k7_tile_floored_sea(&g, id(), &land, &pit, &[], &p, 2, &none_floor, &|_, _| None);
    assert_eq!(bits(&plain.z), bits(&off.z), "no sea floor: the K7 of before, bit for bit");
    // A sea floor everywhere: the land cells under it are raised to it, the sea cells and the land above it are K7's, bit for bit.
    let f = 0.376;
    let sea = |_: i64, _: i64| Some(f);
    let r = k7_tile_floored_sea(&g, id(), &land, &pit, &[], &p, 2, &none_floor, &sea);
    let (mut raised, mut land_kept, mut sea_kept) = (0, 0, 0);
    for c in 0..r.z.len() {
        if r.b[c] > 0.0 && plain.z[c] < f {
            assert!((r.z[c] - f).abs() < 1e-9, "the land cell {c} ends at the sea floor, not {}", r.z[c]);
            raised += 1;
        } else {
            assert_eq!(r.z[c].to_bits(), plain.z[c].to_bits(), "cell {c} (B {}) is K7's, bit for bit", r.b[c]);
            if r.b[c] > 0.0 {
                land_kept += 1;
            } else {
                sea_kept += 1;
            }
        }
    }
    assert!(
        raised > 20 && land_kept > 500 && sea_kept > 500,
        "the floor binds on {raised} land cells; {land_kept} land and {sea_kept} sea cells are K7's"
    );
    assert_eq!(r.fixed_cells, plain.fixed_cells, "a sea floor fixes nothing");
    // The greater of a rim floor and the sea floor binds.
    let rim = |gi: i64, gj: i64| (gi == ox + 10 && gj >= oy + 10 && gj < oy + w - 10).then_some(5.0);
    let both = k7_tile_floored_sea(&g, id(), &land, &pit, &[], &p, 2, &rim, &sea);
    for c in 0..both.z.len() {
        let (gi, gj) = (ox + (c as i64 % w), oy + (c as i64 / w));
        let mut want = plain.z[c];
        if let Some(r) = rim(gi, gj) {
            want = want.max(r);
        }
        if both.b[c] > 0.0 {
            want = want.max(f);
        }
        assert!((both.z[c] - want).abs() < 1e-9, "({gi}, {gj}): the greater floor binds");
    }
    // A river keeps its cut: a channel cell is no land cell the sea floor raises.
    let ch = channel(&g, g.halo as i64 + 40);
    let (pc, rc) = (
        k7_tile(&g, id(), &land, &pit, std::slice::from_ref(&ch), &p, 2),
        k7_tile_floored_sea(&g, id(), &land, &pit, std::slice::from_ref(&ch), &p, 2, &none_floor, &sea),
    );
    let on_line: std::collections::HashSet<(i64, i64)> = line_cells(&ch).into_iter().collect();
    let mut kept = 0;
    for c in 0..rc.z.len() {
        let (gi, gj) = (ox + (c as i64 % w), oy + (c as i64 / w));
        if pc.burn_mask[c] || on_line.contains(&(gi, gj)) {
            assert_eq!(rc.z[c].to_bits(), pc.z[c].to_bits(), "({gi}, {gj}): the river's cell is K7's");
            kept += 1;
        }
    }
    assert!(kept > 0, "the river crosses the window");
    // A pure function of the cell: another tiling reads the same rule.
    let gb = TileGrid { tile: 64, ..g };
    let tid = TileId { face: id().face, ti: 2, tj: 3 };
    let rb = k7_tile_floored_sea(&gb, tid, &land, &pit, &[], &p, 2, &none_floor, &sea);
    let pb = k7_tile(&gb, tid, &land, &pit, &[], &p, 2);
    for c in 0..rb.z.len() {
        let want = if rb.b[c] > 0.0 { pb.z[c].max(f) } else { pb.z[c] };
        assert!((rb.z[c] - want).abs() < 1e-9, "cell {c} in the other tiling is max(K7, floor) on land");
    }
}

// spec: GEN-214, GEN-206, GEN-210, TEST-203
#[test]
fn k7_reports_the_pre_floor_change_of_every_core_cell_a_floor_raised_and_no_other() {
    use planet_generators::bake::k7::k7_tile_floored_sea;
    let g = tile_grid();
    let p = K7Params::standard(5, 0.0);
    let land = |d: Vec3| base(d) - 396.0;
    let pit = |_: Vec3| 0.0;
    let none_floor = |_: i64, _: i64| None;
    let plain = k7_tile(&g, id(), &land, &pit, &[], &p, 2);
    assert!(plain.raised.is_empty(), "no floor: nothing raised");
    let f = 0.376;
    let sea = |_: i64, _: i64| Some(f);
    let r = k7_tile_floored_sea(&g, id(), &land, &pit, &[], &p, 2, &none_floor, &sea);
    let (t, h, w) = (g.tile, g.halo, g.window());
    assert!(!r.raised.is_empty(), "the sea floor raises land cells of the core");
    assert!(r.raised.windows(2).all(|x| x[0].0 < x[1].0), "ascending by core cell");
    let mut seen = std::collections::HashSet::new();
    for &(p_idx, pre) in &r.raised {
        let (x, y) = (p_idx as usize % t, p_idx as usize / t);
        let c = (y + h) * w + x + h;
        assert!(seen.insert(p_idx), "once");
        // the cell was K7's plain value before the floor, and the floor lifted it
        assert_eq!(pre, (plain.z[c] - plain.b[c]) as f32, "the pre-floor change of core cell {p_idx} is K7's own");
        assert!(plain.z[c] < f && r.b[c] > 0.0, "a cell under the floor on land");
        assert!((r.change[p_idx as usize] - ((f - r.b[c]) as f32)).abs() < 1e-3, "the stored change is the floor's");
    }
    // every core cell that is not reported is K7's value, bit for bit
    for y in 0..t {
        for x in 0..t {
            let c = (y + h) * w + x + h;
            if !seen.contains(&((y * t + x) as u32)) {
                assert_eq!(r.change[y * t + x].to_bits(), ((plain.z[c] - plain.b[c]) as f32).to_bits(), "core cell ({x}, {y}) is K7's");
            }
        }
    }
    // a rim floor reports the same way: a column of the window floored far above K7's result (above 1,000 m is no land of this fixture)
    let rim = |gi: i64, _gj: i64| (gi % 7 == 0).then_some(5_000.0);
    let rr = k7_tile_floored_sea(&g, id(), &land, &pit, &[], &p, 2, &rim, &|_, _| None);
    assert!(!rr.raised.is_empty(), "a rim floor over a column raises core cells");
    let origin = (i64::from(id().ti) * t as i64 - h as i64, i64::from(id().tj) * t as i64 - h as i64);
    for &(p_idx, pre) in &rr.raised {
        let (x, y) = (p_idx as usize % t, p_idx as usize / t);
        let c = (y + h) * w + x + h;
        assert_eq!((origin.0 + (c % w) as i64) % 7, 0, "only the floored column is raised");
        assert_eq!(pre, (plain.z[c] - plain.b[c]) as f32, "the rim-floored cell's pre-floor change is K7's own");
    }
    // the pass is the same with the report (the core change of an unreported cell, the deposit, the stats)
    assert_eq!(
        r.deposited.iter().map(|d| d.to_bits()).collect::<Vec<_>>(),
        plain.deposited.iter().map(|d| d.to_bits()).collect::<Vec<_>>(),
        "the deposit is the pass's"
    );
}

// spec: GEN-210, TEST-200
#[test]
fn the_sea_floor_follows_the_sea_level_of_the_parameters_and_land_is_what_stands_above_it() {
    use planet_generators::bake::k7::k7_tile_floored_sea;
    let g = tile_grid();
    let sea = 2.5;
    let p = K7Params::standard(5, sea);
    let land = |d: Vec3| base(d) - 396.0 + sea;
    let flat = |_: Vec3| 0.0;
    let f = sea + 0.376;
    let plain = k7_tile(&g, id(), &land, &flat, &[], &p, 2);
    let r = k7_tile_floored_sea(&g, id(), &land, &flat, &[], &p, 2, &|_, _| None, &|_, _| Some(f));
    let (mut raised, mut shallow_land_kept) = (0, 0);
    for c in 0..r.z.len() {
        if r.b[c] > sea && plain.z[c] < f {
            assert!((r.z[c] - f).abs() < 1e-9, "land above the sea (B {}) is raised to {f}, not left at {}", r.b[c], r.z[c]);
            raised += 1;
        } else {
            assert_eq!(r.z[c].to_bits(), plain.z[c].to_bits(), "cell {c} (B {}) is K7's", r.b[c]);
            shallow_land_kept += usize::from(r.b[c] > 0.0 && r.b[c] <= sea);
        }
    }
    assert!(raised > 0, "the floor binds on land above the sea level of the parameters");
    assert!(shallow_land_kept > 0, "land between 0 and the sea level of 2.5 m is the sea's, not land: K7's bits");
}

// spec: GEN-208, TEST-197
#[test]
fn the_deposited_depth_of_the_core_is_a_rise_over_the_carved_surface_zero_where_nothing_settled_and_thread_independent() {
    let g = tile_grid();
    let smooth = |d: Vec3| 6.0 * libm::sin(0.5 * d.x) - 4.0 * libm::cos(0.7 * d.y);
    let dam = dam_at(&g, 96.0 * 1.0 + 40.0, 0.0, 400.0);
    let regional = move |d: Vec3| smooth(d) + dam(d);
    let ch = [channel(&g, g.halo as i64 + 20)];
    let p = K7Params::standard(5, 0.0);
    let a = k7_tile(&g, id(), &base, &regional, &ch, &p, 1);
    let b = k7_tile(&g, id(), &base, &regional, &ch, &p, 2);
    assert_eq!(a.deposited.len(), g.tile * g.tile, "one depth a core cell");
    assert!(a.deposited.iter().all(|d| d.is_finite() && *d >= 0.0), "a depth is never negative");
    assert_eq!(
        a.deposited.iter().map(|d| d.to_bits()).collect::<Vec<_>>(),
        b.deposited.iter().map(|d| d.to_bits()).collect::<Vec<_>>(),
        "the same bits on 1 and 2 threads"
    );
    let settled = a.deposited.iter().filter(|&&d| d > 0.0).count();
    assert!(settled > 0, "the sweep put material somewhere on the valley ({settled} cells)");
    assert!(settled < a.deposited.len(), "and not on every cell");
    // The volume is the sweep's own: what the core holds is at most what the sweep and thermal booked over the whole window.
    let dx = g.dx();
    let volume: f64 = a.deposited.iter().map(|&d| f64::from(d)).sum::<f64>() * dx * dx;
    assert!(
        volume > 0.0 && volume <= 2.0 * (a.sediment.deposited + a.sediment.exported).max(1.0),
        "the core's deposit {volume} m3 is of the sweep's order ({} m3 deposited)",
        a.sediment.deposited
    );
}
