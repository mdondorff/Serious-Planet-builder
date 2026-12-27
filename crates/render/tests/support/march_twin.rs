//! The CPU twin of the shadow march (REND-049, TEST-258): the walk of `march.rs` over the clipmap in f32, statement by statement, without the cube
//! and the changed-cell flag. A change of the shader's walk changes this file with it.

/// A clipmap on the CPU: per level its window in world texels, its texel and its max mips, toroidal as the texture is.
pub struct Clip {
    pub texels: i32,
    pub levels: Vec<([i32; 4], f32)>,
    pub mips: Vec<Vec<Vec<f32>>>,
}

pub struct Sun {
    pub dir: [f32; 3],
    pub tan: f32,
}

pub struct Walk {
    pub penumbra_m: f32,
    pub max_m: f32,
    /// The height above which a ray ends (the shader's `min(ceiling, max(beyond, highest in the clipmap))`).
    pub end_m: f32,
}

fn slot(c: i32, n: i32) -> usize {
    c.rem_euclid(n) as usize
}

impl Clip {
    /// The levels centred on the anchor, `height(x, y, texel)` sampled at the texel centres.
    pub fn new(texels: i32, levels: usize, first_texel_m: f32, height: &dyn Fn(f32, f32, f32) -> f32) -> Clip {
        Clip::around([0.0, 0.0], texels, levels, first_texel_m, height)
    }

    /// The levels centred on a camera at `centre` in the anchor's plane, each on its own texel grid.
    pub fn around(centre: [f32; 2], texels: i32, levels: usize, first_texel_m: f32, height: &dyn Fn(f32, f32, f32) -> f32) -> Clip {
        let half = texels / 2;
        let mut out = Clip { texels, levels: Vec::new(), mips: Vec::new() };
        for k in 0..levels {
            let t = first_texel_m * (1u32 << k) as f32;
            let mut base = vec![0f32; (texels * texels) as usize];
            let (mx, my) = ((centre[0] / t).round() as i32, (centre[1] / t).round() as i32);
            for y in my - half..my + half {
                for x in mx - half..mx + half {
                    base[slot(y, texels) * texels as usize + slot(x, texels)] = height((x as f32 + 0.5) * t, (y as f32 + 0.5) * t, t);
                }
            }
            let mut mips = vec![base];
            let mut n = texels / 2;
            while n >= 1 {
                let parent = &mips[mips.len() - 1];
                let mut m = vec![0f32; (n * n) as usize];
                for y in 0..n {
                    for x in 0..n {
                        let mut best = f32::MIN;
                        for dy in -1..=2 {
                            for dx in -1..=2 {
                                best = best.max(parent[slot(2 * y + dy, 2 * n) * (2 * n) as usize + slot(2 * x + dx, 2 * n)]);
                            }
                        }
                        m[(y * n + x) as usize] = best;
                    }
                }
                mips.push(m);
                n /= 2;
            }
            out.levels.push(([mx - half, my - half, mx + half, my + half], t));
            out.mips.push(mips);
        }
        out
    }

    pub fn highest(&self) -> f32 {
        self.mips.iter().map(|m| m[m.len() - 1][0]).fold(f32::MIN, f32::max)
    }

    fn at(&self, k: usize, mip: i32, x: i32, y: i32) -> f32 {
        let n = self.texels >> mip;
        self.mips[k][mip as usize][slot(y, n) * n as usize + slot(x, n)]
    }

    fn usable(&self, k: usize, x: f32, y: f32) -> bool {
        let (w, t) = &self.levels[k];
        x >= (w[0] as f32 + 2.0) * t
            && x < (w[2] as f32 - 2.0) * t
            && y >= (w[1] as f32 + 2.0) * t
            && y < (w[3] as f32 - 2.0) * t
            && self.at(k, 0, (x / t).floor() as i32, (y / t).floor() as i32) > -1.0e29
    }

    /// The finest level that holds the point.
    fn level(&self, x: f32, y: f32) -> Option<usize> {
        (0..self.levels.len()).find(|&k| self.usable(k, x, y))
    }

    pub fn surface(&self, k: usize, x: f32, y: f32) -> f32 {
        let t = self.levels[k].1;
        let (fx, fy) = (x / t - 0.5, y / t - 0.5);
        let (ix, iy) = (fx.floor(), fy.floor());
        let (wx, wy) = (fx - ix, fy - iy);
        let (i, j) = (ix as i32, iy as i32);
        let mix = |a: f32, b: f32, w: f32| a * (1.0 - w) + b * w;
        let (a, b) = (mix(self.at(k, 0, i, j), self.at(k, 0, i + 1, j), wx), mix(self.at(k, 0, i, j + 1), self.at(k, 0, i + 1, j + 1), wx));
        mix(a, b, wy)
    }

