//! SPIKE-158 (S-GroundTex-2 E1, spike code, never merged): the normal options for the LOD seam on SPIKE-157's CPU twin.
//! For a world point and a level pair (L, L+1) it takes the shared edge of a level-(L+1) tile (fully morphed there, m = 1) and its coarse neighbour of level L, reads the normal each side's shader would show under each option,
//! and reports the boundary pairs of the lit measure (`lit_8bit`) over 2/255 (the local gradient removed), against the interior floor of the same field.
//! `cargo run --release -p planet --example normal_options -- ramp|smooth|alpine [COMMIT_DIR] [--anchors N] [--levels L0-L1] [--opts a,b,c]`.
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;

use planet::materialbench::{feature, lit_8bit, MaterialBench, TileReads};
use planet_core::cube::{direction_to_face, face_to_direction, TangentWarp};
use planet_core::{TileId, Vec3};
use planet_generators::compact::{compact_tile_field, oct_decode, oct_encode, unpack_normal, CompactTile, NORMAL_SCALE};
use planet_generators::height::HeightField;

type V3 = [f64; 3];
const MAP: TangentWarp = TangentWarp;
const CELLS: usize = 32;
const W: usize = CELLS + 1;
/// The lit measure's fixed climate (only the normal may differ between the two sides of an edge).
const T_C: f64 = 8.0;
const P_MM: f64 = 900.0;

fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn unit(a: V3) -> V3 {
    let l = dot(a, a).sqrt();
    [a[0] / l, a[1] / l, a[2] / l]
}
fn mix3(a: V3, b: V3, t: f64) -> V3 {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}
fn angle(a: V3, b: V3) -> f64 {
    dot(unit(a), unit(b)).clamp(-1.0, 1.0).acos()
}

/// A tile's stored normals (the words of the slot, decoded as the shader does).
struct Tile {
    comps: Vec<[i32; 2]>,
    normals: Vec<V3>,
}

struct Grid {
    dirs: Vec<Vec3>,
    h: Vec<f64>,
    k: i64,
}

struct Ctx<'a> {
    field: &'a dyn HeightField,
    radius: f64,
    tiles: RefCell<HashMap<TileId, Rc<Tile>>>,
    grids: RefCell<HashMap<(TileId, i64), Rc<Grid>>>,
    derived: RefCell<HashMap<(TileId, i64, bool), Rc<Vec<V3>>>>,
    sets: RefCell<HashMap<(TileId, u32), Rc<Vec<V3>>>>,
    blocks: RefCell<HashMap<(TileId, u32), Rc<Vec<V3>>>>,
}

fn decode(e: [i32; 2]) -> V3 {
    let n = oct_decode(e);
    [f64::from(n[0]), f64::from(n[1]), f64::from(n[2])]
}

/// The components requantised to `bits` per octahedral component (15 is the stored word).
fn requant(e: [i32; 2], bits: u32) -> [i32; 2] {
    if bits >= 15 {
        return e;
    }
    let s = f64::from((1u32 << (bits - 1)) - 1);
    let q = |c: i32| ((f64::from(c) * s / f64::from(NORMAL_SCALE)).round() * f64::from(NORMAL_SCALE) / s).round() as i32;
    [q(e[0]), q(e[1])]
}

/// The shader's `tile_normal` over a grid of `g` cells with `n` the `(g + 1)^2` texel normals.
fn bil(n: &[V3], g: usize, u: f64, v: f64) -> V3 {
    let (x, y) = (u.clamp(0.0, 1.0) * g as f64, v.clamp(0.0, 1.0) * g as f64);
    let (a, b) = ((x as usize).min(g - 1), (y as usize).min(g - 1));
    let (wx, wy) = (x - a as f64, y - b as f64);
    let w = g + 1;
    let (n00, n10, n01, n11) = (n[b * w + a], n[b * w + a + 1], n[(b + 1) * w + a], n[(b + 1) * w + a + 1]);
    unit(mix3(mix3(n00, n10, wx), mix3(n01, n11, wx), wy))
}

