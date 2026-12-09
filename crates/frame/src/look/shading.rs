//! Base shading of the lit terrain (ADR 0039 points 1, 3 and 4): the albedo of the surface from the climate field, the slope and the
//! height above the water level, Lambert diffuse under the plan's sun, the sun's direction from a time of day, and the debug views
//! (albedo only, lighting only, the climate channels). The f64 reference of every function the terrain shader evaluates lives here
//! (CON-02, CON-03): the renderer executes, the tests compare.
//!
//! Class (ADR 0035): **presentation data**. The climate field it reads is a field (GEN-021) but nothing here is stored, keyed or read
//! back. Declared bound (REND-026): the GPU albedo and radiance match this module's f64 evaluation of the same inputs within
//! `max(2e-4 |v|, 2e-5)` per channel before the f16 store, and an input that is a planet-sized value is formed from tile-local
//! quantities only (the up vector is `normalize(up0 + local / R)`, [`up_at`]), so the result does not depend on the camera.
//!
//! Colours are linear albedos from published measurement ranges for natural surfaces (Oke, *Boundary Layer Climates*, 2nd ed. 1987,
//! tables of surface albedo; the NASA Earth Observatory albedo summaries): fresh snow 0.80 to 0.90, desert sand 0.30 to 0.45, bare
//! rock 0.15 to 0.30, grassland 0.15 to 0.25, coniferous forest 0.08 to 0.15, tundra 0.15 to 0.25. The thresholds (where the
//! vegetation begins, where snow lies) are artistic parameters of the look, reviewed at the M5 gate (ADR 0037); they are data.

/// The scale a colour channel or threshold may take: albedos are in `[0, 1]`.
pub const ALBEDO_LIMITS: (f64, f64) = (0.0, 1.0);

/// Number of `vec4<f32>` words the albedo table occupies in the globals.
pub const ALBEDO_VEC4S: usize = 10;

/// The albedo table of a body (look data, ADR 0039 point 3, ADR 0042 point 6). Colours are linear RGB albedos; the thresholds
/// are the places where the mixes between them begin and end (`lo < hi` for each pair, so every smoothstep has an interval).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AlbedoParams {
    pub rock: [f64; 3],
    pub snow: [f64; 3],
    pub grass: [f64; 3],
    pub forest: [f64; 3],
    pub desert: [f64; 3],
    pub tundra: [f64; 3],
    pub beach: [f64; 3],
    pub seabed: [f64; 3],
    /// Precipitation (mm per year) below which the ground is desert and above which it is vegetated (`dry < wet`).
    pub dry_mm: f64,
    pub wet_mm: f64,
    /// Precipitation between which grass turns to forest.
    pub forest_mm_lo: f64,
    pub forest_mm_hi: f64,
    /// Temperature (degrees C) between which tundra turns to vegetation.
    pub tundra_c_lo: f64,
    pub tundra_c_hi: f64,
    /// `cos` of the slope angle (the angle between the surface normal and up) at and below which the ground is bare rock, and
    /// above which it carries soil and vegetation (`rock_cos_full < rock_cos_none`).
    pub rock_cos_full: f64,
    pub rock_cos_none: f64,
    /// Temperature at and below which snow lies fully, and at and above which none lies (`snow_c_full < snow_c_none`).
    pub snow_c_full: f64,
    pub snow_c_none: f64,
    /// `cos` of the slope below which snow does not stay and above which it lies fully (`snow_cos_none < snow_cos_full`).
    pub snow_cos_none: f64,
    pub snow_cos_full: f64,
    /// Height above the water level up to which the shore is a beach, and the further height over which it fades to the ground.
    pub beach_height_m: f64,
    pub beach_fade_m: f64,
    /// Width of the transition from the seabed to the shore at the water level.
    pub shore_blend_m: f64,
}

impl AlbedoParams {
    /// The Earth default: the measured ranges above.
    pub const EARTH: AlbedoParams = AlbedoParams {
        rock: [0.30, 0.27, 0.24],
        snow: [0.85, 0.87, 0.90],
        grass: [0.14, 0.19, 0.06],
        forest: [0.045, 0.075, 0.03],
        desert: [0.42, 0.33, 0.22],
        tundra: [0.20, 0.19, 0.15],
        beach: [0.52, 0.46, 0.34],
        seabed: [0.06, 0.08, 0.09],
        dry_mm: 250.0,
        wet_mm: 900.0,
        forest_mm_lo: 1000.0,
        forest_mm_hi: 2200.0,
        tundra_c_lo: -3.0,
        tundra_c_hi: 5.0,
        rock_cos_full: 0.62,
        rock_cos_none: 0.86,
        snow_c_full: -8.0,
        snow_c_none: -1.0,
        snow_cos_none: 0.55,
        snow_cos_full: 0.80,
        beach_height_m: 3.0,
        beach_fade_m: 5.0,
        shore_blend_m: 1.0,
    };

