//! Process pages and output records with opaque cursors (jig/docs/design/client/domain/contract/output.md, 6).
use super::{Limits, documents, w};
use crate::generated::client;
use jig_client_domain::contract as c;
use skein_lib::List;

fn cursor(value: Option<&w::Cursor>, limits: &Limits) -> Result<Option<c::Cursor>, w::Problem> {
    match value {
        Some(value) => Ok(Some(documents::cursor_fields(value, limits)?)),
        None => Ok(None),
    }
}

pub(super) fn processes(value: w::ProcessPage, limits: &Limits) -> Result<c::ProcessPage, w::Problem> {
    let mut processes = List::with_capacity(value.processes.len());
    for row in value.processes.into_boxed() {
        processes.push(client::output_process_to_domain(row)?).expect("one row per supplied process");
    }
    Ok(c::ProcessPage { processes, after: cursor(value.after.as_ref(), limits)?, gone: value.gone })
}

pub(super) fn page(value: w::OutputPage, limits: &Limits) -> Result<c::OutputPage, w::Problem> {
    let mut records = List::with_capacity(value.records.len());
    for row in value.records.into_boxed() {
        records.push(client::output_record_to_domain(row)?).expect("one row per supplied record");
    }
    Ok(c::OutputPage {
        process: client::output_process_to_domain(value.process)?,
        records,
        before: cursor(value.before.as_ref(), limits)?,
        after: documents::cursor_fields(&value.after, limits)?,
    })
}