fn uv(id: TileId, d: Vec3) -> (f64, f64) {
    let (face, s, t) = direction_to_face(&MAP, d);
    assert!(face == id.face(), "{id:?}: the point is on another face");
    let (s0, s1, t0, t1) = id.bounds();
    ((s - s0) / (s1 - s0), (t - t0) / (t1 - t0))
}

impl<'a> Ctx<'a> {
    fn new(field: &'a dyn HeightField, radius: f64) -> Ctx<'a> {
        Ctx {
            field,
            radius,
            tiles: Default::default(),
            grids: Default::default(),
            derived: Default::default(),
            sets: Default::default(),
            blocks: Default::default(),
        }
    }

    fn tile(&self, id: TileId) -> Rc<Tile> {
        if let Some(t) = self.tiles.borrow().get(&id) {
            return t.clone();
        }
        let ct: CompactTile = compact_tile_field(self.field, &MAP, id, CELLS as u32, self.radius);
        let comps: Vec<[i32; 2]> = ct.texels.iter().map(|t| unpack_normal(t[1])).collect();
        let normals = comps.iter().map(|&e| decode(e)).collect();
        let t = Rc::new(Tile { comps, normals });
        self.tiles.borrow_mut().insert(id, t.clone());
        t
    }

    /// Heights over the lattice extended by `k` texels on every side (a ring of `k`), in the face coordinates of the tile.
    fn grid(&self, id: TileId, k: i64) -> Rc<Grid> {
        if let Some(g) = self.grids.borrow().get(&(id, k)) {
            return g.clone();
        }
        let n = (1u64 << id.level()) as f64 * CELLS as f64;
        let lat = |tile: u32, i: i64| 2.0 * ((i64::from(tile) * CELLS as i64 + i) as f64) / n - 1.0;
        let side = CELLS as i64 + 1 + 2 * k;
        let mut dirs = Vec::with_capacity((side * side) as usize);
        for j in -k..=CELLS as i64 + k {
            for i in -k..=CELLS as i64 + k {
                let (s, t) = (lat(id.x(), i), lat(id.y(), j));
                assert!(s.abs() < 0.97 && t.abs() < 0.97, "{id:?} is too close to a face edge for the extended lattice");
                dirs.push(face_to_direction(&MAP, id.face(), s, t));
            }
        }
        let h = self.field.heights(&dirs);
        let g = Rc::new(Grid { dirs, h, k });
        self.grids.borrow_mut().insert((id, k), g.clone());
        g
    }

    /// The normals of the `(32 + 1)^2` texels from the tile's own heights at a stencil of `k` cells each way: with `ring` the lattice is extended by `k`; without it the indices are clamped to the tile (what the 32-cell slot holds).
    fn derived(&self, id: TileId, k: i64, ring: bool) -> Rc<Vec<V3>> {
        if let Some(d) = self.derived.borrow().get(&(id, k, ring)) {
            return d.clone();
        }
        let g = self.grid(id, if ring { k } else { 0 });
        let side = CELLS as i64 + 1 + 2 * g.k;
        let q = |i: i64, j: i64| -> Vec3 {
            let idx = ((j + g.k) * side + (i + g.k)) as usize;
            g.dirs[idx] * (self.radius + g.h[idx])
        };
        let c = CELLS as i64;
        let mut out = Vec::with_capacity(W * W);
        for j in 0..=c {
            for i in 0..=c {
                let (ip, im, jp, jm) = if ring { (i + k, i - k, j + k, j - k) } else { ((i + k).min(c), (i - k).max(0), (j + k).min(c), (j - k).max(0)) };
                let n = (q(ip, j) - q(im, j)).cross(q(i, jp) - q(i, jm)).normalized();
                out.push([n.x, n.y, n.z]);
            }
        }
        let d = Rc::new(out);
        self.derived.borrow_mut().insert((id, k, ring), d.clone());
        d
    }

    /// Option 1a: the child's second set: at each of its 33 x 33 texels the parent's bilinear normal, requantised.
    fn parent_set(&self, c: TileId, bits: u32) -> Rc<Vec<V3>> {
        if let Some(s) = self.sets.borrow().get(&(c, bits)) {
            return s.clone();
        }
        let p = c.parent().unwrap();
        let pt = self.tile(p);
        let mut out = Vec::with_capacity(W * W);
        for j in 0..W {
            for i in 0..W {
                let d = c.sample_direction(&MAP, CELLS as u32, i as u32, j as u32);
                let (pu, pv) = uv(p, d);
                let n = bil(&pt.normals, CELLS, pu, pv);
                out.push(decode(requant(oct_encode(Vec3::new(n[0], n[1], n[2])), bits)));
            }
        }
        let s = Rc::new(out);
        self.sets.borrow_mut().insert((c, bits), s.clone());
        s
    }

    /// Option 1b: the parent's stored texel normals of the child's quadrant, 17 x 17, requantised.
    fn parent_block(&self, c: TileId, bits: u32) -> Rc<Vec<V3>> {
        if let Some(s) = self.blocks.borrow().get(&(c, bits)) {
            return s.clone();
        }
        let p = c.parent().unwrap();
        let pt = self.tile(p);
        let (cx, cy) = ((c.x() - 2 * p.x()) as usize, (c.y() - 2 * p.y()) as usize);
        let mut out = Vec::with_capacity(17 * 17);
        for b in 0..17 {
            for a in 0..17 {
                out.push(decode(requant(pt.comps[(16 * cy + b) * W + 16 * cx + a], bits)));
            }
        }
        let s = Rc::new(out);
        self.blocks.borrow_mut().insert((c, bits), s.clone());
        s
    }
}

/// The normal source under test.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Opt {
    /// Today: each tile's own stored normals.
    Base,
    /// Option 1a: a second 33 x 33 set at the parent's stencil, `bits` per component, blended by the morph factor.
    P1a(u32),
    /// Option 1b: the parent's 17 x 17 texel normals of the child's quadrant, `bits` per component, blended by the morph factor.
    P1b(u32),
    /// Option 3 (and, with a ring, option 2): the normal from heights at a stencil of one cell of level `lh` (k = 2^(level - lh) cells, at least 1), no blend.
    D3 { lh: u8, ring: bool },
    /// Option 3 with the blend: the stored normal at m = 0, the heights at a stencil of 2 cells at m = 1.
    D3m { ring: bool },
}

