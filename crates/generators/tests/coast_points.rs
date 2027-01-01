//! GEN-118, GEN-136: the sea floor from the coast points and the floor of enclosed ground.

use planet_core::Vec3;
use planet_generators::classes::{ClassSource, SeaFloor, SEA_FLOOR};
use planet_generators::coast_points::CoastPoints;
use planet_generators::shelf::{DryFloor, IslandShelf, ShelfProfile};

const R_KM: f64 = 6371.0;

fn fib(i: u32, n: u32) -> Vec3 {
    let (lon, z) = (f64::from(i) * 2.399_963, 1.0 - 2.0 * (f64::from(i) + 0.5) / f64::from(n));
    let r = (1.0 - z * z).sqrt();
    Vec3::new(r * libm::cos(lon), r * libm::sin(lon), z)
}

/// The field depth of the sea `km` from a coast, near the usual one of the continent field, so that the variation stays near 1.
fn depth(km: f64) -> f64 {
    0.0038 * libm::pow(km.abs(), 0.75) * km.signum()
}

fn off_node() -> Vec3 {
    // Between the nodes of the 20 km lattice.
    Vec3::new(1.0, 0.0107, 0.0138).normalized()
}

/// The field of one circular island of `radius_km`, and the direction `km` off its beach.
fn island(radius_km: f64) -> (impl Fn(Vec3) -> f64 + Sync, impl Fn(f64) -> Vec3) {
    let c = off_node();
    let east = Vec3::new(0.0, 0.0, 1.0).cross(c).normalized();
    let field = move |d: Vec3| -depth(libm::acos(d.dot(c).clamp(-1.0, 1.0)) * R_KM - radius_km);
    let off = move |km: f64| {
        let a = (radius_km + km) / R_KM;
        c * libm::cos(a) + east * libm::sin(a)
    };
    (field, off)
}

/// The width in km of the shelf of a round island of `radius_km`.
fn shelf_km(radius_km: f64) -> f64 {
    let (field, off) = island(radius_km);
    let points = CoastPoints::build(&field, &|_| 0.0, ShelfProfile::earth(), R_KM, 7, 2);
    assert!(!points.is_empty(), "the island of {radius_km} km is found");
    break_km(&points, &off, 1.0)
}

/// Earth's profile without the wandering and the rounding of the seams: the widths alone.
fn sharp() -> ShelfProfile {
    let islands = IslandShelf { wander_share: 0.0, seam_km: 0.0, ..IslandShelf::earth() };
    ShelfProfile { islands, ..ShelfProfile::earth() }
}

/// The distance in km from the beach at which the floor reaches the break depth, in a sea of `share` of the usual depth.
fn break_km(points: &CoastPoints, off: &dyn Fn(f64) -> Vec3, share: f64) -> f64 {
    (1..2000).map(|k| f64::from(k) * 0.1).find(|&km| points.floor_m(off(km), share * depth(km)) <= -130.0).expect("the shelf ends")
}

/// The same for a margin `activity` and a sea of `share` of the usual depth.
fn shelf_at(radius_km: f64, activity: f64, share: f64) -> f64 {
    let (field, off) = island(radius_km);
    let points = CoastPoints::build(&field, &|_| activity, sharp(), R_KM, 7, 2);
    assert!(!points.is_empty(), "the island of {radius_km} km is found");
    break_km(&points, &off, share)
}

// spec: GEN-118
#[test]
fn the_shelf_of_an_island_grows_with_the_island_up_to_the_continents_width() {
    let sizes = [4.0, 10.0, 30.0, 400.0];
    let widths = sizes.map(shelf_km);
    println!("SHELF by island radius {sizes:?} km: {widths:.1?} km");
    assert!(widths.windows(2).all(|w| w[1] > 1.5 * w[0]), "a larger island has a clearly wider shelf: {widths:?}");
    assert!(widths[0] < 10.0 && widths[1] < 25.0, "a small island has a small shelf, not 80 km: {widths:?}");
    assert!((60.0..110.0).contains(&widths[3]), "a coast of continental size keeps about the passive width: {widths:?}");
}

