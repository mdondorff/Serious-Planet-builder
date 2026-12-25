//! Continental-Scale River-Graph + Voronoi Erosion Prototype (`hydro_rg`).
//!
//! Tests 5 architectural modes across Challenges C1 (drainage capture / drift),
//! C2 (post-K5 output cannot drive K5 erosion), and C3 (naive pre-K5 input ignores erosion physics)
//! on a real 5,000 km Seed-14 continent (`Face 2`) PLUS a 4x regional Voronoi zoom (`1,250 km`)
//! over the continental divide & cordillera gorge:
//!
//!   - M0_BASELINE:       Unedited Voronoi K5 -> extracted continuous vector River Graph (RG0)
//!   - M1_POST_K5:        River Graph as K5 OUTPUT only (post-K5 edit + trench carve) -> exposes C2
//!   - M2_NAIVE_PRIMER:   Naive hard primer drawn on raw K3 Base into K5 -> exposes C3 + C1a/C1b
//!   - M3a_SOFT_PRIMER:   Erosion-informed least-cost soft primer into K5 (free capture) -> solves C2/C3, harnesses C1b
//!   - M3b_SCOPED_PRIMER: Same soft primer + protected rival-basin lock (Basin #3 North) -> controls C1a!

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, HashSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use planet_cache::global_store::class_inputs;
use planet_cache::regions_file::SEED_WORLD_RADIUS_M;
use planet_core::cube::{face_to_direction, TangentWarp};
use planet_core::Face;
use planet_generators::dump::Rgba;
use planet_generators::preview::put_text;
use planet_generators::runoff::{discharge_weight, k5_erodibility, runoff_mm, K5_K_EXPONENT};
use planet_world_def::WorldDefinition;

const SEED: u64 = 14;
fn data_dir() -> PathBuf {
    env::var("HYDRO_DATA_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("./hydro_out"))
}
const UPLIFT_TAPER_M: f64 = 40.0;
const EPS: f64 = 1e-3;

// Continental window on Face(2) (+Y): ~5,004 km x 5,004 km (512 x 512 Voronoi sites, dx ~ 9.77 km)
const CW: usize = 512;
const CH: usize = 512;
const S0: f64 = -0.62;
const S1: f64 = 0.38;
const T0: f64 = -0.92;
const T1: f64 = 0.08;

// 4x Regional Zoom window over the Cordillera Gorge & Basin Capture Junction:
// Continental pixels x in [156..284], y in [116..244] (128x128 cont -> 512x512 zoom, ~1,251 km, dx ~ 2.44 km)
const ZW: usize = 512;
const ZH: usize = 512;
const ZX0: usize = 156;
const ZY0: usize = 116;
const ZSPAN: usize = 128;

// Author's continental-scale edit waypoints (in continental 0..512 pixel coords):
//   P0 (372, 118): NE highland plateau (currently inside North-draining Basin #3!)
//   P1 (286, 184): Central piedmont trunk (currently upper trunk of SE-draining Basin #1, 1.29M km2!)
//   P2 (176, 208): NW Ocean bay directly across the Andean cordillera continental divide!
const WAYPOINTS: [(f64, f64); 3] = [(372.0, 118.0), (286.0, 184.0), (176.0, 208.0)];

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
    let h = splitmix64(
        seed ^ a.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ b.wrapping_mul(0xc2b2_ae3d_27d4_eb4f),
    );
    (h >> 11) as f64 / (1u64 << 53) as f64
}

fn write_f64_vec(path: &Path, v: &[f64]) {
    let mut b = Vec::with_capacity(v.len() * 8);
    for &x in v { b.extend_from_slice(&x.to_le_bytes()); }
    fs::write(path, b).expect("write f64");
}

fn read_f64_vec(path: &Path) -> Vec<f64> {
    fs::read(path)
        .expect("read f64")
        .chunks_exact(8)
        .map(|c| f64::from_le_bytes(c.try_into().unwrap()))
        .collect()
}

// =========================================================================
// DETERMINISTIC BLUE-NOISE VORONOI-DELAUNAY GRAPH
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
    dx: f64,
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
    if m < 3 { return Vec::new(); }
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
                out.push(PolyVert { x: a.x + t * (b.x - a.x), y: a.y + t * (b.y - a.y), owner: q_id });
            }
        } else if inb {
            let t = da / (da - db);
            out.push(PolyVert { x: a.x + t * (b.x - a.x), y: a.y + t * (b.y - a.y), owner: a.owner });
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
        if nj < 0 || nj >= h as i64 { continue; }
        for di in -2..=2 {
            if di == 0 && dj == 0 { continue; }
            let ni = ii + di;
            if ni < 0 || ni >= w as i64 { continue; }
            let q = nj as usize * w + ni as usize;
            let (xq, yq) = (px[q], py[q]);
            poly = clip_half_plane(&poly, 0.5 * (x0 + xq), 0.5 * (y0 + yq), xq - x0, yq - y0, q as i32);
            if poly.len() < 3 { return poly; }
        }
    }
    poly
}

fn build_voronoi(w: usize, h: usize, dx: f64, seed: u64, lloyd_passes: usize, threads: usize) -> VoronoiGraph {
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
        let (px_r, py_r) = (&px, &py);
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
                                nx.push(px_r[p]);
                                ny.push(py_r[p]);
                                continue;
                            }
                            let poly = voronoi_cell_poly(px_r, py_r, w, h, i, j);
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
                                    nx.push((px_r[p] + 0.45 * (c_x - px_r[p])).clamp(i as f64 + 0.06, i as f64 + 0.94));
                                    ny.push((py_r[p] + 0.45 * (c_y - py_r[p])).clamp(j as f64 + 0.06, j as f64 + 0.94));
                                    continue;
                                }
                            }
                            nx.push(px_r[p]);
                            ny.push(py_r[p]);
                        }
                    }
                    (nx, ny)
                }));
            }
            hs.into_iter().map(|h| h.join().unwrap()).collect()
        });
        px.clear();
        py.clear();
        for (cx, cy) in chunks { px.extend(cx); py.extend(cy); }
    }

    let rows = h.div_ceil(threads.max(1));
    let (px_r, py_r) = (&px, &py);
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
                        let poly = voronoi_cell_poly(px_r, py_r, w, h, i, j);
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
                                    let dm = (px_r[q] - px_r[p]).hypot(py_r[q] - py_r[p]) * dx;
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
        for d in degs { head.push(*head.last().unwrap() + d as usize); }
        nbr.extend(nb);
        dist_m.extend(dm);
        edge_len_m.extend(el);
    }
    VoronoiGraph { w, h, dx, px, py, area_m2, head, nbr, dist_m, edge_len_m }
}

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
        if j < 0 || j >= vg.h as i64 { continue; }
        for di in -rc..=rc {
            let i = ci + di;
            if i < 0 || i >= vg.w as i64 { continue; }
            let p = j as usize * vg.w + i as usize;
            let dx = vg.px[p] - x;
            let dy = vg.py[p] - y;
            let dist = dx.hypot(dy);
            if dist >= radius { continue; }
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
            s00 += w; s01 += w * dx; s02 += w * dy;
            s11 += w * dx * dx; s12 += w * dx * dy; s22 += w * dy * dy;
            b0 += w * v; b1 += w * dx * v; b2 += w * dy * v;
        }
    }
    if w_s <= 0.0 { return 0.0; }
    let det = s00 * (s11 * s22 - s12 * s12) - s01 * (s01 * s22 - s12 * s02) + s02 * (s01 * s12 - s11 * s02);
    let est = if det.abs() > 1e-10 {
        (b0 * (s11 * s22 - s12 * s12) - s01 * (b1 * s22 - s12 * b2) + s02 * (b1 * s12 - s11 * b2)) / det
    } else {
        v_s / w_s
    };
    if v_lo <= v_hi { est.clamp(v_lo, v_hi) } else { est }
}

// =========================================================================
// CACHED FIELD SAMPLING (CONTINENT + 4X REGIONAL ZOOM)
// =========================================================================

struct DomainFields {
    zb: Vec<f64>,
    k: Vec<f64>,
    u: Vec<f64>,
    rw: Vec<f64>,
    outlet: Vec<bool>,
}

fn load_or_sample_domain(
    name: &str,
    vg: &VoronoiGraph,
    s0: f64,
    s1: f64,
    t0: f64,
    t1: f64,
    threads: usize,
) -> DomainFields {
    let dir = data_dir().join("scratch/hydro_cache").join(name);
    let n = vg.w * vg.h;
    let (zb, k, u, rw) = if dir.join("rw.f64").exists() {
        (
            read_f64_vec(&dir.join("zb.f64")),
            read_f64_vec(&dir.join("k.f64")),
            read_f64_vec(&dir.join("u.f64")),
            read_f64_vec(&dir.join("rw.f64")),
        )
    } else {
        fs::create_dir_all(&dir).unwrap();
        let ts = Instant::now();
        let def = WorldDefinition::single_planet(SEED_WORLD_RADIUS_M, SEED);
        let inputs = class_inputs(&def, SEED, threads);
        inputs.lithology();
        let orography = inputs.orography();
        let mut zb = vec![0.0; n];
        let mut k = vec![0.0; n];
        let mut u = vec![0.0; n];
        let mut rw = vec![0.0; n];
        let rows = vg.h.div_ceil(threads);
        std::thread::scope(|sc| {
            let (px_r, py_r, inp_r, oro_r) = (&vg.px, &vg.py, &inputs, &orography);
            let mut hs = Vec::new();
            for ti in 0..threads {
                let y0 = (ti * rows).min(vg.h);
                let y1 = ((ti + 1) * rows).min(vg.h);
                hs.push(sc.spawn(move || {
                    let cnt = (y1 - y0) * vg.w;
                    let (mut zc, mut kc, mut uc, mut rwc) = (
                        Vec::with_capacity(cnt), Vec::with_capacity(cnt),
                        Vec::with_capacity(cnt), Vec::with_capacity(cnt),
                    );
                    for j in y0..y1 {
                        for i in 0..vg.w {
                            let p = j * vg.w + i;
                            let s = s0 + (px_r[p] / vg.w as f64) * (s1 - s0);
                            let tf = t1 - (py_r[p] / vg.h as f64) * (t1 - t0);
                            let d = face_to_direction(&TangentWarp, Face(2), s, tf);
                            let zv = inp_r.base(d);
                            let rk = inp_r.carve_factor(d) * inp_r.climate_k(d, zv).k;
                            zc.push(zv);
                            kc.push(k5_erodibility(rk, K5_K_EXPONENT));
                            uc.push(inp_r.uplift_at(d));
                            rwc.push(discharge_weight(runoff_mm(oro_r.precipitation_mm(d), oro_r.temperature_c(d))));
                        }
                    }
                    (zc, kc, uc, rwc)
                }));
            }
            let mut off = 0;
            for hnd in hs {
                let (zc, kc, uc, rwc) = hnd.join().unwrap();
                let len = zc.len();
                zb[off..off + len].copy_from_slice(&zc);
                k[off..off + len].copy_from_slice(&kc);
                u[off..off + len].copy_from_slice(&uc);
                rw[off..off + len].copy_from_slice(&rwc);
                off += len;
            }
        });
        write_f64_vec(&dir.join("zb.f64"), &zb);
        write_f64_vec(&dir.join("k.f64"), &k);
        write_f64_vec(&dir.join("u.f64"), &u);
        write_f64_vec(&dir.join("rw.f64"), &rw);
        println!("[cache] sampled & saved {} ({}x{}) in {:.1}s", name, vg.w, vg.h, ts.elapsed().as_secs_f64());
        (zb, k, u, rw)
    };
    let mut outlet = vec![false; n];
    for j in 0..vg.h {
        for i in 0..vg.w {
            let p = j * vg.w + i;
            if zb[p] <= 0.0 || i == 0 || j == 0 || i + 1 == vg.w || j + 1 == vg.h {
                outlet[p] = true;
            }
        }
    }
    DomainFields { zb, k, u, rw, outlet }
}

