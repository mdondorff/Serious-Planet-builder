//! Cycle 1 Prototype Harness: compares baseline K5+K7 against 3 fundamentally distinct
//! anti-artifact erosion architectures on the cached seed-14 `r1h_alpine` test region:
//!   - B0_MAIN:      Exact production K5 (D8+clipped MFD) + K7 (D8 local carve)
//!   - P1a / P1b:    In-pipeline Receiver-Free MFD-Implicit + Isotropic 9-pt Mehrstellen Diffusion
//!   - P2a / P2b:    Pipeline-breaking Deterministic Blue-Noise Voronoi-Delaunay Graph Solver (MLS->L)
//!   - P3a:          Pipeline-breaking 4-Level Cascaded Multigrid Pyramid (814m -> 407m -> 204m -> 102m)
//!   - P3b:          Pipeline-breaking Continuous-Coordinate Velocity-Advected Hydraulic Particle Erosion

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
use planet_generators::bake::carve::{carve, CarveParams};
use planet_generators::bake::deposit::{deposit_on_own_route, spread_pits, DepositParams, Kc};
use planet_generators::bake::flood::priority_flood_with;
use planet_generators::bake::map::catmull_rom;
use planet_generators::bake::round::{solve_rounds_memo, Drivers, RoundCache};
use planet_generators::bake::route::{MfdClip, RoundRules};
use planet_generators::bake::thermal::{thermal, ThermalParams};
use planet_generators::bake::Grid;
use planet_generators::dump::Rgba;
use planet_generators::erosion_layer::kernel_read;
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

// =========================================================================
// UPSAMPLING & RESAMPLING HELPERS
// =========================================================================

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

fn sample_bilinear(field: &[f64], w: usize, h: usize, x: f64, y: f64) -> f64 {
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

/// Upsample regional delta dR (RW x RH, cell center at (i+0.5, j+0.5)) onto local core (LW x LH).
fn upsample_reg_delta_to_loc(dr_reg: &[f64]) -> Vec<f64> {
    let mut out = vec![0.0f64; LW * LH];
    for ly in 0..LH {
        let ry = MARGIN as f64 + (ly as f64 + 0.5) / LOCAL_PER_REG as f64 - 0.5;
        for lx in 0..LW {
            let rx = MARGIN as f64 + (lx as f64 + 0.5) / LOCAL_PER_REG as f64 - 0.5;
            out[ly * LW + lx] = sample_catmull_clamped(dr_reg, RW, RH, rx, ry);
        }
    }
    out
}

fn bspline_smooth_l(b: &[f64], z: &[f64], w: usize, h: usize) -> Vec<f64> {
    let l: Vec<f64> = z.iter().zip(b).map(|(zv, bv)| zv - bv).collect();
    let mut out = vec![0.0; w * h];
    for y in 0..h {
        for x in 0..w {
            let mut p = [[0.0f64; 4]; 4];
            for r in 0..4 {
                let yy = (y as i64 + r as i64 - 1).clamp(0, h as i64 - 1) as usize;
                for c in 0..4 {
                    let xx = (x as i64 + c as i64 - 1).clamp(0, w as i64 - 1) as usize;
                    p[r][c] = l[yy * w + xx];
                }
            }
            out[y * w + x] = b[y * w + x] + kernel_read(p, 0.0, 0.0);
        }
    }
    out
}

// =========================================================================
// BASELINE (B0_MAIN) & SHARED LOCAL PASSES
// =========================================================================

fn solve_k5_baseline(inp: &CachedInputs, threads: usize) -> Vec<f64> {
    let g = Grid::new(RW, RH, DX_REG);
    let mut z = inp.zb_reg.clone();
    let outlet = g.outlets(&z, 0.0);
    let carve_p = CarveParams {
        steps: 20,
        reroute_every: 5,
        round_rules: RoundRules::ROUND,
        window_cut: true,
        sea_level: 0.0,
        uplift_taper_m: UPLIFT_TAPER_M,
        ..CarveParams::default()
    };
    let drivers = Drivers {
        k_scale: Some(&inp.k_reg),
        uplift: Some(&inp.uplift_reg),
        runoff: Some(&inp.runoff_w_reg),
    };
    let mut cache = RoundCache::without_memory();
    solve_rounds_memo(&g, &mut z, &outlet, &carve_p, 4, &threads, SEED, &drivers, 256, &mut cache);
    z
}

/// Production-style D8 local K7 pass on the 1536x1536 core
fn run_k7_d8_prod(s0_loc: &[f64], threads: usize) -> Vec<f64> {
    let g = Grid::new(LW, LH, DX_LOC);
    let mut z = s0_loc.to_vec();
    let z_orig = z.clone();
    let outlet = g.outlets(&z, 0.0);
    let local_carve = CarveParams {
        u_over_k: 0.0,
        steps: 10,
        reroute_every: 5,
        breach_max_m: 500.0,
        sea_level: 0.0,
        max_area: 96.0 * DX_LOC * DX_LOC,
        incise_only: true,
        round_rules: RoundRules {
            clip_mfd: MfdClip::Off,
            canonical_flood: true,
        },
        ..CarveParams::default()
    };
    let _ = carve(&g, &mut z, &outlet, &local_carve, None, SEED);
    let th = ThermalParams {
        sea_level: 0.0,
        passes: 180,
        k: 1.0 / 8.0,
        ..ThermalParams::default()
    };
    let _ = thermal(&g, &mut z, &th, threads);
    let _ = deposit_on_own_route(
        &g,
        &mut z,
        &z_orig,
        EPS,
        SEED,
        &DepositParams {
            kc: Kc::Uniform(1.0e5),
            zeta: 0.5,
            sea_level: 0.0,
        },
    );
    spread_pits(&g, &mut z, 0.0, 0.5, 16);
    z
}

// =========================================================================
// APPROACH 1 (IN-PIPELINE): RECEIVER-FREE MFD-IMPLICIT + ISOTROPIC 9-PT DIFFUSION
// =========================================================================

fn isotropic_9pt_diffusion(
    z: &mut [f64],
    area: &[f64],
    outlet: &[bool],
    w: usize,
    h: usize,
    kappa: f64,
    a_hill: f64,
    passes: usize,
) {
    let mut next = z.to_vec();
    for _ in 0..passes {
        for y in 1..h - 1 {
            for x in 1..w - 1 {
                let c = y * w + x;
                if outlet[c] || z[c] <= 0.0 {
                    next[c] = z[c];
                    continue;
                }
                // 9-point isotropic Mehrstellen Laplacian: O(h^4) rotational isotropy, couples both parities!
                let card = z[c - 1] + z[c + 1] + z[c - w] + z[c + w];
                let diag = z[c - w - 1] + z[c - w + 1] + z[c + w - 1] + z[c + w + 1];
                let lap = (4.0 * card + diag - 20.0 * z[c]) / 6.0;
                // Modulate inversely by drainage area so major trunks stay sharp while hillslopes smooth isotropically
                let damp = 1.0 / (1.0 + area[c] / a_hill);
                next[c] = (z[c] + kappa * damp * lap).max(EPS);
            }
        }
        z.copy_from_slice(&next);
    }
}

/// Receiver-Free Freeman MFD-Implicit DAG Stream Power + Soft Breach + 9-pt Isotropic Diffusion
fn solve_grid_mfd_iso(
    z: &mut [f64],
    w: usize,
    h: usize,
    dx: f64,
    k_scale: Option<&[f64]>,
    uplift: Option<&[f32]>,
    runoff_w: Option<&[f32]>,
    rounds: usize,
    steps_per_round: usize,
    k_dt: f64,
    mfd_p: f64,
    max_area: f64,
    incise_only: bool,
    diff_kappa: f64,
    a_hill: f64,
    breach_max_m: f64,
) -> Vec<f64> {
    let n = w * h;
    let g = Grid::new(w, h, dx);
    let outlet = g.outlets(z, 0.0);
    let taper: Vec<f64> = z.iter().map(|&zv| smoothstep(0.0, UPLIFT_TAPER_M, zv)).collect();
    let cell_a = dx * dx;
    let d_nb: [f64; 8] = [
        dx,
        dx,
        dx,
        dx,
        dx * std::f64::consts::SQRT_2,
        dx * std::f64::consts::SQRT_2,
        dx * std::f64::consts::SQRT_2,
        dx * std::f64::consts::SQRT_2,
    ];
    let mut area = vec![cell_a; n];

    for _round in 0..rounds {
        let filled = priority_flood_with(&g, z, &outlet, EPS, true);

        // Sort indices by filled height (ascending = downstream->upstream; descending = upstream->downstream)
        let mut asc: Vec<u32> = (0..n as u32).collect();
        asc.sort_unstable_by(|&a, &b| {
            filled[a as usize]
                .total_cmp(&filled[b as usize])
                .then(a.cmp(&b))
        });

        // Precompute MFD weights on `filled` for every cell (up to 8 lower neighbours)
        let mut mfd_w = vec![[0.0f32; 8]; n];
        let mut steepest = vec![u32::MAX; n];
        let mut steepest_d = vec![dx; n];
        for p in 0..n {
            if outlet[p] {
                continue;
            }
            let (px, py) = ((p % w) as i64, (p / w) as i64);
            let fp = filled[p];
            let mut sum_w = 0.0f64;
            let mut best_s = 0.0f64;
            let mut best_q = u32::MAX;
            let mut best_dist = dx;
            let mut tmp = [0.0f64; 8];
            for d in 0..8 {
                let (qx, qy) = (px + NB8[d].0, py + NB8[d].1);
                if qx < 0 || qy < 0 || qx >= w as i64 || qy >= h as i64 {
                    continue;
                }
                let q = qy as usize * w + qx as usize;
                let drop = fp - filled[q];
                if drop > 0.0 {
                    let s = drop / d_nb[d];
                    // Slight isotropic length correction: diagonal cells have narrower face (1/sqrt(2)) vs cardinal
                    let face_w = if d < 4 { 1.0 } else { 0.70710678 };
                    let wq = face_w * s.powf(mfd_p);
                    tmp[d] = wq;
                    sum_w += wq;
                    if s > best_s {
                        best_s = s;
                        best_q = q as u32;
                        best_dist = d_nb[d];
                    }
                }
            }
            steepest[p] = best_q;
            steepest_d[p] = best_dist;
            if sum_w > 0.0 {
                let inv = 1.0 / sum_w;
                for d in 0..8 {
                    mfd_w[p][d] = (tmp[d] * inv) as f32;
                }
            }
        }

        // Accumulate unclipped Freeman MFD discharge Q from highest to lowest
        for p in 0..n {
            let rw = runoff_w.map_or(1.0, |r| f64::from(r[p]));
            area[p] = cell_a * rw;
        }
        for &p_u32 in asc.iter().rev() {
            let p = p_u32 as usize;
            if outlet[p] {
                continue;
            }
            let (px, py) = ((p % w) as i64, (p / w) as i64);
            let ap = area[p];
            for d in 0..8 {
                let wq = f64::from(mfd_w[p][d]);
                if wq > 0.0 {
                    let q = (py + NB8[d].1) as usize * w + (px + NB8[d].0) as usize;
                    area[q] += ap * wq;
                }
            }
        }
        if max_area > 0.0 {
            for a in &mut area {
                *a = a.min(max_area);
            }
        }

        // Soft distributed depression breach (upstream to downstream along steepest, spreading 20% laterally to avoid 1-cell slots)
        if breach_max_m > 0.0 {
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
                    let new_r = want.max(z[r] - breach_max_m).max(z_start[r] - breach_max_m);
                    let cut = z[r] - new_r;
                    z[r] = new_r;
                    // Soft lateral bevel (15% of cut to higher immediate neighbours so breach isn't a 1-cell razor trench)
                    if cut > 2.0 {
                        let (rx, ry) = ((r % w) as i64, (r / w) as i64);
                        for d in 0..4 {
                            let (nx, ny) = (rx + NB8[d].0, ry + NB8[d].1);
                            if nx > 0 && ny > 0 && nx < (w - 1) as i64 && ny < (h - 1) as i64 {
                                let nb = ny as usize * w + nx as usize;
                                if !outlet[nb] && z[nb] > new_r + 1.0 {
                                    z[nb] = (z[nb] - 0.12 * cut).max(new_r + EPS).max(z_start[nb] - breach_max_m);
                                }
                            }
                        }
                    }
                }
            }
        }

        // Implicit MFD-DAG Stream Power sweeps + Coupled Isotropic 9-point Diffusion
        for _step in 0..steps_per_round {
            for &p_u32 in &asc {
                let p = p_u32 as usize;
                if outlet[p] {
                    continue;
                }
                let (px, py) = ((p % w) as i64, (p / w) as i64);
                let mut z_down = 0.0;
                let mut d_eff = 0.0;
                let mut w_sum = 0.0;
                for d in 0..8 {
                    let wq = f64::from(mfd_w[p][d]);
                    if wq > 0.0 {
                        let q = (py + NB8[d].1) as usize * w + (px + NB8[d].0) as usize;
                        z_down += wq * z[q];
                        d_eff += wq * d_nb[d];
                        w_sum += wq;
                    }
                }
                if w_sum <= 0.0 {
                    continue;
                }
                let ks = k_scale.map_or(1.0, |k| k[p]);
                let up = match uplift {
                    Some(u) => k_dt * f64::from(u[p]) * taper[p],
                    None => 0.0,
                };
                let f = k_dt * ks * area[p].sqrt() / d_eff;
                let hn = (z[p] + up + f * z_down) / (1.0 + f);
                let new_z = if !incise_only && z[p] < z_down {
                    (z[p] + up).max(EPS)
                } else {
                    hn.max(z_down + EPS).max(EPS)
                };
                z[p] = if incise_only { new_z.min(z[p]) } else { new_z };
            }
            if diff_kappa > 0.0 {
                isotropic_9pt_diffusion(z, &area, &outlet, w, h, diff_kappa, a_hill, 1);
            }
        }
    }
    area
}

