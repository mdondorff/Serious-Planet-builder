//! CPU reference for instance culling, progressive distance thinning, procedural mesh library,
//! synthetic bench placement, and separate instance path counters (REND-008, REND-011, REND-095,
//! `docs/design/instancing-testability.md` IC3/IC4/IC5/IC8).
//!
//! GPU-free by CON-02/CON-03: all placement, mesh generation, culling math and thinning curves live
//! here; `planet-render` executes the buffers and shaders and matches this CPU f32 reference.

use crate::camera::{Camera, Frustum};
use planet_core::hash::SplitMix64;
use planet_core::{PlanetFixed, Vec3};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Instance {
    pub position: PlanetFixed,
    /// Bounding-sphere radius, metres.
    pub radius_m: f32,
}

/// Arguments of one indexed indirect draw (the layout of `DrawIndexedIndirect`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IndirectArgs {
    pub index_count: u32,
    pub instance_count: u32,
    pub first_index: u32,
    pub base_vertex: i32,
    pub first_instance: u32,
}

/// Indices of the instances whose bounding sphere touches the frustum, in ascending order.
pub fn cull_instances(frustum: &Frustum, instances: &[Instance]) -> Vec<u32> {
    instances
        .iter()
        .enumerate()
        .filter(|(_, i)| !frustum.culls_sphere(i.position.0, f64::from(i.radius_m)))
        .map(|(k, _)| k as u32)
        .collect()
}

/// Indirect arguments for one batch of `visible` instances drawing a mesh of `index_count` indices.
pub fn indirect_args(index_count: u32, visible: &[u32]) -> IndirectArgs {
    IndirectArgs { index_count, instance_count: visible.len() as u32, first_index: 0, base_vertex: 0, first_instance: 0 }
}

/// Camera-relative f32 positions of the visible instances: what the instance buffer would hold (CON-11).
pub fn camera_relative_positions(camera: PlanetFixed, instances: &[Instance], visible: &[u32]) -> Vec<[f32; 3]> {
    visible
        .iter()
        .map(|&k| {
            let d: Vec3 = instances[k as usize].position.0 - camera.0;
            [d.x as f32, d.y as f32, d.z as f32]
        })
        .collect()
}

// ---- O2 / REND-095: GPU-driven instancing bench, procedural meshes, progressive thinning, f32 cull reference ----

/// Number of procedural instance kinds in the O2 bench (2 rocks + 2 grass clumps; no shrubs, no trees).
pub const INSTANCE_KIND_COUNT: usize = 4;

/// Stated f32 frustum-plane parity band between CPU and GPU cull (REND-008, REND-011, IC4):
/// an instance whose signed plane distance plus bounding radius lies within `CULL_PLANE_BAND * (1 + dist)`
/// of zero may classify either side due to FMA / rounding differences.
pub const CULL_PLANE_BAND: f32 = 1.0e-4;

/// Stated f32 progressive-thinning parity band between CPU and GPU cull (REND-008, REND-011, IC3/IC4):
/// an instance with `|rank_q - keep_fraction| <= THIN_RANK_BAND` lies on the thinning threshold.
pub const THIN_RANK_BAND: f32 = 1.0e-5;

/// Default progressive distance thinning start distances per kind, metres (rocks: 80 m, grass: 25 m).
pub const DEFAULT_FADE_START_M: [f32; INSTANCE_KIND_COUNT] = [80.0, 80.0, 25.0, 25.0];

/// Default progressive distance thinning end distances per kind, metres (rocks: 120 m, grass: 45 m).
pub const DEFAULT_FADE_END_M: [f32; INSTANCE_KIND_COUNT] = [120.0, 120.0, 45.0, 45.0];

/// Procedural instance kinds in `instancing-bench` (O2: two rocks, two grass clumps).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum InstanceKind {
    RockAngular = 0,
    RockCobble = 1,
    GrassTuftShort = 2,
    GrassTuftTall = 3,
}

impl InstanceKind {
    pub const ALL: [InstanceKind; INSTANCE_KIND_COUNT] =
        [InstanceKind::RockAngular, InstanceKind::RockCobble, InstanceKind::GrassTuftShort, InstanceKind::GrassTuftTall];

    pub fn from_index(idx: usize) -> Option<Self> {
        Self::ALL.get(idx).copied()
    }

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn is_grass(self) -> bool {
        matches!(self, InstanceKind::GrassTuftShort | InstanceKind::GrassTuftTall)
    }

    pub fn name(self) -> &'static str {
        match self {
            InstanceKind::RockAngular => "rock-angular",
            InstanceKind::RockCobble => "rock-cobble",
            InstanceKind::GrassTuftShort => "grass-short",
            InstanceKind::GrassTuftTall => "grass-tall",
        }
    }

    /// High-contrast false colour per kind for `InstanceView::DebugKind` (CON-18).
    pub fn debug_color(self) -> [f32; 3] {
        match self {
            InstanceKind::RockAngular => [0.95, 0.25, 0.15],
            InstanceKind::RockCobble => [0.15, 0.55, 0.95],
            InstanceKind::GrassTuftShort => [0.20, 0.90, 0.25],
            InstanceKind::GrassTuftTall => [0.95, 0.82, 0.12],
        }
    }

    /// Owner-set embed skirt depth (metres) used as the IC5 base-gap reference.
    pub fn embed_skirt_m(self) -> f32 {
        if self.is_grass() {
            0.10
        } else {
            0.25
        }
    }
}

