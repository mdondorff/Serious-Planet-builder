//! REND-049, TEST-258, tier C: what the shadow march costs, in steps (CON-20: counts, never a time). Over steep ground in a clipmap as wide as the
//! viewer's, the shader takes the steps of its CPU twin, ends a ray above the ground it can meet with the answer of the longer walk, and stays under
//! a step limit per sun.

#[path = "support/march_twin.rs"]
mod march_twin;

use march_twin::{Clip, Sun, Walk};
use planet_render::march::{beyond_clipmap_m, MarchParams, MarchResult, ShadowMarchGpu, MAX_MARCH_M, PENUMBRA_SEARCH_M, SUN_DISC_TAN};
use planet_render::shadow::{ClipmapGpu, CoarseCubeGpu};
use planet_render::{AdapterPolicy, GpuContext};

const TEXELS: u32 = 256;
/// Texels of 1 m to 4,096 m: the outermost window reaches 524 km, as the viewer's.
const LEVELS: usize = 13;
const DROP: f32 = 0.5 / 6_371_000.0;
/// The most any ground of the world of frame 47911 can reach, metres.
const CEILING_M: f32 = 11_245.0;
const SIDE: u32 = 64;
/// Sun elevation in degrees, the most steps a ray (mean), the least share the shorter walk saves.
const LIMITS: [(f32, f64, f64); 4] = [(60.0, 6.5, 0.4), (25.0, 16.0, 0.2), (6.0, 49.0, 0.03), (2.0, 41.0, 0.0)];

/// Ridges of 24 km to 110 m, up to 1,878 m high, less the sphere's drop; an octave a texel cannot hold gives its mean.
fn ground(x: f32, y: f32, texel_m: f32) -> f32 {
    let octaves = [
        (24_000.0f32, 900.0f32, 0.3f32),
        (9_000.0, 600.0, 1.4),
        (3_100.0, 250.0, 2.2),
        (1_100.0, 90.0, 0.9),
        (370.0, 30.0, 2.7),
        (110.0, 8.0, 1.9),
    ];
    let mut h = 0.0;
    for (length, amount, turn) in octaves {
        let along = |a: f32| libm::sinf(core::f32::consts::PI * (x * libm::cosf(a) + y * libm::sinf(a)) / length + turn);
        let ridge = 1.0 - 0.5 * (along(turn).abs() + along(turn + 1.9).abs());
        h += amount * if length > 2.0 * texel_m { ridge } else { 0.36 };
    }
    h - DROP * (x * x + y * y)
}

fn sun(elevation_deg: f32) -> Sun {
    let e = elevation_deg.to_radians();
    let (x, y) = (-libm::cosf(0.13), -libm::sinf(0.13));
    Sun { dir: [x * libm::cosf(e), y * libm::cosf(e), libm::sinf(e)], tan: SUN_DISC_TAN }
}

fn mean(steps: &[u32]) -> f64 {
    steps.iter().map(|s| f64::from(*s)).sum::<f64>() / steps.len() as f64
}