/// Receiver-Free MFD-Implicit Local K7 Pass (eliminates 102m east-west D8 comb ribs!)
fn run_k7_mfd_iso(s0_loc: &[f64], threads: usize) -> Vec<f64> {
    let mut z = s0_loc.to_vec();
    let z_orig = z.clone();
    let _ = solve_grid_mfd_iso(
        &mut z,
        LW,
        LH,
        DX_LOC,
        None,
        None,
        None,
        2,
        5,
        K_DT,
        1.35,
        140.0 * DX_LOC * DX_LOC, // slightly wider local area than 96 cells
        true,                    // incise-only
        0.04,                    // gentle isotropic hillslope smoothing
        25.0 * DX_LOC * DX_LOC,
        500.0,
    );
    let g = Grid::new(LW, LH, DX_LOC);
    let th = ThermalParams {
        sea_level: 0.0,
        passes: 180,
        k: 1.0 / 8.0,
        ..ThermalParams::default()
    };
    let _ = thermal(&g, &mut z, &th, threads);
    let _ = deposit_on_own_route(
        &g,
        &mut z,
        &z_orig,
        EPS,
        SEED,
        &DepositParams {
            kc: Kc::Uniform(1.0e5),
            zeta: 0.5,
            sea_level: 0.0,
        },
    );
    spread_pits(&g, &mut z, 0.0, 0.5, 16);
    z
}

// =========================================================================
// APPROACH 2 (PIPELINE-BREAKING): DETERMINISTIC BLUE-NOISE VORONOI-DELAUNAY GRAPH
// =========================================================================

#[derive(Clone, Copy)]
struct PolyVert {
    x: f64,
    y: f64,
    owner: i32, // neighbor cell index that created edge starting at this vertex, -1 for box
}

struct VoronoiGraph {
    w: usize,
    h: usize,
    px: Vec<f64>, // site x in regional cell coordinates [0..w]
    py: Vec<f64>, // site y in regional cell coordinates [0..h]
    area_m2: Vec<f64>,
    // CSR adjacency
    head: Vec<usize>,
    nbr: Vec<u32>,
    dist_m: Vec<f64>,
    edge_len_m: Vec<f64>, // shared Voronoi face length L_pq
}

/// Clips convex polygon against half-plane: dot((x,y) - mid, normal) <= 0
/// where normal points from site `p` toward neighbor `q`, so kept side is closer to `p`.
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

fn voronoi_cell_poly(
    px: &[f64],
    py: &[f64],
    w: usize,
    h: usize,
    i: usize,
    j: usize,
) -> Vec<PolyVert> {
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
            let nx = xq - x0;
            let ny = yq - y0;
            poly = clip_half_plane(&poly, mx, my, nx, ny, q as i32);
            if poly.len() < 3 {
                return poly;
            }
        }
    }
    poly
}

