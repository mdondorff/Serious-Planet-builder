//! The error type of the layer stores (STRM-065, STRM-083): every message names the record and what was found. The pass-1 face records (kind 12) of the legacy chain are retired with it (ADR 0135, S-Erosion-8 E3);
//! the number is never reused.

/// Why a layer could not be used. Every message names the record and what was found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LayerStoreError(pub String);

impl std::fmt::Display for LayerStoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
