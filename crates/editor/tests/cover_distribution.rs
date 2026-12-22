//! SPIKE-168 tier A (S-Instancing-2 P2): the cover-distribution model on synthetic fields. Spike branch only; spec IDs are the
//! proposal's gate rows (ADR 0147 draft consequences) until a spec delta exists.
//! Run: `cargo xtask heavy cargo test --release -p planet-editor --test cover_distribution -- --nocapture`

use std::collections::BTreeMap;

use planet_core::cube::face_to_direction;
use planet_core::{Face, TangentWarp, TileId, Vec3};
use planet_editor::cover_distribution::{
    blue_table_points, fnv1a64, generate_blue_table, higher_density_at, p2_first_values, pair_correlation, place_cell_dist, quadrat_vmr,
    quantise_blue_table, ClumpMask, DistMark, DistTable, Footprint, HigherTier, MaskParams, MaskSource, Stencil, TierCheck,
    BLUE_TABLE_BYTES, BLUE_TABLE_HASH, BLUE_TABLE_SIZE,
};
use planet_editor::cover_patch::{footprint_radius_m, instance_bits, x2_kind_table, LocalFrame, BOULDER, GRASS, SCREE};
use planet_editor::cover_suitability::{
    canonical_surface_normal, place_cell_with, placement_level_for_edge, CoverClass, CoverKindTable, PlacementCellResult,
};
use planet_world_def::surface_material::SurfaceMaterialTable;

const R: f64 = 6_371_000.0;
const SEED: u64 = 7;
const BASELINE_M: f64 = 4.8;

fn centre() -> Vec3 {
    face_to_direction(&TangentWarp, Face(0), 0.123, -0.071)
}

/// X2's synthetic meadow plain rising into a 38-degree rock flank (tests/cover_patch.rs).
fn height(d: Vec3) -> f64 {
    let f = LocalFrame::new(centre(), R);
    let (x, y) = f.xy(d);
    let ramp = ((x - 10.0 + 6.0 * libm::sin(y / 17.0)) / 8.0).clamp(-30.0, 30.0);
    0.78 * 8.0 * libm::log(1.0 + libm::exp(ramp))
}

fn drivers(d: Vec3) -> ([f64; 11], Option<usize>) {
    let (_, slope) = canonical_surface_normal(d, R, 38.0, &height);
    ([libm::cos(slope.to_radians()), 600.0 + height(d), 0.0, 11.0, 900.0, 0.4, 0.5, 0.6, 0.0, 0.0, 0.5], None)
}

fn flat(_: Vec3) -> ([f64; 11], Option<usize>) {
    ([1.0, 300.0, 0.0, 12.0, 900.0, 0.4, 0.5, 0.6, 0.0, 0.0, 0.5], None)
}

fn cells_around(level: u8, half: i64) -> Vec<TileId> {
    let c = TileId::from_direction(&TangentWarp, centre(), level);
    let mut v = Vec::new();
    for dy in -half..=half {
        for dx in -half..=half {
            v.push(TileId::new(c.face(), level, (i64::from(c.x()) + dx) as u32, (i64::from(c.y()) + dy) as u32).unwrap());
        }
    }
    v
}

fn levels() -> (u8, u8) {
    (
        placement_level_for_edge(R, CoverClass::Rock.default_cell_edge_m()),
        placement_level_for_edge(R, CoverClass::GroundCover.default_cell_edge_m()),
    )
}

/// X2's table with rock kinds suitable on flat meadow (uniform-suitability tests): boulder and scree read material 4.
fn uniform_table() -> CoverKindTable {
    let mut t = x2_kind_table();
    for k in &mut t.kinds {
        match k.id {
            BOULDER => {
                k.compat.insert(4, 0.5);
            }
            SCREE => {
                k.compat.insert(4, 0.35);
                k.responses.retain(|r| r.channel != 0);
            }
            _ => {}
        }
    }
    t
}

type Placed = Vec<(PlacementCellResult, Vec<DistMark>)>;

#[allow(clippy::too_many_arguments)]
fn place_dist(
    cells: &[TileId],
    class: CoverClass,
    table: &CoverKindTable,
    dist: &DistTable,
    drv: &(dyn Fn(Vec3) -> ([f64; 11], Option<usize>) + Sync),
    h: &(dyn Fn(Vec3) -> f64 + Sync),
    higher: Option<&HigherTier>,
    threads: usize,
) -> Placed {
    place_dist_seed(cells, class, table, dist, drv, h, higher, threads, SEED)
}

#[allow(clippy::too_many_arguments)]
fn place_dist_seed(
    cells: &[TileId],
    class: CoverClass,
    table: &CoverKindTable,
    dist: &DistTable,
    drv: &(dyn Fn(Vec3) -> ([f64; 11], Option<usize>) + Sync),
    h: &(dyn Fn(Vec3) -> f64 + Sync),
    higher: Option<&HigherTier>,
    threads: usize,
    seed: u64,
) -> Placed {
    let mat = SurfaceMaterialTable::earth();
    let run = |chunk: &[TileId]| -> Placed {
        chunk.iter().map(|&c| place_cell_dist(c, class, R, seed, &mat, table, dist, drv, h, &|_| 0.0, BASELINE_M, higher)).collect()
    };
    if threads <= 1 {
        run(cells)
    } else {
        let size = cells.len().div_ceil(threads).max(1);
        std::thread::scope(|s| {
            let hs: Vec<_> = cells.chunks(size).map(|ch| s.spawn(move || run(ch))).collect();
            hs.into_iter().flat_map(|h| h.join().unwrap()).collect()
        })
    }
}

