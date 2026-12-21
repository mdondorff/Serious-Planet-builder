//! X2 spike tier A (S-Instancing-1): two cover classes on a synthetic rock/meadow patch, the D2 mechanisms, face edges, threads.

use planet_core::cube::face_to_direction;
use planet_core::{Face, TangentWarp, TileId, Vec3};
use planet_editor::cover_patch::{
    contact_blend_split, deepest_overlap, edge_stats, instance_bits, place_cell_shared, suppress_by_footprint, x2_kind_table, Buckets,
    LocalFrame, PatchInstance,
};
use planet_editor::cover_suitability::{
    canonical_surface_normal, place_cell_with, placement_level_for_edge, CoverClass, CoverKindTable, PlacementCellResult,
};
use planet_world_def::surface_material::SurfaceMaterialTable;

const R: f64 = 6_371_000.0;
const SEED: u64 = 7;
const BASELINE_M: f64 = 4.8;

fn centre() -> Vec3 {
    face_to_direction(&TangentWarp, Face(0), 0.123, -0.071)
}

/// A meadow plain in the west rising into a 38-degree rock flank in the east (patch-local metres).
fn height(d: Vec3) -> f64 {
    let f = LocalFrame::new(centre(), R);
    let (x, y) = f.xy(d);
    let ramp = ((x - 10.0 + 6.0 * libm::sin(y / 17.0)) / 8.0).clamp(-30.0, 30.0);
    // Softplus ramp: flat west, slope tan(38 deg) east.
    0.78 * 8.0 * libm::log(1.0 + libm::exp(ramp))
}

fn drivers(d: Vec3) -> ([f64; 11], Option<usize>) {
    let (_, slope) = canonical_surface_normal(d, R, 38.0, &height);
    ([libm::cos(slope.to_radians()), 600.0 + height(d), 0.0, 11.0, 900.0, 0.4, 0.5, 0.6, 0.0, 0.0, 0.5], None)
}

fn cells_around(level: u8, half: i64) -> Vec<TileId> {
    let c = TileId::from_direction(&TangentWarp, centre(), level);
    let mut v = Vec::new();
    for dy in -half..=half {
        for dx in -half..=half {
            v.push(TileId::new(c.face(), level, (i64::from(c.x()) + dx) as u32, (i64::from(c.y()) + dy) as u32).unwrap());
        }
    }
    v
}

fn place(cells: &[TileId], class: CoverClass, table: &CoverKindTable) -> Vec<PlacementCellResult> {
    let mat = SurfaceMaterialTable::earth();
    cells.iter().map(|&c| place_cell_with(c, class, R, SEED, &mat, table, &drivers, &height, &|_| 0.0, BASELINE_M)).collect()
}

fn patch(res: &[PlacementCellResult]) -> Vec<PatchInstance> {
    let f = LocalFrame::new(centre(), R);
    res.iter().flat_map(|r| r.instances.iter().map(move |i| PatchInstance::new(r.cell, i.clone(), &f))).collect()
}

fn levels() -> (u8, u8) {
    (
        placement_level_for_edge(R, CoverClass::Rock.default_cell_edge_m()),
        placement_level_for_edge(R, CoverClass::GroundCover.default_cell_edge_m()),
    )
}

// spec: X2 (S-Instancing-1), ADR 0145 point 4, IC1
#[test]
fn x2_in_memory_table_is_valid_and_a_barren_preset_places_nothing() {
    let mat = SurfaceMaterialTable::earth();
    assert_eq!(x2_kind_table().refusal(Some(&mat)), None);
    let (lr, lg) = levels();
    let barren = CoverKindTable::barren();
    for (lvl, class) in [(lr, CoverClass::Rock), (lg, CoverClass::GroundCover)] {
        let res = place(&cells_around(lvl, 0), class, &barren);
        assert!(res.iter().all(|r| r.instances.is_empty()), "{class:?}: barren placed cover");
    }
    let (r, g) = place_cell_shared(cells_around(lg, 0)[0], R, SEED, &mat, &barren, &drivers, &height, &|_| 0.0, BASELINE_M);
    assert!(r.is_empty() && g.is_empty());
}

// spec: X2, IC2, CON-14
#[test]
fn x2_two_classes_place_bit_exact_on_1_and_n_threads() {
    let table = x2_kind_table();
    let (lr, lg) = levels();
    for (cells, class) in [(cells_around(lr, 1), CoverClass::Rock), (cells_around(lg, 2), CoverClass::GroundCover)] {
        let one: Vec<u64> = place(&cells, class, &table).iter().flat_map(|r| instance_bits(&r.instances)).collect();
        let chunks: Vec<Vec<TileId>> = cells.chunks(cells.len().div_ceil(4)).map(<[TileId]>::to_vec).collect();
        let many: Vec<u64> = std::thread::scope(|s| {
            let hs: Vec<_> = chunks.iter().map(|ch| s.spawn(|| place(ch, class, &table))).collect();
            hs.into_iter().flat_map(|h| h.join().unwrap()).flat_map(|r| instance_bits(&r.instances)).collect()
        });
        assert!(!one.is_empty(), "{class:?}: nothing placed on the synthetic patch");
        assert_eq!(one, many, "{class:?}: 1 thread and 4 threads differ");
    }
}

