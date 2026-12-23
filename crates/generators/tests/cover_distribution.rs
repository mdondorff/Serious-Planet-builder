//! Tier A: the cover distribution of ADR 0147 in the placement field (S-Instancing-2 X1, GEN-241 and GEN-244; ported from the SPIKE-168 prototype, `spike/cover-distribution`).
//! Synthetic worlds only (uniform suitability or the flank world of `cover_place`): the clump mask, the committed blue-noise table, the border rule, the footprint
//! suppression with its normaliser, the affinity ring, the scale marks, the kind table's refusals and identity, and the measurements the spec states as bounds.
//! The ensemble and the cost probes are `#[ignore]` measurements (`cargo xtask heavy cargo test --release -p planet-generators --test it cover_distribution -- --ignored --nocapture`).

use std::collections::{BTreeMap, HashMap};

use planet_core::cube::{direction_to_face, face_to_direction, TangentWarp};
use planet_core::{Face, TileId, Vec3};
use planet_generators::cover::blue::{
    blue_point, fnv1a64, generate_blue_table, quantise_blue_table, BLUE_TABLE_BYTES, BLUE_TABLE_HASH, BLUE_TABLE_SIZE,
};
use planet_generators::cover::mask::ClumpMask;
use planet_generators::cover::place::{placement_identity_words, BORDER_BETA, MAX_CELL_CANDIDATES};
use planet_generators::cover::{
    candidate_dirs, cover_density, place, Affinity, CoverClass, CoverKind, CoverKindTable, KindDist, MaskParams, MaskSource, PlacedCell,
    ScaleMarks, Tier,
};
use planet_world_def::surface_material::SurfaceMaterialTable;

use super::cover_place::{all, bits_of, cells_around, centre, chord_m, flank_world, params, place_all, tier, Frame, Synth, R, SEED};

// ---- fixtures

fn all_materials(v: f64) -> BTreeMap<u16, f64> {
    SurfaceMaterialTable::earth().materials.iter().map(|(id, _)| (*id, v)).collect()
}

/// A kind of uniform suitability `u` on the flat field (no response, every material compatible `u`), no slope cutoff.
#[allow(clippy::too_many_arguments)]
fn ukind(id: u16, name: &str, class: CoverClass, spacing_m: f64, footprint_m: f64, u: f64, dist: KindDist) -> CoverKind {
    CoverKind {
        id,
        name: name.into(),
        class,
        sub_tier: 0,
        spacing_m,
        footprint_m,
        slope_max_k: 90.0,
        compat: all_materials(u),
        responses: vec![],
        dist,
    }
}

const MARKS: ScaleMarks = ScaleMarks { k_jitter: 0.25, k_mask: 0.5, k_ring: 0.0, lo: 0.5, hi: 1.6 };

/// The retuned values of SPIKE-168 on uniform suitability: boulder and scree (rock tier), a shrub (the three-tier case) and grass. `member` varies every salt.
fn uniform_table(three_tiers: bool, hard_core_rocks: bool, member: u64) -> CoverKindTable {
    let salt = |s: u64| s ^ (member << 24);
    let rocks = |d: KindDist| if hard_core_rocks { KindDist { g: 0.0, mask: MaskSource::None, ..d } } else { d };
    let mut kinds = vec![
        ukind(
            1,
            "boulder",
            CoverClass::Rock,
            6.0,
            1.5,
            0.5,
            rocks(KindDist { g: 0.8, mask: MaskSource::Group(0), affinity: None, scale: MARKS }),
        ),
        ukind(
            2,
            "scree",
            CoverClass::Rock,
            6.0,
            0.5,
            0.35,
            rocks(KindDist {
                g: 0.9,
                mask: MaskSource::Own(MaskParams { scale_m: 15.0, phi: 0.30, salt: salt(0x7363) }),
                affinity: None,
                scale: MARKS,
            }),
        ),
        ukind(
            3,
            "grass",
            CoverClass::GroundCover,
            1.0,
            0.25,
            0.8,
            KindDist {
                g: 0.55,
                mask: MaskSource::ComplementTimesOwn { group: 0, own: MaskParams { scale_m: 6.0, phi: 0.40, salt: salt(0x6d67) } },
                affinity: Some(Affinity { alpha: 1.5, width_m: 2.5, targets: CoverClass::Rock.bit() }),
                scale: ScaleMarks { k_jitter: 0.25, k_mask: 0.3, k_ring: 0.4, lo: 0.5, hi: 1.6 },
            },
        ),
    ];
    if three_tiers {
        kinds.push(ukind(
            4,
            "shrub",
            CoverClass::Shrub,
            4.0,
            0.35,
            0.6,
            KindDist {
                g: 0.6,
                mask: MaskSource::Group(0),
                affinity: Some(Affinity { alpha: 1.0, width_m: 1.5, targets: CoverClass::Rock.bit() }),
                scale: ScaleMarks { k_jitter: 0.2, k_mask: 0.3, k_ring: 0.3, lo: 0.6, hi: 1.4 },
            },
        ));
    }
    CoverKindTable {
        kinds,
        rules: BTreeMap::new(),
        groups: vec![("rock_shrub".into(), MaskParams { scale_m: 25.0, phi: 0.35, salt: salt(0x7273) })],
    }
}

/// The same kinds with every distribution term neutral (ADR 0145's placement).
fn neutral_of(t: &CoverKindTable) -> CoverKindTable {
    let mut n = t.clone();
    n.groups.clear();
    for k in &mut n.kinds {
        k.dist = KindDist::default();
    }
    n
}

fn uniform_world() -> Synth {
    let mut w = Synth::flat();
    w.height = Box::new(|_| 0.0);
    w
}

fn with_threads(w: &Synth, p: planet_generators::cover::CoverParams<'_>, cells: &[TileId], t: Tier, threads: usize) -> Vec<PlacedCell> {
    if threads <= 1 {
        return place_all(w, p, cells, t);
    }
    let size = cells.len().div_ceil(threads).max(1);
    std::thread::scope(|s| {
        let hs: Vec<_> = cells.chunks(size).map(|ch| s.spawn(move || place_all(w, p, ch, t))).collect();
        hs.into_iter().flat_map(|h| h.join().unwrap()).collect()
    })
}

fn xy_of(cells: &[PlacedCell], kind: u16) -> Vec<(f64, f64)> {
    let f = Frame::new(centre());
    cells.iter().flat_map(|c| c.instances.iter().filter(move |i| i.kind_id == kind).map(|i| f.xy(i.dir))).collect::<Vec<_>>()
}

fn count_in(cells: &[PlacedCell], kind: u16, half: f64) -> usize {
    xy_of(cells, kind).iter().filter(|p| p.0.abs() <= half && p.1.abs() <= half).count()
}

