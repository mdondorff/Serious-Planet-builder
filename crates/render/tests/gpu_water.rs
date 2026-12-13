//! Tier C: the water pass through the terrain renderer (ADR 0041 points 4 to 6 and 9, ADR 0042 point 2, ADR 0053): water on the
//! terrain's own grid on compact tiles, with and without the atmosphere; the shoreline from `W - h_morph` against a CPU oracle of
//! the depth; the synthetic lava lake through the same pass (the retrofit, ADR 0041 point 7); the coastal-flight flicker metric; nothing
//! created per frame; the frame targets equal to the compiled graph's count; goldens of the discrete shoreline views.

use std::sync::Arc;

use planet_core::cube::TangentWarp;
use planet_core::{PlanetFixed, TileId, Vec3};
use planet_frame::look::atmosphere::Atmosphere;
use planet_frame::look::file::LookParams;
use planet_frame::look::water::{class_flicker_both, water_class, ClassMap, WaterClass, WaterLook, FLICKER_BUDGET};
use planet_frame::look::{self, LitPlan};
use planet_frame::pool::compact_format_pool_with;
use planet_frame::water::{plan_water, WaterPlan, WaterRequest, WaterSource, WaterTileCache, WaterView};
use planet_frame::{plan_terrain_field, Camera, LodParams, TerrainPlan, TerrainRequest, TerrainView};
use planet_generators::compact::compact_tile_field;
use planet_generators::global::ReadError;
use planet_generators::height::{HeightField, Reference};
use planet_generators::water::{WaterBodyId, WaterSample};
use planet_render::graph::{lit_frame_graph, LitShape};
use planet_render::{AdapterPolicy, ExecError, GpuContext, TerrainRenderer};
use planet_streaming::PoolConfig;
use planet_testkit::{GoldenChecks, Image, Tolerance};
use planet_world_def::{LiquidKind, LiquidKindId, LiquidTable, WorldDefinition};

const R: f64 = 6_371_000.0;
const CELLS: u32 = 16;
const FINEST: u8 = 26;
/// A sunny day's fixed exposure.
const EV: f32 = 14.0;
const FOV: f64 = 60.0;

fn inspect_dir() -> std::path::PathBuf {
    planet_testkit::repo_root().join("target").join("review").join("water-inspection")
}

fn lod_for(size: (u32, u32)) -> LodParams {
    LodParams {
        cells: CELLS,
        viewport_h_px: 2.0 * f64::from(size.1).max(128.0),
        tau_px: 4.0,
        max_level: FINEST,
        max_height_m: 40_000.0,
        ..LodParams::earth_1080p()
    }
}

fn compact_pool() -> PoolConfig {
    let block_slots = 40 * 40;
    compact_format_pool_with(
        (128 << 20) + 4 * u64::from(block_slots) * planet_generators::compact::slot_bytes(CELLS),
        CELLS,
        block_slots,
        1,
    )
    .unwrap()
}

fn new_renderer(ctx: &GpuContext, size: (u32, u32)) -> TerrainRenderer {
    let mut r = TerrainRenderer::with_pools(ctx, size, CELLS, compact_pool());
    r.enable_lit(ctx);
    r
}

fn upload_all(ctx: &GpuContext, r: &mut TerrainRenderer, plan: &TerrainPlan, field: &dyn HeightField) {
    for n in &plan.nodes {
        if r.slot_of(n.tile).is_some() {
            continue;
        }
        r.upload_tile(ctx, &compact_tile_field(field, &TangentWarp, n.tile, CELLS, R)).unwrap();
    }
}

/// The sea of the tests: water wherever the reference terrain is at or below the level (a test-only producer: the sea of the
/// production bake needs a bake, and the pass reads W through the same trait).
struct HeightSea<'a> {
    field: &'a dyn HeightField,
    level: f64,
}

impl WaterSource for HeightSea<'_> {
    fn water_at(&self, dir: Vec3) -> Result<Option<WaterSample>, ReadError> {
        Ok((self.field.height(dir) <= self.level).then_some(WaterSample {
            level_m: self.level,
            body: WaterBodyId::SEA,
            kind: LiquidKindId::WATER,
        }))
    }
}

/// The first coast east of 30 E on 20 N whose sea lies to the west: the direction of the coast and the heading from the sea to the land.
fn coast(field: &dyn HeightField, level: f64) -> (Vec3, Vec3) {
    let at = |s: f64| {
        let lon = 30f64.to_radians() + s / (R * libm::cos(20f64.to_radians()));
        let la = 20f64.to_radians();
        Vec3::new(libm::cos(la) * libm::cos(lon), libm::cos(la) * libm::sin(lon), libm::sin(la))
    };
    let mut s = 0.0;
    let mut prev = field.height(at(s)) - level;
    loop {
        s += 50.0;
        let cur = field.height(at(s)) - level;
        if prev < 0.0 && cur >= 0.0 {
            let (mut a, mut b) = (s - 50.0, s);
            for _ in 0..40 {
                let m = 0.5 * (a + b);
                if field.height(at(m)) - level < 0.0 {
                    a = m
                } else {
                    b = m
                }
            }
            return (at(b), (at(b + 10.0) - at(b - 10.0)).normalized());
        }
        prev = cur;
        assert!(s < 4.0e6, "no coast found");
    }
}

/// A camera `alt` m above the water `back` m out to sea from the coast, looking along the heading to the land pitched down.
#[allow(clippy::too_many_arguments)]
fn coast_camera(c: Vec3, heading: Vec3, level: f64, alt: f64, back: f64, along: f64, pitch_deg: f64, aspect: f64) -> Camera {
    let pos_dir = (c + heading * ((along - back) / R)).normalized();
    Camera::at_surface_point(PlanetFixed(pos_dir * (R + level + alt)), heading, pitch_deg.to_radians(), FOV.to_radians(), aspect, 0.1)
}

struct Scene<'a> {
    camera: Camera,
    size: (u32, u32),
    field: &'a dyn HeightField,
}

impl Scene<'_> {
    fn terrain(&self) -> TerrainPlan {
        // The plans of the lit path bound their tiles up to the sea level (`WaterBounded`): the water above a culled seabed is drawn.
        let field = planet_generators::water::WaterBounded::borrowed(self.field, 0.0);
        let field: &dyn HeightField = &field;
        plan_terrain_field(
            &TerrainRequest {
                camera: self.camera,
                size: self.size,
                view: TerrainView::Level,
                lod: lod_for(self.size),
                face_mapping: "tangent-v1".into(),
                seed: self.field.seed(),
            },
            field,
        )
        .unwrap()
    }
}

fn water_plan(plan: &TerrainPlan, source: &dyn WaterSource, table: &LiquidTable, size: (u32, u32), t: f64, view: WaterView) -> WaterPlan {
    let look = LookParams::default();
    plan_water(
        &WaterRequest {
            source,
            map: &TangentWarp,
            liquids: table,
            look: &look.water,
            lod: &lod_for(size),
            time_s: t,
            view,
            cut: None,
            lakes: None,
        },
        &mut WaterTileCache::new(),
        plan,
    )
    .unwrap()
}

fn lit_plan(atmosphere: bool) -> LitPlan {
    let mut l = LitPlan::fixed(EV);
    if atmosphere {
        l = l.with_atmosphere(&LookParams::default(), R).unwrap();
    }
    l
}

/// Render `plan` lit (with `water`, or without) and read the HDR target back.
fn frame(ctx: &GpuContext, r: &mut TerrainRenderer, plan: &TerrainPlan, water: Option<&WaterPlan>, atmosphere: bool) -> Vec<[f32; 4]> {
    let mut p = plan.clone();
    p.lit = Some(lit_plan(atmosphere));
    p.water = water.cloned();
    r.render(ctx, &p, false).unwrap();
    r.lit_path().unwrap().read_hdr(ctx)
}

fn image_of(r: &TerrainRenderer, ctx: &GpuContext) -> Image {
    let f = r.read_color(ctx);
    Image::new(f.width, f.height, f.rgba)
}

fn factor() -> f64 {
    look::pre_exposure_factor_with(&look::SceneUnits::EARTH, f64::from(EV))
}

/// The class of a pixel of the class view by its palette colour (None when the colour is no palette entry).
fn decode(p: &[f32; 4]) -> Option<WaterClass> {
    let scale = core::f64::consts::FRAC_1_PI * factor();
    let c = [f64::from(p[0]) / scale, f64::from(p[1]) / scale, f64::from(p[2]) / scale];
    [WaterClass::Film, WaterClass::Foam, WaterClass::Shallow, WaterClass::Mid, WaterClass::Deep].into_iter().find(|k| {
        let w = WaterClass::COLOURS[*k as usize];
        (0..3).all(|i| (c[i] - w[i]).abs() < 0.02)
    })
}

/// The class map of a frame: the pixels the class view changed against the frame without water, decoded.
fn class_map(base: &[[f32; 4]], with: &[[f32; 4]], size: (u32, u32)) -> ClassMap {
    let mut c = vec![0u8; (size.0 * size.1) as usize];
    for (i, (a, b)) in base.iter().zip(with).enumerate() {
        if a != b {
            c[i] = decode(b).unwrap_or_else(|| panic!("pixel {i} of the class view is no palette colour: {b:?}")) as u8;
        }
    }
    ClassMap::new(size, c)
}

fn write_inspection(name: &str, img: &Image) {
    let dir = inspect_dir();
    std::fs::create_dir_all(&dir).unwrap();
    planet_testkit::write_png(&dir.join(format!("{name}.png")), img).unwrap();
}

/// The vertical depth of the water at the point of the water sphere a pixel's ray meets (the CPU oracle of the class view).
fn cpu_depth(cam: &Camera, size: (u32, u32), x: u32, y: u32, field: &dyn HeightField, level: f64) -> Option<f64> {
    let (right, up, fwd) = cam.ray_frame();
    let (u, v) = (2.0 * (f64::from(x) + 0.5) / f64::from(size.0) - 1.0, 1.0 - 2.0 * (f64::from(y) + 0.5) / f64::from(size.1));
    let dir = (fwd + right * u + up * v).normalized();
    let from = cam.position.0;
    let b = from.dot(dir);
    let l = from.length();
    let radius = R + level;
    let c = (l - radius) * (l + radius);
    let disc = b * b - c;
    if disc < 0.0 {
        return None;
    }
    let t = if c >= 0.0 { -b - disc.sqrt() } else { -b + disc.sqrt() };
    if t <= 0.0 {
        return None;
    }
    let p = from + dir * t;
    Some(level - field.height(p.normalized()))
}

fn fnv(h: u64, bytes: &[u8]) -> u64 {
    bytes.iter().fold(h, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x100_0000_01b3))
}

// spec: REND-016, ATMO-004
#[test]
fn the_lit_water_and_atmosphere_frames_over_compact_blocks_are_the_recorded_pixels() {
    // The hash of the HDR and colour targets of five frames of the aerial coast (no water, the atmosphere, the class view, the lit
    // water without and with the atmosphere), as the atlas textures drew them (recorded by the differential of ADR 0054's change,
    // byte-identical to the buffer blocks on WARP and on the RTX; re-recorded by the pixel-footprint fade of the waves, ADR 0056, and by the grid-independent shading normal, ATMO-013). A driver not in the table prints its hash and records nothing.
    const KNOWN: [(&str, u64); 2] = [
        ("Microsoft Basic Render Driver | Dx12 | Cpu | driver '10.0.26100.9711' ''", 0x49d4_7b78_3a6f_cffb),
        // The RTX hash: re-recorded 2026-11-02 by the sun-direct split (REND-051, rounding of the two targets) after the sun-glint-turn fix (ATMO-013, owner bless 2026-11-02) (`test gpu --real`); another adapter or driver skips with a printed hash.
        ("NVIDIA GeForce RTX 3080 Ti Laptop GPU | Vulkan | DiscreteGpu | driver 'NVIDIA' '621.01'", 0x8a4b_cfac_9200_7552),
    ];
    let ctx = GpuContext::new(AdapterPolicy::from_env()).expect("adapter");
    let field = Reference(1);
    let size = (256, 160);
    let (c, heading) = coast(&field, 0.0);
    let table = LiquidTable::earth();
    let src = HeightSea { field: &field, level: 0.0 };
    let camera = coast_camera(c, heading, 0.0, 120.0, 800.0, 0.0, 12.0, 1.6);
    let plan = Scene { camera, size, field: &field }.terrain();
    let lit_water = water_plan(&plan, &src, &table, size, 2.0, WaterView::Lit);
    let class_water = water_plan(&plan, &src, &table, size, 2.0, WaterView::Class);
    let mut r = new_renderer(&ctx, size);
    upload_all(&ctx, &mut r, &plan, &field);
    r.enable_atmosphere(&ctx, &Atmosphere::earth(R));
    r.enable_water(&ctx);
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for (water, atmosphere) in
        [(None, false), (None, true), (Some(&class_water), false), (Some(&lit_water), false), (Some(&lit_water), true)]
    {
        for p in frame(&ctx, &mut r, &plan, water, atmosphere) {
            for v in p {
                hash = fnv(hash, &v.to_bits().to_le_bytes());
            }
        }
        hash = fnv(hash, &r.read_color(&ctx).rgba);
    }
    let driver = ctx.driver_string();
    match KNOWN.iter().find(|(d, _)| *d == driver) {
        Some((_, want)) => assert_eq!(hash, *want, "the lit water frames of the buffer path changed on {driver}"),
        None => println!("KNOWN-ANSWER water: no hash recorded for '{driver}'; got {hash:016x}"),
    }
}

