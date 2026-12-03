//! S-Erosion-6 E2: the fit of the learned directional read (RAISR, `planet_generators::o3_raisr`) on USGS 3DEP 1 m lidar, with CON-27 provenance. CPU only, read only, deterministic (a fixed order of every
//! sum, no threads, `libm` for the features).
//!
//! `raisr_fit inspect FILE...` decodes tiles and prints what they hold.
//! `raisr_fit fit --train A.tif,B.tif --holdout C.tif,D.tif --out DIR [--trench 3.0] [--carve-cells 15] [--ridge 0.02] [--min-samples 72] [--code-rev SHA]` fits the tables on the training tiles, writes
//! `DIR/o3_raisr_tables.bin` and `DIR/fit.json` (the inputs' sizes and hashes, the parameters, the cuts, the counts) and reports the error against the plain upsample on the held-out tiles.
//!
//! The data: a 10 km tile at 1 m is box-averaged to 6 m (the truth `S`), a block of 17 x 17 6 m pixels is one 102 m cell. The base `Bc` is the block mean; the stored change `L` of a cell is the surface at its
//! centre pixel less `Bc`, less a one-cell D8 trench (the channels of the point-sampled surface, flow accumulation of `--carve-cells` cells or more, `--trench` metres deep: the staircase K7's raster burn
//! leaves). The target of a node (a quarter cell from the cell centre, 25.5 m) is the surface there (bilinear in the 6 m truth) less `Bc` read by the plain upsample; the input patch is the plain
//! upsample of `L`. So the filters learn to turn a one-cell D8 trench of a point-sampled surface into the smooth gully the lidar shows, from a 5 x 5 window of the plain upsample.
#![allow(clippy::needless_range_loop, clippy::manual_range_contains)] // SPIKE-149 (explorer): the lints of this lane's example, silenced on the merge so the branch passes prepush
use std::path::{Path, PathBuf};
use std::time::Instant;

use planet_core::{Face, EARTH_RADIUS_M};
use planet_generators::bake::k7::{k7_tile, K7Params, RegionField};
use planet_generators::bake::tile::{dequantise, quantise, TileGrid, TileId};
use planet_generators::o3_raisr::{self as raisr, Patch, Tables, BUCKETS, FREE, PATCH, PHASES, UP};
use planet_testkit::dem3dep;

const BLOCK: usize = 17;
/// Pixels of a 10 km tile's first 6 m pixel: the files carry 6 pixels of overlap on a side.
const EDGE_PX: usize = 6;
const LR: usize = 98;

fn fnv(bytes: &[u8]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for &b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

struct Prepared {
    /// Cells a side of the 102 m grid, and the 6 m pixel at which the first block starts (the degradation's phase).
    lr: usize,
    off: (usize, usize),
    /// The base (block mean), `LR x LR`, NaN where any pixel of the block was no-data.
    bc: Vec<f64>,
    /// The change of a cell: the centre pixel less the base less the D8 trench, NaN where not valid.
    l: Vec<f64>,
}

/// The 6 m truth of a tile and its name.
struct Truth {
    name: String,
    s6: Vec<f64>,
}

const N6: usize = LR * BLOCK;

fn load(path: &Path) -> Truth {
    let dem = dem3dep::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    assert!(
        dem.width >= EDGE_PX + N6 * 6 && dem.height >= EDGE_PX + N6 * 6 && (dem.pixel_m - 1.0).abs() < 1e-9,
        "{}: not a 1 m tile of 10 km",
        path.display()
    );
    let mut s6 = vec![f64::NAN; N6 * N6];
    for r in 0..N6 {
        for c in 0..N6 {
            let (mut sum, mut ok) = (0.0f64, true);
            'px: for dr in 0..6 {
                let row = (EDGE_PX + r * 6 + dr) * dem.width + EDGE_PX + c * 6;
                for dc in 0..6 {
                    let v = dem.data[row + dc];
                    if v.is_nan() {
                        ok = false;
                        break 'px;
                    }
                    sum += f64::from(v);
                }
            }
            if ok {
                s6[r * N6 + c] = sum / 36.0;
            }
        }
    }
    Truth { name: path.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned()), s6 }
}