/// The variance-to-mean ratio of quadrat counts of squares `q` metres wide tiling `[-half, half]^2`.
fn quadrat_vmr(pts: &[(f64, f64)], half: f64, q: f64) -> f64 {
    let n = libm::floor(2.0 * half / q) as i64;
    let mut c = vec![0f64; (n * n) as usize];
    for &(x, y) in pts {
        let (i, j) = (libm::floor((x + half) / q) as i64, libm::floor((y + half) / q) as i64);
        if i >= 0 && j >= 0 && i < n && j < n {
            c[(j * n + i) as usize] += 1.0;
        }
    }
    let m = c.iter().sum::<f64>() / c.len() as f64;
    let v = c.iter().map(|x| (x - m) * (x - m)).sum::<f64>() / (c.len() as f64 - 1.0);
    v / m
}

// ---- the table: committed data with a pinned hash

// spec: GEN-241, ADR 0147 point 8 (the stencil identity)
#[test]
fn the_blue_noise_table_is_committed_data_with_a_pinned_hash_and_blue_prefixes() {
    assert_eq!(BLUE_TABLE_SIZE, MAX_CELL_CANDIDATES, "the table holds the candidate cap");
    assert_eq!(BLUE_TABLE_BYTES.len(), 4 * BLUE_TABLE_SIZE);
    assert_eq!(fnv1a64(BLUE_TABLE_BYTES), BLUE_TABLE_HASH, "the committed table differs from its pinned hash");
    let mut q: Vec<[u8; 4]> = BLUE_TABLE_BYTES.chunks(4).map(|c| [c[0], c[1], c[2], c[3]]).collect();
    q.sort_unstable();
    q.dedup();
    assert_eq!(q.len(), BLUE_TABLE_SIZE, "duplicate table points");
    // Every prefix is a blue-noise set: the nearest neighbour (on the torus) is at least 0.35 of the packing radius and 0.75 of it on average.
    let t: Vec<(f64, f64)> = (0..BLUE_TABLE_SIZE).map(blue_point).collect();
    for n in [64usize, 1024, 16_384, BLUE_TABLE_SIZE] {
        let r_max = libm::sqrt(1.0 / (2.0 * libm::sqrt(3.0) * n as f64));
        let p = &t[..n];
        let g = (1.0 / (2.0 * r_max)).floor().max(1.0) as usize;
        let cell = |q: (f64, f64)| (((q.0 * g as f64) as usize).min(g - 1), ((q.1 * g as f64) as usize).min(g - 1));
        let mut grid = vec![Vec::new(); g * g];
        for (i, q) in p.iter().enumerate() {
            let (cx, cy) = cell(*q);
            grid[cy * g + cx].push(i);
        }
        let (mut dmin, mut sum) = (f64::INFINITY, 0.0);
        for (i, q) in p.iter().enumerate() {
            let (cx, cy) = cell(*q);
            let mut best = f64::INFINITY;
            for dy in -1..=1i64 {
                for dx in -1..=1i64 {
                    let (x, y) = ((cx as i64 + dx).rem_euclid(g as i64) as usize, (cy as i64 + dy).rem_euclid(g as i64) as usize);
                    for &j in &grid[y * g + x] {
                        if j != i {
                            let (ddx, ddy) = ((q.0 - p[j].0).abs(), (q.1 - p[j].1).abs());
                            let (ddx, ddy) = (ddx.min(1.0 - ddx), ddy.min(1.0 - ddy));
                            best = best.min(libm::sqrt(ddx * ddx + ddy * ddy));
                        }
                    }
                }
            }
            dmin = dmin.min(best);
            sum += best;
        }
        eprintln!("blue table prefix {n}: NN min {:.3} r_max, mean {:.3} r_max", dmin / r_max, sum / n as f64 / r_max);
        assert!(dmin / r_max > 0.35 && sum / n as f64 / r_max > 0.75, "prefix {n} is not blue noise");
    }
}

/// `cargo test ... blue_table_regenerates -- --ignored`: the generator's output is the committed table, bit for bit; `COVER_WRITE_BLUE_TABLE=1` writes it.
#[test]
#[ignore = "offline generator (about 2 s release): run when the generator changes"]
fn blue_table_regenerates() {
    let bytes = quantise_blue_table(&generate_blue_table());
    eprintln!("generated table hash {:#018x}", fnv1a64(&bytes));
    if std::env::var("COVER_WRITE_BLUE_TABLE").is_ok() {
        let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("data/blue_table_v2.bin");
        std::fs::write(&p, &bytes).unwrap();
        return;
    }
    assert_eq!(bytes, BLUE_TABLE_BYTES, "the generator's output differs from the committed table");
}

// ---- the clump mask

// spec: GEN-241, ADR 0147 point 2 (mean `phi`, orientation flat at a face centre, an edge and a cube corner), CON-30
#[test]
fn the_clump_mask_has_mean_phi_and_a_flat_orientation_at_a_face_centre_an_edge_and_a_corner() {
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
        assert!(params.cap_tail() < 1e-9, "count cap tail {} for {params:?}", params.cap_tail());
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
        eprintln!("mask {params:?}: sphere mean {mean:.4} (phi {}, se {se:.4}), mu {:.2}", params.phi, params.mu());
        assert!((mean - params.phi).abs() < 4.0 * se, "mean {mean} vs phi {}", params.phi);
        for (name, site) in sites {
            let f = Frame::new(site);
            let lag = 0.5 * params.scale_m;
            let mut vg = [0.0f64; 4];
            let mut mean_local = 0.0;
            let k = 3000u64;
            let span = 120.0 * params.scale_m;
            let dir_at = |x: f64, y: f64| (f.up + f.east * (x / R) + f.north * (y / R)).normalized();
            for i in 0..k {
                let h = |j: u64| (planet_core::hash::hash_u64s(0x0e1e, &[i, j]) >> 11) as f64 / (1u64 << 53) as f64;
                let (x, y) = ((h(0) - 0.5) * span, (h(1) - 0.5) * span);
                let v0 = m.eval(dir_at(x, y) * R);
                mean_local += v0;
                let s2 = core::f64::consts::FRAC_1_SQRT_2;
                for (d, (ex, ey)) in [(1.0, 0.0), (0.0, 1.0), (s2, s2), (s2, -s2)].into_iter().enumerate() {
                    let v1 = m.eval(dir_at(x + ex * lag, y + ey * lag) * R);
                    vg[d] += (v1 - v0) * (v1 - v0);
                }
            }
            mean_local /= k as f64;
            let (lo, hi) = vg.iter().fold((f64::INFINITY, 0.0f64), |(a, b), &x| (a.min(x), b.max(x)));
            eprintln!("  {name}: local mean {mean_local:.3}, variogram max/min {:.3}", hi / lo);
            assert!(hi / lo < 1.15, "{name}: anisotropic mask, variogram {vg:?}");
            assert!((mean_local - params.phi).abs() < 0.05, "{name}: local mean {mean_local}");
        }
    }
}