fn footprints(rocks: &Placed, dist: &DistTable) -> Vec<Footprint> {
    let mut v: Vec<(u64, usize, Footprint)> = Vec::new();
    for (res, marks) in rocks {
        for (k, (i, m)) in res.instances.iter().zip(marks.iter()).enumerate() {
            let s = if dist.kind(i.kind_id).is_some() { m.scale } else { 1.0 };
            v.push((res.cell.raw(), k, Footprint { p: i.dir * R, r: footprint_radius_m(i.kind_id, i.dir) * s }));
        }
    }
    v.sort_by_key(|a| (a.0, a.1));
    v.into_iter().map(|x| x.2).collect()
}

/// Expected rock density per kind from the rock tier's suitability on the uniform field (flat drivers everywhere); `local`
/// multiplies by each rock kind's own mask factor at the direction.
fn rock_density(table: &CoverKindTable, dist: &DistTable, local: bool) -> impl Fn(Vec3) -> Vec<(f64, f64, f64)> + Sync {
    rock_density_seed(table, dist, local, SEED)
}

fn rock_density_seed(table: &CoverKindTable, dist: &DistTable, local: bool, seed: u64) -> impl Fn(Vec3) -> Vec<(f64, f64, f64)> + Sync {
    let mat = SurfaceMaterialTable::earth();
    let res = planet_editor::cover_suitability::evaluate_cover_suitability(&mat, table, flat(centre()).0, None, 0.0, 0.0);
    let ku: Vec<(u16, f64)> = res.kinds.iter().filter(|k| k.class == CoverClass::Rock).map(|k| (k.id, k.suitability)).collect();
    let dist = dist.clone();
    move |d| higher_density_at(&dist, &ku, 6.0, d, R, seed, local)
}

/// Rock density from the suitability at each direction's own drivers (the regional normaliser on a non-uniform field: gates
/// not applied, as the normaliser reads suitability only).
fn rock_density_field(
    table: &CoverKindTable,
    dist: &DistTable,
    drv: &'static (dyn Fn(Vec3) -> ([f64; 11], Option<usize>) + Sync),
    seed: u64,
) -> impl Fn(Vec3) -> Vec<(f64, f64, f64)> + Sync {
    let mat = SurfaceMaterialTable::earth();
    let table = table.clone();
    let dist = dist.clone();
    move |d| {
        let res = planet_editor::cover_suitability::evaluate_cover_suitability(&mat, &table, drv(d).0, None, 0.0, 0.0);
        let ku: Vec<(u16, f64)> = res.kinds.iter().filter(|k| k.class == CoverClass::Rock).map(|k| (k.id, k.suitability)).collect();
        higher_density_at(&dist, &ku, 6.0, d, R, seed, false)
    }
}

fn rock_reach(table: &CoverKindTable, dist: &DistTable) -> f64 {
    dist.footprint_reach(&table.kinds.iter().filter(|k| k.class == CoverClass::Rock).collect::<Vec<_>>())
}

fn xy_of(res: &Placed, kind: u16) -> Vec<(f64, f64)> {
    let f = LocalFrame::new(centre(), R);
    res.iter().flat_map(|(r, _)| r.instances.iter().filter(move |i| i.kind_id == kind).map(|i| f.xy(i.dir))).collect()
}

fn count(res: &Placed, kind: u16, half: f64) -> usize {
    xy_of(res, kind).iter().filter(|p| p.0.abs() <= half && p.1.abs() <= half).count()
}

// spec: P2 gate "neutral bit-identical to ADR 0145" (ADR 0147 draft consequences), CON-14
#[test]
fn p2_neutral_terms_are_bit_identical_to_x2_placement() {
    let mat = SurfaceMaterialTable::earth();
    let table = x2_kind_table();
    let neutral = DistTable::neutral(&table);
    let (lr, lg) = levels();
    for (lvl, class, half) in [(lr, CoverClass::Rock, 1), (lg, CoverClass::GroundCover, 2)] {
        for c in cells_around(lvl, half) {
            let a = place_cell_with(c, class, R, SEED, &mat, &table, &drivers, &height, &|_| 0.0, BASELINE_M);
            let (b, _) = place_cell_dist(c, class, R, SEED, &mat, &table, &neutral, &drivers, &height, &|_| 0.0, BASELINE_M, None);
            assert_eq!(a.candidate_count, b.candidate_count, "{class:?} {c:?}");
            assert_eq!(instance_bits(&a.instances), instance_bits(&b.instances), "{class:?} {c:?}: neutral differs from X2");
            for (x, y) in a.instances.iter().zip(b.instances.iter()) {
                assert_eq!((x.thin_rank_u16, x.yaw_rad.to_bits()), (y.thin_rank_u16, y.yaw_rad.to_bits()));
            }
        }
    }
}