/// The 102 m grid of a truth whose first block starts at the 6 m pixel `off` (row, column): a phase of the degradation.
fn lr_grid(tr: &Truth, off: (usize, usize), degrade: Degrade) -> Prepared {
    let lr = (N6 - off.0.max(off.1)) / BLOCK;
    let mut bc = vec![f64::NAN; lr * lr];
    let mut point = vec![f64::NAN; lr * lr];
    for j in 0..lr {
        for i in 0..lr {
            let (mut sum, mut ok) = (0.0f64, true);
            for r in 0..BLOCK {
                for c in 0..BLOCK {
                    let v = tr.s6[(off.0 + j * BLOCK + r) * N6 + off.1 + i * BLOCK + c];
                    if v.is_nan() {
                        ok = false;
                    }
                    sum += v;
                }
            }
            if ok {
                bc[j * lr + i] = sum / (BLOCK * BLOCK) as f64;
                point[j * lr + i] = tr.s6[(off.0 + j * BLOCK + BLOCK / 2) * N6 + off.1 + i * BLOCK + BLOCK / 2];
            }
        }
    }
    let l: Vec<f64> = match degrade {
        Degrade::Trench(trench, carve_cells) => {
            let depth = d8_trench(&point, lr, carve_cells, trench);
            (0..lr * lr).map(|k| point[k] - bc[k] - depth[k]).collect()
        }
        Degrade::K7 => k7_change(&bc, lr),
    };
    Prepared { lr, off, bc, l }
}

/// How the 102 m grid's change `L` is made from a truth tile.
#[derive(Clone, Copy)]
enum Degrade {
    /// The point-sampled surface less the block mean less a one-cell D8 trench (round 1): the trench's depth in metres and the flow accumulation, in cells, it begins at.
    Trench(f64, f64),
    /// K7 as main runs it (`bake::k7::k7_tile`, `K7Params::standard`, no channels: the H1 raster burn is the deprecated rivers mode) on the box-sampled surface, `L` the stored change (0.25 m steps).
    K7,
}

/// The cells a K7 tile's core and halo are in this tool's small grid: the face's 102 m lattice (98,304 cells an edge, as main's), tiles of 16 cells with a halo of 7 (K7 without channels needs none).
const K7_FACE_CELLS: usize = 98_304;
const K7_TILE: usize = 16;
const K7_HALO: usize = 7;
const K7_TI0: usize = 1500;

