//! SPIKE-168 (S-Instancing-2 P2): X2's boundary sheet for neutral (N: X2 placement with footprint suppression B) against the
//! full cover-distribution model (F), same patches and poses. Copied from x2_boundary_sheet.rs; grass marks sized by scale.
//! X2's text: Renders the patch through the production lit path (the alpine golden
//! harness: compact tiles, ground pack, atmosphere, one-material flags) at 1.8, 30 and 300 m under a 14-degree sun, then draws
//! the census run's instances as debug marks (CPU-projected, CPU ray-marched occlusion; no instance meshes, no instance
//! lighting or shadows: X1's draw path is not merged). Spike branch only; no golden.
//!
//! `cargo run --release -p planet --example x2_boundary_sheet -- --place piedmont --lat L --lon L --csv FILE --out DIR`

use planet_core::cube::TangentWarp;
use planet_core::{PlanetFixed, Vec3};
use planet_frame::camera::Camera;
use planet_frame::look::atmosphere::Atmosphere;
use planet_frame::look::file::LookParams;
use planet_frame::look::materials::MaterialParams;
use planet_frame::look::LitPlan;
use planet_frame::pool::compact_format_pool_with;
use planet_frame::surface_material::build_part;
use planet_frame::{plan_terrain_cached, LodParams, SelectionCache, TerrainRequest, TerrainView};
use planet_generators::compact::{compact_tile_field, slot_bytes};
use planet_generators::height::HeightField;
use planet_render::groundpack::GroundPack;
use planet_render::{AdapterPolicy, GpuContext, TerrainRenderer};
use planet_testkit::{write_png, Image};
use planet_world_def::surface_material::SurfaceMaterialTable;
use std::path::{Path, PathBuf};

#[path = "x2_shared/layer.rs"]
mod layer;
use layer::open_world;

const R: f64 = 6_371_000.0;
const SEED: u64 = 14;
const SIZE: (u32, u32) = (640, 360);
const CELLS: u32 = 32;
const EV: f32 = 14.5;

struct Inst {
    opt: String,
    kind: u16,
    r: f64,
    h: f64,
    dir: Vec3,
}

fn read_instances(path: &Path) -> Result<Vec<Inst>, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut v = Vec::new();
    for line in text.lines().skip(1) {
        let f: Vec<&str> = line.split(',').collect();
        let p = |i: usize| f[i].parse::<f64>().map_err(|e| format!("{line}: {e}"));
        v.push(Inst {
            opt: f[0].into(),
            kind: f[2].parse().map_err(|e| format!("{e}"))?,
            r: p(5)?,
            h: p(6)?,
            dir: Vec3::new(p(7)?, p(8)?, p(9)?),
        });
    }
    Ok(v)
}