// spec: P2 gate "mask mean and orientation flat" (ADR 0147 draft decision 2), CON-30
#[test]
fn p2_clump_mask_mean_is_phi_and_orientation_flat() {
    let sites = [
        ("face centre", face_to_direction(&TangentWarp, Face(0), 0.0, 0.0)),
        ("face edge", face_to_direction(&TangentWarp, Face(0), 0.9999, 0.3)),
        ("cube corner", face_to_direction(&TangentWarp, Face(0), 0.9999, 0.9999)),
        ("diagonal", Vec3::new(1.0, 1.0, 1.0).normalized()),
    ];
    for params in [
        MaskParams { scale_m: 25.0, phi: 0.35, salt: 0x7273 },
        MaskParams { scale_m: 15.0, phi: 0.40, salt: 0x7363 },
        MaskParams { scale_m: 6.0, phi: 0.60, salt: 0x6d67 },
    ] {
        let m = ClumpMask::new(params, SEED);
        assert!(m.cap_tail() < 1e-9, "count cap tail {} for {params:?}", m.cap_tail());
        // Mean over 20 000 hashed directions on the whole sphere.
        let n = 20_000u64;
        let mut s = 0.0;
        for i in 0..n {
            let h = |k: u64| (planet_core::hash::hash_u64s(0x5eed, &[i, k]) >> 11) as f64 / (1u64 << 53) as f64;
            let z = 2.0 * h(0) - 1.0;
            let a = core::f64::consts::TAU * h(1);
            let rr = libm::sqrt(1.0 - z * z);
            s += m.eval(Vec3::new(rr * libm::cos(a), rr * libm::sin(a), z) * R);
        }
        let mean = s / n as f64;
        let se = libm::sqrt(params.phi * (1.0 - params.phi) / n as f64);
        println!("mask {params:?}: sphere mean {mean:.4} (phi {}, se {se:.4}), mu {:.2}", params.phi, m.mu);
        assert!((mean - params.phi).abs() < 4.0 * se, "mean {mean} vs phi {}", params.phi);
        // Orientation: variogram at lag L/2 along four tangent directions at each site; and the local mean.
        for (name, site) in sites {
            let f = LocalFrame::new(site, R);
            let lag = 0.5 * params.scale_m;
            let mut vg = [0.0f64; 4];
            let mut mean_local = 0.0;
            let k = 3000u64;
            let span = 120.0 * params.scale_m;
            for i in 0..k {
                let h = |j: u64| (planet_core::hash::hash_u64s(0x0e1e, &[i, j]) >> 11) as f64 / (1u64 << 53) as f64;
                let (x, y) = ((h(0) - 0.5) * span, (h(1) - 0.5) * span);
                let v0 = m.eval(f.dir(x, y) * R);
                mean_local += v0;
                let s2 = core::f64::consts::FRAC_1_SQRT_2;
                for (d, (ex, ey)) in [(1.0, 0.0), (0.0, 1.0), (s2, s2), (s2, -s2)].into_iter().enumerate() {
                    let v1 = m.eval(f.dir(x + ex * lag, y + ey * lag) * R);
                    vg[d] += (v1 - v0) * (v1 - v0);
                }
            }
            mean_local /= k as f64;
            let (lo, hi) = vg.iter().fold((f64::INFINITY, 0.0f64), |(a, b), &x| (a.min(x), b.max(x)));
            println!(
                "  {name}: local mean {mean_local:.3}, variogram E/N/NE/NW {:.1}/{:.1}/{:.1}/{:.1}, max/min {:.3}",
                vg[0],
                vg[1],
                vg[2],
                vg[3],
                hi / lo
            );
            assert!(hi / lo < 1.15, "{name}: anisotropic mask, variogram {vg:?}");
            assert!((mean_local - params.phi).abs() < 0.05, "{name}: local mean {mean_local}");
        }
    }
}