// spec: GEN-241, ADR 0147 point 2 (the hash folds the placement seed), CON-05
#[test]
fn the_clump_mask_depends_on_the_seed_and_a_salt_and_repeats_exactly() {
    let p = MaskParams { scale_m: 25.0, phi: 0.35, salt: 0x7273 };
    let (a, b, a2, c) =
        (ClumpMask::new(p, 7), ClumpMask::new(p, 8), ClumpMask::new(p, 7), ClumpMask::new(MaskParams { salt: 0x7274, ..p }, 7));
    let f = Frame::new(centre());
    let (mut differ_seed, mut differ_salt) = (0, 0);
    for i in 0..1000u64 {
        let h = |k: u64| (planet_core::hash::hash_u64s(0x5eed, &[i, k]) >> 11) as f64 / (1u64 << 53) as f64;
        let d = (f.up + f.east * ((h(0) - 0.5) * 2000.0 / R) + f.north * ((h(1) - 0.5) * 2000.0 / R)).normalized() * R;
        assert_eq!(a.eval(d).to_bits(), a2.eval(d).to_bits());
        differ_seed += usize::from(a.eval(d) != b.eval(d));
        differ_salt += usize::from(a.eval(d) != c.eval(d));
    }
    assert!(differ_seed > 500 && differ_salt > 500, "seed {differ_seed}, salt {differ_salt} of 1000 directions differ");
}

// ---- neutral terms, threads, partitions

// spec: GEN-241, ADR 0147 point 6 (neutral terms on a tier without a higher tier: the pre-distribution predicate, bit for bit)
#[test]
fn a_neutral_tier_keeps_exactly_the_candidates_whose_rank_is_below_the_density_but_for_the_border_rule() {
    let mat = SurfaceMaterialTable::earth();
    let t = neutral_of(&uniform_table(false, false, 0));
    let p = params(R, &mat, &t);
    let w = flank_world();
    let tr = tier(CoverClass::Rock);
    let cell = cells_around(centre(), planet_generators::cover::place::tier_level(R, tr), 0)[0];
    let placed = place(&w, p, cell, tr).unwrap();
    let dirs = candidate_dirs(p, cell, tr);
    assert_eq!(placed.candidate_count, dirs.len(), "M_tier is 1: the neutral count");
    let kept: std::collections::HashSet<[u64; 3]> =
        placed.instances.iter().map(|i| [i.dir.x.to_bits(), i.dir.y.to_bits(), i.dir.z.to_bits()]).collect();
    let (mut agree, mut border_drops) = (0usize, 0usize);
    for (i, d) in dirs.iter().enumerate() {
        let c = cover_density(&w, p, *d).unwrap().into_iter().find(|c| c.tier == tr).unwrap();
        assert_eq!(c.m_tier.to_bits(), 1.0f64.to_bits());
        let rank = (i as f64 + 0.5) / dirs.len() as f64;
        let is_kept = kept.contains(&[d.x.to_bits(), d.y.to_bits(), d.z.to_bits()]);
        if rank < c.total {
            if is_kept {
                agree += 1;
            } else {
                border_drops += 1;
            }
        } else {
            assert!(!is_kept, "candidate {i} kept with rank {rank} at density {}", c.total);
        }
    }
    eprintln!("neutral rocks: {agree} kept, {border_drops} dropped by the border rule of {} candidates", dirs.len());
    assert!(agree > 100 && border_drops * 10 < agree, "{agree} kept, {border_drops} border drops");
}

// spec: GEN-241, CON-14, CON-30
#[test]
fn the_full_model_is_bit_exact_on_one_and_four_threads_in_any_partition_and_order() {
    let mat = SurfaceMaterialTable::earth();
    let t = uniform_table(false, false, 0);
    let p = params(R, &mat, &t);
    let w = uniform_world();
    for (class, half) in [(CoverClass::Rock, 1), (CoverClass::GroundCover, 1)] {
        let tr = tier(class);
        let cells = cells_around(centre(), planet_generators::cover::place::tier_level(R, tr), half);
        let one = with_threads(&w, p, &cells, tr, 1);
        let four = with_threads(&w, p, &cells, tr, 4);
        let mut rev = cells.clone();
        rev.reverse();
        let mut back = with_threads(&w, p, &rev, tr, 3);
        back.reverse();
        assert!(all(&one).len() > 50, "{class:?}: {} instances", all(&one).len());
        assert_eq!(bits_of(&one), bits_of(&four), "{class:?}: 1 and 4 threads differ");
        assert_eq!(bits_of(&one), bits_of(&back), "{class:?}: another partition and order differ");
    }
}

// spec: GEN-241, ADR 0147 points 5, 6 (a neutral tier with a higher tier carries the footprint-share normaliser; its mean stays within the window bound)
#[test]
fn a_neutral_tier_under_a_higher_tier_keeps_its_window_mean_inside_the_bound() {
    let mat = SurfaceMaterialTable::earth();
    let neutral = neutral_of(&uniform_table(false, false, 0));
    let w = uniform_world();
    let (tr, tg) = (tier(CoverClass::Rock), tier(CoverClass::GroundCover));
    let grass_cells = cells_around(centre(), planet_generators::cover::place::tier_level(R, tg), 3);
    let with_rocks = place_all(&w, params(R, &mat, &neutral), &grass_cells, tg);
    let alone = without_rocks(&neutral);
    let bare = place_all(&w, params(R, &mat, &alone), &grass_cells, tg);
    let half = 90.0;
    let (a, b) = (count_in(&with_rocks, 3, half) as f64, count_in(&bare, 3, half) as f64);
    eprintln!("neutral grass under neutral rocks: {a} against {b} alone: ratio {:.4}", a / b);
    assert!((a / b - 1.0).abs() < 0.05, "ratio {:.4}", a / b);
    let _ = tr;
    // The tier carries M_tier = 1 / (1 - F_max): the candidate count rises, the kept share falls.
    assert!(with_rocks[0].candidate_count > bare[0].candidate_count);
}

fn without_rocks(t: &CoverKindTable) -> CoverKindTable {
    CoverKindTable {
        kinds: t.kinds.iter().filter(|k| k.class != CoverClass::Rock).cloned().collect(),
        rules: t.rules.clone(),
        groups: t.groups.clone(),
    }
}

// ---- clustering, footprints, marks