// spec: TEST-258, REND-049
#[test]
fn the_march_takes_its_twins_steps_and_ends_above_the_ground_it_can_meet() {
    let clip = Clip::new(TEXELS as i32, LEVELS, 1.0, &ground);
    let ctx = GpuContext::new(AdapterPolicy::from_env()).expect("adapter");
    let gpu = ClipmapGpu::new(&ctx, TEXELS, LEVELS, 16);
    for (k, mips) in clip.mips.iter().enumerate() {
        gpu.upload_level(&ctx, k, &mips[0]);
    }
    gpu.rebuild_all_mips(&ctx);
    let cube = CoarseCubeGpu::new(&ctx, 16, 16);
    let march = ShadowMarchGpu::new(&ctx);
    // Receivers on the ground of a square of 3 km.
    let receivers: Vec<[f32; 4]> = (0..SIDE * SIDE)
        .map(|i| {
            let (x, y) = (((i % SIDE) as f32 - 31.3) * 47.0, ((i / SIDE) as f32 - 31.7) * 47.0);
            [x, y, clip.ground(x, y), 1.0]
        })
        .collect();
    let beyond = beyond_clipmap_m(CEILING_M, DROP, &clip.levels, [0.0, 0.0, 1_500.0]);
    let end = CEILING_M.min(beyond.max(clip.highest()));
    assert!(end < 2_000.0, "the ray ends at {end} m, the clipmap's highest ground is {} m", clip.highest());
    let run = |s: &Sun, beyond_m: f32| -> MarchResult {
        let p = MarchParams {
            sun: s.dir,
            sun_tan: s.tan,
            drop_coefficient: DROP,
            max_distance_m: MAX_MARCH_M,
            penumbra_search_m: PENUMBRA_SEARCH_M,
            levels: clip.levels.clone(),
            use_cube: true,
            anchor: [0.0, 0.0, 1.0],
            east: [1.0, 0.0, 0.0],
            north: [0.0, 1.0, 0.0],
            cube_texel_m: 100_000.0,
            ceiling_m: CEILING_M,
            beyond_m,
            dirty_since: 0,
        };
        march.run(&ctx, &gpu, &cube, &p, &receivers, SIDE, SIDE)
    };
    let mut table = Vec::new();
    let mut failed = false;
    // Per sun: the most steps a ray (mean), and the least the shorter walk saves of them.
    for (elevation, most, saved) in LIMITS {
        let s = sun(elevation);
        let (long, short) = (run(&s, f32::MAX), run(&s, beyond));
        let twin: Vec<(f32, u32)> = receivers
            .iter()
            .map(|r| clip.march([r[0], r[1], r[2]], &s, &Walk { penumbra_m: PENUMBRA_SEARCH_M, max_m: MAX_MARCH_M, end_m: end }))
            .collect();
        let differ = long.visibility.iter().zip(&short.visibility).filter(|(a, b)| a != b).count();
        // An adapter may contract or reorder f32 operations, so single rays that graze a cell may take another path.
        let off = short.steps.iter().zip(&twin).filter(|(a, t)| **a != t.1).count();
        let vis_off = short.visibility.iter().zip(&twin).filter(|(a, t)| (*a - t.0).abs() > 0.02).count();
        let twin_mean = mean(&twin.iter().map(|t| t.1).collect::<Vec<_>>());
        let (l, h) = (mean(&long.steps), mean(&short.steps));
        let shadowed = short.visibility.iter().filter(|v| **v < 0.5).count();
        let longer = short.steps.iter().zip(&long.steps).filter(|(a, b)| a > b).count();
        let ok = differ == 0
            && longer == 0
            && h <= most
            && h <= (1.0 - saved) * l
            && off * 100 <= receivers.len()
            && vis_off * 100 <= receivers.len();
        failed |= !ok;
        table.push(format!(
            "sun {elevation:4.0}: steps {h:.2} (at most {most}), longer walk {l:.2}, twin {twin_mean:.2}; rays whose answer the longer walk changes \
             {differ}; rays off the twin: steps {off}, visibility {vis_off} of {}; in shadow {shadowed} {}",
            receivers.len(),
            if ok { "ok" } else { "FAIL" }
        ));
    }
    println!("test258:\n{}", table.join("\n"));
    assert!(!failed, "the march's work or its answer moved:\n{}", table.join("\n"));
}

// spec: REND-049
#[test]
fn a_ray_that_just_clears_the_highest_ground_keeps_its_penumbra() {
    let ctx = GpuContext::new(AdapterPolicy::from_env()).expect("adapter");
    let gpu = ClipmapGpu::new(&ctx, TEXELS, 4, 16);
    let cube = CoarseCubeGpu::new(&ctx, 16, 16);
    let march = ShadowMarchGpu::new(&ctx);
    // The highest ground of the clipmap, its height and its width toward the sun, and the sun: a thin wall and two flat hills.
    for (height, width, elevation) in [(5.0f32, 2.0f32, 15.0f32), (10.0, 300.0, 25.0), (100.0, 300.0, 60.0)] {
        let clip = Clip::new(TEXELS as i32, 4, 1.0, &|x, _, _| if x < 0.0 && x > -width { height } else { 0.0 });
        for (k, mips) in clip.mips.iter().enumerate() {
            gpu.upload_level(&ctx, k, &mips[0]);
        }
        gpu.rebuild_all_mips(&ctx);
        // Receivers over the edge of the shadow, 0.9 to 1.1 times its length.
        let tip = height / libm::tanf(elevation.to_radians());
        let receivers: Vec<[f32; 4]> =
            (0..SIDE * SIDE).map(|i| [tip * (0.9 + 0.2 * i as f32 / (SIDE * SIDE) as f32), 0.3, 0.0, 1.0]).collect();
        let e = elevation.to_radians();
        let run = |beyond_m: f32| {
            let p = MarchParams {
                sun: [-libm::cosf(e), 0.0, libm::sinf(e)],
                sun_tan: SUN_DISC_TAN,
                drop_coefficient: 0.0,
                max_distance_m: MAX_MARCH_M,
                penumbra_search_m: PENUMBRA_SEARCH_M,
                levels: clip.levels.clone(),
                use_cube: false,
                anchor: [0.0, 0.0, 1.0],
                east: [1.0, 0.0, 0.0],
                north: [0.0, 1.0, 0.0],
                cube_texel_m: 100_000.0,
                ceiling_m: CEILING_M,
                beyond_m,
                dirty_since: 0,
            };
            march.run(&ctx, &gpu, &cube, &p, &receivers, SIDE, SIDE)
        };
        let (long, short) = (run(f32::MAX), run(0.0));
        let part = long.visibility.iter().filter(|v| **v > 0.0 && **v < 1.0).count();
        assert!(part > 100, "{height} m at {elevation} degrees: {part} receivers in the penumbra, the check does not exercise its case");
        let worst = long.visibility.iter().zip(&short.visibility).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
        assert_eq!(worst, 0.0, "{height} m at {elevation} degrees: the shorter walk moves a visibility by {worst}");
        assert!(short.steps.iter().zip(&long.steps).all(|(a, b)| a <= b), "{height} m at {elevation} degrees: a ray takes more steps");
    }
}

