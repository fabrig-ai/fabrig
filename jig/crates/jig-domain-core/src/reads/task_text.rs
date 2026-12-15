//! Bounded source text reads (jig/docs/design/client/domain/contract/reads.md, 1).

use super::{Answer, Why};
use crate::{Core, Limits};
use alloc::boxed::Box;
pub use jig_domain_core_vocabulary::reads::task_text::*;
use jig_domain_tasks as tasks;
use skein_lib::{Writer, length::len_u64};

/// Read a visible live or retained owner without projecting its summary first.
/// Reject offsets outside the text or inside a UTF-8 character. An unavailable
/// effective instruction source or terminal report is unknown, rather than empty.
pub fn task_text_from_row(
    core: &Core,
    limits: &Limits,
    party: u64,
    row: &tasks::TaskRecord,
    field: TaskTextField,
    from: u64,
) -> Result<TaskText, Why> {
    if !core.open_project(row.project) || core.people.role(party, row.project).is_none() {
        return Err(Why::Unknown);
    }
    let source = match field {
        TaskTextField::Specification => row.spec.words.as_ref(),
        TaskTextField::Result => {
            let (words, raised) = report(row).ok_or(Why::Unknown)?;
            if raised.is_empty() {
                words
            } else {
                let source = with_raised(words, raised);
                return chunk(row.number, field, &source, from, limits.documents.text_bytes);
            }
        }
        TaskTextField::Instructions => {
            let tasks::Executor::Agent { charter } = row.executor() else { return Err(Why::Unknown) };
            match row.instructions() {
                Some(words) => words,
                None => &core.charter_at(charter, row.settings.task).ok_or(Why::Unknown)?.policy.instructions,
            }
        }
    };
    chunk(row.number, field, source, from, limits.documents.text_bytes)
}

pub(crate) fn chunk(task: u64, field: TaskTextField, source: &[u8], from: u64, maximum: u32) -> Result<TaskText, Why> {
    let Ok(start) = usize::try_from(from) else { return Err(Why::Unknown) };
    let rest = source.get(start..).ok_or(Why::Unknown)?;
    if let Some(first) = rest.first()
        && first & 0xc0 == 0x80
    {
        return Err(Why::Unknown);
    }
    let prefix = skein_lib::bytes::utf8_prefix(rest, skein_lib::length::usize_of(maximum));
    let bytes = skein_lib::bytes::copy_of(prefix);
    if bytes.is_empty() && !rest.is_empty() {
        return Err(Why::Busy);
    }
    let total = len_u64(source.len());
    let end = from.checked_add(len_u64(bytes.len())).expect("source bound");
    let next = if end < total { Some(end) } else { None };
    Ok(TaskText { task, field, from, total, next, bytes })
}

pub(super) fn answer(
    core: &Core,
    limits: &Limits,
    party: u64,
    row: &tasks::TaskRecord,
    field: TaskTextField,
    from: u64,
) -> Answer {
    match task_text_from_row(core, limits, party, row, field, from) {
        Ok(value) => Answer::TaskText(Box::new(value)),
        Err(why) => Answer::None(why),
    }
}

/// Extract kept report words and raised lines without deciding who may read them.
pub(super) fn report(row: &tasks::TaskRecord) -> Option<(&[u8], &[u8])> {
    let result = match &row.phase {
        tasks::Phase::Ended(tasks::Ending::Done(result) | tasks::Ending::Cancelled { result: Some(result), .. }) => {
            result
        }
        tasks::Phase::Ended(tasks::Ending::Failed { .. } | tasks::Ending::Cancelled { result: None, .. })
        | tasks::Phase::Waiting
        | tasks::Phase::Active(_)
        | tasks::Phase::Closing(_)
        | tasks::Phase::Held { .. } => return None,
    };
    match result {
        tasks::TaskResult::Report { words, .. }
        | tasks::TaskResult::NoChange { words, .. }
        | tasks::TaskResult::Change { words, .. }
        | tasks::TaskResult::Verdict { words, .. } => Some((words, result.raised())),
        tasks::TaskResult::Job { .. } | tasks::TaskResult::Approved { .. } | tasks::TaskResult::Failure { .. } => None,
    }
}

fn with_raised(words: &[u8], raised: &[u8]) -> Box<[u8]> {
    const HEADING: &[u8] = b"Raised:";
    const BULLET: &[u8] = b"\n- ";
    let gap: &[u8] = if words.is_empty() { b"" } else { b"\n\n" };
    let mut size = words.len().checked_add(gap.len()).expect("bounded result");
    size = size.checked_add(HEADING.len()).expect("bounded result");
    let mut from = 0;
    for (at, byte) in raised.iter().chain(core::iter::once(&b'\n')).enumerate() {
        if *byte == b'\n' {
            size = size.checked_add(BULLET.len()).expect("bounded result");
            size = size.checked_add(at.checked_sub(from).expect("ordered line boundaries")).expect("bounded result");
            from = at.checked_add(1).expect("bounded result");
        }
    }
    let mut source = Writer::new(size);
    source.put(words).expect("measured words");
    source.put(gap).expect("measured gap");
    source.put(HEADING).expect("measured heading");
    let mut from = 0;
    for (at, byte) in raised.iter().chain(core::iter::once(&b'\n')).enumerate() {
        if *byte == b'\n' {
            let line = raised.get(from..at).expect("line within raised text");
            source.put(BULLET).expect("measured bullet");
            source.put(line).expect("measured line");
            from = at.checked_add(1).expect("bounded result");
        }
    }
    source.finish()
}