    /// The table as the globals hold it (`ALBEDO_VEC4S` vec4 of f32, each value rounded once): eight colours with one threshold in
    /// the fourth lane each (`dry`, `wet`, `forest_lo`, `forest_hi`, `tundra_lo`, `tundra_hi`, `rock_full`, `rock_none`), then
    /// `(snow_c_full, snow_c_none, snow_cos_none, snow_cos_full)` and `(beach_height, beach_fade, shore_blend, 0)`.
    pub fn to_words(&self) -> [f32; ALBEDO_VEC4S * 4] {
        let c = [self.rock, self.snow, self.grass, self.forest, self.desert, self.tundra, self.beach, self.seabed];
        let s = [
            self.dry_mm,
            self.wet_mm,
            self.forest_mm_lo,
            self.forest_mm_hi,
            self.tundra_c_lo,
            self.tundra_c_hi,
            self.rock_cos_full,
            self.rock_cos_none,
        ];
        let mut w = [0f32; ALBEDO_VEC4S * 4];
        for k in 0..8 {
            w[4 * k..4 * k + 3].copy_from_slice(&c[k].map(|v| v as f32));
            w[4 * k + 3] = s[k] as f32;
        }
        w[32..36].copy_from_slice(&[self.snow_c_full, self.snow_c_none, self.snow_cos_none, self.snow_cos_full].map(|v| v as f32));
        w[36..40].copy_from_slice(&[self.beach_height_m, self.beach_fade_m, self.shore_blend_m, 0.0].map(|v| v as f32));
        w
    }

    /// The same values rounded once to `f32` and read back as `f64`: what the shader sees. The reference evaluated on this is the
    /// shader's function up to arithmetic rounding.
    pub fn as_f32(&self) -> AlbedoParams {
        let w = self.to_words();
        let c = |k: usize| [f64::from(w[4 * k]), f64::from(w[4 * k + 1]), f64::from(w[4 * k + 2])];
        let s = |k: usize| f64::from(w[4 * k + 3]);
        AlbedoParams {
            rock: c(0),
            snow: c(1),
            grass: c(2),
            forest: c(3),
            desert: c(4),
            tundra: c(5),
            beach: c(6),
            seabed: c(7),
            dry_mm: s(0),
            wet_mm: s(1),
            forest_mm_lo: s(2),
            forest_mm_hi: s(3),
            tundra_c_lo: s(4),
            tundra_c_hi: s(5),
            rock_cos_full: s(6),
            rock_cos_none: s(7),
            snow_c_full: f64::from(w[32]),
            snow_c_none: f64::from(w[33]),
            snow_cos_none: f64::from(w[34]),
            snow_cos_full: f64::from(w[35]),
            beach_height_m: f64::from(w[36]),
            beach_fade_m: f64::from(w[37]),
            shore_blend_m: f64::from(w[38]),
        }
    }

    /// Bit patterns of every value (the plan text form): 8 x 3 colours, then the 15 thresholds in field order.
    pub fn bits(&self) -> [u64; 39] {
        let mut out = [0u64; 39];
        let mut k = 0;
        for c in [self.rock, self.snow, self.grass, self.forest, self.desert, self.tundra, self.beach, self.seabed] {
            for v in c {
                out[k] = v.to_bits();
                k += 1;
            }
        }
        for v in self.scalars() {
            out[k] = v.to_bits();
            k += 1;
        }
        out
    }

    /// Inverse of [`bits`](AlbedoParams::bits).
    pub fn from_bits(b: &[u64; 39]) -> AlbedoParams {
        let f = |k: usize| f64::from_bits(b[k]);
        let c = |i: usize| [f(3 * i), f(3 * i + 1), f(3 * i + 2)];
        AlbedoParams {
            rock: c(0),
            snow: c(1),
            grass: c(2),
            forest: c(3),
            desert: c(4),
            tundra: c(5),
            beach: c(6),
            seabed: c(7),
            dry_mm: f(24),
            wet_mm: f(25),
            forest_mm_lo: f(26),
            forest_mm_hi: f(27),
            tundra_c_lo: f(28),
            tundra_c_hi: f(29),
            rock_cos_full: f(30),
            rock_cos_none: f(31),
            snow_c_full: f(32),
            snow_c_none: f(33),
            snow_cos_none: f(34),
            snow_cos_full: f(35),
            beach_height_m: f(36),
            beach_fade_m: f(37),
            shore_blend_m: f(38),
        }
    }

    fn scalars(&self) -> [f64; 15] {
        [
            self.dry_mm,
            self.wet_mm,
            self.forest_mm_lo,
            self.forest_mm_hi,
            self.tundra_c_lo,
            self.tundra_c_hi,
            self.rock_cos_full,
            self.rock_cos_none,
            self.snow_c_full,
            self.snow_c_none,
            self.snow_cos_none,
            self.snow_cos_full,
            self.beach_height_m,
            self.beach_fade_m,
            self.shore_blend_m,
        ]
    }

