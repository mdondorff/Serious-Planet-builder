//! The f64 twin of one octave of the ground detail (REND-076): the terrain shader's `gd_octave` with `gd_plane`, `gd_shear` and `gd_finish`, on the same integer cell, fraction, tile-local position, footprint, shift and salt.
//! The hash is integer arithmetic and the same on every device; the rest is the smoothstep value noise with analytic gradients that the shader evaluates in f32, so a test compares the shader's compute entry with this
//! function within a declared bound. Class: presentation data (ADR 0035): nothing here is stored, keyed or read back. The only call beyond integer and f64 arithmetic is `libm::floor`.

/// The value of one lattice corner from the xor of its three products: a short integer finaliser, a number in `[-1, 1)` (`gd_finish`).
pub fn finish(x: u32) -> f64 {
    let mut h = x;
    h ^= h >> 15;
    h = h.wrapping_mul(0x2c1b_3c6d);
    h ^= h >> 12;
    // The shader scales by the f32 constant 1.1920929e-7, which is exactly 2^-23.
    f64::from(h >> 8) / 8_388_608.0 - 1.0
}

/// The lattice of an octave in the plane, `(a, b, c, d)` of the integer matrix `[a b; c d]`: the even octaves are turned by 45 degrees (determinant 2), the odd ones are the plane's own (`gd_shear`).
pub fn shear(k: u32) -> [i32; 4] {
    if k & 1 == 0 {
        [1, -1, 1, 1]
    } else {
        [1, 0, 0, 1]
    }
}

/// The value noise on one plane of the lattice: the gradient (0 along the dropped axis `axis`) in xyz and the value in w, in lattice units (`gd_plane`). `base` is the integer cell, `q` the position in lattice units.
pub fn plane(base: [i32; 3], q: [f64; 3], k: u32, axis: u32) -> [f64; 4] {
    let pick = |v: [f64; 3]| match axis {
        0 => [v[1], v[2]],
        1 => [v[0], v[2]],
        _ => [v[0], v[1]],
    };
    let cell0 = match axis {
        0 => [base[1], base[2]],
        1 => [base[0], base[2]],
        _ => [base[0], base[1]],
    };
    let q0 = pick(q);
    let m = shear(k);
    let uv_cell = [
        m[0].wrapping_mul(cell0[0]).wrapping_add(m[1].wrapping_mul(cell0[1])),
        m[2].wrapping_mul(cell0[0]).wrapping_add(m[3].wrapping_mul(cell0[1])),
    ];
    let uv_q = [f64::from(m[0]) * q0[0] + f64::from(m[1]) * q0[1], f64::from(m[2]) * q0[0] + f64::from(m[3]) * q0[1]];
    let fl = [libm::floor(uv_q[0]), libm::floor(uv_q[1])];
    let u = [uv_q[0] - fl[0], uv_q[1] - fl[1]];
    let c = [uv_cell[0].wrapping_add(fl[0] as i32) as u32, uv_cell[1].wrapping_add(fl[1] as i32) as u32];
    let t = [u[0] * u[0] * (3.0 - 2.0 * u[0]), u[1] * u[1] * (3.0 - 2.0 * u[1])];
    let dt = [6.0 * u[0] * (1.0 - u[0]), 6.0 * u[1] * (1.0 - u[1])];
    let kx = (k.wrapping_add(1).wrapping_mul(0x9e37_79b1)) ^ (axis.wrapping_add(1).wrapping_mul(0xcb1a_b31f));
    let pu0 = c[0].wrapping_mul(0x8da6_b343);
    let pv0 = c[1].wrapping_mul(0xd816_3841) ^ kx;
    let pu1 = pu0.wrapping_add(0x8da6_b343);
    let pv1 = c[1].wrapping_mul(0xd816_3841).wrapping_add(0xd816_3841) ^ kx;
    let (c00, c10, c01, c11) = (finish(pu0 ^ pv0), finish(pu1 ^ pv0), finish(pu0 ^ pv1), finish(pu1 ^ pv1));
    let mix = |a: f64, b: f64, w: f64| a * (1.0 - w) + b * w;
    let value = mix(mix(c00, c10, t[0]), mix(c01, c11, t[0]), t[1]);
    let gu = dt[0] * mix(c10 - c00, c11 - c01, t[1]);
    let gv = dt[1] * mix(c01 - c00, c11 - c10, t[0]);
    let turn = if k & 1 == 0 { core::f64::consts::FRAC_1_SQRT_2 } else { 1.0 };
    let go = [turn * (f64::from(m[0]) * gu + f64::from(m[2]) * gv), turn * (f64::from(m[1]) * gu + f64::from(m[3]) * gv)];
    let grad = match axis {
        0 => [0.0, go[0], go[1]],
        1 => [go[0], 0.0, go[1]],
        _ => [go[0], go[1], 0.0],
    };
    [grad[0], grad[1], grad[2], value]
}