/// How grass clumps are represented in `instancing-bench` (Q3: geometry vs alpha-tested cards).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GrassRenderMode {
    /// Curved multi-segment blade geometry.
    Geometry,
    /// Crossed alpha-tested quads using a deterministic procedural grass-blade mask.
    AlphaCards,
}

impl GrassRenderMode {
    pub fn name(self) -> &'static str {
        match self {
            GrassRenderMode::Geometry => "geometry",
            GrassRenderMode::AlphaCards => "alpha-cards",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        [GrassRenderMode::Geometry, GrassRenderMode::AlphaCards].into_iter().find(|m| m.name() == s)
    }
}

/// Draw submission mode for `instancing-bench` (REND-095: indirect must equal per-draw).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum InstanceDrawMode {
    /// `draw_indexed_indirect` consuming the GPU-culled indirect argument buffer.
    Indirect,
    /// Explicit per-kind / per-instance `draw_indexed` reference submission.
    PerDraw,
}

/// Shading mode for `instancing-bench`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum InstanceView {
    /// Directional sun + sky ambient + optional backlit grass transmission.
    Lit,
    /// Deterministic flat false colour per `InstanceKind` (CON-18).
    DebugKind,
}

/// One mesh vertex in instance-local space (40 bytes, tightly packed).
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(C)]
pub struct InstanceVertex {
    /// Local position, metres (`y` along local up; base sits near `y = 0` with embed skirt below).
    pub pos: [f32; 3],
    /// Unit local normal.
    pub normal: [f32; 3],
    /// Texture coordinates (`[0, 1]^2` for alpha cards).
    pub uv: [f32; 2],
    /// Normalized height along blade/rock (`0.0` at base contact, `1.0` at blade tip / rock crest).
    pub tip_factor: f32,
    pub _pad: f32,
}

/// One indexed mesh in the library.
#[derive(Clone, Debug, PartialEq)]
pub struct InstanceMesh {
    pub kind: InstanceKind,
    pub vertices: Vec<InstanceVertex>,
    pub indices: Vec<u32>,
    /// Conservative local-space bounding sphere radius around the instance origin `(0, 0, 0)`, metres.
    pub bound_r_m: f32,
    /// Whether fragments alpha-test against `AlphaCardTexture`.
    pub alpha_tested: bool,
}

impl InstanceMesh {
    pub fn triangle_count(&self) -> u32 {
        (self.indices.len() / 3) as u32
    }
}

/// Deterministic procedural RGBA8 texture for alpha-card grass (zero external assets).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AlphaCardTexture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// Clean mesh-library interface so future asset packs or O1 scatter can swap meshes without changing the draw path.
pub trait MeshLibrary {
    fn mesh(&self, kind: InstanceKind, grass_mode: GrassRenderMode) -> &InstanceMesh;
    fn alpha_card_texture(&self) -> &AlphaCardTexture;
}

/// Procedural mesh library for O2 (`instancing-bench`): 2 rocks + 2 grass clumps (geometry and alpha-cards).
#[derive(Clone, Debug)]
pub struct ProceduralMeshLibrary {
    rocks: [InstanceMesh; 2],
    grass_geom: [InstanceMesh; 2],
    grass_cards: [InstanceMesh; 2],
    alpha_card: AlphaCardTexture,
}

impl ProceduralMeshLibrary {
    /// Build the deterministic procedural mesh library (pure `libm` + `SplitMix64`, CON-14).
    pub fn build() -> Self {
        Self {
            rocks: [
                build_rock_mesh(InstanceKind::RockAngular, 0xA11C_E001, true),
                build_rock_mesh(InstanceKind::RockCobble, 0xC0BB_1E02, false),
            ],
            grass_geom: [
                build_grass_geom_mesh(InstanceKind::GrassTuftShort, 0x06A5_5001, 8, 3, 0.28, 0.045, 0.14),
                build_grass_geom_mesh(InstanceKind::GrassTuftTall, 0x06A5_5002, 12, 4, 0.52, 0.055, 0.20),
            ],
            grass_cards: [
                build_grass_card_mesh(InstanceKind::GrassTuftShort, 0.34, 0.28),
                build_grass_card_mesh(InstanceKind::GrassTuftTall, 0.46, 0.52),
            ],
            alpha_card: build_alpha_card_texture(64),
        }
    }
}

impl MeshLibrary for ProceduralMeshLibrary {
    fn mesh(&self, kind: InstanceKind, grass_mode: GrassRenderMode) -> &InstanceMesh {
        match (kind, grass_mode) {
            (InstanceKind::RockAngular, _) => &self.rocks[0],
            (InstanceKind::RockCobble, _) => &self.rocks[1],
            (InstanceKind::GrassTuftShort, GrassRenderMode::Geometry) => &self.grass_geom[0],
            (InstanceKind::GrassTuftTall, GrassRenderMode::Geometry) => &self.grass_geom[1],
            (InstanceKind::GrassTuftShort, GrassRenderMode::AlphaCards) => &self.grass_cards[0],
            (InstanceKind::GrassTuftTall, GrassRenderMode::AlphaCards) => &self.grass_cards[1],
        }
    }

    fn alpha_card_texture(&self) -> &AlphaCardTexture {
        &self.alpha_card
    }
}

