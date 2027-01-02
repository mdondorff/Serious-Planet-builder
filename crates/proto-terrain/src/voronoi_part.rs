//! Tile-partitioned incremental Voronoi priority flood (`VoronoiPartCache`) and zero-`O(N)`
//! local routing preview (`local_preview_814`) for Step 8 Part A (814 m editing).
//!
//! # Exactness Guarantee (0 ULP vs `mesh_erosion::voronoi_priority_flood`)
//!
//! `voronoi_priority_flood` (`crates/proto-terrain/src/mesh_erosion.rs`) marks `closed[v] = true`
//! on *first discovery* (push) using an edge-length-dependent slope step
//! `step_eps(u, v) = eps * (dist_m(u, v) / mesh.dx_m).max(0.1)`.
//! Because `step_eps` varies per Voronoi edge (`~0.1..2.5 * eps`), `cz1 < cz2` does not imply
//! `cz1 + step_eps(u1, v) <= cz2 + step_eps(u2, v)`, so `voronoi_priority_flood` is *not* the
//! monotone Dijkstra fixed point and naive GEN-143/Barnes tile-boundary sweeps can produce
//! non-zero bit-diffs inside depressions.
//!
//! To achieve **0-ULP bit-for-bit equivalence** with global `voronoi_priority_flood` while
//! touching only dirty tiles (`O(|S| log |S|)` instead of `O(N log N)`), `VoronoiPartCache`
//! uses **Active-Tile Ghost-Seeded Flooding**:
//!
//! 1. Partition the `w x h` `CompactVoronoi` mesh into `tile_size x tile_size` tiles (default 64).
//!    Because Voronoi edges come from the 5x5 stencil (`OFF24`, `|dx|,|dy| <= 2`), a tile's
//!    border sites are all sites in the tile with at least one Voronoi neighbor in another tile.
//! 2. Detect input-dirty tiles `A` via 128-bit `(z, outlet)` tile hashes (parallel across
//!    `threads`) or directly from an optional `dirty_sites_hint` (`O(|hint|)`).
//! 3. Run the exact `voronoi_priority_flood` pop/push rule restricted to `S = union(A)` plus its
//!    read-only ghost halo `G` (every neighbor `u ∉ S` of a border site of `S`, pre-seeded in
//!    the min-heap at its exact baseline `(filled_base[u], gx(u), gy(u))`). Disconnected
//!    components of `A` are flooded in parallel across `threads`.
//! 4. **Boundary consistency check**: if any boundary site `v ∈ S` (having a neighbor `w ∉ S`)
//!    has `filled_new[v].to_bits() != filled_base[v].to_bits()`, add `tile(w)` to `A` and
//!    re-flood. Once every boundary site of `S` matches `filled_base` in bits, strong induction
//!    on the strict total order `(filled[x], gx(x), gy(x))` (well-founded because
//!    `step_eps >= 0.1 * eps > 0` strictly) guarantees `filled_new(S) ∪ filled_base(V \ S)` is
//!    **0-ULP bit-exact** to global `voronoi_priority_flood` for arbitrary cuts, dams, and
//!    outlet edits — with zero `O(N)` allocations inside the active flood.
//!
//! # Memory Footprint
//! - `filled_base: Vec<f64>` — 8.00 B/pt
//! - `outlet_base: Vec<u8>` (bitpacked) — 0.125 B/pt
//! - Per-tile hashes, rects, and border site lists (`tile_size = 64`) — ~0.30 B/pt
//! - **Total persistent cache: ~8.43 B/pt** (~1.21 GB at 143M points).

use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap};
use std::time::Instant;

use crate::mesh_erosion::voronoi_priority_flood;
use crate::voronoi::{CompactVoronoi, OFF24};

/// Default tile side length (64x64 = 4,096 sites per tile; ~34,912 tiles at 143M points).
pub const DEFAULT_TILE_SIZE: usize = 64;

/// Largest landmass point count at 814 m (Spec v23 §3.8) for scaling projections.
const LANDMASS_143M: f64 = 143_000_000.0;

#[derive(Clone, Copy)]
struct HeapNode {
    z: f64,
    gx: u32,
    gy: u32,
    idx: u32,
}

impl PartialEq for HeapNode {
    fn eq(&self, other: &Self) -> bool {
        self.z.to_bits() == other.z.to_bits() && self.gx == other.gx && self.gy == other.gy
    }
}

impl Eq for HeapNode {}

impl PartialOrd for HeapNode {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for HeapNode {
    fn cmp(&self, other: &Self) -> Ordering {
        // Exact match to `mesh_erosion::HeapNode`: min-heap by `(z, gx, gy)`.
        other
            .z
            .total_cmp(&self.z)
            .then_with(|| other.gx.cmp(&self.gx))
            .then_with(|| other.gy.cmp(&self.gy))
    }
}

/// 128-bit hash (two independent 64-bit mixes) for per-tile `(z, outlet)` memoization.
#[derive(Clone, Copy)]
struct Hash128(u64, u64);

impl Hash128 {
    #[inline]
    fn new() -> Self {
        Self(0xcbf2_9ce4_8422_2325, 0x9e37_79b9_7f4a_7c15)
    }

    #[inline]
    fn word(&mut self, v: u64) {
        self.0 = (self.0 ^ v).wrapping_mul(0x0100_0000_01b3);
        self.1 = (self.1.rotate_left(23) ^ v.wrapping_mul(0xff51_afd7_ed55_8ccd))
            .wrapping_mul(0xc4ce_b9fe_1a85_ec53);
    }

    #[inline]
    fn finish(self) -> (u64, u64) {
        (self.0, self.1)
    }
}

/// Iterates symmetric Voronoi neighbor indices of `idx` without computing `site_frac` or `hypot`.
#[inline]
fn for_each_neighbor_idx(mesh: &CompactVoronoi, idx: usize, mut f: impl FnMut(usize)) {
    let mut mask = mesh.nbr_mask[idx];
    let x = (idx % mesh.w) as isize;
    let y = (idx / mesh.w) as isize;
    let w = mesh.w;
    while mask != 0 {
        let k = mask.trailing_zeros() as usize;
        mask &= mask - 1;
        let (dx, dy) = OFF24[k];
        let nx = (x + dx as isize) as usize;
        let ny = (y + dy as isize) as usize;
        f(ny * w + nx);
    }
}

/// Rectangular tile bounds inside the `w x h` `CompactVoronoi` window.
#[derive(Clone, Copy, Debug)]
pub struct TileRect {
    pub x0: usize,
    pub y0: usize,
    pub w: usize,
    pub h: usize,
}

/// Timing and tile-activity breakdown for a `VoronoiPartCache` flood call.
#[derive(Clone, Debug, Default)]
pub struct PartFloodStats {
    pub total_tiles: usize,
    pub input_dirty_tiles: usize,
    pub active_tiles: usize,
    pub changed_sites: usize,
    pub expand_iters: usize,
    pub parallel_components: usize,
    pub used_global_fallback: bool,
    pub t_hash_s: f64,
    pub t_flood_s: f64,
    pub t_total_s: f64,
}

/// Result of `VoronoiPartCache::flood_incremental` (materializes full `filled: Vec<f64>`).
#[derive(Clone, Debug)]
pub struct IncrementalFloodResult {
    pub filled: Vec<f64>,
    pub dirty_tiles: Vec<bool>,
    pub changed_sites: Vec<usize>,
    pub stats: PartFloodStats,
}

/// Result of `VoronoiPartCache::flood_incremental_sparse` (zero `O(N)` allocations).
#[derive(Clone, Debug)]
pub struct SparseFloodResult {
    pub dirty_tiles: Vec<bool>,
    pub active_tile_ids: Vec<usize>,
    /// Exact `(site_idx, new_filled)` for every site whose `filled` changed in bits vs baseline.
    pub changed_sites: Vec<(usize, f64)>,
    pub stats: PartFloodStats,
}

/// Tile-partitioned memoized Voronoi priority flood cache.
///
/// Stores the baseline `filled` surface (`8 B/pt`), bitpacked `outlet` (`0.125 B/pt`), and
/// per-tile `(z, outlet)` 128-bit hashes + border site lists (`~0.3 B/pt` at `tile_size = 64`).
pub struct VoronoiPartCache {
    w: usize,
    h: usize,
    tile_size: usize,
    tx: usize,
    ty: usize,
    rects: Vec<TileRect>,
    /// For each tile `t`, every site `u ∈ t` that has at least one Voronoi neighbor outside `t`.
    tile_borders: Vec<Vec<u32>>,
    /// Cached 128-bit `(z, outlet)` input hash per tile.
    tile_z_hash: Vec<(u64, u64)>,
    /// Cached baseline filled surface (`len == w * h` once initialized).
    filled_base: Vec<f64>,
    /// Bitpacked baseline outlet flags (`(w * h).div_ceil(8)` bytes).
    outlet_base: Vec<u8>,
    has_baseline: bool,
}

impl VoronoiPartCache {
    /// Creates an empty tile partition for `mesh` (call [`build_baseline`](Self::build_baseline)
    /// or [`from_baseline`](Self::from_baseline) to populate the baseline surface).
    pub fn new(mesh: &CompactVoronoi, tile_size: usize) -> Self {
        let tile_size = tile_size.max(4);
        let w = mesh.w;
        let h = mesh.h;
        let tx = w.div_ceil(tile_size);
        let ty = h.div_ceil(tile_size);
        let num_tiles = tx * ty;

        let mut rects = Vec::with_capacity(num_tiles);
        for by in 0..ty {
            let y0 = by * tile_size;
            let th = tile_size.min(h - y0);
            for bx in 0..tx {
                let x0 = bx * tile_size;
                let tw = tile_size.min(w - x0);
                rects.push(TileRect { x0, y0, w: tw, h: th });
            }
        }

        // Precompute border sites per tile: only sites within 2 cells of a tile edge can have
        // a 5x5 Voronoi neighbor in another tile.
        let mut tile_borders = Vec::with_capacity(num_tiles);
        for (t, &r) in rects.iter().enumerate() {
            let mut borders = Vec::new();
            for ly in 0..r.h {
                let near_y = ly < 2 || ly + 2 >= r.h;
                let y = r.y0 + ly;
                let row = y * w;
                for lx in 0..r.w {
                    if !near_y && lx >= 2 && lx + 2 < r.w {
                        continue;
                    }
                    let u = row + r.x0 + lx;
                    let mut crosses = false;
                    for_each_neighbor_idx(mesh, u, |v| {
                        let vt = ((v / w) / tile_size) * tx + ((v % w) / tile_size);
                        if vt != t {
                            crosses = true;
                        }
                    });
                    if crosses {
                        borders.push(u as u32);
                    }
                }
            }
            tile_borders.push(borders);
        }

        Self {
            w,
            h,
            tile_size,
            tx,
            ty,
            rects,
            tile_borders,
            tile_z_hash: vec![(0, 0); num_tiles],
            filled_base: Vec::new(),
            outlet_base: Vec::new(),
            has_baseline: false,
        }
    }

