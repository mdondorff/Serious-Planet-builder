//! Cycle 2 Improvement Iteration on the Cycle 1 Winner (`P2b_VORO_MFD`):
//! Diagnoses & fixes Cycle 1's remaining weaknesses:
//!   1. Relief loss (-10% R10 / -13% R2) from overly strong diffusion (0.14) & wide MLS radius (2.1)
//!   2. Residual fine-scale FFT102 anisotropy (0.303) from running K7 on a square 102m grid
//!   3. Subtle valley parallelism on smooth flanks (addressed via isotropic edge-slope perturbation & multi-scale Voronoi)
//!
//! Variants tested against B0_MAIN and Cycle-1 winner P2b_VORO_MFD:
//!   - C2a_VORO_SHARP:   Tuned 1-level Voronoi (nonlinear slope-limited FV diff, tight MLS R=1.55, isotropic meander jitter) + MFD K7
//!   - C2b_VORO_2L:      2-Level Voronoi Cascade (814m Voronoi -> 204m Voronoi) + 102m thermal/deposit (breaks 8:1 cliff & 204m grid)
//!   - C2c_VORO_2L_K7:   2-Level Voronoi (814m -> 204m) + sharp low-diff 102m receiver-free gully/thermal/deposit pass
//!   - C2d_VORO_3L_PURE: Pure 3-Level Irregular Voronoi (814m -> 204m -> 102m Voronoi!) — ZERO square-grid carve at ANY stage!

use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use planet_cache::metric_calibration::{
    lattice_excess_at, lattice_excess_concave_at, lattice_excess_convex_at,
};
use planet_cache::window_reads::{
    band_rms, lattice_share, relief_percentiles, square_cells, ReadBox,
};
use planet_generators::bake::deposit::{deposit_on_own_route, spread_pits, DepositParams, Kc};
use planet_generators::bake::flood::priority_flood_with;
use planet_generators::bake::map::catmull_rom;
use planet_generators::bake::thermal::{thermal, ThermalParams};
use planet_generators::bake::Grid;
use planet_generators::dump::Rgba;
use planet_generators::preview::put_text;

const REGIONAL: usize = 12_288;
const LOCAL_PER_REG: usize = 8;
const MARGIN: usize = 128;
const RW: usize = 192 + 2 * MARGIN; // 448
const RH: usize = 192 + 2 * MARGIN; // 448
const LW: usize = 192 * LOCAL_PER_REG; // 1536
const LH: usize = 192 * LOCAL_PER_REG; // 1536
const RADIUS_M: f64 = 6_371_000.0;
const DX_REG: f64 = RADIUS_M * std::f64::consts::FRAC_PI_2 / REGIONAL as f64; // ~814.3 m
const DX_LOC: f64 = DX_REG / LOCAL_PER_REG as f64; // ~101.8 m
const SEED: u64 = 14;
const UPLIFT_TAPER_M: f64 = 40.0;
const K_DT: f64 = 0.05;
const EPS: f64 = 1e-3;

const NB8: [(i64, i64); 8] = [
    (-1, 0),
    (1, 0),
    (0, -1),
    (0, 1),
    (-1, -1),
    (1, -1),
    (-1, 1),
    (1, 1),
];

struct CachedInputs {
    zb_reg: Vec<f64>,
    k_reg: Vec<f64>,
    uplift_reg: Vec<f32>,
    runoff_w_reg: Vec<f32>,
    b_loc: Vec<f64>,
}

fn read_f64_vec(path: &Path) -> Vec<f64> {
    let bytes = fs::read(path).expect("read f64");
    bytes
        .chunks_exact(8)
        .map(|b| f64::from_le_bytes(b.try_into().unwrap()))
        .collect()
}

fn read_f32_vec(path: &Path) -> Vec<f32> {
    let bytes = fs::read(path).expect("read f32");
    bytes
        .chunks_exact(4)
        .map(|b| f32::from_le_bytes(b.try_into().unwrap()))
        .collect()
}

fn load_inputs(cache_dir: &Path) -> CachedInputs {
    CachedInputs {
        zb_reg: read_f64_vec(&cache_dir.join("zb_reg.f64")),
        k_reg: read_f64_vec(&cache_dir.join("k_reg.f64")),
        uplift_reg: read_f32_vec(&cache_dir.join("uplift_reg.f32")),
        runoff_w_reg: read_f32_vec(&cache_dir.join("runoff_w_reg.f32")),
        b_loc: read_f64_vec(&cache_dir.join("b_loc.f64")),
    }
}