    /// The reference albedo (linear RGB) of a surface point (ADR 0039 point 3): `temperature_c` and `precipitation_mm` from the
    /// climate field, `cos_slope` the cosine of the angle between the unit normal and up (clamped to `[0, 1]`), and
    /// `height_above_water_m` the height above the water level W (never a hard-coded sea level, ADR 0041). Ground from the climate
    /// (desert, grass, forest, tundra), bare rock on steep ground, snow by temperature and slope, a beach band just above the water,
    /// the seabed below it.
    pub fn albedo(&self, temperature_c: f64, precipitation_mm: f64, cos_slope: f64, height_above_water_m: f64) -> [f64; 3] {
        self.albedo_with_ramp(temperature_c, precipitation_mm, cos_slope, height_above_water_m, 0.0)
    }

    /// The width of the seabed-to-shore ramp at a fragment whose selection tolerance is `ramp_min_m` of height (REND-030, `lod::shore_ramp_at`
    /// of its distance from the camera): the look's `shore_blend_m`, or `ramp_min_m` where that is larger. Monotone in `ramp_min_m`, equal to
    /// `shore_blend_m` where it is small.
    pub fn shore_ramp_m(&self, ramp_min_m: f64) -> f64 {
        self.shore_blend_m.max(if ramp_min_m.is_finite() { ramp_min_m } else { 0.0 })
    }

    /// [`albedo`](AlbedoParams::albedo) with the ramp height of the fragment (`lod::shore_ramp_at(plan.shore_ramp_per_m, distance)`): the CPU
    /// reference of the shader's `albedo_of`. With `ramp_min_m` 0 it is `albedo`.
    pub fn albedo_with_ramp(
        &self,
        temperature_c: f64,
        precipitation_mm: f64,
        cos_slope: f64,
        height_above_water_m: f64,
        ramp_min_m: f64,
    ) -> [f64; 3] {
        let cos = cos_slope.clamp(0.0, 1.0);
        let wet = smoothstep(self.dry_mm, self.wet_mm, precipitation_mm);
        let forest = smoothstep(self.forest_mm_lo, self.forest_mm_hi, precipitation_mm);
        let vegetation = mix3(self.grass, self.forest, forest);
        let ground = mix3(self.desert, vegetation, wet);
        let warm = smoothstep(self.tundra_c_lo, self.tundra_c_hi, temperature_c);
        let ground = mix3(self.tundra, ground, warm);
        let rock_w = 1.0 - smoothstep(self.rock_cos_full, self.rock_cos_none, cos);
        let base = mix3(ground, self.rock, rock_w);
        let cold = 1.0 - smoothstep(self.snow_c_full, self.snow_c_none, temperature_c);
        let sticks = smoothstep(self.snow_cos_none, self.snow_cos_full, cos);
        let snow_w = cold * sticks;
        let land = mix3(base, self.snow, snow_w);
        let beach_w =
            (1.0 - smoothstep(self.beach_height_m, self.beach_height_m + self.beach_fade_m, height_above_water_m)) * (1.0 - snow_w);
        let shore = mix3(land, self.beach, beach_w);
        let land_w = smoothstep(-self.shore_ramp_m(ramp_min_m), 0.0, height_above_water_m);
        mix3(self.seabed, shore, land_w)
    }

