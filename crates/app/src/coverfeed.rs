//! The cover feed (S-Instancing-2 X2, REND-096): X1's `place(cell)` cells of the world around the camera, built within a per-plan budget, uploaded to the
//! renderer through its inbox and named in the plan's cover part. Off unless `--cover on`.
//!
//! Placement stays the CPU field of ADR 0145 (CON-28): the cells are built from the same world reads the surface material uses, never from a tile, and a cell's
//! key folds the table, the surface material table, the body's radius and the field's revision, so an edit re-keys the cells it touches (ADR 0145 point 7).
//! Builds and uploads rank below terrain (BUDG-004, STRM-006): a plan builds at most `builds_per_plan` cells, the nearest first, and draws the cells that
//! are ready. Distribution stays neutral (P2 is not merged).

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use planet_core::hash::hash_u64s;
use planet_core::{PlanetFixed, TileId, Vec3};
use planet_frame::cover::{cover_cell_key, CoverDraw, CoverPlan};
use planet_frame::instances::{
    tangent_frame, CellInstance, GrassRenderMode, InstanceCell, InstanceKind, MeshLibrary, ProceduralMeshLibrary, INSTANCE_KIND_COUNT,
};
use planet_frame::Camera;
use planet_generators::cover::place::{cell_spherical_area_m2, placement_identity_words, tier_level};
use planet_generators::cover::{place, CoverClass, CoverKindTable, CoverParams, Tier};
use planet_render::cover::CoverInbox;

use crate::framestep::LitSources;

/// The seed of the placement (the table's own; a world's seed enters with the schema step).
const COVER_SEED: u64 = 0x636f_7665_725f_7832;

/// What the feed does per plan, and how long a cell stays resident unused.
#[derive(Clone, Debug)]
pub(crate) struct CoverFeedConfig {
    /// Cells built per plan, nearest first (`None`: every missing cell, for a still that waits for none).
    pub builds_per_plan: Option<usize>,
    /// Time to build in one plan, milliseconds: once the cells built in a plan took this long no more start (`None`: no bound, a still).
    pub build_ms_per_plan: Option<f64>,
    /// Distance thinning per instance kind: the keep fraction falls from 1 at the start to 0 at the end (ADR 0145 point 9).
    pub fade_start_m: [f32; INSTANCE_KIND_COUNT],
    pub fade_end_m: [f32; INSTANCE_KIND_COUNT],
    /// Resident cells at most; the least recently used go first.
    pub max_cells: usize,
}

impl Default for CoverFeedConfig {
    fn default() -> Self {
        Self {
            builds_per_plan: Some(1),
            build_ms_per_plan: Some(8.0),
            fade_start_m: [250.0, 150.0, 25.0, 25.0],
            fade_end_m: [400.0, 250.0, 45.0, 45.0],
            max_cells: 600,
        }
    }
}

/// What the feed did, for the counts of the gate (REND-096): never a gate itself.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct CoverFeedStats {
    pub plans: u64,
    pub cells_built: u64,
    pub instances_built: u64,
    pub cells_evicted: u64,
    /// Cells the last plan needed that were not built yet (the budget), and the build time of the cells of the last plan.
    pub waiting: u32,
    pub last_build_ms: f64,
    /// The time the cells took to build, summed and the longest one, milliseconds (REND-096: recorded, never a gate).
    pub build_ms_total: f64,
    pub build_ms_max: f64,
    pub cells_drawn: u32,
}

struct Resident {
    count: u32,
    origin: PlanetFixed,
    last_used: u64,
}

