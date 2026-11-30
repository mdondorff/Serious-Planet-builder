//! The sun of a frame as the F9 files record it (VIEW-084): the local solar time at the camera, the declination, and the offset the viewer's sun
//! keys had moved the look's sun by (VIEW-054). One text line, `sun <local_hours> <declination_deg> <offset_h>`, in the path file and in the terrain
//! bundle; `capture-stills` reads it back, so an owner frame re-renders under its own light. GPU-free, `libm` (CON-14).

use planet_core::Vec3;

/// The line key of a sun record in a path file and in a bundle.
pub const SUN_KEY: &str = "sun";

/// The sun a frame was lit by.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SunRecord {
    /// Local solar time at the camera, hours in 0 to 24 (12: the sun on the camera's meridian); the sun of the frame, the offset included.
    pub local_hours: f64,
    /// The sun's declination, degrees.
    pub declination_deg: f64,
    /// The offset in hours the viewer's sun keys had added to the look's sun (informational: `local_hours` already holds it).
    pub offset_h: f64,
}

impl SunRecord {
    /// The record of the frame lit by `sun` (planet-fixed unit direction) seen from `position`, after the viewer moved the look's sun by `offset_h`.
    pub fn of(sun: [f32; 3], position: Vec3, offset_h: f64) -> SunRecord {
        let z = f64::from(sun[2]).clamp(-1.0, 1.0);
        // `rem_euclid` can return exactly 24.0 for a value a hair below 0: that is hour 0, which the reader accepts.
        let hours = crate::viewer::local_solar_hours(sun, position);
        SunRecord { local_hours: if hours >= 24.0 { 0.0 } else { hours }, declination_deg: libm::asin(z).to_degrees(), offset_h }
    }

    /// The text line, floats in Rust's shortest round-trip form.
    pub fn to_line(&self) -> String {
        format!("{SUN_KEY} {:?} {:?} {:?}", self.local_hours, self.declination_deg, self.offset_h)
    }

    /// Reads a `sun` line; a wrong count or a value that is no finite number is an error that names the line.
    pub fn from_line(line: &str) -> Result<SunRecord, String> {
        let t: Vec<&str> = line.split_whitespace().collect();
        let num =
            |s: &str| s.parse::<f64>().ok().filter(|v| v.is_finite()).ok_or_else(|| format!("'{line}': '{s}' is not a finite number"));
        match t.as_slice() {
            [SUN_KEY, h, d, o] => {
                let r = SunRecord { local_hours: num(h)?, declination_deg: num(d)?, offset_h: num(o)? };
                if !(0.0..24.0).contains(&r.local_hours) || !(-90.0..=90.0).contains(&r.declination_deg) {
                    return Err(format!("'{line}': local hours are in 0 to 24 and the declination within 90 degrees"));
                }
                Ok(r)
            }
            _ => Err(format!("'{line}': expected `{SUN_KEY} <local_hours> <declination_deg> <offset_h>`")),
        }
    }

    /// The first sun record of a path file or a bundle text: the `sun` line before the plan's `---` separator or the first sample; `None` when
    /// the file has none (a file made before VIEW-084).
    pub fn find(text: &str) -> Result<Option<SunRecord>, String> {
        let head = text.split_once("\n---\n").map_or(text, |(h, _)| h);
        head.lines().find(|l| l.split_whitespace().next() == Some(SUN_KEY)).map(SunRecord::from_line).transpose()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // spec: VIEW-084, TEST-180
    #[test]
    fn a_record_of_a_sun_and_a_position_gives_the_hours_and_the_declination_that_rebuild_the_sun() {
        // Noon at longitude 0, declination 20: the sun is in the meridian plane, 20 degrees above the equator.
        let sun = planet_frame_sun(12.0, 20.0);
        let at = Vec3::from_lat_lon(0.3, 0.0);
        let r = SunRecord::of(sun, at, 0.0);
        assert!((r.local_hours - 12.0).abs() < 1e-6 && (r.declination_deg - 20.0).abs() < 1e-5, "{r:?}");
        // A camera a quarter turn west (longitude -90) reads 6: the sun is 90 degrees east of it.
        let west = Vec3::from_lat_lon(0.0, (-90.0f64).to_radians());
        let r = SunRecord::of(sun, west, 0.0);
        assert!((r.local_hours - 6.0).abs() < 1e-6, "{r:?}");
        // The record rebuilds the sun the way `capture-stills` does: local hours at the eye's longitude.
        let rebuilt = planet_frame_sun(r.local_hours - (-90.0) / 15.0, r.declination_deg);
        for k in 0..3 {
            assert!((f64::from(rebuilt[k]) - f64::from(sun[k])).abs() < 1e-5, "axis {k}: {rebuilt:?} against {sun:?}");
        }
    }

    fn planet_frame_sun(hours: f64, declination_deg: f64) -> [f32; 3] {
        crate::look::shading::sun_direction(hours, declination_deg)
    }

    // spec: VIEW-084, TEST-180
    #[test]
    fn the_line_round_trips_bit_for_bit_and_a_bad_line_is_refused_with_its_text() {
        let r = SunRecord { local_hours: 13.000000000000002, declination_deg: 38.44, offset_h: 1.5 };
        assert_eq!(SunRecord::from_line(&r.to_line()).unwrap(), r);
        assert_eq!(r.to_line(), "sun 13.000000000000002 38.44 1.5");
        for bad in ["sun 13 38", "sun 13 38 x", "sun 25 0 0", "sun 12 91 0", "sun NaN 0 0", "moon 12 0 0"] {
            assert!(SunRecord::from_line(bad).unwrap_err().contains(bad), "{bad}");
        }
    }

    // spec: VIEW-084, TEST-180
    #[test]
    fn the_record_is_found_in_a_path_file_head_and_a_bundle_head_and_a_file_without_one_has_none() {
        let path = "planet-path 2\nwindow_ms 60000\nperiod_ms 100\nsun 13.0 38.44 0.0\nsamples 0\n";
        assert_eq!(SunRecord::find(path).unwrap().unwrap().declination_deg, 38.44);
        let bundle = "planet-terrain-repro 2\nseed 1\nsun 15.5 -10.0 2.5\ncamera 1 2 3\n---\nsun 1 2 3\n";
        let r = SunRecord::find(bundle).unwrap().unwrap();
        assert_eq!((r.local_hours, r.declination_deg, r.offset_h), (15.5, -10.0, 2.5), "the plan after --- is not read");
        assert_eq!(SunRecord::find("planet-path 1\nwindow_ms 60000\nperiod_ms 100\nsamples 0\n").unwrap(), None);
        assert!(SunRecord::find("planet-path 2\nsun 13 x 0\n").is_err());
    }
}