impl Opt {
    fn name(self) -> String {
        match self {
            Opt::Base => "base".into(),
            Opt::P1a(b) => format!("1a-{b}bit"),
            Opt::P1b(b) => format!("1b-{b}bit"),
            Opt::D3 { lh, ring } => format!("3-{}-h{lh}", if ring { "ring" } else { "slot" }),
            Opt::D3m { ring } => format!("3m-{}", if ring { "ring" } else { "slot" }),
        }
    }

    fn parse(s: &str) -> Opt {
        let p: Vec<&str> = s.split('-').collect();
        match p[0] {
            "base" => Opt::Base,
            "1a" => Opt::P1a(p[1].trim_end_matches("bit").parse().unwrap()),
            "1b" => Opt::P1b(p[1].trim_end_matches("bit").parse().unwrap()),
            "3" => Opt::D3 { lh: p[2].trim_start_matches('h').parse().unwrap(), ring: p[1] == "ring" },
            "3m" => Opt::D3m { ring: p[1] == "ring" },
            _ => panic!("unknown option {s}"),
        }
    }
}

fn kfor(level: u8, lh: u8) -> i64 {
    if level > lh {
        1i64 << (level - lh)
    } else {
        1
    }
}

/// What the fragment shader of the fine tile `c` shows at `d` with the morph factor `m`.
fn read_fine(ctx: &Ctx, opt: Opt, c: TileId, d: Vec3, m: f64) -> V3 {
    let (u, v) = uv(c, d);
    let own = bil(&ctx.tile(c).normals, CELLS, u, v);
    match opt {
        Opt::Base => own,
        Opt::P1a(b) => {
            let par = bil(&ctx.parent_set(c, b), CELLS, u, v);
            unit(mix3(own, par, m))
        }
        Opt::P1b(b) => {
            let (cx, cy) = ((c.x() & 1) as f64, (c.y() & 1) as f64);
            let (pu, pv) = (0.5 * (cx + u), 0.5 * (cy + v));
            let par = bil(&ctx.parent_block(c, b), 16, 2.0 * pu - cx, 2.0 * pv - cy);
            unit(mix3(own, par, m))
        }
        Opt::D3 { lh, ring } => bil(&ctx.derived(c, kfor(c.level(), lh), ring), CELLS, u, v),
        Opt::D3m { ring } => {
            let par = bil(&ctx.derived(c, 2, ring), CELLS, u, v);
            unit(mix3(own, par, m))
        }
    }
}

