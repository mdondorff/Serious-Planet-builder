//! SPIKE-150 (S-Erosion-7 E2; branch `spike/o3-roughness`, never merged as it is): one bounded additive roughness pass over E1's smoothed read (GEN-205), on a switch, default off and then E1's bits
//! (the field's keys carry [`identity`], 0 while it is off).
//!
//! The environment switches (read once):
//! - `PLANET_SPIKE_ROUGH` (metres, 0: off): the largest amplitude of the grooves, clamped to 40 m;
//! - `PLANET_SPIKE_ROUGH_NOHARD` (1): no lithology weight (the weight is 1 everywhere);
//! - `PLANET_SPIKE_ROUGH_NOCLIM` (1): no climate weight.
//!
//! The grooves are ridged noise of three cross wavelengths (30, 60 and 120 m) of the 3D position averaged over 180 m along the downhill direction of the shown surface `B + L_smooth` (so they run down
//! the slope), cut down into the ground. Their amplitude is the switch's, times the weight of the slope (0 on floors), of the curvature across the slope (valleys keep all, ridges a quarter), of the
//! rock's hardness (soft rock smooth), of the climate (dry and frost-shattered ground rough, a wet mantle smooth), of the coast fade and of the water halo's weight (0 on water and its ring).
//!
//! Everything is `f64` and `libm`, a pure function of the direction, the bake, the stored layer and the lakes (CON-14).

use planet_core::hash::{hash_u64s, unit_f64};
use planet_core::Vec3;

/// The cross wavelengths of the grooves in metres, and the length they are averaged over along the downhill direction.
pub const CROSS_WAVELENGTHS_M: [f64; 3] = [30.0, 60.0, 120.0];
pub const ALONG_M: f64 = 180.0;
/// The slope (rise over run) under which the grooves are 0 (a floor) and the slope at which they are full.
pub const FLAT_SLOPE: f64 = 0.10;
pub const FULL_SLOPE: f64 = 0.35;
/// The step in metres of the finite differences that give the shown surface's gradient and curvature.
pub const STEP_M: f64 = 50.0;
/// The largest climate weight (frost-shattered, dry ground): the bounds widen by the amplitude times it.
pub const CLIMATE_MAX: f64 = 1.3;

/// The lever.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rough {
    /// The largest groove amplitude in metres (0: off).
    pub amp_m: f64,
    pub hard: bool,
    pub clim: bool,
}

impl Rough {
    pub const OFF: Rough = Rough { amp_m: 0.0, hard: true, clim: true };

    pub fn from_env() -> Rough {
        let on = |k: &str| std::env::var(k).is_ok_and(|v| v.trim() == "1");
        let amp =
            std::env::var("PLANET_SPIKE_ROUGH").ok().and_then(|v| v.trim().parse::<f64>().ok()).filter(|v| v.is_finite()).unwrap_or(0.0);
        Rough { amp_m: amp.clamp(0.0, 40.0), hard: !on("PLANET_SPIKE_ROUGH_NOHARD"), clim: !on("PLANET_SPIKE_ROUGH_NOCLIM") }
    }

    pub fn is_off(&self) -> bool {
        self.amp_m <= 0.0
    }

    /// The lever as one word: 0 while it is off, a hash of the values while it is on (it enters the field's keys).
    pub fn identity(&self) -> u64 {
        if self.is_off() {
            return 0;
        }
        hash_u64s(0x5e1e_0150, &[self.amp_m.to_bits(), u64::from(self.hard), u64::from(self.clim)]) | 1
    }

    /// The most the lever moves a height: the amplitude times the largest climate weight.
    pub fn max_move_m(&self) -> f64 {
        if self.is_off() {
            0.0
        } else {
            self.amp_m * CLIMATE_MAX
        }
    }
}

static OVERRIDE_SET: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static OVERRIDE: std::sync::Mutex<Rough> = std::sync::Mutex::new(Rough::OFF);

/// For tests only: the lever a process uses in place of the environment's; `None` goes back to the environment.
pub fn set_for_tests(r: Option<Rough>) {
    match r {
        Some(v) => {
            *OVERRIDE.lock().expect("the override") = v;
            OVERRIDE_SET.store(true, std::sync::atomic::Ordering::SeqCst);
        }
        None => OVERRIDE_SET.store(false, std::sync::atomic::Ordering::SeqCst),
    }
}

/// The lever of this process (read once from the environment, or a test's override).
pub fn switches() -> Rough {
    if OVERRIDE_SET.load(std::sync::atomic::Ordering::Relaxed) {
        return *OVERRIDE.lock().expect("the override");
    }
    static S: std::sync::OnceLock<Rough> = std::sync::OnceLock::new();
    *S.get_or_init(Rough::from_env)
}