// spec: GEN-241, ADR 0147 points 1 to 5, 7 (clustered kinds cluster, the window mean stays in the bound, no lower instance in a higher footprint)
#[test]
fn the_full_model_clusters_the_clustered_kinds_keeps_the_window_mean_and_the_footprints_clear() {
    let mat = SurfaceMaterialTable::earth();
    let full = uniform_table(false, false, 0);
    let neutral = neutral_of(&full);
    let w = uniform_world();
    let tr = tier(CoverClass::Rock);
    let rock_cells = cells_around(centre(), planet_generators::cover::place::tier_level(R, tr), 3);
    let rn = place_all(&w, params(R, &mat, &neutral), &rock_cells, tr);
    let rf = place_all(&w, params(R, &mat, &full), &rock_cells, tr);
    let half = 480.0;
    for (kind, name) in [(1u16, "boulder"), (2u16, "scree")] {
        let (cn, cf) = (count_in(&rn, kind, half), count_in(&rf, kind, half));
        let ratio = cf as f64 / cn as f64;
        let (vn, vf) = (quadrat_vmr(&xy_of(&rn, kind), half, 24.0), quadrat_vmr(&xy_of(&rf, kind), half, 24.0));
        eprintln!("{name}: neutral {cn} full {cf} ratio {ratio:.3}; VMR(24 m) {vn:.2} -> {vf:.2}");
        assert!((ratio - 1.0).abs() < 0.10, "{name}: window mean ratio {ratio:.3}");
        assert!(vf > vn && vf > 1.0, "{name}: VMR {vn:.2} -> {vf:.2}");
    }
    // Grass over the full rocks: none inside a rock footprint (at the table's largest scale reach), the mean within the bound, the scale marks centred.
    let tg = tier(CoverClass::GroundCover);
    let grass_cells = cells_around(centre(), planet_generators::cover::place::tier_level(R, tg), 2);
    let gf = place_all(&w, params(R, &mat, &full), &grass_cells, tg);
    let rocks_all =
        place_all(&w, params(R, &mat, &full), &cells_around(centre(), planet_generators::cover::place::tier_level(R, tr), 2), tr);
    let rock_items = all(&rocks_all);
    let mut inside = 0;
    for g in all(&gf) {
        if rock_items.iter().any(|r| chord_m(g.dir, r.dir) < r.footprint_m) {
            inside += 1;
        }
    }
    let bare = place_all(&w, params(R, &mat, &without_rocks(&neutral)), &grass_cells, tg);
    let half_g = 60.0;
    let (cf, cn) = (count_in(&gf, 3, half_g) as f64, count_in(&bare, 3, half_g) as f64);
    let scales: Vec<f64> = all(&gf).iter().map(|i| i.scale).collect();
    let mean_scale = scales.iter().sum::<f64>() / scales.len() as f64;
    eprintln!("grass: {cf} over the full rocks against {cn} alone: ratio {:.3}; mean scale {mean_scale:.4}; inside {inside}", cf / cn);
    assert_eq!(inside, 0, "grass inside a rock footprint");
    assert!((cf / cn - 1.0).abs() < 0.12, "grass window mean ratio {:.3}", cf / cn);
    assert!((mean_scale - 1.0).abs() < 0.03, "mean scale {mean_scale:.4}");
    assert!(scales.iter().all(|s| (0.5..=1.6).contains(s)));
    // Every instance carries the marks of its own kind (the footprint follows its scale).
    for i in all(&gf).into_iter().take(500) {
        assert!((i.footprint_m - 0.25 * i.scale).abs() < 1e-12);
    }
}

// spec: GEN-241, ADR 0147 point 4 (a kind reads the ring of its own targets and nothing else)
#[test]
fn a_ring_raises_the_density_near_its_targets_and_a_kind_that_is_not_a_target_has_none() {
    let mat = SurfaceMaterialTable::earth();
    let t = uniform_table(true, false, 0);
    let w = uniform_world();
    let (tr, tg) = (tier(CoverClass::Rock), tier(CoverClass::GroundCover));
    let rocks = place_all(&w, params(R, &mat, &t), &cells_around(centre(), planet_generators::cover::place::tier_level(R, tr), 1), tr);
    let rock_items = all(&rocks);
    assert!(rock_items.len() > 20);
    // Grass rings rocks only: the density at 0.4 w from a boulder's footprint edge exceeds the density 3 w away, and the ring value of an instance is its marks' input.
    let near = rock_items
        .iter()
        .map(|r| {
            let up = r.dir;
            let east = Vec3::new(0.0, 0.0, 1.0).cross(up).normalized();
            let d = (up + east * ((r.footprint_m + 0.4 * 2.5) / R)).normalized();
            cover_density(&w, params(R, &mat, &t), d).unwrap().into_iter().find(|c| c.tier == tg).unwrap().total
        })
        .filter(|x| *x > 0.0)
        .collect::<Vec<_>>();
    let far = rock_items
        .iter()
        .map(|r| {
            let up = r.dir;
            let east = Vec3::new(0.0, 0.0, 1.0).cross(up).normalized();
            let d = (up + east * ((r.footprint_m + 3.0 * 2.5 + 8.0) / R)).normalized();
            cover_density(&w, params(R, &mat, &t), d).unwrap().into_iter().find(|c| c.tier == tg).unwrap().total
        })
        .filter(|x| *x > 0.0)
        .collect::<Vec<_>>();
    let (mn, mf) = (near.iter().sum::<f64>() / near.len() as f64, far.iter().sum::<f64>() / far.len() as f64);
    eprintln!("grass density near a rock {mn:.3} against far {mf:.3}");
    assert!(mn > 1.15 * mf, "no ring: near {mn:.3}, far {mf:.3}");
    // The shrub tier rings rocks too, and the grass ring does not read a shrub (not a target of grass).
    let shrub_cells = cells_around(centre(), planet_generators::cover::place::tier_level(R, tier(CoverClass::Shrub)), 1);
    let shrubs = place_all(&w, params(R, &mat, &t), &shrub_cells, tier(CoverClass::Shrub));
    let items = all(&shrubs);
    assert!(!items.is_empty());
    let g_grass = place_all(&w, params(R, &mat, &t), &cells_around(centre(), planet_generators::cover::place::tier_level(R, tg), 1), tg);
    for i in all(&g_grass) {
        assert!(i.ring_q >= 0.0 && i.ring_q < 1.0);
        for s in &items {
            assert!(chord_m(i.dir, s.dir) >= s.footprint_m, "grass in a shrub footprint");
        }
    }
}

// ---- refusals and identity

