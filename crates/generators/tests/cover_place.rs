//! Tier A: the cover placement field `place(cell)` and `cover_density(d)` (ADR 0145, S-Instancing-2 X1; IC1, IC2, IC9 of `docs/design/instancing-testability.md`) and
//! the X2 census as tests (grass in a rock footprint is 0, density across a cube-face edge, no grid, the cell-edge rule). Synthetic worlds only: the placement
//! function reads a world through `CoverInputs`, so every oracle here is a field written out in the test.

use std::collections::BTreeMap;

use planet_core::cube::{direction_to_face, face_to_direction, TangentWarp};
use planet_core::{Face, TileId, Vec3};
use planet_generators::cover::place::{
    cell_spherical_area_m2, placement_level_for_edge, stencil_uv, tier_level, BORDER_BETA, IMPLEMENTATION_ID, LATTICE_INTERVALS,
};
use planet_generators::cover::{
    candidate_dirs, cover_density, density_lattice, instance_bits, place, thin_keep, CoverClass, CoverInputs, CoverKind, CoverKindTable,
    CoverParams, PlacedCell, PlacedInstance, Tier,
};
use planet_world_def::surface_material::{channel_index, Response, SurfaceMaterialTable};

pub const R: f64 = 6_371_000.0;
pub const SEED: u64 = 7;
pub const NI: f64 = f64::NEG_INFINITY;
pub const PI: f64 = f64::INFINITY;
pub const FLAT: [f64; 11] = [1.0, 300.0, 0.0, 12.0, 900.0, 0.4, 0.5, 0.6, 0.0, 0.0, 0.5];

type Field<T> = Box<dyn Fn(Vec3) -> T + Sync>;

/// A world written out as four functions of a direction.
pub struct Synth {
    pub drivers: Field<([f64; 11], Option<usize>)>,
    pub height: Field<f64>,
    pub liquid: Field<f64>,
    pub slope: Field<f64>,
}

impl Synth {
    pub fn flat() -> Self {
        Self { drivers: Box::new(|_| (FLAT, None)), height: Box::new(|_| 300.0), liquid: Box::new(|_| 0.0), slope: Box::new(|_| 1.0) }
    }
    fn with_drivers(mut self, f: impl Fn(Vec3) -> ([f64; 11], Option<usize>) + Sync + 'static) -> Self {
        self.drivers = Box::new(f);
        self
    }
}

impl CoverInputs for Synth {
    fn drivers(&self, d: Vec3) -> Result<([f64; 11], Option<usize>), String> {
        Ok((self.drivers)(d))
    }
    fn height_m(&self, d: Vec3) -> Result<f64, String> {
        Ok((self.height)(d))
    }
    fn liquid_depth_m(&self, d: Vec3) -> Result<f64, String> {
        Ok((self.liquid)(d))
    }
    fn slope_cos(&self, d: Vec3) -> Result<f64, String> {
        Ok((self.slope)(d))
    }
}

pub fn resp(channel: &str, at: [f64; 4], breakup: f64) -> Response {
    Response { channel: channel_index(channel).expect("a GEN-221 channel"), at, breakup }
}

pub fn compat(pairs: &[(u16, f64)]) -> BTreeMap<u16, f64> {
    pairs.iter().copied().collect()
}

#[allow(clippy::too_many_arguments)]
pub fn kind(
    id: u16,
    name: &str,
    class: CoverClass,
    spacing_m: f64,
    footprint_m: f64,
    slope_max_k: f64,
    compat: BTreeMap<u16, f64>,
    responses: Vec<Response>,
) -> CoverKind {
    CoverKind {
        id,
        name: name.into(),
        class,
        sub_tier: 0,
        spacing_m,
        footprint_m,
        slope_max_k,
        compat,
        responses,
        dist: Default::default(),
    }
}

fn cos_deg(d: f64) -> f64 {
    libm::cos(d.to_radians())
}

/// The X2 table: rock class {boulder, scree from 30 degrees}, ground cover {grass clump}.
pub fn x2_table() -> CoverKindTable {
    let dry = resp("liquid_depth_m", [NI, NI, 0.0, 0.05], 0.0);
    CoverKindTable {
        kinds: vec![
            kind(1, "boulder", CoverClass::Rock, 6.0, 1.5, 45.0, compat(&[(1, 0.9), (2, 0.6), (3, 0.25), (4, 0.12), (5, 0.1)]), vec![dry]),
            kind(
                2,
                "scree",
                CoverClass::Rock,
                6.0,
                0.5,
                42.0,
                compat(&[(2, 1.0), (1, 0.8), (3, 0.2)]),
                vec![resp("slope_cos", [cos_deg(42.0), cos_deg(38.0), cos_deg(33.0), cos_deg(30.0)], 0.02), dry],
            ),
            kind(
                3,
                "grass_clump",
                CoverClass::GroundCover,
                1.0,
                0.25,
                35.0,
                compat(&[(4, 1.0), (10, 0.8), (3, 0.6), (5, 0.15), (2, 0.05)]),
                vec![resp("temperature_c", [-6.0, 0.0, 34.0, 42.0], 2.0), resp("precipitation_mm", [60.0, 200.0, PI, PI], 40.0), dry],
            ),
        ],
        rules: BTreeMap::new(),
        ..Default::default()
    }
}

/// The X2 table plus a shrub (rock above shrub above ground cover).
fn three_class_table() -> CoverKindTable {
    let mut t = x2_table();
    t.kinds.push(kind(
        5,
        "low_shrub",
        CoverClass::Shrub,
        4.0,
        0.5,
        28.0,
        compat(&[(10, 1.0), (4, 0.85), (3, 0.65)]),
        vec![
            resp("temperature_c", [0.0, 6.0, 30.0, 38.0], 2.0),
            resp("precipitation_mm", [350.0, 700.0, PI, PI], 120.0),
            resp("soil_depth_m", [0.15, 0.45, PI, PI], 0.05),
            resp("liquid_depth_m", [NI, NI, 0.0, 0.05], 0.0),
        ],
    ));
    t.kinds.sort_by_key(|k| k.id);
    t
}

pub fn without_class(t: &CoverKindTable, class: CoverClass) -> CoverKindTable {
    CoverKindTable { kinds: t.kinds.iter().filter(|k| k.class != class).cloned().collect(), rules: t.rules.clone(), ..Default::default() }
}

pub fn tier(class: CoverClass) -> Tier {
    Tier { class, sub: 0 }
}

pub fn params<'a>(radius_m: f64, mat: &'a SurfaceMaterialTable, table: &'a CoverKindTable) -> CoverParams<'a> {
    CoverParams { radius_m, seed: SEED, materials: mat, table }
}

pub fn level(class: CoverClass) -> u8 {
    tier_level(R, tier(class))
}

pub fn centre() -> Vec3 {
    face_to_direction(&TangentWarp, Face(0), 0.123, -0.071)
}

/// A gnomonic tangent frame at a patch centre: metres east and north.
pub struct Frame {
    pub up: Vec3,
    pub east: Vec3,
    pub north: Vec3,
}

impl Frame {
    pub fn new(c: Vec3) -> Self {
        let up = c.normalized();
        let east = Vec3::new(0.0, 0.0, 1.0).cross(up).normalized();
        Self { up, east, north: up.cross(east).normalized() }
    }
    pub fn xy(&self, d: Vec3) -> (f64, f64) {
        let p = d * (1.0 / d.dot(self.up));
        (p.dot(self.east) * R, p.dot(self.north) * R)
    }
}

/// A meadow plain in the west rising into a 38-degree rock flank in the east, in patch-local metres.
fn flank_height(d: Vec3) -> f64 {
    let (x, y) = Frame::new(centre()).xy(d);
    let ramp = ((x - 10.0 + 6.0 * libm::sin(y / 17.0)) / 8.0).clamp(-30.0, 30.0);
    0.78 * 8.0 * libm::log(1.0 + libm::exp(ramp))
}

/// The slope cosine of `height` at `d` over a finite-difference baseline in metres (a test's choice of the slope source).
fn slope_fd(height: &dyn Fn(Vec3) -> f64, d: Vec3, baseline_m: f64) -> f64 {
    slope_fd_r(height, d, R, baseline_m)
}

/// [`slope_fd`] on a body of `radius` metres.
fn slope_fd_r(height: &dyn Fn(Vec3) -> f64, d: Vec3, radius: f64, baseline_m: f64) -> f64 {
    let up = d.normalized();
    let refv = if up.y.abs() < 0.9 { Vec3::new(0.0, 1.0, 0.0) } else { Vec3::new(1.0, 0.0, 0.0) };
    let east = refv.cross(up).normalized();
    let north = up.cross(east).normalized();
    let e = baseline_m / radius;
    let step = 2.0 * e * radius;
    let de = (height((up + east * e).normalized()) - height((up - east * e).normalized())) / step;
    let dn = (height((up + north * e).normalized()) - height((up - north * e).normalized())) / step;
    let n = (up - east * de - north * dn).normalized();
    n.dot(up).clamp(-1.0, 1.0)
}