// spec: ATMO-016
#[test]
fn a_water_plan_needs_the_water_pass_and_names_the_missing_call_and_a_bad_node_is_refused() {
    let ctx = GpuContext::new(AdapterPolicy::from_env()).expect("adapter");
    let field = Reference(1);
    let size = (96, 64);
    let (c, heading) = coast(&field, 0.0);
    let scene = Scene { camera: coast_camera(c, heading, 0.0, 200.0, 800.0, 0.0, 15.0, 1.5), size, field: &field };
    let plan = scene.terrain();
    let table = LiquidTable::earth();
    let src = HeightSea { field: &field, level: 0.0 };
    let wp = water_plan(&plan, &src, &table, size, 1.0, WaterView::Lit);
    assert!(!wp.nodes.is_empty());
    let mut r = new_renderer(&ctx, size);
    upload_all(&ctx, &mut r, &plan, &field);
    let mut p = plan.clone();
    p.lit = Some(lit_plan(false));
    p.water = Some(wp.clone());
    let e = r.render(&ctx, &p, false).unwrap_err();
    assert!(matches!(e, ExecError::WaterNotEnabled) && e.to_string().contains("enable_water"), "{e}");
    r.enable_water(&ctx);
    r.render(&ctx, &p, false).unwrap();
    // A water part without a lit part, and a node the plan does not have.
    let mut debug = plan.clone();
    debug.water = Some(wp.clone());
    assert!(matches!(r.render(&ctx, &debug, false).unwrap_err(), ExecError::BadWaterPlan(m) if m.contains("lit")));
    let mut bad = p.clone();
    bad.water.as_mut().unwrap().nodes[0].node = 99_999;
    assert!(matches!(r.render(&ctx, &bad, false).unwrap_err(), ExecError::BadWaterPlan(m) if m.contains("99999")));
    let mut bad = p;
    bad.water.as_mut().unwrap().nodes[0].phases[0] = 9.0;
    assert!(matches!(r.render(&ctx, &bad, false).unwrap_err(), ExecError::BadWaterPlan(m) if m.contains("phase")));
}

// spec: ATMO-004, ATMO-015
#[test]
fn the_class_view_follows_the_depth_of_the_terrain_under_the_water() {
    let ctx = GpuContext::new(AdapterPolicy::from_env()).expect("adapter");
    let field = Reference(1);
    let size = (256, 160);
    let (c, heading) = coast(&field, 0.0);
    let table = LiquidTable::earth();
    let src = HeightSea { field: &field, level: 0.0 };
    // The aerial coast (2 km up, 4 km out) and the low coast (3 m up) at their own bands.
    let cases = [("aerial", 2000.0, 4000.0, 25.0), ("low", 3.0, 300.0, 4.0)];
    let mut maps: Vec<(String, ClassMap)> = Vec::new();
    for (name, alt, back, pitch) in cases {
        let camera = coast_camera(c, heading, 0.0, alt, back, 0.0, pitch, 1.6);
        let scene = Scene { camera, size, field: &field };
        let plan = scene.terrain();
        let wp = water_plan(&plan, &src, &table, size, 2.0, WaterView::Class);
        let mut r = new_renderer(&ctx, size);
        upload_all(&ctx, &mut r, &plan, &field);
        r.enable_water(&ctx);
        let base = frame(&ctx, &mut r, &plan, None, false);
        let with = frame(&ctx, &mut r, &plan, Some(&wp), false);
        // The water pass changes no pixel the terrain covers that is not water, and never adds coverage.
        assert!(base.iter().zip(&with).all(|(a, b)| (a[3] > 0.0) == (b[3] > 0.0)), "{name}: the water adds no coverage");
        let map = class_map(&base, &with, size);
        // The oracle: the class of every water pixel is the class of the CPU's depth at the point its ray meets the water, up to the
        // mesh's own interpolation (the vertex heights are exact, the surface between them is linear) near the band edges.
        let water: usize = map.class.iter().filter(|c| **c != 0).count();
        assert!(water > 1000, "{name}: {water} water pixels");
        let mut wrong = 0;
        let mut checked = 0;
        for y in 0..size.1 {
            for x in 0..size.0 {
                let got = map.class[(y * size.0 + x) as usize];
                let Some(d) = cpu_depth(&camera, size, x, y, &field, 0.0) else { continue };
                if got == 0 {
                    // Land or sky to the renderer: the oracle must agree unless the point is right at the waterline.
                    if d > 0.02 && d < 1.0e6 {
                        // A pixel the water pass leaves: the terrain is above the sphere there (the ray meets terrain first) or
                        // the pixel is sky. Only count a depth the oracle says is deep.
                        if d > 5.0 {
                            wrong += 1;
                        }
                    }
                    continue;
                }
                checked += 1;
                let tol = 0.15 + 0.03 * d.abs();
                let lo = water_class(d - tol, &WaterLook::EARTH) as u8;
                let hi = water_class(d + tol, &WaterLook::EARTH) as u8;
                if !(lo.min(hi)..=lo.max(hi)).contains(&got) {
                    wrong += 1;
                }
            }
        }
        assert!(checked > 1000, "{name}: {checked} water pixels checked");
        assert!(wrong * 100 <= checked, "{name}: {wrong} of {checked} pixels have a class the CPU's depth does not give");
        // (The comparison of the two tile formats' shorelines went with the vertex format: the CPU depth oracle above is the reference.)
        println!("{name}: {water} water pixels, {wrong} of {checked} off the oracle");
        // Along the middle column the classes only grow with the distance from the shore (monotone out to sea).
        let col = size.0 / 2;
        let mut last = 0u8;
        let mut order_breaks = 0;
        for y in (0..size.1).rev() {
            let k = map.class[(y * size.0 + col) as usize];
            if k == 0 {
                continue;
            }
            if k + 1 < last || k > last + 2 {
                order_breaks += 1;
            }
            last = k;
        }
        assert!(order_breaks <= 3, "{name}: the classes along the middle column are not ordered: {order_breaks} breaks");
        maps.push((name.to_string(), map));
    }
    assert!(maps.iter().any(|(_, m)| m.class.contains(&(WaterClass::Foam as u8))), "a foam band shows on the coast");
}

// spec: ATMO-004, ATMO-015
#[test]
fn the_lit_water_covers_what_the_class_view_covers_is_finite_and_the_atmosphere_hazes_it() {
    let ctx = GpuContext::new(AdapterPolicy::from_env()).expect("adapter");
    let field = Reference(1);
    let size = (256, 160);
    let (c, heading) = coast(&field, 0.0);
    let table = LiquidTable::earth();
    let src = HeightSea { field: &field, level: 0.0 };
    let camera = coast_camera(c, heading, 0.0, 120.0, 800.0, 0.0, 12.0, 1.6);
    let scene = Scene { camera, size, field: &field };
    let plan = scene.terrain();
    let lit_water = water_plan(&plan, &src, &table, size, 2.0, WaterView::Lit);
    let class_water = water_plan(&plan, &src, &table, size, 2.0, WaterView::Class);
    let mut r = new_renderer(&ctx, size);
    upload_all(&ctx, &mut r, &plan, &field);
    r.enable_atmosphere(&ctx, &Atmosphere::earth(R));
    r.enable_water(&ctx);
    let mut luminance = [0.0f64; 2];
    for (k, atmosphere) in [false, true].into_iter().enumerate() {
        let base = frame(&ctx, &mut r, &plan, None, atmosphere);
        let class = frame(&ctx, &mut r, &plan, Some(&class_water), false);
        let plain_base = frame(&ctx, &mut r, &plan, None, false);
        let water_mask: Vec<bool> = plain_base.iter().zip(&class).map(|(a, b)| a != b).collect();
        let lit = frame(&ctx, &mut r, &plan, Some(&lit_water), atmosphere);
        let n = water_mask.iter().filter(|m| **m).count();
        assert!(n > 2000, "{n} water pixels");
        assert!(lit.iter().all(|p| p.iter().all(|v| v.is_finite() && *v >= 0.0 && *v <= look::HDR_CLAMP)), "finite and clamped");
        // Only water pixels change.
        for (i, (a, b)) in base.iter().zip(&lit).enumerate() {
            if !water_mask[i] {
                assert_eq!(a, b, "pixel {i} is not water and must not change");
            }
        }
        let mean: f64 = lit
            .iter()
            .zip(&water_mask)
            .filter(|(_, m)| **m)
            .map(|(p, _)| look::luminance([f64::from(p[0]), f64::from(p[1]), f64::from(p[2])]))
            .sum::<f64>()
            / n as f64;
        luminance[k] = mean;
        assert!(mean > 0.0, "the water is lit");
        if atmosphere {
            write_inspection("coast_aerial_lit_atmosphere", &image_of(&r, &ctx));
        }
    }
    assert!((luminance[0] - luminance[1]).abs() > 1e-3 * luminance[0].max(1e-9), "the atmosphere changes the water: {luminance:?}");
}

/// The reference terrain with its relief scaled up: the shelf and the coast of the reference field are a gradient of 2.5 m per km, far
/// flatter than a beach (1:20 to 1:50), so a flight over them has bands of centimetres of depth spread over kilometres. Scaled by `k`
/// the shore is a beach.
struct Steepened {
    inner: Reference,
    k: f64,
}

impl HeightField for Steepened {
    fn height(&self, dir: Vec3) -> f64 {
        self.k * self.inner.height(dir)
    }

    fn seed(&self) -> u64 {
        self.inner.seed()
    }

    fn implementation_id(&self) -> &'static str {
        "test-steepened-v1"
    }

    fn version(&self) -> u32 {
        1
    }

    fn max_abs_height_m(&self) -> f64 {
        self.k * self.inner.max_abs_height_m()
    }

    fn height_bounds(&self, centre: Vec3, angular_radius: f64) -> (f64, f64) {
        let (lo, hi) = self.inner.height_bounds(centre, angular_radius);
        (self.k * lo, self.k * hi)
    }
}

/// A basin in the highland: the reference terrain with a bowl cut into it (a test-only height field), and the lake that fills it.
struct BasinField {
    inner: Reference,
    centre: Vec3,
    radius_rad: f64,
    depth_m: f64,
}

impl HeightField for BasinField {
    fn height(&self, dir: Vec3) -> f64 {
        let theta = libm::acos(dir.dot(self.centre).clamp(-1.0, 1.0));
        let x = theta / self.radius_rad;
        let bowl = if x < 1.0 { (1.0 - x * x) * (1.0 - x * x) } else { 0.0 };
        self.inner.height(dir) - self.depth_m * bowl
    }

    fn seed(&self) -> u64 {
        self.inner.seed()
    }

    fn implementation_id(&self) -> &'static str {
        "test-basin-v1"
    }

    fn version(&self) -> u32 {
        1
    }

    fn max_abs_height_m(&self) -> f64 {
        self.inner.max_abs_height_m() + self.depth_m
    }

    fn height_bounds(&self, centre: Vec3, angular_radius: f64) -> (f64, f64) {
        let (lo, hi) = self.inner.height_bounds(centre, angular_radius);
        let near = libm::acos(centre.dot(self.centre).clamp(-1.0, 1.0)) < angular_radius + self.radius_rad;
        (if near { lo - self.depth_m } else { lo }, hi)
    }
}

/// The retrofit's second producer (ADR 0041 point 7): a lake of its own level, body and kind in a basin, before the sea.
struct Lake<'a> {
    field: &'a BasinField,
    cos_radius: f64,
    level: f64,
    sea: HeightSea<'a>,
}

