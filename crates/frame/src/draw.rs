//! The argument records of an indirect multi-draw (REND-015, review item C): GPU-free and built from a plan's slots, so the
//! renderer only copies them into a buffer (CON-03: the CPU decides what is drawn, the GPU culls nothing).
//!
//! One record per plan node: `first_instance` is the node's index (the shader reads its node record at that index). The pass's
//! records are grouped by class and block, the plan's order (nearest first, REND-089) within each group ([`build_draw_list_grouped`]). A compact tile has no vertex buffer (the vertex stage pulls from the block, ADR 0054), so `base_vertex` is 0. A draw
//! names its block by being in a *run*: consecutive nodes whose slots are in the same block of the pool form one run, and the
//! renderer binds that block once and issues one multi-draw per run. Both draw modes draw in the grouped order, so the picture is the
//! per-draw loop's even where two tiles tie in depth.

use planet_streaming::{PoolKind, SlotRef};

/// Bytes of one `DrawIndexedIndirect` record (five 32-bit words, tightly packed, as the API reads them).
pub const DRAW_RECORD_BYTES: u64 = 20;

/// Bytes of one node record in the storage buffer the shader indexes with the instance index (origin, colour, morph interval
/// nine grid phases, the up vector with the inverse radius of the tile origin, and the surface material's break-up anchor (REND-080), 16-byte aligned).
pub const NODE_RECORD_BYTES: u64 = 48 + 16 * 9 + 16 + 16;

/// Bytes written per frame for `nodes` planned nodes on the indirect path: node records plus argument records.
pub fn indirect_frame_bytes(nodes: usize) -> u64 {
    nodes as u64 * (NODE_RECORD_BYTES + DRAW_RECORD_BYTES)
}

/// One `DrawIndexedIndirect` argument record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DrawRecord {
    pub index_count: u32,
    pub instance_count: u32,
    pub first_index: u32,
    /// First vertex in the bound buffer, in vertices: 0 for a compact tile (no vertex buffer).
    pub base_vertex: i32,
    /// The node's index in the plan.
    pub first_instance: u32,
}

impl DrawRecord {
    pub fn to_bytes(&self) -> [u8; 20] {
        let mut b = [0u8; 20];
        b[0..4].copy_from_slice(&self.index_count.to_le_bytes());
        b[4..8].copy_from_slice(&self.instance_count.to_le_bytes());
        b[8..12].copy_from_slice(&self.first_index.to_le_bytes());
        b[12..16].copy_from_slice(&self.base_vertex.to_le_bytes());
        b[16..20].copy_from_slice(&self.first_instance.to_le_bytes());
        b
    }
}

/// What a run of draws names: one storage-buffer block of the pool (ADR 0033 point 3, ADR 0054: a draw names its block by being in a
/// run of that block; the node's slot reaches the shader through the node's tile reference, the block through the run's bind group).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct DrawBuffer(pub u32);

/// Consecutive records that draw from one block: records `first..first + count`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DrawRun {
    pub buffer: DrawBuffer,
    pub first: u32,
    pub count: u32,
}

/// The records of a plan and the runs that group them by block.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct DrawList {
    pub records: Vec<DrawRecord>,
    pub runs: Vec<DrawRun>,
}

impl DrawList {
    /// The records as the argument buffer holds them.
    pub fn record_bytes(&self) -> Vec<u8> {
        self.records.iter().flat_map(DrawRecord::to_bytes).collect()
    }

    /// Bytes of the argument records.
    pub fn argument_bytes(&self) -> u64 {
        self.records.len() as u64 * DRAW_RECORD_BYTES
    }
}

/// The block of `slot`.
pub fn buffer_of(slot: SlotRef, block_slots: u32) -> DrawBuffer {
    match slot.pool {
        PoolKind::Main => DrawBuffer(slot.index / block_slots),
    }
}

/// Build the records for nodes whose tiles sit in `slots` (one per node, the plan's order); `index_count` the index count of the
/// tile mesh.
pub fn build_draw_list(slots: impl IntoIterator<Item = SlotRef>, block_slots: u32, index_count: u32) -> DrawList {
    build_draw_list_placed(slots.into_iter().map(|slot| buffer_of(slot, block_slots)), index_count)
}

/// [`build_draw_list`] for nodes whose block is already known: one block per node, in the plan's order.
pub fn build_draw_list_placed(nodes: impl IntoIterator<Item = DrawBuffer>, index_count: u32) -> DrawList {
    let mut list = DrawList::default();
    for (i, buffer) in nodes.into_iter().enumerate() {
        list.records.push(DrawRecord { index_count, instance_count: 1, first_index: 0, base_vertex: 0, first_instance: i as u32 });
        match list.runs.last_mut() {
            Some(run) if run.buffer == buffer => run.count += 1,
            _ => list.runs.push(DrawRun { buffer, first: i as u32, count: 1 }),
        }
    }
    list
}