pub fn flank_world() -> Synth {
    Synth {
        drivers: Box::new(|d| {
            let s = slope_fd(&flank_height, d, 38.0);
            ([s, 600.0 + flank_height(d), 0.0, 11.0, 900.0, 0.4, 0.5, 0.6, 0.0, 0.0, 0.5], None)
        }),
        height: Box::new(flank_height),
        liquid: Box::new(|_| 0.0),
        slope: Box::new(|d| slope_fd(&flank_height, d, 4.8)),
    }
}

pub fn cells_around(c: Vec3, lvl: u8, half: i64) -> Vec<TileId> {
    let base = TileId::from_direction(&TangentWarp, c, lvl);
    let mut v = Vec::new();
    for dy in -half..=half {
        for dx in -half..=half {
            v.push(TileId::new(base.face(), lvl, (i64::from(base.x()) + dx) as u32, (i64::from(base.y()) + dy) as u32).unwrap());
        }
    }
    v
}

pub fn place_all(w: &dyn CoverInputs, p: CoverParams<'_>, cells: &[TileId], t: Tier) -> Vec<PlacedCell> {
    cells.iter().map(|&c| place(w, p, c, t).unwrap()).collect()
}

pub fn all(cells: &[PlacedCell]) -> Vec<&PlacedInstance> {
    cells.iter().flat_map(|c| c.instances.iter()).collect()
}

pub fn bits_of(cells: &[PlacedCell]) -> Vec<u64> {
    cells.iter().flat_map(|c| instance_bits(&c.instances)).collect()
}

pub fn chord_m(a: Vec3, b: Vec3) -> f64 {
    (a - b).length() * R
}

// ---- IC1: the table

// spec: GEN-240, IC1
#[test]
fn a_barren_table_places_nothing_and_a_table_is_refused_naming_its_fault() {
    let mat = SurfaceMaterialTable::earth();
    let barren = CoverKindTable::barren();
    assert_eq!(barren.refusal(Some(&mat)), None);
    assert!(barren.kinds.is_empty() && barren.tiers().is_empty());
    let w = Synth::flat();
    for class in CoverClass::ALL {
        let cell = cells_around(centre(), level(class), 0)[0];
        let r = place(&w, params(R, &mat, &barren), cell, tier(class)).unwrap();
        assert!(r.instances.is_empty() && r.candidate_count == 0, "{class:?}: a barren body placed cover");
    }
    assert!(cover_density(&w, params(R, &mat, &barren), centre()).unwrap().is_empty());

    let t = three_class_table();
    assert_eq!(t.refusal(Some(&mat)), None);
    let bad = |edit: &dyn Fn(&mut CoverKindTable)| {
        let mut b = t.clone();
        edit(&mut b);
        b.refusal(Some(&mat)).expect("a refusal")
    };
    assert!(bad(&|b| {
        b.kinds[0].compat.insert(1, 1.5);
    })
    .contains("[0, 1]"));
    assert!(bad(&|b| {
        b.kinds[0].compat.insert(999, 0.5);
    })
    .contains("unknown surface material"));
    assert!(bad(&|b| b.kinds[0].spacing_m = 0.0).contains("spacing_m"));
    assert!(bad(&|b| b.kinds[0].footprint_m = -1.0).contains("footprint_m"));
    assert!(bad(&|b| b.kinds[0].slope_max_k = 91.0).contains("slope_max_k"));
    assert!(bad(&|b| b.kinds[0].responses[0].at = [0.5, 0.6, 0.9, PI]).contains("open ends"));
    assert!(bad(&|b| b.kinds[1].id = 1).contains("strictly increasing"));
    assert!(bad(&|b| {
        b.rules.entry(0).or_default().insert(1, 9.0);
    })
    .contains("scale"));
    // The hash follows the content and not an empty rule.
    let mut edited = t.clone();
    edited.kinds[0].footprint_m = 1.6;
    assert_ne!(edited.content_hash(), t.content_hash());
    let mut empty_rule = t.clone();
    empty_rule.rules.insert(0, BTreeMap::new());
    assert_eq!(empty_rule.content_hash(), t.content_hash());
    // Rank order: rock above shrub above ground cover; a coarser sub-tier above a finer one.
    assert_eq!(t.tiers(), [tier(CoverClass::Rock), tier(CoverClass::Shrub), tier(CoverClass::GroundCover)]);
    assert!(Tier { class: CoverClass::Rock, sub: 0 } < Tier { class: CoverClass::Rock, sub: 1 });
    assert!(Tier { class: CoverClass::Rock, sub: 3 } < Tier { class: CoverClass::Shrub, sub: 0 });
}

// ---- suitability

// spec: GEN-240, ADR 0145 point 5
#[test]
fn a_tier_sum_is_one_at_most_per_stencil_and_the_gates_zero_a_kind() {
    let mat = SurfaceMaterialTable::earth();
    let t = three_class_table();
    let p = params(R, &mat, &t);
    let d = centre();
    for slope in [0.65, 0.78, 0.86, 0.96, 0.995, 1.0] {
        for temp in [-10.0, 1.0, 12.0, 26.0] {
            for precip in [80.0, 450.0, 1500.0] {
                for fill in [0.0, 0.3] {
                    let drivers = [slope, 500.0, 0.0, temp, precip, 0.5, 0.45, 0.6, fill, 0.1, 0.5];
                    let mut w = Synth::flat().with_drivers(move |_| (drivers, None));
                    w.slope = Box::new(move |_| slope);
                    for c in cover_density(&w, p, d).unwrap() {
                        assert!(c.total.is_finite() && c.total <= 1.0 + 1e-12, "{:?} total {}", c.tier, c.total);
                        assert!(c.kinds.iter().all(|(_, u)| u.is_finite() && (0.0..=1.0).contains(u)), "{c:?}");
                    }
                }
            }
        }
    }
    // A warm moist meadow: grass thrives; a 34-degree slope is above the shrub's cutoff (28 degrees) and not the boulder's (45).
    // (One class at a time: a higher class's footprint at `d` would zero the density, ADR 0145 point 6.)
    let grass_only = without_class(&without_class(&t, CoverClass::Rock), CoverClass::Shrub);
    let shrub_only = without_class(&without_class(&t, CoverClass::Rock), CoverClass::GroundCover);
    let meadow = Synth::flat().with_drivers(|_| ([0.98, 350.0, 0.0, 14.0, 950.0, 0.65, 0.55, 0.65, 0.05, 0.02, 0.5], None));
    let dens = cover_density(&meadow, params(R, &mat, &grass_only), d).unwrap();
    assert!(dens[0].total > 0.5, "grass on a meadow: {:?}", dens[0]);
    let shrub_flat = cover_density(&meadow, params(R, &mat, &shrub_only), d).unwrap();
    assert!(shrub_flat[0].total > 0.5, "a shrub on a meadow: {:?}", shrub_flat[0]);
    let mut steep = Synth::flat().with_drivers(|_| ([0.98, 350.0, 0.0, 14.0, 950.0, 0.65, 0.55, 0.65, 0.05, 0.02, 0.5], None));
    // A 34-degree ramp: the cutoff reads the height (ADR 0145 point 5 option (d)).
    steep.height = Box::new(|d| libm::tan(34f64.to_radians()) * Frame::new(centre()).xy(d).0);
    let shrub = cover_density(&steep, params(R, &mat, &shrub_only), d).unwrap();
    assert!(shrub[0].total == 0.0, "the shrub's cutoff of 28 degrees: {:?}", shrub[0]);
    let grass_steep = cover_density(&steep, params(R, &mat, &grass_only), d).unwrap();
    assert!(grass_steep[0].total > 0.0, "grass stays under its 35-degree cutoff on a 34-degree slope: {:?}", grass_steep[0]);
    // Liquid, and a liquid depth that is not a number, exclude every kind.
    for liquid in [0.02, f64::INFINITY, f64::NAN] {
        let mut wet = Synth::flat();
        wet.liquid = Box::new(move |_| liquid);
        assert!(
            cover_density(&wet, p, d).unwrap().iter().all(|c| c.total == 0.0 && c.kinds.iter().all(|(_, u)| *u == 0.0)),
            "liquid {liquid}"
        );
    }
}