// spec: GEN-118
#[test]
fn an_active_margin_narrows_the_shelf_a_shoal_widens_it_and_deep_ground_narrows_it() {
    let usual = shelf_at(60.0, 0.0, 1.0);
    let (active, shoal, deep) = (shelf_at(60.0, 1.0, 1.0), shelf_at(60.0, 0.0, 0.6), shelf_at(60.0, 0.0, 1.8));
    println!("SHELF of 60 km radius: usual {usual:.1}, active {active:.1}, shoal {shoal:.1}, deep {deep:.1} km");
    assert!((active / usual - 30.0 / 80.0).abs() < 0.02, "the margin type keeps its ratio of widths: {active} to {usual} km");
    assert!(shoal > 1.2 * usual && deep < 0.8 * usual, "the field's depth varies the width: {shoal}, {usual}, {deep} km");
}

// spec: GEN-118
#[test]
fn the_parameters_of_the_island_shelf_are_validated() {
    let earth = IslandShelf::earth();
    for bad in [
        IslandShelf { land_reach_km: 0.0, ..earth },
        IslandShelf { min_shelf_km: f64::NAN, ..earth },
        IslandShelf { min_slope_share: 1.5, ..earth },
        IslandShelf { bay_widening: -0.1, ..earth },
        IslandShelf { typical_depth: 0.0, ..earth },
        IslandShelf { variation: (1.2, 1.6), ..earth },
        IslandShelf { variation: (0.5, f64::INFINITY), ..earth },
        IslandShelf { cone_depth: -0.04, ..earth },
        IslandShelf { basin_depth_m: 100.0, ..earth },
        IslandShelf { basin_depth_m: 5000.0, ..earth },
        IslandShelf { basin_range: (0.2, 0.2), ..earth },
        IslandShelf { wander_share: 0.5, ..earth },
        IslandShelf { wander_km: 0.0, ..earth },
        IslandShelf { wander_share: -0.1, ..earth },
        IslandShelf { offshore_depth: 0.0, ..earth },
        IslandShelf { seam_km: -1.0, ..earth },
    ] {
        let profile = ShelfProfile { islands: bad, ..ShelfProfile::earth() };
        assert!(std::panic::catch_unwind(|| ShelfProfile::new(profile)).is_err(), "{bad:?} is refused");
    }
}

// spec: GEN-136
#[test]
fn an_island_between_the_nodes_of_the_lattice_has_no_wall_at_its_beach() {
    let (field, off) = island(4.0);
    let points = CoastPoints::build(&field, &|_| 0.0, ShelfProfile::earth(), R_KM, 7, 2);
    let lattice = planet_generators::coast::CoastLattice::build(&field, &|_| 0.0, 512, 170.0, R_KM, 2);
    assert_eq!(lattice.read(off(2.0)).0, 170.0, "the 20 km lattice does not see this island: the case the points are for");
    let mut last = 0.0;
    for k in 0..=200 {
        let km = f64::from(k) * 0.1;
        let floor = points.floor_m(off(km), depth(km));
        assert!((floor - last).abs() < 60.0, "a step of {} m within 100 m at {km} km from the beach", floor - last);
        last = floor;
    }
    assert!(points.floor_m(off(2.0), depth(2.0)) > -130.0, "2 km off the beach is shelf");
}

// spec: GEN-136
#[test]
fn an_island_that_no_sample_hits_still_stands_on_a_slope() {
    // No point at all: the field nearly surfaces, or its island is smaller than the samples.
    let points = CoastPoints::build(&|_| -1.0, &|_| 0.0, ShelfProfile { coast_lattice_cells: 16, ..ShelfProfile::earth() }, R_KM, 7, 2);
    assert!(points.is_empty());
    let d = off_node();
    assert_eq!(points.floor_m(d, 0.0), 0.0, "the floor meets the land at sea level");
    assert!(points.floor_m(d, 0.002) > -100.0, "and leaves it gently: {}", points.floor_m(d, 0.002));
    assert_eq!(points.floor_m(d, 0.2), -4500.0, "the open sea is the abyss");
}