impl WaterSource for Lake<'_> {
    fn water_at(&self, dir: Vec3) -> Result<Option<WaterSample>, ReadError> {
        let inside = dir.dot(self.field.centre) >= self.cos_radius;
        if inside && self.field.height(dir) <= self.level {
            return Ok(Some(WaterSample { level_m: self.level, body: WaterBodyId(2), kind: LiquidKindId(1) }));
        }
        self.sea.water_at(dir)
    }
}

fn lava_table() -> LiquidTable {
    let mut def = WorldDefinition::single_planet(R, 1);
    def.set_liquid(LiquidKindId(0), &LiquidKind::WATER).unwrap();
    def.set_liquid(
        LiquidKindId(1),
        &LiquidKind {
            colour: [0.8, 0.1, 0.02],
            emission: [1.2, 0.25, 0.02],
            viscosity_pa_s: 1.0e3,
            wave_amplitude_m: 0.0,
            wave_length_m: 0.0,
        },
    )
    .unwrap();
    def.liquids().unwrap()
}

/// A highland point (a fixed search over the reference field) for the basin.
fn highland() -> Vec3 {
    let f = Reference(1);
    for k in 0..4000 {
        let a = f64::from(k) * 0.0137;
        let lat = 0.6 * libm::sin(a * 0.7);
        let lon = 0.5 + a;
        let d = Vec3::new(libm::cos(lat) * libm::cos(lon), libm::cos(lat) * libm::sin(lon), libm::sin(lat));
        if (400.0..700.0).contains(&f.height(d)) {
            return d;
        }
    }
    panic!("no highland");
}

// spec: ATMO-018
#[test]
fn a_lava_lake_with_its_own_level_and_emission_goes_through_the_same_water_pass_as_the_sea() {
    let ctx = GpuContext::new(AdapterPolicy::from_env()).expect("adapter");
    let centre = highland();
    let inner = Reference(1);
    let rim = inner.height(centre);
    let field = BasinField { inner, centre, radius_rad: 0.004, depth_m: 380.0 };
    let level = rim - 220.0;
    let src = Lake { field: &field, cos_radius: libm::cos(0.0045), level, sea: HeightSea { field: &field, level: 0.0 } };
    let table = lava_table();
    let size = (256, 160);
    // 40 km above the lake looking down at it: the lake and the land around it.
    let pos = PlanetFixed(centre * (R + rim + 40_000.0));
    let north = Vec3::new(0.0, 0.0, 1.0);
    let camera = Camera::at_surface_point(pos, north, 80f64.to_radians(), FOV.to_radians(), 1.6, 0.1);
    let scene = Scene { camera, size, field: &field };
    let plan = scene.terrain();
    let lit_water = water_plan(&plan, &src, &table, size, 5.0, WaterView::Lit);
    // The plan holds two liquids (the lake's lava and nothing of the sea here): the lake is liquid 1 at its own level.
    let lake_nodes: Vec<_> = lit_water.nodes.iter().filter(|n| f64::from(n.level_m) == f64::from(level as f32)).collect();
    assert!(!lake_nodes.is_empty(), "the lake's tiles carry the lake's level {level}");
    let lava_slot = lit_water.liquids.iter().position(|l| l.kind == 1).expect("the lava is in the plan");
    assert!(lake_nodes.iter().all(|n| usize::from(n.liquid) == lava_slot));
    assert!(!lit_water.liquids[lava_slot].has_waves(), "lava has no waves");
    let mut r = new_renderer(&ctx, size);
    upload_all(&ctx, &mut r, &plan, &field);
    r.enable_water(&ctx);
    let (objects, built) = (r.lit_objects(), r.init_counts());
    let base = frame(&ctx, &mut r, &plan, None, false);
    let lit = frame(&ctx, &mut r, &plan, Some(&lit_water), false);
    // The same pipelines draw the lake: nothing new was made for a second liquid.
    assert_eq!((r.lit_objects(), r.init_counts()), (objects, built));
    let changed: Vec<usize> = base.iter().zip(&lit).enumerate().filter(|(_, (a, b))| a != b).map(|(i, _)| i).collect();
    assert!(changed.len() > 800, "the lake covers {} pixels", changed.len());
    // Emission: the lava is far brighter than the sunlit terrain around it, and red.
    let lum = |p: &[f32; 4]| look::luminance([f64::from(p[0]), f64::from(p[1]), f64::from(p[2])]);
    let lake_mean = changed.iter().map(|&i| lum(&lit[i])).sum::<f64>() / changed.len() as f64;
    let land: Vec<usize> = (0..lit.len()).filter(|i| lit[*i][3] > 0.0 && base[*i] == lit[*i]).collect();
    let land_mean = land.iter().map(|&i| lum(&lit[i])).sum::<f64>() / land.len() as f64;
    assert!(lake_mean > 5.0 * land_mean, "the lava glows: {lake_mean} against the land's {land_mean}");
    let centre_px = changed[changed.len() / 2];
    assert!(lit[centre_px][0] > lit[centre_px][1] && lit[centre_px][1] > lit[centre_px][2], "the lava is red: {:?}", lit[centre_px]);
    // No waves: the wave view is one level on the whole lake, and the water view of the class bands shows its depth.
    let mut waves = water_plan(&plan, &src, &table, size, 5.0, WaterView::Waves);
    let wave_frame = frame(&ctx, &mut r, &plan, Some(&waves), false);
    let levels: std::collections::BTreeSet<u32> = changed.iter().map(|&i| (wave_frame[i][0] * 1000.0).round() as u32).collect();
    assert_eq!(levels.len(), 1, "{levels:?}");
    waves.view = WaterView::Class;
    let class_frame = frame(&ctx, &mut r, &plan, Some(&waves), false);
    let map = class_map(&base, &class_frame, size);
    let classes: std::collections::BTreeSet<u8> = map.class.iter().copied().filter(|c| *c != 0).collect();
    assert!(classes.len() >= 3, "the basin has a shoreline with bands: {classes:?}");
    write_inspection("lava_lake_lit", &{
        let _ = frame(&ctx, &mut r, &plan, Some(&lit_water), false);
        image_of(&r, &ctx)
    });
}

// spec: ATMO-013
#[test]
fn the_waves_move_with_the_clock_and_only_on_water_and_stand_still_for_the_same_time() {
    let ctx = GpuContext::new(AdapterPolicy::from_env()).expect("adapter");
    let field = Reference(1);
    let size = (192, 120);
    let (c, heading) = coast(&field, 0.0);
    let table = LiquidTable::earth();
    let src = HeightSea { field: &field, level: 0.0 };
    let camera = coast_camera(c, heading, 0.0, 30.0, 3500.0, 0.0, 8.0, 1.6);
    let scene = Scene { camera, size, field: &field };
    let plan = scene.terrain();
    let mut r = new_renderer(&ctx, size);
    upload_all(&ctx, &mut r, &plan, &field);
    r.enable_water(&ctx);
    let base = frame(&ctx, &mut r, &plan, None, false);
    let mut at = |t: f64, view: WaterView| frame(&ctx, &mut r, &plan, Some(&water_plan(&plan, &src, &table, size, t, view)), false);
    let (a, b, a2) = (at(10.0, WaterView::Lit), at(11.3, WaterView::Lit), at(10.0, WaterView::Lit));
    assert_eq!(a, a2, "the same time draws the same frame");
    let diff = |x: &[[f32; 4]], y: &[[f32; 4]]| x.iter().zip(y).filter(|(p, q)| p != q).count();
    let water_pixels = diff(&base, &a);
    assert!(water_pixels > 2000, "{water_pixels}");
    assert!(diff(&a, &b) > 200, "the waves moved: {} pixels differ", diff(&a, &b));
    // Terrain pixels never change with the clock.
    for (i, p) in base.iter().enumerate() {
        if a[i] == *p {
            assert_eq!(b[i], *p, "pixel {i} is terrain and the clock must not move it");
        }
    }
    // The wave view has several levels at one time.
    let waves = at(10.0, WaterView::Waves);
    let levels: std::collections::BTreeSet<u32> =
        waves.iter().zip(&base).filter(|(w, b)| w != b).map(|(w, _)| (w[0] * 1000.0).round() as u32).collect();
    assert!(levels.len() >= 3, "the swell shows in {} levels", levels.len());
}

// spec: ATMO-016
#[test]
fn nothing_is_created_per_frame_after_enable_water_and_the_frame_targets_equal_the_graphs_count() {
    let ctx = GpuContext::new(AdapterPolicy::from_env()).expect("adapter");
    let field = Reference(1);
    let size = (128, 80);
    let (c, heading) = coast(&field, 0.0);
    let table = LiquidTable::earth();
    let src = HeightSea { field: &field, level: 0.0 };
    let camera = coast_camera(c, heading, 0.0, 200.0, 1500.0, 0.0, 20.0, 1.6);
    let scene = Scene { camera, size, field: &field };
    let plan = scene.terrain();
    let wp = water_plan(&plan, &src, &table, size, 3.0, WaterView::Lit);
    let mut r = new_renderer(&ctx, size);
    upload_all(&ctx, &mut r, &plan, &field);
    let before = r.lit_frame_target_bytes().unwrap();
    r.enable_atmosphere(&ctx, &Atmosphere::earth(R));
    r.enable_water(&ctx);
    let held = r.lit_frame_target_bytes().unwrap();
    assert!(held > before);
    let with = lit_frame_graph(&LitShape { size, adaptive: true, atmosphere: true, water: true }).compile().unwrap();
    assert_eq!(held, with.frame_target_bytes(), "what the renderer allocates is what the compiled graph counts");
    // The first frame sizes the per-frame ring for the plan (demand growth counts); from there nothing is made.
    let mut first = plan.clone();
    first.lit = Some(lit_plan(true));
    first.water = Some(wp.clone());
    r.render(&ctx, &first, false).unwrap();
    let (built, objects) = (r.init_counts(), r.lit_objects());
    for k in 0..4 {
        let mut p = plan.clone();
        p.lit = Some(lit_plan(true));
        let _ = k;
        p.water = Some(wp.clone());
        let (_, stats) = r.render(&ctx, &p, false).unwrap();
        assert_eq!(stats.water_draws as usize, wp.nodes.len());
        assert_eq!((r.lit_objects(), r.init_counts()), (objects, built), "frame {k}");
    }
    let path = r.lit_path().unwrap();
    assert_eq!(path.graph_compiles(), 1, "the compile happens when the shape changes, and the shape did not");
    assert_eq!(
        path.executed_passes(),
        [
            "atmosphere-luts",
            "sky-view",
            "aerial-perspective",
            "terrain",
            "shadow-apply",
            "scene-copy",
            "water",
            "sky-composite",
            "exposure-adapt",
            "tonemap"
        ]
    );
}

/// One frame of a flight: the class map of the class view (the pixels the water pass drew, by class), the camera and the set of
/// tiles the frame drew.
struct FlightFrame {
    camera: Camera,
    classes: ClassMap,
    tiles: Vec<TileId>,
    nodes: usize,
    /// The same frame without water (the terrain alone).
    base_lum: Vec<f64>,
    /// The lit frame as displayed (for the inspection strips).
    shown: Image,
    /// What the water does to the terrain's luminance: lit over terrain alone (the shore pixels' own contribution, free of the
    /// seabed's shading).
    ratio: Vec<f64>,
}

/// Fly `cameras` over the coast: each frame is planned, its tiles uploaded, its water planned at the clock `100 + k dt` (the waves move
/// all the while) and drawn in the class view and without water.
fn fly(
    ctx: &GpuContext,
    field: &dyn HeightField,
    size: (u32, u32),
    cameras: &[Camera],
    dt: f64,
    waves: bool,
    shore_filter: f64,
) -> Vec<FlightFrame> {
    let table = LiquidTable::earth();
    let src = HeightSea { field, level: 0.0 };
    let mut look = LookParams::default();
    // The metric excludes the intended wave motion by measuring on a calm sea (the look's wave scale 0): with waves the surface a
    // pixel sees at a grazing angle is a displaced one, which moves with the clock.
    if !waves {
        look.water.wave_scale = 0.0;
    }
    look.water.shore_filter = shore_filter;
    let mut cache = WaterTileCache::new();
    let mut r = new_renderer(ctx, size);
    r.enable_water(ctx);
    let mut frames = Vec::new();
    for (k, camera) in cameras.iter().enumerate() {
        let scene = Scene { camera: *camera, size, field };
        let plan = scene.terrain();
        upload_all(ctx, &mut r, &plan, field);
        let wp = plan_water(
            &WaterRequest {
                source: &src,
                map: &TangentWarp,
                liquids: &table,
                look: &look.water,
                lod: &lod_for(size),
                time_s: 100.0 + dt * k as f64,
                view: WaterView::Class,
                cut: None,
                lakes: None,
            },
            &mut cache,
            &plan,
        )
        .unwrap();
        let base = frame(ctx, &mut r, &plan, None, false);
        let with = frame(ctx, &mut r, &plan, Some(&wp), false);
        let mut lit_wp = wp.clone();
        lit_wp.view = WaterView::Lit;
        let lit = frame(ctx, &mut r, &plan, Some(&lit_wp), false);
        let lum: Vec<f64> = lit.iter().map(|p| look::luminance([f64::from(p[0]), f64::from(p[1]), f64::from(p[2])])).collect();
        let base_lum: Vec<f64> = base.iter().map(|p| look::luminance([f64::from(p[0]), f64::from(p[1]), f64::from(p[2])])).collect();
        frames.push(FlightFrame {
            shown: image_of(&r, ctx),
            ratio: lum.iter().zip(&base_lum).map(|(l, b): (&f64, &f64)| l / b.max(1.0e-3)).collect(),
            base_lum,
            camera: *camera,
            classes: class_map(&base, &with, size),
            tiles: plan.nodes.iter().map(|n| n.tile).collect(),
            nodes: plan.nodes.len(),
        });
    }
    frames
}

