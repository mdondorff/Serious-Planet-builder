//! Tier A, REND-065 and REND-069: the lake masks of the water plan. A node's mask is its samples read over their footprints of the commit's lake grid (the nearest cell where samples are at most a cell apart); a lake node is drawn only with its mask (none of
//! whose samples is the lake's: no water), the sea keeps none; the masks survive the plan's text form and a mask index the plan does not hold is refused.

use planet_core::cube::TangentWarp;
use planet_core::{Face, TileId, Vec3};
use planet_frame::look::water::WaterLook;
use planet_frame::water::{
    empty_water_plan, node_lake_mask, plan_water, WaterMask, WaterPlan, WaterRequest, WaterSource, WaterTileCache, WaterView,
};
use planet_frame::{plan_terrain, scripted_views, LodParams, TerrainRequest, TerrainView};
use planet_generators::global::ReadError;
use planet_generators::lake_water::{lake_body, LakeCell, LakeMaskSource};
use planet_generators::water::{WaterBodyId, WaterSample};
use planet_world_def::{LiquidKindId, LiquidTable};

const R: f64 = 6_371_000.0;

/// A lake grid of `cells` cells a face edge whose lake (face 2, index 3) covers the cells `i < wet_below` of face 2 (every face when `everywhere`).
struct Lakes {
    cells: usize,
    wet_below: i64,
    everywhere: bool,
}

impl LakeMaskSource for Lakes {
    fn cells(&self) -> usize {
        self.cells
    }
    fn lake_at(&self, face: Face, i: i64, j: i64) -> Result<Option<LakeCell>, ReadError> {
        let n = self.cells as i64;
        let inside = (0..n).contains(&i) && (0..n).contains(&j);
        let wet = inside && (self.everywhere || (face == Face(2) && i < self.wet_below));
        Ok(wet.then_some(LakeCell { face: Face(2), index: 3, level_m: 100.0 }))
    }
}

// spec: REND-065, TEST-170
#[test]
fn a_nodes_mask_reads_each_sample_at_its_nearest_cell_of_the_lake_grid() {
    let lakes = Lakes { cells: 64, wet_below: 32, everywhere: false };
    let body = lake_body(Face(2), 3);
    // Level 3, tile (3, 0) of face 2 spans cells 24..32: with 8 cells a node its samples lie one cell apart at x = 23.5 + a and read cells 24 to 31 (wet); a = 8 (x = 31.5) rounds to cell 32 (dry).
    let t = TileId::new(Face(2), 3, 3, 0).unwrap();
    let m = node_lake_mask(&lakes, t, 8, body).unwrap().expect("the tile holds the lake");
    assert_eq!(m.len(), 81);
    for b in 0..9 {
        for a in 0..9 {
            assert_eq!(m[b * 9 + a], if a < 8 { 255 } else { 0 }, "sample ({a}, {b})");
        }
    }
    // A sample on the face's outer edge (tile (0, 0), x = -0.5) reads the border cell 0 of its own face.
    let edge = node_lake_mask(&lakes, TileId::new(Face(2), 3, 0, 0).unwrap(), 8, body).unwrap().expect("the first tile is wet");
    assert!(edge.iter().all(|&c| c == 255));
    // The other half of the face holds no sample of the lake; another lake's body reads dry everywhere.
    assert_eq!(node_lake_mask(&lakes, TileId::new(Face(2), 3, 4, 0).unwrap(), 8, body).unwrap(), None);
    assert_eq!(node_lake_mask(&lakes, t, 8, lake_body(Face(2), 4)).unwrap(), None);
    assert_eq!(node_lake_mask(&lakes, TileId::new(Face(1), 3, 3, 0).unwrap(), 8, body).unwrap(), None);
}

/// The lake (face 2, index 3) everywhere, or the sea everywhere.
struct Everywhere(WaterBodyId);

impl WaterSource for Everywhere {
    fn water_at(&self, _dir: Vec3) -> Result<Option<WaterSample>, ReadError> {
        Ok(Some(WaterSample { level_m: 100.0, body: self.0, kind: LiquidKindId::WATER }))
    }
}

