//! The base of the G-RT fixture (GEN-177 follow-up, architect 2026-11-12): the in-memory `--world` base cannot carry a commit baked over the 16384-node lattice (its bake is capped at 1,024 cells a face edge, so `B + L`
//! would put the ground hundreds of metres off its trench), and there is no global base store for a frame-time fixture. This lattice answers the fixture region's rectangle with the exact values of the production
//! lattice (`BakeInputs::base` at the nodes, f32 as stored) sampled once, before the first frame, and everywhere else the coarse in-memory lattice, read bilinearly at the finer node. A fixture, not the world: the
//! rectangle's edge is a seam between exact and coarse ground, far from the flight over the region (the output says so).

use std::sync::Arc;

use planet_core::{par, Face, Vec3};
use planet_generators::global::{GlobalSample, LatticeSource, ReadError};

/// A lattice of `res` cells a face edge that holds exact elevations over rectangles of faces (one per region, VIEW-079) and reads `coarse` (a lattice with a whole-number divisor of `res` cells)
/// elsewhere.
pub struct FixtureLattice {
    res: u32,
    rects: Vec<Rect>,
    coarse: Arc<dyn LatticeSource + Send>,
}

/// One rectangle of exact nodes: `w x h` nodes from `(i0, j0)` of `face`, row-major.
struct Rect {
    face: Face,
    i0: u32,
    j0: u32,
    w: usize,
    h: usize,
    z: Vec<f32>,
}

impl Rect {
    fn holds(&self, face: Face, i: u32, j: u32) -> bool {
        face == self.face && i >= self.i0 && j >= self.j0 && ((i - self.i0) as usize) < self.w && ((j - self.j0) as usize) < self.h
    }
}

impl FixtureLattice {
    /// Samples `base(direction(i, j))` for the nodes `i0 .. i0 + w`, `j0 .. j0 + h` of `face` on `threads` (a pure function of the node: the same values on any thread count). `direction` maps a node to its
    /// direction on the sphere (the store lattice is vertex-based: vertex `k` lies at `2k/res - 1` on the face).
    pub fn sample(
        res: u32,
        face: Face,
        rect: (u32, u32, usize, usize),
        direction: &(dyn Fn(u32, u32) -> Vec3 + Sync),
        base: &(dyn Fn(Vec3) -> f64 + Sync),
        coarse: Arc<dyn LatticeSource + Send>,
        threads: usize,
    ) -> Result<FixtureLattice, String> {
        let (i0, j0, w, h) = rect;
        let coarse_res = coarse.res();
        if coarse_res == 0 || coarse_res > res || !res.is_multiple_of(coarse_res) {
            return Err(format!("the coarse lattice of {coarse_res} cells does not divide the {res} cells of the fixture lattice"));
        }
        if w == 0 || h == 0 || i0 as usize + w > res as usize + 1 || j0 as usize + h > res as usize + 1 {
            return Err(format!("the rectangle {rect:?} lies outside the {} nodes of a face edge", res as usize + 1));
        }
        let z = par::map(&threads, w * h, &|c| base(direction(i0 + (c % w) as u32, j0 + (c / w) as u32)) as f32);
        Ok(FixtureLattice { res, rects: vec![Rect { face, i0, j0, w, h, z }], coarse })
    }

    /// Adds the rectangles of `other`, a lattice of the same cells over the same coarse lattice (another region's, VIEW-079). Where two rectangles overlap the first answers: both hold the
    /// same pure function of the node there.
    pub fn merge(mut self, other: FixtureLattice) -> Result<FixtureLattice, String> {
        if other.res != self.res || other.coarse.res() != self.coarse.res() {
            return Err(format!(
                "two region lattices differ: {} and {} cells over coarse lattices of {} and {}",
                self.res,
                other.res,
                self.coarse.res(),
                other.coarse.res()
            ));
        }
        self.rects.extend(other.rects);
        Ok(self)
    }

    /// The nodes the rectangles hold.
    pub fn nodes(&self) -> usize {
        self.rects.iter().map(|r| r.z.len()).sum()
    }

    fn exact(&self, face: Face, i: u32, j: u32) -> Option<f32> {
        let r = self.rects.iter().find(|r| r.holds(face, i, j))?;
        Some(r.z[(j - r.j0) as usize * r.w + (i - r.i0) as usize])
    }
}

impl LatticeSource for FixtureLattice {
    fn res(&self) -> u32 {
        self.res
    }

