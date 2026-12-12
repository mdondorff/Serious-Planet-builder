# Design notes: flight-replay (S-GroundTex-6 E4)

- The scene lives in `crates/app/src/streamperf.rs`: the lit `Driver` (LitSetup, the warm-up, the cut field) is built there only.
- The rig is `pipelined::Rig::new_with_progress` with the viewer's resident cap (`VIEWER_RESIDENT_CAP`), so residency and evictions are the viewer's.
- Per-frame values: `FrameCounts` (resident, slots_in_use, evicted, uploaded, queued, in_flight), `renderer.main_slot_counts()` (free), the drawn `DrawPlan`'s `kind`, `substituted`, `blank`, `PipelineFrame.base_seq` (plan age), `delivered` (plan_ms), `scheduler_ms`, `upload_ms`, `FrameTiming.cpu_ms` (record).
- GPU per pass exists only from a waited `render(ctx, plan, true)`: every Nth frame renders waited, labelled `gpu`; the others submit unwaited, so the loop's lag is the viewer's.
- The path's clock, not a fixed frame step: the lag the owner saw (P2) depends on how far the camera moves per second.
- API map: `SeriousPlanetData/tmp/explorer-e2/e4-api-map.md`.