// spec: GEN-240, GEN-241, ADR 0147 point 6 (neutral terms: ADR 0145's placement, bit for bit on the same stencil)
#[test]
fn neutral_terms_change_no_bit_and_every_term_changes_the_key() {
    let mat = SurfaceMaterialTable::earth();
    let plain = without_class(&three_class_table(), CoverClass::GroundCover);
    // A zero gain on a mask, a zero-width ring and scale marks that are off are neutral: the same instances to the bit, a different table identity.
    let mut zero = plain.clone();
    zero.groups.push(("g0".into(), planet_generators::cover::MaskParams { scale_m: 20.0, phi: 0.3, salt: 77 }));
    for k in &mut zero.kinds {
        k.dist.g = 0.0;
        k.dist.mask = planet_generators::cover::MaskSource::Group(0);
    }
    assert!(zero.refusal(Some(&mat)).is_none(), "{:?}", zero.refusal(Some(&mat)));
    assert_ne!(plain.content_hash(), zero.content_hash());
    let w = Synth::flat();
    for class in [CoverClass::Rock, CoverClass::Shrub] {
        let tr = tier(class);
        let cells = cells_around(centre(), level(class), 1);
        let a = place_all(&w, params(R, &mat, &plain), &cells, tr);
        let b = place_all(&w, params(R, &mat, &zero), &cells, tr);
        assert!(all(&a).len() > 20, "{class:?}: {} instances", all(&a).len());
        assert_eq!(bits_of(&a), bits_of(&b), "{class:?}");
    }
}

// ---- IC2: place(cell)

// spec: GEN-241, IC2, CON-14, CON-30
#[test]
fn place_is_bit_exact_on_one_and_four_threads_in_any_partition_and_order() {
    let mat = SurfaceMaterialTable::earth();
    let t = three_class_table();
    let p = params(R, &mat, &t);
    let w = flank_world();
    for class in CoverClass::ALL {
        let tr = tier(class);
        let cells = cells_around(centre(), level(class), 1);
        let one = bits_of(&place_all(&w, p, &cells, tr));
        assert!(!one.is_empty(), "{class:?}: nothing placed on the patch");
        let chunks: Vec<Vec<TileId>> = cells.chunks(cells.len().div_ceil(4)).map(<[TileId]>::to_vec).collect();
        let many: Vec<u64> = std::thread::scope(|s| {
            let hs: Vec<_> = chunks.iter().map(|ch| s.spawn(|| place_all(&w, p, ch, tr))).collect();
            hs.into_iter().flat_map(|h| bits_of(&h.join().unwrap())).collect()
        });
        assert_eq!(one, many, "{class:?}: 1 and 4 threads differ");
        // Reverse order, a cell at a time: the same bits per cell.
        for (c, expect) in cells.iter().zip(place_all(&w, p, &cells, tr)) {
            assert_eq!(instance_bits(&place(&w, p, *c, tr).unwrap().instances), instance_bits(&expect.instances));
        }
        let mut reversed = cells.clone();
        reversed.reverse();
        let mut back = place_all(&w, p, &reversed, tr);
        back.reverse();
        assert_eq!(bits_of(&back), one, "{class:?}: the order of the cells changed a bit");
    }
    // A cell of the wrong level is refused, naming it.
    let wrong = TileId::from_direction(&TangentWarp, centre(), level(CoverClass::Rock) + 1);
    assert!(place(&w, p, wrong, tier(CoverClass::Rock)).unwrap_err().contains("placement level"));
}

// spec: GEN-241, IC2, CON-30
#[test]
fn candidates_per_area_are_equal_at_a_face_centre_an_edge_and_a_corner_on_three_radii() {
    let mat = SurfaceMaterialTable::earth();
    let t = x2_table();
    let w = Synth::flat();
    for &radius in &[1_000_000.0, R, 15_000_000.0] {
        let p = params(radius, &mat, &t);
        let tr = tier(CoverClass::Rock);
        let lvl = tier_level(radius, tr);
        let n = 1u32 << lvl;
        let mut density = Vec::new();
        for (x, y) in [(n / 2, n / 2), (n - 1, n / 2), (n - 1, n - 1)] {
            let cell = TileId::new(Face(0), lvl, x, y).unwrap();
            let r = place(&w, p, cell, tr).unwrap();
            assert!(r.candidate_count > 100, "R {radius} level {lvl}: {}", r.candidate_count);
            density.push(r.candidate_count as f64 / (r.area_m2 / 1e6));
        }
        let (hi, lo) = (density.iter().copied().fold(0.0f64, f64::max), density.iter().copied().fold(f64::INFINITY, f64::min));
        assert!((hi - lo) / hi < 0.02, "R {radius}: candidates per km2 {density:?}");
    }
    // The spherical area is exact: the six faces sum to the sphere and a parent is its four children, at fine levels too.
    let total: f64 = (0..6u8).map(|f| cell_spherical_area_m2(TileId::new(Face(f), 0, 0, 0).unwrap(), R)).sum();
    assert!((total - 4.0 * core::f64::consts::PI * R * R).abs() / total < 1e-12);
    for lvl in [22u8, 25] {
        let n = f64::from(1u32 << lvl);
        let parent = TileId::new(Face(0), lvl, (n * 0.7) as u32, (n * 0.65) as u32).unwrap();
        let kids: f64 = parent.children().unwrap().into_iter().map(|c| cell_spherical_area_m2(c, R)).sum();
        assert!((cell_spherical_area_m2(parent, R) - kids).abs() / kids < 1e-6, "level {lvl}");
    }
    assert!(placement_level_for_edge(R, 128.0) > placement_level_for_edge(R, 512.0));
}

// spec: GEN-241, IC2, ADR 0145 point 5
#[test]
fn the_density_lattice_is_bit_identical_along_a_shared_edge_inside_a_face_and_across_a_cube_face() {
    let mat = SurfaceMaterialTable::earth();
    let t = three_class_table();
    let p = params(R, &mat, &t);
    let w =
        Synth::flat().with_drivers(|d| ([0.96, 300.0, 0.0, 10.0 + 12.0 * d.y, 700.0 + 400.0 * d.x, 0.5, 0.5, 0.6, 0.0, 0.0, 0.5], None));
    let tr = tier(CoverClass::Shrub);
    let lvl = level(CoverClass::Shrub);
    let stride = LATTICE_INTERVALS + 1;
    let cx = 1u32 << (lvl - 1);
    let (left, right) = (TileId::new(Face(2), lvl, cx - 1, cx).unwrap(), TileId::new(Face(2), lvl, cx, cx).unwrap());
    let (a, b) = (density_lattice(&w, p, left, tr).unwrap(), density_lattice(&w, p, right, tr).unwrap());
    for iy in 0..stride {
        assert_eq!(a[iy * stride + LATTICE_INTERVALS], b[iy * stride], "row {iy}");
    }
    // Across a face seam: every node of the east edge of the last cell of a face is a node of its neighbour on the other face.
    let seam = TileId::new(Face(0), 6, 63, 10).unwrap();
    let across = seam.neighbor(&TangentWarp, planet_core::Side::East);
    assert_ne!(across.face(), seam.face());
    let lvl6 = |c: TileId| {
        // The tier's level is not 6: the lattice is a function of the cell only, so ask with a table whose tier level is that of the cell.
        let mut small =
            CoverKindTable { kinds: t.kinds_of(tr).into_iter().cloned().collect(), rules: BTreeMap::new(), ..Default::default() };
        small.kinds.iter_mut().for_each(|k| k.spacing_m = 1.0);
        density_lattice(&w, params(R, &mat, &small), c, tr).unwrap()
    };
    let (sa, sb) = (lvl6(seam), lvl6(across));
    let mut matched = 0;
    for iy in 0..stride {
        let node = &sa[iy * stride + LATTICE_INTERVALS];
        if sb.iter().any(|m| m == node) {
            matched += 1;
        }
    }
    assert_eq!(matched, stride, "every node on the seam must appear bit for bit in the neighbour across the face edge");
}

/// A kept instance with what the border rule's radius needs: its cell, direction, rank and the cell's area and candidate count.
struct Kept {
    cell: TileId,
    dir: Vec3,
    rank: f64,
    radius_m: f64,
}

/// The kept instances of `placed` with the border rule's radius at their stencil index (ADR 0147 point 8): the index is found from the cell's stencil.
fn kept_with_radius(p: CoverParams<'_>, placed: &[PlacedCell], tr: Tier) -> Vec<Kept> {
    let mut out = Vec::new();
    for c in placed {
        let dirs = candidate_dirs(p, c.cell, tr);
        let index: std::collections::HashMap<[u64; 3], usize> =
            dirs.iter().enumerate().map(|(i, d)| ([d.x.to_bits(), d.y.to_bits(), d.z.to_bits()], i)).collect();
        for i in &c.instances {
            let idx = index[&[i.dir.x.to_bits(), i.dir.y.to_bits(), i.dir.z.to_bits()]];
            let radius_m = BORDER_BETA * libm::sqrt(c.area_m2 / (2.0 * libm::sqrt(3.0) * (idx + 1) as f64));
            out.push(Kept { cell: c.cell, dir: i.dir, rank: (idx as f64 + 0.5) / c.candidate_count as f64, radius_m });
        }
    }
    out
}

