//! SPIKE-147: the latitude and longitude of the centre of a bench box of `regions.toml` (`tiles_per_edge` 128: level 7 tiles): `box_centre FACE I0 J0 I1 J1` (the tile indices, I1 and J1 inclusive).
use planet_core::cube::{face_to_direction, Face, TangentWarp};

fn main() {
    let a: Vec<f64> = std::env::args().skip(1).map(|v| v.parse().expect("a number")).collect();
    let (face, i0, j0, i1, j1) = (a[0] as u8, a[1], a[2], a[3], a[4]);
    let n = 128.0;
    let (s, t) = ((i0 + i1 + 1.0) / n - 1.0, (j0 + j1 + 1.0) / n - 1.0);
    let d = face_to_direction(&TangentWarp, Face(face), s, t);
    let (lat, lon) = d.lat_lon();
    println!("face {face} box ({i0}, {j0})..({i1}, {j1}): latitude {:.4} longitude {:.4}", lat.to_degrees(), lon.to_degrees());
}