// spec: X2 census (grass in rock footprints), D2 options B and D
#[test]
fn x2_footprint_suppression_removes_every_overlap_and_contact_blend_splits_them() {
    let table = x2_kind_table();
    let (lr, lg) = levels();
    let rocks = patch(&place(&cells_around(lr, 1), CoverClass::Rock, &table));
    let grass = patch(&place(&cells_around(lg, 3), CoverClass::GroundCover, &table));
    let b = Buckets::new(&rocks, 4.0);
    let overlaps = grass.iter().filter(|g| deepest_overlap(g, &rocks, &b).is_some()).count();
    assert!(!rocks.is_empty() && !grass.is_empty());
    let kept = suppress_by_footprint(&grass, &rocks);
    assert_eq!(kept.len() + overlaps, grass.len());
    assert!(kept.iter().all(|g| deepest_overlap(g, &rocks, &b).is_none()));
    let (fringe, poke) = contact_blend_split(&grass, &rocks);
    assert_eq!(fringe + poke, overlaps);
}

// spec: X2 census (cell edges), ADR 0145 point 3
#[test]
fn x2_shared_stream_has_no_in_cell_overlap() {
    let mat = SurfaceMaterialTable::earth();
    let table = x2_kind_table();
    let (_, lg) = levels();
    let f = LocalFrame::new(centre(), R);
    let mut total_rocks = 0;
    for c in cells_around(lg, 2) {
        let (r, g) = place_cell_shared(c, R, SEED, &mat, &table, &drivers, &height, &|_| 0.0, BASELINE_M);
        let rp: Vec<PatchInstance> = r.into_iter().map(|i| PatchInstance::new(c, i, &f)).collect();
        let gp: Vec<PatchInstance> = g.into_iter().map(|i| PatchInstance::new(c, i, &f)).collect();
        let b = Buckets::new(&rp, 4.0);
        assert!(gp.iter().all(|x| deepest_overlap(x, &rp, &b).is_none()), "cell {c:?}: in-cell overlap on the shared stream");
        total_rocks += rp.len();
    }
    assert!(total_rocks > 0);
}

// spec: X2 census (cube-face edges), ADR 0145 point 3, IC2
#[test]
fn x2_uniform_suitability_has_equal_density_across_a_cube_face_edge() {
    let mat = SurfaceMaterialTable::earth();
    let table = x2_kind_table();
    let (_, lg) = levels();
    let flat = |_: Vec3| ([1.0, 300.0, 0.0, 12.0, 900.0, 0.4, 0.5, 0.6, 0.0, 0.0, 0.5], None);
    let n = 1u32 << lg;
    // A cell on the face edge at mid-height and one at a cube corner, against the face centre.
    let edge_a = TileId::new(Face(0), lg, n - 1, n / 2).unwrap();
    let corner = TileId::new(Face(0), lg, n - 1, n - 1).unwrap();
    let centre_c = TileId::new(Face(0), lg, n / 2, n / 2).unwrap();
    let density = |c: TileId| {
        let r = place_cell_with(c, CoverClass::GroundCover, R, SEED, &mat, &table, &flat, &|_| 0.0, &|_| 0.0, BASELINE_M);
        r.instances.len() as f64 / r.area_m2
    };
    let (dc, de, dk) = (density(centre_c), density(edge_a), density(corner));
    for (name, d) in [("edge", de), ("corner", dk)] {
        assert!((d / dc - 1.0).abs() < 0.01, "{name}: density {d:.4} vs centre {dc:.4}");
    }
}

// spec: X2 census (no grid, cell edges), ADR 0145 point 3; canon: grids must be invisible
#[test]
fn x2_uniform_suitability_shows_no_cell_grid_and_reports_border_spacing() {
    let mat = SurfaceMaterialTable::earth();
    let table = x2_kind_table();
    let (_, lg) = levels();
    let flat = |_: Vec3| ([1.0, 300.0, 0.0, 12.0, 900.0, 0.4, 0.5, 0.6, 0.0, 0.0, 0.5], None);
    let res: Vec<PlacementCellResult> = cells_around(lg, 3)
        .into_iter()
        .map(|c| place_cell_with(c, CoverClass::GroundCover, R, SEED, &mat, &table, &flat, &|_| 0.0, &|_| 0.0, BASELINE_M))
        .collect();
    let items = patch(&res);
    let edge = libm::sqrt(res[0].area_m2);
    let e = edge_stats(&items, edge, 1.0, &|x, y| x.abs() < 2.0 * edge && y.abs() < 2.0 * edge);
    println!("X2 flat grass: {e:?}");
    assert!((e.strip_over_interior - 1.0).abs() < 0.05, "density step at cell borders: {e:?}");
    assert!(e.uv_chi2_per_dof < 1.5, "in-cell pattern: {e:?}");
}