/// The kept pairs of different cells closer than the loser's radius (the loser: the higher rank, or at an equal rank the higher cell id).
fn close_pairs_cross_cell(items: &[Kept]) -> usize {
    let reach = items.iter().map(|k| k.radius_m).fold(0.0, f64::max).max(1e-3);
    let key = |d: Vec3| [(d.x * R / reach).floor() as i64, (d.y * R / reach).floor() as i64, (d.z * R / reach).floor() as i64];
    let mut grid: std::collections::HashMap<[i64; 3], Vec<usize>> = std::collections::HashMap::new();
    for (i, k) in items.iter().enumerate() {
        grid.entry(key(k.dir)).or_default().push(i);
    }
    let mut n = 0;
    for (i, a) in items.iter().enumerate() {
        let k = key(a.dir);
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    for &j in grid.get(&[k[0] + dx, k[1] + dy, k[2] + dz]).into_iter().flatten() {
                        let b = &items[j];
                        if j > i && a.cell != b.cell {
                            let loser = if (a.rank, a.cell.raw()) > (b.rank, b.cell.raw()) { a } else { b };
                            if chord_m(a.dir, b.dir) < loser.radius_m {
                                n += 1;
                            }
                        }
                    }
                }
            }
        }
    }
    n
}

// spec: GEN-241, X2 census (cell edges), ADR 0145 point 3 (the cell-edge rule)
#[test]
fn on_uniform_ground_there_is_no_density_step_no_in_cell_pattern_and_no_close_pair_across_a_cell_edge() {
    let mat = SurfaceMaterialTable::earth();
    let t = x2_table();
    let p = params(R, &mat, &t);
    let w = Synth::flat();
    let tr = tier(CoverClass::GroundCover);
    let cells = cells_around(centre(), level(CoverClass::GroundCover), 3);
    let placed = place_all(&w, p, &cells, tr);
    let edge = libm::sqrt(placed[0].area_m2);
    let frame = Frame::new(centre());
    let items: Vec<(TileId, Vec3)> = placed.iter().flat_map(|c| c.instances.iter().map(move |i| (c.cell, i.dir))).collect();
    // Strip along the borders against the interior of whole cells: density ratio near 1; an 8 x 8 histogram of in-cell positions: chi-square per dof near 1.
    let strip = 1.0;
    let (mut n_strip, mut n_int, mut considered) = (0usize, 0usize, 0usize);
    let mut hist = [0usize; 64];
    for c in &placed {
        let ok = c.instances.iter().all(|i| {
            let (x, y) = frame.xy(i.dir);
            x.abs() < 3.5 * edge && y.abs() < 3.5 * edge
        });
        if !ok {
            continue;
        }
        let (_, s0, s1, t0, t1) = (c.cell.face(), c.cell.bounds().0, c.cell.bounds().1, c.cell.bounds().2, c.cell.bounds().3);
        for i in &c.instances {
            let (_, s, t) = direction_to_face(&TangentWarp, i.dir);
            let (u, v) = ((s - s0) / (s1 - s0), (t - t0) / (t1 - t0));
            let de = u.min(1.0 - u).min(v).min(1.0 - v) * edge;
            if de < strip {
                n_strip += 1;
            } else if de >= 2.0 * strip {
                n_int += 1;
            }
            hist[((v * 8.0) as usize).min(7) * 8 + ((u * 8.0) as usize).min(7)] += 1;
            considered += 1;
        }
    }
    let w_ = strip / edge;
    let (a_strip, a_int) = (1.0 - (1.0 - 2.0 * w_) * (1.0 - 2.0 * w_), (1.0 - 4.0 * w_) * (1.0 - 4.0 * w_));
    let ratio = (n_strip as f64 / a_strip) / (n_int as f64 / a_int);
    let expect = considered as f64 / 64.0;
    let chi2 = hist.iter().map(|&c| (c as f64 - expect) * (c as f64 - expect) / expect).sum::<f64>() / 63.0;
    eprintln!(
        "X2 flat grass: strip/interior {ratio:.3}, chi2/dof {chi2:.3}, {} instances in {} cells of {edge:.1} m",
        items.len(),
        cells.len()
    );
    assert!((ratio - 1.0).abs() < 0.06, "a density step at the cell borders: {ratio}");
    assert!(chi2 < 1.5, "a pattern inside the cell: {chi2}");
    // The border rule: no kept pair of different cells closer than the loser's radius.
    let kept = kept_with_radius(p, &placed, tr);
    assert_eq!(close_pairs_cross_cell(&kept), 0, "a kept pair across a cell edge closer than the loser's radius");
}

// spec: GEN-241, X2 census (cube corner), ADR 0145 point 3 (the cell-edge rule at a cube corner)
#[test]
fn the_cell_edge_rule_holds_at_a_cube_corner_and_across_a_face_edge() {
    let mat = SurfaceMaterialTable::earth();
    let t = x2_table();
    let p = params(R, &mat, &t);
    let w = Synth::flat();
    let tr = tier(CoverClass::GroundCover);
    let lvl = level(CoverClass::GroundCover);
    let n = 1u32 << lvl;
    for (x, y) in [(n - 1, n - 1), (n - 1, n / 2)] {
        let c = TileId::new(Face(0), lvl, x, y).unwrap();
        let mut cells = c.neighbors8();
        cells.push(c);
        let placed = place_all(&w, p, &cells, tr);
        let kept = kept_with_radius(p, &placed, tr);
        assert!(kept.len() > 3000, "{} instances", kept.len());
        assert_eq!(close_pairs_cross_cell(&kept), 0, "cell ({x}, {y})");
    }
}

// ---- IC9

// spec: GEN-241, GEN-242, IC9 (the physical cutoff, ADR 0145 point 5 option (d))
#[test]
fn a_curved_lake_shoreline_and_a_steep_ledge_inside_one_cell_exclude_exactly_at_three_radii() {
    let mat = SurfaceMaterialTable::earth();
    let mut t = x2_table();
    // A shrub kind whose physical cutoff is 28 degrees, and the same kind with the cutoff off (90 degrees).
    let shrub = |max_deg: f64| {
        kind(
            5,
            "low_shrub",
            CoverClass::Shrub,
            4.0,
            0.5,
            max_deg,
            compat(&[(10, 1.0), (4, 0.85), (3, 0.65)]),
            vec![resp("liquid_depth_m", [NI, NI, 0.0, 0.05], 0.0)],
        )
    };
    t.kinds.push(shrub(28.0));
    let mut off = x2_table();
    off.kinds.push(shrub(90.0));
    let tr = tier(CoverClass::Shrub);
    for radius in [1_737_000.0, R, 15_000_000.0] {
        let p = params(radius, &mat, &t);
        let lvl = tier_level(radius, tr);
        let cx = 1u32 << (lvl - 1);
        let cell = TileId::new(Face(0), lvl, cx, cx).unwrap();
        let c = cell.center_direction(&TangentWarp);
        let lake_centre = (c + Vec3::new(0.0, 15.0 / radius, 0.0)).normalized();
        let lake = move |d: Vec3| {
            let dist = d.angle_to(lake_centre);
            if dist < 18.0 / radius {
                (18.0 / radius - dist) * radius * 0.25
            } else {
                0.0
            }
        };
        let ledge_z = c.z - 12.0 / radius;
        // A 5 m step over about 3 m: a slope above 45 degrees through the cell's middle, in a flat cell of level 13 or finer.
        let ledge = move |d: Vec3| {
            let x = (((d.z - ledge_z) * radius + 1.5) / 3.0).clamp(0.0, 1.0);
            350.0 + 5.0 * x * x * (3.0 - 2.0 * x)
        };
        let world = || {
            let mut w = Synth::flat().with_drivers(|_| ([0.98, 350.0, 0.0, 14.0, 950.0, 0.65, 0.55, 0.65, 0.05, 0.02, 0.5], None));
            w.height = Box::new(ledge);
            w.liquid = Box::new(lake);
            // GEN-221's slope over its lattice (38 m on the Earth, 10 m on the Moon) does not see a 5 m ledge; the cutoff does not read it.
            w.slope = Box::new(move |d| slope_fd_r(&ledge, d, radius, 19.0 * radius / R));
            w
        };
        let strict = place(&world(), p, cell, tr).unwrap();
        assert!(!strict.instances.is_empty(), "R {radius}: the flat dry part of the cell holds shrubs");
        for i in &strict.instances {
            assert_eq!(lake(i.dir), 0.0, "R {radius}: an instance stands in the lake");
            let fine = slope_fd_r(&ledge, i.dir, radius, planet_generators::cover::place::CUTOFF_BASELINE_M);
            assert!(
                fine >= cos_deg(28.0) - 1e-12,
                "R {radius}: an upright shrub stands on the ledge: slope {:.1} degrees",
                libm::acos(fine).to_degrees()
            );
        }
        // The test has power: with the cutoff off, shrubs stand on the ledge, and the lake still excludes.
        let open = place(&world(), params(radius, &mat, &off), cell, tr).unwrap();
        let on_ledge = open.instances.iter().filter(|i| slope_fd_r(&ledge, i.dir, radius, 1.5) < cos_deg(28.0)).count();
        assert!(on_ledge > 0, "R {radius}: with the cutoff off nothing stands on the ledge: the oracle is empty");
        assert!(open.instances.iter().all(|i| lake(i.dir) == 0.0));
        assert!(strict.instances.len() < open.instances.len());
        // cover_density applies the same test: at a point on the ledge it is 0 with the cutoff and positive without.
        let on = open.instances.iter().find(|i| slope_fd_r(&ledge, i.dir, radius, 1.5) < cos_deg(28.0)).unwrap().dir;
        let with = cover_density(&world(), p, on).unwrap();
        let without = cover_density(&world(), params(radius, &mat, &off), on).unwrap();
        let shrub_total = |d: &[planet_generators::cover::CoverDensity]| d.iter().find(|c| c.tier == tr).unwrap().total;
        assert_eq!(shrub_total(&with), 0.0, "R {radius}");
        assert!(shrub_total(&without) > 0.0, "R {radius}");
    }
}

