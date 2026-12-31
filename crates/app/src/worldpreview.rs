//! Off-thread global world preview sampler for the World Generator & Seed Explorer (`Tab::World`, `1O-2`).
//!
//! Runs on a lazily spawned background thread (zero thread or CPU cost until the World tab is actually
//! used) with newest-ask-only coalescing so seed rerolls and parameter drags never stall the main frame
//! thread (`CON-22`) and never queue a backlog. Reuses the cached [`ClassSource`] across edits that keep
//! the same seed (such as sea-level or relief-scale tweaks).

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};

use planet_core::smoothstep;
use planet_editor::material_probe::MaterialProbe;
use planet_editor::world_explorer::{MapViewport, WorldDraft, WorldMapPreview, WorldSampleCell, MAX_PREVIEW_DIM};
use planet_generators::classes::ClassSource;
use planet_generators::drivers::{NeutralInsolation, NEUTRAL_MOISTURE, NEUTRAL_SOIL_M};
use planet_generators::global::{sample as sample_global, SEA_LEVEL_C};
use planet_generators::lithology::{Lithology, Provinces};
use planet_generators::uplift::Uplift;
use planet_world_def::surface_material::SurfaceMaterialTable;

/// Default equirectangular preview width (2:1 aspect, 4,608 cells total).
pub const DEFAULT_PREVIEW_WIDTH: usize = 96;
/// Default equirectangular preview height (2:1 aspect, 4,608 cells total).
pub const DEFAULT_PREVIEW_HEIGHT: usize = 48;
/// High-resolution region-zoom preview width (1:1 aspect, 16,384 cells total, `world-authoring` O6).
pub const REGION_ZOOM_PREVIEW_WIDTH: usize = 128;
/// High-resolution region-zoom preview height (1:1 aspect, 16,384 cells total, `world-authoring` O6).
pub const REGION_ZOOM_PREVIEW_HEIGHT: usize = 128;

/// A finished background preview answer: its ticket and either the sampled grid or an error message.
pub type WorldPreviewAnswer = (u64, Result<WorldMapPreview, String>);

/// One preview sampling request sent to [`WorldPreviewWorker`].
#[derive(Clone, Debug)]
pub struct PreviewRequest {
    pub ticket: u64,
    pub draft: WorldDraft,
    pub viewport: MapViewport,
    pub table: SurfaceMaterialTable,
    pub palette: Vec<(u16, [f32; 3])>,
    pub fallback_rgb: [f32; 3],
    pub width: usize,
    pub height: usize,
}

fn quantize_rgb(rgb: [f32; 3]) -> [u8; 3] {
    [
        libm::round(f64::from(rgb[0].clamp(0.0, 1.0)) * 255.0) as u8,
        libm::round(f64::from(rgb[1].clamp(0.0, 1.0)) * 255.0) as u8,
        libm::round(f64::from(rgb[2].clamp(0.0, 1.0)) * 255.0) as u8,
    ]
}

fn dominant_relief_class(weights: &[f64; 8]) -> u8 {
    let mut best_idx = 0usize;
    let mut best_w = weights[0];
    for (idx, &w) in weights.iter().enumerate().skip(1) {
        if w > best_w {
            best_w = w;
            best_idx = idx;
        }
    }
    best_idx as u8
}

