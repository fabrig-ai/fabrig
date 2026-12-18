//! Wire projections of document text facts.
use super::super::{bytes, c, w};
pub(in crate::codec) fn wire_document_text(value: &c::DocumentText) -> w::DocumentText {
    w::DocumentText { bytes: bytes::copy_of(value.bytes.bytes()), cut: value.cut }
}