    /// Builds a `VoronoiPartCache` directly from an already-computed baseline `filled` surface
    /// (avoiding a redundant baseline priority flood).
    pub fn from_baseline(
        mesh: &CompactVoronoi,
        z: &[f64],
        outlet: &[bool],
        filled: Vec<f64>,
        tile_size: usize,
        threads: usize,
    ) -> Self {
        let n = mesh.len();
        assert_eq!(z.len(), n, "z length must match mesh");
        assert_eq!(outlet.len(), n, "outlet length must match mesh");
        assert_eq!(filled.len(), n, "filled length must match mesh");
        let mut cache = Self::new(mesh, tile_size);
        cache.tile_z_hash = cache.hash_all_tiles(z, outlet, threads);
        cache.filled_base = filled;
        cache.outlet_base = pack_bits(outlet);
        cache.has_baseline = true;
        cache
    }

    /// Runs the baseline `voronoi_priority_flood` and populates all tile hashes.
    pub fn build_baseline(
        &mut self,
        mesh: &CompactVoronoi,
        z: &[f64],
        outlet: &[bool],
        eps: f64,
        threads: usize,
    ) -> PartFloodStats {
        let t0 = Instant::now();
        let n = mesh.len();
        assert_eq!(n, self.w * self.h, "mesh dimensions must match cache");
        let tf = Instant::now();
        let (filled, _order) = voronoi_priority_flood(mesh, z, outlet, eps);
        let t_flood_s = tf.elapsed().as_secs_f64();

        let th = Instant::now();
        self.tile_z_hash = self.hash_all_tiles(z, outlet, threads);
        let t_hash_s = th.elapsed().as_secs_f64();

        self.filled_base = filled;
        self.outlet_base = pack_bits(outlet);
        self.has_baseline = true;

        let num_tiles = self.rects.len();
        PartFloodStats {
            total_tiles: num_tiles,
            input_dirty_tiles: num_tiles,
            active_tiles: num_tiles,
            changed_sites: n,
            expand_iters: 1,
            parallel_components: 1,
            used_global_fallback: true,
            t_hash_s,
            t_flood_s,
            t_total_s: t0.elapsed().as_secs_f64(),
        }
    }

    #[inline]
    pub fn has_baseline(&self) -> bool {
        self.has_baseline
    }

    #[inline]
    pub fn tile_size(&self) -> usize {
        self.tile_size
    }

    #[inline]
    pub fn num_tiles(&self) -> usize {
        self.rects.len()
    }

    #[inline]
    pub fn tile_grid_dims(&self) -> (usize, usize) {
        (self.tx, self.ty)
    }

    #[inline]
    pub fn tile_rect(&self, t: usize) -> TileRect {
        self.rects[t]
    }

    #[inline]
    pub fn filled_baseline(&self) -> &[f64] {
        &self.filled_base
    }

    /// Persistent memory footprint of this cache in bytes.
    pub fn mem_bytes(&self) -> usize {
        let borders_bytes: usize = self
            .tile_borders
            .iter()
            .map(|v| v.capacity() * std::mem::size_of::<u32>() + std::mem::size_of::<Vec<u32>>())
            .sum();
        self.filled_base.capacity() * std::mem::size_of::<f64>()
            + self.outlet_base.capacity()
            + self.tile_z_hash.capacity() * std::mem::size_of::<(u64, u64)>()
            + self.rects.capacity() * std::mem::size_of::<TileRect>()
            + borders_bytes
    }

    /// Persistent memory footprint in bytes per mesh site.
    pub fn bytes_per_point(&self) -> f64 {
        let n = self.w * self.h;
        if n == 0 {
            0.0
        } else {
            self.mem_bytes() as f64 / n as f64
        }
    }

    #[inline]
    pub fn tile_of(&self, idx: usize) -> usize {
        let x = idx % self.w;
        let y = idx / self.w;
        (y / self.tile_size) * self.tx + (x / self.tile_size)
    }

    #[inline]
    fn baseline_outlet(&self, idx: usize) -> bool {
        (self.outlet_base[idx >> 3] & (1u8 << (idx & 7))) != 0
    }

    #[inline]
    fn hash_one_tile(&self, r: TileRect, z: &[f64], outlet: &[bool]) -> (u64, u64) {
        let mut h = Hash128::new();
        let w = self.w;
        for y in r.y0..r.y0 + r.h {
            let row = y * w + r.x0;
            for lx in 0..r.w {
                let u = row + lx;
                h.word(z[u].to_bits());
                h.word(u64::from(outlet[u]));
            }
        }
        h.finish()
    }

    fn hash_all_tiles(&self, z: &[f64], outlet: &[bool], threads: usize) -> Vec<(u64, u64)> {
        let num_tiles = self.rects.len();
        let threads = threads.max(1).min(num_tiles.max(1));
        let mut hashes = vec![(0u64, 0u64); num_tiles];
        if threads <= 1 || num_tiles < 16 {
            for (t, &r) in self.rects.iter().enumerate() {
                hashes[t] = self.hash_one_tile(r, z, outlet);
            }
            return hashes;
        }
        let chunk = num_tiles.div_ceil(threads);
        let rects = &self.rects;
        let w = self.w;
        std::thread::scope(|s| {
            for (ci, out_chunk) in hashes.chunks_mut(chunk).enumerate() {
                let start = ci * chunk;
                s.spawn(move || {
                    for (local, slot) in out_chunk.iter_mut().enumerate() {
                        let r = rects[start + local];
                        let mut h = Hash128::new();
                        for y in r.y0..r.y0 + r.h {
                            let row = y * w + r.x0;
                            for lx in 0..r.w {
                                let u = row + lx;
                                h.word(z[u].to_bits());
                                h.word(u64::from(outlet[u]));
                            }
                        }
                        *slot = h.finish();
                    }
                });
            }
        });
        hashes
    }