// spec: P2 gates "window mean per kind", "g(r) and VMR above neutral when clustered", CON-14 threads
#[test]
fn p2_uniform_field_keeps_window_means_and_clusters_the_clustered_kinds() {
    let table = uniform_table();
    let neutral = DistTable::neutral(&table);
    let full = p2_first_values();
    let (lr, lg) = levels();
    let zero = |_: Vec3| 0.0;
    let rock_cells = cells_around(lr, 3);
    let rn = place_dist(&rock_cells, CoverClass::Rock, &table, &neutral, &flat, &zero, None, 1);
    let rf = place_dist(&rock_cells, CoverClass::Rock, &table, &full, &flat, &zero, None, 1);
    let rf4 = place_dist(&rock_cells, CoverClass::Rock, &table, &full, &flat, &zero, None, 4);
    let bits = |v: &Placed| -> Vec<u64> {
        v.iter()
            .flat_map(|(r, m)| instance_bits(&r.instances).into_iter().chain(m.iter().flat_map(|k| [k.mask.to_bits(), k.scale.to_bits()])))
            .collect()
    };
    assert_eq!(bits(&rf), bits(&rf4), "rock full: 1 vs 4 threads differ");
    let half_r = 480.0;
    let mut report = BTreeMap::new();
    for (kind, name) in [(BOULDER, "boulder"), (SCREE, "scree")] {
        let (cn, cf) = (count(&rn, kind, half_r), count(&rf, kind, half_r));
        let ratio = cf as f64 / cn as f64;
        let (pn, pf) = (xy_of(&rn, kind), xy_of(&rf, kind));
        let edges = [3.0, 6.0, 9.0, 12.0, 18.0, 24.0, 36.0];
        let (gn, gf) = (pair_correlation(&pn, half_r, &edges), pair_correlation(&pf, half_r, &edges));
        let (vn, vf) = (quadrat_vmr(&pn, half_r, 24.0), quadrat_vmr(&pf, half_r, 24.0));
        println!("{name}: neutral {cn} full {cf} ratio {ratio:.3}; VMR(24 m) {vn:.2} -> {vf:.2}; g(r) neutral {gn:.2?} full {gf:.2?}");
        report.insert(name, (ratio, vn, vf, gn.clone(), gf.clone()));
        assert!((ratio - 1.0).abs() < 0.08, "{name}: window mean ratio {ratio:.3}");
        assert!(vf > vn && vf > 1.0, "{name}: VMR {vn:.2} -> {vf:.2}");
        // Below the spacing the neutral stencil is empty (blue noise); the clustered kind keeps close pairs. Over 3-24 m the
        // clustered mean g exceeds neutral (the stencil's shell at one spacing dominates single bins).
        let mean = |g: &[f64]| g[..5].iter().sum::<f64>() / 5.0;
        // The proposal's gate is "above neutral" (no bound set yet; the spec delta sets one).
        assert!(gf[0] > gn[0], "{name}: g(3-6 m) {:.2} vs neutral {:.2}", gf[0], gn[0]);
        assert!(mean(&gf) > mean(&gn), "{name}: mean g(3-24 m) {:.2} vs neutral {:.2}", mean(&gf), mean(&gn));
    }
    // Grass on 9 x 9 L18 cells (about 340 m) over the full rocks; the neutral grass reads no rock (X2 option A).
    let grass_cells = cells_around(lg, 4);
    let fps = footprints(&rf, &full);
    let _ = report;
    let gn = place_dist(&grass_cells, CoverClass::GroundCover, &table, &neutral, &flat, &zero, None, 1);
    let half_g = 160.0;
    let cn = count(&gn, GRASS, half_g);
    let pn = xy_of(&gn, GRASS);
    let edges = [0.5, 1.0, 1.5, 2.0, 3.0, 4.0, 6.0, 8.0];
    let g0 = pair_correlation(&pn, half_g, &edges);
    let vn = quadrat_vmr(&pn, half_g, 4.0);
    for local in [false, true] {
        let dens = rock_density(&table, &full, local);
        let tier = HigherTier::new(fps.clone(), 8.0, R, rock_reach(&table, &full), &dens);
        let gf = place_dist(&grass_cells, CoverClass::GroundCover, &table, &full, &flat, &zero, Some(&tier), 1);
        let gf4 = place_dist(&grass_cells, CoverClass::GroundCover, &table, &full, &flat, &zero, Some(&tier), 4);
        assert_eq!(bits(&gf), bits(&gf4), "grass full: 1 vs 4 threads differ");
        let cf = count(&gf, GRASS, half_g);
        let ratio = cf as f64 / cn as f64;
        let pf = xy_of(&gf, GRASS);
        let g1 = pair_correlation(&pf, half_g, &edges);
        let vf = quadrat_vmr(&pf, half_g, 4.0);
        // Grass expected after suppression at Poisson F (what the normaliser restores) is neutral; also report rock-free share.
        let inside = gf.iter().flat_map(|(r, _)| r.instances.iter()).filter(|i| tier.read(i.dir, 0.0).inside).count();
        println!("grass (normaliser {}): neutral {cn} full {cf} ratio {ratio:.3}; VMR(4 m) {vn:.2} -> {vf:.2}; g(r) neutral {g0:.2?} full {g1:.2?}; inside footprints {inside}", if local { "local" } else { "regional" });
        assert_eq!(inside, 0, "grass inside rock footprints");
        assert!(vf > vn, "grass VMR {vn:.2} -> {vf:.2}");
        // The gate reads the chosen (regional) normaliser only; the local one is a census row. Window bound: the ensemble's
        // (`p2_ensemble_window_mean_bound`).
        if !local {
            assert!((ratio - 1.0).abs() < 0.08, "grass window mean ratio {ratio:.3} (regional normaliser)");
            let mean_scale = gf
                .iter()
                .flat_map(|(r, m)| r.instances.iter().zip(m.iter()))
                .filter(|(i, _)| i.kind_id == GRASS)
                .map(|(_, m)| m.scale)
                .sum::<f64>()
                / gf.iter().flat_map(|(r, _)| r.instances.iter()).filter(|i| i.kind_id == GRASS).count().max(1) as f64;
            println!("grass mean scale (ring term centred on the instance-weighted mean) {mean_scale:.4}");
            assert!((mean_scale - 1.0).abs() < 0.02, "grass mean scale {mean_scale:.4}");
        }
    }
    // Neutral g(r) beyond two spacings is about 1.
    for (k, g) in g0.iter().enumerate().skip(4) {
        assert!((g - 1.0).abs() < 0.1, "neutral grass g at bin {k}: {g:.2}");
    }
}

