//! SPIKE-168 tier A (S-Instancing-2 P2): the cover-distribution model on synthetic fields. Spike branch only; spec IDs are the
//! proposal's gate rows (ADR 0147 draft consequences) and the owner's challenge items (F1-F8, 2026-12-23) until a spec delta
//! exists. Run: `cargo xtask heavy cargo test --release -p planet-editor --test cover_distribution -- --nocapture`

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use planet_core::cube::face_to_direction;
use planet_core::{Face, TangentWarp, TileId, Vec3};
use planet_editor::cover_distribution::{
    blue_table_points, border_beats, cell_edge_planes, class_bit, dist_candidate_count, dist_cell_key, edge_distance_m, fnv1a64,
    generate_blue_table, higher_density_at, largest_cell_count, p2_first_values, p2_footprint_radius_m, p2_retuned_values,
    p2_three_tier_kind_table, pair_correlation, place_cell_dist, quadrat_vmr, quantise_blue_table, Affinity, ClumpMask, DistMark,
    DistTable, Footprint, HigherCheck, HigherDensity, HigherKindU, HigherTier, KindDist, MaskParams, MaskSource, ScaleMarks, Stencil,
    TableMap, TierCheck, BLUE_TABLE_BYTES, BLUE_TABLE_HASH, BLUE_TABLE_SIZE, SHRUB,
};
use planet_editor::cover_patch::{instance_bits, x2_kind_table, LocalFrame, BOULDER, GRASS, SCREE};
use planet_editor::cover_suitability::{
    canonical_surface_normal, cell_face_bounds, cell_spherical_area_m2, place_cell_with, placement_level_for_edge, CoverClass,
    CoverKindTable, PlacementCellResult, MAX_CELL_CANDIDATES,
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

fn shrub_level() -> u8 {
    placement_level_for_edge(R, CoverClass::Shrub.default_cell_edge_m())
}

/// Rock kinds suitable on flat meadow (uniform-suitability tests): boulder and scree read material 4.
fn make_uniform(mut t: CoverKindTable) -> CoverKindTable {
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

/// X2's table, uniform suitability on the flat field.
fn uniform_table() -> CoverKindTable {
    make_uniform(x2_kind_table())
}

/// The three-tier table (rock > shrub > grass), uniform suitability on the flat field.
fn uniform_table3() -> CoverKindTable {
    make_uniform(p2_three_tier_kind_table())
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

/// Footprints of placed higher tiers in canonical order (tier rank, cell id, index); scale-marked radius.
fn footprints(tiers: &[&Placed], dist: &DistTable) -> Vec<Footprint> {
    let mut v: Vec<(u8, u64, usize, Footprint)> = Vec::new();
    for (t, placed) in tiers.iter().enumerate() {
        for (res, marks) in placed.iter() {
            for (k, (i, m)) in res.instances.iter().zip(marks.iter()).enumerate() {
                let s = if dist.kind(i.kind_id).is_some() { m.scale } else { 1.0 };
                let r = p2_footprint_radius_m(i.kind_id, i.dir) * s;
                v.push((t as u8, res.cell.raw(), k, Footprint { p: i.dir * R, r, class: res.class }));
            }
        }
    }
    v.sort_by_key(|a| (a.0, a.1, a.2));
    v.into_iter().map(|x| x.3).collect()
}

fn class_spacing(table: &CoverKindTable, c: CoverClass) -> f64 {
    table.kinds.iter().filter(|k| k.class == c).map(|k| k.spacing_m).fold(f64::INFINITY, f64::min)
}

/// Expected density of the higher classes at a direction from their suitability at `drv(d)` (the regional normaliser; gates
/// not applied, as the normaliser reads suitability only).
fn higher_density(
    table: &CoverKindTable,
    dist: &DistTable,
    classes: &[CoverClass],
    drv: &'static (dyn Fn(Vec3) -> ([f64; 11], Option<usize>) + Sync),
    seed: u64,
) -> impl Fn(Vec3) -> Vec<HigherDensity> + Sync {
    let mat = SurfaceMaterialTable::earth();
    let table = table.clone();
    let dist = dist.clone();
    let classes = classes.to_vec();
    let spacing: Vec<(CoverClass, f64)> = classes.iter().map(|&c| (c, class_spacing(&table, c))).collect();
    move |d| {
        let res = planet_editor::cover_suitability::evaluate_cover_suitability(&mat, &table, drv(d).0, None, 0.0, 0.0);
        let ku: Vec<HigherKindU> = res
            .kinds
            .iter()
            .filter(|k| classes.contains(&k.class))
            .map(|k| HigherKindU {
                id: k.id,
                class: k.class,
                u: k.suitability,
                spacing_m: spacing.iter().find(|s| s.0 == k.class).expect("class spacing").1,
            })
            .collect();
        higher_density_at(&dist, &ku, d, R, seed, false)
    }
}

fn reach_of(table: &CoverKindTable, dist: &DistTable, classes: &[CoverClass]) -> f64 {
    dist.footprint_reach(&table.kinds.iter().filter(|k| classes.contains(&k.class)).collect::<Vec<_>>())
}

fn xy_of(res: &Placed, kind: u16) -> Vec<(f64, f64)> {
    let f = LocalFrame::new(centre(), R);
    res.iter().flat_map(|(r, _)| r.instances.iter().filter(move |i| i.kind_id == kind).map(|i| f.xy(i.dir))).collect()
}

fn count(res: &Placed, kind: u16, half: f64) -> usize {
    xy_of(res, kind).iter().filter(|p| p.0.abs() <= half && p.1.abs() <= half).count()
}

fn bits(v: &Placed) -> Vec<u64> {
    v.iter()
        .flat_map(|(r, m)| {
            instance_bits(&r.instances).into_iter().chain(m.iter().flat_map(|k| [k.mask.to_bits(), k.ring_q.to_bits(), k.scale.to_bits()]))
        })
        .collect()
}

// spec: P2 gate "neutral bit-identical to ADR 0145 on the same stencil" (ADR 0147 draft point 6, F8.3), CON-14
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
        MaskParams { scale_m: 15.0, phi: 0.30, salt: 0x7363 },
        MaskParams { scale_m: 6.0, phi: 0.40, salt: 0x6d67 },
    ] {
        let m = ClumpMask::new(params, SEED);
        assert!(m.cap_tail() < 1e-9, "count cap tail {} for {params:?}", m.cap_tail());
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
            println!("  {name}: local mean {mean_local:.3}, variogram max/min {:.3}", hi / lo);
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
    assert_eq!(bits(&rf), bits(&rf4), "rock full: 1 vs 4 threads differ");
    let half_r = 480.0;
    for (kind, name) in [(BOULDER, "boulder"), (SCREE, "scree")] {
        let (cn, cf) = (count(&rn, kind, half_r), count(&rf, kind, half_r));
        let ratio = cf as f64 / cn as f64;
        let (pn, pf) = (xy_of(&rn, kind), xy_of(&rf, kind));
        let edges = [3.0, 6.0, 9.0, 12.0, 18.0, 24.0, 36.0];
        let (gn, gf) = (pair_correlation(&pn, half_r, &edges), pair_correlation(&pf, half_r, &edges));
        let (vn, vf) = (quadrat_vmr(&pn, half_r, 24.0), quadrat_vmr(&pf, half_r, 24.0));
        println!("{name}: neutral {cn} full {cf} ratio {ratio:.3}; VMR(24 m) {vn:.2} -> {vf:.2}; g(r) neutral {gn:.2?} full {gf:.2?}");
        assert!((ratio - 1.0).abs() < 0.08, "{name}: window mean ratio {ratio:.3}");
        assert!(vf > vn && vf > 1.0, "{name}: VMR {vn:.2} -> {vf:.2}");
        let mean = |g: &[f64]| g[..5].iter().sum::<f64>() / 5.0;
        assert!(gf[0] > gn[0], "{name}: g(3-6 m) {:.2} vs neutral {:.2}", gf[0], gn[0]);
        assert!(mean(&gf) > mean(&gn), "{name}: mean g(3-24 m) {:.2} vs neutral {:.2}", mean(&gf), mean(&gn));
    }
    // Grass on 9 x 9 L18 cells (about 340 m) over the full rocks; the neutral grass reads no rock (X2 option A).
    let grass_cells = cells_around(lg, 4);
    let fps = footprints(&[&rf], &full);
    let gn = place_dist(&grass_cells, CoverClass::GroundCover, &table, &neutral, &flat, &zero, None, 1);
    let half_g = 160.0;
    let cn = count(&gn, GRASS, half_g);
    let pn = xy_of(&gn, GRASS);
    let edges = [0.5, 1.0, 1.5, 2.0, 3.0, 4.0, 6.0, 8.0];
    let g0 = pair_correlation(&pn, half_g, &edges);
    let vn = quadrat_vmr(&pn, half_g, 4.0);
    let dens = higher_density(&table, &full, &[CoverClass::Rock], &flat, SEED);
    let tier = HigherTier::new(fps, 8.0, R, reach_of(&table, &full, &[CoverClass::Rock]), &dens);
    let gf = place_dist(&grass_cells, CoverClass::GroundCover, &table, &full, &flat, &zero, Some(&tier), 1);
    let gf4 = place_dist(&grass_cells, CoverClass::GroundCover, &table, &full, &flat, &zero, Some(&tier), 4);
    assert_eq!(bits(&gf), bits(&gf4), "grass full: 1 vs 4 threads differ");
    let cf = count(&gf, GRASS, half_g);
    let ratio = cf as f64 / cn as f64;
    let pf = xy_of(&gf, GRASS);
    let g1 = pair_correlation(&pf, half_g, &edges);
    let vf = quadrat_vmr(&pf, half_g, 4.0);
    let inside = gf.iter().flat_map(|(r, _)| r.instances.iter()).filter(|i| tier.read(i.dir, 0.0, 0).inside).count();
    println!(
        "grass: neutral {cn} full {cf} ratio {ratio:.3}; VMR(4 m) {vn:.2} -> {vf:.2}; g(r) neutral {g0:.2?} full {g1:.2?}; inside {inside}"
    );
    assert_eq!(inside, 0, "grass inside rock footprints");
    assert!(vf > vn, "grass VMR {vn:.2} -> {vf:.2}");
    assert!((ratio - 1.0).abs() < 0.08, "grass window mean ratio {ratio:.3}");
    let gr: Vec<f64> =
        gf.iter().flat_map(|(r, m)| r.instances.iter().zip(m.iter())).filter(|(i, _)| i.kind_id == GRASS).map(|(_, m)| m.scale).collect();
    let mean_scale = gr.iter().sum::<f64>() / gr.len().max(1) as f64;
    println!("grass mean scale {mean_scale:.4}");
    assert!((mean_scale - 1.0).abs() < 0.02, "grass mean scale {mean_scale:.4}");
    for (k, g) in g0.iter().enumerate().skip(4) {
        assert!((g - 1.0).abs() < 0.1, "neutral grass g at bin {k}: {g:.2}");
    }
}

// spec: P2 "stencil: rank-ordered blue-noise table" (ADR 0147 draft point 8)
#[test]
fn p2_blue_table_prefixes_are_blue_noise() {
    let t = blue_table_points();
    assert_eq!(t.len(), BLUE_TABLE_SIZE);
    for n in [64usize, 256, 1024, 4096, 16_384, BLUE_TABLE_SIZE] {
        let r_max = libm::sqrt(1.0 / (2.0 * libm::sqrt(3.0) * n as f64));
        let p = &t[..n];
        let mut dmin = f64::INFINITY;
        let mut sum = 0.0;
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
}

// spec: P2 "table is committed data with a pinned hash" (stencil identity, ADR 0145 point 7(a); F2: 65,536 points)
#[test]
fn p2_blue_table_is_committed_data_with_pinned_hash() {
    assert_eq!(BLUE_TABLE_SIZE, MAX_CELL_CANDIDATES, "the table holds the candidate cap");
    assert_eq!(BLUE_TABLE_BYTES.len(), 4 * BLUE_TABLE_SIZE);
    assert_eq!(fnv1a64(BLUE_TABLE_BYTES), BLUE_TABLE_HASH, "committed table differs from its pinned hash");
    let mut q: Vec<[u8; 4]> = BLUE_TABLE_BYTES.chunks(4).map(|c| [c[0], c[1], c[2], c[3]]).collect();
    q.sort_unstable();
    q.dedup();
    assert_eq!(q.len(), BLUE_TABLE_SIZE, "duplicate table points");
}

/// Regenerates the table and compares it with the committed bytes; `P2_WRITE_BLUE_TABLE=1` writes it.
#[test]
#[ignore = "offline generator (about 1.5 s release); run when the generator changes"]
fn p2_blue_table_regenerates() {
    let bytes = quantise_blue_table(&generate_blue_table());
    println!("generated table hash {:#018x}", fnv1a64(&bytes));
    if std::env::var("P2_WRITE_BLUE_TABLE").is_ok() {
        let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("data/blue_table_v2.bin");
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
    println!("mask seed 7 vs 8: {differ} of 1000 directions differ ({same} equal)");
    assert!(differ > 500, "masks of two seeds agree at {same} of 1000 directions");
}

/// Tier checks of a table on a body of `radius_m`: every class present, `N_max` from the largest cell of the level, every
/// higher tier listed.
fn tier_checks(table: &CoverKindTable, radius_m: f64) -> Vec<TierCheck<'_>> {
    let classes: Vec<CoverClass> = [CoverClass::Rock, CoverClass::Shrub, CoverClass::GroundCover]
        .into_iter()
        .filter(|c| table.kinds.iter().any(|k| k.class == *c))
        .collect();
    let kinds_of = |c: CoverClass| table.kinds.iter().filter(|k| k.class == c).collect::<Vec<_>>();
    classes
        .iter()
        .enumerate()
        .map(|(i, &c)| TierCheck {
            class: c,
            kinds: kinds_of(c),
            n_max: largest_cell_count(radius_m, c, class_spacing(table, c)),
            higher: classes[..i]
                .iter()
                .map(|&h| HigherCheck { class: h, kinds: kinds_of(h), spacing_m: class_spacing(table, h) })
                .collect(),
        })
        .collect()
}

/// The radius in `[lo, hi]` (log sweep) at which a class's largest cell is largest relative to its target edge.
fn worst_radius(class: CoverClass, lo: f64, hi: f64) -> (f64, f64) {
    let mut best = (lo, 0.0f64);
    for k in 0..=2000 {
        let r = lo * libm::pow(hi / lo, f64::from(k) / 2000.0);
        let lvl = placement_level_for_edge(r, class.default_cell_edge_m());
        let n = 1u32 << lvl;
        let a = cell_spherical_area_m2(TileId::new(Face(0), lvl, n / 2, n / 2).unwrap(), r);
        let ratio = libm::sqrt(a) / class.default_cell_edge_m();
        if ratio > best.1 {
            best = (r, ratio);
        }
    }
    best
}

// spec: F2 (owner's challenge 2026-12-23), GEN-241 "realised edge within 0.71 to 1.41 times the target", ADR 0145 point 2
#[test]
fn p2_n_max_from_the_largest_cell_and_the_realised_edge_bound() {
    for class in [CoverClass::Rock, CoverClass::Shrub, CoverClass::GroundCover] {
        let (r, ratio) = worst_radius(class, 1.0e5, 2.0e7);
        // The face-centre cell is the largest of its level (X1's `check_params` reads it): compare with edge and corner cells.
        let lvl = placement_level_for_edge(r, class.default_cell_edge_m());
        let n = 1u32 << lvl;
        let a = |x: u32, y: u32| cell_spherical_area_m2(TileId::new(Face(0), lvl, x, y).unwrap(), r);
        let centre_a = a(n / 2, n / 2);
        let others = [a(0, 0), a(n / 2, 0), a(n / 4, n / 4), a(n / 2 - 1, n / 2 - 1), a(n / 2, n / 2 - 1)];
        println!(
            "{class:?}: worst radius {r:.0} m, largest-cell edge / target {ratio:.4}; corner / centre area {:.4}",
            others[0] / centre_a
        );
        assert!(ratio <= 1.415, "{class:?}: realised edge {ratio:.4} x target above the 1.41 bound");
        for o in others {
            assert!(o <= centre_a * (1.0 + 1e-9), "{class:?}: a cell of area {o} above the face-centre cell's {centre_a}");
        }
    }
    // The owner's case: retuned grass (g 0.55, effective phi 0.26, alpha 1.5) at the worst radius exceeds the old 16,384-point
    // table and passes the 65,536-point one.
    let table = p2_three_tier_kind_table();
    let dist = p2_retuned_values();
    let (r, _) = worst_radius(CoverClass::GroundCover, 1.0e5, 2.0e7);
    let gc: Vec<_> = table.kinds.iter().filter(|k| k.class == CoverClass::GroundCover).collect();
    let n_max = largest_cell_count(r, CoverClass::GroundCover, 1.0);
    let m = dist.m_tier(&gc, true);
    println!("retuned grass at r {r:.0} m: M_tier {m:.3} x N_max {n_max} = {:.0} (table {BLUE_TABLE_SIZE})", m * n_max as f64);
    assert!(m * n_max as f64 > 16_384.0, "the case the old table refused");
    dist.validate(&tier_checks(&table, r)).expect("retuned three-tier table passes at the worst radius");
    dist.validate(&tier_checks(&table, R)).expect("retuned three-tier table passes on the Earth");
}

// spec: P2 "kind-table refusals" (review F4, F11; owner's challenge F3.1, F3.2, F5.1-F5.3)
#[test]
fn p2_kind_table_refusals() {
    let table = p2_three_tier_kind_table();
    let full = p2_retuned_values();
    full.validate(&tier_checks(&table, R)).expect("retuned values pass");
    p2_first_values().validate(&tier_checks(&x2_kind_table(), R)).expect("first values pass");
    let bad = |f: &dyn Fn(&mut DistTable)| {
        let mut d = full.clone();
        f(&mut d);
        d.validate(&tier_checks(&table, R))
    };
    // Footprint share: shrubs alone within F_max, rocks alone within F_max, the two together above it (F3.2).
    let mut shrub_big = full.clone();
    let s = shrub_big.kinds.iter().position(|k| k.kind_id == SHRUB).unwrap();
    shrub_big.kinds[s].foot_r_sq = 0.6;
    let rock_only: Vec<_> = table.kinds.iter().filter(|k| k.class == CoverClass::Rock).collect();
    let shrub_only: Vec<_> = table.kinds.iter().filter(|k| k.class == CoverClass::Shrub).collect();
    let gc: Vec<_> = table.kinds.iter().filter(|k| k.class == CoverClass::GroundCover).collect();
    let n_g = largest_cell_count(R, CoverClass::GroundCover, 1.0);
    for (name, higher) in [
        ("rock alone", vec![HigherCheck { class: CoverClass::Rock, kinds: rock_only.clone(), spacing_m: 6.0 }]),
        ("shrub alone", vec![HigherCheck { class: CoverClass::Shrub, kinds: shrub_only.clone(), spacing_m: 4.0 }]),
    ] {
        let t = vec![TierCheck { class: CoverClass::GroundCover, kinds: gc.clone(), n_max: n_g, higher }];
        assert!(shrub_big.validate(&t).is_ok(), "{name} within F_max: {:?}", shrub_big.validate(&t));
    }
    let nan_marks = ScaleMarks { k_mask: f64::NAN, ..full.kinds[0].scale };
    for (name, r) in [
        ("g above 1", bad(&|d| d.kinds[0].g = 1.2)),
        ("g NaN", bad(&|d| d.kinds[0].g = f64::NAN)),
        ("phi above PHI_MAX", bad(&|d| d.groups[0].phi = 0.95)),
        ("mask scale infinite", bad(&|d| d.groups[0].scale_m = f64::INFINITY)),
        ("M_tier x N_max above the table", bad(&|d| d.kinds[2].affinity = Some(Affinity { alpha: 40.0, width_m: 2.5, targets: 1 }))),
        ("rock footprint share above F_max", bad(&|d| d.kinds[0].foot_r_sq = 4.0)),
        ("summed footprint share above F_max", shrub_big.validate(&tier_checks(&table, R))),
        ("scale gain NaN", bad(&|d| d.kinds[0].scale = nan_marks)),
        ("scale hi infinite", bad(&|d| d.kinds[0].scale.hi = f64::INFINITY)),
        ("alpha infinite", bad(&|d| d.kinds[2].affinity = Some(Affinity { alpha: f64::INFINITY, width_m: 2.5, targets: 1 }))),
        ("ring width NaN", bad(&|d| d.kinds[2].affinity = Some(Affinity { alpha: 1.5, width_m: f64::NAN, targets: 1 }))),
        ("footprint moment NaN", bad(&|d| d.kinds[0].foot_r_sq = f64::NAN)),
        (
            "complement salt equals the group salt",
            bad(&|d| {
                let salt = d.groups[0].salt;
                d.kinds[2].mask = MaskSource::ComplementTimesOwn { group: 0, own: MaskParams { scale_m: 6.0, phi: 0.40, salt } }
            }),
        ),
        ("two own masks share a salt", bad(&|d| d.kinds[1].mask = MaskSource::Own(MaskParams { scale_m: 15.0, phi: 0.30, salt: 0x6d67 }))),
        (
            "effective phi below the floor",
            bad(&|d| {
                d.kinds[2].mask = MaskSource::ComplementTimesOwn { group: 0, own: MaskParams { scale_m: 6.0, phi: 0.06, salt: 0x6d67 } }
            }),
        ),
        ("affinity without a target", bad(&|d| d.kinds[2].affinity = Some(Affinity { alpha: 1.5, width_m: 2.5, targets: 0 }))),
        (
            "affinity to its own class",
            bad(&|d| d.kinds[2].affinity = Some(Affinity { alpha: 1.5, width_m: 2.5, targets: class_bit(CoverClass::GroundCover) })),
        ),
        ("border beta NaN", bad(&|d| d.border_beta = f64::NAN)),
    ] {
        println!("refused ({name}): {r:?}");
        assert!(r.is_err(), "{name} not refused");
    }
}

// spec: P2 "candidate count beyond the cap is refused, never wrapped" (review F4)
#[test]
#[should_panic(expected = "beyond the cap")]
fn p2_candidate_count_beyond_the_table_is_refused() {
    let mut table = uniform_table();
    for k in &mut table.kinds {
        if k.id == GRASS {
            k.spacing_m = 0.1;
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
    let reach = reach_of(&table, &full, &[CoverClass::Rock]);
    assert!((reach - 4.8).abs() < 1e-12, "reach {reach}");
    let planted = Footprint { p: centre() * R, r: 4.5, class: CoverClass::Rock };
    let dens = higher_density(&table, &full, &[CoverClass::Rock], &flat, SEED);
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

// spec: F5.4 (owner's challenge 2026-12-23): each kind reads its own ring; F3.1: the ring reads only the target classes
#[test]
fn p2_marks_read_the_chosen_kinds_ring_and_targets() {
    let mut table = uniform_table();
    let mut tuft = table.kinds.iter().find(|k| k.id == GRASS).unwrap().clone();
    tuft.id = 5;
    tuft.name = "tuft".into();
    table.kinds.push(tuft);
    let mut dist = p2_first_values();
    dist.kinds.push(KindDist {
        kind_id: 5,
        g: 0.0,
        mask: MaskSource::None,
        affinity: None,
        scale: ScaleMarks::NONE,
        foot_r_mean: 0.25,
        foot_r_sq: 0.0625,
        foot_r_max: 0.25,
    });
    // A rock footprint (a target of grass) and a shrub footprint (not a target) 12 m apart.
    let f = LocalFrame::new(centre(), R);
    let rock = Footprint { p: f.dir(0.0, 0.0) * R, r: 1.0, class: CoverClass::Rock };
    let shrub = Footprint { p: f.dir(12.0, 0.0) * R, r: 1.0, class: CoverClass::Shrub };
    let dens = higher_density(&table, &dist, &[CoverClass::Rock], &flat, SEED);
    let tier = HigherTier::new(vec![rock, shrub], 8.0, R, 3.52, &dens);
    let (_, lg) = levels();
    let zero = |_: Vec3| 0.0;
    let g = place_dist(&cells_around(lg, 1), CoverClass::GroundCover, &table, &dist, &flat, &zero, Some(&tier), 1);
    let (mut grass_ring, mut tuft_ring, mut grass_shrub) = (0, 0, 0);
    for (res, marks) in &g {
        for (i, m) in res.instances.iter().zip(marks.iter()) {
            let (x, y) = f.xy(i.dir);
            let d_rock = libm::hypot(x, y);
            let d_shrub = libm::hypot(x - 12.0, y);
            assert!(d_shrub >= 1.0 - 1e-6, "instance inside the shrub footprint (suppression reads every higher class)");
            if i.kind_id == GRASS && d_rock > 1.05 && d_rock < 3.45 {
                let want = 1.0 - (d_rock - 1.0) / 2.5;
                assert!((m.ring_q - want).abs() < 0.02, "grass ring_q {} at {d_rock:.2} m, expected {want:.3}", m.ring_q);
                grass_ring += 1;
            }
            if i.kind_id == 5 && d_rock < 3.45 {
                assert_eq!(m.ring_q, 0.0, "tuft (no affinity) carries a ring value");
                tuft_ring += 1;
            }
            if i.kind_id == GRASS && d_shrub > 1.05 && d_shrub < 3.45 && d_rock > 6.0 {
                assert_eq!(m.ring_q, 0.0, "grass ring raised by a shrub, which is not its target");
                grass_shrub += 1;
            }
        }
    }
    println!("grass in the rock ring {grass_ring}, tuft near the rock {tuft_ring}, grass near the shrub {grass_shrub}");
    assert!(grass_ring > 3 && tuft_ring > 0 && grass_shrub > 0, "too few instances to test");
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
    for beta in [0.0, 0.5, 0.6, 0.75] {
        let mut dist = DistTable::neutral(&table);
        dist.stencil = Stencil::BlueTable;
        dist.border_beta = beta;
        let res = place_dist(&cells_around(lg, 3), CoverClass::GroundCover, &table, &dist, &flat, &zero, None, 1);
        let items: Vec<planet_editor::cover_patch::PatchInstance> = res
            .iter()
            .flat_map(|(r, _)| r.instances.iter().map(|i| planet_editor::cover_patch::PatchInstance::new(r.cell, i.clone(), &f)))
            .collect();
        let edge = libm::sqrt(res[0].0.area_m2);
        let e = planet_editor::cover_patch::edge_stats(&items, edge, 1.0, &|x, y| x.abs() < 2.0 * edge && y.abs() < 2.0 * edge);
        println!(
            "beta {beta}: strip/interior {:.3}; nn p1 cross {:.3} m same {:.3} m; close cross {:.4} same {:.4}",
            e.strip_over_interior, e.nn_cross_p1_m, e.nn_same_p1_m, e.close_cross_frac, e.close_same_frac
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

// spec: F4.3 (owner's challenge 2026-12-23): equal ranks go to the lower cell id; exactly one of two close points loses
#[test]
fn p2_border_rule_equal_rank_tie_break() {
    for (ra, rb) in [(0.25, 0.25), (0.1, 0.3), (0.3, 0.1)] {
        for (ca, cb) in [(10u64, 11u64), (11, 10)] {
            let a_loses = border_beats(rb, cb, ra, ca);
            let b_loses = border_beats(ra, ca, rb, cb);
            assert!(a_loses ^ b_loses, "ranks {ra} {rb}, cells {ca} {cb}: a loses {a_loses}, b loses {b_loses}");
        }
    }
}

/// One candidate of a keep-fraction-1 run: cell, candidate count, cell area, direction, rank, kept.
type Cand = (TileId, usize, f64, Vec3, f64, bool);

/// Keep-fraction-1 grass on `cells` (neutral terms on the table stencil, border rule at `beta`): every candidate.
fn border_run(cells: &[TileId], beta: f64, seed: u64) -> Vec<Cand> {
    let table = full_grass_table();
    let mut dist = DistTable::neutral(&table);
    dist.stencil = Stencil::BlueTable;
    dist.border_beta = beta;
    let zero = |_: Vec3| 0.0;
    let res = place_dist_seed(cells, CoverClass::GroundCover, &table, &dist, &flat, &zero, None, 8, seed);
    let mut out = Vec::new();
    for (r, _) in &res {
        let n = dist_candidate_count(&dist, 1.0, r.area_m2, 1.0);
        assert_eq!(n, r.candidate_count);
        let (f, s0, s1, t0, t1) = cell_face_bounds(r.cell);
        let map = TableMap::new(r.cell, CoverClass::GroundCover, seed);
        let kept: HashSet<[u64; 3]> = r.instances.iter().map(|i| key(i.dir)).collect();
        for i in 0..n {
            let (u, v) = map.uv(i);
            let d = face_to_direction(&TangentWarp, f, s0 + (s1 - s0) * u, t0 + (t1 - t0) * v);
            out.push((r.cell, n, r.area_m2, d, (i as f64 + 0.5) / n as f64, kept.contains(&key(d))));
        }
    }
    out
}

fn key(d: Vec3) -> [u64; 3] {
    [d.x.to_bits(), d.y.to_bits(), d.z.to_bits()]
}

/// Asserts the border rule's exact property over a run: no kept pair of different cells is closer than the radius of the pair's
/// loser under the rule's order. Returns the number of close pairs checked (within twice the loser's radius).
fn check_border_property(all: &[Cand], beta: f64) -> usize {
    let rr = |area: f64, n: f64| beta * libm::sqrt(area / (2.0 * libm::sqrt(3.0) * n));
    let kept: Vec<&Cand> = all.iter().filter(|x| x.5).collect();
    let b = |d: Vec3| ((d.x * R).floor() as i64, (d.y * R).floor() as i64, (d.z * R).floor() as i64);
    let mut map: HashMap<(i64, i64, i64), Vec<usize>> = HashMap::new();
    for (i, x) in kept.iter().enumerate() {
        map.entry(b(x.3)).or_default().push(i);
    }
    let mut checked = 0;
    for x in &kept {
        let i_x = libm::round(x.4 * x.1 as f64 - 0.5);
        let d_rule = rr(x.2, i_x + 1.0);
        let nb = libm::ceil(d_rule) as i64;
        let (bx, by, bz) = b(x.3);
        for dz in -nb..=nb {
            for dy in -nb..=nb {
                for dx in -nb..=nb {
                    for &j in map.get(&(bx + dx, by + dy, bz + dz)).map(|v| v.as_slice()).unwrap_or(&[]) {
                        let y = kept[j];
                        if y.0 == x.0 || !border_beats(y.4, y.0.raw(), x.4, x.0.raw()) {
                            continue;
                        }
                        let chord = (x.3 - y.3).length() * R;
                        if chord < 2.0 * d_rule {
                            checked += 1;
                        }
                        assert!(
                            chord >= d_rule * (1.0 - 1e-9),
                            "kept cross pair {chord:.4} m < the loser's radius {d_rule:.4} m ({:?} {:?})",
                            x.0,
                            y.0
                        );
                    }
                }
            }
        }
    }
    checked
}

// spec: F4.2, F4.3 (owner's challenge 2026-12-23), ADR 0147 draft points 8 and 9: the border rule's exact property (no kept
// cross-border pair closer than the loser's radius, at a cube corner too) and the measured strip and corner dip (spec bound)
#[test]
fn p2_border_rule_property_and_dip_at_strip_and_corners() {
    let beta = planet_editor::cover_distribution::P2_BORDER_BETA;
    let (_, lg) = levels();
    let bins = [0.0, 0.1, 0.25, 0.5, 1.0, 2.0];
    let mut bin_c = vec![(0usize, 0usize); bins.len() - 1];
    let (mut corner4, mut cube, mut interior) = ((0usize, 0usize), (0usize, 0usize), (0usize, 0usize));
    let add = |p: &mut (usize, usize), k: bool| {
        p.0 += 1;
        p.1 += usize::from(k);
    };
    let face_cells = cells_around(lg, 3);
    let inner: HashSet<u64> = cells_around(lg, 2).iter().map(|c| c.raw()).collect();
    let c0 = TileId::new(Face(0), lg, 0, 0).unwrap();
    let cube_cells: Vec<TileId> = std::iter::once(c0).chain(c0.neighbors8()).collect();
    let (f0, s00, _, t00, _) = cell_face_bounds(c0);
    let cube_corner = face_to_direction(&TangentWarp, f0, s00, t00);
    let at_cube: BTreeSet<u64> = cube_cells.iter().map(|c| c.raw()).collect();
    assert_eq!(at_cube.len(), 8, "the cube-corner cell and its 7 neighbours (3 cells meet at the corner)");
    let seeds: u64 = std::env::var("P2_DIP_SEEDS").ok().and_then(|s| s.parse().ok()).unwrap_or(16);
    let mut checked = 0usize;
    for seed in 0..seeds {
        let all = border_run(&face_cells, beta, 100 + seed);
        checked += check_border_property(&all, beta);
        for (c, _, _, d, _, k) in &all {
            if !inner.contains(&c.raw()) {
                continue; // outer ring: its outer neighbours are not placed (their stencils are still read)
            }
            let e = edge_distance_m(&cell_edge_planes(*c), *d, R);
            let (f, s0, s1, t0, t1) = cell_face_bounds(*c);
            let corners = [(s0, t0), (s1, t0), (s1, t1), (s0, t1)].map(|(s, t)| face_to_direction(&TangentWarp, f, s, t));
            let dc = corners.iter().map(|q| (*q - *d).length() * R).fold(f64::INFINITY, f64::min);
            if dc < 1.0 {
                add(&mut corner4, *k);
            }
            if e >= 2.0 {
                add(&mut interior, *k);
            }
            for w in 0..bins.len() - 1 {
                if e >= bins[w] && e < bins[w + 1] {
                    add(&mut bin_c[w], *k);
                }
            }
        }
        // The cube corner: more seeds (few candidates lie within 1 m of it).
        for sub in 0..12 {
            let all = border_run(&cube_cells, beta, 5000 + 12 * seed + sub);
            checked += check_border_property(&all, beta);
            for (_, _, _, d, _, k) in &all {
                if (cube_corner - *d).length() * R < 1.0 {
                    add(&mut cube, *k);
                }
            }
        }
    }
    let frac = |p: (usize, usize)| p.1 as f64 / p.0.max(1) as f64;
    let int = frac(interior);
    println!("kept cross-border close pairs checked {checked}; interior (>= 2 m) kept fraction {int:.5} ({} candidates)", interior.0);
    for w in 0..bins.len() - 1 {
        let fr = frac(bin_c[w]);
        println!(
            "  edge distance {:.2}-{:.2} m: kept {fr:.4} (dip {:.1} %, {} candidates)",
            bins[w],
            bins[w + 1],
            100.0 * (1.0 - fr / int),
            bin_c[w].0
        );
    }
    let strip = bin_c[..4].iter().fold((0usize, 0usize), |a, p| (a.0 + p.0, a.1 + p.1));
    let strip_dip = 1.0 - frac(strip) / int;
    let c4_dip = 1.0 - frac(corner4) / int;
    let cube_dip = 1.0 - frac(cube) / int;
    let se = |p: (usize, usize)| libm::sqrt(frac(p) * (1.0 - frac(p)) / p.0.max(1) as f64);
    println!(
        "  1 m strip dip {:.2} %; 4-cell corner (1 m) dip {:.2} % +- {:.2} ({} candidates); cube corner (1 m) dip {:.2} % +- {:.2} ({} candidates)",
        100.0 * strip_dip,
        100.0 * c4_dip,
        100.0 * se(corner4),
        corner4.0,
        100.0 * cube_dip,
        100.0 * se(cube),
        cube.0
    );
    assert!(checked > 1000, "too few close pairs checked: {checked}");
    assert!(int > 0.999, "interior keep fraction {int}");
    // Spec bounds (draft, ADR 0147 point 9): 1 m strip dip at most 6 % (GEN-241's existing strip bound); corner dip at most 15 %.
    assert!(strip_dip <= 0.06, "strip dip {strip_dip:.4}");
    assert!(c4_dip <= 0.15 && cube_dip <= 0.15, "corner dip {c4_dip:.4} / cube corner {cube_dip:.4}");
}

// spec: F7 (owner's challenge 2026-12-23), ADR 0145 point 7(a), CON-05: every distribution field and the seed re-key a cell
#[test]
fn p2_every_distribution_field_and_the_seed_rekey_a_cell() {
    let base = p2_retuned_values();
    let th = 0x1234_5678u64;
    let k0 = dist_cell_key(th, &base, SEED);
    assert_eq!(k0, dist_cell_key(th, &base.clone(), SEED), "key not stable");
    let g = base.kinds.iter().position(|k| k.kind_id == GRASS).unwrap();
    type Edit = Box<dyn Fn(&mut DistTable)>;
    let edits: Vec<(&str, Edit)> = vec![
        ("group salt", Box::new(|d| d.groups[0].salt ^= 1)),
        ("group phi", Box::new(|d| d.groups[0].phi += 1e-9)),
        ("group scale", Box::new(|d| d.groups[0].scale_m += 1e-9)),
        ("g", Box::new(move |d| d.kinds[g].g += 1e-9)),
        (
            "own salt",
            Box::new(move |d| {
                if let MaskSource::ComplementTimesOwn { own, .. } = &mut d.kinds[g].mask {
                    own.salt ^= 1;
                }
            }),
        ),
        ("mask source", Box::new(move |d| d.kinds[g].mask = MaskSource::Group(0))),
        ("alpha", Box::new(move |d| d.kinds[g].affinity.as_mut().unwrap().alpha += 1e-9)),
        ("ring width", Box::new(move |d| d.kinds[g].affinity.as_mut().unwrap().width_m += 1e-9)),
        ("targets", Box::new(move |d| d.kinds[g].affinity.as_mut().unwrap().targets = 3)),
        ("k_jitter", Box::new(move |d| d.kinds[g].scale.k_jitter += 1e-9)),
        ("k_mask", Box::new(move |d| d.kinds[g].scale.k_mask += 1e-9)),
        ("k_ring", Box::new(move |d| d.kinds[g].scale.k_ring += 1e-9)),
        ("scale lo", Box::new(move |d| d.kinds[g].scale.lo += 1e-9)),
        ("scale hi", Box::new(move |d| d.kinds[g].scale.hi += 1e-9)),
        ("foot mean", Box::new(move |d| d.kinds[g].foot_r_mean += 1e-9)),
        ("foot sq", Box::new(move |d| d.kinds[g].foot_r_sq += 1e-9)),
        ("foot max", Box::new(move |d| d.kinds[g].foot_r_max += 1e-9)),
        ("stencil", Box::new(|d| d.stencil = Stencil::R2)),
        ("border beta", Box::new(|d| d.border_beta += 1e-9)),
    ];
    for (name, f) in edits {
        let mut d = base.clone();
        f(&mut d);
        assert_ne!(dist_cell_key(th, &d, SEED), k0, "{name} does not re-key");
    }
    assert_ne!(dist_cell_key(th, &base, SEED + 1), k0, "seed does not re-key");
    assert_ne!(dist_cell_key(th ^ 1, &base, SEED), k0, "kind table hash does not re-key");
}

/// A table with every mask salt mixed with `member` (independent clump layouts per ensemble member).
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

/// Window bound proposed for the spec (the owner sets it): ensemble-mean full / neutral within 0.05 of 1 per kind.
const WINDOW_BOUND_PROPOSED: f64 = 0.05;

/// Salt and seed ensemble of window means over three tiers (owner's challenge F8.2): per member a fresh seed and fresh salts.
/// Variants: the retuned values; rocks at g 0 (hard-core rocks); the retuned values on the gated ramp field; the first values
/// (two tiers, X2's table) for comparison. Measurement, not a perf run; prints against the proposed bound and asserts only
/// finiteness (the owner sets the bound).
/// Run: `cargo xtask heavy cargo test --release -p planet-editor --test cover_distribution p2_ensemble -- --ignored --nocapture`
#[test]
#[ignore = "measurement (minutes, release): the window-mean figures of the spec delta"]
fn p2_ensemble_window_mean_bound() {
    let members: u64 = std::env::var("P2_MEMBERS").ok().and_then(|s| s.parse().ok()).unwrap_or(12);
    let t3 = uniform_table3();
    let t2 = uniform_table();
    let (lr, lg) = levels();
    let ls = shrub_level();
    let rock_cells = cells_around(lr, 3);
    let shrub_cells = cells_around(ls, 6);
    let grass_cells = cells_around(lg, 4);
    let (half_r, half_s, half_g) = (480.0, 480.0, 160.0);
    let retuned = p2_retuned_values();
    let mut rocks_g0 = retuned.clone();
    rocks_g0.kinds[0].g = 0.0;
    rocks_g0.kinds[1].g = 0.0;
    let first = p2_first_values();
    let variants: [(&str, &DistTable, &CoverKindTable, &'static Drv, &'static Hgt); 4] = [
        ("retuned, 3 tiers", &retuned, &t3, &flat, &zero_height),
        ("retuned, rocks g 0 (hard-core rocks)", &rocks_g0, &t3, &flat, &zero_height),
        ("retuned, gated ramp field", &retuned, &t3, &drivers, &height),
        ("first values, 2 tiers", &first, &t2, &flat, &zero_height),
    ];
    let mut worst: BTreeMap<String, f64> = BTreeMap::new();
    for (name, dist0, table, drv, hgt) in variants {
        let neutral = DistTable::neutral(table);
        let has_shrub = table.kinds.iter().any(|k| k.class == CoverClass::Shrub);
        let mut whole: BTreeMap<&str, Vec<f64>> = BTreeMap::new();
        let mut quads: BTreeMap<&str, Vec<f64>> = BTreeMap::new();
        let t0 = std::time::Instant::now();
        for m in 0..members {
            let seed = 1000 + m;
            let dist = salted(dist0, m);
            let mut push = |k: &'static str, qn: [usize; 4], qf: [usize; 4]| {
                whole.entry(k).or_default().push(qf.iter().sum::<usize>() as f64 / qn.iter().sum::<usize>().max(1) as f64);
                for q in 0..4 {
                    if qn[q] > 0 {
                        quads.entry(k).or_default().push(qf[q] as f64 / qn[q] as f64);
                    }
                }
            };
            let rn = place_dist_seed(&rock_cells, CoverClass::Rock, table, &neutral, drv, hgt, None, 8, seed);
            let rf = place_dist_seed(&rock_cells, CoverClass::Rock, table, &dist, drv, hgt, None, 8, seed);
            for (kind, kname) in [(BOULDER, "boulder"), (SCREE, "scree")] {
                push(kname, quadrant_counts(&rn, kind, half_r), quadrant_counts(&rf, kind, half_r));
            }
            let dens_r = higher_density(table, &dist, &[CoverClass::Rock], drv, seed);
            let reach_r = reach_of(table, &dist, &[CoverClass::Rock]);
            let tier_r = HigherTier::new(footprints(&[&rf], &dist), 8.0, R, reach_r, &dens_r);
            let sf = if has_shrub {
                let sn = place_dist_seed(&shrub_cells, CoverClass::Shrub, table, &neutral, drv, hgt, None, 8, seed);
                let sf = place_dist_seed(&shrub_cells, CoverClass::Shrub, table, &dist, drv, hgt, Some(&tier_r), 8, seed);
                push("shrub", quadrant_counts(&sn, SHRUB, half_s), quadrant_counts(&sf, SHRUB, half_s));
                Some(sf)
            } else {
                None
            };
            let classes: Vec<CoverClass> = if has_shrub { vec![CoverClass::Rock, CoverClass::Shrub] } else { vec![CoverClass::Rock] };
            let dens_g = higher_density(table, &dist, &classes, drv, seed);
            let fps = match &sf {
                Some(sf) => footprints(&[&rf, sf], &dist),
                None => footprints(&[&rf], &dist),
            };
            let tier_g = HigherTier::new(fps, 8.0, R, reach_of(table, &dist, &classes), &dens_g);
            let gn = place_dist_seed(&grass_cells, CoverClass::GroundCover, table, &neutral, drv, hgt, None, 8, seed);
            let gf = place_dist_seed(&grass_cells, CoverClass::GroundCover, table, &dist, drv, hgt, Some(&tier_g), 8, seed);
            push("grass", quadrant_counts(&gn, GRASS, half_g), quadrant_counts(&gf, GRASS, half_g));
        }
        println!("== {name}: {members} members, {:.1} s", t0.elapsed().as_secs_f64());
        for (k, v) in &whole {
            let (mean, se) = summary(v);
            let q = &quads[k];
            println!(
                "  {k}: whole-window ratio mean {mean:.4} se {se:.4} (min {:.3} max {:.3}); quadrant p5 {:.3} p50 {:.3} p95 {:.3} (n {}); within {WINDOW_BOUND_PROPOSED}: {}",
                pct(v, 0.0),
                pct(v, 1.0),
                pct(q, 0.05),
                pct(q, 0.5),
                pct(q, 0.95),
                q.len(),
                (mean - 1.0).abs() <= WINDOW_BOUND_PROPOSED
            );
            assert!(mean.is_finite());
            let e = worst.entry(k.to_string()).or_insert(0.0);
            *e = e.max((mean - 1.0).abs());
        }
    }
    println!("largest ensemble-mean deviation per kind over the variants: {worst:?}");
}

/// Three-tier cost probe (owner's challenge F6): per-cell build ms (1 thread, warm, uniform field; not a perf measurement) for
/// rock, shrub over rock, grass over rock and shrub, neutral against the retuned values; and a cold `cover_density` count probe:
/// the higher candidates a cold point query on grass evaluates (rocks within rock reach + the grass ring width; shrubs within
/// shrub reach; for each shrub, the rocks within rock reach + the shrub ring width), counted from the stencils, with a time
/// estimate from the per-candidate build cost. Production cost on X1's point evaluation stays X1's schema step.
#[test]
#[ignore = "measurement (seconds, release): counts and timings, not a perf run"]
fn p2_three_tier_cost_probe() {
    let table = uniform_table3();
    let neutral = DistTable::neutral(&table);
    let dist = p2_retuned_values();
    let (lr, lg) = levels();
    let ls = shrub_level();
    let zero = |_: Vec3| 0.0;
    let time = |f: &dyn Fn() -> Placed| {
        let _ = f();
        let t = std::time::Instant::now();
        let r = f();
        (r, t.elapsed().as_secs_f64() * 1e3)
    };
    let rock_cells = cells_around(lr, 1);
    let shrub_cells = cells_around(ls, 1);
    let grass_cells = cells_around(lg, 1);
    let (rn, rn_ms) = time(&|| place_dist(&rock_cells, CoverClass::Rock, &table, &neutral, &flat, &zero, None, 1));
    let (rf, rf_ms) = time(&|| place_dist(&rock_cells, CoverClass::Rock, &table, &dist, &flat, &zero, None, 1));
    let dens_r = higher_density(&table, &dist, &[CoverClass::Rock], &flat, SEED);
    let reach_r = reach_of(&table, &dist, &[CoverClass::Rock]);
    let tier_r = HigherTier::new(footprints(&[&rf], &dist), 8.0, R, reach_r, &dens_r);
    let (sn, sn_ms) = time(&|| place_dist(&shrub_cells, CoverClass::Shrub, &table, &neutral, &flat, &zero, None, 1));
    let (sf, sf_ms) = time(&|| place_dist(&shrub_cells, CoverClass::Shrub, &table, &dist, &flat, &zero, Some(&tier_r), 1));
    let both = [CoverClass::Rock, CoverClass::Shrub];
    let dens_g = higher_density(&table, &dist, &both, &flat, SEED);
    let tier_g = HigherTier::new(footprints(&[&rf, &sf], &dist), 8.0, R, reach_of(&table, &dist, &both), &dens_g);
    let (gn, gn_ms) = time(&|| place_dist(&grass_cells, CoverClass::GroundCover, &table, &neutral, &flat, &zero, None, 1));
    let (gf, gf_ms) = time(&|| place_dist(&grass_cells, CoverClass::GroundCover, &table, &dist, &flat, &zero, Some(&tier_g), 1));
    let per = |p: &Placed, ms: f64| {
        let n = p.len() as f64;
        let cand = p.iter().map(|(r, _)| r.candidate_count).sum::<usize>() as f64 / n;
        let kept = p.iter().map(|(r, _)| r.instances.len()).sum::<usize>() as f64 / n;
        (ms / n, cand, kept)
    };
    for (name, n, f) in [
        ("rock", per(&rn, rn_ms), per(&rf, rf_ms)),
        ("shrub", per(&sn, sn_ms), per(&sf, sf_ms)),
        ("grass", per(&gn, gn_ms), per(&gf, gf_ms)),
    ] {
        println!(
            "{name}: ms per cell neutral {:.1} / retuned {:.1}; candidates {:.0} / {:.0}; kept {:.0} / {:.0}",
            n.0, f.0, n.1, f.1, n.2, f.2
        );
    }
    // Cold point query count probe on grass points.
    let rock_list: Vec<_> = table.kinds.iter().filter(|k| k.class == CoverClass::Rock).collect();
    let shrub_list: Vec<_> = table.kinds.iter().filter(|k| k.class == CoverClass::Shrub).collect();
    let (m_r, m_s) = (dist.m_tier(&rock_list, false), dist.m_tier(&shrub_list, true));
    let reach_s = reach_of(&table, &dist, &[CoverClass::Shrub]);
    let (w_g, w_s) = (2.5, 1.5);
    let stencil_within = |class: CoverClass, level: u8, m: f64, spacing: f64, p: Vec3, reach: f64| -> Vec<Vec3> {
        let c = TileId::from_direction(&TangentWarp, p, level);
        let mut out = Vec::new();
        for cell in std::iter::once(c).chain(c.neighbors8()) {
            let area = cell_spherical_area_m2(cell, R);
            let n = dist_candidate_count(&dist, m, area, spacing);
            let (f, s0, s1, t0, t1) = cell_face_bounds(cell);
            let map = TableMap::new(cell, class, SEED);
            for i in 0..n {
                let (u, v) = map.uv(i);
                let d = face_to_direction(&TangentWarp, f, s0 + (s1 - s0) * u, t0 + (t1 - t0) * v);
                if (d - p).length() * R < reach {
                    out.push(d);
                }
            }
        }
        out
    };
    let fr = LocalFrame::new(centre(), R);
    let (mut n_rock, mut n_shrub, mut n_rock_t) = (0usize, 0usize, 0usize);
    let pts = 200u64;
    for i in 0..pts {
        let h = |k: u64| (planet_core::hash::hash_u64s(0xc01d, &[i, k]) >> 11) as f64 / (1u64 << 53) as f64;
        let p = fr.dir((h(0) - 0.5) * 60.0, (h(1) - 0.5) * 60.0);
        n_rock += stencil_within(CoverClass::Rock, lr, m_r, 6.0, p, reach_r + w_g).len();
        let shrubs = stencil_within(CoverClass::Shrub, ls, m_s, 4.0, p, reach_s);
        n_shrub += shrubs.len();
        for s in shrubs {
            n_rock_t += stencil_within(CoverClass::Rock, lr, m_r, 6.0, s, reach_r + w_s).len();
        }
    }
    let n = pts as f64;
    let (rf_c, sf_c) = (per(&rf, rf_ms), per(&sf, sf_ms));
    let (t_rock, t_shrub) = (rf_c.0 / rf_c.1, sf_c.0 / sf_c.1);
    println!(
        "cold grass point query: rock candidates {:.2} (reach {reach_r:.2} + {w_g} m), shrub candidates {:.2} (reach {reach_s:.2} m), rock candidates under those shrubs {:.2} (reach {reach_r:.2} + {w_s} m); total {:.2}; M_tier rock {m_r:.3}, shrub {m_s:.3}",
        n_rock as f64 / n,
        n_shrub as f64 / n,
        n_rock_t as f64 / n,
        (n_rock + n_shrub + n_rock_t) as f64 / n
    );
    println!(
        "  time estimate from the mean per-candidate build cost (rock {:.2} us, shrub {:.2} us): {:.0} us",
        t_rock * 1e3,
        t_shrub * 1e3,
        1e3 * ((n_rock + n_rock_t) as f64 * t_rock + n_shrub as f64 * t_shrub) / n
    );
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
    let fps = footprints(&[&rf], &full);
    let ring_reads = AtomicUsize::new(0);
    let dens0 = higher_density(&table, &full, &[CoverClass::Rock], &flat, SEED);
    let dens = |d: Vec3| {
        ring_reads.fetch_add(1, Ordering::Relaxed);
        dens0(d)
    };
    let tier = HigherTier::new(fps, 8.0, R, reach_of(&table, &full, &[CoverClass::Rock]), &dens);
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