fn render(ctx: &GpuContext, pack: &GroundPack, field: &dyn HeightField, camera: Camera, sun: Vec3, finest: u8) -> Result<Image, String> {
    let lod = LodParams {
        cells: CELLS,
        viewport_h_px: f64::from(SIZE.1),
        tau_px: 2.5,
        max_level: finest,
        max_height_m: LodParams::earth_1080p().max_height_m.max(field.max_abs_height_m() + 10.0),
        ..LodParams::earth_1080p()
    };
    let mut plan = plan_terrain_cached(
        &TerrainRequest { camera, size: SIZE, view: TerrainView::Level, lod, face_mapping: "tangent-v1".into(), seed: SEED },
        field,
        &mut SelectionCache::new(),
    )
    .map_err(|e| format!("plan: {e:?}"))?;
    let block_slots = (plan.nodes.len() as u32 + 64).max(1024);
    let pool = compact_format_pool_with((256 << 20) + 4 * u64::from(block_slots) * slot_bytes(CELLS), CELLS, block_slots, 1)
        .map_err(|e| format!("{e:?}"))?;
    let mut r = TerrainRenderer::with_pools_and_ground(ctx, SIZE, CELLS, pool, Some(pack));
    r.enable_lit(ctx);
    r.enable_atmosphere(ctx, &Atmosphere::earth(R));
    for node in &plan.nodes {
        if r.slot_of(node.tile).is_none() {
            let t = compact_tile_field(field, &TangentWarp, node.tile, CELLS, R);
            r.upload_tile(ctx, &t).map_err(|e| format!("{e:?}"))?;
        }
    }
    let look = LookParams::default();
    let table = SurfaceMaterialTable::earth();
    let appearance = look.surface_material.appearance_for(&table);
    let pbr: Vec<(Option<String>, f32, f32)> = look
        .surface_material
        .pbr_for(&table)
        .iter()
        .map(|m| (m.set.as_ref().map(|s| s.as_str().to_string()), m.f0 as f32, m.metallic as f32))
        .collect();
    let mut lit = LitPlan::fixed(EV).with_atmosphere(&look, R).map_err(|e| format!("{e:?}"))?;
    lit.sun_dir = [sun.x as f32, sun.y as f32, sun.z as f32];
    lit.materials = MaterialParams::EARTH;
    plan.lit = Some(lit);
    let n = plan.nodes.len();
    let levels = vec![Some(0.0f32); n];
    let (mut part, _) = build_part(&table, &appearance, true, R, &vec![None; n], &levels).map_err(|e| format!("{e:?}"))?;
    part.pbr = pbr;
    plan.surface_material = Some(part);
    planet_frame::one_material::apply_one_material_flags(&table, &mut plan, &vec![None; n], |tile| r.tile_driver_ranges(tile), |_| None);
    for _ in 0..2 {
        r.render(ctx, &plan, false).map_err(|e| format!("{e:?}"))?;
    }
    let f = r.read_color(ctx);
    Ok(Image::new(f.width, f.height, f.rgba))
}

fn put(img: &mut Image, x: i64, y: i64, c: [u8; 3]) {
    if x >= 0 && y >= 0 && (x as u32) < img.width && (y as u32) < img.height {
        img.set_pixel(x as u32, y as u32, [c[0], c[1], c[2], 255]);
    }
}

/// Debug marks: rocks as boxes (boulder orange, scree yellow, dark outline), grass clumps as green dots within 45 m.
fn overlay(base: &Image, cam: &Camera, field: &dyn HeightField, insts: &[&Inst]) -> (Image, usize) {
    let mut img = base.clone();
    let focal = f64::from(SIZE.1) * 0.5 / libm::tan(cam.fov_y_rad * 0.5);
    let mut items: Vec<(f64, &Inst, Vec3)> = Vec::new();
    for i in insts {
        let p = i.dir * (R + i.h) + i.dir * if i.kind == 3 { 0.6 * i.r } else { 0.3 * i.r };
        let dist = (p - cam.position.0).length();
        if i.kind == 3 && dist > 45.0 {
            continue;
        }
        items.push((dist, i, p));
    }
    items.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut drawn = 0;
    for (_, i, p) in items {
        let rel = p - cam.position.0;
        let c = cam.project(rel);
        if c[3] <= cam.near_m {
            continue;
        }
        let (sx, sy) = ((c[0] / c[3] * 0.5 + 0.5) * f64::from(SIZE.0), (0.5 - c[1] / c[3] * 0.5) * f64::from(SIZE.1));
        if sx < -20.0 || sy < -20.0 || sx > f64::from(SIZE.0) + 20.0 || sy > f64::from(SIZE.1) + 20.0 {
            continue;
        }
        // Occlusion: march the ray from the camera to the mark against the authoritative height.
        let steps = 48;
        let occluded = (1..steps).any(|k| {
            let q = cam.position.0 + rel * (f64::from(k) / f64::from(steps));
            q.length() - R < field.height(q.normalized()) - 0.02
        });
        if occluded {
            continue;
        }
        drawn += 1;
        let rad = if i.kind == 3 { (i.r * focal / c[3]).clamp(0.8, 3.0) } else { (i.r * focal / c[3]).max(1.2) };
        let col = match i.kind {
            1 => [235, 120, 40],
            2 => [250, 220, 50],
            _ => [40, 230, 60],
        };
        let rr = rad.ceil() as i64;
        let (cx, cy) = (sx.round() as i64, sy.round() as i64);
        for dy in -rr..=rr {
            for dx in -rr..=rr {
                if i.kind == 3 {
                    if (dx * dx + dy * dy) as f64 <= rad * rad {
                        put(&mut img, cx + dx, cy + dy, col);
                    }
                } else {
                    let edge = dx.abs() == rr || dy.abs() == rr;
                    put(&mut img, cx + dx, cy + dy, if edge { [30, 20, 10] } else { col });
                }
            }
        }
    }
    (img, drawn)
}

fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let (mut place, mut lat, mut lon, mut out, mut csv) =
        (String::new(), 0.0f64, 0.0f64, PathBuf::from("target/review/p2"), PathBuf::new());
    let mut regions: Option<PathBuf> = None;
    while let Some(a) = args.next() {
        let mut v = || args.next().ok_or(format!("{a} needs a value"));
        match a.as_str() {
            "--place" => place = v()?,
            "--lat" => lat = v()?.parse().map_err(|e| format!("{e}"))?,
            "--lon" => lon = v()?.parse().map_err(|e| format!("{e}"))?,
            "--out" => out = PathBuf::from(v()?),
            "--csv" => csv = PathBuf::from(v()?),
            "--regions" => regions = Some(PathBuf::from(v()?)),
            x => return Err(format!("unknown option {x}")),
        }
    }
    let insts = read_instances(&csv)?;
    let ctx = GpuContext::new(AdapterPolicy::from_env()).map_err(|e| format!("{e:?}"))?;
    let pack =
        GroundPack::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/assets/ground-pack")).map_err(|e| format!("{e:?}"))?;
    let world = open_world(&place, regions.as_deref())?;
    let field = world.field()?;
    let up = Vec3::from_lat_lon(lat.to_radians(), lon.to_radians());
    let east = Vec3::new(0.0, 0.0, 1.0).cross(up).normalized();
    let north = up.cross(east).normalized();
    // Heading 200 degrees (the piedmont-m300 pose) or 120 degrees (the alpine golden pose).
    let hd = if place == "alpine" { 120.0f64 } else { 200.0 }.to_radians();
    let fwd = (north * libm::cos(hd) + east * libm::sin(hd)).normalized();
    let right = fwd.cross(up).normalized();
    let sun_elev = 14.0f64.to_radians();
    let sun = (up * libm::sin(sun_elev) + (right * 0.85 + fwd * 0.52).normalized() * libm::cos(sun_elev)).normalized();
    let mut summary = String::new();
    for (name, alt, back, pitch, finest) in
        [("1.8m", 1.8f64, 12.0f64, 6.0f64, 18u8), ("30m", 30.0, 110.0, 15.0, 17), ("300m", 300.0, 900.0, 20.0, 16)]
    {
        let foot = (up * R - fwd * back).normalized();
        let ground = field.height(foot);
        let aspect = f64::from(SIZE.0) / f64::from(SIZE.1);
        let cam =
            Camera::at_surface_point(PlanetFixed(foot * (R + ground + alt)), fwd, pitch.to_radians(), 60.0f64.to_radians(), aspect, 0.05);
        let img = render(&ctx, &pack, field.as_ref(), cam, sun, finest)?;
        write_png(&out.join(format!("{place}-{name}-ground.png")), &img).map_err(|e| e.to_string())?;
        for (opt, label) in [("N", "neutral"), ("F", "full")] {
            let sel: Vec<&Inst> = insts.iter().filter(|i| i.opt == opt).collect();
            let (ov, n) = overlay(&img, &cam, field.as_ref(), &sel);
            write_png(&out.join(format!("{place}-{name}-{label}.png")), &ov).map_err(|e| e.to_string())?;
            summary += &format!("{place} {name} {opt}: {n} marks drawn\n");
        }
    }
    std::fs::write(out.join(format!("{place}-sheet-notes.txt")), &summary).map_err(|e| e.to_string())?;
    print!("{summary}");
    Ok(())
}
