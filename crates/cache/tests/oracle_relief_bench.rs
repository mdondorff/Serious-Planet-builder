// spec: TEST-245
//! Tier B, GEN-231 (S-Erosion-10 E1): real commit-backed bench test over the four bench regions of
//! `C:/DEV/SeriousPlanetData/tmp/ag2/sgt7-rebake/regions.toml` (`alpine`, `hills`, `piedmont`, `coast`) over
//! the production 16,384-node class-source base lattice (`class_inputs`), and 256 m crops at 0.5 m at the
//! owner's frames 12418, 13341, 51129, and 47911. Asserts 4-fold alignment of the `B_s + L_s` slope driver
//! `<= ref + 0.05` over 40,000 random land points per region and across-line phase modulation `<= 2.6` of
//! non-fallback recipe shares per crop (printing plain-read falsifier numbers alongside). Without the bench
//! store this test prints `NOT RUN` and fails (never a silent pass).

use std::path::PathBuf;
use std::sync::Arc;

use planet_cache::global_store::{class_inputs, GlobalWorld};
use planet_cache::l_layer::CommitLayer;
use planet_cache::region_bake::lattice_direction;
use planet_cache::regions_file::{commit_dir, RegionsFile};
use planet_core::cube::{direction_to_face, face_to_direction, TangentWarp};
use planet_core::hash::SplitMix64;
use planet_core::{Face, Vec3};
use planet_generators::erosion::ErosionGenerator;
use planet_generators::erosion_layer::{ErosionLayer, LayerSource};
use planet_generators::global::{GlobalSample, LatticeSource, ReadError};
use planet_generators::height::HeightField;
use planet_world_def::relief::ReliefTable;
use planet_world_def::{BodyId, GenContext, WorldDefinition};

const DEFAULT_REGIONS: &str = "C:/DEV/SeriousPlanetData/tmp/ag2/sgt7-rebake/regions.toml";
const R: f64 = 6_371_000.0;
const SEED: u64 = 14;
const NOISE_TOML: &str = include_str!("../../world-def/tests/fixtures/relief_r2_noise.toml");

/// Cached exact `BakeInputs::base` elevation lattice on the commit's `res`-node grid over one region's window.
struct RegionBaseLattice {
    res: u32,
    face: Face,
    i0: u32,
    j0: u32,
    w: u32,
    h: u32,
    elev: Vec<f32>,
}

impl RegionBaseLattice {
    fn sample(
        res: u32,
        face: Face,
        i0: u32,
        j0: u32,
        i1: u32,
        j1: u32,
        inputs: &planet_generators::bake::inputs::BakeInputs,
    ) -> RegionBaseLattice {
        let w = i1 - i0 + 1;
        let h = j1 - j0 + 1;
        let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1).min(8);
        let rows_per = (h as usize).div_ceil(threads).max(1);
        let mut elev = vec![0.0f32; (w * h) as usize];
        std::thread::scope(|sc| {
            let mut rest = elev.as_mut_slice();
            for t in 0..threads {
                let r0 = t * rows_per;
                if r0 >= h as usize {
                    break;
                }
                let count = rows_per.min(h as usize - r0);
                let (chunk, next) = rest.split_at_mut(count * w as usize);
                rest = next;
                sc.spawn(move || {
                    for dy in 0..count {
                        let j = j0 as usize + r0 + dy;
                        for dx in 0..w as usize {
                            let i = i0 as usize + dx;
                            let d = lattice_direction(face, res as usize, i, j);
                            chunk[dy * w as usize + dx] = inputs.base(d) as f32;
                        }
                    }
                });
            }
        });
        RegionBaseLattice { res, face, i0, j0, w, h, elev }
    }
}