// =========================================================================
// HYDROLOGY & VECTOR RIVER GRAPH EXTRACTION
// =========================================================================

fn voro_priority_flood(vg: &VoronoiGraph, z: &[f64], outlet: &[bool], eps: f64) -> Vec<f64> {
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
            if seen[q] { continue; }
            seen[q] = true;
            filled[q] = z[q].max(filled[p] + eps);
            heap.push(Reverse((key(filled[q]), q as u32)));
        }
    }
    filled
}

struct HydroGraph {
    z: Vec<f64>,
    steepest: Vec<u32>,
    area_d8: Vec<f64>,
    area_mfd: Vec<f64>,
    basin_outlet: Vec<u32>,
    strahler: Vec<u8>,
    reach_count: usize,
    node_count: usize,
}

fn extract_river_graph(vg: &VoronoiGraph, z: &[f64], rw: &[f64], outlet: &[bool], chan_cells: f64) -> HydroGraph {
    let n = z.len();
    let filled = voro_priority_flood(vg, z, outlet, EPS);
    let mut asc: Vec<u32> = (0..n as u32).collect();
    asc.sort_unstable_by(|&a, &b| filled[a as usize].total_cmp(&filled[b as usize]).then(a.cmp(&b)));

    let mut steepest = vec![u32::MAX; n];
    let mut area_d8 = vec![0.0; n];
    let mut area_mfd = vec![0.0; n];
    for p in 0..n {
        let a0 = if outlet[p] { 0.0 } else { vg.area_m2[p] * rw[p] };
        area_d8[p] = a0;
        area_mfd[p] = a0;
    }

    let mut edge_w = vec![0.0f32; vg.nbr.len()];
    for p in 0..n {
        if outlet[p] { continue; }
        let fp = filled[p];
        let (mut best_s, mut best_q, mut sum_w) = (0.0, u32::MAX, 0.0);
        for ei in vg.head[p]..vg.head[p + 1] {
            let q = vg.nbr[ei] as usize;
            let drop = fp - filled[q];
            if drop > 0.0 {
                let s = drop / f64::from(vg.dist_m[ei]);
                let wq = f64::from(vg.edge_len_m[ei]) * s.powf(1.25);
                edge_w[ei] = wq as f32;
                sum_w += wq;
                if s > best_s { best_s = s; best_q = q as u32; }
            }
        }
        steepest[p] = best_q;
        if sum_w > 0.0 {
            let inv = (1.0 / sum_w) as f32;
            for ei in vg.head[p]..vg.head[p + 1] { edge_w[ei] *= inv; }
        }
    }

    for &p_u32 in asc.iter().rev() {
        let p = p_u32 as usize;
        if outlet[p] { continue; }
        if steepest[p] != u32::MAX { area_d8[steepest[p] as usize] += area_d8[p]; }
        let ap = area_mfd[p];
        for ei in vg.head[p]..vg.head[p + 1] {
            let wq = f64::from(edge_w[ei]);
            if wq > 0.0 { area_mfd[vg.nbr[ei] as usize] += ap * wq; }
        }
    }

    let mut basin_outlet = vec![u32::MAX; n];
    for &p_u32 in &asc {
        let p = p_u32 as usize;
        if outlet[p] {
            basin_outlet[p] = p as u32;
        } else if steepest[p] != u32::MAX {
            basin_outlet[p] = basin_outlet[steepest[p] as usize];
        }
    }

    let chan_thresh = chan_cells * vg.dx * vg.dx;
    let mut strahler = vec![0u8; n];
    let mut max_in = vec![0u8; n];
    let mut cnt_max = vec![0u8; n];
    let mut in_deg = vec![0u8; n];
    for &p_u32 in asc.iter().rev() {
        let p = p_u32 as usize;
        if outlet[p] || area_d8[p] < chan_thresh { continue; }
        let ord = if max_in[p] == 0 {
            1
        } else if cnt_max[p] >= 2 {
            max_in[p].saturating_add(1)
        } else {
            max_in[p]
        };
        strahler[p] = ord;
        let rec = steepest[p];
        if rec != u32::MAX {
            let r = rec as usize;
            in_deg[r] = in_deg[r].saturating_add(1);
            if ord > max_in[r] {
                max_in[r] = ord;
                cnt_max[r] = 1;
            } else if ord == max_in[r] {
                cnt_max[r] = cnt_max[r].saturating_add(1);
            }
        }
    }

    // Count canonical vector River Graph nodes (sources + confluences + outlets) and reaches
    let mut node_count = 0usize;
    let mut reach_count = 0usize;
    for p in 0..n {
        if strahler[p] > 0 {
            if in_deg[p] == 0 { node_count += 1; reach_count += 1; } // Source starts a reach
            else if in_deg[p] >= 2 { node_count += 1; reach_count += 1; } // Confluence starts a reach
        } else if outlet[p] && in_deg[p] > 0 {
            node_count += 1; // OutletSea
        }
    }

    HydroGraph { z: z.to_vec(), steepest, area_d8, area_mfd, basin_outlet, strahler, reach_count, node_count }
}

// =========================================================================
// PRIMER PATH ROUTERS (NAIVE STRAIGHT vs EROSION-INFORMED LEAST-COST)
// =========================================================================

fn nearest_site(vg: &VoronoiGraph, x: f64, y: f64) -> usize {
    let ci = (x.round() as i64).clamp(0, vg.w as i64 - 1);
    let cj = (y.round() as i64).clamp(0, vg.h as i64 - 1);
    let mut best = (cj as usize) * vg.w + (ci as usize);
    let mut best_d2 = f64::INFINITY;
    for dj in -3..=3 {
        let j = cj + dj;
        if j < 0 || j >= vg.h as i64 { continue; }
        for di in -3..=3 {
            let i = ci + di;
            if i < 0 || i >= vg.w as i64 { continue; }
            let p = j as usize * vg.w + i as usize;
            let d2 = (vg.px[p] - x).powi(2) + (vg.py[p] - y).powi(2);
            if d2 < best_d2 { best_d2 = d2; best = p; }
        }
    }
    best
}

fn nearest_outlet(vg: &VoronoiGraph, outlet: &[bool], x: f64, y: f64) -> usize {
    let mut best = 0;
    let mut best_d2 = f64::INFINITY;
    for p in 0..outlet.len() {
        if !outlet[p] { continue; }
        let touches_land = (vg.head[p]..vg.head[p + 1]).any(|ei| !outlet[vg.nbr[ei] as usize]);
        if !touches_land { continue; }
        let d2 = (vg.px[p] - x).powi(2) + (vg.py[p] - y).powi(2);
        if d2 < best_d2 { best_d2 = d2; best = p; }
    }
    best
}

fn point_seg_dist(x: f64, y: f64, ax: f64, ay: f64, bx: f64, by: f64) -> f64 {
    let dx = bx - ax;
    let dy = by - ay;
    let l2 = dx * dx + dy * dy;
    if l2 <= 1e-12 { return (x - ax).hypot(y - ay); }
    let t = (((x - ax) * dx + (y - ay) * dy) / l2).clamp(0.0, 1.0);
    (x - (ax + t * dx)).hypot(y - (ay + t * dy))
}

fn dijkstra_leg(
    vg: &VoronoiGraph,
    outlet: &[bool],
    start: usize,
    goal: usize,
    allow_any_near_outlet: bool,
    z_ref: Option<&[f64]>,
    area_ref: Option<&[f64]>,
    k_site: Option<&[f64]>,
    forbid_mask: Option<&[bool]>,
    physics_weight: f64,
) -> Vec<usize> {
    let n = vg.w * vg.h;
    let mut dist = vec![f64::INFINITY; n];
    let mut prev = vec![u32::MAX; n];
    let key = |v: f64| {
        let b = v.to_bits();
        if b & (1 << 63) != 0 { !b } else { b | (1 << 63) }
    };
    let mut heap: BinaryHeap<Reverse<(u64, u32)>> = BinaryHeap::new();
    dist[start] = 0.0;
    heap.push(Reverse((key(0.0), start as u32)));

    let (ax, ay) = (vg.px[start], vg.py[start]);
    let (bx, by) = (vg.px[goal], vg.py[goal]);
    let seg_len = (bx - ax).hypot(by - ay).max(1.0);
    let z_start = z_ref.map_or(0.0, |z| z[start].max(0.0));
    let z_goal = z_ref.map_or(0.0, |z| z[goal].max(0.0));
    let cell_a = vg.dx * vg.dx;

    let is_valid_goal = |q: usize| -> bool {
        if q == goal { return true; }
        if allow_any_near_outlet && outlet[q] {
            let d = (vg.px[q] - bx).hypot(vg.py[q] - by);
            return d <= 75.0 && vg.px[q] < 230.0 && vg.py[q] > 95.0;
        }
        false
    };

    let mut reached_goal = goal;
    while let Some(Reverse((dk, p_u32))) = heap.pop() {
        let p = p_u32 as usize;
        if dk > key(dist[p]) { continue; }
        if is_valid_goal(p) {
            reached_goal = p;
            break;
        }
        for ei in vg.head[p]..vg.head[p + 1] {
            let q = vg.nbr[ei] as usize;
            if outlet[q] && !is_valid_goal(q) { continue; }
            let dm = f64::from(vg.dist_m[ei]) / vg.dx; // in cells
            let d_seg = point_seg_dist(vg.px[q], vg.py[q], ax, ay, bx, by);
            let mut cost = dm * (1.0 + 0.04 * (d_seg / (seg_len * 0.16)).powi(2));

            if physics_weight > 0.0 {
                if let Some(zr) = z_ref {
                    let t_leg = (((vg.px[q] - ax) * (bx - ax) + (vg.py[q] - ay) * (by - ay)) / (seg_len * seg_len)).clamp(0.0, 1.0);
                    let z_ideal = z_start * (1.0 - t_leg) + z_goal * t_leg;
                    let zq = zr[q].max(0.0);
                    let excess_m = (zq - z_ideal).max(0.0);
                    let ridge_pen = (excess_m / 550.0).powf(2.0);
                    let elev_pen = (zq / 1350.0).powf(2.0);
                    let valley_bonus = if let Some(ar) = area_ref {
                        1.0 / (1.0 + 0.22 * (ar[q] / cell_a).max(1.0).ln())
                    } else {
                        1.0
                    };
                    let rock_pen = if let Some(ks) = k_site {
                        (1.0 / ks[q].clamp(0.25, 3.0)).powf(0.4)
                    } else {
                        1.0
                    };
                    let tether = 0.045 * (d_seg / 14.0).powi(2);
                    cost = dm * (0.65 + physics_weight * (0.45 * ridge_pen + 0.65 * elev_pen)) * valley_bonus * rock_pen
                        + dm * tether;
                }
            }
            if let Some(forb) = forbid_mask {
                if forb[q] {
                    cost *= 22.0;
                }
            }
            let nd = dist[p] + cost;
            if nd < dist[q] {
                dist[q] = nd;
                prev[q] = p as u32;
                heap.push(Reverse((key(nd), q as u32)));
            }
        }
    }

    let mut path = Vec::new();
    let mut cur = reached_goal;
    while cur != start {
        path.push(cur);
        let pr = prev[cur];
        if pr == u32::MAX { break; }
        cur = pr as usize;
    }
    path.push(start);
    path.reverse();
    path
}