/// `L` of K7 on the box-sampled 102 m surface `bc` (`lr x lr`, NaN where a block had no-data): the surface is both K7's base `B` and its start (the regional change 0), the window of each 16-cell
/// tile reads the surface mirrored beyond the grid's edge, a no-data cell takes its nearest valid cell's value in a halo; a tile with a no-data cell within 3 cells of its core is not run (NaN).
fn k7_change(bc: &[f64], lr: usize) -> Vec<f64> {
    let mut filled = bc.to_vec();
    // nearest valid cell, by growing rings (a halo's cells only)
    for k in 0..lr * lr {
        if filled[k].is_nan() {
            let (i, j) = ((k % lr) as i64, (k / lr) as i64);
            'rings: for r in 1..=lr as i64 {
                for (dj, di) in (-r..=r).flat_map(|a| [(-r, a), (r, a), (a, -r), (a, r)]) {
                    let (ni, nj) = (i + di, j + dj);
                    if ni >= 0 && nj >= 0 && ni < lr as i64 && nj < lr as i64 && !bc[nj as usize * lr + ni as usize].is_nan() {
                        filled[k] = bc[nj as usize * lr + ni as usize];
                        break 'rings;
                    }
                }
            }
        }
    }
    let mirror = |k: i64| -> usize {
        let period = 2 * (lr as i64 - 1);
        let m = k.rem_euclid(period);
        (if m < lr as i64 { m } else { period - m }) as usize
    };
    let g = TileGrid { cells: K7_FACE_CELLS, tile: K7_TILE, halo: K7_HALO, radius_m: EARTH_RADIUS_M };
    let k7p = K7Params::standard(14, 0.0);
    let w = g.window();
    let mut l = vec![f64::NAN; lr * lr];
    for cy in (0..lr - K7_TILE + 1).step_by(K7_TILE) {
        for cx in (0..lr - K7_TILE + 1).step_by(K7_TILE) {
            let near_nodata = (cy.saturating_sub(3)..(cy + K7_TILE + 3).min(lr))
                .any(|j| (cx.saturating_sub(3)..(cx + K7_TILE + 3).min(lr)).any(|i| bc[j * lr + i].is_nan()));
            if near_nodata {
                continue;
            }
            let (ti, tj) = (K7_TI0 + cx / K7_TILE, K7_TI0 + cy / K7_TILE);
            let (i0, j0) = ((ti * K7_TILE - K7_HALO) as i64, (tj * K7_TILE - K7_HALO) as i64);
            let mut data = vec![0f32; w * w];
            for wy in 0..w {
                for wx in 0..w {
                    data[wy * w + wx] =
                        filled[mirror(cy as i64 + wy as i64 - K7_HALO as i64) * lr + mirror(cx as i64 + wx as i64 - K7_HALO as i64)] as f32;
                }
            }
            let field = RegionField::new(Face(0), K7_FACE_CELLS, (i0, j0), w, w, data);
            let base = |d: planet_core::Vec3| field.at(d);
            let zero = |_: planet_core::Vec3| 0.0;
            let res = k7_tile(&g, TileId { face: Face(0), ti: ti as u32, tj: tj as u32 }, &base, &zero, &[], &k7p, 1);
            let stored = dequantise(&quantise(&res.change));
            for y in 0..K7_TILE {
                for x in 0..K7_TILE {
                    l[(cy + y) * lr + cx + x] = f64::from(stored[y * K7_TILE + x]);
                }
            }
        }
    }
    if std::env::var_os("RAISR_DEBUG").is_some() {
        let valid_blocks = bc.iter().filter(|v| !v.is_nan()).count();
        eprintln!("k7: {} of {} cells have a change ({} blocks valid)", l.iter().filter(|v| !v.is_nan()).count(), lr * lr, valid_blocks);
    }
    l
}

/// The depth of the one-cell D8 trench at every cell of the point-sampled surface: where the D8 flow accumulation reaches `carve_cells` cells, `trench` metres, else 0.
fn d8_trench(z: &[f64], lr: usize, carve_cells: f64, trench: f64) -> Vec<f64> {
    let mut dirs = vec![usize::MAX; lr * lr];
    for j in 0..lr {
        for i in 0..lr {
            let k = j * lr + i;
            if z[k].is_nan() {
                continue;
            }
            let mut best = (0.0f64, usize::MAX);
            for (dj, di) in [(-1i64, -1i64), (-1, 0), (-1, 1), (0, -1), (0, 1), (1, -1), (1, 0), (1, 1)] {
                let (nj, ni) = (j as i64 + dj, i as i64 + di);
                if nj < 0 || ni < 0 || nj >= lr as i64 || ni >= lr as i64 {
                    continue;
                }
                let n = nj as usize * lr + ni as usize;
                if z[n].is_nan() {
                    continue;
                }
                let drop = (z[k] - z[n]) / if dj != 0 && di != 0 { core::f64::consts::SQRT_2 } else { 1.0 };
                if drop > best.0 {
                    best = (drop, n);
                }
            }
            dirs[k] = best.1;
        }
    }
    // accumulate from the highest cell down (ties by index): a fixed order
    let mut order: Vec<usize> = (0..lr * lr).filter(|&k| !z[k].is_nan()).collect();
    order.sort_by(|&a, &b| z[b].total_cmp(&z[a]).then(a.cmp(&b)));
    let mut acc = vec![1.0f64; lr * lr];
    for &k in &order {
        if dirs[k] != usize::MAX {
            acc[dirs[k]] += acc[k];
        }
    }
    (0..lr * lr).map(|k| if !z[k].is_nan() && acc[k] >= carve_cells { trench } else { 0.0 }).collect()
}

