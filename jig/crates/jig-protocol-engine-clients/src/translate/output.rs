//! Bounded process and output pages (jig/docs/design/client/domain/contract/output.md, 3, 4 and 6).
use super::{cursor, pages::wire_cursor, w};
use crate::generated::client as mapped;
use jig_domain_core_vocabulary::{OutputProcess, reads};
use skein_lib::List;

pub(super) fn read(value: w::ReadOutput) -> Option<reads::Read> {
    let from = match value.from {
        w::OutputFrom::Start => reads::OutputFrom::Start,
        w::OutputFrom::End => reads::OutputFrom::End,
        w::OutputFrom::After(value) => reads::OutputFrom::After(cursor::decode(&value.value)?),
        w::OutputFrom::Before(value) => reads::OutputFrom::Before(cursor::decode(&value.value)?),
    };
    Some(reads::Read::Output { task: value.task, attempt: value.attempt, process: value.process, from })
}

fn optional_cursor(value: Option<&reads::Cursor>, limits: &w::Limits) -> Result<Option<w::Cursor>, w::Problem> {
    match value {
        Some(value) => Ok(Some(wire_cursor(value, limits)?)),
        None => Ok(None),
    }
}

fn process(value: &OutputProcess) -> w::OutputProcess {
    w::OutputProcess {
        attempt: value.attempt,
        process: value.process,
        label: skein_codec::convert::text_to_record(&value.label),
        started: value.started.saturating_mul(1_000_000),
        length: value.length,
        gaps: value.gaps,
        end: match &value.end {
            Some(end) => Some(mapped::output_end_to_record(end)),
            None => None,
        },
    }
}

pub(super) fn processes(value: &reads::ProcessPage, limits: &w::Limits) -> Result<w::ProcessPage, w::Problem> {
    if value.processes.len() > limits.process_page_processes.min(w::CEILINGS.process_page_processes) {
        return Err(w::paths::PROCESS_PAGE_PROCESSES.problem(skein_codec::Reason::Bound));
    }
    let mut processes = List::with_capacity(value.processes.len());
    for row in &value.processes {
        processes.push(process(row)).expect("one row per supplied process");
    }
    Ok(w::ProcessPage { processes, after: optional_cursor(value.after.as_ref(), limits)?, gone: value.gone })
}

pub(super) fn page(value: &reads::OutputPage, limits: &w::Limits) -> Result<w::OutputPage, w::Problem> {
    if value.records.len() > limits.output_page_records.min(w::CEILINGS.output_page_records) {
        return Err(w::paths::OUTPUT_PAGE_RECORDS.problem(skein_codec::Reason::Bound));
    }
    let mut records = List::with_capacity(value.records.len());
    for row in &value.records {
        records
            .push(w::OutputRecord { at: row.at, part: mapped::output_part_to_record(&row.part)? })
            .expect("one row per supplied record");
    }
    Ok(w::OutputPage {
        process: process(&value.process),
        records,
        before: optional_cursor(value.before.as_ref(), limits)?,
        after: wire_cursor(&value.after, limits)?,
    })
}
