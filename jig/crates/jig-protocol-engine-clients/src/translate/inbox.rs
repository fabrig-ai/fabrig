//! Whole live document facts (protocol/client/wire.md, 1, and protocol/client/README.md, 5).
use super::{live, objects, pieces, w};
use crate::generated::client as mapped;
use alloc::boxed::Box;
use jig_client_protocol_wire::Record as _;
use jig_domain_core_vocabulary::documents as d;
use skein_lib::{List, Writer};
#[must_use]
pub fn object(value: d::InboxObject) -> w::InboxObject {
    mapped::inbox_object_to_record(&value)
}
#[must_use]
pub fn cursor(value: d::Cursor) -> w::InboxCursor {
    mapped::inbox_cursor_to_record(&value)
}
pub fn entry(value: &d::InboxEntry, limits: &w::Limits) -> Result<w::InboxEntry, w::Problem> {
    row(value, None, &[], limits)
}
fn row(
    value: &d::InboxEntry,
    card: Option<w::Card>,
    models: &[crate::Model],
    limits: &w::Limits,
) -> Result<w::InboxEntry, w::Problem> {
    let context = &(models, limits);
    Ok(w::InboxEntry {
        reply: match &value.reply {
            Some(reply) => Some(super::client::task_line_to_record(reply, context)?),
            None => None,
        },
        task: mapped::task_link_to_record(&value.task, context)?,
        project: value.project,
        object: object(value.object),
        activity: value.activity,
        at: match value.at {
            Some(at) => Some(at.as_nanos()),
            None => None,
        },
        unread: value.unread,
        cursor: cursor(value.cursor),
        projects: value.projects.clone(),
        bound: match &value.bound {
            Some(bound) => Some(mapped::wait_bound_to_record(bound)),
            None => None,
        },
        card,
    })
}
fn card(value: &d::Card, models: &[crate::Model], limits: &w::Limits) -> Result<w::Card, w::Problem> {
    Ok(match value {
        d::Card::Question(value) => w::Card::Question(Box::new(objects::question(models, value, limits)?)),
        d::Card::Proposal(value) => w::Card::Proposal(Box::new(objects::proposal(models, value, limits)?)),
        d::Card::Escalation(value) => w::Card::Escalation(Box::new(objects::escalation(value, models, limits)?)),
        d::Card::PersonTask(value) => w::Card::PersonTask(Box::new(objects::person_task(models, value, limits)?)),
        d::Card::Result(value) => w::Card::Result(Box::new(objects::result(models, value, limits)?)),
        d::Card::LeftOff => w::Card::LeftOff,
    })
}
fn watch_row(
    value: &d::InboxEntry,
    card_bytes: u64,
    models: &[crate::Model],
    limits: &w::Limits,
) -> Result<w::InboxEntry, w::Problem> {
    let card = match &value.card {
        None => None,
        Some(value) => Some(match card(value, models, limits) {
            Ok(card) => match card.measure(limits) {
                Ok(size) if u64::from(size) <= card_bytes => card,
                Ok(_) => w::Card::LeftOff,
                Err(problem) if problem.reason == skein_codec::Reason::Bound => w::Card::LeftOff,
                Err(problem) => return Err(problem),
            },
            Err(problem) if problem.reason == skein_codec::Reason::Bound => w::Card::LeftOff,
            Err(problem) => return Err(problem),
        }),
    };
    row(value, card, models, limits)
}
pub fn selection(
    value: Option<&List<d::InboxSelection>>,
    limits: &w::Limits,
    bound: u32,
    path: w::Path,
) -> Result<Option<Box<[u8]>>, w::Problem> {
    let Some(value) = value else { return Ok(None) };
    let mut rows = List::with_capacity(value.len());
    for row in value {
        rows.push(mapped::inbox_selection_to_record(row)).expect("supplied selections fit");
    }
    Ok(Some(selection_pieces(&rows, bound, path, limits)?))
}
pub fn document(value: &d::Inbox, models: &[crate::Model], limits: &w::Limits) -> Result<w::Inbox, w::Problem> {
    let mut needs = List::with_capacity(value.needs.len());
    for row in &value.needs {
        needs.push(watch_row(row, value.card_bytes, models, limits)?).expect("supplied rows fit");
    }
    let needs = entry_pieces(&needs, limits.inbox_needs, w::paths::INBOX_NEEDS, limits)?;
    let mut updates = List::with_capacity(value.updates.len());
    for row in &value.updates {
        updates.push(watch_row(row, value.card_bytes, models, limits)?).expect("supplied rows fit");
    }
    let updates = entry_pieces(&updates, limits.inbox_updates, w::paths::INBOX_UPDATES, limits)?;

    Ok(w::Inbox {
        party: value.party,
        needs,
        updates,
        next: match value.next {
            Some(item) => Some(cursor(item)),
            None => None,
        },
        cached_needs: value.cached_needs,
        cached_updates: live::count(value.cached_updates),
        results_seen: value.results_seen,
        updates_time_complete: value.updates_time_complete,
        selection: selection(value.selection.as_ref(), limits, limits.inbox_selection_some, w::paths::INBOX_SELECTION)?,
    })
}
fn entry_pieces(
    rows: &List<w::InboxEntry>,
    bound: u32,
    path: w::Path,
    limits: &w::Limits,
) -> Result<Box<[u8]>, w::Problem> {
    let mut encoded = List::with_capacity(rows.len());
    for row in rows {
        let mut out = Writer::new(skein_lib::length::usize_of(row.measure(limits)?));
        match row.write(limits, &mut out) {
            Ok(()) => (),
            Err(_) => return Err(w::Problem { path, reason: skein_codec::Reason::Bound }),
        }
        encoded.push(out.finish()).expect("supplied rows fit");
    }
    pieces(&encoded, bound, path)
}
fn selection_pieces(
    rows: &List<w::InboxSelection>,
    bound: u32,
    path: w::Path,
    limits: &w::Limits,
) -> Result<Box<[u8]>, w::Problem> {
    let mut encoded = List::with_capacity(rows.len());
    for row in rows {
        let mut out = Writer::new(skein_lib::length::usize_of(row.measure(limits)?));
        match row.write(limits, &mut out) {
            Ok(()) => (),
            Err(_) => return Err(w::Problem { path, reason: skein_codec::Reason::Bound }),
        }
        encoded.push(out.finish()).expect("supplied rows fit");
    }
    pieces(&encoded, bound, path)
}
