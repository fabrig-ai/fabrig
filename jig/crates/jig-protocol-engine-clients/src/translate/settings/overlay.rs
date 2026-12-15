//! Field conversions shared by whole and overlaid charters (client/domain/contract/reads.md, 1).
use crate::translate::{count, w};
use jig_domain_core_vocabulary as core;
use skein_lib::List;

pub(crate) fn charter_document(value: &core::Document) -> Result<w::CharterDocument, w::Problem> {
    let mut name = List::with_capacity(count(value.name.segments.len())?);
    for segment in &value.name.segments {
        name.push(segment.clone()).expect("segment count");
    }
    Ok(w::CharterDocument {
        connector: value.connector,
        name,
        path: value.path.clone(),
        heading: value.heading.clone(),
    })
}

pub(crate) fn charter_document_from_record(value: w::CharterDocument) -> core::Document {
    core::Document {
        connector: value.connector,
        name: core::authority::Name { segments: value.name.into_boxed() },
        path: value.path,
        heading: value.heading,
    }
}
