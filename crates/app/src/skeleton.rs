//! The walking skeleton: generator -> FramePlan -> GPU executor -> pixels, driven from all three run modes (the `generate` and `test-render` modes and the shared options).

use crate::worldfield::WorldTerrain;
use crate::{err, Options};
use planet_core::cube::{FaceMapping, TangentWarp};
use planet_core::{Face, PlanetFixed, Side, TileId, Vec3};
use planet_frame::{plan_tiles, DebugView, FramePlan, PlanRequest, ReproBundle};
use planet_generators::{generate_tile, TileData, GENERATOR_VERSION, IMPLEMENTATION_ID};
use planet_render::{execute, AdapterPolicy, ExecStats, GpuContext, RgbaFrame, TileResource};
use std::io::Write;
use std::path::Path;
use std::time::Instant;

const FRAME_SIZE: (u32, u32) = (256, 128);
pub(crate) const RADIUS_M: f64 = planet_core::EARTH_RADIUS_M;

/// `FACE,LEVEL,X,Y`
pub fn parse_tile(s: &str) -> Result<TileId, String> {
    let p: Vec<&str> = s.split(',').collect();
    let [f, l, x, y] = p.as_slice() else {
        return Err(format!("--tile expects FACE,LEVEL,X,Y, got '{s}'"));
    };
    let n = |v: &str| v.trim().parse::<u32>().map_err(|e| format!("--tile '{s}': {e}"));
    TileId::new(Face(n(f)? as u8), n(l)? as u8, n(x)?, n(y)?)
        .ok_or_else(|| format!("--tile '{s}' is not a valid tile (face 0..5, level 0..28, x and y below 2^level)"))
}

fn default_tiles() -> Vec<TileId> {
    let a = TileId::new(Face(3), 3, 5, 2).expect("valid");
    vec![a, a.neighbor(&TangentWarp, Side::East)]
}

fn tiles_of(o: &Options) -> Result<Vec<TileId>, String> {
    if o.tiles.is_empty() {
        Ok(default_tiles())
    } else {
        o.tiles.iter().map(|t| parse_tile(t)).collect()
    }
}

fn request_of(o: &Options) -> Result<PlanRequest, String> {
    let view = DebugView::parse(&o.view).ok_or_else(|| format!("--view must be face, tile-id or height, got '{}'", o.view))?;
    Ok(PlanRequest {
        tiles: tiles_of(o)?,
        // A fixed camera 12,000 km from the centre; the skeleton only needs a defined origin for camera-relative values.
        camera: PlanetFixed(Vec3::new(12.0e6, 1.0e6, -3.0e6)),
        size: FRAME_SIZE,
        view,
        radius_m: RADIUS_M,
        face_mapping: TangentWarp.id().to_string(),
    })
}

fn run_plan(ctx: &GpuContext, plan: &FramePlan, tiles: &[TileData]) -> Result<(RgbaFrame, ExecStats), String> {
    let resources: Vec<TileResource> = tiles.iter().map(|t| TileResource { id: t.id, res: t.res, heights: &t.heights }).collect();
    execute(ctx, plan, &resources).map_err(|e| e.to_string())
}

fn write_frame(frame: &RgbaFrame, path: &Path, out: &mut dyn Write) -> Result<(), String> {
    frame.write_png(path).map_err(|e| format!("writing {}: {e}", path.display()))?;
    writeln!(out, "wrote {}", path.display()).map_err(err)
}

pub fn render_tiles(ctx: &GpuContext, o: &Options, out: &mut dyn Write) -> Result<(), String> {
    let request = request_of(o)?;
    let plan = plan_tiles(&request).map_err(|e| e.to_string())?;
    let tiles: Vec<TileData> = request.tiles.iter().map(|&id| generate_tile(o.seed, &TangentWarp, id, o.res)).collect();
    let (frame, stats) = run_plan(ctx, &plan, &tiles)?;
    writeln!(
        out,
        "plan {:016x}: {} draws, {} draw calls, {} texture bytes",
        plan.plan_hash(),
        plan.draws.len(),
        stats.draw_calls,
        stats.texture_bytes_uploaded
    )
    .map_err(err)?;
    if let Some(path) = &o.out {
        write_frame(&frame, path, out)?;
    }
    if let Some(path) = &o.bundle_out {
        let single_def = planet_world_def::WorldDefinition::single_planet(RADIUS_M, o.seed);
        let bundle = ReproBundle {
            generator_version: GENERATOR_VERSION,
            implementation_id: IMPLEMENTATION_ID.to_string(),
            seed: o.seed,
            res: o.res,
            definition_hash: definition_hash(o.seed, RADIUS_M),
            // The seed-only planet has no table and no region: the preset's material hash (WDEF-022, CON-19).
            material_hash: Some(planet_generators::surface_material::surface_material_hash(&single_def, planet_world_def::BodyId::PLANET)),
            // The cover kind table hash of the body (WDEF-024, ADR 0145 point 7, CON-19).
            cover_hash: Some(single_def.cover(planet_world_def::BodyId::PLANET).content_hash()),
            // Compact alphanumeric build hash (< 16 chars; VIEW-085, CON-19).
            build_hash: Some(crate::buildinfo::short_hash()),
            adapter: ctx.adapter_key(),
            request,
            plan,
        };
        std::fs::write(path, bundle.to_text()).map_err(|e| format!("writing {}: {e}", path.display()))?;
        writeln!(out, "wrote repro bundle {}", path.display()).map_err(err)?;
    }
    Ok(())
}

/// `editor --offscreen`: the same skeleton as the viewer will run, without a window (the window arrives in M2).
pub fn render_offscreen(o: &Options, out: &mut dyn Write) -> Result<(), String> {
    let ctx = GpuContext::new(o.adapter.unwrap_or(AdapterPolicy::Software)).map_err(|e| e.to_string())?;
    writeln!(out, "{}", ctx.adapter_log_line()).map_err(err)?;
    if let Some(bundle) = &o.repro {
        return replay(&ctx, bundle, o.out.as_deref(), o.store.as_deref(), out);
    }
    render_tiles(&ctx, o, out)
}

/// Hash of the definition a seed and radius describe: the single planet (WDEF-003). Bundles of the seed-only runs mean the
/// reference field (`cpu-ref-height-v2`) by this hash although the definition names no field: replay re-plans with it. Bundles record it; this build can
/// rebuild only that definition, so replay checks the recorded hash against it.
fn definition_hash(seed: u64, radius_m: f64) -> u64 {
    planet_world_def::WorldDefinition::single_planet(radius_m, seed).hash()
}

/// Refuse a bundle recorded against a definition this build cannot rebuild (CON-19): a hash of zero predates the
/// definition, any other hash must equal the single planet of the recorded seed and radius.
fn check_definition(recorded: u64, seed: u64, radius_m: f64) -> Result<(), String> {
    let rebuilt = definition_hash(seed, radius_m);
    if recorded == rebuilt {
        return Ok(());
    }
    if recorded == 0 {
        return Err(format!(
            "bundle records no definition hash (it predates the WorldDefinition); this build rebuilds the single planet of seed {seed} as {rebuilt:016x}: record the bundle again"
        ));
    }
    Err(format!(
        "bundle was recorded against definition {recorded:016x}, but this build can only rebuild the single planet of seed {seed} and radius {radius_m} m ({rebuilt:016x}); the definition store arrives with authored layers"
    ))
}

/// Replay a repro bundle: refuse on version mismatch, rebuild the plan from the recorded request, compare, render.
pub fn replay(ctx: &GpuContext, path: &Path, png: Option<&Path>, store: Option<&Path>, out: &mut dyn Write) -> Result<(), String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("reading {}: {e}", path.display()))?;
    if text.starts_with("planet-terrain-repro") {
        return replay_terrain(ctx, &text, path, png, store, out);
    }
    let b = ReproBundle::from_text(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    if b.generator_version != GENERATOR_VERSION || b.implementation_id != IMPLEMENTATION_ID {
        return Err(format!(
            "bundle was recorded with generator {} ({}), this build has {} ({}); check out the matching commit to replay it",
            b.generator_version, b.implementation_id, GENERATOR_VERSION, IMPLEMENTATION_ID
        ));
    }
    check_definition(b.definition_hash, b.seed, RADIUS_M)?;
    let rebuilt = plan_tiles(&b.request).map_err(|e| e.to_string())?;
    let diff = rebuilt.diff(&b.plan);
    if diff.is_empty() && rebuilt.plan_hash() != b.plan.plan_hash() {
        return Err(format!(
            "replayed plan hash {:016x} differs from the recorded {:016x} although no field differs: the plan text form changed",
            rebuilt.plan_hash(),
            b.plan.plan_hash()
        ));
    }
    if !diff.is_empty() {
        return Err(format!("replayed plan differs from the recorded plan:\n  {}", diff.join("\n  ")));
    }
    writeln!(out, "replay: plan identical ({:016x}), recorded on adapter {}", rebuilt.plan_hash(), b.adapter).map_err(err)?;
    let map = planet_frame::plan::face_mapping_by_id(&b.request.face_mapping)
        .ok_or_else(|| format!("unknown face mapping '{}'", b.request.face_mapping))?;
    let tiles: Vec<TileData> = b.request.tiles.iter().map(|&id| generate_tile(b.seed, map.as_ref(), id, b.res)).collect();
    let (frame, stats) = run_plan(ctx, &rebuilt, &tiles)?;
    writeln!(out, "replay: {} draw calls", stats.draw_calls).map_err(err)?;
    if let Some(p) = png {
        write_frame(&frame, p, out)?;
    }
    Ok(())
}

/// `generate`: headless CPU generation of one tile with its hash, height map and optionally the face net.
pub fn generate(o: &Options, out: &mut dyn Write) -> Result<(), String> {
    if o.repro.is_some() || o.bundle_out.is_some() {
        return Err("generate has no frames: --repro and --bundle belong to test-render and editor --offscreen".into());
    }
    if let Some(path) = &o.manifest {
        if !o.tiles.is_empty() || o.out.is_some() || o.face_net.is_some() {
            return Err("--manifest writes a fixed tile set; it excludes --tile, --out and --face-net".into());
        }
        if let Some(f) = crate::STORE_OPTIONS.iter().find(|f| o.given.contains(**f)) {
            return Err(format!("--manifest writes a fixed tile set; it excludes {f} (a tile store option)"));
        }
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("creating {}: {e}", dir.display()))?;
        }
        let text = crate::manifest::full_manifest();
        std::fs::write(path, &text).map_err(|e| format!("writing {}: {e}", path.display()))?;
        return writeln!(out, "wrote {} ({} lines)", path.display(), text.lines().count()).map_err(err);
    }
    if o.pipeline_json.is_some() {
        return generate_pipeline_json(o, out);
    }
    if o.commit.is_some() {
        return crate::check_commit_options(o);
    }
    if (o.class_source || o.legacy_source)
        && o.global_dir.is_none()
        && o.verify_global.is_none()
        && o.prefill_dir.is_none()
        && o.coupled_run.is_none()
        && o.coarse_horizon.is_none()
        && o.plan_check.is_none()
    {
        return Err(
            "--class-source and --legacy-source apply to --global-dir, --verify-global, --prefill-dir, --coupled-run, --coarse-horizon and --plan-check only (and to the viewer's store)"
                .into(),
        );
    }
    if o.compact_cache.is_some() {
        return compact_cache(o, out);
    }
    if o.coarse_horizon.is_some() {
        return crate::horizonworld::generate_coarse_horizon(o, out);
    }
    if o.coupled_run.is_some() {
        return crate::coupledworld::generate_coupled_run(o, out);
    }
    if o.plan_check.is_some() {
        return crate::plancheck::plan_check(o, out);
    }
    if o.prefill_dir.is_some() {
        if o.global_dir.is_some() {
            return Err("--prefill-dir and --global-dir are separate commands: --global-dir pre-fills after the bake by itself".into());
        }
        return crate::prefill::prefill_dir(o, out);
    }
    if o.prefill_levels.is_some() && o.global_dir.is_none() {
        return Err("--prefill-levels applies to --global-dir (the pre-fill after the bake) and to --prefill-dir".into());
    }
    if o.lithology_preview.is_some() {
        return generate_lithology_preview(o, out);
    }
    if o.uplift_preview.is_some() {
        return generate_uplift_preview(o, out);
    }
    if o.climate_preview.is_some() {
        return generate_climate_preview(o, out);
    }
    if o.arid_preview.is_some() {
        return generate_arid_preview(o, out);
    }
    if o.shelf_preview.is_some() {
        return generate_shelf_preview(o, out);
    }
    if o.ice_preview.is_some() {
        return generate_ice_preview(o, out);
    }
    if o.given.contains("--fine-lattice") {
        return Err("--fine-lattice applies to --climate-preview".into());
    }
    if o.given.contains("--km") {
        return Err(
            "--km applies to --lithology-preview, --uplift-preview, --climate-preview, --arid-preview, --shelf-preview or --ice-preview"
                .into(),
        );
    }
    if o.global_dir.is_some() || o.verify_global.is_some() || o.global_products.is_some() {
        return generate_global(o, out);
    }
    if o.cap_bytes.is_some() {
        return Err("--cap-bytes belongs to --compact-cache".into());
    }
    if o.cache_dir.is_some() || o.verify_cache.is_some() {
        return generate_store(o, out);
    }
    if let Some(f) = crate::STORE_OPTIONS.iter().find(|f| o.given.contains(**f)) {
        return Err(format!("{f} belongs to the tile store commands: use it with --cache-dir (and --region) or --verify-cache"));
    }
    let id = tiles_of(o)?[0];
    let tile = generate_tile(o.seed, &TangentWarp, id, o.res);
    writeln!(
        out,
        "tile {:#018x} face {} level {} ({}, {}): content hash {:016x}, cache key {:016x}",
        id.raw(),
        id.face().0,
        id.level(),
        id.x(),
        id.y(),
        tile.content_hash(),
        planet_generators::cache_key(&TangentWarp, o.seed, id, o.res)
    )
    .map_err(err)?;
    if let Some(path) = &o.out {
        planet_generators::dump::tile_height_map(&tile).write_png(path).map_err(|e| format!("writing {}: {e}", path.display()))?;
        writeln!(out, "wrote {}", path.display()).map_err(err)?;
    }
    if let Some(path) = &o.face_net {
        planet_generators::dump::face_net(&TangentWarp, 128, 2).write_png(path).map_err(|e| format!("writing {}: {e}", path.display()))?;
        writeln!(out, "wrote {}", path.display()).map_err(err)?;
    }
    Ok(())
}

