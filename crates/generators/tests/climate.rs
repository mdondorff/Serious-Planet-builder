//! GEN-021: the climate field of a tile (ADR 0039 point 2, ADR 0027): f16 rounding, the integer reader's values, known answers,
//! thread independence, shared borders, the compact tile's spare channel and the keys.

use planet_core::cube::TangentWarp;
use planet_core::{Face, TileId};
use planet_generators::climate::{
    analytic_climate, climate_tile, climate_tile_direct_with, climate_version_word, f16_from_f32, f16_to_f32, ClimateTexture, FarRain,
    SeaLevelLattice, CLIMATE_BYTES, CLIMATE_CELLS, CLIMATE_EDGE, CLIMATE_TEXELS, FAR_RAIN, RAIN_MEAN_MAX_LEVEL,
};
use planet_generators::compact::compact_tile_field;
use planet_generators::global::{bake, read_tile_sample, GridSource};
use planet_generators::height::{HeightField, Reference};
use planet_generators::mesh::{mesh_key_field, tile_mesh_field};

const SEED: u64 = 7;
const R: f64 = 6_371_000.0;

fn id(face: u8, level: u8, x: u32, y: u32) -> TileId {
    TileId::new(Face(face), level, x, y).unwrap()
}

// spec: GEN-021
#[test]
fn f16_conversion_is_exact_one_way_and_round_to_nearest_even_the_other() {
    // Every finite f16 survives the round trip through f32.
    let mut finite = 0;
    for h in 0..=u16::MAX {
        let exp = (h >> 10) & 0x1f;
        if exp == 0x1f {
            continue;
        }
        finite += 1;
        let x = f16_to_f32(h);
        assert_eq!(f16_from_f32(x), h, "{h:#06x} -> {x}");
    }
    assert_eq!(finite, 63_488);
    // Known values.
    for (x, h) in
        [(0.0f32, 0u16), (1.0, 0x3c00), (-2.0, 0xc000), (0.5, 0x3800), (65_504.0, 0x7bff), (6.103_515_6e-5, 0x0400), (5.960_464_5e-8, 1)]
    {
        assert_eq!(f16_from_f32(x), h, "{x}");
        assert_eq!(f16_to_f32(h), x, "{h:#06x}");
    }
    // Ties go to even: 2049 lies between 2048 (0x6800, even) and 2050 (0x6801, odd) and rounds to 2048; 2051 to 2052.
    assert_eq!(f16_from_f32(2049.0), 0x6800);
    assert_eq!(f16_from_f32(2051.0), 0x6802);
    // Just above and below a tie.
    assert_eq!(f16_from_f32(f32::from_bits(2049.0f32.to_bits() + 1)), 0x6801);
    assert_eq!(f16_from_f32(f32::from_bits(2049.0f32.to_bits() - 1)), 0x6800);
    // Overflow, subnormal underflow and the smallest subnormal's tie.
    assert_eq!(f16_from_f32(70_000.0), 0x7c00);
    assert_eq!(f16_from_f32(65_520.0), 0x7c00, "the tie above the largest finite value rounds to even, which is infinity");
    assert_eq!(f16_from_f32(2.0e-8), 0, "below half the smallest subnormal");
    assert_eq!(f16_from_f32(2.980_232_2e-8), 0, "exactly half the smallest subnormal: tie to even (zero)");
    assert_eq!(f16_from_f32(-1.0e-30), 0x8000);
    // The rounding error is at most 2^-11 of the value for normal numbers.
    for k in 1..2000 {
        let x = k as f32 * 2.347;
        let back = f16_to_f32(f16_from_f32(x));
        assert!(((back - x) / x).abs() <= 1.0 / 2048.0, "{x} -> {back}");
    }
}

// spec: GEN-021, GEN-220
#[test]
fn the_climate_of_a_tile_is_the_integer_readers_value_of_the_sea_level_temperature_rounded_to_f16() {
    let g = bake(SEED, &TangentWarp, 64, 2).unwrap();
    let grid = GridSource(&g);
    let src = SeaLevelLattice(&grid);
    for t in [id(0, 0, 0, 0), id(2, 3, 5, 2), id(5, 6, 40, 63), id(3, 9, 100, 200)] {
        let c = climate_tile(&grid, t).unwrap();
        for b in 0..CLIMATE_EDGE {
            for a in 0..CLIMATE_EDGE {
                let s = read_tile_sample(&src, t, CLIMATE_CELLS, a as i64, b as i64).unwrap();
                let (tc, pm) = c.texel(a, b);
                assert_eq!(tc, f16_to_f32(f16_from_f32(s.temperature_c)), "{t:?} ({a}, {b}) temperature");
                assert_eq!(pm, f16_to_f32(f16_from_f32(s.precipitation_mm)), "{t:?} ({a}, {b}) precipitation");
                // The declared quantisation against the bake: 2^-11 of the value.
                assert!((f64::from(tc) - f64::from(s.temperature_c)).abs() <= f64::from(s.temperature_c).abs() / 2048.0 + 1e-6);
                assert!((f64::from(pm) - f64::from(s.precipitation_mm)).abs() <= f64::from(s.precipitation_mm).abs() / 2048.0 + 1e-6);
            }
        }
    }
}

