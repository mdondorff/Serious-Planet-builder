//! Which ground below sea level is no part of an ocean (GEN-118): the connected areas of the sea side of a field that are smaller than the least ocean. The bake leaves them dry
//! ([`crate::ocean`], ADR 0041 point 2), so the class source gives them no ocean floor.
//!
//! The areas are found on the samples of the coast points ([`crate::coast_points`]): the cells of the coast lattice, those near sea level [`SUBCELLS`] times finer. Two samples of the sea next to
//! each other along an edge are connected; the copies of a sample on a shared face edge are one ([`CubeIndex`]). Serial and in a fixed order: the same bits for any thread count.

use crate::coast_points::{SIDE, SUBCELLS};
use crate::ocean::CubeIndex;
use planet_core::Face;
use std::collections::HashMap;

/// The samples of a finely sampled cell, by row: whether each lies on land.
pub(crate) type LandSamples = [bool; SIDE * SIDE];

/// What the samples say of a cell of the coast lattice.
#[derive(Clone, Debug)]
pub(crate) enum Cell {
    Land,
    Sea,
    Both(Box<LandSamples>),
}

/// The enclosed areas of a field.
#[derive(Debug)]
pub(crate) struct Enclosed {
    cells: usize,
    kind: Vec<Kind>,
    /// Per finely sampled cell with more than one area: per sample its area.
    shared: HashMap<u32, Box<[Kind; SIDE * SIDE]>>,
    basins: Vec<Basin>,
}

/// An enclosed area.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Basin {
    /// Its share of the sphere.
    pub size: f64,
    /// The greatest depth of the field at the corners of the cells it has to itself (0 without such a cell).
    pub field_depth: f64,
    /// Its first cell: names the basin.
    pub cell: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Land,
    Ocean,
    /// The basin's place in the list.
    Enclosed(u32),
    Shared,
}

/// A union-find over the areas, with the smallest id as root.
struct Areas {
    parent: Vec<u32>,
    size: Vec<f64>,
}

impl Areas {
    fn add(&mut self) -> u32 {
        self.parent.push(self.parent.len() as u32);
        self.size.push(0.0);
        self.parent.len() as u32 - 1
    }

    fn root(&mut self, mut a: u32) -> u32 {
        while self.parent[a as usize] != a {
            self.parent[a as usize] = self.parent[self.parent[a as usize] as usize];
            a = self.parent[a as usize];
        }
        a
    }

    fn join(&mut self, a: u32, b: u32) {
        let (a, b) = (self.root(a), self.root(b));
        self.parent[a.max(b) as usize] = a.min(b);
    }
}

const NONE: u32 = u32::MAX;

/// The area of every sample of a cell.
enum Label {
    All(u32),
    Each(Box<[u32; SIDE * SIDE]>),
}

impl Label {
    fn at(&self, a: usize, b: usize) -> u32 {
        match self {
            Label::All(l) => *l,
            Label::Each(l) => l[b * SIDE + a],
        }
    }
}