// spec: P2 "stencil: rank-ordered blue-noise table" (ADR 0147 draft decision 6)
#[test]
fn p2_blue_table_prefixes_are_blue_noise() {
    let t = blue_table_points();
    assert_eq!(t.len(), BLUE_TABLE_SIZE);
    for n in [64usize, 256, 1024, 4096, BLUE_TABLE_SIZE] {
        let r_max = libm::sqrt(1.0 / (2.0 * libm::sqrt(3.0) * n as f64));
        let p = &t[..n];
        let mut dmin = f64::INFINITY;
        let mut sum = 0.0;
        // Brute force on small prefixes; bucketed on large.
        let g = (1.0 / (2.0 * r_max)).floor().max(1.0) as usize;
        let mut grid = vec![Vec::new(); g * g];
        for (i, q) in p.iter().enumerate() {
            grid[((q.1 * g as f64) as usize).min(g - 1) * g + ((q.0 * g as f64) as usize).min(g - 1)].push(i);
        }
        for (i, q) in p.iter().enumerate() {
            let (cx, cy) = (((q.0 * g as f64) as usize).min(g - 1) as i64, ((q.1 * g as f64) as usize).min(g - 1) as i64);
            let mut best = f64::INFINITY;
            for dy in -1..=1i64 {
                for dx in -1..=1i64 {
                    let (x, y) = ((cx + dx).rem_euclid(g as i64) as usize, (cy + dy).rem_euclid(g as i64) as usize);
                    for &j in &grid[y * g + x] {
                        if j != i {
                            let mut ddx = (q.0 - p[j].0).abs();
                            let mut ddy = (q.1 - p[j].1).abs();
                            ddx = ddx.min(1.0 - ddx);
                            ddy = ddy.min(1.0 - ddy);
                            best = best.min(libm::sqrt(ddx * ddx + ddy * ddy));
                        }
                    }
                }
            }
            dmin = dmin.min(best);
            sum += best;
        }
        println!("blue table prefix {n}: NN min {:.3} r_max, mean {:.3} r_max", dmin / r_max, sum / n as f64 / r_max);
        assert!(dmin / r_max > 0.35 && sum / n as f64 / r_max > 0.75, "prefix {n} not blue noise");
    }
}

// spec: P2 "table stencil has no grid at cell borders" (canon: grids must be invisible)
#[test]
fn p2_table_stencil_uniform_density_across_cells() {
    let table = x2_kind_table();
    let mut dist = DistTable::neutral(&table);
    dist.stencil = Stencil::BlueTable;
    let (_, lg) = levels();
    let zero = |_: Vec3| 0.0;
    let res = place_dist(&cells_around(lg, 3), CoverClass::GroundCover, &table, &dist, &flat, &zero, None, 1);
    let f = LocalFrame::new(centre(), R);
    let items: Vec<planet_editor::cover_patch::PatchInstance> = res
        .iter()
        .flat_map(|(r, _)| r.instances.iter().map(|i| planet_editor::cover_patch::PatchInstance::new(r.cell, i.clone(), &f)))
        .collect();
    let edge = libm::sqrt(res[0].0.area_m2);
    let e = planet_editor::cover_patch::edge_stats(&items, edge, 1.0, &|x, y| x.abs() < 2.0 * edge && y.abs() < 2.0 * edge);
    println!("table stencil flat grass: {e:?}");
    assert!((e.strip_over_interior - 1.0).abs() < 0.05, "density step at cell borders: {e:?}");
    assert!(e.uv_chi2_per_dof < 1.5, "in-cell pattern: {e:?}");
    let _ = MaskSource::None;
}

// spec: P2 "table is committed data with a pinned hash" (stencil identity, ADR 0145 point 7(a) and point 8)
#[test]
fn p2_blue_table_is_committed_data_with_pinned_hash() {
    assert_eq!(BLUE_TABLE_BYTES.len(), 4 * BLUE_TABLE_SIZE);
    assert_eq!(fnv1a64(BLUE_TABLE_BYTES), BLUE_TABLE_HASH, "committed table differs from its pinned hash");
    // No two table points coincide (no duplicate candidate inside a cell; the index never wraps).
    let mut q: Vec<[u8; 4]> = BLUE_TABLE_BYTES.chunks(4).map(|c| [c[0], c[1], c[2], c[3]]).collect();
    q.sort_unstable();
    q.dedup();
    assert_eq!(q.len(), BLUE_TABLE_SIZE, "duplicate table points");
}

/// Regenerates the table and compares it with the committed bytes; `P2_WRITE_BLUE_TABLE=1` writes it.
#[test]
#[ignore = "offline generator (about 0.3 s release); run when the generator changes"]
fn p2_blue_table_regenerates() {
    let bytes = quantise_blue_table(&generate_blue_table());
    println!("generated table hash {:#018x}", fnv1a64(&bytes));
    if std::env::var("P2_WRITE_BLUE_TABLE").is_ok() {
        let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("data/blue_table_v1.bin");
        std::fs::write(&p, &bytes).unwrap();
        println!("wrote {}", p.display());
        return;
    }
    assert_eq!(bytes, BLUE_TABLE_BYTES, "generator output differs from the committed table");
}

// spec: P2 "mask hash folds the placement seed" (review F5), CON-05
#[test]
fn p2_clump_mask_depends_on_the_seed() {
    let p = MaskParams { scale_m: 25.0, phi: 0.35, salt: 0x7273 };
    let (a, b, a2) = (ClumpMask::new(p, 7), ClumpMask::new(p, 8), ClumpMask::new(p, 7));
    let f = LocalFrame::new(centre(), R);
    let (mut same, mut differ) = (0, 0);
    for i in 0..1000u64 {
        let h = |k: u64| (planet_core::hash::hash_u64s(0x5eed, &[i, k]) >> 11) as f64 / (1u64 << 53) as f64;
        let d = f.dir((h(0) - 0.5) * 2000.0, (h(1) - 0.5) * 2000.0) * R;
        assert_eq!(a.eval(d).to_bits(), a2.eval(d).to_bits());
        if a.eval(d) == b.eval(d) {
            same += 1;
        } else {
            differ += 1;
        }
    }
    println!("mask seed 7 vs 8: {differ} of 1000 directions differ ({same} equal, both-zero gaps included)");
    assert!(differ > 500, "masks of two seeds agree at {same} of 1000 directions");
}