    /// Check every value against its range (colours and the unit-interval thresholds in `[0, 1]`, ordered pairs ordered, heights
    /// positive); the first violation names the key (relative to the body, `albedo.<key>`) and the value.
    pub fn validate(&self) -> Result<(), (String, String, String)> {
        let finite = |key: &str, v: f64| -> Result<(), (String, String, String)> {
            if v.is_finite() {
                Ok(())
            } else {
                Err((format!("albedo.{key}"), format!("{v:?}"), "must be a finite number".into()))
            }
        };
        for (name, c) in [
            ("rock", self.rock),
            ("snow", self.snow),
            ("grass", self.grass),
            ("forest", self.forest),
            ("desert", self.desert),
            ("tundra", self.tundra),
            ("beach", self.beach),
            ("seabed", self.seabed),
        ] {
            for v in c {
                finite(name, v)?;
                if !(ALBEDO_LIMITS.0..=ALBEDO_LIMITS.1).contains(&v) {
                    return Err((
                        format!("albedo.{name}"),
                        format!("{c:?}"),
                        "every channel of an albedo must be between 0.0 and 1.0".into(),
                    ));
                }
            }
        }
        for (key, v) in [
            ("dry_mm", self.dry_mm),
            ("wet_mm", self.wet_mm),
            ("forest_mm_lo", self.forest_mm_lo),
            ("forest_mm_hi", self.forest_mm_hi),
            ("tundra_c_lo", self.tundra_c_lo),
            ("tundra_c_hi", self.tundra_c_hi),
            ("rock_cos_full", self.rock_cos_full),
            ("rock_cos_none", self.rock_cos_none),
            ("snow_c_full", self.snow_c_full),
            ("snow_c_none", self.snow_c_none),
            ("snow_cos_none", self.snow_cos_none),
            ("snow_cos_full", self.snow_cos_full),
            ("beach_height_m", self.beach_height_m),
            ("beach_fade_m", self.beach_fade_m),
            ("shore_blend_m", self.shore_blend_m),
        ] {
            finite(key, v)?;
        }
        let order = |lo_key: &str, lo: f64, hi_key: &str, hi: f64| -> Result<(), (String, String, String)> {
            if lo < hi {
                Ok(())
            } else {
                Err((
                    format!("albedo.{lo_key}"),
                    format!("{lo:?}"),
                    format!("must be below {hi_key} ({hi:?}), so the transition has an interval"),
                ))
            }
        };
        order("dry_mm", self.dry_mm, "wet_mm", self.wet_mm)?;
        order("forest_mm_lo", self.forest_mm_lo, "forest_mm_hi", self.forest_mm_hi)?;
        order("tundra_c_lo", self.tundra_c_lo, "tundra_c_hi", self.tundra_c_hi)?;
        order("rock_cos_full", self.rock_cos_full, "rock_cos_none", self.rock_cos_none)?;
        order("snow_c_full", self.snow_c_full, "snow_c_none", self.snow_c_none)?;
        order("snow_cos_none", self.snow_cos_none, "snow_cos_full", self.snow_cos_full)?;
        let in_range = |key: &str, v: f64, lo: f64, hi: f64| -> Result<(), (String, String, String)> {
            if (lo..=hi).contains(&v) {
                Ok(())
            } else {
                Err((format!("albedo.{key}"), format!("{v:?}"), format!("must be between {lo:?} and {hi:?}")))
            }
        };
        in_range("dry_mm", self.dry_mm, 0.0, 20_000.0)?;
        in_range("wet_mm", self.wet_mm, 0.0, 20_000.0)?;
        in_range("forest_mm_lo", self.forest_mm_lo, 0.0, 20_000.0)?;
        in_range("forest_mm_hi", self.forest_mm_hi, 0.0, 20_000.0)?;
        in_range("tundra_c_lo", self.tundra_c_lo, -100.0, 100.0)?;
        in_range("tundra_c_hi", self.tundra_c_hi, -100.0, 100.0)?;
        in_range("snow_c_full", self.snow_c_full, -100.0, 100.0)?;
        in_range("snow_c_none", self.snow_c_none, -100.0, 100.0)?;
        in_range("rock_cos_full", self.rock_cos_full, 0.0, 1.0)?;
        in_range("rock_cos_none", self.rock_cos_none, 0.0, 1.0)?;
        in_range("snow_cos_none", self.snow_cos_none, 0.0, 1.0)?;
        in_range("snow_cos_full", self.snow_cos_full, 0.0, 1.0)?;
        in_range("beach_height_m", self.beach_height_m, 0.0, 1000.0)?;
        // A zero fade would make the beach edge a division by zero in the shader.
        in_range("beach_fade_m", self.beach_fade_m, 1.0e-3, 1000.0)?;
        // A zero width would divide by zero in the smoothstep of the shore; the blend needs an interval.
        in_range("shore_blend_m", self.shore_blend_m, 1.0e-3, 1000.0)?;
        // The shader sees the thresholds rounded to f32: a pair that is ordered in f64 but collapses when rounded would make an
        // undefined smoothstep, so the order is checked on the rounded values too.
        let f = self.as_f32();
        order("dry_mm", f.dry_mm, "wet_mm", f.wet_mm)?;
        order("forest_mm_lo", f.forest_mm_lo, "forest_mm_hi", f.forest_mm_hi)?;
        order("tundra_c_lo", f.tundra_c_lo, "tundra_c_hi", f.tundra_c_hi)?;
        order("rock_cos_full", f.rock_cos_full, "rock_cos_none", f.rock_cos_none)?;
        order("snow_c_full", f.snow_c_full, "snow_c_none", f.snow_c_none)?;
        order("snow_cos_none", f.snow_cos_none, "snow_cos_full", f.snow_cos_full)?;
        Ok(())
    }
}

impl Default for AlbedoParams {
    fn default() -> Self {
        Self::EARTH
    }
}

/// `smoothstep(e0, e1, x)` as WGSL defines it for `e0 < e1` (the validated tables always have an interval).
pub use planet_core::smoothstep;