fn plan(src: &dyn WaterSource, lakes: Option<&dyn LakeMaskSource>) -> WaterPlan {
    plan_cut(src, lakes, None)
}

fn plan_cut(
    src: &dyn WaterSource,
    lakes: Option<&dyn LakeMaskSource>,
    cut: Option<&dyn planet_generators::height::HeightField>,
) -> WaterPlan {
    plan_liquids(src, lakes, cut, &LiquidTable::earth()).unwrap()
}

fn plan_liquids(
    src: &dyn WaterSource,
    lakes: Option<&dyn LakeMaskSource>,
    cut: Option<&dyn planet_generators::height::HeightField>,
    table: &LiquidTable,
) -> Result<WaterPlan, planet_frame::water::WaterError> {
    let (_, camera) = scripted_views(R, 4.0 / 3.0, 1)[0];
    let lod = LodParams { cells: 16, viewport_h_px: 96.0, tau_px: 2.5, max_level: 26, ..LodParams::earth_1080p() };
    let terrain = plan_terrain(&TerrainRequest {
        camera,
        size: (128, 96),
        view: TerrainView::Level,
        lod: lod.clone(),
        face_mapping: "tangent-v1".into(),
        seed: 1,
    })
    .unwrap();
    let look = WaterLook::EARTH;
    let req = WaterRequest {
        source: src,
        map: &TangentWarp,
        liquids: table,
        look: &look,
        lod: &lod,
        time_s: 1.0,
        view: WaterView::Lit,
        cut,
        lakes,
    };
    let p = plan_water(&req, &mut WaterTileCache::new(), &terrain)?;
    p.validate().unwrap();
    Ok(p)
}

// spec: REND-065
#[test]
fn a_lake_node_carries_its_mask_a_dry_one_is_dropped_and_the_sea_keeps_none() {
    let lake = Everywhere(lake_body(Face(2), 3));
    let wet = Lakes { cells: 1 << 14, wet_below: 0, everywhere: true };
    let dry = Lakes { cells: 1 << 14, wet_below: 0, everywhere: false };
    let p = plan(&lake, Some(&wet));
    assert!(!p.nodes.is_empty());
    assert!(p.nodes.iter().all(|n| n.mask.is_some()), "every lake node has a mask");
    assert_eq!(p.masks.len(), p.nodes.len());
    assert!(p.masks.iter().all(|m| m.size == 17 && m.codes.iter().all(|&c| c == 255)));
    assert!(plan(&lake, Some(&dry)).nodes.is_empty(), "a lake node none of whose samples is the lake's carries no water");
    let sea = plan(&Everywhere(WaterBodyId::SEA), Some(&wet));
    assert!(!sea.nodes.is_empty() && sea.nodes.iter().all(|n| n.mask.is_none()) && sea.masks.is_empty(), "the sea keeps no mask");
    // Without lake masks a lake node is drawn as before (wherever W - h_morph > 0).
    let old = plan(&lake, None);
    assert!(old.nodes.iter().all(|n| n.mask.is_none()) && old.nodes.len() == p.nodes.len());
}

// spec: REND-065
#[test]
fn the_masks_survive_the_text_form_and_a_missing_mask_is_refused() {
    let lake = Everywhere(lake_body(Face(2), 3));
    let wet = Lakes { cells: 1 << 14, wet_below: 0, everywhere: true };
    let mut p = plan(&lake, Some(&wet));
    p.masks[0].codes[5] = 0;
    p.mask_dropped = 2;
    let text = p.to_text();
    let lines: Vec<Vec<&str>> = text.lines().map(|l| l.split_whitespace().collect()).collect();
    assert_eq!(WaterPlan::from_lines(&lines).unwrap(), p);
    // A plan without masks writes the old text (no wmask line, no mask field).
    let mut e = empty_water_plan(&WaterLook::EARTH);
    assert!(!e.to_text().contains("mask"));
    e.masks.push(WaterMask { size: 3, codes: vec![0; 8] });
    assert!(e.validate().unwrap_err().contains("lake mask of size 3"));
    let mut q = p.clone();
    q.masks.clear();
    assert!(q.validate().unwrap_err().contains("names lake mask"));
}