fn source(threads: usize) -> ClassSource {
    // A quarter of the production cells keeps the test in its tier; samples of about 10 km.
    let shelf = ShelfProfile { coast_lattice_cells: 128, ..ShelfProfile::earth() };
    ClassSource::new(7).with_shelf(shelf).with_coast_threads(threads).with_sea_floor(SeaFloor::Points)
}

// spec: GEN-118
#[test]
fn the_points_are_the_default_and_change_the_sea_only() {
    assert_eq!(SEA_FLOOR, SeaFloor::Points, "a change of the default raises CLASS_SOURCE_VERSION and GLOBAL_VERSION");
    let (old, new) = (ClassSource::new(7).with_sea_floor(SeaFloor::Lattice), source(2));
    let (mut sea, mut shelf, mut changed, mut deepest) = (0usize, 0usize, 0usize, 0.0f64);
    for i in 0..8000 {
        let d = fib(i, 8000);
        let (a, b) = (old.eval(d), new.eval(d));
        assert_eq!(a.land_depth.to_bits(), b.land_depth.to_bits());
        if a.land_depth >= 0.0 {
            assert_eq!(a.e0.to_bits(), b.e0.to_bits(), "land point {i} is the same");
            continue;
        }
        assert!((-4500.0..=0.0).contains(&b.e0), "the floor lies between the abyss and the sea level: {}", b.e0);
        sea += 1;
        shelf += usize::from(b.e0 > -200.0);
        changed += usize::from(a.e0.to_bits() != b.e0.to_bits());
        deepest = deepest.min(b.e0);
    }
    let share = shelf as f64 / sea as f64;
    println!("SHELF share of the ocean from the points: {share:.3}");
    assert!(share > 0.03 && share < 0.25, "a shelf share of Earth's order: {share}");
    assert!(
        changed > sea / 20 && deepest < -4000.0,
        "the switch changes the floor ({changed} of {sea}) and the abyss is reached ({deepest})"
    );
}

// spec: GEN-118, GEN-136
#[test]
fn the_floor_of_the_field_is_continuous_and_meets_the_land() {
    let s = source(2);
    let n = 40_000;
    let worst = |offset: f64| {
        let (mut sea, mut coast) = (0.0f64, 0.0f64);
        for i in 0..n {
            let a = fib(i, n);
            let b = Vec3::new(a.x + offset, a.y, a.z).normalized();
            let (pa, pb) = (s.eval(a), s.eval(b));
            let step = (pa.e0 - pb.e0).abs();
            match (pa.land_depth < 0.0, pb.land_depth < 0.0) {
                (true, true) => sea = sea.max(step),
                (true, false) | (false, true) => coast = coast.max(step),
                _ => {}
            }
        }
        (sea, coast)
    };
    let ((far, _), (near, coast)) = (worst(1e-4), worst(1e-5));
    println!("SHELF worst step {far:.1} m over 0.6 km, {near:.1} m over 64 m, {coast:.1} m across a coast");
    assert!(far < 250.0, "the sea floor steps by {far} m over 0.6 km");
    assert!(near < 0.3 * far, "the sea floor is continuous: {far} m over 0.6 km is {near} m over 64 m");
    assert!(coast < 5.0, "the floor steps by {coast} m across a coast");
}

// spec: GEN-136
#[test]
fn the_floor_is_the_same_bits_on_any_thread_count() {
    let (field, _) = island(40.0);
    let shelf = ShelfProfile { coast_lattice_cells: 64, ..ShelfProfile::earth() };
    let build = |threads| CoastPoints::build(&field, &|d: Vec3| d.y.clamp(0.0, 1.0), shelf, R_KM, 7, threads);
    let (one, five) = (build(1), build(5));
    assert_eq!((one.len(), one.bytes()), (five.len(), five.bytes()));
    let c = off_node();
    for i in 0..4000 {
        let d = (c + fib(i, 4000) * 0.03).normalized();
        let sea = -field(d);
        assert_eq!(one.floor_m(d, sea).to_bits(), five.floor_m(d, sea).to_bits(), "point {i}");
    }
}