    /// Detects input-dirty tiles either from `dirty_sites_hint` (`O(|hint|)`) or via parallel
    /// 128-bit tile hashing (`O(N / threads)`). Returns the list of input-dirty tile IDs.
    fn detect_input_dirty(
        &self,
        z: &[f64],
        outlet: &[bool],
        dirty_sites_hint: Option<&[usize]>,
        threads: usize,
    ) -> Vec<usize> {
        let num_tiles = self.rects.len();
        if let Some(hint) = dirty_sites_hint {
            let mut seen = vec![false; num_tiles];
            let mut dirty = Vec::new();
            for &u in hint {
                if u < self.w * self.h {
                    let t = self.tile_of(u);
                    if !seen[t] {
                        seen[t] = true;
                        let h = self.hash_one_tile(self.rects[t], z, outlet);
                        if h != self.tile_z_hash[t] {
                            dirty.push(t);
                        }
                    }
                }
            }
            return dirty;
        }

        let new_hashes = self.hash_all_tiles(z, outlet, threads);
        let mut dirty = Vec::new();
        for t in 0..num_tiles {
            if new_hashes[t] != self.tile_z_hash[t] {
                dirty.push(t);
            }
        }
        dirty
    }

    /// Runs active-tile ghost-seeded priority flood without cloning `filled_base` (zero `O(N)`
    /// allocations when active tiles < 50% of the mesh).
    ///
    /// Produces 0-ULP bit-exact `changed_sites` vs global `voronoi_priority_flood(mesh, z, outlet, eps)`.
    /// Does **not** mutate `self` (leaves the cached baseline intact).
    pub fn flood_incremental_sparse(
        &self,
        mesh: &CompactVoronoi,
        z: &[f64],
        outlet: &[bool],
        dirty_sites_hint: Option<&[usize]>,
        eps: f64,
        threads: usize,
    ) -> SparseFloodResult {
        assert!(self.has_baseline, "VoronoiPartCache baseline must be built before incremental flood");
        let n = mesh.len();
        assert_eq!(n, self.w * self.h, "mesh dimensions must match cache");
        assert_eq!(z.len(), n);
        assert_eq!(outlet.len(), n);

        let t_total = Instant::now();
        let num_tiles = self.rects.len();

        let th = Instant::now();
        let input_dirty = self.detect_input_dirty(z, outlet, dirty_sites_hint, threads);
        let t_hash_s = th.elapsed().as_secs_f64();

        if input_dirty.is_empty() {
            return SparseFloodResult {
                dirty_tiles: vec![false; num_tiles],
                active_tile_ids: Vec::new(),
                changed_sites: Vec::new(),
                stats: PartFloodStats {
                    total_tiles: num_tiles,
                    input_dirty_tiles: 0,
                    active_tiles: 0,
                    changed_sites: 0,
                    expand_iters: 0,
                    parallel_components: 0,
                    used_global_fallback: false,
                    t_hash_s,
                    t_flood_s: 0.0,
                    t_total_s: t_total.elapsed().as_secs_f64(),
                },
            };
        }

        let tf = Instant::now();
        let mut active_flag = vec![false; num_tiles];
        let mut active_list = Vec::with_capacity(input_dirty.len() * 2);
        for &t in &input_dirty {
            if !active_flag[t] {
                active_flag[t] = true;
                active_list.push(t);
            }
        }

        let mut expand_iters = 0usize;
        let mut max_components = 1usize;

        loop {
            expand_iters += 1;

            // If active set exceeds 50% of all tiles, fall back to a single global flood so
            // worst-case time is bounded near 1x global flood.
            if active_list.len() * 2 >= num_tiles && num_tiles > 4 {
                let (filled_global, _) = voronoi_priority_flood(mesh, z, outlet, eps);
                let mut changed_sites = Vec::new();
                let mut dirty_tiles = vec![false; num_tiles];
                for u in 0..n {
                    if filled_global[u].to_bits() != self.filled_base[u].to_bits() {
                        changed_sites.push((u, filled_global[u]));
                        dirty_tiles[self.tile_of(u)] = true;
                    }
                }
                let active_tile_ids: Vec<usize> = (0..num_tiles).filter(|&t| dirty_tiles[t]).collect();
                let t_flood_s = tf.elapsed().as_secs_f64();
                return SparseFloodResult {
                    dirty_tiles,
                    active_tile_ids,
                    changed_sites,
                    stats: PartFloodStats {
                        total_tiles: num_tiles,
                        input_dirty_tiles: input_dirty.len(),
                        active_tiles: num_tiles,
                        changed_sites: 0, // synced below
                        expand_iters,
                        parallel_components: 1,
                        used_global_fallback: true,
                        t_hash_s,
                        t_flood_s,
                        t_total_s: t_total.elapsed().as_secs_f64(),
                    },
                }
                .with_synced_changed_count();
            }

            // Split active tiles into Voronoi-connected components so independent edits flood in parallel.
            let components = self.connected_tile_components(&active_list, &active_flag);
            max_components = max_components.max(components.len());

            let comp_results: Vec<ComponentFloodOut> = if threads > 1 && components.len() > 1 {
                let mut outs: Vec<Option<ComponentFloodOut>> = (0..components.len()).map(|_| None).collect();
                std::thread::scope(|s| {
                    for (comp, out_slot) in components.iter().zip(outs.iter_mut()) {
                        s.spawn(move || {
                            *out_slot = Some(self.flood_one_component(mesh, z, outlet, comp, eps));
                        });
                    }
                });
                outs.into_iter().map(|o| o.unwrap()).collect()
            } else {
                components
                    .iter()
                    .map(|comp| self.flood_one_component(mesh, z, outlet, comp, eps))
                    .collect()
            };

            let mut added_any = false;
            for cr in &comp_results {
                for &nt in &cr.expand_tiles {
                    if !active_flag[nt] {
                        active_flag[nt] = true;
                        active_list.push(nt);
                        added_any = true;
                    }
                }
            }

            if !added_any {
                // Converged! All boundary sites of every active component match `filled_base` in bits.
                let mut changed_sites = Vec::new();
                for cr in comp_results {
                    changed_sites.extend(cr.changed_sites);
                }
                let t_flood_s = tf.elapsed().as_secs_f64();
                let changed_cnt = changed_sites.len();
                return SparseFloodResult {
                    dirty_tiles: active_flag,
                    active_tile_ids: active_list,
                    changed_sites,
                    stats: PartFloodStats {
                        total_tiles: num_tiles,
                        input_dirty_tiles: input_dirty.len(),
                        active_tiles: 0, // synced below
                        changed_sites: changed_cnt,
                        expand_iters,
                        parallel_components: max_components,
                        used_global_fallback: false,
                        t_hash_s,
                        t_flood_s,
                        t_total_s: t_total.elapsed().as_secs_f64(),
                    },
                }
                .with_synced_counts();
            }
        }
    }

    /// Runs active-tile ghost-seeded priority flood and returns the full `filled: Vec<f64>`
    /// (0-ULP bit-exact vs `voronoi_priority_flood`), `dirty_tiles`, and `changed_sites`.
    ///
    /// If `commit` is `true`, updates the cached baseline (`filled_base`, `outlet_base`, and
    /// `tile_z_hash`) to the new state for subsequent incremental calls.
    #[allow(clippy::too_many_arguments)]
    pub fn flood_incremental(
        &mut self,
        mesh: &CompactVoronoi,
        z: &[f64],
        outlet: &[bool],
        dirty_sites_hint: Option<&[usize]>,
        eps: f64,
        threads: usize,
        commit: bool,
    ) -> IncrementalFloodResult {
        if !self.has_baseline {
            let stats = self.build_baseline(mesh, z, outlet, eps, threads);
            let n = mesh.len();
            return IncrementalFloodResult {
                filled: self.filled_base.clone(),
                dirty_tiles: vec![true; self.rects.len()],
                changed_sites: (0..n).collect(),
                stats,
            };
        }

        let sparse = self.flood_incremental_sparse(mesh, z, outlet, dirty_sites_hint, eps, threads);
        let mut filled = self.filled_base.clone();
        let mut changed_indices = Vec::with_capacity(sparse.changed_sites.len());
        for &(u, v) in &sparse.changed_sites {
            filled[u] = v;
            changed_indices.push(u);
        }

        if commit {
            for &(u, v) in &sparse.changed_sites {
                self.filled_base[u] = v;
            }
            for &t in &sparse.active_tile_ids {
                let r = self.rects[t];
                self.tile_z_hash[t] = self.hash_one_tile(r, z, outlet);
                for y in r.y0..r.y0 + r.h {
                    let row = y * self.w + r.x0;
                    for lx in 0..r.w {
                        let u = row + lx;
                        if outlet[u] {
                            self.outlet_base[u >> 3] |= 1u8 << (u & 7);
                        } else {
                            self.outlet_base[u >> 3] &= !(1u8 << (u & 7));
                        }
                    }
                }
            }
        }

        IncrementalFloodResult {
            filled,
            dirty_tiles: sparse.dirty_tiles,
            changed_sites: changed_indices,
            stats: sparse.stats,
        }
    }