// spec: REND-065
#[test]
fn one_cache_planned_at_two_node_sizes_keeps_a_mask_per_size() {
    let lake = Everywhere(lake_body(Face(2), 3));
    let wet = Lakes { cells: 1 << 14, wet_below: 0, everywhere: true };
    let (_, camera) = scripted_views(R, 4.0 / 3.0, 1)[0];
    let (table, look) = (LiquidTable::earth(), WaterLook::EARTH);
    let mut cache = WaterTileCache::new();
    for cells in [16u32, 8] {
        let lod = LodParams { cells, viewport_h_px: 96.0, tau_px: 2.5, max_level: 26, ..LodParams::earth_1080p() };
        let terrain = plan_terrain(&TerrainRequest {
            camera,
            size: (128, 96),
            view: TerrainView::Level,
            lod: lod.clone(),
            face_mapping: "tangent-v1".into(),
            seed: 1,
        })
        .unwrap();
        let req = WaterRequest {
            source: &lake,
            map: &TangentWarp,
            liquids: &table,
            look: &look,
            lod: &lod,
            time_s: 1.0,
            view: WaterView::Lit,
            cut: None,
            lakes: Some(&wet),
        };
        let p = plan_water(&req, &mut cache, &terrain).unwrap();
        p.validate().unwrap_or_else(|e| panic!("cells {cells}: {e}"));
        assert!(p.masks.iter().all(|m| m.size == cells + 1));
    }
}

/// A lake (face 2, index 3) that covers the columns `lo <= i < hi` of face 2, in every row.
struct Strip {
    cells: usize,
    lo: i64,
    hi: i64,
}

impl LakeMaskSource for Strip {
    fn cells(&self) -> usize {
        self.cells
    }
    fn lake_at(&self, face: Face, i: i64, j: i64) -> Result<Option<LakeCell>, ReadError> {
        let n = self.cells as i64;
        let wet = face == Face(2) && (0..n).contains(&j) && (self.lo..self.hi).contains(&i);
        Ok(wet.then_some(LakeCell { face: Face(2), index: 3, level_m: 100.0 }))
    }
}

// spec: REND-069, TEST-170
#[test]
fn a_lake_narrower_than_a_coarse_nodes_sample_spacing_is_drawn_at_that_node() {
    // Face 2 of 16,384 cells; the node is level 4, tile (0, 0): 1,024 cells, 32 cells an edge, so its samples are 32 cells apart at x = -0.5 + 32 a.
    // The lake is the 10 columns 10..20: no sample's nearest cell (-0.5 -> 0, 31.5 -> 32) is one of them.
    let lakes = Strip { cells: 1 << 14, lo: 10, hi: 20 };
    let body = lake_body(Face(2), 3);
    let t = TileId::new(Face(2), 4, 0, 0).unwrap();
    let m = node_lake_mask(&lakes, t, 32, body).unwrap().expect("the coarse node draws the lake it covers");
    let size = 33;
    assert_eq!(m.len(), size * size);
    let wet_columns: Vec<usize> = (0..size).filter(|&a| m[a] == 255).collect();
    assert_eq!(wet_columns, vec![0, 1], "the two samples whose 32-cell footprints hold cells 10..20 are wet");
    // The shore agrees with a finer neighbour's within one sample spacing of the coarse node: no wet sample lies farther than the probes reach (half a spacing less a sixteenth, 14 cells)
    // from a lake cell, and every lake cell lies inside a wet sample's footprint.
    for (a, &code) in m.iter().enumerate().take(size) {
        let x = -0.5 + 32.0 * a as f64;
        let near_lake = (10.0 - 14.0..=19.0 + 14.0).contains(&x);
        assert_eq!(code == 255, near_lake, "sample column {a} at x = {x}");
    }
    // A node whose samples are at most a cell apart reads exactly as before: each sample at its nearest cell.
    let fine = TileId::new(Face(2), 9, 0, 0).unwrap();
    let narrow = Strip { cells: 1 << 14, lo: 3, hi: 5 };
    let f = node_lake_mask(&narrow, fine, 32, body).unwrap().expect("a fine node over the strip");
    let cols: Vec<usize> = (0..size).filter(|&a| f[a] == 255).collect();
    assert_eq!(
        cols,
        vec![3, 4],
        "a level-9 node (32 cells, one cell a sample) reads the samples at x = 2.5 and 3.5 at cells 3 and 4: {cols:?}"
    );
}