/// What the shader of the coarse tile `q` shows at `d` (morph 0 at its fine-facing edge).
fn read_coarse(ctx: &Ctx, opt: Opt, q: TileId, d: Vec3) -> V3 {
    let (u, v) = uv(q, d);
    match opt {
        Opt::D3 { lh, ring } => bil(&ctx.derived(q, kfor(q.level(), lh), ring), CELLS, u, v),
        _ => bil(&ctx.tile(q).normals, CELLS, u, v),
    }
}

fn edge_m(id: TileId) -> f64 {
    let (s0, s1, t0, t1) = id.bounds();
    let (tm, sm) = (0.5 * (t0 + t1), 0.5 * (s0 + s1));
    let a = face_to_direction(&MAP, id.face(), s0, tm);
    let b = face_to_direction(&MAP, id.face(), s1, tm);
    let c = face_to_direction(&MAP, id.face(), sm, t0);
    let d = face_to_direction(&MAP, id.face(), sm, t1);
    0.5 * (a.dot(b).clamp(-1.0, 1.0).acos() + c.dot(d).clamp(-1.0, 1.0).acos())
}

/// The direction at fraction `f` along the `side` edge of `c`, `x` (face-coordinate fraction of the tile edge) beyond it (negative: inside `c`).
fn edge_point(c: TileId, side: planet_core::Side, f: f64, x: f64) -> Vec3 {
    let (s0, s1, t0, t1) = c.bounds();
    let (ds, dt) = (s1 - s0, t1 - t0);
    let (s, t) = match side {
        planet_core::Side::East => (s1 + x * ds, t0 + f * dt),
        planet_core::Side::West => (s0 - x * ds, t0 + f * dt),
        planet_core::Side::North => (s0 + f * ds, t1 + x * dt),
        planet_core::Side::South => (s0 + f * ds, t0 - x * dt),
    };
    face_to_direction(&MAP, c.face(), s, t)
}

fn lit(d: Vec3, h: f64, n: V3) -> [f64; 3] {
    lit_8bit(d, h, &TileReads { normal: n, temperature_c: T_C, precipitation_mm: P_MM })
}

/// SPIKE-157's pair statistic over four points in a line, two a side of the pair under test (the local gradient removed), max over the channels.
fn pair_stat(i: [[f64; 3]; 4]) -> f64 {
    (0..3)
        .map(|k| ((i[2][k] - i[1][k]).abs() - 0.5 * ((i[1][k] - i[0][k]).abs() + (i[3][k] - i[2][k]).abs())).max(0.0))
        .fold(0.0, f64::max)
}