fn mix3(a: [f64; 3], b: [f64; 3], t: f64) -> [f64; 3] {
    [a[0] * (1.0 - t) + b[0] * t, a[1] * (1.0 - t) + b[1] * t, a[2] * (1.0 - t) + b[2] * t]
}

/// The direction of up at a point `local` metres from a tile origin whose unit up vector is `up0` and whose distance from the planet
/// centre is `1 / inv_r`: `normalize(up0 + local * inv_r)`. Exactly the radial direction of the point, and formed from the tile-local
/// `local` and the small number `inv_r` only, never a planet-sized value (CON-11): the shader's slope input.
pub fn up_at(up0: [f64; 3], inv_r: f64, local: [f64; 3]) -> [f64; 3] {
    let v = [up0[0] + local[0] * inv_r, up0[1] + local[1] * inv_r, up0[2] + local[2] * inv_r];
    let l = libm::sqrt(v[0] * v[0] + v[1] * v[1] + v[2] * v[2]);
    v.map(|c| c / l)
}

/// Which image the lit terrain shows (debug views, CON-18): the lit surface, the albedo alone, the lighting alone (a white surface),
/// or a climate channel in false colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ShadeView {
    #[default]
    Lit,
    Albedo,
    Lighting,
    Temperature,
    Precipitation,
    /// The march's sun visibility as grey (1 lit, 0 in shadow; REND-050, VIEW-054).
    Shadow,
    /// The soil depth of the driver block in false colour (0 to 8 m, square-root scale; GEN-071).
    SoilDepth,
    /// The moisture of the driver block in false colour (0 to 1).
    Moisture,
    /// The annual-mean insolation of the driver block in false colour (0 to 1).
    Insolation,
    /// The fill depth of the channel block in false colour (0 to 64 m, square-root scale; GEN-126).
    FillDepth,
    /// The erosion depth of the channel block in false colour (0 to 64 m, square-root scale; GEN-126).
    ErosionDepth,
    /// The dominant ground material of the weights (rock, sand, grass, soil, scree, wet; REND-075) as a flat colour; black where no material is on. Needs no ground detail strength.
    Material,
    /// The shading normal of the ground (the tile's normal with the ground detail's tilt; REND-075) as `n / 2 + 1 / 2` in the planet-fixed axes.
    ShadingNormal,
    /// The footprint of a pixel on the ground (REND-075), 1 mm to 1 km on a logarithmic scale, from dark blue to yellow.
    Footprint,
    /// The dominant surface material of the shader's function (REND-080) as its appearance's albedo (LOOK-015), drawn whether or not the lit plan turns
    /// the function on; the fallback's where the plan carries no table.
    SurfaceMaterial,
    /// The three largest weights of the shader's surface material function (REND-080) as red, green and blue, in the order of their size.
    SurfaceWeights,
}

impl ShadeView {
    pub const ALL: [ShadeView; 16] = [
        ShadeView::Lit,
        ShadeView::Albedo,
        ShadeView::Lighting,
        ShadeView::Temperature,
        ShadeView::Precipitation,
        ShadeView::Shadow,
        ShadeView::SoilDepth,
        ShadeView::Moisture,
        ShadeView::Insolation,
        ShadeView::FillDepth,
        ShadeView::ErosionDepth,
        ShadeView::Material,
        ShadeView::ShadingNormal,
        ShadeView::Footprint,
        ShadeView::SurfaceMaterial,
        ShadeView::SurfaceWeights,
    ];

    pub fn name(self) -> &'static str {
        match self {
            ShadeView::Lit => "lit",
            ShadeView::Albedo => "albedo",
            ShadeView::Lighting => "lighting",
            ShadeView::Temperature => "temperature",
            ShadeView::Precipitation => "precipitation",
            ShadeView::Shadow => "shadow",
            ShadeView::SoilDepth => "soil",
            ShadeView::Moisture => "moisture",
            ShadeView::Insolation => "insolation",
            ShadeView::FillDepth => "fill",
            ShadeView::ErosionDepth => "erosion",
            ShadeView::Material => "material",
            ShadeView::ShadingNormal => "normal",
            ShadeView::Footprint => "footprint",
            ShadeView::SurfaceMaterial => "surface-material",
            ShadeView::SurfaceWeights => "surface-weights",
        }
    }

    pub fn parse(s: &str) -> Option<ShadeView> {
        ShadeView::ALL.into_iter().find(|v| v.name() == s)
    }

    /// The index the shader receives.
    pub fn index(self) -> u32 {
        ShadeView::ALL.iter().position(|v| *v == self).expect("known view") as u32
    }
}

/// Temperature range of the false-colour view (degrees C) and precipitation range (mm per year).
pub const TEMPERATURE_VIEW_RANGE_C: (f64, f64) = (-30.0, 40.0);
pub const PRECIPITATION_VIEW_RANGE_MM: (f64, f64) = (0.0, 3000.0);