fn build_primer_path(
    vg: &VoronoiGraph,
    outlet: &[bool],
    z_ref: Option<&[f64]>,
    area_ref: Option<&[f64]>,
    k_site: Option<&[f64]>,
    forbid_mask: Option<&[bool]>,
    physics_weight: f64,
) -> Vec<usize> {
    let s0 = nearest_site(vg, WAYPOINTS[0].0, WAYPOINTS[0].1);
    let s1 = nearest_site(vg, WAYPOINTS[1].0, WAYPOINTS[1].1);
    let s2 = nearest_outlet(vg, outlet, WAYPOINTS[2].0, WAYPOINTS[2].1);
    let leg1 = dijkstra_leg(vg, outlet, s0, s1, false, z_ref, area_ref, k_site, forbid_mask, physics_weight);
    let leg2 = dijkstra_leg(vg, outlet, s1, s2, physics_weight > 0.0, z_ref, area_ref, k_site, forbid_mask, physics_weight);
    let mut full = leg1;
    if leg2.len() > 1 {
        full.extend_from_slice(&leg2[1..]);
    }
    full
}

/// Compute monotonically graded concave longitudinal river profile along a site path.
fn graded_bed_profile(vg: &VoronoiGraph, path: &[usize], z_ref: &[f64]) -> Vec<f64> {
    let m = path.len();
    let mut s_cum = vec![0.0; m];
    for i in 1..m {
        let a = path[i - 1];
        let b = path[i];
        s_cum[i] = s_cum[i - 1] + (vg.px[b] - vg.px[a]).hypot(vg.py[b] - vg.py[a]) * vg.dx;
    }
    let total_l = s_cum[m - 1].max(1.0);
    // Start at natural headwater elevation, descend smoothly with natural concave Hack profile to ~5m at outlet
    let z_head = z_ref[path[0]].clamp(400.0, 2200.0);
    let mut bed = vec![0.0; m];
    for i in 0..m {
        let u = 1.0 - s_cum[i] / total_l; // 1 at headwater, 0 at sea
        let z_conc = z_head * u.powf(1.45);
        // Never raise above existing natural valley floor where the terrain is already lower!
        let z_cap = if i + 1 == m { 0.0 } else { z_ref[path[i]].max(2.0) };
        bed[i] = z_conc.min(z_cap).max(if i + 1 == m { 0.0 } else { 1.0 });
    }
    // Enforce strict downstream monotonicity
    for i in 1..m {
        let min_drop = 0.00018 * (s_cum[i] - s_cum[i - 1]);
        bed[i] = bed[i].min((bed[i - 1] - min_drop).max(if i + 1 == m { 0.0 } else { 0.5 }));
    }
    bed
}

/// Multi-source distance-to-path on the Voronoi grid (in Voronoi cells) + nearest path index.
fn path_distance_field(vg: &VoronoiGraph, path: &[usize], max_cells: f64) -> (Vec<f64>, Vec<usize>) {
    let n = vg.w * vg.h;
    let mut dist = vec![f64::INFINITY; n];
    let mut near = vec![usize::MAX; n];
    let key = |v: f64| {
        let b = v.to_bits();
        if b & (1 << 63) != 0 { !b } else { b | (1 << 63) }
    };
    let mut heap: BinaryHeap<Reverse<(u64, u32)>> = BinaryHeap::new();
    for (idx, &p) in path.iter().enumerate() {
        dist[p] = 0.0;
        near[p] = idx;
        heap.push(Reverse((key(0.0), p as u32)));
    }
    while let Some(Reverse((dk, p_u32))) = heap.pop() {
        let p = p_u32 as usize;
        if dk > key(dist[p]) || dist[p] > max_cells { continue; }
        for ei in vg.head[p]..vg.head[p + 1] {
            let q = vg.nbr[ei] as usize;
            let nd = dist[p] + f64::from(vg.dist_m[ei]) / vg.dx;
            if nd < dist[q] && nd <= max_cells {
                dist[q] = nd;
                near[q] = near[p];
                heap.push(Reverse((key(nd), q as u32)));
            }
        }
    }
    (dist, near)
}

// =========================================================================
// VORONOI K5 SOLVER (WITH OPTIONAL SOFT PRIMER & SCOPED LOCK)
// =========================================================================

struct K5PrimerCfg<'a> {
    rounds: usize,
    steps_per_round: usize,
    k_dt: f64,
    diff_kappa: f64,
    breach_max_m: f64,
    /// Optional per-site erodibility multiplier during early rounds `0..primer_rounds`
    k_boost: Option<&'a [f64]>,
    primer_rounds: usize,
    /// Optional forced downstream receiver along naive hard primer (for M2)
    forced_next: Option<&'a [u32]>,
    /// Optional soft stability anchor: `lock_w[p]` in [0, 1] anchors toward `z_anchor[p]` outside edit scope (for M3b)
    lock_w: Option<&'a [f64]>,
    z_anchor: Option<&'a [f64]>,
    /// Optional inflow area inherited from coarser level (for 4x regional zoom)
    inflow_area: Option<&'a [f64]>,
}

fn solve_voro_k5_flex(
    vg: &VoronoiGraph,
    z0: &[f64],
    k_site: &[f64],
    u_site: &[f64],
    rw_site: &[f64],
    outlet: &[bool],
    cfg: &K5PrimerCfg,
) -> Vec<f64> {
    let n = z0.len();
    let mut z = z0.to_vec();
    let taper: Vec<f64> = z0.iter().map(|&zv| smoothstep(0.0, UPLIFT_TAPER_M, zv)).collect();
    let mut area = vec![0.0; n];
    let a_hill = 10.0 * vg.dx * vg.dx;

    for round in 0..cfg.rounds {
        let filled = voro_priority_flood(vg, &z, outlet, EPS);
        let mut asc: Vec<u32> = (0..n as u32).collect();
        asc.sort_unstable_by(|&a, &b| filled[a as usize].total_cmp(&filled[b as usize]).then(a.cmp(&b)));

        let mut edge_w = vec![0.0f32; vg.nbr.len()];
        let mut steepest = vec![u32::MAX; n];
        let mut steepest_d = vec![vg.dx; n];

        for p in 0..n {
            if outlet[p] { continue; }
            let fp = filled[p];
            let forced = cfg.forced_next.and_then(|fnx| {
                let v = fnx[p];
                if v != u32::MAX { Some(v as usize) } else { None }
            });
            let (mut sum_w, mut best_s, mut best_q, mut best_d) = (0.0, 0.0, u32::MAX, vg.dx);
            for ei in vg.head[p]..vg.head[p + 1] {
                let q = vg.nbr[ei] as usize;
                let drop = fp - filled[q];
                let dm = f64::from(vg.dist_m[ei]);
                if Some(q) == forced && round < cfg.primer_rounds {
                    let s = (drop.max(0.5)) / dm;
                    let wq = f64::from(vg.edge_len_m[ei]) * s.powf(1.25) * 20.0;
                    edge_w[ei] = wq as f32;
                    sum_w += wq;
                    best_s = s * 100.0;
                    best_q = q as u32;
                    best_d = dm;
                } else if drop > 0.0 {
                    let s = drop / dm;
                    let wq = f64::from(vg.edge_len_m[ei]) * s.powf(1.25);
                    edge_w[ei] = wq as f32;
                    sum_w += wq;
                    if s > best_s { best_s = s; best_q = q as u32; best_d = dm; }
                }
            }
            steepest[p] = best_q;
            steepest_d[p] = best_d;
            if sum_w > 0.0 {
                let inv = (1.0 / sum_w) as f32;
                for ei in vg.head[p]..vg.head[p + 1] { edge_w[ei] *= inv; }
            }
        }

        for p in 0..n {
            let base_a = if outlet[p] { 0.0 } else { vg.area_m2[p] * rw_site[p] };
            area[p] = match cfg.inflow_area {
                Some(inf) => base_a.max(inf[p]),
                None => base_a,
            };
        }
        for &p_u32 in asc.iter().rev() {
            let p = p_u32 as usize;
            if outlet[p] { continue; }
            let ap = area[p];
            for ei in vg.head[p]..vg.head[p + 1] {
                let wq = f64::from(edge_w[ei]);
                if wq > 0.0 { area[vg.nbr[ei] as usize] += ap * wq; }
            }
        }

        if cfg.breach_max_m > 0.0 {
            let z_start = z.clone();
            for &p_u32 in asc.iter().rev() {
                let p = p_u32 as usize;
                let rec = steepest[p];
                if rec == u32::MAX || outlet[rec as usize] { continue; }
                let r = rec as usize;
                let want = (z[p] - 2e-4 * steepest_d[p]).max(EPS);
                if z[r] > want {
                    let new_r = want.max(z[r] - cfg.breach_max_m).max(z_start[r] - cfg.breach_max_m);
                    let cut = z[r] - new_r;
                    z[r] = new_r;
                    if cut > 2.0 {
                        for ei in vg.head[r]..vg.head[r + 1] {
                            let nb = vg.nbr[ei] as usize;
                            if !outlet[nb] && z[nb] > new_r + 1.0 {
                                z[nb] = (z[nb] - 0.12 * cut).max(new_r + EPS).max(z_start[nb] - cfg.breach_max_m);
                            }
                        }
                    }
                }
            }
        }

        for _step in 0..cfg.steps_per_round {
            for &p_u32 in &asc {
                let p = p_u32 as usize;
                if outlet[p] { continue; }
                let (mut zd, mut de, mut ws) = (0.0, 0.0, 0.0);
                for ei in vg.head[p]..vg.head[p + 1] {
                    let wq = f64::from(edge_w[ei]);
                    if wq > 0.0 {
                        zd += wq * z[vg.nbr[ei] as usize];
                        de += wq * f64::from(vg.dist_m[ei]);
                        ws += wq;
                    }
                }
                if ws <= 0.0 { continue; }
                let kb = if round < cfg.primer_rounds {
                    cfg.k_boost.map_or(1.0, |b| b[p])
                } else {
                    1.0
                };
                let up = cfg.k_dt * u_site[p] * taper[p];
                let f = cfg.k_dt * (k_site[p] * kb) * area[p].sqrt() / de;
                let hn = (z[p] + up + f * zd) / (1.0 + f);
                z[p] = if z[p] < zd { (z[p] + up).max(EPS) } else { hn.max(zd + EPS).max(EPS) };
            }
            if cfg.diff_kappa > 0.0 {
                let mut next = z.clone();
                for p in 0..n {
                    if outlet[p] || z[p] <= 0.0 { continue; }
                    let (mut flux, mut w_tot) = (0.0, 0.0);
                    for ei in vg.head[p]..vg.head[p + 1] {
                        let q = vg.nbr[ei] as usize;
                        let g = f64::from(vg.edge_len_m[ei]) / f64::from(vg.dist_m[ei]);
                        flux += g * (z[q] - z[p]);
                        w_tot += g;
                    }
                    let lap = if w_tot > 0.0 { flux / w_tot } else { 0.0 };
                    let damp = 1.0 / (1.0 + area[p] / a_hill);
                    next[p] = (z[p] + cfg.diff_kappa * damp * lap).max(EPS);
                }
                z = next;
            }
            // Optional Watershed-Scoped Stability Anchor (controls C1a in protected basins!)
            if let (Some(lw), Some(za)) = (cfg.lock_w, cfg.z_anchor) {
                for p in 0..n {
                    if !outlet[p] && lw[p] > 0.0 {
                        z[p] = z[p] * (1.0 - lw[p]) + za[p] * lw[p];
                    }
                }
            }
        }
    }
    z
}

