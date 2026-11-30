//! A closer's catch-up belongs to the close request that found the goal outdated
//! (temper/docs/design/domain/forge/branches-closer.md, 1).
use alloc::boxed::Box;
use jig_domain_tasks as tasks;
use skein_lib::List;
use temper_engine_domain_forge::{self as forge, closer_words};
use temper_engine_domain_forge_change::{CloseAt, CloseOutdated};
use temper_engine_domain_forge_closer as c;

#[must_use]
pub fn last_close<'a>(forge: &'a forge::Domain, closer: &forge::CloserRow) -> Option<&'a forge::ChangeRow> {
    forge.change(*closer.close_changes.last()?)
}

pub(super) fn finding(row: &forge::ChangeRow) -> Option<(CloseAt, CloseOutdated)> {
    let at = row.close_at?;
    Some((at, at.outdated?))
}

pub(super) fn observed(
    forge: &forge::Domain,
    merge_job: bool,
    closer: &forge::CloserRow,
    task: &tasks::TaskRecord,
) -> Option<Box<[u64]>> {
    if lack(merge_job, &task.authority.delegation.kinds).is_some() {
        return None;
    }
    Some(request_tasks(last_close(forge, closer)?))
}

#[must_use]
pub fn lack(declared: bool, kinds: &[tasks::AuthorityExecutor]) -> Option<&'static [u8]> {
    if !declared {
        return Some(b"the engine declares no merge job kind");
    }
    if kinds.contains(&tasks::AuthorityExecutor::Job(forge::MERGE_KIND)) {
        None
    } else {
        Some(b"its authority does not delegate to the merge job")
    }
}

#[must_use]
pub fn request_tasks(close: &forge::ChangeRow) -> Box<[u64]> {
    let request = close.close.as_deref().expect("a closer's close keeps its request");
    tasks_in(request).expect("a closer makes a version 1 close request")
}

// The request includes changes that did not land, unlike the close step's `closed` snapshot.
fn tasks_in(request: &[u8]) -> Option<Box<[u64]>> {
    let length = u32::try_from(request.len()).ok()?;
    let tokens = skein_json::tokenizer::Limits { depth: 3, string: length, number: 20, chunk: 256, length };
    let doc =
        skein_json::parse(request, &tokens, &skein_json::document::Limits { tokens: length, text: length }).ok()?;
    let changes = doc.member(0, b"changes")?;
    let end = doc.value_end(changes)?.checked_sub(1)?;
    let start = changes.checked_add(1)?;
    let mut item = start;
    let mut tasks = List::uncapped();
    for _ in start..end {
        if item == end {
            break;
        }
        let task = doc.member(item, b"task")?;
        let number = skein_lib::bytes::decimal(doc.text(doc.token(task)?)?)?;
        tasks.push(number).expect("close request bounds its changes");
        item = doc.value_end(item)?;
    }
    Some(tasks.into_boxed())
}

#[must_use]
pub fn reclose_request<'a>(forge: &'a forge::Domain, closer: &forge::CloserRow, landed: &[u64]) -> Option<&'a [u8]> {
    if closer.closer.running?.step != c::Step::CatchUp {
        return None;
    }
    let caught_up = closer.closer.caught_up.as_deref()?;
    for task in landed {
        if !caught_up.contains(task) {
            return None;
        }
    }
    last_close(forge, closer)?.close.as_deref()
}

#[must_use]
pub fn source(forge: &forge::Domain, limits: &forge::Limits, close: &forge::ChangeRow) -> Box<[u8]> {
    if let Some(base) = forge.close_base(close.repository, &close.base, limits)
        && let Some(repository) = forge.repository(close.repository)
        && base != repository.landing
    {
        return base;
    }
    // Keep the existing wording for a close into the repository's landing branch.
    b"main".as_slice().into()
}

pub(super) fn hold_words(
    tasks: &tasks::Domain,
    forge: &forge::Domain,
    limits: &forge::Limits,
    closer: &forge::CloserRow,
    step: c::Step,
    change: u64,
    merge_job: bool,
) -> Option<Box<[u8]>> {
    match step {
        c::Step::Land => None,
        c::Step::Close => {
            let close = forge.change(change)?;
            if super::ending(close) != Some(forge::Ending::NoChange) {
                return None;
            }
            let (at, finding) = finding(close)?;
            let base = source(forge, limits, close);
            let update = match closer.catch_up_changes.last() {
                Some(task) => forge.change(*task),
                None => None,
            };
            if let Some(update) = update
                && succeeded(update)
                && closer.closer.caught_up.as_deref() == Some(request_tasks(close).as_ref())
            {
                let commit = update.catch_up.expect("the catch-up keeps its merge commit");
                return Some(closer_words::outdated(change, &base, at, finding, Ok((update.task, commit))));
            }
            let task = tasks.task(closer.task).expect("held closer");
            let why = lack(merge_job, &task.authority.delegation.kinds).unwrap_or(b"no catch-up was admitted");
            Some(closer_words::outdated(change, &base, at, finding, Err(why)))
        }
        c::Step::CatchUp => {
            let close = last_close(forge, closer).expect("a catch-up follows an outdated close");
            let (at, finding) = finding(close).expect("a catch-up follows an outdated finding");
            let update = forge.change(change).expect("the closer retains its catch-up");
            let base = source(forge, limits, close);
            Some(closer_words::catch_up_ended(change, super::ending(update), close.task, &base, at, finding))
        }
    }
}

fn succeeded(change: &forge::ChangeRow) -> bool {
    match super::ending(change) {
        Some(forge::Ending::Landed | forge::Ending::NoChange) => true,
        Some(forge::Ending::Failed { .. } | forge::Ending::Cancelled) | None => false,
    }
}