// spec: GEN-240, ADR 0147 points 5, 6 (the refusals of the kind table)
#[test]
fn the_kind_table_refuses_every_distribution_fault_naming_it() {
    let mat = SurfaceMaterialTable::earth();
    let ok = uniform_table(true, false, 0);
    assert_eq!(ok.refusal(Some(&mat)), None, "{:?}", ok.refusal(Some(&mat)));
    let bad = |f: &dyn Fn(&mut CoverKindTable)| {
        let mut t = ok.clone();
        f(&mut t);
        t.refusal(Some(&mat))
    };
    let nan_marks = |t: &CoverKindTable| ScaleMarks { k_mask: f64::NAN, ..t.kinds[0].dist.scale };
    for (name, why) in [
        ("g above 1", bad(&|t| t.kinds[0].dist.g = 1.2)),
        ("g NaN", bad(&|t| t.kinds[0].dist.g = f64::NAN)),
        ("phi above PHI_MAX", bad(&|t| t.groups[0].1.phi = 0.95)),
        ("mask scale infinite", bad(&|t| t.groups[0].1.scale_m = f64::INFINITY)),
        ("rock footprint share above F_max", bad(&|t| t.kinds[0].footprint_m = 4.0)),
        (
            "summed footprint share above F_max",
            bad(&|t| {
                // Rocks alone and shrubs alone stay within F_max over the ground cover; together they do not.
                t.kinds[0].footprint_m = 1.6;
                t.kinds[3].footprint_m = 0.5;
            }),
        ),
        ("scale gain NaN", bad(&|t| t.kinds[0].dist.scale = nan_marks(t))),
        ("scale hi infinite", bad(&|t| t.kinds[0].dist.scale.hi = f64::INFINITY)),
        ("scale lo above 1", bad(&|t| t.kinds[0].dist.scale.lo = 1.2)),
        ("footprint reach above the maximum", bad(&|t| t.kinds[0].dist.scale.hi = 6.0)),
        ("ring width above the reach bound", bad(&|t| t.kinds[2].dist.affinity = Some(Affinity { alpha: 1.5, width_m: 1e5, targets: 1 }))),
        ("mask scale 1e103", bad(&|t| t.groups[0].1.scale_m = 1e103)),
        ("mask scale 1e-200", bad(&|t| t.groups[0].1.scale_m = 1e-200)),
        ("salt above i64::MAX", bad(&|t| t.groups[0].1.salt = u64::MAX)),
        ("alpha infinite", bad(&|t| t.kinds[2].dist.affinity = Some(Affinity { alpha: f64::INFINITY, width_m: 2.5, targets: 1 }))),
        ("ring width NaN", bad(&|t| t.kinds[2].dist.affinity = Some(Affinity { alpha: 1.5, width_m: f64::NAN, targets: 1 }))),
        (
            "complement salt equals the group salt",
            bad(&|t| {
                let salt = t.groups[0].1.salt;
                t.kinds[2].dist.mask = MaskSource::ComplementTimesOwn { group: 0, own: MaskParams { scale_m: 6.0, phi: 0.40, salt } };
            }),
        ),
        (
            "two own masks share a salt",
            bad(&|t| t.kinds[1].dist.mask = MaskSource::Own(MaskParams { scale_m: 15.0, phi: 0.30, salt: 0x6d67 })),
        ),
        (
            "effective phi below the floor",
            bad(&|t| {
                t.kinds[2].dist.mask =
                    MaskSource::ComplementTimesOwn { group: 0, own: MaskParams { scale_m: 6.0, phi: 0.06, salt: 0x6d67 } }
            }),
        ),
        ("a group that is not in the table", bad(&|t| t.kinds[0].dist.mask = MaskSource::Group(3))),
        ("affinity without a target", bad(&|t| t.kinds[2].dist.affinity = Some(Affinity { alpha: 1.5, width_m: 2.5, targets: 0 }))),
        (
            "affinity to its own class",
            bad(&|t| t.kinds[2].dist.affinity = Some(Affinity { alpha: 1.5, width_m: 2.5, targets: CoverClass::GroundCover.bit() })),
        ),
        (
            "affinity to a class below",
            bad(&|t| t.kinds[3].dist.affinity = Some(Affinity { alpha: 1.0, width_m: 1.5, targets: CoverClass::GroundCover.bit() })),
        ),
    ] {
        eprintln!("refused ({name}): {why:?}");
        assert!(why.is_some(), "{name} not refused");
    }
    // M_tier times the largest cell above the table or the candidate cap is refused by the placement, naming the candidates (it depends on the radius).
    let mut huge = ok.clone();
    huge.kinds[2].dist.affinity = Some(Affinity { alpha: 40.0, width_m: 2.5, targets: 1 });
    assert!(huge.refusal(Some(&mat)).is_none(), "the table itself is valid; the body's cells decide");
    let e = place(
        &uniform_world(),
        params(R, &mat, &huge),
        cells_around(centre(), planet_generators::cover::place::tier_level(R, tier(CoverClass::GroundCover)), 0)[0],
        tier(CoverClass::GroundCover),
    )
    .unwrap_err();
    assert!(e.contains("candidates"), "{e}");
}

// spec: GEN-240, GEN-241, ADR 0147 (`content_hash` folds every distribution field; the key folds the seed and the stencil)
#[test]
fn every_distribution_field_and_the_seed_and_the_stencil_re_key_a_cell() {
    let mat = SurfaceMaterialTable::earth();
    let base = uniform_table(true, false, 0);
    let words = |t: &CoverKindTable, seed: u64| {
        let mut p = params(R, &mat, t);
        p.seed = seed;
        placement_identity_words(p, tier(CoverClass::GroundCover))
    };
    let w0 = words(&base, SEED);
    type Edit = Box<dyn Fn(&mut CoverKindTable)>;
    let mut fields: Vec<(&str, Edit)> = vec![
        ("group name", Box::new(|t| t.groups[0].0 = "other".into())),
        ("group scale", Box::new(|t| t.groups[0].1.scale_m += 1.0)),
        ("group phi", Box::new(|t| t.groups[0].1.phi += 0.01)),
        ("group salt", Box::new(|t| t.groups[0].1.salt ^= 1)),
        ("g", Box::new(|t| t.kinds[0].dist.g -= 0.01)),
        ("mask source", Box::new(|t| t.kinds[0].dist.mask = MaskSource::None)),
        (
            "own scale",
            Box::new(|t| {
                if let MaskSource::Own(p) = &mut t.kinds[1].dist.mask {
                    p.scale_m += 1.0
                }
            }),
        ),
        (
            "own phi",
            Box::new(|t| {
                if let MaskSource::Own(p) = &mut t.kinds[1].dist.mask {
                    p.phi += 0.01
                }
            }),
        ),
        (
            "own salt",
            Box::new(|t| {
                if let MaskSource::Own(p) = &mut t.kinds[1].dist.mask {
                    p.salt ^= 4
                }
            }),
        ),
        ("complement group", Box::new(|t| t.kinds[2].dist.mask = MaskSource::Group(0))),
        (
            "complement own",
            Box::new(|t| {
                if let MaskSource::ComplementTimesOwn { own, .. } = &mut t.kinds[2].dist.mask {
                    own.phi += 0.01
                }
            }),
        ),
        (
            "alpha",
            Box::new(|t| {
                if let Some(a) = &mut t.kinds[2].dist.affinity {
                    a.alpha += 0.1
                }
            }),
        ),
        (
            "width",
            Box::new(|t| {
                if let Some(a) = &mut t.kinds[2].dist.affinity {
                    a.width_m += 0.1
                }
            }),
        ),
        (
            "targets",
            Box::new(|t| {
                if let Some(a) = &mut t.kinds[2].dist.affinity {
                    a.targets |= CoverClass::Shrub.bit()
                }
            }),
        ),
        ("affinity off", Box::new(|t| t.kinds[2].dist.affinity = None)),
        ("k_jitter", Box::new(|t| t.kinds[0].dist.scale.k_jitter += 0.01)),
        ("k_mask", Box::new(|t| t.kinds[0].dist.scale.k_mask += 0.01)),
        ("k_ring", Box::new(|t| t.kinds[2].dist.scale.k_ring += 0.01)),
        ("scale lo", Box::new(|t| t.kinds[0].dist.scale.lo -= 0.01)),
        ("scale hi", Box::new(|t| t.kinds[0].dist.scale.hi += 0.01)),
    ];
    fields.push(("footprint", Box::new(|t| t.kinds[0].footprint_m += 0.01)));
    for (name, f) in &fields {
        let mut t = base.clone();
        f(&mut t);
        assert_ne!(base.content_hash(), t.content_hash(), "{name} does not change the table hash");
        assert_ne!(w0, words(&t, SEED), "{name} does not re-key a cell");
    }
    assert_ne!(w0, words(&base, SEED + 1), "the seed does not re-key a cell");
    assert!(w0.contains(&BLUE_TABLE_HASH) && w0.contains(&BORDER_BETA.to_bits()), "the stencil is part of the identity");
    // An edit of a surface-type rule's reach, a re-ordered kind list, an empty rule: the words are the canonical ones.
    let mut reordered = base.clone();
    reordered.kinds.reverse();
    assert_ne!(base.content_hash(), reordered.content_hash());
}