    /// The ground on the finest level that holds the point.
    pub fn ground(&self, x: f32, y: f32) -> f32 {
        self.surface(self.level(x, y).expect("the point lies in the clipmap"), x, y)
    }

    /// (visibility, steps) of a receiver.
    pub fn march(&self, o: [f32; 3], sun: &Sun, w: &Walk) -> (f32, u32) {
        let s = sun.dir;
        let hl = (s[0] * s[0] + s[1] * s[1]).sqrt();
        let (dx, dy, slope) = (s[0] / hl, s[1] / hl, s[2] / hl);
        assert!(slope > sun.tan, "the twin is for a sun whose disc is above the horizon");
        let rise = w.end_m + 0.75 * sun.tan * self.levels[self.levels.len() - 1].1 - o[2];
        let end = (rise / slope).max((rise / (slope - sun.tan)).min(w.penumbra_m)).clamp(0.0, w.max_m);
        let tl0 = self.levels[self.level(o[0], o[1]).expect("the receiver lies in the clipmap")].1;
        let (mut tau, mut pen, mut steps, mut mip) = (0f32, 1.0e5f32, 0u32, 2i32);
        let mut crossed = (0u8, 0f32);
        for _ in 0..2048 {
            if tau > end {
                break;
            }
            let (x, y) = (o[0] + dx * tau, o[1] + dy * tau);
            let mut lv = self.level(x, y).expect("the ray ends inside the clipmap");
            let mut tl = self.levels[lv].1;
            let cs = tl * (1i32 << mip) as f32;
            // The cell of a coordinate, past the border the ray crossed last on that axis.
            let at = crossed.1 / cs;
            let rounding = 1.0e-6 * at.abs();
            let cell = |axis: u8, p: f32, d: f32| {
                let c = (p / cs).floor() as i32;
                if crossed.0 != axis {
                    c
                } else if d > 0.0 {
                    c.max((at + rounding).floor() as i32)
                } else {
                    c.min((at - rounding).ceil() as i32 - 1)
                }
            };
            let (cx, cy) = (cell(1, x, dx), cell(2, y, dy));
            let cross = |c: i32, p: f32, d: f32| {
                if d > 1.0e-9 {
                    ((c + 1) as f32 * cs - p) / d
                } else if d < -1.0e-9 {
                    (c as f32 * cs - p) / d
                } else {
                    9.0e5
                }
            };
            let (tx, ty) = (cross(cx, x, dx), cross(cy, y, dy));
            let dt = tx.min(ty).max(1.0e-3 * tl) + 1.0e-3 * tl;
            let far_side = |c: i32, d: f32| (if d > 0.0 { c + 1 } else { c }) as f32 * cs;
            let next = if tx <= ty { (1, far_side(cx, dx)) } else { (2, far_side(cy, dy)) };
            let (ex, ey) = (o[0] + dx * (tau + dt), o[1] + dy * (tau + dt));
            if mip > 0 && self.level(ex, ey) != Some(lv) {
                mip -= 1;
                if lv + 1 < self.levels.len() && self.usable(lv + 1, x, y) && self.usable(lv + 1, ex, ey) {
                    lv += 1;
                    tl = self.levels[lv].1;
                } else {
                    continue;
                }
            }
            let low = (o[2] + slope * tau).min(o[2] + slope * (tau + dt));
            let relax = 0.5 * tl * (1.0 - tau / (4.0 * tl)).clamp(0.0, 1.0) + tl0 * (1.0 - tau / (16.0 * tl0)).clamp(0.0, 1.0);
            let top = self.at(lv, mip, cx, cy) - relax;
            steps += 1;
            let dist = (tau + 0.5 * dt).max(1.0);
            let need = if tau < w.penumbra_m { sun.tan * dist } else { 0.0 };
            if low - top >= need {
                tau += dt;
                crossed = next;
                mip = (mip + 1).min(6);
            } else if mip > 0 {
                mip -= 1;
            } else {
                let g = self.surface(lv, x, y).max(self.surface(lv, 0.5 * (x + ex), 0.5 * (y + ey))).max(self.surface(lv, ex, ey)) - relax;
                let clearance = (low - g) / dist;
                if tau < w.penumbra_m {
                    pen = pen.min(clearance);
                } else if clearance < 0.0 {
                    pen = -1.0;
                }
                if pen <= -sun.tan {
                    return (0.0, steps);
                }
                tau += dt;
                crossed = next;
            }
        }
        (((pen + sun.tan) / (2.0 * sun.tan)).clamp(0.0, 1.0), steps)
    }
}