/// One instance placed in cell-local coordinates (CON-11: no planet-radius floats).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CellInstance {
    /// Position relative to the cell's f64 origin, in world axes, metres.
    pub local_pos: [f32; 3],
    /// Uniform scale factor (> 0).
    pub scale: f32,
    /// Rotation around the local up axis, radians.
    pub yaw_rad: f32,
    /// World-space bounding sphere radius around `local_pos`, metres (`mesh.bound_r_m * scale`).
    pub bound_r_m: f32,
    /// Deterministic per-instance progressive-thinning rank in `[0.0, 1.0)`.
    pub rank_q: f32,
    pub kind: InstanceKind,
    /// Linear base colour tint.
    pub base_color: [f32; 3],
    /// Unit ground surface normal at the instance's base.
    pub ground_normal: [f32; 3],
}

/// A cell of instances sharing one f64 planet-fixed origin (CON-11).
#[derive(Clone, Debug)]
pub struct InstanceCell {
    pub origin: PlanetFixed,
    /// Orthonormal local tangent frame at `origin` (`east`, `north`, `up`).
    pub east: Vec3,
    pub north: Vec3,
    pub up: Vec3,
    pub instances: Vec<CellInstance>,
}

impl InstanceCell {
    /// Input instance counts per kind.
    pub fn kind_counts(&self) -> [u32; INSTANCE_KIND_COUNT] {
        let mut counts = [0u32; INSTANCE_KIND_COUNT];
        for inst in &self.instances {
            counts[inst.kind.index()] += 1;
        }
        counts
    }

    /// Exclusive prefix sums of input counts per kind: exact compacted slice base per kind in a buffer of length `instances.len()`.
    pub fn kind_bases(&self) -> [u32; INSTANCE_KIND_COUNT] {
        let counts = self.kind_counts();
        let mut bases = [0u32; INSTANCE_KIND_COUNT];
        let mut acc = 0u32;
        for k in 0..INSTANCE_KIND_COUNT {
            bases[k] = acc;
            acc += counts[k];
        }
        bases
    }
}

/// Camera-relative f32 frustum + progressive thinning parameters shared identically by CPU reference and GPU compute cull.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CullParamsF32 {
    /// `(cell_origin - camera.position)` computed in f64 and rounded once to f32 (CON-11).
    pub cell_rel_cam: [f32; 3],
    /// Four inward-pointing unit side-plane normals (left, right, bottom, top), rounded once from f64.
    pub planes: [[f32; 3]; 4],
    /// Progressive thinning start distance per kind, metres.
    pub fade_start_m: [f32; INSTANCE_KIND_COUNT],
    /// Progressive thinning end distance per kind, metres.
    pub fade_end_m: [f32; INSTANCE_KIND_COUNT],
}

impl CullParamsF32 {
    pub fn from_camera(
        cell_origin: PlanetFixed,
        camera: &Camera,
        fade_start_m: [f32; INSTANCE_KIND_COUNT],
        fade_end_m: [f32; INSTANCE_KIND_COUNT],
    ) -> Self {
        let d = cell_origin.0 - camera.position.0;
        let fr = camera.frustum();
        Self {
            cell_rel_cam: [d.x as f32, d.y as f32, d.z as f32],
            planes: fr.normals.map(|n| [n.x as f32, n.y as f32, n.z as f32]),
            fade_start_m,
            fade_end_m,
        }
    }
}

/// Smooth progressive distance thinning keep fraction in `[0.0, 1.0]` (IC3, REND-011).
/// Exact f32 operations mirroring the WGSL compute cull pass.
pub fn distance_keep_fraction(dist_m: f32, fade_start_m: f32, fade_end_m: f32) -> f32 {
    if dist_m <= fade_start_m {
        return 1.0;
    }
    if dist_m >= fade_end_m || fade_end_m <= fade_start_m {
        return 0.0;
    }
    let t = (dist_m - fade_start_m) / (fade_end_m - fade_start_m);
    1.0 - t * t * (3.0 - 2.0 * t)
}

/// Output of the CPU f32 frustum + progressive thinning reference cull (REND-008, REND-011).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CpuCullResult {
    /// Visible input instance indices per kind, in strictly ascending order.
    pub visible_by_kind: [Vec<u32>; INSTANCE_KIND_COUNT],
    /// Input indices that landed inside `CULL_PLANE_BAND` or `THIN_RANK_BAND`.
    pub boundary_indices: Vec<u32>,
    /// Indirect draw arguments per kind (`first_instance == 0`).
    pub indirect: [IndirectArgs; INSTANCE_KIND_COUNT],
}

impl CpuCullResult {
    pub fn total_visible(&self) -> usize {
        self.visible_by_kind.iter().map(Vec::len).sum()
    }
}