/// Synchronously samples a global or region-zoomed [`WorldMapPreview`] for `req` using an
/// already-constructed [`ClassSource`] matching `req.draft.seed`. Pure and deterministic (`CON-11`, `CON-14`).
pub fn evaluate_preview_with(req: &PreviewRequest, class_source: &ClassSource) -> Result<WorldMapPreview, String> {
    req.draft.validate()?;
    req.viewport.validate()?;
    if !(1..=MAX_PREVIEW_DIM).contains(&req.width) || !(1..=MAX_PREVIEW_DIM).contains(&req.height) {
        return Err(format!("preview dimensions must be within 1..={MAX_PREVIEW_DIM}, got {}x{}", req.width, req.height));
    }
    let total = req.width.checked_mul(req.height).ok_or_else(|| "preview dimensions overflow".to_string())?;
    let mut cells = Vec::with_capacity(total);
    let insolation_table = NeutralInsolation::new();

    for row in 0..req.height {
        // Every cell along a row shares the same latitude and therefore the same neutral insolation.
        let row_dir = req.viewport.cell_direction(0, row, req.width, req.height);
        let row_insolation = insolation_table.at(libm::asin(row_dir.z.clamp(-1.0, 1.0)));

        for col in 0..req.width {
            let d = req.viewport.cell_direction(col, row, req.width, req.height);
            let g = sample_global(req.draft.seed, d);
            let elev_raw = f64::from(g.elevation_m);
            let elev_scaled = if elev_raw > 0.0 { elev_raw * req.draft.relief_scale } else { elev_raw };
            let is_land = elev_scaled > req.draft.sea_level_m;

            // Only evaluate `ClassSource::eval` / `Provinces::of_source` when base `land_depth > 0`
            // (`g.is_land()`) so ocean cells never trigger a full multi-threaded `CoastLattice` build
            // inside this lightweight preview worker.
            let (relief_class, hardness, uplift) = if g.is_land() {
                let cp = class_source.eval(d);
                let rc = dominant_relief_class(&cp.weights);
                let prov = Provinces::of_source(class_source, d);
                let h = Lithology::hardness_of(&prov, 0.0) as f32;
                let u = Uplift::of_terms(&prov, 0.0) as f32;
                (rc, h, u)
            } else if is_land {
                // Lowered sea level exposing ocean basin: evaluate plate mask without touching the coast lattice.
                let land_depth = f64::from(g.continent) - SEA_LEVEL_C;
                let m = class_source.mask_terms(d, land_depth, 0.0);
                let craton = smoothstep(500.0, 1100.0, m.margin_km);
                let rift = smoothstep(-0.15, -0.35, m.convergence) * (1.0 - smoothstep(100.0, 200.0, m.margin_km));
                let prov = Provinces { craton, core: 0.0, foreland: 0.0, basin: 0.0, rift, old_margin: 0.0, back_arc: 0.0 };
                let h = Lithology::hardness_of(&prov, 0.0) as f32;
                let u = Uplift::of_terms(&prov, 0.0) as f32;
                (0u8, h, u)
            } else {
                (0u8, 0.0f32, 0.0f32)
            };

            let height_m = elev_scaled - req.draft.sea_level_m;
            let liquid_depth_m = if is_land { 0.0 } else { (req.draft.sea_level_m - elev_scaled).max(0.0) };
            let drivers = [
                0.98,
                height_m,
                liquid_depth_m,
                f64::from(g.temperature_c),
                f64::from(g.precipitation_mm),
                NEUTRAL_SOIL_M,
                NEUTRAL_MOISTURE,
                row_insolation,
                0.0,
                0.0,
                0.5,
            ];
            let probe = MaterialProbe::from_drivers(&req.table, drivers, None);
            let dominant_material_id = probe.dominant_id;
            let rgb = req.palette.iter().find(|(id, _)| *id == dominant_material_id).map_or(req.fallback_rgb, |(_, rgb)| *rgb);

            cells.push(WorldSampleCell {
                continent: g.continent,
                elevation_m: elev_scaled as f32,
                is_land,
                temperature_c: g.temperature_c,
                precipitation_mm: g.precipitation_mm,
                relief_class,
                hardness,
                uplift,
                dominant_material_id,
                dominant_material_rgb: quantize_rgb(rgb),
            });
        }
    }

    WorldMapPreview::from_cells_in_viewport(req.draft.clone(), req.viewport, req.width, req.height, cells)
}

/// Lazily spawned background worker that evaluates [`WorldMapPreview`] grids, newest ask only.
pub struct WorldPreviewWorker {
    tx: Option<Sender<PreviewRequest>>,
    done: Arc<Mutex<Option<WorldPreviewAnswer>>>,
    requested_ticket: u64,
    finished_ticket: Arc<AtomicU64>,
}

impl Default for WorldPreviewWorker {
    fn default() -> Self {
        Self::new()
    }
}

impl WorldPreviewWorker {
    /// Creates an idle worker without spawning an OS thread until the first [`request`](Self::request).
    pub fn new() -> Self {
        Self { tx: None, done: Arc::new(Mutex::new(None)), requested_ticket: 0, finished_ticket: Arc::new(AtomicU64::new(0)) }
    }