// ---- the slope seam and the cutoff

// spec: GEN-242, ADR 0145 point 5 option (d) (the seam is the suitability's slope; the cutoff reads the height)
#[test]
fn the_seam_is_the_suitability_slope_only_and_the_cutoff_reads_the_height() {
    let mat = SurfaceMaterialTable::earth();
    let t = x2_table();
    let p = params(R, &mat, &t);
    let cell = cells_around(centre(), level(CoverClass::Rock), 0)[0];
    let tr = tier(CoverClass::Rock);
    let drivers_with = |slope: f64| {
        move |_: Vec3| {
            let mut v = FLAT;
            v[0] = slope;
            (v, None)
        }
    };
    // The suitability's slope driver: scree's response reads slope_cos. A driver vector that says "flat" does not matter when the seam says 35 degrees...
    let mut seam35 = Synth::flat().with_drivers(drivers_with(1.0));
    seam35.slope = Box::new(|_| cos_deg(35.0));
    assert!(place(&seam35, p, cell, tr).unwrap().instances.iter().any(|i| i.kind_id == 2), "scree on a 35-degree seam");
    // ...and a driver vector that says "steep" does not matter when the seam says flat.
    let mut seam_flat = Synth::flat().with_drivers(drivers_with(cos_deg(35.0)));
    seam_flat.slope = Box::new(|_| 1.0);
    let r = place(&seam_flat, p, cell, tr).unwrap();
    assert!(!r.instances.is_empty() && r.instances.iter().all(|i| i.kind_id == 1), "scree on a flat seam");
    // A seam that is not a number gives scree no suitability; the cutoff does not read it, so boulders stand.
    let mut nan = Synth::flat();
    nan.slope = Box::new(|_| f64::NAN);
    let r = place(&nan, p, cell, tr).unwrap();
    assert!(!r.instances.is_empty() && r.instances.iter().all(|i| i.kind_id == 1));
    // The candidate cutoff reads the authoritative height: a 60-degree ramp puts every kind above its cutoff, whatever the seam says.
    let ramp = |d: Vec3| 1.7320508 * Frame::new(centre()).xy(d).0;
    let mut steep = Synth::flat();
    steep.height = Box::new(ramp);
    steep.slope = Box::new(|_| 1.0);
    assert!(place(&steep, p, cell, tr).unwrap().instances.is_empty());
    assert!(cover_density(&steep, p, centre()).unwrap().iter().all(|c| c.total == 0.0));
    // And a flat height with a seam of 60 degrees leaves the boulder (no slope response) in place.
    let mut seam60 = Synth::flat();
    seam60.slope = Box::new(|_| cos_deg(60.0));
    assert!(place(&seam60, p, cell, tr).unwrap().instances.iter().any(|i| i.kind_id == 1));
}

// ---- density parity

// spec: GEN-242, ADR 0145 point 10, CON-14
#[test]
fn cover_density_is_the_function_place_keeps_a_candidate_by_and_is_zero_inside_a_higher_footprint() {
    let mat = SurfaceMaterialTable::earth();
    let t = three_class_table();
    let p = params(R, &mat, &t);
    let w = flank_world();
    for class in [CoverClass::Rock, CoverClass::GroundCover] {
        let tr = tier(class);
        let cell = cells_around(centre(), level(class), 0)[0];
        let placed = place(&w, p, cell, tr).unwrap();
        assert!(placed.instances.len() > 5, "{class:?}: {}", placed.instances.len());
        let n = placed.candidate_count as f64;
        for inst in &placed.instances {
            // The instance's rank is rank = (i + 0.5) / n and thin_rank = rank / S, with S the density total at its direction: bit for bit the same function.
            let dens = cover_density(&w, p, inst.dir).unwrap();
            let c = dens.iter().find(|c| c.tier == tr).unwrap();
            // `total` is per spacing square: a candidate is kept iff its rank is below `total / M_tier` (ADR 0147 point 6).
            let thresh = c.total / c.m_tier;
            let rank = inst.thin_rank * thresh;
            let index = rank * n - 0.5;
            assert!((index - libm::round(index)).abs() < 1e-6, "{class:?}: rank {rank} is not a stencil rank (index {index})");
            assert!(thresh > rank && c.kinds.iter().any(|(id, u)| *id == inst.kind_id && *u > 0.0), "{class:?}: {c:?}");
        }
        // Expected count against realised count over the stencil: the density integrates to what place keeps, within a spec bound.
        let dirs = candidate_dirs(p, cell, tr);
        let expected: f64 = dirs
            .iter()
            .map(|d| {
                let c = cover_density(&w, p, *d).unwrap();
                let c = c.iter().find(|c| c.tier == tr).unwrap().clone();
                c.total / c.m_tier
            })
            .sum();
        let realised = placed.instances.len() as f64;
        eprintln!("{class:?}: expected {expected:.1}, realised {realised} of {} candidates", dirs.len());
        assert!((realised / expected - 1.0).abs() < 0.12, "{class:?}: expected {expected:.1} against realised {realised}");
    }
    // Inside a rock footprint the ground cover's density is exactly 0, outside it is not.
    let rocks = place_all(&w, p, &cells_around(centre(), level(CoverClass::Rock), 1), tier(CoverClass::Rock));
    let rocks = all(&rocks);
    assert!(!rocks.is_empty());
    for r in rocks.iter().take(40) {
        let dens = cover_density(&w, p, r.dir).unwrap();
        for c in dens.iter().filter(|c| c.tier.class != CoverClass::Rock) {
            assert!(c.total == 0.0, "{:?} density {} at a rock's centre", c.tier, c.total);
        }
    }
}

// ---- class rank

// spec: GEN-241, X2 census (grass in a rock footprint is 0), ADR 0145 point 6, IC9
#[test]
fn no_lower_ranked_instance_stands_in_a_higher_footprint_and_point_evaluation_equals_the_built_cells() {
    let mat = SurfaceMaterialTable::earth();
    let t = three_class_table();
    let p = params(R, &mat, &t);
    let w = flank_world();
    let (tr, ts, tg) = (tier(CoverClass::Rock), tier(CoverClass::Shrub), tier(CoverClass::GroundCover));
    let rocks = place_all(&w, p, &cells_around(centre(), level(CoverClass::Rock), 1), tr);
    let shrubs = place_all(&w, p, &cells_around(centre(), level(CoverClass::Shrub), 2), ts);
    let grass_cells = cells_around(centre(), level(CoverClass::GroundCover), 1);
    let grass = place_all(&w, p, &grass_cells, tg);
    let (r, s, g) = (all(&rocks), all(&shrubs), all(&grass));
    assert!(!r.is_empty() && !s.is_empty() && !g.is_empty(), "rocks {} shrubs {} grass {}", r.len(), s.len(), g.len());
    for inst in g.iter() {
        for h in r.iter().chain(s.iter()) {
            assert!(chord_m(inst.dir, h.dir) >= h.footprint_m, "grass inside the footprint of a {:?}", h.tier);
        }
    }
    for inst in s.iter() {
        for h in &r {
            assert!(chord_m(inst.dir, h.dir) >= h.footprint_m, "a shrub inside a rock footprint");
        }
    }
    // Point evaluation equals the built cells: the instances of the built rock and shrub cells are the ones the grass cell's point evaluation holds, so a grass candidate
    // outside every built footprint is kept iff its rank is below `total / M_tier` of `cover_density` (the same function), except where the border rule drops it.
    let mut suppressed_total = 0;
    let mut checked = 0;
    for (cell, built) in grass_cells.iter().zip(&grass) {
        let dirs = candidate_dirs(p, cell.to_owned(), tg);
        let kept: std::collections::HashSet<[u64; 3]> =
            built.instances.iter().map(|i| [i.dir.x.to_bits(), i.dir.y.to_bits(), i.dir.z.to_bits()]).collect();
        let edge = libm::sqrt(built.area_m2);
        for (i, d) in dirs.iter().enumerate() {
            let inside = r.iter().chain(s.iter()).any(|h| chord_m(*d, h.dir) < h.footprint_m);
            let is_kept = kept.contains(&[d.x.to_bits(), d.y.to_bits(), d.z.to_bits()]);
            let c = cover_density(&w, p, *d).unwrap().into_iter().find(|c| c.tier == tg).unwrap();
            let thresh = c.total / c.m_tier;
            let rank = (i as f64 + 0.5) / dirs.len() as f64;
            if inside {
                assert!(!is_kept && c.total == 0.0, "grass kept or dense inside a built footprint");
                suppressed_total += 1;
            } else if rank < thresh * (1.0 - 1e-9) {
                checked += 1;
                if !is_kept {
                    // Only the border rule may drop it: the candidate lies within the rule's reach of the cell's edge.
                    let (_, s_, t_) = direction_to_face(&TangentWarp, *d);
                    let (s0, s1, t0, t1) = cell.bounds();
                    let (u, v) = ((s_ - s0) / (s1 - s0), (t_ - t0) / (t1 - t0));
                    let de = u.min(1.0 - u).min(v).min(1.0 - v) * edge;
                    let reach = 1.1 * BORDER_BETA * libm::sqrt(built.area_m2 / (2.0 * libm::sqrt(3.0) * (i + 1) as f64)) * 1.5;
                    assert!(de < reach, "cell {cell:?}: candidate {i} (rank {rank}, threshold {thresh}) outside every footprint and {de} m from the edge is not kept");
                }
            }
        }
    }
    assert!(suppressed_total > 0 && checked > 100, "the oracle has no power: {suppressed_total} suppressed, {checked} checked");
    eprintln!(
        "class rank: {} rocks, {} shrubs, {} grass kept, {suppressed_total} candidates suppressed, {checked} checked",
        r.len(),
        s.len(),
        g.len()
    );
}