fn pct(v: &mut [f64], p: f64) -> f64 {
    if v.is_empty() {
        return f64::NAN;
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v[((v.len() - 1) as f64 * p).round() as usize]
}

fn offset(anchor: Vec3, along: Vec3, metres: f64, radius: f64) -> Vec3 {
    let a = metres / radius;
    (anchor * a.cos() + along * a.sin()).normalized()
}

fn frame(at: Vec3) -> (Vec3, Vec3) {
    let east = Vec3::new(-at.y, at.x, 0.0).normalized();
    let north = at.cross(east).normalized();
    (north, east)
}

struct Stats {
    pairs: Vec<f64>,
    floor: Vec<f64>,
    swap: Vec<f64>,
    look: Vec<f64>,
}

/// The pair statistics of one option at one level pair over the anchors.
fn measure(ctx: &Ctx, opt: Opt, anchors: &[Vec3], l: u8, pitch_m: f64) -> Stats {
    let mut st = Stats { pairs: vec![], floor: vec![], swap: vec![], look: vec![] };
    for &a in anchors {
        let c = TileId::from_direction(&MAP, a, l + 1);
        let parent = c.parent().unwrap();
        for side in planet_core::Side::ALL {
            let nb = c.neighbor(&MAP, side);
            if nb.parent() == Some(parent) {
                continue;
            }
            let q = nb.parent().unwrap();
            let em = edge_m(c) * ctx.radius;
            let px = pitch_m / em; // one pitch in face-coordinate fractions of the tile
            let depth = 4.0 / CELLS as f64;
            const N: usize = 24;
            for k in 0..N {
                let f = (k as f64 + 0.5) / N as f64;
                let mid = edge_point(c, side, f, 0.0);
                let h = ctx.field.height(mid);
                let xs = [-1.5, -0.5, 0.5, 1.5];
                let mut vals = [[0.0; 3]; 4];
                for (n, &x) in xs.iter().enumerate() {
                    let d = edge_point(c, side, f, x * px);
                    let nrm = if x < 0.0 { read_fine(ctx, opt, c, d, 1.0) } else { read_coarse(ctx, opt, q, d) };
                    vals[n] = lit(d, h, nrm);
                }
                st.pairs.push(pair_stat(vals));
                // the interior floor: the same four points a few cells inside the fine tile, at its own full detail (m = 0)
                let mut iv = [[0.0; 3]; 4];
                for (n, &x) in xs.iter().enumerate() {
                    let d = edge_point(c, side, f, -depth - x * px);
                    iv[n] = lit(d, h, read_fine(ctx, opt, c, d, 0.0));
                }
                st.floor.push(pair_stat(iv));
                // what the child gives up by the end of its morph band: |lit at m = 0 - lit at m = 1| at the point just inside the edge
                let d = edge_point(c, side, f, -0.5 * px);
                let (a0, a1) = (lit(d, h, read_fine(ctx, opt, c, d, 0.0)), lit(d, h, read_fine(ctx, opt, c, d, 1.0)));
                st.swap.push((0..3).map(|k| (a0[k] - a1[k]).abs()).fold(0.0, f64::max));
                // the look cost at full detail: the option's interior shading against today's, at the same point
                let b0 = lit(d, h, read_fine(ctx, Opt::Base, c, d, 0.0));
                st.look.push((0..3).map(|k| (a0[k] - b0[k]).abs()).fold(0.0, f64::max));
            }
        }
    }
    st
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let which = a[0].clone();
    let mut commit_dir: Option<PathBuf> = None;
    let (mut n_anchors, mut l0, mut l1, mut pitch) = (12usize, 10u8, 16u8, 0.5f64);
    let mut opts: Vec<Opt> = vec![
        Opt::Base,
        Opt::P1a(15),
        Opt::P1b(15),
        Opt::P1b(12),
        Opt::P1b(10),
        Opt::P1b(8),
        Opt::D3 { lh: 12, ring: false },
        Opt::D3 { lh: 12, ring: true },
        Opt::D3m { ring: false },
        Opt::D3m { ring: true },
        Opt::D3 { lh: 10, ring: true },
        Opt::D3 { lh: 8, ring: true },
    ];
    let mut it = a[1..].iter();
    while let Some(k) = it.next() {
        match k.as_str() {
            "--anchors" => n_anchors = it.next().unwrap().parse().unwrap(),
            "--pitch" => pitch = it.next().unwrap().parse().unwrap(),
            "--levels" => {
                let v = it.next().unwrap();
                let (x, y) = v.split_once('-').unwrap();
                (l0, l1) = (x.parse().unwrap(), y.parse().unwrap());
            }
            "--opts" => opts = it.next().unwrap().split(',').map(Opt::parse).collect(),
            o if commit_dir.is_none() && !o.starts_with("--") => commit_dir = Some(PathBuf::from(o)),
            o => panic!("unknown {o}"),
        }
    }
    let _ = (&feature, &MaterialBench::new);
    match which.as_str() {
        "ramp" | "smooth" => {
            let radius = planet_core::EARTH_RADIUS_M;
            let bench = MaterialBench::new(7, radius);
            let f = feature(if which == "ramp" { "lod-step-rough" } else { "lod-step" }).unwrap();
            let anchor = Vec3::from_lat_lon(f.lat_deg.to_radians(), f.lon_deg.to_radians());
            let (north, east) = frame(anchor);
            let anchors: Vec<Vec3> = (0..n_anchors)
                .map(|k| {
                    let s = -22_000.0 + 44_000.0 * (k as f64 + 0.5) / n_anchors as f64;
                    offset(offset(anchor, north, s, radius), east, if k % 2 == 0 { 0.0 } else { 8_000.0 }, radius)
                })
                .collect();
            run(&Ctx::new(&bench, radius), &which, &anchors, &opts, l0, l1, pitch);
        }
        "alpine" => {
            use planet::worldfield::WorldTerrain;
            use planet_cache::l_writer::Commit;
            use planet_cache::regions_file::SEED_WORLD_RADIUS_M;
            use planet_world_def::WorldDefinition;
            let dir = commit_dir.expect("the commit dir of the alpine region");
            let def = WorldDefinition::single_planet(SEED_WORLD_RADIUS_M, 14);
            let commit = Commit::read(&dir).unwrap().unwrap();
            let spec = commit.spec;
            let (n, tile) = (spec.cells as usize, spec.tile as usize);
            let tiles: Vec<(u8, u32, u32)> = commit.tiles.keys().copied().collect();
            let face = planet_core::Face(tiles[0].0);
            let (ti0, ti1) = (tiles.iter().map(|t| t.1).min().unwrap() as usize, tiles.iter().map(|t| t.1).max().unwrap() as usize);
            let (tj0, tj1) = (tiles.iter().map(|t| t.2).min().unwrap() as usize, tiles.iter().map(|t| t.2).max().unwrap() as usize);
            let (x0, x1, y0, y1) = (ti0 * tile, (ti1 + 1) * tile, tj0 * tile, (tj1 + 1) * tile);
            let dirf = |x: f64, y: f64| -> Vec3 { face_to_direction(&MAP, face, 2.0 * x / n as f64 - 1.0, 2.0 * y / n as f64 - 1.0) };
            let world = WorldTerrain::open_commit_in_memory(def, &dir, 8).expect("opens");
            let field = world.field().expect("field");
            // the highest 4 km sample of the region, then a scatter of anchors in an 8 km window round it
            let cell_m = {
                let (cx, cy) = (((x0 + x1) / 2) as f64, ((y0 + y1) / 2) as f64);
                dirf(cx, cy).dot(dirf(cx + 1.0, cy)).clamp(-1.0, 1.0).acos() * SEED_WORLD_RADIUS_M
            };
            let step = (4000.0 / cell_m).round().max(1.0) as usize;
            let pts: Vec<(f64, f64)> = (y0..y1).step_by(step).flat_map(|y| (x0..x1).step_by(step).map(move |x| (x as f64, y as f64))).collect();
            let hs = field.heights(&pts.iter().map(|p| dirf(p.0, p.1)).collect::<Vec<_>>());
            let best = (0..pts.len()).max_by(|&i, &j| hs[i].partial_cmp(&hs[j]).unwrap()).unwrap();
            let top = dirf(pts[best].0, pts[best].1);
            eprintln!("alpine: cell {cell_m:.1} m, region cells ({x0}..{x1}, {y0}..{y1}); highest 4 km sample {:.0} m", hs[best]);
            let (north, east) = frame(top);
            let anchors: Vec<Vec3> = (0..n_anchors)
                .map(|k| {
                    let th = 2.399963 * k as f64;
                    let r = 6000.0 * ((k as f64 + 0.5) / n_anchors as f64).sqrt();
                    offset(offset(top, north, r * th.cos(), SEED_WORLD_RADIUS_M), east, r * th.sin(), SEED_WORLD_RADIUS_M)
                })
                .collect();
            run(&Ctx::new(&*field, SEED_WORLD_RADIUS_M), "alpine", &anchors, &opts, l0, l1, pitch);
        }
        o => panic!("unknown field {o}"),
    }
}

fn run(ctx: &Ctx, name: &str, anchors: &[Vec3], opts: &[Opt], l0: u8, l1: u8, pitch: f64) {
    oracles(ctx, anchors);
    println!("field,option,pair,spacing_m,n,over2_pct,p50,p95,p99,max,floor_over2_pct,floor_p99,swap_p50,swap_p95,look_p50,look_p95");
    for &opt in opts {
        for l in l0..=l1 {
            let sp = edge_m(TileId::from_direction(&MAP, anchors[0], l)) * ctx.radius / CELLS as f64;
            let mut st = measure(ctx, opt, anchors, l, pitch);
            let share = |v: &[f64]| 100.0 * v.iter().filter(|&&x| x > 2.0).count() as f64 / v.len() as f64;
            let (o2, fo2) = (share(&st.pairs), share(&st.floor));
            let (p50, p95, p99) = (pct(&mut st.pairs, 0.5), pct(&mut st.pairs, 0.95), pct(&mut st.pairs, 0.99));
            let mx = st.pairs.iter().copied().fold(0.0, f64::max);
            let fp99 = pct(&mut st.floor, 0.99);
            let (s50, s95) = (pct(&mut st.swap, 0.5), pct(&mut st.swap, 0.95));
            let (k50, k95) = (pct(&mut st.look, 0.5), pct(&mut st.look, 0.95));
            println!("{name},{},{l}-{},{sp:.1},{},{o2:.1},{p50:.2},{p95:.2},{p99:.2},{mx:.2},{fo2:.1},{fp99:.2},{s50:.2},{s95:.2},{k50:.2},{k95:.2}", opt.name(), l + 1, st.pairs.len());
        }
    }
}

/// The oracles of the header (O2 to O5); the table is printed only when all hold.
fn oracles(ctx: &Ctx, anchors: &[Vec3]) {
    // O5: the statistic on a synthetic step
    let s = |v: f64| [v, v, v];
    assert!((pair_stat([s(0.0), s(0.0), s(6.0), s(6.0)]) - 6.0).abs() < 1e-12, "O5: a jump of 6/255 gives 6");
    assert!(pair_stat([s(3.0), s(3.0), s(3.0), s(3.0)]) == 0.0 && pair_stat([s(0.0), s(2.0), s(4.0), s(6.0)]) == 0.0, "O5: no jump gives 0 (also on a ramp)");
    let a = anchors[0];
    let l = 13u8;
    let c = TileId::from_direction(&MAP, a, l + 1);
    let p = c.parent().unwrap();
    // O2: option 1 at m = 0 is today's normal; at m = 1 it is the parent's own bilinear normal at the same point
    for k in 0..25 {
        let d = c.sample_direction(&MAP, CELLS as u32, (k * 7) % 33, (k * 5) % 33);
        let d = (d + c.center_direction(&MAP) * 0.001).normalized();
        let own = read_fine(ctx, Opt::Base, c, d, 0.0);
        let parent = read_coarse(ctx, Opt::Base, p, d);
        for opt in [Opt::P1b(15), Opt::P1a(15)] {
            let n0 = read_fine(ctx, opt, c, d, 0.0);
            assert!(angle(n0, own) < 1e-12, "O2: {} at m = 0 differs from today's normal", opt.name());
            let n1 = read_fine(ctx, opt, c, d, 1.0);
            let tol = if matches!(opt, Opt::P1b(_)) { 1e-9 } else { 2e-3 };
            assert!(angle(n1, parent) < tol, "O2: {} at m = 1 is {} rad from the parent's own normal at the same point", opt.name(), angle(n1, parent));
        }
    }
    // O3: two level-L tiles sharing an edge hold the same stored normal word at every shared texel
    let east = p.neighbor(&MAP, planet_core::Side::East);
    let (tp, te) = (ctx.tile(p), ctx.tile(east));
    for j in 0..W {
        assert!(tp.comps[j * W + CELLS] == te.comps[j * W], "O3: texel {j} of the shared edge differs: {:?} against {:?}", tp.comps[j * W + CELLS], te.comps[j * W]);
    }
    // O4: the derived normal at a stencil of 1 cell is the stored texel normal within 0.01 degrees at interior texels
    let dn = ctx.derived(p, 1, true);
    let mut worst: f64 = 0.0;
    for j in 1..CELLS {
        for i in 1..CELLS {
            worst = worst.max(angle(dn[j * W + i], tp.normals[j * W + i]).to_degrees());
        }
    }
    assert!(worst < 0.01, "O4: the derived normal is {worst} degrees from the stored one");
    eprintln!("oracles O2 O3 O4 O5 hold (O4 worst {worst:.5} degrees)");
}