/// CPU f32 reference for GPU compute culling and progressive distance thinning (REND-008, REND-011).
pub fn cull_and_thin_cpu_f32(
    instances: &[CellInstance],
    params: &CullParamsF32,
    mesh_index_counts: [u32; INSTANCE_KIND_COUNT],
) -> CpuCullResult {
    let mut visible_by_kind: [Vec<u32>; INSTANCE_KIND_COUNT] = std::array::from_fn(|_| Vec::new());
    let mut boundary_indices = Vec::new();
    for (idx, inst) in instances.iter().enumerate() {
        let rx = params.cell_rel_cam[0] + inst.local_pos[0];
        let ry = params.cell_rel_cam[1] + inst.local_pos[1];
        let rz = params.cell_rel_cam[2] + inst.local_pos[2];
        let dist = (rx * rx + ry * ry + rz * rz).sqrt();

        let mut culled = false;
        let mut near_boundary = false;
        let plane_tol = CULL_PLANE_BAND * (1.0 + dist);
        for n in &params.planes {
            let signed = rx * n[0] + ry * n[1] + rz * n[2] + inst.bound_r_m;
            if signed.abs() <= plane_tol {
                near_boundary = true;
            }
            if signed < 0.0 {
                culled = true;
            }
        }

        let k = inst.kind.index();
        let keep = distance_keep_fraction(dist, params.fade_start_m[k], params.fade_end_m[k]);
        if (inst.rank_q - keep).abs() <= THIN_RANK_BAND {
            near_boundary = true;
        }
        if inst.rank_q >= keep {
            culled = true;
        }

        if near_boundary {
            boundary_indices.push(idx as u32);
        }
        if !culled {
            visible_by_kind[k].push(idx as u32);
        }
    }
    let indirect = std::array::from_fn(|k| IndirectArgs {
        index_count: mesh_index_counts[k],
        instance_count: visible_by_kind[k].len() as u32,
        first_index: 0,
        base_vertex: 0,
        first_instance: 0,
    });
    CpuCullResult { visible_by_kind, boundary_indices, indirect }
}

/// Separate instance-path counters (REND-095): kept distinct from TEST-252's terrain counters.
/// All fields are zero / `None` when instancing is off (default on every existing scene and viewer frame).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct InstancePathCounters {
    pub submitted_instances: u64,
    pub visible_instances: u64,
    pub culled_instances: u64,
    pub indirect_draws: u64,
    pub prepass_draws: u64,
    pub triangles_drawn: u64,
    pub overdraw_fragments: u64,
    pub covered_pixels: u64,
    pub gpu_cull_ms: Option<f64>,
    pub gpu_prepass_ms: Option<f64>,
    pub gpu_draw_ms: Option<f64>,
}

impl InstancePathCounters {
    pub fn is_zero(&self) -> bool {
        self.submitted_instances == 0
            && self.visible_instances == 0
            && self.culled_instances == 0
            && self.indirect_draws == 0
            && self.prepass_draws == 0
            && self.triangles_drawn == 0
            && self.overdraw_fragments == 0
            && self.covered_pixels == 0
            && self.gpu_cull_ms.is_none()
            && self.gpu_prepass_ms.is_none()
            && self.gpu_draw_ms.is_none()
    }
}

// ---- Synthetic bench scene builders ----

/// Orthonormal tangent frame `(east, north, up)` at a unit direction `up` on the sphere.
pub fn tangent_frame(up: Vec3) -> (Vec3, Vec3, Vec3) {
    let u = up.normalized();
    let pole = if u.z.abs() < 0.9 { Vec3::new(0.0, 0.0, 1.0) } else { Vec3::new(1.0, 0.0, 0.0) };
    let east = pole.cross(u).normalized();
    let north = u.cross(east).normalized();
    (east, north, u)
}

/// Surface point on a sphere of radius `radius_m` at `(lat_deg, lon_deg)`.
fn sphere_direction(lat_deg: f64, lon_deg: f64) -> Vec3 {
    let lat = lat_deg.to_radians();
    let lon = lon_deg.to_radians();
    let cl = libm::cos(lat);
    Vec3::new(cl * libm::cos(lon), cl * libm::sin(lon), libm::sin(lat)).normalized()
}

/// Deterministic uniform `[0, 1)` from `SplitMix64`.
fn next_unit_f32(rng: &mut SplitMix64) -> f32 {
    // 24 bits of mantissa -> exact f32 in [0, 1).
    ((rng.next_u64() >> 40) as f32) * (1.0 / 16_777_216.0)
}

/// Synthetic ground undulation for `instancing-bench`, metres above the cell tangent plane.
pub fn bench_ground_height(x: f64, y: f64) -> f64 {
    0.35 * libm::sin(x * 0.14 + 0.4) * libm::cos(y * 0.11 - 0.2) + 0.15 * libm::sin((x + y) * 0.29)
}