fn tier_checks(table: &CoverKindTable, n_rock: usize, n_grass: usize) -> Vec<TierCheck<'_>> {
    let rock: Vec<_> = table.kinds.iter().filter(|k| k.class == CoverClass::Rock).collect();
    let gc: Vec<_> = table.kinds.iter().filter(|k| k.class == CoverClass::GroundCover).collect();
    vec![
        TierCheck { kinds: rock.clone(), n_max: n_rock, higher: Vec::new(), higher_spacing_m: 0.0 },
        TierCheck { kinds: gc, n_max: n_grass, higher: rock, higher_spacing_m: 6.0 },
    ]
}

// spec: P2 "kind-table refusals: g, phi, cap tail, M_tier x N_max, F_max" (review F4, F11, F1 clip)
#[test]
fn p2_kind_table_refusals() {
    let table = x2_kind_table();
    let full = p2_first_values();
    // Largest neutral counts at the realised edge's upper end (rock 152 m at 6 m, grass 45 m at 1 m).
    let (n_rock, n_grass) = ((152.0f64 * 152.0 / 36.0).round() as usize, 45 * 45);
    full.validate(&tier_checks(&table, n_rock, n_grass)).expect("first values pass");
    let rock: Vec<_> = table.kinds.iter().filter(|k| k.class == CoverClass::Rock).collect();
    let gc: Vec<_> = table.kinds.iter().filter(|k| k.class == CoverClass::GroundCover).collect();
    println!(
        "M_tier rock {:.3} (N_max {n_rock}: {:.0} candidates), grass {:.3} (N_max {n_grass}: {:.0}); table {BLUE_TABLE_SIZE}",
        full.m_tier(&rock, false),
        full.m_tier(&rock, false) * n_rock as f64,
        full.m_tier(&gc, true),
        full.m_tier(&gc, true) * n_grass as f64
    );
    let bad = |f: &dyn Fn(&mut DistTable)| {
        let mut d = full.clone();
        f(&mut d);
        d.validate(&tier_checks(&table, n_rock, n_grass))
    };
    for (name, r) in [
        ("g above 1", bad(&|d| d.kinds[0].g = 1.2)),
        ("phi above PHI_MAX", bad(&|d| d.groups[0].phi = 0.95)),
        (
            "M_tier x N_max above the table",
            bad(&|d| d.kinds[2].affinity = Some(planet_editor::cover_distribution::Affinity { alpha: 4.0, width_m: 2.5 })),
        ),
        ("regional F above F_max", bad(&|d| d.kinds[0].foot_r_sq = 4.0)),
    ] {
        println!("refused ({name}): {r:?}");
        assert!(r.is_err(), "{name} not refused");
    }
}

// spec: P2 "candidate count beyond the table is refused, never wrapped" (review F4)
#[test]
#[should_panic(expected = "beyond the table size")]
fn p2_candidate_count_beyond_the_table_is_refused() {
    let mut table = uniform_table();
    for k in &mut table.kinds {
        if k.id == GRASS {
            k.spacing_m = 0.25;
        }
    }
    let mut dist = DistTable::neutral(&table);
    dist.stencil = Stencil::BlueTable;
    let (_, lg) = levels();
    let zero = |_: Vec3| 0.0;
    let _ = place_dist(&cells_around(lg, 0), CoverClass::GroundCover, &table, &dist, &flat, &zero, None, 1);
}

// spec: P2 "ring and suppression reach from the kind table's maximum footprint" (review F9), ADR 0145 point 6
#[test]
fn p2_planted_large_footprint_suppresses_grass() {
    let table = uniform_table();
    let mut full = p2_first_values();
    full.kinds[0].foot_r_max = 3.0; // boulder up to 3 m, scale hi 1.6: reach 4.8 m
    let reach = rock_reach(&table, &full);
    assert!((reach - 4.8).abs() < 1e-12, "reach {reach}");
    let planted = Footprint { p: centre() * R, r: 4.5 };
    let dens = rock_density(&table, &full, false);
    let tier = HigherTier::new(vec![planted], 8.0, R, reach, &dens);
    let (_, lg) = levels();
    let zero = |_: Vec3| 0.0;
    let g = place_dist(&cells_around(lg, 1), CoverClass::GroundCover, &table, &full, &flat, &zero, Some(&tier), 1);
    let inside = xy_of(&g, GRASS).iter().filter(|p| libm::hypot(p.0, p.1) < 4.5).count();
    let near = xy_of(&g, GRASS).iter().filter(|p| libm::hypot(p.0, p.1) < 7.0).count();
    println!("planted 4.5 m footprint: grass inside {inside}, within 7 m {near}");
    assert_eq!(inside, 0, "grass inside the planted footprint");
    assert!(near > 0, "no grass in the ring");
}

/// X2's table with grass at suitability 1 on every material and no responses (keep fraction 1 at neutral terms).
fn full_grass_table() -> CoverKindTable {
    let mut t = x2_kind_table();
    for k in &mut t.kinds {
        if k.id == GRASS {
            for m in 0..16u16 {
                k.compat.insert(m, 1.0);
            }
            k.responses.clear();
        }
    }
    t
}