/// The false colour of a climate channel value: blue to red over the temperature range, white to dark blue over the precipitation
/// range; the view writes this as if it were the radiance of a surface facing the sun (`/ pi`).
pub fn climate_view_colour(view: ShadeView, temperature_c: f64, precipitation_mm: f64) -> [f64; 3] {
    match view {
        ShadeView::Temperature => {
            let t =
                ((temperature_c - TEMPERATURE_VIEW_RANGE_C.0) / (TEMPERATURE_VIEW_RANGE_C.1 - TEMPERATURE_VIEW_RANGE_C.0)).clamp(0.0, 1.0);
            mix3(mix3([0.05, 0.15, 0.85], [0.95, 0.95, 0.85], smoothstep(0.0, 0.5, t)), [0.90, 0.10, 0.05], smoothstep(0.5, 1.0, t))
        }
        ShadeView::Precipitation => {
            let t = ((precipitation_mm - PRECIPITATION_VIEW_RANGE_MM.0) / (PRECIPITATION_VIEW_RANGE_MM.1 - PRECIPITATION_VIEW_RANGE_MM.0))
                .clamp(0.0, 1.0);
            mix3([0.95, 0.92, 0.80], [0.05, 0.15, 0.55], t)
        }
        _ => [0.0; 3],
    }
}

/// The false colour of a driver value (the debug views of GEN-071, CON-18): the soil depth in metres (0 to 8, on a square-root scale) from pale sand to
/// dark brown, the moisture (0 to 1) from sand to deep blue, the insolation (0 to 1) from dark blue to yellow; written as the radiance of a surface facing
/// the sun (`/ pi`) like the climate views.
pub fn driver_view_colour(view: ShadeView, soil_depth_m: f64, moisture: f64, insolation: f64) -> [f64; 3] {
    match view {
        ShadeView::SoilDepth => mix3([0.85, 0.80, 0.70], [0.25, 0.15, 0.08], libm::sqrt((soil_depth_m / 8.0).clamp(0.0, 1.0))),
        ShadeView::Moisture => mix3([0.95, 0.90, 0.75], [0.05, 0.20, 0.60], moisture.clamp(0.0, 1.0)),
        ShadeView::Insolation => mix3([0.10, 0.10, 0.35], [1.00, 0.90, 0.40], insolation.clamp(0.0, 1.0)),
        _ => [0.0; 3],
    }
}

/// The false colour of a channel value (the debug views of GEN-126, CON-18): the fill depth (0 to 64 m, square-root scale) from pale sand to deep teal, the erosion depth from pale sand to
/// dark red; written as the radiance of a surface facing the sun (`/ pi`).
pub fn channel_view_colour(view: ShadeView, fill_m: f64, erosion_m: f64) -> [f64; 3] {
    match view {
        ShadeView::FillDepth => mix3([0.90, 0.88, 0.80], [0.05, 0.35, 0.45], libm::sqrt((fill_m / 64.0).clamp(0.0, 1.0))),
        ShadeView::ErosionDepth => mix3([0.90, 0.88, 0.80], [0.45, 0.10, 0.05], libm::sqrt((erosion_m / 64.0).clamp(0.0, 1.0))),
        _ => [0.0; 3],
    }
}

/// The flat colours of the ground materials in the order of the weights (rock, sand, grass, soil, scree, wet) of the material view (REND-075).
pub const MATERIAL_VIEW_COLOURS: [[f64; 3]; 6] =
    [[0.50, 0.50, 0.55], [0.90, 0.80, 0.40], [0.20, 0.70, 0.20], [0.50, 0.30, 0.15], [0.80, 0.55, 0.45], [0.10, 0.30, 0.80]];

/// The footprint (metres) at which the footprint view starts and the decades it spans: 1 mm to 1 km.
pub const FOOTPRINT_VIEW_START_M: f64 = 1.0e-3;
pub const FOOTPRINT_VIEW_DECADES: f64 = 6.0;

/// The false colour of the endpoint views of the ground shading (REND-075, CON-18), written as the radiance of a surface facing the sun (`/ pi`) like the other false-colour views: the colour of the dominant material of the
/// six `weights` (the first of equal weights wins; black where no weight is positive), the shading `normal` as `n / 2 + 1 / 2`, and the pixel `footprint_m` on a logarithmic scale from dark blue (1 mm) to yellow (1 km).
pub fn endpoint_view_colour(view: ShadeView, weights: [f64; 6], normal: [f64; 3], footprint_m: f64) -> [f64; 3] {
    match view {
        ShadeView::Material => {
            let mut best = 0;
            for k in 1..6 {
                if weights[k] > weights[best] {
                    best = k;
                }
            }
            if weights[best] > 0.0 {
                MATERIAL_VIEW_COLOURS[best]
            } else {
                [0.0; 3]
            }
        }
        ShadeView::ShadingNormal => {
            let n = normalize(normal);
            n.map(|c| 0.5 * c + 0.5)
        }
        ShadeView::Footprint => {
            let t = ((libm::log2(footprint_m.max(1.0e-9)) - libm::log2(FOOTPRINT_VIEW_START_M))
                / (FOOTPRINT_VIEW_DECADES * core::f64::consts::LOG2_10))
                .clamp(0.0, 1.0);
            mix3([0.05, 0.10, 0.45], [0.95, 0.90, 0.20], t)
        }
        _ => [0.0; 3],
    }
}

