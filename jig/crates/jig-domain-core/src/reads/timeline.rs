//! Completion checks for public history (jig/docs/design/domain/tasks/history.md, 3).
use super::{Answer, Position, Range, Scope, TimelineRows, Why};
use crate::{Core, routing::task::erase::erasing_timeline};
use alloc::boxed::Box;
use jig_domain_tasks::{
    Party, PersonAddress,
    timeline::{NeedScope, TimelineKind},
};
use skein_lib::List;

pub(super) fn completed(core: &Core, range: &Range, rows: TimelineRows) -> Answer {
    if range.scope != (Scope::Timeline { task: rows.task }) || !visible(core, range.party, rows.project) {
        return Answer::None(Why::Unknown);
    }
    if erasing_timeline(core, rows.task) {
        return Answer::None(Why::Gone);
    }
    let mut page = match rows.page {
        Ok(page) => page,
        Err(why) => return Answer::None(why),
    };
    if page.events.len() > range.rows.min(32) {
        return Answer::None(Why::Malformed);
    }
    if let Some(next) = page.next {
        if next.party != range.party || next.task != rows.task {
            return Answer::None(Why::Malformed);
        }
        if let Some(Position::Timeline(after)) = range.after
            && (after.snapshot != next.snapshot || after.epoch != next.epoch || after >= next)
        {
            return Answer::None(Why::Malformed);
        }
    }
    let mut decoded = List::with_capacity(page.events.len());
    for mut event in page.events.into_boxed() {
        if erasing_timeline(core, event.task.task) {
            continue;
        }
        if !filter_kind(core, range.party, &mut event.kind) {
            continue;
        }
        decoded.push(event).expect("subset of the bounded page");
    }
    page.events = decoded;
    Answer::Timeline(Box::new(page))
}

fn visible(core: &Core, party: u64, project: u32) -> bool {
    core.open_project(project) && core.people.role(party, project).is_some()
}

// Payload visibility is decided here, after the store has selected and charged
// the immutable facts; new private fact kinds must pass the same completion check.
fn filter_kind(core: &Core, party: u64, kind: &mut TimelineKind) -> bool {
    match kind {
        TimelineKind::Words { sender, snippet } if *sender != party => *snippet = None,
        TimelineKind::Made { source, .. } => {
            if let Some(from) = source {
                let mut readable = party == from.person
                    && visible(core, party, from.project)
                    && !erasing_timeline(core, from.task.task);
                if let Some(row) = core.tasks.task(from.task.task) {
                    readable &= row.requester == Party::Person(party) && row.flags.conversation;
                }
                if !readable {
                    *source = None;
                }
            }
        }
        TimelineKind::NeedAsked { scope, .. } => return scoped(core, party, scope, None),
        TimelineKind::NeedAnswered { scope, actor, .. } => return scoped(core, party, scope, Some(*actor)),
        TimelineKind::Delegated { .. }
        | TimelineKind::FirstStart
        | TimelineKind::Ended { .. }
        | TimelineKind::Words { .. }
        | TimelineKind::Amended { .. }
        | TimelineKind::Held { .. }
        | TimelineKind::Released { .. } => {}
    }
    true
}

fn scoped(core: &Core, party: u64, scope: &NeedScope, actor: Option<Party>) -> bool {
    if !core.open_project(scope.project) {
        return false;
    }
    let Some(held) = core.people.role(party, scope.project) else { return false };
    if actor == Some(Party::Person(party)) {
        return true;
    }
    for address in &scope.audience {
        match *address {
            PersonAddress::Person(person) if person == party => return true,
            PersonAddress::Role(role) if role == held.number() => return true,
            PersonAddress::Person(_) | PersonAddress::Role(_) => {}
        }
    }
    false
}