fn bilinear(s: &[f64], r: f64, c: f64) -> f64 {
    let (r0, c0) = (libm::floor(r) as i64, libm::floor(c) as i64);
    if r0 < 0 || c0 < 0 || r0 + 1 >= N6 as i64 || c0 + 1 >= N6 as i64 {
        return f64::NAN;
    }
    let (fr, fc) = (r - r0 as f64, c - c0 as f64);
    let at = |dr: i64, dc: i64| s[(r0 + dr) as usize * N6 + (c0 + dc) as usize];
    (1.0 - fr) * ((1.0 - fc) * at(0, 0) + fc * at(0, 1)) + fr * ((1.0 - fc) * at(1, 0) + fc * at(1, 1))
}

/// The quarter-cell grid of a prepared tile: the plain upsample of `L` and of `Bc`, and the surface at every node.
struct Nodes {
    n: usize,
    up_l: Vec<f64>,
    target: Vec<f64>,
    /// Whether the node and the 7 x 7 patch round it lie on valid cells.
    ok: Vec<bool>,
}

fn nodes(p: &Prepared, s6: &[f64]) -> Nodes {
    let (lr, n) = (p.lr, p.lr * UP);
    let valid = |i: i64, j: i64| {
        i >= 0
            && j >= 0
            && i < lr as i64
            && j < lr as i64
            && !p.l[j as usize * lr + i as usize].is_nan()
            && !p.bc[j as usize * lr + i as usize].is_nan()
    };
    let l_at = |i: i64, j: i64| if valid(i, j) { p.l[j as usize * lr + i as usize] } else { 0.0 };
    let b_at = |i: i64, j: i64| if valid(i, j) { p.bc[j as usize * lr + i as usize] } else { 0.0 };
    let mut up_l = vec![0.0; n * n];
    let mut target = vec![f64::NAN; n * n];
    let mut ok = vec![false; n * n];
    for y in 0..n {
        for x in 0..n {
            up_l[y * n + x] = raisr::plain_node(&l_at, x as i64, y as i64);
        }
    }
    for y in 3..n - 3 {
        for x in 3..n - 3 {
            // the cells the patch reads: 3 nodes either side, a cell reads one below and two above
            let (ci0, ci1) = (((x - 3) / UP) as i64 - 1, ((x + 3) / UP) as i64 + 2);
            let (cj0, cj1) = (((y - 3) / UP) as i64 - 1, ((y + 3) / UP) as i64 + 2);
            if !(cj0..=cj1).all(|j| (ci0..=ci1).all(|i| valid(i, j))) {
                continue;
            }
            // the node's position in the 6 m truth: the cell centre pixel plus a quarter cell steps of 17 / 4 pixels
            let (r6, c6) = (
                p.off.0 as f64 + BLOCK as f64 * y as f64 / UP as f64 + (BLOCK / 2) as f64,
                p.off.1 as f64 + BLOCK as f64 * x as f64 / UP as f64 + (BLOCK / 2) as f64,
            );
            let s = bilinear(s6, r6, c6);
            if s.is_nan() {
                continue;
            }
            target[y * n + x] = s - raisr::plain_node(&b_at, x as i64, y as i64);
            ok[y * n + x] = true;
        }
    }
    Nodes { n, up_l, target, ok }
}

fn patch(nd: &Nodes, x: usize, y: usize) -> Patch {
    let mut p: Patch = [[0.0; PATCH]; PATCH];
    for (r, row) in p.iter_mut().enumerate() {
        for (c, v) in row.iter_mut().enumerate() {
            *v = nd.up_l[(y + r - 3) * nd.n + (x + c - 3)];
        }
    }
    p
}

fn tercile_cuts(mut v: Vec<f64>) -> [f64; 2] {
    v.sort_by(f64::total_cmp);
    if v.is_empty() {
        return [0.0, 0.0];
    }
    [v[v.len() / 3], v[2 * v.len() / 3]]
}

