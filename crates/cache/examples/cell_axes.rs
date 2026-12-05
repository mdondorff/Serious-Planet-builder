//! SPIKE (E4 attribution): the east and north components, in metres, of one L cell step along +i and +j of a face at a place (no world is opened).
//! Usage: `cell_axes FACE CELLS LAT LON`: prints the anchor's face cell and the (east, north) metres of a step of one cell along +i and +j.
use planet_core::cube::{direction_to_face, face_to_direction};
use planet_core::{Face, TangentWarp, Vec3};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (face, cells): (u8, f64) = (a[0].parse().unwrap(), a[1].parse().unwrap());
    let (lat, lon): (f64, f64) = (a[2].parse().unwrap(), a[3].parse().unwrap());
    let (la, lo) = (lat.to_radians(), lon.to_radians());
    let d = Vec3::new(la.cos() * lo.cos(), la.cos() * lo.sin(), la.sin());
    let (f, u, v) = direction_to_face(&TangentWarp, d);
    assert_eq!(f.0, face);
    let (ci, cj) = ((u + 1.0) / 2.0 * cells, (v + 1.0) / 2.0 * cells);
    let at = |i: f64, j: f64| face_to_direction(&TangentWarp, Face(face), 2.0 * i / cells - 1.0, 2.0 * j / cells - 1.0);
    let r = 6_371_000.0;
    let east = Vec3::new(-lo.sin(), lo.cos(), 0.0);
    let north = Vec3::new(-la.sin() * lo.cos(), -la.sin() * lo.sin(), la.cos());
    for (n, (di, dj)) in [("+i", (1.0, 0.0)), ("+j", (0.0, 1.0))] {
        let p = at(ci + di, cj + dj);
        println!("{n}: east {:.3} m north {:.3} m per cell", (p - d).dot(east) * r, (p - d).dot(north) * r);
    }
    println!("anchor face cell ({ci:.3}, {cj:.3})");
}