/// `generate --pipeline-json OUT [--seed N | --world F] [--erosion on|off] [--channels on|off]` (BUILD-063): resolves the definition's
/// live `HeightField` chain via [`planet_generators::chain::field_chain_erosion`] over zero-IO handles, walks `upstream()`, and writes JSON.
fn generate_pipeline_json(o: &Options, out: &mut dyn Write) -> Result<(), String> {
    crate::check_commit_options(o)?;
    let path = o.pipeline_json.as_ref().expect("the option is given");
    const CLASH: [&str; 35] = [
        "--tile",
        "--out",
        "--face-net",
        "--manifest",
        "--smoke",
        "--cache-dir",
        "--verify-cache",
        "--compact-cache",
        "--cap-bytes",
        "--region",
        "--res",
        "--global-dir",
        "--verify-global",
        "--global-products",
        "--coupled-run",
        "--coarse-horizon",
        "--plan-check",
        "--prefill-dir",
        "--prefill-levels",
        "--lithology-preview",
        "--uplift-preview",
        "--climate-preview",
        "--arid-preview",
        "--shelf-preview",
        "--ice-preview",
        "--fine-lattice",
        "--km",
        "--global-res",
        "--threads",
        "--sample",
        "--allow-stale",
        "--class-source",
        "--legacy-source",
        "--erosion-store",
        "--erosion-unchecked",
    ];
    let clash: Vec<&str> = CLASH.iter().copied().filter(|f| o.given.contains(*f)).collect();
    if !clash.is_empty() {
        return Err(format!("--pipeline-json excludes {}", clash.join(", ")));
    }
    if o.given.contains("--world") && o.given.contains("--seed") {
        return Err("--world and --seed both name the definition: give one".into());
    }
    let def = std::sync::Arc::new(match &o.world {
        Some(p) => {
            let text = std::fs::read_to_string(p).map_err(|e| format!("reading {}: {e}", p.display()))?;
            planet_world_def::toml_io::parse_definition(&text).map_err(|e| format!("{}: {e}", p.display()))?
        }
        None => crate::worldfield::default_world(o.seed, RADIUS_M),
    });
    let ctx = planet_world_def::GenContext::new(&def);
    let radius_m = ctx.body_radius_m(planet_world_def::BodyId::PLANET).map_err(|e| format!("the body of the definition: {e}"))?;
    let sea_level_m = def.sea(planet_world_def::BodyId::PLANET).map_err(|e| format!("the sea of the definition: {e}"))?.level_m;
    let (kind, erosion, switches) = if o.commit.is_some() {
        let kind = planet_generators::height_fields::HeightFieldKind::ErodedC1;
        let sw = planet_generators::pipeline_catalog::metadata_erosion_switch(radius_m, sea_level_m, false, false)?;
        let switches = planet_generators::pipeline_catalog::switches_for_commit(&def, true)?;
        (kind, Some(sw), switches)
    } else {
        let kind = planet_generators::height_fields::resolve(&def).map_err(|e| e.to_string())?;
        let erosion = if o.erosion {
            Some(planet_generators::pipeline_catalog::metadata_erosion_switch(radius_m, sea_level_m, true, o.channels)?)
        } else {
            None
        };
        let switches = planet_generators::pipeline_catalog::switches_for_definition(&def, true, erosion.as_ref())?;
        (kind, erosion, switches)
    };
    let field =
        planet_generators::chain::field_chain_erosion(kind, &def, &planet_generators::chain::NoBake, [0u8; 16], true, erosion.as_ref())?;
    let expected = planet_generators::pipeline_catalog::resolve_runtime_chain(&switches)?;
    let walked = planet_generators::pipeline_catalog::walk_height_field(field.as_ref());
    if walked != expected {
        return Err("internal mismatch: walked height-field chain differed from pipeline_catalog resolution".into());
    }
    let json = planet_generators::pipeline_catalog::resolved_world_json(&def, &switches, &walked);
    if path == Path::new("-") {
        out.write_all(json.as_bytes()).map_err(err)?;
    } else {
        if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(dir).map_err(|e| format!("creating {}: {e}", dir.display()))?;
        }
        std::fs::write(path, &json).map_err(|e| format!("writing {}: {e}", path.display()))?;
        writeln!(out, "wrote {} ({} lines)", path.display(), json.lines().count()).map_err(err)?;
    }
    Ok(())
}

/// The definition `generate --cache-dir` and `--verify-cache` work on: a TOML file, or the default single planet.
fn world_of(o: &Options) -> Result<planet_cache::tiles::World, String> {
    let def = match &o.world {
        Some(path) => {
            let text = std::fs::read_to_string(path).map_err(|e| format!("reading {}: {e}", path.display()))?;
            planet_world_def::toml_io::parse_definition(&text).map_err(|e| format!("{}: {e}", path.display()))?
        }
        None => planet_world_def::WorldDefinition::single_planet(RADIUS_M, o.seed),
    };
    planet_cache::tiles::World::from_definition(&def).map_err(|e| format!("the definition cannot be generated: {e}"))
}

/// The definition of the global commands: a TOML file, or the default single planet.
pub(crate) fn global_world_of(o: &Options) -> Result<planet_cache::global_store::GlobalWorld, String> {
    let def = match &o.world {
        Some(path) => {
            let text = std::fs::read_to_string(path).map_err(|e| format!("reading {}: {e}", path.display()))?;
            planet_world_def::toml_io::parse_definition(&text).map_err(|e| format!("{}: {e}", path.display()))?
        }
        None => planet_world_def::WorldDefinition::single_planet(RADIUS_M, o.seed),
    };
    let world =
        planet_cache::global_store::GlobalWorld::from_definition(&def).map_err(|e| format!("the definition cannot be generated: {e}"))?;
    if !o.class_source {
        return Ok(world);
    }
    // The class source's lattice is built once, on the threads of the run (the same result for any count).
    let threads = planet_streaming::topology::bake_threads(o.threads)?.0;
    let inputs = planet_cache::global_store::class_inputs(&def, world.seed(), threads);
    Ok(world.with_class_source(inputs))
}

/// `generate --lithology-preview DIR [--seed N | --world F] [--km N] [--threads N]` (GEN-122): the preview of the lithology field (ADR 0102, GEN-116) with no GPU: equirectangular maps of the
/// hardness, the strata (the erodibility at the surface and 200 m below it, caprock black) and the soluble flag, a vertical cross-section of the strata through a mountain belt into a basin, and
/// `lithology.txt` with the shares and the band thickness against the carve's per-step change. The images show the lithology field, an input of the carve, not terrain.
fn generate_lithology_preview(o: &Options, out: &mut dyn Write) -> Result<(), String> {
    let dir = o.lithology_preview.as_ref().expect("the option is given");
    let clash: Vec<&str> = [
        "--tile",
        "--out",
        "--face-net",
        "--manifest",
        "--smoke",
        "--cache-dir",
        "--verify-cache",
        "--region",
        "--res",
        "--global-dir",
        "--verify-global",
        "--global-products",
        "--uplift-preview",
        "--climate-preview",
        "--arid-preview",
        "--shelf-preview",
        "--ice-preview",
    ]
    .into_iter()
    .filter(|f| o.given.contains(*f))
    .collect();
    if !clash.is_empty() {
        return Err(format!("--lithology-preview excludes {}", clash.join(", ")));
    }
    if o.given.contains("--world") && o.given.contains("--seed") {
        return Err("--world and --seed both name the definition: give one".into());
    }
    let (threads, _) = planet_streaming::topology::bake_threads(o.threads)?;
    let world = global_world_of(o)?;
    let started = std::time::Instant::now();
    let source = planet_generators::classes::ClassSource::new(world.seed()).with_least_ocean(world.sea().min_area_fraction);
    let lithology = planet_generators::lithology::Lithology::new(&source, threads);
    let preview = planet_generators::lithology_preview::preview(&source, &lithology, o.preview_km, threads);
    planet_generators::lithology_preview::write(dir, &preview).map_err(|e| format!("writing {}: {e}", dir.display()))?;
    writeln!(
        out,
        "lithology preview (lithology field, an input of the carve, not terrain): seed {}, {} km a pixel, version {}, written to {} in {:.1} s",
        world.seed(),
        o.preview_km,
        planet_generators::lithology::LITHOLOGY_VERSION,
        dir.display(),
        started.elapsed().as_secs_f64()
    )
    .map_err(err)
}

/// `generate --uplift-preview DIR [--seed N | --world F] [--km N] [--threads N]` (GEN-125): the preview of the uplift field (GEN-123) with no GPU: equirectangular maps of the uplift and of the
/// uplift over the lithology's erodibility at the surface, a section from an active belt over a back-arc to a craton, and `uplift.txt` with the mean, the quantiles and the shares by term.
/// The images show the uplift field, an input of the carve, not terrain.
fn generate_uplift_preview(o: &Options, out: &mut dyn Write) -> Result<(), String> {
    let dir = o.uplift_preview.as_ref().expect("the option is given");
    let clash: Vec<&str> = [
        "--tile",
        "--out",
        "--face-net",
        "--manifest",
        "--smoke",
        "--cache-dir",
        "--verify-cache",
        "--region",
        "--res",
        "--global-dir",
        "--verify-global",
        "--global-products",
        "--lithology-preview",
        "--climate-preview",
        "--arid-preview",
        "--shelf-preview",
        "--ice-preview",
    ]
    .into_iter()
    .filter(|f| o.given.contains(*f))
    .collect();
    if !clash.is_empty() {
        return Err(format!("--uplift-preview excludes {}", clash.join(", ")));
    }
    if o.given.contains("--world") && o.given.contains("--seed") {
        return Err("--world and --seed both name the definition: give one".into());
    }
    let (threads, _) = planet_streaming::topology::bake_threads(o.threads)?;
    let world = global_world_of(o)?;
    let started = std::time::Instant::now();
    let source = planet_generators::classes::ClassSource::new(world.seed()).with_least_ocean(world.sea().min_area_fraction);
    let lithology = planet_generators::lithology::Lithology::new(&source, threads);
    let uplift = planet_generators::uplift::Uplift::new(world.seed());
    let preview = planet_generators::uplift_preview::preview(&source, &lithology, &uplift, o.preview_km, threads);
    planet_generators::uplift_preview::write(dir, &preview).map_err(|e| format!("writing {}: {e}", dir.display()))?;
    writeln!(
        out,
        "uplift preview (uplift field, an input of the carve, not terrain): seed {}, {} km a pixel, version {}, written to {} in {:.1} s",
        world.seed(),
        o.preview_km,
        planet_generators::uplift::UPLIFT_VERSION,
        dir.display(),
        started.elapsed().as_secs_f64()
    )
    .map_err(err)
}

/// `generate --climate-preview DIR [--seed N | --world F] [--km N] [--fine-lattice N] [--threads N]` (GEN-130): the preview of the orographic climate (GEN-117) with no GPU: maps of the precipitation with the
/// annual wind and with two seasons, aridity, seasonality and the wind of both seasons, the material colour at four regions, and `orography.txt` with the land shares by aridity class and the windward and lee
/// precipitation ratios across belts (also on a lattice of `--fine-lattice` cells a face edge). The images show the climate, an input of the bake, not terrain.
fn generate_climate_preview(o: &Options, out: &mut dyn Write) -> Result<(), String> {
    let dir = o.climate_preview.as_ref().expect("the option is given");
    let clash: Vec<&str> = [
        "--tile",
        "--out",
        "--face-net",
        "--manifest",
        "--smoke",
        "--cache-dir",
        "--verify-cache",
        "--region",
        "--res",
        "--global-dir",
        "--verify-global",
        "--global-products",
        "--lithology-preview",
        "--uplift-preview",
        "--arid-preview",
        "--shelf-preview",
        "--ice-preview",
    ]
    .into_iter()
    .filter(|f| o.given.contains(*f))
    .collect();
    if !clash.is_empty() {
        return Err(format!("--climate-preview excludes {}", clash.join(", ")));
    }
    if o.given.contains("--world") && o.given.contains("--seed") {
        return Err("--world and --seed both name the definition: give one".into());
    }
    let (threads, _) = planet_streaming::topology::bake_threads(o.threads)?;
    let world = global_world_of(o)?;
    let started = std::time::Instant::now();
    let source = planet_generators::classes::ClassSource::new(world.seed()).with_least_ocean(world.sea().min_area_fraction);
    let provinces = planet_generators::lithology::ProvinceLattice::build(&source, threads);
    let seed = world.seed();
    let climate = planet_generators::orography::Orography::new(seed, &source, threads);
    let fine = o
        .fine_lattice
        .map(|n| planet_generators::orography::Orography::build(seed, &source, n, &planet_generators::orography::SEASONS, threads));
    let preview = planet_generators::orography_preview::preview(&source, seed, &provinces, &climate, o.preview_km, fine.as_ref(), threads);
    planet_generators::orography_preview::write(dir, &preview).map_err(|e| format!("writing {}: {e}", dir.display()))?;
    writeln!(
        out,
        "climate preview (orographic climate, an input of the bake, not terrain): seed {seed}, {} km a pixel, lattice {} cells, version {}, written to {} in {:.1} s",
        o.preview_km,
        climate.cells(),
        planet_generators::orography::OROGRAPHY_VERSION,
        dir.display(),
        started.elapsed().as_secs_f64()
    )
    .map_err(err)
}