/// The unit normal of a stored normal word (GEN-019) in f64: the shader's decode (`texel_normal`), the octahedral fold of the two signed 15-bit components.
pub fn decode_normal_word(word: u32) -> [f64; 3] {
    let e = planet_generators::compact::unpack_normal(word);
    let s = |b: i32| (f64::from(b) / f64::from(planet_generators::compact::NORMAL_SCALE)).max(-1.0);
    let (x, y) = (s(e[0]), s(e[1]));
    let mut n = [x, y, 1.0 - x.abs() - y.abs()];
    if n[2] < 0.0 {
        let (sx, sy) = (if n[0] >= 0.0 { 1.0 } else { -1.0 }, if n[1] >= 0.0 { 1.0 } else { -1.0 });
        n = [(1.0 - n[1].abs()) * sx, (1.0 - n[0].abs()) * sy, n[2]];
    }
    unit3(n)
}

fn unit3(v: [f64; 3]) -> [f64; 3] {
    let l = libm::sqrt(v[0] * v[0] + v[1] * v[1] + v[2] * v[2]);
    [v[0] / l, v[1] / l, v[2] / l]
}

/// The bilinear normal of four normal words (the corners `00`, `10`, `01`, `11` of a cell) at the weights `(wx, wy)`: the shader's `normalize(mix(mix(n00, n10, wx), mix(n01, n11, wx), wy))`.
pub fn bilinear_normal(words: [u32; 4], wx: f64, wy: f64) -> [f64; 3] {
    let n = words.map(decode_normal_word);
    let mix = |a: [f64; 3], b: [f64; 3], t: f64| [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * t);
    unit3(mix(mix(n[0], n[1], wx), mix(n[2], n[3], wx), wy))
}

/// The normal of the lit fragment (REND-078): the tile's own bilinear normal at morph factor 0, its parent's at 1 (the parent block), the normalised mix between: `normalize(mix(own, parent, m))`.
pub fn blend_normal(own: [f64; 3], parent: [f64; 3], morph: f64) -> [f64; 3] {
    let m = morph.clamp(0.0, 1.0);
    if m <= 0.0 {
        return own;
    }
    if m >= 1.0 {
        return parent;
    }
    unit3([0, 1, 2].map(|k| own[k] + (parent[k] - own[k]) * m))
}

/// The cell and weights of tile coordinate `t` (0 to 1) over `cells` cells, as the shader forms them: the cell clamped to the last, the fractional part.
fn cell_of(t: f64, cells: u32) -> (usize, f64) {
    let x = t.clamp(0.0, 1.0) * f64::from(cells);
    let a = (x as usize).min(cells as usize - 1);
    (a, x - a as f64)
}

/// The normal the lit fragment shows at the tile coordinates `aux` of the slot whose words are `slot` (GEN-025, `CompactTile::slot_data` as words) at `cells` cells and the morph factor `morph`:
/// the f64 twin of the shader's `blend_normal_at` over the same words.
pub fn slot_normal(slot: &[u32], cells: u32, aux: [f64; 2], morph: f64) -> [f64; 3] {
    let own = |a: usize, b: usize| -> u32 {
        slot[(planet_generators::compact::SLOT_TEXEL_OFFSET / 4) as usize + (b * (cells as usize + 1) + a) * 2 + 1]
    };
    let parent = |a: usize, b: usize| -> u32 {
        slot[(planet_generators::compact::slot_parent_offset(cells) / 4) as usize + b * (cells as usize / 2 + 1) + a]
    };
    let (ax, wx) = cell_of(aux[0], cells);
    let (ay, wy) = cell_of(aux[1], cells);
    let own_n = bilinear_normal([own(ax, ay), own(ax + 1, ay), own(ax, ay + 1), own(ax + 1, ay + 1)], wx, wy);
    if morph <= 0.0 {
        return own_n;
    }
    let (px, pwx) = cell_of(aux[0], cells / 2);
    let (py, pwy) = cell_of(aux[1], cells / 2);
    let parent_n = bilinear_normal([parent(px, py), parent(px + 1, py), parent(px, py + 1), parent(px + 1, py + 1)], pwx, pwy);
    blend_normal(own_n, parent_n, morph)
}