// =========================================================================
// RENDERING HELPERS
// =========================================================================

fn hypsometric_color(z: f64, shade: f64) -> [u8; 3] {
    if z <= 0.0 {
        let d = (-z / 4000.0).clamp(0.0, 1.0);
        return [
            (32.0 * (1.0 - d) + 12.0 * d) as u8,
            (72.0 * (1.0 - d) + 28.0 * d) as u8,
            (114.0 * (1.0 - d) + 62.0 * d) as u8,
        ];
    }
    let stops: [(f64, [f64; 3]); 7] = [
        (0.0, [58.0, 118.0, 62.0]),
        (250.0, [118.0, 162.0, 82.0]),
        (700.0, [186.0, 188.0, 108.0]),
        (1400.0, [196.0, 152.0, 96.0]),
        (2400.0, [156.0, 108.0, 78.0]),
        (3600.0, [175.0, 166.0, 162.0]),
        (5200.0, [246.0, 248.0, 252.0]),
    ];
    let mut rgb = stops.last().unwrap().1;
    for w in stops.windows(2) {
        if z <= w[1].0 {
            let t = ((z - w[0].0) / (w[1].0 - w[0].0)).clamp(0.0, 1.0);
            rgb = [
                w[0].1[0] + t * (w[1].1[0] - w[0].1[0]),
                w[0].1[1] + t * (w[1].1[1] - w[0].1[1]),
                w[0].1[2] + t * (w[1].1[2] - w[0].1[2]),
            ];
            break;
        }
    }
    let lit = 0.50 + 0.70 * shade;
    [
        (rgb[0] * lit).clamp(0.0, 255.0) as u8,
        (rgb[1] * lit).clamp(0.0, 255.0) as u8,
        (rgb[2] * lit).clamp(0.0, 255.0) as u8,
    ]
}

fn draw_line(img: &mut Rgba, x0: f64, y0: f64, x1: f64, y1: f64, col: [u8; 3], radius: f64, alpha: f64) {
    let dist = (x1 - x0).hypot(y1 - y0);
    let steps = (dist * 2.0).ceil().max(1.0) as usize;
    let r_i = radius.ceil() as i32;
    let r2 = radius * radius;
    let w = img.width as usize;
    let h = img.height as usize;
    for s in 0..=steps {
        let t = s as f64 / steps as f64;
        let x = x0 + t * (x1 - x0);
        let y = y0 + t * (y1 - y0);
        let cx = x.round() as i32;
        let cy = y.round() as i32;
        for dy in -r_i..=r_i {
            let py = cy + dy;
            if py < 0 || py >= h as i32 { continue; }
            for dx in -r_i..=r_i {
                let px = cx + dx;
                if px < 0 || px >= w as i32 { continue; }
                let d2 = (px as f64 - x).powi(2) + (py as f64 - y).powi(2);
                if d2 <= r2 {
                    let idx = (py as usize * w + px as usize) * 4;
                    img.data[idx] = ((1.0 - alpha) * img.data[idx] as f64 + alpha * col[0] as f64) as u8;
                    img.data[idx + 1] = ((1.0 - alpha) * img.data[idx + 1] as f64 + alpha * col[1] as f64) as u8;
                    img.data[idx + 2] = ((1.0 - alpha) * img.data[idx + 2] as f64 + alpha * col[2] as f64) as u8;
                    img.data[idx + 3] = 255;
                }
            }
        }
    }
}

fn draw_circle(img: &mut Rgba, x: f64, y: f64, r: f64, fill: [u8; 3], border: [u8; 3]) {
    let w = img.width as usize;
    let h = img.height as usize;
    let ri = (r + 1.5).ceil() as i32;
    let (cx, cy) = (x.round() as i32, y.round() as i32);
    for dy in -ri..=ri {
        let py = cy + dy;
        if py < 0 || py >= h as i32 { continue; }
        for dx in -ri..=ri {
            let px = cx + dx;
            if px < 0 || px >= w as i32 { continue; }
            let d = (px as f64 - x).hypot(py as f64 - y);
            let idx = (py as usize * w + px as usize) * 4;
            if d <= r {
                img.data[idx] = fill[0]; img.data[idx + 1] = fill[1]; img.data[idx + 2] = fill[2]; img.data[idx + 3] = 255;
            } else if d <= r + 1.3 {
                img.data[idx] = border[0]; img.data[idx + 1] = border[1]; img.data[idx + 2] = border[2]; img.data[idx + 3] = 255;
            }
        }
    }
}

fn draw_rect_outline(img: &mut Rgba, x0: usize, y0: usize, x1: usize, y1: usize, col: [u8; 3]) {
    draw_line(img, x0 as f64, y0 as f64, x1 as f64, y0 as f64, col, 0.9, 0.9);
    draw_line(img, x1 as f64, y0 as f64, x1 as f64, y1 as f64, col, 0.9, 0.9);
    draw_line(img, x1 as f64, y1 as f64, x0 as f64, y1 as f64, col, 0.9, 0.9);
    draw_line(img, x0 as f64, y1 as f64, x0 as f64, y0 as f64, col, 0.9, 0.9);
}

fn render_terrain_rg(
    vg: &VoronoiGraph,
    hydro: &HydroGraph,
    outlet: &[bool],
    primer_path: Option<&[usize]>,
    zoom_box: Option<(usize, usize, usize, usize)>,
    waypoints: &[(f64, f64)],
    title: &str,
    z_scale: f64,
    min_ord: u8,
) -> Rgba {
    let (w, h) = (vg.w, vg.h);
    let mut img = Rgba { width: w as u32, height: h as u32, data: vec![0u8; w * h * 4] };
    for j in 0..h {
        for i in 0..w {
            let p = j * w + i;
            let gx = (hydro.z[j * w + (i + 1).min(w - 1)] - hydro.z[j * w + i.saturating_sub(1)]) / (2.0 * vg.dx) * z_scale;
            let gy = (hydro.z[(j + 1).min(h - 1) * w + i] - hydro.z[j.saturating_sub(1) * w + i]) / (2.0 * vg.dx) * z_scale;
            let len = (gx * gx + gy * gy + 1.0).sqrt();
            let shade = ((-gx * -0.6 - gy * -0.6 + 0.55) / len).clamp(0.14, 1.0);
            let col = hypsometric_color(hydro.z[p], shade);
            let idx = p * 4;
            img.data[idx] = col[0]; img.data[idx + 1] = col[1]; img.data[idx + 2] = col[2]; img.data[idx + 3] = 255;
        }
    }

    // Draw extracted continuous Voronoi vector river graph
    for p in 0..w * h {
        let ord = hydro.strahler[p];
        if ord < min_ord || outlet[p] { continue; }
        let r = hydro.steepest[p];
        if r == u32::MAX { continue; }
        let r = r as usize;
        let rad = match ord {
            1 => 0.45,
            2 => 0.65,
            3 => 1.15,
            4 => 1.75,
            _ => 2.45,
        };
        let col = if ord >= 4 { [28, 195, 255] } else if ord == 3 { [45, 145, 245] } else { [55, 110, 200] };
        draw_line(&mut img, vg.px[p], vg.py[p], vg.px[r], vg.py[r], col, rad, 0.92);
    }

    // Overlay authored primer path as subtle dashed/bright golden line
    if let Some(path) = primer_path {
        for seg in path.windows(2).step_by(2) {
            draw_line(&mut img, vg.px[seg[0]], vg.py[seg[0]], vg.px[seg[1]], vg.py[seg[1]], [255, 215, 45], 1.05, 0.85);
        }
    }
    if let Some((x0, y0, x1, y1)) = zoom_box {
        draw_rect_outline(&mut img, x0, y0, x1, y1, [255, 255, 255]);
    }
    for (idx, &(wx, wy)) in waypoints.iter().enumerate() {
        let fill = match idx {
            0 => [255, 230, 50],
            1 => [255, 130, 40],
            _ => [255, 55, 95],
        };
        draw_circle(&mut img, wx, wy, 4.2, fill, [15, 15, 20]);
    }

    // Top dark banner for clean readability
    for y in 0..22 {
        for x in 0..w {
            let idx = (y * w + x) * 4;
            img.data[idx] = (img.data[idx] as u16 * 3 / 10) as u8;
            img.data[idx + 1] = (img.data[idx + 1] as u16 * 3 / 10) as u8;
            img.data[idx + 2] = (img.data[idx + 2] as u16 * 3 / 10) as u8;
        }
    }
    put_text(&mut img, 8, 5, title, [245, 248, 255]);
    img
}