/// Solves `(a + lambda I) d = b` for a symmetric positive semi-definite `a` of side `FREE` by Cholesky in a fixed order; `None` when it is not positive definite.
fn solve(a: &[f64], b: &[f64], lambda: f64) -> Option<[f64; FREE]> {
    let mut l = [[0.0f64; FREE]; FREE];
    for i in 0..FREE {
        for j in 0..=i {
            let mut s = a[i * FREE + j] + if i == j { lambda } else { 0.0 };
            for k in 0..j {
                s -= l[i][k] * l[j][k];
            }
            if i == j {
                if s <= 0.0 || !s.is_finite() {
                    return None;
                }
                l[i][i] = libm::sqrt(s);
            } else {
                l[i][j] = s / l[j][j];
            }
        }
    }
    let mut y = [0.0f64; FREE];
    for i in 0..FREE {
        let mut s = b[i];
        for k in 0..i {
            s -= l[i][k] * y[k];
        }
        y[i] = s / l[i][i];
    }
    let mut x = [0.0f64; FREE];
    for i in (0..FREE).rev() {
        let mut s = y[i];
        for k in i + 1..FREE {
            s -= l[k][i] * x[k];
        }
        x[i] = s / l[i][i];
    }
    Some(x)
}

#[derive(Default, Clone)]
struct Err2 {
    n: u64,
    plain: f64,
    learned: f64,
}

impl Err2 {
    fn add(&mut self, plain: f64, learned: f64) {
        self.n += 1;
        self.plain += plain * plain;
        self.learned += learned * learned;
    }
    fn line(&self) -> String {
        let (p, l) = (libm::sqrt(self.plain / self.n.max(1) as f64), libm::sqrt(self.learned / self.n.max(1) as f64));
        format!("{} nodes: plain upsample RMSE {p:.4} m, learned {l:.4} m ({:+.1} %)", self.n, 100.0 * (l / p.max(1e-12) - 1.0))
    }
}

fn arg<'a>(args: &'a [String], key: &str) -> Option<&'a str> {
    args.iter().position(|a| a == key).and_then(|i| args.get(i + 1)).map(String::as_str)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("inspect") => {
            for f in &args[1..] {
                let t0 = Instant::now();
                let dem = dem3dep::read(&PathBuf::from(f)).unwrap_or_else(|e| panic!("{f}: {e}"));
                let (mut lo, mut hi, mut sum, mut n, mut nodata) = (f64::INFINITY, f64::NEG_INFINITY, 0.0f64, 0u64, 0u64);
                for &v in &dem.data {
                    if v.is_nan() {
                        nodata += 1;
                    } else {
                        lo = lo.min(f64::from(v));
                        hi = hi.max(f64::from(v));
                        sum += f64::from(v);
                        n += 1;
                    }
                }
                println!("{f}: {}x{} px of {} m, origin {:?}, {nodata} no-data, heights {lo:.1} to {hi:.1} m (mean {:.1}), decoded in {:.1} s", dem.width, dem.height, dem.pixel_m, dem.origin, sum / n.max(1) as f64, t0.elapsed().as_secs_f64());
            }
        }
        Some("fit") => fit(&args[1..]),
        _ => eprintln!("usage: raisr_fit inspect FILE... | fit --train A.tif,B.tif --holdout C.tif --out DIR [--trench 3.0] [--carve-cells 15] [--ridge 0.02] [--min-samples 72] [--code-rev SHA]"),
    }
}

/// A tile's nodes at every phase of the degradation (the 102 m grid's origin shifted by whole 6 m pixels).
struct Group {
    name: String,
    nodes: Vec<Nodes>,
}

fn groups(files: &[PathBuf], shifts: usize, degrade: Degrade) -> Vec<Group> {
    files
        .iter()
        .map(|f| {
            let tr = load(f);
            let nodes_: Vec<Nodes> = (0..shifts * shifts)
                .map(|k| {
                    let off = ((k / shifts) * BLOCK / shifts, (k % shifts) * BLOCK / shifts);
                    nodes(&lr_grid(&tr, off, degrade), &tr.s6)
                })
                .collect();
            println!(
                "{}: {} usable nodes over {} phases of the degradation",
                tr.name,
                nodes_.iter().map(|n| n.ok.iter().filter(|&&b| b).count()).sum::<usize>(),
                nodes_.len()
            );
            Group { name: tr.name, nodes: nodes_ }
        })
        .collect()
}

