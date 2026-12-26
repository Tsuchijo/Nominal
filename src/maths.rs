//! Curves computed the same way on every machine. The standard library asks the
//! system for these, and two versions of macOS may round them differently. In a
//! duel both computers must agree to the last bit. Glam does the same through its
//! libm feature.
pub use libm::{asinf as asin, cosf as cos, expf as exp, powf, sinf as sin};