// ---- the cost

// spec: GEN-241, TEST-254 (the build time of a cell is logged, not gated)
#[test]
fn the_build_time_of_a_cell_per_class_is_logged() {
    let mat = SurfaceMaterialTable::earth();
    let t = three_class_table();
    let p = params(R, &mat, &t);
    let w = flank_world();
    for class in CoverClass::ALL {
        let tr = tier(class);
        let cell = cells_around(centre(), level(class), 0)[0];
        let start = std::time::Instant::now();
        let r = place(&w, p, cell, tr).unwrap();
        let ms = start.elapsed().as_secs_f64() * 1e3;
        eprintln!(
            "build ms per cell: {:?} level {} edge {:.0} m: {ms:.1} ms, {} candidates, {} kept (Synth world, higher classes point-evaluated)",
            class,
            cell.level(),
            libm::sqrt(r.area_m2),
            r.candidate_count,
            r.instances.len()
        );
        assert!(r.candidate_count > 0);
    }
}

// ---- the stencil and thinning

// spec: GEN-241, ADR 0145 point 9
#[test]
fn the_stencil_fills_the_cell_in_every_prefix_and_the_thinning_keeps_the_asked_share() {
    let tr = tier(CoverClass::GroundCover);
    let cell = cells_around(centre(), level(CoverClass::GroundCover), 0)[0];
    let pts: Vec<(f64, f64)> = (0..1024).map(|i| stencil_uv(cell, tr, SEED, i)).collect();
    assert!(pts.iter().all(|(u, v)| (0.0..1.0).contains(u) && (0.0..1.0).contains(v)));
    for prefix in [64usize, 256, 1024] {
        let mut quad = [0usize; 4];
        for (u, v) in &pts[..prefix] {
            quad[usize::from(*u >= 0.5) + 2 * usize::from(*v >= 0.5)] += 1;
        }
        let want = prefix as f64 / 4.0;
        assert!(quad.iter().all(|&q| (q as f64 - want).abs() < 0.15 * want + 2.0), "prefix {prefix}: {quad:?}");
    }
    let mat = SurfaceMaterialTable::earth();
    let t = x2_table();
    let r = place(&Synth::flat(), params(R, &mat, &t), cell, tr).unwrap();
    let n = r.instances.len();
    assert!(n > 400, "{n}");
    for keep in [0.5f32, 0.1] {
        let kept = r.instances.iter().filter(|i| thin_keep(i.thin_rank_u16, keep)).count() as f64 / n as f64;
        assert!((kept - f64::from(keep)).abs() < 0.06, "keep {keep}: {kept}");
    }
    assert!(!thin_keep(0, 0.0) && thin_keep(65_535, 1.0));
}

// ---- the production reads

// spec: GEN-242, GEN-221, ADR 0145 point 5
#[test]
fn the_gen221_inputs_read_the_slope_of_the_driver_vector_and_place_is_deterministic_on_a_real_field() {
    use planet_generators::height::Reference;
    use planet_generators::ocean::OceanGrid;
    use planet_generators::surface_material::{driver_vector, MaterialSources, SeaLiquid};
    use planet_world_def::{BodyId, WorldDefinition};

    let def = WorldDefinition::single_planet(R, 1);
    let field = Reference(5);
    let grid = OceanGrid::zeros(64);
    let sea = SeaLiquid { ocean: &grid, ocean_identity: 1, level_m: 0.0 };
    let sources = MaterialSources { field: &field, channels: None, liquid: &sea };
    let inputs = planet_generators::cover::Gen221Inputs::new(&def, BodyId::PLANET, sources).unwrap();
    let sources2 = MaterialSources { field: &field, channels: None, liquid: &sea };
    let mut next = 41u64;
    for _ in 0..200 {
        next = next.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let a = (next >> 11) as f64 / (1u64 << 53) as f64;
        next = next.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let b = (next >> 11) as f64 / (1u64 << 53) as f64;
        next = next.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let c = (next >> 11) as f64 / (1u64 << 53) as f64;
        let d = Vec3::new(a - 0.5, b - 0.5, c - 0.5).normalized();
        let v = driver_vector(&sources2, R, 0.0, d).unwrap();
        assert_eq!(inputs.slope_cos(d).unwrap().to_bits(), v[0].to_bits(), "the default slope is GEN-221's channel 0, bit for bit");
        assert_eq!(inputs.drivers(d).unwrap().0.map(f64::to_bits), v.map(f64::to_bits));
    }
    let mat = def.surface_material(BodyId::PLANET);
    let t = x2_table();
    let p = params(R, &mat, &t);
    let tr = tier(CoverClass::GroundCover);
    let cells = cells_around(Vec3::new(-0.6, 0.3, 0.74).normalized(), level(CoverClass::GroundCover), 1);
    let one = bits_of(&place_all(&inputs, p, &cells, tr));
    let many: Vec<u64> = std::thread::scope(|s| {
        let hs: Vec<_> = cells.chunks(3).map(|ch| s.spawn(|| place_all(&inputs, p, ch, tr))).collect();
        hs.into_iter().flat_map(|h| bits_of(&h.join().unwrap())).collect()
    });
    assert_eq!(one, many, "1 and N threads on the GEN-221 reads");
    eprintln!("GEN-221 reads: {} u64 words of instances over {} grass cells ({IMPLEMENTATION_ID})", one.len(), cells.len());
}

// spec: GEN-241, X2 census (cube-face edges), IC2
#[test]
fn kept_instances_per_area_on_uniform_ground_are_equal_at_a_face_centre_an_edge_and_a_corner() {
    let mat = SurfaceMaterialTable::earth();
    let t = x2_table();
    let p = params(R, &mat, &t);
    let w = Synth::flat();
    let tr = tier(CoverClass::GroundCover);
    let n = 1u32 << level(CoverClass::GroundCover);
    let kept = |x: u32, y: u32| {
        let r = place(&w, p, TileId::new(Face(0), level(CoverClass::GroundCover), x, y).unwrap(), tr).unwrap();
        r.instances.len() as f64 / r.area_m2
    };
    let (centre_d, edge_d, corner_d) = (kept(n / 2, n / 2), kept(n - 1, n / 2), kept(n - 1, n - 1));
    for (name, d) in [("edge", edge_d), ("corner", corner_d)] {
        assert!((d / centre_d - 1.0).abs() < 0.04, "{name}: {d:.4} per m2 against {centre_d:.4} at the face centre");
    }
}