/// A lake whose water is nowhere (the baked mask is dry) and whose bowl is every cell of face 2: a lake as the commit holds it where the basin is above the level.
struct BowlOnly {
    cells: usize,
}

impl LakeMaskSource for BowlOnly {
    fn cells(&self) -> usize {
        self.cells
    }
    fn lake_at(&self, _: Face, _: i64, _: i64) -> Result<Option<LakeCell>, ReadError> {
        Ok(None)
    }
    fn bowl_at(&self, face: Face, i: i64, j: i64) -> Result<Option<LakeCell>, ReadError> {
        let n = self.cells as i64;
        let inside = (0..n).contains(&i) && (0..n).contains(&j);
        Ok((inside && face == Face(2)).then_some(LakeCell { face: Face(2), index: 3, level_m: 100.0 }))
    }
}

/// The water field of a commit whose mask is dry: no sample is the lake's.
struct NoWater;

impl WaterSource for NoWater {
    fn water_at(&self, _dir: Vec3) -> Result<Option<WaterSample>, ReadError> {
        Ok(None)
    }
}

// spec: REND-065, TEST-187
#[test]
fn a_lake_node_over_the_bowl_is_planned_where_no_sample_is_wet_and_its_mask_is_the_bowl() {
    let bowl = BowlOnly { cells: 1 << 14 };
    // The height field says the ground is under the level (50 m under 100 m): the bowl's water can show.
    let low = Lowest(std::sync::atomic::AtomicU64::new(50.0f64.to_bits()));
    let p = plan_cut(&NoWater, Some(&bowl), Some(&low));
    assert!(!p.nodes.is_empty(), "the bowl's nodes carry the lake though the baked water is nowhere");
    assert!(p.nodes.iter().all(|n| n.mask.is_some()) && p.masks.iter().all(|m| m.codes.iter().all(|&c| c == 255)), "the mask is the bowl");
    assert!(p.nodes.iter().all(|n| n.level_m == 100.0), "the lake's level");
    // Ground over the level: the height cut drops the bowl's tiles, as it does a lake's own.
    let high = Lowest(std::sync::atomic::AtomicU64::new(1100.0f64.to_bits()));
    assert!(plan_cut(&NoWater, Some(&bowl), Some(&high)).nodes.is_empty());
    // Without the height field a bowl's tile is not planned (every tile of a large bowl would take a mask slot).
    assert!(plan(&NoWater, Some(&bowl)).nodes.is_empty());
    // A source with no bowl of its own answers the water for it: a dry mask has no node, as before.
    let dry = Lakes { cells: 1 << 14, wet_below: 0, everywhere: false };
    assert!(plan_cut(&NoWater, Some(&dry), Some(&low)).nodes.is_empty());
    // Without lake masks, no lake node.
    assert!(plan_cut(&NoWater, None, Some(&low)).nodes.is_empty());
}