    fn ensure_started(&mut self) -> Result<&Sender<PreviewRequest>, String> {
        if self.tx.is_none() {
            let (tx, rx) = channel::<PreviewRequest>();
            let slot = Arc::clone(&self.done);
            let finished = Arc::clone(&self.finished_ticket);
            std::thread::Builder::new()
                .name("world preview".into())
                .spawn(move || {
                    let mut cached: Option<((u64, u64), ClassSource)> = None;
                    while let Ok(mut ask) = rx.recv() {
                        // Drain queued asks so only the newest draft is evaluated.
                        while let Ok(newer) = rx.try_recv() {
                            ask = newer;
                        }
                        let ticket = ask.ticket;
                        let answer = match ask.draft.validate() {
                            Err(err) => Err(err),
                            Ok(()) => {
                                let key = (ask.draft.seed, ask.draft.sea_min_area_fraction.to_bits());
                                let source = match &mut cached {
                                    Some((cached_key, src)) if *cached_key == key => src,
                                    slot_cache => {
                                        let built = ClassSource::new(key.0).with_least_ocean(ask.draft.sea_min_area_fraction);
                                        &slot_cache.insert((key, built)).1
                                    }
                                };
                                evaluate_preview_with(&ask, source)
                            }
                        };
                        *slot.lock().unwrap_or_else(|e| e.into_inner()) = Some((ticket, answer));
                        finished.store(ticket, Ordering::SeqCst);
                    }
                })
                .map_err(|e| format!("starting world preview thread: {e}"))?;
            self.tx = Some(tx);
        }
        Ok(self.tx.as_ref().expect("world preview sender initialized"))
    }

    /// Submits a preview request without blocking; older unstarted asks are dropped by the worker.
    pub fn request(&mut self, req: PreviewRequest) {
        let ticket = req.ticket;
        self.requested_ticket = self.requested_ticket.max(ticket);
        match self.ensure_started() {
            Ok(tx) => {
                if tx.send(req).is_err() {
                    self.tx = None;
                    *self.done.lock().unwrap_or_else(|e| e.into_inner()) = Some((ticket, Err("world preview worker stopped".to_string())));
                    self.finished_ticket.store(ticket, Ordering::SeqCst);
                }
            }
            Err(err) => {
                *self.done.lock().unwrap_or_else(|e| e.into_inner()) = Some((ticket, Err(err)));
                self.finished_ticket.store(ticket, Ordering::SeqCst);
            }
        }
    }

    /// Takes the newest finished answer once, if ready.
    pub fn poll(&self) -> Option<WorldPreviewAnswer> {
        self.done.lock().unwrap_or_else(|e| e.into_inner()).take()
    }