/// The footprint fade of an octave of shift `shift` and salt `k`: 1 while a pixel covers under 0.06 of the octave's cell, 0 from 0.25 (the turned lattice of the even octaves has cells smaller by the square root of 2).
pub fn fade(foot: f64, shift: u32, k: u32) -> f64 {
    let inv = 32.0 / f64::from(1u32 << shift);
    let x = foot * inv * if k & 1 == 0 { core::f64::consts::SQRT_2 } else { 1.0 };
    let t = ((x - 0.06) / (0.25 - 0.06)).clamp(0.0, 1.0);
    1.0 - t * t * (3.0 - 2.0 * t)
}

/// One octave of the ground detail (`gd_octave`): the gradient in xyz and the value in w, faded by the footprint `foot` (metres), at the position `cell` (the integer cell of the tile origin at 1/32 m) plus `frac` (its
/// fraction, in cells) plus `local` (the tile-local offset in metres). The octave's cell is `2^shift` of 1/32 m; `ax` weighs the three planes (the plane that drops axis 0, 1, 2).
pub fn octave(cell: [i32; 3], frac: [f64; 3], local: [f64; 3], foot: f64, shift: u32, k: u32, ax: [f64; 3]) -> [f64; 4] {
    let f = fade(foot, shift, k);
    if f <= 0.0 {
        return [0.0; 4];
    }
    let inv = 32.0 / f64::from(1u32 << shift);
    let base = [cell[0] >> shift, cell[1] >> shift, cell[2] >> shift];
    let rem = [cell[0] - (base[0] << shift), cell[1] - (base[1] << shift), cell[2] - (base[2] << shift)];
    let q = [0, 1, 2].map(|i| (f64::from(rem[i]) + frac[i]) / f64::from(1u32 << shift) + local[i] * inv);
    let mut nz = [0.0; 4];
    for (axis, w) in ax.iter().enumerate() {
        if *w > 0.0 {
            let p = plane(base, q, k, axis as u32);
            for i in 0..4 {
                nz[i] += w * p[i];
            }
        }
    }
    [nz[0] * f, nz[1] * f, nz[2] * f, nz[3] * f]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rng(seed: u64) -> impl FnMut() -> f64 {
        let mut state = seed;
        move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 11) as f64 / (1u64 << 53) as f64
        }
    }

    // spec: REND-076, TEST-217
    #[test]
    fn the_corner_values_and_the_planes_stay_inside_their_bounds() {
        let mut next = rng(3);
        let mut worst = 0.0f64;
        for _ in 0..20_000 {
            let x = (next() * 4294967296.0) as u32;
            let v = finish(x);
            assert!((-1.0..1.0).contains(&v), "the corner value {v} of {x:#x} is outside [-1, 1)");
            let base = [(next() * 2e6 - 1e6) as i32, (next() * 2e6 - 1e6) as i32, (next() * 2e6 - 1e6) as i32];
            let q = [next() * 3.0 - 1.0, next() * 3.0 - 1.0, next() * 3.0 - 1.0];
            for axis in 0..3 {
                for k in 0..4 {
                    let p = plane(base, q, k, axis);
                    assert!(p[3].abs() <= 1.0 + 1e-12, "the plane value {} is outside [-1, 1]", p[3]);
                    assert_eq!(p[axis as usize], 0.0, "the gradient has a component along the dropped axis");
                    worst = worst.max(p[0].abs()).max(p[1].abs()).max(p[2].abs());
                }
            }
        }
        // value noise of corners in [-1, 1) with the smoothstep: |d value / d q| is at most 1.5 x 2 = 3 per lattice axis, and 3 x 2 / sqrt 2 on the turned lattice's transposed axes
        assert!(worst <= 6.0, "a gradient of {worst} lattice units");
    }

    // spec: REND-076, TEST-217
    #[test]
    fn the_noise_is_anchored_to_the_world_whatever_cell_the_tile_origin_is_split_at() {
        let mut next = rng(8);
        for _ in 0..2000 {
            let cell = [(next() * 4e6 - 2e6) as i32, (next() * 4e6 - 2e6) as i32, (next() * 4e6 - 2e6) as i32];
            let (frac, local) = ([next(), next(), next()], [next() * 8.0 - 4.0, next() * 8.0 - 4.0, next() * 8.0 - 4.0]);
            let (shift, k) = ([0u32, 3, 6, 9][(next() * 4.0) as usize], (next() * 6.0) as u32);
            let ax = [0.0, 1.0, 0.0];
            let a = octave(cell, frac, local, 1e-4, shift, k, ax);
            // another tile whose origin cell is `n` cells further: its local offset is `n / 32` m less
            let n = (next() * 4096.0) as i32 - 2048;
            let moved = octave([cell[0] + n, cell[1] + n, cell[2] + n], frac, local.map(|l| l - f64::from(n) / 32.0), 1e-4, shift, k, ax);
            for i in 0..4 {
                assert!(
                    (a[i] - moved[i]).abs() < 1e-9,
                    "component {i} differs by {} between two splits of one world point (shift {shift}, k {k}, n {n})",
                    (a[i] - moved[i]).abs()
                );
            }
        }
    }

    // spec: REND-076, TEST-217
    #[test]
    fn the_gradient_is_the_derivative_of_the_value_on_every_plane_in_lattice_units() {
        let mut next = rng(21);
        let h = 1e-6;
        for _ in 0..3000 {
            let cell = [(next() * 2e5) as i32, (next() * 2e5) as i32, (next() * 2e5) as i32];
            let (frac, k, shift) = ([next(), next(), next()], (next() * 6.0) as u32, [0u32, 3, 6, 9][(next() * 4.0) as usize]);
            let local = [next() * 20.0, next() * 20.0, next() * 20.0];
            let dropped = (next() * 3.0) as usize;
            let mut ax = [0.0; 3];
            ax[dropped] = 1.0;
            let inv = 32.0 / f64::from(1u32 << shift);
            let at = octave(cell, frac, local, 0.0, shift, k, ax);
            // the even octaves' gradient is scaled by 1 / sqrt 2 on purpose (the tilt per octave does not depend on the turn of the lattice)
            let scale = if k & 1 == 0 { core::f64::consts::FRAC_1_SQRT_2 } else { 1.0 };
            for axis in (0..3).filter(|a| *a != dropped) {
                let (mut up, mut down) = (local, local);
                up[axis] += h / inv;
                down[axis] -= h / inv;
                let (a, b) = (octave(cell, frac, up, 0.0, shift, k, ax), octave(cell, frac, down, 0.0, shift, k, ax));
                let fd = scale * (a[3] - b[3]) / (2.0 * h);
                assert!((fd - at[axis]).abs() < 1e-5, "the gradient {} on axis {axis} of the plane dropping {dropped} differs from the finite difference {fd} (shift {shift}, k {k})", at[axis]);
            }
            assert_eq!(at[dropped], 0.0, "the gradient along the dropped axis is not 0");
        }
    }

    // spec: REND-076, TEST-217
    #[test]
    fn the_value_is_continuous_across_the_edges_of_the_lattice_cells() {
        let mut next = rng(34);
        for _ in 0..3000 {
            let cell = [(next() * 2e5) as i32, (next() * 2e5) as i32, (next() * 2e5) as i32];
            let (k, shift) = ((next() * 6.0) as u32, [0u32, 3, 6, 9][(next() * 4.0) as usize]);
            let inv = 32.0 / f64::from(1u32 << shift);
            let dropped = (next() * 3.0) as usize;
            let mut ax = [0.0; 3];
            ax[dropped] = 1.0;
            // a position whose lattice coordinate on one axis is a whole number (the remainder and the fraction 0), approached from both sides
            let axis = (dropped + 1 + (next() * 2.0) as usize) % 3;
            let n = (next() * 6.0).floor() - 3.0;
            let at = |d: f64| {
                let mut local = [0.37, 0.61, 0.83];
                local[axis] = (n + d) / inv;
                octave(
                    [(cell[0] >> shift) << shift, (cell[1] >> shift) << shift, (cell[2] >> shift) << shift],
                    [0.0; 3],
                    local,
                    0.0,
                    shift,
                    k,
                    ax,
                )
            };
            let (below, above) = (at(-1e-9), at(1e-9));
            // the neighbours' corners differ, so a jump would be of the order of the corner values
            assert!(
                (below[3] - above[3]).abs() < 1e-6,
                "the value jumps by {} across a cell edge (axis {axis}, shift {shift}, k {k})",
                (below[3] - above[3]).abs()
            );
        }
    }

    // spec: REND-076, TEST-217
    #[test]
    fn an_octave_fades_from_a_footprint_of_006_to_025_of_its_cell_and_is_skipped_beyond() {
        for shift in [0u32, 3, 6, 9] {
            let cell_m = f64::from(1u32 << shift) / 32.0;
            for k in 0..2u32 {
                let turn = if k == 0 { core::f64::consts::SQRT_2 } else { 1.0 };
                assert_eq!(fade(0.0, shift, k), 1.0);
                assert!((fade(0.06 * cell_m / turn, shift, k) - 1.0).abs() < 1e-12, "full at 0.06 of the cell");
                assert_eq!(fade(0.25 * cell_m / turn * 1.0001, shift, k), 0.0, "gone at 0.25 of the cell");
                let mut last = 1.0;
                for i in 0..=100 {
                    let f = fade(0.30 * cell_m / turn * f64::from(i) / 100.0, shift, k);
                    assert!(f <= last + 1e-15 && (0.0..=1.0).contains(&f), "the fade rises or leaves [0, 1] at step {i}");
                    last = f;
                }
                let skipped = octave([5, 6, 7], [0.5; 3], [0.1; 3], 0.26 * cell_m / turn, shift, k, [1.0, 0.0, 0.0]);
                assert_eq!(skipped, [0.0; 4], "an octave past 0.25 of its cell is skipped");
            }
        }
    }
}
