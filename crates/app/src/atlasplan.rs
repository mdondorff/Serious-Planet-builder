//! The fine-channel atlas part of a frame plan (STRM-090), made the same way by the window, the stills and the `test-render` scenes of a world opened with `--channels on`: the frame's nodes are asked nearest first,
//! a node keeps its slot while it is drawn, and each plan is timed on the thread that makes it (CON-22, REND-079).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use planet_cache::channel_atlas::{slot_of, AtlasSlot, AtlasSlots, Built};
use planet_frame::channel_atlas::{AtlasNode, ChannelAtlasPlan};
use planet_frame::TerrainPlan;

use crate::multiregion::MultiChannels;

/// What one frame's atlas plan did: its time on the calling thread, the nodes that read the atlas by level, the slots it built and the nodes that got none.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AtlasFrame {
    pub plan_ns: u64,
    pub nodes_by_level: BTreeMap<u8, usize>,
    pub built: usize,
    pub dropped: u32,
    /// Nodes whose slot image is being built off the frame path (they read the blocks this frame).
    pub pending: u32,
}

impl AtlasFrame {
    /// The log text of the frame's nodes by level, e.g. `level 11: 40, level 12: 96, level 13: 210 nodes`; `no atlas node` when none reads the atlas.
    pub fn levels_text(&self) -> String {
        if self.nodes_by_level.is_empty() {
            return "no atlas node".into();
        }
        let parts: Vec<String> = self.nodes_by_level.iter().map(|(l, n)| format!("level {l}: {n}")).collect();
        format!("{} nodes", parts.join(", "))
    }
}

/// Slot images a frame queues at most, and images queued or ready at most (the ready ones a frame does not take wait for a slot; beyond the cap the oldest asked are dropped and built again when asked).
pub const SPAWNS_PER_FRAME: usize = 32;
pub const MAX_WAITING: usize = 256;

type Ready = Arc<Mutex<HashMap<planet_core::TileId, Result<Option<AtlasSlot>, String>>>>;

/// The atlas of a run: the readers it serves and its slots, and the times of its plans. With a share the slot images are built as `Prefetch` jobs off the frame path (a node reads its blocks until its image is
/// ready); without one (a still, a test) they are built in the call.
pub struct RunAtlas {
    readers: Arc<MultiChannels>,
    slots: AtlasSlots,
    share: Option<planet_streaming::jobs::Share>,
    ready: Ready,
    inflight: Arc<Mutex<HashSet<planet_core::TileId>>>,
    /// The time of every plan of the run, in nanoseconds, in order.
    pub plan_ns: Vec<u64>,
    /// Slots written over the run, the most nodes of a frame that waited for their image, and the most atlas nodes of a frame.
    pub built_total: usize,
    pub pending_max: u32,
    pub nodes_max: usize,
}

impl RunAtlas {
    /// The atlas of `readers` with the renderer's slots; `builds_per_frame` overrides the slots a frame writes (the stills write every slot of a pose at once: they draw one fixed view, not a flight); `share` builds the
    /// images off the frame path.
    pub fn new(readers: Arc<MultiChannels>, builds_per_frame: Option<usize>, share: Option<planet_streaming::jobs::Share>) -> RunAtlas {
        let mut slots = AtlasSlots::new(planet_render::ATLAS_SLOTS);
        if let Some(b) = builds_per_frame {
            slots.builds_per_frame = b;
        }
        RunAtlas {
            readers,
            slots,
            share,
            ready: Arc::default(),
            inflight: Arc::default(),
            plan_ns: Vec::new(),
            built_total: 0,
            pending_max: 0,
            nodes_max: 0,
        }
    }

    /// Images queued or running off the frame path.
    pub fn pending(&self) -> usize {
        self.inflight.lock().map_or(0, |s| s.len())
    }