// spec: REND-065, TEST-187
#[test]
fn a_nodes_mask_reads_the_bowl_and_the_wet_mask_is_not_the_bowl() {
    // The wet mask is the half of the face under cell 32; the bowl is every cell of the face.
    struct Both;
    impl LakeMaskSource for Both {
        fn cells(&self) -> usize {
            64
        }
        fn lake_at(&self, face: Face, i: i64, j: i64) -> Result<Option<LakeCell>, ReadError> {
            Ok((face == Face(2) && (0..64).contains(&i) && (0..64).contains(&j) && i < 32).then_some(LakeCell {
                face: Face(2),
                index: 3,
                level_m: 100.0,
            }))
        }
        fn bowl_at(&self, face: Face, i: i64, j: i64) -> Result<Option<LakeCell>, ReadError> {
            Ok((face == Face(2) && (0..64).contains(&i) && (0..64).contains(&j)).then_some(LakeCell {
                face: Face(2),
                index: 3,
                level_m: 100.0,
            }))
        }
    }
    let body = lake_body(Face(2), 3);
    // Tile (4, 0) of level 3 spans cells 32..40: dry in the wet mask, in the bowl.
    let t = TileId::new(Face(2), 3, 4, 0).unwrap();
    let m = node_lake_mask(&Both, t, 8, body).unwrap().expect("the bowl holds the tile");
    assert!(m.iter().all(|&c| c == 255), "every sample of the tile is in the bowl");
    // A source of the old kind (water only) gives the mask it gave.
    let old = Lakes { cells: 64, wet_below: 32, everywhere: false };
    assert_eq!(node_lake_mask(&old, t, 8, body).unwrap(), None);
}

// spec: REND-065, GEN-207, TEST-194
#[test]
fn a_nodes_mask_over_the_viewers_lakes_holds_the_bowl_cells_that_join_the_water_and_not_a_pocket() {
    use planet_frame::water::{node_lake_mask_under, LiveSurface};
    use planet_generators::lake_flood::{direction_cell, LiveLakes};
    // The baked water is the cells under 32 of face 2; the bowl every cell under 56 (columns 32 to 55 are dry bowl cells).
    struct BowlOfFace;
    impl LakeMaskSource for BowlOfFace {
        fn cells(&self) -> usize {
            64
        }
        fn lake_at(&self, face: Face, i: i64, j: i64) -> Result<Option<LakeCell>, ReadError> {
            Ok((face == Face(2) && (0..64).contains(&j) && (0..32).contains(&i)).then_some(LakeCell { face: Face(2), index: 3, level_m: 100.0 }))
        }
        fn bowl_at(&self, face: Face, i: i64, j: i64) -> Result<Option<LakeCell>, ReadError> {
            Ok((face == Face(2) && (0..64).contains(&j) && (0..56).contains(&i)).then_some(LakeCell { face: Face(2), index: 3, level_m: 100.0 }))
        }
    }
    let lakes = LiveLakes::new(std::sync::Arc::new(BowlOfFace));
    // The surface is 60 m (under the level) in the columns 32 to 39 (they join the water) and 44 to 51 (a pocket: columns 40 to 43 stand at 150 m between), 150 m elsewhere.
    let surface = |d: Vec3| {
        let (_, i, _) = direction_cell(&TangentWarp, 64, d);
        if (32..40).contains(&i) || (44..52).contains(&i) {
            60.0
        } else {
            150.0
        }
    };
    let (body, live) = (lake_body(Face(2), 3), Some(LiveSurface { height: &surface, token: 1 }));
    // Tile (4, 0) of level 3 spans the cells 32..40: dry in the wet mask, under the level and joined: every sample is in the mask.
    let joined = node_lake_mask_under(&lakes, &TangentWarp, live, TileId::new(Face(2), 3, 4, 0).unwrap(), 8, body).unwrap().expect("the joined cells are the lake's");
    for b in 0..9 {
        for a in 0..9 {
            // The samples read the cells up to 39 (joined) and, for a = 8, the cell 40 (150 m, above the level), which the ring of the joined cell 39 holds.
            assert_eq!(joined[b * 9 + a], 255, "sample ({a}, {b})");
        }
    }
    // Tile (5, 0) spans the cells 40..48: the ring holds the cell 40 only; the cells 41 to 43 are above the level and two away from a joined cell, and the cells 44 to 47 are the pocket.
    let beyond = node_lake_mask_under(&lakes, &TangentWarp, live, TileId::new(Face(2), 3, 5, 0).unwrap(), 8, body).unwrap().expect("the ring cell is the lake's");
    for b in 0..9 {
        assert_eq!(beyond[b * 9], 255, "the first sample reads the cell 39 or 40: wet (row {b})");
        assert!(beyond[b * 9 + 2..b * 9 + 9].iter().all(|&c| c == 0), "the samples past the ring are dry (row {b})");
    }
    // Tile (6, 0) spans the cells 48..56: the pocket (48 to 51) is under the level but cut off by the columns 40 to 43, and the rest is above the level: no sample is wet.
    assert_eq!(node_lake_mask_under(&lakes, &TangentWarp, live, TileId::new(Face(2), 3, 6, 0).unwrap(), 8, body).unwrap(), None, "a pocket the bowl holds apart is not in the mask");
    // Without a surface the viewer's lakes answer the water only (the source's bowl is not read).
    assert_eq!(node_lake_mask_under(&lakes, &TangentWarp, None, TileId::new(Face(2), 3, 4, 0).unwrap(), 8, body).unwrap(), None);
}