/// Build the synthetic `instancing-bench` cell on a sphere of radius `radius_m` (`lat 28°, lon 41°`) with a 1.8 m eye camera.
pub fn build_bench_cell(
    seed: u64,
    radius_m: f64,
    rocks: usize,
    grass: usize,
    patch_half_m: f32,
    aspect: f64,
    library: &dyn MeshLibrary,
) -> (InstanceCell, Camera) {
    let up = sphere_direction(28.0, 41.0);
    let (east, north, up) = tangent_frame(up);
    let origin = PlanetFixed(up * (radius_m + 120.0));
    let mut rng = SplitMix64(seed ^ 0x51A7_E020_1234_5678);
    let mut instances = Vec::with_capacity(rocks + grass);

    let place = |x: f64, y: f64, z_off: f64| -> [f32; 3] {
        let p = east * x + north * y + up * (bench_ground_height(x, y) + z_off);
        [p.x as f32, p.y as f32, p.z as f32]
    };

    let ground_n = |x: f64, y: f64| -> [f32; 3] {
        let eps = 0.25;
        let dx = (bench_ground_height(x + eps, y) - bench_ground_height(x - eps, y)) / (2.0 * eps);
        let dy = (bench_ground_height(x, y + eps) - bench_ground_height(x, y - eps)) / (2.0 * eps);
        let n = (up - east * dx - north * dy).normalized();
        [n.x as f32, n.y as f32, n.z as f32]
    };

    let span = f64::from(patch_half_m);
    for i in 0..rocks {
        let x = (f64::from(next_unit_f32(&mut rng)) * 2.0 - 1.0) * span;
        let y = f64::from(next_unit_f32(&mut rng)) * (span * 1.6) - 2.0;
        let kind = if i % 2 == 0 { InstanceKind::RockAngular } else { InstanceKind::RockCobble };
        let scale = 0.35 + 0.85 * next_unit_f32(&mut rng);
        let yaw_rad = next_unit_f32(&mut rng) * core::f32::consts::TAU;
        let rank_q = next_unit_f32(&mut rng);
        let shade = 0.26 + 0.14 * next_unit_f32(&mut rng);
        let warm = 0.94 + 0.12 * next_unit_f32(&mut rng);
        let mesh = library.mesh(kind, GrassRenderMode::Geometry);
        instances.push(CellInstance {
            local_pos: place(x, y, -0.04 * f64::from(scale)),
            scale,
            yaw_rad,
            bound_r_m: mesh.bound_r_m * scale,
            rank_q,
            kind,
            base_color: [shade * warm, shade, shade * 0.92],
            ground_normal: ground_n(x, y),
        });
    }

    // Grass concentrated densely in the near-to-mid foreground (1 m .. 48 m) to stress overdraw and thinning.
    for i in 0..grass {
        let x = (f64::from(next_unit_f32(&mut rng)) * 2.0 - 1.0) * (span * 0.85);
        // Bias toward near-mid distance so 1.8 m eye sees dense overlapping blades.
        let u = f64::from(next_unit_f32(&mut rng));
        let y = 1.2 + u * u * (span * 1.4);
        let kind = if i % 3 == 0 { InstanceKind::GrassTuftTall } else { InstanceKind::GrassTuftShort };
        let scale = 0.75 + 0.55 * next_unit_f32(&mut rng);
        let yaw_rad = next_unit_f32(&mut rng) * core::f32::consts::TAU;
        let rank_q = next_unit_f32(&mut rng);
        let g = 0.18 + 0.14 * next_unit_f32(&mut rng);
        let r = g * (0.48 + 0.18 * next_unit_f32(&mut rng));
        let b = g * (0.20 + 0.10 * next_unit_f32(&mut rng));
        let mesh_g = library.mesh(kind, GrassRenderMode::Geometry);
        let mesh_c = library.mesh(kind, GrassRenderMode::AlphaCards);
        let bound_r_m = mesh_g.bound_r_m.max(mesh_c.bound_r_m) * scale;
        instances.push(CellInstance {
            local_pos: place(x, y, -0.02),
            scale,
            yaw_rad,
            bound_r_m,
            rank_q,
            kind,
            base_color: [r, g, b],
            ground_normal: ground_n(x, y),
        });
    }

    let cam_pos = PlanetFixed(origin.0 + north * (-3.5) + up * (bench_ground_height(0.0, -3.5) + 1.8));
    let pitch = 11.0_f64.to_radians();
    let forward = (north * libm::cos(pitch) - up * libm::sin(pitch)).normalized();
    let camera = Camera { position: cam_pos, forward, up, fov_y_rad: 58.0_f64.to_radians(), aspect, near_m: 0.15 };

    (InstanceCell { origin, east, north, up, instances }, camera)
}

