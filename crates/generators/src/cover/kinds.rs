//! The cover kind table (ADR 0145 points 3 to 6; in memory only, no WorldDefinition schema step until the owner's D2): classes, tiers, kinds, validation and the
//! canonical hash. Ported from the X2 spike (`spike/instancing-patch`, `crates/editor/src/cover_suitability.rs`), CPU only, f64, `libm` (CON-14).

use std::collections::{BTreeMap, BTreeSet};

use planet_core::hash::{hash_u64s, HASH_VERSION};
use planet_world_def::region::SURFACE_TYPES;
use planet_world_def::surface_material::{Response, SurfaceMaterialTable, DRIVER_CHANNELS, MAX_RESPONSES};

/// The most kinds one table holds.
pub const MAX_COVER_KINDS: usize = 32;
/// The largest suitability scale a surface-type rule may give a kind (ADR 0145 point 4).
pub const MAX_REGION_KIND_SCALE: f64 = 4.0;
/// The largest footprint radius a kind may have in metres: it bounds the reach of point evaluation (ADR 0145 point 6).
pub const MAX_FOOTPRINT_M: f64 = 8.0;
/// The most sub-tiers one class holds.
pub const MAX_SUB_TIERS: u8 = 4;

const TABLE_HASH_TAG: u64 = 0x636f_7672;

/// A cover class (ADR 0145 point 4). The declaration order is the class rank of point 6: rock above shrub above ground cover (`Ord`: the smaller ranks higher).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CoverClass {
    Rock,
    Shrub,
    GroundCover,
}

impl CoverClass {
    pub const ALL: [CoverClass; 3] = [CoverClass::Rock, CoverClass::Shrub, CoverClass::GroundCover];

    pub const fn name(self) -> &'static str {
        match self {
            CoverClass::Rock => "rock",
            CoverClass::Shrub => "shrub",
            CoverClass::GroundCover => "ground_cover",
        }
    }

    /// The target edge in metres of the class's placement cells (ADR 0145 point 2; the realised edge varies with the body's radius).
    pub const fn target_cell_edge_m(self) -> f64 {
        match self {
            CoverClass::Rock => 128.0,
            CoverClass::Shrub => 64.0,
            CoverClass::GroundCover => 32.0,
        }
    }

    /// A stable word of the class for hashes (never reordered).
    pub(crate) const fn tag(self) -> u64 {
        match self {
            CoverClass::Rock => 1,
            CoverClass::GroundCover => 2,
            CoverClass::Shrub => 3,
        }
    }
}

/// A placement tier: a class, or a class's sub-tier (ADR 0145 point 3). A tier has one stencil. `Ord` is the rank order of point 6: a smaller tier ranks higher
/// (a class above the next; within a class a smaller `sub` is the coarser sub-tier and ranks above a finer one).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Tier {
    pub class: CoverClass,
    pub sub: u8,
}

/// One kind of the table (ADR 0145 point 4).
#[derive(Clone, Debug, PartialEq)]
pub struct CoverKind {
    /// Stable id, at least 1; the table is sorted by it and a stencil picks its kinds in this order.
    pub id: u16,
    pub name: String,
    pub class: CoverClass,
    /// The kind's sub-tier of its class: 0 is the coarsest.
    pub sub_tier: u8,
    /// The kind's own spacing in metres; its tier's stencil takes the finest of its kinds.
    pub spacing_m: f64,
    /// The kind's cover footprint radius in metres: no lower-ranked instance stands inside it (point 6).
    pub footprint_m: f64,
    /// The candidate slope cutoff in degrees, in `(0, 90]` (ADR 0145 point 5, option (d)): a candidate whose physical slope (the authoritative surface over [`super::place::CUTOFF_BASELINE_M`]) is above it is not this kind.
    pub slope_max_k: f64,
    /// The compatibility in `[0, 1]` per surface material id.
    pub compat: BTreeMap<u16, f64>,
    /// Trapezoid responses over GEN-221's driver vector.
    pub responses: Vec<Response>,
}

