//! The one frame step of every loop over the real renderer (VIEW-038): the window, the pipelined loop of `test-render`
//! (`pipelined::run_script`), the streaming and lit perf scenes (`streamperf::Driver::tick`) and the edit perf harness
//! (`editperf`). A harness that drives this step runs the code the window flies; what differs is a value (the refusal policy)
//! or the caller's own work in the hooks (the window's editor, the driver's horizon jobs, the lit plan), never a second copy
//! of the sequence.
//!
//! The sequence: begin the managed frame (plan, residency, streaming, tile uploads) with the refusal policy; the `between` hook
//! (the caller's work on the frame, which may skip the draw); the frames-in-flight wait (STRM-016); the `lit` hook (the plan to
//! draw, `None` for the plan as decided); the preview; the `before_submit` hook (the caller's renderer state, and whether the
//! frame is timed); the submit; the frame counted in flight. Pacing, settling and lockstep waits stay with the caller.

use crate::pipelined::{RendererSink, Rig};
use planet_frame::managed::ManagedFrame;
use planet_frame::pipeline::DrawPlan;
use planet_frame::{TerrainPlan, TerrainRequest};
use planet_render::terrain::FrameTiming;
use planet_render::GpuContext;

/// What a refused plan does to the frame (VIEW-032, VIEW-038).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Refusal {
    /// A measured or checked run: the first frame after a refusal ends the run with the error (`begin_frame_strict`).
    Strict,
    /// The window: the frame draws the newest plan in hand and the refusal is handed to the `between` hook (`begin_frame`).
    Degrade,
}

/// The `between` hook's verdict: draw the frame, or skip its draw (the pipelined loop draws only a plan that changed).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Flow {
    Draw,
    Skip,
}

/// How the frame goes to the GPU: queued (`submit`), or rendered with GPU timing and waited for (`render(.., true)`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Submit {
    Queue,
    Timed,
}

/// The request of the frame: one request, or one per LOD choice with the window's coarse fallback (VIEW-014: a refused coarse
/// request falls back to the base parameters for this frame and after).
pub(crate) enum Request<'a> {
    Fixed(&'a TerrainRequest),
    Coarse(&'a dyn Fn(bool) -> TerrainRequest),
}

/// The parts of a step's host the step itself uses: the GPU context, the rig and, for the window, the coarse view's flag and its
/// refusal count.
pub(crate) struct RigParts<'a> {
    pub ctx: &'a GpuContext,
    pub rig: &'a mut Rig,
    pub coarse: Option<(&'a mut bool, &'a mut u64)>,
}

/// A loop that owns a rig: the window's state, a perf driver, a script's rig.
pub(crate) trait RigHost {
    fn parts(&mut self) -> RigParts<'_>;
}

/// A rig with the context it renders with (the pipelined loop and other bare callers).
pub(crate) struct Bare<'a> {
    pub ctx: &'a GpuContext,
    pub rig: Rig,
}

impl RigHost for Bare<'_> {
    fn parts(&mut self) -> RigParts<'_> {
        RigParts { ctx: self.ctx, rig: &mut self.rig, coarse: None }
    }
}

/// What a step produced.
pub(crate) struct StepOut {
    pub frame: ManagedFrame,
    /// The plan drawn when the `lit` hook made one; `None` when the frame drew the plan as decided or skipped its draw.
    pub lit: Option<TerrainPlan>,
    /// The submit's timing; `None` when `between` skipped the draw.
    pub timing: Option<FrameTiming>,
    /// Whether the frame was rendered with GPU timing.
    pub timed: bool,
}

impl StepOut {
    /// The plan the frame drew (the lit plan, or the plan as decided).
    pub fn drawn(&self) -> &TerrainPlan {
        self.lit.as_ref().unwrap_or(&self.frame.pipeline.draw.plan)
    }
}

/// Begin a managed frame with `policy`: the one place the app begins one (VIEW-038). `Degrade` returns the refusal not yet reported.
pub(crate) fn begin(
    ctx: &GpuContext,
    rig: &mut Rig,
    req: &TerrainRequest,
    policy: Refusal,
) -> Result<(ManagedFrame, Option<String>), String> {
    let sink = &mut RendererSink { ctx, renderer: &mut rig.renderer };
    match policy {
        Refusal::Strict => Ok((rig.managed.begin_frame_strict(req, sink)?, None)),
        Refusal::Degrade => {
            let frame = rig.managed.begin_frame(req, sink)?;
            Ok((frame, rig.managed.take_plan_refusal()))
        }
    }
}

/// Wait at the frames-in-flight bound (STRM-016): retire what the GPU finished, then wait for the oldest frame while the bound is
/// reached (the only wait of the loop, counted).
fn wait_for_slot(ctx: &GpuContext, rig: &mut Rig) {
    rig.fi.retire_to(rig.renderer.retired_frames(ctx));
    while rig.fi.is_full() {
        rig.fi.note_wait();
        rig.fi.retire_to(rig.renderer.wait_oldest(ctx));
    }
}

