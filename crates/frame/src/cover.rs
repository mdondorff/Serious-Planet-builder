//! The cover part of a terrain plan (ADR 0145 point 11, S-Instancing-2 X2, CON-03): which resident placement cells the frame draws and the light they are shaded
//! with. The instances themselves are resident data the renderer holds under a cell key (uploaded like a tile, `InstanceCell`); the plan names the keys, so a
//! recorded plan replays the same draw and a plan without the part (`None`, the default) has the text and hash it had before the part existed.

use crate::instances::{GrassRenderMode, INSTANCE_KIND_COUNT};
use planet_core::PlanetFixed;

/// One resident cell the frame draws.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CoverDraw {
    /// The cell's resident key (`cover_cell_key`).
    pub key: u64,
    /// The cell's f64 planet-fixed origin (CON-11: the renderer forms `origin - camera` in f64 and rounds once).
    pub origin: PlanetFixed,
    /// The instance count of the resident cell: a cell resident with another count is a stale upload and is not drawn.
    pub count: u32,
}

/// The cover of one frame.
#[derive(Clone, Debug, PartialEq)]
pub struct CoverPlan {
    pub draws: Vec<CoverDraw>,
    pub grass_mode: GrassRenderMode,
    /// The sun is the lit plan's (`LitPlan::sun_dir`). Scene-unit radiance of the direct sun on a surface facing it, and of the sky ambient on a surface facing up (look data, the lit plan's units).
    pub sun_rgb: [f32; 3],
    pub sky_rgb: [f32; 3],
    /// Distance thinning per kind (ADR 0145 point 9): the keep fraction falls from 1 at the start to 0 at the end.
    pub fade_start_m: [f32; INSTANCE_KIND_COUNT],
    pub fade_end_m: [f32; INSTANCE_KIND_COUNT],
}

fn h32(v: f32) -> String {
    format!("{:08x}", v.to_bits())
}

fn h64(v: f64) -> String {
    format!("{:016x}", v.to_bits())
}

fn p32(s: &str) -> Result<f32, String> {
    u32::from_str_radix(s, 16).map(f32::from_bits).map_err(|e| format!("bad f32 bits '{s}': {e}"))
}

fn p64(s: &str) -> Result<f64, String> {
    u64::from_str_radix(s, 16).map(f64::from_bits).map_err(|e| format!("bad f64 bits '{s}': {e}"))
}

fn p32s<const N: usize>(t: &[&str]) -> Result<[f32; N], String> {
    let v = t.iter().map(|s| p32(s)).collect::<Result<Vec<_>, _>>()?;
    <[f32; N]>::try_from(v).map_err(|v| format!("expected {N} f32 bit patterns, got {}", v.len()))
}

impl CoverPlan {
    /// The lines of the plan's cover part (no trailing newline): `cover` with the light and the thinning, one `cdraw` per cell.
    pub fn to_text(&self) -> String {
        let f3 = |v: &[f32; 3]| v.iter().map(|x| h32(*x)).collect::<Vec<_>>().join(" ");
        let f4 = |v: &[f32; INSTANCE_KIND_COUNT]| v.iter().map(|x| h32(*x)).collect::<Vec<_>>().join(" ");
        let mut s = format!(
            "cover {} sunrgb {} skyrgb {} fade_start {} fade_end {}\n",
            self.grass_mode.name(),
            f3(&self.sun_rgb),
            f3(&self.sky_rgb),
            f4(&self.fade_start_m),
            f4(&self.fade_end_m)
        );
        for d in &self.draws {
            s += &format!("cdraw {:016x} {} {} {} {}\n", d.key, h64(d.origin.0.x), h64(d.origin.0.y), h64(d.origin.0.z), d.count);
        }
        s.pop();
        s
    }

    /// Reads the lines [`to_text`](CoverPlan::to_text) writes (the first is the `cover` line).
    pub fn from_lines(lines: &[Vec<&str>]) -> Result<CoverPlan, String> {
        let mut plan: Option<CoverPlan> = None;
        for t in lines {
            match t.as_slice() {
                ["cover", mode, "sunrgb", _, _, _, "skyrgb", _, _, _, "fade_start", _, _, _, _, "fade_end", _, _, _, _] => {
                    let grass_mode = GrassRenderMode::parse(mode).ok_or_else(|| format!("unknown grass mode '{mode}'"))?;
                    plan = Some(CoverPlan {
                        draws: Vec::new(),
                        grass_mode,
                        sun_rgb: p32s::<3>(&t[3..6])?,
                        sky_rgb: p32s::<3>(&t[7..10])?,
                        fade_start_m: p32s::<INSTANCE_KIND_COUNT>(&t[11..15])?,
                        fade_end_m: p32s::<INSTANCE_KIND_COUNT>(&t[16..20])?,
                    });
                }
                ["cdraw", key, x, y, z, count] => {
                    let p = plan.as_mut().ok_or("a cdraw line before the cover line")?;
                    p.draws.push(CoverDraw {
                        key: u64::from_str_radix(key, 16).map_err(|e| format!("bad cover key '{key}': {e}"))?,
                        origin: PlanetFixed(planet_core::Vec3::new(p64(x)?, p64(y)?, p64(z)?)),
                        count: count.parse().map_err(|e| format!("bad cover count '{count}': {e}"))?,
                    });
                }
                other => return Err(format!("cannot parse cover plan line '{}'", other.join(" "))),
            }
        }
        plan.ok_or_else(|| "no cover line".to_string())
    }
}

