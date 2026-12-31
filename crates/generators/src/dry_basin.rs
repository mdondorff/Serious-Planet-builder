//! The floor of enclosed ground below sea level (GEN-118), after Earth's dry basins (Qattara, Turpan, Danakil, Lake Eyre; GEBCO 2021): a scarp on one side, a long ramp on the other, a flat pan off
//! the middle, a few hills.
//!
//! The one-sided shape comes from the depth of the field read a way off against the low side: near one shore that read already lies deep in the basin, so the ground drops at the shore; near the
//! other it lies on land, so the ground falls slowly. Everything else is noise on that ramp. A function of the direction, the basin and the world's seed; `libm` only (CON-14).

use crate::enclosed::Basin;
use crate::height::layer_noise_turned;
use crate::shelf::DryFloor;
use planet_core::hash::hash_u64s;
use planet_core::{smoothstep, Vec3};

/// The layers of the basins' own draws and of the floor's noise.
const LAYER_DRAW: u64 = 0x5348_0010;
const LAYER_DRY: u64 = 0x5348_0011;
/// The shape of the rolling ground, by the wavelengths [`DryFloor::rolling_km`]: octave of the noise, stretch across the beds, share of the depth.
const ROLLING: [(u32, f64, f64); 4] = [(2, 1.6, 0.16), (3, 1.6, 0.10), (4, 1.3, 0.055), (5, 1.0, 0.03)];
/// The shape of the hills, by the wavelengths [`DryFloor::hills_km`]: as [`ROLLING`], the last the weight of the octave.
const HILLS: [(u32, f64, f64); 3] = [(0, 1.8, 1.0), (1, 1.0, 0.22), (7, 1.0, 0.1)];
/// The octave of the noise that holds the ground up in benches, at the wavelength [`DryFloor::hard_km`].
const HARD: u32 = 6;

/// The part of the axis along the surface under which the shift fades (about 17 degrees from the axis). Numerical.
const NEAR_AXIS: f64 = 0.3;

/// The draw `k` of the basin, in `[0, 1)`.
fn draw(seed: u64, basin: &Basin, k: u64) -> f64 {
    (hash_u64s(seed, &[LAYER_DRAW, u64::from(basin.cell), k]) >> 11) as f64 / (1u64 << 53) as f64
}

/// The axis of the basin's low side: the first draw that lies at least 30 degrees off the vertical of the basin at `at`, so that its part along the surface never vanishes in the basin.
fn low_side(seed: u64, basin: &Basin, at: Vec3) -> Vec3 {
    for k in 0..64 {
        let v = Vec3::new(draw(seed, basin, 16 + 3 * k) - 0.5, draw(seed, basin, 17 + 3 * k) - 0.5, draw(seed, basin, 18 + 3 * k) - 0.5);
        let up = v.dot(at);
        if v.dot(v) > 0.01 && up * up < 0.75 * v.dot(v) {
            return v.normalized();
        }
    }
    // 64 misses have a chance under 1e-30; any axis across the vertical will do.
    let other = if libm::fabs(at.x) < 0.5 { Vec3::new(1.0, 0.0, 0.0) } else { Vec3::new(0.0, 1.0, 0.0) };
    at.cross(other).normalized()
}

/// The deepest ground of the basin in metres: evenly in the logarithm between the least and the greatest depth, and in a small basin by its width.
pub fn deepest_m(p: &DryFloor, seed: u64, basin: &Basin, radius_km: f64) -> f64 {
    let any = p.least_depth_m * libm::pow(p.depth_m / p.least_depth_m, draw(seed, basin, 0));
    any.min(p.depth_per_km * width_km(basin, radius_km))
}

/// The root of the basin's area.
fn width_km(basin: &Basin, radius_km: f64) -> f64 {
    libm::sqrt(basin.size * 4.0 * core::f64::consts::PI) * radius_km
}