fn build_voronoi_graph(w: usize, h: usize, dx: f64, seed: u64, lloyd_passes: usize) -> VoronoiGraph {
    let n = w * h;
    let mut px = vec![0.0; n];
    let mut py = vec![0.0; n];
    // Deterministic blue-noise jittered sites (bounded inside cell +-0.40 -> exact 5x5 Delaunay guarantee!)
    for j in 0..h {
        for i in 0..w {
            let p = j * w + i;
            let jx = (hash_unit(seed, i as u64, j as u64) - 0.5) * 0.80;
            let jy = (hash_unit(seed ^ 0x517c_c1b7_2722_0a95, i as u64, j as u64) - 0.5) * 0.80;
            px[p] = i as f64 + 0.5 + jx;
            py[p] = j as f64 + 0.5 + jy;
        }
    }
    // Optional local Lloyd relaxation (1 pass keeps isotropic blue-noise without forming regular hex crystal)
    for _ in 0..lloyd_passes {
        let mut nx = px.clone();
        let mut ny = py.clone();
        for j in 2..h - 2 {
            for i in 2..w - 2 {
                let poly = voronoi_cell_poly(&px, &py, w, h, i, j);
                if poly.len() >= 3 {
                    let mut a2 = 0.0;
                    let mut cx = 0.0;
                    let mut cy = 0.0;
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
                        let p = j * w + i;
                        // Blend 45% toward centroid, clamped inside cell +-0.44
                        nx[p] = (px[p] + 0.45 * (c_x - px[p])).clamp(i as f64 + 0.06, i as f64 + 0.94);
                        ny[p] = (py[p] + 0.45 * (c_y - py[p])).clamp(j as f64 + 0.06, j as f64 + 0.94);
                    }
                }
            }
        }
        px = nx;
        py = ny;
    }

    let mut area_m2 = vec![dx * dx; n];
    let mut head = Vec::with_capacity(n + 1);
    let mut nbr = Vec::with_capacity(n * 6);
    let mut dist_m = Vec::with_capacity(n * 6);
    let mut edge_len_m = Vec::with_capacity(n * 6);

    for j in 0..h {
        for i in 0..w {
            let p = j * w + i;
            head.push(nbr.len());
            let poly = voronoi_cell_poly(&px, &py, w, h, i, j);
            let m = poly.len();
            let mut a2 = 0.0;
            for k in 0..m {
                let a = poly[k];
                let b = poly[(k + 1) % m];
                a2 += a.x * b.y - b.x * a.y;
                if a.owner >= 0 {
                    let elen = ((b.x - a.x).hypot(b.y - a.y)) * dx;
                    if elen > 1e-4 * dx {
                        let q = a.owner as usize;
                        let dm = (px[q] - px[p]).hypot(py[q] - py[p]) * dx;
                        nbr.push(q as u32);
                        dist_m.push(dm);
                        edge_len_m.push(elen);
                    }
                }
            }
            area_m2[p] = (0.5 * a2.abs()).clamp(0.15, 3.0) * dx * dx;
        }
    }
    head.push(nbr.len());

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

/// Finite-Volume Voronoi Hillslope Diffusion: dz/dt = (kappa / A_p) * sum_q (L_pq / d_pq) * (z_q - z_p)
/// Mathematically isotropic on unstructured Voronoi meshes!
fn voronoi_fv_diffusion(
    vg: &VoronoiGraph,
    z: &mut [f64],
    area: &[f64],
    outlet: &[bool],
    kappa: f64,
    a_hill: f64,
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
            for ei in vg.head[p]..vg.head[p + 1] {
                let q = vg.nbr[ei] as usize;
                let g = vg.edge_len_m[ei] / vg.dist_m[ei];
                flux += g * (z[q] - z[p]);
                w_tot += g;
            }
            // Normalized discrete Laplacian (stable for kappa <= 0.45)
            let lap = if w_tot > 0.0 { flux / w_tot } else { 0.0 };
            let damp = 1.0 / (1.0 + area[p] / a_hill);
            next[p] = (z[p] + kappa * damp * lap).max(EPS);
        }
        z.copy_from_slice(&next);
    }
}