/// The records of a plan grouped for the pass (REND-015, REND-089): the whole nodes first, then the nodes drawn over some quadrants
/// (`nodes[i].1`, STRM-016's two pipelines); within a class by block, the blocks in the order of their first node; within a block in the
/// plan's order (nearest first). One run per class and block, so a view spread over blocks keeps as many multi-draws as it has blocks
/// (the plan's own order would split a run wherever two neighbouring nodes sit in different blocks). `first_instance` stays the node's index.
pub fn build_draw_list_grouped(nodes: &[(DrawBuffer, bool)], index_count: u32) -> DrawList {
    let mut rank: std::collections::HashMap<DrawBuffer, u32> = std::collections::HashMap::new();
    for (b, _) in nodes {
        let next = rank.len() as u32;
        rank.entry(*b).or_insert(next);
    }
    let mut order: Vec<u32> = (0..nodes.len() as u32).collect();
    order.sort_by_key(|&i| (nodes[i as usize].1, rank[&nodes[i as usize].0]));
    let mut list = DrawList { records: Vec::with_capacity(nodes.len()), runs: Vec::new() };
    let mut last: Option<(DrawBuffer, bool)> = None;
    for (k, &i) in order.iter().enumerate() {
        let (buffer, cut) = nodes[i as usize];
        list.records.push(DrawRecord { index_count, instance_count: 1, first_index: 0, base_vertex: 0, first_instance: i });
        match list.runs.last_mut() {
            Some(run) if last == Some((buffer, cut)) => run.count += 1,
            _ => list.runs.push(DrawRun { buffer, first: k as u32, count: 1 }),
        }
        last = Some((buffer, cut));
    }
    list
}

#[cfg(test)]
mod tests {
    use super::*;

    fn main(index: u32) -> SlotRef {
        SlotRef { pool: PoolKind::Main, index }
    }

    // spec: REND-015, REND-089
    #[test]
    fn grouped_records_keep_the_plan_order_within_each_class_and_block_and_make_one_run_each() {
        // Nodes 0..6 in plan order (nearest first), their blocks interleaved; node 4 drawn over some quadrants.
        let nodes = [
            (DrawBuffer(1), false),
            (DrawBuffer(0), false),
            (DrawBuffer(1), false),
            (DrawBuffer(0), false),
            (DrawBuffer(1), true),
            (DrawBuffer(1), false),
        ];
        let list = build_draw_list_grouped(&nodes, 6_144);
        let order: Vec<u32> = list.records.iter().map(|r| r.first_instance).collect();
        assert_eq!(order, [0, 2, 5, 1, 3, 4], "block 1 first (it holds node 0), the plan's order within a block, the cut node last");
        let runs: Vec<(DrawBuffer, u32, u32)> = list.runs.iter().map(|r| (r.buffer, r.first, r.count)).collect();
        assert_eq!(runs, [(DrawBuffer(1), 0, 3), (DrawBuffer(0), 3, 2), (DrawBuffer(1), 5, 1)], "one run per class and block");
        assert!(list.records.iter().all(|r| (r.index_count, r.instance_count, r.first_index, r.base_vertex) == (6_144, 1, 0, 0)));
    }

    // spec: REND-015
    #[test]
    fn records_follow_the_nodes_and_runs_follow_the_blocks() {
        let slots = [main(0), main(5), main(256), main(257), main(3), main(2)];
        let list = build_draw_list(slots, 256, 6_144);
        assert_eq!(list.records.len(), 6);
        for (i, r) in list.records.iter().enumerate() {
            assert_eq!((r.first_instance, r.instance_count, r.first_index, r.index_count, r.base_vertex), (i as u32, 1, 0, 6_144, 0));
        }
        let runs: Vec<(DrawBuffer, u32, u32)> = list.runs.iter().map(|r| (r.buffer, r.first, r.count)).collect();
        assert_eq!(runs, [(DrawBuffer(0), 0, 2), (DrawBuffer(1), 2, 2), (DrawBuffer(0), 4, 2)]);
        assert_eq!(list.record_bytes().len() as u64, list.argument_bytes());
    }

    // spec: REND-015
    #[test]
    fn a_record_is_five_little_endian_words() {
        let b = DrawRecord { index_count: 1, instance_count: 2, first_index: 3, base_vertex: -4, first_instance: 5 }.to_bytes();
        let words: Vec<u32> = b.chunks(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect();
        assert_eq!(words, [1, 2, 3, (-4i32) as u32, 5]);
        assert_eq!(b.len() as u64, DRAW_RECORD_BYTES);
    }
}