/// `generate --arid-preview DIR [--seed N | --world F] [--km N] [--threads N]` (GEN-128): the preview of the arid class rules with no GPU: the class map with and without the rules, the weights of badlands and
/// sand sea, `arid.txt` with the land shares of every class against Earth's, the step of the blended `k` before and after, and the class weights at the terrain scorecard's Badlands and Erg Chebbi sites.
/// The images show the class weights, an input of the bake, not terrain.
fn generate_arid_preview(o: &Options, out: &mut dyn Write) -> Result<(), String> {
    let dir = o.arid_preview.as_ref().expect("the option is given");
    let clash: Vec<&str> = [
        "--tile",
        "--out",
        "--face-net",
        "--manifest",
        "--smoke",
        "--cache-dir",
        "--verify-cache",
        "--region",
        "--res",
        "--global-dir",
        "--verify-global",
        "--global-products",
        "--lithology-preview",
        "--uplift-preview",
        "--climate-preview",
        "--shelf-preview",
        "--ice-preview",
        "--fine-lattice",
    ]
    .into_iter()
    .filter(|f| o.given.contains(*f))
    .collect();
    if !clash.is_empty() {
        return Err(format!("--arid-preview excludes {}", clash.join(", ")));
    }
    if o.given.contains("--world") && o.given.contains("--seed") {
        return Err("--world and --seed both name the definition: give one".into());
    }
    let (threads, _) = planet_streaming::topology::bake_threads(o.threads)?;
    let world = global_world_of(o)?;
    let started = std::time::Instant::now();
    let inputs = planet_generators::bake::inputs::BakeInputs::with_least_ocean(world.seed(), world.sea().min_area_fraction, threads);
    let preview = planet_generators::arid_preview::preview(&inputs, o.preview_km, threads);
    // The scorecard's arid landforms and their generator sites (TEST-079): the class weights there before and after the rules.
    let mut sites = String::from(
        "class weights at the terrain scorecard's arid sites (the sites file, before -> after the rules):
",
    );
    let landforms = crate::terrainscore::parse_sites(include_str!("../data/terrain-score-sites.toml"))?;
    for l in landforms.iter().filter(|l| l.name == "Badlands" || l.name.starts_with("Erg Chebbi")) {
        sites.push_str(&format!(
            "{} (real tile {}):
",
            l.name, l.tile
        ));
        for (lat, lon) in &l.sites {
            sites.push_str(&planet_generators::arid_preview::site_line(&inputs, *lat, *lon));
        }
    }
    sites.push_str("the terrain scorecard itself (`cargo xtask terrain-score`) reads a baked store; stores baked before this change are refused by their keys, so its before and after wait for the re-baked store
");
    planet_generators::arid_preview::write(dir, &preview, &sites).map_err(|e| format!("writing {}: {e}", dir.display()))?;
    writeln!(
        out,
        "arid preview (class weights, an input of the bake, not terrain): seed {}, {} km a pixel, rules version {}, written to {} in {:.1} s",
        world.seed(),
        o.preview_km,
        planet_generators::arid::ARID_RULES_VERSION,
        dir.display(),
        started.elapsed().as_secs_f64()
    )
    .map_err(err)
}

/// `generate --shelf-preview DIR [--seed N | --world F] [--km N] [--threads N]` (GEN-118): the preview of the shelf profile with no GPU: the bathymetry map, a passive and an active coast region at 2 km and
/// 10 km a pixel, and `shelf.txt` with the shelf share of the ocean and, by margin type, the distance from the coast of the field to the shelf break and to the foot of the slope against Earth's. The images show the class source's base
/// elevation, an input of the bake, not terrain.
fn generate_shelf_preview(o: &Options, out: &mut dyn Write) -> Result<(), String> {
    let dir = o.shelf_preview.as_ref().expect("the option is given");
    let clash: Vec<&str> = [
        "--tile",
        "--out",
        "--face-net",
        "--manifest",
        "--smoke",
        "--cache-dir",
        "--verify-cache",
        "--region",
        "--res",
        "--global-dir",
        "--verify-global",
        "--global-products",
        "--lithology-preview",
        "--uplift-preview",
        "--climate-preview",
        "--arid-preview",
        "--ice-preview",
        "--fine-lattice",
    ]
    .into_iter()
    .filter(|f| o.given.contains(*f))
    .collect();
    if !clash.is_empty() {
        return Err(format!("--shelf-preview excludes {}", clash.join(", ")));
    }
    if o.given.contains("--world") && o.given.contains("--seed") {
        return Err("--world and --seed both name the definition: give one".into());
    }
    let (threads, _) = planet_streaming::topology::bake_threads(o.threads)?;
    let world = global_world_of(o)?;
    let started = std::time::Instant::now();
    let source = planet_generators::classes::ClassSource::new(world.seed()).with_least_ocean(world.sea().min_area_fraction);
    let preview = planet_generators::shelf_preview::preview(&source, o.preview_km, threads);
    planet_generators::shelf_preview::write(dir, &preview).map_err(|e| format!("writing {}: {e}", dir.display()))?;
    writeln!(
        out,
        "shelf preview (the base elevation of the class source, an input of the bake, not terrain): seed {}, {} km a pixel, written to {} in {:.1} s",
        world.seed(),
        o.preview_km,
        dir.display(),
        started.elapsed().as_secs_f64()
    )
    .map_err(err)
}

/// `generate --ice-preview DIR [--seed N | --world F] [--km N] [--threads N]` (GEN-134): the preview of the ice history with no GPU: the ice-extent and equilibrium-line maps, `ice.txt` with the land share
/// under ice against the glacial maximum of Earth and the equilibrium-line quantiles, and the ice cover at the terrain scorecard's Scottish Highlands and Alps generator sites. The images show the
/// ice history, an input of the bake, not terrain.
fn generate_ice_preview(o: &Options, out: &mut dyn Write) -> Result<(), String> {
    let dir = o.ice_preview.as_ref().expect("the option is given");
    let clash: Vec<&str> = [
        "--tile",
        "--out",
        "--face-net",
        "--manifest",
        "--smoke",
        "--cache-dir",
        "--verify-cache",
        "--region",
        "--res",
        "--global-dir",
        "--verify-global",
        "--global-products",
        "--lithology-preview",
        "--uplift-preview",
        "--climate-preview",
        "--arid-preview",
        "--shelf-preview",
        "--fine-lattice",
    ]
    .into_iter()
    .filter(|f| o.given.contains(*f))
    .collect();
    if !clash.is_empty() {
        return Err(format!("--ice-preview excludes {}", clash.join(", ")));
    }
    if o.given.contains("--world") && o.given.contains("--seed") {
        return Err("--world and --seed both name the definition: give one".into());
    }
    let (threads, _) = planet_streaming::topology::bake_threads(o.threads)?;
    let world = global_world_of(o)?;
    let started = std::time::Instant::now();
    let inputs = planet_generators::bake::inputs::BakeInputs::with_least_ocean(world.seed(), world.sea().min_area_fraction, threads);
    let history = planet_generators::ice::IceHistory::earth();
    let preview = planet_generators::ice_preview::preview(&inputs, &history, o.preview_km, threads);
    let mut sites = String::from(
        "ice cover at the terrain scorecard's glaciated sites (the sites file, matched on the old world; the Sognefjord is not among them):
",
    );
    let landforms = crate::terrainscore::parse_sites(include_str!("../data/terrain-score-sites.toml"))?;
    for l in landforms.iter().filter(|l| l.name == "Scottish Highlands" || l.name.starts_with("Alps")) {
        sites.push_str(&format!(
            "{} (real tile {}):
",
            l.name, l.tile
        ));
        for (lat, lon) in &l.sites {
            sites.push_str(&planet_generators::ice_preview::site_line(&inputs, &history, *lat, *lon));
        }
    }
    sites.push_str("the gate's three reference sites at their real coordinates (the generator world is not Earth: sea there reads as no ice; the highlands class above is the proxy):
");
    for (name, lat, lon) in [("Sognefjord", 61.1, 6.6), ("Scottish Highlands", 57.0, -4.5), ("Alps", 46.5, 10.5)] {
        sites.push_str(&format!(
            "{name}:
"
        ));
        sites.push_str(&planet_generators::ice_preview::site_line(&inputs, &history, lat, lon));
    }
    planet_generators::ice_preview::write(dir, &preview, &sites).map_err(|e| format!("writing {}: {e}", dir.display()))?;
    writeln!(
        out,
        "ice preview (the ice history, an input of the bake, not terrain): seed {}, {} km a pixel, version {}, written to {} in {:.1} s",
        world.seed(),
        o.preview_km,
        planet_generators::ice::ICE_VERSION,
        dir.display(),
        started.elapsed().as_secs_f64()
    )
    .map_err(err)
}

/// `generate --global-dir DIR`: bake the global-coarse field (continents, elevation, climate) into a tile store as blocks and
/// print the time per sample. `--verify-global DIR`: regenerate a sample of the stored blocks and compare.
/// `--global-products DIR`: write cube-net and map images of an in-memory bake for review.
fn generate_global(o: &Options, out: &mut dyn Write) -> Result<(), String> {
    let modes = [o.global_dir.is_some(), o.verify_global.is_some(), o.global_products.is_some()];
    if modes.iter().filter(|m| **m).count() > 1 {
        return Err("--global-dir, --verify-global and --global-products are separate commands: give one".into());
    }
    let clash: Vec<&str> = ["--tile", "--out", "--face-net", "--manifest", "--smoke", "--cache-dir", "--verify-cache", "--region", "--res"]
        .into_iter()
        .filter(|f| o.given.contains(*f))
        .collect();
    if !clash.is_empty() {
        return Err(format!("the global bake commands exclude {}", clash.join(", ")));
    }
    if o.given.contains("--world") && o.given.contains("--seed") {
        return Err("--world and --seed both name the definition: give one".into());
    }
    let (threads, threads_note) = planet_streaming::topology::bake_threads(o.threads)?;
    let world = global_world_of(o)?;
    if let Some(dir) = &o.verify_global {
        if o.given.contains("--global-res") {
            return Err("--verify-global reads the blocks' own grid: it excludes --global-res".into());
        }
        if o.given.contains("--threads") {
            return Err("--verify-global regenerates blocks one by one: it excludes --threads".into());
        }
        if !dir.is_dir() {
            return Err(format!("{}: no such cache directory (check the path; an empty store would verify nothing)", dir.display()));
        }
        let store = planet_cache::pack::TileStore::open(dir, world.params()).map_err(|e| e.to_string())?;
        for p in store.problems() {
            writeln!(out, "WARNING: {p}").map_err(err)?;
        }
        let report = planet_cache::global_store::verify_global(&store, &world, o.sample);
        writeln!(
            out,
            "verify-global {}: checked {} of {} entries: {} match, {} stale (versions or node set changed), {} stale without a known reason, {} of another kind, {} differ, {} unreadable",
            dir.display(),
            report.checked,
            store.len(),
            report.matching,
            report.stale,
            report.unexplained_stale,
            report.unsupported,
            report.mismatches.len(),
            report.unreadable.len()
        )
        .map_err(err)?;
        for m in &report.mismatches {
            writeln!(out, "MISMATCH block {:#018x} key {} in {} at offset {}: {}", m.tile.raw(), m.key, m.pack, m.offset, m.detail)
                .map_err(err)?;
        }
        for u in &report.unreadable {
            writeln!(out, "UNREADABLE {u}").map_err(err)?;
        }
        let stale = report.stale + report.unexplained_stale;
        if report.clean() && report.compared_nothing() {
            return Err(if stale == 0 {
                format!("verify-global compared nothing: {} entries looked at, none of them a block of this definition", report.checked)
            } else if !o.allow_stale {
                format!("verify-global compared nothing: all {stale} entries are stale; check --world/--seed, or pass --allow-stale if the definition changed on purpose")
            } else {
                return Ok(());
            });
        }
        return if report.passed_allowing_stale() {
            Ok(())
        } else {
            Err(format!("verify-global found {} differing and {} unreadable entries", report.mismatches.len(), report.unreadable.len()))
        };
    }
    if o.given.contains("--sample") || o.given.contains("--allow-stale") {
        return Err("--sample and --allow-stale only apply to --verify-global".into());
    }
    if let Some(dir) = &o.global_products {
        let grid = planet_generators::global::bake(world.seed(), &TangentWarp, o.global_res, threads).map_err(|e| e.to_string())?;
        for ch in planet_generators::global::Channel::ALL {
            let path = dir.join(format!("{}-net.png", ch.name()));
            planet_generators::global::product(&grid, ch).write_png(&path).map_err(|e| format!("writing {}: {e}", path.display()))?;
            let map = dir.join(format!("{}-map.png", ch.name()));
            planet_generators::global::equirect_product(world.seed(), (o.global_res * 4).min(2048), ch)
                .write_png(&map)
                .map_err(|e| format!("writing {}: {e}", map.display()))?;
        }
        return writeln!(out, "wrote 4 cube nets and 4 maps of a {}-cell bake to {}", o.global_res, dir.display()).map_err(err);
    }
    let dir = o.global_dir.as_ref().expect("checked by the caller");
    let (level, cells) = world.layout(o.global_res).map_err(|e| e.to_string())?;
    let start = std::time::Instant::now();
    let report = planet_cache::global_store::build_global(dir, &world, o.global_res, threads, planet_cache::pack::DEFAULT_MAX_PACK_BYTES)
        .map_err(|e| e.to_string())?;
    let secs = start.elapsed().as_secs_f64();
    let edge = f64::from(cells) + 1.0;
    let samples = report.written as f64 * edge * edge;
    writeln!(
        out,
        "global bake {}: {} cells per face edge in blocks of {} (level {}): {} blocks written, {} already stored, at most {} blocks in memory; {:.1} s on {} threads ({}), {:.2} us per sample per core",
        dir.display(),
        o.global_res,
        cells,
        level,
        report.written,
        report.reused,
        report.peak_resident_blocks,
        secs,
        threads,
        threads_note,
        if samples > 0.0 { secs * threads as f64 / samples * 1e6 } else { 0.0 }
    )
    .map_err(err)?;
    // The ocean-connectivity channel (ADR 0041 point 2, STRM-023) is part of the bake.
    if report.ocean_components > 0 || report.ocean_written > 0 {
        writeln!(
            out,
            "global ocean channel: {} blocks written, {} already stored; {} sea components, {} of them ocean (area threshold {:.4} % of the surface); {:.1} s beyond the bake, {:.1} s of analysis thread time inside it, the merger held {} bytes",
            report.ocean_written,
            report.ocean_reused,
            report.ocean_components,
            report.ocean_oceans,
            world.sea().min_area_fraction * 100.0,
            report.ocean_seconds,
            report.ocean_in_bake_thread_seconds,
            report.ocean_merger_bytes
        )
        .map_err(err)?;
    } else {
        writeln!(out, "global ocean channel: {} blocks already stored under their current key, nothing recomputed", report.ocean_reused)
            .map_err(err)?;
    }
    // The wet floor (ADR 0071, STRM-032) is part of the bake.
    if report.floor_written > 0 {
        writeln!(out, "global wet floor: {} blocks written, {:.1} s from the stored blocks", report.floor_written, report.floor_seconds)
            .map_err(err)?;
    } else {
        writeln!(out, "global wet floor: already stored under its current key, nothing recomputed").map_err(err)?;
    }
    // The rain map (GEN-243, STRM-091) is part of the bake.
    if report.rain_map_written {
        writeln!(out, "global rain map: written, {:.1} s from the stored blocks", report.rain_map_seconds).map_err(err)?;
    }
    // The coarse level of the water field (ADR 0058, STRM-025) is part of the bake.
    if report.summary_written {
        writeln!(
            out,
            "global water summary: written, {} bytes, {:.1} s from the stored blocks",
            report.summary_bytes, report.summary_seconds
        )
        .map_err(err)?;
    } else {
        writeln!(out, "global water summary: already stored under its current key, nothing recomputed").map_err(err)?;
    }
    // The coarse tiles go into the same pack (STRM-021, ADR 0045 point 3): levels 0..=4 unless `--prefill-levels` says otherwise.
    crate::prefill::prefill_store(o, dir, out)
}

/// `generate --compact-cache DIR [--cap-bytes N]`: rewrite the store keeping the records the definition still produces (a
/// height tile or a global block of its current versions and node set), newest packs first when a cap applies (STRM-013).
/// Records of a kind this build does not know are kept. Takes the writer lock: an editor or a generator writing to the
/// directory makes it refuse.
fn compact_cache(o: &Options, out: &mut dyn Write) -> Result<(), String> {
    let dir = o.compact_cache.as_ref().expect("checked by the caller");
    let clash: Vec<&str> = [
        "--tile",
        "--out",
        "--face-net",
        "--manifest",
        "--smoke",
        "--cache-dir",
        "--verify-cache",
        "--region",
        "--res",
        "--sample",
        "--allow-stale",
        "--global-dir",
        "--verify-global",
        "--global-products",
        "--plan-check",
        "--global-res",
        "--threads",
    ]
    .into_iter()
    .filter(|f| o.given.contains(*f))
    .collect();
    if !clash.is_empty() {
        return Err(format!("--compact-cache takes only --world or --seed and --cap-bytes, not {}", clash.join(", ")));
    }
    if o.given.contains("--world") && o.given.contains("--seed") {
        return Err("--world and --seed both name the definition: give one".into());
    }
    if !dir.is_dir() {
        return Err(format!("{}: no such cache directory", dir.display()));
    }
    // Liveness is judged against one definition: records of any other definition's read set are dropped, so name it.
    if !o.given.contains("--world") && !o.given.contains("--seed") {
        return Err(
            "--compact-cache judges liveness against one definition and drops the records of any other: give --world <file> or --seed N"
                .into(),
        );
    }
    let world = world_of(o)?;
    let global = global_world_of(o)?;
    let which = o.world.as_ref().map_or_else(|| format!("seed {}", o.seed), |p| format!("definition {}", p.display()));
    writeln!(out, "cache-compact: live records are those of {which}").map_err(err)?;
    let live = |r: &planet_cache::pack::Record| world.is_live(r) && global.is_live(r);
    let policy = planet_cache::pack::CompactPolicy {
        live: &live,
        cap_bytes: o.cap_bytes,
        rank: &planet_cache::pack::rank_by_pack_age,
        max_pack_bytes: planet_cache::pack::DEFAULT_MAX_PACK_BYTES,
    };
    let r = planet_cache::pack::compact(dir, world.params(), &policy).map_err(|e| e.to_string())?;
    for p in &r.problems {
        writeln!(out, "WARNING: {p}").map_err(err)?;
    }
    writeln!(
        out,
        "cache-compact {}: kept {} records in {} pack(s) ({} bytes, was {} in {} pack(s) and {} of another hash version); dropped {} dead, {} superseded, {} corrupt, {} evicted for the cap; output hash {}",
        dir.display(),
        r.kept,
        r.packs_out,
        r.bytes_after,
        r.bytes_before,
        r.packs_in,
        r.dead_packs,
        r.dead,
        r.superseded,
        r.corrupt,
        r.evicted,
        r.output_hash.iter().map(|b| format!("{b:02x}")).collect::<String>()
    )
    .map_err(err)
}

/// `generate --cache-dir DIR --region F,L`: generate a face region into a tile store. `generate --verify-cache DIR`:
/// regenerate a sample of a store from the definition and compare; a mismatch fails the command.
fn generate_store(o: &Options, out: &mut dyn Write) -> Result<(), String> {
    let clash: Vec<&str> = [
        "--tile",
        "--out",
        "--face-net",
        "--manifest",
        "--smoke",
        "--global-dir",
        "--verify-global",
        "--global-products",
        "--global-res",
        "--threads",
    ]
    .into_iter()
    .filter(|f| o.given.contains(*f))
    .collect();
    if !clash.is_empty() {
        return Err(format!("--cache-dir and --verify-cache work on a tile store and exclude {}", clash.join(", ")));
    }
    if o.given.contains("--world") && o.given.contains("--seed") {
        return Err("--world and --seed both name the definition: give one".into());
    }
    let world = world_of(o)?;
    if let Some(dir) = &o.verify_cache {
        if o.cache_dir.is_some() || o.given.contains("--res") {
            return Err("--verify-cache only reads: it excludes --cache-dir, --region and --res (a tile carries its own resolution)".into());
        }
        if o.given.contains("--cache-dir") || o.given.contains("--region") {
            return Err("--verify-cache only reads: it excludes --cache-dir and --region".into());
        }
        if !dir.is_dir() {
            return Err(format!("{}: no such cache directory (check the path; an empty store would verify nothing)", dir.display()));
        }
        let store = planet_cache::pack::TileStore::open(dir, world.params()).map_err(|e| e.to_string())?;
        for p in store.problems() {
            writeln!(out, "WARNING: {p}").map_err(err)?;
        }
        let report = planet_cache::tiles::verify_store(&store, &world, o.sample);
        writeln!(
            out,
            "cache-verify {}: checked {} of {} entries: {} match, {} stale (versions or node set changed), {} stale without a known reason, {} of another kind, {} differ, {} unreadable",
            dir.display(),
            report.checked,
            store.len(),
            report.matching,
            report.stale,
            report.unexplained_stale,
            report.unsupported,
            report.mismatches.len(),
            report.unreadable.len()
        )
        .map_err(err)?;
        for m in &report.mismatches {
            writeln!(
                out,
                "MISMATCH tile {:#018x} (face {} level {} x {} y {}) key {} in {} at offset {}: {}",
                m.tile.raw(),
                m.tile.face().0,
                m.tile.level(),
                m.tile.x(),
                m.tile.y(),
                m.key,
                m.pack,
                m.offset,
                m.detail
            )
            .map_err(err)?;
        }
        for u in &report.unreadable {
            writeln!(out, "UNREADABLE {u}").map_err(err)?;
        }
        let stale = report.stale + report.unexplained_stale;
        if report.clean() && report.compared_nothing() {
            if stale == 0 {
                return Err(format!(
                    "cache-verify compared nothing: {} entries looked at, none of them a height tile of this definition (an empty store, packs of another version, or only entries of another kind); --allow-stale does not help when nothing is stale",
                    report.checked
                ));
            }
            if !o.allow_stale {
                return Err(format!(
                    "cache-verify compared nothing: all {stale} entries are stale, so the store was built from another definition (or seed) than the one given; check --world/--seed, or pass --allow-stale if the definition changed on purpose"
                ));
            }
        }
        return if report.passed_allowing_stale() {
            Ok(())
        } else {
            Err(format!("cache-verify found {} differing and {} unreadable entries", report.mismatches.len(), report.unreadable.len()))
        };
    }
    let dir = o.cache_dir.as_ref().expect("checked by the caller");
    if o.given.contains("--sample") || o.given.contains("--allow-stale") {
        return Err("--sample and --allow-stale only apply to --verify-cache".into());
    }
    let (face, level) = o.region.ok_or("--cache-dir needs --region FACE,LEVEL (which tiles to generate)")?;
    let tiles = planet_cache::tiles::region_tiles(planet_core::Face(face), level)?;
    let report = planet_cache::tiles::build_tiles(dir, &world, &tiles, o.res, planet_cache::pack::DEFAULT_MAX_PACK_BYTES)
        .map_err(|e| e.to_string())?;
    writeln!(
        out,
        "cache {}: face {face} level {level}, {} tiles at {} cells per edge: {} generated, {} already stored",
        dir.display(),
        tiles.len(),
        o.res,
        report.written,
        report.reused
    )
    .map_err(err)
}

use planet_generators::compact::CompactTile;

const TERRAIN_SIZE: (u32, u32) = (256, 192);
const TERRAIN_CELLS: u32 = 16;

/// `--scene terrain`: node selection -> TerrainPlan -> meshes -> GPU, one of the ten scripted cameras.
pub fn render_terrain(ctx: &GpuContext, o: &Options, out: &mut dyn Write) -> Result<(), String> {
    use planet_frame::{scripted_views_field, LodParams, TerrainRequest, TerrainView};
    let view = TerrainView::parse(&o.view).ok_or_else(|| {
        format!("--view must be one of face, tile-id, level, morph, height, normals, depth, relief, morph-height, got '{}'", o.view)
    })?;
    // The world's field (GEN-018); without `--world` the seed-only world, which names the reference field.
    let world = std::sync::Arc::new(WorldTerrain::of_options(o, RADIUS_M)?);
    let field = world.field()?;
    let radius_m = world.radius_m();
    if o.world.is_some() {
        writeln!(out, "{}", world.describe()).map_err(err)?;
    }
    let views = scripted_views_field(radius_m, f64::from(TERRAIN_SIZE.0) / f64::from(TERRAIN_SIZE.1), field.as_ref());
    let index = match o.script.parse::<usize>() {
        Ok(i) => i,
        Err(_) => views
            .iter()
            .position(|(n, _)| *n == o.script)
            .ok_or_else(|| format!("--script '{}' is neither an index nor one of the scripted names", o.script))?,
    };
    let (name, camera) = *views.get(index).ok_or_else(|| format!("--script {index} is out of range (0..{})", views.len()))?;
    let lod = LodParams {
        cells: TERRAIN_CELLS,
        viewport_h_px: f64::from(TERRAIN_SIZE.1),
        tau_px: 4.0,
        max_level: o.finest_level_for(TERRAIN_CELLS),
        min_level: o.min_level(),
        radius_m,
        max_height_m: LodParams::earth_1080p().max_height_m.max(field.max_abs_height_m()),
        ..LodParams::earth_1080p()
    };
    let request = TerrainRequest { camera, size: TERRAIN_SIZE, view, lod, face_mapping: TangentWarp.id().to_string(), seed: field.seed() };
    if o.pipelined {
        // The camera script: the view cold, then (with --then) a jump to another view. The loop settles on each in turn.
        let mut requests = vec![request.clone()];
        let mut shown = name;
        if let Some(then) = &o.then {
            let idx = match then.parse::<usize>() {
                Ok(i) => i,
                Err(_) => views
                    .iter()
                    .position(|(n, _)| n == then)
                    .ok_or_else(|| format!("--then '{then}' is neither an index nor one of the scripted names"))?,
            };
            let (then_name, then_camera) = *views.get(idx).ok_or_else(|| format!("--then {idx} is out of range (0..{})", views.len()))?;
            requests.push(TerrainRequest { camera: then_camera, ..request.clone() });
            shown = then_name;
        }
        let (frame, log, _summary) = crate::pipelined::run_script(ctx, &world, &requests, o.gen_workers(), o.lockstep, out)?;
        writeln!(out, "terrain {shown} ({}) pipelined: {} frames drawn", view.name(), log.len()).map_err(err)?;
        if let Some(path) = &o.out {
            write_frame(&frame, path, out)?;
        }
        if let Some(dir) = &o.out_dir {
            std::fs::create_dir_all(dir).map_err(|e| format!("creating {}: {e}", dir.display()))?;
            let path = dir.join("pipelined.txt");
            std::fs::write(&path, crate::pipelined::log_text(&log)).map_err(|e| format!("writing {}: {e}", path.display()))?;
        }
        return Ok(());
    }
    let mut cache = planet_frame::SelectionCache::new();
    let plan = planet_frame::plan_terrain_cached(&request, field.as_ref(), &mut cache).map_err(|e| e.to_string())?;
    let meshes: Vec<std::sync::Arc<CompactTile>> = if o.stream {
        // R is selected on the plan's cache (its tile geometry and height volumes are hits), from the position only.
        let residency = planet_frame::pipeline::residency_of(&request, field.as_ref(), &mut cache).map_err(|e| e.to_string())?;
        streamed_meshes(&world, &plan, &residency, request.lod.max_level, request.lod.floor_level())?
    } else {
        plan.nodes.iter().map(|n| std::sync::Arc::new(tile_for(field.as_ref(), n.tile, TERRAIN_CELLS, radius_m))).collect()
    };
    let refs: Vec<&CompactTile> = meshes.iter().map(|m| m.as_ref()).collect();
    let (frame, stats) = planet_render::execute_terrain_tiles(ctx, &plan, &refs).map_err(|e| e.to_string())?;
    writeln!(
        out,
        "terrain {name} ({}): {}; plan {:016x}; {} draw calls, {} triangles",
        view.name(),
        plan.summary(),
        plan.plan_hash(),
        stats.draw_calls,
        stats.triangles
    )
    .map_err(err)?;
    if let Some(path) = &o.out {
        write_frame(&frame, path, out)?;
    }
    if let Some(path) = &o.bundle_out {
        // A run that named a world records it whole (definition text, field id, bake size): the replay rebuilds the field
        // from the bundle alone. The seed-only run records none and means the reference field of its seed.
        let (definition_hash, world_section) = if o.world.is_some() {
            let toml = planet_world_def::toml_io::to_toml(&world.definition()).map_err(|e| format!("recording the world: {e}"))?;
            let section = planet_frame::BundleWorld {
                height_field: world.id().to_string(),
                global_res: world.global_res(),
                definition_toml: toml,
                items: Vec::new(),
                ..Default::default()
            };
            (world.definition().hash(), Some(section))
        } else {
            (definition_hash(request.seed, request.lod.radius_m), None)
        };
        // The surface material hash (WDEF-022, CON-19) and cover kind table hash (WDEF-024, ADR 0145 point 7, CON-19):
        // of the world's body, or of the seed-only planet's.
        let (material_hash, cover_hash) = if o.world.is_some() {
            let def = world.definition();
            (
                planet_generators::surface_material::surface_material_hash(&def, planet_world_def::BodyId::PLANET),
                def.cover(planet_world_def::BodyId::PLANET).content_hash(),
            )
        } else {
            let def = planet_world_def::WorldDefinition::single_planet(request.lod.radius_m, request.seed);
            (
                planet_generators::surface_material::surface_material_hash(&def, planet_world_def::BodyId::PLANET),
                def.cover(planet_world_def::BodyId::PLANET).content_hash(),
            )
        };
        let bundle = planet_frame::TerrainBundle {
            generator_version: GENERATOR_VERSION,
            implementation_id: IMPLEMENTATION_ID.to_string(),
            mesh_version: planet_generators::mesh::MESH_VERSION,
            definition_hash,
            material_hash: Some(material_hash),
            cover_hash: Some(cover_hash),
            build_hash: Some(crate::buildinfo::short_hash()),
            adapter: ctx.adapter_key(),
            commit: crate::crash::bundle_commit(),
            build: Some(crate::buildinfo::stamp()),
            world: world_section,
            sun: None,
            request,
            plan,
        };
        std::fs::write(path, bundle.to_text()).map_err(|e| format!("writing {}: {e}", path.display()))?;
        writeln!(out, "wrote repro bundle {}", path.display()).map_err(err)?;
    }
    Ok(())
}

/// What to do about a bundle of another version (TEST-071): replay it at the commit it records, or find that commit.
fn commit_advice(commit: Option<&str>) -> String {
    match commit {
        Some(c) => format!("it was recorded at commit {c}: `cargo xtask repro <bundle> --at-commit` replays it there"),
        None => concat!(
            "it records no commit (made before bundles did): find the commit whose generator and mesh versions match ",
            "(`git log -S\"MESH_VERSION: u32 = N\"`), check it out and replay there"
        )
        .to_string(),
    }
}

/// Read a terrain repro bundle and refuse it on a version mismatch; rebuild the world it recorded (none for a seed-only bundle).
/// A bundle's generator and mesh versions against this build's (a bundle of another build is refused, naming the commit to replay it at).
pub(crate) fn check_bundle_build(b: &planet_frame::TerrainBundle) -> Result<(), String> {
    let mesh_version = planet_generators::mesh::MESH_VERSION;
    if b.generator_version != GENERATOR_VERSION || b.implementation_id != IMPLEMENTATION_ID || b.mesh_version != mesh_version {
        return Err(format!(
            "bundle was recorded with generator {} ({}) and mesh version {}, this build has {} ({}) and {}; {}",
            b.generator_version,
            b.implementation_id,
            b.mesh_version,
            GENERATOR_VERSION,
            IMPLEMENTATION_ID,
            mesh_version,
            commit_advice(b.commit.as_deref())
        ));
    }
    Ok(())
}

pub(crate) fn open_terrain_bundle(
    text: &str,
    path: &Path,
    store: Option<&Path>,
) -> Result<(planet_frame::TerrainBundle, Option<WorldTerrain>), String> {
    use planet_frame::TerrainBundle;
    let b = TerrainBundle::from_text(text).map_err(|e| format!("{}: {e}", path.display()))?;
    check_bundle_build(&b)?;
    // A bundle that recorded a world rebuilds its field from the recorded definition and bake size; one that recorded none is
    // the seed-only reference field of its seed (version 1 bundles and runs without `--world`).
    let world = match &b.world {
        Some(w) => Some(world_of_bundle(w, &b, store)?),
        None => {
            check_definition(b.definition_hash, b.request.seed, b.request.lod.radius_m)?;
            None
        }
    };
    Ok((b, world))
}

/// Replay a terrain repro bundle: refuse on version mismatch, replan from the recorded request, compare every field of
/// the plan, then render with meshes generated from the recorded seed.
fn replay_terrain(
    ctx: &GpuContext,
    text: &str,
    path: &Path,
    png: Option<&Path>,
    store: Option<&Path>,
    out: &mut dyn Write,
) -> Result<(), String> {
    use planet_frame::plan_terrain;
    let (b, world) = open_terrain_bundle(text, path, store)?;
    let field = world.as_ref().map(|w| w.field()).transpose()?;
    let rebuilt = match &field {
        Some(f) => planet_frame::plan_terrain_field(&b.request, f.as_ref()),
        None => plan_terrain(&b.request),
    }
    .map_err(|e| e.to_string())?;
    let diff = rebuilt.diff(&b.plan);
    if !diff.is_empty() {
        return Err(format!(
            "replayed terrain plan differs from the recorded plan:
  {}",
            diff.join(
                "
  "
            )
        ));
    }
    writeln!(
        out,
        "replay: terrain plan identical ({:016x}), {} nodes, recorded on adapter {}",
        rebuilt.plan_hash(),
        rebuilt.nodes.len(),
        b.adapter
    )
    .map_err(err)?;
    let map = planet_frame::plan::face_mapping_by_id(&b.request.face_mapping)
        .ok_or_else(|| format!("unknown face mapping '{}'", b.request.face_mapping))?;
    let (seed, cells, radius) = (b.request.seed, b.request.lod.cells, b.request.lod.radius_m);
    let reference = planet_generators::height::Reference(seed);
    let meshes: Vec<CompactTile> = rebuilt
        .nodes
        .iter()
        .map(|n| match &field {
            Some(f) => planet_generators::compact::compact_tile_field(f.as_ref(), map.as_ref(), n.tile, cells, radius),
            None => planet_generators::compact::compact_tile_field(&reference, map.as_ref(), n.tile, cells, radius),
        })
        .collect();
    let refs: Vec<&CompactTile> = meshes.iter().collect();
    let (frame, stats) = planet_render::execute_terrain_tiles(ctx, &rebuilt, &refs).map_err(|e| e.to_string())?;
    writeln!(out, "replay: {} draw calls, {} triangles", stats.draw_calls, stats.triangles).map_err(err)?;
    if let Some(p) = png {
        write_frame(&frame, p, out)?;
    }
    Ok(())
}

/// Rebuild the terrain a bundle recorded: parse the recorded definition, check it against the recorded hash, field id and
/// radius, and bake the field's input again at the recorded size (in memory up to `MAX_RUN_BAKE_RES` cells, else from `store`, a stored bake of that
/// size opened read-only). Everything is refused with the recorded and the rebuilt values, before any replanning (CON-19).
fn world_of_bundle(w: &planet_frame::BundleWorld, b: &planet_frame::TerrainBundle, store: Option<&Path>) -> Result<WorldTerrain, String> {
    let def = crate::reproworld::rebuild_world(&w.definition_toml, &w.items)?;
    if def.hash() != b.definition_hash {
        return Err(format!(
            "bundle records definition hash {:016x}, but its recorded world hashes to {:016x}: the bundle was edited or its world was written by another build",
            b.definition_hash,
            def.hash()
        ));
    }
    let terrain = match store {
        Some(dir) => WorldTerrain::open_store(def, dir, w.global_res)?,
        None if w.global_res > crate::worldfield::MAX_RUN_BAKE_RES => {
            return Err(format!(
                "bundle records a bake of {} cells, more than a run bakes in memory ({}): replay it with --store DIR, the stored bake of that size (opened read-only)",
                w.global_res,
                crate::worldfield::MAX_RUN_BAKE_RES
            ))
        }
        None => WorldTerrain::open(def, w.global_res)?,
    };
    if terrain.id() != w.height_field {
        return Err(format!(
            "bundle records height field {}, but its recorded world resolves to {} in this build",
            w.height_field,
            terrain.id()
        ));
    }
    if terrain.radius_m() != b.request.lod.radius_m {
        return Err(format!("bundle records radius {} m, its recorded world has {} m", b.request.lod.radius_m, terrain.radius_m()));
    }
    Ok(terrain)
}

/// Tile meshes of the run's world field. Each load borrows the world's shared field (`Arc<dyn HeightField>`), which rebuilds only when the
/// definition or an edit changes its key, so the source owns only the world and no borrowed field has to outlive the streamer's workers.
pub(crate) struct MeshSource {
    pub(crate) world: std::sync::Arc<WorldTerrain>,
    pub(crate) max_level: u8,
    /// Cells per tile edge: the run's tile size (the product 32, LOD-010; the reference views 16).
    pub(crate) cells: u32,
}

impl planet_streaming::TileSource<CompactTile> for MeshSource {
    fn load(&self, tile: TileId) -> Result<CompactTile, String> {
        let field = self.world.field()?;
        // A pre-filled coarse tile is read from the pack instead of generated (STRM-021): the same tile, bit for bit.
        if let Some(t) = self.world.prefilled_tile(field.as_ref(), tile, self.cells, self.max_level) {
            self.world.fill_water(tile, &t);
            return Ok(t);
        }
        let made = tile_for(field.as_ref(), tile, self.cells, self.world.radius_m());
        self.world.fill_water(tile, &made);
        Ok(made)
    }

    /// The stage boundary of a tile is every height sample: once the token is set the field answers 0 without reading the
    /// store, so the generation runs out in microseconds and the garbage tile is dropped, never returned (STRM-005: a job
    /// stops at its next stage boundary; a teardown or a teleport does not wait for a cold tile to read its blocks).
    fn load_staged(&self, tile: TileId, cancel: &planet_streaming::CancelToken) -> Result<Option<CompactTile>, String> {
        if cancel.is_cancelled() {
            return Ok(None);
        }
        self.world.timed_load(|| self.load_staged_timed(tile, cancel))
    }
}

impl MeshSource {
    fn load_staged_timed(&self, tile: TileId, cancel: &planet_streaming::CancelToken) -> Result<Option<CompactTile>, String> {
        let field = self.world.field()?;
        if let Some(t) = self.world.prefilled_tile(field.as_ref(), tile, self.cells, self.max_level) {
            if !cancel.is_cancelled() {
                self.world.fill_water(tile, &t);
            }
            return Ok(Some(t));
        }
        let guarded = CancelGuarded { inner: field.as_ref(), cancel };
        let made = tile_for(&guarded, tile, self.cells, self.world.radius_m());
        if cancel.is_cancelled() {
            return Ok(None);
        }
        // The tile's water (ADR 0056) is computed here, in the job, so the plan of a frame only looks it up.
        self.world.fill_water(tile, &made);
        Ok(Some(made))
    }
}

/// A height field that stops reading once its job is cancelled: every sample polls the token and answers 0 afterwards. Every
/// other method is the inner field's (so the keys of a tile built through it are the inner field's).
pub(crate) struct CancelGuarded<'a> {
    pub(crate) inner: &'a dyn planet_generators::height::HeightField,
    pub(crate) cancel: &'a planet_streaming::CancelToken,
}

// Maintenance: a new `HeightField` method with a default body must be delegated here too, or a guarded tile would key differently. The frustum cut's methods (`water_cull_level`, `water_cull_level_at`,
// `water_cull_key`, `water_cull_revision`) are not delegated: a guarded field builds tiles and never selects nodes.
impl planet_generators::height::HeightField for CancelGuarded<'_> {
    fn height(&self, dir: Vec3) -> f64 {
        if self.cancel.is_cancelled() {
            0.0
        } else {
            self.inner.height(dir)
        }
    }
    /// The inner field's batch (it may order the samples by block, GEN-020), stopped by the token or the caller's flag.
    // Invariant: once `stop` or the cancel flag answers true the batch returns 0.0 for the unfinished directions; whoever cancels
    // must discard the results of the batch (the plan of a cancelled job is never used or memoised).
    fn heights_until(&self, dirs: &[Vec3], stop: &dyn Fn() -> bool) -> Vec<f64> {
        self.inner.heights_until(dirs, &|| stop() || self.cancel.is_cancelled())
    }
    fn heights_threaded_until(&self, dirs: &[Vec3], stop: &(dyn Fn() -> bool + Sync), par: &dyn planet_core::par::Par) -> Vec<f64> {
        self.inner.heights_threaded_until(dirs, &|| stop() || self.cancel.is_cancelled(), par)
    }
    fn seed(&self) -> u64 {
        self.inner.seed()
    }
    fn implementation_id(&self) -> &'static str {
        self.inner.implementation_id()
    }
    fn version(&self) -> u32 {
        self.inner.version()
    }
    fn max_abs_height_m(&self) -> f64 {
        self.inner.max_abs_height_m()
    }
    fn inputs_hash(&self) -> u64 {
        self.inner.inputs_hash()
    }
    fn read_records(&self) -> Vec<planet_world_def::ReadRecord> {
        self.inner.read_records()
    }
    fn read_records_for(&self, tile: TileId, map: &dyn FaceMapping) -> Vec<planet_world_def::ReadRecord> {
        self.inner.read_records_for(tile, map)
    }
    fn reads_cells(&self) -> bool {
        self.inner.reads_cells()
    }
    fn reads_cells_for(&self, tile: TileId, map: &dyn FaceMapping) -> bool {
        self.inner.reads_cells_for(tile, map)
    }
    fn inputs_hash_for(&self, tile: TileId, map: &dyn FaceMapping) -> u64 {
        self.inner.inputs_hash_for(tile, map)
    }
    fn body(&self) -> planet_world_def::BodyId {
        self.inner.body()
    }
    fn source_key(&self) -> Option<[u8; 16]> {
        self.inner.source_key()
    }
    fn upstream(&self) -> Option<&dyn planet_generators::height::HeightField> {
        self.inner.upstream()
    }
    fn stage_params(&self) -> Option<(&str, u32)> {
        self.inner.stage_params()
    }
    fn item_revision(&self) -> u64 {
        self.inner.item_revision()
    }
    fn read_reach_rad(&self) -> f64 {
        self.inner.read_reach_rad()
    }
    fn passes_through(&self, tile: planet_core::TileId, map: &dyn planet_core::FaceMapping) -> bool {
        self.inner.passes_through(tile, map)
    }
    fn surface_id(&self) -> &'static str {
        self.inner.surface_id()
    }
    fn height_bounds(&self, centre: Vec3, angular_radius: f64) -> (f64, f64) {
        self.inner.height_bounds(centre, angular_radius)
    }
    fn bounds_monotone(&self) -> bool {
        self.inner.bounds_monotone()
    }
    fn climate(&self, map: &dyn FaceMapping, id: TileId) -> planet_generators::climate::ClimateTexture {
        self.inner.climate(map, id)
    }
    fn climate_version_word(&self) -> u64 {
        self.inner.climate_version_word()
    }
    fn driver_channels(&self, dirs: &[Vec3]) -> Option<Vec<planet_generators::drivers::ChannelSample>> {
        self.inner.driver_channels(dirs)
    }
    fn heights_and_climate(
        &self,
        map: &dyn FaceMapping,
        id: TileId,
        dirs: &[Vec3],
        stop: &dyn Fn() -> bool,
    ) -> (Vec<f64>, planet_generators::climate::ClimateTexture) {
        self.inner.heights_and_climate(map, id, dirs, &|| stop() || self.cancel.is_cancelled())
    }
    fn band_limit_version(&self) -> u32 {
        self.inner.band_limit_version()
    }
    fn bounds_version(&self) -> u32 {
        self.inner.bounds_version()
    }
    fn tile_deviation_bound_m(&self, tile: TileId, cells: u32, radius_m: f64) -> f64 {
        self.inner.tile_deviation_bound_m(tile, cells, radius_m)
    }
    fn tile_heights_filtered(&self, map: &dyn FaceMapping, id: TileId, res: u32) -> Vec<f64> {
        if self.cancel.is_cancelled() {
            vec![0.0; ((res + 1) * (res + 1)) as usize]
        } else {
            self.inner.tile_heights_filtered(map, id, res)
        }
    }
    fn tile_heights_and_climate(
        &self,
        map: &dyn FaceMapping,
        id: TileId,
        cells: u32,
        radius_m: f64,
        centre: Vec3,
        own_dirs: &[Vec3],
        parent_dirs: &[Vec3],
        stop: &dyn Fn() -> bool,
    ) -> (planet_generators::height::TileBandBatch, planet_generators::climate::ClimateTexture) {
        self.inner
            .tile_heights_and_climate(map, id, cells, radius_m, centre, own_dirs, parent_dirs, &|| stop() || self.cancel.is_cancelled())
    }
}