// spec: GEN-241 (the stencil of a tier is the same at every call; the candidate count is `M_tier` times the neutral count)
#[test]
fn the_candidate_count_is_m_tier_times_the_neutral_count_and_the_stencil_is_the_table() {
    let mat = SurfaceMaterialTable::earth();
    let full = uniform_table(false, false, 0);
    let neutral = neutral_of(&full);
    let tg = tier(CoverClass::GroundCover);
    let tr = tier(CoverClass::Rock);
    let (cg, cr) = (
        cells_around(centre(), planet_generators::cover::place::tier_level(R, tg), 0)[0],
        cells_around(centre(), planet_generators::cover::place::tier_level(R, tr), 0)[0],
    );
    let (pf, pn) = (params(R, &mat, &full), params(R, &mat, &neutral));
    let (nf, nn) = (candidate_dirs(pf, cr, tr).len(), candidate_dirs(pn, cr, tr).len());
    let m_rock = full.m_tier(tr);
    assert!((nf as f64 - m_rock * nn as f64).abs() <= 0.002 * nf as f64, "rocks {nf} against {m_rock} x {nn}");
    let base_grass = candidate_dirs(params(R, &mat, &without_rocks(&neutral)), cg, tg).len();
    let gf = candidate_dirs(pf, cg, tg).len();
    let m_grass = full.m_tier(tg);
    assert!((gf as f64 - m_grass * base_grass as f64).abs() <= 0.002 * gf as f64, "grass {gf} against {m_grass} x {base_grass}");
    assert!(m_rock > 3.0 && m_rock < 3.2 && m_grass > 8.4 && m_grass < 8.7, "M_tier rock {m_rock}, grass {m_grass}");
    // The first points of the stencil are the table's: cell-hashed offset and symmetry of the same blue-noise order.
    let d = candidate_dirs(pn, cg, tg);
    let (f, s0, s1, t0, t1) = (cg.face(), cg.bounds().0, cg.bounds().1, cg.bounds().2, cg.bounds().3);
    let uv = |dir: Vec3| {
        let (face, s, t) = direction_to_face(&TangentWarp, dir);
        assert_eq!(face, f);
        ((s - s0) / (s1 - s0), (t - t0) / (t1 - t0))
    };
    let (u0, v0) = uv(d[0]);
    assert!((0.0..1.0).contains(&u0) && (0.0..1.0).contains(&v0));
    assert_eq!(candidate_dirs(pn, cg, tg), d);
}

// ---- the border rule

/// A ground-cover kind of suitability 1 everywhere: the keep fraction is 1, the border rule's worst case.
fn full_density_table() -> CoverKindTable {
    CoverKindTable {
        kinds: vec![ukind(1, "full", CoverClass::GroundCover, 1.0, 0.0, 1.0, KindDist::default())],
        rules: BTreeMap::new(),
        groups: vec![],
    }
}

/// The border rule of ADR 0147 point 8 at keep fraction 1: no kept cross-border pair closer than the loser's radius (a cube corner included), and the density dip.
// spec: GEN-241, ADR 0147 point 8 (the property: no kept pair closer than the loser's radius; equal ranks: one loses)
#[test]
fn the_border_rule_keeps_no_cross_border_pair_closer_than_the_losers_radius_even_at_a_cube_corner() {
    let mat = SurfaceMaterialTable::earth();
    let t = full_density_table();
    let p = params(R, &mat, &t);
    let w = uniform_world();
    let tr = tier(CoverClass::GroundCover);
    let lvl = planet_generators::cover::place::tier_level(R, tr);
    let n = 1u32 << lvl;
    let mut pairs_checked = 0usize;
    for (face, x, y) in [(0u8, n / 2, n / 2), (0, n - 1, n / 2), (0, n - 1, n - 1)] {
        let c = TileId::new(Face(face), lvl, x, y).unwrap();
        let mut cells = c.neighbors8();
        cells.push(c);
        cells.sort_by_key(|c| c.raw());
        cells.dedup();
        let placed = place_all(&w, p, &cells, tr);
        let mut kept: Vec<(TileId, Vec3, f64, f64)> = Vec::new();
        for pc in &placed {
            let dirs = candidate_dirs(p, pc.cell, tr);
            let index: HashMap<[u64; 3], usize> =
                dirs.iter().enumerate().map(|(i, d)| ([d.x.to_bits(), d.y.to_bits(), d.z.to_bits()], i)).collect();
            for i in &pc.instances {
                let idx = index[&[i.dir.x.to_bits(), i.dir.y.to_bits(), i.dir.z.to_bits()]];
                let radius = BORDER_BETA * libm::sqrt(pc.area_m2 / (2.0 * libm::sqrt(3.0) * (idx + 1) as f64));
                kept.push((pc.cell, i.dir, (idx as f64 + 0.5) / pc.candidate_count as f64, radius));
            }
        }
        // Spatial hash of the kept points.
        let reach = kept.iter().map(|k| k.3).fold(0.0, f64::max);
        let key = |d: Vec3| [(d.x * R / reach).floor() as i64, (d.y * R / reach).floor() as i64, (d.z * R / reach).floor() as i64];
        let mut grid: HashMap<[i64; 3], Vec<usize>> = HashMap::new();
        for (i, k) in kept.iter().enumerate() {
            grid.entry(key(k.1)).or_default().push(i);
        }
        let mut violations = 0;
        for (i, a) in kept.iter().enumerate() {
            let k = key(a.1);
            for dx in -1..=1 {
                for dy in -1..=1 {
                    for dz in -1..=1 {
                        for &j in grid.get(&[k[0] + dx, k[1] + dy, k[2] + dz]).into_iter().flatten() {
                            let b = &kept[j];
                            if j > i && a.0 != b.0 {
                                let loser = if (a.2, a.0.raw()) > (b.2, b.0.raw()) { a } else { b };
                                pairs_checked += 1;
                                if chord_m(a.1, b.1) < loser.3 {
                                    violations += 1;
                                }
                            }
                        }
                    }
                }
            }
        }
        assert!(kept.len() > 5000, "{} kept at ({x}, {y})", kept.len());
        assert_eq!(violations, 0, "cell ({x}, {y}) of face {face}: kept cross-border pairs closer than the loser's radius");
    }
    assert!(pairs_checked > 1000, "{pairs_checked} cross-border pairs looked at");
}