// spec: P2 "no grid at cell borders at keep fraction 1" (review F6; canon: grids must be invisible), CON-30
#[test]
fn p2_table_stencil_border_at_keep_fraction_one() {
    let table = full_grass_table();
    let (_, lg) = levels();
    let zero = |_: Vec3| 0.0;
    let f = LocalFrame::new(centre(), R);
    let mut chosen = None;
    for beta in [0.0, 0.5, 0.6, 0.75, 1.0] {
        let mut dist = DistTable::neutral(&table);
        dist.stencil = Stencil::BlueTable;
        dist.border_beta = beta;
        let res = place_dist(&cells_around(lg, 3), CoverClass::GroundCover, &table, &dist, &flat, &zero, None, 1);
        let kept: usize = res.iter().map(|(r, _)| r.instances.len()).sum();
        let cand: usize = res.iter().map(|(r, _)| r.candidate_count).sum();
        let items: Vec<planet_editor::cover_patch::PatchInstance> = res
            .iter()
            .flat_map(|(r, _)| r.instances.iter().map(|i| planet_editor::cover_patch::PatchInstance::new(r.cell, i.clone(), &f)))
            .collect();
        let edge = libm::sqrt(res[0].0.area_m2);
        let e = planet_editor::cover_patch::edge_stats(&items, edge, 1.0, &|x, y| x.abs() < 2.0 * edge && y.abs() < 2.0 * edge);
        println!(
            "beta {beta}: kept {kept} of {cand} ({:.4}); strip/interior {:.3}; nn p1 cross {:.3} m same {:.3} m; close (< 0.25 s) cross {:.4} same {:.4}",
            kept as f64 / cand as f64,
            e.strip_over_interior,
            e.nn_cross_p1_m,
            e.nn_same_p1_m,
            e.close_cross_frac,
            e.close_same_frac
        );
        if beta == planet_editor::cover_distribution::P2_BORDER_BETA {
            chosen = Some(e);
        }
    }
    let e = chosen.expect("chosen beta measured");
    assert!(e.close_cross_frac <= e.close_same_frac + 1e-3, "near pairs across borders: {e:?}");
    assert!(e.nn_cross_p1_m >= 0.5 * e.nn_same_p1_m, "cross-border nearest neighbours too close: {e:?}");
    assert!((e.strip_over_interior - 1.0).abs() < 0.05, "density step at borders: {e:?}");
}

/// The first-value table with every mask salt mixed with `member` (independent clump layouts per ensemble member).
fn salted(d: &DistTable, member: u64) -> DistTable {
    let mut d = d.clone();
    let mix = |s: u64| s ^ planet_core::hash::hash_u64s(0x5a17, &[member]);
    for g in &mut d.groups {
        g.salt = mix(g.salt);
    }
    for k in &mut d.kinds {
        if let MaskSource::Own(p) | MaskSource::ComplementTimesOwn { own: p, .. } = &mut k.mask {
            p.salt = mix(p.salt);
        }
    }
    d
}

fn quadrant_counts(res: &Placed, kind: u16, half: f64) -> [usize; 4] {
    let mut c = [0usize; 4];
    for (x, y) in xy_of(res, kind) {
        if x.abs() <= half && y.abs() <= half {
            c[usize::from(x >= 0.0) + 2 * usize::from(y >= 0.0)] += 1;
        }
    }
    c
}

fn summary(v: &[f64]) -> (f64, f64) {
    let n = v.len() as f64;
    let m = v.iter().sum::<f64>() / n;
    let var = v.iter().map(|x| (x - m) * (x - m)).sum::<f64>() / (n - 1.0);
    (m, libm::sqrt(var / n))
}

fn pct(v: &[f64], p: f64) -> f64 {
    let mut s = v.to_vec();
    s.sort_by(f64::total_cmp);
    s[((s.len() - 1) as f64 * p).round() as usize]
}

type Drv = dyn Fn(Vec3) -> ([f64; 11], Option<usize>) + Sync;
type Hgt = dyn Fn(Vec3) -> f64 + Sync;

fn zero_height(_: Vec3) -> f64 {
    0.0
}

