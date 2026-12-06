//! Findings on the forge family (temper/docs/design/client/forge/records.md).
use super::{Limits, wire_limits};
use alloc::boxed::Box;
use jig_client::{Ask, Family, Watchable, contract as c};
use skein_lib::{List, Reader, Wall, bytes};
use temper_client_protocol_wire::v1::Record;
use temper_client_protocol_wire::{self as wire, v1 as w};

/// A finding named across the client's forge and pages.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Id {
    pub project: u32,
    pub number: u32,
}

#[must_use]
pub fn watch(project: u32, limits: &Limits) -> Option<Watchable> {
    watching(project, Some(w::FindingState::New), true, limits)
}

/// A findings subject with the caller's state and ownership filter.
#[must_use]
pub fn watching(project: u32, state: Option<w::FindingState>, mine: bool, limits: &Limits) -> Option<Watchable> {
    let bounds = wire_limits(limits)?;
    let filter = w::FindingsFilter::Triage(w::FindingsTriage { state, mine });
    filtered_watching(project, filter, &bounds)
}

/// The findings blamed on a goal, in every state, cleared or not.
#[must_use]
pub fn goal_watching(project: u32, goal: u64, limits: &Limits) -> Option<Watchable> {
    let bounds = wire_limits(limits)?;
    let filter = w::FindingsFilter::Goal(w::FindingsGoal { goal });
    filtered_watching(project, filter, &bounds)
}

/// Watch a findings filter in the named project's scope.
#[must_use]
pub fn filtered_watching(project: u32, filter: w::FindingsFilter, bounds: &w::Limits) -> Option<Watchable> {
    let subject = w::FindingsSubject { project, filter };
    let watching = w::Watching { watch: w::Watch::Findings(subject) };
    Some(Watchable::Family {
        scope: c::Scope::Project(project),
        window: c::Window { rows: 0, after: None },
        record: Family { family: wire::FORGE, version: wire::CLIENT_VERSION, bytes: watching.encode(bounds).ok()? },
    })
}

/// The next page of reds attributed to the requested piece or change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RedHistory {
    pub events: Box<[RedEvent]>,
    pub next: Option<Box<[u8]>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RedEvent {
    pub finding: u32,
    pub at: Wall,
    pub kind: RedEventKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RedEventKind {
    Filed { tests: Option<u32> },
    Cleared,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RedHistoryRefusal {
    Stale,
    Refused,
}

/// Encode the forge read record; send it in `Scope::Project(project)`.
#[must_use]
pub fn red_history_read(project: u32, task: u64, cursor: Option<Box<[u8]>>) -> Option<Box<[u8]>> {
    let cursor = match cursor {
        Some(bytes) => Some(bytes.as_ref().try_into().ok()?),
        None => None,
    };
    w::Reading { read: w::Read::RedHistory(w::RedHistoryRead { project, task, cursor }) }.encode(&w::CEILINGS).ok()
}

/// Decode a whole forge read answer. `None` means the bytes aren't an answer to this read.
#[must_use]
pub fn decode_red_history(bytes: &[u8]) -> Option<Result<RedHistory, RedHistoryRefusal>> {
    if u32::try_from(bytes.len()).is_err() {
        return None;
    }
    let mut reader = Reader::new(bytes);
    let answer = w::RedHistoryAnswer::decode(&w::CEILINGS, &mut reader).ok()?;
    if !reader.is_empty() {
        return None;
    }
    let page = match answer.result {
        w::RedHistoryResult::Page(page) => page,
        w::RedHistoryResult::Stale => return Some(Err(RedHistoryRefusal::Stale)),
        w::RedHistoryResult::Refused => return Some(Err(RedHistoryRefusal::Refused)),
    };
    let mut events = List::with_capacity(page.events.len());
    for event in &page.events {
        let kind = match &event.kind {
            w::RedEventKind::Filed(filed) => RedEventKind::Filed { tests: filed.tests },
            w::RedEventKind::Cleared => RedEventKind::Cleared,
        };
        events.push(RedEvent { finding: event.finding, at: Wall::from_nanos(event.at), kind }).expect("decoded events");
    }
    let next = match page.next {
        Some(cursor) => Some(bytes::copy_of(&cursor)),
        None => None,
    };
    Some(Ok(RedHistory { events: events.into_boxed(), next }))
}

/// Where a finding stands (temper/docs/design/domain/red-findings.md, 10).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stands {
    Cleared { tier: Box<[u8]>, run: u64 },
    Waiting,
    Repairing(Option<u64>),
    Backlog,
    Dropped(Box<[u8]>),
}

/// Clearing takes precedence over the triage state.
#[must_use]
pub fn stands(row: &w::FindingRow) -> Stands {
    if let Some(cleared) = &row.cleared {
        return Stands::Cleared { tier: bytes::copy_of(&cleared.tier), run: cleared.run };
    }
    match row.state {
        w::FindingState::New => Stands::Waiting,
        w::FindingState::Routed => Stands::Repairing(row.goal),
        w::FindingState::Backlog => Stands::Backlog,
        w::FindingState::Dropped => Stands::Dropped(match &row.reason {
            Some(reason) => reason.clone(),
            None => Box::default(),
        }),
    }
}

/// Uncleared findings first, keeping the subject's order within each group.
#[must_use]
pub fn uncleared_first(rows: &[w::FindingRow]) -> Box<[w::FindingRow]> {
    let mut ordered = List::uncapped();
    for cleared in [false, true] {
        for row in rows {
            if row.cleared.is_some() == cleared {
                ordered.push(row.clone()).expect("the findings subject's rows fit a list");
            }
        }
    }
    ordered.into_boxed()
}

#[must_use]
pub fn document(record: &Family, limits: &Limits) -> Option<w::Findings> {
    if record.family != wire::FORGE || record.version != wire::CLIENT_VERSION {
        return None;
    }
    wire::decode_findings(&record.bytes, &wire_limits(limits)?)
}

#[must_use]
pub fn request(project: u32, request: w::Request, limits: Limits) -> Option<Ask> {
    super::family::scoped_request(c::Scope::Project(project), request, &limits)
}

pub use super::family::outcome;

#[cfg(test)]
#[path = "../tests/findings.rs"]
mod tests;
