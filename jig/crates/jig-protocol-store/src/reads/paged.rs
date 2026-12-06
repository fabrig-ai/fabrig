//! Bounded family pages and dense activity in either direction (protocol/store/loads.md, 3 and 4).
use super::{Failure, Spent, empty, indexed, joins};
use crate::{Cursor, Row, Store, intervals, keys, pages, restore};
use jig_domain_core_vocabulary::engine::store::{Answer, Rows};
use jig_domain_core_vocabulary::notes;
use jig_domain_core_vocabulary::tasks;
use jig_domain_core_vocabulary::{self as core, reads};
use skein_kv::Range;
use skein_lib::{List, length::len_u64};

fn activity_position(range: &reads::Range, task: u64) -> Result<Option<u64>, Failure> {
    match &range.after {
        Some(reads::Position::Owner(core::Key::Tasks(tasks::Key::Activity { task: owner, position })))
            if *owner == task =>
        {
            Ok(Some(*position))
        }
        Some(reads::Position::Owner(_) | reads::Position::Inbox { .. } | reads::Position::Timeline(_)) => {
            Err(Failure::Corrupt)
        }
        None => Ok(None),
    }
}

pub(super) fn activity(
    store: &mut Store,
    range: &reads::Range,
    task: u64,
    spent: &mut Spent,
) -> Result<Answer, Failure> {
    let Some(owner) = joins::owner(store, task, spent)? else { return Ok(empty()) };
    let capacity = spent.rows.max(1).min(store.limits.store.page.bytes);
    let before = activity_position(range, task)?;
    if !range.backwards && before.unwrap_or(0) >= owner.activity {
        return Ok(empty());
    }
    let first = if range.backwards {
        match before {
            Some(before) => owner.activity.min(before.saturating_sub(1)),
            None => owner.activity,
        }
    } else {
        before.unwrap_or(0).checked_add(1).ok_or(Failure::Corrupt)?
    };
    let mut found = List::with_capacity(capacity);
    // An exclusive cursor just before this window retries its first row when
    // a bound prevents taking even that row. A forward window retries from
    // its exclusive lower position instead.
    let start = if range.backwards {
        match before {
            Some(before) => Some(before),
            None => owner.activity.checked_add(1),
        }
    } else {
        Some(before.unwrap_or(0))
    };
    let mut last = None;
    if let Some(position) = start {
        last = Some(reads::Position::Owner(core::Key::Tasks(tasks::Key::Activity { task, position })));
    }
    let mut encoded = 0_u64;
    let mut more = if range.backwards {
        first.saturating_sub(u64::from(capacity)) > 0
    } else {
        owner.activity.saturating_sub(first) >= u64::from(capacity)
    };
    // Walk only the requested dense window, with exact forward intervals in
    // page order. A backward page must take its newest rows before an
    // encoded-byte bound cuts the window.
    for offset in 0..capacity {
        let position = if range.backwards {
            first.saturating_sub(u64::from(offset))
        } else {
            let Some(position) = first.checked_add(u64::from(offset)) else { break };
            position
        };
        if position == 0 || position > owner.activity {
            break;
        }
        let key = core::Key::Tasks(tasks::Key::Activity { task, position });
        let point = intervals::point(&key);
        let walked = match pages::reader::walk(store, &[point], None, 1) {
            Ok(walked) => walked,
            Err(failure)
                if failure.cause
                    == restore::Cause::Walk(restore::WalkFailure::Refused(skein_kv::Refusal::TooLarge(
                        skein_kv::Large::Page,
                    ))) =>
            {
                more = true;
                break;
            }
            Err(_failure) => return Err(Failure::Corrupt),
        };
        let mut rows = walked.rows.into_iter();
        let Some(item) = rows.next() else {
            if walked.next.is_some() {
                more = true;
                break;
            }
            continue;
        };
        let size = len_u64(item.row.key.len()).checked_add(len_u64(item.row.value.len())).ok_or(Failure::Corrupt)?;
        encoded = encoded.checked_add(size).ok_or(Failure::Corrupt)?;
        if encoded > u64::from(store.limits.store.page.bytes) {
            more = true;
            break;
        }
        let value = decode(store, item.row)?;
        if let core::Record::Tasks(tasks::Stored::Activity(line)) = &value
            && let tasks::Line::Turn { .. } = line.line
        {
            if spent.joins == 0 {
                if found.is_empty() {
                    return Err(Failure::Joins);
                }
                more = true;
                break;
            }
            spent.joins = spent.joins.checked_sub(1).expect("turn join checked");
        }
        match joins::activity_row(value, &owner, spent) {
            Ok(row) => {
                last = Some(reads::Position::Owner(key));
                found.push(row).expect("bounded activity window");
            }
            Err(Failure::Cut) => {
                more = true;
                break;
            }
            Err(error @ (Failure::Joins | Failure::Corrupt)) => return Err(error),
        }
    }
    Ok(Answer::Rows(Rows::Read { rows: found.into_boxed(), next: if more { last } else { None } }))
}

