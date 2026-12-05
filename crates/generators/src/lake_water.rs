//! The lakes as a water producer (REND-058, item 15 PR 4a): a direction answers with its lake when the commit's lake mask has the local cell under it wet. The mask and the lake levels come
//! through [`LakeMaskSource`] (the cache implements it over a commit: the L tiles' water sections and the basin tables of the same commit, CON-22); this module only maps the direction to the
//! cell and names the body. Listed after the sea producer in a [`crate::water::WaterField`], so the sea wins where both answer.

use planet_core::cube::{direction_to_face, FaceMapping};
use planet_core::Face;
use planet_world_def::LiquidKindId;

use crate::global::ReadError;
use crate::water::{WaterBodyId, WaterProducer, WaterQuery, WaterSample};

/// The body kinds packed into a [`WaterBodyId`] (REND-058): the kind in bits 60..62, the payload below. The sea is [`WaterBodyId::SEA`] (kind 0, payload 1); a lake is kind 1 with
/// its face in bits 32..40 and its index in that face's basin table in bits 0..32. Bit 63 stays reserved for the bake's component labels ([`WaterBodyId::LABEL_BIT`]).
pub const BODY_KIND_SHIFT: u32 = 60;
pub const BODY_KIND_LAKE: u64 = 1;

/// The body of the lake at `index` of the basin table of `face`.
pub fn lake_body(face: Face, index: u32) -> WaterBodyId {
    WaterBodyId((BODY_KIND_LAKE << BODY_KIND_SHIFT) | (u64::from(face.0) << 32) | u64::from(index))
}

/// The face and table index of a lake body, `None` for any other body.
pub fn lake_of_body(body: WaterBodyId) -> Option<(Face, u32)> {
    (body.0 >> BODY_KIND_SHIFT == BODY_KIND_LAKE).then_some((Face(((body.0 >> 32) & 0xff) as u8), (body.0 & 0xffff_ffff) as u32))
}

/// A lake under one local cell of the mask grid: the face whose basin table lists it, its index there and its level in metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LakeCell {
    pub face: Face,
    pub index: u32,
    pub level_m: f64,
}

/// The flag of [`LakeMaskSource::window_flags`] for a cell of lake water (`lake_at` answers a lake).
pub const FLAG_WATER: u8 = 1;
/// The flag of [`LakeMaskSource::window_flags`] for a cell of a lake's bowl, its water included (`bowl_at` answers a lake).
pub const FLAG_BOWL: u8 = 2;

/// The lake mask of a commit, read by local cell.
pub trait LakeMaskSource: Sync {
    /// Local cells a face edge of the mask grid.
    fn cells(&self) -> usize;
    /// The lake whose water the mask has at local cell `(i, j)` of `face`, if any (a cell outside the face or of a tile the commit does not hold is dry).
    fn lake_at(&self, face: Face, i: i64, j: i64) -> Result<Option<LakeCell>, ReadError>;
    /// The lake whose bowl holds local cell `(i, j)` of `face`, if any (REND-065; the viewer's `LiveLakes` answers the water, the flood and the commit's bowl whole): its water or a cell of its basin above the water, up to the spill rim, bounded by the lake's own label. A source with no bowl
    /// (a mask made before the bowl) answers the water: the bowl is the wet mask.
    fn bowl_at(&self, face: Face, i: i64, j: i64) -> Result<Option<LakeCell>, ReadError> {
        self.lake_at(face, i, j)
    }
    /// The liquid of the lakes: the sea's (`body.<n>.sea.liquid`, WDEF-006), which the viewer gives its source; the water of the Earth table for a source that does not know one (a test source).
    fn liquid(&self) -> LiquidKindId {
        LiquidKindId::WATER
    }
    /// The water and bowl flags ([`FLAG_WATER`], [`FLAG_BOWL`]) of the window of cells `i0..i0 + w` by `j0..j0 + h` of `face`, row by row (`j` outer, `i` inner); a cell outside the face is dry (0). The answer is
    /// the one `lake_at` and `bowl_at` give cell by cell, and an error where either would fail (GEN-205: the water halo asks it a block at a time). The default reads the cells; a source that holds its
    /// lakes by tile answers with one lookup of each tile it touches.
    fn window_flags(&self, face: Face, i0: i64, j0: i64, w: usize, h: usize) -> Result<Vec<u8>, ReadError> {
        let mut out = Vec::with_capacity(w * h);
        for j in 0..h as i64 {
            for i in 0..w as i64 {
                let (ci, cj) = (i0 + i, j0 + j);
                let mut f = 0;
                if self.lake_at(face, ci, cj)?.is_some() {
                    f |= FLAG_WATER;
                }
                if self.bowl_at(face, ci, cj)?.is_some() {
                    f |= FLAG_BOWL;
                }
                out.push(f);
            }
        }
        Ok(out)
    }
    /// An identity of the mask's content (a commit's id, a hash of the commits'; 0 only for a source that has none, a test source). Every source answers it, with no default: the keys of a field whose
    /// water halo reads the mask follow it (GEN-205), so a mask that forgot it would share a cache key with another.
    fn identity(&self) -> u64;

