//! LOD-012: `HeightField::bounds_monotone` — a field that says yes gives bounds that are monotone in the cap: the bounds of a cap inside another lie
//! inside the bounds of the other (up to `MONOTONE_SLACK_M`). Random nested caps, every field that says yes.

use std::sync::Arc;

use planet_core::cube::TangentWarp;
use planet_core::hash::SplitMix64;
use planet_core::Vec3;
use planet_generators::global::{bake, GridSource};
use planet_generators::height::{HeightField, Reference, MONOTONE_SLACK_M};
use planet_generators::height_fields::{build_field, HeightFieldKind};
use planet_generators::stamp::StampStage;
use planet_world_def::footprint::angle_between;
use planet_world_def::stamp::{BrushKind, Stamp, StampKind, Stroke};
use planet_world_def::{BodyId, GenContext, ItemSpec, WorldDefinition, DEFAULT_ITEM_LAYER};

const R: f64 = 6_371_000.0;

fn dir(x: f64, y: f64, z: f64) -> Vec3 {
    Vec3::new(x, y, z).normalized()
}

/// The point at angle `r` from `centre` on the bearing `t`.
fn around(centre: Vec3, t: f64, r: f64) -> Vec3 {
    let a = if centre.x.abs() < 0.9 { Vec3::new(1.0, 0.0, 0.0) } else { Vec3::new(0.0, 1.0, 0.0) };
    let e1 = (a - centre * centre.dot(a)).normalized();
    let e2 = centre.cross(e1);
    (centre * libm::cos(r) + (e1 * libm::cos(t) + e2 * libm::sin(t)) * libm::sin(r)).normalized()
}

fn eroded(kind: HeightFieldKind) -> Box<dyn HeightField> {
    let grid = bake(7, &TangentWarp, 128, 2).unwrap();
    let def = WorldDefinition::single_planet(R, 7);
    let src = Box::leak(Box::new(GridSource(Box::leak(Box::new(grid)))));
    build_field(kind, &GenContext::new(&def), BodyId::PLANET, src, [1; 16]).unwrap()
}

fn item(id: u128, priority: i32, at: Vec3, reach_m: f64, max_delta_m: f64, stamp: Stamp) -> ItemSpec {
    ItemSpec { id, layer: DEFAULT_ITEM_LAYER.into(), priority, dir: at, content_hash: 0, reach_m, max_delta_m, stamp: None }
        .with_stamp(stamp)
}

/// The worst excess of an inner cap's bounds over its outer cap's, over `n` random nested pairs near `anchor` (radii from 1e-7 to 0.05 rad).
fn worst_excess(f: &dyn HeightField, anchor: Vec3, seed: u64, n: usize) -> (f64, String) {
    let mut rng = SplitMix64(seed);
    let (mut worst, mut at) = (0.0f64, String::new());
    for _ in 0..n {
        let theta = libm::pow(10.0, -7.0 + 5.7 * rng.next_f64());
        let spread = theta * 50.0 * rng.next_f64();
        let c = around(anchor, rng.next_f64() * std::f64::consts::TAU, spread);
        let inner = theta * rng.next_f64();
        let d = (theta - inner) * rng.next_f64();
        let c2 = around(c, rng.next_f64() * std::f64::consts::TAU, d);
        let (olo, ohi) = f.height_bounds(c, theta);
        let (ilo, ihi) = f.height_bounds(c2, inner);
        let ex = (olo - ilo).max(ihi - ohi);
        if ex > worst {
            worst = ex;
            at = format!("centre {c:?} theta {theta:e}, inner {c2:?} {inner:e}: outer [{olo}, {ohi}] inner [{ilo}, {ihi}]");
        }
    }
    (worst, at)
}

fn stage_over(base: Arc<dyn HeightField>, items: Vec<ItemSpec>) -> StampStage<'static> {
    let mut def = WorldDefinition::single_planet(R, 7);
    for i in items {
        def.put_item_spec(BodyId::PLANET, i).unwrap();
    }
    StampStage::new(base, Arc::new(def), BodyId::PLANET, DEFAULT_ITEM_LAYER, 0, 1).unwrap()
}