fn lit_shore_of(frames: &[FlightFrame], field: &dyn HeightField) -> planet_frame::look::water::LitShoreReport {
    lit_shore_with(frames, field, |f| &f.ratio)
}

fn lit_shore_with(
    frames: &[FlightFrame],
    field: &dyn HeightField,
    lum: impl Fn(&FlightFrame) -> &Vec<f64>,
) -> planet_frame::look::water::LitShoreReport {
    let mut total = planet_frame::look::water::LitShoreReport::default();
    let inside = |x: Vec3| x.length() - R < field.height(x.normalized());
    for w in frames.windows(3) {
        total.add(planet_frame::look::water::lit_shore_flash(
            &w[1].classes,
            lum(&w[1]),
            &w[1].camera,
            (lum(&w[0]), w[0].classes.size, &w[0].camera),
            (lum(&w[2]), w[2].classes.size, &w[2].camera),
            R,
            planet_frame::look::water::LIT_SHORE_THRESHOLD,
            Some(&inside),
        ));
    }
    total
}

fn flicker_of(frames: &[FlightFrame], field: &dyn HeightField) -> planet_frame::look::water::FlickerReport {
    let mut total = planet_frame::look::water::FlickerReport::default();
    let inside = |x: Vec3| x.length() - R < field.height(x.normalized());
    for w in frames.windows(2) {
        total.add(class_flicker_both(&w[0].classes, &w[0].camera, &w[1].classes, &w[1].camera, R, Some(&inside)));
    }
    total
}

// spec: ATMO-017, ATMO-004, REND-030
#[test]
fn a_coastal_flight_at_low_altitude_flickers_within_the_budget_while_the_lod_changes_under_it() {
    let ctx = GpuContext::new(AdapterPolicy::from_env()).expect("adapter");
    // A beach, not the reference's gradient of 2.5 m per km: the relief of the reference field scaled by 8 (1:50 at the coast).
    let field = Steepened { inner: Reference(1), k: 8.0 };
    let size = (192, 120);
    let (c, heading) = coast(&field, 0.0);
    let aspect = f64::from(size.0) / f64::from(size.1);
    // Flight A: a low glide towards the coast, 6 m over the water, 12 m a frame from 400 m out (the foam band and the film approach).
    let glide: Vec<Camera> = (0..20).map(|k| coast_camera(c, heading, 0.0, 6.0, 400.0, 12.0 * f64::from(k), 6.0, aspect)).collect();
    let a = fly(&ctx, &field, size, &glide, 0.25, false, 1.0);
    let a_unfiltered = fly(&ctx, &field, size, &glide, 0.25, false, 0.0);
    // Flight B: a descent from 300 m to 4 m (log-spaced) towards the coast: every distance band of the LOD passes under the camera.
    let descent: Vec<Camera> = (0..24)
        .map(|k| {
            let t = f64::from(k) / 23.0;
            coast_camera(c, heading, 0.0, 300.0 * libm::pow(4.0 / 300.0, t), 1200.0 - 700.0 * t, 0.0, 10.0, aspect)
        })
        .collect();
    let b = fly(&ctx, &field, size, &descent, 0.25, false, 1.0);
    let b_unfiltered = fly(&ctx, &field, size, &descent, 0.25, false, 0.0);
    for (name, frames) in [("glide", &a), ("descent", &b)] {
        // Frame strips for the gate's contact sheet (ADR 0037 point 2): every fourth frame of the flight, side by side, drawn with the
        // fwidth filter on (the look's default) and off, so the owner sees both.
        let unfiltered_frames = if name == "glide" { &a_unfiltered } else { &b_unfiltered };
        for (tag, strip_frames) in [("filter1", frames), ("filter0", unfiltered_frames)] {
            let picks: Vec<&FlightFrame> = strip_frames.iter().step_by(4).collect();
            let (w, h) = (picks[0].shown.width, picks[0].shown.height);
            let mut strip = Image::filled(w * picks.len() as u32, h, [0, 0, 0, 255]);
            for (i, f) in picks.iter().enumerate() {
                for y in 0..h {
                    for x in 0..w {
                        strip.set_pixel(i as u32 * w + x, y, f.shown.pixel(x, y));
                    }
                }
            }
            write_inspection(&format!("flight_{name}_{tag}_strip"), &strip);
        }
        for k in [5usize, 6] {
            let m = &frames[k].classes;
            let mut img = Image::filled(m.size.0, m.size.1, [0, 0, 0, 255]);
            for y in 0..m.size.1 {
                for x in 0..m.size.0 {
                    let c = WaterClass::COLOURS[usize::from(m.class[(y * m.size.0 + x) as usize])];
                    img.set_pixel(x, y, [(c[0] * 255.0) as u8, (c[1] * 255.0) as u8, (c[2] * 255.0) as u8, 255]);
                }
            }
            write_inspection(&format!("flight_{name}_{k}"), &img);
        }
        let report = flicker_of(frames, &field);
        let unfiltered = if name == "glide" { &a_unfiltered } else { &b_unfiltered };
        let (lit, lit_before) = (lit_shore_of(frames, &field), lit_shore_of(unfiltered, &field));
        println!(
            "{name}: lit shore flash of the water over the terrain > {:.0} %: {:.3} % of {} shore pixels with the fwidth filter, {:.3} % of {} without (the terrain's own shading flashes {:.3} % of them); exact-class share {:.3} % with, {:.3} % without",
            planet_frame::look::water::LIT_SHORE_THRESHOLD * 100.0,
            lit.share() * 100.0,
            lit.covered,
            lit_before.share() * 100.0,
            lit_before.covered,
            lit_shore_with(frames, &field, |f| &f.base_lum).share() * 100.0,
            report.changed_fine as f64 / report.covered.max(1) as f64 * 100.0,
            flicker_of(unfiltered, &field).changed_fine as f64 / flicker_of(unfiltered, &field).covered.max(1) as f64 * 100.0
        );
        // The terrain's own shading at the shore does not flash (REND-030): with the seabed-to-shore ramp as tall as the mesh's tolerance,
        // at most 0.5 % of the shore-band pixels change their terrain-only luminance by more than a quarter between three frames
        // (6.3 % on the glide and 36.8 % on the descent with the look's fixed 1 m ramp).
        let own = lit_shore_with(frames, &field, |f| &f.base_lum);
        assert!(own.covered > 1000, "{name}: {own:?}");
        assert!(
            own.share() <= 0.005,
            "{name}: the terrain's own shading flashes {:.3} % of {} shore pixels",
            own.share() * 100.0,
            own.covered
        );
        // The tiles of the frames change along the flight (the LOD changes under the shoreline).
        let sets: std::collections::BTreeSet<Vec<TileId>> = frames.iter().map(|f| f.tiles.clone()).collect();
        let nodes: Vec<usize> = frames.iter().map(|f| f.nodes).collect();
        assert!(sets.len() >= frames.len() / 2, "{name}: the plans differ along the flight ({} distinct of {})", sets.len(), frames.len());
        assert!(report.covered > 20_000, "{name}: {report:?}");
        println!(
            "{name}: flicker {:.4} % ({} of {} covered water pixels changed class between consecutive frames, {} left the frame); nodes per frame {nodes:?}",
            report.share() * 100.0,
            report.changed,
            report.covered,
            report.left_frame
        );
        assert!(
            report.share() <= FLICKER_BUDGET,
            "{name}: {:.4} % of the water pixels change class between frames, budget {:.2} %: {report:?}",
            report.share() * 100.0,
            FLICKER_BUDGET * 100.0
        );
    }
}

// spec: ATMO-004, TEST-010
#[test]
fn water_class_views_match_the_adapters_goldens() {
    let ctx = GpuContext::new(AdapterPolicy::from_env()).expect("adapter");
    let mut goldens = GoldenChecks::new(&ctx.adapter_key(), &ctx.driver_string());
    let field = Reference(1);
    let size = (256, 160);
    let (c, heading) = coast(&field, 0.0);
    let table = LiquidTable::earth();
    let src = HeightSea { field: &field, level: 0.0 };
    let aspect = f64::from(size.0) / f64::from(size.1);
    let orbit = planet_frame::scripted_views(R, aspect, 1)[0].1;
    let cases = [
        ("water_class_coast_aerial2km", coast_camera(c, heading, 0.0, 2000.0, 4000.0, 0.0, 25.0, aspect)),
        ("water_class_coast_low3m", coast_camera(c, heading, 0.0, 3.0, 300.0, 0.0, 4.0, aspect)),
        ("water_class_orbit", orbit),
    ];
    for (name, camera) in cases {
        let scene = Scene { camera, size, field: &field };
        let plan = scene.terrain();
        let wp = water_plan(&plan, &src, &table, size, 0.0, WaterView::Class);
        let mut r = new_renderer(&ctx, size);
        upload_all(&ctx, &mut r, &plan, &field);
        r.enable_water(&ctx);
        let base = frame(&ctx, &mut r, &plan, None, false);
        let with = frame(&ctx, &mut r, &plan, Some(&wp), false);
        let map = class_map(&base, &with, size);
        let water = map.class.iter().filter(|c| **c != 0).count();
        // The test's own oracle for the candidate: water is there and every water pixel is a palette colour.
        assert!(water > 1000, "{name}: only {water} water pixels");
        let img = image_of(&r, &ctx);
        goldens.check(name, &img, Tolerance::Exact);
    }
    // The lava lake's class view: the basin's shoreline in its own level.
    let centre = highland();
    let inner = Reference(1);
    let rim = inner.height(centre);
    let basin = BasinField { inner, centre, radius_rad: 0.004, depth_m: 380.0 };
    let level = rim - 220.0;
    let lake = Lake { field: &basin, cos_radius: libm::cos(0.0045), level, sea: HeightSea { field: &basin, level: 0.0 } };
    let lava = lava_table();
    let camera = Camera::at_surface_point(
        PlanetFixed(centre * (R + rim + 40_000.0)),
        Vec3::new(0.0, 0.0, 1.0),
        80f64.to_radians(),
        FOV.to_radians(),
        aspect,
        0.1,
    );
    let scene = Scene { camera, size, field: &basin };
    let plan = scene.terrain();
    let wp = water_plan(&plan, &lake, &lava, size, 0.0, WaterView::Class);
    let mut r = new_renderer(&ctx, size);
    upload_all(&ctx, &mut r, &plan, &basin);
    r.enable_water(&ctx);
    let base = frame(&ctx, &mut r, &plan, None, false);
    let with = frame(&ctx, &mut r, &plan, Some(&wp), false);
    assert!(class_map(&base, &with, size).class.iter().filter(|c| **c != 0).count() > 800);
    goldens.check("water_class_lava_lake", &image_of(&r, &ctx), Tolerance::Exact);
    goldens.finish();
}

