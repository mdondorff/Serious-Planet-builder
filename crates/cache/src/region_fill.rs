//! The fill plane of a region bake (S-Erosion-8 E2, GEN-213, ADR 0135 option b): how far each cell of the stored surface `B + L` lies below the spill level of its basin, as 16-bit codes (0.25 m steps).
//!
//! The level of a cell is its minimax spill level over the whole run (GEN-121): the lowest value of the highest height along a path from the cell to an outlet, where the outlets are the cells at or below the
//! sea level and the border of the run where a tile is missing from it. It is computed in the three stages of Barnes et al.'s parallel priority-flood, with no store: [`flood_labelled`] on every tile's core, a
//! [`SpillGraph`] over the tiles' territory edges and the pairs of neighbouring border cells of two tiles ([`border_neighbours`]: a tile edge, a cube edge, a corner), and [`final_level`] again per tile. A basin
//! that crosses a tile edge, a cube edge or the edge between two regions of one run is filled to one level, never cut along the line; a tile that is not in the run is sea (the run's own edge).
//!
//! The depth is `level - z`, zero where no path reaches an outlet (a run without any), and zero on the cells a lake holds (water or bowl; guard 1 of ADR 0135: an underwater bed is never raised to the spill level).
//! Single-threaded kernels in a fixed order and tiles joined by index: the same bits on any thread count (CON-14, CON-30).

use std::collections::{BTreeMap, HashMap};

use planet_core::par::{self, Par};
use planet_generators::bake::face::fill_code;
use planet_generators::bake::fillgeom::border_neighbours;
use planet_generators::bake::spill::{
    final_level, flood_labelled, perimeter_cell, perimeter_index, perimeter_len, SpillGraph, TileFlood, SEA,
};
use planet_generators::bake::tile::{TileGrid, TileId as PassTile};

/// The deepest fill the 16-bit plane holds in metres (65,535 steps of 0.25 m): a deeper pit is refused, not truncated (GEN-213).
pub const MAX_FILL_M: f64 = 65_535.0 / 4.0;

/// A tile's key: `(face, ti, tj)`.
pub type TileKey = (u8, u32, u32);

/// What a run of the fill did, for the report.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FillReport {
    /// Cells with a depth code above 0.
    pub pit_cells: u64,
    /// The deepest depth in metres.
    pub deepest_m: f64,
    /// Cells no path from an outlet reaches (depth 0).
    pub unreached_cells: u64,
    /// Cells of a lake (water or bowl) that stood in a basin and were left unfilled.
    pub lake_cells_kept: u64,
    /// Neighbour pairs dropped because the neighbour is not on its tile's border (0 inside a face).
    pub dropped_pairs: u64,
}

/// One tile's result of stage 3: the codes, the pit cells, the deepest depth, the cells no outlet reaches, the lake cells kept and the first cell deeper than the plane holds.
type Done = (Vec<u16>, u64, f64, u64, u64, Option<(usize, f64)>);

struct Info {
    edges: Vec<(u32, u32, f64)>,
    border_z: Vec<f64>,
    border_seed: Vec<u32>,
}

fn flood_of(t: usize, z: &[f64], sea_level: f64) -> TileFlood {
    let outlet: Vec<bool> = z.iter().map(|&v| v <= sea_level).collect();
    flood_labelled(t, t, z, &outlet)
}