impl Enclosed {
    /// The enclosed areas of the `n x n` cells of six faces: those under `min_fraction` of the sphere. `area` is the share of a cell in the sphere, `depth` the greatest depth of the field at its corners.
    pub(crate) fn new(cells: &[Cell], n: usize, min_fraction: f64, area: &dyn Fn(usize) -> f64, depth: &dyn Fn(usize) -> f64) -> Enclosed {
        let mut areas = Areas { parent: Vec::new(), size: Vec::new() };
        let labels: Vec<Label> = cells
            .iter()
            .enumerate()
            .map(|(c, cell)| match cell {
                Cell::Land => Label::All(NONE),
                Cell::Sea => {
                    let l = areas.add();
                    areas.size[l as usize] = area(c);
                    Label::All(l)
                }
                Cell::Both(land) => {
                    let mut l = Box::new([NONE; SIDE * SIDE]);
                    for (k, _) in land.iter().enumerate().filter(|(_, land)| !**land) {
                        let left = if k % SIDE > 0 { l[k - 1] } else { NONE };
                        let up = if k >= SIDE { l[k - SIDE] } else { NONE };
                        l[k] = match (left, up) {
                            (NONE, NONE) => areas.add(),
                            (NONE, a) | (a, NONE) => a,
                            (a, b) => {
                                areas.join(a, b);
                                a
                            }
                        };
                        if k % SIDE < SUBCELLS && k / SIDE < SUBCELLS {
                            areas.size[l[k] as usize] += area(c) / (SUBCELLS * SUBCELLS) as f64;
                        }
                    }
                    Label::Each(l)
                }
            })
            .collect();
        let mut meet = |a: u32, b: u32| {
            if a != NONE && b != NONE {
                areas.join(a, b);
            }
        };
        for c in 0..cells.len() {
            let (i, j) = (c % n, c / n % n);
            for k in 0..SIDE {
                if i + 1 < n {
                    meet(labels[c].at(SUBCELLS, k), labels[c + 1].at(0, k));
                }
                if j + 1 < n {
                    meet(labels[c].at(k, SUBCELLS), labels[c + n].at(k, 0));
                }
            }
        }
        // Across the edges of the faces.
        let fine = n * SUBCELLS;
        let index = CubeIndex::new(fine as u32);
        let at = |f: usize, x: usize, y: usize| {
            let (i, j) = ((x / SUBCELLS).min(n - 1), (y / SUBCELLS).min(n - 1));
            labels[(f * n + j) * n + i].at(x - i * SUBCELLS, y - j * SUBCELLS)
        };
        for f in 0..6 {
            for k in 0..=fine {
                for (x, y) in [(k, 0), (k, fine), (0, k), (fine, k)] {
                    for &(g, u, v) in index.copies(Face(f as u8), x as u32, y as u32).as_slice() {
                        meet(at(f, x, y), at(g.0 as usize, u as usize, v as usize));
                    }
                }
            }
        }
        let mut size = vec![0.0; areas.parent.len()];
        for a in 0..areas.parent.len() {
            size[areas.root(a as u32) as usize] += areas.size[a];
        }
        let mut basins: Vec<Basin> = Vec::new();
        let mut place = vec![NONE; size.len()];
        let mut kind_of = |c: usize, l: u32| {
            if l == NONE {
                return Kind::Land;
            }
            let root = areas.root(l) as usize;
            if size[root] >= min_fraction {
                return Kind::Ocean;
            }
            if place[root] == NONE {
                place[root] = basins.len() as u32;
                basins.push(Basin { size: size[root], field_depth: 0.0, cell: c as u32 });
            }
            Kind::Enclosed(place[root])
        };
        let mut shared = HashMap::new();
        let kind = labels
            .iter()
            .enumerate()
            .map(|(c, l)| match l {
                Label::All(l) => kind_of(c, *l),
                Label::Each(l) => {
                    let each = l.map(|l| kind_of(c, l));
                    let mut wet = each.iter().copied().filter(|k| *k != Kind::Land);
                    match wet.next() {
                        None => Kind::Land,
                        Some(first) if wet.all(|k| k == first) => first,
                        Some(_) => {
                            shared.insert(c as u32, Box::new(each));
                            Kind::Shared
                        }
                    }
                }
            })
            .collect::<Vec<Kind>>();
        // From the cells a basin has to itself: in another the corners can lie in another sea.
        for (c, k) in kind.iter().enumerate() {
            if let Kind::Enclosed(b) = k {
                let b = &mut basins[*b as usize];
                b.field_depth = b.field_depth.max(depth(c));
            }
        }
        Enclosed { cells: n, kind, shared, basins }
    }

    /// The enclosed area the sea side of the field at `(x, y)` belongs to, in cells of face `f`: that of the nearest sample of the sea in its cell. Without one the area is smaller than a sample, and
    /// a basin without size. `None` in an ocean.
    pub(crate) fn at(&self, f: usize, x: f64, y: f64) -> Option<Basin> {
        let n = self.cells;
        let (i, j) = ((x as usize).min(n - 1), (y as usize).min(n - 1));
        let c = (f * n + j) * n + i;
        let nearest = match self.kind[c] {
            Kind::Shared => {
                let (a, b) = ((x - i as f64) * SUBCELLS as f64, (y - j as f64) * SUBCELLS as f64);
                let each = &self.shared[&(c as u32)];
                let mut best = (f64::INFINITY, Kind::Land);
                for (k, &kind) in each.iter().enumerate().filter(|(_, k)| **k != Kind::Land) {
                    let (u, v) = ((k % SIDE) as f64 - a, (k / SIDE) as f64 - b);
                    if u * u + v * v < best.0 {
                        best = (u * u + v * v, kind);
                    }
                }
                best.1
            }
            kind => kind,
        };
        match nearest {
            Kind::Ocean => None,
            Kind::Enclosed(b) => Some(self.basins[b as usize]),
            Kind::Land | Kind::Shared => Some(Basin { size: 0.0, field_depth: 0.0, cell: c as u32 }),
        }
    }

