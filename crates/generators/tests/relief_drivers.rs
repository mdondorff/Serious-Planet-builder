// spec: TEST-245
//! Tier A, GEN-231 (S-Erosion-10 E1): synthetic isotropic layer (spectral slope 3, 1024^2 cells) over a non-flat C1 bake
//! base; 4-fold alignment of the slope driver from `B_s + L_s` stays within reference + 0.05 (plain-read falsifier printed
//! beside it), and across-line phase modulation of non-fallback recipe shares on 256 m crops at 0.5 m stays <= 2.6.

use std::sync::Arc;

use planet_core::cube::{face_to_direction, TangentWarp};
use planet_core::hash::SplitMix64;
use planet_core::{Face, Vec3};
use planet_generators::bake::tile::{TileGrid, TileId as PassTile, TileResult, TileStats};
use planet_generators::erosion::{ErosionField, ErosionGenerator};
use planet_generators::erosion_layer::{ErosionLayer, LayerSource, LayerTile};
use planet_generators::global::{bake, GridSource, ScaledLattice};
use planet_generators::local_relief::LocalRelief;
use planet_world_def::relief::ReliefTable;
use planet_world_def::{BodyId, GenContext, WorldDefinition};

/// Tiny planet radius so a 1024-cell face matches the production 102 m layer cell spacing (`1024 * 102 / (pi/2)`).
const R: f64 = 66_496.0;
const SEED: u64 = 7;
const KEY: [u8; 16] = [9; 16];
const N: usize = 1024;
const TILE: usize = 64;
const NOISE_TOML: &str = include_str!("../../world-def/tests/fixtures/relief_r2_noise.toml");