// spec: ATMO-004
#[test]
fn the_lit_water_views_are_written_for_inspection() {
    // Continuous GPU shading differs across adapters by a few pixels at the glint and the foam edge: these views are for the eye and
    // the gate's contact sheet (ADR 0037 point 2), not goldens. The test writes them and checks only that they show water.
    let ctx = GpuContext::new(AdapterPolicy::from_env()).expect("adapter");
    let field = Reference(1);
    let size = (320, 200);
    let (c, heading) = coast(&field, 0.0);
    let table = LiquidTable::earth();
    let src = HeightSea { field: &field, level: 0.0 };
    let aspect = f64::from(size.0) / f64::from(size.1);
    let views = [
        ("coast_low3m_ev14", coast_camera(c, heading, 0.0, 3.0, 300.0, 0.0, 4.0, aspect), false),
        ("coast_low3m_atmosphere_ev14", coast_camera(c, heading, 0.0, 3.0, 300.0, 0.0, 4.0, aspect), true),
        ("coast_aerial2km_atmosphere_ev14", coast_camera(c, heading, 0.0, 2000.0, 4000.0, 0.0, 25.0, aspect), true),
        ("orbit_atmosphere_ev14", planet_frame::scripted_views(R, aspect, 1)[0].1, true),
    ];
    for (name, camera, atmosphere) in views {
        let scene = Scene { camera, size, field: &field };
        let plan = scene.terrain();
        let wp = water_plan(&plan, &src, &table, size, 7.0, WaterView::Lit);
        let mut r = new_renderer(&ctx, size);
        upload_all(&ctx, &mut r, &plan, &field);
        if atmosphere {
            r.enable_atmosphere(&ctx, &Atmosphere::earth(R));
        }
        r.enable_water(&ctx);
        let base = frame(&ctx, &mut r, &plan, None, atmosphere);
        let with = frame(&ctx, &mut r, &plan, Some(&wp), atmosphere);
        let water = base.iter().zip(&with).filter(|(a, b)| a != b).count();
        assert!(water > 500, "{name}: {water} water pixels");
        write_inspection(name, &image_of(&r, &ctx));
    }
}

// spec: REND-028
#[test]
fn a_timed_lit_frame_reports_the_gpu_time_of_every_pass_it_ran_and_the_pixels_do_not_change() {
    use planet_render::GpuPass;
    let ctx = GpuContext::new(AdapterPolicy::from_env()).expect("adapter");
    let field = Reference(1);
    let size = (256, 160);
    let (c, heading) = coast(&field, 0.0);
    let table = LiquidTable::earth();
    let src = HeightSea { field: &field, level: 0.0 };
    let camera = coast_camera(c, heading, 0.0, 120.0, 800.0, 0.0, 12.0, 1.6);
    let plan = Scene { camera, size, field: &field }.terrain();
    let water = water_plan(&plan, &src, &table, size, 2.0, WaterView::Lit);
    assert!(!water.nodes.is_empty(), "the view holds water");
    let mut r = new_renderer(&ctx, size);
    upload_all(&ctx, &mut r, &plan, &field);
    r.enable_atmosphere(&ctx, &Atmosphere::earth(R));
    r.enable_water(&ctx);
    let mut lit = plan.clone();
    lit.lit = Some(lit_plan(true));
    lit.water = Some(water);
    // Adaptive exposure runs the histogram pass (a fixed exposure culls it).
    lit.lit = Some(planet_frame::look::LitPlan::adaptive(11.0, 0.016).with_atmosphere(&LookParams::default(), R).unwrap());
    // Untimed and timed frames draw the same pixels.
    r.render(&ctx, &lit, false).unwrap();
    let untimed = r.read_color(&ctx).rgba;
    let mut timed = None;
    for _ in 0..3 {
        timed = Some(r.render(&ctx, &lit, true).unwrap().0);
    }
    let timed = timed.unwrap();
    assert_eq!(untimed, r.read_color(&ctx).rgba, "timestamps change no pixel");
    if !ctx.timestamps_supported() {
        assert!(timed.passes.span_ms.is_none() && timed.gpu_ms.is_none(), "no timestamps, no times: {timed:?}");
        return;
    }
    // The long passes always read an interval; a very short one may read zero on a coarse clock and then reports nothing, never 0 ms.
    for p in [GpuPass::Terrain, GpuPass::Water, GpuPass::SkyView, GpuPass::AerialPerspective, GpuPass::SkyComposite] {
        let ms = timed.passes.get(p).unwrap_or_else(|| panic!("{}: no time in {timed:?}", p.name()));
        assert!(ms > 0.0 && ms.is_finite(), "{}: {ms}", p.name());
    }
    for p in GpuPass::ALL {
        assert!(timed.passes.get(p).is_none_or(|ms| ms > 0.0 && ms.is_finite()), "{}: {timed:?}", p.name());
    }
    assert_eq!(timed.gpu_ms, timed.passes.get(GpuPass::Terrain));
    assert_eq!(timed.water_gpu_ms, timed.passes.get(GpuPass::Water));
    // The copy is the gap between two passes: a clock that overlaps them reports none, never a negative time.
    let span = timed.passes.span_ms.unwrap();
    let longest = GpuPass::ALL.iter().filter_map(|p| timed.passes.get(*p)).fold(0.0f64, f64::max);
    assert!(
        timed.passes.scene_copy_ms.is_none_or(|c| c > 0.0) && span >= longest,
        "span {span} covers the longest pass {longest}: {timed:?}"
    );
    // A debug frame times the terrain pass alone.
    let mut debug = plan.clone();
    debug.lit = None;
    debug.water = None;
    let t = r.render(&ctx, &debug, true).unwrap().0;
    assert!(
        t.passes.get(GpuPass::Terrain).is_some() && t.passes.get(GpuPass::Water).is_none() && t.passes.scene_copy_ms.is_none(),
        "{t:?}"
    );
    // A fixed-exposure frame without the atmosphere runs no sky pass and no histogram.
    let mut plain = plan.clone();
    plain.lit = Some(lit_plan(false));
    let t = r.render(&ctx, &plain, true).unwrap().0;
    assert!(
        t.passes.get(GpuPass::SkyView).is_none()
            && t.passes.get(GpuPass::SkyComposite).is_none()
            && t.passes.get(GpuPass::ExposureHistogram).is_none(),
        "{t:?}"
    );
    assert!(t.passes.get(GpuPass::Tonemap).is_some() && t.passes.get(GpuPass::ExposureAdapt).is_some(), "{t:?}");
}

// spec: ATMO-013
/// The owner's blocky sun glint while turning (2026-10-23, RTX): during a turn the plan holds stand-in tiles of coarser levels beside finer
/// ones, and each tile's grid spacing decided which waves the fragment stage kept, so the shading normal jumped at the tile's border and the
/// glint broke into rectangles. The normal at a pixel is the sea's, not the tile's: it SHALL NOT depend on the grid spacing of the node that
/// draws it (only the displaced geometry may).
#[test]
fn the_shading_normal_of_the_sea_does_not_depend_on_the_grid_spacing_of_the_tile_that_draws_it() {
    let ctx = GpuContext::new(AdapterPolicy::from_env()).expect("adapter");
    let field = Reference(1);
    let size = (192, 120);
    let (c, heading) = coast(&field, 0.0);
    let table = LiquidTable::earth();
    let src = HeightSea { field: &field, level: 0.0 };
    let camera = coast_camera(c, heading, 0.0, 30.0, 3500.0, 0.0, 8.0, 1.6);
    let scene = Scene { camera, size, field: &field };
    let plan = scene.terrain();
    let mut r = new_renderer(&ctx, size);
    upload_all(&ctx, &mut r, &plan, &field);
    r.enable_water(&ctx);
    let base = frame(&ctx, &mut r, &plan, None, false);
    let normals = water_plan(&plan, &src, &table, size, 10.0, WaterView::Normals);
    let drawn = frame(&ctx, &mut r, &plan, Some(&normals), false);
    // The same sea with every other node taken for a stand-in of a much coarser level (its grid cannot hold the short waves).
    let mut coarse = normals.clone();
    for (i, n) in coarse.nodes.iter_mut().enumerate() {
        if i % 2 == 1 {
            n.spacing_m *= 64.0;
        }
    }
    let mixed = frame(&ctx, &mut r, &plan, Some(&coarse), false);
    let (mut water, mut worst, mut sum) = (0usize, 0.0f32, 0.0f64);
    for (i, p) in drawn.iter().enumerate() {
        if *p == base[i] || mixed[i] == base[i] {
            continue;
        }
        water += 1;
        let d = (0..3).map(|k| (p[k] - mixed[i][k]).abs()).fold(0.0f32, f32::max);
        worst = worst.max(d);
        sum += f64::from(d);
    }
    assert!(water > 2000, "water pixels: {water}");
    // The displaced geometry moves a few pixels at the border of a wave; the normal view's values are in [0, 1] times the pre-exposure.
    let mean = sum / water as f64;
    eprintln!(
        "normal view, every other tile taken for a coarse stand-in: {water} water pixels, mean difference {mean:.5}, worst {worst:.4}"
    );
    assert!(mean < 0.004, "the normal depends on the tile's spacing: mean difference {mean} over {water} pixels (worst {worst})");
}