    /// Groups active tiles into 8-connected components in tile space (conservative superset of
    /// Voronoi tile adjacency for `tile_size >= 4`, so distinct components share zero Voronoi edges).
    fn connected_tile_components(&self, active_list: &[usize], active_flag: &[bool]) -> Vec<Vec<usize>> {
        let mut visited = vec![false; self.rects.len()];
        let mut components = Vec::new();
        let mut queue = Vec::new();
        for &start in active_list {
            if visited[start] {
                continue;
            }
            visited[start] = true;
            queue.clear();
            queue.push(start);
            let mut head = 0usize;
            while head < queue.len() {
                let t = queue[head];
                head += 1;
                let bx = (t % self.tx) as isize;
                let by = (t / self.tx) as isize;
                for dy in -1isize..=1 {
                    let ny = by + dy;
                    if ny < 0 || ny >= self.ty as isize {
                        continue;
                    }
                    for dx in -1isize..=1 {
                        if dx == 0 && dy == 0 {
                            continue;
                        }
                        let nx = bx + dx;
                        if nx < 0 || nx >= self.tx as isize {
                            continue;
                        }
                        let nt = (ny as usize) * self.tx + (nx as usize);
                        if active_flag[nt] && !visited[nt] {
                            visited[nt] = true;
                            queue.push(nt);
                        }
                    }
                }
            }
            components.push(queue.clone());
        }
        components
    }

    /// Runs the exact ghost-seeded `voronoi_priority_flood` on one connected component of active tiles.
    /// Allocates strictly `O(|comp| * tile_size^2)` scratch — zero `O(N)` allocations.
    fn flood_one_component(
        &self,
        mesh: &CompactVoronoi,
        z: &[f64],
        outlet: &[bool],
        comp_tiles: &[usize],
        eps: f64,
    ) -> ComponentFloodOut {
        let num_tiles = self.rects.len();
        let mut tile_slot = vec![-1i32; num_tiles];
        for (slot, &t) in comp_tiles.iter().enumerate() {
            tile_slot[t] = slot as i32;
        }

        let ts = self.tile_size;
        let tile_cap = ts * ts;
        let local_n = comp_tiles.len() * tile_cap;
        let mut filled_local = vec![0.0f64; local_n];
        let mut closed_local = vec![false; local_n];

        let w = self.w;
        let tx = self.tx;
        let tile_of = |idx: usize| -> usize { ((idx / w) / ts) * tx + ((idx % w) / ts) };
        let local_id = |slot: usize, idx: usize| -> usize {
            let x = idx % w;
            let y = idx / w;
            slot * tile_cap + (y % ts) * ts + (x % ts)
        };

        // 1. Collect deduplicated ghost sites `G` (sites outside `comp_tiles` adjacent to `comp_tiles`).
        let mut ghosts: Vec<u32> = Vec::new();
        for &t in comp_tiles {
            for &b_u32 in &self.tile_borders[t] {
                let b = b_u32 as usize;
                for_each_neighbor_idx(mesh, b, |nbr| {
                    if tile_slot[tile_of(nbr)] < 0 {
                        ghosts.push(nbr as u32);
                    }
                });
            }
        }
        ghosts.sort_unstable();
        ghosts.dedup();

        // 2. Pre-seed min-heap with outlets inside `S` and all ghost sites `G` at `filled_base[g]`.
        let mut heap: BinaryHeap<HeapNode> = BinaryHeap::with_capacity(ghosts.len() + comp_tiles.len() * 16);
        for (slot, &t) in comp_tiles.iter().enumerate() {
            let r = self.rects[t];
            for y in r.y0..r.y0 + r.h {
                let row = y * w + r.x0;
                for lx in 0..r.w {
                    let u = row + lx;
                    if outlet[u] {
                        let lid = slot * tile_cap + (y % ts) * ts + ((r.x0 + lx) % ts);
                        filled_local[lid] = z[u];
                        closed_local[lid] = true;
                        heap.push(HeapNode {
                            z: z[u],
                            gx: (mesh.i0 + r.x0 + lx) as u32,
                            gy: (mesh.j0 + y) as u32,
                            idx: u as u32,
                        });
                    }
                }
            }
        }
        for &g_u32 in &ghosts {
            let g = g_u32 as usize;
            heap.push(HeapNode {
                z: self.filled_base[g],
                gx: (mesh.i0 + g % w) as u32,
                gy: (mesh.j0 + g / w) as u32,
                idx: g_u32,
            });
        }

        // 3. Exact `voronoi_priority_flood` pop/push loop restricted to `S`.
        while let Some(HeapNode { z: cz, idx, .. }) = heap.pop() {
            let u = idx as usize;
            mesh.for_each_neighbor(u, |v, dist_m| {
                let sl = tile_slot[tile_of(v)];
                if sl >= 0 {
                    let lid = local_id(sl as usize, v);
                    if !closed_local[lid] {
                        closed_local[lid] = true;
                        let step_eps = eps * (dist_m / mesh.dx_m).max(0.1);
                        let nz = z[v].max(cz + step_eps);
                        filled_local[lid] = nz;
                        heap.push(HeapNode {
                            z: nz,
                            gx: (mesh.i0 + v % w) as u32,
                            gy: (mesh.j0 + v / w) as u32,
                            idx: v as u32,
                        });
                    }
                }
            });
        }

        // 4. Boundary consistency check: if any boundary site `v ∈ S` with an external neighbor `nbr ∉ S`
        //    has `filled_new[v] != filled_base[v]` in bits, expand into `tile(nbr)`.
        let mut expand_tiles = Vec::new();
        for (slot, &t) in comp_tiles.iter().enumerate() {
            for &b_u32 in &self.tile_borders[t] {
                let b = b_u32 as usize;
                let lid = local_id(slot, b);
                if filled_local[lid].to_bits() != self.filled_base[b].to_bits() {
                    for_each_neighbor_idx(mesh, b, |nbr| {
                        let nt = tile_of(nbr);
                        if tile_slot[nt] < 0 {
                            expand_tiles.push(nt);
                        }
                    });
                }
            }
        }
        if !expand_tiles.is_empty() {
            expand_tiles.sort_unstable();
            expand_tiles.dedup();
            return ComponentFloodOut {
                expand_tiles,
                changed_sites: Vec::new(),
            };
        }

        // 5. Converged on this component: collect exact `(site_idx, new_filled)` deltas.
        let mut changed_sites = Vec::new();
        for (slot, &t) in comp_tiles.iter().enumerate() {
            let r = self.rects[t];
            for y in r.y0..r.y0 + r.h {
                let row = y * w + r.x0;
                for lx in 0..r.w {
                    let u = row + lx;
                    let lid = slot * tile_cap + (y % ts) * ts + ((r.x0 + lx) % ts);
                    let nv = filled_local[lid];
                    if nv.to_bits() != self.filled_base[u].to_bits() {
                        changed_sites.push((u, nv));
                    }
                }
            }
        }

        ComponentFloodOut {
            expand_tiles: Vec::new(),
            changed_sites,
        }
    }
}

struct ComponentFloodOut {
    expand_tiles: Vec<usize>,
    changed_sites: Vec<(usize, f64)>,
}

impl SparseFloodResult {
    fn with_synced_counts(mut self) -> Self {
        self.stats.active_tiles = self.active_tile_ids.len();
        self.stats.changed_sites = self.changed_sites.len();
        self
    }