pub(crate) struct CoverFeed {
    cfg: CoverFeedConfig,
    inbox: CoverInbox,
    table: CoverKindTable,
    /// The mesh each cover kind is drawn with.
    mesh_of: BTreeMap<u16, InstanceKind>,
    /// Per instance kind: the footprint radius of the mesh at scale 1 and its bound, metres.
    mesh_radius_m: [f32; INSTANCE_KIND_COUNT],
    mesh_bound_m: [f32; INSTANCE_KIND_COUNT],
    resident: HashMap<u64, Resident>,
    stats: CoverFeedStats,
    /// Keep the bases of the built cells for the base-gap measurement (stills).
    keep_samples: bool,
    samples: HashMap<u64, Arc<Vec<GapSample>>>,
    /// The ground height at a cell's centre by cell id, for the revision `ground_revision` (the field is read once per cell, not per plan).
    ground_cache: std::cell::RefCell<HashMap<u64, f64>>,
    ground_revision: u64,
}

/// The identity a placement cell's key folds (ADR 0145 point 7): the placement's key words (the kind table's hash among them), the surface material hash and the field's revision.
pub(crate) fn cell_identity(params: CoverParams<'_>, tier: Tier, mat_hash: u64, revision: u64) -> u64 {
    let words = placement_identity_words(params, tier);
    hash_u64s(0x636f_6964, &[hash_u64s(0x636f_6977, &words), mat_hash, revision])
}

impl CoverFeed {
    pub fn new(cfg: CoverFeedConfig, inbox: CoverInbox) -> Self {
        let library = ProceduralMeshLibrary::build();
        let mut mesh_radius_m = [0.0f32; INSTANCE_KIND_COUNT];
        let mut mesh_bound_m = [0.0f32; INSTANCE_KIND_COUNT];
        for k in InstanceKind::ALL {
            let m = library.mesh(k, GrassRenderMode::Geometry);
            // The footprint is the horizontal reach of the mesh's base (the lowest quarter of its height), not the tip of a bent blade.
            let top = m.vertices.iter().map(|v| v.pos[1]).fold(0.0f32, f32::max);
            mesh_radius_m[k.index()] = m
                .vertices
                .iter()
                .filter(|v| v.pos[1] <= 0.25 * top.max(1e-3))
                .map(|v| libm::sqrtf(v.pos[0] * v.pos[0] + v.pos[2] * v.pos[2]))
                .fold(0.05f32, f32::max);
            mesh_bound_m[k.index()] = m.bound_r_m;
        }
        let mesh_of = BTreeMap::from([(1, InstanceKind::RockAngular), (2, InstanceKind::RockCobble), (3, InstanceKind::GrassTuftShort)]);
        Self {
            cfg,
            inbox,
            table: CoverKindTable::earth(),
            mesh_of,
            mesh_radius_m,
            mesh_bound_m,
            resident: HashMap::new(),
            stats: CoverFeedStats::default(),
            keep_samples: false,
            samples: HashMap::new(),
            ground_cache: Default::default(),
            ground_revision: 0,
        }
    }

    pub fn stats(&self) -> CoverFeedStats {
        self.stats
    }

    /// The range in metres at which a tier's instances are all thinned away.
    fn tier_range_m(&self, tier: Tier) -> f64 {
        self.table
            .kinds_of(tier)
            .iter()
            .filter_map(|k| self.mesh_of.get(&k.id))
            .map(|m| f64::from(self.cfg.fade_end_m[m.index()]))
            .fold(0.0, f64::max)
    }