pub(super) fn decode(store: &mut Store, row: skein_kv::Row) -> Result<core::Record, Failure> {
    let (row, _bytes) = pages::decode(store, row).ok_or(Failure::Corrupt)?;
    match row {
        Row::Jig(record) => Ok(record),
        Row::Application { .. } => Err(Failure::Corrupt),
    }
}

pub(super) fn cursor(range: &reads::Range, intervals: &[Range]) -> Result<Option<Cursor>, Failure> {
    let key = match &range.after {
        Some(reads::Position::Owner(key)) => keys::encode(key, u32::MAX).ok_or(Failure::Corrupt)?,
        Some(reads::Position::Inbox { .. } | reads::Position::Timeline(_)) => return Err(Failure::Corrupt),
        None => return Ok(None),
    };
    for (index, interval) in intervals.iter().enumerate() {
        if key >= interval.start
            && match &interval.end {
                Some(end) => key < *end,
                None => true,
            }
        {
            return Ok(Some(Cursor { interval: u32::try_from(index).or(Err(Failure::Corrupt))?, after: key }));
        }
    }
    Err(Failure::Corrupt)
}

fn family(
    store: &mut Store,
    range: &reads::Range,
    owner: Option<&tasks::TaskRecord>,
    spent: &mut Spent,
) -> Result<Answer, Failure> {
    let intervals = intervals::scope(range.party, &range.scope).ok_or(Failure::Corrupt)?;
    let after = cursor(range, &intervals)?;
    let walked = pages::reader::walk(store, &intervals, after.as_ref(), spent.rows).or(Err(Failure::Corrupt))?;
    let mut found = List::with_capacity(u32::try_from(walked.rows.len()).or(Err(Failure::Corrupt))?);
    let mut last = None;
    for item in walked.rows {
        let value = decode(store, item.row)?;
        let position = reads::Position::Owner(value.key());
        match joins::row(store, value, owner, None, spent) {
            Ok(row) => {
                last = Some(position);
                found.push(row).expect("bounded by walked rows");
            }
            Err(Failure::Joins) if last.is_none() => return Err(Failure::Joins),
            Err(Failure::Joins | Failure::Cut) => {
                return Ok(Answer::Rows(Rows::Read { rows: found.into_boxed(), next: last }));
            }
            Err(Failure::Corrupt) => return Err(Failure::Corrupt),
        }
    }
    Ok(Answer::Rows(Rows::Read { rows: found.into_boxed(), next: if walked.next.is_some() { last } else { None } }))
}

pub(super) fn history(
    store: &mut Store,
    range: &reads::Range,
    task: u64,
    spent: &mut Spent,
) -> Result<Answer, Failure> {
    let Some(owner) = joins::owner(store, task, spent)? else { return Ok(empty()) };
    family(store, range, Some(&owner), spent)
}

pub(super) fn spend(store: &mut Store, range: &reads::Range, spent: &mut Spent) -> Result<Answer, Failure> {
    family(store, range, None, spent)
}

pub(super) enum Source {
    Index,
    NoteLines,
}

