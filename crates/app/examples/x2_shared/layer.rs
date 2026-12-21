//! The alpine golden pose's in-memory ridge layer (copied from crates/app/tests/gpu_default_world_golden.rs) for the X2 spike examples.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use planet_core::cube::{direction_to_face, TangentWarp};
use planet_core::{Face, Vec3};
use planet_generators::bake::tile::{TileGrid, TileId as PassTile, TileResult, TileStats};
use planet_generators::erosion_layer::{LayerSource, LayerTile};

const R: f64 = 6_371_000.0;
const LAYER_CELLS: usize = 98_304;
const LAYER_TILE: usize = 64;

pub struct AlpineRidgeLayer {
    grid: TileGrid,
    anchor_face: Face,
    anchor_ci: f64,
    anchor_cj: f64,
    held: Mutex<HashMap<(u8, u32, u32), Arc<LayerTile>>>,
}

impl AlpineRidgeLayer {
    pub fn new(anchor: Vec3) -> Arc<Self> {
        let grid = TileGrid { cells: LAYER_CELLS, tile: LAYER_TILE, halo: 0, radius_m: R };
        let (face, s, t) = direction_to_face(&TangentWarp, anchor);
        let nf = LAYER_CELLS as f64;
        Arc::new(Self {
            grid,
            anchor_face: face,
            anchor_ci: (s + 1.0) * 0.5 * nf - 0.5,
            anchor_cj: (t + 1.0) * 0.5 * nf - 0.5,
            held: Mutex::new(HashMap::new()),
        })
    }
}

impl LayerSource for AlpineRidgeLayer {
    fn grid(&self) -> &TileGrid {
        &self.grid
    }
    fn tile(&self, face: Face, ti: u32, tj: u32) -> Result<Option<Arc<LayerTile>>, String> {
        if face != self.anchor_face {
            return Ok(None);
        }
        let key = (face.0, ti, tj);
        if let Some(c) = self.held.lock().unwrap().get(&key) {
            return Ok(Some(Arc::clone(c)));
        }
        let n = self.grid.tile;
        let mut core = Vec::with_capacity(n * n);
        for ly in 0..n {
            for lx in 0..n {
                let dx = (ti as usize * n + lx) as f64 - self.anchor_ci;
                let dy = (tj as usize * n + ly) as f64 - self.anchor_cj;
                let ridge = 240.0 * libm::sin(dx * 0.24) * libm::cos(dy * 0.20) + 140.0 * libm::cos((dx + dy) * 0.16);
                let env = libm::exp(-((dx * dx + dy * dy) / (28.0 * 28.0)));
                core.push((ridge * env) as f32);
            }
        }
        let stats = TileStats {
            land_cells: n * n,
            thermal_passes: 0,
            thermal_moving_at_cap: 0,
            eroded_m3: 0.0,
            deposited_m3: 0.0,
            exported_m3: 0.0,
            clamped_cells: 0,
        };
        let res = Arc::new(TileResult {
            id: PassTile { face, ti, tj },
            core,
            deposited: Vec::new(),
            fill: Vec::new(),
            heights: Vec::new(),
            stats,
        });
        let built = Arc::new(LayerTile::new(res, n)?);
        self.held.lock().unwrap().insert(key, Arc::clone(&built));
        Ok(Some(built))
    }
    fn global_range(&self) -> (f64, f64) {
        (-400.0, 400.0)
    }
    fn id(&self) -> u64 {
        0x2490_0014
    }
}

/// Opens the X2 world of `place`: the alpine golden harness (class base 64 cells + the ridge layer), or the piedmont region of
/// a production regions store (`--regions FILE`, only the piedmont commit opened, local relief of `default_world(14)`), or the
/// bare class base when no store is given (no local relief: not the look-compare world).
pub fn open_world(place: &str, regions: Option<&std::path::Path>) -> Result<planet::worldfield::WorldTerrain, String> {
    use planet::worldfield::{default_world, WorldTerrain};
    let def = default_world(14, R);
    if place == "alpine" {
        let layer = Arc::new(planet_generators::erosion_layer::ErosionLayer::new(AlpineRidgeLayer::new(alpine_pose().0))?);
        let switch = planet_generators::height_fields::ErosionSwitch {
            relief: None,
            layer,
            sea_level_m: 0.0,
            channels: None,
            halo: Arc::new(planet_generators::water_halo::WaterHalo::new(None)),
            plain_read: false,
        };
        return Ok(WorldTerrain::open_class(def, 64)?.with_erosion_switch(switch));
    }
    match regions {
        Some(path) => {
            let layout = planet_cache::regions_file::RegionLayout::PRODUCTION;
            let (ready, _) = planet::regionedit::ready_commits(path, &layout, &def, None, false)?;
            let dirs: Vec<std::path::PathBuf> = ready.into_iter().filter(|(n, _)| n == place).map(|(_, d)| d).collect();
            if dirs.is_empty() {
                return Err(format!("no ready region {place} in {}", path.display()));
            }
            Ok(WorldTerrain::open_regions_in_memory_with(def, &dirs, 8, false)?.0)
        }
        None => WorldTerrain::open_class(def, 64),
    }
}

/// The alpine golden pose's anchor (seed 14, alpine-f12418's coordinates) and its 120-degree heading.
pub fn alpine_pose() -> (Vec3, Vec3) {
    let up = Vec3::from_lat_lon((-37.365351f64).to_radians(), (-162.403135f64).to_radians());
    let east = Vec3::new(0.0, 0.0, 1.0).cross(up).normalized();
    let north = up.cross(east).normalized();
    let h = 120.0f64.to_radians();
    (up, (north * libm::cos(h) + east * libm::sin(h)).normalized())
}