/// The floor in metres (at most 0) at `d`, where the field is `sea` deep. `wound` is `d` displaced by the noise of the coast, `at` a direction of the basin, `depth` reads the field's depth at another
/// direction (negative on land).
#[allow(clippy::too_many_arguments)]
pub fn floor_m(
    p: &DryFloor,
    seed: u64,
    radius_km: f64,
    basin: &Basin,
    at: Vec3,
    d: Vec3,
    wound: Vec3,
    sea: f64,
    depth: &dyn Fn(Vec3) -> f64,
) -> f64 {
    let sea = sea.max(0.0);
    if basin.size == 0.0 {
        return -p.puddle_m * smoothstep(0.0, p.puddle_depth, sea);
    }
    let axis = low_side(seed, basin, at);
    // Along the surface. In a basin wide enough to hold the axis itself the shift fades towards it, where no direction is the low one.
    let along = axis - d * axis.dot(d);
    let length = along.length();
    let shift = (p.shift_share * width_km(basin, radius_km)).min(p.shift_km) / radius_km / length.max(NEAR_AXIS);
    let (lee, own) = (depth((wound + along * shift).normalized()).max(0.0), depth(wound).max(0.0));
    let full = p.pan_share * basin.field_depth.max(p.scarp_depth);
    let t = (lee.max(p.far_side * own) / full).min(1.0);
    // The beds dip along the axis: the ground rolls in rises across it.
    let noise = |km: f64, (octave, stretch, weight): (u32, f64, f64)| {
        let q = d * (2.0 * radius_km / km);
        weight * layer_noise_turned(seed, LAYER_DRY, octave, q + axis * (q.dot(axis) * (stretch - 1.0)))
    };
    let rolling = p.rolling * ROLLING.iter().zip(p.rolling_km).map(|(o, km)| noise(km, *o)).sum::<f64>();
    let pan = smoothstep(0.75, 1.0, t + 0.5 * rolling);
    let ramp = 1.0 - (1.0 - t) * (1.0 - t) + rolling * (1.0 - 0.92 * pan);
    // Hard beds hold the ground up in benches, more in one place than in another.
    let q = ramp.clamp(0.0, 1.0) * p.benches;
    let bench = (libm::floor(q) + smoothstep(0.55, 1.0, q - libm::floor(q))) / p.benches;
    let hard = p.bench_weight * smoothstep(-0.2, 0.5, noise(p.hard_km, (HARD, 1.0, 1.0)));
    let ramp = ramp + (bench - ramp) * hard * (1.0 - pan);
    let high = HILLS.iter().zip(p.hills_km).map(|(o, km)| noise(km, *o)).sum::<f64>();
    let hills = p.hills * smoothstep(0.42, 0.95, high) * smoothstep(0.35, 0.65, draw(seed, basin, 4));
    // From the shore the ground falls within a few km, in bays and spurs.
    let scarp = smoothstep(0.0, p.scarp_depth, sea) * (0.35 + 0.65 * smoothstep(0.0, 2.5 * p.scarp_depth, own));
    -deepest_m(p, seed, basin, radius_km) * (ramp * scarp * (1.0 - hills)).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const R_KM: f64 = 6371.0;

    fn basin(cell: u32, wide_km: f64) -> Basin {
        Basin { size: wide_km * wide_km / (4.0 * core::f64::consts::PI * R_KM * R_KM), field_depth: 0.3, cell }
    }

    /// The floor of a round basin of 150 km radius around `c`, along the line through `c` at `angle`, every km from shore to shore.
    fn cut(p: &DryFloor, cell: u32, c: Vec3, angle: f64) -> Vec<f64> {
        let depth = |d: Vec3| (150.0 - libm::acos(d.dot(c).clamp(-1.0, 1.0)) * R_KM) * 0.002;
        let b = basin(cell, 266.0);
        let east = Vec3::new(-c.y, c.x, 0.0).normalized();
        let u = east * libm::cos(angle) + c.cross(east) * libm::sin(angle);
        (-150..=150)
            .map(|km| {
                let a = f64::from(km) / R_KM;
                let d = c * libm::cos(a) + u * libm::sin(a);
                floor_m(p, 7, R_KM, &b, c, d, d, depth(d), &depth)
            })
            .collect()
    }

    // spec: GEN-118
    #[test]
    fn a_dry_basin_drops_at_one_shore_and_rises_slowly_to_the_other() {
        // The plain shape without its noise.
        let p = DryFloor { rolling: 0.0, bench_weight: 0.0, hills: 0.0, ..DryFloor::earth() };
        let c = Vec3::new(0.6, -0.5, 0.4).normalized();
        for cell in 0..20 {
            // The distance from the shore to half the depth, at both ends of the cuts: the most unlike pair is that along the low side.
            let deep = deepest_m(&p, 7, &basin(cell, 266.0), R_KM);
            let far = |h: &[f64], back: bool| {
                let at = |k: usize| if back { h[h.len() - 1 - k] } else { h[k] };
                (0..h.len()).find(|&k| at(k) < -0.5 * deep).expect("half the depth is reached")
            };
            let ratio = (0..12)
                .map(|k| cut(&p, cell, c, f64::from(k) * core::f64::consts::PI / 12.0))
                .map(|h| (far(&h, false) as f64, far(&h, true) as f64))
                .map(|(a, b)| (a / b).max(b / a))
                .fold(0.0, f64::max);
            assert!(ratio > 2.0, "basin {cell}: the ramp is {ratio} times as long as the scarp");
        }
    }

    // spec: GEN-118
    #[test]
    fn dry_basins_differ_and_stay_between_the_shore_and_the_lowest_dry_land() {
        let p = DryFloor::earth();
        let c = Vec3::new(-0.3, 0.2, 0.9).normalized();
        let (mut low, mut high, mut half) = (f64::INFINITY, 0.0f64, 0.0);
        for cell in 0..40 {
            let h = cut(&p, cell, c, 0.7);
            let deep = -h.iter().copied().fold(0.0, f64::min);
            assert!(h.iter().all(|v| (-p.depth_m..=0.0).contains(v)), "basin {cell} reaches {deep} m");
            assert!(h[0] == 0.0 && h[300] == 0.0, "the shore stays: {} and {} m", h[0], h[300]);
            (low, high) = (low.min(deep), high.max(deep));
            // By area: a place on the cut stands for the ring through it.
            let ring = |k: usize| f64::from((k as i32 - 150).abs());
            let all: f64 = (0..=300).map(ring).sum();
            half += (0..=300).filter(|&k| h[k] < -0.5 * deep).map(ring).sum::<f64>() / all / 40.0;
        }
        assert!(low < 130.0 && high > 300.0, "their depths range from {low} to {high} m");
        // On Earth 32 to 72 % of the ground below sea level is deeper than half the depth (four basins).
        assert!((0.32..0.72).contains(&half), "{half} of the ground is deeper than half the depth");
        assert!(deepest_m(&p, 7, &basin(3, 20.0), R_KM) <= 60.0, "a small basin is shallow");
    }

    // spec: GEN-118
    #[test]
    fn the_wavelengths_of_the_dry_floor_are_parameters() {
        let earth = DryFloor::earth();
        let c = Vec3::new(-0.3, 0.2, 0.9).normalized();
        let cuts = |p: &DryFloor| (0..8).flat_map(|cell| cut(p, cell, c, 0.7)).collect::<Vec<f64>>();
        let here = cuts(&earth);
        for other in [
            DryFloor { rolling_km: [70.0, 30.0, 13.0, 9.0], ..earth },
            DryFloor { hills_km: [140.0, 22.0, 8.0], ..earth },
            DryFloor { hard_km: 60.0, ..earth },
        ] {
            let most = cuts(&other).iter().zip(&here).map(|(a, b)| libm::fabs(a - b)).fold(0.0, f64::max);
            assert!(most > 1.0, "{other:?} moves the floor by {most} m");
        }
        let small = |p: &DryFloor| floor_m(p, 7, R_KM, &basin(3, 0.0), c, c, c, 0.05, &|_| 0.05);
        assert_eq!((small(&earth), small(&DryFloor { puddle_m: 7.0, ..earth })), (-20.0, -7.0));
    }

    // spec: GEN-118
    #[test]
    fn a_basin_wide_enough_to_hold_its_axis_has_no_step_there() {
        let p = DryFloor::earth();
        // Deep enough for the ramp, not for the pan: there the shift would not show.
        let depth = |d: Vec3| 0.15 + 0.1 * libm::sin(9.0 * d.x) * libm::cos(7.0 * d.y);
        for cell in 0..30 {
            let b = Basin { size: 0.3, field_depth: 0.5, cell };
            let axis = low_side(7, &b, Vec3::new(0.0, 0.0, 1.0));
            let floor = |d: Vec3| floor_m(&p, 7, R_KM, &b, Vec3::new(0.0, 0.0, 1.0), d, d, depth(d), &depth);
            let here = floor(axis);
            for k in 0..8 {
                let a = f64::from(k) * core::f64::consts::FRAC_PI_4;
                let near = (axis + Vec3::new(libm::cos(a), libm::sin(a), 0.3) * 1.6e-7).normalized();
                let step = libm::fabs(floor(near) - here);
                assert!(step < 0.5, "basin {cell}: {step} m over 1 m at the axis");
            }
        }
    }

    // spec: GEN-118
    #[test]
    fn the_low_side_never_points_out_of_the_ground() {
        for cell in 0..5000u32 {
            let z = 1.0 - (2.0 * f64::from(cell) + 1.0) / 5000.0;
            let (r, a) = (libm::sqrt(1.0 - z * z), f64::from(cell) * 2.4);
            let at = Vec3::new(r * libm::cos(a), r * libm::sin(a), z);
            let axis = low_side(7, &basin(cell, 266.0), at);
            let along = (axis - at * axis.dot(at)).length();
            assert!(along > 0.499, "cell {cell}: {along} of the axis lies along the surface");
        }
    }
}