    fn at(&self, face: Face, i: u32, j: u32) -> Result<GlobalSample, ReadError> {
        if i > self.res || j > self.res {
            return Err(ReadError::Source(format!("node ({}, {i}, {j}) is outside the {} cells of the lattice", face.0, self.res)));
        }
        // The coarse lattice at the finer node (GEN-223): bilinear between its four vertices in the elevation, the precipitation and the temperature at sea level
        // (GEN-220: each vertex's temperature plus the lapse of its own elevation, blended, less the lapse of the finer node's elevation); the continent is the
        // cell corner's. A coarse node off the rectangles reads as it is.
        let ratio = self.res / self.coarse.res();
        let (ci, cj) = (i / ratio, j / ratio);
        let (fi, fj) = (f64::from(i % ratio) / f64::from(ratio), f64::from(j % ratio) / f64::from(ratio));
        let coarse_res = self.coarse.res();
        let (ci1, cj1) = ((ci + 1).min(coarse_res), (cj + 1).min(coarse_res));
        let s = self.coarse.at(face, ci, cj)?;
        let exact = self.exact(face, i, j);
        if fi == 0.0 && fj == 0.0 && exact.is_none() {
            return Ok(s);
        }
        let c = if fi == 0.0 && fj == 0.0 {
            [s, s, s, s]
        } else {
            [s, self.coarse.at(face, ci1, cj)?, self.coarse.at(face, ci, cj1)?, self.coarse.at(face, ci1, cj1)?]
        };
        // One blend for every channel, in the order the elevation was always blended (its bits are unchanged).
        let blend = |v: &dyn Fn(&GlobalSample) -> f64| {
            v(&c[0]) * (1.0 - fi) * (1.0 - fj) + v(&c[1]) * fi * (1.0 - fj) + v(&c[2]) * (1.0 - fi) * fj + v(&c[3]) * fi * fj
        };
        let z = exact.unwrap_or_else(|| blend(&|g| f64::from(g.elevation_m)) as f32);
        let lapse = planet_generators::global::lapse_c;
        let t0 = blend(&|g| f64::from(g.temperature_c) + lapse(f64::from(g.elevation_m)));
        Ok(GlobalSample {
            continent: s.continent,
            elevation_m: z,
            temperature_c: (t0 - lapse(f64::from(z))) as f32,
            precipitation_mm: blend(&|g| f64::from(g.precipitation_mm)) as f32,
        })
    }

