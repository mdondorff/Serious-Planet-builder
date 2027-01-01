//! Tier A, GEN-177 and TEST-125: the region bake. A region of a small fixture face (analytic base: a ridge that falls to the sea, constant runoff) is baked to a commit with a channel graph; the commit names the graph,
//! the reader gives channels whose points lie on the regional cells' local centres inside the region's window, every tile the region meets is in the commit, two bakes and one and eight threads give the same bytes,
//! and a region near a face edge is refused.

use std::path::Path;
use std::sync::Arc;

use crate::l_writer::{world, Dir};
use planet_cache::pack::TileStore;
use planet_cache::region_bake::{bake_region, bake_region_with, K5Rock, RegionSpec, LOCAL_PER_REGIONAL};
use planet_cache::river_read::RiverReader;
use planet_core::{Face, Vec3};

const R: f64 = 6_371_000.0;

fn spec(threads: usize) -> RegionSpec {
    RegionSpec {
        seed: 3,
        face: Face(2),
        radius_m: R,
        regional: 64,
        region: (16, 39, 16, 39),
        margin: 6,
        tile: 64,
        halo: 24,
        rounds: 2,
        threads,
        res: 64,
        base_id: 7,
        inputs_id: 11,
        height_bounds: (-11_000.0, 9_000.0),
        keep_channels: true,
        rivers: true,
        body: planet_cache::region_bake::BODY_PLANET,
        sea_level_m: planet_cache::region_bake::DEFAULT_SEA_LEVEL_M,
        k5_drivers: false,
        holes: false,
    }
}

/// A ridge on the face's upper side that falls to the sea on the other, with a little relief across it.
fn base(d: Vec3) -> f64 {
    500.0 - 2400.0 * (d.x - 0.1) + 120.0 * libm::sin(40.0 * d.z)
}

fn climate(_: Vec3) -> (f64, f64, f64) {
    (1.0e-8, 0.0, 1.0)
}