/// A height field whose lowest terrain is one number that a test lowers, as an edit does.
struct Lowest(std::sync::atomic::AtomicU64);

impl Lowest {
    fn set(&self, m: f64) {
        self.0.store(m.to_bits(), std::sync::atomic::Ordering::SeqCst);
    }
    fn get(&self) -> f64 {
        f64::from_bits(self.0.load(std::sync::atomic::Ordering::SeqCst))
    }
}

impl planet_generators::height::HeightField for Lowest {
    fn height(&self, _: Vec3) -> f64 {
        self.get()
    }
    fn seed(&self) -> u64 {
        0
    }
    fn implementation_id(&self) -> &'static str {
        "lowest"
    }
    fn version(&self) -> u32 {
        1
    }
    fn max_abs_height_m(&self) -> f64 {
        self.get().abs()
    }
    fn height_bounds(&self, _: Vec3, _: f64) -> (f64, f64) {
        (self.get(), self.get())
    }
    fn bounds_monotone(&self) -> bool {
        true
    }
}

// spec: REND-065, TEST-187
#[test]
fn an_edit_wakes_the_water_of_the_tiles_it_changed_a_dug_bay_is_planned_again_and_the_others_are_not_asked_again() {
    let (_, camera) = scripted_views(R, 4.0 / 3.0, 1)[0];
    let lod = LodParams { cells: 16, viewport_h_px: 96.0, tau_px: 2.5, max_level: 26, ..LodParams::earth_1080p() };
    let terrain = plan_terrain(&TerrainRequest {
        camera,
        size: (128, 96),
        view: TerrainView::Level,
        lod: lod.clone(),
        face_mapping: "tangent-v1".into(),
        seed: 1,
    })
    .unwrap();
    let (table, look) = (LiquidTable::earth(), WaterLook::EARTH);
    let (lake, wet) = (Everywhere(lake_body(Face(2), 3)), Lakes { cells: 1 << 14, wet_below: 0, everywhere: true });
    let field = Lowest(std::sync::atomic::AtomicU64::new(0.0f64.to_bits()));
    let run = |cache: &mut WaterTileCache| {
        let req = WaterRequest {
            source: &lake,
            map: &TangentWarp,
            liquids: &table,
            look: &look,
            lod: &lod,
            time_s: 1.0,
            view: WaterView::Lit,
            cut: Some(&field),
            lakes: Some(&wet),
        };
        plan_water(&req, cache, &terrain).unwrap()
    };
    let tiles: Vec<TileId> = terrain.nodes.iter().map(|n| n.tile).collect();
    // The baseline: with the bay dug and every tile asked, the nodes that carry water (the horizon cuts some of the view's tiles whatever the ground does).
    field.set(50.0);
    let all = run(&mut WaterTileCache::new());
    assert!(all.nodes.len() > 2, "the scene has water nodes to wake: {}", all.nodes.len());
    let mut cache = WaterTileCache::new();
    // The ground lies 1,000 m over the lake's level of 100 m everywhere: every node is cut by the height test.
    field.set(1100.0);
    assert!(run(&mut cache).nodes.is_empty(), "the terrain over the level draws no water");
    // A bay is dug under the level; the cache holds the old lowest bound of the tiles and cuts them still.
    field.set(50.0);
    assert!(run(&mut cache).nodes.is_empty(), "the memoised bound of the tiles has not seen the edit");
    // The edit names the tiles it changed: their water is asked again and the bay floods; a tile it did not name keeps its memo.
    let keep = tiles[0];
    cache.forget(&tiles[1..]);
    let p = run(&mut cache);
    let want = all.nodes.iter().filter(|n| terrain.nodes[n.node as usize].tile != keep).count();
    assert_eq!(p.nodes.len(), want, "the named tiles carry water again, the one not named is still cut");
    cache.forget(&[keep]);
    assert_eq!(run(&mut cache).nodes.len(), all.nodes.len());
    // The ground rises again over the level: the tiles are cut once they are named again.
    field.set(1100.0);
    assert_eq!(run(&mut cache).nodes.len(), all.nodes.len(), "an unnamed tile keeps its memo");
    cache.forget(&tiles);
    assert!(run(&mut cache).nodes.is_empty(), "a raised island dries the tiles it covers");
}