    fn elevation_at(&self, face: Face, i: u32, j: u32) -> Result<f32, ReadError> {
        if i > self.res || j > self.res {
            return Err(ReadError::Source(format!("node ({}, {i}, {j}) is outside the {} cells of the lattice", face.0, self.res)));
        }
        if let Some(z) = self.exact(face, i, j) {
            return Ok(z);
        }
        let ratio = self.res / self.coarse.res();
        let (ci, cj) = (i / ratio, j / ratio);
        let (fi, fj) = (f64::from(i % ratio) / f64::from(ratio), f64::from(j % ratio) / f64::from(ratio));
        let e0 = self.coarse.elevation_at(face, ci, cj)?;
        if fi == 0.0 && fj == 0.0 {
            return Ok(e0);
        }
        let coarse_res = self.coarse.res();
        let (ci1, cj1) = ((ci + 1).min(coarse_res), (cj + 1).min(coarse_res));
        let e1 = self.coarse.elevation_at(face, ci1, cj)?;
        let e2 = self.coarse.elevation_at(face, ci, cj1)?;
        let e3 = self.coarse.elevation_at(face, ci1, cj1)?;
        Ok((f64::from(e0) * (1.0 - fi) * (1.0 - fj)
            + f64::from(e1) * fi * (1.0 - fj)
            + f64::from(e2) * (1.0 - fi) * fj
            + f64::from(e3) * fi * fj) as f32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A coarse lattice of 8 cells whose elevation is `10 i + 100 j` on face 2 and fails off it.
    struct Coarse;

    impl LatticeSource for Coarse {
        fn res(&self) -> u32 {
            8
        }
        fn at(&self, face: Face, i: u32, j: u32) -> Result<GlobalSample, ReadError> {
            if face != Face(2) || i > 8 || j > 8 {
                return Err(ReadError::Source(format!("coarse node ({}, {i}, {j})", face.0)));
            }
            Ok(GlobalSample { continent: 1.0, elevation_m: (10 * i + 100 * j) as f32, temperature_c: 5.0, precipitation_mm: 500.0 })
        }
    }

    fn direction(i: u32, j: u32) -> Vec3 {
        Vec3::new(f64::from(i), f64::from(j), 1.0)
    }

    fn base(d: Vec3) -> f64 {
        1000.0 + d.x * 3.0 + d.y * 7.0
    }

    fn lattice(threads: usize) -> FixtureLattice {
        FixtureLattice::sample(64, Face(2), (16, 24, 10, 6), &direction, &base, Arc::new(Coarse), threads).unwrap()
    }

    // spec: GEN-177
    #[test]
    fn the_rectangle_holds_the_exact_base_values_and_nothing_else_does() {
        let l = lattice(2);
        assert_eq!((l.res(), l.nodes()), (64, 60));
        for (i, j) in [(16, 24), (25, 29), (20, 27)] {
            let e = l.at(Face(2), i, j).unwrap().elevation_m;
            assert_eq!(e.to_bits(), (base(direction(i, j)) as f32).to_bits(), "node ({i}, {j}) is the base's");
        }
        // One node outside is the coarse read, not the base's.
        let out = l.at(Face(2), 26, 24).unwrap().elevation_m;
        assert_ne!(out.to_bits(), (base(direction(26, 24)) as f32).to_bits());
    }

    // spec: VIEW-079
    #[test]
    fn two_regions_rectangles_each_hold_their_exact_values_over_one_coarse_lattice() {
        let second = FixtureLattice::sample(64, Face(2), (40, 4, 6, 6), &direction, &base, Arc::new(Coarse), 2).unwrap();
        let l = lattice(2).merge(second).unwrap();
        assert_eq!(l.nodes(), 60 + 36);
        for (i, j) in [(16, 24), (25, 29), (40, 4), (45, 9)] {
            assert_eq!(l.at(Face(2), i, j).unwrap().elevation_m.to_bits(), (base(direction(i, j)) as f32).to_bits(), "node ({i}, {j})");
        }
        // Between the rectangles the coarse lattice answers.
        let want = (10.0 * 30.0 / 8.0 + 100.0 * 10.0 / 8.0) as f32;
        assert!((l.at(Face(2), 30, 10).unwrap().elevation_m - want).abs() < 1e-3);
        // Another cell count is refused.
        let other = FixtureLattice::sample(32, Face(2), (0, 0, 2, 2), &direction, &base, Arc::new(Coarse), 1).unwrap();
        assert!(lattice(1).merge(other).is_err());
    }

    // spec: GEN-177
    #[test]
    fn outside_the_rectangle_the_coarse_lattice_is_read_bilinearly_at_the_finer_node() {
        let l = lattice(1);
        // The coarse elevation is linear, so the bilinear read at node (i, j) of 64 cells is the plane `10 i / 8 + 100 j / 8` exactly.
        for (i, j) in [(0, 0), (8, 8), (40, 56), (64, 64), (3, 5), (61, 2)] {
            let want = (10.0 * f64::from(i) / 8.0 + 100.0 * f64::from(j) / 8.0) as f32;
            let got = l.at(Face(2), i, j).unwrap().elevation_m;
            assert!((got - want).abs() < 1e-3, "node ({i}, {j}): {got} against {want}");
        }
        // The other channels are the coarse lattice's; a node past the lattice or on a face the coarse lattice lacks is an error.
        assert_eq!(l.at(Face(2), 3, 5).unwrap().precipitation_mm, 500.0);
        assert!(l.at(Face(2), 65, 0).is_err() && l.at(Face(3), 0, 0).is_err());
    }

    // spec: GEN-220, GEN-223
    #[test]
    fn the_sea_level_temperature_of_the_fixture_is_the_bilinear_blend_of_the_coarse_nodes_whatever_the_exact_elevation() {
        use planet_generators::climate::SeaLevelLattice;
        use planet_generators::global::lapse_c;
        let l = lattice(1);
        let sea = SeaLevelLattice(&l);
        // Inside the rectangle (exact elevations that differ from the coarse node's) and outside it (the bilinear elevation): T0 is the bilinear blend of the four
        // coarse nodes' T0, each its temperature (5 C) plus the lapse of its own elevation (GEN-220, GEN-223; before GEN-223 it was the cell corner's, constant over
        // the coarse cell: the F9 frame 27989's node-aligned plateaus).
        for (i, j) in [(16, 24), (25, 29), (20, 27), (26, 24), (3, 5), (61, 2), (40, 56)] {
            let t0 = |ci: u32, cj: u32| 5.0 + lapse_c(f64::from(10 * ci.min(8) + 100 * cj.min(8)));
            let (ci, cj, fi, fj) = (i / 8, j / 8, f64::from(i % 8) / 8.0, f64::from(j % 8) / 8.0);
            let want = t0(ci, cj) * (1.0 - fi) * (1.0 - fj)
                + t0(ci + 1, cj) * fi * (1.0 - fj)
                + t0(ci, cj + 1) * (1.0 - fi) * fj
                + t0(ci + 1, cj + 1) * fi * fj;
            let got = f64::from(sea.at(Face(2), i, j).unwrap().temperature_c);
            assert!((got - want).abs() < 1e-4, "node ({i}, {j}): T0 {got} against {want}");
        }
    }

    /// A coarse lattice of 8 cells whose climate varies over the face (2): the temperature `20 - i + 0.5 j` C at the node's own elevation `10 i + 100 j` m and the
    /// precipitation `100 + 40 i + 25 j` mm.
    struct ClimateCoarse;

    impl LatticeSource for ClimateCoarse {
        fn res(&self) -> u32 {
            8
        }
        fn at(&self, face: Face, i: u32, j: u32) -> Result<GlobalSample, ReadError> {
            if face != Face(2) || i > 8 || j > 8 {
                return Err(ReadError::Source(format!("coarse node ({}, {i}, {j})", face.0)));
            }
            let (fi, fj) = (f64::from(i), f64::from(j));
            Ok(GlobalSample {
                continent: 1.0,
                elevation_m: (10.0 * fi + 100.0 * fj) as f32,
                temperature_c: (20.0 - fi + 0.5 * fj) as f32,
                precipitation_mm: (100.0 + 40.0 * fi + 25.0 * fj) as f32,
            })
        }
    }

    // spec: GEN-223
    #[test]
    fn the_climate_channels_are_bilinear_between_the_coarse_nodes_with_no_step_at_a_cell_edge_and_the_corners_kept() {
        use planet_generators::climate::SeaLevelLattice;
        use planet_generators::global::lapse_c;
        let l = FixtureLattice::sample(64, Face(2), (16, 24, 10, 6), &direction, &base, Arc::new(ClimateCoarse), 1).unwrap();
        let sea = SeaLevelLattice(&l);
        let coarse = |ci: u32, cj: u32| ClimateCoarse.at(Face(2), ci.min(8), cj.min(8)).unwrap();
        let coarse_t0 = |ci: u32, cj: u32| {
            let c = coarse(ci, cj);
            f64::from(c.temperature_c) + lapse_c(f64::from(c.elevation_m))
        };
        let blend = |v: &dyn Fn(u32, u32) -> f64, i: u32, j: u32| {
            let (ci, cj, fi, fj) = (i / 8, j / 8, f64::from(i % 8) / 8.0, f64::from(j % 8) / 8.0);
            v(ci, cj) * (1.0 - fi) * (1.0 - fj)
                + v(ci + 1, cj) * fi * (1.0 - fj)
                + v(ci, cj + 1) * (1.0 - fi) * fj
                + v(ci + 1, cj + 1) * fi * fj
        };
        let p_of = |ci: u32, cj: u32| f64::from(coarse(ci, cj).precipitation_mm);
        // Every node of rows across the rectangle and outside it: the precipitation and the sea-level temperature are the blend (f32 rounding).
        for j in [0u32, 7, 8, 9, 26, 63, 64] {
            for i in 0..=64u32 {
                let got = l.at(Face(2), i, j).unwrap();
                let (p, t0) = (blend(&p_of, i, j), blend(&coarse_t0, i, j));
                assert!(
                    (f64::from(got.precipitation_mm) - p).abs() < 1e-3,
                    "node ({i}, {j}): precipitation {} against {p}",
                    got.precipitation_mm
                );
                let got_t0 = f64::from(sea.at(Face(2), i, j).unwrap().temperature_c);
                assert!((got_t0 - t0).abs() < 1e-3, "node ({i}, {j}): T0 {got_t0} against {t0}");
            }
        }
        // The coarse nodes keep their own values (a corner of four cells, off the rectangle).
        for (ci, cj) in [(0u32, 0u32), (1, 1), (7, 2), (8, 8)] {
            let got = l.at(Face(2), 8 * ci, 8 * cj).unwrap();
            let want = coarse(ci, cj);
            assert_eq!(
                (got.precipitation_mm.to_bits(), got.temperature_c.to_bits()),
                (want.precipitation_mm.to_bits(), want.temperature_c.to_bits()),
                "coarse node ({ci}, {cj})"
            );
        }
        // No step at a cell edge: neighbouring nodes of a row differ by at most the coarse step over the ratio (40 mm / 8 = 5 mm), never by a coarse step.
        for j in [3u32, 30] {
            for i in 0..64u32 {
                let (a, b) = (l.at(Face(2), i, j).unwrap().precipitation_mm, l.at(Face(2), i + 1, j).unwrap().precipitation_mm);
                assert!((b - a - 5.0).abs() < 1e-3, "nodes ({i}, {j}) to ({}, {j}): {a} -> {b}", i + 1);
            }
        }
    }

    // spec: GEN-177
    #[test]
    fn the_sampling_is_the_same_on_one_and_eight_threads_and_bad_rectangles_are_refused() {
        let (a, b) = (lattice(1), lattice(8));
        assert!(a.rects[0].z.iter().zip(&b.rects[0].z).all(|(x, y)| x.to_bits() == y.to_bits()));
        let bad = |rect| FixtureLattice::sample(64, Face(2), rect, &direction, &base, Arc::new(Coarse), 1).is_err();
        assert!(bad((60, 0, 10, 4)), "past the edge");
        assert!(bad((0, 0, 0, 4)), "empty");
        assert!(FixtureLattice::sample(60, Face(2), (0, 0, 2, 2), &direction, &base, Arc::new(Coarse), 1).is_err(), "8 does not divide 60");
    }

    // spec: GEN-177
    #[test]
    fn elevation_at_matches_at_elevation_m_bit_for_bit_inside_and_outside_rectangles() {
        let l = lattice(2);
        for (i, j) in [(0, 0), (16, 24), (20, 27), (25, 29), (26, 24), (30, 10), (64, 64)] {
            let a = l.at(Face(2), i, j).unwrap().elevation_m;
            let b = l.elevation_at(Face(2), i, j).unwrap();
            assert_eq!(a.to_bits(), b.to_bits(), "node ({i}, {j}): elevation_at must match at().elevation_m bit-for-bit");
        }
        assert!(l.elevation_at(Face(2), 65, 0).is_err());
    }
}

#[cfg(test)]
mod rectangle_tests {
    use crate::worldfield::fixture_rectangle;
    use planet_cache::l_writer::CommitSpec;

    fn spec() -> CommitSpec {
        // The G-RT fixture's: 98,304 local cells over 16,384 nodes (6 cells a node), tiles of 768 and a halo of 64.
        CommitSpec {
            res: 16_384,
            cells: 98_304,
            tile: 768,
            halo: 64,
            radius_m: 6_371_000.0,
            seed: 14,
            sea_level_m: 0.0,
            canonical_flood: true,
            width_a: 7.2,
            width_b: 0.5,
            base_id: 1,
            inputs_id: 2,
        }
    }

    // spec: GEN-177
    #[test]
    fn the_rectangle_holds_every_tile_with_its_halo_and_a_tile_of_margin_and_the_c1_stencil() {
        // The G-RT fixture's tiles on face 1: ti 83..=93, tj 7..=17 (as its commit lists them).
        let tiles: Vec<(u8, u32, u32)> = (7..=17).flat_map(|tj| (83..=93).map(move |ti| (1u8, ti, tj))).collect();
        let (face, (i0, j0, w, h)) = fixture_rectangle(&spec(), tiles.iter().copied()).unwrap();
        assert_eq!(face.0, 1);
        // The local cell range of the tiles with halo: [83 * 768 - 64, 94 * 768 + 64); a node every 6 cells; a tile of margin (128 nodes) and 3 + 4 nodes of stencil.
        let (lo, hi) = ((83 * 768 - 64) / 6, (94 * 768 + 64) / 6);
        assert!(i64::from(i0) <= lo as i64 - 128 - 2, "the margin is a tile and the stencil is 3 nodes: {i0} against {lo}");
        assert!((i0 as usize + w) as i64 >= hi as i64 + 128 + 3, "the far side: {} against {hi}", i0 as usize + w);
        assert!(j0 > 0 && h > 0 && (j0 as usize + h) <= 16_385);
        // A face-edge commit is clamped to the face and a two-face commit is refused.
        let (_, (i0, _, w, _)) = fixture_rectangle(&spec(), [(1u8, 0u32, 0u32), (1, 1, 1)].into_iter()).unwrap();
        assert_eq!(i0, 0);
        assert!(i0 as usize + w <= 16_385);
        assert!(fixture_rectangle(&spec(), [(1u8, 5u32, 5u32), (2, 5, 5)].into_iter()).is_err());
        assert!(fixture_rectangle(&spec(), std::iter::empty()).is_err());
    }
}