/// Render Watershed Piracy / Basin Capture Diagnostic Map:
/// - In M0: colors each major continental basin cleanly.
/// - In edited modes: dims unchanged basins, highlights NEWLY CAPTURED GRAND RIVER BASIN in vivid orange-gold,
///   and highlights any OTHER collateral basin-flip cells in bright magenta!
fn render_piracy_map(
    vg: &VoronoiGraph,
    base: &HydroGraph,
    cur: &HydroGraph,
    outlet: &[bool],
    new_river_outlet: u32,
    protected_basin: Option<u32>,
    is_baseline: bool,
    title: &str,
) -> Rgba {
    let (w, h) = (vg.w, vg.h);
    let mut img = Rgba { width: w as u32, height: h as u32, data: vec![0u8; w * h * 4] };

    // Identify top 6 baseline basins for stable colors
    let mut counts: HashMap<u32, usize> = HashMap::new();
    for p in 0..w * h {
        if !outlet[p] && base.basin_outlet[p] != u32::MAX {
            *counts.entry(base.basin_outlet[p]).or_insert(0) += 1;
        }
    }
    let mut ranked: Vec<(u32, usize)> = counts.into_iter().collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1));
    let palette: [[u8; 3]; 8] = [
        [66, 148, 196],  // Basin #1 (SE giant) - steel blue
        [92, 168, 96],   // Basin #2 (South) - sage green
        [152, 118, 198], // Basin #3 (North) - lavender purple
        [192, 152, 84],  // Basin #4 (South-Central) - ochre
        [82, 176, 168],  // Basin #5 (East) - teal
        [168, 108, 128], // Basin #6 - muted rose
        [124, 140, 104], // others
        [110, 116, 124],
    ];
    let basin_col = |bo: u32| -> [u8; 3] {
        if let Some(pos) = ranked.iter().take(6).position(|&(id, _)| id == bo) {
            palette[pos]
        } else {
            let h = (splitmix64(bo as u64) % 5) as usize;
            let base_c = [88u8, 104, 118, 96, 112][h];
            [base_c, base_c + 12, base_c + 8]
        }
    };

    // Group nearby sea-outlet pixels (within 3 cells of new_river_outlet) as the Grand River's outlet cluster
    let (nox, noy) = (vg.px[new_river_outlet as usize], vg.py[new_river_outlet as usize]);
    let is_new_outlet = |bo: u32| -> bool {
        if bo == u32::MAX { return false; }
        let idx = bo as usize;
        (vg.px[idx] - nox).hypot(vg.py[idx] - noy) <= 4.5
    };

    for j in 0..h {
        for i in 0..w {
            let p = j * w + i;
            let idx = p * 4;
            if outlet[p] {
                img.data[idx] = 18; img.data[idx + 1] = 34; img.data[idx + 2] = 56; img.data[idx + 3] = 255;
                continue;
            }
            let gx = (cur.z[j * w + (i + 1).min(w - 1)] - cur.z[j * w + i.saturating_sub(1)]) / (2.0 * vg.dx) * 2.5;
            let gy = (cur.z[(j + 1).min(h - 1) * w + i] - cur.z[j.saturating_sub(1) * w + i]) / (2.0 * vg.dx) * 2.5;
            let shade = ((-gx * -0.6 - gy * -0.6 + 0.55) / (gx * gx + gy * gy + 1.0).sqrt()).clamp(0.35, 1.0);

            let bo0 = base.basin_outlet[p];
            let bo1 = cur.basin_outlet[p];
            let col = if is_baseline {
                let c = basin_col(bo0);
                [(c[0] as f64 * shade) as u8, (c[1] as f64 * shade) as u8, (c[2] as f64 * shade) as u8]
            } else if is_new_outlet(bo1) {
                if is_new_outlet(bo0) {
                    // Already drained to that coastal bay
                    [(180.0 * shade) as u8, (140.0 * shade) as u8, (70.0 * shade) as u8]
                } else {
                    // PIRATED / CAPTURED into the new continental Grand River!
                    [(255.0 * (0.55 + 0.45 * shade)) as u8, (145.0 * (0.45 + 0.55 * shade)) as u8, (24.0 * shade) as u8]
                }
            } else if bo1 != bo0 {
                // Collateral basin switch (not captured by Grand River) -> bright magenta!
                let (x0, y0) = (vg.px[bo0 as usize], vg.py[bo0 as usize]);
                let (x1, y1) = (vg.px[bo1 as usize], vg.py[bo1 as usize]);
                if (x1 - x0).hypot(y1 - y0) > 4.0 {
                    [(235.0 * (0.5 + 0.5 * shade)) as u8, (55.0 * shade) as u8, (205.0 * (0.5 + 0.5 * shade)) as u8]
                } else {
                    let c = basin_col(bo0);
                    [(c[0] as f64 * 0.55 * shade) as u8, (c[1] as f64 * 0.55 * shade) as u8, (c[2] as f64 * 0.55 * shade) as u8]
                }
            } else {
                let mut c = basin_col(bo0);
                let dim = if Some(bo0) == protected_basin { 0.85 } else { 0.50 };
                c = [(c[0] as f64 * dim * shade) as u8, (c[1] as f64 * dim * shade) as u8, (c[2] as f64 * dim * shade) as u8];
                c
            };
            img.data[idx] = col[0]; img.data[idx + 1] = col[1]; img.data[idx + 2] = col[2]; img.data[idx + 3] = 255;
        }
    }

    // Draw major Strahler >= 3 rivers on top for spatial orientation
    for p in 0..w * h {
        let ord = cur.strahler[p];
        if ord < 3 || outlet[p] { continue; }
        let r = cur.steepest[p];
        if r == u32::MAX { continue; }
        let col = if is_new_outlet(cur.basin_outlet[p]) && !is_baseline {
            [255, 250, 190]
        } else {
            [185, 225, 255]
        };
        draw_line(&mut img, vg.px[p], vg.py[p], vg.px[r as usize], vg.py[r as usize], col, if ord >= 4 { 1.4 } else { 0.8 }, 0.85);
    }

    for y in 0..22 {
        for x in 0..w {
            let idx = (y * w + x) * 4;
            img.data[idx] = (img.data[idx] as u16 * 3 / 10) as u8;
            img.data[idx + 1] = (img.data[idx + 1] as u16 * 3 / 10) as u8;
            img.data[idx + 2] = (img.data[idx + 2] as u16 * 3 / 10) as u8;
        }
    }
    put_text(&mut img, 8, 5, title, [245, 248, 255]);
    img
}

/// Render Elevation Change Δz = z_cur - z_base (blue/cyan = carved deeper, red/orange = less eroded / starved!).
fn render_dz_map(vg: &VoronoiGraph, z_base: &[f64], z_cur: &[f64], outlet: &[bool], title: &str) -> Rgba {
    let (w, h) = (vg.w, vg.h);
    let mut img = Rgba { width: w as u32, height: h as u32, data: vec![0u8; w * h * 4] };
    for j in 0..h {
        for i in 0..w {
            let p = j * w + i;
            let idx = p * 4;
            if outlet[p] {
                img.data[idx] = 14; img.data[idx + 1] = 24; img.data[idx + 2] = 40; img.data[idx + 3] = 255;
                continue;
            }
            let gx = (z_cur[j * w + (i + 1).min(w - 1)] - z_cur[j * w + i.saturating_sub(1)]) / (2.0 * vg.dx) * 2.2;
            let gy = (z_cur[(j + 1).min(h - 1) * w + i] - z_cur[j.saturating_sub(1) * w + i]) / (2.0 * vg.dx) * 2.2;
            let shade = ((-gx * -0.6 - gy * -0.6 + 0.55) / (gx * gx + gy * gy + 1.0).sqrt()).clamp(0.3, 1.0);
            let dz = z_cur[p] - z_base[p];
            // Non-linear symmetric scaling so both 20m flank shifts and 1500m gorge cuts are visible!
            let t = (dz.abs() / 60.0).ln_1p() / (1500.0 / 60.0_f64).ln_1p();
            let t = t.clamp(0.0, 1.0);
            let base_g = 48.0 * shade;
            let col = if dz < -1.0 {
                // Carved deeper -> cyan / electric blue
                [
                    (base_g * (1.0 - t) + 25.0 * t) as u8,
                    (base_g * (1.0 - t) + 195.0 * t) as u8,
                    (base_g * (1.0 - t) + 255.0 * t) as u8,
                ]
            } else if dz > 1.0 {
                // Higher than M0 (starved old river eroded LESS!) -> warm amber / coral red
                [
                    (base_g * (1.0 - t) + 255.0 * t) as u8,
                    (base_g * (1.0 - t) + 95.0 * t) as u8,
                    (base_g * (1.0 - t) + 35.0 * t) as u8,
                ]
            } else {
                [base_g as u8, base_g as u8, (base_g * 1.05) as u8]
            };
            img.data[idx] = col[0]; img.data[idx + 1] = col[1]; img.data[idx + 2] = col[2]; img.data[idx + 3] = 255;
        }
    }
    for y in 0..22 {
        for x in 0..w {
            let idx = (y * w + x) * 4;
            img.data[idx] = (img.data[idx] as u16 * 3 / 10) as u8;
            img.data[idx + 1] = (img.data[idx + 1] as u16 * 3 / 10) as u8;
            img.data[idx + 2] = (img.data[idx + 2] as u16 * 3 / 10) as u8;
        }
    }
    put_text(&mut img, 8, 5, title, [245, 248, 255]);
    img
}

// =========================================================================
// QUANTITATIVE METRICS FOR CHALLENGES C1, C2, C3 & RE-BAKE BLAST RADIUS
// =========================================================================

struct ModeMetrics {
    name: &'static str,
    // C1: Hydrologic Capture, Piracy & Collateral Drift
    new_river_km2: f64,
    b1_loss_pct: f64,
    b3_loss_pct: f64,
    switched_land_pct: f64,
    collateral_drift_pct: f64,
    captured_tribs: usize,
    // C2: Geomorphic Integration
    corridor_inward_pct: f64,
    valley_footprint_km2: f64,
    rebake_blast_pct: f64,
    // C3: Physical Plausibility
    max_barrier_cut_m: f64,
    mean_barrier_cut_m: f64,
    sinuosity: f64,
    capture_fidelity_pct: f64,
    // Vector RG stats + compute
    reaches: usize,
    nodes: usize,
    solve_s: f64,
}

fn compute_metrics(
    name: &'static str,
    vg: &VoronoiGraph,
    outlet: &[bool],
    zb: &[f64],
    base: &HydroGraph,
    cur: &HydroGraph,
    primer_path: &[usize],
    b1_outlet: u32,
    b3_outlet: u32,
    new_outlet: u32,
    solve_s: f64,
) -> ModeMetrics {
    let n = vg.w * vg.h;
    let mut land_km2 = 0.0;
    let mut switched_km2 = 0.0;
    let mut new_river_km2 = 0.0;
    let mut b1_base = 0.0;
    let mut b1_cur = 0.0;
    let mut b3_base = 0.0;
    let mut b3_cur = 0.0;
    let mut valley_fp_km2 = 0.0;
    let mut rebake_km2 = 0.0;

    let (nox, noy) = (vg.px[new_outlet as usize], vg.py[new_outlet as usize]);
    let is_new_out = |bo: u32| -> bool {
        bo != u32::MAX && (vg.px[bo as usize] - nox).hypot(vg.py[bo as usize] - noy) <= 4.5
    };
    let same_cluster = |a: u32, b: u32| -> bool {
        if a == b { return true; }
        if a == u32::MAX || b == u32::MAX { return false; }
        (vg.px[a as usize] - vg.px[b as usize]).hypot(vg.py[a as usize] - vg.py[b as usize]) <= 4.0
    };

    for p in 0..n {
        if outlet[p] { continue; }
        let akm = vg.area_m2[p] * 1e-6;
        land_km2 += akm;
        let bo0 = base.basin_outlet[p];
        let bo1 = cur.basin_outlet[p];
        if !same_cluster(bo0, bo1) { switched_km2 += akm; }
        if is_new_out(bo1) { new_river_km2 += akm; }
        if same_cluster(bo0, b1_outlet) { b1_base += akm; }
        if same_cluster(bo1, b1_outlet) { b1_cur += akm; }
        if same_cluster(bo0, b3_outlet) { b3_base += akm; }
        if same_cluster(bo1, b3_outlet) { b3_cur += akm; }
        let dz = (cur.z[p] - base.z[p]).abs();
        if dz > 20.0 { valley_fp_km2 += akm; }
        if dz > 2.0 { rebake_km2 += akm; }
    }

    // C1a Collateral Drift: major river sites (Strahler >= 3) strictly OUTSIDE Basin #1, Basin #3, and new Grand River
    let (mut distant_tot, mut distant_changed) = (0usize, 0usize);
    for p in 0..n {
        if outlet[p] || base.strahler[p] < 3 { continue; }
        let bo0 = base.basin_outlet[p];
        if same_cluster(bo0, b1_outlet) || same_cluster(bo0, b3_outlet) || is_new_out(bo0) { continue; }
        distant_tot += 1;
        let rel_q = (cur.area_d8[p] - base.area_d8[p]).abs() / base.area_d8[p].max(1.0);
        if !same_cluster(cur.basin_outlet[p], bo0) || rel_q > 0.15 {
            distant_changed += 1;
        }
    }

    // C1b Auto-captured tributaries: Strahler >= 2 reaches draining into the new Grand River basin
    // that did NOT drain there in M0
    let (dist_p, _) = path_distance_field(vg, primer_path, 16.0);
    let mut captured_tribs = 0usize;
    for p in 0..n {
        if outlet[p] || cur.strahler[p] < 2 { continue; }
        if is_new_out(cur.basin_outlet[p]) && !is_new_out(base.basin_outlet[p]) && dist_p[p] > 2.0 && dist_p[p] <= 12.0 {
            // Count confluence entries into the near-corridor band
            let r = cur.steepest[p];
            if r != u32::MAX && dist_p[r as usize] <= 2.0 {
                captured_tribs += 1;
            }
        }
    }

    // C2 Geomorphic Integration: % of flank cells in band [3..10 cells] (~30..100 km) draining INTO the new Grand River
    let (mut band_tot, mut band_in) = (0usize, 0usize);
    for p in 0..n {
        if outlet[p] { continue; }
        if dist_p[p] >= 3.0 && dist_p[p] <= 10.0 {
            band_tot += 1;
            if is_new_out(cur.basin_outlet[p]) { band_in += 1; }
        }
    }

    // C3 Physical Plausibility: barrier cut depth, sinuosity, capture fidelity
    let bed = graded_bed_profile(vg, primer_path, zb);
    let mut max_cut = 0.0f64;
    let mut sum_cut = 0.0f64;
    let mut path_len = 0.0f64;
    let mut captured_steps = 0usize;
    for (i, &p) in primer_path.iter().enumerate() {
        let cut = (zb[p] - bed[i]).max(0.0);
        max_cut = max_cut.max(cut);
        sum_cut += cut;
        if i > 0 {
            let a = primer_path[i - 1];
            path_len += (vg.px[p] - vg.px[a]).hypot(vg.py[p] - vg.py[a]);
        }
        // Check if within 2.5 cells of this primer site there is a real Strahler >= 3 trunk draining to new_outlet
        let mut hit = false;
        if cur.strahler[p] >= 3 && is_new_out(cur.basin_outlet[p]) {
            hit = true;
        } else {
            for ei in vg.head[p]..vg.head[p + 1] {
                let q = vg.nbr[ei] as usize;
                if cur.strahler[q] >= 3 && is_new_out(cur.basin_outlet[q]) { hit = true; break; }
            }
        }
        if hit { captured_steps += 1; }
    }
    let straight_len = (vg.px[*primer_path.last().unwrap()] - vg.px[primer_path[0]])
        .hypot(vg.py[*primer_path.last().unwrap()] - vg.py[primer_path[0]])
        .max(1.0);

    ModeMetrics {
        name,
        new_river_km2,
        b1_loss_pct: 100.0 * (b1_base - b1_cur) / b1_base.max(1.0),
        b3_loss_pct: 100.0 * (b3_base - b3_cur) / b3_base.max(1.0),
        switched_land_pct: 100.0 * switched_km2 / land_km2.max(1.0),
        collateral_drift_pct: 100.0 * distant_changed as f64 / distant_tot.max(1) as f64,
        captured_tribs,
        corridor_inward_pct: 100.0 * band_in as f64 / band_tot.max(1) as f64,
        valley_footprint_km2: valley_fp_km2,
        rebake_blast_pct: 100.0 * rebake_km2 / land_km2.max(1.0),
        max_barrier_cut_m: max_cut,
        mean_barrier_cut_m: sum_cut / primer_path.len().max(1) as f64,
        sinuosity: path_len / straight_len,
        capture_fidelity_pct: 100.0 * captured_steps as f64 / primer_path.len().max(1) as f64,
        reaches: cur.reach_count,
        nodes: cur.node_count,
        solve_s,
    }
}