/// The fill codes of every tile of `tiles`: `heights` are the stored surfaces (`t x t`, row-major, metres, finite), `excluded` the cells a lake holds (empty or absent: none). `threads` tiles are flooded at a time.
pub fn fill_planes(
    grid: &TileGrid,
    tiles: &[PassTile],
    heights: &BTreeMap<TileKey, Vec<f64>>,
    excluded: &BTreeMap<TileKey, Vec<bool>>,
    sea_level_m: f64,
    threads: usize,
) -> Result<(BTreeMap<TileKey, Vec<u16>>, FillReport), String> {
    let t = grid.tile;
    let mut order: Vec<PassTile> = tiles.to_vec();
    order.sort_unstable_by_key(|x| (x.face.0, x.ti, x.tj));
    order.dedup();
    for id in &order {
        let h = heights
            .get(&(id.face.0, id.ti, id.tj))
            .ok_or_else(|| format!("no stored surface for tile {}/{}/{}", id.face.0, id.ti, id.tj))?;
        if h.len() != t * t || h.iter().any(|v| !v.is_finite()) {
            return Err(format!("tile {}/{}/{}: its surface is not {t} x {t} finite heights", id.face.0, id.ti, id.tj));
        }
    }
    let index: HashMap<PassTile, usize> = order.iter().enumerate().map(|(k, id)| (*id, k)).collect();
    let par: &dyn Par = &threads.max(1);
    let key_of = |id: &PassTile| (id.face.0, id.ti, id.tj);
    // Stage 1.
    let infos: Vec<Info> = par::map(par, order.len(), &|k| {
        let z = &heights[&key_of(&order[k])];
        let f = flood_of(t, z, sea_level_m);
        let (mut border_z, mut border_seed) = (Vec::with_capacity(perimeter_len(t, t)), Vec::with_capacity(perimeter_len(t, t)));
        for s in 0..perimeter_len(t, t) as u32 {
            let (i, j) = perimeter_cell(t, t, s);
            border_z.push(z[j * t + i]);
            border_seed.push(f.label[j * t + i]);
        }
        Info { edges: f.edges, border_z, border_seed }
    });
    // The graph.
    let mut graph = SpillGraph::new();
    let mut infos = infos;
    let refs: Vec<_> = infos
        .iter_mut()
        .map(|i| {
            let r = graph.add_tile(perimeter_len(t, t), &i.edges);
            i.edges = Vec::new();
            r
        })
        .collect();
    let mut dropped = 0u64;
    for (a, id) in order.iter().enumerate() {
        for ka in 0..perimeter_len(t, t) as u32 {
            let (seed_a, za) = (infos[a].border_seed[ka as usize], infos[a].border_z[ka as usize]);
            let (i, j) = perimeter_cell(t, t, ka);
            for (other, bi, bj) in border_neighbours(grid, *id, i, j) {
                match index.get(&other) {
                    Some(&b) => {
                        let Some(kb) = perimeter_index(t, t, bi, bj) else {
                            dropped += 1;
                            continue;
                        };
                        // Inside a face the relation is symmetric: one edge a pair. Across a cube edge it can be one-sided: every pair is joined.
                        if id.face == other.face && (*id, ka) > (other, kb) {
                            continue;
                        }
                        let (seed_b, zb) = (infos[b].border_seed[kb as usize], infos[b].border_z[kb as usize]);
                        if seed_a == SEA && seed_b == SEA {
                            continue;
                        }
                        graph.connect(refs[a], seed_a, refs[b], seed_b, za.max(zb));
                    }
                    // A tile that is not in the run is sea: the border cell drains there at its own height.
                    None => {
                        if seed_a != SEA {
                            graph.connect(refs[a], seed_a, refs[a], SEA, za);
                        }
                    }
                }
            }
        }
    }
    drop(infos);
    let levels = graph.solve();
    drop(graph);
    // Stage 3.
    let done: Vec<Done> = par::map(par, order.len(), &|k| {
        let key = key_of(&order[k]);
        let z = &heights[&key];
        let f = flood_of(t, z, sea_level_m);
        let level = final_level(&f, &|s| levels.seed(refs[k], s));
        let lake = excluded.get(&key).filter(|v| v.len() == t * t);
        let (mut pits, mut deepest, mut unreached, mut kept) = (0u64, 0.0f64, 0u64, 0u64);
        let mut too_deep: Option<(usize, f64)> = None;
        let codes: Vec<u16> = level
            .iter()
            .zip(z)
            .enumerate()
            .map(|(p, (l, h))| {
                if !l.is_finite() {
                    unreached += 1;
                    return 0;
                }
                let depth = l - h;
                if depth <= 0.0 {
                    return 0;
                }
                if lake.is_some_and(|v| v[p]) {
                    kept += 1;
                    return 0;
                }
                if depth > MAX_FILL_M {
                    too_deep = Some((p, depth));
                    return 0;
                }
                let c = fill_code(depth);
                if c > 0 {
                    pits += 1;
                    deepest = deepest.max(depth);
                }
                c
            })
            .collect();
        (codes, pits, deepest, unreached, kept, too_deep)
    });
    let mut report = FillReport { dropped_pairs: dropped, ..FillReport::default() };
    let mut out = BTreeMap::new();
    for (k, (codes, pits, deepest, unreached, kept, too_deep)) in done.into_iter().enumerate() {
        if let Some((p, depth)) = too_deep {
            let id = &order[k];
            return Err(format!(
                "tile {}/{}/{} cell {p}: the fill is {depth} m, deeper than the plane's 16-bit codes hold ({MAX_FILL_M} m)",
                id.face.0, id.ti, id.tj
            ));
        }
        report.pit_cells += pits;
        report.deepest_m = report.deepest_m.max(deepest);
        report.unreached_cells += unreached;
        report.lake_cells_kept += kept;
        out.insert(key_of(&order[k]), codes);
    }
    Ok((out, report))
}
