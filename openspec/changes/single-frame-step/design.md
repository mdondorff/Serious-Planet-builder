# Design: single frame step

## Shape
- `framestep::step<S: RigHost>(host, req, policy, frame_no, between, lit, before_submit) -> StepOut`.
- `RigHost::parts()` lends the step the GPU context, the rig and (window only) the coarse flag with its refusal count; hooks get `&mut S`, so the window's hooks use its whole state (`Running`), the driver's hooks the `Driver`.
- Hooks are generic closures (no boxing, no per-frame allocation).
- `between(host, frame, refusal) -> Flow`: `Skip` ends the step before the wait (the pipelined loop draws only a changed plan).
- `lit(host, frame) -> Option<TerrainPlan>`: `None` draws the plan as decided.
- `before_submit(host, draw, plan) -> Submit`: `Timed` renders with GPU timing and waits (`render(.., true)`), `Queue` submits.
- `StepOut { frame, refusal, lit, timing, timed }`.

## Order kept per caller
| Caller | between | lit | before_submit |
|---|---|---|---|
| window | counts, refusal report, gate, capped log, sweep, device lost, F9, preview end, editor update | lit plan, water, rivers, atlas, material rules | scale refs, shadow, regions, the 1 s GPU sample |
| `run_script` | plan time carry, first cover, draw if the plan changed | none | queue |
| `Driver::tick` | horizon step | `LitSetup::plan`, sun override, ticks | reserve spin, waited frame |
| `editperf::Harness::step` | horizon frame | none | drawn tiles |

## Reorders (no result change)
- `fi.submit()` moves from after the window's smoke counts to right after the submit (a counter; the counts read only the renderer's pass list).
- `take_plan_refusal()` moves from after the window's counts to right after `begin_frame` (the counts do not touch the pipeline).

## Field revision
- `self.field` of the window is the world's shared `Arc<dyn HeightField>` (PR #2104); the republish's `note_item_change` and the frame read the same cached field; a debug assertion checks the revision.