// spec: ATMO-013
/// The owner package for the sun glint (inbox #29, #1072), written to `target/review/sun-glint-turn/` under the adapter's name and
/// `PLANET_STILLS_TAG` (`before` on the old shader, `after` on the fix; run `before` first: it leaves the scale the `after` run shares).
/// Per adapter: (1) the step stand-in tiles make in the shading normal, at the pose and with the nodes of the repro test (every other
/// node's spacing x64), a colour map scaled to the image's own maximum (and, in the `after` run, also to the `before` maximum so the two
/// compare), with a scale bar; (2) the lit sea with the sun ahead, stand-ins in, cropped to the glint, 2x; (3) a strip of six frames of a
/// turn (3 degrees a frame, the stand-in pattern changing as the plan's does), the same crop. By hand:
/// `PLANET_STILLS_TAG=before PLANET_ADAPTER=hardware cargo test -p planet-render --test gpu_all sun_glint_stills -- --ignored`.
#[test]
#[ignore = "writes the stills of the owner package, run by hand"]
fn sun_glint_stills() {
    let ctx = GpuContext::new(AdapterPolicy::from_env()).expect("adapter");
    let tag = std::env::var("PLANET_STILLS_TAG").unwrap_or_else(|_| "after".into());
    let adapter: String = ctx.adapter_name().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    let dir = planet_testkit::repo_root().join("target").join("review").join("sun-glint-turn");
    std::fs::create_dir_all(&dir).unwrap();
    let field = Reference(1);
    let table = LiquidTable::earth();
    let src = HeightSea { field: &field, level: 0.0 };
    let (c, heading) = coast(&field, 0.0);
    let save = |name: &str, w: u32, h: u32, rgba: Vec<u8>| {
        planet_testkit::write_png(&dir.join(format!("{adapter}-{tag}-{name}.png")), &Image::new(w, h, rgba)).unwrap()
    };
    let stand_in = |wp: &WaterPlan, parity: usize| {
        let mut w = wp.clone();
        for (i, n) in w.nodes.iter_mut().enumerate() {
            if (i + parity) % 2 == 1 {
                n.spacing_m *= 64.0;
            }
        }
        w
    };

    // (1) The step in the shading normal, at the repro test's pose and size, read from the HDR target (no 8-bit rounding).
    {
        let size = (192, 120);
        let camera = coast_camera(c, heading, 0.0, 30.0, 3500.0, 0.0, 8.0, 1.6);
        let plan = Scene { camera, size, field: &field }.terrain();
        let mut r = new_renderer(&ctx, size);
        upload_all(&ctx, &mut r, &plan, &field);
        r.enable_water(&ctx);
        let base = frame(&ctx, &mut r, &plan, None, false);
        let normals = water_plan(&plan, &src, &table, size, 10.0, WaterView::Normals);
        let drawn = frame(&ctx, &mut r, &plan, Some(&normals), false);
        let mixed = frame(&ctx, &mut r, &plan, Some(&stand_in(&normals, 1)), false);
        let (mut diff, mut water, mut sum) = (vec![0f32; drawn.len()], 0usize, 0f64);
        for (i, p) in drawn.iter().enumerate() {
            if *p != base[i] && mixed[i] != base[i] {
                diff[i] = (0..3).map(|k| (p[k] - mixed[i][k]).abs()).fold(0.0f32, f32::max);
                water += 1;
                sum += f64::from(diff[i]);
            }
        }
        let max = diff.iter().copied().fold(0.0f32, f32::max).max(1e-9);
        let mean = sum / water.max(1) as f64;
        let scale_file = dir.join(format!("{adapter}-before-step-max.txt"));
        if tag == "before" {
            std::fs::write(&scale_file, format!("{max}")).unwrap();
        }
        let common: f32 = std::fs::read_to_string(&scale_file).ok().and_then(|t| t.trim().parse().ok()).unwrap_or(max);
        for (label, top) in [("own-scale", max), ("before-scale", common)] {
            let (w, h) = (size.0 * 3, size.1 * 3);
            let bar = 36usize;
            let mut rgba = vec![0u8; (w as usize + bar) * h as usize * 4];
            for y in 0..h as usize {
                for x in 0..w as usize + bar {
                    let o = (y * (w as usize + bar) + x) * 4;
                    let px = if x < w as usize {
                        let d = diff[(y / 3) * size.0 as usize + x / 3];
                        inferno(d / top)
                    } else if x >= w as usize + 8 && x < w as usize + 28 {
                        inferno(1.0 - y as f32 / (h - 1) as f32)
                    } else {
                        [20, 20, 20]
                    };
                    rgba[o..o + 3].copy_from_slice(&px);
                    rgba[o + 3] = 255;
                }
            }
            // The ticks of the bar: top (the scale's maximum), three quarters, half, a quarter and zero.
            for k in 0..=4usize {
                let y = (k * (h as usize - 1)) / 4;
                for x in w as usize + 2..w as usize + 8 {
                    let o = (y * (w as usize + bar) + x) * 4;
                    rgba[o..o + 3].copy_from_slice(&[255, 255, 255]);
                }
            }
            save(&format!("1-normal-step-{label}-top{top:.4}"), w + bar as u32, h, rgba);
        }
        let line = format!(
            "{adapter} {tag}: normal step of every other tile at x64 spacing: mean {mean:.5}, max {max:.4}, over {water} water pixels\n"
        );
        print!("{line}");
        let mut log = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("numbers.txt")).unwrap();
        std::io::Write::write_all(&mut log, line.as_bytes()).unwrap();
    }

    // (2) and (3) The lit sea looking along the coast over open water, the sun low ahead.
    let size = (320, 200);
    let aspect = f64::from(size.0) / f64::from(size.1);
    let up = c;
    let rotate = |deg: f64| (heading * libm::cos(deg.to_radians()) + up.cross(heading) * libm::sin(deg.to_radians())).normalized();
    // Whichever side of the coast line is open sea.
    let side = [90.0, -90.0]
        .into_iter()
        .max_by_key(|d| {
            let cam = coast_camera(c, rotate(*d), 0.0, 8.0, 3500.0, 0.0, 2.0, aspect);
            let plan = Scene { camera: cam, size: (96, 60), field: &field }.terrain();
            plan.nodes.len()
        })
        .unwrap();
    let pose = |yaw: f64| coast_camera(c, rotate(side + yaw), 0.0, 8.0, 3500.0, 0.0, 2.0, aspect);
    let first = pose(0.0);
    let ahead = (first.forward - first.position.0.normalized() * first.forward.dot(first.position.0.normalized())).normalized();
    let sun = (ahead * libm::cos(4.0f64.to_radians()) + first.position.0.normalized() * libm::sin(4.0f64.to_radians())).normalized();
    let lit_with = |yaw: f64, parity: usize| -> (Vec<u8>, (u32, u32)) {
        let cam = pose(yaw);
        let plan = Scene { camera: cam, size, field: &field }.terrain();
        let wp = water_plan(&plan, &src, &table, size, 4.0, WaterView::Lit);
        let mut r = new_renderer(&ctx, size);
        upload_all(&ctx, &mut r, &plan, &field);
        r.enable_water(&ctx);
        let mut p = plan.clone();
        let mut lit = lit_plan(false);
        lit.sun_dir = [sun.x as f32, sun.y as f32, sun.z as f32];
        p.lit = Some(lit);
        p.water = Some(stand_in(&wp, parity));
        r.render(&ctx, &p, false).unwrap();
        let f = r.read_color(&ctx);
        (f.rgba, (f.width, f.height))
    };
    // The crop: 160 x 100 around the centroid of the brightest pixels of the frame (the glint).
    let crop = |rgba: &[u8], (w, h): (u32, u32)| -> Vec<u8> {
        let lum = |i: usize| u32::from(rgba[i * 4]) + u32::from(rgba[i * 4 + 1]) + u32::from(rgba[i * 4 + 2]);
        let max = (0..(w * h) as usize).map(lum).max().unwrap_or(1);
        let (mut sx, mut sy, mut n) = (0u64, 0u64, 0u64);
        for i in 0..(w * h) as usize {
            if lum(i) * 10 >= max * 9 {
                sx += (i as u64) % u64::from(w);
                sy += (i as u64) / u64::from(w);
                n += 1;
            }
        }
        let (cx, cy) = ((sx / n.max(1)) as i64, (sy / n.max(1)) as i64);
        let (x0, y0) = ((cx - 80).clamp(0, i64::from(w) - 160) as usize, (cy - 50).clamp(0, i64::from(h) - 100) as usize);
        let mut out = Vec::with_capacity(160 * 100 * 4);
        for y in 0..100usize {
            for x in 0..160usize {
                let o = ((y0 + y) * w as usize + x0 + x) * 4;
                out.extend_from_slice(&rgba[o..o + 4]);
            }
        }
        out
    };
    let double = |px: &[u8], w: usize, h: usize| -> Vec<u8> {
        let mut out = Vec::with_capacity(w * h * 4 * 4);
        for y in 0..h * 2 {
            for x in 0..w * 2 {
                let o = ((y / 2) * w + x / 2) * 4;
                out.extend_from_slice(&px[o..o + 4]);
            }
        }
        out
    };
    // (2) The pair: the frame as planned and the frame with stand-ins, glint crops at 2x, side by side with a divider.
    let (planned, dims) = lit_with(0.0, 0);
    let (stand, _) = lit_with(0.0, 1);
    let (a, b) = (double(&crop(&planned, dims), 160, 100), double(&crop(&stand, dims), 160, 100));
    let mut pair = Vec::new();
    for y in 0..200usize {
        pair.extend_from_slice(&a[y * 320 * 4..(y + 1) * 320 * 4]);
        pair.extend_from_slice(&[255, 255, 255, 255, 255, 255, 255, 255]);
        pair.extend_from_slice(&b[y * 320 * 4..(y + 1) * 320 * 4]);
    }
    save("2-glint-as-planned-left-stand-ins-right-2x", 322 + 320, 200, pair);
    // (3) The strip: six frames of a turn, 3 degrees a frame, stand-in tiles alternating with the frame.
    let mut strip = vec![0u8; 0];
    let frames: Vec<Vec<u8>> = (0..6usize).map(|k| double(&crop(&lit_with(3.0 * k as f64, k % 2).0, dims), 160, 100)).collect();
    for y in 0..200usize {
        for (k, f) in frames.iter().enumerate() {
            strip.extend_from_slice(&f[y * 320 * 4..(y + 1) * 320 * 4]);
            if k < 5 {
                strip.extend_from_slice(&[255, 255, 255, 255, 255, 255, 255, 255]);
            }
        }
    }
    save("3-turn-strip-six-frames-2x", 320 * 6 + 10, 200, strip);
}

/// A black-purple-orange-yellow colour map, `t` in [0, 1].
fn inferno(t: f32) -> [u8; 3] {
    let t = t.clamp(0.0, 1.0);
    let stops: [(f32, [f32; 3]); 5] = [
        (0.0, [0.0, 0.0, 0.0]),
        (0.25, [87.0, 16.0, 110.0]),
        (0.5, [188.0, 55.0, 84.0]),
        (0.75, [249.0, 142.0, 9.0]),
        (1.0, [252.0, 255.0, 164.0]),
    ];
    for w in stops.windows(2) {
        let ((t0, c0), (t1, c1)) = (w[0], w[1]);
        if t <= t1 {
            let f = (t - t0) / (t1 - t0);
            return [0, 1, 2].map(|k| (c0[k] + (c1[k] - c0[k]) * f) as u8);
        }
    }
    [252, 255, 164]
}

/// The water of [`HeightSea`] named as the lake (face of the scene, index 0) instead of the sea.
struct HeightLake<'a> {
    sea: HeightSea<'a>,
    body: WaterBodyId,
}

impl WaterSource for HeightLake<'_> {
    fn water_at(&self, dir: Vec3) -> Result<Option<WaterSample>, ReadError> {
        Ok(self.sea.water_at(dir)?.map(|w| WaterSample { body: self.body, ..w }))
    }
}

/// A lake grid of 65,536 cells a face edge whose lake (`face`, index 0) holds every cell of its face (`stripe` 0), or the cells of the even diagonal stripes `(i + j) / stripe` (about 150 m a cell).
struct HalfLake {
    face: planet_core::Face,
    stripe: i64,
}

impl planet_generators::lake_water::LakeMaskSource for HalfLake {
    fn identity(&self) -> u64 {
        0 // a source with no identity (a test source)
    }
    fn cells(&self) -> usize {
        1 << 16
    }
    fn lake_at(&self, face: planet_core::Face, i: i64, j: i64) -> Result<Option<planet_generators::lake_water::LakeCell>, ReadError> {
        Ok((face == self.face && (self.stripe == 0 || ((i + j) / self.stripe) % 2 == 0))
            .then_some(planet_generators::lake_water::LakeCell { face: self.face, index: 0, level_m: 0.0 }))
    }
}

// spec: REND-065, REND-072, TEST-133, TEST-204
#[test]
fn a_lake_node_draws_its_water_only_where_its_mask_is_wet() {
    let ctx = GpuContext::new(AdapterPolicy::from_env()).expect("adapter");
    let mut goldens = GoldenChecks::new(&ctx.adapter_key(), &ctx.driver_string());
    let field = Reference(1);
    let size = (256, 160);
    let aspect = f64::from(size.0) / f64::from(size.1);
    let (c, heading) = coast(&field, 0.0);
    let (face, _, _) = planet_core::cube::direction_to_face(&TangentWarp, c);
    let table = LiquidTable::earth();
    let lake = HeightLake { sea: HeightSea { field: &field, level: 0.0 }, body: planet_generators::lake_water::lake_body(face, 0) };
    let sea = HeightSea { field: &field, level: 0.0 };
    let scene = Scene { camera: coast_camera(c, heading, 0.0, 2000.0, 4000.0, 0.0, 25.0, aspect), size, field: &field };
    let plan = scene.terrain();
    let look = LookParams::default();
    let lod = lod_for(size);
    let wplan = |src: &dyn WaterSource, lakes: Option<&dyn planet_generators::lake_water::LakeMaskSource>| {
        let req = WaterRequest {
            source: src,
            map: &TangentWarp,
            liquids: &table,
            look: &look.water,
            lod: &lod,
            time_s: 0.0,
            view: WaterView::Class,
            cut: None,
            lakes,
        };
        plan_water(&req, &mut WaterTileCache::new(), &plan).unwrap()
    };
    let mut r = new_renderer(&ctx, size);
    upload_all(&ctx, &mut r, &plan, &field);
    r.enable_water(&ctx);
    let base = frame(&ctx, &mut r, &plan, None, false);
    let wet_pixels = |w: &WaterPlan, r: &mut TerrainRenderer| -> Vec<bool> {
        let with = frame(&ctx, r, &plan, Some(w), false);
        class_map(&base, &with, size).class.iter().map(|c| *c != 0).collect()
    };
    let sea_wet = wet_pixels(&wplan(&sea, None), &mut r);
    write_inspection("lake_mask_sea_class", &image_of(&r, &ctx));
    // A mask wet everywhere draws what the sea draws.
    let all = HalfLake { face, stripe: 0 };
    let full = wplan(&lake, Some(&all));
    assert!(!full.masks.is_empty() && full.nodes.iter().all(|n| n.mask.is_some()));
    assert_eq!(wet_pixels(&full, &mut r), sea_wet, "a mask wet everywhere changes no pixel");
    // Diagonal stripes 16 cells wide (about 2.4 km): the water ends at the mask's edges, a strict part of the sea's. (Stripes of 8 cells before REND-072: the node masks now reach 2 cells beyond each stripe, which
    // leaves the 8-cell stripes' 4-cell gaps nearly closed (92 % of the sea's water); at 32 cells the stripes left the near field and the picture showed one wedge; at 16 cells the stripes stay in view and the
    // share is 78.6 %, under the bound the test always had.)
    let half = HalfLake { face, stripe: 16 };
    let hp = wplan(&lake, Some(&half));
    let half_wet = wet_pixels(&hp, &mut r);
    let (n_sea, n_half) = (sea_wet.iter().filter(|w| **w).count(), half_wet.iter().filter(|w| **w).count());
    assert!(half_wet.iter().zip(&sea_wet).all(|(h, s)| !h || *s), "a masked pixel is wet only where the sea's is");
    assert!(n_half > n_sea / 5 && n_half < n_sea * 4 / 5, "the striped mask keeps about half the water: {n_half} of {n_sea} px");
    write_inspection("lake_mask_stripes_class", &image_of(&r, &ctx));
    goldens.check("water_class_lake_mask_stripes", &image_of(&r, &ctx), Tolerance::Exact);
    goldens.finish();
}