/// Every file under `dir` with its bytes, by relative path.
fn snapshot(dir: &Path) -> Vec<(String, Vec<u8>)> {
    fn walk(root: &Path, at: &Path, out: &mut Vec<(String, Vec<u8>)>) {
        let mut entries: Vec<_> = std::fs::read_dir(at).unwrap().map(|e| e.unwrap().path()).collect();
        entries.sort();
        for p in entries {
            if p.is_dir() {
                walk(root, &p, out);
            } else {
                out.push((p.strip_prefix(root).unwrap().to_string_lossy().into_owned(), std::fs::read(&p).unwrap()));
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out
}

// spec: GEN-177, TEST-125
#[test]
fn a_fixture_region_bakes_to_a_commit_with_a_graph_whose_channels_lie_on_the_regional_cells() {
    let w = world();
    let d = Dir::new("region-a");
    let s = spec(2);
    let (commit, report) = bake_region(&w, &s, &base, &climate, d.path()).expect("the bake");
    println!(
        "region bake: window {:?}, {} channel cells in {} segments, {} lakes, {} tiles",
        report.window, report.channel_cells, report.segments, report.lakes, report.tiles
    );
    assert!(report.segments > 0 && report.channel_cells > 0, "the fixture has rivers");
    assert!(!commit.graph.is_empty() && commit.graph_h1_cells == 64, "the commit names the graph");
    assert!(
        !commit.tiles.is_empty() && commit.tiles.len() == report.tiles && report.tiles <= s.tiles().len(),
        "every land tile the region meets is in the commit"
    );
    let store = Arc::new(TileStore::open(d.path(), w.params()).unwrap());
    let reader = RiverReader::new(store, commit.clone(), 64 << 20).expect("a reader of the commit");
    let (ri0, rj0, ri1, rj1) = (s.region.0 - s.margin, s.region.2 - s.margin, s.region.1 + s.margin, s.region.3 + s.margin);
    let l = LOCAL_PER_REGIONAL as f64;
    let (mut points, mut channels) = (0usize, 0usize);
    let tiles_per_edge = s.tiles_per_edge();
    // Every step of a channel the reader gives is a step of a channel that was burnt: a one-cell error in the graph's cell mapping or in the burn's would break the steps.
    let key = |a: (f64, f64), b: (f64, f64)| [a.0.to_bits(), a.1.to_bits(), b.0.to_bits(), b.1.to_bits()];
    let steps: std::collections::HashSet<[u64; 4]> =
        report.channels.iter().flat_map(|c| c.points.windows(2).map(|w| key(w[0], w[1]))).collect();
    assert!(!steps.is_empty());
    for tj in 0..tiles_per_edge {
        for ti in 0..tiles_per_edge {
            for c in reader.tile_channels(Face(2), ti, tj).expect("a tile's channels").iter() {
                channels += 1;
                for w in c.points.windows(2) {
                    assert!(steps.contains(&key(w[0], w[1])), "the step {:?} -> {:?} is not a step of a burnt channel", w[0], w[1]);
                }
                for &(x, y) in &c.points {
                    let (cx, cy) = ((x - (l - 1.0) / 2.0) / l, (y - (l - 1.0) / 2.0) / l);
                    points += 1;
                    assert!(
                        (cx - libm::round(cx)).abs() < 1e-9 && (cy - libm::round(cy)).abs() < 1e-9,
                        "a point at ({x}, {y}) is not a regional cell's local centre"
                    );
                    let (cx, cy) = (libm::round(cx) as usize, libm::round(cy) as usize);
                    assert!((ri0..=ri1).contains(&cx) && (rj0..=rj1).contains(&cy), "the cell ({cx}, {cy}) is outside the region's window");
                }
            }
        }
    }
    assert!(channels > 0 && points > 0, "the reader gives channels");
    println!("region bake: the reader gives {channels} channel pieces with {points} points over {} tiles", report.tiles);
}

// spec: GEN-177, TEST-125
#[test]
fn two_bakes_and_one_and_eight_threads_give_the_same_bytes() {
    let w = world();
    let (a, b, c) = (Dir::new("region-t1"), Dir::new("region-t1b"), Dir::new("region-t8"));
    bake_region(&w, &spec(1), &base, &climate, a.path()).unwrap();
    bake_region(&w, &spec(1), &base, &climate, b.path()).unwrap();
    bake_region(&w, &spec(8), &base, &climate, c.path()).unwrap();
    let (sa, sb, sc) = (snapshot(a.path()), snapshot(b.path()), snapshot(c.path()));
    assert!(!sa.is_empty());
    assert_eq!(sa, sb, "a second bake of the same region gives the same bytes");
    assert_eq!(sa, sc, "eight threads give the bytes of one");
}

// spec: GEN-177, TEST-125
#[test]
fn the_keys_name_the_region_and_its_margin() {
    let w = world();
    let (a, b) = (Dir::new("region-m6"), Dir::new("region-m7"));
    let (ca, _) = bake_region(&w, &spec(2), &base, &climate, a.path()).unwrap();
    let (cb, _) = bake_region(&w, &RegionSpec { margin: 7, ..spec(2) }, &base, &climate, b.path()).unwrap();
    assert_ne!(ca.id, cb.id, "two margins are two bakes");
    assert!(ca.tiles.iter().any(|(t, k)| cb.tiles.get(t).is_some_and(|o| o != k)), "some tile has another key");
}

// spec: GEN-177, TEST-125
#[test]
fn a_region_that_the_writer_or_the_reader_cannot_file_or_whose_tiles_leave_the_window_is_refused() {
    let w = world();
    let d = Dir::new("region-edge");
    let refuse = |s: RegionSpec, what: &str| {
        let e = bake_region(&w, &s, &base, &climate, d.path()).expect_err("refused");
        assert!(e.contains(what), "{e}");
    };
    refuse(RegionSpec { region: (2, 20, 16, 39), margin: 1, ..spec(1) }, "face edge");
    // 512 local cells in tiles of 128 are 4 a face edge, but 96 regional cells with tiles of 128 are 6: not a power of two.
    refuse(RegionSpec { regional: 96, region: (24, 59, 24, 59), margin: 8, tile: 128, ..spec(1) }, "power of two");
    refuse(RegionSpec { tile: 0, ..spec(1) }, "power of two");
    // A region that is not tile-aligned with a margin too small for the first tile's halo.
    refuse(RegionSpec { region: (17, 38, 17, 38), margin: 3, ..spec(1) }, "outside the solved window");
    assert!(planet_cache::l_writer::Commit::read(d.path()).unwrap().is_none(), "no commit after a refusal");
}

// spec: GEN-177, TEST-125
#[test]
fn the_production_constants_of_the_example_pass_the_checks_and_tiles_of_1024_do_not() {
    // The E1 region (R1h window) of face 1 as the example's defaults: 98,304 local cells in 128 tiles of 768 (graph blocks of 96 H1 cells).
    let prod = RegionSpec {
        seed: 14,
        face: Face(1),
        radius_m: R,
        regional: 12_288,
        region: (2014 * 4, 2168 * 4 + 3, 190 * 4, 344 * 4 + 3),
        margin: 200,
        tile: 768,
        halo: 64,
        rounds: 4,
        threads: 4,
        res: 16_384,
        base_id: 1,
        inputs_id: 2,
        height_bounds: (-11_000.0, 9_000.0),
        keep_channels: false,
        rivers: true,
        body: planet_cache::region_bake::BODY_PLANET,
        sea_level_m: planet_cache::region_bake::DEFAULT_SEA_LEVEL_M,
        k5_drivers: false,
        holes: true,
    };
    prod.check().expect("the example's defaults are a bakeable spec");
    assert_eq!(prod.tiles_per_edge(), 128);
    let e = RegionSpec { tile: 1024, ..prod }.check().expect_err("96 tiles a face edge cannot be filed");
    assert!(e.contains("power of two"), "{e}");
}

/// The fixture's base stretched to a 60 km span: a ridge of about 45 km over a deep sea.
fn tall_base(d: Vec3) -> f64 {
    30.0 * base(d)
}

// spec: GEN-177, GEN-175
#[test]
fn a_sixty_kilometre_region_takes_its_epsilon_from_the_world_and_passes_the_narrowing_guard_and_earth_keeps_the_profile() {
    use planet_cache::region_bake::solve_region;
    // Earth's span: the profile's epsilon and f32 rounds, as the literal 1e-3 was.
    let earth = spec(1).precision();
    assert!(!earth.f64_rounds && earth.epsilon_w == planet_generators::bake::carve::CarveParams::default().epsilon, "{earth:?}");
    // A world of 60 km: the epsilon exceeds the profile's (the f32 spacing at 60 km is 3.9 mm).
    let tall = RegionSpec { height_bounds: (-20_000.0, 60_000.0), ..spec(1) };
    let p = tall.precision();
    assert!(!p.f64_rounds && p.epsilon_w > planet_generators::bake::carve::CarveParams::default().epsilon, "{p:?}");
    // The regional solve of the 40 km ridge runs: the rounds' narrowing guard (an epsilon over the f32 spacing at the summit) holds under the world's epsilon, where the literal 1e-3 would have refused it.
    let solved = solve_region(&tall, &tall_base).expect("the 60 km region solves");
    let top = solved.zs.iter().fold(0.0f64, |m, h| m.max(h.abs()));
    assert!(top > 16_384.0 && top <= tall.height_bounds.1, "the surface reaches the tall heights: {top} m");
    // A world whose bounds do not hold the surface is refused with the cell named, before any commit.
    let small = RegionSpec { height_bounds: (-100.0, 100.0), ..spec(1) };
    let e = solve_region(&small, &base).expect_err("a surface above the bounds is refused");
    assert!(e.contains("outside the world's height bounds") && e.contains("GEN-175"), "{e}");
    // The commit of a world with another epsilon is refused up front, naming the question.
    let d = Dir::new("region-tall");
    let w = world();
    let e = bake_region(&w, &tall, &tall_base, &climate, d.path()).expect_err("not committable yet");
    // The message names R and both epsilons (the world's 3.9 mm and K7's 1 mm) and the question.
    assert!(
        e.contains("R = 60000 m") && e.contains("0.0039") && e.contains("K7 epsilon 0.001 m") && e.contains("records no flood epsilon"),
        "{e}"
    );
    assert!(planet_cache::l_writer::Commit::read(d.path()).unwrap().is_none());
}

// spec: GEN-177, GEN-175
#[test]
fn a_world_of_huge_bounds_runs_f64_rounds_and_commits_at_the_profile_epsilon_and_a_round_that_overshoots_is_an_error() {
    // R of 150 km: the f32 epsilon exceeds the named maximum, so the rounds run in f64 at the profile's epsilon: the commit spec describes it.
    let huge = RegionSpec { height_bounds: (-150_000.0, 150_000.0), ..spec(1) };
    let p = huge.precision();
    assert!(p.f64_rounds && p.epsilon_w == planet_generators::bake::carve::CarveParams::default().epsilon, "{p:?}");
    let (a, b) = (Dir::new("region-f64-a"), Dir::new("region-f64-b"));
    let w = world();
    let (ca, ra) = bake_region(&w, &huge, &base, &climate, a.path()).expect("an f64 world commits");
    assert!(ra.precision_mark.contains("rounds=f64"), "{}", ra.precision_mark);
    let (cb, _) = bake_region(&w, &RegionSpec { threads: 8, ..huge }, &base, &climate, b.path()).unwrap();
    assert_eq!(ca.id, cb.id, "the same bytes at one and eight threads");
    assert_ne!(ca.id, bake_region(&w, &spec(1), &base, &climate, Dir::new("region-f64-c").path()).unwrap().0.id, "the bounds are keyed");
    // Bounds that do not hold the base: refused at once, naming the stage (certain: the fixture base reaches about 1 km, above R = 300 m). A round that lifts a surface past bounds that held the base is returned the same way (the rounds' narrowing
    // assert is caught): which bounds that takes depends on the carve, so this test asserts only the certain case.
    let tight = RegionSpec { height_bounds: (-300.0, 300.0), ..spec(1) };
    let e = solve_region_for_test(&tight).expect_err("a base above the bounds is refused");
    assert!(e.contains("the base of the region") && e.contains("height bounds"), "{e}");
}

fn solve_region_for_test(s: &RegionSpec) -> Result<(), String> {
    planet_cache::region_bake::solve_region(s, &base).map(|_| ())
}

// spec: BUILD-052
#[test]
fn the_same_layout_twice_differs_in_no_cell() {
    let s = RegionSpec { margin: 12, ..spec(2) };
    let d = planet_cache::region_bake::layout_difference(&s, &base, &climate, (s.tile, s.halo)).unwrap();
    assert!(d.rows.iter().all(|r| r.differ == 0 && r.max == 0.0), "{:#?}", d.rows);
    assert!(d.rows[0].cells > 0, "no common cells: {:#?}", d.rows);
}

// spec: BUILD-052
#[test]
fn the_bands_and_the_line_split_partition_the_common_cells() {
    let s = RegionSpec { margin: 12, ..spec(2) };
    let d = planet_cache::region_bake::layout_difference(&s, &base, &climate, (128, 24)).unwrap();
    let all = d.rows[0].cells;
    assert_eq!(d.rows[1].cells + d.rows[2].cells, all, "line and non-line cells: {:#?}", d.rows);
    assert_eq!(d.rows[3..].iter().map(|r| r.cells).sum::<usize>(), all, "the seam bands: {:#?}", d.rows);
}

// spec: BUILD-052
#[test]
fn a_halo_that_is_too_small_changes_the_cells_near_the_seam_more_than_the_cells_far_from_it() {
    let s = RegionSpec { margin: 12, halo: 28, ..spec(2) };
    let d = planet_cache::region_bake::layout_difference(&s, &base, &climate, (s.tile, 24)).unwrap();
    let rate = |rows: &[planet_cache::region_bake::LayoutRow]| {
        let (n, k) = rows.iter().fold((0usize, 0usize), |(n, k), r| (n + r.differ, k + r.cells));
        n as f64 / k.max(1) as f64
    };
    let (near, far) = (rate(&d.rows[3..5]), rate(&d.rows[6..]));
    assert!(near >= far, "near the seam {near}, far from it {far}: {:#?}", d.rows);
}

// spec: BUILD-052
#[test]
fn the_report_is_the_same_at_one_thread_and_at_eight() {
    let (a, b) = (planet_cache::region_bake::layout_fixture(1).unwrap(), planet_cache::region_bake::layout_fixture(8).unwrap());
    assert_eq!(a, b);
}

/// A climate that varies over the region: runoff, open-water evaporation and the discharge weight all change with the direction (the lean path's inputs are not constant).
fn varied_climate(d: Vec3) -> (f64, f64, f64) {
    let t = 0.5 + 0.5 * libm::sin(30.0 * d.y + 11.0 * d.z);
    (1.0e-8 * (0.5 + t), 4.0e-9 * (1.0 - t), 0.7 + 0.6 * t)
}

// spec: GEN-192, TEST-157
#[test]
fn the_region_front_on_the_lean_paths_is_the_resident_pipeline() {
    use planet_cache::region_bake::region_front;
    use planet_generators::bake::carve::CarveParams;
    use planet_generators::bake::channel_graph::ChannelGraph;
    use planet_generators::bake::flood::priority_flood_with;
    use planet_generators::bake::hydro::{hydrology, HydroParams};
    use planet_generators::bake::lakes::lakes_from_hydro;
    use planet_generators::bake::round::solve_rounds_uniform;
    use planet_generators::bake::route::{route_rules, RoundRules};
    // the fixture's 64 cells a face edge (cells of about 24,000 km², every one above the channel initiation) and a finer face of 2,048 cells a face edge (about 24 km² a cell, so the
    // initiation decides which cells are channel)
    for (regional, threads) in [(64usize, 1usize), (64, 3), (2048, 1), (2048, 3)] {
        // the finer face's region sits at the face's centre, where the base is land
        let region = if regional == 64 { spec(threads).region } else { (1008, 1031, 1008, 1031) };
        let sp = RegionSpec { regional, region, ..spec(threads) };
        let front = region_front(&sp, &base, &varied_climate).expect("the region front");
        let s = &front.solve;
        // the resident pipeline on the same inputs: the rounds, the route, a separate flood, hydrology on the area
        let mut carve = CarveParams {
            steps: 5 * sp.rounds,
            reroute_every: 5,
            round_rules: RoundRules::ROUND,
            cell_metric: true,
            window_cut: true,
            uplift_taper_m: planet_cache::region_bake::EARTH_K5_UPLIFT_TAPER_M, // the region's taper (GEN-216): this test copies the region's carve settings
            ..CarveParams::default()
        };
        s.precision.apply(&mut carve);
        let mut zs = s.zb.clone();
        // the reference on one thread: the lean paths at any thread count give its bits (CON-14)
        solve_rounds_uniform(&s.grid, &mut zs, &s.outlet, &carve, sp.rounds, &1usize, s.stream);
        let differ = zs.iter().zip(&s.zs).filter(|(a, b)| a.to_bits() != b.to_bits()).count();
        assert_eq!(
            differ, 0,
            "{regional} cells a face edge, {threads} threads: {differ} cells of the solved surface differ in bits from the resident rounds"
        );
        let n = s.rw * s.rh;
        let (mut weight, mut runoff, mut evap) = (vec![1.0f32; n], vec![0.0f32; n], vec![0.0f32; n]);
        for c in (0..n).filter(|&c| zs[c] > 0.0) {
            let d = s.face_spec.halo_direction((s.ri0 + c % s.rw) as i64, (s.rj0 + c / s.rw) as i64);
            let (ro, ev, w) = varied_climate(d);
            runoff[c] = ro as f32;
            evap[c] = ev as f32;
            weight[c] = w as f32;
        }
        let routing = route_rules(&s.grid, &zs, &s.outlet, s.precision.epsilon_w, s.stream, 0.0, Some(&weight), RoundRules::ROUND);
        let filled = priority_flood_with(&s.grid, &zs, &s.outlet, s.precision.epsilon_w, true);
        let hydro = hydrology(&s.grid, &zs, &filled, &routing, &s.outlet, Some(&runoff), Some(&evap), &HydroParams::default());
        assert!(hydro.stats.segments > 0, "{regional} cells a face edge, {threads} threads: channels to compare: {:?}", hydro.stats);
        assert_eq!(front.hydro_stats, hydro.stats, "{regional} cells a face edge, {threads} threads: the hydrology's counts");
        assert_eq!(
            front.lakes,
            lakes_from_hydro(&s.grid, &routing, &hydro, &zs),
            "{regional} cells a face edge, {threads} threads: the lakes"
        );
        assert_eq!(
            front.graph,
            ChannelGraph::from_hydro(&s.grid, &routing, &hydro, &zs),
            "{regional} cells a face edge, {threads} threads: the channel graph"
        );
        assert_eq!(
            front.segment_ids,
            hydro.segments.iter().map(|g| g.id).collect::<Vec<u64>>(),
            "{regional} cells a face edge, {threads} threads: the segment ids"
        );
    }
}

// spec: GEN-177, TEST-168
#[test]
fn without_rivers_no_trench_is_burnt_and_no_graph_is_written() {
    let w = world();
    let (on, off, off8) = (Dir::new("region-rv-on"), Dir::new("region-rv-off"), Dir::new("region-rv-off8"));
    let (con, ron) = bake_region(&w, &spec(2), &base, &climate, on.path()).unwrap();
    let no_rivers = |threads| RegionSpec { rivers: false, ..spec(threads) };
    let (coff, roff) = bake_region(&w, &no_rivers(1), &base, &climate, off.path()).unwrap();
    bake_region(&w, &no_rivers(8), &base, &climate, off8.path()).unwrap();
    assert!(!ron.channels.is_empty() && !con.graph.is_empty(), "the fixture's on-bake has channels and a graph");
    assert!(roff.channels.is_empty(), "K7 gets no channel");
    assert!(coff.graph.is_empty() && coff.graph_h1_cells == 0, "no channel graph is written");
    assert_eq!(coff.tiles.len(), con.tiles.len(), "the land tiles are the same ones");
    assert_ne!(spec(2).effective_inputs_id(), no_rivers(1).effective_inputs_id(), "the flag is in the commit's identity");
    assert_ne!(con.spec.inputs_id, coff.spec.inputs_id);
    let (son, soff, soff8) = (snapshot(on.path()), snapshot(off.path()), snapshot(off8.path()));
    assert_ne!(son, soff, "the burn changes the bytes");
    assert_eq!(soff, soff8, "the bake without rivers is the same bytes at any thread count");
    assert!(
        !soff.iter().any(|(path, _)| path.contains("graph")),
        "no graph block file is written: {:?}",
        soff.iter().map(|(p, _)| p.as_str()).collect::<Vec<_>>()
    );
}

// spec: GEN-177, TEST-168
#[test]
fn with_rivers_on_the_commit_keeps_the_identity_it_had_before_the_flag() {
    // The identity of S-Region-Authoring's last build (60a29ef48): the same fields in the same order, no flag.
    let s = spec(2);
    let mut h = s.inputs_id ^ 0xcbf2_9ce4_8422_2325;
    for v in [
        u64::from(s.face.0),
        s.regional as u64,
        s.region.0 as u64,
        s.region.1 as u64,
        s.region.2 as u64,
        s.region.3 as u64,
        s.margin as u64,
        s.rounds as u64,
        s.tile as u64,
        s.halo as u64,
        s.seed,
        s.radius_m.to_bits(),
        s.height_bounds.0.to_bits(),
        s.height_bounds.1.to_bits(),
    ] {
        h = (h ^ v).wrapping_mul(0x0000_0100_0000_01b3);
    }
    assert_eq!(s.effective_inputs_id(), h, "rivers on is the commit of before the flag");
    assert_ne!(RegionSpec { rivers: false, ..s }.effective_inputs_id(), h);
    // The same fixture's commit folder was measured byte-equal to the build before the flag (60a29ef48); `the_fixtures_bytes_do_not_move_unless_a_stage_version_does` pins it from here on.
}

/// FNV-1a over every file of a commit folder (path, then bytes, in path order).
fn folder_hash(dir: &Path) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for (p, b) in snapshot(dir) {
        for x in p.bytes().chain(b) {
            h = (h ^ u64::from(x)).wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    h
}

/// 2026-12-31, `island-shelves`: the global bake at version 10 (GEN-118); the base of the fixture is a closure, so only the version in its identity moved the bytes.
/// 2026-12-07, S-Erosion-9 E1: the C1 reader at version 2 (GEN-215); the bytes of the fixture did not move (its identity is a literal, its base a closure).
/// The stage versions the pinned hashes below were measured with, and the hashes of the fixture's commit folder with rivers on and off (2026-12-07, S-Erosion-9 E2 on E3's lake rims at version 5: the region front at version 4, the regional solve's uplift taper is 40 m (GEN-216); before, 2026-12-06, S-Erosion-8 E2 fill plane: the region front at version 3, the channel records hold the fill plane (GEN-213, STRM-089); before, 2026-12-06, S-Erosion-8 E2: the region front at version 2, the commit holds the tiles' channel records of kind 21 (GEN-208, STRM-088); before, 2026-12-05, S-Erosion-7 E4 fix: the lake rims stage at version 2, the floor binds after the pass, GEN-206; before, 2026-12-04, version 1: K7 floors the rims and the wet mask is a rule of the cell; before it 2026-12-03, S-Erosion-6 E5: the L codec 4 for the bowl in the water section, codec 3 still read; before: 2026-11-28, S-Erosion-1 E1).
/// And with E4 (2026-12-06, S-Erosion-8 E4: the lake rims stage at version 3 (GEN-209 holes, GEN-210 sea floor); before, 2026-12-05, S-Erosion-7 E4 fix: version 2, the floor binds after the pass, GEN-206; before, 2026-12-04, version 1: K7 floors the rims and the wet mask is a rule of the cell; before it 2026-12-03, S-Erosion-6 E5: the L codec 4 for the bowl in the water section, codec 3 still read; before: 2026-11-28, S-Erosion-1 E1).
const PINNED_VERSIONS: [u32; 14] = [8, 1, 1, 10, 4, 1, 2, 4, 2, 10, 4, 3, 5, 1];
const PINNED_ON: u64 = 0x3574_fcc0_df31_d7b7;
const PINNED_OFF: u64 = 0xefa8_5bd4_728b_d897;

// spec: WDEF-019, TEST-168
#[test]
fn the_fixtures_bytes_do_not_move_unless_a_stage_version_does() {
    let w = world();
    let (on, off) = (Dir::new("region-pin-on"), Dir::new("region-pin-off"));
    bake_region(&w, &spec(2), &base, &climate, on.path()).unwrap();
    bake_region(&w, &RegionSpec { rivers: false, ..spec(2) }, &base, &climate, off.path()).unwrap();
    let (hon, hoff) = (folder_hash(on.path()), folder_hash(off.path()));
    let versions: Vec<u32> = planet_cache::regions_file::region_stage_versions().iter().map(|(_, v)| *v).collect();
    if versions == PINNED_VERSIONS {
        // A change that moves bytes without raising a stage version would leave every commit reading `ready` (WDEF-019): raise the version of the stage that changed, then pin again.
        assert_eq!(
            hon, PINNED_ON,
            "the bake with rivers moved its bytes with every stage version as it was: raise the version of the stage that changed"
        );
        assert_eq!(
            hoff, PINNED_OFF,
            "the bake without rivers moved its bytes with every stage version as it was: raise the version of the stage that changed"
        );
    } else {
        // A raised version without a new pin would switch the guard above off (WDEF-019): every raise re-pins in its own change.
        panic!("the stage versions are {versions:?}: re-pin PINNED_VERSIONS = {versions:?}, PINNED_ON = {hon:#018x}, PINNED_OFF = {hoff:#018x}");
    }
}

// spec: GEN-209
#[test]
fn a_region_spec_names_the_holes_of_its_layout_and_check_refuses_a_halo_and_holes_that_disagree() {
    use planet_cache::regions_file::{RegionEntry, RegionLayout};
    let prod = RegionLayout::PRODUCTION;
    let entry = RegionEntry { name: "a".into(), face: 0, tiles_per_edge: prod.tiles_per_edge(), i0: 63, j0: 90, i1: 66, j1: 93 };
    assert!(entry.region_spec(&prod, 1, 6_371_000.0, 1, 0, false).holes, "the production layout has the holes on");
    let small = RegionLayout { regional: 64, tile: 64, halo: 24, margin: 6, rounds: 2, res: 64, holes: false };
    let e = RegionEntry { name: "b".into(), face: 2, tiles_per_edge: small.tiles_per_edge(), i0: 2, j0: 2, i1: 4, j1: 4 };
    let spec = e.region_spec(&small, 1, 6_371_000.0, 1, 0, false);
    assert!(!spec.holes && spec.check().is_ok(), "a short halo with the holes off is a bakeable layout: {:?}", spec.check());
    let wrong = RegionSpec { holes: true, ..spec };
    assert!(
        wrong.check().unwrap_err().contains("the holes of the bowl are on"),
        "a short halo with the holes on is refused before the work"
    );
    let wrong = RegionSpec { holes: false, ..entry.region_spec(&prod, 1, 6_371_000.0, 1, 0, false) };
    let e = wrong.check().unwrap_err();
    assert!(e.contains("the holes of the bowl are off"), "a halo of 64 with the holes off is refused: {e}");
}

// spec: GEN-177, WDEF-019, TEST-168
#[test]
fn a_baked_commit_is_ready_for_its_own_rivers_mode_only() {
    use planet_cache::regions_file::{region_state, region_state_for, RegionEntry, RegionLayout, RegionState};
    let w = world();
    // The fixture as a regions-file box: 64 regional cells, tiles of 64 local cells (8 regional), the box the fixture's region covers.
    let layout = RegionLayout { regional: 64, tile: 64, halo: 24, margin: 6, rounds: 2, res: 64, holes: false };
    let entry = RegionEntry { name: "land".into(), face: 2, tiles_per_edge: layout.tiles_per_edge(), i0: 2, j0: 2, i1: 4, j1: 4 };
    let root = Dir::new("region-modes");
    let regions = root.path().join("regions.toml");
    let dir = planet_cache::regions_file::commit_dir(&regions, "land");
    let inputs = spec(2).inputs_id;
    for (rivers, other) in [(true, false), (false, true)] {
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).unwrap();
        // the production spec of a region entry has the K5 drivers (GEN-211): the commit is baked with them, so its identity is the entry's
        let (k, up) = (|_: Vec3, _: f64| 1.0, |_: Vec3| 30.0f32);
        let rock = K5Rock { k: &k, uplift: &up };
        bake_region_with(&w, &RegionSpec { rivers, k5_drivers: true, ..spec(2) }, &base, &climate, Some(&rock), &dir, &mut |_| {}).unwrap();
        assert_eq!(
            region_state_for(&entry, &layout, &regions, inputs, rivers),
            RegionState::Ready,
            "rivers {rivers}: ready for its own mode"
        );
        assert_eq!(
            region_state_for(&entry, &layout, &regions, inputs, other),
            RegionState::Stale,
            "rivers {rivers}: stale for the other mode"
        );
        assert_eq!(
            region_state(&entry, &layout, &regions, inputs) == RegionState::Ready,
            rivers == planet_cache::regions_file::RIVERS_DEFAULT
        );
        // a commit baked without the K5 drivers is not the production spec's (GEN-211, WDEF-019)
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).unwrap();
        bake_region(&w, &RegionSpec { rivers, ..spec(2) }, &base, &climate, &dir).unwrap();
        assert_eq!(
            region_state_for(&entry, &layout, &regions, inputs, rivers),
            RegionState::Stale,
            "rivers {rivers}: baked without the drivers"
        );
    }
}

// spec: TEST-183
#[test]
fn the_rim_read_of_a_baked_commit_with_a_channel_graph_builds_its_channel_reach_and_one_without_has_none() {
    use planet_cache::lake_read::CommitLakes;
    use planet_cache::lake_rims::commit_rims;
    use planet_generators::bake::tile::TileId;
    let w = world();
    for rivers in [true, false] {
        let d = Dir::new("region-rims-graph");
        let s = RegionSpec { rivers, ..spec(2) };
        let (commit, _) = bake_region(&w, &s, &base, &climate, d.path()).expect("the bake");
        assert_eq!(!commit.graph.is_empty(), rivers, "the commit has a graph exactly when the rivers are on");
        let store = Arc::new(TileStore::open(d.path(), w.params()).unwrap());
        let tiles: Vec<TileId> = commit.tiles.keys().map(|&(f, ti, tj)| TileId { face: Face(f), ti, tj }).collect();
        let lakes = CommitLakes::new(store, Arc::new(world()), commit, 8).expect("the lakes of the commit");
        // The fixture's lakes hold no water in the mask, so no rim is read; the read still builds the reach from the graph (rivers on) or goes without (rivers off) and counts no cell on a channel.
        let r = commit_rims(&lakes, &base, s.face, &tiles, LOCAL_PER_REGIONAL as i64).expect("the rim read");
        assert_eq!((r.under_on_channel(), r.violations.len()), (0, 0), "rivers {rivers}: {r:?}");
    }
}

// spec: GEN-177, GEN-212, TEST-198
#[test]
fn the_region_takes_its_sea_level_and_its_body_from_its_spec_and_from_the_definition() {
    use planet_world_def::{BodyId, SeaParams, WorldDefinition};
    // The definition's sea and body reach the spec (not a literal at the sites of the bake).
    let mut def = WorldDefinition::single_planet(R, 3);
    let plain = spec(2).of_definition(&def).expect("a default definition");
    assert_eq!((plain.body, plain.sea_level_m), (0, 0.0), "the planet's body id and the datum are the defaults");
    let sea = SeaParams { level_m: 120.0, ..def.sea(BodyId::PLANET).unwrap() };
    def.set_sea(BodyId::PLANET, &sea);
    let high = spec(2).of_definition(&def).expect("a definition with a sea at 120 m");
    assert_eq!(high.sea_level_m, 120.0);
    // A sea level moves K7's sea level (the commit's spec) and the land the region bakes: the same base under another sea is another commit.
    let w = world();
    let (d0, d1) = (Dir::new("sea-0"), Dir::new("sea-1"));
    let (c0, r0) = bake_region(&w, &spec(2), &base, &climate, d0.path()).expect("sea at 0");
    let (c1, r1) = bake_region(&w, &RegionSpec { sea_level_m: 150.0, ..spec(2) }, &base, &climate, d1.path()).expect("sea at 150 m");
    assert_eq!(c0.spec.sea_level_m, 0.0);
    assert_eq!(c1.spec.sea_level_m, 150.0, "K7's sea level is the spec's");
    assert_ne!(c0.id, c1.id, "another sea is another commit");
    assert!(
        r1.tiles <= r0.tiles && (r1.lakes != r0.lakes || r1.tiles != r0.tiles || r1.channel_cells != r0.channel_cells),
        "the hydrology and the land tiles read the sea level: {r0:?} against {r1:?}"
    );
    // The rounds read the spec's sea level too (the floor, the taper, the breach and the window cut), not only the outlets.
    assert_eq!(planet_cache::region_bake::region_carve_params(&spec(2)).sea_level, 0.0);
    assert_eq!(planet_cache::region_bake::region_carve_params(&RegionSpec { sea_level_m: 150.0, ..spec(2) }).sea_level, 150.0);
    // The body's word is the spec's; a body other than the planet is refused until the commit spec carries it (the readers rebuild the basin key with body 0).
    assert_eq!(spec(2).hydro_params().body, 0);
    assert_eq!(RegionSpec { body: 7, ..spec(2) }.hydro_params().body, 7);
    let e = RegionSpec { body: 7, ..spec(2) }.check().expect_err("another body");
    assert!(e.contains("body 7") && e.contains("commit spec"), "{e}");
    assert!(RegionSpec { sea_level_m: f64::NAN, ..spec(2) }.check().is_err(), "a sea level that is not a number");
    let e = RegionSpec { sea_level_m: 20_000.0, ..spec(2) }.check().expect_err("a sea above every height");
    assert!(e.contains("height bounds"), "{e}");
    assert!(RegionSpec { sea_level_m: -20_000.0, ..spec(2) }.check().is_err(), "a sea below every height");
}

// spec: GEN-216, TEST-206
#[test]
fn the_regional_solve_tapers_the_uplift_over_40_m_so_a_plain_at_the_taper_keeps_its_gradient_and_a_high_plateau_is_untouched() {
    use planet_cache::region_bake::{region_carve_params, EARTH_K5_UPLIFT_TAPER_M, REGION_FRONT_VERSION};
    use planet_generators::bake::carve::{carve, CarveParams};
    use planet_generators::bake::Grid;
    // the regional solve's taper is the Earth preset's 40 m and the carve's own default (the global bake's pass 1, GEN-100) keeps 60 m
    let p = region_carve_params(&spec(2));
    assert_eq!(p.uplift_taper_m.to_bits(), EARTH_K5_UPLIFT_TAPER_M.to_bits());
    assert_eq!(EARTH_K5_UPLIFT_TAPER_M, 40.0);
    assert_eq!(
        REGION_FRONT_VERSION, 4,
        "the taper moves every region commit's bytes: the front's version says so (the pins of TEST-168 fail on any version that is not pinned)"
    );
    assert_eq!(CarveParams::default().uplift_taper_m, 60.0, "the global bake's pass 1 keeps its taper");
    // the lift of a flat plain at `level` m, ringed by outlets, in the carve's 20 steps (seed 3, as GEN-100's taper test), under a taper of `taper` m
    let g = Grid::new(24, 24, 800.0);
    let border = |c: usize| c.is_multiple_of(24) || c % 24 == 23 || c / 24 == 0 || c / 24 == 23;
    let lift = |level: f64, taper: f64| {
        let z0 = vec![level; 24 * 24];
        let mut z = z0.clone();
        let outlet: Vec<bool> = (0..24 * 24).map(border).collect();
        carve(&g, &mut z, &outlet, &CarveParams { uplift_taper_m: taper, sea_level: 0.0, ..CarveParams::default() }, None, 3);
        (0..24 * 24).filter(|c| !border(*c)).map(|c| z[c] - z0[c]).fold(f64::MIN, f64::max)
    };
    let (full, new, old) = (lift(45.0, 0.0), lift(45.0, p.uplift_taper_m), lift(45.0, 60.0));
    eprintln!("a plain at 45 m: whole uplift {full:.3} m, taper 40 m {new:.3} m, taper 60 m {old:.3} m");
    // at 45 m the 40 m taper gives the whole uplift (smoothstep(0, 40, 45) is 1) and the 60 m taper 84 % of it (smoothstep(0, 60, 45) is 0.84)
    assert!(new > 0.99 * full, "the plain at 45 m keeps its whole uplift: {new} of {full}");
    assert!(old < 0.9 * full, "under 60 m the plain at 45 m would lose over a tenth of it: {old} of {full}");
    // at 10 m the smaller taper keeps more of the gradient than 60 m did (smoothstep 0.16 against 0.07)
    let (new10, old10) = (lift(10.0, p.uplift_taper_m), lift(10.0, 60.0));
    eprintln!("a plain at 10 m: taper 40 m {new10:.3} m, taper 60 m {old10:.3} m");
    assert!(new10 > 1.5 * old10, "the valley floor at 10 m keeps a gradient: {new10} against {old10}");
    // a plateau above both tapers is the same bits, and a plain at the sea level gets none of the uplift
    assert_eq!(lift(500.0, p.uplift_taper_m).to_bits(), lift(500.0, 60.0).to_bits());
    assert!(lift(0.0, p.uplift_taper_m) < 0.01, "no uplift at the sea level");
}