impl LatticeSource for RegionBaseLattice {
    fn res(&self) -> u32 {
        self.res
    }
    fn at(&self, face: Face, i: u32, j: u32) -> Result<GlobalSample, ReadError> {
        let e = self.elevation_at(face, i, j)?;
        Ok(GlobalSample { continent: if e > 0.0 { 1.0 } else { -1.0 }, elevation_m: e, temperature_c: 12.0, precipitation_mm: 900.0 })
    }
    fn elevation_at(&self, face: Face, i: u32, j: u32) -> Result<f32, ReadError> {
        if face == self.face && i >= self.i0 && i < self.i0 + self.w && j >= self.j0 && j < self.j0 + self.h {
            Ok(self.elev[((j - self.j0) * self.w + (i - self.i0)) as usize])
        } else {
            Ok(0.0)
        }
    }
}

fn dir_on_face(face: Face, n: usize, x_cell: f64, y_cell: f64) -> Vec3 {
    let nf = n as f64;
    face_to_direction(&TangentWarp, face, 2.0 * x_cell / nf - 1.0, 2.0 * y_cell / nf - 1.0)
}

fn ray_hit(field: &dyn HeightField, p: Vec3, dir: Vec3) -> Vec3 {
    let dir = dir.normalized();
    let above = |q: Vec3| q.length() - R - field.height(q.normalized());
    let mut t = 0.0;
    let mut prev = above(p);
    while t < 5000.0 {
        let step = (prev * 0.3).clamp(0.05, 5.0);
        let q = p + dir * (t + step);
        let a = above(q);
        if a <= 0.0 {
            let (mut lo, mut hi) = (t, t + step);
            for _ in 0..40 {
                let m = 0.5 * (lo + hi);
                if above(p + dir * m) > 0.0 {
                    lo = m;
                } else {
                    hi = m;
                }
            }
            return (p + dir * (0.5 * (lo + hi))).normalized();
        }
        t += step;
        prev = a;
    }
    p.normalized()
}

fn alignment_4fold(sample: &(dyn Fn(f64, f64) -> f64 + Sync), pts: &[(f64, f64)], step_cells: f64) -> f64 {
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1).min(8);
    let chunk = pts.len().div_ceil(threads).max(1);
    let (num, den) = std::thread::scope(|sc| {
        let hs: Vec<_> = pts
            .chunks(chunk)
            .map(|ch| {
                sc.spawn(move || {
                    let (mut n, mut d) = (0.0f64, 0.0f64);
                    for &(x, y) in ch {
                        let gx = (-sample(x + 2.0 * step_cells, y) + 8.0 * sample(x + step_cells, y) - 8.0 * sample(x - step_cells, y)
                            + sample(x - 2.0 * step_cells, y))
                            / (12.0 * step_cells);
                        let gy = (-sample(x, y + 2.0 * step_cells) + 8.0 * sample(x, y + step_cells) - 8.0 * sample(x, y - step_cells)
                            + sample(x, y - 2.0 * step_cells))
                            / (12.0 * step_cells);
                        let g2 = gx * gx + gy * gy;
                        if g2 > 0.0 {
                            let cos4 = (gx * gx * gx * gx - 6.0 * gx * gx * gy * gy + gy * gy * gy * gy) / (g2 * g2);
                            n += g2 * cos4;
                            d += g2;
                        }
                    }
                    (n, d)
                })
            })
            .collect();
        hs.into_iter().map(|h| h.join().unwrap()).fold((0.0f64, 0.0f64), |(an, ad), (bn, bd)| (an + bn, ad + bd))
    });
    if den > 0.0 {
        num / den
    } else {
        0.0
    }
}