    /// Waits until no image is being built (a test, a scene's warm-up), at most `limit`; false when it did not finish.
    pub fn wait_idle(&self, limit: std::time::Duration) -> bool {
        let started = Instant::now();
        while self.pending() > 0 {
            if started.elapsed() > limit {
                return false;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        true
    }

    /// Whether this atlas serves `readers` (a world whose readers changed starts a new atlas).
    pub fn serves(&self, readers: &Arc<MultiChannels>) -> bool {
        Arc::ptr_eq(&self.readers, readers)
    }

    /// Adds the atlas part of `plan` (nothing when no node reads the atlas and none was dropped): the nodes asked nearest first (ties by index), the slots built from the readers. A read that fails (a tile the store cannot
    /// give) leaves its nodes on the blocks and is reported once on stderr; it does not abort the frame.
    pub fn plan(&mut self, plan: &mut TerrainPlan) -> Result<AtlasFrame, String> {
        let started = Instant::now();
        let mut nodes: Vec<(u32, planet_core::TileId, f32)> = plan
            .nodes
            .iter()
            .enumerate()
            .map(|(i, d)| {
                let o = d.camera_relative_origin;
                (i as u32, d.tile, o[0] * o[0] + o[1] * o[1] + o[2] * o[2])
            })
            .collect();
        nodes.sort_by(|a, b| a.2.total_cmp(&b.2).then(a.0.cmp(&b.0)));
        let asked: Vec<(u32, planet_core::TileId)> = nodes.into_iter().map(|(i, t, _)| (i, t)).collect();
        let readers = self.readers.readers();
        let Some(first) = readers.first() else { return Ok(AtlasFrame::default()) };
        let plane_cells = first.plane_cells(planet_cache::commit_channels::Plane::Deposit);
        let (share, ready, inflight, all) = (&self.share, &self.ready, &self.inflight, &self.readers);
        let mut spawned = 0usize;
        let planned = self.slots.plan_with(plane_cells, &asked, |tile, n, mip| {
            let Some(share) = share else { return slot_of(&readers, tile, n, mip).map(Built::Image) };
            // The ready images are held while the builds are looked at: a job puts its image in before it leaves the builds, so a tile is either ready or still being built here, never built twice.
            let mut done = ready.lock().map_err(|_| "the atlas's ready images".to_string())?;
            if let Some(image) = done.remove(&tile) {
                return image.map(Built::Image);
            }
            let mut set = inflight.lock().map_err(|_| "the atlas's builds".to_string())?;
            // At most MAX_WAITING images queued, running or ready and not yet placed.
            if set.contains(&tile) || spawned >= SPAWNS_PER_FRAME || set.len() + done.len() >= MAX_WAITING {
                return Ok(Built::Pending);
            }
            drop(done);
            set.insert(tile);
            spawned += 1;
            let (all, ready, inflight) = (all.clone(), ready.clone(), inflight.clone());
            share.spawn_class(
                planet_streaming::jobs::Class::Prefetch,
                Box::new(move || {
                    let rs = all.readers();
                    let built = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| slot_of(&rs, tile, n, mip)))
                        .unwrap_or_else(|_| Err(format!("the atlas slot of tile {tile:?} could not be built: the build panicked")));
                    if let Ok(mut r) = ready.lock() {
                        r.insert(tile, built);
                    }
                    if let Ok(mut s) = inflight.lock() {
                        s.remove(&tile);
                    }
                }),
            );
            Ok(Built::Pending)
        })?;
        // Images of tiles the frame does not ask wait for their node; once the waiting reach the cap, those are dropped (built again when asked), so the cap leaves room for the frame's own.
        if let Ok(mut r) = self.ready.lock() {
            if r.len() >= MAX_WAITING / 2 {
                let wanted: HashSet<planet_core::TileId> = asked.iter().map(|a| a.1).collect();
                r.retain(|t, _| wanted.contains(t));
            }
        }
        let (entries, dropped) = (planned.entries, planned.dropped);
        if let Some(e) = self.slots.take_error() {
            eprintln!("fine-channel atlas: {e}; the nodes of those tiles read the blocks");
        }
        let mut frame = AtlasFrame { dropped, pending: planned.pending, ..AtlasFrame::default() };
        for e in &entries {
            *frame.nodes_by_level.entry(plan.nodes[e.node as usize].tile.level()).or_default() += 1;
            frame.built += usize::from(e.texels.is_some());
        }
        if !entries.is_empty() || dropped > 0 {
            plan.channel_atlas = Some(ChannelAtlasPlan {
                nodes: entries.into_iter().map(|e| AtlasNode { node: e.node, slot: e.slot, word: e.word, texels: e.texels }).collect(),
                dropped,
            });
        }
        frame.plan_ns = u64::try_from(started.elapsed().as_nanos()).unwrap_or(u64::MAX);
        self.plan_ns.push(frame.plan_ns);
        self.built_total += frame.built;
        self.pending_max = self.pending_max.max(frame.pending);
        self.nodes_max = self.nodes_max.max(frame.nodes_by_level.values().sum());
        Ok(frame)
    }

    /// The run's plan times: (plans, median, p99 and largest in milliseconds); `None` before the first plan.
    pub fn time_summary(&self) -> Option<(usize, f64, f64, f64)> {
        time_summary(&self.plan_ns)
    }
}

/// (count, median, p99 and largest in milliseconds) of times in nanoseconds, the quantiles at the nearest rank; `None` for none.
pub fn time_summary(plan_ns: &[u64]) -> Option<(usize, f64, f64, f64)> {
    if plan_ns.is_empty() {
        return None;
    }
    let mut v = plan_ns.to_vec();
    v.sort_unstable();
    let at = |q: f64| v[((v.len() - 1) as f64 * q).round() as usize] as f64 / 1e6;
    Some((v.len(), at(0.5), at(0.99), *v.last().unwrap_or(&0) as f64 / 1e6))
}

#[cfg(test)]
mod tests {
    use super::*;

    // spec: STRM-090, TEST-225
    #[test]
    fn the_frame_log_names_the_atlas_nodes_by_level_and_says_so_when_there_are_none() {
        let mut f = AtlasFrame::default();
        assert_eq!(f.levels_text(), "no atlas node");
        f.nodes_by_level.insert(12, 96);
        f.nodes_by_level.insert(11, 40);
        f.nodes_by_level.insert(13, 210);
        assert_eq!(f.levels_text(), "level 11: 40, level 12: 96, level 13: 210 nodes");
    }

    // spec: REND-079, TEST-225
    #[test]
    fn the_time_summary_is_the_median_p99_and_largest_of_the_plans() {
        // 100 plans of 0.01 to 1 ms, given in reverse: the nearest-rank median is the 51st (0.51 ms), the p99 the 99th.
        let ns: Vec<u64> = (1..=100).rev().map(|k| k * 10_000).collect();
        assert_eq!(time_summary(&ns), Some((100, 0.51, 0.99, 1.0)));
        assert_eq!(time_summary(&[250_000]), Some((1, 0.25, 0.25, 0.25)));
        assert_eq!(time_summary(&[]), None);
    }
}
