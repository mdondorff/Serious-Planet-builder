//! Tier B (`oracle_all`, BUILD-070, TEST-156): multi-second region-bake integration tests moved from
//! `crates/app/src/lib.rs` (tier A) so `test fast` avoids ~148 s of serialized region bakes while CI
//! (tiers A+B on every PR) keeps identical end-to-end coverage and every assertion verbatim.

// spec: VIEW-072, VIEW-066, STRM-075, TEST-215 (the same fixture commit: `--channels on` over it, with and without kind 21 channels)
#[test]
fn the_base_under_a_commit_is_the_bakes_base_bit_for_bit_and_carries_the_commits_base_id() {
    use planet_core::cube::{face_to_direction, TangentWarp};
    use planet_generators::global::{read_elevation_c1, GlobalSample, LatticeSource, ReadError};
    /// The bake's lattice: `BakeInputs::base` at the nodes of a rectangle of the face (what `bake_region`'s `base` closure reads C1).
    struct Grid {
        face: planet_core::Face,
        res: u32,
        lo: usize,
        side: usize,
        z: Vec<f32>,
    }
    impl LatticeSource for Grid {
        fn res(&self) -> u32 {
            self.res
        }
        fn at(&self, face: planet_core::Face, i: u32, j: u32) -> Result<GlobalSample, ReadError> {
            assert_eq!(face, self.face);
            let (i, j) = (i as usize, j as usize);
            assert!(
                i >= self.lo && j >= self.lo && i - self.lo < self.side && j - self.lo < self.side,
                "node ({i}, {j}) outside the sampled rectangle"
            );
            let elevation_m = self.z[(j - self.lo) * self.side + (i - self.lo)];
            Ok(GlobalSample { continent: 0.0, elevation_m, temperature_c: 0.0, precipitation_mm: 0.0 })
        }
    }
    let dir = std::env::temp_dir().join(format!("planet-view072-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let def = planet_world_def::WorldDefinition::single_planet(6_371_000.0, 3);
    let world = planet_cache::global_store::GlobalWorld::from_definition(&def).unwrap().with_block_limit(4);
    let face = planet_core::Face(2);
    let spec = planet_cache::region_bake::RegionSpec {
        seed: 3,
        face,
        radius_m: 6_371_000.0,
        regional: 128,
        region: (32, 55, 32, 55),
        margin: 6,
        tile: 64,
        halo: 24,
        rounds: 2,
        threads: 2,
        res: 1024,
        base_id: 0x6c61_7474_6963_6531 ^ 1024,
        inputs_id: 11,
        height_bounds: (-11_000.0, 9_000.0),
        keep_channels: false,
        rivers: true,
        body: planet_cache::region_bake::BODY_PLANET,
        sea_level_m: planet_cache::region_bake::DEFAULT_SEA_LEVEL_M,
        k5_drivers: false,
        holes: false,
    };
    let base = |d: planet_core::Vec3| 500.0 - 2400.0 * (d.x - 0.1) + 120.0 * libm::sin(40.0 * d.z);
    let climate = |_: planet_core::Vec3| (1.0e-8, 0.0, 1.0);
    planet_cache::region_bake::bake_region(&world, &spec, &base, &climate, &dir).expect("the fixture commit");
    // Opened with `--channels on` (VIEW-066): the base is the same with and without the channels, and the note says the reader is on.
    let opened = planet::worldfield::WorldTerrain::open_commit_in_memory_with(def.clone(), &dir, 2, true)
        .expect("the commit opens in memory, with its channels");
    assert!(opened.erosion_note().contains("kind 21 channels"), "{}", opened.erosion_note());
    let (read, id) = opened.bake_base().expect("a commit opened in memory has a base");
    assert_eq!(id, spec.base_id, "the base carries the commit's base_id");
    // The bake's side: the production base at the nodes around the cells below (a regional cell is 8 nodes of the 1,024-node face edge), read C1.
    let inputs = planet_cache::global_store::class_inputs(&def, 3, 2);
    let (lo, side) = (36 * 8 - 8, (50 - 36) * 8 + 24);
    let z: Vec<f32> = (0..side * side)
        .map(|c| inputs.base(planet_cache::region_bake::lattice_direction(face, spec.res as usize, lo + c % side, lo + c / side)) as f32)
        .collect();
    let grid = Grid { face, res: spec.res, lo, side, z };
    let mut compared = 0;
    for y in (38..49).step_by(3) {
        for x in (38..49).step_by(3) {
            for (fx, fy) in [(0.1, 0.2), (0.5, 0.5), (0.9, 0.7)] {
                let n = spec.regional as f64;
                let d = face_to_direction(&TangentWarp, face, 2.0 * (f64::from(x) + fx) / n - 1.0, 2.0 * (f64::from(y) + fy) / n - 1.0);
                let want = f64::from(read_elevation_c1(&grid, &TangentWarp, d).unwrap());
                assert_eq!(read(d).to_bits(), want.to_bits(), "B at regional cell ({x}, {y}) + ({fx}, {fy})");
                compared += 1;
            }
        }
    }
    assert!(compared >= 40, "{compared} cells compared");
    // Every other world has no commit base.
    assert!(planet::worldfield::WorldTerrain::open(def.clone(), 32).unwrap().bake_base().is_none());
    // VIEW-066: over a commit that names none, `--channels on` is refused naming the folder (before the base is computed).
    let commit_file = dir.join(planet_cache::l_writer::COMMIT_FILE);
    let named = std::fs::read_to_string(&commit_file).unwrap();
    let commit = planet_cache::l_writer::Commit::read(&dir).unwrap().unwrap();
    let bare =
        planet_cache::l_writer::Commit::new(commit.spec, commit.tables, commit.tiles.clone(), commit.graph_h1_cells, commit.graph.clone());
    std::fs::write(&commit_file, bare.to_text()).unwrap();
    let e = planet::worldfield::WorldTerrain::open_commit_in_memory_with(def.clone(), &dir, 2, true)
        .err()
        .expect("a commit without channels is refused");
    assert!(e.contains("--channels on") && e.contains("names no channels") && e.contains(&dir.display().to_string()), "{e}");
    std::fs::write(&commit_file, named).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}

// spec: TEST-165
// spec: VIEW-069
#[test]
fn a_region_of_a_regions_file_bakes_over_the_worlds_definition_and_items_and_opens_as_a_commit() {
    use planet_cache::regions_file::*;
    let root = std::env::temp_dir().join(format!("planet-test165-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    // A small layout of the same shape as the production one: 128 regional cells, 16 L tiles of 64 local cells a face edge, a margin of 6, the 1,024-node lattice.
    let layout = RegionLayout { regional: 128, tile: 64, halo: 24, margin: 6, rounds: 2, res: 1024, holes: false };
    let seed = 14;
    let def = planet_world_def::WorldDefinition::single_planet(SEED_WORLD_RADIUS_M, seed);
    // The first 2x2 box of face 1 whose four tile centres are land on the production base (deterministic: the same box every run).
    let inputs = planet_cache::global_store::class_inputs(&def, seed, 2);
    let (lo, hi) = layout.allowed_tiles();
    let n = layout.tiles_per_edge() as usize;
    let centre = |t: u32, u: u32| {
        let c = |k: u32| (k as usize * 64 + 32) * layout.res as usize / (n * 64);
        inputs.base(planet_cache::region_bake::lattice_direction(planet_core::Face(1), layout.res as usize, c(t), c(u)))
    };
    let (i0, j0) = (lo..hi)
        .flat_map(|j| (lo..hi).map(move |i| (i, j)))
        .find(|&(i, j)| [(i, j), (i + 1, j), (i, j + 1), (i + 1, j + 1)].iter().all(|&(a, b)| centre(a, b) > 50.0))
        .expect("a land box on face 1 of seed 14");
    let regions = default_path(&root.join("world"));
    let file = RegionsFile {
        regions: vec![RegionEntry {
            name: "land".into(),
            face: 1,
            tiles_per_edge: layout.tiles_per_edge(),
            i0,
            j0,
            i1: i0 + 1,
            j1: j0 + 1,
        }],
    };
    file.write(&regions).unwrap();
    let file = RegionsFile::read(&regions).unwrap();
    let entry = &file.regions[0];
    let id = region_inputs_id(&def, seed);
    assert_eq!(region_state(entry, &layout, &regions, id), RegionState::Unbaked);
    let dir = commit_dir(&regions, "land");
    let (commit, report) = bake_entry(&def, entry, &layout, &dir, 2).expect("the region bakes");
    assert!(report.tiles >= 1 && commit.tiles.len() == report.tiles, "{} tiles", report.tiles);
    assert_eq!(region_state(entry, &layout, &regions, id), RegionState::Ready);
    // spec: GEN-193, TEST-169, TEST-168: a bake that names no rivers has none (the default is off, ADR 0132): no channel graph, ready for the default and not for a bake with rivers
    assert!(commit.graph.is_empty(), "no rivers: no channel graph blocks");
    assert_eq!(planet_cache::regions_file::region_state_for(entry, &layout, &regions, id, false), RegionState::Ready);
    assert_eq!(planet_cache::regions_file::region_state_for(entry, &layout, &regions, id, true), RegionState::Stale);
    // The commit opens over the in-memory production base of the same definition (VIEW-069), with the bake's base (VIEW-072).
    let opened = planet::worldfield::WorldTerrain::open_commit_in_memory(def.clone(), &dir, 2).expect("the commit opens in memory");
    let (read, base_id) = opened.bake_base().expect("a commit base");
    assert_eq!(base_id, commit.spec.base_id);
    assert!(opened.commit_region().is_some());
    assert_eq!(
        opened.field_source_name(),
        "class source",
        "outside its margin the commit lies on the class source's coarse globe (VIEW-069)"
    );
    // The viewer's base is the bake's B bit for bit (VIEW-072) at points of the box's regional cells.
    let spec = entry.region_spec(&layout, seed, SEED_WORLD_RADIUS_M, 2, id, true);
    let lattice = base_lattice(&def, &spec, 2);
    let n = layout.regional as f64;
    let mut compared = 0;
    for y in (spec.region.2..=spec.region.3).step_by(5) {
        for x in (spec.region.0..=spec.region.1).step_by(5) {
            let d = planet_core::cube::face_to_direction(
                &planet_core::cube::TangentWarp,
                planet_core::Face(1),
                2.0 * (x as f64 + 0.3) / n - 1.0,
                2.0 * (y as f64 + 0.6) / n - 1.0,
            );
            let want = f64::from(planet_generators::global::read_elevation_c1(&lattice, &planet_core::cube::TangentWarp, d).unwrap());
            assert_eq!(read(d).to_bits(), want.to_bits(), "B at regional cell ({x}, {y})");
            compared += 1;
        }
    }
    assert!(compared >= 9, "{compared} points");
    // bake-region's plan (BUILD-078): the ready region is skipped, and baked again with --force.
    let args = BakeArgs::parse(&["--seed".into(), seed.to_string(), "--regions".into(), regions.display().to_string()]).unwrap();
    let plan = bake_plan(&file, &args, &layout, id).unwrap();
    assert_eq!((plan[0].1, plan[0].2), (RegionState::Ready, false), "a ready region is skipped");
    let forced = bake_plan(&file, &BakeArgs { force: true, ..args.clone() }, &layout, id).unwrap();
    assert_eq!((forced[0].1, forced[0].2), (RegionState::Ready, true), "--force bakes it again");
    // Stale: another box, another layout, an item put into the world (CON-05); the commit itself is untouched.
    let moved = RegionEntry { i0: i0 + 1, i1: i0 + 2, ..entry.clone() };
    assert_eq!(region_state(&moved, &layout, &regions, id), RegionState::Stale);
    assert_eq!(region_state(entry, &RegionLayout { rounds: 3, ..layout }, &regions, id), RegionState::Stale);
    let items = root.join("world").join("items");
    let mut store = planet_world_def::item_store::LooseFileStore::new(&items);
    let item = planet_world_def::item::Item {
        id: 0x0001_8f00_0000_0000_0000_0000_0000_0001,
        body: planet_world_def::BodyId::PLANET,
        surface: "sphere".into(),
        layer: "items".into(),
        priority: 3,
        kind: "crater".into(),
        anchor: planet_world_def::item::Anchor { latitude_deg: 10.0, longitude_deg: 20.0, height_m: 0.0, heading_deg: 0.0 },
        reach_m: 900.0,
        max_delta_m: 35.5,
        params: std::collections::BTreeMap::from([("depth_m".to_string(), 24.0), ("radius_m".to_string(), 310.0)]),
        base_hash: def.base_hash(),
        generator_version: 4,
        stage_version: 2,
        name: None,
        notes: None,
        points: Vec::new(),
        group: None,
        part: None,
        mask_layer: None,
        strokes: Vec::new(),
    };
    planet_world_def::item_store::ItemStore::put(&mut store, &item).unwrap();
    let (edited, s, _) = world_with_items(def.clone(), Some(&items)).expect("the items go into the world");
    assert_eq!((s, edited.item_ids(planet_world_def::BodyId::PLANET).len()), (seed, 1));
    assert_eq!(region_state(entry, &layout, &regions, region_inputs_id(&edited, seed)), RegionState::Stale);
    let _ = std::fs::remove_dir_all(&root);
}

// spec: VIEW-079
// spec: TEST-166
#[test]
fn two_regions_baked_one_after_the_other_open_together_and_drop_out_when_an_edit_makes_them_stale() {
    use planet_cache::regions_file::*;
    let root = std::env::temp_dir().join(format!("planet-view079-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    // The small layout of TEST-165: 16 L tiles a face edge.
    let layout = RegionLayout { regional: 128, tile: 64, halo: 24, margin: 6, rounds: 2, res: 1024, holes: false };
    let seed = 14;
    let def = planet_world_def::WorldDefinition::single_planet(SEED_WORLD_RADIUS_M, seed);
    let inputs = planet_cache::global_store::class_inputs(&def, seed, 2);
    let (lo, hi) = layout.allowed_tiles();
    let n = layout.tiles_per_edge() as usize;
    let land = |t: u32, u: u32| {
        let c = |k: u32| (k as usize * 64 + 32) * layout.res as usize / (n * 64);
        inputs.base(planet_cache::region_bake::lattice_direction(planet_core::Face(1), layout.res as usize, c(t), c(u))) > 50.0
    };
    // Two adjacent 2x2 land boxes of face 1, side by side along i (their shared edge is the seam between two commits).
    let (i0, j0) = (lo..hi.saturating_sub(2))
        .flat_map(|j| (lo..hi.saturating_sub(2)).map(move |i| (i, j)))
        .find(|&(i, j)| (0..4).all(|a| (0..2).all(|b| land(i + a, j + b))))
        .expect("two adjacent land boxes on face 1 of seed 14");
    let regions = default_path(&root.join("world"));
    let entry = |name: &str, i: u32| RegionEntry {
        name: name.into(),
        face: 1,
        tiles_per_edge: layout.tiles_per_edge(),
        i0: i,
        j0,
        i1: i + 1,
        j1: j0 + 1,
    };
    let (a, b) = (entry("west", i0), entry("east", i0 + 2));
    RegionsFile { regions: vec![a.clone(), b.clone()] }.write(&regions).unwrap();
    let names = |v: &[(String, std::path::PathBuf)]| v.iter().map(|(n, _)| n.clone()).collect::<Vec<_>>();
    // spec: VIEW-079, TEST-168, TEST-169: the regions are baked in the default mode (rivers off, ADR 0132), so the open path over graph-less commits runs here, and an editor asked for rivers sees none of them
    let rivers = planet_cache::regions_file::RIVERS_DEFAULT;
    assert!(!rivers);
    // Baked one after the other: the later bake keeps the earlier ready one.
    let (ready, not) = planet::regionedit::ready_commits(&regions, &layout, &def, None, rivers).unwrap();
    assert!(ready.is_empty() && not.len() == 2);
    bake_entry_progress(&def, &a, &layout, &commit_dir(&regions, "west"), 2, rivers, &mut |_| {}).expect("west bakes");
    assert_eq!(names(&planet::regionedit::ready_commits(&regions, &layout, &def, None, rivers).unwrap().0), vec!["west"]);
    bake_entry_progress(&def, &b, &layout, &commit_dir(&regions, "east"), 2, rivers, &mut |_| {}).expect("east bakes");
    let (ready, not) = planet::regionedit::ready_commits(&regions, &layout, &def, None, rivers).unwrap();
    assert_eq!((names(&ready), not.len()), (vec!["west".to_string(), "east".to_string()], 0));
    let (ready_default, not_default) = planet::regionedit::ready_commits(&regions, &layout, &def, None, !rivers).unwrap();
    assert!(ready_default.is_empty() && not_default.len() == 2, "{not_default:?}");
    // Both open together over one base: each region's ground is what it is opened alone, the camera starts over the first.
    let dirs: Vec<_> = ready.iter().map(|(_, d)| d.clone()).collect();
    // Over a coarse globe of 64 cells (the production one is 1,024: the same code at a test's cost; what is checked lies over the regions' exact lattice).
    let (both, seconds) =
        planet::worldfield::WorldTerrain::open_regions_over(def.clone(), &dirs, 2, 64).expect("the regions open together");
    assert_eq!(seconds.len(), 2);
    assert!(seconds.iter().all(|s| s.is_finite() && *s >= 0.0));
    assert_eq!(both.field_source_name(), "class source");
    let all = both.commit_region().expect("the union of the regions");
    assert_eq!(all.tiles.len(), 8);
    assert_eq!(both.start_region().unwrap().tiles.len(), 4, "the camera starts over the first region");
    let field = both.field().unwrap();
    let (cells, tile) = (f64::from(all.cells), f64::from(all.tile));
    let at = |x: f64, y: f64| {
        planet_core::cube::face_to_direction(
            &planet_core::cube::TangentWarp,
            planet_core::Face(1),
            2.0 * x / cells - 1.0,
            2.0 * y / cells - 1.0,
        )
    };
    // Each region over the joint base is what it is alone, read part by part (cheaper than a second world each): its base B bit for bit as its own lattice, and its layer's change as its
    // commit read alone; the decoded tiles of both stay in one cache of the budget.
    let (base, _) = both.bake_base().expect("the regions' base");
    let stored = std::sync::Arc::new(planet_cache::global_store::GlobalWorld::from_definition(&def).unwrap());
    let joint = std::sync::Arc::new(
        planet::multiregion::MultiLayer::new(
            dirs.iter().map(|d| planet_cache::l_layer::CommitLayer::open(d, stored.clone(), 1).unwrap()).collect(),
            3,
        )
        .unwrap(),
    );
    let joint_layer = planet_generators::erosion_layer::ErosionLayer::new(joint.clone()).unwrap();
    let id = region_inputs_id(&def, seed);
    for (entry, dir) in [(&a, &dirs[0]), (&b, &dirs[1])] {
        let lattice = base_lattice(&def, &entry.region_spec(&layout, seed, SEED_WORLD_RADIUS_M, 2, id, true), 2);
        let alone = planet_generators::erosion_layer::ErosionLayer::new(std::sync::Arc::new(
            planet_cache::l_layer::CommitLayer::open(dir, stored.clone(), 4).unwrap(),
        ))
        .unwrap();
        for (fx, fy) in [(0.3, 0.4), (1.1, 0.7), (1.7, 1.6), (0.5, 1.2)] {
            let d = at((f64::from(entry.i0) + fx) * tile, (f64::from(j0) + fy) * tile);
            assert!(all.contains(d));
            let want = f64::from(planet_generators::global::read_elevation_c1(&lattice, &planet_core::cube::TangentWarp, d).unwrap());
            assert_eq!(base(d).to_bits(), want.to_bits(), "{} at ({fx}, {fy}): B is the region's own", entry.name);
            assert_eq!(
                joint_layer.change_at(d).unwrap().to_bits(),
                alone.change_at(d).unwrap().to_bits(),
                "{} at ({fx}, {fy}): its commit's change",
                entry.name
            );
            assert!(field.height(d).is_finite());
        }
    }
    assert!(joint.cached() <= 3, "one cache of the budget for both regions");
    // spec: VIEW-066, STRM-075, TEST-215: the regions' kind 21 channels read together give each region's value as its commit alone reads it (the erosion depth from the set's layer), nothing between them,
    // and nothing outside them; the refusal of a commit without channels is tested with the single commit above, and over `--regions` it is the same `names_channels` check, run by the bench smoke only.
    {
        use planet_generators::channels::ChannelSource;
        let chans = planet::multiregion::MultiChannels::new(&joint, &dirs, 1 << 24).expect("both regions name channels");
        for (entry, dir) in [(&a, &dirs[0]), (&b, &dirs[1])] {
            let alone =
                std::sync::Arc::new(planet_cache::l_layer::CommitLayer::open(dir, stored.clone(), 4).unwrap()).channels(1 << 24).unwrap();
            for (fx, fy) in [(0.3, 0.4), (1.1, 0.7), (1.7, 1.6)] {
                let d = at((f64::from(entry.i0) + fx) * tile, (f64::from(j0) + fy) * tile);
                assert_eq!(chans.moisture(d).unwrap(), alone.moisture(d).unwrap(), "{} at ({fx}, {fy}): the moisture", entry.name);
                assert_eq!(
                    chans.area_log2_cells(d).unwrap(),
                    alone.area_log2_cells(d).unwrap(),
                    "{} at ({fx}, {fy}): the area",
                    entry.name
                );
                assert_eq!(
                    chans.deposited_depth_m(d).unwrap(),
                    alone.deposited_depth_m(d).unwrap(),
                    "{} at ({fx}, {fy}): the deposit",
                    entry.name
                );
                assert!(chans.moisture(d).unwrap().is_some(), "{} at ({fx}, {fy}): a region's ground has a moisture", entry.name);
            }
        }
        let outside = at((f64::from(i0) + 2.0) * tile, (f64::from(j0) + 2.5) * tile);
        assert_eq!(chans.moisture(outside).unwrap(), None, "outside the regions no commit names channels");
        // The two commits meet at a tile edge: a read across it mixes both (each cell from the commit that holds its tile), it does not step.
        let edge = (f64::from(i0) + 2.0) * tile;
        // The last regional cell of the west commit centres 4 local cells before the edge, the first of the east commit 4 after: a quarter of the way from west to east the read is 0.25 west + 0.75 east,
        // where either commit alone gives its own cell (the first commit's extrapolation, as the old first-reader read, is not that).
        let reader = |dir: &std::path::PathBuf| {
            std::sync::Arc::new(planet_cache::l_layer::CommitLayer::open(dir, stored.clone(), 4).unwrap()).channels(1 << 24).unwrap()
        };
        let (west, east) = (reader(&dirs[0]), reader(&dirs[1]));
        let mut apart = 0.0_f32;
        for k in [1usize, 3, 5] {
            let y = f64::from(j0) * tile + (8 * k + 4) as f64;
            let (w, e) = (west.moisture(at(edge - 4.0, y)).unwrap().unwrap(), east.moisture(at(edge + 4.0, y)).unwrap().unwrap());
            let got = chans.moisture(at(edge + 2.0, y)).unwrap().unwrap();
            let want = 0.25 * w + 0.75 * e;
            assert!(
                (got - want).abs() < 1e-5,
                "regional row {k}: the moisture a quarter of the way across the two commits' edge: {got} against {want} (west {w}, east {e})"
            );
        }
        // The deposit lives on the local cells: the last of the west commit centres half a cell before the edge, the first of the east half a cell after; a quarter of the way the read is 0.25 west + 0.75 east.
        for k in (1..(2.0 * tile) as usize).step_by(3) {
            let y = f64::from(j0) * tile + k as f64 + 0.5;
            let (w, e) =
                (west.deposited_depth_m(at(edge - 0.5, y)).unwrap().unwrap(), east.deposited_depth_m(at(edge + 0.5, y)).unwrap().unwrap());
            apart = apart.max((w - e).abs());
            let got = chans.deposited_depth_m(at(edge + 0.25, y)).unwrap().unwrap();
            let want = 0.25 * w + 0.75 * e;
            assert!(
                (got - want).abs() < 1e-3,
                "row {k}: the deposit a quarter of the way across the two commits' edge: {got} against {want} (west {w}, east {e})"
            );
        }
        assert!(apart > 0.01, "the two commits' cells differ at the edge, so the mix is not vacuous: {apart}");
        assert_ne!(chans.identity(), 0);
    }
    // Between the regions' tiles no commit holds the ground: no change.
    let outside = at((f64::from(i0) + 2.0) * tile, (f64::from(j0) + 2.5) * tile);
    assert!(!all.contains(outside) && joint_layer.change_at(outside).unwrap() == 0.0);
    // The seam between the two adjacent commits is not judged here: each commit is solved alone, so the shared edge is a known limit (VIEW-079).
    // An item edit makes both stale: they drop out until baked again.
    let items = root.join("world").join("items");
    let mut store = planet_world_def::item_store::LooseFileStore::new(&items);
    let item = planet_world_def::item::Item {
        id: 0x0001_8f00_0000_0000_0000_0000_0000_0002,
        body: planet_world_def::BodyId::PLANET,
        surface: "sphere".into(),
        layer: "items".into(),
        priority: 3,
        kind: "crater".into(),
        anchor: planet_world_def::item::Anchor { latitude_deg: 10.0, longitude_deg: 20.0, height_m: 0.0, heading_deg: 0.0 },
        reach_m: 900.0,
        max_delta_m: 35.5,
        params: std::collections::BTreeMap::from([("depth_m".to_string(), 24.0), ("radius_m".to_string(), 310.0)]),
        base_hash: def.base_hash(),
        generator_version: 4,
        stage_version: 2,
        name: None,
        notes: None,
        points: Vec::new(),
        group: None,
        part: None,
        mask_layer: None,
        strokes: Vec::new(),
    };
    planet_world_def::item_store::ItemStore::put(&mut store, &item).unwrap();
    let (ready, not) = planet::regionedit::ready_commits(&regions, &layout, &def, Some(&items), rivers).unwrap();
    assert!(ready.is_empty(), "an edit makes every region stale");
    assert_eq!(not.iter().map(|(_, s)| *s).collect::<Vec<_>>(), vec![RegionState::Stale, RegionState::Stale]);
    // Overlapping boxes cannot open together.
    assert!(planet::worldfield::WorldTerrain::open_regions_over(def.clone(), &[dirs[0].clone(), dirs[0].clone()], 2, 64).is_err());
    let _ = std::fs::remove_dir_all(&root);
}