/// Build the IC8 backlit dense-grass scene: 1.0 m eye looking north into a 2-degree backlit sun.
/// Returns `(cell, camera, backlit_sun_dir)`.
pub fn build_ic8_backlit_cell(
    seed: u64,
    radius_m: f64,
    grass: usize,
    rocks: usize,
    aspect: f64,
    library: &dyn MeshLibrary,
) -> (InstanceCell, Camera, Vec3) {
    let up = sphere_direction(28.0, 41.0);
    let (east, north, up) = tangent_frame(up);
    let origin = PlanetFixed(up * (radius_m + 120.0));
    let mut rng = SplitMix64(seed ^ 0x1C8B_AC41_7000_0001);
    let mut instances = Vec::with_capacity(grass + rocks);

    let place = |x: f64, y: f64, z_off: f64| -> [f32; 3] {
        let p = east * x + north * y + up * (bench_ground_height(x, y) + z_off);
        [p.x as f32, p.y as f32, p.z as f32]
    };
    let ground_n = |x: f64, y: f64| -> [f32; 3] {
        let eps = 0.25;
        let dx = (bench_ground_height(x + eps, y) - bench_ground_height(x - eps, y)) / (2.0 * eps);
        let dy = (bench_ground_height(x, y + eps) - bench_ground_height(x, y - eps)) / (2.0 * eps);
        let n = (up - east * dx - north * dy).normalized();
        [n.x as f32, n.y as f32, n.z as f32]
    };

    for i in 0..grass {
        let x = (f64::from(next_unit_f32(&mut rng)) * 2.0 - 1.0) * 6.5;
        let y = 1.4 + f64::from(next_unit_f32(&mut rng)) * 14.0;
        let kind = if i % 2 == 0 { InstanceKind::GrassTuftTall } else { InstanceKind::GrassTuftShort };
        let scale = 0.90 + 0.45 * next_unit_f32(&mut rng);
        let yaw_rad = next_unit_f32(&mut rng) * core::f32::consts::TAU;
        let rank_q = next_unit_f32(&mut rng);
        let mesh_g = library.mesh(kind, GrassRenderMode::Geometry);
        let mesh_c = library.mesh(kind, GrassRenderMode::AlphaCards);
        instances.push(CellInstance {
            local_pos: place(x, y, -0.02),
            scale,
            yaw_rad,
            bound_r_m: mesh_g.bound_r_m.max(mesh_c.bound_r_m) * scale,
            rank_q,
            kind,
            base_color: [0.11, 0.24, 0.06],
            ground_normal: ground_n(x, y),
        });
    }

    for i in 0..rocks {
        let x = -4.0 + 8.0 * (i as f64 / rocks.max(1) as f64);
        let y = 4.5 + f64::from(next_unit_f32(&mut rng)) * 6.0;
        let kind = if i % 2 == 0 { InstanceKind::RockAngular } else { InstanceKind::RockCobble };
        let scale = 0.55;
        let mesh = library.mesh(kind, GrassRenderMode::Geometry);
        instances.push(CellInstance {
            local_pos: place(x, y, -0.04 * f64::from(scale)),
            scale,
            yaw_rad: next_unit_f32(&mut rng) * core::f32::consts::TAU,
            bound_r_m: mesh.bound_r_m * scale,
            rank_q: next_unit_f32(&mut rng),
            kind,
            base_color: [0.30, 0.29, 0.27],
            ground_normal: ground_n(x, y),
        });
    }

    let cam_pos = PlanetFixed(origin.0 + north * (-0.8) + up * (bench_ground_height(0.0, -0.8) + 0.85));
    let pitch = 8.0_f64.to_radians();
    let forward = (north * libm::cos(pitch) - up * libm::sin(pitch)).normalized();
    let camera = Camera { position: cam_pos, forward, up, fov_y_rad: 52.0_f64.to_radians(), aspect, near_m: 0.10 };
    // Sun directly behind the grass bed at 2 degrees elevation above the horizon.
    let elev = 2.0_f64.to_radians();
    let sun_dir = (north * libm::cos(elev) + up * libm::sin(elev)).normalized();

    (InstanceCell { origin, east, north, up, instances }, camera, sun_dir)
}

