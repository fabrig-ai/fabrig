//! Shared journey redaction and last scan.
mod originals;
mod redact;
pub mod scan;

pub use originals::{Kind, Original, Originals, placeholder};
pub use redact::{Framing, redact_field};
pub use scan::{Shape, What, bytes, original, shape};