// spec: GEN-118
#[test]
fn a_bay_widens_its_shelf() {
    // A round sea of 120 km radius in land all around: its coast sees more land than a straight one.
    let c = off_node();
    let east = Vec3::new(0.0, 0.0, 1.0).cross(c).normalized();
    let field = |d: Vec3| -depth(120.0 - libm::acos(d.dot(c).clamp(-1.0, 1.0)) * R_KM);
    let off = |km: f64| c * libm::cos((120.0 - km) / R_KM) + east * libm::sin((120.0 - km) / R_KM);
    let width = |bay_widening: f64| {
        let islands = IslandShelf { bay_widening, ..sharp().islands };
        break_km(&CoastPoints::build(&field, &|_| 0.0, ShelfProfile { islands, ..sharp() }, R_KM, 7, 2), &off, 1.0)
    };
    let (plain, widened) = (width(0.0), width(0.4));
    println!("SHELF of a round bay: {plain:.1} km without the widening, {widened:.1} km with it");
    assert!(widened > 1.04 * plain && widened < 1.4 * plain, "a bay's shelf is wider: {plain} to {widened} km");
}

// spec: GEN-118
#[test]
fn a_smaller_planet_keeps_the_widths_in_km() {
    let small = 3000.0;
    let c = off_node();
    let east = Vec3::new(0.0, 0.0, 1.0).cross(c).normalized();
    // The continent value follows the angle: the same distance in km is a deeper sea.
    let at = |km: f64| depth(km * R_KM / small);
    let field = |d: Vec3| -at(libm::acos(d.dot(c).clamp(-1.0, 1.0)) * small - 30.0);
    let points = CoastPoints::build(&field, &|_| 0.0, sharp(), small, 7, 2);
    let off = |km: f64| c * libm::cos((30.0 + km) / small) + east * libm::sin((30.0 + km) / small);
    let km = (1..2000).map(|k| f64::from(k) * 0.1).find(|&km| points.floor_m(off(km), at(km)) <= -130.0).expect("the shelf ends");
    let earth = shelf_at(30.0, 0.0, 1.0);
    println!("SHELF of an island of 30 km radius: {earth:.1} km on Earth's radius, {km:.1} km on a radius of {small} km");
    assert!((km / earth - 1.0).abs() < 0.08, "the width is a length, not an angle: {earth} and {km} km");
}

// spec: GEN-118
#[test]
fn the_floor_beyond_the_slopes_follows_the_continent_value() {
    let points = CoastPoints::build(&|_| -1.0, &|_| 0.0, ShelfProfile { coast_lattice_cells: 16, ..ShelfProfile::earth() }, R_KM, 7, 2);
    let at = |sea: f64| points.floor_m(off_node(), sea);
    assert!((at(0.045) + 1500.0).abs() < 200.0, "a shallow field is a basin of 1,500 m: {}", at(0.045));
    assert_eq!(at(0.25), -4500.0, "a deep one is the abyss");
    assert!((5..25).all(|k| at(f64::from(k + 1) * 0.01) <= at(f64::from(k) * 0.01)), "deeper in the field is no shallower ground");
}

