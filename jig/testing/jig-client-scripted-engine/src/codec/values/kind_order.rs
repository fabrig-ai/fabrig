//! Wire projections of owner kind order facts.
use super::super::{c, w};
pub(in crate::codec) fn wire_kind_implication(value: &c::KindImplication) -> w::KindImplication {
    w::KindImplication { connector: value.connector, kind: value.kind, implies: value.implies }
}