// spec: GEN-220
#[test]
fn a_bakes_lattice_temperature_converts_to_the_formula_at_sea_level() {
    use planet_core::cube::face_to_direction;
    use planet_generators::global::{temperature_c, LatticeSource};
    let res = 64u32;
    let g = bake(SEED, &TangentWarp, res, 2).unwrap();
    let grid = GridSource(&g);
    let sea = SeaLevelLattice(&grid);
    let (mut worst, mut high_land, mut below_sea) = (0.0f64, 0usize, 0usize);
    for face in 0..6u8 {
        for l in (0..=res).step_by(3) {
            for k in (0..=res).step_by(3) {
                let (s, t) = (f64::from(2 * k) / f64::from(res) - 1.0, f64::from(2 * l) / f64::from(res) - 1.0);
                let d = face_to_direction(&TangentWarp, Face(face), s, t);
                let (raw, got) = (grid.at(Face(face), k, l).unwrap(), sea.at(Face(face), k, l).unwrap());
                let want = temperature_c(SEED, d, 0.0);
                worst = worst.max((f64::from(got.temperature_c) - want).abs());
                high_land += usize::from(raw.elevation_m > 1_500.0);
                below_sea += usize::from(raw.elevation_m < 0.0);
                assert_eq!(
                    (got.elevation_m, got.precipitation_mm, got.continent),
                    (raw.elevation_m, raw.precipitation_mm, raw.continent),
                    "only the temperature changes"
                );
            }
        }
    }
    // The lattice's temperature was made with the elevation (f32 sample), so the conversion returns T0 to the f32 rounding of the sample (at most 4e-6 for |T| < 64) and of the sum.
    assert!(worst < 2e-5, "the converted lattice differs from the formula at sea level by {worst} K");
    assert!(high_land > 20 && below_sea > 20, "the cases cover high land ({high_land}) and the sea ({below_sea})");
}

// spec: GEN-220
#[test]
fn a_relief_scale_moves_no_climate_and_a_gathered_batch_reads_the_same_block() {
    use planet_generators::climate::climate_tile_direct;
    use planet_generators::global::{LatticeSource, ScaledLattice};
    let g = bake(SEED, &TangentWarp, 64, 2).unwrap();
    let grid = GridSource(&g);
    // A source with the block structure of the tile store (8 cells a block), so `climate_tile` gathers the cells of a tile into a table (GEN-020).
    struct Blocky<'a>(&'a GridSource<'a>);
    impl LatticeSource for Blocky<'_> {
        fn res(&self) -> u32 {
            self.0.res()
        }
        fn at(&self, face: Face, i: u32, j: u32) -> Result<planet_generators::global::GlobalSample, planet_generators::global::ReadError> {
            self.0.at(face, i, j)
        }
        fn block_cells(&self) -> u32 {
            8
        }
    }
    let blocky = Blocky(&grid);
    // The bake's own temperature is kept by the scaled source and its elevation is the scaled one: the block holds the temperature at sea level that the scaled relief's lapse returns to the bake's own (GEN-033:
    // the climate is the bake's own, so a relief scale moves no biome), at every lattice node and so in the field the renderer shows (the fragment's lapse at the scaled mesh height).
    let scaled = ScaledLattice::new(&blocky, 2.5);
    let sea = SeaLevelLattice(&scaled);
    let mut land = 0usize;
    for face in 0..6u8 {
        for l in (0..=64u32).step_by(2) {
            for k in (0..=64u32).step_by(2) {
                let (raw, got) = (grid.at(Face(face), k, l).unwrap(), sea.at(Face(face), k, l).unwrap());
                let shown = f64::from(got.temperature_c) - planet_generators::global::lapse_c(f64::from(got.elevation_m));
                assert!(
                    (shown - f64::from(raw.temperature_c)).abs() < 2e-5,
                    "node ({face}, {k}, {l}): a relief scale moves the temperature from {} to {shown}",
                    raw.temperature_c
                );
                land += usize::from(raw.elevation_m > 0.0);
            }
        }
    }
    assert!(land > 200, "the nodes include land ({land})");
    for t in [id(0, 3, 2, 3), id(2, 3, 5, 2), id(4, 6, 40, 20)] {
        let direct = climate_tile_direct(&scaled, t).unwrap();
        assert_eq!(climate_tile(&scaled, t).unwrap(), direct, "{t:?}: the gathered read of a scaled source differs");
        assert_eq!(climate_tile(&blocky, t).unwrap(), climate_tile_direct(&grid, t).unwrap(), "{t:?}: the gathered read differs");
    }
}