    /// True while a submitted preview request has not yet finished.
    pub fn busy(&self) -> bool {
        self.requested_ticket > 0 && self.finished_ticket.load(Ordering::SeqCst) < self.requested_ticket
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use planet_world_def::{BodyId, WorldDefinition};

    fn test_request(ticket: u64, seed: u64, sea_level_m: f64, relief_scale: f64, width: usize, height: usize) -> PreviewRequest {
        let def = WorldDefinition::single_planet(6_371_000.0, seed);
        let mut draft = WorldDraft::from_definition(&def, BodyId::PLANET).unwrap();
        draft.sea_level_m = sea_level_m;
        draft.relief_scale = relief_scale;
        PreviewRequest {
            ticket,
            draft,
            viewport: MapViewport::GLOBAL,
            table: SurfaceMaterialTable::earth(),
            palette: vec![(1, [0.4, 0.4, 0.42]), (2, [0.3, 0.55, 0.25]), (9, [0.92, 0.94, 0.97])],
            fallback_rgb: [0.5, 0.5, 0.5],
            width,
            height,
        }
    }

    fn wait_ticket(worker: &WorldPreviewWorker, target: u64) -> WorldPreviewAnswer {
        let started = std::time::Instant::now();
        loop {
            if let Some(ans) = worker.poll() {
                if ans.0 >= target {
                    return ans;
                }
            }
            assert!(started.elapsed() < std::time::Duration::from_secs(30), "no world preview answer for ticket {target} within 30 s");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    #[test]
    fn evaluate_preview_is_deterministic_and_responds_to_sea_level_and_relief_scale() {
        let src = ClassSource::new(7);
        let req_a = test_request(1, 7, 0.0, 1.0, 24, 12);
        let p1 = evaluate_preview_with(&req_a, &src).unwrap();
        let p2 = evaluate_preview_with(&req_a, &src).unwrap();
        assert_eq!(p1, p2, "same draft and class source must produce bit-identical preview grids");
        assert_eq!(p1.cells.len(), 24 * 12);
        assert!(p1.stats.land_fraction > 0.0 && p1.stats.land_fraction < 1.0, "land_fraction={}", p1.stats.land_fraction);

        let req_high_sea = test_request(2, 7, 2_000.0, 1.0, 24, 12);
        let p_high_sea = evaluate_preview_with(&req_high_sea, &src).unwrap();
        assert!(
            p_high_sea.stats.land_fraction < p1.stats.land_fraction,
            "raising sea level reduces land fraction: {} vs {}",
            p_high_sea.stats.land_fraction,
            p1.stats.land_fraction
        );

        let req_low_sea = test_request(3, 7, -3_000.0, 1.0, 24, 12);
        let p_low_sea = evaluate_preview_with(&req_low_sea, &src).unwrap();
        assert!(
            p_low_sea.stats.land_fraction > p1.stats.land_fraction,
            "lowering sea level increases land fraction: {} vs {}",
            p_low_sea.stats.land_fraction,
            p1.stats.land_fraction
        );

        let req_tall = test_request(4, 7, 0.0, 2.5, 24, 12);
        let p_tall = evaluate_preview_with(&req_tall, &src).unwrap();
        assert!(
            p_tall.stats.max_elevation_m > p1.stats.max_elevation_m,
            "increasing relief_scale raises max elevation: {} vs {}",
            p_tall.stats.max_elevation_m,
            p1.stats.max_elevation_m
        );
    }

    #[test]
    fn worker_is_lazy_coalesces_to_newest_ask_and_recovers_from_invalid_draft() {
        let mut w = WorldPreviewWorker::new();
        assert!(!w.busy());
        assert!(w.poll().is_none());
        assert!(w.tx.is_none(), "no OS thread spawned before first request");

        w.request(test_request(1, 7, 0.0, 1.0, 16, 8));
        w.request(test_request(2, 7, 500.0, 1.0, 16, 8));
        w.request(test_request(3, 7, 1_000.0, 1.5, 16, 8));
        assert!(w.tx.is_some(), "thread spawned lazily on first request");

        let (ticket, result) = wait_ticket(&w, 3);
        assert_eq!(ticket, 3);
        let preview = result.expect("valid newest draft succeeds");
        assert_eq!(preview.draft.sea_level_m, 1_000.0);
        assert_eq!(preview.draft.relief_scale, 1.5);
        assert!(!w.busy());

        // An invalid draft returns an error without crashing the worker thread.
        let mut bad = test_request(4, 7, 0.0, 1.0, 16, 8);
        bad.draft.relief_scale = 99.0;
        w.request(bad);
        let (ticket, result) = wait_ticket(&w, 4);
        assert_eq!(ticket, 4);
        assert!(result.is_err());

        // Subsequent valid ask still succeeds.
        w.request(test_request(5, 42, 0.0, 1.0, 16, 8));
        let (ticket, result) = wait_ticket(&w, 5);
        assert_eq!(ticket, 5);
        assert_eq!(result.expect("worker recovered").draft.seed, 42);
    }

    // spec: VIEW-069, CON-14
    #[test]
    fn evaluate_preview_region_zoom_matches_global_and_is_deterministic() {
        let src = ClassSource::new(14);
        let mut req_global = test_request(1, 14, 0.0, 1.0, 16, 8);
        let global = evaluate_preview_with(&req_global, &src).expect("global");

        // Zoom onto the exact north-west quadrant [-180..0 lon, 0..+90 lat] at half dimensions (8x4):
        // every cell center coincides with global cells [0..8, 0..4] bit-for-bit!
        let nw = MapViewport { lat_min_deg: 0.0, lat_max_deg: 90.0, lon_min_deg: -180.0, lon_span_deg: 180.0 };
        req_global.viewport = nw;
        req_global.width = 8;
        req_global.height = 4;
        let zoomed_a = evaluate_preview_with(&req_global, &src).expect("zoomed a");
        let zoomed_b = evaluate_preview_with(&req_global, &src).expect("zoomed b");
        assert_eq!(zoomed_a, zoomed_b, "region-zoom preview must be bit-exact deterministic");
        assert_eq!(zoomed_a.viewport, nw);
        for row in 0..4 {
            for col in 0..8 {
                assert_eq!(
                    zoomed_a.cells[row * 8 + col],
                    global.cells[row * 16 + col],
                    "zoomed cell ({col},{row}) must match global cell at identical coordinate"
                );
            }
        }
    }
}