// spec: REND-065, TEST-187
#[test]
fn an_edit_drops_the_height_bounds_of_every_tile_so_a_tile_that_was_not_resident_is_read_again() {
    let (_, camera) = scripted_views(R, 4.0 / 3.0, 1)[0];
    let lod = LodParams { cells: 16, viewport_h_px: 96.0, tau_px: 2.5, max_level: 26, ..LodParams::earth_1080p() };
    let terrain = plan_terrain(&TerrainRequest {
        camera,
        size: (128, 96),
        view: TerrainView::Level,
        lod: lod.clone(),
        face_mapping: "tangent-v1".into(),
        seed: 1,
    })
    .unwrap();
    let (table, look) = (LiquidTable::earth(), WaterLook::EARTH);
    let (lake, wet) = (Everywhere(lake_body(Face(2), 3)), Lakes { cells: 1 << 14, wet_below: 0, everywhere: true });
    let field = Lowest(std::sync::atomic::AtomicU64::new(1100.0f64.to_bits()));
    let run = |cache: &mut WaterTileCache| {
        let req = WaterRequest {
            source: &lake,
            map: &TangentWarp,
            liquids: &table,
            look: &look,
            lod: &lod,
            time_s: 1.0,
            view: WaterView::Lit,
            cut: Some(&field),
            lakes: Some(&wet),
        };
        plan_water(&req, cache, &terrain).unwrap()
    };
    let mut cache = WaterTileCache::new();
    assert!(run(&mut cache).nodes.is_empty(), "the ground over the level cuts every node");
    field.set(50.0);
    assert!(run(&mut cache).nodes.is_empty(), "the memoised bounds have not seen the edit");
    // The edit names no tile (the ones it changed are not resident): the bounds of all are read again, and the bay's tiles carry water.
    cache.forget_heights();
    let after = run(&mut cache);
    assert!(!after.nodes.is_empty(), "the bounds are read again from the edited field");
    assert_eq!(after.nodes.len(), run(&mut WaterTileCache::new()).nodes.len(), "the plan is the fresh plan's");
}

/// A bowl whose lake holds the liquid of a world whose sea is not water (id 3): the Earth table's id 0 is not there.
struct BowlOfLiquid(BowlOnly, LiquidKindId);

impl LakeMaskSource for BowlOfLiquid {
    fn cells(&self) -> usize {
        self.0.cells()
    }
    fn lake_at(&self, face: Face, i: i64, j: i64) -> Result<Option<LakeCell>, ReadError> {
        self.0.lake_at(face, i, j)
    }
    fn bowl_at(&self, face: Face, i: i64, j: i64) -> Result<Option<LakeCell>, ReadError> {
        self.0.bowl_at(face, i, j)
    }
    fn liquid(&self) -> LiquidKindId {
        self.1
    }
}

