//! Production-path work counts along a recorded camera path (TEST-252, S-Erosion-10 E2).
//!
//! A thin wrapper over [`pipelined::run_script`] in lockstep: the renderer, the managed loop, the plan worker and the streamer over
//! `MeshSource` are the viewer's own, so what they ask of the world is what the viewer asks. This file reimplements no loop; it reads
//! the counters the loop already keeps (the world's field builds, the plan worker's counts, the streamer's stats, the frame log) into
//! one struct of counts. Counts only, never times: a count is a function of the script, a time of the machine.

use crate::pipelined::{self, SettledPose};
use crate::worldfield::WorldTerrain;
use planet_frame::pipeline::DrawKind;
use planet_frame::TerrainRequest;
use planet_render::GpuContext;
use std::sync::Arc;

/// What a script of camera poses cost, in counts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PathCounts {
    /// Poses of the script (one request each).
    pub poses: usize,
    /// Fields the world built over the run, the rig's start-up included (`SourceCounters::field_builds`).
    pub field_builds: u64,
    /// Plans the worker was asked for (`WorkerCounts::submitted`) and plans it finished (`completed`).
    pub submitted: u64,
    pub plans_completed: u64,
    /// Residency sets selected (`WorkerCounts::residencies`).
    pub residencies: u64,
    /// Tiles asked of the source (`StreamStats::requests_made`) and tiles generated (`StreamStats::completed`).
    pub requests_made: u64,
    pub completed: u64,
    /// Held-back leaves summed over the frames drawn as the synchronous frame (`FrameLog::capped`, LOD-012).
    pub capped: u64,
    /// The frame each pose settled on, in script order.
    pub settled: Vec<SettledPose>,
    /// Frames drawn, of them synchronous.
    pub frames: usize,
    pub exact_frames: usize,
}

impl PathCounts {
    /// The counters the gate compares, in a fixed order, with their names (the keys of `tests/data/test252-main.txt`).
    pub fn gated(&self) -> [(&'static str, u64); 6] {
        [
            ("field_builds", self.field_builds),
            ("requests_made", self.requests_made),
            ("completed", self.completed),
            ("submitted", self.submitted),
            ("residencies", self.residencies),
            ("capped", self.capped),
        ]
    }

    /// The held-back leaves of each pose's settled plan.
    pub fn capped_per_pose(&self) -> Vec<usize> {
        self.settled.iter().map(|p| p.capped).collect()
    }
}

/// Run `requests` through the pipelined loop in lockstep and read the counts. The world is read once before the run for its counter's
/// starting value; everything the loop makes the world do (the rig's start-up, every plan, residency pass and tile load) is in the count.
pub fn run_path_counts(
    ctx: &GpuContext,
    world: &Arc<WorldTerrain>,
    requests: &[TerrainRequest],
    gen: planet_streaming::GenWorkers,
) -> Result<PathCounts, String> {
    let mut sink = std::io::sink();
    let (_image, log, summary) = pipelined::run_script(ctx, world, requests, gen, true, &mut sink)?;
    let exact = log.iter().filter(|f| f.kind == DrawKind::Exact);
    Ok(PathCounts {
        poses: requests.len(),
        field_builds: summary.field_builds,
        submitted: summary.worker.submitted,
        plans_completed: summary.worker.completed,
        residencies: summary.worker.residencies,
        requests_made: summary.stream.requests_made,
        completed: summary.stream.completed,
        capped: exact.clone().map(|f| f.capped as u64).sum(),
        settled: summary.settled,
        frames: log.len(),
        exact_frames: exact.count(),
    })
}
