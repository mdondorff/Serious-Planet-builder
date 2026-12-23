//! The cover kind table (ADR 0145 points 3 to 6, ADR 0147): the data lives in `planet_world_def::cover` (WDEF-024: world data per body, with its schema step); this
//! module names it for the placement field.

pub use planet_world_def::cover::{
    ring_normaliser, Affinity, CoverClass, CoverKind, CoverKindTable, HigherDensity, KindDist, MaskParams, MaskSource, RingMoments,
    ScaleMarks, Tier, BLOB_COUNT_CAP, CAP_TAIL_MAX, F_MAX, MAX_COVER_KINDS, MAX_FOOTPRINT_M, MAX_MASK_GROUPS, MAX_REGION_KIND_SCALE,
    MAX_SUB_TIERS, PHI_MAX, PHI_MIN_EFFECTIVE,
};