// spec: REND-046, REND-049
#[test]
fn a_ray_along_an_axis_far_from_the_anchor_does_not_stall_at_a_cell_border() {
    let ctx = GpuContext::new(AdapterPolicy::from_env()).expect("adapter");
    let gpu = ClipmapGpu::new(&ctx, TEXELS, 4, 16);
    let cube = CoarseCubeGpu::new(&ctx, 16, 16);
    let march = ShadowMarchGpu::new(&ctx);
    let e = 15f32.to_radians();
    let count = SIDE * SIDE;
    // The camera up to the end of the anchor's reach on both axes; a wall 100 m high 200 to 300 m toward a sun at 15 degrees. A texel that is a
    // tile's sample spacing is no power of two, and the quotients of the cells round.
    for (texel, far) in
        [(1.0f32, 4_096.0f32), (1.192_992_1, 1_024.0), (1.192_992_1, 2_100.0), (1.192_992_1, 3_000.0), (1.192_992_1, 4_096.0)]
    {
        let clip =
            Clip::around([far, far], TEXELS as i32, 4, texel, &|_, y, _| if y > far + 200.0 && y < far + 300.0 { 100.0 } else { 0.0 });
        for (k, mips) in clip.mips.iter().enumerate() {
            gpu.upload_level(&ctx, k, &mips[0]);
        }
        gpu.rebuild_all_mips(&ctx);
        for aside in [-1.0e-3f32, -1.0e-4, -5.0e-5, -2.0e-5, 2.0e-5, 1.0e-4] {
            // Receivers within 2 cm of a texel's border, on the side the ray leaves it.
            let first = (far / texel).floor() - 32.0;
            let receivers: Vec<[f32; 4]> = (0..count)
                .map(|i| {
                    let off = 0.02 * (i as f32 + 0.5) / count as f32;
                    [(first + (i % SIDE) as f32) * texel - aside.signum() * off, far + 0.4, 0.0, 1.0]
                })
                .collect();
            let p = MarchParams {
                sun: [aside * libm::cosf(e), libm::cosf(e), libm::sinf(e)],
                sun_tan: SUN_DISC_TAN,
                drop_coefficient: 0.0,
                max_distance_m: MAX_MARCH_M,
                penumbra_search_m: PENUMBRA_SEARCH_M,
                levels: clip.levels.clone(),
                use_cube: false,
                anchor: [0.0, 0.0, 1.0],
                east: [1.0, 0.0, 0.0],
                north: [0.0, 1.0, 0.0],
                cube_texel_m: 100_000.0,
                ceiling_m: CEILING_M,
                beyond_m: 0.0,
                dirty_since: 0,
            };
            let r = march.run(&ctx, &gpu, &cube, &p, &receivers, SIDE, SIDE);
            let lit = r.visibility.iter().filter(|v| **v > 0.0).count();
            let most = r.steps.iter().max().expect("rays");
            assert!(
                lit == 0 && *most <= 200,
                "texel {texel}, {far} m from the anchor, {aside} aside: {lit} of {count} receivers behind the wall are lit, a ray takes {most} steps"
            );
        }
    }
}