// spec: GEN-241, ADR 0145 points 3 and 6 (sub-tiers)
#[test]
fn a_finer_sub_tier_leaves_a_coarser_tier_unchanged_and_ranks_below_it() {
    let mat = SurfaceMaterialTable::earth();
    let base = x2_table();
    let mut with_cobbles = base.clone();
    let mut cobble = kind(4, "cobble", CoverClass::Rock, 2.0, 0.3, 45.0, compat(&[(1, 0.9), (2, 0.6), (3, 0.25)]), vec![]);
    cobble.sub_tier = 1;
    with_cobbles.kinds.push(cobble);
    let w = flank_world();
    let coarse = Tier { class: CoverClass::Rock, sub: 0 };
    let fine = Tier { class: CoverClass::Rock, sub: 1 };
    assert_eq!(with_cobbles.tiers(), [coarse, fine, tier(CoverClass::GroundCover)]);
    let cells = cells_around(centre(), level(CoverClass::Rock), 1);
    let without = place_all(&w, params(R, &mat, &base), &cells, coarse);
    let with = place_all(&w, params(R, &mat, &with_cobbles), &cells, coarse);
    assert_eq!(bits_of(&without), bits_of(&with), "a finer sub-tier changed the coarser tier");
    let cobbles = place_all(&w, params(R, &mat, &with_cobbles), &cells, fine);
    let (boulders, small) = (all(&without), all(&cobbles));
    assert!(!small.is_empty());
    for c in &small {
        assert!(boulders.iter().all(|b| chord_m(c.dir, b.dir) >= b.footprint_m), "a cobble stands inside a boulder's footprint");
    }
    // The tier's stencil spacing is its own: the cobbles' candidates are denser than the boulders'.
    assert!(cobbles[0].candidate_count > 4 * without[0].candidate_count);
}

// spec: GEN-240, GEN-241 (a refused table places nothing)
#[test]
fn place_and_density_refuse_a_faulty_table_naming_the_fault() {
    let mat = SurfaceMaterialTable::earth();
    let mut t = x2_table();
    t.kinds[0].spacing_m = 0.0;
    let w = Synth::flat();
    let cell = cells_around(centre(), level(CoverClass::Rock), 0)[0];
    let e = place(&w, params(R, &mat, &t), cell, tier(CoverClass::Rock)).unwrap_err();
    assert!(e.contains("refused") && e.contains("spacing_m"), "{e}");
    assert!(cover_density(&w, params(R, &mat, &t), centre()).unwrap_err().contains("spacing_m"));
    let mut big = x2_table();
    big.kinds[0].footprint_m = 50.0;
    assert!(big.refusal(Some(&mat)).unwrap().contains("footprint_m"));
}

// spec: GEN-241 (a cell over the candidate cap is refused; a non-finite height is not placed; the key follows every input)
#[test]
fn a_capped_cell_is_refused_a_nan_height_is_not_placed_and_the_key_words_follow_every_input() {
    let mat = SurfaceMaterialTable::earth();
    let mut t = x2_table();
    t.kinds[2].spacing_m = 0.1;
    let cell = cells_around(centre(), level(CoverClass::GroundCover), 0)[0];
    let e = place(&Synth::flat(), params(R, &mat, &t), cell, tier(CoverClass::GroundCover)).unwrap_err();
    assert!(e.contains("candidates"), "{e}");
    let t = x2_table();
    let mut w = Synth::flat();
    w.height = Box::new(|d| if d.x > centre().x { f64::NAN } else { 300.0 });
    let r = place(&w, params(R, &mat, &t), cell, tier(CoverClass::GroundCover)).unwrap();
    assert!(r.instances.iter().all(|i| i.height_m.is_finite() && i.cell_local_offset_m.iter().all(|x| x.is_finite())));
    assert!(!r.instances.is_empty());
    let base = planet_generators::cover::place::placement_identity_words(params(R, &mat, &t), tier(CoverClass::Rock));
    let mut t2 = t.clone();
    t2.kinds[0].footprint_m = 1.6;
    let mut mat2 = mat.clone();
    mat2.fallback = if mat.fallback == 1 { 2 } else { 1 };
    for (name, other) in [
        ("table", planet_generators::cover::place::placement_identity_words(params(R, &mat, &t2), tier(CoverClass::Rock))),
        ("materials", planet_generators::cover::place::placement_identity_words(params(R, &mat2, &t), tier(CoverClass::Rock))),
        ("radius", planet_generators::cover::place::placement_identity_words(params(R + 1.0, &mat, &t), tier(CoverClass::Rock))),
        ("tier", planet_generators::cover::place::placement_identity_words(params(R, &mat, &t), tier(CoverClass::GroundCover))),
    ] {
        assert_ne!(other, base, "the key words ignore the {name}");
    }
}

/// Counts the slope reads: the cost of a placement in reads.
struct Counting {
    inner: Synth,
    slopes: std::sync::atomic::AtomicUsize,
}

impl CoverInputs for Counting {
    fn drivers(&self, d: Vec3) -> Result<([f64; 11], Option<usize>), String> {
        self.inner.drivers(d)
    }
    fn height_m(&self, d: Vec3) -> Result<f64, String> {
        self.inner.height_m(d)
    }
    fn liquid_depth_m(&self, d: Vec3) -> Result<f64, String> {
        self.inner.liquid_depth_m(d)
    }
    fn slope_cos(&self, d: Vec3) -> Result<f64, String> {
        self.slopes.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.inner.slope_cos(d)
    }
}

// spec: GEN-241 (the cost of the higher classes grows with their number, not exponentially)
#[test]
fn the_reads_of_a_cell_grow_linearly_with_the_number_of_higher_tiers() {
    let mat = SurfaceMaterialTable::earth();
    let reads = |subs: u8| {
        let mut t = x2_table();
        for s in 1..=subs {
            let mut k = kind(10 + u16::from(s), "rock_x", CoverClass::Rock, 6.0, 0.4, 45.0, compat(&[(1, 0.9), (2, 0.6)]), vec![]);
            k.name = format!("rock_{s}");
            k.sub_tier = s;
            t.kinds.push(k);
        }
        t.kinds.sort_by_key(|k| k.id);
        let w = Counting { inner: flank_world(), slopes: 0.into() };
        let cell = cells_around(centre(), level(CoverClass::GroundCover), 0)[0];
        place(&w, params(R, &mat, &t), cell, tier(CoverClass::GroundCover)).unwrap();
        w.slopes.load(std::sync::atomic::Ordering::Relaxed)
    };
    let (r0, r3) = (reads(0), reads(3));
    eprintln!("slope reads of one grass cell: {r0} with one rock tier, {r3} with four");
    assert!(r3 < 8 * r0, "the reads grew from {r0} to {r3} with three more tiers");
}

// spec: GEN-241, X2 census (cell edges for the coarse class), ADR 0145 point 3
#[test]
fn rocks_on_uniform_ground_show_no_visible_density_step_at_the_cell_borders() {
    let mat = SurfaceMaterialTable::earth();
    let t = x2_table();
    let p = params(R, &mat, &t);
    let mut w = Synth::flat();
    w.drivers = Box::new(|_| ([1.0, 300.0, 0.0, 12.0, 900.0, 0.4, 0.5, 0.6, 0.0, 0.0, 0.5], None));
    let tr = tier(CoverClass::Rock);
    let cells = cells_around(centre(), level(CoverClass::Rock), 4);
    let placed = place_all(&w, p, &cells, tr);
    let edge = libm::sqrt(placed[0].area_m2);
    let strip = 6.0;
    let (mut n_strip, mut n_int) = (0usize, 0usize);
    for c in &placed {
        let (s0, s1, t0, t1) = c.cell.bounds();
        for i in &c.instances {
            let (_, s, t) = direction_to_face(&TangentWarp, i.dir);
            let (u, v) = ((s - s0) / (s1 - s0), (t - t0) / (t1 - t0));
            let de = u.min(1.0 - u).min(v).min(1.0 - v) * edge;
            if de < strip {
                n_strip += 1;
            } else if de >= 2.0 * strip {
                n_int += 1;
            }
        }
    }
    let k = strip / edge;
    let ratio = (n_strip as f64 / (1.0 - (1.0 - 2.0 * k) * (1.0 - 2.0 * k))) / (n_int as f64 / ((1.0 - 4.0 * k) * (1.0 - 4.0 * k)));
    eprintln!("X2 flat rocks: strip/interior {ratio:.3} ({n_strip} in the strip, {n_int} inside, edge {edge:.0} m)");
    assert!((ratio - 1.0).abs() < 0.12, "a density step at the rock cell borders: {ratio}");
}