fn solve_k5_voronoi(
    vg: &VoronoiGraph,
    inp: &CachedInputs,
    mfd_mode: bool, // false = P2a steepest-edge on Voronoi, true = P2b MFD-implicit on Voronoi
    diff_kappa: f64,
) -> (Vec<f64>, Vec<f64>) {
    let n = vg.w * vg.h;
    // Sample base B and drivers at irregular Voronoi site locations
    let mut zb_site = vec![0.0; n];
    let mut k_site = vec![0.0; n];
    let mut u_site = vec![0.0; n];
    let mut rw_site = vec![0.0; n];
    let mut outlet = vec![false; n];
    for j in 0..vg.h {
        for i in 0..vg.w {
            let p = j * vg.w + i;
            let sx = vg.px[p] - 0.5;
            let sy = vg.py[p] - 0.5;
            zb_site[p] = sample_catmull_clamped(&inp.zb_reg, RW, RH, sx, sy);
            k_site[p] = sample_bilinear(&inp.k_reg, RW, RH, sx, sy);
            // quick bilinear for f32 arrays
            let xi = (sx.clamp(0.0, (RW - 1) as f64).floor() as usize).min(RW - 2);
            let yj = (sy.clamp(0.0, (RH - 1) as f64).floor() as usize).min(RH - 2);
            let fx = (sx - xi as f64).clamp(0.0, 1.0);
            let fy = (sy - yj as f64).clamp(0.0, 1.0);
            let bl32 = |arr: &[f32]| {
                let a = f64::from(arr[yj * RW + xi]) * (1.0 - fx) + f64::from(arr[yj * RW + xi + 1]) * fx;
                let b = f64::from(arr[(yj + 1) * RW + xi]) * (1.0 - fx) + f64::from(arr[(yj + 1) * RW + xi + 1]) * fx;
                a * (1.0 - fy) + b * fy
            };
            u_site[p] = bl32(&inp.uplift_reg);
            rw_site[p] = bl32(&inp.runoff_w_reg);
            outlet[p] = i == 0 || j == 0 || i == vg.w - 1 || j == vg.h - 1 || zb_site[p] <= 0.0;
        }
    }

    let taper: Vec<f64> = zb_site.iter().map(|&zv| smoothstep(0.0, UPLIFT_TAPER_M, zv)).collect();
    let mut z = zb_site.clone();
    let mut area = vec![0.0; n];
    let a_hill = 18.0 * DX_REG * DX_REG;

    for _round in 0..4 {
        let filled = voronoi_priority_flood(vg, &z, &outlet, EPS);
        let mut asc: Vec<u32> = (0..n as u32).collect();
        asc.sort_unstable_by(|&a, &b| {
            filled[a as usize]
                .total_cmp(&filled[b as usize])
                .then(a.cmp(&b))
        });

        let mut edge_w = vec![0.0f32; vg.nbr.len()];
        let mut steepest = vec![u32::MAX; n];
        let mut steepest_d = vec![DX_REG; n];

        for p in 0..n {
            if outlet[p] {
                continue;
            }
            let fp = filled[p];
            let mut sum_w = 0.0;
            let mut best_s = 0.0;
            let mut best_q = u32::MAX;
            let mut best_d = DX_REG;
            for ei in vg.head[p]..vg.head[p + 1] {
                let q = vg.nbr[ei] as usize;
                let drop = fp - filled[q];
                if drop > 0.0 {
                    let s = drop / vg.dist_m[ei];
                    let wq = vg.edge_len_m[ei] * s.powf(1.35);
                    edge_w[ei] = wq as f32;
                    sum_w += wq;
                    if s > best_s {
                        best_s = s;
                        best_q = q as u32;
                        best_d = vg.dist_m[ei];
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
            area[p] = vg.area_m2[p] * rw_site[p];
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

        // Soft depression breach along steepest Voronoi chain
        let z_start = z.clone();
        for &p_u32 in asc.iter().rev() {
            let p = p_u32 as usize;
            let rec = steepest[p];
            if rec == u32::MAX || outlet[rec as usize] {
                continue;
            }
            let r = rec as usize;
            let want = (z[p] - 1e-3 * steepest_d[p]).max(EPS);
            if z[r] > want {
                let new_r = want.max(z[r] - 500.0).max(z_start[r] - 500.0);
                let cut = z[r] - new_r;
                z[r] = new_r;
                if cut > 2.0 {
                    for ei in vg.head[r]..vg.head[r + 1] {
                        let nb = vg.nbr[ei] as usize;
                        if !outlet[nb] && z[nb] > new_r + 1.0 {
                            z[nb] = (z[nb] - 0.10 * cut).max(new_r + EPS).max(z_start[nb] - 500.0);
                        }
                    }
                }
            }
        }

        // 5 implicit stream-power steps + FV Voronoi hillslope diffusion
        for _step in 0..5 {
            for &p_u32 in &asc {
                let p = p_u32 as usize;
                if outlet[p] {
                    continue;
                }
                let (z_down, d_eff) = if !mfd_mode {
                    let r = steepest[p];
                    if r == u32::MAX {
                        continue;
                    }
                    (z[r as usize], steepest_d[p])
                } else {
                    let mut zd = 0.0;
                    let mut de = 0.0;
                    let mut ws = 0.0;
                    for ei in vg.head[p]..vg.head[p + 1] {
                        let wq = f64::from(edge_w[ei]);
                        if wq > 0.0 {
                            zd += wq * z[vg.nbr[ei] as usize];
                            de += wq * vg.dist_m[ei];
                            ws += wq;
                        }
                    }
                    if ws <= 0.0 {
                        continue;
                    }
                    (zd, de)
                };
                let up = K_DT * u_site[p] * taper[p];
                let f = K_DT * k_site[p] * area[p].sqrt() / d_eff;
                let hn = (z[p] + up + f * z_down) / (1.0 + f);
                z[p] = if z[p] < z_down {
                    (z[p] + up).max(EPS)
                } else {
                    hn.max(z_down + EPS).max(EPS)
                };
            }
            if diff_kappa > 0.0 {
                voronoi_fv_diffusion(vg, &mut z, &area, &outlet, diff_kappa, a_hill, 1);
            }
        }
    }

    let dr_site: Vec<f64> = z.iter().zip(&zb_site).map(|(zs, zb)| zs - zb).collect();
    (z, dr_site)
}

/// Wendland C2 radially symmetric Moving Least Squares (Linear MLS) scattered-data reconstruction
/// from irregular Voronoi sites onto any target (x, y) in regional coordinates.
/// Completely eliminates mod-8 spatial phase locking and directional axis bias!
fn eval_voronoi_mls_at(vg: &VoronoiGraph, val: &[f64], x: f64, y: f64, radius: f64) -> f64 {
    let ci = x.floor() as i64;
    let cj = y.floor() as i64;
    let r_cells = radius.ceil() as i64 + 1;
    // Linear MLS normal equations: A * [c0, cx, cy]^T = b
    let mut s00 = 0.0;
    let mut s01 = 0.0;
    let mut s02 = 0.0;
    let mut s11 = 0.0;
    let mut s12 = 0.0;
    let mut s22 = 0.0;
    let mut b0 = 0.0;
    let mut b1 = 0.0;
    let mut b2 = 0.0;
    let mut v_lo = f64::INFINITY;
    let mut v_hi = f64::NEG_INFINITY;
    let mut w_shep = 0.0;
    let mut v_shep = 0.0;

    for dj in -r_cells..=r_cells {
        let j = cj + dj;
        if j < 0 || j >= vg.h as i64 {
            continue;
        }
        for di in -r_cells..=r_cells {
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
            // Wendland C2 compactly supported radial basis: (1 - q)^4 * (4q + 1)
            let w = (t * t) * (t * t) * (4.0 * q + 1.0);
            let v = val[p];
            if dist < 1.5 {
                v_lo = v_lo.min(v);
                v_hi = v_hi.max(v);
            }
            w_shep += w;
            v_shep += w * v;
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
    if w_shep <= 0.0 {
        return 0.0;
    }
    // Solve 3x3 symmetric system for c0 (value at dx=0, dy=0) via Cramer's rule
    let det = s00 * (s11 * s22 - s12 * s12)
        - s01 * (s01 * s22 - s12 * s02)
        + s02 * (s01 * s12 - s11 * s02);
    let est = if det.abs() > 1e-10 {
        let num = b0 * (s11 * s22 - s12 * s12)
            - s01 * (b1 * s22 - s12 * b2)
            + s02 * (b1 * s12 - s11 * b2);
        num / det
    } else {
        v_shep / w_shep
    };
    if v_lo <= v_hi {
        est.clamp(v_lo, v_hi)
    } else {
        est
    }
}

fn reconstruct_voronoi_to_loc(vg: &VoronoiGraph, dr_site: &[f64], radius: f64, threads: usize) -> Vec<f64> {
    let mut out = vec![0.0; LW * LH];
    let rows = LH.div_ceil(threads.max(1));
    std::thread::scope(|s| {
        for (ti, chunk) in out.chunks_mut(rows * LW).enumerate() {
            s.spawn(move || {
                let y0 = ti * rows;
                for (k, slot) in chunk.iter_mut().enumerate() {
                    let ly = y0 + k / LW;
                    let lx = k % LW;
                    let rx = MARGIN as f64 + (lx as f64 + 0.5) / LOCAL_PER_REG as f64;
                    let ry = MARGIN as f64 + (ly as f64 + 0.5) / LOCAL_PER_REG as f64;
                    *slot = eval_voronoi_mls_at(vg, dr_site, rx, ry, radius);
                }
            });
        }
    });
    out
}

fn reconstruct_voronoi_to_reg(vg: &VoronoiGraph, z_site: &[f64], radius: f64) -> Vec<f64> {
    let mut out = vec![0.0; RW * RH];
    for j in 0..RH {
        for i in 0..RW {
            out[j * RW + i] = eval_voronoi_mls_at(vg, z_site, i as f64 + 0.5, j as f64 + 0.5, radius);
        }
    }
    out
}

// =========================================================================
// APPROACH 3A (PIPELINE-BREAKING): 4-LEVEL CASCADED MULTIGRID PYRAMID
// (814 m -> 407 m -> 204 m -> 102 m, eliminating the 8:1 resolution cliff!)
// =========================================================================

fn resample_grid_catmull(src: &[f64], sw: usize, sh: usize, dw: usize, dh: usize, scale: f64, off_x: f64, off_y: f64) -> Vec<f64> {
    let mut out = vec![0.0; dw * dh];
    for y in 0..dh {
        let sy = off_y + (y as f64 + 0.5) * scale - 0.5;
        for x in 0..dw {
            let sx = off_x + (x as f64 + 0.5) * scale - 0.5;
            out[y * dw + x] = sample_catmull_clamped(src, sw, sh, sx, sy);
        }
    }
    out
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

fn run_p3a_cascade_4level(inp: &CachedInputs, threads: usize) -> (Vec<f64>, Vec<f64>, Vec<f64>) {
    // Level 0 (814 m, 448x448): 2 rounds (10 steps) establishes regional drainage & basins
    let mut z0 = inp.zb_reg.clone();
    let _ = solve_grid_mfd_iso(
        &mut z0,
        RW,
        RH,
        DX_REG,
        Some(&inp.k_reg),
        Some(&inp.uplift_reg),
        Some(&inp.runoff_w_reg),
        2,
        5,
        K_DT,
        1.35,
        0.0,
        false,
        0.10,
        20.0 * DX_REG * DX_REG,
        500.0,
    );
    let dr0: Vec<f64> = z0.iter().zip(&inp.zb_reg).map(|(a, b)| a - b).collect();

    // Base surfaces on the core at 407 m (384x384), 204 m (768x768), and 102 m (1536x1536)
    let b_407 = downsample_box(&inp.b_loc, LW, LH, 4);
    let b_204 = downsample_box(&inp.b_loc, LW, LH, 2);

    // Resample K2 drivers onto 407 m (384x384) and 204 m (768x768)
    let u_reg_f64: Vec<f64> = inp.uplift_reg.iter().map(|&v| f64::from(v)).collect();
    let rw_reg_f64: Vec<f64> = inp.runoff_w_reg.iter().map(|&v| f64::from(v)).collect();

    let k_407 = resample_grid_catmull(&inp.k_reg, RW, RH, 384, 384, 0.5, MARGIN as f64, MARGIN as f64);
    let u_407: Vec<f32> = resample_grid_catmull(&u_reg_f64, RW, RH, 384, 384, 0.5, MARGIN as f64, MARGIN as f64)
        .into_iter()
        .map(|v| v.max(0.0) as f32)
        .collect();
    let rw_407: Vec<f32> = resample_grid_catmull(&rw_reg_f64, RW, RH, 384, 384, 0.5, MARGIN as f64, MARGIN as f64)
        .into_iter()
        .map(|v| v.max(0.05) as f32)
        .collect();

    // Level 1 (407 m, 384x384): starts from B_407 + C1(dR0), runs 2 rounds (6 steps)
    let dr0_407 = resample_grid_catmull(&dr0, RW, RH, 384, 384, 0.5, MARGIN as f64, MARGIN as f64);
    let mut z1: Vec<f64> = b_407.iter().zip(&dr0_407).map(|(b, d)| b + d).collect();
    let dx_407 = DX_REG / 2.0;
    let _ = solve_grid_mfd_iso(
        &mut z1,
        384,
        384,
        dx_407,
        Some(&k_407),
        Some(&u_407),
        Some(&rw_407),
        2,
        3,
        K_DT * 0.65,
        1.35,
        0.0,
        false,
        0.09,
        24.0 * dx_407 * dx_407,
        300.0,
    );
    let dr1: Vec<f64> = z1.iter().zip(&b_407).map(|(a, b)| a - b).collect();

    // Level 2 (204 m, 768x768): starts from B_204 + C1(dR1), runs 2 rounds (4 steps)
    let k_204 = resample_grid_catmull(&inp.k_reg, RW, RH, 768, 768, 0.25, MARGIN as f64, MARGIN as f64);
    let u_204: Vec<f32> = resample_grid_catmull(&u_reg_f64, RW, RH, 768, 768, 0.25, MARGIN as f64, MARGIN as f64)
        .into_iter()
        .map(|v| v.max(0.0) as f32)
        .collect();
    let rw_204: Vec<f32> = resample_grid_catmull(&rw_reg_f64, RW, RH, 768, 768, 0.25, MARGIN as f64, MARGIN as f64)
        .into_iter()
        .map(|v| v.max(0.05) as f32)
        .collect();
    let dr1_204 = resample_grid_catmull(&dr1, 384, 384, 768, 768, 0.5, 0.0, 0.0);
    let mut z2: Vec<f64> = b_204.iter().zip(&dr1_204).map(|(b, d)| b + d).collect();
    let dx_204 = DX_REG / 4.0;
    let _ = solve_grid_mfd_iso(
        &mut z2,
        768,
        768,
        dx_204,
        Some(&k_204),
        Some(&u_204),
        Some(&rw_204),
        2,
        2,
        K_DT * 0.45,
        1.35,
        0.0,
        false,
        0.07,
        28.0 * dx_204 * dx_204,
        150.0,
    );
    let dr2: Vec<f64> = z2.iter().zip(&b_204).map(|(a, b)| a - b).collect();

    // Level 3 (102 m, 1536x1536): starts from B_102 + C1(dR2), runs 1 fine round + thermal + deposit
    let dr2_102 = resample_grid_catmull(&dr2, 768, 768, LW, LH, 0.5, 0.0, 0.0);
    let s2_loc: Vec<f64> = inp.b_loc.iter().zip(&dr2_102).map(|(b, d)| b + d).collect();
    let mut z3 = s2_loc.clone();
    let _ = solve_grid_mfd_iso(
        &mut z3,
        LW,
        LH,
        DX_LOC,
        None,
        None,
        None,
        1,
        4,
        K_DT * 0.55,
        1.35,
        250.0 * DX_LOC * DX_LOC,
        true,
        0.04,
        30.0 * DX_LOC * DX_LOC,
        100.0,
    );
    let g = Grid::new(LW, LH, DX_LOC);
    let th = ThermalParams {
        sea_level: 0.0,
        passes: 140,
        k: 1.0 / 8.0,
        ..ThermalParams::default()
    };
    let _ = thermal(&g, &mut z3, &th, threads);
    let _ = deposit_on_own_route(
        &g,
        &mut z3,
        &s2_loc,
        EPS,
        SEED,
        &DepositParams {
            kc: Kc::Uniform(1.0e5),
            zeta: 0.5,
            sea_level: 0.0,
        },
    );
    spread_pits(&g, &mut z3, 0.0, 0.5, 16);

    // Return (z0_reg for basin metric, s2_loc as pre-102m stage, z3 as final)
    (z0, s2_loc, z3)
}

// =========================================================================
// APPROACH 3B (PIPELINE-BREAKING): CONTINUOUS-ANGLE HYDRAULIC PARTICLE EROSION
// (Beyer/Lague-style inertia-guided droplets with radial brushes over smooth regional base)
// =========================================================================

fn run_p3b_hydraulic_particles(inp: &CachedInputs, threads: usize) -> (Vec<f64>, Vec<f64>, Vec<f64>) {
    // Stage 1: Smooth regional base with 1 gentle breach/uplift pass (no heavy D8 carving) so macro basins drain
    let mut z0 = inp.zb_reg.clone();
    let _ = solve_grid_mfd_iso(
        &mut z0,
        RW,
        RH,
        DX_REG,
        Some(&inp.k_reg),
        Some(&inp.uplift_reg),
        Some(&inp.runoff_w_reg),
        1,
        4,
        K_DT * 0.5,
        1.35,
        0.0,
        false,
        0.14,
        25.0 * DX_REG * DX_REG,
        500.0,
    );
    let dr0: Vec<f64> = z0.iter().zip(&inp.zb_reg).map(|(a, b)| a - b).collect();
    let s0_loc: Vec<f64> = inp
        .b_loc
        .iter()
        .zip(upsample_reg_delta_to_loc(&dr0))
        .map(|(b, d)| b + d)
        .collect();

    // Stage 2: Continuous-coordinate hydraulic droplets at 204 m (768x768) for valley carving, then 102 m (1536x1536) for gullies!
    let mut z_204 = downsample_box(&s0_loc, LW, LH, 2);
    let run_droplets = |z: &mut [f64], w: usize, h: usize, dx: f64, num_drops: usize, brush_r: i64, erode_rate: f64, dep_rate: f64, cap_k: f64, seed_salt: u64| {
        // Precompute radial cone brush weights
        let mut brush: Vec<(i64, i64, f64)> = Vec::new();
        let mut w_sum = 0.0;
        let rf = brush_r as f64 + 0.5;
        for dy in -brush_r..=brush_r {
            for dx_i in -brush_r..=brush_r {
                let d = ((dx_i * dx_i + dy * dy) as f64).sqrt();
                if d < rf {
                    let wt = 1.0 - d / rf;
                    brush.push((dx_i, dy, wt));
                    w_sum += wt;
                }
            }
        }
        for b in &mut brush {
            b.2 /= w_sum;
        }

        let inertia = 0.28;
        let evap = 0.012;
        let min_slope = 0.004;
        let max_steps = 110usize;
        let gravity = 4.0;

        for drop in 0..num_drops {
            let mut px = 4.0 + hash_unit(seed_salt, drop as u64, 1) * (w as f64 - 9.0);
            let mut py = 4.0 + hash_unit(seed_salt, drop as u64, 2) * (h as f64 - 9.0);
            let mut dir_x = 0.0f64;
            let mut dir_y = 0.0f64;
            let mut speed = 1.0f64;
            let mut water = 1.0f64;
            let mut sediment = 0.0f64;

            for _step in 0..max_steps {
                let ix = px.floor() as usize;
                let iy = py.floor() as usize;
                if ix < 2 || iy < 2 || ix >= w - 3 || iy >= h - 3 {
                    break;
                }
                let fx = px - ix as f64;
                let fy = py - iy as f64;
                let z00 = z[iy * w + ix];
                let z10 = z[iy * w + ix + 1];
                let z01 = z[(iy + 1) * w + ix];
                let z11 = z[(iy + 1) * w + ix + 1];
                let height_old = z00 * (1.0 - fx) * (1.0 - fy)
                    + z10 * fx * (1.0 - fy)
                    + z01 * (1.0 - fx) * fy
                    + z11 * fx * fy;
                if height_old <= 0.0 {
                    break;
                }
                // Continuous bilinear gradient (angle-free!)
                let gx = (z10 - z00) * (1.0 - fy) + (z11 - z01) * fy;
                let gy = (z01 - z00) * (1.0 - fx) + (z11 - z10) * fx;

                dir_x = dir_x * inertia - gx * (1.0 - inertia);
                dir_y = dir_y * inertia - gy * (1.0 - inertia);
                let len = dir_x.hypot(dir_y);
                if len < 1e-9 {
                    let ang = hash_unit(seed_salt, drop as u64, _step as u64 + 100) * std::f64::consts::TAU;
                    dir_x = ang.cos();
                    dir_y = ang.sin();
                } else {
                    dir_x /= len;
                    dir_y /= len;
                }

                let nx = px + dir_x;
                let ny = py + dir_y;
                if nx < 2.0 || ny < 2.0 || nx >= (w - 3) as f64 || ny >= (h - 3) as f64 {
                    break;
                }
                let height_new = sample_bilinear(z, w, h, nx, ny);
                let delta_h = height_new - height_old;
                let slope = (-delta_h / dx).max(min_slope);
                let capacity = slope * speed * water * cap_k;

                if sediment > capacity || delta_h > 0.0 {
                    let dep = if delta_h > 0.0 {
                        delta_h.min(sediment)
                    } else {
                        (sediment - capacity) * dep_rate
                    };
                    sediment -= dep;
                    // Bilinear deposition
                    z[iy * w + ix] += dep * (1.0 - fx) * (1.0 - fy);
                    z[iy * w + ix + 1] += dep * fx * (1.0 - fy);
                    z[(iy + 1) * w + ix] += dep * (1.0 - fx) * fy;
                    z[(iy + 1) * w + ix + 1] += dep * fx * fy;
                } else {
                    let erode = ((capacity - sediment) * erode_rate).min(-delta_h * 0.85).min(40.0);
                    let mut actual = 0.0;
                    for &(bdx, bdy, bw) in &brush {
                        let bx = ix as i64 + bdx;
                        let by = iy as i64 + bdy;
                        if bx >= 1 && by >= 1 && bx < (w - 1) as i64 && by < (h - 1) as i64 {
                            let idx = by as usize * w + bx as usize;
                            let take = (erode * bw).min((z[idx] - EPS).max(0.0));
                            z[idx] -= take;
                            actual += take;
                        }
                    }
                    sediment += actual;
                }

                speed = (speed * speed + (-delta_h / dx * 100.0).max(-0.5) * gravity).max(0.2).sqrt().min(12.0);
                water *= 1.0 - evap;
                px = nx;
                py = ny;
                if water < 0.05 {
                    break;
                }
            }
        }
    };

    // 400k droplets at 204 m (broad continuous valleys)
    run_droplets(&mut z_204, 768, 768, DX_REG / 4.0, 450_000, 3, 0.25, 0.25, 160.0, SEED ^ 0x1111);
    let b_204 = downsample_box(&inp.b_loc, LW, LH, 2);
    let dr_204: Vec<f64> = z_204.iter().zip(&b_204).map(|(a, b)| a - b).collect();
    let s_mid: Vec<f64> = inp
        .b_loc
        .iter()
        .zip(resample_grid_catmull(&dr_204, 768, 768, LW, LH, 0.5, 0.0, 0.0))
        .map(|(b, d)| b + d)
        .collect();

    // 600k droplets at 102 m (fine continuous gullies) + light thermal
    let mut z_fin = s_mid.clone();
    run_droplets(&mut z_fin, LW, LH, DX_LOC, 600_000, 2, 0.22, 0.22, 75.0, SEED ^ 0x2222);
    let g = Grid::new(LW, LH, DX_LOC);
    let th = ThermalParams {
        sea_level: 0.0,
        passes: 100,
        k: 1.0 / 8.0,
        ..ThermalParams::default()
    };
    let _ = thermal(&g, &mut z_fin, &th, threads);

    (z0, s_mid, z_fin)
}

// =========================================================================
// METRICS & RENDERING
// =========================================================================

#[derive(Clone, Debug)]
struct Metrics {
    name: String,
    time_s: f64,
    x8_s0: f64,
    x8_s0_cx: f64,
    x8_s0_cv: f64,
    x8_fin: f64,
    x8_fin_cx: f64,
    x8_fin_cv: f64,
    fft_814: f64,
    fft_102: f64,
    rms_814: f64,
    rms_102: f64,
    grad_ex_z: f64,
    grad_ex_dr: f64,
    r10_p50: f64,
    r10_p95: f64,
    r2_p50: f64,
    r2_p95: f64,
    basin_pct: f64,
    mean_fill_m: f64,
}

fn gradient_grid_excess(z: &[f64], w: usize, h: usize, dx: f64, min_slope: f64) -> f64 {
    let mut aligned = 0usize;
    let mut total = 0usize;
    let tol_deg = 7.5;
    for y in 4..h - 4 {
        for x in 4..w - 4 {
            let c = y * w + x;
            let gx = (z[c + 1] - z[c - 1]) / (2.0 * dx);
            let gy = (z[c + w] - z[c - w]) / (2.0 * dx);
            if gx.hypot(gy) < min_slope {
                continue;
            }
            total += 1;
            let ang = gy.atan2(gx).to_degrees().rem_euclid(45.0);
            if ang <= tol_deg || ang >= (45.0 - tol_deg) {
                aligned += 1;
            }
        }
    }
    if total == 0 {
        return 0.0;
    }
    (aligned as f64 / total as f64) / (2.0 * tol_deg / 45.0) - 1.0
}

fn basin_share_loc(z_loc: &[f64]) -> (f64, f64) {
    // Downsample to 384x384 (407 m) for consistent cross-method hydrologic basin check
    let z4 = downsample_box(z_loc, LW, LH, 4);
    let w = LW / 4;
    let h = LH / 4;
    let g = Grid::new(w, h, DX_LOC * 4.0);
    let outlet = g.outlets(&z4, 0.0);
    let filled = priority_flood_with(&g, &z4, &outlet, EPS, true);
    let mut land = 0usize;
    let mut pits = 0usize;
    let mut sum_d = 0.0;
    for y in 16..h - 16 {
        for x in 16..w - 16 {
            let c = y * w + x;
            if z4[c] > 0.0 {
                land += 1;
                let d = (filled[c] - z4[c]).max(0.0);
                sum_d += d;
                if d > 1.0 {
                    pits += 1;
                }
            }
        }
    }
    (100.0 * pits as f64 / land.max(1) as f64, sum_d / land.max(1) as f64)
}

fn compute_metrics(name: &str, time_s: f64, b_loc: &[f64], s0_loc: &[f64], fin_loc: &[f64]) -> Metrics {
    let pad = 32usize;
    let mask_s0: Vec<bool> = (0..LW * LH)
        .map(|k| {
            let (x, y) = (k % LW, k / LW);
            x >= pad && y >= pad && x < LW - pad && y < LH - pad && s0_loc[k] > 0.0
        })
        .collect();
    let mask_fin: Vec<bool> = (0..LW * LH)
        .map(|k| {
            let (x, y) = (k % LW, k / LW);
            x >= pad && y >= pad && x < LW - pad && y < LH - pad && fin_loc[k] > 0.0
        })
        .collect();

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

    let rbox = ReadBox {
        x0: pad,
        x1: LW - pad,
        y0: pad,
        y1: LH - pad,
    };
    let r10 = relief_percentiles(fin_loc, LW, LH, rbox, square_cells(10.0), 7);
    let r2 = relief_percentiles(fin_loc, LW, LH, rbox, square_cells(2.0), 7);
    let (basin_pct, mean_fill_m) = basin_share_loc(fin_loc);

    Metrics {
        name: name.to_string(),
        time_s,
        x8_s0,
        x8_s0_cx,
        x8_s0_cv,
        x8_fin,
        x8_fin_cx,
        x8_fin_cv,
        fft_814,
        fft_102,
        rms_814,
        rms_102,
        grad_ex_z,
        grad_ex_dr,
        r10_p50: r10.p50,
        r10_p95: r10.p95,
        r2_p50: r2.p50,
        r2_p95: r2.p95,
        basin_pct,
        mean_fill_m,
    }
}

fn print_metrics_header() {
    println!(
        "{:<16} | {:>5} | {:>19} | {:>19} | {:>13} | {:>11} | {:>13} | {:>15} | {:>12}",
        "Variant",
        "Time",
        "S0 X8 (cx / cv)",
        "Fin X8 (cx / cv)",
        "FFT 814 / 102",
        "RMS 814/102",
        "GradEx z / dR",
        "R10p50 / R2p50",
        "Basin% /fill"
    );
    println!("{}", "-".repeat(142));
}

fn print_metrics_row(m: &Metrics) {
    println!(
        "{:<16} | {:4.1}s | {:+.2} ({:+.2} / {:+.2}) | {:+.2} ({:+.2} / {:+.2}) | {:.3} / {:.3} | {:4.2} / {:4.2} | {:+.3} / {:+.3} | {:4.0}m / {:4.0}m | {:4.1}% / {:4.1}m",
        m.name,
        m.time_s,
        m.x8_s0,
        m.x8_s0_cx,
        m.x8_s0_cv,
        m.x8_fin,
        m.x8_fin_cx,
        m.x8_fin_cv,
        m.fft_814,
        m.fft_102,
        m.rms_814,
        m.rms_102,
        m.grad_ex_z,
        m.grad_ex_dr,
        m.r10_p50,
        m.r2_p50,
        m.basin_pct,
        m.mean_fill_m,
    );
}

fn hillshade_at(z: &[f64], w: usize, h: usize, x: usize, y: usize, dx: f64, az_deg: f64, alt_deg: f64, gain: f64) -> f64 {
    let xm = x.saturating_sub(1);
    let xp = (x + 1).min(w - 1);
    let ym = y.saturating_sub(1);
    let yp = (y + 1).min(h - 1);
    let dzdx = (z[y * w + xp] - z[y * w + xm]) / ((xp - xm) as f64 * dx);
    let dzdy = (z[yp * w + x] - z[ym * w + x]) / ((yp - ym) as f64 * dx);
    let nx = -dzdx;
    let ny = -dzdy;
    let nz = 1.0;
    let inv = 1.0 / (nx * nx + ny * ny + nz * nz).sqrt();
    let az = az_deg.to_radians();
    let alt = alt_deg.to_radians();
    let lx = az.sin() * alt.cos();
    let ly = -az.cos() * alt.cos();
    let lz = alt.sin();
    let dot = (nx * lx + ny * ly + nz * lz) * inv;
    (0.5 + gain * (dot - lz)).clamp(0.0, 1.0)
}

fn render_hs(z: &[f64], x0: usize, y0: usize, pw: usize, ph: usize, step: usize, gain: f64) -> Vec<[u8; 4]> {
    let mut out = vec![[0u8; 4]; pw * ph];
    for py in 0..ph {
        for px in 0..pw {
            let mut s = 0.0;
            let mut c = 0.0;
            for sy in 0..step {
                let yy = (y0 + py * step + sy).min(LH - 1);
                for sx in 0..step {
                    let xx = (x0 + px * step + sx).min(LW - 1);
                    s += hillshade_at(z, LW, LH, xx, yy, DX_LOC, 315.0, 10.0, gain);
                    c += 1.0;
                }
            }
            let g = (s / c * 255.0).clamp(0.0, 255.0) as u8;
            out[py * pw + px] = [g, g, g, 255];
        }
    }
    out
}

fn render_delta(a: &[f64], b: &[f64], x0: usize, y0: usize, pw: usize, ph: usize, step: usize, scale_m: f64) -> Vec<[u8; 4]> {
    let mut out = vec![[0u8; 4]; pw * ph];
    for py in 0..ph {
        for px in 0..pw {
            let mut s = 0.0;
            let mut c = 0.0;
            for sy in 0..step {
                let yy = (y0 + py * step + sy).min(LH - 1);
                for sx in 0..step {
                    let xx = (x0 + px * step + sx).min(LW - 1);
                    let idx = yy * LW + xx;
                    s += a[idx] - b[idx];
                    c += 1.0;
                }
            }
            let t = (s / c / scale_m).clamp(-1.0, 1.0);
            out[py * pw + px] = if t < 0.0 {
                let k = -t;
                [(240.0 * (1.0 - k) + 20.0 * k) as u8, (240.0 * (1.0 - k) + 70.0 * k) as u8, (240.0 * (1.0 - k) + 190.0 * k) as u8, 255]
            } else {
                let k = t;
                [(240.0 * (1.0 - k) + 205.0 * k) as u8, (240.0 * (1.0 - k) + 55.0 * k) as u8, (240.0 * (1.0 - k) + 35.0 * k) as u8, 255]
            };
        }
    }
    out
}

fn write_sheet(panels: &[(&str, Vec<[u8; 4]>)], pw: usize, ph: usize, cols: usize, path: &Path) {
    let rows = panels.len().div_ceil(cols);
    let pad = 8usize;
    let hdr = 18usize;
    let tw = cols * pw + (cols + 1) * pad;
    let th = rows * (ph + hdr) + (rows + 1) * pad;
    let mut data = vec![24u8; tw * th * 4];
    for p in data.chunks_exact_mut(4) {
        p[3] = 255;
    }
    let mut img = Rgba {
        width: tw as u32,
        height: th as u32,
        data,
    };
    for (idx, (title, pix)) in panels.iter().enumerate() {
        let col = idx % cols;
        let row = idx / cols;
        let ox = pad + col * (pw + pad);
        let oy = pad + row * (ph + hdr + pad);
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

fn render_variant_sheet(name: &str, b_loc: &[f64], s0_loc: &[f64], fin_loc: &[f64], out_dir: &Path) {
    // 4 panels:
    // 1. Pre-K7 Stage (S0) Overview 512x512 (step=3)
    // 2. Final Surface Overview 512x512 (step=3)
    // 3. Zoom A 1:1 (512x512 at x=80, y=80 — upper-left gentle slope / straight trunks & terraces)
    // 4. Zoom B 1:1 (512x512 at x=512, y=512 — center alpine ridges / 814m pyramids & 102m comb ribs)
    let p1 = render_hs(s0_loc, 0, 0, 512, 512, 3, 2.2);
    let p2 = render_hs(fin_loc, 0, 0, 512, 512, 3, 2.2);
    let p3 = render_hs(fin_loc, 80, 80, 512, 512, 1, 2.8);
    let p4 = render_hs(fin_loc, 512, 512, 512, 512, 1, 2.4);
    let p5 = render_delta(fin_loc, b_loc, 0, 0, 512, 512, 3, 250.0);
    let p6 = render_hs(s0_loc, 512, 512, 512, 512, 1, 2.4);
    let panels = [
        (&format!("{name} | STAGE 1 (S0/PRE-102M)") as &str, p1),
        (&format!("{name} | FINAL OVERVIEW"), p2),
        (&format!("{name} | DELTA FINAL - BASE B"), p5),
        (&format!("{name} | ZOOM A 1:1 (FLANK/TRUNKS)"), p3),
        (&format!("{name} | ZOOM B 1:1 (ALPINE FINAL)"), p4),
        (&format!("{name} | ZOOM B 1:1 (ALPINE S0)"), p6),
    ];
    write_sheet(&panels, 512, 512, 3, &out_dir.join(format!("c1_{name}.png")));
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let get = |k: &str| args.iter().position(|a| a == k).and_then(|i| args.get(i + 1)).cloned();
    let out_dir = PathBuf::from(get("--out").unwrap_or_else(|| "target/hydro_c1".into()));
    let cache_dir = PathBuf::from(get("--cache").unwrap_or_else(|| "target/hydro_lab_cache/r1h_alpine".into()));
    let threads: usize = get("--threads").and_then(|s| s.parse().ok()).unwrap_or(4);
    fs::create_dir_all(&out_dir).expect("mkdir out");

    let inp = load_inputs(&cache_dir);
    let mut results: Vec<Metrics> = Vec::new();
    let mut zoom_a_panels: Vec<(String, Vec<[u8; 4]>)> = Vec::new();
    let mut zoom_b_panels: Vec<(String, Vec<[u8; 4]>)> = Vec::new();

    println!("\n=== CYCLE 1 PROTOTYPE BENCHMARK (r1h_alpine, 1536x1536 local / 448x448 reg) ===");
    print_metrics_header();

    // --- B0_MAIN: Exact baseline K5 + K7 ---
    let t0 = Instant::now();
    let b0_zs = solve_k5_baseline(&inp, threads);
    let b0_dr: Vec<f64> = b0_zs.iter().zip(&inp.zb_reg).map(|(a, b)| a - b).collect();
    let b0_s0: Vec<f64> = inp.b_loc.iter().zip(upsample_reg_delta_to_loc(&b0_dr)).map(|(b, d)| b + d).collect();
    let b0_fin = run_k7_d8_prod(&b0_s0, threads);
    let b0_e3p = bspline_smooth_l(&inp.b_loc, &b0_fin, LW, LH);
    let dt_b0 = t0.elapsed().as_secs_f64();
    let m_b0 = compute_metrics("B0_MAIN_K7", dt_b0, &inp.b_loc, &b0_s0, &b0_fin);
    let m_e3p = compute_metrics("B0_MAIN_e3p", dt_b0, &inp.b_loc, &b0_s0, &b0_e3p);
    print_metrics_row(&m_b0);
    print_metrics_row(&m_e3p);
    render_variant_sheet("B0_MAIN", &inp.b_loc, &b0_s0, &b0_fin, &out_dir);
    zoom_a_panels.push(("B0_MAIN (K7 D8)".into(), render_hs(&b0_fin, 80, 80, 512, 512, 1, 2.8)));
    zoom_b_panels.push(("B0_MAIN (K7 D8)".into(), render_hs(&b0_fin, 512, 512, 512, 512, 1, 2.4)));
    results.push(m_b0);
    results.push(m_e3p);

    // --- P1a & P1b: In-Pipeline Receiver-Free MFD-Implicit + Isotropic 9-pt Mehrstellen Diffusion ---
    let t1 = Instant::now();
    let mut p1_zs = inp.zb_reg.clone();
    let _ = solve_grid_mfd_iso(
        &mut p1_zs,
        RW,
        RH,
        DX_REG,
        Some(&inp.k_reg),
        Some(&inp.uplift_reg),
        Some(&inp.runoff_w_reg),
        4,
        5,
        K_DT,
        1.35,
        0.0,
        false,
        0.10,
        18.0 * DX_REG * DX_REG,
        500.0,
    );
    let p1_dr: Vec<f64> = p1_zs.iter().zip(&inp.zb_reg).map(|(a, b)| a - b).collect();
    let p1_s0: Vec<f64> = inp.b_loc.iter().zip(upsample_reg_delta_to_loc(&p1_dr)).map(|(b, d)| b + d).collect();
    let t_p1a_k7 = Instant::now();
    let p1a_fin = run_k7_d8_prod(&p1_s0, threads);
    let dt_p1a = t1.elapsed().as_secs_f64();
    let m_p1a = compute_metrics("P1a_MFD_K5only", dt_p1a, &inp.b_loc, &p1_s0, &p1a_fin);
    print_metrics_row(&m_p1a);
    let _ = t_p1a_k7;

    let t_p1b = Instant::now();
    let p1b_fin = run_k7_mfd_iso(&p1_s0, threads);
    let dt_p1b = (dt_p1a - t_p1a_k7.elapsed().as_secs_f64()).max(0.1) + t_p1b.elapsed().as_secs_f64();
    let m_p1b = compute_metrics("P1b_MFD_FULL", dt_p1b, &inp.b_loc, &p1_s0, &p1b_fin);
    print_metrics_row(&m_p1b);
    render_variant_sheet("P1b_MFD_FULL", &inp.b_loc, &p1_s0, &p1b_fin, &out_dir);
    zoom_a_panels.push(("P1b_MFD_FULL (IN-PIPE)".into(), render_hs(&p1b_fin, 80, 80, 512, 512, 1, 2.8)));
    zoom_b_panels.push(("P1b_MFD_FULL (IN-PIPE)".into(), render_hs(&p1b_fin, 512, 512, 512, 512, 1, 2.4)));
    results.push(m_p1a);
    results.push(m_p1b);

    // --- P2a & P2b: Pipeline-Breaking Deterministic Blue-Noise Voronoi-Delaunay Graph ---
    let t_vg = Instant::now();
    let vg = build_voronoi_graph(RW, RH, DX_REG, SEED, 1);
    let dt_vg = t_vg.elapsed().as_secs_f64();

    // P2a: Steepest edge on Voronoi + FV diffusion
    let t2a = Instant::now();
    let (_p2a_z, p2a_dr_site) = solve_k5_voronoi(&vg, &inp, false, 0.14);
    let p2a_dr_loc = reconstruct_voronoi_to_loc(&vg, &p2a_dr_site, 2.1, threads);
    let p2a_s0: Vec<f64> = inp.b_loc.iter().zip(&p2a_dr_loc).map(|(b, d)| b + d).collect();
    let p2a_fin = run_k7_mfd_iso(&p2a_s0, threads);
    let dt_p2a = dt_vg + t2a.elapsed().as_secs_f64();
    let m_p2a = compute_metrics("P2a_VORO_STEEP", dt_p2a, &inp.b_loc, &p2a_s0, &p2a_fin);
    print_metrics_row(&m_p2a);
    results.push(m_p2a);

    // P2b: MFD-Implicit on Voronoi + FV Voronoi diffusion + Wendland C2 MLS -> L + Receiver-Free K7
    let t2b = Instant::now();
    let (p2b_z, p2b_dr_site) = solve_k5_voronoi(&vg, &inp, true, 0.14);
    let p2b_dr_loc = reconstruct_voronoi_to_loc(&vg, &p2b_dr_site, 2.1, threads);
    let p2b_s0: Vec<f64> = inp.b_loc.iter().zip(&p2b_dr_loc).map(|(b, d)| b + d).collect();
    let p2b_fin = run_k7_mfd_iso(&p2b_s0, threads);
    let dt_p2b = dt_vg + t2b.elapsed().as_secs_f64();
    let _ = reconstruct_voronoi_to_reg(&vg, &p2b_z, 2.1);
    let m_p2b = compute_metrics("P2b_VORO_MFD", dt_p2b, &inp.b_loc, &p2b_s0, &p2b_fin);
    print_metrics_row(&m_p2b);
    render_variant_sheet("P2b_VORO_MFD", &inp.b_loc, &p2b_s0, &p2b_fin, &out_dir);
    zoom_a_panels.push(("P2b_VORO_MFD (VORONOI)".into(), render_hs(&p2b_fin, 80, 80, 512, 512, 1, 2.8)));
    zoom_b_panels.push(("P2b_VORO_MFD (VORONOI)".into(), render_hs(&p2b_fin, 512, 512, 512, 512, 1, 2.4)));
    results.push(m_p2b);

    // --- P3a: 4-Level Cascaded Multigrid Pyramid (814m -> 407m -> 204m -> 102m) ---
    let t3a = Instant::now();
    let (_p3a_z0, p3a_s2, p3a_fin) = run_p3a_cascade_4level(&inp, threads);
    let dt_p3a = t3a.elapsed().as_secs_f64();
    let m_p3a = compute_metrics("P3a_CASCADE_4L", dt_p3a, &inp.b_loc, &p3a_s2, &p3a_fin);
    print_metrics_row(&m_p3a);
    render_variant_sheet("P3a_CASCADE_4L", &inp.b_loc, &p3a_s2, &p3a_fin, &out_dir);
    zoom_a_panels.push(("P3a_CASCADE_4L (MULTIGRID)".into(), render_hs(&p3a_fin, 80, 80, 512, 512, 1, 2.8)));
    zoom_b_panels.push(("P3a_CASCADE_4L (MULTIGRID)".into(), render_hs(&p3a_fin, 512, 512, 512, 512, 1, 2.4)));
    results.push(m_p3a);

    // --- P3b: Continuous-Angle Velocity-Advected Hydraulic Particle Erosion ---
    let t3b = Instant::now();
    let (_p3b_z0, p3b_mid, p3b_fin) = run_p3b_hydraulic_particles(&inp, threads);
    let dt_p3b = t3b.elapsed().as_secs_f64();
    let m_p3b = compute_metrics("P3b_HYDRAULIC", dt_p3b, &inp.b_loc, &p3b_mid, &p3b_fin);
    print_metrics_row(&m_p3b);
    render_variant_sheet("P3b_HYDRAULIC", &inp.b_loc, &p3b_mid, &p3b_fin, &out_dir);
    zoom_a_panels.push(("P3b_HYDRAULIC (DROPLETS)".into(), render_hs(&p3b_fin, 80, 80, 512, 512, 1, 2.8)));
    zoom_b_panels.push(("P3b_HYDRAULIC (DROPLETS)".into(), render_hs(&p3b_fin, 512, 512, 512, 512, 1, 2.4)));
    results.push(m_p3b);

    // Add Base B as 6th panel in comparison grids for crisp 3x2 layout
    zoom_a_panels.push(("BASE B (NO EROSION)".into(), render_hs(&inp.b_loc, 80, 80, 512, 512, 1, 2.8)));
    zoom_b_panels.push(("BASE B (NO EROSION)".into(), render_hs(&inp.b_loc, 512, 512, 512, 512, 1, 2.4)));

    let za_refs: Vec<(&str, Vec<[u8; 4]>)> = zoom_a_panels.iter().map(|(s, v)| (s.as_str(), v.clone())).collect();
    let zb_refs: Vec<(&str, Vec<[u8; 4]>)> = zoom_b_panels.iter().map(|(s, v)| (s.as_str(), v.clone())).collect();
    write_sheet(&za_refs, 512, 512, 3, &out_dir.join("c1_compare_zoomA_flank.png"));
    write_sheet(&zb_refs, 512, 512, 3, &out_dir.join("c1_compare_zoomB_alpine.png"));
    println!("\nWrote Cycle 1 per-stage sheets and side-by-side comparisons to {}", out_dir.display());
    println!("Voronoi graph build time alone: {:.2}s ({} sites, {} directed edges)", dt_vg, RW * RH, vg.nbr.len());
    let _ = results.len();
}