    /// Whether this source answers the live flood on top of the baked water ([`LiveLakes`](crate::lake_flood::LiveLakes) does): the water halo (GEN-205) refuses such a source, because a halo made from the flood
    /// would move drawn heights beyond an edit's footprint (GEN-204, CON-29).
    fn holds_live_flood(&self) -> bool {
        false
    }

    /// Whether the box of cells `i0..=i1`, `j0..=j1` of `face` certainly holds no lake water (cells beyond the face are not asked about). A source that cannot tell says `false`: the answer is a certificate, never a guess
    /// (GEN-205's dry-block certificate).
    fn lake_free_box(&self, _face: Face, _i0: i64, _j0: i64, _i1: i64, _j1: i64) -> bool {
        false
    }
    /// The highest level of any lake that has water in the cells `i0..=i1` by `j0..=j1` of `face` (clamped to the face), `None` where there is none (REND-071: the frustum cut keeps the
    /// water of a lake above a bed it does not see). The default reads the cells, every cell of a box of up to 4,096 and a regular sample of a larger one (a lake narrower than the
    /// step can be missed); a source that holds its lakes by tile answers from a per-tile index.
    fn highest_level_in(&self, face: Face, i0: i64, j0: i64, i1: i64, j1: i64) -> Result<Option<f64>, ReadError> {
        let last = self.cells() as i64 - 1;
        let (i0, j0, i1, j1) = (i0.max(0), j0.max(0), i1.min(last), j1.min(last));
        if i0 > i1 || j0 > j1 {
            return Ok(None);
        }
        let (w, h) = (i1 - i0 + 1, j1 - j0 + 1);
        let step = (((w * h) as f64 / 4096.0).sqrt().ceil() as i64).max(1);
        let mut best: Option<f64> = None;
        let mut j = j0;
        while j <= j1 {
            let mut i = i0;
            while i <= i1 {
                if let Some(c) = self.lake_at(face, i, j)? {
                    best = Some(best.map_or(c.level_m, |b| b.max(c.level_m)));
                }
                i += step;
            }
            j += step;
        }
        Ok(best)
    }
    /// The highest level of any lake of the source, `None` for a source with no lake: the upper bound the frustum cut uses for a cap too wide to look up (REND-071; it keeps the bounds nested). The default
    /// reads the cells of every face on the grid of [`highest_level_in`](LakeMaskSource::highest_level_in); a source that lists its lakes answers from the list.
    fn highest_level(&self) -> Result<Option<f64>, ReadError> {
        let n = self.cells() as i64;
        let mut best: Option<f64> = None;
        for f in 0..6u8 {
            if let Some(l) = self.highest_level_in(Face(f), 0, 0, n - 1, n - 1)? {
                best = Some(best.map_or(l, |b| b.max(l)));
            }
        }
        Ok(best)
    }
    /// What the source's answers to the frustum cut depend on besides its cells: a number that differs between two sources whose cut levels may differ (0 for a stub). The cached tile volumes of the
    /// node selection are keyed by it (REND-071).
    fn cull_key(&self) -> u64 {
        0
    }
    /// A number that moves when the levels the source names to the frustum cut change within one [`cull_key`](LakeMaskSource::cull_key) (a live flood grows or shrinks): the selection then drops its
    /// cached tile volumes (REND-071). 0 for a source that never changes.
    fn cull_revision(&self) -> u64 {
        0
    }
}