impl CoverKind {
    pub fn tier(&self) -> Tier {
        Tier { class: self.class, sub: self.sub_tier }
    }

    /// `cos(slope_max_k)`: a candidate with `slope_cos` below it is above the cutoff (so the cutoff needs no `acos`).
    pub fn cutoff_cos(&self) -> f64 {
        libm::cos(self.slope_max_k * (core::f64::consts::PI / 180.0))
    }
}

/// A body's cover kind table (ADR 0145 point 4): a body without one places no cover and never inherits another's.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CoverKindTable {
    /// Sorted by id.
    pub kinds: Vec<CoverKind>,
    /// Per surface type (WDEF-012's index): kind id to suitability scale in `[0, MAX_REGION_KIND_SCALE]` (WDEF-021's pattern).
    pub rules: BTreeMap<usize, BTreeMap<u16, f64>>,
}

fn bits(v: f64) -> u64 {
    if v == 0.0 {
        0.0f64.to_bits()
    } else {
        v.to_bits()
    }
}

impl CoverKindTable {
    /// The table of a body without cover.
    pub fn barren() -> Self {
        Self::default()
    }

    pub fn kind(&self, id: u16) -> Option<&CoverKind> {
        self.kinds.iter().find(|k| k.id == id)
    }

    /// The tiers of the table, highest rank first.
    pub fn tiers(&self) -> Vec<Tier> {
        let set: BTreeSet<Tier> = self.kinds.iter().map(CoverKind::tier).collect();
        set.into_iter().collect()
    }

    /// The kinds of `tier`, in id order.
    pub fn kinds_of(&self, tier: Tier) -> Vec<&CoverKind> {
        self.kinds.iter().filter(|k| k.tier() == tier).collect()
    }

    /// The spacing of `tier`'s stencil: the finest of its kinds' spacings (at least 0.1 m).
    pub fn tier_spacing_m(&self, tier: Tier) -> f64 {
        self.kinds_of(tier).iter().map(|k| k.spacing_m).fold(f64::INFINITY, f64::min).max(0.1)
    }

    /// The largest footprint radius among the kinds of every tier that ranks above `tier`: how far a higher-ranked instance reaches over a candidate of `tier`.
    pub fn reach_above_m(&self, tier: Tier) -> f64 {
        self.kinds.iter().filter(|k| k.tier() < tier).map(|k| k.footprint_m).fold(0.0, f64::max)
    }

