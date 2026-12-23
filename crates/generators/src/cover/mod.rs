//! Cover placement (ADR 0145, ADR 0147, S-Instancing-2 X1): the kind table ([`kinds`]), the blue-noise stencil ([`blue`]), the clump masks ([`mask`]) and `place(cell)` with
//! `cover_density(d)` ([`place`]). CPU only, f64, `libm`, bit-exact on any thread count (CON-14, CON-28 to CON-30). Nothing here draws or reads a tile, a camera or a
//! resident cache.

pub mod blue;
pub mod kinds;
pub mod mask;
pub mod place;

pub use kinds::{
    Affinity, CoverClass, CoverKind, CoverKindTable, KindDist, MaskParams, MaskSource, ScaleMarks, Tier, MAX_COVER_KINDS,
    MAX_REGION_KIND_SCALE,
};
pub use place::{
    candidate_dirs, cover_density, density_lattice, instance_bits, material_agreement, place, thin_keep, AgreementRow, CoverDensity,
    CoverInputs, CoverParams, Gen221Inputs, PlacedCell, PlacedInstance,
};