    pub(crate) fn bytes(&self) -> usize {
        std::mem::size_of_val(&self.kind[..])
            + std::mem::size_of_val(&self.basins[..])
            + self.shared.len() * (std::mem::size_of::<[Kind; SIDE * SIDE]>() + 16)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::global::{GlobalGrid, GlobalSample, SEA_LEVEL_C};
    use crate::height::layer_noise;
    use crate::ocean::reference_ocean;
    use planet_core::cube::{face_to_direction, TangentWarp};
    use planet_core::Vec3;

    const N: usize = 16;

    fn direction(f: usize, x: usize, y: usize) -> Vec3 {
        let fine = (N * SUBCELLS) as f64;
        face_to_direction(&TangentWarp, Face(f as u8), 2.0 * x as f64 / fine - 1.0, 2.0 * y as f64 / fine - 1.0)
    }

    /// The cells of a field sampled everywhere.
    fn cells(land: &dyn Fn(Vec3) -> bool) -> Vec<Cell> {
        (0..6 * N * N)
            .map(|c| {
                let (f, i, j) = (c / (N * N), c % N, c / N % N);
                let l: LandSamples = core::array::from_fn(|k| land(direction(f, i * SUBCELLS + k % SIDE, j * SUBCELLS + k / SIDE)));
                match (l.contains(&true), l.contains(&false)) {
                    (true, false) => Cell::Land,
                    (false, _) => Cell::Sea,
                    _ => Cell::Both(Box::new(l)),
                }
            })
            .collect()
    }

    fn enclosed(land: &dyn Fn(Vec3) -> bool, min_fraction: f64) -> Enclosed {
        let area = crate::coast_points::areas(N);
        let sphere = 6.0 * area.iter().sum::<f64>();
        Enclosed::new(&cells(land), N, min_fraction, &|c| area[c % (N * N)] / sphere, &|_| 1.0)
    }

    // spec: GEN-118
    #[test]
    fn the_enclosed_ground_is_what_the_bakes_ocean_rule_leaves_dry() {
        // A noise with areas of many sizes, over all faces; both rules see the same samples.
        let land = |d: Vec3| layer_noise(3, 0x7E57, 0, d * 9.0) > -0.12;
        let res = N * SUBCELLS;
        let sample = |d: Vec3| GlobalSample {
            continent: (SEA_LEVEL_C + if land(d) { 0.5 } else { -0.5 }) as f32,
            elevation_m: 0.0,
            temperature_c: 0.0,
            precipitation_mm: 0.0,
        };
        let faces = core::array::from_fn(|f| {
            (0..=res).flat_map(|y| (0..=res).map(move |x| (f, x, y))).map(|(f, x, y)| sample(direction(f, x, y))).collect()
        });
        let grid = GlobalGrid { seed: 3, res: res as u32, faces };
        let min_fraction = 0.004;
        let (table, ocean) = reference_ocean(&grid, &TangentWarp, min_fraction).expect("a table");
        let e = enclosed(&land, min_fraction);
        let (mut dry, mut wet, mut differ) = (0usize, 0usize, 0usize);
        for f in 0..6 {
            for y in 0..=N * SUBCELLS {
                for x in 0..=N * SUBCELLS {
                    if land(direction(f, x, y)) {
                        continue;
                    }
                    let is_ocean = ocean.get(Face(f as u8), x as u32, y as u32);
                    let ours = e.at(f, x as f64 / SUBCELLS as f64, y as f64 / SUBCELLS as f64).is_none();
                    dry += usize::from(!is_ocean);
                    wet += usize::from(is_ocean);
                    differ += usize::from(ours != is_ocean);
                }
            }
        }
        assert!(
            dry > 1000 && wet > 1000 && table.components.len() > 20,
            "areas of both kinds: {dry} dry, {wet} wet, {} areas",
            table.components.len()
        );
        assert_eq!(differ, 0, "of {} samples below sea level", dry + wet);
    }

    // spec: GEN-118
    #[test]
    fn a_basin_over_a_cube_corner_is_one_and_a_channel_makes_it_ocean() {
        let corner = Vec3::new(1.0, 1.0, 1.0).normalized();
        let far = |d: Vec3, r: f64| libm::acos(d.dot(corner).clamp(-1.0, 1.0)) > r;
        // A basin of 0.3 rad, a ring of land to 0.6 rad, the ocean beyond; the channel runs through the ring.
        let ring = |d: Vec3| far(d, 0.3) && !far(d, 0.6);
        let along = Vec3::new(1.0, -1.0, 0.0).normalized();
        let channel = |d: Vec3| d.dot(along) > 0.0 && libm::fabs(d.dot(corner.cross(along))) < 0.03;
        // The basin holds 2.2 % of the sphere, less than half of it on any face.
        let closed = enclosed(&ring, 0.015);
        let small = enclosed(&ring, 0.03);
        let open = enclosed(&|d| ring(d) && !channel(d), 0.03);
        for (f, x, y) in [(0, 15.5, 15.5), (0, 13.5, 14.5)] {
            let d = direction(f, (x * SUBCELLS as f64) as usize, (y * SUBCELLS as f64) as usize);
            assert!(!far(d, 0.3), "the point lies in the basin");
            assert_eq!(
                (closed.at(f, x, y).is_some(), small.at(f, x, y).is_some(), open.at(f, x, y).is_some()),
                (false, true, false),
                "at {x}, {y}"
            );
        }
    }
}