    /// The placement cells of `tier` within `range_m` of the camera, nearest first.
    fn cells_near(&self, radius_m: f64, ground_at: &dyn Fn(Vec3) -> f64, tier: Tier, cam: Vec3, range_m: f64) -> Vec<(TileId, f64)> {
        let level = tier_level(radius_m, tier);
        let base = TileId::from_direction(&planet_core::cube::TangentWarp, cam.normalized(), level);
        let edge = libm::sqrt(cell_spherical_area_m2(base, radius_m));
        // A cell's centre within the range plus its half diagonal; the rings reach that far (a cell of the cube's corner is the smallest, so the count is generous).
        let reach = range_m + edge;
        let rings = (reach / (0.6 * edge)).ceil() as usize + 1;
        let mut seen = std::collections::BTreeSet::from([base.raw()]);
        let mut frontier = vec![base];
        let mut out = Vec::new();
        for _ in 0..=rings {
            let mut next = Vec::new();
            for c in frontier {
                let cd = c.center_direction(&planet_core::cube::TangentWarp);
                // A cell's ground is its own (the field at its centre, kept per revision), not the ground under the camera; a cell is kept by its distance to it.
                let ground = *self.ground_cache.borrow_mut().entry(c.raw()).or_insert_with(|| ground_at(cd));
                let centre = cd * (radius_m + ground);
                let d = (centre - cam).length();
                if d <= reach {
                    out.push((c, d));
                }
                // The rings grow whatever the cell's height: the horizontal reach is what bounds them.
                for n in c.neighbors8() {
                    if seen.insert(n.raw()) {
                        next.push(n);
                    }
                }
            }
            frontier = next;
            if frontier.is_empty() {
                break;
            }
        }
        out.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.raw().cmp(&b.0.raw())));
        out
    }

    /// The instance cell of a placed cell: the placed instances in the cell's own tangent frame at its anchor, each with its mesh, scale from the kind's footprint
    /// and a base colour (CON-11: positions are the f32 offsets from the f64 anchor).
    fn instance_cell(&self, placed: &place::PlacedCell) -> InstanceCell {
        let origin = placed.anchor_m;
        let (east, north, up) = tangent_frame(origin.normalized());
        let instances = placed
            .instances
            .iter()
            .filter_map(|p| {
                let kind = *self.mesh_of.get(&p.kind_id)?;
                let k = kind.index();
                let scale = (p.footprint_m as f32 / self.mesh_radius_m[k]).max(0.05);
                // A small deterministic variation of the base colour from the instance's own bits (no table row for colour until the kind table has one).
                let h = hash_u64s(0x636f_6c72, &[p.dir.x.to_bits(), p.dir.y.to_bits(), p.dir.z.to_bits()]);
                let v = 0.85 + 0.30 * ((h >> 40) as f32 / 16_777_216.0);
                let base = match kind {
                    InstanceKind::RockAngular => [0.30, 0.28, 0.26],
                    InstanceKind::RockCobble => [0.36, 0.33, 0.29],
                    InstanceKind::GrassTuftShort | InstanceKind::GrassTuftTall => [0.14, 0.26, 0.07],
                };
                Some(CellInstance {
                    local_pos: p.cell_local_offset_m,
                    scale,
                    yaw_rad: p.yaw_rad,
                    bound_r_m: self.mesh_bound_m[k] * scale,
                    rank_q: p.thin_rank as f32,
                    kind,
                    base_color: [base[0] * v, base[1] * v, base[2] * v],
                    ground_normal: [p.normal.x as f32, p.normal.y as f32, p.normal.z as f32],
                })
            })
            .collect();
        InstanceCell { origin: PlanetFixed(origin), east, north, up, instances }
    }

    /// The cover part of the frame at `camera` (ADR 0145 point 11): the resident cells to draw, after building up to the budget of the missing ones nearest first.
    pub fn plan(&mut self, src: &LitSources<'_>, camera: &Camera) -> Result<CoverPlan, String> {
        self.stats.plans += 1;
        let plan_no = self.stats.plans;
        let revision = src.field.item_revision();
        if self.ground_revision != revision {
            self.ground_cache.borrow_mut().clear();
            self.ground_revision = revision;
        }
        let started = std::time::Instant::now();
        let cam = camera.position.0;
        let result = src.world.with_cover_inputs(src.field, |inputs, materials, cover, radius| -> Result<Vec<CoverDraw>, String> {
            // The body's own kind table (WDEF-024): a body without one places nothing.
            if self.table != *cover {
                self.table = cover.clone();
            }
            let params = CoverParams { radius_m: radius, seed: COVER_SEED, materials, table: &self.table };
            let mat_hash = hash_u64s(0x6d61_7473, &materials.words());
            let mut budget = self.cfg.builds_per_plan.unwrap_or(usize::MAX);
            let mut draws = Vec::new();
            let mut waiting = 0u32;
            // Every tier's cells in one list, the nearest first (the builds go to the cells nearest the camera, whatever their class).
            let mut needed: Vec<(f64, Tier, TileId, u64)> = Vec::new();
            for tier in self.table.tiers() {
                let identity = cell_identity(params, tier, mat_hash, revision);
                for (cell, d) in self.cells_near(radius, &|d| src.field.height(d), tier, cam, self.tier_range_m(tier)) {
                    needed.push((d, tier, cell, cover_cell_key(cell.raw(), identity)));
                }
            }
            needed.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)).then(a.2.raw().cmp(&b.2.raw())));
            let mut built_ms = 0.0f64;
            for (_, tier, cell, key) in needed {
                if let Some(r) = self.resident.get_mut(&key) {
                    r.last_used = plan_no;
                    draws.push(CoverDraw { key, origin: r.origin, count: r.count });
                    continue;
                }
                // The builds rank below the frame (BUDG-004): a count and a time per plan; the first build of a plan always goes, so the field fills.
                let over_time = self.cfg.build_ms_per_plan.is_some_and(|ms| built_ms >= ms);
                if budget == 0 || over_time {
                    waiting += 1;
                    continue;
                }
                budget -= 1;
                let cell_started = std::time::Instant::now();
                let placed = place::place(inputs, params, cell, tier)?;
                let built = self.instance_cell(&placed);
                if self.keep_samples {
                    let samples: Vec<GapSample> = placed
                        .instances
                        .iter()
                        .filter(|p| self.mesh_of.contains_key(&p.kind_id))
                        .map(|p| GapSample { dir: p.dir, rock: p.tier.class == CoverClass::Rock, h_auth_m: p.height_m })
                        .collect();
                    self.samples.insert(key, Arc::new(samples));
                }
                let count = built.instances.len() as u32;
                let origin = built.origin;
                let ms = cell_started.elapsed().as_secs_f64() * 1000.0;
                built_ms += ms;
                self.stats.cells_built += 1;
                self.stats.instances_built += u64::from(count);
                self.stats.build_ms_total += ms;
                self.stats.build_ms_max = self.stats.build_ms_max.max(ms);
                self.inbox.upload(key, Arc::new(built));
                self.resident.insert(key, Resident { count, origin, last_used: plan_no });
                draws.push(CoverDraw { key, origin, count });
            }
            self.stats.waiting = waiting;
            Ok(draws)
        });
        let mut draws = result.ok_or("the world cannot give the cover placement reads")??;
        self.stats.last_build_ms = started.elapsed().as_secs_f64() * 1000.0;
        // The least recently used cells beyond the bound go.
        if self.resident.len() > self.cfg.max_cells {
            let mut by_age: Vec<(u64, u64)> = self.resident.iter().map(|(k, r)| (r.last_used, *k)).collect();
            by_age.sort_unstable();
            for (_, key) in by_age.into_iter().take(self.resident.len() - self.cfg.max_cells) {
                self.resident.remove(&key);
                self.samples.remove(&key);
                self.inbox.evict(key);
                self.stats.cells_evicted += 1;
                draws.retain(|d| d.key != key);
            }
        }
        draws.sort_by_key(|d| d.key);
        self.stats.cells_drawn = draws.len() as u32;
        let inv_pi = (1.0 / core::f64::consts::PI) as f32;
        Ok(CoverPlan {
            draws,
            grass_mode: GrassRenderMode::Geometry,
            // The terrain's own diffuse term for a sun of one unit: albedo * cos / pi (`terrain_radiance`); the sky's part is a constant until the cover reads the atmosphere's ambient.
            sun_rgb: [inv_pi, inv_pi, inv_pi],
            sky_rgb: [0.040, 0.055, 0.085],
            fade_start_m: self.cfg.fade_start_m,
            fade_end_m: self.cfg.fade_end_m,
        })
    }
}