// spec: GEN-118
#[test]
fn the_line_where_two_shelves_meet_is_rounded_and_wanders() {
    // Two islands 90 km apart: their slopes meet between them. The sea's depth is one value, so that the points alone shape the ground.
    let c = off_node();
    let east = Vec3::new(0.0, 0.0, 1.0).cross(c).normalized();
    let north = c.cross(east);
    let place = |x: f64, y: f64| (c + east * (x / R_KM) + north * (y / R_KM)).normalized();
    let (a, b) = (place(-45.0, 0.0), place(45.0, 0.0));
    let near = |d: Vec3, p: Vec3| libm::acos(d.dot(p).clamp(-1.0, 1.0)) * R_KM - 12.0;
    let field = |d: Vec3| -depth(near(d, a).min(near(d, b)));
    let build = |islands: IslandShelf, seed: u64| {
        CoastPoints::build(&field, &|_| 0.0, ShelfProfile { islands, ..ShelfProfile::earth() }, R_KM, seed, 2)
    };
    let sea = 0.06;
    // The strongest change of slope over 1 km across the line, and where the line lies, at a distance `y` along it.
    let bend = |p: &CoastPoints, y: f64| {
        let h = |x: f64| p.floor_m(place(x, y), sea) / 1000.0;
        (-150..=150)
            .map(|k| f64::from(k) * 0.1)
            .map(|x| (h(x + 1.0) + h(x - 1.0) - 2.0 * h(x), x))
            .max_by(|p, q| p.0.total_cmp(&q.0))
            .expect("a line")
    };
    let earth = IslandShelf::earth();
    let ruled = build(IslandShelf { wander_share: 0.0, seam_km: 0.0, ..earth }, 7);
    let made = build(earth, 7);
    let along: Vec<f64> = (-8..=8).map(|k| f64::from(k) * 2.5).collect();
    let worst = |p: &CoastPoints| along.iter().map(|&y| bend(p, y).0).fold(0.0, f64::max);
    let spread = |p: &CoastPoints| {
        let x: Vec<f64> = along.iter().map(|&y| bend(p, y).1).collect();
        x.iter().copied().fold(f64::NEG_INFINITY, f64::max) - x.iter().copied().fold(f64::INFINITY, f64::min)
    };
    let (sharp, soft) = (worst(&ruled), worst(&made));
    println!(
        "SEAM change of slope over 1 km: {sharp:.4} sharp, {soft:.4} rounded; the line's spread {:.1} and {:.1} km",
        spread(&ruled),
        spread(&made)
    );
    assert!(soft < 0.4 * sharp, "the seam is rounded: {sharp} to {soft}");
    assert!(
        spread(&ruled) < 1.0 && spread(&made) > 1.5,
        "a ruled line becomes a wandering one: {} and {} km",
        spread(&ruled),
        spread(&made)
    );
    let other = build(earth, 8);
    let apart = along.iter().map(|&y| (bend(&made, y).1 - bend(&other, y).1).abs()).fold(0.0, f64::max);
    assert!(apart > 0.5, "another seed gives another line: {apart} km apart at most");
}

// spec: GEN-118
#[test]
fn the_parameters_of_the_dry_basins_are_validated() {
    let deep = ShelfProfile { min_sea_m: 431.0, ..ShelfProfile::earth() };
    assert!(std::panic::catch_unwind(|| ShelfProfile::new(deep)).is_err(), "a least water under the deepest dry ground is refused");
    let earth = DryFloor::earth();
    for bad in [
        DryFloor { depth_m: 0.0, ..earth },
        DryFloor { least_depth_m: 500.0, ..earth },
        DryFloor { depth_per_km: f64::NAN, ..earth },
        DryFloor { shift_share: -0.1, ..earth },
        DryFloor { shift_km: 0.0, ..earth },
        DryFloor { pan_share: 0.0, ..earth },
        DryFloor { scarp_depth: -1.0, ..earth },
        DryFloor { benches: 0.0, ..earth },
        DryFloor { bench_weight: 1.5, ..earth },
        DryFloor { bench_basin_km: (160.0, 60.0), ..earth },
        DryFloor { hills: 2.0, ..earth },
        DryFloor { rolling: 3.0, ..earth },
        DryFloor { rolling_km: [70.0, 30.0, 0.0, 6.0], ..earth },
        DryFloor { hills_km: [90.0, f64::INFINITY, 8.0], ..earth },
        DryFloor { hard_km: -110.0, ..earth },
        DryFloor { puddle_m: 431.0, ..earth },
        DryFloor { puddle_depth: 0.0, ..earth },
        DryFloor { ocean_min_area_fraction: 1.5, ..earth },
    ] {
        let profile = ShelfProfile { dry: bad, ..ShelfProfile::earth() };
        assert!(std::panic::catch_unwind(|| ShelfProfile::new(profile)).is_err(), "{bad:?} is refused");
    }
}

