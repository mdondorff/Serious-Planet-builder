//! The water halo of the smoothed layer read (GEN-205, S-Erosion-7 E1): the weight that fades the smoothed read back to GEN-188's plain read
//! around water, so the ground at and beside the sea and the baked lakes is the plain read's, bit for bit, and the rims stay as the bake made them.
//!
//! A cell of the layer weighs 0 within [`HALO_START_CELLS`] centre distances of a wet cell and 1 from [`HALO_END_CELLS`] (a smoothstep between); a point's weight
//! is the bilinear read of the four cells around it, cross-faded across a cube edge as the layer's read is. A cell is wet where the baked lake mask has water or
//! where the lowest of the base and the faded plain change at its centre and corners stands at or under the sea plus the most the field's pinned detail can lie below the ground there. The weights are made per [`BLOCK_CELLS`] x [`BLOCK_CELLS`] block of cells and kept in a memo shared by every field built over the
//! same halo; a weight is a pure function of the block, so the memo changes no value (CON-14, CON-28 to CON-30).
//!
//! The lakes are the baked ones (the commit's mask), not the live flood of an edit (GEN-204): a halo made from the flood would move drawn heights beyond the edit's
//! footprint, where the tiles are neither refreshed nor re-keyed (CON-29); the flood is decided on the drawn surface.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Condvar, Mutex};

use crate::lake_water::LakeMaskSource;

/// A cell weighs 0 up to this many centre distances from a wet cell (the shore ring's cells lie 1.41 away, and a bilinear read inside them reaches one cell further).
pub const HALO_START_CELLS: f64 = 3.0;
/// A cell weighs 1 from this many centre distances from a wet cell.
pub const HALO_END_CELLS: f64 = 6.0;
/// The cells around a cell searched for a wet one.
pub const HALO_SEARCH_CELLS: i64 = 6;
/// Cells a side of the blocks the weights are made and kept in.
pub const BLOCK_CELLS: i64 = 32;
/// The version of the halo's rules (the wet test, the distances, the blocks): it enters the keys of every field that reads it.
pub const WATER_HALO_VERSION: u32 = 4;
/// The most blocks a shard of the memo keeps before it starts over: 512 a shard, 16,384 weight blocks (4 KB each) and four times as many wet cores (1 KB each) in all, about 135 MB when full. The owner's pose
/// (alpine, 25 km up) reads about 10,400 distinct blocks (10,414 and 10,416 in two counter runs): at 96 a shard every block was made 2.8 times (E5 profile).
const SHARD_BLOCKS: usize = 512;
const SHARDS: usize = 32;
/// The most block slope factors the halo keeps before it starts over.
const CARVE_BLOCKS: usize = 1 << 14;

/// The weights of one block of cells, `BLOCK_CELLS` rows of `BLOCK_CELLS` columns, f32 (a read is the same whether the memo held the block or made it).
pub type BlockWeights = Arc<Vec<f32>>;

/// What a block's weights are keyed by: the field's content, the face and the block.
type Key = (u64, u8, i32, i32);

struct ShardState<V> {
    map: HashMap<Key, V>,
    inflight: HashSet<Key>,
}

/// One shard of a halo memo with per-key in-flight deduplication: concurrent misses on the same block
/// compute it once while waiters park on `ready` (CON-14: every reader gets the same `Arc`).
struct MemoShard<V> {
    state: Mutex<ShardState<V>>,
    ready: Condvar,
}

impl<V> MemoShard<V> {
    fn new() -> Self {
        Self { state: Mutex::new(ShardState { map: HashMap::new(), inflight: HashSet::new() }), ready: Condvar::new() }
    }
}

impl<T> MemoShard<Arc<T>> {
    fn get_or_make(&self, key: Key, cap: usize, make: &mut dyn FnMut() -> Option<T>) -> Option<Arc<T>> {
        struct InflightGuard<'a, T> {
            shard: &'a MemoShard<Arc<T>>,
            key: Key,
            active: bool,
        }
        impl<T> Drop for InflightGuard<'_, T> {
            fn drop(&mut self) {
                if self.active {
                    let mut st = self.shard.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                    st.inflight.remove(&self.key);
                    self.shard.ready.notify_all();
                }
            }
        }
        {
            let mut st = self.state.lock().expect("the halo memo");
            loop {
                if let Some(v) = st.map.get(&key) {
                    return Some(Arc::clone(v));
                }
                if st.inflight.insert(key) {
                    break;
                }
                st = self.ready.wait(st).expect("the halo memo");
            }
        }
        let mut guard = InflightGuard { shard: self, key, active: true };
        let made = make();
        let mut st = self.state.lock().expect("the halo memo");
        guard.active = false;
        st.inflight.remove(&key);
        let out = made.map(|v| {
            if st.map.len() >= cap {
                st.map.clear();
            }
            Arc::clone(st.map.entry(key).or_insert_with(|| Arc::new(v)))
        });
        self.ready.notify_all();
        out
    }
}