/// One instance's base for the base-gap measurement: where it stands and the authoritative height it was placed at.
#[derive(Clone, Copy, Debug)]
pub(crate) struct GapSample {
    pub dir: Vec3,
    pub rock: bool,
    pub h_auth_m: f64,
}

/// The base gap of one class on one drawn level (IC5): `abs(h_auth - h_drawn)` in metres, `h_drawn` the height of the drawn mesh at the instance with the
/// vertex stage's morph.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct GapRow {
    pub class: &'static str,
    pub level: u8,
    pub n: usize,
    pub p50_m: f64,
    pub p95_m: f64,
    pub max_m: f64,
}

/// The height of the surface the vertex stage draws for `node` at `d`: the three vertices of the grid triangle under `d` (the renderer's triangulation), each at
/// its own morph to the parent grid by its distance from the camera, interpolated barycentrically. The stitch and cap masks of a node are not applied (an edge
/// of a node next to a capped leaf is a mask the plan carries per node).
pub(crate) fn drawn_height_m(tile: &planet_generators::compact::CompactTile, node: &planet_frame::terrain::TerrainDraw, d: Vec3) -> f64 {
    let (_, fs, ft) = planet_core::cube::direction_to_face(&planet_core::cube::TangentWarp, d);
    let (s0, s1, t0, t1) = tile.id.bounds();
    let (u, v) = (((fs - s0) / (s1 - s0)).clamp(0.0, 1.0), ((ft - t0) / (t1 - t0)).clamp(0.0, 1.0));
    let c = tile.cells;
    let (gx, gy) = (u * f64::from(c), v * f64::from(c));
    let (i, j) = ((gx.floor() as u32).min(c - 1), (gy.floor() as u32).min(c - 1));
    let (fx, fy) = (gx - f64::from(i), gy - f64::from(j));
    let w = (c + 1) as usize;
    let rel = node.camera_relative_origin;
    let span = (node.morph_end_m - node.morph_start_m).max(1e-6);
    let h_vert = |vi: u32, vj: u32| -> f64 {
        let m = tile.shade_vertex(vj as usize * w + vi as usize);
        let p = [rel[0] + m.pos[0], rel[1] + m.pos[1], rel[2] + m.pos[2]];
        let dist = libm::sqrtf(p[0] * p[0] + p[1] * p[1] + p[2] * p[2]);
        let morph = ((dist - node.morph_start_m) / span).clamp(0.0, 1.0);
        f64::from(m.height + (m.coarse_height - m.height) * morph)
    };
    let (ha, hb, hc, hd) = (h_vert(i, j), h_vert(i + 1, j), h_vert(i + 1, j + 1), h_vert(i, j + 1));
    if fx >= fy {
        (1.0 - fx) * ha + (fx - fy) * hb + fy * hc
    } else {
        (1.0 - fy) * ha + fx * hc + (fy - fx) * hd
    }
}

