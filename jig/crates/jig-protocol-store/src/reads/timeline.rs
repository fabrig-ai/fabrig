//! Bounded seeks in a task's timeline rows (jig/docs/design/domain/tasks/history.md, 3).
use super::{Failure, Spent, empty, joins, paged, point};
use crate::{Cursor, Store, keys, pages, view};
use alloc::boxed::Box;
use jig_domain_core_vocabulary::{Key, Record, engine::store::Answer, engine::store::Rows, reads, tasks};
use reads::{TimelinePage, TimelinePosition, TimelineRows, Why};
use skein_lib::{List, length::len_u64};
use tasks::timeline::{TimelineEvent, TimelineKind, TimelineSource};

pub(super) fn read(store: &mut Store, range: &reads::Range, task: u64, spent: &mut Spent) -> Result<Answer, Failure> {
    let (project, retained) = if let Some(owner) = joins::owner(store, task, spent)? {
        (owner.project, true)
    } else {
        match point::record(store, &Key::Tasks(tasks::Key::Summary(task)))? {
            Some(Record::Tasks(tasks::Stored::Summary(summary))) => (summary.project, false),
            Some(_) => return Err(Failure::Corrupt),
            None => return Ok(empty()),
        }
    };
    if view::missing(store) {
        return Ok(empty());
    }
    let page = if retained { page(store, range, task, spent)? } else { Err(Why::Gone) };
    Ok(Answer::Rows(Rows::Timeline(Box::new(TimelineRows { task, project, page }))))
}

fn page(
    store: &mut Store,
    range: &reads::Range,
    task: u64,
    spent: &mut Spent,
) -> Result<Result<TimelinePage, Why>, Failure> {
    let after = match range.after {
        Some(reads::Position::Timeline(after)) if after.task == task && after.number != 0 => {
            let key =
                Key::Tasks(tasks::Key::Timeline { task, at: after.at, source: after.source, number: after.number });
            let after = keys::encode(&key, store.limits.store.key).ok_or(Failure::Corrupt)?;
            Some(Cursor { interval: 0, after })
        }
        Some(reads::Position::Timeline(_) | reads::Position::Owner(_) | reads::Position::Inbox { .. }) => {
            return Ok(Err(Why::Malformed));
        }
        None => None,
    };
    let scan = spent.rows.min(32);
    if scan == 0 {
        return Ok(Err(Why::Busy));
    }
    let intervals = [crate::intervals::numbered_prefix(&[1, 1, 35], task)];
    let walked = pages::reader::walk(store, &intervals, after.as_ref(), scan).or(Err(Failure::Corrupt))?;
    if walked.rows.is_empty() && walked.next.is_some() {
        return Ok(Err(Why::Busy));
    }
    let bytes = spent.bytes.min(u64::from(store.limits.store.page.bytes));
    let mut encoded = bytes;
    let mut owned = bytes;
    let mut events = List::with_capacity(scan);
    let mut next = None;
    for item in walked.rows {
        let Some(left) = encoded.checked_sub(len_u64(item.row.value.len())) else { return Ok(cut(events, next)) };
        encoded = left;
        let Record::Tasks(tasks::Stored::Timeline(row)) = paged::decode(store, item.row)? else {
            return Err(Failure::Corrupt);
        };
        if row.address != task || row.event.number == 0 {
            return Err(Failure::Corrupt);
        }
        let Some(left) = owned.checked_sub(tasks::timeline::owned(&row).ok_or(Failure::Corrupt)?) else {
            return Ok(cut(events, next));
        };
        owned = left;
        let mut event = row.event;
        if let TimelineKind::Made { source, .. } = &mut event.kind
            && !making_source(store, range.party, source, spent)?
        {
            return Ok(cut(events, next));
        }
        next = Some(TimelinePosition {
            task,
            at: tasks::Newest::of(event.at.as_nanos()),
            source: event.task.task,
            number: event.number,
        });
        events.push(event).expect("bounded candidate count");
    }
    Ok(Ok(TimelinePage { events, next: if walked.next.is_some() { next } else { None } }))
}

fn cut(events: List<TimelineEvent>, next: Option<TimelinePosition>) -> Result<TimelinePage, Why> {
    if next.is_some() { Ok(TimelinePage { events, next }) } else { Err(Why::Busy) }
}

fn making_source(
    store: &mut Store,
    party: u64,
    source: &mut Option<TimelineSource>,
    spent: &mut Spent,
) -> Result<bool, Failure> {
    if let Some(from) = source {
        let mut visible = false;
        if from.person == party {
            if spent.joins == 0 {
                return Ok(false);
            }
            if let Some(owner) = joins::owner(store, from.task.task, spent)? {
                visible = owner.flags.conversation
                    && owner.project == from.project
                    && owner.requester == tasks::Party::Person(from.person);
            }
        }
        if !visible {
            *source = None;
        }
    }
    Ok(true)
}