/// One frame of a loop over the real renderer (see the module text). `frame_no` names the frame in a submit error
/// (`frame N: ...`); `None` passes the renderer's error as it is.
pub(crate) fn step<S, B, L, P>(
    host: &mut S,
    req: Request<'_>,
    policy: Refusal,
    frame_no: Option<u64>,
    mut between: B,
    mut lit: L,
    mut before_submit: P,
) -> Result<StepOut, String>
where
    S: RigHost,
    B: FnMut(&mut S, &ManagedFrame, Option<&str>) -> Result<Flow, String>,
    L: FnMut(&mut S, &ManagedFrame) -> Result<Option<TerrainPlan>, String>,
    P: FnMut(&mut S, &DrawPlan, &TerrainPlan) -> Result<Submit, String>,
{
    let (frame, refusal) = {
        let RigParts { ctx, rig, coarse } = host.parts();
        match (req, coarse) {
            (Request::Fixed(r), _) => begin(ctx, rig, r, policy)?,
            (Request::Coarse(make), Some((flag, refusals))) => {
                planet_frame::viewer::with_coarse_fallback(flag, refusals, |c| begin(ctx, rig, &make(c), policy))?
            }
            (Request::Coarse(make), None) => begin(ctx, rig, &make(false), policy)?,
        }
    };
    if between(host, &frame, refusal.as_deref())? == Flow::Skip {
        return Ok(StepOut { frame, lit: None, timing: None, timed: false });
    }
    {
        let RigParts { ctx, rig, .. } = host.parts();
        wait_for_slot(ctx, rig);
    }
    let lit_plan = lit(host, &frame)?;
    let draw = &frame.pipeline.draw;
    let plan = lit_plan.as_ref().unwrap_or(&draw.plan);
    host.parts().rig.renderer.set_preview_of(draw);
    let how = before_submit(host, draw, plan)?;
    let RigParts { ctx, rig, .. } = host.parts();
    let timed = how == Submit::Timed;
    let (timing, _) =
        if timed { rig.renderer.render(ctx, plan, true) } else { rig.renderer.submit(ctx, plan) }.map_err(|e| match frame_no {
            Some(n) => format!("frame {n}: {e}"),
            None => e.to_string(),
        })?;
    rig.fi.submit();
    debug_assert!(rig.fi.in_flight() <= planet_frame::pipeline::MAX_FRAMES_IN_FLIGHT);
    Ok(StepOut { frame, lit: lit_plan, timing: Some(timing), timed })
}

/// The `lit` hook of a loop on the debug path: the plan as decided.
pub(crate) fn unlit<S>(_: &mut S, _: &ManagedFrame) -> Result<Option<TerrainPlan>, String> {
    Ok(None)
}

/// The `before_submit` hook of a loop with nothing to add: queue the frame.
pub(crate) fn queue<S>(_: &mut S, _: &DrawPlan, _: &TerrainPlan) -> Result<Submit, String> {
    Ok(Submit::Queue)
}

#[cfg(test)]
mod tests {
    /// The app's sources outside this file, with comments, strings and test modules left in (a call in any of them would count).
    fn app_sources() -> Vec<(String, String)> {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut out = Vec::new();
        let mut stack = vec![dir];
        while let Some(d) = stack.pop() {
            for e in std::fs::read_dir(&d).expect("read src") {
                let p = e.expect("entry").path();
                if p.is_dir() {
                    stack.push(p);
                } else if p.extension().is_some_and(|x| x == "rs") {
                    let name = p.strip_prefix(env!("CARGO_MANIFEST_DIR")).expect("under the crate").to_string_lossy().replace('\\', "/");
                    out.push((name, std::fs::read_to_string(&p).expect("read source")));
                }
            }
        }
        out.sort();
        out
    }

    // spec: VIEW-038
    #[test]
    fn one_frame_step_begins_every_managed_frame() {
        let sources = app_sources();
        // A managed frame is begun only here: `ManagedLoop::begin_frame` and `begin_frame_strict` (the residency manager's own
        // `begin_frame` of the synchronous reference path is another type, reached as `manager.`).
        let mut begins = Vec::new();
        for (name, text) in &sources {
            for (i, line) in text.lines().enumerate() {
                let code = line.split("//").next().unwrap_or("");
                if (code.contains("managed.begin_frame") || code.contains(".begin_frame_strict(")) && name != "src/framestep.rs" {
                    begins.push(format!("{name}:{}: {}", i + 1, line.trim()));
                }
            }
        }
        assert!(begins.is_empty(), "managed frames begun outside framestep.rs (VIEW-038: one frame step):\n{}", begins.join("\n"));
        // Every loop over the real renderer runs the step: the window, the pipelined loop, the perf driver and the edit harness.
        for loop_file in ["src/window.rs", "src/pipelined.rs", "src/streamperf.rs", "src/editperf.rs"] {
            let text = &sources.iter().find(|(n, _)| n == loop_file).unwrap_or_else(|| panic!("{loop_file} missing")).1;
            assert!(text.contains("framestep::step("), "{loop_file} does not run framestep::step");
        }
        // The frames-in-flight wait and the submit exist once: in the step.
        for (name, text) in &sources {
            if name == "src/framestep.rs" {
                continue;
            }
            for (i, line) in text.lines().enumerate() {
                let code = line.split("//").next().unwrap_or("");
                assert!(
                    !code.contains(".fi.note_wait()") && !code.contains("fi.submit()") && !code.contains(".set_preview_of("),
                    "{name}:{}: a frames-in-flight wait, preview or submit outside the frame step: {}",
                    i + 1,
                    line.trim()
                );
            }
        }
    }
}
