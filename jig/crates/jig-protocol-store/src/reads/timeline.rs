//! A bounded seek over the wall index; payloads are read at their exact keys
//! (jig/docs/design/domain/tasks/history.md, 3).
use super::{Failure, Spent, empty, joins, paged, point};
use crate::{Cursor, Store, keys, pages, view};
use alloc::boxed::Box;
use jig_domain_core_vocabulary::{Key, Record, engine::store::Answer, engine::store::Rows, reads, tasks};
use reads::{TimelinePage, TimelinePosition, TimelineRows, Why};
use skein_lib::{List, length::len_u64};
use tasks::timeline::{TimelineEvent, TimelineKind, TimelineSeal};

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
    let seal = seal(store, task)?;
    if seal.hidden {
        return Ok(Err(Why::Gone));
    }
    let last = store.stores.store.last();
    let (snapshot, after) = match &range.after {
        Some(reads::Position::Timeline(after)) if after.task == task && after.party == range.party => {
            if after.epoch != seal.epoch {
                return Ok(Err(Why::Gone));
            }
            if after.snapshot > last || after.snapshot < seal.epoch || after.number == 0 {
                return Ok(Err(Why::Malformed));
            }
            let key = index_key(after);
            let Some(Record::Tasks(tasks::Stored::TimelineIndex(_))) = point::record(store, &key)? else {
                return Ok(Err(Why::Malformed));
            };
            (after.snapshot, Some(Cursor { interval: 0, after: encode(store, &key)? }))
        }
        Some(reads::Position::Timeline(_) | reads::Position::Owner(_) | reads::Position::Inbox { .. }) => {
            return Ok(Err(Why::Malformed));
        }
        None => (last, None),
    };
    let mut budget = Budget {
        task,
        party: range.party,
        snapshot,
        epoch: seal.epoch,
        bytes: range.bytes.min(u64::from(store.limits.store.page.bytes)),
        scanned: 0,
        returned: 0,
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
    let mut events = List::with_capacity(scan);
    let mut next = None;
    for item in walked.rows {
        let Record::Tasks(tasks::Stored::TimelineIndex(index)) = paged::decode(store, item.row)? else {
            return Err(Failure::Corrupt);
        };
        if index.address != task || index.commit == 0 || index.commit > last {
            return Err(Failure::Corrupt);
        }
        match candidate(store, &mut budget, index, spent)? {
            Candidate::Event(event) => events.push(event).expect("bounded candidate count"),
            Candidate::Hidden => {}
            Candidate::PastPage if next.is_some() => return Ok(Ok(TimelinePage { events, next })),
            Candidate::PastPage | Candidate::Oversize => return Ok(Err(Why::Busy)),
        }
        next = Some(TimelinePosition {
            party: range.party,
            task,
            snapshot,
            epoch: budget.epoch,
            at: tasks::Newest::of(index.at.as_nanos()),
            source: index.source,
            number: index.number,
        });
    }
    Ok(Ok(TimelinePage { events, next: if walked.next.is_some() { next } else { None } }))
}

struct Budget {
    task: u64,
    party: u64,
    snapshot: u64,
    epoch: u64,
    bytes: u64,
    scanned: u64,
    returned: u64,
}

enum Candidate {
    Event(TimelineEvent),
    Hidden,
    PastPage,
    Oversize,
}

fn candidate(
    store: &mut Store,
    budget: &mut Budget,
    index: tasks::timeline::TimelineIndex,
    spent: &mut Spent,
) -> Result<Candidate, Failure> {
    if index.commit > budget.snapshot || (index.source != budget.task && seal(store, index.source)?.hidden) {
        return Ok(Candidate::Hidden);
    }
    let key = Key::Tasks(tasks::Key::Timeline { task: index.source, number: index.number });
    let bytes = encode(store, &key)?;
    let mut value = view::raw_get(store, bytes.clone()).or(Err(Failure::Corrupt))?.ok_or(Failure::Corrupt)?;
    if len_u64(value.len()) > budget.bytes {
        return Ok(Candidate::Oversize);
    }
    crate::registry::read(store, &bytes, &mut value);
    let size = len_u64(value.len());
    if size > budget.bytes {
        return Ok(Candidate::Oversize);
    }
    let scanned = budget.scanned.checked_add(size).ok_or(Failure::Corrupt)?;
    if scanned > budget.bytes {
        return Ok(Candidate::PastPage);
    }
    let Record::Tasks(tasks::Stored::Timeline(row)) = paged::decode(store, skein_kv::Row { key: bytes, value })? else {
        return Err(Failure::Corrupt);
    };
    if row.event.at != index.at || (index.source != budget.task && !row.also.contains(&budget.task)) {
        return Err(Failure::Corrupt);
    }
    let owned = tasks::timeline::owned(&row).ok_or(Failure::Corrupt)?;
    if owned > budget.bytes {
        return Ok(Candidate::Oversize);
    }
    let returned = budget.returned.checked_add(owned).ok_or(Failure::Corrupt)?;
    if returned > budget.bytes {
        return Ok(Candidate::PastPage);
    }
    let mut event = row.event;
    if let TimelineKind::Made { source: Some(source), .. } = &event.kind
        && source.person == budget.party
        && spent.joins == 0
    {
        return Ok(Candidate::PastPage);
    }
    if let TimelineKind::Made { source, .. } = &mut event.kind
        && let Some(from) = source
    {
        let mut visible = false;
        if from.person == budget.party
            && !seal(store, from.task.task)?.hidden
            && let Some(owner) = joins::owner(store, from.task.task, spent)?
        {
            visible = owner.flags.conversation
                && owner.project == from.project
                && owner.requester == tasks::Party::Person(from.person);
        }
        if !visible {
            *source = None;
        }
    }
    budget.scanned = scanned;
    budget.returned = returned;
    Ok(Candidate::Event(event))
}

fn seal(store: &mut Store, task: u64) -> Result<TimelineSeal, Failure> {
    match point::record(store, &Key::Tasks(tasks::Key::TimelineSeal(task)))? {
        Some(Record::Tasks(tasks::Stored::TimelineSeal(seal))) => Ok(seal),
        Some(_) => Err(Failure::Corrupt),
        None => Ok(TimelineSeal { task, epoch: 0, hidden: false }),
    }
}

fn encode(store: &Store, key: &Key) -> Result<Box<[u8]>, Failure> {
    keys::encode(key, store.limits.store.key).ok_or(Failure::Corrupt)
}

fn index_key(after: &TimelinePosition) -> Key {
    Key::Tasks(tasks::Key::TimelineIndex {
        address: after.task,
        at: after.at,
        source: after.source,
        number: after.number,
    })
}