fn smoothstep(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The weight from the slope (rise over run): 0 on flat floors, 1 on steep ground.
pub fn slope_weight(slope: f64) -> f64 {
    smoothstep(FLAT_SLOPE, FULL_SLOPE, slope)
}

/// The weight from the curvature across the slope, `cn = (e+ + e- - 2 e) / (2 h slope)`: `0.25 + 0.75 (0.5 + 0.5 tanh(2 cn))`, so a ridge keeps a quarter and a valley all.
pub fn curvature_weight(cn: f64) -> f64 {
    0.25 + 0.75 * (0.5 + 0.5 * libm::tanh(2.0 * cn))
}

/// The weight from the rock's hardness in `[0, 1]` (the lithology, GEN-116): 0 on soft rock (under 0.35), 1 on hard (from 0.75).
pub fn hardness_weight(h: f64) -> f64 {
    smoothstep(0.35, 0.75, h)
}

/// The weight from the climate: 0.5 to 1 with the precipitation (a wet mantle smooths: 1 under 300 mm a year, 0.5 over 1,500), times up to 1.3 where the mean temperature is low (frost shatters:
/// 1.3 under -5 degrees, 1 over 8).
pub fn climate_weight(precipitation_mm: f64, temperature_c: f64) -> f64 {
    let wet = 1.0 - 0.5 * smoothstep(300.0, 1500.0, precipitation_mm);
    let frost = 1.0 + (CLIMATE_MAX - 1.0) * (1.0 - smoothstep(-5.0, 8.0, temperature_c));
    wet * frost
}

fn quintic(t: f64) -> f64 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

/// Value noise in `[-1, 1]` of lattice `layer` at `p`, C2, a pure function of the lattice hash.
fn vnoise(layer: u64, p: Vec3) -> f64 {
    let (fx, fy, fz) = (libm::floor(p.x), libm::floor(p.y), libm::floor(p.z));
    let (tx, ty, tz) = (quintic(p.x - fx), quintic(p.y - fy), quintic(p.z - fz));
    let (ix, iy, iz) = (fx as i64, fy as i64, fz as i64);
    let c = |dx: i64, dy: i64, dz: i64| {
        unit_f64(hash_u64s(0x0150_0001, &[layer, (ix + dx) as u64, (iy + dy) as u64, (iz + dz) as u64])) * 2.0 - 1.0
    };
    let lerp = |a: f64, b: f64, t: f64| a + (b - a) * t;
    let x00 = lerp(c(0, 0, 0), c(1, 0, 0), tx);
    let x10 = lerp(c(0, 1, 0), c(1, 1, 0), tx);
    let x01 = lerp(c(0, 0, 1), c(1, 0, 1), tx);
    let x11 = lerp(c(0, 1, 1), c(1, 1, 1), tx);
    lerp(lerp(x00, x10, ty), lerp(x01, x11, ty), tz)
}

/// The groove pattern at `d` in `[-1, 1]`: ridged noise of the three cross wavelengths of the 3D position averaged over [`ALONG_M`] along the unit tangent `along` (the downhill direction) in five
/// taps, so the grooves run down the slope; positive where a groove lies. Continuous in `d` and `along`.
pub fn pattern(d: Vec3, radius_m: f64, along: Vec3) -> f64 {
    let ridged = |p: Vec3| {
        let mut v = 0.0;
        for (k, (wl, w)) in CROSS_WAVELENGTHS_M.iter().zip([0.2, 0.35, 0.45]).enumerate() {
            let n = vnoise(50 + k as u64, p * (radius_m / wl));
            let r = 1.0 - n.abs();
            v += w * (r * r * r);
        }
        v
    };
    let mut acc = 0.0;
    for (k, w) in [(-2.0, 0.1), (-1.0, 0.2), (0.0, 0.4), (1.0, 0.2), (2.0, 0.1)] {
        let off = along * (k * 0.5 * ALONG_M / radius_m);
        acc += w * ridged((d + off).normalized());
    }
    // The ridged value lies in [0, 1] with mean about 0.2 after averaging; centre it and scale to [-1, 1].
    ((acc - 0.2) * 2.5).clamp(-1.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    // spec: SPIKE-150
    #[test]
    fn the_weights_are_in_range_and_the_pattern_is_continuous_and_bounded() {
        assert_eq!((slope_weight(0.0), slope_weight(0.1), slope_weight(0.35), slope_weight(2.0)), (0.0, 0.0, 1.0, 1.0));
        assert!(curvature_weight(-5.0) >= 0.25 && curvature_weight(5.0) <= 1.0 && curvature_weight(0.0) > 0.5);
        assert_eq!((hardness_weight(0.2), hardness_weight(0.9)), (0.0, 1.0));
        let (dry_cold, wet_warm) = (climate_weight(100.0, -10.0), climate_weight(2000.0, 20.0));
        assert!((dry_cold - CLIMATE_MAX).abs() < 1e-12 && (wet_warm - 0.5).abs() < 1e-12);
        let r = 6_371_000.0;
        let d = Vec3::new(0.3, -0.5, 0.8).normalized();
        let along = d.cross(Vec3::new(0.0, 0.0, 1.0)).normalized();
        let (mut worst_step, mut prev) = (0.0f64, pattern(d, r, along));
        for k in 1..4000 {
            let p = (d + along * (f64::from(k) * 0.01 / r)).normalized();
            let v = pattern(p, r, along);
            assert!((-1.0..=1.0).contains(&v));
            worst_step = worst_step.max((v - prev).abs());
            prev = v;
        }
        assert!(worst_step < 0.05, "a step of {worst_step} between points 1 cm apart");
    }

    // spec: SPIKE-150
    #[test]
    fn the_lever_is_off_by_default_and_its_identity_follows_its_values() {
        assert!(Rough::OFF.is_off() && Rough::OFF.identity() == 0 && Rough::OFF.max_move_m() == 0.0);
        let a = Rough { amp_m: 8.0, hard: true, clim: true };
        let b = Rough { amp_m: 8.0, hard: false, clim: true };
        assert!(a.identity() != 0 && a.identity() != b.identity());
        assert!((a.max_move_m() - 8.0 * CLIMATE_MAX).abs() < 1e-12);
    }
}