/// The reference terrain with a disc of it moved `delta_m` metres: an edit as the viewer takes it (a dug bay, a raised island).
struct Moved<'a> {
    base: &'a Reference,
    centre: Vec3,
    radius_m: f64,
    delta_m: f64,
}

impl HeightField for Moved<'_> {
    fn height(&self, dir: Vec3) -> f64 {
        let inside = R * libm::acos(self.centre.dot(dir).clamp(-1.0, 1.0)) <= self.radius_m;
        self.base.height(dir) + if inside { self.delta_m } else { 0.0 }
    }
    fn seed(&self) -> u64 {
        self.base.seed()
    }
    fn implementation_id(&self) -> &'static str {
        // The key of the reference terrain: the plan is made once, from the unedited field, and the tiles of each edit are uploaded under its keys.
        self.base.implementation_id()
    }
    fn version(&self) -> u32 {
        self.base.version()
    }
    fn max_abs_height_m(&self) -> f64 {
        self.base.max_abs_height_m()
    }
}

/// The lake of a commit whose mask was baked on the unedited terrain: its water is where that terrain lay at or under the level. Cells are about 600 m.
struct BakedLake {
    baked: Reference,
    face: planet_core::Face,
}

impl BakedLake {
    const CELLS: usize = 1 << 14;
    fn dir(&self, i: i64, j: i64) -> Vec3 {
        let n = Self::CELLS as f64;
        planet_core::cube::face_to_direction(&TangentWarp, self.face, 2.0 * (i as f64 + 0.5) / n - 1.0, 2.0 * (j as f64 + 0.5) / n - 1.0)
    }
    fn cell(&self) -> planet_generators::lake_water::LakeCell {
        planet_generators::lake_water::LakeCell { face: self.face, index: 0, level_m: 0.0 }
    }
}

impl planet_generators::lake_water::LakeMaskSource for BakedLake {
    fn identity(&self) -> u64 {
        0 // a source with no identity (a test source)
    }
    fn cells(&self) -> usize {
        Self::CELLS
    }
    fn lake_at(&self, face: planet_core::Face, i: i64, j: i64) -> Result<Option<planet_generators::lake_water::LakeCell>, ReadError> {
        let n = Self::CELLS as i64;
        let inside = face == self.face && (0..n).contains(&i) && (0..n).contains(&j);
        Ok((inside && self.baked.height(self.dir(i, j)) <= 0.0).then(|| self.cell()))
    }
}

// spec: REND-065, REND-072, TEST-185, TEST-187, TEST-204
#[test]
fn a_dug_bay_floods_from_the_lake_through_the_edited_cells_and_a_raised_island_dries() {
    use planet_generators::lake_flood::{flood_edited, FloodDisc, LiveLakes};
    let ctx = GpuContext::new(AdapterPolicy::from_env()).expect("adapter");
    let field = Reference(1);
    let size = (256, 160);
    let aspect = f64::from(size.0) / f64::from(size.1);
    let (c, heading) = coast(&field, 0.0);
    let (face, _, _) = planet_core::cube::direction_to_face(&TangentWarp, c);
    let table = LiquidTable::earth();
    let at = |along_m: f64| (c + heading * (along_m / R)).normalized();
    let scene = Scene { camera: coast_camera(c, heading, 0.0, 2000.0, 4000.0, 0.0, 25.0, aspect), size, field: &field };
    let plan = scene.terrain();
    let body = planet_generators::lake_water::lake_body(face, 0);
    // The lakes the viewer reads: the commit's baked water, and the flood the edits made over it (the live flood of REND-065).
    let baked = BakedLake { baked: Reference(1), face };
    let wet_pixels = |edited: &dyn HeightField, discs: &[FloodDisc]| -> Vec<bool> {
        let lakes = LiveLakes::new(Arc::new(BakedLake { baked: Reference(1), face }));
        let (live, below) = (|d: Vec3| edited.height(d), |d: Vec3| field.height(d));
        lakes.set_flood(Arc::new(flood_edited(&baked, &TangentWarp, R, &live, &below, discs).unwrap()));
        let lake = HeightLake { sea: HeightSea { field: edited, level: 0.0 }, body };
        let look = LookParams::default();
        let wplan = plan_water(
            &WaterRequest {
                source: &lake,
                map: &TangentWarp,
                liquids: &table,
                look: &look.water,
                lod: &lod_for(size),
                time_s: 0.0,
                view: WaterView::Class,
                cut: None,
                lakes: Some(&lakes),
            },
            &mut WaterTileCache::new(),
            &plan,
        )
        .unwrap();
        let mut r = new_renderer(&ctx, size);
        upload_all(&ctx, &mut r, &plan, edited);
        r.enable_water(&ctx);
        let base = frame(&ctx, &mut r, &plan, None, false);
        let with = frame(&ctx, &mut r, &plan, Some(&wplan), false);
        class_map(&base, &with, size).class.iter().map(|c| *c != 0).collect()
    };
    let count = |v: &[bool]| v.iter().filter(|w| **w).count();
    // The commit as baked: its water is where the unedited terrain lies at or under the level.
    let before = wet_pixels(&field, &[]);
    assert!(count(&before) > 200, "the scene has water to start with: {} px", count(&before));
    // A bay is dug into the hillside, its 1.5 km disc reaching the shore, 1,500 m deep, far under the level: with no edit in the list it stays dry, with the edit the lake floods it through the edited cells.
    let bay = Moved { base: &field, centre: at(1300.0), radius_m: 1500.0, delta_m: -1500.0 };
    let disc = |along_m: f64| FloodDisc { dir: at(along_m), reach_m: 1700.0 };
    let unflooded = wet_pixels(&bay, &[]);
    let flooded = wet_pixels(&bay, &[disc(1300.0)]);
    // REND-072: the render's mask reaches 2 cells beyond the source, so the dug ground within 2 cells of the baked water draws water; the bay beyond them stays dry until the flood names it.
    // Measured at this pose: the dilation draws 594 px of the dug disc (rows 30 to 84, the rim of the bay along the shore) and 24 pixels of the unedited frame's water are not wet in the edited frame: one scanline (y = 83, x 100 to 121, two pixels
    // of y = 82) at the far silhouette of the dug disc, where the edited terrain's edge moved by a row against the unedited frame's; the flood adds 215 more.
    let lost = unflooded.iter().zip(&before).filter(|(u, b)| **b && !**u).count();
    assert!(lost <= 40, "the water of the bake stays but for the cut's rim: {lost} px lost");
    assert!(
        count(&unflooded) > count(&before) + 200,
        "the dilation draws the rim of the bay (no dilation draws none): {} px against {}",
        count(&unflooded),
        count(&before)
    );
    assert!(
        count(&unflooded) < count(&before) + 800,
        "the baked water alone draws only the dilation's rim of the bay: {} px against {}",
        count(&unflooded),
        count(&before)
    );
    assert!(flooded.iter().zip(&before).filter(|(b, w)| **w && !**b).count() <= 40, "the water of the bake stays");
    assert!(
        count(&flooded) > count(&unflooded) + 100,
        "the dug bay floods from the lake beyond the rim the dilation draws: {} px against {}",
        count(&flooded),
        count(&unflooded)
    );
    // A bay dug far from the lake is not connected to its water: dry, as the unedited terrain shows.
    let far = Moved { base: &field, centre: at(9000.0), radius_m: 1500.0, delta_m: -1500.0 };
    assert_eq!(wet_pixels(&far, &[disc(9000.0)]), before, "a bay the lake does not reach does not flood");
    // A raised island in the water dries what it covers; the rest of the water stays.
    let island = Moved { base: &field, centre: at(-1500.0), radius_m: 900.0, delta_m: 4000.0 };
    let dried = wet_pixels(&island, &[disc(-1500.0)]);
    assert!(dried.iter().zip(&before).all(|(d, w)| !*d || *w), "an island adds no water");
    assert!(
        count(&dried) + 40 < count(&before),
        "the raised island dries the water it covers: {} px against {}",
        count(&dried),
        count(&before)
    );
}

/// [`frame`] with the lit plan's sea level at `level_m` (the level the terrain shader tints against where no lake node says otherwise).
fn frame_at_level(ctx: &GpuContext, r: &mut TerrainRenderer, plan: &TerrainPlan, water: Option<&WaterPlan>, level_m: f64) -> Vec<[f32; 4]> {
    let mut p = plan.clone();
    p.lit = Some(lit_plan(false).with_water_level(level_m));
    p.water = water.cloned();
    r.render(ctx, &p, false).unwrap();
    r.lit_path().unwrap().read_hdr(ctx)
}

// spec: REND-070, REND-065, REND-030, TEST-187, TEST-194
#[test]
fn the_ground_tint_is_the_sea_levels_whatever_the_water_pass_draws_so_a_mask_edge_cuts_no_tint() {
    // Replaces `the_ground_of_a_lake_is_tinted_only_where_the_water_pass_draws_its_water` (#1818). Old expectation: ground under the level that a lake node's mask leaves dry is brightened (it loses the seabed's tint) and
    // is not the sea rule's pixels. New expectation: the tint is the sea's rule everywhere, so every pixel the water pass draws no water on is the pixel of the same frame without the water plan (no cut along the mask's stripes).
    let ctx = GpuContext::new(AdapterPolicy::from_env()).expect("adapter");
    let field = Reference(1);
    let size = (256, 160);
    let aspect = f64::from(size.0) / f64::from(size.1);
    let (c, heading) = coast(&field, 0.0);
    let (face, _, _) = planet_core::cube::direction_to_face(&TangentWarp, c);
    let table = LiquidTable::earth();
    let scene = Scene { camera: coast_camera(c, heading, 0.0, 2000.0, 4000.0, 0.0, 25.0, aspect), size, field: &field };
    let plan = scene.terrain();
    let lake = HeightLake { sea: HeightSea { field: &field, level: 0.0 }, body: planet_generators::lake_water::lake_body(face, 0) };
    // Diagonal stripes of wet mask about 1.2 km wide: the lake's water is drawn on the stripes, and the ground between them lies under the level too.
    let stripes = HalfLake { face, stripe: 8 };
    let look = LookParams::default();
    let wplan = |view: WaterView| {
        let req = WaterRequest {
            source: &lake,
            map: &TangentWarp,
            liquids: &table,
            look: &look.water,
            lod: &lod_for(size),
            time_s: 0.0,
            view,
            cut: None,
            lakes: Some(&stripes),
        };
        plan_water(&req, &mut WaterTileCache::new(), &plan).unwrap()
    };
    let mut r = new_renderer(&ctx, size);
    upload_all(&ctx, &mut r, &plan, &field);
    r.enable_water(&ctx);
    // The pixels the water pass draws water on (the class view against the frame without water).
    let no_water = frame(&ctx, &mut r, &plan, None, false);
    let class = frame(&ctx, &mut r, &plan, Some(&wplan(WaterView::Class)), false);
    let wet: Vec<bool> = class_map(&no_water, &class, size).class.iter().map(|c| *c != 0).collect();
    assert!(wet.iter().filter(|w| **w).count() > 200, "the stripes draw water");
    // The lit frame with the lake against the ground alone under the sea's rule (a level of 0 m, no water plan): the sea's rule gives the seabed's colour to every pixel of ground under 0 m, water or not.
    let lit = frame_at_level(&ctx, &mut r, &plan, Some(&wplan(WaterView::Lit)), 0.0);
    let sea_rule = frame_at_level(&ctx, &mut r, &plan, None, 0.0);
    let changed: Vec<usize> = (0..lit.len()).filter(|&i| !wet[i] && lit[i] != sea_rule[i]).collect();
    assert!(
        changed.is_empty(),
        "the ground the water pass draws no water on (between and beyond the stripes) is shaded by the sea's rule alone, as in the frame without the water plan: {} px differ, first at {:?}",
        changed.len(),
        changed.first().map(|&i| (i % size.0 as usize, i / size.0 as usize))
    );
    let kept = (0..lit.len()).filter(|&i| !wet[i]).count();
    assert!(kept > 200, "the stripes leave dry ground to compare: {kept} px");
}

