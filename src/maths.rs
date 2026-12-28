//! Curves computed the same way on every machine. The standard library asks the
//! system for these, and two versions of macOS may round them differently. In a
//! shared game both computers must agree to the last bit. Glam does the same through its
//! libm feature.
pub use libm::{
    asinf as asin, atan2f as atan2, cosf as cos, expf as exp, log2f as log2, powf, sinf as sin,
};
/// The same angle within half a turn of zero.
pub fn wrap(a: f32) -> f32 {
    use std::f32::consts::TAU;
    a - TAU * (a / TAU).round()
}