    /// The first fault of the table, if any; `materials` also checks that every compatibility names a material of it.
    pub fn refusal(&self, materials: Option<&SurfaceMaterialTable>) -> Option<String> {
        if self.kinds.len() > MAX_COVER_KINDS {
            return Some(format!("at most {MAX_COVER_KINDS} cover kinds are allowed, got {}", self.kinds.len()));
        }
        let mut ids = BTreeSet::new();
        let mut names = BTreeSet::new();
        let mut prev = 0u16;
        for k in &self.kinds {
            if k.id == 0 || k.id <= prev {
                return Some(format!("kind '{}' (id {}): ids must be at least 1 and strictly increasing", k.name, k.id));
            }
            prev = k.id;
            ids.insert(k.id);
            if k.name.is_empty() || !k.name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-') {
                return Some(format!("kind id {}: the name '{}' is not lowercase ASCII, digits, '_' or '-'", k.id, k.name));
            }
            if !names.insert(k.name.as_str()) {
                return Some(format!("duplicate cover kind name '{}'", k.name));
            }
            if k.sub_tier >= MAX_SUB_TIERS {
                return Some(format!("kind '{}': sub_tier {} is at least {MAX_SUB_TIERS}", k.name, k.sub_tier));
            }
            if !(k.spacing_m.is_finite() && k.spacing_m > 0.0) {
                return Some(format!("kind '{}': spacing_m must be finite and above 0, got {}", k.name, k.spacing_m));
            }
            if !(k.footprint_m.is_finite() && (0.0..=MAX_FOOTPRINT_M).contains(&k.footprint_m)) {
                return Some(format!("kind '{}': footprint_m must be in [0, {MAX_FOOTPRINT_M}], got {}", k.name, k.footprint_m));
            }
            if !(k.slope_max_k.is_finite() && k.slope_max_k > 0.0 && k.slope_max_k <= 90.0) {
                return Some(format!("kind '{}': slope_max_k must be in (0, 90], got {}", k.name, k.slope_max_k));
            }
            if k.responses.len() > MAX_RESPONSES {
                return Some(format!("kind '{}': at most {MAX_RESPONSES} responses, got {}", k.name, k.responses.len()));
            }
            for (&m, &f) in &k.compat {
                if !(f.is_finite() && (0.0..=1.0).contains(&f)) {
                    return Some(format!("kind '{}': compat[{m}] must be in [0, 1], got {f}", k.name));
                }
                if materials.is_some_and(|t| t.name(m).is_none()) {
                    return Some(format!("kind '{}': compat names the unknown surface material {m}", k.name));
                }
            }
            for (i, r) in k.responses.iter().enumerate() {
                if r.channel >= DRIVER_CHANNELS.len() {
                    return Some(format!("kind '{}': response {i} channel {} is out of range", k.name, r.channel));
                }
                if !(r.breakup.is_finite() && r.breakup >= 0.0) {
                    return Some(format!("kind '{}': response {i} breakup must be finite and at least 0, got {}", k.name, r.breakup));
                }
                let [a, b, c, d] = r.at;
                let left = (a == f64::NEG_INFINITY && b == f64::NEG_INFINITY) || (a.is_finite() && b.is_finite());
                let right = (c == f64::INFINITY && d == f64::INFINITY) || (c.is_finite() && d.is_finite());
                if !(left && right && a <= b && b <= c && c <= d) {
                    return Some(format!("kind '{}': response {i} needs paired open ends and a <= b <= c <= d, got {:?}", k.name, r.at));
                }
            }
        }
        for (&st, scales) in &self.rules {
            if st >= SURFACE_TYPES.len() {
                return Some(format!("rule surface type {st} is out of range (0..{})", SURFACE_TYPES.len()));
            }
            for (&id, &s) in scales {
                if !ids.contains(&id) {
                    return Some(format!("rule for surface type {st} names the unknown kind {id}"));
                }
                if !(s.is_finite() && (0.0..=MAX_REGION_KIND_SCALE).contains(&s)) {
                    return Some(format!("rule for surface type {st} kind {id}: scale must be in [0, {MAX_REGION_KIND_SCALE}], got {s}"));
                }
            }
        }
        None
    }

    /// The canonical words of the table (an empty rule does not change them).
    pub fn words(&self) -> Vec<u64> {
        let mut w = vec![u64::from(HASH_VERSION), self.kinds.len() as u64];
        for k in &self.kinds {
            w.extend([u64::from(k.id), k.class.tag(), u64::from(k.sub_tier), k.name.len() as u64]);
            w.extend(k.name.bytes().map(u64::from));
            w.extend([bits(k.spacing_m), bits(k.footprint_m), bits(k.slope_max_k), k.compat.len() as u64]);
            for (&m, &f) in &k.compat {
                w.extend([u64::from(m), bits(f)]);
            }
            w.push(k.responses.len() as u64);
            for r in &k.responses {
                w.push(r.channel as u64);
                w.extend(r.at.into_iter().map(bits));
                w.push(bits(r.breakup));
            }
        }
        let rules: Vec<_> = self.rules.iter().filter(|(_, s)| !s.is_empty()).collect();
        w.push(rules.len() as u64);
        for (&st, scales) in rules {
            w.extend([st as u64, scales.len() as u64]);
            for (&id, &s) in scales {
                w.extend([u64::from(id), bits(s)]);
            }
        }
        w
    }

    /// The table's hash (ADR 0145 point 7(a): it enters a cell's key and every repro bundle).
    pub fn content_hash(&self) -> u64 {
        hash_u64s(TABLE_HASH_TAG, &self.words())
    }
}