/// The resident key of a placement cell: the cell's tile id folded with the placement identity, so a cell placed under another table, seed or version
/// is another key (ADR 0145 point 7). The caller supplies the identity words (`planet_generators::cover::placement_identity_words` and GEN-221's).
pub fn cover_cell_key(cell_raw: u64, identity: u64) -> u64 {
    planet_core::hash::hash_u64s(0x636f_7665, &[cell_raw, identity])
}

#[cfg(test)]
mod tests {
    use super::*;
    use planet_core::Vec3;

    // spec: REND-096
    #[test]
    fn the_cover_part_round_trips_through_its_text() {
        let plan = CoverPlan {
            draws: vec![
                CoverDraw { key: 0x1234_5678_9abc_def0, origin: PlanetFixed(Vec3::new(1.0e6, -2.5, 6.371e6)), count: 4096 },
                CoverDraw { key: 7, origin: PlanetFixed(Vec3::new(0.0, 0.0, 0.0)), count: 0 },
            ],
            grass_mode: GrassRenderMode::Geometry,
            sun_rgb: [1.0, 0.95, 0.9],
            sky_rgb: [0.1, 0.12, 0.2],
            fade_start_m: [80.0, 80.0, 25.0, 25.0],
            fade_end_m: [120.0, 120.0, 45.0, 45.0],
        };
        let text = plan.to_text();
        let lines: Vec<Vec<&str>> = text.lines().map(|l| l.split_whitespace().collect()).collect();
        assert_eq!(CoverPlan::from_lines(&lines).unwrap(), plan);
        assert!(CoverPlan::from_lines(&[vec!["cdraw", "1", "0", "0", "0", "1"]]).is_err());
    }

    // spec: REND-096
    #[test]
    fn the_cell_key_follows_the_cell_and_the_identity() {
        assert_ne!(cover_cell_key(1, 5), cover_cell_key(2, 5));
        assert_ne!(cover_cell_key(1, 5), cover_cell_key(1, 6));
        assert_eq!(cover_cell_key(1, 5), cover_cell_key(1, 5));
    }
}

#[cfg(test)]
mod plan_tests {
    use super::*;
    use crate::{plan_terrain, scripted_views, LodParams, TerrainPlan, TerrainRequest, TerrainView};
    use planet_core::Vec3;

    fn base() -> TerrainPlan {
        let (_, camera) = scripted_views(6_371_000.0, 4.0 / 3.0, 1)[3];
        let lod = LodParams { cells: 16, viewport_h_px: 96.0, tau_px: 2.5, max_level: 26, ..LodParams::earth_1080p() };
        plan_terrain(&TerrainRequest { camera, size: (128, 96), view: TerrainView::Level, lod, face_mapping: "tangent-v1".into(), seed: 1 })
            .unwrap()
    }

    fn part(count: u32) -> CoverPlan {
        CoverPlan {
            draws: vec![CoverDraw { key: 9, origin: PlanetFixed(Vec3::new(1.0, 2.0, 6.4e6)), count }],
            grass_mode: GrassRenderMode::Geometry,
            sun_rgb: [0.3, 0.3, 0.3],
            sky_rgb: [0.04, 0.05, 0.08],
            fade_start_m: [250.0, 150.0, 25.0, 25.0],
            fade_end_m: [400.0, 250.0, 45.0, 45.0],
        }
    }

    // spec: REND-096
    #[test]
    fn a_plan_with_the_cover_part_round_trips_and_changes_its_hash_and_a_plan_without_one_is_what_it_was() {
        let plain = base();
        assert!(!plain.to_text().contains("cover") && !plain.to_text().contains("cdraw"), "a plan without the part has no cover line");
        assert_eq!(TerrainPlan::from_text(&plain.to_text()).unwrap().cover, None);
        let mut with = plain.clone();
        with.cover = Some(part(7));
        assert!(with.to_text().contains("\ncover ") && with.to_text().contains("\ncdraw "));
        assert_eq!(TerrainPlan::from_text(&with.to_text()).unwrap(), with, "the part is lost in the plan text");
        assert_ne!(with.plan_hash(), plain.plan_hash(), "the cover does not enter the hash");
        let mut other = plain.clone();
        other.cover = Some(part(8));
        assert_ne!(with.plan_hash(), other.plan_hash(), "two covers with another count share a hash");
    }
}