/// Build two neighbouring cells sharing the `east = 0` border for the IC3 shared-border thinning oracle.
/// Placement and `rank_q` are derived purely from global grid coordinates `(gx, gy)` so neither depends on which cell owns the point.
pub fn build_border_pair_cells(
    seed: u64,
    radius_m: f64,
    cell_width_m: f32,
    grid_n: usize,
    library: &dyn MeshLibrary,
) -> (InstanceCell, InstanceCell) {
    let up = sphere_direction(28.0, 41.0);
    let (east, north, up) = tangent_frame(up);
    let center = up * (radius_m + 100.0);
    let w = f64::from(cell_width_m);
    let origin_a = PlanetFixed(center - east * (0.5 * w));
    let origin_b = PlanetFixed(center + east * (0.5 * w));
    let mesh = library.mesh(InstanceKind::GrassTuftShort, GrassRenderMode::Geometry);

    let make_cell = |origin: PlanetFixed, x_offset: f64, gx_base: i64| -> InstanceCell {
        let mut instances = Vec::with_capacity(grid_n * grid_n);
        let step = w / grid_n as f64;
        for gy in 0..grid_n {
            for gx_local in 0..grid_n {
                let gx = gx_base + gx_local as i64;
                let key = seed ^ (gx as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (gy as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9);
                let mut rng = SplitMix64(key);
                let jx = (f64::from(next_unit_f32(&mut rng)) - 0.5) * step * 0.9;
                let jy = (f64::from(next_unit_f32(&mut rng)) - 0.5) * step * 0.9;
                let rank_q = next_unit_f32(&mut rng);
                let x = -0.5 * w + (gx_local as f64 + 0.5) * step + jx;
                let y = -0.5 * w + (gy as f64 + 0.5) * step + jy;
                let _ = x_offset;
                let p = east * x + north * y;
                instances.push(CellInstance {
                    local_pos: [p.x as f32, p.y as f32, p.z as f32],
                    scale: 1.0,
                    yaw_rad: next_unit_f32(&mut rng) * core::f32::consts::TAU,
                    bound_r_m: mesh.bound_r_m,
                    rank_q,
                    kind: InstanceKind::GrassTuftShort,
                    base_color: [0.12, 0.25, 0.07],
                    ground_normal: [up.x as f32, up.y as f32, up.z as f32],
                });
            }
        }
        InstanceCell { origin, east, north, up, instances }
    };

    (make_cell(origin_a, -0.5 * w, 0), make_cell(origin_b, 0.5 * w, grid_n as i64))
}

// ---- Procedural mesh & alpha-card generators (pure libm, CON-14) ----

fn v3_add(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn v3_sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn v3_cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn v3_len(a: [f32; 3]) -> f32 {
    libm::sqrtf(a[0] * a[0] + a[1] * a[1] + a[2] * a[2])
}

fn v3_norm(a: [f32; 3]) -> [f32; 3] {
    let l = v3_len(a);
    if l > 1e-12 {
        [a[0] / l, a[1] / l, a[2] / l]
    } else {
        [0.0, 1.0, 0.0]
    }
}

fn build_rock_mesh(kind: InstanceKind, seed: u64, angular: bool) -> InstanceMesh {
    // Start from unit octahedron with right-handed outward CCW winding ((b - a) x (c - a) points outward),
    // subdivide twice -> 128 outward-wound triangles.
    let mut tris: Vec<[[f32; 3]; 3]> = vec![
        [[0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]],
        [[0.0, 1.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
        [[0.0, 1.0, 0.0], [0.0, 0.0, -1.0], [-1.0, 0.0, 0.0]],
        [[0.0, 1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, -1.0]],
        [[0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
        [[0.0, -1.0, 0.0], [0.0, 0.0, 1.0], [-1.0, 0.0, 0.0]],
        [[0.0, -1.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 0.0, -1.0]],
        [[0.0, -1.0, 0.0], [0.0, 0.0, -1.0], [1.0, 0.0, 0.0]],
    ];
    for _ in 0..2 {
        let mut next = Vec::with_capacity(tris.len() * 4);
        for [a, b, c] in tris {
            let ab = v3_norm(v3_add(a, b));
            let bc = v3_norm(v3_add(b, c));
            let ca = v3_norm(v3_add(c, a));
            next.push([a, ab, ca]);
            next.push([ab, b, bc]);
            next.push([ca, bc, c]);
            next.push([ab, bc, ca]);
        }
        tris = next;
    }

    let mut rng = SplitMix64(seed);
    let mut freqs = [[0.0f32; 4]; 5];
    for f in &mut freqs {
        f[0] = (next_unit_f32(&mut rng) * 2.0 - 1.0) * 2.8;
        f[1] = (next_unit_f32(&mut rng) * 2.0 - 1.0) * 2.8;
        f[2] = (next_unit_f32(&mut rng) * 2.0 - 1.0) * 2.8;
        f[3] = next_unit_f32(&mut rng) * core::f32::consts::TAU;
    }

    let displace = |dir: [f32; 3]| -> [f32; 3] {
        let mut r = if angular { 0.56f32 } else { 0.52f32 };
        for (i, f) in freqs.iter().enumerate() {
            let amp = if angular { 0.085 / (1.0 + 0.35 * i as f32) } else { 0.045 / (1.0 + 0.4 * i as f32) };
            let phase = dir[0] * f[0] + dir[1] * f[1] + dir[2] * f[2] + f[3];
            let s = libm::sinf(phase);
            r += amp * if angular { s.abs() * 2.0 - 1.0 } else { s };
        }
        let sx = if angular { 1.15 } else { 1.25 };
        let sy = if angular { 0.82 } else { 0.65 };
        let sz = if angular { 0.95 } else { 1.08 };
        // Seat base below y = 0 (embed skirt) while crest sits above ground.
        let y_shift = if angular { 0.28 } else { 0.20 };
        [dir[0] * r * sx, dir[1] * r * sy + y_shift, dir[2] * r * sz]
    };

    let mut vertices = Vec::with_capacity(tris.len() * 3);
    let mut indices = Vec::with_capacity(tris.len() * 3);
    let mut max_r = 0.0f32;

    for [da, db, dc] in tris {
        let pa = displace(da);
        let pb = displace(db);
        let pc = displace(dc);
        let face_n = v3_norm(v3_cross(v3_sub(pb, pa), v3_sub(pc, pa)));
        let base = vertices.len() as u32;
        for (d, p) in [(da, pa), (db, pb), (dc, pc)] {
            let n = if angular { face_n } else { v3_norm(v3_add(face_n, d)) };
            let tip = ((p[1] + 0.15) / 0.95).clamp(0.0, 1.0);
            max_r = max_r.max(v3_len(p));
            vertices.push(InstanceVertex { pos: p, normal: n, uv: [0.5 + 0.5 * d[0], 0.5 + 0.5 * d[2]], tip_factor: tip, _pad: 0.0 });
        }
        indices.extend_from_slice(&[base, base + 1, base + 2]);
    }

    InstanceMesh { kind, vertices, indices, bound_r_m: max_r * 1.02, alpha_tested: false }
}

fn build_grass_geom_mesh(
    kind: InstanceKind,
    seed: u64,
    blades: usize,
    segments: usize,
    height_m: f32,
    base_width_m: f32,
    spread_m: f32,
) -> InstanceMesh {
    let mut rng = SplitMix64(seed);
    let mut vertices = Vec::with_capacity(blades * (segments + 1) * 2);
    let mut indices = Vec::with_capacity(blades * segments * 6);
    let mut max_r = 0.0f32;

    for b in 0..blades {
        let angle = (b as f32 / blades as f32) * core::f32::consts::TAU + (next_unit_f32(&mut rng) - 0.5) * 0.45;
        let radial = spread_m * (0.25 + 0.75 * next_unit_f32(&mut rng));
        let bx = libm::cosf(angle) * radial;
        let bz = libm::sinf(angle) * radial;
        let lean_dir_x = libm::cosf(angle);
        let lean_dir_z = libm::sinf(angle);
        let side_x = -lean_dir_z;
        let side_z = lean_dir_x;
        let h_scale = 0.78 + 0.44 * next_unit_f32(&mut rng);
        let blade_h = height_m * h_scale;
        let lean = blade_h * (0.28 + 0.35 * next_unit_f32(&mut rng));
        let base_v = vertices.len() as u32;

        for s in 0..=segments {
            let t = s as f32 / segments as f32;
            let width = base_width_m * (1.0 - 0.85 * t);
            // Parabolic blade bend; base starts at -0.04 m embed skirt.
            let cx = bx + lean_dir_x * lean * t * t;
            let cy = -0.04 + (blade_h + 0.04) * (t - 0.14 * t * t * t);
            let cz = bz + lean_dir_z * lean * t * t;
            // Tangent along blade -> normal tilts smoothly outward/upward.
            let tx = lean_dir_x * (2.0 * lean * t);
            let ty = (blade_h + 0.04) * (1.0 - 0.42 * t * t);
            let tz = lean_dir_z * (2.0 * lean * t);
            let n = v3_norm(v3_cross([side_x, 0.0, side_z], [tx, ty, tz]));
            for sign in [-0.5f32, 0.5f32] {
                let p = [cx + side_x * width * sign, cy, cz + side_z * width * sign];
                max_r = max_r.max(v3_len(p));
                vertices.push(InstanceVertex { pos: p, normal: n, uv: [if sign < 0.0 { 0.0 } else { 1.0 }, t], tip_factor: t, _pad: 0.0 });
            }
        }
        for s in 0..segments {
            let row0 = base_v + (s as u32) * 2;
            let row1 = row0 + 2;
            indices.extend_from_slice(&[row0, row0 + 1, row1, row0 + 1, row1 + 1, row1]);
        }
    }

    InstanceMesh { kind, vertices, indices, bound_r_m: max_r * 1.02, alpha_tested: false }
}

fn build_grass_card_mesh(kind: InstanceKind, width_m: f32, height_m: f32) -> InstanceMesh {
    // Three crossed vertical quads at 0, 60, 120 degrees (6 triangles per tuft).
    let mut vertices = Vec::with_capacity(12);
    let mut indices = Vec::with_capacity(18);
    let half_w = 0.5 * width_m;
    let y0 = -0.04f32;
    let y1 = height_m;
    let mut max_r = 0.0f32;

    for k in 0..3 {
        let ang = (k as f32) * (core::f32::consts::PI / 3.0);
        let dx = libm::cosf(ang) * half_w;
        let dz = libm::sinf(ang) * half_w;
        let nx = -libm::sinf(ang);
        let nz = libm::cosf(ang);
        let n = v3_norm([nx * 0.45, 0.89, nz * 0.45]);
        let base = vertices.len() as u32;
        let corners = [
            ([-dx, y0, -dz], [0.0, 1.0], 0.0),
            ([dx, y0, dz], [1.0, 1.0], 0.0),
            ([dx, y1, dz], [1.0, 0.0], 1.0),
            ([-dx, y1, -dz], [0.0, 0.0], 1.0),
        ];
        for (pos, uv, tip) in corners {
            max_r = max_r.max(v3_len(pos));
            vertices.push(InstanceVertex { pos, normal: n, uv, tip_factor: tip, _pad: 0.0 });
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }

    InstanceMesh { kind, vertices, indices, bound_r_m: max_r * 1.02, alpha_tested: true }
}

/// Deterministic procedural 64x64 grass tuft silhouette alpha mask (Q3, zero external assets).
fn build_alpha_card_texture(size: u32) -> AlphaCardTexture {
    let mut rgba = vec![0u8; (size * size * 4) as usize];
    // 7 curved blades rooted near the bottom (v = 1) rising toward the top (v = 0).
    let blades: [(f32, f32, f32, f32); 7] = [
        (0.18, -0.14, 0.72, 0.065),
        (0.30, -0.09, 0.86, 0.068),
        (0.41, -0.04, 0.94, 0.072),
        (0.50, 0.01, 0.98, 0.075),
        (0.60, 0.06, 0.92, 0.070),
        (0.71, 0.11, 0.84, 0.066),
        (0.83, 0.16, 0.70, 0.062),
    ];
    for py in 0..size {
        // h = 0 at base (py = size - 1), h = 1 at top (py = 0).
        let h = 1.0 - (py as f32 + 0.5) / size as f32;
        for px in 0..size {
            let u = (px as f32 + 0.5) / size as f32;
            let mut inside = false;
            for &(x0, lean, max_h, half_w0) in &blades {
                if h > max_h {
                    continue;
                }
                let t = (h / max_h).clamp(0.0, 1.0);
                let cx = x0 + lean * t * t;
                let half_w = half_w0 * (1.0 - 0.85 * t);
                if (u - cx).abs() <= half_w {
                    inside = true;
                    break;
                }
            }
            let idx = ((py * size + px) * 4) as usize;
            let shade = (165.0 + 80.0 * h) as u8;
            rgba[idx] = (f32::from(shade) * 0.78) as u8;
            rgba[idx + 1] = shade;
            rgba[idx + 2] = (f32::from(shade) * 0.55) as u8;
            rgba[idx + 3] = if inside { 255 } else { 0 };
        }
    }
    AlphaCardTexture { width: size, height: size, rgba }
}