// spec: GEN-021
#[test]
fn neighbouring_tiles_share_their_border_texels_also_across_a_face_edge() {
    let g = bake(SEED, &TangentWarp, 64, 2).unwrap();
    let src = GridSource(&g);
    // Same face: tile (x, y) and (x + 1, y) at level 4.
    let (l, r) = (climate_tile(&src, id(1, 4, 6, 9)).unwrap(), climate_tile(&src, id(1, 4, 7, 9)).unwrap());
    for b in 0..CLIMATE_EDGE {
        assert_eq!(l.texel(CLIMATE_EDGE - 1, b), r.texel(0, b), "row {b}");
    }
    // Across face edges: every pair of texels of two tiles of different faces that have bit-equal directions has equal values.
    let mut matched = 0;
    for f in 0..6u8 {
        for other in (f + 1)..6u8 {
            for (x, y) in [(0u32, 0u32), (0, 3), (3, 0), (3, 3), (0, 1), (2, 3), (3, 2)] {
                for (x2, y2) in [(0u32, 0u32), (0, 3), (3, 0), (3, 3), (0, 1), (2, 3), (3, 2)] {
                    let (a, b) = (id(f, 2, x, y), id(other, 2, x2, y2));
                    let (ca, cb) = (climate_tile(&src, a).unwrap(), climate_tile(&src, b).unwrap());
                    for ia in 0..CLIMATE_EDGE {
                        for ib in 0..CLIMATE_EDGE {
                            let da = a.sample_direction(&TangentWarp, CLIMATE_CELLS, ia as u32, ib as u32);
                            for ja in 0..CLIMATE_EDGE {
                                for jb in 0..CLIMATE_EDGE {
                                    let d2 = b.sample_direction(&TangentWarp, CLIMATE_CELLS, ja as u32, jb as u32);
                                    if (da.x.to_bits(), da.y.to_bits(), da.z.to_bits()) == (d2.x.to_bits(), d2.y.to_bits(), d2.z.to_bits())
                                    {
                                        assert_eq!(ca.texel(ia, ib), cb.texel(ja, jb), "faces {f} and {other}");
                                        matched += 1;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    assert!(matched > 0, "no shared border texels were compared across faces");
}

fn hashes(threads: usize) -> Vec<u64> {
    let g = bake(SEED, &TangentWarp, 64, 2).unwrap();
    let tiles: Vec<TileId> = (0..24u32).map(|k| id((k % 6) as u8, 5, (k * 7) % 32, (k * 13) % 32)).collect();
    let mut out = vec![0u64; tiles.len()];
    std::thread::scope(|s| {
        let per = tiles.len().div_ceil(threads);
        for (chunk_t, chunk_o) in tiles.chunks(per).zip(out.chunks_mut(per)) {
            let g = &g;
            s.spawn(move || {
                let src = GridSource(g);
                for (t, o) in chunk_t.iter().zip(chunk_o) {
                    *o = climate_tile(&src, *t).unwrap().content_hash();
                }
            });
        }
    });
    out
}

// spec: GEN-021, CON-14
#[test]
fn the_climate_is_bit_identical_across_thread_counts_and_matches_the_known_answers() {
    let one = hashes(1);
    assert_eq!(one, hashes(5), "thread count changed a climate texture");
    assert_eq!(one, hashes(24));
    // Known answers (CI runs this on Windows and Linux): CLIMATE_VERSION 2 (1 -> 2: the block holds the temperature at sea level, GEN-220; the texels of land move, the version word moves with it), READER_VERSION 1, GLOBAL_VERSION 5 (4 -> 5: the hill band moved the heights of land and so the temperature texels; the construction is unchanged, so CLIMATE_VERSION stays; 3 -> 4: the ocean channel, no texel moves; 2 -> 3: latitude from COORD's +z pole instead of d.y; the texel construction is unchanged, so CLIMATE_VERSION stays and the version word moves through GLOBAL_VERSION).
    let probe: Vec<u64> = vec![one[0], one[1], one[2], one[23]];
    assert_eq!(probe, KNOWN_CLIMATE, "climate content hashes changed: {probe:016x?}: bump CLIMATE_VERSION and re-record");
    assert_eq!(climate_version_word(), KNOWN_VERSION_WORD, "the version word changed: {:#018x}", climate_version_word());
}

const KNOWN_CLIMATE: [u64; 4] = [0xa462d5f57fe8be1f, 0x1663987a8850ef8f, 0x38fd3b761178af5b, 0xc3c831a71b7ed474]; // CLIMATE_VERSION 2 (GEN-220: T0); the first tile is all sea, so its hash is the one of version 1
const KNOWN_VERSION_WORD: u64 = 0x9547c08c1977f0a5; // moved with CLIMATE_VERSION 2 (GEN-220; was 0x0eba4547b0a350d4 under 1); earlier with GLOBAL_VERSION 9 (the shelf's coast lattice, GEN-136; was 0xbe72ef1acd37fcd8 under 8); then GLOBAL_VERSION 8 (the shelf profile, GEN-118; was 0x04c6bc3b08350c89 under 7); then GLOBAL_VERSION 7 (the orographic climate, GEN-117; was 0x2097a6a7c9a9271c under 6)

// spec: GEN-021
#[test]
fn the_analytic_climate_is_a_pure_function_of_seed_and_tile() {
    let t = id(4, 7, 33, 90);
    let a = analytic_climate(SEED, &TangentWarp, t);
    assert_eq!(a, analytic_climate(SEED, &TangentWarp, t));
    assert_ne!(a, analytic_climate(SEED + 1, &TangentWarp, t));
    assert_eq!(a, Reference(SEED).climate(&TangentWarp, t), "the reference field's default is the analytic climate");
    let equator = analytic_climate(SEED, &TangentWarp, id(0, 3, 4, 4));
    // Face 4 is the +z face: its centre tile is at the north pole of COORD (latitude about 90), face 0 (+x) is on the equator.
    let pole = analytic_climate(SEED, &TangentWarp, id(4, 3, 4, 4));
    let (t_eq, t_pole) = (equator.texel(4, 4).0, pole.texel(4, 4).0);
    assert!(t_eq > t_pole + 30.0, "equator {t_eq} C, pole {t_pole} C");
    let south = analytic_climate(SEED, &TangentWarp, id(5, 3, 4, 4));
    assert!(t_eq > south.texel(4, 4).0 + 30.0, "the south pole (-z face) is cold too");
}

// spec: GEN-021
#[test]
fn the_texture_round_trips_through_its_bytes_and_the_slot_words() {
    let a = analytic_climate(SEED, &TangentWarp, id(1, 6, 10, 20));
    assert_eq!(ClimateTexture::from_bytes(&a.to_bytes()), a);
    assert_eq!(a.to_bytes().len(), CLIMATE_BYTES);
    assert_eq!(CLIMATE_BYTES, 324);
    // The slot's climate block (GEN-025): 81 words, temperature in the low half, precipitation in the high half.
    let words = a.to_words();
    assert_eq!(words.len(), CLIMATE_TEXELS);
    assert_eq!(ClimateTexture::from_words(&words), a);
    for (k, w) in words.iter().enumerate() {
        assert_eq!((w & 0xffff) as u16, a.temperature[k]);
        assert_eq!((w >> 16) as u16, a.precipitation[k]);
    }
}

// spec: GEN-021, GEN-019
#[test]
fn a_compact_tile_carries_the_climate_of_its_field_and_a_vertex_tile_the_same() {
    let t = id(2, 8, 77, 31);
    let f = Reference(SEED);
    let c = compact_tile_field(&f, &TangentWarp, t, 32, R);
    let m = tile_mesh_field(&f, &TangentWarp, t, 32, R);
    assert_eq!(c.climate(), f.climate(&TangentWarp, t));
    assert_eq!(m.climate, c.climate(), "a tile has one climate whichever format it is in");
    // The texels hold 8,712 bytes whatever the climate; the climate block is 324 bytes of the slot (GEN-025).
    assert_eq!(c.texel_data().len(), 8_712);
    let slot = c.slot_data();
    assert_eq!(slot[128..452], c.climate().to_bytes(), "the slot's climate block is the pack's 324 bytes");
    assert!(c.texels.iter().all(|t| t[1] >> 30 == 0), "no texel carries climate");
}

struct Other<'a>(&'a Reference);

impl HeightField for Other<'_> {
    fn height(&self, d: planet_core::Vec3) -> f64 {
        self.0.height(d)
    }
    fn seed(&self) -> u64 {
        self.0.seed()
    }
    fn implementation_id(&self) -> &'static str {
        self.0.implementation_id()
    }
    fn version(&self) -> u32 {
        self.0.version()
    }
    fn max_abs_height_m(&self) -> f64 {
        self.0.max_abs_height_m()
    }
    fn climate_version_word(&self) -> u64 {
        12345
    }
}

// spec: GEN-021
#[test]
fn the_mesh_key_names_the_climate_version_and_the_bilinear_lookup_is_exact_at_texels() {
    let f = Reference(SEED);
    let t = id(2, 8, 77, 31);
    let k = mesh_key_field(&f, &TangentWarp, t, 32, R);
    assert_ne!(k, mesh_key_field(&Other(&f), &TangentWarp, t, 32, R), "a field with another climate version keys differently");
    // The lookup is the texel at texel positions and linear between.
    let c = analytic_climate(SEED, &TangentWarp, t);
    for (a, b) in [(0usize, 0usize), (3, 5), (8, 8), (8, 0)] {
        assert_eq!(c.sample(a as f32 / 8.0, b as f32 / 8.0), c.texel(a, b));
    }
    let (m0, m1) = (c.texel(2, 3), c.texel(3, 3));
    let mid = c.sample(2.5 / 8.0, 3.0 / 8.0);
    assert!((mid.0 - 0.5 * (m0.0 + m1.0)).abs() < 1e-5 && (mid.1 - 0.5 * (m0.1 + m1.1)).abs() < 1e-3);
    // A vertex at a texel position takes the texel's value.
    assert_eq!(c.vertex_value(8, 12, 32), [c.temperature[3 * 9 + 2], c.precipitation[3 * 9 + 2]]);
}

// spec: GEN-021, GEN-010
#[test]
fn fields_over_a_bake_take_their_climate_from_the_integer_reader_and_key_with_the_bake_version_word() {
    use planet_generators::erosion::ErosionGenerator;
    use planet_generators::terrain::TerrainGenerator;
    use planet_world_def::{BodyId, GenContext, WorldDefinition};
    let g = bake(SEED, &TangentWarp, 64, 2).unwrap();
    let src = GridSource(&g);
    let def = WorldDefinition::single_planet(R, SEED);
    let t = id(3, 6, 20, 41);
    let want = climate_tile(&src, t).unwrap();
    let key = [7u8; 16];
    let terrain = TerrainGenerator.field(&GenContext::new(&def), BodyId::PLANET, &src, key).unwrap();
    let eroded = ErosionGenerator.field(&GenContext::new(&def), BodyId::PLANET, &src, key).unwrap();
    for (name, f) in [("terrain", &terrain as &dyn HeightField), ("eroded", &eroded as &dyn HeightField)] {
        assert_eq!(f.climate(&TangentWarp, t), want, "{name}: the climate is the reader's, not the analytic function's");
        // the eroded field folds the turned creases (GEN-140, on by default) into its word; the terrain field has no creases
        let word =
            if name == "eroded" { planet_generators::height::turned_noise_word(climate_version_word()) } else { climate_version_word() };
        assert_eq!(f.climate_version_word(), word, "{name}");
        assert_ne!(f.climate(&TangentWarp, t), analytic_climate(SEED, &TangentWarp, t), "{name}: the bake and the analytic climate differ");
    }
    assert_eq!(climate_tile(&src, t).unwrap(), want);
    assert_ne!(climate_version_word(), planet_generators::climate::analytic_version_word());
}

/// A field of a constant height (its own world, not the generator's).
struct Level(f64);

impl HeightField for Level {
    fn height(&self, _: planet_core::Vec3) -> f64 {
        self.0
    }
    fn seed(&self) -> u64 {
        SEED
    }
    fn implementation_id(&self) -> &'static str {
        "test-level"
    }
    fn version(&self) -> u32 {
        1
    }
    fn max_abs_height_m(&self) -> f64 {
        self.0.abs()
    }
}

// spec: GEN-021, GEN-220
#[test]
fn the_climate_of_a_field_without_a_bake_is_the_formula_at_sea_level_over_its_own_seed_and_not_the_generators_world() {
    use planet_generators::climate::{analytic_version_word, height_climate};
    use planet_generators::global::climate_from_elevation;
    let (f, t) = (Reference(SEED), id(2, 8, 77, 31));
    let got = f.climate(&TangentWarp, t);
    // Exactly the formula at sea level (T0, GEN-220) at each texel's direction: the field's heights do not enter.
    let (mut temp, mut precip) = ([0f32; CLIMATE_TEXELS], [0f32; CLIMATE_TEXELS]);
    for b in 0..CLIMATE_EDGE {
        for a in 0..CLIMATE_EDGE {
            let d = t.sample_direction(&TangentWarp, CLIMATE_CELLS, a as u32, b as u32);
            (temp[b * CLIMATE_EDGE + a], precip[b * CLIMATE_EDGE + a]) = climate_from_elevation(SEED, d, 0.0, 0.0);
        }
    }
    assert_eq!(got, ClimateTexture::from_f32(&temp, &precip), "the reference field's climate is the formula at sea level");
    assert_eq!(got, height_climate(SEED, &TangentWarp, t));
    // Not the generator's: the same seed's global-coarse field (its continents) gives other texels.
    let differs = (0..6u8)
        .flat_map(|face| (0..4u32).map(move |x| id(face, 2, x, 1)))
        .any(|tile| f.climate(&TangentWarp, tile) != analytic_climate(SEED, &TangentWarp, tile));
    assert!(
        differs,
        "the reference field's climate does not read the generator's world: some tile of level 2 differs from the generator's"
    );
    // The version word names the function, not the generator: it does not fold GLOBAL_VERSION (a generator change moves no such field's keys).
    assert_ne!(analytic_version_word(), climate_version_word());
}

// spec: GEN-021, GEN-220
#[test]
fn the_block_of_a_field_without_a_bake_does_not_depend_on_its_altitude_and_the_query_applies_the_lapse() {
    let t = id(1, 6, 10, 20);
    let (low, high) = (Level(0.0).climate(&TangentWarp, t), Level(2_000.0).climate(&TangentWarp, t));
    // GEN-220: the block is the temperature at sea level whatever the field's heights, a field below the datum included.
    assert_eq!(low, high, "the block holds T0: the field's altitude does not enter it");
    assert_eq!(Level(-500.0).climate(&TangentWarp, t), low);
    // The query takes the lapse with the point's own height: 6.5 degrees per km over 2 km, none at or below the datum.
    for (u, v) in [(0.0f32, 0.0f32), (0.3, 0.8), (1.0, 1.0)] {
        let (t0, p0) = low.sample(u, v);
        assert_eq!(low.sample_at(u, v, 0.0), (t0, p0));
        assert_eq!(low.sample_at(u, v, -300.0), (t0, p0), "below the datum the lapse is zero");
        let (t2, p2) = low.sample_at(u, v, 2_000.0);
        assert!((t0 - t2 - 13.0).abs() < 1e-5, "({u}, {v}) cools by {} over 2 km, not 13 degrees", t0 - t2);
        assert_eq!(p0, p2, "the rain does not depend on the height");
        assert!((t0 - low.sample_at(u, v, 9_000.0).0 - 58.5).abs() < 1e-4);
    }
}

// spec: GEN-220
#[test]
fn the_temperature_at_a_height_is_the_sea_level_temperature_less_the_lapse() {
    use planet_generators::global::{lapse_c, temperature_c, LAPSE_C_PER_KM};
    assert_eq!(LAPSE_C_PER_KM, 6.5);
    assert_eq!(lapse_c(-4_000.0), 0.0);
    assert_eq!(lapse_c(0.0), 0.0);
    assert_eq!(lapse_c(1_000.0), 6.5);
    let mut state = 0x9e37_79b9_7f4a_7c15u64;
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 11) as f64 / (1u64 << 53) as f64
    };
    for _ in 0..500 {
        let seed = (next() * 1.0e6) as u64;
        let d = planet_core::Vec3::new(next() - 0.5, next() - 0.5, next() - 0.5).normalized();
        let h = next() * 13_000.0 - 4_000.0;
        let t0 = temperature_c(seed, d, 0.0);
        assert!((temperature_c(seed, d, h) - (t0 - lapse_c(h))).abs() < 1e-9, "seed {seed} at {h} m");
    }
}

/// Rain on a lattice of 512 cells a face, as fine as the orographic climate's: 200 mm, and 3,000 mm on the crest of a range 50 km wide along a great circle that crosses the lattice lines at an angle.
struct Range;

impl Range {
    const NORMAL: planet_core::Vec3 = planet_core::Vec3 { x: -0.36, y: 0.48, z: 0.8 };

    fn rain(d: planet_core::Vec3) -> f64 {
        let km = R / 1000.0 * libm::fabs(libm::asin(d.dot(Self::NORMAL)));
        200.0 + 2800.0 * (1.0 - km / 25.0).max(0.0)
    }

    /// Points on the crest, away from the poles of the great circle's frame.
    fn crest() -> impl Iterator<Item = planet_core::Vec3> {
        let u = Self::NORMAL.cross(planet_core::Vec3::new(1.0, 0.0, 0.0)).normalized();
        let v = Self::NORMAL.cross(u);
        (0..4000).map(move |k| {
            let a = core::f64::consts::TAU * f64::from(k) / 4000.0;
            (u * libm::cos(a) + v * libm::sin(a)).normalized()
        })
    }
}

impl planet_generators::global::LatticeSource for Range {
    fn res(&self) -> u32 {
        512
    }
    fn at(&self, face: Face, i: u32, j: u32) -> Result<planet_generators::global::GlobalSample, planet_generators::global::ReadError> {
        let c = |k: u32| f64::from(2 * k) / 512.0 - 1.0;
        let d = planet_core::cube::face_to_direction(&TangentWarp, face, c(i), c(j));
        Ok(planet_generators::global::GlobalSample {
            continent: 1.0,
            elevation_m: 0.0,
            temperature_c: 10.0,
            precipitation_mm: Self::rain(d) as f32,
        })
    }
}

/// The rain a fragment at `d` shows when a tile of `level` draws it.
fn drawn_rain(level: u8, far_rain: FarRain, tiles: &mut std::collections::HashMap<u64, ClimateTexture>, d: planet_core::Vec3) -> f64 {
    let t = TileId::from_direction(&TangentWarp, d, level);
    let c = tiles.entry(t.raw()).or_insert_with(|| climate_tile_direct_with(&Range, t, far_rain).unwrap());
    let (_, s, v) = planet_core::cube::direction_to_face(&TangentWarp, d);
    let (s0, s1, t0, t1) = t.bounds();
    f64::from(c.sample(((s - s0) / (s1 - s0)) as f32, ((v - t0) / (t1 - t0)) as f32).1)
}

// spec: GEN-021
#[test]
fn the_mean_rain_of_a_far_tile_draws_a_narrow_range_as_a_line_and_changes_less_with_the_level() {
    // For each level the spread of the rain along the crest over its mean above the plain (a line has none, dots have much), and the mean change to the next level.
    let along = |far_rain: FarRain, level: u8| -> (f64, f64) {
        let (mut here, mut next) = (std::collections::HashMap::new(), std::collections::HashMap::new());
        let (mut v, mut change) = (Vec::new(), 0.0);
        for d in Range::crest() {
            let a = drawn_rain(level, far_rain, &mut here, d);
            change += libm::fabs(a - drawn_rain(level + 1, far_rain, &mut next, d));
            v.push(a - 200.0);
        }
        let n = v.len() as f64;
        let mean = v.iter().sum::<f64>() / n;
        let var = v.iter().map(|x| (x - mean) * (x - mean)).sum::<f64>() / n;
        (libm::sqrt(var) / mean, change / n)
    };
    for level in [3u8, 4] {
        let (point, mean) = (along(FarRain::Point, level), along(FarRain::Mean, level));
        assert!(point.0 > 0.6, "level {level}: the case shows the dots of point samples: a spread of {:.2}", point.0);
        assert!(
            mean.0 < 0.5 * point.0,
            "level {level}: the spread along the crest is {:.2} with the mean, {:.2} with points",
            mean.0,
            point.0
        );
        assert!(
            mean.1 < point.1,
            "level {level}: the change to the next level is {:.0} mm with the mean, {:.0} mm with points",
            mean.1,
            point.1
        );
    }
}

// spec: GEN-021
#[test]
fn the_mean_rain_changes_the_far_levels_alone_and_never_the_temperature_and_is_off() {
    let rain = |c: &ClimateTexture| c.precipitation;
    for level in 2..=8u8 {
        let mut moved = 0;
        for d in Range::crest().step_by(400) {
            let t = TileId::from_direction(&TangentWarp, d, level);
            let (p, m) =
                (climate_tile_direct_with(&Range, t, FarRain::Point).unwrap(), climate_tile_direct_with(&Range, t, FarRain::Mean).unwrap());
            assert_eq!(p.temperature, m.temperature, "{t:?}");
            moved += usize::from(rain(&p) != rain(&m));
        }
        assert_eq!(moved > 0, level <= RAIN_MEAN_MAX_LEVEL, "level {level}: {moved} tiles moved");
    }
    // A texel at the finest level of the mean is two cells of the rain's lattice wide, one at the next: there a point sample misses nothing.
    let texels = |level: u8| u64::from(CLIMATE_CELLS) << level;
    let cells = planet_generators::orography::OROGRAPHY_CELLS as u64;
    assert!(texels(RAIN_MEAN_MAX_LEVEL) < cells && texels(RAIN_MEAN_MAX_LEVEL + 1) == cells);
    assert_eq!(FAR_RAIN, FarRain::Point, "off until the owner's look; switching it on raises CLIMATE_VERSION");
}

// spec: GEN-021
#[test]
fn tiles_of_one_level_share_the_mean_rain_of_their_border_texels_also_across_a_face_edge() {
    use std::collections::HashMap;
    for level in [3u8, 5] {
        // The tiles round the crest where it crosses face edges, and their neighbours: every texel by the bits of its direction.
        let mut seen: HashMap<[u64; 3], (TileId, u16)> = HashMap::new();
        let mut tiles = std::collections::BTreeSet::new();
        let mut last = None;
        for d in Range::crest() {
            let t = TileId::from_direction(&TangentWarp, d, level);
            if last.is_some_and(|l: TileId| l.face() != t.face()) {
                tiles.insert(t);
                tiles.extend(t.neighbors8());
            }
            last = Some(t);
        }
        let (mut shared, mut across) = (0, 0);
        for t in tiles {
            let c = climate_tile_direct_with(&Range, t, FarRain::Mean).unwrap();
            for b in 0..CLIMATE_EDGE {
                for a in 0..CLIMATE_EDGE {
                    let d = t.sample_direction(&TangentWarp, CLIMATE_CELLS, a as u32, b as u32);
                    let value = c.precipitation[b * CLIMATE_EDGE + a];
                    if let Some((o, v)) = seen.insert([d.x.to_bits(), d.y.to_bits(), d.z.to_bits()], (t, value)) {
                        assert_eq!(v, value, "{o:?} and {t:?} at texel ({a}, {b})");
                        shared += 1;
                        across += usize::from(o.face() != t.face());
                    }
                }
            }
        }
        assert!(shared > 100 && across > 20, "level {level}: {shared} shared texels, {across} across a face edge");
    }
}

// spec: GEN-021, GEN-020
#[test]
fn the_mean_rain_of_a_gathered_source_is_the_direct_reads_and_holds_at_the_poles_and_a_cube_corner() {
    use planet_generators::global::{gather_cells, GlobalSample, LatticeSource, ReadError};
    struct Blocky;
    impl LatticeSource for Blocky {
        fn res(&self) -> u32 {
            Range.res()
        }
        fn at(&self, face: Face, i: u32, j: u32) -> Result<GlobalSample, ReadError> {
            Range.at(face, i, j)
        }
        fn block_cells(&self) -> u32 {
            64
        }
    }
    let v = planet_core::Vec3::new;
    let near = [v(0.0, 0.0, 1.0), v(0.0, 0.0, -1.0), v(1.0, 1.0, 1.0).normalized()];
    for level in [3u8, 5] {
        for d in near {
            let t = TileId::from_direction(&TangentWarp, d, level);
            let mut tiles = t.neighbors8();
            tiles.push(t);
            for t in tiles {
                let direct = climate_tile_direct_with(&Range, t, FarRain::Mean).unwrap();
                let table = gather_cells(&Blocky, &|g| {
                    let _ = climate_tile_direct_with(g, t, FarRain::Mean);
                })
                .expect("a source with blocks is gathered");
                assert_eq!(climate_tile_direct_with(&table, t, FarRain::Mean).unwrap(), direct, "{t:?}: the gathered read differs");
                for b in 0..CLIMATE_EDGE {
                    for a in 0..CLIMATE_EDGE {
                        let mm = direct.texel(a, b).1;
                        assert!((199.0..=3001.0).contains(&mm), "{t:?} ({a}, {b}): {mm} mm is outside the source's range");
                    }
                }
            }
        }
    }
}