fn smoothstep(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

#[inline]
fn hash_unit(seed: u64, a: u64, b: u64) -> f64 {
    let h = splitmix64(seed ^ a.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ b.wrapping_mul(0xc2b2_ae3d_27d4_eb4f));
    (h >> 11) as f64 / (1u64 << 53) as f64
}

fn sample_catmull_clamped(field: &[f64], w: usize, h: usize, x: f64, y: f64) -> f64 {
    let xc = x.clamp(0.0, (w - 1) as f64);
    let yc = y.clamp(0.0, (h - 1) as f64);
    let i = (xc.floor() as usize).min(w - 2);
    let j = (yc.floor() as usize).min(h - 2);
    let fx = xc - i as f64;
    let fy = yc - j as f64;
    let at = |a: i64, b: i64| field[b.clamp(0, h as i64 - 1) as usize * w + a.clamp(0, w as i64 - 1) as usize];
    let (ii, jj) = (i as i64, j as i64);
    let row = |dj: i64| catmull_rom([at(ii - 1, jj + dj), at(ii, jj + dj), at(ii + 1, jj + dj), at(ii + 2, jj + dj)], fx);
    let v = catmull_rom([row(-1), row(0), row(1), row(2)], fy);
    let lo = at(ii, jj).min(at(ii + 1, jj)).min(at(ii, jj + 1)).min(at(ii + 1, jj + 1));
    let hi = at(ii, jj).max(at(ii + 1, jj)).max(at(ii, jj + 1)).max(at(ii + 1, jj + 1));
    v.clamp(lo, hi)
}

fn sample_bilinear_f64(field: &[f64], w: usize, h: usize, x: f64, y: f64) -> f64 {
    let xc = x.clamp(0.0, (w - 1) as f64);
    let yc = y.clamp(0.0, (h - 1) as f64);
    let i = (xc.floor() as usize).min(w - 2);
    let j = (yc.floor() as usize).min(h - 2);
    let fx = xc - i as f64;
    let fy = yc - j as f64;
    let a = field[j * w + i] * (1.0 - fx) + field[j * w + i + 1] * fx;
    let b = field[(j + 1) * w + i] * (1.0 - fx) + field[(j + 1) * w + i + 1] * fx;
    a * (1.0 - fy) + b * fy
}

fn sample_bilinear_f32(field: &[f32], w: usize, h: usize, x: f64, y: f64) -> f64 {
    let xc = x.clamp(0.0, (w - 1) as f64);
    let yc = y.clamp(0.0, (h - 1) as f64);
    let i = (xc.floor() as usize).min(w - 2);
    let j = (yc.floor() as usize).min(h - 2);
    let fx = xc - i as f64;
    let fy = yc - j as f64;
    let a = f64::from(field[j * w + i]) * (1.0 - fx) + f64::from(field[j * w + i + 1]) * fx;
    let b = f64::from(field[(j + 1) * w + i]) * (1.0 - fx) + f64::from(field[(j + 1) * w + i + 1]) * fx;
    a * (1.0 - fy) + b * fy
}

fn downsample_box(src: &[f64], sw: usize, sh: usize, factor: usize) -> Vec<f64> {
    let dw = sw / factor;
    let dh = sh / factor;
    let mut out = vec![0.0; dw * dh];
    let inv = 1.0 / (factor * factor) as f64;
    for y in 0..dh {
        for x in 0..dw {
            let mut s = 0.0;
            for fy in 0..factor {
                for fx in 0..factor {
                    s += src[(y * factor + fy) * sw + (x * factor + fx)];
                }
            }
            out[y * dw + x] = s * inv;
        }
    }
    out
}

// =========================================================================
// PARALLEL DETERMINISTIC BLUE-NOISE VORONOI-DELAUNAY GRAPH
// =========================================================================

#[derive(Clone, Copy)]
struct PolyVert {
    x: f64,
    y: f64,
    owner: i32,
}

struct VoronoiGraph {
    w: usize,
    h: usize,
    px: Vec<f64>,
    py: Vec<f64>,
    area_m2: Vec<f64>,
    head: Vec<usize>,
    nbr: Vec<u32>,
    dist_m: Vec<f32>,
    edge_len_m: Vec<f32>,
}

fn clip_half_plane(poly: &[PolyVert], mx: f64, my: f64, nx: f64, ny: f64, q_id: i32) -> Vec<PolyVert> {
    let m = poly.len();
    if m < 3 {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(m + 1);
    for i in 0..m {
        let a = poly[i];
        let b = poly[(i + 1) % m];
        let da = (a.x - mx) * nx + (a.y - my) * ny;
        let db = (b.x - mx) * nx + (b.y - my) * ny;
        let ina = da <= 1e-12;
        let inb = db <= 1e-12;
        if ina {
            out.push(a);
            if !inb {
                let t = da / (da - db);
                out.push(PolyVert {
                    x: a.x + t * (b.x - a.x),
                    y: a.y + t * (b.y - a.y),
                    owner: q_id,
                });
            }
        } else if inb {
            let t = da / (da - db);
            out.push(PolyVert {
                x: a.x + t * (b.x - a.x),
                y: a.y + t * (b.y - a.y),
                owner: a.owner,
            });
        }
    }
    out
}

fn voronoi_cell_poly(px: &[f64], py: &[f64], w: usize, h: usize, i: usize, j: usize) -> Vec<PolyVert> {
    let p = j * w + i;
    let (x0, y0) = (px[p], py[p]);
    let r = 2.5;
    let mut poly = vec![
        PolyVert { x: x0 - r, y: y0 - r, owner: -1 },
        PolyVert { x: x0 + r, y: y0 - r, owner: -1 },
        PolyVert { x: x0 + r, y: y0 + r, owner: -1 },
        PolyVert { x: x0 - r, y: y0 + r, owner: -1 },
    ];
    let (ii, jj) = (i as i64, j as i64);
    for dj in -2..=2 {
        let nj = jj + dj;
        if nj < 0 || nj >= h as i64 {
            continue;
        }
        for di in -2..=2 {
            if di == 0 && dj == 0 {
                continue;
            }
            let ni = ii + di;
            if ni < 0 || ni >= w as i64 {
                continue;
            }
            let q = nj as usize * w + ni as usize;
            let (xq, yq) = (px[q], py[q]);
            let mx = 0.5 * (x0 + xq);
            let my = 0.5 * (y0 + yq);
            poly = clip_half_plane(&poly, mx, my, xq - x0, yq - y0, q as i32);
            if poly.len() < 3 {
                return poly;
            }
        }
    }
    poly
}

fn build_voronoi_parallel(w: usize, h: usize, dx: f64, seed: u64, lloyd_passes: usize, threads: usize) -> VoronoiGraph {
    let n = w * h;
    let mut px = vec![0.0; n];
    let mut py = vec![0.0; n];
    for j in 0..h {
        for i in 0..w {
            let p = j * w + i;
            let jx = (hash_unit(seed, i as u64, j as u64) - 0.5) * 0.82;
            let jy = (hash_unit(seed ^ 0x517c_c1b7_2722_0a95, i as u64, j as u64) - 0.5) * 0.82;
            px[p] = i as f64 + 0.5 + jx;
            py[p] = j as f64 + 0.5 + jy;
        }
    }
    for _ in 0..lloyd_passes {
        let px_ref = &px;
        let py_ref = &py;
        let rows = h.div_ceil(threads.max(1));
        let chunks: Vec<(Vec<f64>, Vec<f64>)> = std::thread::scope(|s| {
            let mut hs = Vec::new();
            for t in 0..threads.max(1) {
                let y0 = (t * rows).min(h);
                let y1 = ((t + 1) * rows).min(h);
                hs.push(s.spawn(move || {
                    let mut nx = Vec::with_capacity((y1 - y0) * w);
                    let mut ny = Vec::with_capacity((y1 - y0) * w);
                    for j in y0..y1 {
                        for i in 0..w {
                            let p = j * w + i;
                            if i < 2 || j < 2 || i + 2 >= w || j + 2 >= h {
                                nx.push(px_ref[p]);
                                ny.push(py_ref[p]);
                                continue;
                            }
                            let poly = voronoi_cell_poly(px_ref, py_ref, w, h, i, j);
                            if poly.len() >= 3 {
                                let (mut a2, mut cx, mut cy) = (0.0, 0.0, 0.0);
                                for k in 0..poly.len() {
                                    let a = poly[k];
                                    let b = poly[(k + 1) % poly.len()];
                                    let cr = a.x * b.y - b.x * a.y;
                                    a2 += cr;
                                    cx += (a.x + b.x) * cr;
                                    cy += (a.y + b.y) * cr;
                                }
                                if a2.abs() > 1e-9 {
                                    let c_x = cx / (3.0 * a2);
                                    let c_y = cy / (3.0 * a2);
                                    nx.push((px_ref[p] + 0.45 * (c_x - px_ref[p])).clamp(i as f64 + 0.06, i as f64 + 0.94));
                                    ny.push((py_ref[p] + 0.45 * (c_y - py_ref[p])).clamp(j as f64 + 0.06, j as f64 + 0.94));
                                    continue;
                                }
                            }
                            nx.push(px_ref[p]);
                            ny.push(py_ref[p]);
                        }
                    }
                    (nx, ny)
                }));
            }
            hs.into_iter().map(|h| h.join().unwrap()).collect()
        });
        px.clear();
        py.clear();
        for (cx, cy) in chunks {
            px.extend(cx);
            py.extend(cy);
        }
    }

    // Parallel exact Voronoi polygon extraction per row chunk (100% deterministic!)
    let rows = h.div_ceil(threads.max(1));
    let px_ref = &px;
    let py_ref = &py;
    let parts: Vec<(Vec<f64>, Vec<u8>, Vec<u32>, Vec<f32>, Vec<f32>)> = std::thread::scope(|s| {
        let mut hs = Vec::new();
        for t in 0..threads.max(1) {
            let y0 = (t * rows).min(h);
            let y1 = ((t + 1) * rows).min(h);
            hs.push(s.spawn(move || {
                let cnt = (y1 - y0) * w;
                let mut areas = Vec::with_capacity(cnt);
                let mut degs = Vec::with_capacity(cnt);
                let mut nbrs = Vec::with_capacity(cnt * 6);
                let mut dists = Vec::with_capacity(cnt * 6);
                let mut elens = Vec::with_capacity(cnt * 6);
                for j in y0..y1 {
                    for i in 0..w {
                        let p = j * w + i;
                        let poly = voronoi_cell_poly(px_ref, py_ref, w, h, i, j);
                        let m = poly.len();
                        let mut a2 = 0.0;
                        let mut deg = 0u8;
                        for k in 0..m {
                            let a = poly[k];
                            let b = poly[(k + 1) % m];
                            a2 += a.x * b.y - b.x * a.y;
                            if a.owner >= 0 {
                                let elen = (b.x - a.x).hypot(b.y - a.y) * dx;
                                if elen > 1e-4 * dx {
                                    let q = a.owner as usize;
                                    let dm = (px_ref[q] - px_ref[p]).hypot(py_ref[q] - py_ref[p]) * dx;
                                    nbrs.push(q as u32);
                                    dists.push(dm as f32);
                                    elens.push(elen as f32);
                                    deg += 1;
                                }
                            }
                        }
                        areas.push((0.5 * a2.abs()).clamp(0.15, 3.0) * dx * dx);
                        degs.push(deg);
                    }
                }
                (areas, degs, nbrs, dists, elens)
            }));
        }
        hs.into_iter().map(|h| h.join().unwrap()).collect()
    });

    let mut area_m2 = Vec::with_capacity(n);
    let mut head = Vec::with_capacity(n + 1);
    let mut nbr = Vec::with_capacity(n * 6);
    let mut dist_m = Vec::with_capacity(n * 6);
    let mut edge_len_m = Vec::with_capacity(n * 6);
    head.push(0);
    for (a, degs, nb, dm, el) in parts {
        area_m2.extend(a);
        for d in degs {
            let prev = *head.last().unwrap();
            head.push(prev + d as usize);
        }
        nbr.extend(nb);
        dist_m.extend(dm);
        edge_len_m.extend(el);
    }

    VoronoiGraph {
        w,
        h,
        px,
        py,
        area_m2,
        head,
        nbr,
        dist_m,
        edge_len_m,
    }
}

fn voronoi_priority_flood(vg: &VoronoiGraph, z: &[f64], outlet: &[bool], eps: f64) -> Vec<f64> {
    let n = z.len();
    let mut filled = vec![0.0; n];
    let mut seen = vec![false; n];
    let key = |v: f64| {
        let b = v.to_bits();
        if b & (1 << 63) != 0 { !b } else { b | (1 << 63) }
    };
    let mut heap: BinaryHeap<Reverse<(u64, u32)>> = BinaryHeap::new();
    for p in 0..n {
        if outlet[p] {
            filled[p] = z[p];
            seen[p] = true;
            heap.push(Reverse((key(z[p]), p as u32)));
        }
    }
    while let Some(Reverse((_, p_u32))) = heap.pop() {
        let p = p_u32 as usize;
        for ei in vg.head[p]..vg.head[p + 1] {
            let q = vg.nbr[ei] as usize;
            if seen[q] {
                continue;
            }
            seen[q] = true;
            let lowest = filled[p] + eps;
            filled[q] = z[q].max(lowest);
            heap.push(Reverse((key(filled[q]), q as u32)));
        }
    }
    filled
}

/// Nonlinear Slope-Preserving Finite-Volume Voronoi Hillslope Diffusion (Cycle 2 improvement):
/// Preserves sharp alpine ridge crests (suppressing diffusion where curvature is high convex crest
/// or where local relief is steep) while keeping gentle/mid slopes smooth and isotropic!
fn voronoi_nonlinear_fv_diffusion(
    vg: &VoronoiGraph,
    z: &mut [f64],
    area: &[f64],
    outlet: &[bool],
    kappa: f64,
    a_hill: f64,
    ridge_preserve: bool,
    passes: usize,
) {
    let n = z.len();
    let mut next = z.to_vec();
    for _ in 0..passes {
        for p in 0..n {
            if outlet[p] || z[p] <= 0.0 {
                next[p] = z[p];
                continue;
            }
            let mut flux = 0.0;
            let mut w_tot = 0.0;
            let mut max_slope = 0.0f64;
            for ei in vg.head[p]..vg.head[p + 1] {
                let q = vg.nbr[ei] as usize;
                let d = f64::from(vg.dist_m[ei]);
                let g = f64::from(vg.edge_len_m[ei]) / d;
                let dz = z[q] - z[p];
                flux += g * dz;
                w_tot += g;
                max_slope = max_slope.max(dz.abs() / d);
            }
            let lap = if w_tot > 0.0 { flux / w_tot } else { 0.0 };
            let damp_a = 1.0 / (1.0 + area[p] / a_hill);
            // Ridge-preserving weight: gently damp diffusion on sharp convex mountain crests (lap < 0 and steep)
            // so 10km/2km relief is NOT flattened!
            let damp_r = if ridge_preserve && lap < 0.0 {
                1.0 / (1.0 + (max_slope / 0.14).powi(2))
            } else {
                1.0
            };
            next[p] = (z[p] + kappa * damp_a * damp_r * lap).max(EPS);
        }
        z.copy_from_slice(&next);
    }
}

struct VoroSolveCfg {
    rounds: usize,
    steps_per_round: usize,
    k_dt: f64,
    mfd_p: f64,
    max_area: f64,
    incise_only: bool,
    diff_kappa: f64,
    a_hill_cells: f64,
    ridge_preserve: bool,
    breach_max_m: f64,
    edge_jitter: f64, // isotropic edge-slope micro-perturbation (encourages natural meander/capture on smooth flanks)
    seed: u64,
}

fn solve_voronoi_generic(
    vg: &VoronoiGraph,
    z: &mut [f64],
    outlet: &[bool],
    k_site: Option<&[f64]>,
    u_site: Option<&[f64]>,
    rw_site: Option<&[f64]>,
    inflow_area: Option<&[f64]>, // optional inherited upstream drainage area from coarser level!
    dx: f64,
    cfg: &VoroSolveCfg,
) -> Vec<f64> {
    let n = vg.w * vg.h;
    let taper: Vec<f64> = z.iter().map(|&zv| smoothstep(0.0, UPLIFT_TAPER_M, zv)).collect();
    let mut area = vec![0.0; n];
    let a_hill = cfg.a_hill_cells * dx * dx;

    for _round in 0..cfg.rounds {
        let filled = voronoi_priority_flood(vg, z, outlet, EPS);
        let mut asc: Vec<u32> = (0..n as u32).collect();
        asc.sort_unstable_by(|&a, &b| {
            filled[a as usize]
                .total_cmp(&filled[b as usize])
                .then(a.cmp(&b))
        });

        let mut edge_w = vec![0.0f32; vg.nbr.len()];
        let mut steepest = vec![u32::MAX; n];
        let mut steepest_d = vec![dx; n];

        for p in 0..n {
            if outlet[p] {
                continue;
            }
            let fp = filled[p];
            let mut sum_w = 0.0;
            let mut best_s = 0.0;
            let mut best_q = u32::MAX;
            let mut best_d = dx;
            for ei in vg.head[p]..vg.head[p + 1] {
                let q = vg.nbr[ei] as usize;
                let drop = fp - filled[q];
                if drop > 0.0 {
                    let dm = f64::from(vg.dist_m[ei]);
                    let mut s = drop / dm;
                    if cfg.edge_jitter > 0.0 {
                        let (lo, hi) = if p < q { (p as u64, q as u64) } else { (q as u64, p as u64) };
                        let j = (hash_unit(cfg.seed, lo, hi) - 0.5) * 2.0;
                        s *= 1.0 + cfg.edge_jitter * j;
                    }
                    let wq = f64::from(vg.edge_len_m[ei]) * s.powf(cfg.mfd_p);
                    edge_w[ei] = wq as f32;
                    sum_w += wq;
                    if s > best_s {
                        best_s = s;
                        best_q = q as u32;
                        best_d = dm;
                    }
                }
            }
            steepest[p] = best_q;
            steepest_d[p] = best_d;
            if sum_w > 0.0 {
                let inv = (1.0 / sum_w) as f32;
                for ei in vg.head[p]..vg.head[p + 1] {
                    edge_w[ei] *= inv;
                }
            }
        }

        // Accumulate MFD discharge over Voronoi graph
        for p in 0..n {
            let rw = rw_site.map_or(1.0, |r| r[p]);
            let base_a = vg.area_m2[p] * rw;
            // Inherit coarse-level area on border/inflow ring if provided
            area[p] = match inflow_area {
                Some(inf) => base_a.max(inf[p]),
                None => base_a,
            };
        }
        for &p_u32 in asc.iter().rev() {
            let p = p_u32 as usize;
            if outlet[p] {
                continue;
            }
            let ap = area[p];
            for ei in vg.head[p]..vg.head[p + 1] {
                let wq = f64::from(edge_w[ei]);
                if wq > 0.0 {
                    area[vg.nbr[ei] as usize] += ap * wq;
                }
            }
        }
        if cfg.max_area > 0.0 {
            for a in &mut area {
                *a = a.min(cfg.max_area);
            }
        }

        // Soft depression breach along steepest Voronoi chain
        if cfg.breach_max_m > 0.0 {
            let z_start = z.to_vec();
            for &p_u32 in asc.iter().rev() {
                let p = p_u32 as usize;
                let rec = steepest[p];
                if rec == u32::MAX || outlet[rec as usize] {
                    continue;
                }
                let r = rec as usize;
                let want = (z[p] - 1e-3 * steepest_d[p]).max(EPS);
                if z[r] > want {
                    let new_r = want.max(z[r] - cfg.breach_max_m).max(z_start[r] - cfg.breach_max_m);
                    let cut = z[r] - new_r;
                    z[r] = new_r;
                    if cut > 2.0 {
                        for ei in vg.head[r]..vg.head[r + 1] {
                            let nb = vg.nbr[ei] as usize;
                            if !outlet[nb] && z[nb] > new_r + 1.0 {
                                z[nb] = (z[nb] - 0.10 * cut)
                                    .max(new_r + EPS)
                                    .max(z_start[nb] - cfg.breach_max_m);
                            }
                        }
                    }
                }
            }
        }

        // Implicit MFD-DAG Stream Power + Nonlinear FV Voronoi Diffusion
        for _step in 0..cfg.steps_per_round {
            for &p_u32 in &asc {
                let p = p_u32 as usize;
                if outlet[p] {
                    continue;
                }
                let mut zd = 0.0;
                let mut de = 0.0;
                let mut ws = 0.0;
                for ei in vg.head[p]..vg.head[p + 1] {
                    let wq = f64::from(edge_w[ei]);
                    if wq > 0.0 {
                        zd += wq * z[vg.nbr[ei] as usize];
                        de += wq * f64::from(vg.dist_m[ei]);
                        ws += wq;
                    }
                }
                if ws <= 0.0 {
                    continue;
                }
                let ks = k_site.map_or(1.0, |k| k[p]);
                let up = u_site.map_or(0.0, |u| cfg.k_dt * u[p] * taper[p]);
                let f = cfg.k_dt * ks * area[p].sqrt() / de;
                let hn = (z[p] + up + f * zd) / (1.0 + f);
                let nz = if !cfg.incise_only && z[p] < zd {
                    (z[p] + up).max(EPS)
                } else {
                    hn.max(zd + EPS).max(EPS)
                };
                z[p] = if cfg.incise_only { nz.min(z[p]) } else { nz };
            }
            if cfg.diff_kappa > 0.0 {
                voronoi_nonlinear_fv_diffusion(
                    vg,
                    z,
                    &area,
                    outlet,
                    cfg.diff_kappa,
                    a_hill,
                    cfg.ridge_preserve,
                    1,
                );
            }
        }
    }
    area
}

/// Tight Wendland C2 Linear MLS scattered-data evaluation from a Voronoi graph at (x, y) in its cell coords.
fn eval_voro_mls(vg: &VoronoiGraph, val: &[f64], x: f64, y: f64, radius: f64) -> f64 {
    let ci = x.floor() as i64;
    let cj = y.floor() as i64;
    let rc = radius.ceil() as i64 + 1;
    let (mut s00, mut s01, mut s02, mut s11, mut s12, mut s22) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    let (mut b0, mut b1, mut b2) = (0.0, 0.0, 0.0);
    let (mut v_lo, mut v_hi) = (f64::INFINITY, f64::NEG_INFINITY);
    let (mut w_s, mut v_s) = (0.0, 0.0);

    for dj in -rc..=rc {
        let j = cj + dj;
        if j < 0 || j >= vg.h as i64 {
            continue;
        }
        for di in -rc..=rc {
            let i = ci + di;
            if i < 0 || i >= vg.w as i64 {
                continue;
            }
            let p = j as usize * vg.w + i as usize;
            let dx = vg.px[p] - x;
            let dy = vg.py[p] - y;
            let dist = dx.hypot(dy);
            if dist >= radius {
                continue;
            }
            let q = dist / radius;
            let t = 1.0 - q;
            let w = (t * t) * (t * t) * (4.0 * q + 1.0);
            let v = val[p];
            if dist < 1.35 {
                v_lo = v_lo.min(v);
                v_hi = v_hi.max(v);
            }
            w_s += w;
            v_s += w * v;
            s00 += w;
            s01 += w * dx;
            s02 += w * dy;
            s11 += w * dx * dx;
            s12 += w * dx * dy;
            s22 += w * dy * dy;
            b0 += w * v;
            b1 += w * dx * v;
            b2 += w * dy * v;
        }
    }
    if w_s <= 0.0 {
        return 0.0;
    }
    let det = s00 * (s11 * s22 - s12 * s12) - s01 * (s01 * s22 - s12 * s02) + s02 * (s01 * s12 - s11 * s02);
    let est = if det.abs() > 1e-10 {
        (b0 * (s11 * s22 - s12 * s12) - s01 * (b1 * s22 - s12 * b2) + s02 * (b1 * s12 - s11 * b2)) / det
    } else {
        v_s / w_s
    };
    if v_lo <= v_hi {
        est.clamp(v_lo, v_hi)
    } else {
        est
    }
}

fn eval_voro_to_grid_parallel(
    vg: &VoronoiGraph,
    val: &[f64],
    dw: usize,
    dh: usize,
    off_x: f64,
    off_y: f64,
    scale: f64,
    radius: f64,
    threads: usize,
) -> Vec<f64> {
    let mut out = vec![0.0; dw * dh];
    let rows = dh.div_ceil(threads.max(1));
    std::thread::scope(|s| {
        for (ti, chunk) in out.chunks_mut(rows * dw).enumerate() {
            s.spawn(move || {
                let y0 = ti * rows;
                for (k, slot) in chunk.iter_mut().enumerate() {
                    let y = y0 + k / dw;
                    let x = k % dw;
                    let vx = off_x + (x as f64 + 0.5) * scale;
                    let vy = off_y + (y as f64 + 0.5) * scale;
                    *slot = eval_voro_mls(vg, val, vx, vy, radius);
                }
            });
        }
    });
    out
}

/// Evaluate coarse Voronoi delta directly onto fine Voronoi sites!
fn eval_voro_to_voro_parallel(
    vg_coarse: &VoronoiGraph,
    val_coarse: &[f64],
    vg_fine: &VoronoiGraph,
    off_x: f64,
    off_y: f64,
    scale: f64, // fine_cell_size / coarse_cell_size (e.g. 0.25 for 204m -> 814m)
    radius: f64,
    threads: usize,
) -> Vec<f64> {
    let n = vg_fine.w * vg_fine.h;
    let mut out = vec![0.0; n];
    let chunk_sz = n.div_ceil(threads.max(1));
    std::thread::scope(|s| {
        for (ti, chunk) in out.chunks_mut(chunk_sz).enumerate() {
            s.spawn(move || {
                let p0 = ti * chunk_sz;
                for (k, slot) in chunk.iter_mut().enumerate() {
                    let p = p0 + k;
                    let vx = off_x + vg_fine.px[p] * scale;
                    let vy = off_y + vg_fine.py[p] * scale;
                    *slot = eval_voro_mls(vg_coarse, val_coarse, vx, vy, radius);
                }
            });
        }
    });
    out
}

// =========================================================================
// RECEIVER-FREE SQUARE K7 (for C2a & C2c comparison)
// =========================================================================

fn run_k7_mfd_sharp(s0_loc: &[f64], kappa: f64, steps: usize, max_a_cells: f64, threads: usize) -> Vec<f64> {
    let n = LW * LH;
    let g = Grid::new(LW, LH, DX_LOC);
    let mut z = s0_loc.to_vec();
    let z_orig = z.clone();
    let outlet = g.outlets(&z, 0.0);
    let cell_a = DX_LOC * DX_LOC;
    let d_nb: [f64; 8] = [
        DX_LOC, DX_LOC, DX_LOC, DX_LOC,
        DX_LOC * std::f64::consts::SQRT_2, DX_LOC * std::f64::consts::SQRT_2,
        DX_LOC * std::f64::consts::SQRT_2, DX_LOC * std::f64::consts::SQRT_2,
    ];
    let max_area = max_a_cells * cell_a;
    let a_hill = 25.0 * cell_a;
    let mut area = vec![cell_a; n];

    for _round in 0..2 {
        let filled = priority_flood_with(&g, &z, &outlet, EPS, true);
        let mut asc: Vec<u32> = (0..n as u32).collect();
        asc.sort_unstable_by(|&a, &b| filled[a as usize].total_cmp(&filled[b as usize]).then(a.cmp(&b)));

        let mut mfd_w = vec![[0.0f32; 8]; n];
        for p in 0..n {
            if outlet[p] { continue; }
            let (px, py) = ((p % LW) as i64, (p / LW) as i64);
            let fp = filled[p];
            let mut sum_w = 0.0;
            let mut tmp = [0.0f64; 8];
            for d in 0..8 {
                let (qx, qy) = (px + NB8[d].0, py + NB8[d].1);
                if qx < 0 || qy < 0 || qx >= LW as i64 || qy >= LH as i64 { continue; }
                let q = qy as usize * LW + qx as usize;
                let drop = fp - filled[q];
                if drop > 0.0 {
                    let s = drop / d_nb[d];
                    let face_w = if d < 4 { 1.0 } else { 0.70710678 };
                    let wq = face_w * s.powf(1.35);
                    tmp[d] = wq;
                    sum_w += wq;
                }
            }
            if sum_w > 0.0 {
                let inv = 1.0 / sum_w;
                for d in 0..8 { mfd_w[p][d] = (tmp[d] * inv) as f32; }
            }
        }
        area.fill(cell_a);
        for &p_u32 in asc.iter().rev() {
            let p = p_u32 as usize;
            if outlet[p] { continue; }
            let (px, py) = ((p % LW) as i64, (p / LW) as i64);
            let ap = area[p];
            for d in 0..8 {
                let wq = f64::from(mfd_w[p][d]);
                if wq > 0.0 {
                    area[(py + NB8[d].1) as usize * LW + (px + NB8[d].0) as usize] += ap * wq;
                }
            }
        }
        for a in &mut area { *a = a.min(max_area); }

        for _step in 0..steps {
            for &p_u32 in &asc {
                let p = p_u32 as usize;
                if outlet[p] { continue; }
                let (px, py) = ((p % LW) as i64, (p / LW) as i64);
                let (mut zd, mut de, mut ws) = (0.0, 0.0, 0.0);
                for d in 0..8 {
                    let wq = f64::from(mfd_w[p][d]);
                    if wq > 0.0 {
                        let q = (py + NB8[d].1) as usize * LW + (px + NB8[d].0) as usize;
                        zd += wq * z[q];
                        de += wq * d_nb[d];
                        ws += wq;
                    }
                }
                if ws <= 0.0 { continue; }
                let f = K_DT * area[p].sqrt() / de;
                let hn = (z[p] + f * zd) / (1.0 + f);
                z[p] = hn.max(zd + EPS).max(EPS).min(z[p]);
            }
            if kappa > 0.0 {
                let mut next = z.clone();
                for y in 1..LH - 1 {
                    for x in 1..LW - 1 {
                        let c = y * LW + x;
                        if outlet[c] || z[c] <= 0.0 { continue; }
                        let card = z[c - 1] + z[c + 1] + z[c - LW] + z[c + LW];
                        let diag = z[c - LW - 1] + z[c - LW + 1] + z[c + LW - 1] + z[c + LW + 1];
                        let lap = (4.0 * card + diag - 20.0 * z[c]) / 6.0;
                        let damp = 1.0 / (1.0 + area[c] / a_hill);
                        next[c] = (z[c] + kappa * damp * lap).max(EPS);
                    }
                }
                z.copy_from_slice(&next);
            }
        }
    }
    let th = ThermalParams { sea_level: 0.0, passes: 160, k: 1.0 / 8.0, ..ThermalParams::default() };
    let _ = thermal(&g, &mut z, &th, threads);
    let _ = deposit_on_own_route(
        &g, &mut z, &z_orig, EPS, SEED,
        &DepositParams { kc: Kc::Uniform(1.0e5), zeta: 0.5, sea_level: 0.0 },
    );
    spread_pits(&g, &mut z, 0.0, 0.5, 16);
    z
}

fn post_thermal_deposit(z: &mut [f64], z_orig: &[f64], threads: usize) {
    let g = Grid::new(LW, LH, DX_LOC);
    let th = ThermalParams { sea_level: 0.0, passes: 160, k: 1.0 / 8.0, ..ThermalParams::default() };
    let _ = thermal(&g, z, &th, threads);
    let _ = deposit_on_own_route(
        &g, z, z_orig, EPS, SEED,
        &DepositParams { kc: Kc::Uniform(1.0e5), zeta: 0.5, sea_level: 0.0 },
    );
    spread_pits(&g, z, 0.0, 0.5, 16);
}

// =========================================================================
// METRICS & RENDERING
// =========================================================================

fn gradient_grid_excess(z: &[f64], w: usize, h: usize, dx: f64, min_slope: f64) -> f64 {
    let (mut aligned, mut total) = (0usize, 0usize);
    let tol_deg = 7.5;
    for y in 4..h - 4 {
        for x in 4..w - 4 {
            let c = y * w + x;
            let gx = (z[c + 1] - z[c - 1]) / (2.0 * dx);
            let gy = (z[c + w] - z[c - w]) / (2.0 * dx);
            if gx.hypot(gy) < min_slope { continue; }
            total += 1;
            let ang = gy.atan2(gx).to_degrees().rem_euclid(45.0);
            if ang <= tol_deg || ang >= (45.0 - tol_deg) { aligned += 1; }
        }
    }
    if total == 0 { return 0.0; }
    (aligned as f64 / total as f64) / (2.0 * tol_deg / 45.0) - 1.0
}

fn basin_share_loc(z_loc: &[f64]) -> (f64, f64) {
    let z4 = downsample_box(z_loc, LW, LH, 4);
    let (w, h) = (LW / 4, LH / 4);
    let g = Grid::new(w, h, DX_LOC * 4.0);
    let outlet = g.outlets(&z4, 0.0);
    let filled = priority_flood_with(&g, &z4, &outlet, EPS, true);
    let (mut land, mut pits, mut sum_d) = (0usize, 0usize, 0.0);
    for y in 16..h - 16 {
        for x in 16..w - 16 {
            let c = y * w + x;
            if z4[c] > 0.0 {
                land += 1;
                let d = (filled[c] - z4[c]).max(0.0);
                sum_d += d;
                if d > 1.0 { pits += 1; }
            }
        }
    }
    (100.0 * pits as f64 / land.max(1) as f64, sum_d / land.max(1) as f64)
}

fn eval_and_print(name: &str, time_s: f64, b_loc: &[f64], s0_loc: &[f64], fin_loc: &[f64]) {
    let pad = 32usize;
    let mask_s0: Vec<bool> = (0..LW * LH).map(|k| {
        let (x, y) = (k % LW, k / LW);
        x >= pad && y >= pad && x < LW - pad && y < LH - pad && s0_loc[k] > 0.0
    }).collect();
    let mask_fin: Vec<bool> = (0..LW * LH).map(|k| {
        let (x, y) = (k % LW, k / LW);
        x >= pad && y >= pad && x < LW - pad && y < LH - pad && fin_loc[k] > 0.0
    }).collect();
    let x8_s0 = lattice_excess_at(s0_loc, LW, LH, &mask_s0, 8);
    let x8_s0_cx = lattice_excess_convex_at(s0_loc, LW, LH, &mask_s0, 8);
    let x8_s0_cv = lattice_excess_concave_at(s0_loc, LW, LH, &mask_s0, 8);
    let x8_fin = lattice_excess_at(fin_loc, LW, LH, &mask_fin, 8);
    let x8_fin_cx = lattice_excess_convex_at(fin_loc, LW, LH, &mask_fin, 8);
    let x8_fin_cv = lattice_excess_concave_at(fin_loc, LW, LH, &mask_fin, 8);

    let crop_n = 1024usize;
    let (cx0, cy0) = ((LW - crop_n) / 2, (LH - crop_n) / 2);
    let mut crop = Vec::with_capacity(crop_n * crop_n);
    for y in 0..crop_n {
        for x in 0..crop_n {
            crop.push(fin_loc[(cy0 + y) * LW + (cx0 + x)]);
        }
    }
    let fft_814 = lattice_share(&crop, crop_n, 6.0, 12.0);
    let fft_102 = lattice_share(&crop, crop_n, 2.5, 6.5);
    let rms_814 = band_rms(&crop, crop_n, 6.0, 12.0);
    let rms_102 = band_rms(&crop, crop_n, 2.5, 6.5);

    let dr_fin: Vec<f64> = fin_loc.iter().zip(b_loc).map(|(a, b)| a - b).collect();
    let grad_ex_z = gradient_grid_excess(fin_loc, LW, LH, DX_LOC, 0.02);
    let grad_ex_dr = gradient_grid_excess(&dr_fin, LW, LH, DX_LOC, 0.008);

    let rbox = ReadBox { x0: pad, x1: LW - pad, y0: pad, y1: LH - pad };
    let r10 = relief_percentiles(fin_loc, LW, LH, rbox, square_cells(10.0), 7);
    let r2 = relief_percentiles(fin_loc, LW, LH, rbox, square_cells(2.0), 7);
    let (basin_pct, mean_fill_m) = basin_share_loc(fin_loc);

    println!(
        "{:<17} | {:4.1}s | {:+.2} ({:+.2} / {:+.2}) | {:+.2} ({:+.2} / {:+.2}) | {:.3} / {:.3} | {:4.2} / {:4.2} | {:+.3} / {:+.3} | {:4.0}/{:4.0}m ({:3.0}/{:3.0}m) | {:4.1}% / {:4.1}m",
        name, time_s,
        x8_s0, x8_s0_cx, x8_s0_cv,
        x8_fin, x8_fin_cx, x8_fin_cv,
        fft_814, fft_102,
        rms_814, rms_102,
        grad_ex_z, grad_ex_dr,
        r10.p50, r10.p95, r2.p50, r2.p95,
        basin_pct, mean_fill_m,
    );
}

fn hypso_color(h: f64, lo: f64, hi: f64) -> [f64; 3] {
    if h <= 0.0 { return [30.0, 65.0, 120.0]; }
    let t = ((h - lo) / (hi - lo).max(1.0)).clamp(0.0, 1.0);
    let stops: [(f64, [f64; 3]); 6] = [
        (0.00, [48.0, 96.0, 56.0]),
        (0.20, [118.0, 148.0, 78.0]),
        (0.45, [186.0, 168.0, 118.0]),
        (0.68, [145.0, 114.0, 88.0]),
        (0.85, [156.0, 152.0, 150.0]),
        (1.00, [242.0, 245.0, 248.0]),
    ];
    for w in stops.windows(2) {
        if t <= w[1].0 {
            let f = (t - w[0].0) / (w[1].0 - w[0].0);
            return [
                w[0].1[0] + (w[1].1[0] - w[0].1[0]) * f,
                w[0].1[1] + (w[1].1[1] - w[0].1[1]) * f,
                w[0].1[2] + (w[1].1[2] - w[0].1[2]) * f,
            ];
        }
    }
    stops[5].1
}

fn hillshade_at(z: &[f64], w: usize, h: usize, x: usize, y: usize, dx: f64, az_deg: f64, alt_deg: f64, gain: f64) -> f64 {
    let xm = x.saturating_sub(1);
    let xp = (x + 1).min(w - 1);
    let ym = y.saturating_sub(1);
    let yp = (y + 1).min(h - 1);
    let dzdx = (z[y * w + xp] - z[y * w + xm]) / ((xp - xm) as f64 * dx);
    let dzdy = (z[yp * w + x] - z[ym * w + x]) / ((yp - ym) as f64 * dx);
    let (nx, ny, nz) = (-dzdx, -dzdy, 1.0);
    let inv = 1.0 / (nx * nx + ny * ny + nz * nz).sqrt();
    let (az, alt) = (az_deg.to_radians(), alt_deg.to_radians());
    let (lx, ly, lz) = (az.sin() * alt.cos(), -az.cos() * alt.cos(), alt.sin());
    let dot = (nx * lx + ny * ly + nz * lz) * inv;
    (0.5 + gain * (dot - lz)).clamp(0.0, 1.0)
}

fn render_hs(z: &[f64], x0: usize, y0: usize, pw: usize, ph: usize, step: usize, gain: f64, hypso: Option<(f64, f64)>) -> Vec<[u8; 4]> {
    let mut out = vec![[0u8; 4]; pw * ph];
    for py in 0..ph {
        for px in 0..pw {
            let (mut s, mut e, mut c) = (0.0, 0.0, 0.0);
            for sy in 0..step {
                let yy = (y0 + py * step + sy).min(LH - 1);
                for sx in 0..step {
                    let xx = (x0 + px * step + sx).min(LW - 1);
                    s += hillshade_at(z, LW, LH, xx, yy, DX_LOC, 315.0, 10.0, gain);
                    e += z[yy * LW + xx];
                    c += 1.0;
                }
            }
            let sh = s / c;
            out[py * pw + px] = match hypso {
                Some((lo, hi)) => {
                    let col = hypso_color(e / c, lo, hi);
                    let f = 0.35 + 1.15 * sh;
                    [(col[0] * f).clamp(0.0, 255.0) as u8, (col[1] * f).clamp(0.0, 255.0) as u8, (col[2] * f).clamp(0.0, 255.0) as u8, 255]
                }
                None => {
                    let g = (sh * 255.0).clamp(0.0, 255.0) as u8;
                    [g, g, g, 255]
                }
            };
        }
    }
    out
}

fn write_sheet(panels: &[(&str, Vec<[u8; 4]>)], pw: usize, ph: usize, cols: usize, path: &Path) {
    let rows = panels.len().div_ceil(cols);
    let (pad, hdr) = (8usize, 18usize);
    let tw = cols * pw + (cols + 1) * pad;
    let th = rows * (ph + hdr) + (rows + 1) * pad;
    let mut data = vec![24u8; tw * th * 4];
    for p in data.chunks_exact_mut(4) { p[3] = 255; }
    let mut img = Rgba { width: tw as u32, height: th as u32, data };
    for (idx, (title, pix)) in panels.iter().enumerate() {
        let (col, row) = (idx % cols, idx / cols);
        let (ox, oy) = (pad + col * (pw + pad), pad + row * (ph + hdr + pad));
        put_text(&mut img, ox + 2, oy + 2, title, [235, 238, 245]);
        let iy = oy + hdr;
        for y in 0..ph {
            for x in 0..pw {
                let dst = ((iy + y) * tw + (ox + x)) * 4;
                img.data[dst..dst + 4].copy_from_slice(&pix[y * pw + x]);
            }
        }
    }
    img.write_png(path).expect("write sheet");
}

fn sample_reg_drivers_on_voro(vg: &VoronoiGraph, inp: &CachedInputs, off_x: f64, off_y: f64, scale: f64) -> (Vec<f64>, Vec<f64>, Vec<f64>, Vec<bool>) {
    let n = vg.w * vg.h;
    let (mut k, mut u, mut rw, mut outlet) = (vec![0.0; n], vec![0.0; n], vec![0.0; n], vec![false; n]);
    for j in 0..vg.h {
        for i in 0..vg.w {
            let p = j * vg.w + i;
            let sx = off_x + vg.px[p] * scale - 0.5;
            let sy = off_y + vg.py[p] * scale - 0.5;
            k[p] = sample_bilinear_f64(&inp.k_reg, RW, RH, sx, sy);
            u[p] = sample_bilinear_f32(&inp.uplift_reg, RW, RH, sx, sy);
            rw[p] = sample_bilinear_f32(&inp.runoff_w_reg, RW, RH, sx, sy).max(0.05);
            outlet[p] = i == 0 || j == 0 || i == vg.w - 1 || j == vg.h - 1;
        }
    }
    (k, u, rw, outlet)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let get = |k: &str| args.iter().position(|a| a == k).and_then(|i| args.get(i + 1)).cloned();
    let out_dir = PathBuf::from(get("--out").unwrap_or_else(|| "target/hydro_c2".into()));
    let cache_dir = PathBuf::from(get("--cache").unwrap_or_else(|| "target/hydro_lab_cache/r1h_alpine".into()));
    let threads: usize = get("--threads").and_then(|s| s.parse().ok()).unwrap_or(4);
    fs::create_dir_all(&out_dir).expect("mkdir out");

    let inp = load_inputs(&cache_dir);
    let mut hi = 500.0f64;
    for &v in &inp.b_loc { hi = hi.max(v); }

    println!("\n=== CYCLE 2 IMPROVEMENT ITERATION ON VORONOI WINNER (r1h_alpine) ===");
    println!(
        "{:<17} | {:>5} | {:>19} | {:>19} | {:>13} | {:>11} | {:>13} | {:>21} | {:>12}",
        "Variant", "Time", "S0 X8 (cx / cv)", "Fin X8 (cx / cv)", "FFT 814 / 102", "RMS 814/102", "GradEx z / dR", "R10 p50/p95 (R2)", "Basin% /fill"
    );
    println!("{}", "-".repeat(150));

    // Build shared Level-0 Regional 814m Voronoi graph (448x448)
    let t_v0 = Instant::now();
    let vg0 = build_voronoi_parallel(RW, RH, DX_REG, SEED, 1, threads);
    let dt_v0 = t_v0.elapsed().as_secs_f64();

    // Sample Base B and K2 drivers on Level-0 Voronoi sites
    let n0 = RW * RH;
    let mut zb0 = vec![0.0; n0];
    let (k0, u0, rw0, mut out0) = sample_reg_drivers_on_voro(&vg0, &inp, 0.0, 0.0, 1.0);
    for p in 0..n0 {
        let sx = vg0.px[p] - 0.5;
        let sy = vg0.py[p] - 0.5;
        zb0[p] = sample_catmull_clamped(&inp.zb_reg, RW, RH, sx, sy);
        if zb0[p] <= 0.0 { out0[p] = true; }
    }

    // --- C2a_VORO_SHARP: Tuned 1-Level Voronoi (nonlinear ridge-preserving diff kappa=0.045, tight MLS R=1.55, edge jitter 0.14) + Sharp MFD K7 ---
    let t_c2a = Instant::now();
    let mut z0_a = zb0.clone();
    let area0_a = solve_voronoi_generic(
        &vg0, &mut z0_a, &out0, Some(&k0), Some(&u0), Some(&rw0), None, DX_REG,
        &VoroSolveCfg {
            rounds: 4, steps_per_round: 5, k_dt: K_DT, mfd_p: 1.45, max_area: 0.0,
            incise_only: false, diff_kappa: 0.045, a_hill_cells: 16.0, ridge_preserve: true,
            breach_max_m: 500.0, edge_jitter: 0.14, seed: SEED ^ 0xA11A,
        },
    );
    let dr0_a: Vec<f64> = z0_a.iter().zip(&zb0).map(|(a, b)| a - b).collect();
    let dr0_a_loc = eval_voro_to_grid_parallel(&vg0, &dr0_a, LW, LH, MARGIN as f64, MARGIN as f64, 1.0 / 8.0, 1.55, threads);
    let s0_a_loc: Vec<f64> = inp.b_loc.iter().zip(&dr0_a_loc).map(|(b, d)| b + d).collect();
    let fin_a = run_k7_mfd_sharp(&s0_a_loc, 0.025, 5, 140.0, threads);
    let dt_c2a = dt_v0 + t_c2a.elapsed().as_secs_f64();
    eval_and_print("C2a_VORO_SHARP", dt_c2a, &inp.b_loc, &s0_a_loc, &fin_a);

    // Build shared Level-1 Mid-Scale 204m Voronoi graph (768x768 covering the 1536x1536 core)
    let t_v1 = Instant::now();
    let w1 = LW / 2; // 768
    let h1 = LH / 2; // 768
    let dx1 = DX_LOC * 2.0; // ~203.6 m
    let vg1 = build_voronoi_parallel(w1, h1, dx1, SEED ^ 0x2040, 1, threads);
    let dt_v1 = t_v1.elapsed().as_secs_f64();
    let b_204 = downsample_box(&inp.b_loc, LW, LH, 2);

    // Sample base B, K2 drivers, and Level-0 Voronoi delta + coarse drainage inflow onto Level-1 204m Voronoi sites
    let n1 = w1 * h1;
    let (k1, u1, rw1, mut out1) = sample_reg_drivers_on_voro(&vg1, &inp, MARGIN as f64, MARGIN as f64, 0.25);
    let dr0_on_v1 = eval_voro_to_voro_parallel(&vg0, &dr0_a, &vg1, MARGIN as f64, MARGIN as f64, 0.25, 1.55, threads);
    // Inherit coarse upstream drainage area ONLY on outer border ring so regional rivers keep their full continental discharge!
    let area0_on_v1 = eval_voro_to_voro_parallel(&vg0, &area0_a, &vg1, MARGIN as f64, MARGIN as f64, 0.25, 1.55, threads);
    let mut inflow1 = vec![0.0; n1];
    let mut zb1 = vec![0.0; n1];
    for j in 0..h1 {
        for i in 0..w1 {
            let p = j * w1 + i;
            let sx = vg1.px[p] - 0.5;
            let sy = vg1.py[p] - 0.5;
            zb1[p] = sample_catmull_clamped(&b_204, w1, h1, sx, sy);
            if zb1[p] <= 0.0 { out1[p] = true; }
            // Inject inherited coarse discharge along inner border ring (1..3 cells from edge) where rivers enter the tile!
            if (i >= 1 && i <= 2) || (j >= 1 && j <= 2) || (i + 3 >= w1 && i + 1 < w1) || (j + 3 >= h1 && j + 1 < h1) {
                inflow1[p] = area0_on_v1[p] * 0.25; // split across 4 204m cells per 814m cell
            }
        }
    }

    // --- C2b_VORO_2L: 2-Level Voronoi Cascade (814m Voronoi -> 204m Voronoi -> 102m Thermal/Deposit) ---
    let t_c2b = Instant::now();
    // Use lighter 2-round Level-0 (so 204m Voronoi does real valley shaping instead of inheriting 100% locked 814m troughs!)
    let mut z0_2l = zb0.clone();
    let _ = solve_voronoi_generic(
        &vg0, &mut z0_2l, &out0, Some(&k0), Some(&u0), Some(&rw0), None, DX_REG,
        &VoroSolveCfg {
            rounds: 2, steps_per_round: 5, k_dt: K_DT, mfd_p: 1.45, max_area: 0.0,
            incise_only: false, diff_kappa: 0.05, a_hill_cells: 16.0, ridge_preserve: true,
            breach_max_m: 500.0, edge_jitter: 0.14, seed: SEED ^ 0xB22B,
        },
    );
    let dr0_2l: Vec<f64> = z0_2l.iter().zip(&zb0).map(|(a, b)| a - b).collect();
    let dr0_2l_on_v1 = eval_voro_to_voro_parallel(&vg0, &dr0_2l, &vg1, MARGIN as f64, MARGIN as f64, 0.25, 1.55, threads);
    let mut z1_b: Vec<f64> = zb1.iter().zip(&dr0_2l_on_v1).map(|(b, d)| b + d).collect();
    let _area1_b = solve_voronoi_generic(
        &vg1, &mut z1_b, &out1, Some(&k1), Some(&u1), Some(&rw1), Some(&inflow1), dx1,
        &VoroSolveCfg {
            rounds: 3, steps_per_round: 3, k_dt: K_DT * 0.55, mfd_p: 1.45, max_area: 0.0,
            incise_only: false, diff_kappa: 0.04, a_hill_cells: 24.0, ridge_preserve: true,
            breach_max_m: 250.0, edge_jitter: 0.12, seed: SEED ^ 0xC33C,
        },
    );
    let dr1_b: Vec<f64> = z1_b.iter().zip(&zb1).map(|(a, b)| a - b).collect();
    let dr1_b_loc = eval_voro_to_grid_parallel(&vg1, &dr1_b, LW, LH, 0.0, 0.0, 0.5, 1.50, threads);
    let s1_b_loc: Vec<f64> = inp.b_loc.iter().zip(&dr1_b_loc).map(|(b, d)| b + d).collect();
    let mut fin_b = s1_b_loc.clone();
    post_thermal_deposit(&mut fin_b, &s1_b_loc, threads);
    let dt_c2b = dt_v0 + dt_v1 + t_c2b.elapsed().as_secs_f64();
    eval_and_print("C2b_VORO_2L", dt_c2b, &inp.b_loc, &s1_b_loc, &fin_b);

    // --- C2c_VORO_2L_K7: 2-Level Voronoi (814m -> 204m) + Sharp Receiver-Free 102m Gully/Thermal/Deposit Pass ---
    let t_c2c = Instant::now();
    let fin_c = run_k7_mfd_sharp(&s1_b_loc, 0.02, 4, 180.0, threads);
    let dt_c2c = dt_c2b + t_c2c.elapsed().as_secs_f64();
    eval_and_print("C2c_VORO_2L_K7", dt_c2c, &inp.b_loc, &s1_b_loc, &fin_c);

    // --- C2d_VORO_3L_PURE: Pure 3-Level Irregular Voronoi (814m -> 204m -> 102m Voronoi!) — ZERO square-grid carve anywhere! ---
    let t_c2d = Instant::now();
    let vg2 = build_voronoi_parallel(LW, LH, DX_LOC, SEED ^ 0x1020, 1, threads);
    let dt_v2 = t_c2d.elapsed().as_secs_f64();
    let n2 = LW * LH;
    let dr1_on_v2 = eval_voro_to_voro_parallel(&vg1, &dr1_b, &vg2, 0.0, 0.0, 0.5, 1.50, threads);
    let mut zb2 = vec![0.0; n2];
    let mut out2 = vec![false; n2];
    for j in 0..LH {
        for i in 0..LW {
            let p = j * LW + i;
            zb2[p] = sample_catmull_clamped(&inp.b_loc, LW, LH, vg2.px[p] - 0.5, vg2.py[p] - 0.5);
            out2[p] = i == 0 || j == 0 || i == LW - 1 || j == LH - 1 || zb2[p] <= 0.0;
        }
    }
    let mut z2_d: Vec<f64> = zb2.iter().zip(&dr1_on_v2).map(|(b, d)| b + d).collect();
    let _ = solve_voronoi_generic(
        &vg2, &mut z2_d, &out2, None, None, None, None, DX_LOC,
        &VoroSolveCfg {
            rounds: 2, steps_per_round: 4, k_dt: K_DT * 0.90, mfd_p: 1.45,
            max_area: 180.0 * DX_LOC * DX_LOC, incise_only: true, diff_kappa: 0.025,
            a_hill_cells: 24.0, ridge_preserve: true, breach_max_m: 150.0,
            edge_jitter: 0.10, seed: SEED ^ 0xD44D,
        },
    );
    let dr2_d: Vec<f64> = z2_d.iter().zip(&zb2).map(|(a, b)| a - b).collect();
    let dr2_d_loc = eval_voro_to_grid_parallel(&vg2, &dr2_d, LW, LH, 0.0, 0.0, 1.0, 1.45, threads);
    let s2_d_loc: Vec<f64> = inp.b_loc.iter().zip(&dr2_d_loc).map(|(b, d)| b + d).collect();
    let mut fin_d = s2_d_loc.clone();
    post_thermal_deposit(&mut fin_d, &s1_b_loc, threads);
    let dt_c2d = dt_c2b + t_c2d.elapsed().as_secs_f64();
    eval_and_print("C2d_VORO_3L_PURE", dt_c2d, &inp.b_loc, &s1_b_loc, &fin_d);

    let _ = (dr0_on_v1.len(), dt_v2);
    println!(
        "\nVoronoi graph build times (4 threads): L0(448^2)={:.2}s, L1(768^2)={:.2}s, L2(1536^2)={:.2}s",
        dt_v0, dt_v1, dt_v2
    );

    // Render per-stage progression sheet for the pure 3-level & 2-level winners
    let s0_2l_loc: Vec<f64> = inp
        .b_loc
        .iter()
        .zip(eval_voro_to_grid_parallel(&vg0, &dr0_2l, LW, LH, MARGIN as f64, MARGIN as f64, 1.0 / 8.0, 1.55, threads))
        .map(|(b, d)| b + d)
        .collect();

    // Stage-by-stage progression of C2d_VORO_3L_PURE (Base -> 814m Voro -> 204m Voro -> 102m Voro + Thermal/Dep, both Overview + Hypso + Zoom A + Zoom B)
    let st_panels = [
        ("STAGE 0: BASE B (HYPSO)", render_hs(&inp.b_loc, 0, 0, 512, 512, 3, 2.0, Some((0.0, hi)))),
        ("STAGE 1: 814m VORONOI S0", render_hs(&s0_2l_loc, 0, 0, 512, 512, 3, 2.2, None)),
        ("STAGE 2: 204m VORONOI S1", render_hs(&s1_b_loc, 0, 0, 512, 512, 3, 2.2, None)),
        ("STAGE 3: 102m VORONOI FINAL (HYPSO)", render_hs(&fin_d, 0, 0, 512, 512, 3, 2.0, Some((0.0, hi)))),
        ("STAGE 3: ZOOM A 1:1 (FLANK/TRUNKS)", render_hs(&fin_d, 80, 80, 512, 512, 1, 2.8, None)),
        ("STAGE 3: ZOOM B 1:1 (ALPINE RIDGES)", render_hs(&fin_d, 512, 512, 512, 512, 1, 2.4, None)),
    ];
    write_sheet(&st_panels, 512, 512, 3, &out_dir.join("c2_stages_VORO_3L_PURE.png"));

    // Side-by-side Cycle 2 comparison on Zoom A (Flank/Trunks) and Zoom B (Alpine)
    let cmp_a = [
        ("C2a: 1L VORO SHARP + MFD K7", render_hs(&fin_a, 80, 80, 512, 512, 1, 2.8, None)),
        ("C2b: 2L VORO (814->204) + THERM", render_hs(&fin_b, 80, 80, 512, 512, 1, 2.8, None)),
        ("C2c: 2L VORO + MFD 102m K7", render_hs(&fin_c, 80, 80, 512, 512, 1, 2.8, None)),
        ("C2d: PURE 3L VORO (814->204->102)", render_hs(&fin_d, 80, 80, 512, 512, 1, 2.8, None)),
    ];
    write_sheet(&cmp_a, 512, 512, 2, &out_dir.join("c2_compare_zoomA_flank.png"));

    let cmp_b = [
        ("C2a: 1L VORO SHARP + MFD K7", render_hs(&fin_a, 512, 512, 512, 512, 1, 2.4, None)),
        ("C2b: 2L VORO (814->204) + THERM", render_hs(&fin_b, 512, 512, 512, 512, 1, 2.4, None)),
        ("C2c: 2L VORO + MFD 102m K7", render_hs(&fin_c, 512, 512, 512, 512, 1, 2.4, None)),
        ("C2d: PURE 3L VORO (814->204->102)", render_hs(&fin_d, 512, 512, 512, 512, 1, 2.4, None)),
    ];
    write_sheet(&cmp_b, 512, 512, 2, &out_dir.join("c2_compare_zoomB_alpine.png"));
    println!("Wrote Cycle 2 sheets to {}", out_dir.display());
}