fn fit(args: &[String]) {
    let list =
        |k: &str| arg(args, k).map(|s| s.split(',').filter(|x| !x.is_empty()).map(PathBuf::from).collect::<Vec<_>>()).unwrap_or_default();
    let (train, hold) = (list("--train"), list("--holdout"));
    let out = PathBuf::from(arg(args, "--out").expect("--out DIR"));
    let num = |k: &str, d: f64| arg(args, k).map_or(d, |s| s.parse().unwrap_or_else(|_| panic!("{k} takes a number")));
    let (trench, carve, ridge, min_samples) =
        (num("--trench", 3.0), num("--carve-cells", 15.0), num("--ridge", 0.02), num("--min-samples", 72.0) as u64);
    let shifts = num("--shifts", 4.0) as usize;
    let rev = arg(args, "--code-rev").unwrap_or("unknown").to_string();
    let degrade = match arg(args, "--degrade").unwrap_or("k7") {
        "k7" => Degrade::K7,
        "trench" => Degrade::Trench(trench, carve),
        other => panic!("--degrade k7 or trench, not {other}"),
    };
    let degrade_name = if matches!(degrade, Degrade::K7) { "k7" } else { "trench" };
    assert!(!train.is_empty() && shifts >= 1 && shifts <= BLOCK, "--train, --shifts 1..17");
    std::fs::create_dir_all(&out).expect("the output directory");
    let t0 = Instant::now();
    let mut inputs = Vec::new();
    for p in train.iter().chain(&hold) {
        let bytes = std::fs::read(p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
        inputs.push((p.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned()), bytes.len(), fnv(&bytes)));
    }
    println!("inputs hashed in {:.0} s", t0.elapsed().as_secs_f64());
    let tn = groups(&train, shifts, degrade);
    // the cuts: terciles of the strength (over nodes with any) and of the coherence of the training nodes
    let (mut strengths, mut coherences) = (Vec::new(), Vec::new());
    for nd in tn.iter().flat_map(|g| &g.nodes) {
        for y in (3..nd.n - 3).step_by(2) {
            for x in (3..nd.n - 3).step_by(2) {
                if nd.ok[y * nd.n + x] && (x % UP, y % UP) != (0, 0) {
                    let (s, c, _) = raisr::features(&patch(nd, x, y));
                    if s > 1e-6 {
                        strengths.push(s);
                        coherences.push(c);
                    }
                }
            }
        }
    }
    let mut tables = Tables::identity();
    tables.strength_cuts = tercile_cuts(strengths);
    tables.coherence_cuts = tercile_cuts(coherences);
    println!("cuts: strength {:?}, coherence {:?}", tables.strength_cuts, tables.coherence_cuts);
    // accumulate the normal equations of every (phase, bucket)
    let cells = PHASES * BUCKETS;
    let mut a = vec![0.0f64; cells * FREE * FREE];
    let mut bvec = vec![0.0f64; cells * FREE];
    let mut count = vec![0u64; cells];
    for nd in tn.iter().flat_map(|g| &g.nodes) {
        for y in 3..nd.n - 3 {
            for x in 3..nd.n - 3 {
                let phase = (y % UP) * UP + x % UP;
                if !nd.ok[y * nd.n + x] || phase == 0 {
                    continue;
                }
                let p = patch(nd, x, y);
                let k = phase * BUCKETS + raisr::bucket(&p, &tables);
                let xv = raisr::tap_vector(&p);
                let yv = nd.target[y * nd.n + x] - p[3][3];
                count[k] += 1;
                for i in 0..FREE {
                    bvec[k * FREE + i] += xv[i] * yv;
                    for j in 0..=i {
                        a[k * FREE * FREE + i * FREE + j] += xv[i] * xv[j];
                    }
                }
            }
        }
    }
    let (mut fitted, mut sparse) = (0usize, 0usize);
    for k in 0..cells {
        if k / BUCKETS == 0 {
            continue;
        }
        let m = &mut a[k * FREE * FREE..(k + 1) * FREE * FREE];
        for i in 0..FREE {
            for j in 0..i {
                m[j * FREE + i] = m[i * FREE + j];
            }
        }
        if count[k] < min_samples {
            sparse += 1;
            continue;
        }
        let mean_diag = (0..FREE).map(|i| m[i * FREE + i]).sum::<f64>() / FREE as f64;
        match solve(m, &bvec[k * FREE..(k + 1) * FREE], ridge * mean_diag + 1e-12) {
            Some(d) => {
                for i in 0..FREE {
                    tables.taps[k * FREE + i] = d[i] as f32;
                }
                fitted += 1;
            }
            None => sparse += 1,
        }
    }
    let samples: u64 = count.iter().sum();
    println!(
        "{samples} training nodes, {fitted} filters fitted, {sparse} left as the plain upsample (under {min_samples} samples or singular), max L1 norm {:.3}",
        tables.max_l1()
    );
    // the error on the training and the held-out tiles, by slope class
    let mut report = String::new();
    let mut eval = |label: &str, g: &Group| {
        let (mut all, mut gentle, mut steep) = (Err2::default(), Err2::default(), Err2::default());
        for nd in &g.nodes {
            for y in 3..nd.n - 3 {
                for x in 3..nd.n - 3 {
                    let phase = (y % UP) * UP + x % UP;
                    if !nd.ok[y * nd.n + x] || phase == 0 {
                        continue;
                    }
                    let pa = patch(nd, x, y);
                    let t = nd.target[y * nd.n + x];
                    let (e0, e1) = (pa[3][3] - t, raisr::node_value(&pa, phase, &tables) - t);
                    all.add(e0, e1);
                    let slope = raisr::features(&pa).0 / (102.0 / UP as f64);
                    if slope < 0.1 { &mut gentle } else { &mut steep }.add(e0, e1);
                }
            }
        }
        let text =
            format!("{label} {}: all {}; slope under 0.1: {}; slope 0.1 and over: {}", g.name, all.line(), gentle.line(), steep.line());
        println!("{text}");
        report.push_str(&text);
        report.push('\n');
    };
    for g in &tn {
        eval("train", g);
    }
    drop(tn);
    for g in groups(&hold, shifts, degrade) {
        eval("held out", &g);
    }
    let bytes = tables.to_bytes();
    std::fs::write(out.join("o3_raisr_tables.bin"), &bytes).expect("write the tables");
    let names = |v: &[PathBuf]| {
        v.iter()
            .map(|p| format!("\"{}\"", p.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned())))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let json = format!(
        "{{\n  \"tool\": \"raisr_fit (crates/app/examples), code revision {rev}\",\n  \"source\": \"U.S. Geological Survey, 3D Elevation Program 1 meter Digital Elevation Model (public domain), see C:/DEV/SeriousPlanetData/dem/3dep-1m/NOTES.md\",\n  \"inputs\": [{}],\n  \"train\": [{}],\n  \"holdout\": [{}],\n  \"parameters\": {{\"truth_m\": 6, \"cell_m\": 102, \"up\": {UP}, \"taps\": 5, \"phases\": {PHASES}, \"angles\": {}, \"strengths\": {}, \"coherences\": {}, \"degradation\": \"{degrade_name}\", \"trench_m\": {trench}, \"carve_cells\": {carve}, \"ridge\": {ridge}, \"min_samples\": {min_samples}, \"shifts_per_axis\": {shifts}}},\n  \"cuts\": {{\"strength\": [{}, {}], \"coherence\": [{}, {}]}},\n  \"training_nodes\": {samples},\n  \"filters_fitted\": {fitted},\n  \"filters_plain\": {sparse},\n  \"max_l1\": {},\n  \"table_bytes\": {},\n  \"table_hash_fnv1a64\": \"{:016x}\"\n}}\n",
        inputs.iter().map(|(n, s, h)| format!("{{\"file\": \"{n}\", \"bytes\": {s}, \"fnv1a64\": \"{h:016x}\"}}")).collect::<Vec<_>>().join(", "),
        names(&train),
        names(&hold),
        raisr::ANGLES,
        raisr::STRENGTHS,
        raisr::COHERENCES,
        tables.strength_cuts[0],
        tables.strength_cuts[1],
        tables.coherence_cuts[0],
        tables.coherence_cuts[1],
        tables.max_l1(),
        bytes.len(),
        fnv(&bytes)
    );
    std::fs::write(out.join("fit.json"), json).expect("write the provenance");
    std::fs::write(out.join("fit-report.txt"), report).expect("write the report");
    println!("done in {:.0} s", t0.elapsed().as_secs_f64());
}