fn items_near(at: Vec3) -> Vec<ItemSpec> {
    let off = |d: f64, h: Vec3| {
        let t = (h - at * at.dot(h)).normalized();
        (at * libm::cos(d / R) + t * libm::sin(d / R)).normalized()
    };
    let line = |id: u128, kind: StampKind, amount: f64, width: f64, pts: [Vec3; 2]| {
        let far = angle_between(pts[0], pts[1]) * R;
        ItemSpec {
            id,
            layer: DEFAULT_ITEM_LAYER.into(),
            priority: 3,
            dir: pts[0],
            content_hash: 0,
            reach_m: far + width,
            max_delta_m: amount.abs(),
            stamp: None,
        }
        .with_stamp(Stamp::new(kind, [amount, width, 0.0]).with_points(&pts))
    };
    let stroke = |kind: BrushKind, radius_m: f64, strength_m: f64, target_m: Option<f64>, d: f64| Stroke {
        kind,
        radius_m,
        strength_m,
        target_m,
        points: vec![off(d, dir(0.0, 1.0, 0.0)), off(d + 300.0, dir(0.0, 1.0, 0.0))],
    };
    let strokes = [
        stroke(BrushKind::Raise, 200.0, 30.0, None, -500.0),
        stroke(BrushKind::Smooth, 250.0, 20.0, None, -400.0),
        stroke(BrushKind::Flatten, 150.0, 25.0, Some(40.0), -300.0),
        stroke(BrushKind::Lower, 180.0, 15.0, None, -200.0),
    ];
    let brush = ItemSpec {
        id: 9,
        layer: DEFAULT_ITEM_LAYER.into(),
        priority: 4,
        dir: strokes[0].points[0],
        content_hash: 0,
        reach_m: 1_500.0,
        max_delta_m: 90.0,
        stamp: None,
    }
    .with_stamp(Stamp::new(StampKind::Brush, [0.0; 3]).with_strokes(&strokes));
    vec![
        line(5, StampKind::Ridge, 40.0, 400.0, [off(-600.0, dir(1.0, 0.0, 0.0)), off(900.0, dir(0.0, 1.0, 1.0))]),
        line(6, StampKind::Channel, 25.0, 300.0, [off(-300.0, dir(0.0, 1.0, 0.0)), off(700.0, dir(0.0, 0.0, 1.0))]),
        brush,
        item(1, 0, at, 3_000.0, 60.0, Stamp::new(StampKind::Hill, [30.0, 0.0, 0.0])),
        item(2, 1, off(800.0, dir(0.0, 1.0, 0.0)), 1_500.0, 60.0, Stamp::new(StampKind::Crater, [25.0, 0.0, 0.0])),
        item(3, 2, off(1_000.0, dir(0.0, 0.0, 1.0)), 2_000.0, 200.0, Stamp::new(StampKind::Plateau, [90.0, 0.0, 0.0])),
    ]
}

// spec: LOD-012
#[test]
fn every_field_that_says_its_bounds_are_monotone_gives_nested_bounds_for_nested_caps() {
    let at = dir(1.0, 0.2, 0.1);
    let reference: Arc<dyn HeightField> = Arc::new(Reference(1));
    let er: Arc<dyn HeightField> = Arc::from(eroded(HeightFieldKind::Eroded));
    let te: Arc<dyn HeightField> = Arc::from(eroded(HeightFieldKind::Terrain));
    let c1: Arc<dyn HeightField> = Arc::from(eroded(HeightFieldKind::ErodedC1));
    let st_ref = stage_over(Arc::clone(&reference), items_near(at));
    let st_er = stage_over(Arc::clone(&er), items_near(at));
    let st_te = stage_over(Arc::clone(&te), items_near(at));
    for (name, f) in [
        ("reference", reference.as_ref() as &dyn HeightField),
        ("eroded", er.as_ref()),
        ("terrain", te.as_ref()),
        ("eroded C1", c1.as_ref()),
        ("stamp over reference", &st_ref),
        ("stamp over eroded", &st_er),
        ("stamp over terrain", &st_te),
    ] {
        assert!(f.bounds_monotone(), "{name} says its bounds are monotone");
        for seed in [5, 6] {
            let (w, s) = worst_excess(f, at, seed, 6000);
            assert!(w <= MONOTONE_SLACK_M, "{name}: an inner cap exceeds its outer cap's bounds by {w:e} m: {s}");
        }
    }
}

// spec: LOD-012
#[test]
fn a_field_that_does_not_say_so_is_not_monotone_and_a_stage_over_one_is_not_either() {
    struct Plain;
    impl HeightField for Plain {
        fn height(&self, _: Vec3) -> f64 {
            0.0
        }
        fn seed(&self) -> u64 {
            0
        }
        fn implementation_id(&self) -> &'static str {
            "plain"
        }
        fn version(&self) -> u32 {
            1
        }
        fn max_abs_height_m(&self) -> f64 {
            1.0
        }
    }
    assert!(!Plain.bounds_monotone(), "the default is no");
    let stage = stage_over(Arc::new(Plain), items_near(dir(1.0, 0.2, 0.1)));
    assert!(!stage.bounds_monotone(), "a stage says yes only over a base that does");
}

