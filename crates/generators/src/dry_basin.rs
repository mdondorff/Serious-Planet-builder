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

/// The widths over which the floor bends where two rules meet: the two reads of the ramp, as a share of the field depth of the pan, and the ramp at the full depth. Without them the ground is cut
/// level with an edge, and an edge stored on a lattice comes out as steps along the lattice. Numerical.
const BEND: (f64, f64) = (0.08, 0.05);
/// The height of the ramp at which the rolling ground has half its strength. Numerical: the ground stays under the shore without a cut.
const LOW_RAMP: f64 = 0.15;

/// The larger of `a` and `b`, over the width `w` without an edge; above both.
fn larger(a: f64, b: f64, w: f64) -> f64 {
    0.5 * (a + b + libm::sqrt((a - b) * (a - b) + w * w))
}

/// `x` from 0 held under 1 without an edge: 0 at 0, rising everywhere.
fn under_one(x: f64) -> f64 {
    1.0 - larger(1.0 - x, 0.0, BEND.1) / larger(1.0, 0.0, BEND.1)
}

/// From 0 at 0 towards 1, a half at `half`, without an edge where it ends: it nears 1 and does not reach it.
fn rise(x: f64, half: f64) -> f64 {
    let x = x.max(0.0);
    x * x / (x * x + half * half)
}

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
/// direction (negative on land). The ground lies at least `least_m` deep, and falls on from there.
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
    least_m: f64,
    depth: &dyn Fn(Vec3) -> f64,
) -> f64 {
    let sea = sea.max(0.0);
    if basin.size == 0.0 {
        return -least_m - (p.puddle_m - least_m).max(0.0) * rise(sea, 0.5 * p.puddle_depth);
    }
    let axis = low_side(seed, basin, at);
    // Along the surface. In a basin wide enough to hold the axis itself the shift fades towards it, where no direction is the low one.
    let along = axis - d * axis.dot(d);
    let length = along.length();
    let shift = (p.shift_share * width_km(basin, radius_km)).min(p.shift_km) / radius_km / length.max(NEAR_AXIS);
    let (lee, own) = (depth((wound + along * shift).normalized()), depth(wound));
    let full = p.pan_share * basin.field_depth.max(p.scarp_depth);
    let t = 1.0 - larger(1.0 - larger(larger(lee / full, p.far_side * own / full, BEND.0), 0.0, BEND.0), 0.0, BEND.0);
    // The beds dip along the axis: the ground rolls in rises across it.
    let noise = |km: f64, (octave, stretch, weight): (u32, f64, f64)| {
        let q = d * (2.0 * radius_km / km);
        weight * layer_noise_turned(seed, LAYER_DRY, octave, q + axis * (q.dot(axis) * (stretch - 1.0)))
    };
    let rolling = p.rolling * ROLLING.iter().zip(p.rolling_km).map(|(o, km)| noise(km, *o)).sum::<f64>();
    let pan = smoothstep(0.75, 1.0, t + 0.5 * rolling);
    let plain = 1.0 - (1.0 - t) * (1.0 - t);
    let ramp = under_one(plain * libm::exp(rolling * (1.0 - 0.92 * pan) / (plain + LOW_RAMP)));
    // Hard beds hold the ground up in benches, more in one place than in another.
    let q = ramp * p.benches;
    let bench = (libm::floor(q) + smoothstep(0.55, 1.0, q - libm::floor(q))) / p.benches;
    // In a small basin a bench would be narrower than the bake's lattice can hold.
    let wide = smoothstep(p.bench_basin_km.0, p.bench_basin_km.1, width_km(basin, radius_km));
    let hard = p.bench_weight * wide * smoothstep(-0.2, 0.5, noise(p.hard_km, (HARD, 1.0, 1.0)));
    let ramp = ramp + (bench - ramp) * hard * (1.0 - pan);
    let high = HILLS.iter().zip(p.hills_km).map(|(o, km)| noise(km, *o)).sum::<f64>();
    // Round tops: a hill nears the shore's height, and is not cut level there.
    let hills = p.hills * rise(high - 0.42, 0.25) * smoothstep(0.35, 0.65, draw(seed, basin, 4));
    // From the shore the ground falls within a few km, in bays and spurs.
    let scarp = rise(sea, 0.5 * p.scarp_depth) * (0.35 + 0.65 * rise(own, 1.25 * p.scarp_depth));
    -least_m - (deepest_m(p, seed, basin, radius_km) - least_m).max(0.0) * ramp * scarp * (1.0 - hills)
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
                floor_m(p, 7, R_KM, &b, c, d, d, depth(d), 0.0, &depth)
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
        let small = |p: &DryFloor| floor_m(p, 7, R_KM, &basin(3, 0.0), c, c, c, 0.05, 5.0, &|_| 0.05);
        assert!((-20.0..-18.0).contains(&small(&earth)) && (-7.0..-6.0).contains(&small(&DryFloor { puddle_m: 7.0, ..earth })));
    }

    // spec: GEN-118
    #[test]
    fn the_dry_floor_is_nowhere_cut_level() {
        // Level ground ends in an edge, and an edge stored on a lattice comes out as steps along the lattice.
        let p = DryFloor::earth();
        let c = Vec3::new(-0.3, 0.2, 0.9).normalized();
        for cell in 0..40 {
            for angle in [0.0, 0.7, 1.9] {
                let h = cut(&p, cell, c, angle);
                let level = h[1..300].windows(2).filter(|w| w[0] == w[1]).count();
                assert_eq!(level, 0, "basin {cell}: {level} of 298 km of the cut are level");
            }
        }
    }

    // spec: GEN-118
    #[test]
    fn a_small_basin_has_no_benches_and_a_wide_one_has() {
        let p = DryFloor::earth();
        let c = Vec3::new(-0.3, 0.2, 0.9).normalized();
        let floor =
            |p: &DryFloor, wide: f64, cell: u32| floor_m(p, 7, R_KM, &basin(cell, wide), c, c, c, 0.08, 5.0, &|d| 0.08 + 0.1 * (d.x - c.x));
        let plain = DryFloor { bench_weight: 0.0, ..p };
        assert!((0..40).all(|cell| floor(&p, 50.0, cell) == floor(&plain, 50.0, cell)), "no benches at a width of 50 km");
        assert!((0..40).any(|cell| floor(&p, 266.0, cell) != floor(&plain, 266.0, cell)), "benches at a width of 266 km");
    }

    // spec: GEN-118
    #[test]
    fn the_dry_floor_has_no_edge_and_the_least_depth_is_part_of_it() {
        let p = DryFloor::earth();
        let c = Vec3::new(-0.3, 0.2, 0.9).normalized();
        let u = Vec3::new(-c.y, c.x, 0.0).normalized();
        // A round basin of 150 km radius in a field without an edge of its own.
        let depth = |d: Vec3| 0.3 - (d - c).dot(d - c) * (0.3 * R_KM * R_KM / (150.0 * 150.0));
        for cell in 0..24 {
            let floor = |m: f64, least: f64| {
                let a = m / 1000.0 / R_KM;
                let d = c * libm::cos(a) + u * libm::sin(a);
                floor_m(&p, 7, R_KM, &basin(cell, 266.0), c, d, d, depth(d), least, &depth)
            };
            let h: Vec<f64> = (-7400..=7400).map(|k| floor(f64::from(k) * 20.0, 5.0)).collect();
            assert!(h.iter().all(|v| (-p.depth_m..=-5.0).contains(v)), "basin {cell}: not between 5 m and the lowest dry land");
            // An edge keeps its change of slope however close one looks; a bend loses it.
            let at = (1..h.len() - 1).max_by(|a, b| {
                let bend = |k: usize| libm::fabs(h[k - 1] - 2.0 * h[k] + h[k + 1]);
                bend(*a).total_cmp(&bend(*b))
            });
            let m = (at.expect("places") as f64 - 7400.0) * 20.0;
            let sharp =
                (-20..=20).map(|k| m + f64::from(k)).map(|m| libm::fabs(floor(m - 1.0, 5.0) - 2.0 * floor(m, 5.0) + floor(m + 1.0, 5.0)));
            let sharp = sharp.fold(0.0, f64::max);
            assert!(sharp < 3e-4, "basin {cell}, {m} m: the slope changes by {sharp} within 1 m");
        }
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
            let floor = |d: Vec3| floor_m(&p, 7, R_KM, &b, Vec3::new(0.0, 0.0, 1.0), d, d, depth(d), 0.0, &depth);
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