/// The lake mask and the memo of the weights, shared by the fields of one world.
pub struct WaterHalo {
    /// Names this halo in a thread's last-block cache (one per built halo).
    id: u64,
    lakes: Option<Arc<dyn LakeMaskSource + Send + Sync>>,
    memo: Vec<MemoShard<BlockWeights>>,
    /// Cells the wet test was asked about (a test's counter of the work a block costs; no value depends on it).
    wet_reads: std::sync::atomic::AtomicU64,
    /// The slope factors of the blocks (GEN-205): a pure function of the field's content and the block, kept so that the blocks round a block do not make them again.
    carves: Mutex<HashMap<Key, f64>>,
    /// The wet flags of the blocks' own cells (GEN-205): a block's window holds the cells of its eight neighbours, so each block's flags are made once and read by the nine blocks that need them.
    cores: Vec<MemoShard<Arc<Vec<u8>>>>,
    /// Whether a block reads its neighbours' wet flags from the memo (a test turns it off to compare the two paths; no value depends on it).
    core_memo: bool,
}

static NEXT_HALO_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

impl WaterHalo {
    /// A halo over the baked lakes `lakes` (none: the sea alone).
    pub fn new(lakes: Option<Arc<dyn LakeMaskSource + Send + Sync>>) -> WaterHalo {
        assert!(
            !lakes.as_ref().is_some_and(|l| l.holds_live_flood()),
            "the water halo reads the commit's baked lakes, never the live flood (GEN-204, GEN-205, CON-29): give it `LiveLakes::base()`, not the `LiveLakes`"
        );
        WaterHalo {
            id: NEXT_HALO_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            lakes,
            memo: (0..SHARDS).map(|_| MemoShard::new()).collect(),
            wet_reads: std::sync::atomic::AtomicU64::new(0),
            carves: Mutex::new(HashMap::new()),
            cores: (0..SHARDS).map(|_| MemoShard::new()).collect(),
            core_memo: true,
        }
    }

    /// The slope factor of the block `(bi, bj)` of `face` for the field with content `id` (GEN-205): from the memo, or made by `make` and kept; a pure function of the content and the block.
    pub fn block_carve(&self, id: u64, face: u8, bi: i32, bj: i32, make: &mut dyn FnMut() -> f64) -> f64 {
        let key = (id, face, bi, bj);
        if let Some(m) = self.carves.lock().expect("the halo carves").get(&key) {
            return *m;
        }
        let m = make();
        let mut held = self.carves.lock().expect("the halo carves");
        if held.len() >= CARVE_BLOCKS {
            held.clear();
        }
        *held.entry(key).or_insert(m)
    }

    /// Counts one ask of the wet test.
    pub fn count_wet_read(&self) {
        self.wet_reads.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }

    /// How many cells the wet test was asked about since the halo was built: 0 for blocks the dry certificate settled (a test's evidence).
    #[doc(hidden)]
    pub fn wet_reads(&self) -> u64 {
        self.wet_reads.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// The halo's own number: what a thread's last-block cache names it by.
    pub fn id(&self) -> u64 {
        self.id
    }

    /// The lakes' identity (0 with none): what a field's keys carry of the mask (GEN-205).
    pub fn identity(&self) -> u64 {
        self.lakes.as_ref().map_or(0, |l| l.identity())
    }

    /// A halo with no lakes: the sea alone.
    pub fn sea_only() -> WaterHalo {
        WaterHalo::new(None)
    }

    /// The baked lakes, if any.
    pub fn lakes(&self) -> Option<&(dyn LakeMaskSource + Send + Sync)> {
        self.lakes.as_deref()
    }

    /// This halo with the wet-flag memo off: every block tests the cells of its whole window (GEN-205: the weights are the same bits; for tests).
    #[doc(hidden)]
    pub fn without_core_memo(mut self) -> WaterHalo {
        self.core_memo = false;
        self
    }

    /// Whether a block reads its neighbours' wet flags from the memo.
    pub fn core_memo(&self) -> bool {
        self.core_memo
    }

    /// The wet flags of the cells of the block `(bi, bj)` of `face` for the field with content `id` (`BLOCK_CELLS` rows of `BLOCK_CELLS`, 1 for a wet cell): from the memo, or made once by `make` and kept; a pure function of
    /// the content and the block (concurrent misses on the same block compute it once and share the `Arc`).
    pub fn wet_core(&self, id: u64, face: u8, bi: i32, bj: i32, make: &mut dyn FnMut() -> Option<Vec<u8>>) -> Option<Arc<Vec<u8>>> {
        let key = (id, face, bi, bj);
        let h = id.wrapping_mul(0x9e37_79b9_7f4a_7c15)
            ^ u64::from(face).wrapping_mul(0xc2b2_ae3d_27d4_eb4f)
            ^ (bi as u64).wrapping_mul(0x1656_67b1_9e37_79f9)
            ^ (bj as u64).wrapping_mul(0x27d4_eb2f_1656_67c5);
        self.cores[((h >> 24) as usize) % SHARDS].get_or_make(key, 4 * SHARD_BLOCKS, make)
    }

    /// The weights of the block `(bi, bj)` of `face` for the field with content `id`: from the memo, or made once by `make` (which gets the block's first cell) and kept.
    pub fn block(&self, id: u64, face: u8, bi: i32, bj: i32, make: &mut dyn FnMut(i64, i64) -> Option<Vec<f32>>) -> Option<BlockWeights> {
        let key = (id, face, bi, bj);
        let h = id.wrapping_mul(0x9e37_79b9_7f4a_7c15)
            ^ u64::from(face).wrapping_mul(0xc2b2_ae3d_27d4_eb4f)
            ^ (bi as u64).wrapping_mul(0x1656_67b1_9e37_79f9)
            ^ (bj as u64).wrapping_mul(0x27d4_eb2f_1656_67c5);
        let (ci, cj) = (i64::from(bi) * BLOCK_CELLS, i64::from(bj) * BLOCK_CELLS);
        self.memo[((h >> 24) as usize) % SHARDS].get_or_make(key, SHARD_BLOCKS, &mut || make(ci, cj))
    }
}

/// The weight of a cell from the wetness around it: `wet(i, j)` says whether cell `(i, j)` is water. 0 when a wet cell lies within [`HALO_START_CELLS`] centre distances, rising by a
/// smoothstep to 1 at [`HALO_END_CELLS`], 1 when none lies within [`HALO_SEARCH_CELLS`]. The weights of adjacent cells differ by at most 0.5.
pub fn cell_weight(wet: &dyn Fn(i64, i64) -> bool, i: i64, j: i64) -> f64 {
    if wet(i, j) {
        return 0.0;
    }
    let mut nearest = f64::INFINITY;
    let r = HALO_SEARCH_CELLS;
    for dj in -r..=r {
        for di in -r..=r {
            let d2 = (di * di + dj * dj) as f64;
            if d2 == 0.0 || d2 >= nearest * nearest || d2 > (r as f64 + 0.5) * (r as f64 + 0.5) {
                continue;
            }
            if wet(i + di, j + dj) {
                nearest = libm::sqrt(d2);
                if nearest <= HALO_START_CELLS {
                    return 0.0;
                }
            }
        }
    }
    if !nearest.is_finite() {
        return 1.0;
    }
    let t = ((nearest - HALO_START_CELLS) / (HALO_END_CELLS - HALO_START_CELLS)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The weights of the block whose first cell is `(i0, j0)`, from `wet`, which is asked for the cells of the block and [`HALO_SEARCH_CELLS`] around it, each once (the block's window is
/// made first, so the caller's wet test runs once a cell). `None` when the test says it failed (it returns `None`).
pub fn block_weights(i0: i64, j0: i64, wet: &mut dyn FnMut(i64, i64) -> Option<bool>) -> Option<Vec<f32>> {
    let reach = HALO_SEARCH_CELLS;
    let side = (BLOCK_CELLS + 2 * reach) as usize;
    let mut window = vec![false; side * side];
    let mut any = false;
    for b in 0..side {
        for a in 0..side {
            let w = wet(i0 - reach + a as i64, j0 - reach + b as i64)?;
            window[b * side + a] = w;
            any |= w;
        }
    }
    if !any {
        // no water within reach of any cell of the block: every weight is 1
        return Some(vec![1.0; (BLOCK_CELLS * BLOCK_CELLS) as usize]);
    }
    let at = |i: i64, j: i64| window[((j - j0 + reach) as usize) * side + (i - i0 + reach) as usize];
    let mut out = Vec::with_capacity((BLOCK_CELLS * BLOCK_CELLS) as usize);
    for b in 0..BLOCK_CELLS {
        for a in 0..BLOCK_CELLS {
            out.push(cell_weight(&at, i0 + a, j0 + b) as f32);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    // spec: GEN-205, TEST-189
    #[test]
    fn a_cell_weighs_0_near_water_and_1_far_from_it_and_neighbours_differ_by_at_most_half() {
        let wet = |i: i64, j: i64| i == 0 && j == 0;
        assert_eq!(cell_weight(&wet, 0, 0), 0.0, "water itself");
        for (di, dj) in [(1, 0), (1, 1), (2, 2), (3, 0)] {
            assert_eq!(cell_weight(&wet, di, dj), 0.0, "within {HALO_START_CELLS} centre distances: ({di}, {dj})");
        }
        assert_eq!(cell_weight(&wet, 6, 0), 1.0, "from {HALO_END_CELLS} cells");
        assert_eq!(cell_weight(&wet, 20, 20), 1.0, "far from any water");
        let mut worst: f64 = 0.0;
        let mut previous = cell_weight(&wet, 0, 0);
        for i in 1..12 {
            let w = cell_weight(&wet, i, 0);
            assert!(w >= previous, "the weight does not fall away from the water ({i})");
            worst = worst.max(w - previous);
            previous = w;
        }
        assert!(worst <= 0.5, "adjacent cells differ by {worst}");
        assert!(worst > 0.1, "the ramp is a ramp, not a step: {worst}");
        let none = |_: i64, _: i64| false;
        assert_eq!(cell_weight(&none, 5, 5), 1.0, "no water in reach");
    }

    // spec: GEN-205, TEST-189
    #[test]
    fn a_block_is_all_ones_with_no_water_and_matches_the_cell_weights_with_some() {
        let calls = std::cell::Cell::new(0usize);
        let dry = block_weights(64, 96, &mut |_, _| {
            calls.set(calls.get() + 1);
            Some(false)
        })
        .unwrap();
        assert!(dry.iter().all(|w| *w == 1.0) && dry.len() == 1024);
        let side = (BLOCK_CELLS + 2 * HALO_SEARCH_CELLS) as usize;
        assert_eq!(calls.get(), side * side, "each cell of the window is asked once");
        let lake = |i: i64, j: i64| (70..=74).contains(&i) && (100..=104).contains(&j);
        let w = block_weights(64, 96, &mut |i, j| Some(lake(i, j))).unwrap();
        for b in 0..32i64 {
            for a in 0..32i64 {
                assert_eq!(w[(b * 32 + a) as usize], cell_weight(&lake, 64 + a, 96 + b) as f32, "cell ({a}, {b})");
            }
        }
        assert_eq!(w[(4 * 32 + 6) as usize], 0.0, "a wet cell");
        assert!(block_weights(0, 0, &mut |_, _| None).is_none(), "a failed wet test is no block");
    }

    // spec: GEN-205, TEST-189
    #[test]
    fn the_memo_makes_a_block_once_and_gives_the_same_bits_to_every_reader() {
        let halo = WaterHalo::sea_only();
        let makes = std::cell::Cell::new(0);
        let mut make = |_: i64, _: i64| {
            makes.set(makes.get() + 1);
            Some(vec![0.25f32; 1024])
        };
        let a = halo.block(7, 2, 3, 4, &mut make).unwrap();
        let b = halo.block(7, 2, 3, 4, &mut make).unwrap();
        assert!(Arc::ptr_eq(&a, &b) && makes.get() == 1, "the second read is the memo's");
        let _ = halo.block(8, 2, 3, 4, &mut make).unwrap();
        assert_eq!(makes.get(), 2, "another field's content is another key");
        assert!(halo.block(9, 0, 0, 0, &mut |_, _| None).is_none(), "a failed block is not kept");
        assert!(halo.block(9, 0, 0, 0, &mut |_, _| Some(vec![1.0; 1024])).is_some(), "and the next read tries again");
    }

    // spec: GEN-205, TEST-189, CON-29
    #[test]
    fn a_full_memo_starts_a_shard_over_and_every_block_is_made_again_with_the_same_bits() {
        let halo = WaterHalo::sea_only();
        let value = |bi: i32, bj: i32| ((bi * 7 + bj * 13) % 1000) as f32 / 1000.0;
        let cells = (SHARDS * SHARD_BLOCKS) as i32;
        // enough keys to overfill every shard, however large the memo is
        let n = (f64::from(4 * cells).sqrt().ceil()) as i32;
        assert!(n * n > 3 * cells, "the keys overfill every shard");
        let makes = std::cell::Cell::new(0u32);
        let read = |bi: i32, bj: i32| {
            let mut make = |_: i64, _: i64| {
                makes.set(makes.get() + 1);
                Some(vec![value(bi, bj); 4])
            };
            halo.block(3, 1, bi, bj, &mut make).unwrap()[0]
        };
        for bi in 0..n {
            for bj in 0..n {
                assert_eq!(read(bi, bj).to_bits(), value(bi, bj).to_bits());
            }
        }
        let first = makes.get();
        for bi in 0..n {
            for bj in 0..n {
                assert_eq!(read(bi, bj).to_bits(), value(bi, bj).to_bits(), "block ({bi}, {bj}) after a shard started over");
            }
        }
        let second = makes.get() - first;
        assert_eq!(first, (n * n) as u32, "the first pass makes every block once");
        assert!(
            second > 0 && second <= first,
            "a shard that was full started over, so some blocks were made again ({second}), none more than once a pass"
        );
        // the slope factors' memo starts over the same way and gives the same value
        let carve = |bi: i32, bj: i32| 1.0 + f64::from((bi * 31 + bj) % 17) / 16.0;
        let n = 140i32;
        assert!(n * n > CARVE_BLOCKS as i32, "the keys overfill the memo");
        let mut made = [0u32; 2];
        for (pass, count) in made.iter_mut().enumerate() {
            for bi in 0..n {
                for bj in 0..n {
                    let got = halo.block_carve(3, 1, bi, bj, &mut || {
                        *count += 1;
                        carve(bi, bj)
                    });
                    assert_eq!(got.to_bits(), carve(bi, bj).to_bits(), "pass {pass}, block ({bi}, {bj})");
                }
            }
        }
        assert_eq!(made[0], (n * n) as u32, "the first pass makes every factor once");
        assert!(made[1] > 0 && made[1] <= made[0], "the memo that was full started over ({}), none made more than once a pass", made[1]);
    }

    // spec: GEN-205, TEST-189, CON-14
    #[test]
    fn concurrent_misses_on_the_same_block_or_core_compute_it_once() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::Barrier;
        let halo = Arc::new(WaterHalo::sea_only());
        let block_makes = Arc::new(AtomicUsize::new(0));
        let core_makes = Arc::new(AtomicUsize::new(0));
        let barrier = Arc::new(Barrier::new(8));
        let results: Vec<(BlockWeights, Arc<Vec<u8>>)> = std::thread::scope(|s| {
            let mut handles = Vec::new();
            for _ in 0..8 {
                let (halo, bm, cm, barrier) = (Arc::clone(&halo), Arc::clone(&block_makes), Arc::clone(&core_makes), Arc::clone(&barrier));
                handles.push(s.spawn(move || {
                    barrier.wait();
                    let w = halo
                        .block(42, 1, 7, 9, &mut |_, _| {
                            bm.fetch_add(1, Ordering::SeqCst);
                            std::thread::sleep(std::time::Duration::from_millis(15));
                            Some(vec![0.5f32; 1024])
                        })
                        .unwrap();
                    barrier.wait();
                    let c = halo
                        .wet_core(42, 1, 7, 9, &mut || {
                            cm.fetch_add(1, Ordering::SeqCst);
                            std::thread::sleep(std::time::Duration::from_millis(15));
                            Some(vec![1u8; 1024])
                        })
                        .unwrap();
                    (w, c)
                }));
            }
            handles.into_iter().map(|h| h.join().unwrap()).collect()
        });
        assert_eq!(block_makes.load(Ordering::SeqCst), 1, "8 concurrent threads compute one cold weight block once");
        assert_eq!(core_makes.load(Ordering::SeqCst), 1, "8 concurrent threads compute one cold wet core once");
        for (w, c) in &results[1..] {
            assert!(Arc::ptr_eq(&results[0].0, w), "all waiters share the one block Arc");
            assert!(Arc::ptr_eq(&results[0].1, c), "all waiters share the one core Arc");
        }
    }
}