// spec: GEN-118
#[test]
fn enclosed_ground_below_sea_level_gets_no_ocean_floor() {
    // A sea of 500 km radius in a planet of land: an ocean for a small least area, a dry basin for Earth's.
    let c = Vec3::new(1.0, 0.985, 1.012).normalized();
    let field = |d: Vec3| (libm::acos(d.dot(c).clamp(-1.0, 1.0)) * R_KM - 500.0) / 1000.0;
    let build = |ocean_min_area_fraction: f64| {
        let dry = DryFloor { ocean_min_area_fraction, ..DryFloor::earth() };
        CoastPoints::build(&field, &|_| 0.0, ShelfProfile { dry, coast_lattice_cells: 128, ..ShelfProfile::earth() }, R_KM, 7, 2)
    };
    let (dry, ocean) = (build(DryFloor::earth().ocean_min_area_fraction), build(1e-4));
    let east = Vec3::new(-c.y, c.x, 0.0).normalized();
    let basin = dry.basin(c).expect("the sea is a dry basin");
    let share = 0.5 * (1.0 - libm::cos(500.0 / R_KM));
    assert!((basin.size / share - 1.0).abs() < 0.02 && basin.field_depth > 0.44, "{basin:?}, the cap is {share} of the sphere");
    let (mut last, mut deepest) = (0.0f64, 0.0f64);
    for k in -999..=999 {
        // From shore to shore.
        let a = f64::from(k) * 0.5 / R_KM;
        let d = c * libm::cos(a) + east * libm::sin(a);
        let sea = (-field(d)).max(0.0);
        assert!(dry.basin(d) == Some(basin) && ocean.basin(d).is_none(), "one basin, or an ocean");
        let h = dry.dry_floor_m(&basin, d, sea, &|d| -field(d));
        assert!((-430.0..=0.0).contains(&h), "{h} m");
        (last, deepest) = (ocean.floor_m(d, sea).min(last), deepest.min(h));
    }
    // Ground no sample finds, on land for the samples, is a puddle.
    let far = Vec3::new(-1.0, 0.2, 0.1).normalized();
    let puddle = dry.basin(far).expect("no ocean on land");
    let h = dry.dry_floor_m(&puddle, far, 0.5, &|_| 0.5);
    assert!(puddle.size == 0.0 && (-20.0..0.0).contains(&h), "{puddle:?}: {h} m");
    assert!(last < -4000.0 && deepest < -70.0, "the ocean's floor {last} m, the dry floor {deepest} m");
}

// spec: GEN-118
#[test]
fn dry_ground_of_the_default_source_stays_below_sea_level_and_has_no_step() {
    let s = source(2);
    let (mut dry, mut worst) = (0usize, 0.0f64);
    for i in 0..60_000 {
        let d = fib(i, 60_000);
        let a = s.eval(d);
        if a.land_depth >= 0.0 || s.coast_points().basin(d).is_none() {
            continue;
        }
        dry += 1;
        assert!((-430.0..=0.0).contains(&a.e0), "{} m at {d:?}", a.e0);
        let b = s.eval((d + Vec3::new(1e-6, -1e-6, 0.0)).normalized());
        if b.land_depth < 0.0 {
            worst = worst.max((a.e0 - b.e0).abs());
        }
    }
    assert!(dry > 100, "dry ground among the reads: {dry}");
    assert!(worst < 5.0, "a step of {worst} m over 9 m");
}