/// Lakes as discs on a 256-cell grid: every cell whose centre lies within the disc's angle is the disc's lake; the box query reads every cell (a source that answers exactly).
struct Discs {
    discs: Vec<(Vec3, f64, f64)>,
    /// Cells a face edge.
    n: i64,
}

impl planet_generators::lake_water::LakeMaskSource for Discs {
    fn identity(&self) -> u64 {
        0
    }
    fn cells(&self) -> usize {
        self.n as usize
    }
    fn lake_at(
        &self,
        face: planet_core::Face,
        i: i64,
        j: i64,
    ) -> Result<Option<planet_generators::lake_water::LakeCell>, planet_generators::global::ReadError> {
        let d = planet_generators::lake_flood::cell_direction(&TangentWarp, self.n, face, i, j);
        let best =
            self.discs.iter().enumerate().filter(|(_, (c, r, _))| angle_between(*c, d) <= *r).max_by(|a, b| a.1 .2.total_cmp(&b.1 .2));
        Ok(best.map(|(k, (_, _, level))| planet_generators::lake_water::LakeCell { face, index: k as u32, level_m: *level }))
    }
    fn highest_level_in(
        &self,
        face: planet_core::Face,
        i0: i64,
        j0: i64,
        i1: i64,
        j1: i64,
    ) -> Result<Option<f64>, planet_generators::global::ReadError> {
        let mut best: Option<f64> = None;
        for j in j0.max(0)..=j1.min(self.n - 1) {
            for i in i0.max(0)..=i1.min(self.n - 1) {
                if let Some(c) = self.lake_at(face, i, j)? {
                    best = Some(best.map_or(c.level_m, |b| b.max(c.level_m)));
                }
            }
        }
        Ok(best)
    }
    fn highest_level(&self) -> Result<Option<f64>, planet_generators::global::ReadError> {
        Ok(self.discs.iter().map(|d| d.2).fold(None, |b: Option<f64>, l| Some(b.map_or(l, |x| x.max(l)))))
    }
}

// spec: LOD-012, REND-071
#[test]
fn the_water_cull_level_of_a_field_with_lakes_nests_in_the_cap_like_the_bounds_do() {
    // Lakes of several levels near the anchor, and the sea at 0 m; the caps run from a tenth of a cell to far beyond the lookup's reach.
    let anchor = dir(0.3, 0.8, 0.5);
    let discs = vec![
        (anchor, 0.004, 120.0),
        (around(anchor, 1.0, 0.03), 0.006, 310.0),
        (around(anchor, 4.0, 0.2), 0.01, 40.0),
        (dir(1.0, 0.02, 0.02), 0.01, 900.0),
    ];
    let cull = planet_generators::water::LakeCull::new(Arc::new(Discs { discs, n: 256 }), Arc::new(TangentWarp));
    let base = Reference(7);
    let field = planet_generators::water::WaterBounded::borrowed(&base, 0.0).with_lakes(cull);
    let mut rng = SplitMix64(11);
    let (mut worst, mut at) = (0.0f64, String::new());
    let (mut lakes_seen, mut sea_seen) = (0, 0);
    for _ in 0..400 {
        let theta = libm::pow(10.0, -4.0 + 4.0 * rng.next_f64());
        let c = around(anchor, rng.next_f64() * std::f64::consts::TAU, 0.3 * rng.next_f64() * rng.next_f64());
        let inner = theta * rng.next_f64();
        let d = (theta - inner) * rng.next_f64();
        let c2 = around(c, rng.next_f64() * std::f64::consts::TAU, d);
        let (outer_level, inner_level) = (field.water_cull_level_at(c, theta), field.water_cull_level_at(c2, inner));
        let ex = inner_level.unwrap_or(f64::NEG_INFINITY) - outer_level.unwrap_or(f64::NEG_INFINITY);
        lakes_seen += usize::from(outer_level.is_some_and(|l| l > 0.0));
        sea_seen += usize::from(outer_level == Some(0.0));
        if ex > worst {
            worst = ex;
            at = format!("outer {c:?} {theta:e} -> {outer_level:?}, inner {c2:?} {inner:e} -> {inner_level:?}");
        }
    }
    assert!(worst <= 0.0, "an inner cap's cull level exceeds its outer cap's by {worst} m: {at}");
    assert!(lakes_seen > 20 && sea_seen > 20, "the caps meet lakes ({lakes_seen}) and open ground ({sea_seen})");
}