// =========================================================================
// MAIN EXPERIMENT RUNNER
// =========================================================================

fn run_experiment(threads: usize) {
    let t_all = Instant::now();
    let dx_c = SEED_WORLD_RADIUS_M * std::f64::consts::FRAC_PI_2 * ((S1 - S0) / 2.0) / CW as f64;
    let out_dir = data_dir().join("scratch/rg_panels");
    fs::create_dir_all(&out_dir).unwrap();

    println!("=== CONTINENTAL RIVER-GRAPH PROTOTYPE (Face 2, {}x{}, dx={:.0}m, ~{:.0}km) ===", CW, CH, dx_c, dx_c * CW as f64 / 1000.0);
    let vg = build_voronoi(CW, CH, dx_c, SEED ^ 0xA11C_E001, 1, threads);
    let dom = load_or_sample_domain("face2_continent_512", &vg, S0, S1, T0, T1, threads);

    // ---------------------------------------------------------------------
    // M0: BASELINE VORONOI K5 -> EXTRACT CONTINUOUS VECTOR RIVER GRAPH RG0
    // ---------------------------------------------------------------------
    let t0 = Instant::now();
    let cfg_base = K5PrimerCfg {
        rounds: 4, steps_per_round: 5, k_dt: 0.05, diff_kappa: 0.05, breach_max_m: 500.0,
        k_boost: None, primer_rounds: 0, forced_next: None, lock_w: None, z_anchor: None, inflow_area: None,
    };
    let z_m0 = solve_voro_k5_flex(&vg, &dom.zb, &dom.k, &dom.u, &dom.rw, &dom.outlet, &cfg_base);
    let t_m0 = t0.elapsed().as_secs_f64();
    let h_m0 = extract_river_graph(&vg, &z_m0, &dom.rw, &dom.outlet, 10.0);

    // Identify top continental basins in M0 (Basin #1 SE Gulf, Basin #3 North Ocean)
    let mut b_counts: HashMap<u32, (f64, usize)> = HashMap::new();
    for p in 0..CW * CH {
        if !dom.outlet[p] && h_m0.basin_outlet[p] != u32::MAX {
            let e = b_counts.entry(h_m0.basin_outlet[p]).or_insert((0.0, 0));
            e.0 += vg.area_m2[p] * 1e-6;
            e.1 += 1;
        }
    }
    let mut ranked: Vec<(u32, f64)> = b_counts.into_iter().map(|(k, (a, _))| (k, a)).collect();
    ranked.sort_by(|a, b| b.1.total_cmp(&a.1));
    let b1_outlet = ranked[0].0; // Giant SE Gulf basin (~1.29M km2)
    // Find largest North-draining basin (outlet y < 80)
    let b3_outlet = ranked.iter().find(|&&(bo, _)| (bo as usize / CW) < 80).unwrap().0;
    println!("[M0] solved in {:.2}s | RG0: {} nodes, {} reaches | B1(SE)=({},{}) {:.0}km2 | B3(N)=({},{}) {:.0}km2",
        t_m0, h_m0.node_count, h_m0.reach_count,
        b1_outlet as usize % CW, b1_outlet as usize / CW, ranked[0].1,
        b3_outlet as usize % CW, b3_outlet as usize / CW,
        ranked.iter().find(|&&(bo, _)| bo == b3_outlet).unwrap().1,
    );

    // Build Naive Straight Path (M1 & M2) vs Erosion-Informed Saddle-Snapped Path (M3a)
    let path_naive = build_primer_path(&vg, &dom.outlet, None, None, None, None, 0.0);
    let path_phys = build_primer_path(&vg, &dom.outlet, Some(&z_m0), Some(&h_m0.area_mfd), Some(&dom.k), None, 2.2);

    // Build Protected-Basin Mask for M3b: protect Basin #3 (North Ocean) + distant South/East basins
    // Allow Grand River to start on the NE plateau rim OUTSIDE Basin #3's core (or steer around Basin #3's northern trunk)
    let mut b3_mask = vec![false; CW * CH];
    for p in 0..CW * CH {
        if !dom.outlet[p] && h_m0.basin_outlet[p] != u32::MAX {
            let bo = h_m0.basin_outlet[p];
            if (vg.px[bo as usize] - vg.px[b3_outlet as usize]).hypot(vg.py[bo as usize] - vg.py[b3_outlet as usize]) <= 4.0 {
                b3_mask[p] = true;
            }
        }
    }
    let path_scoped = build_primer_path(&vg, &dom.outlet, Some(&z_m0), Some(&h_m0.area_mfd), Some(&dom.k), Some(&b3_mask), 2.2);
    let new_outlet_naive = *path_naive.last().unwrap() as u32;
    let new_outlet_phys = *path_phys.last().unwrap() as u32;
    let new_outlet_scoped = *path_scoped.last().unwrap() as u32;

    // ---------------------------------------------------------------------
    // M1: RIVER GRAPH AS K5 OUTPUT ONLY (POST-K5 EDIT & TRENCH CARVE -> C2)
    // ---------------------------------------------------------------------
    let t1 = Instant::now();
    let mut z_m1 = z_m0.clone();
    let bed_m1 = graded_bed_profile(&vg, &path_naive, &z_m0);
    let (dist_m1, near_m1) = path_distance_field(&vg, &path_naive, 5.0);
    for p in 0..CW * CH {
        if dom.outlet[p] || dist_m1[p] > 3.2 { continue; }
        let idx = near_m1[p];
        // Post-K5 local carve envelope (narrow V-canyon, cannot reshape surrounding watershed!)
        let wall = bed_m1[idx] + 240.0 * dist_m1[p].powf(1.35);
        let w = 1.0 - smoothstep(0.6, 3.2, dist_m1[p]);
        let target = z_m1[p] * (1.0 - w) + wall.min(z_m1[p]) * w;
        z_m1[p] = z_m1[p].min(target).max(EPS);
    }
    let t_m1 = t1.elapsed().as_secs_f64();
    let h_m1 = extract_river_graph(&vg, &z_m1, &dom.rw, &dom.outlet, 10.0);

    // ---------------------------------------------------------------------
    // M2: NAIVE HARD PRIMER INTO K5 (DRAWN ON RAW K3 BASE -> C3 + C1a/C1b)
    // ---------------------------------------------------------------------
    let t2 = Instant::now();
    let mut zb_m2 = dom.zb.clone();
    let bed_m2 = graded_bed_profile(&vg, &path_naive, &dom.zb);
    let (dist_m2, near_m2) = path_distance_field(&vg, &path_naive, 10.0);
    let mut k_boost_m2 = vec![1.0; CW * CH];
    let mut forced_m2 = vec![u32::MAX; CW * CH];
    for i in 0..path_naive.len().saturating_sub(1) {
        forced_m2[path_naive[i]] = path_naive[i + 1] as u32;
    }
    for p in 0..CW * CH {
        if dom.outlet[p] || dist_m2[p] > 8.0 { continue; }
        let idx = near_m2[p];
        let env = bed_m2[idx] + 180.0 * dist_m2[p];
        let w = 1.0 - smoothstep(0.0, 6.5, dist_m2[p]);
        zb_m2[p] = (zb_m2[p] * (1.0 - w) + env.min(zb_m2[p]) * w).max(EPS);
        k_boost_m2[p] = 1.0 + 2.4 * (1.0 - smoothstep(0.0, 5.0, dist_m2[p]));
    }
    let cfg_m2 = K5PrimerCfg {
        rounds: 4, steps_per_round: 5, k_dt: 0.05, diff_kappa: 0.05, breach_max_m: 500.0,
        k_boost: Some(&k_boost_m2), primer_rounds: 3, forced_next: Some(&forced_m2),
        lock_w: None, z_anchor: None, inflow_area: None,
    };
    let z_m2 = solve_voro_k5_flex(&vg, &zb_m2, &dom.k, &dom.u, &dom.rw, &dom.outlet, &cfg_m2);
    let t_m2 = t2.elapsed().as_secs_f64();
    let h_m2 = extract_river_graph(&vg, &z_m2, &dom.rw, &dom.outlet, 10.0);

    // ---------------------------------------------------------------------
    // M3a: EROSION-INFORMED SOFT PRIMER INTO K5 (FREE CAPTURE -> C2/C3 SOLVED, C1b)
    // ---------------------------------------------------------------------
    let t3a = Instant::now();
    let mut zb_m3a = dom.zb.clone();
    let bed_m3a = graded_bed_profile(&vg, &path_phys, &dom.zb);
    let (dist_m3a, near_m3a) = path_distance_field(&vg, &path_phys, 14.0);
    let mut k_boost_m3a = vec![1.0; CW * CH];
    for p in 0..CW * CH {
        if dom.outlet[p] || dist_m3a[p] > 12.0 { continue; }
        let idx = near_m3a[p];
        // Broad gentle valley pre-breach envelope (allows natural slope & meanders!)
        let env = bed_m3a[idx] + 95.0 * dist_m3a[p].powf(1.18);
        let w = 0.88 * (1.0 - smoothstep(0.5, 11.0, dist_m3a[p]));
        zb_m3a[p] = (zb_m3a[p] * (1.0 - w) + env.min(zb_m3a[p]) * w).max(EPS);
        // Soft erodibility boost ONLY in early rounds (0..2), then free K5 erosion (2..4)!
        k_boost_m3a[p] = 1.0 + 1.8 * (1.0 - smoothstep(0.0, 6.5, dist_m3a[p]));
    }
    let cfg_m3a = K5PrimerCfg {
        rounds: 4, steps_per_round: 5, k_dt: 0.05, diff_kappa: 0.05, breach_max_m: 500.0,
        k_boost: Some(&k_boost_m3a), primer_rounds: 2, forced_next: None,
        lock_w: None, z_anchor: None, inflow_area: None,
    };
    let z_m3a = solve_voro_k5_flex(&vg, &zb_m3a, &dom.k, &dom.u, &dom.rw, &dom.outlet, &cfg_m3a);
    let t_m3a = t3a.elapsed().as_secs_f64();
    let h_m3a = extract_river_graph(&vg, &z_m3a, &dom.rw, &dom.outlet, 10.0);

    // ---------------------------------------------------------------------
    // M3b: SCOPED SOFT PRIMER + PROTECTED BASIN LOCK (CONTROLS C1a & RE-BAKE!)
    //      Protects Basin #3 (North Ocean) & distant unrelated basins outside active scope
    // ---------------------------------------------------------------------
    let t3b = Instant::now();
    let mut zb_m3b = dom.zb.clone();
    let bed_m3b = graded_bed_profile(&vg, &path_scoped, &dom.zb);
    let (dist_m3b, near_m3b) = path_distance_field(&vg, &path_scoped, 14.0);
    let mut k_boost_m3b = vec![1.0; CW * CH];

    // Active Edit Domain = Basin #1 (designated donor) U Primer Corridor MINUS Protected Basin #3 (North)!
    let mut active_seeds = Vec::new();
    for p in 0..CW * CH {
        if dom.outlet[p] { continue; }
        let bo = h_m0.basin_outlet[p];
        let in_b1 = bo != u32::MAX
            && (vg.px[bo as usize] - vg.px[b1_outlet as usize]).hypot(vg.py[bo as usize] - vg.py[b1_outlet as usize]) <= 4.0;
        let in_corridor = dist_m3b[p] <= 12.0;
        if (in_b1 || in_corridor) && !b3_mask[p] {
            active_seeds.push(p);
        }
    }
    let (dist_from_active, _) = path_distance_field(&vg, &active_seeds, 8.0);
    for p in 0..CW * CH {
        if dom.outlet[p] { continue; }
        let l = smoothstep(0.5, 5.5, dist_from_active[p]);
        if dist_m3b[p] <= 12.0 && !b3_mask[p] {
            let idx = near_m3b[p];
            let env = bed_m3b[idx] + 95.0 * dist_m3b[p].powf(1.18);
            let w = 0.88 * (1.0 - smoothstep(0.5, 11.0, dist_m3b[p])) * (1.0 - l);
            zb_m3b[p] = (zb_m3b[p] * (1.0 - w) + env.min(zb_m3b[p]) * w).max(EPS);
            k_boost_m3b[p] = 1.0 + 1.8 * (1.0 - smoothstep(0.0, 6.5, dist_m3b[p])) * (1.0 - l);
        }
    }
    let cfg_m3b = K5PrimerCfg {
        rounds: 4, steps_per_round: 5, k_dt: 0.05, diff_kappa: 0.05, breach_max_m: 500.0,
        k_boost: Some(&k_boost_m3b), primer_rounds: 2, forced_next: None,
        lock_w: None, z_anchor: None, inflow_area: None,
    };
    let mut z_m3b = solve_voro_k5_flex(&vg, &zb_m3b, &dom.k, &dom.u, &dom.rw, &dom.outlet, &cfg_m3b);
    // Clean watershed-scoped regional re-bake blend: outside the Active Edit Domain (including all of Protected Basin #3
    // and distant continents/basins), keep the settled M0 terrain 100% locked across a smooth 50km divide transition!
    for p in 0..CW * CH {
        if dom.outlet[p] { continue; }
        let l = smoothstep(0.5, 5.5, dist_from_active[p]);
        if l > 0.0 {
            z_m3b[p] = z_m3b[p] * (1.0 - l) + z_m0[p] * l;
        }
    }
    let t_m3b = t3b.elapsed().as_secs_f64();
    let h_m3b = extract_river_graph(&vg, &z_m3b, &dom.rw, &dom.outlet, 10.0);

    // Detect the exact emergent sea outlet of the new Grand River (largest area gain near P2 coast!)
    let detect_emergent_outlet = |cur: &HydroGraph, target_out: u32| -> u32 {
        let (tx, ty) = (vg.px[target_out as usize], vg.py[target_out as usize]);
        let mut base_a: HashMap<u32, f64> = HashMap::new();
        let mut cur_a: HashMap<u32, f64> = HashMap::new();
        for p in 0..CW * CH {
            if dom.outlet[p] { continue; }
            let akm = vg.area_m2[p] * 1e-6;
            if h_m0.basin_outlet[p] != u32::MAX { *base_a.entry(h_m0.basin_outlet[p]).or_insert(0.0) += akm; }
            if cur.basin_outlet[p] != u32::MAX { *cur_a.entry(cur.basin_outlet[p]).or_insert(0.0) += akm; }
        }
        let mut best_out = target_out;
        let mut best_gain = 0.0;
        for (&bo, &ac) in &cur_a {
            let (bx, by) = (vg.px[bo as usize], vg.py[bo as usize]);
            let d = (bx - tx).hypot(by - ty);
            if d <= 85.0 && bx < 235.0 && by > 95.0 {
                let gain = ac - base_a.get(&bo).copied().unwrap_or(0.0);
                if gain > best_gain {
                    best_gain = gain;
                    best_out = bo;
                }
            }
        }
        best_out
    };

    let out_m1 = detect_emergent_outlet(&h_m1, new_outlet_naive);
    let out_m2 = detect_emergent_outlet(&h_m2, new_outlet_naive);
    let out_m3a = detect_emergent_outlet(&h_m3a, new_outlet_phys);
    let out_m3b = detect_emergent_outlet(&h_m3b, new_outlet_scoped);
    println!("[outlets] M1=({},{}) M2=({},{}) M3a=({},{}) M3b=({},{})",
        out_m1 as usize % CW, out_m1 as usize / CW,
        out_m2 as usize % CW, out_m2 as usize / CW,
        out_m3a as usize % CW, out_m3a as usize / CW,
        out_m3b as usize % CW, out_m3b as usize / CW,
    );

    // ---------------------------------------------------------------------
    // COLLECT & PRINT FULL C1 / C2 / C3 METRIC TABLE
    // ---------------------------------------------------------------------
    let metrics = vec![
        compute_metrics("M0_BASELINE", &vg, &dom.outlet, &dom.zb, &h_m0, &h_m0, &path_phys, b1_outlet, b3_outlet, out_m3a, t_m0),
        compute_metrics("M1_POST_K5", &vg, &dom.outlet, &dom.zb, &h_m0, &h_m1, &path_naive, b1_outlet, b3_outlet, out_m1, t_m1),
        compute_metrics("M2_NAIVE_PRIMER", &vg, &dom.outlet, &dom.zb, &h_m0, &h_m2, &path_naive, b1_outlet, b3_outlet, out_m2, t_m2),
        compute_metrics("M3a_SOFT_PRIMER", &vg, &dom.outlet, &dom.zb, &h_m0, &h_m3a, &path_phys, b1_outlet, b3_outlet, out_m3a, t_m3a),
        compute_metrics("M3b_SCOPED_PRIMER", &vg, &dom.outlet, &dom.zb, &h_m0, &h_m3b, &path_scoped, b1_outlet, b3_outlet, out_m3b, t_m3b),
    ];

    println!("\n{:<18} | {:>8} | {:>6} | {:>6} | {:>6} | {:>6} | {:>5} | {:>6} | {:>8} | {:>6} | {:>6} | {:>5} | {:>6} | {:>5}",
        "Mode", "NewKm2", "B1Loss", "B3Loss", "Swtch%", "ColDr%", "Tribs", "Inwd%", "ValKm2", "Rebk%", "MaxCut", "Sinu", "Fidel%", "Time");
    println!("{}", "-".repeat(134));
    for m in &metrics {
        println!("{:<18} | {:>8.0} | {:>5.1}% | {:>5.1}% | {:>5.1}% | {:>5.1}% | {:>5} | {:>5.1}% | {:>8.0} | {:>5.1}% | {:>5.0}m | {:>5.2} | {:>5.1}% | {:>4.2}s",
            m.name, m.new_river_km2, m.b1_loss_pct, m.b3_loss_pct, m.switched_land_pct,
            m.collateral_drift_pct, m.captured_tribs, m.corridor_inward_pct,
            m.valley_footprint_km2, m.rebake_blast_pct, m.max_barrier_cut_m, m.sinuosity,
            m.capture_fidelity_pct, m.solve_s);
    }

    // Save View 1 (Terrain + RG), View 2 (Watershed Piracy), View 3 (Delta-Z Blast Radius)
    let zbox = Some((ZX0, ZY0, ZX0 + ZSPAN, ZY0 + ZSPAN));
    render_terrain_rg(&vg, &h_m0, &dom.outlet, None, zbox, &WAYPOINTS, "M0 BASELINE VORONOI K5 + RG0 (5000 KM)", 2.8, 2)
        .write_png(&out_dir.join("v1_M0_baseline.png")).unwrap();
    render_terrain_rg(&vg, &h_m1, &dom.outlet, Some(&path_naive), zbox, &WAYPOINTS, "M1 POST-K5 OUTPUT (C2: ARTIFICIAL SLOT)", 2.8, 2)
        .write_png(&out_dir.join("v1_M1_post_k5.png")).unwrap();
    render_terrain_rg(&vg, &h_m2, &dom.outlet, Some(&path_naive), zbox, &WAYPOINTS, "M2 NAIVE HARD PRIMER INTO K5 (C3 + C1)", 2.8, 2)
        .write_png(&out_dir.join("v1_M2_naive_primer.png")).unwrap();
    render_terrain_rg(&vg, &h_m3a, &dom.outlet, Some(&path_phys), zbox, &WAYPOINTS, "M3a SOFT PHYSICS PRIMER (FREE C1b)", 2.8, 2)
        .write_png(&out_dir.join("v1_M3a_soft_primer.png")).unwrap();
    render_terrain_rg(&vg, &h_m3b, &dom.outlet, Some(&path_scoped), zbox, &WAYPOINTS, "M3b SCOPED PRIMER (BASIN #3 LOCKED)", 2.8, 2)
        .write_png(&out_dir.join("v1_M3b_scoped_primer.png")).unwrap();

    render_piracy_map(&vg, &h_m0, &h_m0, &dom.outlet, out_m3a, Some(b3_outlet), true, "M0 NATURAL BASINS (B1=BLUE B3=PURPLE)")
        .write_png(&out_dir.join("v2_M0_basins.png")).unwrap();
    render_piracy_map(&vg, &h_m0, &h_m1, &dom.outlet, out_m1, Some(b3_outlet), false, "M1 POST-K5: ORANGE=CAPTURED (NO K5)")
        .write_png(&out_dir.join("v2_M1_piracy.png")).unwrap();
    render_piracy_map(&vg, &h_m0, &h_m2, &dom.outlet, out_m2, Some(b3_outlet), false, "M2 NAIVE PRIMER: PIRATES B1 + B3")
        .write_png(&out_dir.join("v2_M2_piracy.png")).unwrap();
    render_piracy_map(&vg, &h_m0, &h_m3a, &dom.outlet, out_m3a, Some(b3_outlet), false, "M3a SOFT PRIMER: FREE B1 + B3 CAPTURE")
        .write_png(&out_dir.join("v2_M3a_piracy.png")).unwrap();
    render_piracy_map(&vg, &h_m0, &h_m3b, &dom.outlet, out_m3b, Some(b3_outlet), false, "M3b SCOPED LOCK: B1 ONLY, B3 SAFE!")
        .write_png(&out_dir.join("v2_M3b_piracy.png")).unwrap();

    render_dz_map(&vg, &z_m0, &z_m1, &dom.outlet, "M1 DELTA-Z: NARROW SLOT ONLY (C2)")
        .write_png(&out_dir.join("v3_M1_dz.png")).unwrap();
    render_dz_map(&vg, &z_m0, &z_m2, &dom.outlet, "M2 DELTA-Z: STRAIGHT CUT + STARVED")
        .write_png(&out_dir.join("v3_M2_dz.png")).unwrap();
    render_dz_map(&vg, &z_m0, &z_m3a, &dom.outlet, "M3a DELTA-Z: SCULPTED VALLEY + TRIBS")
        .write_png(&out_dir.join("v3_M3a_dz.png")).unwrap();
    render_dz_map(&vg, &z_m0, &z_m3b, &dom.outlet, "M3b DELTA-Z: CONTAINED RE-BAKE ZONE")
        .write_png(&out_dir.join("v3_M3b_dz.png")).unwrap();

    // ---------------------------------------------------------------------
    // 4X REGIONAL VORONOI ZOOM OVER CORDILLERA GORGE & CAPTURE JUNCTION
    // (1,251 km x 1,251 km, 512x512 Voronoi sites, dx ~ 2.44 km)
    // ---------------------------------------------------------------------
    let zs0 = S0 + (ZX0 as f64 / CW as f64) * (S1 - S0);
    let zs1 = S0 + ((ZX0 + ZSPAN) as f64 / CW as f64) * (S1 - S0);
    let zt1 = T1 - (ZY0 as f64 / CH as f64) * (T1 - T0);
    let zt0 = T1 - ((ZY0 + ZSPAN) as f64 / CH as f64) * (T1 - T0);
    let dx_z = SEED_WORLD_RADIUS_M * std::f64::consts::FRAC_PI_2 * ((zs1 - zs0) / 2.0) / ZW as f64;
    println!("\n=== 4X REGIONAL GORGE & CAPTURE ZOOM ({}x{}, dx={:.0}m, ~{:.0}km) ===", ZW, ZH, dx_z, dx_z * ZW as f64 / 1000.0);

    let vg_z = build_voronoi(ZW, ZH, dx_z, SEED ^ 0xB007_CAFE, 1, threads);
    let dom_z = load_or_sample_domain("face2_gorge_zoom_512_v2", &vg_z, zs0, zs1, zt0, zt1, threads);
    let scale_z = ZSPAN as f64 / ZW as f64; // 0.25

    // Helper: cascade continental Voronoi delta + inherited upstream discharge into 4x regional Voronoi
    let run_zoom_cascade = |z_cont: &[f64], area_cont: &[f64], is_post_only: bool, path_c: Option<&[usize]>| -> HydroGraph {
        let n = ZW * ZH;
        let delta_c: Vec<f64> = z_cont.iter().zip(dom.zb.iter()).map(|(zc, zb)| zc - zb).collect();
        let mut z_init = vec![0.0; n];
        let mut inflow = vec![0.0; n];
        let rows = ZH.div_ceil(threads);
        std::thread::scope(|sc| {
            let (vgc, vgz, dc, ac, zbz, outz) = (&vg, &vg_z, &delta_c, area_cont, &dom_z.zb, &dom_z.outlet);
            let mut hs = Vec::new();
            for ti in 0..threads {
                let y0 = (ti * rows).min(ZH);
                let y1 = ((ti + 1) * rows).min(ZH);
                hs.push(sc.spawn(move || {
                    let cnt = (y1 - y0) * ZW;
                    let mut zi = Vec::with_capacity(cnt);
                    let mut inf = Vec::with_capacity(cnt);
                    for j in y0..y1 {
                        for i in 0..ZW {
                            let p = j * ZW + i;
                            let cx = ZX0 as f64 + vgz.px[p] * scale_z;
                            let cy = ZY0 as f64 + vgz.py[p] * scale_z;
                            let d = eval_voro_mls(vgc, dc, cx, cy, 1.9);
                            zi.push(if outz[p] { zbz[p] } else { (zbz[p] + d).max(EPS) });
                            // Inject continental upstream drainage on the eastern/northern/southern inflow rim (24 fine cells = 6 coarse)
                            let on_rim = i + 24 >= ZW || j < 24 || j + 24 >= ZH;
                            let a_in = if on_rim && !outz[p] {
                                eval_voro_mls(vgc, ac, cx, cy, 1.8).max(0.0) * 0.25
                            } else {
                                0.0
                            };
                            inf.push(a_in);
                        }
                    }
                    (zi, inf)
                }));
            }
            let mut off = 0;
            for hnd in hs {
                let (zi, inf) = hnd.join().unwrap();
                let len = zi.len();
                z_init[off..off + len].copy_from_slice(&zi);
                inflow[off..off + len].copy_from_slice(&inf);
                off += len;
            }
        });

        let z_fin = if is_post_only {
            // M1 post-K5: run M0 fine erosion FIRST (already passed via z_m0 delta? No, carve sharp slot directly on M0 zoom!)
            // Here we run fine K5 on M0 zoom, then stamp the sharp artificial slot!
            let cfg_z = K5PrimerCfg {
                rounds: 3, steps_per_round: 4, k_dt: 0.035, diff_kappa: 0.04, breach_max_m: 300.0,
                k_boost: None, primer_rounds: 0, forced_next: None, lock_w: None, z_anchor: None, inflow_area: Some(&inflow),
            };
            let mut zz = solve_voro_k5_flex(&vg_z, &z_init, &dom_z.k, &dom_z.u, &dom_z.rw, &dom_z.outlet, &cfg_z);
            if let Some(pc) = path_c {
                // Project continental naive path into fine zoom coords & stamp rigid V-trench!
                let bed_c = graded_bed_profile(&vg, pc, &z_m0);
                let mut pts = Vec::new();
                for (k, &cp) in pc.iter().enumerate() {
                    let fx = (vg.px[cp] - ZX0 as f64) / scale_z;
                    let fy = (vg.py[cp] - ZY0 as f64) / scale_z;
                    pts.push((fx, fy, bed_c[k]));
                }
                for p in 0..n {
                    if dom_z.outlet[p] { continue; }
                    let (x, y) = (vg_z.px[p], vg_z.py[p]);
                    let mut best_d = f64::INFINITY;
                    let mut best_b = 0.0;
                    for seg in pts.windows(2) {
                        let d = point_seg_dist(x, y, seg[0].0, seg[0].1, seg[1].0, seg[1].1);
                        if d < best_d {
                            best_d = d;
                            best_b = 0.5 * (seg[0].2 + seg[1].2);
                        }
                    }
                    if best_d < 9.0 {
                        let wall = best_b + 115.0 * best_d.powf(1.35);
                        let w = 1.0 - smoothstep(1.5, 9.0, best_d);
                        zz[p] = zz[p].min(zz[p] * (1.0 - w) + wall.min(zz[p]) * w).max(EPS);
                    }
                }
            }
            zz
        } else {
            let cfg_z = K5PrimerCfg {
                rounds: 3, steps_per_round: 4, k_dt: 0.035, diff_kappa: 0.04, breach_max_m: 300.0,
                k_boost: None, primer_rounds: 0, forced_next: None, lock_w: None, z_anchor: None, inflow_area: Some(&inflow),
            };
            solve_voro_k5_flex(&vg_z, &z_init, &dom_z.k, &dom_z.u, &dom_z.rw, &dom_z.outlet, &cfg_z)
        };
        extract_river_graph(&vg_z, &z_fin, &dom_z.rw, &dom_z.outlet, 14.0)
    };

    let hz_m0 = run_zoom_cascade(&z_m0, &h_m0.area_mfd, false, None);
    let hz_m1 = run_zoom_cascade(&z_m0, &h_m0.area_mfd, true, Some(&path_naive));
    let hz_m2 = run_zoom_cascade(&z_m2, &h_m2.area_mfd, false, None);
    let hz_m3a = run_zoom_cascade(&z_m3a, &h_m3a.area_mfd, false, None);
    let hz_m3b = run_zoom_cascade(&z_m3b, &h_m3b.area_mfd, false, None);

    let zoom_wp: Vec<(f64, f64)> = WAYPOINTS.iter().map(|&(wx, wy)| ((wx - ZX0 as f64) / scale_z, (wy - ZY0 as f64) / scale_z))
        .filter(|&(x, y)| x >= 0.0 && y >= 0.0 && x < ZW as f64 && y < ZH as f64)
        .collect();

    render_terrain_rg(&vg_z, &hz_m0, &dom_z.outlet, None, None, &zoom_wp, "ZOOM 4X: M0 BASELINE (1250KM, 2.4KM)", 1.9, 2)
        .write_png(&out_dir.join("v4_M0_zoom.png")).unwrap();
    render_terrain_rg(&vg_z, &hz_m1, &dom_z.outlet, None, None, &zoom_wp, "ZOOM 4X: M1 POST-K5 SLOT (C2)", 1.9, 2)
        .write_png(&out_dir.join("v4_M1_zoom.png")).unwrap();
    render_terrain_rg(&vg_z, &hz_m2, &dom_z.outlet, None, None, &zoom_wp, "ZOOM 4X: M2 NAIVE PRIMER (C3)", 1.9, 2)
        .write_png(&out_dir.join("v4_M2_zoom.png")).unwrap();
    render_terrain_rg(&vg_z, &hz_m3a, &dom_z.outlet, None, None, &zoom_wp, "ZOOM 4X: M3a SOFT PRIMER (ORGANIC)", 1.9, 2)
        .write_png(&out_dir.join("v4_M3a_zoom.png")).unwrap();
    render_terrain_rg(&vg_z, &hz_m3b, &dom_z.outlet, None, None, &zoom_wp, "ZOOM 4X: M3b SCOPED PRIMER (CLEAN)", 1.9, 2)
        .write_png(&out_dir.join("v4_M3b_zoom.png")).unwrap();

    println!("\n[done] All 19 panels written to {} in {:.1}s", out_dir.display(), t_all.elapsed().as_secs_f64());
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let threads = 4;
    if args.iter().any(|a| a == "--run") {
        run_experiment(threads);
    } else {
        run_experiment(threads);
    }
}