/// The tile of the run: the compact tile (GEN-019, GEN-025), the only format.
pub(crate) fn tile_for(field: &dyn planet_generators::height::HeightField, tile: TileId, cells: u32, radius_m: f64) -> CompactTile {
    planet_generators::compact::compact_tile_field(field, &TangentWarp, tile, cells, radius_m)
}

/// Generate the plan's tile meshes through the asynchronous streaming path and wait, frame by frame, until every wanted tile
/// is resident. The result equals the synchronous path. The residency manager drives the requests as in the interactive
/// loop (STRM-005, STRM-006): the plan's draw set D first (ancestors before descendants), then the rest of the residency set R
/// of the camera position (selected on the plan's own cache), within the slots of the mid tier's share; the run ends when D is
/// resident, whatever of R is still on its way is dropped with the streamer.
fn streamed_meshes(
    world: &std::sync::Arc<WorldTerrain>,
    plan: &planet_frame::TerrainPlan,
    residency: &planet_frame::ResidencySet,
    max_level: u8,
    floor: u8,
) -> Result<Vec<std::sync::Arc<CompactTile>>, String> {
    use planet_streaming::{ResidencyManager, StreamConfig, Streamer, SystemClock, Tier, Wants};
    // Four tile threads and four queued behind them (STRM-020): the pool size and the limit are one number.
    let gen = planet_streaming::GenWorkers::new(4);
    let pool = gen.pool();
    let share = planet_frame::pool::tier_compact_pool(Tier::Mid, TERRAIN_CELLS, 1)?;
    let config = gen.apply(StreamConfig {
        capacity: share.main_slots() as usize,
        retry_after_ms: 1000,
        floor,
        record_dispatches: false,
        ..Default::default()
    });
    let mut streamer = Streamer::new(
        std::sync::Arc::new(MeshSource { world: std::sync::Arc::clone(world), max_level, cells: TERRAIN_CELLS }),
        pool,
        std::sync::Arc::new(SystemClock::new()),
        config,
    );
    streamer.load_roots_blocking()?;
    let mut manager = ResidencyManager::new(streamer);
    let wants = Wants {
        draw: plan.nodes.iter().enumerate().map(|(i, n)| (n.tile, i as f64)).collect(),
        residency: residency.wants(),
        prefetch: Vec::new(),
    };
    let started = Instant::now();
    loop {
        let frame = manager.begin_frame(&wants);
        if frame.resolved.iter().all(|r| r.exact()) {
            return Ok(wants.draw.iter().map(|(t, _)| manager.streamer().get(*t).expect("resident")).collect());
        }
        if started.elapsed().as_secs() > 120 {
            return Err(format!("streaming did not finish within 120 s ({:?})", manager.streamer().stats()));
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
}

/// Generate the meshes `plan` needs that `renderer` does not hold (by tile and mesh key) in parallel, then upload them.
/// Returns the number of new meshes. With `world` the tile's water is computed beside its mesh, as a tile job does (ADR 0056,
/// ATMO-020): the book then holds the answer and the lowest own vertex of every tile the plan draws, so the cut of a held view or a
/// flight is the exact one. Without it (no water plan in the caller) nothing is filled.
#[allow(clippy::too_many_arguments)]
pub(crate) fn upload_missing_meshes(
    ctx: &GpuContext,
    world: Option<&WorldTerrain>,
    renderer: &mut planet_render::TerrainRenderer,
    plan: &planet_frame::TerrainPlan,
    field: &dyn planet_generators::height::HeightField,
    radius_m: f64,
    cells: u32,
) -> Result<usize, String> {
    let missing: Vec<TileId> = plan.nodes.iter().filter(|n| !renderer.has_mesh(n.tile, n.mesh_key)).map(|n| n.tile).collect();
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let chunk = missing.len().div_ceil(threads).max(1);
    let parts: Vec<&[TileId]> = missing.chunks(chunk).collect();
    let meshes: Vec<CompactTile> = planet_core::par::map(&threads, parts.len(), &|c| {
        parts[c]
            .iter()
            .map(|&t| {
                let made = tile_for(field, t, cells, radius_m);
                if let Some(w) = world {
                    w.fill_water(t, &made);
                }
                made
            })
            .collect::<Vec<_>>()
    })
    .into_iter()
    .flatten()
    .collect();
    for m in &meshes {
        renderer.upload_tile(ctx, m).map_err(|e| e.to_string())?;
    }
    Ok(meshes.len())
}

/// Upload the tiles of `tiles` the renderer does not hold yet (the ancestors the clipmap shadow reads beside the drawn tiles); the number made.
pub(crate) fn upload_tiles(
    ctx: &GpuContext,
    world: Option<&WorldTerrain>,
    renderer: &mut planet_render::TerrainRenderer,
    tiles: &[TileId],
    field: &dyn planet_generators::height::HeightField,
    radius_m: f64,
    cells: u32,
) -> Result<usize, String> {
    let missing: Vec<TileId> = tiles.iter().copied().filter(|t| renderer.slot_of(*t).is_none()).collect();
    let mut made = 0;
    for t in missing {
        let tile = tile_for(field, t, cells, radius_m);
        if let Some(w) = world {
            w.fill_water(t, &tile);
        }
        renderer.upload_tile(ctx, &tile).map_err(|e| e.to_string())?;
        made += 1;
    }
    Ok(made)
}

/// Most meshes a flight keeps resident; the renderer is rebuilt (dropping every mesh) when a frame would exceed it.
const FLIGHT_RESIDENT_CAP: usize = 12_000;
/// The flight's contact sheet: this many frames from orbit to 1 m, in this many columns, thumbnails at most this wide.
const SHEET_FRAMES: usize = 12;
const SHEET_COLUMNS: usize = 4;
const SHEET_THUMB_W: u32 = 320;

/// `test-render --scene terrain --flight N --out-dir DIR`: the scripted orbit-to-1 m flight (TEST-013) rendered frame by
/// frame through the persistent terrain renderer with production LOD parameters, for the owner's real-GPU jitter review
/// (tier D). Writes `frame_NNNN.png` and `flight.txt` (frame, altitude above terrain, nodes, plan hash).
pub fn render_flight(ctx: &GpuContext, o: &Options, out: &mut dyn Write) -> Result<(), String> {
    use planet_frame::{flight_path_field, plan_terrain_field, LodParams, TerrainRequest, TerrainView};
    use planet_render::TerrainRenderer;
    let world = WorldTerrain::of_options(o, RADIUS_M)?;
    let field = world.field()?;
    let radius_m = world.radius_m();
    if o.world.is_some() {
        writeln!(out, "{}", world.describe()).map_err(err)?;
    }
    let frames = o.flight.unwrap_or(0);
    if frames < 10 {
        return Err(format!("--flight needs at least 10 frames, got {frames}"));
    }
    // Option conflicts are rejected in `check_flight_options` before the GPU starts.
    let dir = o.out_dir.as_ref().ok_or("--flight needs --out-dir")?;
    // The flat-colour views are one colour per tile, which is a solid frame once the camera is a metre above the ground,
    // so a flight defaults to the relief view unless `--view` says otherwise (TEST-013).
    let view_name = if o.given.contains("--view") { o.view.as_str() } else { "relief" };
    let view = TerrainView::parse(view_name).ok_or_else(|| {
        format!("--view must be one of face, tile-id, level, morph, height, normals, depth, relief, morph-height, got '{view_name}'")
    })?;
    let size = o.size.unwrap_or((1280, 720));
    let lod = LodParams {
        cells: o.cells,
        viewport_h_px: f64::from(size.1),
        tau_px: o.tau,
        max_level: o.finest_level_for(o.cells),
        min_level: o.min_level(),
        radius_m,
        max_height_m: LodParams::earth_1080p().max_height_m.max(field.max_abs_height_m()),
        ..LodParams::earth_1080p()
    };
    lod.validate().map_err(|e| format!("--cells {} --tau {}: {e}", o.cells, o.tau))?;
    std::fs::create_dir_all(dir).map_err(|e| format!("creating {}: {e}", dir.display()))?;
    let cameras = flight_path_field(radius_m, f64::from(size.0) / f64::from(size.1), field.as_ref(), frames);
    let ground = crate::ground_pack(o)?;
    let mut renderer = TerrainRenderer::with_frames_in_flight_and_ground(ctx, size, o.cells, 1, ground.as_ref());
    let mut index = String::from("# frame altitude_above_terrain_m nodes plan_hash finest_level\n");
    let on_sheet = crate::sheet::sheet_indices(frames, SHEET_FRAMES);
    let mut sheet = Vec::new();
    for (i, camera) in cameras.into_iter().enumerate() {
        let req = TerrainRequest { camera, size, view, lod: lod.clone(), face_mapping: TangentWarp.id().to_string(), seed: field.seed() };
        let plan = plan_terrain_field(&req, field.as_ref()).map_err(|e| format!("frame {i}: {e}"))?;
        let missing = plan.nodes.iter().filter(|n| !renderer.has_mesh(n.tile, n.mesh_key)).count();
        if renderer.resident_tiles() > 0 && renderer.resident_tiles() + missing > FLIGHT_RESIDENT_CAP {
            renderer = TerrainRenderer::with_frames_in_flight_and_ground(ctx, size, o.cells, 1, ground.as_ref());
        }
        upload_missing_meshes(ctx, None, &mut renderer, &plan, field.as_ref(), radius_m, o.cells)?;
        renderer.render(ctx, &plan, false).map_err(|e| format!("frame {i}: {e}"))?;
        let path = dir.join(format!("frame_{i:04}.png"));
        let image = renderer.read_color(ctx);
        image.write_png(&path).map_err(|e| format!("writing {}: {e}", path.display()))?;
        let p = camera.position.0;
        let altitude = p.length() - radius_m - field.height(p.normalized());
        let finest = plan.nodes.iter().map(|n| n.level).max().unwrap_or(0);
        index.push_str(&format!("{i:04} {altitude:.3} {} {:016x} {finest}\n", plan.nodes.len(), plan.plan_hash()));
        if on_sheet.contains(&i) {
            sheet.push((image, crate::sheet::label(i, altitude)));
        }
    }
    let sheet_path = dir.join("contact_sheet.png");
    crate::sheet::contact_sheet(&sheet, SHEET_COLUMNS, SHEET_THUMB_W)
        .write_png(&sheet_path)
        .map_err(|e| format!("writing {}: {e}", sheet_path.display()))?;
    std::fs::write(dir.join("flight.txt"), &index).map_err(|e| format!("writing flight.txt: {e}"))?;
    writeln!(
        out,
        "flight: wrote {frames} frames to {} ({}x{}, cells {}, tau {} px, view {}, finest level {})",
        dir.display(),
        size.0,
        size.1,
        o.cells,
        o.tau,
        view.name(),
        lod.max_level
    )
    .map_err(err)
}

/// `test-render --perf --scene terrain`: the terrain frame workload at 1440p on the reference GPU (CON-21). Meshes are
/// generated and uploaded once per view; frames then only update two small buffers and draw. Reports GPU time (timestamp
/// queries), CPU record/submit time, wall time, CPU planning time and the deterministic counts, per run, and checks the
/// terrain budget (median GPU <= 8 ms, p99 frame <= 20 ms).
pub fn perf_terrain(o: &Options, ctx: &GpuContext, out: &mut dyn Write) -> Result<(), String> {
    use planet_frame::{scripted_views_field, LodParams, TerrainRequest, TerrainView};
    use planet_perf::{summarize, Protocol, RunReport, Stats};
    use planet_render::TerrainRenderer;
    // `--smoke` runs the same code path briefly on any adapter to prove it works; it is labelled and never a measurement.
    let smoke = o.perf_smoke;
    // The world's field (GEN-018): the default world (eroded field over an in-memory bake of --global-res) unless --world
    // names another. Baked before the readiness gate, so the bake's load is not measured as the machine's.
    let world = WorldTerrain::of_perf_options(o, RADIUS_M)?;
    let field = world.field()?;
    let radius_m = world.radius_m();
    let measured_field = world.describe();
    let mut owner_override: Vec<String> = Vec::new();
    if !smoke {
        planet_perf::check_reference_adapter(&crate::facts(ctx)).map_err(|r| r.to_string())?;
        owner_override = crate::readiness_gate(o, ctx, out)?;
    }
    let size = if smoke { (1280u32, 720u32) } else { (2560u32, 1440u32) };
    let lod = LodParams {
        cells: o.cells,
        viewport_h_px: f64::from(size.1),
        tau_px: o.tau,
        max_level: o.finest_level_for(o.cells),
        min_level: o.min_level(),
        radius_m,
        max_height_m: LodParams::earth_1080p().max_height_m.max(field.max_abs_height_m()),
        ..LodParams::earth_1080p()
    };
    lod.validate().map_err(|e| format!("--cells {} --tau {}: {e}", o.cells, o.tau))?;
    let (warmup, measured, runs) = if smoke { (2usize, 5usize, 1usize) } else { (60usize, o.frames.max(10), 3usize) };
    let protocol = Protocol {
        warmup_frames: warmup,
        measured_frames: measured,
        runs,
        internal_resolution: size,
        field: Some(measured_field.clone()),
        smoke,
        ..Protocol::default()
    };
    let views = scripted_views_field(radius_m, f64::from(size.0) / f64::from(size.1), field.as_ref());
    let ground = crate::ground_pack(o)?;
    let mut renderer = TerrainRenderer::with_frames_in_flight_and_ground(ctx, size, o.cells, 1, ground.as_ref());
    let mut reports: Vec<RunReport> = Vec::new();
    let mut budget_lines = Vec::new();
    let mut plan_lines: Vec<(&str, f64)> = Vec::new();
    let mut noisy: Vec<(String, f64)> = Vec::new();
    if smoke {
        writeln!(out, "SMOKE RUN: exercises the perf path only; the numbers are not a measurement").map_err(err)?;
    }
    writeln!(
        out,
        "terrain perf: {}x{}, cells {}, tau {} px, finest level {}, timestamps {}, {measured_field}",
        size.0,
        size.1,
        o.cells,
        o.tau,
        lod.max_level,
        ctx.timestamps_supported()
    )
    .map_err(err)?;
    // Heaviest first: the light orbit view never raises idle clocks by itself, so it runs after the GPU is busy.
    let mut warmups: Vec<(String, planet_perf::clock::WarmUpOutcome)> = Vec::new();
    let mut loads: Vec<(String, planet_perf::load::CaseLoad)> = Vec::new();
    for index in [6usize, 5, 3, 0] {
        let (name, camera) = views[index];
        let req = TerrainRequest {
            camera,
            size,
            view: TerrainView::Level,
            lod: lod.clone(),
            face_mapping: TangentWarp.id().to_string(),
            seed: field.seed(),
        };
        // CPU planning time (selection + plan), measured separately: the camera is static during frame measurements. A
        // renderer plans every frame with a warm per-tile cache, so the budget applies to steady state: the camera
        // steps 5 cm per plan (a slow walk), the cold first plan is reported beside it.
        let mut cache = planet_frame::SelectionCache::new();
        let t_cold = Instant::now();
        planet_frame::plan_terrain_cached(&req, field.as_ref(), &mut cache).map_err(|e| e.to_string())?;
        let cold_ms = t_cold.elapsed().as_secs_f64() * 1000.0;
        let mut plan_samples = Vec::new();
        let mut moving = req.clone();
        let up = camera.position.0.normalized();
        let axis = if up.z.abs() > 0.9 { planet_core::Vec3::new(1.0, 0.0, 0.0) } else { planet_core::Vec3::new(0.0, 0.0, 1.0) };
        let step = up.cross(axis).normalized() * 0.05;
        for _ in 0..20 {
            moving.camera.position = planet_core::PlanetFixed(moving.camera.position.0 + step);
            let t = Instant::now();
            planet_frame::plan_terrain_cached(&moving, field.as_ref(), &mut cache).map_err(|e| e.to_string())?;
            plan_samples.push(t.elapsed().as_secs_f64() * 1000.0);
        }
        let plan = planet_frame::plan_terrain_cached(&req, field.as_ref(), &mut cache).map_err(|e| e.to_string())?;
        let started = Instant::now();
        let new_meshes = upload_missing_meshes(ctx, None, &mut renderer, &plan, field.as_ref(), radius_m, o.cells)?;
        let plan_median = summarize(&plan_samples, 0).map_or(f64::NAN, |s| s.median);
        plan_lines.push((name, plan_median));
        writeln!(
            out,
            "{name}: {} nodes ({} new meshes in {:.1} s), plan {plan_median:.2} ms warm, {cold_ms:.2} ms cold",
            plan.nodes.len(),
            new_meshes,
            started.elapsed().as_secs_f64(),
        )
        .map_err(err)?;
        for _ in 0..warmup {
            renderer.render(ctx, &plan, true).map_err(|e| e.to_string())?;
        }
        // Bring the GPU to its loaded state before measuring (ADR 0034): chunks of frames until the graphics clock reads the floor (ADR 0036), with a
        // measured cap. Not in a smoke run (it is no measurement and may be on a software adapter without `nvidia-smi`).
        if !smoke {
            // The GPU is power-capped and its clock falls with its temperature, so a view starts cool (ADR 0057).
            writeln!(out, "{}", planet_perf::cool_gpu().line(name)).map_err(err)?;
            let started = Instant::now();
            let outcome = planet_perf::clock::warm_up(
                planet_perf::clock::WARMUP_CAP_S,
                || {
                    for _ in 0..planet_perf::clock::WARMUP_CHUNK_FRAMES {
                        renderer.render(ctx, &plan, true).map_err(|e| e.to_string())?;
                    }
                    Ok(())
                },
                || planet_perf::query_nvidia_smi().as_ref().map(planet_perf::clock::ClockPoint::from),
                || started.elapsed().as_secs_f64(),
            )?;
            writeln!(out, "{}", outcome.line(name)).map_err(err)?;
            warmups.push((name.to_string(), outcome));
        }
        // Run-to-run noise above the limit gets one retry of this view's runs (ADR 0020); still noisy: the session is invalid.
        let mut attempt = 0;
        let batch_start = reports.len();
        let budget_start = budget_lines.len();
        // The host's load beside this view's runs (TEST-023): recorded, never judged.
        let load_sampler = (!smoke).then(|| planet_perf::load::LoadSampler::start(planet_perf::load::SAMPLE_PERIOD_S));
        loop {
            for _ in 0..runs {
                let before = planet_perf::query_nvidia_smi();
                let (mut total, mut cpu, mut gpu) = (Vec::new(), Vec::new(), Vec::new());
                let mut counts = planet_render::TerrainStats::default();
                for _ in 0..measured {
                    let (t, s) = renderer.render(ctx, &plan, true).map_err(|e| e.to_string())?;
                    total.push(t.total_ms);
                    cpu.push(t.cpu_ms);
                    gpu.extend(t.gpu_ms);
                    counts = s;
                }
                let stat = |v: &[f64]| summarize(v, 0).ok_or_else(|| "no valid samples".to_string());
                let mut metrics: Vec<(String, Stats)> = vec![("cpu_ms".into(), stat(&cpu)?), ("plan_ms".into(), stat(&plan_samples)?)];
                if !gpu.is_empty() {
                    metrics.push(("gpu_ms".into(), stat(&gpu)?));
                }
                let (t_stats, g_stats) = (stat(&total)?, metrics.iter().find(|(n, _)| n == "gpu_ms").map(|(_, s)| s.clone()));
                budget_lines.push((name, t_stats.clone(), g_stats));
                reports.push(RunReport {
                    path_name: format!("terrain/{name}"),
                    vram_cap_gb: 8,
                    stats: t_stats,
                    clocks_before: before,
                    clocks_after: planet_perf::query_nvidia_smi(),
                    metrics,
                    counts: vec![
                        ("nodes".into(), plan.nodes.len() as u64),
                        ("draw_calls".into(), u64::from(counts.draw_calls)),
                        ("triangles".into(), counts.triangles),
                        ("vertex_bytes_resident".into(), renderer.uploaded_bytes),
                        ("resident_tiles".into(), renderer.resident_tiles() as u64),
                    ],
                });
            }
            let medians: Vec<f64> = reports[batch_start..].iter().map(|r| r.stats.median).collect();
            if smoke || !planet_perf::gate::noise_needs_retry(&medians) || attempt == 1 {
                if !smoke && planet_perf::gate::noise_needs_retry(&medians) {
                    noisy.push((format!("terrain/{name}"), planet_perf::run_to_run_noise(&medians).unwrap_or(f64::NAN)));
                }
                break;
            }
            writeln!(
                out,
                "{name}: run-to-run noise {:.3} above {} and {} ms: one retry",
                planet_perf::run_to_run_noise(&medians).unwrap_or(f64::NAN),
                planet_perf::gate::MAX_NOISE,
                planet_perf::gate::NOISE_FLOOR_FRAME_MS
            )
            .map_err(err)?;
            reports.truncate(batch_start);
            budget_lines.truncate(budget_start);
            attempt += 1;
        }
        let view_load = load_sampler.map_or_else(planet_perf::load::CaseLoad::not_measured, planet_perf::load::LoadSampler::stop);
        writeln!(out, "{name}: {}", view_load.line()).map_err(err)?;
        for n in view_load.notes() {
            writeln!(out, "  {name}: LOAD NOTE (recorded, the session's validity is unchanged): {n}").map_err(err)?;
        }
        loads.push((format!("terrain/{name}"), view_load));
    }
    let scheme = planet_perf::query_power_scheme();
    let throttled: Vec<String> = reports.iter().filter(|r| crate::run_throttled(r)).map(|r| r.path_name.clone()).collect();
    let validity = if smoke { planet_perf::gate::Validity::default() } else { planet_perf::gate::validity(&throttled, &noisy) };
    let verdict =
        planet_perf::validity::SessionVerdict::assess(&crate::facts(ctx), scheme.as_deref(), &reports, smoke, &validity, &owner_override);
    if !smoke {
        crate::session_verdict_line(out, &verdict)?;
    }
    for (name, median) in &plan_lines {
        let word = if planet_perf::plan_budget_ok(*median) { "ok" } else { "OVER" };
        writeln!(out, "  {name}: CPU plan median {median:.2} ms (budget {}) {word}", planet_perf::PLAN_CPU_BUDGET_MS).map_err(err)?;
    }
    if smoke {
        // A smoke run prints no session verdict above; its one cause is still named.
        for w in verdict.warnings() {
            writeln!(out, "WARNING (not valid for time budgets): {w}").map_err(err)?;
        }
    }
    if !smoke {
        let off: Vec<String> = budget_lines
            .iter()
            .map(|(n, _, _)| *n)
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .filter(|n| !planet_perf::view_gpu_validity(&reports, &format!("terrain/{n}")).is_valid())
            .map(str::to_string)
            .collect();
        if !off.is_empty() {
            writeln!(
                out,
                "NOT VALID for GPU budgets (a graphics clock sample below {} MHz, ADR 0036; frame verdicts stand): {}",
                planet_perf::clock::GPU_CLOCK_FLOOR_MHZ,
                off.join(", ")
            )
            .map_err(err)?;
        }
    }
    for (name, total, gpu) in &budget_lines {
        let clock_state = planet_perf::view_gpu_validity(&reports, &format!("terrain/{name}"));
        // ADR 0034 as amended: the frame verdict holds at any clock state; only the GPU verdict needs the clock floor (ADR 0036).
        let power_cap = planet_perf::view_power_cap(&reports, &format!("terrain/{name}"));
        writeln!(out, "{}", planet_perf::terrain_view_line(name, total, gpu.as_ref(), &clock_state, power_cap, smoke)).map_err(err)?;
    }
    // Run-to-run noise within each view (its three runs), reported as the worst view.
    let mut worst_noise = 0.0f64;
    let names: std::collections::BTreeSet<&str> = budget_lines.iter().map(|(n, _, _)| *n).collect();
    for name in names {
        let medians: Vec<f64> = reports.iter().filter(|r| r.path_name == format!("terrain/{name}")).map(|r| r.stats.median).collect();
        worst_noise = worst_noise.max(planet_perf::run_to_run_noise(&medians).unwrap_or(0.0));
    }
    writeln!(out, "worst run-to-run noise within a view (max-min)/median: {worst_noise:.3}").map_err(err)?;
    let json = planet_perf::report_json_full(
        &crate::facts(ctx),
        scheme.as_deref(),
        &owner_override,
        &validity,
        &protocol,
        &reports,
        &warmups,
        &loads,
    );
    if smoke && o.out.is_none() {
        return writeln!(out, "smoke run: no log written (pass --out to keep it)").map_err(err);
    }
    let path = o.out.clone().unwrap_or_else(|| std::path::Path::new("perf").join("logs").join("terrain.json"));
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(err)?;
    }
    // Compare with the last valid session of this scene (report only), then keep this one as the baseline if it is valid.
    let baseline = planet_perf::compare::baseline_path(&path);
    // Without a baseline file yet, the previous log of this scene stands in (it is used only if it was valid).
    let last_valid = planet_perf::compare::choose_baseline(std::fs::read(&baseline).ok(), std::fs::read(&path).ok());
    let gpu_baseline = planet_perf::compare::gpu_baseline_path(&path);
    let last_gpu_valid = planet_perf::compare::choose_baseline(std::fs::read(&gpu_baseline).ok(), std::fs::read(&path).ok());
    let lines = planet_perf::compare::comparison_lines_gpu(last_valid.as_deref(), last_gpu_valid.as_deref(), json.as_bytes());
    for line in &lines {
        writeln!(out, "{line}").map_err(err)?;
    }
    std::fs::write(&path, &json).map_err(err)?;
    if planet_perf::compare::replaces_baseline(json.as_bytes()) {
        std::fs::write(&baseline, &json).map_err(err)?;
    }
    if planet_perf::compare::replaces_gpu_baseline(json.as_bytes()) {
        std::fs::write(&gpu_baseline, &json).map_err(err)?;
    }
    writeln!(out, "wrote {}", path.display()).map_err(err)
}

#[cfg(test)]
mod tests {
    use super::*;

    // spec: STRM-005
    #[test]
    fn the_mesh_source_stops_a_cancelled_job_and_builds_the_same_tile_when_live() {
        use planet_streaming::{CancelToken, TileSource};
        let world =
            std::sync::Arc::new(WorldTerrain::open(crate::worldfield::legacy_world(5, RADIUS_M), 8).expect("a small in-memory world"));
        let source = MeshSource { world, max_level: 22, cells: 16 };
        let tile = TileId::new(Face(2), 5, 3, 4).unwrap();
        assert!(source.load_staged(tile, &CancelToken::cancelled()).unwrap().is_none(), "cancelled before it starts: no tile");
        let live = source.load_staged(tile, &CancelToken::never()).unwrap().expect("a live job returns its tile");
        assert_eq!(live, source.load(tile).unwrap(), "the staged path builds the tile of the plain one");
    }

    // spec: ATMO-012
    #[test]
    fn a_tile_job_computes_the_water_of_its_tile_and_the_plan_then_asks_the_field_nothing() {
        use planet_frame::water::WaterTileCache;
        use planet_streaming::{CancelToken, TileSource};
        let world = std::sync::Arc::new(
            WorldTerrain::open(planet_world_def::WorldDefinition::single_planet(RADIUS_M, 5), 128)
                .expect("a small in-memory world")
                .bounding_water(),
        );
        let source = MeshSource { world: std::sync::Arc::clone(&world), max_level: 22, cells: 16 };
        let tiles: Vec<TileId> =
            (0..6u8).flat_map(|f| [TileId::new(Face(f), 2, 1, 2).unwrap(), TileId::new(Face(f), 4, 7, 9).unwrap()]).collect();
        // A cancelled job leaves nothing; the jobs of the live tiles fill the book.
        assert!(source.load_staged(tiles[0], &CancelToken::cancelled()).unwrap().is_none());
        assert_eq!(world.water_book().filled(), 0, "a cancelled job computes no water");
        for t in &tiles {
            source.load_staged(*t, &CancelToken::never()).unwrap().unwrap();
        }
        assert_eq!(world.water_book().filled(), tiles.len() as u64);
        // The plan's cache answers every tile from the book: no field query, no miss (no store block read on the plan thread).
        let mut cache = WaterTileCache::with_book(world.water_book());
        let from_book: Vec<_> = world
            .with_water(|f| {
                tiles.iter().map(|t| cache.tile_water(f, &planet_core::cube::TangentWarp, *t, RADIUS_M).unwrap()).collect::<Vec<_>>()
            })
            .unwrap()
            .unwrap();
        assert_eq!((cache.queries, cache.tile_misses, cache.book_hits), (0, 0, tiles.len() as u64));
        // The same answers as the plan thread's own query (the answer is a pure function of the tile and the field, CON-14).
        let mut own = WaterTileCache::new();
        let direct: Vec<_> = world
            .with_water(|f| {
                tiles.iter().map(|t| own.tile_water(f, &planet_core::cube::TangentWarp, *t, RADIUS_M).unwrap()).collect::<Vec<_>>()
            })
            .unwrap()
            .unwrap();
        assert_eq!(from_book, direct);
        assert!(
            own.queries > 0 && from_book.iter().any(Option::is_some) && from_book.iter().any(Option::is_none),
            "the tiles are a mix of sea and land"
        );
        // A world without the lit path computes no water in its jobs (the debug path pays nothing).
        let debug =
            std::sync::Arc::new(WorldTerrain::open(planet_world_def::WorldDefinition::single_planet(RADIUS_M, 5), 128).expect("world"));
        MeshSource { world: std::sync::Arc::clone(&debug), max_level: 22, cells: 16 }.load(tiles[1]).unwrap();
        assert_eq!(debug.water_book().filled(), 0);
    }

    // spec: ATMO-020
    #[test]
    fn a_tile_job_keeps_the_exact_minimum_of_its_own_vertices_beside_a_wet_answer_and_only_there() {
        use planet_streaming::{CancelToken, TileSource};
        let world = std::sync::Arc::new(
            WorldTerrain::open(planet_world_def::WorldDefinition::single_planet(RADIUS_M, 5), 128)
                .expect("a small in-memory world")
                .bounding_water(),
        );
        let tiles: Vec<TileId> =
            (0..6u8).flat_map(|f| [TileId::new(Face(f), 2, 1, 2).unwrap(), TileId::new(Face(f), 4, 7, 9).unwrap()]).collect();
        let (mut wet_seen, mut dry_seen) = (0, 0);
        let source = MeshSource { world: std::sync::Arc::clone(&world), max_level: 22, cells: 16 };
        assert!(source.load_staged(tiles[0], &CancelToken::cancelled()).unwrap().is_none());
        assert_eq!(world.water_book().min_height(tiles[0]), None, "a cancelled job keeps no minimum");
        let field = world.field().unwrap();
        for t in &tiles {
            let built = source.load_staged(*t, &CancelToken::never()).unwrap().unwrap();
            let book = world.water_book();
            // The minimum recomputed from the tile as the shader shades it: every lattice vertex's height, skirts excluded.
            let n = (built.cells() as usize + 1) * (built.cells() as usize + 1);
            let recomputed = built.shade_all()[..n].iter().map(|v| v.height).fold(f32::INFINITY, f32::min);
            if book.get(*t).flatten().is_some() {
                wet_seen += 1;
                assert_eq!(built.min_height_m(), recomputed, "{t:?}: min_height_m matches shaded own vertices");
                assert_eq!(
                    book.min_height(*t),
                    Some(built.conservative_min_height_m()),
                    "{t:?}: the job's minimum is the mesh's conservative minimum (GEN-237)"
                );
                // And the field's own minimum over the lattice, up to the 16-bit quantisation (0.5 mm at most) and f32 rounding.
                let m = (0..=16u32)
                    .flat_map(|j| (0..=16u32).map(move |i| (i, j)))
                    .map(|(i, j)| field.height(t.sample_direction(&TangentWarp, 16, i, j)))
                    .fold(f64::INFINITY, f64::min);
                assert!((f64::from(recomputed) - m).abs() <= 2.0e-3 + 1.0e-6 * m.abs(), "{t:?}: {recomputed} against {m}");
            } else {
                dry_seen += 1;
                assert_eq!(book.min_height(*t), None, "{t:?}: a dry tile keeps no minimum");
            }
        }
        assert!(wet_seen > 0 && dry_seen > 0, "the tiles are a mix of sea and land");
    }

    /// A height field that counts the samples it is asked for.
    struct Sampled<'a> {
        inner: planet_generators::height::Reference,
        calls: &'a std::sync::atomic::AtomicUsize,
    }

    impl planet_generators::height::HeightField for Sampled<'_> {
        fn height(&self, dir: Vec3) -> f64 {
            self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            self.inner.height(dir)
        }
        fn seed(&self) -> u64 {
            self.inner.seed()
        }
        fn implementation_id(&self) -> &'static str {
            self.inner.implementation_id()
        }
        fn version(&self) -> u32 {
            self.inner.version()
        }
        fn max_abs_height_m(&self) -> f64 {
            self.inner.max_abs_height_m()
        }
    }

    // spec: STRM-005
    #[test]
    fn the_cancel_guard_answers_as_its_inner_field_does_and_nothing_once_cancelled() {
        use planet_generators::height::HeightField;
        struct Flat;
        impl HeightField for Flat {
            fn height(&self, _: Vec3) -> f64 {
                1.0
            }
            fn seed(&self) -> u64 {
                1
            }
            fn implementation_id(&self) -> &'static str {
                "flat-test"
            }
            fn version(&self) -> u32 {
                1
            }
            fn max_abs_height_m(&self) -> f64 {
                100.0
            }
        }
        let (never, cancelled) = (planet_streaming::CancelToken::never(), planet_streaming::CancelToken::cancelled());
        let (live, dead) = (CancelGuarded { inner: &Flat, cancel: &never }, CancelGuarded { inner: &Flat, cancel: &cancelled });
        let d = Vec3::new(1.0, 0.0, 0.0);
        assert_eq!(live.height(d), 1.0);
        assert_eq!(dead.height(d), 0.0);
    }

    // spec: STRM-005
    #[test]
    fn a_cancelled_tile_job_stops_reading_at_its_next_sample_and_a_live_one_builds_the_same_tile() {
        use planet_generators::height::HeightField;
        use std::sync::atomic::{AtomicUsize, Ordering};
        let tile = TileId::new(Face(1), 6, 5, 9).unwrap();
        let (live_calls, cancelled_calls, direct_calls) = (AtomicUsize::new(0), AtomicUsize::new(0), AtomicUsize::new(0));
        fn make(calls: &AtomicUsize) -> Sampled<'_> {
            Sampled { inner: planet_generators::height::Reference(7), calls }
        }
        let direct = tile_for(&make(&direct_calls), tile, 16, RADIUS_M);
        let (inner, never) = (make(&live_calls), planet_streaming::CancelToken::never());
        let guarded = CancelGuarded { inner: &inner, cancel: &never };
        assert_eq!(tile_for(&guarded, tile, 16, RADIUS_M), direct, "the guard changes nothing while live");
        assert_eq!(live_calls.load(Ordering::SeqCst), direct_calls.load(Ordering::SeqCst));
        assert_eq!(guarded.inputs_hash(), inner.inputs_hash(), "keys are the inner field's");
        let (inner, cancelled) = (make(&cancelled_calls), planet_streaming::CancelToken::cancelled());
        let guarded = CancelGuarded { inner: &inner, cancel: &cancelled };
        let _ = tile_for(&guarded, tile, 16, RADIUS_M);
        assert_eq!(cancelled_calls.load(Ordering::SeqCst), 0, "a cancelled job reads nothing more");
        assert!(direct_calls.load(Ordering::SeqCst) > 100, "the tile does read the field");
    }

    // spec: GEN-021, STRM-021
    #[test]
    fn a_guarded_field_over_a_bake_builds_the_tile_and_key_of_the_unguarded_field_with_the_bakes_climate() {
        use planet_core::cube::TangentWarp;
        use planet_generators::climate::analytic_climate;
        use planet_generators::erosion::ErosionGenerator;
        use planet_generators::global::{bake, GridSource};
        use planet_generators::height::HeightField;
        use planet_generators::terrain::TerrainGenerator;
        use planet_world_def::{BodyId, GenContext, WorldDefinition};
        let g = bake(7, &TangentWarp, 64, 2).unwrap();
        let src = GridSource(&g);
        let def = WorldDefinition::single_planet(RADIUS_M, 7);
        let (terrain, eroded) = (
            TerrainGenerator.field(&GenContext::new(&def), BodyId::PLANET, &src, [3; 16]).unwrap(),
            ErosionGenerator.field(&GenContext::new(&def), BodyId::PLANET, &src, [3; 16]).unwrap(),
        );
        let tile = TileId::new(Face(2), 5, 9, 14).unwrap();
        let never = planet_streaming::CancelToken::never();
        for (name, inner) in [("terrain", &terrain as &dyn HeightField), ("eroded", &eroded as &dyn HeightField)] {
            let guarded = CancelGuarded { inner, cancel: &never };
            assert_eq!(guarded.climate_version_word(), inner.climate_version_word(), "{name}");
            assert_eq!(guarded.climate(&TangentWarp, tile), inner.climate(&TangentWarp, tile), "{name}");
            let (a, b) = (tile_for(&guarded, tile, 16, RADIUS_M), tile_for(inner, tile, 16, RADIUS_M));
            assert_eq!(a, b, "{name}: the guard changes nothing, the key and the climate included");
            assert_ne!(inner.climate(&TangentWarp, tile), analytic_climate(7, &TangentWarp, tile), "{name}: it is the bake's climate");
        }
    }

    // spec: TEST-008
    #[test]
    fn a_bundle_definition_hash_is_checked_against_the_single_planet_it_names() {
        let right = definition_hash(3, RADIUS_M);
        assert!(check_definition(right, 3, RADIUS_M).is_ok());
        let none = check_definition(0, 3, RADIUS_M).unwrap_err();
        assert!(none.contains("predates the WorldDefinition") && none.contains(&format!("{right:016x}")), "{none}");
        let other = check_definition(right, 4, RADIUS_M).unwrap_err();
        assert!(other.contains("can only rebuild") && other.contains(&format!("{right:016x}")), "{other}");
        assert!(check_definition(right, 3, RADIUS_M + 1.0).is_err(), "the radius is part of the definition");
    }

    // spec: TEST-008
    #[test]
    fn a_recorded_world_is_refused_when_its_hash_field_or_radius_differs() {
        use planet_frame::{plan_terrain, BundleWorld, TerrainBundle, TerrainRequest, TerrainView};
        let def = planet_world_def::WorldDefinition::single_planet(RADIUS_M, 5);
        let toml = planet_world_def::toml_io::to_toml(&def).unwrap();
        let (_, camera) = planet_frame::scripted_views(RADIUS_M, 4.0 / 3.0, 5)[3];
        let lod = planet_frame::LodParams { cells: 16, viewport_h_px: 192.0, tau_px: 4.0, ..planet_frame::LodParams::earth_1080p() };
        let request =
            TerrainRequest { camera, size: (256, 192), view: TerrainView::Level, lod, face_mapping: "tangent-v1".into(), seed: 5 };
        let plan = plan_terrain(&request).unwrap();
        let world = BundleWorld { height_field: "cpu-erosion-v1".into(), global_res: 8, definition_toml: toml, ..Default::default() };
        let bundle = TerrainBundle {
            generator_version: 2,
            implementation_id: "x".into(),
            mesh_version: 1,
            definition_hash: def.hash(),
            material_hash: None,
            cover_hash: None,
            build_hash: None,
            adapter: "a".into(),
            commit: None,
            build: None,
            world: Some(world.clone()),
            sun: None,
            request,
            plan,
        };
        assert!(world_of_bundle(&world, &bundle, None).is_ok(), "the canonical text round-trips to the recorded hash");
        let e = world_of_bundle(&world, &TerrainBundle { definition_hash: def.hash() ^ 1, ..bundle.clone() }, None).err().unwrap();
        assert!(e.contains("its recorded world hashes to"), "{e}");
        let wrong_field = BundleWorld { height_field: "cpu-terrain-v1".into(), ..world.clone() };
        assert!(world_of_bundle(&wrong_field, &bundle, None).err().unwrap().contains("cpu-erosion-v1"));
        let mut other_radius = bundle.clone();
        other_radius.request.lod.radius_m += 1.0;
        assert!(world_of_bundle(&world, &other_radius, None).err().unwrap().contains("radius"));
    }

    // spec: TEST-071
    #[test]
    fn a_bundle_of_another_version_is_refused_naming_its_commit_or_the_way_to_find_it() {
        use planet_frame::{plan_terrain, TerrainBundle, TerrainRequest, TerrainView};
        let (_, camera) = planet_frame::scripted_views(RADIUS_M, 4.0 / 3.0, 1)[3];
        let lod = planet_frame::LodParams { cells: 16, viewport_h_px: 192.0, tau_px: 4.0, ..planet_frame::LodParams::earth_1080p() };
        let request = TerrainRequest { camera, size: (64, 48), view: TerrainView::Level, lod, face_mapping: "tangent-v1".into(), seed: 1 };
        let plan = plan_terrain(&request).unwrap();
        let other_build = |commit: Option<&str>| {
            TerrainBundle {
                generator_version: GENERATOR_VERSION,
                implementation_id: "another-build".into(),
                mesh_version: planet_generators::mesh::MESH_VERSION,
                definition_hash: 0,
                material_hash: None,
                cover_hash: None,
                build_hash: None,
                adapter: "a".into(),
                commit: commit.map(str::to_string),
                build: None,
                world: None,
                sun: None,
                request: request.clone(),
                plan: plan.clone(),
            }
            .to_text()
        };
        let path = Path::new("b.bundle");
        let with = open_terrain_bundle(&other_build(Some("0123abc")), path, None).err().unwrap();
        assert!(with.contains("commit 0123abc") && with.contains("repro <bundle> --at-commit"), "{with}");
        let without = open_terrain_bundle(&other_build(None), path, None).err().unwrap();
        assert!(without.contains("records no commit") && without.contains("git log -S"), "{without}");
    }

    // spec: TEST-071
    #[test]
    fn a_bundle_of_a_stored_bake_replays_from_the_store_and_a_bake_beyond_the_memory_limit_without_one_says_so() {
        use planet_frame::{plan_terrain, BundleWorld, TerrainBundle, TerrainRequest, TerrainView};
        let seed = crate::parse_args(&["test-render".to_string(), "--scene".to_string(), "lit".to_string()]).expect("options").seed;
        let def = planet_world_def::WorldDefinition::single_planet(RADIUS_M, seed);
        let toml = planet_world_def::toml_io::to_toml(&def).unwrap();
        let (_, camera) = planet_frame::scripted_views(RADIUS_M, 4.0 / 3.0, seed)[3];
        let lod = planet_frame::LodParams { cells: 16, viewport_h_px: 192.0, tau_px: 4.0, ..planet_frame::LodParams::earth_1080p() };
        let request = TerrainRequest { camera, size: (256, 192), view: TerrainView::Level, lod, face_mapping: "tangent-v1".into(), seed };
        let plan = plan_terrain(&request).unwrap();
        let bundle_of = |global_res: u32| {
            let world =
                BundleWorld { height_field: "cpu-erosion-v1".into(), global_res, definition_toml: toml.clone(), ..Default::default() };
            let bundle = TerrainBundle {
                generator_version: 2,
                implementation_id: "x".into(),
                mesh_version: 1,
                definition_hash: def.hash(),
                material_hash: None,
                cover_hash: None,
                build_hash: None,
                adapter: "a".into(),
                commit: None,
                build: None,
                world: Some(world.clone()),
                sun: None,
                request: request.clone(),
                plan: plan.clone(),
            };
            (world, bundle)
        };
        // A bake of 4096 cells is not made in memory: the replay says to name the stored bake.
        let (big, big_bundle) = bundle_of(4096);
        let e = world_of_bundle(&big, &big_bundle, None).err().unwrap();
        assert!(e.contains("--store DIR") && e.contains("4096"), "{e}");
        // A stored bake of 32 cells gives the heights of the same bake made in memory, bit for bit.
        let dir = std::env::temp_dir().join(format!("planet-bundle-store-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let args: Vec<String> = ["generate", "--global-dir", dir.to_str().unwrap(), "--global-res", "32", "--threads", "2"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        crate::run(&args, &mut Vec::new()).unwrap();
        let (small, small_bundle) = bundle_of(32);
        let memory = world_of_bundle(&small, &small_bundle, None).unwrap();
        let stored = world_of_bundle(&small, &small_bundle, Some(&dir)).unwrap();
        let (a, b) = (memory.field().unwrap(), stored.field().unwrap());
        for k in 0..16 {
            let d = planet_core::Vec3::from_lat_lon(0.3 * f64::from(k) - 2.0, 0.7 * f64::from(k));
            assert_eq!(a.height(d).to_bits(), b.height(d).to_bits(), "direction {k}");
        }
        // A directory that is no store refuses to open, naming it.
        let e = world_of_bundle(&small, &small_bundle, Some(&dir.join("nothing"))).err().unwrap();
        assert!(e.contains("no such store directory"), "{e}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