/// The lakes of a commit as water: W is the lake's level where the mask is wet. With a live surface ([`LakeProducer::with_surface`], REND-065) it is the level where the lake's bowl holds and the surface
/// (`B + L`, edits included) lies under the level: a bay dug into the bowl is wet and an island raised in the water is dry, so the CPU answer is the one the water pass draws (CON-28).
pub struct LakeProducer<'a> {
    map: &'a (dyn FaceMapping + Sync),
    mask: &'a dyn LakeMaskSource,
    liquid: LiquidKindId,
    /// The live surface `B + L` at a unit direction, in metres: none reads the baked wet mask.
    surface: Option<&'a (dyn Fn(planet_core::Vec3) -> f64 + Sync)>,
}

impl<'a> LakeProducer<'a> {
    /// The liquid is the sea's for now (architect, 2026-11-11: a fresh or saline liquid is a schema change of its own).
    pub fn new(map: &'a (dyn FaceMapping + Sync), mask: &'a dyn LakeMaskSource, liquid: LiquidKindId) -> LakeProducer<'a> {
        LakeProducer { map, mask, liquid, surface: None }
    }
    /// Answers the bowl under the live surface instead of the baked wet mask: wet where the lake's bowl holds and `surface(dir)` is under the lake's level.
    pub fn with_surface(mut self, surface: &'a (dyn Fn(planet_core::Vec3) -> f64 + Sync)) -> LakeProducer<'a> {
        self.surface = Some(surface);
        self
    }

    /// The local cell of the mask grid under a unit direction.
    pub fn cell_of(&self, dir: planet_core::Vec3) -> (Face, i64, i64) {
        let (face, u, v) = direction_to_face(self.map, dir);
        let n = self.mask.cells() as f64;
        let to = |x: f64| ((x + 1.0) * 0.5 * n).floor().clamp(0.0, n - 1.0) as i64;
        (face, to(u), to(v))
    }
}