// spec: LOD-012, REND-071
#[test]
fn a_cap_across_a_face_edge_finds_the_lake_in_the_sliver_between_two_of_its_rim_points_and_the_level_nests_there_too() {
    // The edge x = y between the faces +X and +Y; a small lake on the +Y side, 0.0003 rad past the edge. A cap of 0.009 rad whose centre lies 0.0085 rad from the edge on the +X side reaches the
    // lake only in the sliver of the cap beyond the edge, between two of the cap's rim points: a cover made of the faces those points fall on misses it.
    let edge = dir(1.0, 1.0, 0.6);
    let toward_x = dir(1.0, -1.0, 0.0);
    let turn = |from: Vec3, to: Vec3, a: f64| (from * libm::cos(a) + to * libm::sin(a)).normalized();
    let lake = turn(edge, toward_x, -0.0003);
    let level = 77.0;
    let cull =
        planet_generators::water::LakeCull::new(Arc::new(Discs { discs: vec![(lake, 0.0004, level)], n: 8192 }), Arc::new(TangentWarp));
    let c = turn(edge, toward_x, 0.0085);
    assert_eq!(cull.highest_level(c, 0.009), Some(level), "the lake in the sliver beyond the edge is found");
    assert_eq!(cull.highest_level(lake, 0.0004), Some(level), "a cap of the lake's own size on the lake finds it");
    assert_eq!(cull.highest_level(turn(edge, toward_x, 0.0396), 0.0001), None, "a small cap 0.04 rad away finds none");
    // Random nested caps round the edge: the inner level is at most the outer's.
    let mut rng = SplitMix64(23);
    let mut worst = f64::NEG_INFINITY;
    let mut found = 0;
    for _ in 0..300 {
        let theta = libm::pow(10.0, -4.0 + 2.0 * rng.next_f64());
        let c = around(edge, rng.next_f64() * std::f64::consts::TAU, 0.012 * rng.next_f64());
        let inner = theta * rng.next_f64();
        let c2 = around(c, rng.next_f64() * std::f64::consts::TAU, (theta - inner) * rng.next_f64());
        let (o, i) = (cull.highest_level(c, theta), cull.highest_level(c2, inner));
        found += usize::from(o.is_some());
        worst = worst.max(i.unwrap_or(f64::NEG_INFINITY) - o.unwrap_or(f64::NEG_INFINITY));
    }
    assert!(worst <= 0.0, "an inner cap's cut level exceeds its outer cap's by {worst}");
    assert!(found > 30, "the caps meet the lake: {found}");
}

// spec: LOD-012, REND-071
#[test]
fn the_faces_a_cap_asks_for_are_the_faces_it_can_meet_so_the_cut_level_nests_over_the_whole_sphere() {
    // The numerics review's counterexample: a lake on +Y at the +X edge (z = 0); caps whose centres lie 0.199 and 0.2005 from the +Y axis's plane (the old filter asked +Y for the second only).
    let lake = dir(1.0, 1.001, 0.0);
    let cull =
        planet_generators::water::LakeCull::new(Arc::new(Discs { discs: vec![(lake, 0.0004, 77.0)], n: 8192 }), Arc::new(TangentWarp));
    let at = |sin_a: f64| Vec3::new(libm::sqrt(1.0 - sin_a * sin_a), sin_a, 0.0);
    let outer = cull.highest_level(at(0.199), 0.009);
    let inner = cull.highest_level(at(0.2005), 0.004);
    assert!(inner.unwrap_or(f64::NEG_INFINITY) <= outer.unwrap_or(f64::NEG_INFINITY), "inner {inner:?} above outer {outer:?}");
    assert_eq!(inner, None, "a cap 78 degrees from the lake finds none");
    // A sweep over the whole sphere with lakes on edges and at corners.
    let discs = vec![
        (dir(1.0, 1.0, 0.0), 0.02, 50.0),
        (dir(1.0, 0.0, 1.0), 0.03, 120.0),
        (dir(0.0, 1.0, -1.0), 0.02, 310.0),
        (dir(1.0, 1.0, 1.0), 0.03, 20.0),
        (dir(-1.0, -1.0, 1.0), 0.02, 700.0),
        (dir(0.2, 0.3, 1.0), 0.04, 5.0),
    ];
    let cull = planet_generators::water::LakeCull::new(Arc::new(Discs { discs, n: 256 }), Arc::new(TangentWarp));
    let mut rng = SplitMix64(41);
    let (mut worst, mut found) = (f64::NEG_INFINITY, 0);
    for _ in 0..600 {
        let c = if rng.next_f64() < 0.5 {
            dir(rng.next_f64() * 2.0 - 1.0, rng.next_f64() * 2.0 - 1.0, rng.next_f64() * 2.0 - 1.0)
        } else {
            // Near an edge or a corner of the cube, where the faces meet.
            around(
                dir(1.0, 1.0, if rng.next_f64() < 0.5 { 0.0 } else { 1.0 }),
                rng.next_f64() * std::f64::consts::TAU,
                0.3 * rng.next_f64(),
            )
        };
        let theta = libm::pow(10.0, -3.0 + 1.0 * rng.next_f64());
        let inner = theta * rng.next_f64();
        let c2 = around(c, rng.next_f64() * std::f64::consts::TAU, (theta - inner) * rng.next_f64());
        let (o, i) = (cull.highest_level(c, theta), cull.highest_level(c2, inner));
        found += usize::from(o.is_some());
        worst = worst.max(i.unwrap_or(f64::NEG_INFINITY) - o.unwrap_or(f64::NEG_INFINITY));
    }
    assert!(worst <= 0.0, "an inner cap's cut level exceeds its outer cap's by {worst}");
    assert!(found > 40, "the caps meet lakes: {found}");
}

