//! Completion checks and titles at the read (jig/docs/design/domain/tasks/history.md, 3).
use super::{Answer, Destination, Position, Range, Scope, TimelinePage, TimelineRows, Why};
use crate::{Core, Key, Limits, Output, Record, engine::store};
use alloc::boxed::Box;
use jig_domain_tasks::{
    self as tasks, Party, PersonAddress,
    timeline::{NeedScope, TITLE_BYTES, TimelineKind, TimelineTask},
};
use skein_lib::{Env, List, Map, Queue, Set, Token, bytes::utf8_prefix};

#[derive(Hash, Debug)]
pub(super) struct Pending {
    project: u32,
    page: TimelinePage,
    unread: Set<u64>,
    in_memory: Set<u64>,
    titles: Map<u64, Box<[u8]>>,
    awaited: Option<u64>,
}

pub(super) fn start(core: &mut Core, env: &Env<Limits>, load: Token, rows: TimelineRows) -> Queue<Output> {
    let range = &core.loads.read(load).expect("timeline read").range;
    let project = rows.project;
    let page = match completed(core, range, rows) {
        Ok(page) => page,
        Err(why) => return super::loaded_answer(core, env, load, Answer::None(why), Map::uncapped()),
    };
    let mut pending = Pending {
        project,
        page,
        // Both sets are bounded by the references on the store's byte-bounded page.
        unread: Set::with_capacity(u32::MAX),
        in_memory: Set::with_capacity(u32::MAX),
        titles: Map::uncapped(),
        awaited: None,
    };
    for event in &pending.page.events {
        remember(core, event.task.task, &mut pending.unread, &mut pending.in_memory);
        if let TimelineKind::Delegated { members, .. } = &event.kind {
            for member in members {
                remember(core, member.task, &mut pending.unread, &mut pending.in_memory);
            }
        }
    }
    advance(core, env, load, pending)
}

fn remember(core: &Core, task: u64, unread: &mut Set<u64>, in_memory: &mut Set<u64>) {
    let set = if core.tasks.task(task).is_some() { in_memory } else { unread };
    let _new = set.insert(task).expect("tasks named on the selected page");
}

pub(super) fn loaded(core: &mut Core, env: &Env<Limits>, load: Token, result: store::Answer) -> Queue<Output> {
    let read = core.loads.read_mut(load).expect("timeline read");
    let mut pending = *read.timeline.take().expect("awaiting a title");
    let task = pending.awaited.take().expect("one summary load");
    if let Some(title) = retained_title(task, pending.project, &result) {
        let _previous = pending.titles.insert(task, Box::from(title)).expect("one title per referenced task");
    }
    advance(core, env, load, pending)
}

fn next(core: &Core, pending: &mut Pending) -> Option<u64> {
    while let Some(task) = pending.unread.pop_first() {
        if core.tasks.task(task).is_none() {
            return Some(task);
        }
        let _new = pending.in_memory.insert(task).expect("tasks named on the selected page");
    }
    // A task can end while the store loads another title. Check again before
    // reading the live titles, without scanning these tasks on every load.
    for &task in &pending.in_memory {
        if core.tasks.task(task).is_none() {
            let _new = pending.unread.insert(task).expect("tasks named on the selected page");
        }
    }
    for task in &pending.unread {
        let _present = pending.in_memory.remove(task);
    }
    pending.unread.pop_first()
}