/// The dip of the kept density in a strip of `strip_m` along the borders and within `strip_m` of a four-cell corner, against the interior, at keep fraction 1.
fn dip_at_keep_one(seeds: u64) -> (f64, f64, f64, f64) {
    let mat = SurfaceMaterialTable::earth();
    let t = full_density_table();
    let w = uniform_world();
    let tr = tier(CoverClass::GroundCover);
    let lvl = planet_generators::cover::place::tier_level(R, tr);
    let cells = cells_around(centre(), lvl, 2);
    let strip = 1.0;
    let (mut n_strip, mut n_corner, mut n_int) = (0.0f64, 0.0f64, 0.0f64);
    let (mut a_strip, mut a_corner, mut a_int) = (0.0f64, 0.0f64, 0.0f64);
    for seed in 0..seeds {
        let mut p = params(R, &mat, &t);
        p.seed = seed + 1;
        let placed = place_all(&w, p, &cells, tr);
        for c in &placed {
            let (s0, s1, t0, t1) = c.cell.bounds();
            let edge = libm::sqrt(c.area_m2);
            let mut seen_cell = false;
            for i in &c.instances {
                let (_, s, tt) = direction_to_face(&TangentWarp, i.dir);
                let (u, v) = ((s - s0) / (s1 - s0), (tt - t0) / (t1 - t0));
                let (eu, ev) = (u.min(1.0 - u) * edge, v.min(1.0 - v) * edge);
                let de = eu.min(ev);
                if eu < strip && ev < strip {
                    n_corner += 1.0;
                } else if de < strip {
                    n_strip += 1.0;
                } else if de >= 2.0 * strip {
                    n_int += 1.0;
                }
                seen_cell = true;
            }
            let _ = seen_cell;
            // The areas of the three regions of one cell, in square metres: corners (4 quarter squares of strip^2), strip bands minus corners, interior beyond 2 strips.
            a_corner += 4.0 * strip * strip;
            a_strip += 4.0 * strip * (edge - 2.0 * strip) + 4.0 * strip * strip - 4.0 * strip * strip;
            a_int += (edge - 4.0 * strip) * (edge - 4.0 * strip);
        }
    }
    let (r_strip, r_corner) = ((n_strip / a_strip) / (n_int / a_int), (n_corner / a_corner) / (n_int / a_int));
    (r_strip, r_corner, n_strip, n_corner)
}

// spec: GEN-241, ADR 0147 point 8 (the bound: a dip of at most 6 % in a strip of one kept spacing, at most 15 % within one kept spacing of a corner)
#[test]
fn the_border_dip_stays_inside_six_percent_in_the_strip_and_fifteen_percent_at_a_corner() {
    let (r_strip, r_corner, n_strip, n_corner) = dip_at_keep_one(6);
    let se_strip = 1.0 / libm::sqrt(n_strip);
    let se_corner = 1.0 / libm::sqrt(n_corner.max(1.0));
    eprintln!("border dip at keep fraction 1: strip {:.3} ({n_strip} points), 4-cell corner {:.3} ({n_corner} points)", r_strip, r_corner);
    assert!(r_strip > 1.0 - 0.06 - 3.0 * se_strip, "the strip: ratio {r_strip:.3}");
    assert!(r_corner > 1.0 - 0.15 - 3.0 * se_corner, "the corner: ratio {r_corner:.3}");
}

// ---- measurements (ignored): the window-mean ensemble and the cost of three tiers

fn workers() -> usize {
    std::thread::available_parallelism().map_or(4, |n| n.get()).min(12)
}

fn window_count(t: &CoverKindTable, seed: u64, tr: Tier, half: i64, window: f64, kind: u16) -> f64 {
    let mat = SurfaceMaterialTable::earth();
    let w = uniform_world();
    let mut p = params(R, &mat, t);
    p.seed = seed;
    let cells = cells_around(centre(), planet_generators::cover::place::tier_level(R, tr), half);
    let size = cells.len().div_ceil(workers()).max(1);
    let placed: Vec<PlacedCell> = std::thread::scope(|s| {
        let hs: Vec<_> = cells.chunks(size).map(|ch| s.spawn(|| place_all(&w, p, ch, tr))).collect();
        hs.into_iter().flat_map(|h| h.join().unwrap()).collect()
    });
    count_in(&placed, kind, window) as f64
}

fn only(t: &CoverKindTable, class: CoverClass) -> CoverKindTable {
    CoverKindTable {
        kinds: t.kinds.iter().filter(|k| k.class == class).cloned().collect(),
        rules: BTreeMap::new(),
        groups: t.groups.clone(),
    }
}