/// A lake source that cannot be read.
struct Unreadable;

impl planet_generators::lake_water::LakeMaskSource for Unreadable {
    fn identity(&self) -> u64 {
        0
    }
    fn cells(&self) -> usize {
        256
    }
    fn lake_at(
        &self,
        _: planet_core::Face,
        _: i64,
        _: i64,
    ) -> Result<Option<planet_generators::lake_water::LakeCell>, planet_generators::global::ReadError> {
        Err(planet_generators::global::ReadError::Source("the mask tile cannot be read".into()))
    }
    fn highest_level_in(
        &self,
        _: planet_core::Face,
        _: i64,
        _: i64,
        _: i64,
        _: i64,
    ) -> Result<Option<f64>, planet_generators::global::ReadError> {
        Err(planet_generators::global::ReadError::Source("the mask tile cannot be read".into()))
    }
    fn highest_level(&self) -> Result<Option<f64>, planet_generators::global::ReadError> {
        Err(planet_generators::global::ReadError::Source("the basin tables cannot be read".into()))
    }
}

// spec: REND-071
#[test]
fn a_lake_source_that_cannot_be_read_keeps_water_up_to_the_fields_greatest_height_for_the_cut() {
    let base = Reference(7);
    let field = planet_generators::water::WaterBounded::borrowed(&base, 0.0)
        .with_lakes(planet_generators::water::LakeCull::new(Arc::new(Unreadable), Arc::new(TangentWarp)));
    let top = base.max_abs_height_m();
    assert!(top > 100.0);
    for r in [0.001, 0.01, 0.2] {
        assert_eq!(
            field.water_cull_level_at(dir(0.3, 0.8, 0.5), r),
            Some(top),
            "cap {r}: a cap that cannot be read keeps more, never less"
        );
    }
}

// spec: REND-071
#[test]
fn an_unreadable_lake_source_over_a_field_with_no_finite_greatest_height_still_keeps_the_water_the_lake_could_have() {
    struct Unbounded(Reference);
    impl HeightField for Unbounded {
        fn height(&self, d: Vec3) -> f64 {
            self.0.height(d)
        }
        fn seed(&self) -> u64 {
            1
        }
        fn implementation_id(&self) -> &'static str {
            "test-unbounded"
        }
        fn version(&self) -> u32 {
            1
        }
        fn max_abs_height_m(&self) -> f64 {
            f64::INFINITY
        }
    }
    let base = Unbounded(Reference(7));
    let field = planet_generators::water::WaterBounded::borrowed(&base, 0.0)
        .with_lakes(planet_generators::water::LakeCull::new(Arc::new(Unreadable), Arc::new(TangentWarp)));
    let level = field.water_cull_level_at(dir(0.3, 0.8, 0.5), 0.01).expect("a level");
    assert!(level.is_finite() && level >= 1.0e6, "a finite level above any lake's: {level}");
}