fn advance(core: &mut Core, env: &Env<Limits>, load: Token, mut pending: Pending) -> Queue<Output> {
    let read = core.loads.read(load).expect("timeline read");
    if let Destination::Read(reply) = &read.destination
        && let Some(why) = reply.refusal(core, env, read.sign_in, read.party)
    {
        return super::loaded_answer(core, env, load, Answer::None(why), Map::uncapped());
    }
    if !visible(core, read.party, pending.project) || !super::rows::scope_allowed(core, read.party, &read.range.scope) {
        return super::loaded_answer(core, env, load, Answer::None(Why::Unknown), Map::uncapped());
    }
    if let Some(task) = next(core, &mut pending) {
        pending.awaited = Some(task);
        core.loads.read_mut(load).expect("timeline read").timeline = Some(Box::new(pending));
        let mut out = Queue::uncapped();
        let range = store::Range::Record(Key::Tasks(tasks::Key::Summary(task)));
        out.push(crate::loads::held(core.loads.continue_read(load), range));
        return out;
    }
    // Need audiences still have to be visible when the page leaves the read.
    let mut page = filter_page(core, read.party, pending.page);
    for event in page.events.iter_mut() {
        set_title(core, pending.project, &pending.titles, &mut event.task);
        if let TimelineKind::Delegated { members, .. } = &mut event.kind {
            for member in members {
                set_title(core, pending.project, &pending.titles, member);
            }
        }
    }
    super::loaded_answer(core, env, load, Answer::Timeline(Box::new(page)), Map::uncapped())
}

fn set_title(core: &Core, project: u32, titles: &Map<u64, Box<[u8]>>, reference: &mut TimelineTask) {
    if let Some(row) = core.tasks.task(reference.task) {
        if row.project == project {
            reference.title = Box::from(utf8_prefix(row.title(), TITLE_BYTES));
        }
    } else if let Some(title) = titles.get(&reference.task) {
        reference.title = title.clone();
    }
}

fn retained_title(task: u64, project: u32, result: &store::Answer) -> Option<&[u8]> {
    let store::Answer::Rows(store::Rows::Records { records, more: false }) = result else { return None };
    let [Record::Tasks(tasks::Stored::Summary(row))] = &**records else { return None };
    if row.number != task || row.project != project {
        return None;
    }
    if let Some(name) = &row.name
        && jig_domain_contract::ops::task_name_rule(name) != Ok(None)
    {
        return None;
    }
    let (title, _) = row.title();
    if !skein_lib::bytes::is_utf8(title) {
        return None;
    }
    Some(utf8_prefix(title, TITLE_BYTES))
}

fn completed(core: &Core, range: &Range, rows: TimelineRows) -> Result<TimelinePage, Why> {
    if range.scope != (Scope::Timeline { task: rows.task }) || !visible(core, range.party, rows.project) {
        return Err(Why::Unknown);
    }
    let page = rows.page?;
    if page.events.len() > range.rows.min(32) {
        return Err(Why::Malformed);
    }
    if let Some(next) = page.next {
        if next.task != rows.task {
            return Err(Why::Malformed);
        }
        if let Some(Position::Timeline(after)) = range.after
            && after >= next
        {
            return Err(Why::Malformed);
        }
    }
    Ok(filter_page(core, range.party, page))
}

fn filter_page(core: &Core, party: u64, mut page: TimelinePage) -> TimelinePage {
    let mut visible = List::with_capacity(page.events.len());
    for mut event in page.events.into_boxed() {
        if filter_kind(core, party, &mut event.kind) {
            visible.push(event).expect("subset of the bounded page");
        }
    }
    page.events = visible;
    page
}

fn visible(core: &Core, party: u64, project: u32) -> bool {
    core.open_project(project) && core.people.role(party, project).is_some()
}

// Payload visibility is decided here, after the store has selected and charged
// the immutable facts; new private fact kinds must pass the same completion check.
fn filter_kind(core: &Core, party: u64, kind: &mut TimelineKind) -> bool {
    match kind {
        TimelineKind::Words { sender, snippet } if *sender != party => *snippet = None,
        TimelineKind::NeedAsked { scope, .. } => return scoped(core, party, scope, None),
        TimelineKind::NeedAnswered { scope, actor, .. } => return scoped(core, party, scope, Some(*actor)),
        TimelineKind::Delegated { .. }
        | TimelineKind::FirstStart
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