impl WaterProducer for LakeProducer<'_> {
    fn water_at(&self, q: &WaterQuery) -> Result<Option<WaterSample>, ReadError> {
        let (face, i, j) = self.cell_of(q.dir);
        let cell = match self.surface {
            Some(surface) => self.mask.bowl_at(face, i, j)?.filter(|l| surface(q.dir) < l.level_m),
            None => self.mask.lake_at(face, i, j)?,
        };
        Ok(cell.map(|l| WaterSample { level_m: l.level_m, body: lake_body(l.face, l.index), kind: self.liquid }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // spec: REND-058
    #[test]
    fn a_lake_body_never_equals_the_sea_or_a_bake_label_and_round_trips() {
        for f in 0..6u8 {
            for index in [0u32, 1, 7, u32::MAX] {
                let b = lake_body(Face(f), index);
                assert_ne!(b, WaterBodyId::SEA);
                assert_eq!(b.0 & WaterBodyId::LABEL_BIT, 0, "bit 63 stays the bake labels'");
                assert_eq!(lake_of_body(b), Some((Face(f), index)));
            }
        }
        assert_eq!(lake_of_body(WaterBodyId::SEA), None);
        assert_eq!(lake_of_body(WaterBodyId(WaterBodyId::LABEL_BIT | 5)), None);
        assert_ne!(lake_body(Face(0), 1), lake_body(Face(1), 1), "the face is part of the body");
    }

    /// A lake grid of 64 cells a face edge on face 2: the baked water is the cells `i < 8`, the bowl the cells `i < 24`; the level is 100 m.
    struct Basin;
    impl LakeMaskSource for Basin {
        fn identity(&self) -> u64 {
            0 // a source with no identity (a test source)
        }
        fn cells(&self) -> usize {
            64
        }
        fn lake_at(&self, face: Face, i: i64, j: i64) -> Result<Option<LakeCell>, ReadError> {
            Ok((face == Face(2) && (0..64).contains(&j) && (0..8).contains(&i)).then_some(LakeCell {
                face: Face(2),
                index: 0,
                level_m: 100.0,
            }))
        }
        fn bowl_at(&self, face: Face, i: i64, j: i64) -> Result<Option<LakeCell>, ReadError> {
            Ok((face == Face(2) && (0..64).contains(&j) && (0..24).contains(&i)).then_some(LakeCell {
                face: Face(2),
                index: 0,
                level_m: 100.0,
            }))
        }
    }

    fn query_at(map: &dyn planet_core::cube::FaceMapping, face: Face, i: f64, j: f64) -> WaterQuery {
        use crate::global::{locate_direction, GlobalSample};
        let dir = planet_core::cube::face_to_direction(map, face, 2.0 * (i + 0.5) / 64.0 - 1.0, 2.0 * (j + 0.5) / 64.0 - 1.0);
        let ground = GlobalSample { continent: 1.0, elevation_m: 0.0, temperature_c: 0.0, precipitation_mm: 0.0 };
        WaterQuery { dir, pos: locate_direction(64, map, dir).expect("a position"), ground }
    }

    // spec: REND-065, CON-28, TEST-194
    #[test]
    fn the_cpu_water_field_over_the_viewers_lakes_is_wet_in_the_whole_bowl_where_the_live_surface_is_under_the_level() {
        use planet_core::TangentWarp;
        let lakes = crate::lake_flood::LiveLakes::new(std::sync::Arc::new(Basin));
        // The live surface is 90 m (under the level) in the cells 0 to 15 and outside the bowl, 130 m on the rest of the basin (cells 16 to 23): the baked water is dry there (the bake's surface lay above the level).
        let surface = |d: planet_core::Vec3| {
            let (_, u, _) = planet_core::cube::direction_to_face(&TangentWarp, d);
            let i = (u + 1.0) * 32.0;
            if !(16.0..24.0).contains(&i) {
                90.0
            } else {
                130.0
            }
        };
        let p = LakeProducer::new(&TangentWarp, &lakes, LiquidKindId::WATER).with_surface(&surface);
        let wet = |i: f64, j: f64| p.water_at(&query_at(&TangentWarp, Face(2), i, j)).unwrap().is_some();
        assert!(
            wet(12.0, 30.0),
            "a basin cell the bake left dry, under the level on the live surface, is the lake's water on the CPU as the pass draws it"
        );
        assert!(wet(3.0, 30.0), "the baked water stays wet");
        assert!(!wet(20.0, 30.0), "a basin cell above the level on the live surface is dry");
        assert!(!wet(40.0, 30.0), "ground under the level past the rim of the bowl is not the lake's");
    }

    // spec: REND-058, REND-065, TEST-185
    #[test]
    fn the_cpu_water_field_answers_the_bowl_under_the_live_surface_a_dug_bay_is_wet_and_a_raised_island_dry() {
        use planet_core::TangentWarp;
        let p_plain = LakeProducer::new(&TangentWarp, &Basin, LiquidKindId::WATER);
        let wet = |p: &LakeProducer, i: f64, j: f64| p.water_at(&query_at(&TangentWarp, Face(2), i, j)).unwrap().is_some();
        // The baked mask, with no surface: the water of the bake (REND-058), as before the bowl.
        assert!(wet(&p_plain, 3.0, 30.0) && !wet(&p_plain, 15.0, 30.0) && !wet(&p_plain, 40.0, 30.0));
        // A surface that is the unedited ground: 90 m under the baked water, 130 m on the bank, 90 m again outside the bowl.
        let ground = |d: planet_core::Vec3| {
            let (_, u, _) = planet_core::cube::direction_to_face(&TangentWarp, d);
            let i = (u + 1.0) * 32.0;
            if i < 8.0 || i >= 24.0 {
                90.0
            } else {
                130.0
            }
        };
        let live = LakeProducer::new(&TangentWarp, &Basin, LiquidKindId::WATER).with_surface(&ground);
        assert!(wet(&live, 3.0, 30.0), "the baked water stays wet under the level");
        assert!(!wet(&live, 15.0, 30.0), "a bank above the level is dry");
        assert!(!wet(&live, 40.0, 30.0), "ground under the level outside the bowl is not the lake's");
        // A bay dug into the bank (the surface drops under the level inside the bowl): wet on the CPU, as the pass draws it.
        let bay = |d: planet_core::Vec3| {
            if (12.0..18.0).contains(&((planet_core::cube::direction_to_face(&TangentWarp, d).1 + 1.0) * 32.0)) {
                60.0
            } else {
                ground(d)
            }
        };
        let dug = LakeProducer::new(&TangentWarp, &Basin, LiquidKindId::WATER).with_surface(&bay);
        assert!(wet(&dug, 15.0, 30.0), "the dug bay is wet");
        assert!(!wet(&dug, 20.0, 30.0), "the bank beside it is dry");
        let a_level = dug.water_at(&query_at(&TangentWarp, Face(2), 15.0, 30.0)).unwrap().unwrap();
        assert_eq!((a_level.level_m, a_level.body), (100.0, lake_body(Face(2), 0)));
        // An island raised in the baked water (the surface over the level): dry.
        let island = |d: planet_core::Vec3| {
            if (2.0..5.0).contains(&((planet_core::cube::direction_to_face(&TangentWarp, d).1 + 1.0) * 32.0)) {
                140.0
            } else {
                ground(d)
            }
        };
        let isle = LakeProducer::new(&TangentWarp, &Basin, LiquidKindId::WATER).with_surface(&island);
        assert!(!wet(&isle, 3.0, 30.0) && wet(&isle, 6.5, 30.0), "the island is dry, the water round it is wet");
    }

    struct Dry(usize);
    impl LakeMaskSource for Dry {
        fn identity(&self) -> u64 {
            0 // a source with no identity (a test source)
        }
        fn cells(&self) -> usize {
            self.0
        }
        fn lake_at(&self, _: Face, _: i64, _: i64) -> Result<Option<LakeCell>, ReadError> {
            Ok(None)
        }
    }

    // spec: REND-058
    #[test]
    fn border_cells_cube_edges_and_corners_map_to_a_cell_of_their_face_at_production_size() {
        use planet_core::{TangentWarp, Vec3};
        let n = 98_304usize;
        let src = Dry(n);
        let p = LakeProducer::new(&TangentWarp, &src, LiquidKindId::WATER);
        let g = crate::bake::tile::TileGrid { cells: n, tile: 768, halo: 64, radius_m: 6_371_000.0 };
        let ks = [0i64, 1, n as i64 / 2, n as i64 - 2, n as i64 - 1];
        for f in 0..6u8 {
            for &i in &ks {
                for &j in &ks {
                    assert_eq!(p.cell_of(g.direction(Face(f), i, j)), (Face(f), i, j), "face {f} cell ({i}, {j})");
                }
            }
        }
        // The 12 edge midpoints and 8 corners: a border cell of the face the mapping gives.
        let mut dirs = Vec::new();
        for a in [-1.0f64, 0.0, 1.0] {
            for b in [-1.0f64, 0.0, 1.0] {
                for c in [-1.0f64, 0.0, 1.0] {
                    let zeros = [a, b, c].iter().filter(|&&x| x == 0.0).count();
                    if zeros <= 1 {
                        dirs.push(Vec3::new(a, b, c).normalized());
                    }
                }
            }
        }
        assert_eq!(dirs.len(), 20);
        let last = n as i64 - 1;
        for d in dirs {
            let (_, i, j) = p.cell_of(d);
            assert!(i == 0 || i == last || j == 0 || j == last, "{d:?} maps to an inner cell ({i}, {j})");
            assert!((0..=last).contains(&i) && (0..=last).contains(&j));
        }
    }
}