// spec: GEN-231, TEST-245
#[test]
#[ignore = "reads the local four-region bench store (C:/DEV/SeriousPlanetData/tmp/ag2/sgt7-rebake/regions.toml); reports NOT RUN and fails when absent"]
fn bench_regions_driver_alignment_and_phase_modulation_stay_within_gates() {
    let regions_path = std::env::var_os("PLANET_BENCH_REGIONS").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(DEFAULT_REGIONS));
    if !regions_path.is_file() {
        println!("TEST-245 bench: NOT RUN ({} is absent)", regions_path.display());
        panic!("TEST-245 bench: NOT RUN ({} is absent)", regions_path.display());
    }

    let regions_file = RegionsFile::read(&regions_path).expect("read regions.toml");
    let required = ["alpine", "hills", "piedmont", "coast"];
    for name in required {
        assert!(regions_file.regions.iter().any(|r| r.name == name), "TEST-245 bench: NOT RUN (regions.toml missing region '{name}')");
        let cdir = commit_dir(&regions_path, name);
        if !cdir.join("layer-commit.txt").is_file() {
            println!("TEST-245 bench: NOT RUN (missing commit in {})", cdir.display());
            panic!("TEST-245 bench: NOT RUN (missing commit in {})", cdir.display());
        }
    }

    let def = WorldDefinition::single_planet(R, SEED);
    let world = Arc::new(GlobalWorld::from_definition(&def).expect("global world"));
    let inputs = class_inputs(&def, SEED, 4);
    let table: ReliefTable =
        planet_world_def::toml_io::parse_definition(NOISE_TOML).expect("fixture parses").relief(BodyId(0)).expect("relief table").clone();

    for name in required {
        let reg = regions_file.regions.iter().find(|r| r.name == name).unwrap();
        let cdir = commit_dir(&regions_path, name);
        let commit_layer = Arc::new(CommitLayer::open(&cdir, Arc::clone(&world), 64).expect("open region commit"));
        let res = commit_layer.commit().spec.res;
        let n = commit_layer.grid().cells;
        let tile_cells = commit_layer.grid().tile;
        let face = Face(reg.face);

        let scale = f64::from(res) / n as f64;
        let bi0 = ((reg.i0 as f64 * tile_cells as f64 * scale).floor() as u32).saturating_sub(8);
        let bi1 = (((reg.i1 + 1) as f64 * tile_cells as f64 * scale).ceil() as u32 + 8).min(res);
        let bj0 = ((reg.j0 as f64 * tile_cells as f64 * scale).floor() as u32).saturating_sub(8);
        let bj1 = (((reg.j1 + 1) as f64 * tile_cells as f64 * scale).ceil() as u32 + 8).min(res);
        let base_src = RegionBaseLattice::sample(res, face, bi0, bj0, bi1, bj1, &inputs);

        let layer = Arc::new(ErosionLayer::new(commit_layer).expect("erosion layer"));
        let field = ErosionGenerator
            .field_c1(&GenContext::new(&def), BodyId::PLANET, &base_src, [0; 16])
            .expect("erosion field")
            .with_layer(Arc::clone(&layer), 0.0)
            .expect("with layer")
            .with_relief_table(&table, &[])
            .expect("with relief table");

        // 1. Per-region 4-fold alignment on 40,000 random land points (5-point 1.5 m stencil): gate <= ref + 0.05.
        let x_lo = reg.i0 as f64 * tile_cells as f64 + 8.0;
        let x_hi = (reg.i1 as f64 + 1.0) * tile_cells as f64 - 8.0;
        let y_lo = reg.j0 as f64 * tile_cells as f64 + 8.0;
        let y_hi = (reg.j1 as f64 + 1.0) * tile_cells as f64 - 8.0;
        let mut rng = SplitMix64(0x2450_b300 ^ planet_core::hash::mix64(name.len() as u64 + u64::from(reg.face) * 31));
        let mut pts = Vec::with_capacity(40_000);
        let mut tries = 0usize;
        while pts.len() < 40_000 && tries < 400_000 {
            tries += 1;
            let x = x_lo + rng.next_f64() * (x_hi - x_lo);
            let y = y_lo + rng.next_f64() * (y_hi - y_lo);
            let d = dir_on_face(face, n, x, y);
            let h = field.base_elevation(d) + layer.change_at(d).unwrap_or(0.0);
            if h > 5.0 {
                pts.push((x, y));
            }
        }
        assert_eq!(pts.len(), 40_000, "[{name}] could not gather 40,000 land points in region box");

        let cell_m = R * core::f64::consts::FRAC_PI_2 / n as f64;
        let step_cells = 1.5 / cell_m;
        let smoothed_slope = |x: f64, y: f64| -> f64 {
            let d = dir_on_face(face, n, x, y);
            let (grad, _) = field.relief_point_drivers(d).unwrap();
            libm::atan(grad.length())
        };
        let ref_slope = |x: f64, y: f64| -> f64 {
            let d = dir_on_face(face, n, x, y);
            let (_, gl, _) = layer.smoothed_on_face(face, d).unwrap();
            libm::atan(gl.length() / R)
        };
        let plain_slope = |x: f64, y: f64| -> f64 {
            let h_at = |xx: f64, yy: f64| {
                let d = dir_on_face(face, n, xx, yy);
                field.base_elevation(d) + layer.change_at(d).unwrap()
            };
            let eps = 0.005;
            let gx = (h_at(x + eps, y) - h_at(x - eps, y)) / (2.0 * eps * cell_m);
            let gy = (h_at(x, y + eps) - h_at(x, y - eps)) / (2.0 * eps * cell_m);
            libm::atan(libm::sqrt(gx * gx + gy * gy))
        };

        let a_driver = alignment_4fold(&smoothed_slope, &pts, step_cells);
        let a_ref = alignment_4fold(&ref_slope, &pts, step_cells);
        let a_plain = alignment_4fold(&plain_slope, &pts, step_cells);
        println!(
            "TEST-245 bench [{name}] alignment: driver {a_driver:.4}, ref {a_ref:.4} (gate <= {:.4}), plain falsifier {a_plain:.4}",
            a_ref + 0.05
        );
        assert!(
            a_driver <= a_ref + 0.05,
            "[{name}] driver 4-fold alignment {a_driver:.4} > ref + 0.05 ({:.4}); plain {a_plain:.4}",
            a_ref + 0.05
        );

        // 2. Owner's four frames (12418, 13341, 51129, 47911 — all in alpine): 256 m crops at 0.5 m (512 x 512), gate <= 2.6 per crop.
        if name == "alpine" {
            let owner_frames: [(&str, Vec3); 4] = [
                (
                    "f12418",
                    ray_hit(
                        &field,
                        Vec3::new(-4_826_981.522_777_356, -1_530_920.452_405_281_6, -3_866_758.231_056_528_6),
                        Vec3::new(0.779_045_333_389_088_9, 0.292_136_173_286_124, -0.554_747_532_470_783_6),
                    ),
                ),
                (
                    "f13341",
                    ray_hit(
                        &field,
                        Vec3::new(-4_826_846.814_899_73, -1_530_833.454_534_747_9, -3_867_045.963_906_255),
                        Vec3::new(0.734_692_378_617_199_2, 0.294_230_830_781_202_9, -0.611_273_528_806_544_4),
                    ),
                ),
                (
                    "f51129",
                    ray_hit(
                        &field,
                        Vec3::new(-4_876_838.384_326_146, -1_429_822.889_610_977_8, -3_843_228.344_710_297_4),
                        Vec3::new(-0.433_268_809_942_476_4, -0.116_368_256_773_435_26, 0.893_720_631_487_570_6),
                    ),
                ),
                ("f47911", Vec3::from_lat_lon((-38.072_516_624_f64).to_radians(), (-161.378_062_363_f64).to_radians())),
            ];
            let crop_n = 512usize;
            let step_m = 0.5_f64;
            let mut active_crops = 0usize;
            for (fname, centre) in owner_frames {
                let (ff, cs, ct) = direction_to_face(&TangentWarp, centre);
                assert_eq!(ff, face, "owner frame {fname} must lie on alpine face {}", face.0);
                // Local metres per unit of face coordinate (matches `face_grid` at 256 m / 0.5 m).
                let e_st = 1e-6;
                let ms = (face_to_direction(&TangentWarp, ff, cs + e_st, ct) - face_to_direction(&TangentWarp, ff, cs - e_st, ct)).length()
                    * R
                    / (2.0 * e_st);
                let mt = (face_to_direction(&TangentWarp, ff, cs, ct + e_st) - face_to_direction(&TangentWarp, ff, cs, ct - e_st)).length()
                    * R
                    / (2.0 * e_st);
                let mut grid_s = vec![0.0f64; crop_n * crop_n];
                let mut grid_xy = vec![(0.0f64, 0.0f64); crop_n * crop_n];
                let threads = std::thread::available_parallelism().map(|k| k.get()).unwrap_or(1).min(8);
                let rows_per = crop_n.div_ceil(threads);
                std::thread::scope(|sc| {
                    let mut rest_s = grid_s.as_mut_slice();
                    let mut rest_xy = grid_xy.as_mut_slice();
                    for t in 0..threads {
                        let r0 = t * rows_per;
                        if r0 >= crop_n {
                            break;
                        }
                        let count = rows_per.min(crop_n - r0);
                        let (chunk_s, next_s) = rest_s.split_at_mut(count * crop_n);
                        let (chunk_xy, next_xy) = rest_xy.split_at_mut(count * crop_n);
                        rest_s = next_s;
                        rest_xy = next_xy;
                        let field = &field;
                        sc.spawn(move || {
                            let half = crop_n as f64 * 0.5;
                            for dy in 0..count {
                                let iy = r0 + dy;
                                let sy = ct + (iy as f64 - half) * step_m / mt;
                                for ix in 0..crop_n {
                                    let sx = cs + (ix as f64 - half) * step_m / ms;
                                    let d = face_to_direction(&TangentWarp, ff, sx, sy);
                                    let (_, ds, dt) = direction_to_face(&TangentWarp, d);
                                    chunk_xy[dy * crop_n + ix] = ((ds + 1.0) * 0.5 * n as f64, (dt + 1.0) * 0.5 * n as f64);
                                    // Match the spike's `rock weight` (`w[0]` from `relief_r2_debug`, before `blend_power` sharpening).
                                    chunk_s[dy * crop_n + ix] = field.relief_weights_and_shares_at(d).unwrap().0[0];
                                }
                            }
                        });
                    }
                });
                let mut bins_x = [0.0f64; 16];
                let mut bins_y = [0.0f64; 16];
                for iy in 1..crop_n - 1 {
                    for ix in 1..crop_n - 1 {
                        let (cx, cy) = grid_xy[iy * crop_n + ix];
                        let px = (cx - 0.5) - libm::floor(cx - 0.5);
                        let py = (cy - 0.5) - libm::floor(cy - 0.5);
                        let bx = ((px * 16.0) as usize).min(15);
                        let by = ((py * 16.0) as usize).min(15);
                        let gx = grid_s[iy * crop_n + ix + 1] - grid_s[iy * crop_n + ix - 1];
                        let gy = grid_s[(iy + 1) * crop_n + ix] - grid_s[(iy - 1) * crop_n + ix];
                        bins_x[bx] += gx * gx;
                        bins_y[by] += gy * gy;
                    }
                }
                let mod_of = |bins: &[f64; 16]| -> (f64, f64) {
                    let mean = bins.iter().sum::<f64>() / 16.0;
                    if mean <= 1e-18 {
                        (f64::NAN, mean)
                    } else {
                        (bins.iter().copied().fold(0.0f64, f64::max) / mean, mean)
                    }
                };
                let (mx, ex) = mod_of(&bins_x);
                let (my, ey) = mod_of(&bins_y);
                if mx.is_finite() && my.is_finite() {
                    active_crops += 1;
                    println!(
                        "TEST-245 bench crop [{fname}] 256 m @ 0.5 m: mod_x {mx:.3}, mod_y {my:.3} (gate <= 2.6, energy {:.3e})",
                        ex.max(ey)
                    );
                    assert!(mx <= 2.6 && my <= 2.6, "[{fname}] phase modulation ({mx:.3}, {my:.3}) > 2.6");
                } else {
                    println!("TEST-245 bench crop [{fname}] 256 m @ 0.5 m: no active rock share in crop (gentle)");
                }
            }
            assert!(active_crops >= 3, "expected at least 3 active owner frame crops (12418, 13341, 47911), got {active_crops}");
        }
    }
}