/// Filter within the page, walking batches no larger than the remaining row room.
/// Bytes of joined rows, point joins, and examined index keys have separate bounds.
pub(super) fn filtered(
    store: &mut Store,
    range: &reads::Range,
    intervals: &[Range],
    spent: &mut Spent,
    source: Source,
) -> Result<Answer, Failure> {
    let mut after = cursor(range, intervals)?;
    let capacity = spent.rows.min(store.limits.store.page.bytes);
    let mut found = List::with_capacity(capacity);
    let mut last = None;
    let mut left = skein_kv::Page { rows: store.limits.joins, bytes: store.limits.store.page.bytes };
    let more = loop {
        // If a batch leaves holes, fetch only as many more keys as we can keep.
        let room = skein_kv::Page { rows: spent.rows.min(left.rows), bytes: left.bytes };
        let walked = pages::reader::walk_read(store, intervals, after.as_ref(), room).or(Err(Failure::Corrupt))?;
        let stalled = walked.rows.is_empty();
        for item in walked.rows {
            examined(store, &item.row, &mut left)?;
            let value = decode(store, item.row)?;
            let position = reads::Position::Owner(value.key());
            let row = match source {
                Source::Index => indexed::joined(store, range, value, spent),
                Source::NoteLines => note_row(store, range, value, spent),
            };
            match keep(row, spent) {
                Ok(Some(row)) => found.push(row).expect("bounded kept rows"),
                Ok(None) => {}
                Err(Failure::Joins) if last.is_none() => return Err(Failure::Joins),
                Err(Failure::Joins | Failure::Cut) => return Ok(cut(found, last, range)),
                Err(Failure::Corrupt) => return Err(Failure::Corrupt),
            }
            last = Some(position);
        }
        if walked.next.is_none() {
            break false;
        }
        // Every kept row here needs at least one join. With none allowed,
        // a nonempty interval cannot be made readable by asking again.
        if store.limits.joins == 0 && spent.rows != 0 {
            return Err(Failure::Joins);
        }
        if spent.rows == 0 || left.rows == 0 || stalled {
            break true;
        }
        after = walked.next;
    };
    Ok(if more { cut(found, last, range) } else { Answer::Rows(Rows::Read { rows: found.into_boxed(), next: None }) })
}

pub(super) fn examined(store: &Store, row: &skein_kv::Row, left: &mut skein_kv::Page) -> Result<(), Failure> {
    let size = pages::reader::row_bytes(store, row).or(Err(Failure::Corrupt))?;
    left.bytes = left.bytes.checked_sub(u32::try_from(size).or(Err(Failure::Corrupt))?).ok_or(Failure::Corrupt)?;
    left.rows = left.rows.checked_sub(1).expect("bounded examined keys");
    Ok(())
}

fn keep(row: Result<Option<reads::Row>, Failure>, spent: &mut Spent) -> Result<Option<reads::Row>, Failure> {
    let Some(row) = row? else { return Ok(None) };
    spent.keep(&row)?;
    Ok(Some(row))
}

pub(super) fn cut(found: List<reads::Row>, last: Option<reads::Position>, range: &reads::Range) -> Answer {
    let next = match last {
        Some(position) => Some(position),
        None => range.after.clone(),
    };
    match next {
        Some(position) => Answer::Rows(Rows::Read { rows: found.into_boxed(), next: Some(position) }),
        None => Answer::Rows(Rows::ReadStart),
    }
}

fn note_row(
    store: &mut Store,
    range: &reads::Range,
    value: core::Record,
    spent: &mut Spent,
) -> Result<Option<reads::Row>, Failure> {
    let core::Record::Notes(notes::Record::Line(line)) = value else { return Err(Failure::Corrupt) };
    if let reads::Scope::ScopedNotes { description: Some(query), .. } = &range.scope
        && skein_lib::bytes::find(&line.description, query).is_none()
    {
        return Ok(None);
    }
    let key = core::Key::Notes(notes::Key::Entry { name: line.name });
    let Some(value) = joins::get(store, &key, spent)? else { return Ok(None) };
    let row = joins::lineage(store, None, spent)?.row(value, None);
    Ok(Some(row))
}

pub(super) fn notes(store: &mut Store, range: &reads::Range, spent: &mut Spent) -> Result<Answer, Failure> {
    let intervals = intervals::scope(range.party, &range.scope).ok_or(Failure::Corrupt)?;
    filtered(store, range, &intervals, spent, Source::NoteLines)
}