// spec: REND-065, TEST-187, WDEF-006
#[test]
fn a_tile_planned_from_the_bowl_holds_the_liquid_of_the_source_not_the_earth_waters() {
    use planet_world_def::{LiquidKind, WorldDefinition};
    // A world whose only liquid is id 3 and whose sea is it: the table has no id 0.
    let mut def = WorldDefinition::single_planet(R, 1);
    def.set_liquid(LiquidKindId(3), &LiquidKind::WATER).unwrap();
    let table = def.liquids().unwrap();
    assert!(table.get(LiquidKindId::WATER).is_none());
    let low = Lowest(std::sync::atomic::AtomicU64::new(50.0f64.to_bits()));
    let bowl = BowlOfLiquid(BowlOnly { cells: 1 << 14 }, LiquidKindId(3));
    let p = plan_liquids(&NoWater, Some(&bowl), Some(&low), &table).expect("the plan does not look the Earth's water up");
    assert!(!p.nodes.is_empty(), "the bowl's nodes are planned");
    assert!(p.liquids.iter().all(|l| l.kind == 3) && !p.liquids.is_empty(), "every node is drawn in the source's liquid");
    // A source that does not know a liquid answers the Earth table's water, as before.
    let earth = plan_liquids(&NoWater, Some(&BowlOnly { cells: 1 << 14 }), Some(&low), &LiquidTable::earth()).unwrap();
    assert!(earth.liquids.iter().all(|l| l.kind == 0));
}

/// A lake source whose water is everywhere while its switch is on: the lakes of a world whose flood changed under a plan that kept its answers.
struct Switch(std::sync::atomic::AtomicBool);

impl LakeMaskSource for Switch {
    fn cells(&self) -> usize {
        1 << 14
    }
    fn lake_at(&self, _: Face, _: i64, _: i64) -> Result<Option<LakeCell>, ReadError> {
        Ok(self.0.load(std::sync::atomic::Ordering::SeqCst).then_some(LakeCell { face: Face(2), index: 3, level_m: 100.0 }))
    }
}

// spec: REND-065, TEST-187
#[test]
fn a_flood_that_changed_makes_the_plan_ask_every_tile_again_while_forget_alone_keeps_the_answers_of_the_tiles_it_is_not_given() {
    use std::sync::atomic::Ordering;
    let switch = Switch(std::sync::atomic::AtomicBool::new(true));
    let (_, camera) = scripted_views(R, 4.0 / 3.0, 1)[0];
    let lod = LodParams { cells: 16, viewport_h_px: 96.0, tau_px: 2.5, max_level: 26, ..LodParams::earth_1080p() };
    let terrain = plan_terrain(&TerrainRequest {
        camera,
        size: (128, 96),
        view: TerrainView::Level,
        lod: lod.clone(),
        face_mapping: "tangent-v1".into(),
        seed: 1,
    })
    .unwrap();
    let (table, look) = (LiquidTable::earth(), WaterLook::EARTH);
    let src = Everywhere(lake_body(Face(2), 3));
    let mut cache = WaterTileCache::new();
    let count = |cache: &mut WaterTileCache| {
        let req = WaterRequest {
            source: &src,
            map: &TangentWarp,
            liquids: &table,
            look: &look,
            lod: &lod,
            time_s: 1.0,
            view: WaterView::Lit,
            cut: None,
            lakes: Some(&switch),
        };
        plan_water(&req, cache, &terrain).unwrap().nodes.len()
    };
    let wet = count(&mut cache);
    assert!(wet > 0, "the lake has nodes while its water is on");
    // The lake dries (an undone dig, a ridge across a channel): a plan that kept its masks and answers still draws it until it is told.
    switch.0.store(false, Ordering::SeqCst);
    assert_eq!(count(&mut cache), wet, "the masks of the tiles are memoised: forget names tiles, and none was named");
    cache.forget_answers();
    assert_eq!(count(&mut cache), 0, "told that the flood changed, the plan asks every tile again and draws no lake");
}