// spec: REND-092, REND-070, TEST-233
#[test]
fn a_lake_bed_reads_its_lake_only_where_the_water_pass_draws_its_water() {
    // S3 (the lead, 2026-12-11; frame 65416): with the surface material on, a lake node reads its lake's depth where the water pass draws its water (the
    // record's level, the mask's draw predicate), and elsewhere only in a one-pixel rim at the drawn water's edge (REND-092: one predicate at two sample
    // points, the water surface's and the ground's). The stripes of `a_lake_node_draws_its_water_only_where_its_mask_is_wet` (16 cells, about 2.4 km: at 8
    // cells the masks' two-cell reach closes the gaps, and no dry ground under the level stays in view); the tiles carry no bake, so the fill is 0 and only
    // the lake term can draw a seabed. Declared bound (the lead, 2026-12-11; material on only, TEST-194's material-off check stays exact): every changed
    // dry pixel touches drawn water (8-neighbour) and they are at most 1 % of the drawn-water pixels.
    let ctx = GpuContext::new(AdapterPolicy::from_env()).expect("adapter");
    let field = Reference(1);
    let size = (256, 160);
    let aspect = f64::from(size.0) / f64::from(size.1);
    let (c, heading) = coast(&field, 0.0);
    let (face, _, _) = planet_core::cube::direction_to_face(&TangentWarp, c);
    let table = LiquidTable::earth();
    let scene = Scene { camera: coast_camera(c, heading, 0.0, 2000.0, 4000.0, 0.0, 25.0, aspect), size, field: &field };
    let plan = scene.terrain();
    let lake = HeightLake { sea: HeightSea { field: &field, level: 0.0 }, body: planet_generators::lake_water::lake_body(face, 0) };
    let stripes = HalfLake { face, stripe: 16 };
    let look = LookParams::default();
    let wplan = |view: WaterView| {
        let req = WaterRequest {
            source: &lake,
            map: &TangentWarp,
            liquids: &table,
            look: &look.water,
            lod: &lod_for(size),
            time_s: 0.0,
            view,
            cut: None,
            lakes: Some(&stripes),
        };
        plan_water(&req, &mut WaterTileCache::new(), &plan).unwrap()
    };
    let water = wplan(WaterView::Lit);
    assert!(water.nodes.iter().any(|n| n.lake), "the stripes' nodes are lake nodes");
    let mut r = new_renderer(&ctx, size);
    upload_all(&ctx, &mut r, &plan, &field);
    r.enable_water(&ctx);
    // The pixels the water pass draws water on (the class view against the frame without water).
    let no_water = frame(&ctx, &mut r, &plan, None, false);
    let class = frame(&ctx, &mut r, &plan, Some(&wplan(WaterView::Class)), false);
    let wet: Vec<bool> = class_map(&no_water, &class, size).class.iter().map(|c| *c != 0).collect();
    // The Earth table without its overlays (the tiles carry no climate: snow would hold every pixel), a distinct albedo per material, one rule.
    let mut mtable = planet_world_def::surface_material::SurfaceMaterialTable::earth();
    mtable.overlays.clear();
    let appearance: Vec<[f32; 4]> = (0..mtable.materials.len()).map(|k| [0.08 + 0.1 * k as f32, 0.5 - 0.05 * k as f32, 0.3, 0.5]).collect();
    let grey: Vec<[f32; 4]> = vec![[0.4, 0.4, 0.4, 0.5]; mtable.materials.len()];
    let (_, slots) = planet_frame::surface_material::pack_table(&mtable, &appearance, true).expect("table");
    let n = plan.nodes.len();
    // `sea`: every node a sea node at the lake's level (the sea term, REND-080's node-wide liquid); else no level (the material plan's words for lake nodes).
    let part = |app: &[[f32; 4]], sea: bool| {
        let levels = if sea { vec![Some(0.0f32); n] } else { vec![None; n] };
        let (part, dropped) =
            planet_frame::surface_material::build_part(&mtable, app, true, R, &vec![Some(slots[0]); n], &levels).expect("part");
        assert_eq!(dropped, 0);
        part
    };
    let mframe = |r: &mut TerrainRenderer, part: &planet_frame::surface_material::SurfaceMaterialPart, water: Option<&WaterPlan>| {
        let mut p = plan.clone();
        let mut l = lit_plan(false);
        l.materials = planet_frame::look::materials::MaterialParams::EARTH;
        l.view = planet_frame::look::shading::ShadeView::SurfaceMaterial;
        p.lit = Some(l);
        p.surface_material = Some(part.clone());
        p.water = water.cloned();
        r.render(&ctx, &p, false).unwrap();
        r.lit_path().unwrap().read_hdr(&ctx)
    };
    let (dry_part, sea_part) = (part(&appearance, false), part(&appearance, true));
    let lake_bed = mframe(&mut r, &dry_part, Some(&water)); // the lake nodes, marked by the renderer: the lake term
    let sea_bed = mframe(&mut r, &sea_part, Some(&water)); // the same water over a sea term on every node
    let dry_ground = mframe(&mut r, &dry_part, None); // no water pass: no mark, the fill alone
    let sea_ground = mframe(&mut r, &sea_part, None);
    let grey_bed = mframe(&mut r, &part(&grey, false), Some(&water));
    let count = |f: &dyn Fn(usize) -> bool| (0..wet.len()).filter(|&i| f(i)).count();
    let (n_wet, n_dry) = (count(&|i| wet[i]), count(&|i| !wet[i]));
    eprintln!("{n} nodes; {n_wet} px under drawn water, {n_dry} px without");
    assert!(n_wet > 200 && n_dry > 200, "the stripes draw water and leave dry ground: {n_wet} and {n_dry} px");
    // The pixels the water pass leaves dry are the frame without the water plan, but for the rim: each changed one touches drawn water (8-neighbour), and
    // they are at most 1 % of the drawn-water pixels.
    let (w, h) = (size.0 as i64, size.1 as i64);
    let touches_water = |i: usize| {
        let (x, y) = (i as i64 % w, i as i64 / w);
        (-1..=1).any(|dy| {
            (-1..=1).any(|dx| {
                let (xx, yy) = (x + dx, y + dy);
                xx >= 0 && yy >= 0 && xx < w && yy < h && wet[(yy * w + xx) as usize]
            })
        })
    };
    let cut: Vec<usize> = (0..wet.len()).filter(|&i| !wet[i] && lake_bed[i] != dry_ground[i]).collect();
    let apart: Vec<(i64, i64)> = cut.iter().filter(|&&i| !touches_water(i)).map(|&i| (i as i64 % w, i as i64 / w)).collect();
    eprintln!(
        "the rim: {} px the water pass leaves dry changed with the lake term, all next to drawn water: {}",
        cut.len(),
        apart.is_empty()
    );
    assert!(apart.is_empty(), "{} changed dry px do not touch drawn water (more than the rim), first at {:?}", apart.len(), apart.first());
    assert!(cut.len() * 100 <= n_wet, "the rim is {} px, over 1 % of the {n_wet} drawn-water px", cut.len());
    // Under the drawn water the bed is the sea term's: the lake's depth over the ground, the seabed (I1/I2: grass under the lake).
    // The same rim from inside: a drawn-water pixel at the edge whose ground point the predicate leaves dry touches a pixel without water.
    let off: Vec<usize> = (0..wet.len()).filter(|&i| wet[i] && lake_bed[i] != sea_bed[i]).collect();
    let inside: Vec<(i64, i64)> = off
        .iter()
        .filter(|&&i| {
            let (x, y) = (i as i64 % w, i as i64 / w);
            !(-1..=1).any(|dy| {
                (-1..=1).any(|dx| {
                    let (xx, yy) = (x + dx, y + dy);
                    xx >= 0 && yy >= 0 && xx < w && yy < h && !wet[(yy * w + xx) as usize]
                })
            })
        })
        .map(|&i| (i as i64 % w, i as i64 / w))
        .collect();
    eprintln!(
        "the rim inside the water: {} px read another bed than a sea at the lake's level, all at the edge: {}",
        off.len(),
        inside.is_empty()
    );
    assert!(
        inside.is_empty(),
        "{} px under the lake's water away from its edge are not the bed a sea at its level draws, first at {:?}",
        inside.len(),
        inside.first()
    );
    assert!(off.len() * 100 <= n_wet, "the inner rim is {} px, over 1 % of the {n_wet} drawn-water px", off.len());
    // The checks see something: the seabed and the dry ground differ under the stripes, the bed shows through the water, and the sea term (node-wide)
    // paints ground the water pass leaves dry, which the lake term does not.
    let bed_differs = count(&|i| wet[i] && sea_ground[i] != dry_ground[i]);
    let seen = count(&|i| wet[i] && grey_bed[i] != lake_bed[i]);
    let node_wide = count(&|i| !wet[i] && sea_bed[i] != lake_bed[i]);
    eprintln!("bed differs {bed_differs} px, seen through the water {seen} px, the sea term past the drawn water {node_wide} px");
    assert!(bed_differs > n_wet / 2, "the seabed and the dry ground differ on only {bed_differs} of {n_wet} px");
    assert!(seen > n_wet / 2, "the bed shows through the water on only {seen} of {n_wet} px");
    assert!(node_wide > 200, "the sea term reaches only {node_wide} px the water leaves dry: the stripes test no node-wide liquid");
}

/// A flat bed 140 m under the lake's level (0 m); `named` makes the field name the lake's level to the frustum cut (REND-071). The sea of the world is elsewhere: no level is named for the whole field.
struct DeepBed {
    named: bool,
}

impl HeightField for DeepBed {
    fn height(&self, _dir: Vec3) -> f64 {
        -140.0
    }
    fn seed(&self) -> u64 {
        1
    }
    fn implementation_id(&self) -> &'static str {
        "test-deep-bed"
    }
    fn version(&self) -> u32 {
        1
    }
    fn max_abs_height_m(&self) -> f64 {
        140.0
    }
    fn height_bounds(&self, _centre: Vec3, _angular_radius: f64) -> (f64, f64) {
        (-140.0, -140.0)
    }
    fn inputs_hash(&self) -> u64 {
        u64::from(self.named)
    }
    fn water_cull_level_at(&self, _centre: Vec3, _angular_radius: f64) -> Option<f64> {
        self.named.then_some(0.0)
    }
}

// spec: REND-071, TEST-188
#[test]
fn a_deep_lake_seen_from_above_has_water_over_every_pixel_that_sees_it_only_when_the_cut_keeps_the_lakes_level() {
    let ctx = GpuContext::new(AdapterPolicy::from_env()).expect("adapter");
    let size = (256, 144);
    let table = LiquidTable::earth();
    let over = Vec3::new(0.3, 0.8, 0.5).normalized();
    // 170 m over the lake, 12 degrees down: the bottom rows see water 190 m ahead whose bed (140 m under it) lies far under the image.
    let camera = Camera::at_surface_point(
        PlanetFixed(over * (R + 170.0)),
        Vec3::new(0.0, 0.0, 1.0),
        12f64.to_radians(),
        FOV.to_radians(),
        16.0 / 9.0,
        0.1,
    );
    let mut missing = [0usize; 2];
    let mut seen = [0usize; 2];
    for (k, named) in [false, true].into_iter().enumerate() {
        let field = DeepBed { named };
        let src = HeightSea { field: &field, level: 0.0 };
        let plan = plan_terrain_field(
            &TerrainRequest { camera, size, view: TerrainView::Level, lod: lod_for(size), face_mapping: "tangent-v1".into(), seed: 1 },
            &field,
        )
        .unwrap();
        let wp = water_plan(&plan, &src, &table, size, 2.0, WaterView::Class);
        let mut r = new_renderer(&ctx, size);
        upload_all(&ctx, &mut r, &plan, &field);
        r.enable_water(&ctx);
        let base = frame(&ctx, &mut r, &plan, None, false);
        let with = frame(&ctx, &mut r, &plan, Some(&wp), false);
        let map = class_map(&base, &with, size);
        // The rows of the lowest quarter of the image: every pixel whose ray meets the lake's surface must be drawn as water.
        for y in size.1 * 3 / 4..size.1 {
            for x in 0..size.0 {
                if cpu_depth(&camera, size, x, y, &field, 0.0).is_none_or(|d| d < 1.0) {
                    continue;
                }
                seen[k] += 1;
                missing[k] += usize::from(map.class[(y * size.0 + x) as usize] == 0);
            }
        }
    }
    assert!(seen[0] > 2000 && seen[0] == seen[1], "the bottom rows see the lake: {seen:?}");
    assert!(
        missing[0] > 0,
        "a cut that keeps no lake level loses the water of the bottom rows (the defect this test pins): {missing:?} of {seen:?}"
    );
    assert_eq!(missing[1], 0, "a cut that keeps the lake's level draws water over every pixel that sees it: {missing:?} of {seen:?}");
}