/// The radiance (scene units, before the pre-exposure) of the lit terrain at a surface point, in the view `view`: the CPU reference of
/// the terrain shader's `fs_lit` (ADR 0039 point 4). Lambert diffuse `albedo * max(n . sun, 0) / pi` for the sun's illuminance of one
/// unit; no ambient, no shadows, no specular (the sky's light and the atmosphere's transmittance come with ADR 0040).
#[allow(clippy::too_many_arguments)]
pub fn terrain_radiance(
    params: &AlbedoParams,
    view: ShadeView,
    normal: [f64; 3],
    up: [f64; 3],
    temperature_c: f64,
    precipitation_mm: f64,
    height_above_water_m: f64,
    sun: [f64; 3],
) -> [f64; 3] {
    terrain_radiance_with_ramp(params, view, normal, up, temperature_c, precipitation_mm, height_above_water_m, 0.0, sun)
}

/// [`terrain_radiance`] at a node with the least ramp height `ramp_min_m` (REND-030).
#[allow(clippy::too_many_arguments)]
pub fn terrain_radiance_with_ramp(
    params: &AlbedoParams,
    view: ShadeView,
    normal: [f64; 3],
    up: [f64; 3],
    temperature_c: f64,
    precipitation_mm: f64,
    height_above_water_m: f64,
    ramp_min_m: f64,
    sun: [f64; 3],
) -> [f64; 3] {
    let n = normalize(normal);
    let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let cos_slope = dot(n, up).clamp(0.0, 1.0);
    let ndl = dot(n, sun).max(0.0);
    let pi = core::f64::consts::PI;
    match view {
        ShadeView::Lit => {
            let a = params.albedo_with_ramp(temperature_c, precipitation_mm, cos_slope, height_above_water_m, ramp_min_m);
            a.map(|c| c * ndl / pi)
        }
        ShadeView::Albedo => {
            params.albedo_with_ramp(temperature_c, precipitation_mm, cos_slope, height_above_water_m, ramp_min_m).map(|c| c / pi)
        }
        ShadeView::Lighting => [ndl / pi; 3],
        ShadeView::Temperature | ShadeView::Precipitation => climate_view_colour(view, temperature_c, precipitation_mm).map(|c| c / pi),
        // The march's visibility is drawn by the shadow pass over the picture (VIEW-054); this reference never shadows (1).
        ShadeView::Shadow => [1.0 / pi; 3],
        // The driver views read the tile's driver block; this reference has none, so it shows the neutral drivers (soil 1 m, moisture 0.5, insolation 0.8).
        ShadeView::SoilDepth | ShadeView::Moisture | ShadeView::Insolation => driver_view_colour(view, 1.0, 0.5, 0.8).map(|c| c / pi),
        // ... and the channel views the neutral channels (no fill, no erosion).
        ShadeView::FillDepth | ShadeView::ErosionDepth => channel_view_colour(view, 0.0, 0.0).map(|c| c / pi),
        // ... and the endpoint views the normal given, no material and a footprint of 1 mm: the weights and the footprint are the ground detail's (`endpoint_view_colour`).
        ShadeView::Material | ShadeView::ShadingNormal | ShadeView::Footprint => {
            endpoint_view_colour(view, [0.0; 6], n, 1.0e-3).map(|c| c / pi)
        }
        // ... and the surface material views no table (REND-080): the shader's zero table gives the fallback (slot 0, a black appearance) the whole weight.
        ShadeView::SurfaceMaterial => [0.0; 3],
        ShadeView::SurfaceWeights => [1.0 / pi, 0.0, 0.0],
    }
}

fn normalize(v: [f64; 3]) -> [f64; 3] {
    let l = libm::sqrt(v[0] * v[0] + v[1] * v[1] + v[2] * v[2]);
    v.map(|c| c / l)
}

/// The unit direction towards the sun in the planet-fixed axes for a time of day and a declination (ADR 0039 point 1: the plan's
/// sun comes from a time-of-day value the view sets). The axes are COORD's: +z is the north pole, +x is latitude 0 and longitude 0,
/// +y is longitude 90 degrees east. The sub-solar point is at latitude `declination` and at longitude 0 at 12:00, moving westward by
/// 15 degrees per hour: `(cos d cos l, cos d sin l, sin d)` with `l = -15 degrees (hours - 12)`. Computed in f64 with `libm` and
/// rounded once to f32 (the view decides, the renderer executes).
pub fn sun_direction(time_of_day_hours: f64, declination_deg: f64) -> [f32; 3] {
    let rad = core::f64::consts::PI / 180.0;
    let lon = -15.0 * (time_of_day_hours - 12.0) * rad;
    let dec = declination_deg * rad;
    let c = libm::cos(dec);
    [(c * libm::cos(lon)) as f32, (c * libm::sin(lon)) as f32, libm::sin(dec) as f32]
}