// spec: GEN-242, ADR 0145 point 5 (the material agreement is recorded, not gated)
#[test]
fn the_material_agreement_is_logged_per_class_and_range_bin_and_counts_every_instance() {
    let mat = SurfaceMaterialTable::earth();
    let t = x2_table();
    let p = params(R, &mat, &t);
    let w = flank_world();
    let frame = Frame::new(centre());
    let mut instances = Vec::new();
    for class in [CoverClass::Rock, CoverClass::GroundCover] {
        instances.extend(all(&place_all(&w, p, &cells_around(centre(), level(class), 1), tier(class))).into_iter().cloned());
    }
    // A drawn ground that is rock on the flank (east of x = 10 m) and grass in the meadow.
    let drawn = |d: Vec3| if frame.xy(d).0 > 10.0 { 1 } else { 4 };
    let range = |d: Vec3| libm::hypot(frame.xy(d).0, frame.xy(d).1);
    let rows = planet_generators::cover::material_agreement(&t, &instances, &drawn, &range, &[50.0, 150.0]);
    assert_eq!(rows.iter().map(|r| r.instances).sum::<usize>(), instances.len());
    for r in &rows {
        eprintln!(
            "material agreement: {:?} bin {}: {} of {} on an incompatible drawn material ({:.1} per mille)",
            r.class,
            r.bin,
            r.incompatible,
            r.instances,
            1000.0 * r.incompatible as f64 / r.instances as f64
        );
        assert!(r.incompatible <= r.instances);
    }
}

// spec: GEN-241, GEN-242 (refusals do not depend on the terrain; a radius that is not a number is refused)
#[test]
fn a_capped_higher_tier_a_bad_radius_and_a_nan_height_are_handled_the_same_on_every_terrain() {
    let mat = SurfaceMaterialTable::earth();
    // Rock spacing 0.5 m: a rock cell holds far more than the candidate cap; the grass is fine.
    let mut t = x2_table();
    t.kinds[0].spacing_m = 0.5;
    t.kinds[1].spacing_m = 0.5;
    // Small footprints: the summed footprint share stays under its refusal, so the candidate cap is the fault named.
    t.kinds[0].footprint_m = 0.1;
    t.kinds[1].footprint_m = 0.05;
    let grass = tier(CoverClass::GroundCover);
    let cell = cells_around(centre(), level(CoverClass::GroundCover), 0)[0];
    let mut wet = Synth::flat();
    wet.liquid = Box::new(|_| 1.0);
    for w in [Synth::flat(), wet] {
        let e = place(&w, params(R, &mat, &t), cell, grass).unwrap_err();
        assert!(e.contains("candidates"), "{e}");
        assert!(cover_density(&w, params(R, &mat, &t), centre()).unwrap_err().contains("candidates"));
    }
    let t = x2_table();
    for radius in [f64::NAN, 0.0, -1.0, f64::INFINITY] {
        let w = Synth::flat();
        assert!(cover_density(&w, params(radius, &mat, &t), centre()).is_err(), "radius {radius}");
        assert!(place(&w, params(radius, &mat, &t), cell, grass).is_err(), "radius {radius}");
    }
    // A height that is not a number at the point itself: density 0 there, as place would keep nothing.
    let mut nan = Synth::flat();
    nan.height = Box::new(|d| if d.angle_to(centre()) * R < 1e-6 { f64::NAN } else { 300.0 });
    assert!(cover_density(&nan, params(R, &mat, &t), centre()).unwrap().iter().all(|c| c.total == 0.0));
}

// spec: GEN-241, GEN-242 (the physical cutoff measures an analytic ramp at the limit, on small and large bodies)
#[test]
fn the_physical_cutoff_flips_at_the_limit_of_an_analytic_ramp_on_three_radii() {
    let mat = SurfaceMaterialTable::earth();
    let boulder = |max_k: f64| CoverKindTable {
        kinds: vec![kind(1, "boulder", CoverClass::Rock, 6.0, 1.0, max_k, compat(&[(1, 0.9), (2, 0.6), (3, 0.25), (4, 0.12)]), vec![])],
        rules: BTreeMap::new(),
        ..Default::default()
    };
    let t = boulder(40.0);
    for radius in [1_737_000.0, R, 60_000_000.0] {
        let up = centre().normalized();
        let east = Vec3::new(0.0, 0.0, 1.0).cross(up).normalized();
        let ramp = move |theta_deg: f64| {
            let k = libm::tan(theta_deg.to_radians());
            move |d: Vec3| k * ((d * (1.0 / d.dot(up))).dot(east) * radius)
        };
        let world = |theta_deg: f64| {
            let mut w = Synth::flat();
            w.height = Box::new(ramp(theta_deg));
            w
        };
        let p = params(radius, &mat, &t);
        let tr = tier(CoverClass::Rock);
        let below = cover_density(&world(39.7), p, centre()).unwrap();
        let above = cover_density(&world(40.3), p, centre()).unwrap();
        assert!(below[0].total > 0.0, "R {radius}: a 39.7-degree ramp is under a 40-degree cutoff");
        assert_eq!(above[0].total, 0.0, "R {radius}: a 40.3-degree ramp is over it");
        let cell = TileId::from_direction(&TangentWarp, centre(), tier_level(radius, tr));
        let placed = place(&world(39.7), p, cell, tr).unwrap();
        assert!(!placed.instances.is_empty());
        let want = cos_deg(39.7);
        for i in &placed.instances {
            assert!((i.slope_cos - want).abs() < 2e-6, "R {radius}: slope_cos {} against {want}", i.slope_cos);
        }
    }
}

// spec: GEN-241, GEN-242 (a positive finite radius is checked whatever the table holds, an empty table included)
#[test]
fn an_empty_table_still_refuses_a_radius_that_is_not_a_positive_finite_number_and_a_table_with_a_fault() {
    let mat = SurfaceMaterialTable::earth();
    let empty = CoverKindTable::barren();
    let w = Synth::flat();
    for radius in [f64::NAN, 0.0, -1.0, f64::INFINITY] {
        let e = cover_density(&w, params(radius, &mat, &empty), centre()).unwrap_err();
        assert!(e.contains("radius"), "radius {radius}: {e}");
    }
    assert!(cover_density(&w, params(R, &mat, &empty), centre()).unwrap().is_empty());
    // A table with no kind but a fault (a group mask outside its bounds) is refused too.
    let mut faulty = CoverKindTable::barren();
    faulty.groups.push(("g".into(), planet_generators::cover::MaskParams { scale_m: 25.0, phi: 0.95, salt: 1 }));
    assert!(cover_density(&w, params(R, &mat, &faulty), centre()).unwrap_err().contains("refused"));
}

/// Inputs that fail with a message naming the read that was made first.
struct Failing;

impl CoverInputs for Failing {
    fn drivers(&self, _: Vec3) -> Result<([f64; 11], Option<usize>), String> {
        Ok((FLAT, None))
    }
    fn height_m(&self, _: Vec3) -> Result<f64, String> {
        Err("height read".into())
    }
    fn liquid_depth_m(&self, _: Vec3) -> Result<f64, String> {
        Err("liquid read".into())
    }
    fn slope_cos(&self, _: Vec3) -> Result<f64, String> {
        Ok(1.0)
    }
}

// spec: GEN-242 (at a candidate the liquid is read before the height, as `accept` reads them)
#[test]
fn cover_density_reads_the_liquid_before_the_height_as_place_does() {
    let mat = SurfaceMaterialTable::earth();
    let t = x2_table();
    let p = params(R, &mat, &t);
    assert_eq!(cover_density(&Failing, p, centre()).unwrap_err(), "liquid read");
}

// spec: GEN-241 (the cap is tested on the largest cell of the level, so the refusal is the same at a face centre and at a cube corner; a height that is not finite places nothing)
#[test]
fn the_cap_is_tested_on_the_largest_cell_and_a_height_that_is_not_finite_places_nothing() {
    let mat = SurfaceMaterialTable::earth();
    let mut t = x2_table();
    // Small footprints keep the footprint-share refusal out of the way; the rock cells hold more candidates than the cap.
    t.kinds[0].spacing_m = 0.5;
    t.kinds[1].spacing_m = 0.5;
    t.kinds[0].footprint_m = 0.1;
    t.kinds[1].footprint_m = 0.05;
    let tr = tier(CoverClass::Rock);
    let lvl = level(CoverClass::Rock);
    let n = 1u32 << lvl;
    // A cell at the cube corner holds fewer candidates than the largest cell: the corner cell alone would pass a cap tested on itself.
    let corner = TileId::new(Face(0), lvl, n - 1, n - 1).unwrap();
    let centre_cell = TileId::new(Face(0), lvl, n / 2, n / 2).unwrap();
    let w = Synth::flat();
    for cell in [corner, centre_cell] {
        let e = place(&w, params(R, &mat, &t), cell, tr).unwrap_err();
        assert!(e.contains("candidates"), "{cell:?}: {e}");
    }
    // A height that is not finite at a candidate: no instance; everywhere: no instance at all and no error.
    let t = x2_table();
    let mut nan = Synth::flat();
    nan.height = Box::new(|_| f64::NAN);
    let cell = cells_around(centre(), level(CoverClass::GroundCover), 0)[0];
    assert!(place(&nan, params(R, &mat, &t), cell, tier(CoverClass::GroundCover)).unwrap().instances.is_empty());
    assert!(cover_density(&nan, params(R, &mat, &t), centre()).unwrap().iter().all(|c| c.total == 0.0));
}