/// Salt and seed ensemble of window means (review F1, F2): per member a fresh seed (stencil, kind pick, masks) and fresh salts.
/// Variants: the first values; grass reading its own mask instead of the rock group's complement; rocks at g 0 (no rock
/// clumps); the first values on the gated ramp field (the normaliser reads ungated rock suitability). Measurement, not a perf
/// run. Run: `cargo xtask heavy cargo test --release -p planet-editor --test cover_distribution p2_ensemble -- --ignored --nocapture`
#[test]
#[ignore = "measurement (minutes, release): the window-mean bound of the spec delta"]
fn p2_ensemble_window_mean_bound() {
    let members: u64 = std::env::var("P2_MEMBERS").ok().and_then(|s| s.parse().ok()).unwrap_or(12);
    let table = uniform_table();
    let neutral = DistTable::neutral(&table);
    let (lr, lg) = levels();
    let rock_cells = cells_around(lr, 3);
    let grass_cells = cells_around(lg, 4);
    let (half_r, half_g) = (480.0, 160.0);
    let base = p2_first_values();
    let mut own = base.clone();
    own.kinds[2].mask = MaskSource::Own(MaskParams { scale_m: 6.0, phi: 0.60, salt: 0x6d67 });
    let mut rocks_g0 = base.clone();
    rocks_g0.kinds[0].g = 0.0;
    rocks_g0.kinds[1].g = 0.0;
    let variants: [(&str, &DistTable, &'static Drv, &'static Hgt); 4] = [
        ("first values", &base, &flat, &zero_height),
        ("grass own mask", &own, &flat, &zero_height),
        ("rocks g 0", &rocks_g0, &flat, &zero_height),
        ("gated ramp field", &base, &drivers, &height),
    ];
    for (name, dist0, drv, hgt) in variants {
        let mut whole: BTreeMap<&str, Vec<f64>> = BTreeMap::new();
        let mut quads: BTreeMap<&str, Vec<f64>> = BTreeMap::new();
        let t0 = std::time::Instant::now();
        for m in 0..members {
            let seed = 1000 + m;
            let dist = salted(dist0, m);
            let rn = place_dist_seed(&rock_cells, CoverClass::Rock, &table, &neutral, drv, hgt, None, 8, seed);
            let rf = place_dist_seed(&rock_cells, CoverClass::Rock, &table, &dist, drv, hgt, None, 8, seed);
            for (kind, kname) in [(BOULDER, "boulder"), (SCREE, "scree")] {
                let (qn, qf) = (quadrant_counts(&rn, kind, half_r), quadrant_counts(&rf, kind, half_r));
                whole.entry(kname).or_default().push(qf.iter().sum::<usize>() as f64 / qn.iter().sum::<usize>().max(1) as f64);
                for q in 0..4 {
                    if qn[q] > 0 {
                        quads.entry(kname).or_default().push(qf[q] as f64 / qn[q] as f64);
                    }
                }
            }
            let fps = footprints(&rf, &dist);
            let dens = rock_density_field(&table, &dist, drv, seed);
            let tier = HigherTier::new(fps, 8.0, R, rock_reach(&table, &dist), &dens);
            let gn = place_dist_seed(&grass_cells, CoverClass::GroundCover, &table, &neutral, drv, hgt, None, 8, seed);
            let gf = place_dist_seed(&grass_cells, CoverClass::GroundCover, &table, &dist, drv, hgt, Some(&tier), 8, seed);
            let (qn, qf) = (quadrant_counts(&gn, GRASS, half_g), quadrant_counts(&gf, GRASS, half_g));
            whole.entry("grass").or_default().push(qf.iter().sum::<usize>() as f64 / qn.iter().sum::<usize>().max(1) as f64);
            for q in 0..4 {
                if qn[q] > 0 {
                    quads.entry("grass").or_default().push(qf[q] as f64 / qn[q] as f64);
                }
            }
        }
        println!("== {name}: {members} members, {:.1} s", t0.elapsed().as_secs_f64());
        for (k, v) in &whole {
            let (mean, se) = summary(v);
            let q = &quads[k];
            println!(
                "  {k}: whole-window ratio mean {mean:.4} se {se:.4} (min {:.3} max {:.3}); quadrant ratio p5 {:.3} p50 {:.3} p95 {:.3} (n {})",
                pct(v, 0.0),
                pct(v, 1.0),
                pct(q, 0.05),
                pct(q, 0.5),
                pct(q, 0.95),
                q.len()
            );
            // Spec window bound (draft, set from this ensemble 2026-12-23): ensemble-mean ratio within 0.07 of 1 per kind.
            assert!((mean - 1.0).abs() <= 0.07, "{name} {k}: ensemble mean ratio {mean:.4}");
        }
    }
}

/// Work counts per cell (review F7): liquid probes, ring reads (density closure calls) and kept instances, neutral against the
/// first values. Counts, not timings: not a perf measurement.
#[test]
fn p2_work_counts_per_cell() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let table = uniform_table();
    let neutral = DistTable::neutral(&table);
    let full = p2_first_values();
    let mat = SurfaceMaterialTable::earth();
    let (lr, lg) = levels();
    let zero = |_: Vec3| 0.0;
    let rf = place_dist(&cells_around(lr, 2), CoverClass::Rock, &table, &full, &flat, &zero, None, 4);
    let fps = footprints(&rf, &full);
    let ring_reads = AtomicUsize::new(0);
    let dens0 = rock_density(&table, &full, false);
    let dens = |d: Vec3| {
        ring_reads.fetch_add(1, Ordering::Relaxed);
        dens0(d)
    };
    let tier = HigherTier::new(fps, 8.0, R, rock_reach(&table, &full), &dens);
    for (class, lvl, name) in [(CoverClass::Rock, lr, "rock"), (CoverClass::GroundCover, lg, "grass")] {
        for (dname, dist) in [("neutral", &neutral), ("first values", &full)] {
            let probes = AtomicUsize::new(0);
            ring_reads.store(0, Ordering::Relaxed);
            let liq = |_: Vec3| {
                probes.fetch_add(1, Ordering::Relaxed);
                0.0
            };
            let higher = if class == CoverClass::GroundCover && dname != "neutral" { Some(&tier) } else { None };
            let cells = cells_around(lvl, 0);
            let (mut cand, mut kept) = (0, 0);
            for &c in &cells {
                let (r, _) = place_cell_dist(c, class, R, SEED, &mat, &table, dist, &flat, &zero, &liq, BASELINE_M, higher);
                cand += r.candidate_count;
                kept += r.instances.len();
            }
            let n = cells.len() as f64;
            println!(
                "{name} {dname}: per cell candidates {:.0}, liquid probes {:.0}, ring reads {:.0}, kept {:.0}",
                cand as f64 / n,
                probes.load(Ordering::Relaxed) as f64 / n,
                ring_reads.load(Ordering::Relaxed) as f64 / n,
                kept as f64 / n
            );
        }
    }
}