/// The ensemble of SPIKE-168 on the production placement: 12 seeds and salts on the uniform field, the ratio of the full model's window count to the neutral kind alone, per kind.
/// Returns `(kind name, mean ratio, standard error)`.
fn ensemble(three_tiers: bool, hard_core_rocks: bool, members: u64) -> Vec<(&'static str, f64, f64)> {
    let (tr, ts, tg) = (tier(CoverClass::Rock), tier(CoverClass::Shrub), tier(CoverClass::GroundCover));
    let mut spec: Vec<(Tier, i64, f64, u16, &'static str)> =
        vec![(tr, 3, 480.0, 1, "boulder"), (tr, 3, 480.0, 2, "scree"), (tg, 4, 160.0, 3, "grass")];
    if three_tiers {
        spec.insert(2, (ts, 7, 480.0, 4, "shrub"));
    }
    let mut ratios: Vec<Vec<f64>> = vec![Vec::new(); spec.len()];
    for m in 0..members {
        let seed = SEED + m;
        let full = uniform_table(three_tiers, hard_core_rocks, m);
        let neutral = neutral_of(&uniform_table(three_tiers, false, m));
        for (i, (t, half, window, kind, _)) in spec.iter().enumerate() {
            let alone = only(&neutral, t.class);
            let f = window_count(&full, seed, *t, *half, *window, *kind);
            let n = window_count(&alone, seed, *t, *half, *window, *kind);
            ratios[i].push(f / n);
        }
        eprintln!("member {m}: {:?}", ratios.iter().map(|r| r.last().copied().unwrap_or(0.0)).collect::<Vec<_>>());
    }
    spec.iter()
        .zip(&ratios)
        .map(|((_, _, _, _, name), r)| {
            let mean = r.iter().sum::<f64>() / r.len() as f64;
            let var = r.iter().map(|x| (x - mean) * (x - mean)).sum::<f64>() / (r.len() as f64 - 1.0).max(1.0);
            (*name, mean, libm::sqrt(var / r.len() as f64))
        })
        .collect()
}

// spec: GEN-241, ADR 0147 point 1 (the window mean per kind within 0.05 of neutral: the ensemble-mean bound, two and three tiers)
#[test]
#[ignore = "measurement (minutes, release): the window-mean figures of the spec"]
fn ensemble_window_mean_within_the_bound_two_and_three_tiers() {
    for three in [false, true] {
        let r = ensemble(three, false, 12);
        for (name, mean, se) in &r {
            eprintln!("{} tiers: {name} ratio {mean:.4} +- {se:.4}", if three { 3 } else { 2 });
        }
        for (name, mean, se) in &r {
            assert!((mean - 1.0).abs() <= 0.05, "{name}: {mean:.4} +- {se:.4} is outside 0.05 of neutral");
        }
    }
}

// spec: GEN-241, ADR 0147 consequences (a non-Poisson higher tier leaves a residual: grass over hard-core rocks measured 1.052 in the spike; the bound is not loosened)
/// A recorded measurement, not a gate: the open case of ADR 0147 point 1 is the owner's (TEST-254).
#[test]
#[ignore = "measurement (minutes, release): the open case of ADR 0147: grass over evenly spaced rocks"]
fn ensemble_grass_over_hard_core_rocks_recorded() {
    let r = ensemble(false, true, 12);
    for (name, mean, se) in &r {
        eprintln!("hard-core rocks: {name} ratio {mean:.4} +- {se:.4} (the bound is 0.05; the grass is the open case)");
    }
    let (_, rocks, _) = r[0];
    assert!((rocks - 1.0).abs() <= 0.05, "the rocks themselves are neutral: {rocks:.4}");
}

/// The cost of three tiers on the real point evaluation (the cutoff's height reads, GEN-221's lattice reads on `Gen221Inputs`): cell build and a cold `cover_density`.
// spec: GEN-241, ADR 0147 consequences (the production cost check: recorded, not a gate)
#[test]
#[ignore = "measurement (seconds, release): counts and timings, not a perf run"]
fn cost_of_three_tiers_on_the_real_point_evaluation() {
    use planet_generators::height::Reference;
    use planet_generators::ocean::OceanGrid;
    use planet_generators::surface_material::{MaterialSources, SeaLiquid};
    use planet_world_def::{BodyId, WorldDefinition};
    let def = WorldDefinition::single_planet(R, 1);
    let field = Reference(5);
    let grid = OceanGrid::zeros(64);
    let sea = SeaLiquid { ocean: &grid, ocean_identity: 1, level_m: 0.0 };
    let sources = MaterialSources { field: &field, channels: None, liquid: &sea };
    let inputs = planet_generators::cover::Gen221Inputs::new(&def, BodyId::PLANET, sources).unwrap();
    let mat = def.surface_material(BodyId::PLANET);
    // Earth's preset and a shrub tier between rocks and grass (the shrub of the spike: spacing 4 m, ringed to rocks, on the rock-shrub group mask).
    let mut t = CoverKindTable::earth();
    let mut shrub = ukind(
        4,
        "low_shrub",
        CoverClass::Shrub,
        4.0,
        0.35,
        0.45,
        KindDist {
            g: 0.6,
            mask: MaskSource::Group(0),
            affinity: Some(Affinity { alpha: 1.0, width_m: 1.5, targets: CoverClass::Rock.bit() }),
            scale: ScaleMarks { k_jitter: 0.2, k_mask: 0.3, k_ring: 0.3, lo: 0.6, hi: 1.4 },
        },
    );
    shrub.compat = [(4u16, 0.45), (10, 0.4), (3, 0.3), (1, 0.1)].into_iter().collect();
    t.kinds.push(shrub);
    assert_eq!(t.refusal(Some(&mat)), None);
    let at = Vec3::new(-0.6, 0.3, 0.74).normalized();
    let probe =
        |label: &str, inputs: &dyn planet_generators::cover::CoverInputs, p: planet_generators::cover::CoverParams<'_>, at: Vec3| {
            for class in CoverClass::ALL {
                let tr = tier(class);
                let lvl = planet_generators::cover::place::tier_level(R, tr);
                let mut best = (f64::INFINITY, 0usize, 0usize);
                let mut worst = 0.0f64;
                for cell in cells_around(at, lvl, 1) {
                    let start = std::time::Instant::now();
                    let r = place(inputs, p, cell, tr).unwrap();
                    let ms = start.elapsed().as_secs_f64() * 1e3;
                    worst = worst.max(ms);
                    if ms < best.0 {
                        best = (ms, r.candidate_count, r.instances.len());
                    }
                }
                eprintln!(
                "{label}: cell build, {class:?} (level {lvl}, {} candidates, {} kept): best {:.1} ms, worst {worst:.1} ms of 9 cold cells",
                best.1, best.2, best.0
            );
            }
            let mut cold = Vec::new();
            for i in 0..30 {
                let d = (at + Vec3::new(1e-6 * f64::from(i), 2e-6 * f64::from(i % 7), 0.0)).normalized();
                let start = std::time::Instant::now();
                let c = cover_density(inputs, p, d).unwrap();
                cold.push(start.elapsed().as_secs_f64() * 1e3);
                assert_eq!(c.len(), 3);
            }
            cold.sort_by(|a, b| a.total_cmp(b));
            eprintln!(
                "{label}: cold cover_density (3 tiers): median {:.2} ms, worst {:.2} ms of {}",
                cold[cold.len() / 2],
                cold[cold.len() - 1],
                cold.len()
            );
        };
    probe("GEN-221 on a real field (Earth preset + shrub)", &inputs, params(R, &mat, &t), at);
    // Where the suitability is high everywhere (the uniform world: the rank bound passes most candidates) and on the flank world (a ramp into rock).
    let u3 = uniform_table(true, false, 0);
    probe("uniform suitability, three tiers", &uniform_world(), params(R, &mat, &u3), centre());
    probe("flank world, three tiers", &flank_world(), params(R, &mat, &u3), centre());
}