// spec: GEN-118
#[test]
fn the_dry_ground_shows_no_line_of_the_lattice_its_basins_are_found_on() {
    use planet_core::cube::{direction_to_face, face_to_direction, TangentWarp};
    let s = source(2);
    let fine = 128.0 * 8.0;
    let depth = |d: Vec3| -planet_generators::global::continent_land_depth(7, d);
    let floor = |d: Vec3| {
        let sea = depth(d);
        let basin = if sea > 0.0 { s.coast_points().basin(d)? } else { return None };
        Some(s.coast_points().dry_floor_m(&basin, d, sea, &depth))
    };
    // The bend of the ground over 120 m across a line of the samples, and across a line half a cell beside it.
    let (mut on, mut beside, mut places) = (0.0, 0.0, 0usize);
    for d in (0..400_000).map(|i| fib(i, 400_000)).filter(|d| floor(*d).is_some()) {
        let (face, u, v) = direction_to_face(&TangentWarp, d);
        for axis in 0..2 {
            let bend = |phase: f64| {
                let line = |x: f64| (((x + 1.0) * 0.5 * fine).floor() + phase) * 2.0 / fine - 1.0;
                let at = |m: f64| {
                    let o = m / (R_KM * 1000.0 * core::f64::consts::FRAC_PI_4);
                    let (u, v) = if axis == 0 { (line(u) + o, v) } else { (u, line(v) + o) };
                    floor(face_to_direction(&TangentWarp, face, u, v))
                };
                Some((at(60.0)? - 2.0 * at(0.0)? + at(-60.0)?).abs().min(0.2))
            };
            if let (Some(a), Some(b)) = (bend(0.0), bend(0.5)) {
                (on, beside, places) = (on + a, beside + b, places + 1);
            }
        }
    }
    assert!(places > 2000, "places read: {places}");
    let ratio = on / beside;
    assert!((0.8..1.25).contains(&ratio), "the ground bends {ratio} times as much on the lines as beside them ({places} places)");
}

/// The FNV-1a hash of the dry ground read below.
const DRY_FINGERPRINT: u64 = 13239406416863113594;

// spec: GEN-118
#[test]
fn the_dry_ground_goes_with_the_class_source_version() {
    // A basin of seed 1 at 34 S, 87 W, every degree.
    let s = ClassSource::new(1);
    let (mut hash, mut heights) = (0xcbf2_9ce4_8422_2325u64, Vec::new());
    for lat in -38..=-30 {
        for lon in -92..=-82 {
            let (a, b) = (f64::from(lat).to_radians(), f64::from(lon).to_radians());
            let d = Vec3::new(libm::cos(a) * libm::cos(b), libm::cos(a) * libm::sin(b), libm::sin(a));
            let p = s.eval(d);
            if p.land_depth < 0.0 && s.coast_points().basin(d).is_some() {
                heights.push(p.e0);
                hash = p.e0.to_bits().to_le_bytes().iter().fold(hash, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x0000_0100_0000_01b3));
            }
        }
    }
    let (ramp, pan) = (heights.iter().filter(|h| **h > -120.0).count(), heights.iter().filter(|h| **h < -190.0).count());
    assert!(ramp > 5 && pan > 5, "the reads cover the ramp and the pan: {heights:?}");
    assert_eq!(
        (planet_generators::classes::CLASS_SOURCE_VERSION, hash),
        (12, DRY_FINGERPRINT),
        "the dry ground changed: bump CLASS_SOURCE_VERSION and record the new fingerprint"
    );
}

// spec: GEN-095
#[test]
fn the_weights_alone_are_the_bits_of_the_whole_read() {
    let s = source(2);
    let (mut sea, mut high) = (0usize, 0usize);
    for i in 0..20_000 {
        let d = fib(i, 20_000);
        let a = s.eval(d);
        assert_eq!(a.weights.map(f64::to_bits), s.weights(d).map(f64::to_bits), "at {d:?}");
        sea += usize::from(a.land_depth < 0.0);
        high += usize::from(a.weights[planet_generators::classes::HIGH_MOUNTAINS] > 0.0);
    }
    assert!(sea > 5000 && high > 20, "the reads cover the sea and high mountains: {sea}, {high}");
}