fn fft_1d(re: &mut [f64], im: &mut [f64], invert: bool) {
    let n = re.len();
    let mut j = 0usize;
    for i in 1..n {
        let mut bit = n >> 1;
        while (j & bit) != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2usize;
    while len <= n {
        let ang = (if invert { 2.0 } else { -2.0 }) * core::f64::consts::PI / len as f64;
        let (wlen_r, wlen_i) = (libm::cos(ang), libm::sin(ang));
        let half = len >> 1;
        let mut i = 0;
        while i < n {
            let (mut wr, mut wi) = (1.0, 0.0);
            for k in 0..half {
                let (u_r, u_i) = (re[i + k], im[i + k]);
                let (v_r, v_i) = (re[i + k + half] * wr - im[i + k + half] * wi, re[i + k + half] * wi + im[i + k + half] * wr);
                re[i + k] = u_r + v_r;
                im[i + k] = u_i + v_i;
                re[i + k + half] = u_r - v_r;
                im[i + k + half] = u_i - v_i;
                let nwr = wr * wlen_r - wi * wlen_i;
                wi = wr * wlen_i + wi * wlen_r;
                wr = nwr;
            }
            i += len;
        }
        len <<= 1;
    }
    if invert {
        let inv = 1.0 / n as f64;
        for i in 0..n {
            re[i] *= inv;
            im[i] *= inv;
        }
    }
}

/// Synthesises a `N x N` isotropic 2D Gaussian field with spectral slope 3 (`P(k) ~ |k|^-3`, amplitude `~ |k|^-1.5`) via 2D inverse FFT.
fn isotropic_layer_1024(seed: u64, rms_m: f64) -> Vec<f32> {
    let mut re = vec![0.0f64; N * N];
    let mut im = vec![0.0f64; N * N];
    let mut rng = SplitMix64(seed);
    let half = (N / 2) as i64;
    let nyq = half as f64;
    for ky_u in 0..N {
        let ky = if ky_u <= N / 2 { ky_u as i64 } else { ky_u as i64 - N as i64 };
        for kx_u in 0..N {
            let kx = if kx_u <= N / 2 { kx_u as i64 } else { kx_u as i64 - N as i64 };
            let k2 = (kx * kx + ky * ky) as f64;
            if k2 < 1.0 {
                continue;
            }
            let k = libm::sqrt(k2);
            // Circular isotropic cutoff at Nyquist so the spectrum has no square-corner anisotropy.
            if k > nyq {
                continue;
            }
            let amp = libm::pow(k, -1.5);
            let phi = rng.next_f64() * core::f64::consts::TAU;
            re[ky_u * N + kx_u] = amp * libm::cos(phi);
            im[ky_u * N + kx_u] = amp * libm::sin(phi);
        }
    }
    // Enforce Hermitian symmetry for a real spatial output.
    for ky in 0..N {
        let mky = (N - ky) % N;
        for kx in 0..N {
            let mkx = (N - kx) % N;
            if (ky, kx) > (mky, mkx) {
                re[ky * N + kx] = re[mky * N + mkx];
                im[ky * N + kx] = -im[mky * N + mkx];
            } else if (ky, kx) == (mky, mkx) {
                im[ky * N + kx] = 0.0;
            }
        }
    }
    // 2D inverse FFT: rows then columns.
    for y in 0..N {
        let row = y * N;
        fft_1d(&mut re[row..row + N], &mut im[row..row + N], true);
    }
    let mut col_r = vec![0.0f64; N];
    let mut col_i = vec![0.0f64; N];
    for x in 0..N {
        for y in 0..N {
            col_r[y] = re[y * N + x];
            col_i[y] = im[y * N + x];
        }
        fft_1d(&mut col_r, &mut col_i, true);
        for y in 0..N {
            re[y * N + x] = col_r[y];
        }
    }
    let mean = re.iter().sum::<f64>() / (N * N) as f64;
    let var = re.iter().map(|v| (v - mean) * (v - mean)).sum::<f64>() / (N * N) as f64;
    let scale = rms_m / libm::sqrt(var.max(1e-30));
    re.into_iter().map(|v| ((v - mean) * scale) as f32).collect()
}

struct IsoLayer {
    grid: TileGrid,
    face: Face,
    cells: Vec<f32>,
    range: (f64, f64),
}

impl IsoLayer {
    fn new(face: Face, cells: Vec<f32>) -> Arc<IsoLayer> {
        let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
        for &v in &cells {
            lo = lo.min(f64::from(v));
            hi = hi.max(f64::from(v));
        }
        Arc::new(IsoLayer { grid: TileGrid { cells: N, tile: TILE, halo: 8, radius_m: R }, face, cells, range: (lo, hi) })
    }
}

impl LayerSource for IsoLayer {
    fn grid(&self) -> &TileGrid {
        &self.grid
    }
    fn tile(&self, face: Face, ti: u32, tj: u32) -> Result<Option<Arc<LayerTile>>, String> {
        if face != self.face {
            return Ok(None);
        }
        let t = self.grid.tile;
        let mut core = Vec::with_capacity(t * t);
        for ly in 0..t {
            let y = tj as usize * t + ly;
            let row = y * N + ti as usize * t;
            core.extend_from_slice(&self.cells[row..row + t]);
        }
        let result = Arc::new(TileResult {
            id: PassTile { face, ti, tj },
            core,
            deposited: Vec::new(),
            fill: Vec::new(),
            heights: Vec::new(),
            stats: TileStats {
                land_cells: 0,
                thermal_passes: 0,
                thermal_moving_at_cap: 0,
                eroded_m3: 0.0,
                deposited_m3: 0.0,
                exported_m3: 0.0,
                clamped_cells: 0,
            },
        });
        Ok(Some(Arc::new(LayerTile::new(result, t)?)))
    }
    fn global_range(&self) -> (f64, f64) {
        self.range
    }
    fn id(&self) -> u64 {
        0x2450_1024
    }
}

fn dir_on_face(face: Face, x_cell: f64, y_cell: f64) -> Vec3 {
    let nf = N as f64;
    face_to_direction(&TangentWarp, face, 2.0 * x_cell / nf - 1.0, 2.0 * y_cell / nf - 1.0)
}

/// 4-fold alignment statistic `sum |g|^2 cos(4 theta) / sum |g|^2` via a 5-point stencil at `step_cells` along the face axes, parallelised.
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
fn synthetic_isotropic_layer_alignment_and_phase_modulation_stay_within_gates() {
    // 1024^2 isotropic layer (spectral slope 3) on face 0 over a non-flat C1 bake base, with 102 m cell spacing.
    let def = WorldDefinition::single_planet(R, SEED);
    let seed = GenContext::new(&def).body_seed(BodyId::PLANET).unwrap();
    let g = bake(seed, &TangentWarp, 256, 4).unwrap();
    let raw_src = GridSource(&g);
    // Scale the Earth-amplitude bake elevations to match the 100x smaller test planet radius so the C1 bake stays non-flat (~8-15 deg slopes) without 85-deg cliffs.
    let src = ScaledLattice::new(&raw_src, 0.02);
    let face = Face(0);
    // RMS 320 m at 102 m/cell puts smooth slopes across the rock trapezoid [22, 34] deg so share transitions span the crops.
    let iso_cells = isotropic_layer_1024(0x2450_5eed, 320.0);
    let layer = Arc::new(ErosionLayer::new(IsoLayer::new(face, iso_cells)).unwrap());
    let table: ReliefTable =
        planet_world_def::toml_io::parse_definition(NOISE_TOML).expect("fixture parses").relief(BodyId(0)).expect("relief table").clone();
    let sea = -20_000.0;
    let field: ErosionField = ErosionGenerator
        .field_c1(&GenContext::new(&def), BodyId::PLANET, &src, KEY)
        .unwrap()
        .with_layer(Arc::clone(&layer), sea)
        .unwrap()
        .with_relief_table(&table, &[])
        .unwrap();
    let lr = LocalRelief::compile(&table, "0", SEED, R, &[]).unwrap();

    // 40,000 random land points well inside face 0.
    let mut rng = SplitMix64(0x2450_4000);
    let pts: Vec<(f64, f64)> =
        (0..40_000).map(|_| (32.0 + rng.next_f64() * (N as f64 - 64.0), 32.0 + rng.next_f64() * (N as f64 - 64.0))).collect();
    // 1.5 m at the 102 m cell spacing is 1.5 / 102 layer cells.
    let step_cells = 1.5 / 102.0;

    let smoothed_slope = |x: f64, y: f64| -> f64 {
        let d = dir_on_face(face, x, y);
        let (grad, _) = field.relief_point_drivers(d).unwrap();
        libm::atan(grad.length())
    };
    let ref_slope = |x: f64, y: f64| -> f64 {
        let d = dir_on_face(face, x, y);
        let (_, gl, _) = layer.smoothed_on_face(face, d).unwrap();
        libm::atan(gl.length() / R)
    };
    let plain_slope = |x: f64, y: f64| -> f64 {
        let h_at = |xx: f64, yy: f64| {
            let d = dir_on_face(face, xx, yy);
            field.base_elevation(d) + layer.change_at(d).unwrap()
        };
        let eps = 0.005;
        let cell_m = R * core::f64::consts::FRAC_PI_2 / N as f64;
        let gx = (h_at(x + eps, y) - h_at(x - eps, y)) / (2.0 * eps * cell_m);
        let gy = (h_at(x, y + eps) - h_at(x, y - eps)) / (2.0 * eps * cell_m);
        libm::atan(libm::sqrt(gx * gx + gy * gy))
    };

    let a_driver = alignment_4fold(&smoothed_slope, &pts, step_cells);
    let a_ref = alignment_4fold(&ref_slope, &pts, step_cells);
    let a_plain = alignment_4fold(&plain_slope, &pts, step_cells);
    println!(
        "TEST-245 synthetic alignment: driver {a_driver:.4}, ref {a_ref:.4} (gate <= {:.4}), plain falsifier {a_plain:.4}",
        a_ref + 0.05
    );
    assert!(
        a_driver <= a_ref + 0.05,
        "driver 4-fold alignment {a_driver:.4} exceeds ref + 0.05 ({:.4}); plain falsifier {a_plain:.4}",
        a_ref + 0.05
    );

    // Find 3 active transition crops (where rock share actively varies across [0, 1]) and measure 256 m crops at 0.5 m (512 x 512 samples).
    let mut origins = Vec::new();
    let mut scan_rng = SplitMix64(0x2450_c000);
    for _ in 0..4000 {
        if origins.len() >= 3 {
            break;
        }
        let ox = 64.0 + scan_rng.next_f64() * (N as f64 - 128.0);
        let oy = 64.0 + scan_rng.next_f64() * (N as f64 - 128.0);
        let d = dir_on_face(face, ox + 1.25, oy + 1.25);
        let (grad, curv) = field.relief_point_drivers(d).unwrap();
        let sdeg = libm::atan(grad.length()).to_degrees();
        let sh = lr.shares(&lr.weights(&[1.0; 8], sdeg, curv))[0];
        if (0.15..=0.85).contains(&sh) {
            origins.push((ox, oy));
        }
    }
    assert_eq!(origins.len(), 3, "must find 3 crops with active rock-share transitions");

    let crop_n = 512usize; // 256 m at 0.5 m spacing
    let dcell = 0.5 / 102.0;
    let results: Vec<(usize, f64, f64, f64, f64, f64)> = std::thread::scope(|sc| {
        let hs: Vec<_> = origins
            .iter()
            .enumerate()
            .map(|(ci, &(ox, oy))| {
                let field = &field;
                let layer = &layer;
                let lr = &lr;
                sc.spawn(move || {
                    let mut grid_s = vec![0.0f64; crop_n * crop_n];
                    let mut grid_curv = vec![0.0f64; crop_n * crop_n];
                    let pad_n = crop_n + 2;
                    let mut h_plain = vec![0.0f64; pad_n * pad_n];
                    let cell_m = R * core::f64::consts::FRAC_PI_2 / N as f64;
                    let step_m = dcell * cell_m;
                    for iy in 0..pad_n {
                        let fy = oy + (iy as f64 - 1.0) * dcell;
                        for ix in 0..pad_n {
                            let fx = ox + (ix as f64 - 1.0) * dcell;
                            let d = dir_on_face(face, fx, fy);
                            h_plain[iy * pad_n + ix] = field.base_elevation(d) + layer.change_at(d).unwrap();
                            if ix >= 1 && ix <= crop_n && iy >= 1 && iy <= crop_n {
                                let (grad, curv) = field.relief_point_drivers(d).unwrap();
                                let slope_deg = libm::atan(grad.length()).to_degrees();
                                let w = lr.weights(&[1.0; 8], slope_deg, curv);
                                let idx = (iy - 1) * crop_n + (ix - 1);
                                grid_s[idx] = lr.shares(&w)[0];
                                grid_curv[idx] = curv;
                            }
                        }
                    }
                    let mut grid_plain = vec![0.0f64; crop_n * crop_n];
                    for iy in 0..crop_n {
                        for ix in 0..crop_n {
                            let py = iy + 1;
                            let px = ix + 1;
                            let gx = (h_plain[py * pad_n + px + 1] - h_plain[py * pad_n + px - 1]) / (2.0 * step_m);
                            let gy = (h_plain[(py + 1) * pad_n + px] - h_plain[(py - 1) * pad_n + px]) / (2.0 * step_m);
                            let ps = libm::atan(libm::sqrt(gx * gx + gy * gy)).to_degrees();
                            let idx = iy * crop_n + ix;
                            let wp = lr.weights(&[1.0; 8], ps, grid_curv[idx]);
                            grid_plain[idx] = lr.shares(&wp)[0];
                        }
                    }
                    let measure = |grid: &[f64]| -> (f64, f64, f64, f64) {
                        let mut bins_all = [0.0f64; 16];
                        let mut cnt_all = [0usize; 16];
                        let mut bins_x = [0.0f64; 16];
                        let mut cnt_x = [0usize; 16];
                        let mut bins_y = [0.0f64; 16];
                        let mut cnt_y = [0usize; 16];
                        for iy in 1..crop_n - 1 {
                            let py = oy + iy as f64 * dcell;
                            let by = ((py - libm::floor(py)) * 16.0).min(15.0) as usize;
                            for ix in 1..crop_n - 1 {
                                let px = ox + ix as f64 * dcell;
                                let bx = ((px - libm::floor(px)) * 16.0).min(15.0) as usize;
                                let gx = grid[iy * crop_n + ix + 1] - grid[iy * crop_n + ix - 1];
                                let gy = grid[(iy + 1) * crop_n + ix] - grid[(iy - 1) * crop_n + ix];
                                bins_x[bx] += gx * gx;
                                cnt_x[bx] += 1;
                                bins_y[by] += gy * gy;
                                cnt_y[by] += 1;
                                bins_all[bx] += gx * gx;
                                cnt_all[bx] += 1;
                                bins_all[by] += gy * gy;
                                cnt_all[by] += 1;
                            }
                        }
                        let mod_ratio = |bins: &[f64; 16], cnt: &[usize; 16]| -> (f64, f64) {
                            let means: Vec<f64> = (0..16).map(|b| if cnt[b] > 0 { bins[b] / cnt[b] as f64 } else { 0.0 }).collect();
                            let overall = means.iter().sum::<f64>() / 16.0;
                            let ratio = if overall <= 1e-20 { 1.0 } else { means.iter().copied().fold(0.0f64, f64::max) / overall };
                            (ratio, overall)
                        };
                        let (mall, eall) = mod_ratio(&bins_all, &cnt_all);
                        let (mx, _) = mod_ratio(&bins_x, &cnt_x);
                        let (my, _) = mod_ratio(&bins_y, &cnt_y);
                        (mall, mx, my, eall)
                    };
                    let (m_sm, mx, my, energy) = measure(&grid_s);
                    let (m_pl, _, _, _) = measure(&grid_plain);
                    (ci, m_sm, mx, my, m_pl, energy)
                })
            })
            .collect();
        hs.into_iter().map(|h| h.join().unwrap()).collect()
    });
    let mut worst_mod = 0.0f64;
    for (ci, m_sm, mx, my, m_pl, energy) in results {
        assert!(energy > 1e-10, "synthetic crop {ci} had zero share transition energy ({energy:.3e})");
        worst_mod = worst_mod.max(m_sm);
        println!(
            "TEST-245 synthetic crop {ci}: mod {m_sm:.3} (x {mx:.3}, y {my:.3}, gate <= 2.6), plain falsifier {m_pl:.3}, energy {energy:.3e}"
        );
        assert!(m_sm <= 2.6, "synthetic crop {ci} phase modulation {m_sm:.3} > 2.6 (plain falsifier {m_pl:.3})");
    }
    println!("TEST-245 synthetic worst modulation: {worst_mod:.3} <= 2.6");
}