    fn with_synced_changed_count(mut self) -> Self {
        self.stats.changed_sites = self.changed_sites.len();
        self
    }
}

fn pack_bits(flags: &[bool]) -> Vec<u8> {
    let mut out = vec![0u8; flags.len().div_ceil(8)];
    for (i, &b) in flags.iter().enumerate() {
        if b {
            out[i >> 3] |= 1u8 << (i & 7);
        }
    }
    out
}

/// Sorts a subset of site indices in exact ascending `(filled[u], gx(u), gy(u))` order
/// (matching the pop order of `voronoi_priority_flood`).
pub fn sort_sites_by_filled(mesh: &CompactVoronoi, filled: &[f64], sites: &[usize]) -> Vec<u32> {
    let w = mesh.w;
    let i0 = mesh.i0;
    let j0 = mesh.j0;
    let mut order: Vec<u32> = sites.iter().map(|&u| u as u32).collect();
    order.sort_unstable_by(|&a, &b| {
        let au = a as usize;
        let bu = b as usize;
        filled[au]
            .total_cmp(&filled[bu])
            .then_with(|| (i0 + au % w).cmp(&(i0 + bu % w)))
            .then_with(|| (j0 + au / w).cmp(&(j0 + bu / w)))
    });
    order
}

/// Builds the full global `order: Vec<u32>` of all `mesh.len()` sites sorted in ascending
/// `(filled[u], gx(u), gy(u))` order (compatible with `voronoi_priority_flood`'s `order`).
/// Parallelizes sorting across `threads` via chunked sort + k-way merge when `threads > 1`.
pub fn build_full_order(mesh: &CompactVoronoi, filled: &[f64], threads: usize) -> Vec<u32> {
    let n = mesh.len();
    assert_eq!(filled.len(), n);
    let w = mesh.w;
    let i0 = mesh.i0;
    let j0 = mesh.j0;
    let cmp_idx = |a: u32, b: u32| -> Ordering {
        let au = a as usize;
        let bu = b as usize;
        filled[au]
            .total_cmp(&filled[bu])
            .then_with(|| (i0 + au % w).cmp(&(i0 + bu % w)))
            .then_with(|| (j0 + au / w).cmp(&(j0 + bu / w)))
    };

    let threads = threads.max(1);
    if threads <= 1 || n < 32_768 {
        let mut order: Vec<u32> = (0..n as u32).collect();
        order.sort_unstable_by(|&a, &b| cmp_idx(a, b));
        return order;
    }

    let chunk_size = n.div_ceil(threads);
    let mut chunks: Vec<Vec<u32>> = (0..threads)
        .filter_map(|t| {
            let s = t * chunk_size;
            let e = (s + chunk_size).min(n);
            (s < e).then(|| (s as u32..e as u32).collect())
        })
        .collect();

    std::thread::scope(|s| {
        for c in &mut chunks {
            s.spawn(move || {
                c.sort_unstable_by(|&a, &b| cmp_idx(a, b));
            });
        }
    });

    // Pairwise bottom-up merge into a single sorted Vec<u32>.
    while chunks.len() > 1 {
        let mut next = Vec::with_capacity(chunks.len().div_ceil(2));
        let mut iter = chunks.into_iter();
        while let Some(a) = iter.next() {
            if let Some(b) = iter.next() {
                let mut merged = Vec::with_capacity(a.len() + b.len());
                let (mut ia, mut ib) = (0usize, 0usize);
                while ia < a.len() && ib < b.len() {
                    if cmp_idx(a[ia], b[ib]) != Ordering::Greater {
                        merged.push(a[ia]);
                        ia += 1;
                    } else {
                        merged.push(b[ib]);
                        ib += 1;
                    }
                }
                merged.extend_from_slice(&a[ia..]);
                merged.extend_from_slice(&b[ib..]);
                next.push(merged);
            } else {
                next.push(a);
            }
        }
        chunks = next;
    }
    chunks.pop().unwrap_or_default()
}

/// Computes steepest-descent single receiver for one site `u` (exact match to
/// `voronoi_steepest_receiver` + `steepest_recv_with_forced`).
#[inline]
fn steepest_recv_site(
    mesh: &CompactVoronoi,
    filled: &[f64],
    outlet: &[bool],
    forced_recv: &[i32],
    u: usize,
) -> i32 {
    if outlet[u] {
        return -1;
    }
    let fr = forced_recv[u];
    if fr >= 0 {
        return fr;
    }
    let fu = filled[u];
    let mut best_slope = 0.0f64;
    let mut best_v = -1i32;
    mesh.for_each_neighbor(u, |v, dist_m| {
        let df = fu - filled[v];
        if df > 0.0 {
            let s = df / dist_m;
            if s > best_slope {
                best_slope = s;
                best_v = v as i32;
            }
        }
    });
    best_v
}

/// Detailed timing, river-diff, and 143M scaling report from [`local_preview_814`].
#[derive(Clone, Debug)]
pub struct LocalPreviewReport {
    pub t_hash_s: f64,
    pub t_flood_s: f64,
    pub t_recv_s: f64,
    pub t_accum_s: f64,
    pub t_diff_s: f64,
    pub total_wall_s: f64,
    pub total_tiles: usize,
    pub dirty_tiles: usize,
    pub flood_iters: usize,
    pub used_global_fallback: bool,
    pub changed_filled_sites: usize,
    pub rewired_recv_sites: usize,
    pub changed_area_sites: usize,
    pub river_pts_gained: usize,
    pub river_pts_lost: usize,
    pub max_area_gain_km2: f64,
    pub max_area_loss_km2: f64,
    /// Physically grounded 143M scaling: local flood & recv are `O(1)` in `N`, river spine
    /// accumulation & diff scale as `sqrt(143M / N)`, and tile hashing scales as `143M / N`
    /// only when `dirty_sites_hint` is `None`.
    pub scaled_143m_local_s: f64,
    /// Conservative linear scaling (`total_wall_s * 143M / N`) for upper-bound comparison.
    pub scaled_143m_linear_s: f64,
    /// Sparse overlay of `(site_idx -> new_geo_area_m2)` for every site whose `geo_area` changed.
    pub area_overlay: HashMap<usize, f64>,
    /// Sparse overlay of `(site_idx -> new_recv)` for every site whose `recv` changed.
    pub recv_overlay: HashMap<usize, i32>,
}

/// Zero-`O(N)` incremental routing preview (Step 8 Part A Item A.7, Rule 42):
///
/// 1. Uses `cache` to run active-tile ghost-seeded priority flood ONLY on dirty tiles +
///    boundary-expanded tiles (`O(|S| log |S|)`, 0 ULP bit-exact to `voronoi_priority_flood`).
/// 2. Temporarily patches `cache.filled_base` in-place (with an `O(|changed|)` undo log,
///    restoring `cache` before returning — zero `O(N)` clone of `filled`).
/// 3. Recomputes `recv` ONLY at sites whose `filled`, neighbor `filled`, `outlet`, or
///    `forced_recv` changed (`O(|changed|)`).
/// 4. Updates `geo_area` incrementally via exact dynamic-forest subtree detach/attach along
///    rewired edges + downstream river spines (sorted downstream-first for detach and
///    upstream-first for attach so each mainstem river is walked at most ONCE!).
/// 5. Computes river gain/loss metrics (`>= 200 km^2`, `|da| > 20 km^2`) strictly over
///    `area_overlay` (zero `O(N)` scan over clean tiles!).
///
/// Note: if `dirty_sites_hint` is `Some(sites)`, include any site whose `z`, `outlet`, or
/// `forced_recv` was modified by the edit.
#[allow(clippy::too_many_arguments)]
pub fn local_preview_814(
    cache: &mut VoronoiPartCache,
    mesh: &CompactVoronoi,
    z_edited: &[f64],
    outlet: &[bool],
    forced_recv: &[i32],
    base_recv: &[i32],
    base_geo_area: &[f64],
    dirty_sites_hint: Option<&[usize]>,
    eps: f64,
    threads: usize,
) -> LocalPreviewReport {
    let t_total = Instant::now();
    let n = mesh.len();
    assert_eq!(z_edited.len(), n);
    assert_eq!(outlet.len(), n);
    assert_eq!(forced_recv.len(), n);
    assert_eq!(base_recv.len(), n);
    assert_eq!(base_geo_area.len(), n);
    assert!(cache.has_baseline(), "VoronoiPartCache baseline must be built before local_preview_814");

    // 1. Sparse active-tile ghost-seeded flood (0 ULP exact, zero O(N) clone)
    let sparse = cache.flood_incremental_sparse(mesh, z_edited, outlet, dirty_sites_hint, eps, threads);
    let t_hash_s = sparse.stats.t_hash_s;
    let t_flood_s = sparse.stats.t_flood_s;

    // Temporarily patch `cache.filled_base` in-place while recording an O(|changed|) undo log.
    let mut undo_filled: Vec<(usize, f64)> = Vec::with_capacity(sparse.changed_sites.len());
    for &(u, new_f) in &sparse.changed_sites {
        undo_filled.push((u, cache.filled_base[u]));
        cache.filled_base[u] = new_f;
    }

    // 2. Recompute `recv` ONLY at candidate sites (changed filled + their Voronoi 1-ring + hint).
    let t_recv = Instant::now();
    let mut recv_cands: Vec<usize> = Vec::with_capacity(sparse.changed_sites.len() * 7 + 64);
    for &(u, _) in &sparse.changed_sites {
        recv_cands.push(u);
        for_each_neighbor_idx(mesh, u, |v| {
            recv_cands.push(v);
        });
    }
    if let Some(hint) = dirty_sites_hint {
        for &u in hint {
            if u < n {
                recv_cands.push(u);
                for_each_neighbor_idx(mesh, u, |v| {
                    recv_cands.push(v);
                });
            }
        }
    } else {
        // Without a hint, any site in an active tile might also have a newly forced receiver.
        for &t in &sparse.active_tile_ids {
            let r = cache.tile_rect(t);
            for y in r.y0..r.y0 + r.h {
                let row = y * mesh.w + r.x0;
                for lx in 0..r.w {
                    let u = row + lx;
                    if forced_recv[u] >= 0 {
                        recv_cands.push(u);
                    }
                }
            }
        }
    }
    recv_cands.sort_unstable();
    recv_cands.dedup();

    // Canonical `(filled, gx, gy)` ordering helper matching `voronoi_priority_flood`'s `order`.
    // In global `order.iter().rev()` accumulation, an edge `u -> v` propagates downstream past `v`
    // iff `u` precedes `v` in reverse order, i.e. `(filled[u], gx(u), gy(u)) > (filled[v], gx(v), gy(v))`.
    // Uphill `forced_recv` edges (`u -> v` with `key(u) < key(v)`) cannot propagate past `v` (and
    // can form cycles with steepest descent!), so they are applied as 1-hop deferred additions after
    // the strictly acyclic propagating forest finishes — guaranteeing zero cycles and exact equivalence.
    let w_mesh = mesh.w;
    let i0 = mesh.i0;
    let j0 = mesh.j0;
    let is_strictly_downhill = |f_u: f64, u: usize, f_v: f64, v: usize| -> bool {
        f_u.total_cmp(&f_v)
            .then_with(|| (i0 + u % w_mesh).cmp(&(i0 + v % w_mesh)))
            .then_with(|| (j0 + u / w_mesh).cmp(&(j0 + v / w_mesh)))
            == Ordering::Greater
    };

    // Record `(u, old_r, prop_new_r, old_filled_u, new_filled_u)` for every site whose propagating
    // receiver changed, plus `deferred_uphill` for uphill `forced_recv` edges and `final_recv_overlay`.
    let mut rewired_prop: Vec<(usize, i32, i32, f64, f64)> = Vec::new();
    let mut deferred_uphill: Vec<(usize, usize)> = Vec::new();
    let mut final_recv_overlay: HashMap<usize, i32> = HashMap::new();
    let mut outlet_flipped: Vec<(usize, f64)> = Vec::new();
    let mut old_filled_map: HashMap<usize, f64> = HashMap::with_capacity(undo_filled.len());
    for &(u, old_f) in &undo_filled {
        old_filled_map.insert(u, old_f);
    }

    for &u in &recv_cands {
        let new_r = steepest_recv_site(mesh, &cache.filled_base, outlet, forced_recv, u);
        let old_r = base_recv[u];
        let new_f = cache.filled_base[u];
        let old_f = old_filled_map.get(&u).copied().unwrap_or(new_f);
        if new_r != old_r {
            final_recv_overlay.insert(u, new_r);
        }
        let prop_new_r = if new_r >= 0
            && is_strictly_downhill(new_f, u, cache.filled_base[new_r as usize], new_r as usize)
        {
            new_r
        } else {
            if new_r >= 0 {
                deferred_uphill.push((u, new_r as usize));
            }
            -1
        };
        if prop_new_r != old_r {
            rewired_prop.push((u, old_r, prop_new_r, old_f, new_f));
        }
        let old_out = cache.baseline_outlet(u);
        if outlet[u] != old_out {
            let new_self = if outlet[u] { 0.0 } else { mesh.poly_area_m2(u) };
            let old_self = if old_out { 0.0 } else { mesh.poly_area_m2(u) };
            let da = new_self - old_self;
            if da != 0.0 {
                outlet_flipped.push((u, da));
            }
        }
    }
    let t_recv_s = t_recv.elapsed().as_secs_f64();

    // Restore `cache.filled_base` immediately so the cache remains unmutated.
    for &(u, old_f) in &undo_filled {
        cache.filled_base[u] = old_f;
    }

    // 3. Exact incremental `geo_area` update along the strictly acyclic propagating forest +
    //    1-hop deferred uphill `forced_recv` additions (0 cycles, matches `order.iter().rev()`).
    let t_accum = Instant::now();
    let mut area_overlay: HashMap<usize, f64> = HashMap::with_capacity(rewired_prop.len() * 4 + 256);
    let mut prop_recv_overlay: HashMap<usize, i32> = HashMap::with_capacity(rewired_prop.len() * 2);

    let get_area = |u: usize, overlay: &HashMap<usize, f64>| -> f64 {
        overlay.get(&u).copied().unwrap_or(base_geo_area[u])
    };
    let get_recv = |u: usize, overlay: &HashMap<usize, i32>| -> i32 {
        overlay.get(&u).copied().unwrap_or(base_recv[u])
    };

    // Step A: Detach all old edges sorted by `old_filled` ASCENDING (downstream first), so
    // downstream mainstems are detached before upstream nodes and walked at most ONCE.
    rewired_prop.sort_unstable_by(|a, b| a.3.total_cmp(&b.3).then_with(|| a.0.cmp(&b.0)));
    for &(u, old_r, _new_r, _, _) in &rewired_prop {
        let a_u = get_area(u, &area_overlay);
        prop_recv_overlay.insert(u, -1);
        let mut cur = old_r;
        let mut steps = 0usize;
        while cur >= 0 && steps < n {
            let c = cur as usize;
            let entry = area_overlay.entry(c).or_insert_with(|| base_geo_area[c]);
            *entry -= a_u;
            cur = get_recv(c, &prop_recv_overlay);
            steps += 1;
        }
    }

    // Step B: Apply any self-area delta from outlet flag flips (rare, usually empty).
    for &(u, da) in &outlet_flipped {
        let mut cur = u as i32;
        let mut steps = 0usize;
        while cur >= 0 && steps < n {
            let c = cur as usize;
            let entry = area_overlay.entry(c).or_insert_with(|| base_geo_area[c]);
            *entry += da;
            cur = get_recv(c, &prop_recv_overlay);
            steps += 1;
        }
    }

    // Step C: Attach all strictly downhill new edges sorted by `new_filled` DESCENDING
    // (upstream first). Guaranteed 100% acyclic because every edge decreases `(filled, gx, gy)`.
    rewired_prop.sort_unstable_by(|a, b| b.4.total_cmp(&a.4).then_with(|| a.0.cmp(&b.0)));
    for &(u, _old_r, prop_new_r, _, _) in &rewired_prop {
        let a_u = get_area(u, &area_overlay);
        prop_recv_overlay.insert(u, prop_new_r);
        let mut cur = prop_new_r;
        let mut steps = 0usize;
        while cur >= 0 && steps < n {
            let c = cur as usize;
            let entry = area_overlay.entry(c).or_insert_with(|| base_geo_area[c]);
            *entry += a_u;
            cur = get_recv(c, &prop_recv_overlay);
            steps += 1;
        }
    }

    // Step D: Apply 1-hop deferred uphill `forced_recv` additions. Snapshot propagating areas first
    // so chains of uphill edges match `order.iter().rev()` identically (no multi-hop leakage).
    if !deferred_uphill.is_empty() {
        let uphill_deltas: Vec<(usize, f64)> = deferred_uphill
            .iter()
            .map(|&(u, up_r)| (up_r, get_area(u, &area_overlay)))
            .collect();
        for (up_r, a_u) in uphill_deltas {
            let entry = area_overlay.entry(up_r).or_insert_with(|| base_geo_area[up_r]);
            *entry += a_u;
        }
    }
    let t_accum_s = t_accum.elapsed().as_secs_f64();

    // 4. River gain/loss diff strictly over `area_overlay` (zero O(N) scan!).
    let t_diff = Instant::now();
    let mut river_pts_gained = 0usize;
    let mut river_pts_lost = 0usize;
    let mut max_area_gain_km2 = 0.0f64;
    let mut max_area_loss_km2 = 0.0f64;
    for (&u, &new_a) in &area_overlay {
        let a0 = base_geo_area[u] * 1.0e-6;
        let a1 = new_a * 1.0e-6;
        if a0 >= 200.0 || a1 >= 200.0 {
            let da = a1 - a0;
            if da > 20.0 {
                river_pts_gained += 1;
                if da > max_area_gain_km2 {
                    max_area_gain_km2 = da;
                }
            } else if da < -20.0 {
                river_pts_lost += 1;
                if -da > max_area_loss_km2 {
                    max_area_loss_km2 = -da;
                }
            }
        }
    }
    let t_diff_s = t_diff.elapsed().as_secs_f64();
    let total_wall_s = t_total.elapsed().as_secs_f64();

    let ratio = LANDMASS_143M / n.max(1) as f64;
    let sqrt_ratio = ratio.sqrt();
    let hash_scale = if dirty_sites_hint.is_some() { 1.0 } else { ratio };
    let scaled_143m_local_s =
        t_hash_s * hash_scale + t_flood_s + t_recv_s + (t_accum_s + t_diff_s) * sqrt_ratio;
    let scaled_143m_linear_s = total_wall_s * ratio;

    LocalPreviewReport {
        t_hash_s,
        t_flood_s,
        t_recv_s,
        t_accum_s,
        t_diff_s,
        total_wall_s,
        total_tiles: sparse.stats.total_tiles,
        dirty_tiles: sparse.stats.active_tiles,
        flood_iters: sparse.stats.expand_iters,
        used_global_fallback: sparse.stats.used_global_fallback,
        changed_filled_sites: sparse.changed_sites.len(),
        rewired_recv_sites: final_recv_overlay.len(),
        changed_area_sites: area_overlay.len(),
        river_pts_gained,
        river_pts_lost,
        max_area_gain_km2,
        max_area_loss_km2,
        scaled_143m_local_s,
        scaled_143m_linear_s,
        area_overlay,
        recv_overlay: final_recv_overlay,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh_erosion::voronoi_steepest_receiver;

    fn make_test_mesh(w: usize, h: usize) -> (CompactVoronoi, Vec<f64>, Vec<bool>) {
        let mesh = CompactVoronoi::build(42, 0, 0x0814_0001, 4096, 814.0, 100, 100, w, h, 2);
        let n = mesh.len();
        let mut z = vec![0.0f64; n];
        let mut outlet = vec![false; n];
        for y in 0..h {
            for x in 0..w {
                let u = y * w + x;
                if x == 0 || y == 0 || x + 1 == w || y + 1 == h {
                    outlet[u] = true;
                    z[u] = 0.0;
                } else {
                    let fx = x as f64 / w as f64;
                    let fy = y as f64 / h as f64;
                    // Twin ridges + interior depression to exercise pits and divides
                    let dome = 400.0 * (1.0 - ((fx - 0.5).powi(2) + (fy - 0.5).powi(2)) * 2.0).max(0.0);
                    let pit = -120.0 * (-((fx - 0.35).powi(2) + (fy - 0.4).powi(2)) * 90.0).exp();
                    let ridge = 80.0 * ((fx * 9.0).sin() * (fy * 7.0).cos());
                    z[u] = (50.0 + dome + pit + ridge).max(1.0);
                }
            }
        }
        (mesh, z, outlet)
    }

    #[test]
    fn incremental_flood_is_bit_exact_for_cut_and_dam() {
        let (w, h) = (48, 48);
        let eps = 1.0e-3;
        let (mesh, z_base, outlet) = make_test_mesh(w, h);
        let (filled_base, order_base) = voronoi_priority_flood(&mesh, &z_base, &outlet, eps);
        let mut cache = VoronoiPartCache::from_baseline(&mesh, &z_base, &outlet, filled_base.clone(), 12, 2);

        // 0. Order helpers match global `order_base`
        let full_ord = build_full_order(&mesh, &filled_base, 2);
        assert_eq!(full_ord, order_base, "build_full_order must match voronoi_priority_flood order");

        // 1. Cut edit (DrawRiver-style lowering across a tile boundary)
        let mut z_cut = z_base.clone();
        let mut cut_sites = Vec::new();
        for x in 10..26 {
            let u = 20 * w + x;
            z_cut[u] = (z_cut[u] - 180.0).max(2.0);
            cut_sites.push(u);
        }
        let (ref_cut, _) = voronoi_priority_flood(&mesh, &z_cut, &outlet, eps);
        let inc_cut = cache.flood_incremental(&mesh, &z_cut, &outlet, Some(&cut_sites), eps, 2, false);
        for u in 0..mesh.len() {
            assert_eq!(
                inc_cut.filled[u].to_bits(),
                ref_cut[u].to_bits(),
                "cut bit-diff at site {u}: inc={} ref={}",
                inc_cut.filled[u],
                ref_cut[u]
            );
        }

        // 2. Dam edit (BlockOutlet-style raise forcing upstream expansion across tiles)
        let mut z_dam = z_base.clone();
        let mut dam_sites = Vec::new();
        for y in 16..24 {
            let u = y * w + 18;
            z_dam[u] += 220.0;
            dam_sites.push(u);
        }
        let (ref_dam, _) = voronoi_priority_flood(&mesh, &z_dam, &outlet, eps);
        let inc_dam_hint = cache.flood_incremental(&mesh, &z_dam, &outlet, Some(&dam_sites), eps, 2, false);
        let inc_dam = cache.flood_incremental(&mesh, &z_dam, &outlet, None, eps, 2, false);
        for u in 0..mesh.len() {
            assert_eq!(inc_dam_hint.filled[u].to_bits(), ref_dam[u].to_bits(), "dam(hint) bit-diff at {u}");
            assert_eq!(
                inc_dam.filled[u].to_bits(),
                ref_dam[u].to_bits(),
                "dam bit-diff at site {u}: inc={} ref={}",
                inc_dam.filled[u],
                ref_dam[u]
            );
        }

        // 3. Combined disconnected edits (parallel components)
        let mut z_both = z_base.clone();
        for x in 4..10 {
            z_both[6 * w + x] = (z_both[6 * w + x] - 150.0).max(2.0);
        }
        for y in 36..42 {
            z_both[y * w + 38] += 200.0;
        }
        let (ref_both, _) = voronoi_priority_flood(&mesh, &z_both, &outlet, eps);
        let inc_both = cache.flood_incremental(&mesh, &z_both, &outlet, None, eps, 4, false);
        for u in 0..mesh.len() {
            assert_eq!(inc_both.filled[u].to_bits(), ref_both[u].to_bits(), "both bit-diff at {u}");
        }
    }

    #[test]
    fn local_preview_matches_global_recv_and_geo_area() {
        let (w, h) = (48, 48);
        let eps = 1.0e-3;
        let (mesh, z_base, outlet) = make_test_mesh(w, h);
        let n = mesh.len();
        let (filled_base, order_base) = voronoi_priority_flood(&mesh, &z_base, &outlet, eps);
        let base_recv = voronoi_steepest_receiver(&mesh, &filled_base, &outlet);
        let mut base_area = vec![0.0f64; n];
        for i in 0..n {
            if !outlet[i] {
                base_area[i] = mesh.poly_area_m2(i);
            }
        }
        for &u32_id in order_base.iter().rev() {
            let u = u32_id as usize;
            if !outlet[u] && base_recv[u] >= 0 {
                base_area[base_recv[u] as usize] += base_area[u];
            }
        }

        let mut cache = VoronoiPartCache::from_baseline(&mesh, &z_base, &outlet, filled_base, 12, 2);

        // 1. Cut a genuinely descending DrawRiver-style trench from the center dome (x=24) toward
        //    the lower flank (x=6), matching `DrawRiver` (strictly descending in `filled`).
        let mut z_ed = z_base.clone();
        let mut forced = vec![-1i32; n];
        let mut hint = Vec::new();
        let z_end = z_base[22 * w + 6];
        let z_start = z_base[22 * w + 24].max(z_end + 40.0);
        for step in 0..=18usize {
            let x = 24 - step;
            let u = 22 * w + x;
            let t = step as f64 / 18.0;
            let bed = z_start + t * (z_end - z_start);
            z_ed[u] = z_ed[u].min(bed);
            if step < 18 {
                forced[u] = (22 * w + x - 1) as i32;
            }
            hint.push(u);
        }

        // Global reference
        let (ref_filled, ref_order) = voronoi_priority_flood(&mesh, &z_ed, &outlet, eps);
        let mut ref_recv = voronoi_steepest_receiver(&mesh, &ref_filled, &outlet);
        for (u, &fr) in forced.iter().enumerate() {
            if fr >= 0 && !outlet[u] {
                assert!(ref_filled[u] > ref_filled[fr as usize], "test trench must descend in filled");
                ref_recv[u] = fr;
            }
        }
        let mut ref_area = vec![0.0f64; n];
        for i in 0..n {
            if !outlet[i] {
                ref_area[i] = mesh.poly_area_m2(i);
            }
        }
        for &u32_id in ref_order.iter().rev() {
            let u = u32_id as usize;
            if !outlet[u] && ref_recv[u] >= 0 {
                ref_area[ref_recv[u] as usize] += ref_area[u];
            }
        }

        let rep = local_preview_814(
            &mut cache,
            &mesh,
            &z_ed,
            &outlet,
            &forced,
            &base_recv,
            &base_area,
            Some(&hint),
            eps,
            2,
        );

        for u in 0..n {
            let got_r = rep.recv_overlay.get(&u).copied().unwrap_or(base_recv[u]);
            assert_eq!(got_r, ref_recv[u], "cut recv mismatch at {u}");
            let got_a = rep.area_overlay.get(&u).copied().unwrap_or(base_area[u]);
            let rel_err = (got_a - ref_area[u]).abs() / ref_area[u].max(1.0);
            assert!(rel_err < 1.0e-11, "cut geo_area mismatch at {u}: got={got_a} ref={}", ref_area[u]);
        }

        // 2. Also verify a dam (`BlockOutlet`) edit with `dirty_sites_hint = None`
        let mut z_dam = z_base.clone();
        let no_forced = vec![-1i32; n];
        for y in 16..24 {
            z_dam[y * w + 18] += 220.0;
        }
        let (ref_filled_d, ref_order_d) = voronoi_priority_flood(&mesh, &z_dam, &outlet, eps);
        let ref_recv_d = voronoi_steepest_receiver(&mesh, &ref_filled_d, &outlet);
        let mut ref_area_d = vec![0.0f64; n];
        for i in 0..n {
            if !outlet[i] {
                ref_area_d[i] = mesh.poly_area_m2(i);
            }
        }
        for &u32_id in ref_order_d.iter().rev() {
            let u = u32_id as usize;
            if !outlet[u] && ref_recv_d[u] >= 0 {
                ref_area_d[ref_recv_d[u] as usize] += ref_area_d[u];
            }
        }
        let rep_d = local_preview_814(
            &mut cache,
            &mesh,
            &z_dam,
            &outlet,
            &no_forced,
            &base_recv,
            &base_area,
            None,
            eps,
            2,
        );
        for u in 0..n {
            let got_r = rep_d.recv_overlay.get(&u).copied().unwrap_or(base_recv[u]);
            assert_eq!(got_r, ref_recv_d[u], "dam recv mismatch at {u}");
            let got_a = rep_d.area_overlay.get(&u).copied().unwrap_or(base_area[u]);
            let rel_err = (got_a - ref_area_d[u]).abs() / ref_area_d[u].max(1.0);
            assert!(rel_err < 1.0e-11, "dam geo_area mismatch at {u}: got={got_a} ref={}", ref_area_d[u]);
        }
    }

    #[test]
    fn local_preview_handles_forced_recv_cycle_and_uphill() {
        let (w, h) = (48, 48);
        let eps = 1.0e-3;
        let (mesh, z_base, outlet) = make_test_mesh(w, h);
        let n = mesh.len();
        let (filled_base, order_base) = voronoi_priority_flood(&mesh, &z_base, &outlet, eps);
        let base_recv = voronoi_steepest_receiver(&mesh, &filled_base, &outlet);
        let mut base_area = vec![0.0f64; n];
        for i in 0..n {
            if !outlet[i] {
                base_area[i] = mesh.poly_area_m2(i);
            }
        }
        for &u32_id in order_base.iter().rev() {
            let u = u32_id as usize;
            if !outlet[u] && base_recv[u] >= 0 {
                base_area[base_recv[u] as usize] += base_area[u];
            }
        }

        let mut cache = VoronoiPartCache::from_baseline(&mesh, &z_base, &outlet, filled_base, 12, 2);

        // Deliberately construct:
        // (a) a 2-cycle via `forced_recv` (`a -> b` where `b` drains back to `a`), AND
        // (b) an uphill `forced_recv` chain inside a buried pit trench.
        let mut z_ed = z_base.clone();
        let mut forced = vec![-1i32; n];
        let mut hint = Vec::new();
        for x in 14..24 {
            let u = 22 * w + x;
            z_ed[u] = 200.0 - (x as f64) * 5.0;
            if x + 1 < 24 {
                forced[u] = (22 * w + x + 1) as i32;
            }
            hint.push(u);
        }
        // Force a direct 2-cycle at an interior site `a` and its steepest receiver `b`.
        let a = 10 * w + 10;
        let b = base_recv[a] as usize;
        assert!(base_recv[a] >= 0 && !outlet[b]);
        forced[b] = a as i32;
        hint.push(a);
        hint.push(b);

        // Global reference (`order.iter().rev()` accumulation, exact match to `edit_814::run_preview_814`)
        let (ref_filled, ref_order) = voronoi_priority_flood(&mesh, &z_ed, &outlet, eps);
        let mut ref_recv = voronoi_steepest_receiver(&mesh, &ref_filled, &outlet);
        for (u, &fr) in forced.iter().enumerate() {
            if fr >= 0 && !outlet[u] {
                ref_recv[u] = fr;
            }
        }
        // Confirm our test actually created a cycle `a -> b -> a` in `ref_recv`
        assert_eq!(ref_recv[b], a as i32);
        let mut ref_area = vec![0.0f64; n];
        for i in 0..n {
            if !outlet[i] {
                ref_area[i] = mesh.poly_area_m2(i);
            }
        }
        for &u32_id in ref_order.iter().rev() {
            let u = u32_id as usize;
            if !outlet[u] && ref_recv[u] >= 0 {
                ref_area[ref_recv[u] as usize] += ref_area[u];
            }
        }

        let rep = local_preview_814(
            &mut cache,
            &mesh,
            &z_ed,
            &outlet,
            &forced,
            &base_recv,
            &base_area,
            Some(&hint),
            eps,
            2,
        );

        assert!(rep.t_accum_s < 0.05, "cycle must not stall accumulation: t_accum_s={}", rep.t_accum_s);
        for u in 0..n {
            let got_r = rep.recv_overlay.get(&u).copied().unwrap_or(base_recv[u]);
            assert_eq!(got_r, ref_recv[u], "cycle recv mismatch at {u}");
            let got_a = rep.area_overlay.get(&u).copied().unwrap_or(base_area[u]);
            let rel_err = (got_a - ref_area[u]).abs() / ref_area[u].max(1.0);
            assert!(
                rel_err < 1.0e-11,
                "cycle geo_area mismatch at {u}: got={got_a} ref={}",
                ref_area[u]
            );
        }
    }
}