fn percentile(sorted: &[f64], p: f64) -> f64 {
    sorted[((sorted.len() - 1) as f64 * p).round() as usize]
}

impl CoverFeed {
    /// Keep the bases of the cells the feed builds, for [`CoverFeed::base_gap`] (a measurement run: stills).
    pub fn keep_gap_samples(&mut self) {
        self.keep_samples = true;
    }

    /// The base gap per class and drawn level over the resident cells' instances against the drawn nodes of `plan` (IC5 on the real LOD path: the nodes' levels,
    /// their morph distances and their compact tiles from `field`). Sorted by class then level; an instance under no node is not counted.
    pub fn base_gap(
        &self,
        plan: &planet_frame::TerrainPlan,
        field: &dyn planet_generators::height::HeightField,
        radius_m: f64,
    ) -> Vec<GapRow> {
        let map = planet_core::cube::TangentWarp;
        let mut tiles: HashMap<usize, planet_generators::compact::CompactTile> = HashMap::new();
        let mut gaps: BTreeMap<(&'static str, u8), Vec<f64>> = BTreeMap::new();
        // The finest node that holds a direction (nodes are leaves; a partial node draws its quadrants only, and a finer neighbour covers the rest).
        let mut nodes: Vec<(usize, &planet_frame::terrain::TerrainDraw)> = plan.nodes.iter().enumerate().collect();
        nodes.sort_by_key(|(_, n)| std::cmp::Reverse(n.level));
        for samples in self.samples.values() {
            for s in samples.iter() {
                let Some((idx, node)) = nodes.iter().find(|(_, n)| n.tile.contains(&map, s.dir)) else { continue };
                let tile = tiles
                    .entry(*idx)
                    .or_insert_with(|| planet_generators::compact::compact_tile_field(field, &map, node.tile, plan.cells, radius_m));
                let gap = (s.h_auth_m - drawn_height_m(tile, node, s.dir)).abs();
                gaps.entry((if s.rock { "rock" } else { "grass" }, node.level)).or_default().push(gap);
            }
        }
        gaps.into_iter()
            .map(|((class, level), mut g)| {
                g.sort_by(f64::total_cmp);
                GapRow { class, level, n: g.len(), p50_m: percentile(&g, 0.5), p95_m: percentile(&g, 0.95), max_m: g[g.len() - 1] }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use planet_core::cube::TangentWarp;
    use planet_generators::compact::compact_tile_field;
    use planet_generators::height::Reference;

    const R: f64 = 6_371_000.0;

    fn feed() -> CoverFeed {
        CoverFeed::new(CoverFeedConfig::default(), CoverInbox::default())
    }

    // spec: GEN-240, CON-19, ADR 0145 point 7 (the kind table's hash reaches the repro bundle through the cover cell keys of its plan)
    #[test]
    fn the_kind_table_hash_reaches_a_terrain_repro_bundle_through_the_cover_cell_keys() {
        use planet_frame::cover::{cover_cell_key, CoverDraw, CoverPlan};
        use planet_frame::{plan_terrain, scripted_views, LodParams, TerrainBundle, TerrainRequest, TerrainView};
        let mat = planet_world_def::surface_material::SurfaceMaterialTable::earth();
        let tier = Tier { class: CoverClass::Rock, sub: 0 };
        let cell = TileId::from_direction(&TangentWarp, Vec3::new(0.3, 0.5, 0.81).normalized(), tier_level(R, tier));
        let lod = LodParams { cells: 16, viewport_h_px: 96.0, tau_px: 2.5, max_level: 26, ..LodParams::earth_1080p() };
        let (_, camera) = scripted_views(R, 4.0 / 3.0, 1)[4];
        let request = TerrainRequest { camera, size: (64, 48), view: TerrainView::Morph, lod, face_mapping: "tangent-v1".into(), seed: 7 };
        let bundle_text = |table: &CoverKindTable| -> (u64, String) {
            let key = cover_cell_key(
                cell.raw(),
                cell_identity(CoverParams { radius_m: R, seed: COVER_SEED, materials: &mat, table }, tier, 5, 0),
            );
            let mut tp = plan_terrain(&request).unwrap();
            tp.cover = Some(CoverPlan {
                draws: vec![CoverDraw { key, origin: planet_core::PlanetFixed(Vec3::new(1.0, 2.0, 3.0)), count: 4 }],
                grass_mode: GrassRenderMode::Geometry,
                sun_rgb: [0.3; 3],
                sky_rgb: [0.1; 3],
                fade_start_m: [10.0; INSTANCE_KIND_COUNT],
                fade_end_m: [20.0; INSTANCE_KIND_COUNT],
            });
            let bundle = TerrainBundle {
                generator_version: 2,
                implementation_id: "cpu-ref-height-v2".into(),
                mesh_version: planet_generators::mesh::MESH_VERSION,
                definition_hash: 0,
                material_hash: None,
                cover_hash: None,
                build_hash: None,
                adapter: "test-adapter".into(),
                commit: None,
                build: None,
                world: None,
                sun: None,
                request: request.clone(),
                plan: tp,
            };
            (key, bundle.to_text())
        };
        let earth = CoverKindTable::earth();
        let mut edited = earth.clone();
        edited.kinds[0].dist.g -= 0.01;
        let (k0, t0) = bundle_text(&earth);
        let (k1, t1) = bundle_text(&edited);
        let (k2, t2) = bundle_text(&earth);
        assert_ne!(earth.content_hash(), edited.content_hash());
        assert!(t0.contains(&format!("{k0:016x}")), "the cell key is in the bundle's plan text");
        assert_ne!(k0, k1, "a table edit re-keys the cell");
        assert_ne!(t0, t1, "and the bundle differs, so a replay of the other table is refused");
        assert_eq!((k0, &t0), (k2, &t2), "the same table gives the same bundle");
        // The definition hash and the material hash exclude the cover table; in a synthetic bundle with `cover_hash: None`
        // (live emitters also record `cover_hash`, WDEF-024), only the cover keys of the plan distinguish the table.
        let text_without_cover = {
            let mut tp = plan_terrain(&request).unwrap();
            tp.cover = None;
            TerrainBundle {
                generator_version: 2,
                implementation_id: "x".into(),
                mesh_version: 0,
                definition_hash: 0,
                material_hash: None,
                cover_hash: None,
                build_hash: None,
                adapter: "a".into(),
                commit: None,
                build: None,
                world: None,
                sun: None,
                request: request.clone(),
                plan: tp,
            }
            .to_text()
        };
        assert!(!text_without_cover.contains("cdraw"), "a bundle of a plan without the cover part has no cover key");
    }

    // spec: REND-096, TEST-255
    #[test]
    fn the_x2_table_is_valid_and_every_kind_has_a_mesh() {
        let f = feed();
        let mat = planet_world_def::surface_material::SurfaceMaterialTable::earth();
        assert_eq!(f.table.refusal(Some(&mat)), None);
        for k in &f.table.kinds {
            let m = f.mesh_of[&k.id];
            assert!(f.mesh_radius_m[m.index()] > 0.0 && f.mesh_bound_m[m.index()] > 0.0, "{} has no mesh extent", k.name);
        }
    }

    // spec: REND-096
    #[test]
    fn the_cells_near_the_camera_are_the_nearest_first_within_the_range_and_the_same_every_time() {
        let f = feed();
        let cam = Vec3::new(0.3, 0.5, 0.81).normalized() * (R + 600.0);
        let tier = Tier { class: CoverClass::GroundCover, sub: 0 };
        let range = f.tier_range_m(tier);
        assert!((range - 45.0).abs() < 1e-3, "the grass range is its fade end: {range}");
        let a = f.cells_near(R, &|_| 600.0, tier, cam, range);
        assert!(!a.is_empty());
        assert!(a.windows(2).all(|w| w[0].1 <= w[1].1), "not nearest first");
        let edge = libm::sqrt(cell_spherical_area_m2(a[0].0, R));
        assert!(a.iter().all(|(_, d)| *d <= range + edge + 1e-6));
        // Every cell whose centre is within the range is in the list.
        let level = tier_level(R, tier);
        let base = TileId::from_direction(&TangentWarp, cam.normalized(), level);
        assert!(a.iter().any(|(c, _)| *c == base));
        assert_eq!(a, f.cells_near(R, &|_| 600.0, tier, cam, range));
        // A camera 3 km up sees no grass cell, and the rocks' range (400 m) is not reached from there either.
        let high = Vec3::new(0.3, 0.5, 0.81).normalized() * (R + 3600.0);
        assert!(f.cells_near(R, &|_| 600.0, tier, high, range).is_empty());
        assert!(f
            .cells_near(
                R,
                &|_| 600.0,
                Tier { class: CoverClass::Rock, sub: 0 },
                high,
                f.tier_range_m(Tier { class: CoverClass::Rock, sub: 0 })
            )
            .is_empty());
    }

    // spec: REND-096
    #[test]
    fn a_cell_is_near_by_its_own_ground_not_the_ground_under_the_camera() {
        let f = feed();
        let dir = Vec3::new(0.3, 0.5, 0.81).normalized();
        let cam = dir * (R + 600.0);
        let tier = Tier { class: CoverClass::GroundCover, sub: 0 };
        let range = f.tier_range_m(tier);
        // A floor 80 m below the camera under it, and a hillside 15 m away whose ground is 120 m higher, 40 m above the camera.
        let ground = move |d: Vec3| if d.angle_to(dir) * R > 15.0 { 640.0 } else { 520.0 };
        let cells = f.cells_near(R, &ground, tier, cam, range);
        assert!(!cells.is_empty(), "the hillside cells 20 m away were not found from the floor's ground");
        assert!(cells.iter().any(|(_, d)| *d < 75.0), "no cell nearer than the floor's 80 m");
    }

    // spec: REND-096
    #[test]
    fn the_drawn_height_is_the_vertex_height_at_a_vertex_and_the_parent_band_height_when_fully_morphed() {
        let field = Reference(1);
        let id = TileId::from_direction(&TangentWarp, Vec3::new(0.4, 0.3, 0.86).normalized(), 12);
        let tile = compact_tile_field(&field, &TangentWarp, id, 16, R);
        let mk = |start: f32, end: f32| planet_frame::terrain::TerrainDraw {
            tile: id,
            level: 12,
            origin: tile.origin,
            camera_relative_origin: [0.0, 0.0, 0.0],
            morph: 0.0,
            morph_start_m: start,
            morph_end_m: end,
            color: [0; 4],
            mesh_key: tile.key,
            preview: false,
            transient_only: false,
            capped: false,
            stitch: 0,
            fine: 0,
            quadrants: planet_frame::lod::ALL_QUADRANTS,
            state: planet_frame::terrain::TileState::Exact,
        };
        let (s0, s1, t0, t1) = id.bounds();
        // At the interior vertex (5, 7) of the grid (an odd one), unmorphed (the morph starts beyond any distance): the vertex's own height.
        let (i, j) = (5u32, 7u32);
        let d = planet_core::cube::face_to_direction(
            &TangentWarp,
            id.face(),
            s0 + (s1 - s0) * f64::from(i) / 16.0,
            t0 + (t1 - t0) * f64::from(j) / 16.0,
        );
        let own = drawn_height_m(&tile, &mk(1.0e9, 2.0e9), d);
        let vertex = tile.shade_vertex(j as usize * 17 + i as usize);
        assert!((own - f64::from(vertex.height)).abs() < 1e-3, "{own} against {}", vertex.height);
        // A point inside a quad (0.7, 0.3 of cell (5, 7), the lower-right triangle: fx >= fy) with the vertices' own morphs by distance: the barycentric height of the three corners
        // a, b, c by hand, with a half-way morph at every vertex (the morph window is set around the vertices' distance).
        let (fx, fy) = (0.7f64, 0.3f64);
        let p = planet_core::cube::face_to_direction(
            &TangentWarp,
            id.face(),
            s0 + (s1 - s0) * (f64::from(i) + fx) / 16.0,
            t0 + (t1 - t0) * (f64::from(j) + fy) / 16.0,
        );
        let w = 17usize;
        let corner = |ci: u32, cj: u32| tile.shade_vertex(cj as usize * w + ci as usize);
        let (a, b, c) = (corner(i, j), corner(i + 1, j), corner(i + 1, j + 1));
        let half = |v: planet_generators::mesh::MeshVertex| f64::from(v.height + (v.coarse_height - v.height) * 0.5);
        // Every vertex of a tile of this size is within a few km of the camera at the origin: a window from -1e9 m to +1e9 m puts the morph at the mid-point of 0 and 1.
        let mid = drawn_height_m(&tile, &mk(-1.0e9, 1.0e9), p);
        let hand = (1.0 - fx) * half(a) + (fx - fy) * half(b) + fy * half(c);
        assert!((mid - hand).abs() < 1e-3, "{mid} against {hand}");
        // Fully morphed everywhere (the morph ended before any distance): the parent-band height of the same vertex.
        let morphed = drawn_height_m(&tile, &mk(-2.0, -1.0), d);
        assert!((morphed - f64::from(vertex.coarse_height)).abs() < 1e-3, "{morphed} against {}", vertex.coarse_height);
    }
}
