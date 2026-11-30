//! A row's ended direct delegates are joined through the bounded owner read lane.
//! Each continuation borrows its parent's slot but has a fresh store reply name.

use super::{EndedGroup, Making, Range, Scope, TaskPage, facts, store};
use crate::{
    Core, Limits, Output, documents,
    reads::{Destination, Position, rows},
};
use alloc::boxed::Box;
use skein_lib::{Env, Queue, Token};

#[derive(Hash, Debug)]
pub(super) struct Pending {
    index: u32,
    pub(super) range: Option<Box<Range>>,
}

impl Pending {
    pub(super) const fn new() -> Self {
        Self { index: 0, range: None }
    }
}

fn row(page: &TaskPage, index: u32) -> &documents::TaskLine {
    if let Some(row) = page.live.get(index) {
        return row;
    }
    let EndedGroup::Rows { rows, .. } = &page.ended else { unreachable!("ended part row") };
    rows.get(index.checked_sub(page.live.len()).expect("ended index")).expect("one fact per row")
}

fn next(making: &mut Making) {
    making.history.index = making.history.index.checked_add(1).expect("bounded part rows");
}

pub(super) fn advance(core: &mut Core, env: &Env<Limits>, name: Token, after: Option<Position>) -> Queue<Output> {
    let pending = core.loads.read(name).expect("part read");
    let allowed = match &pending.destination {
        Destination::Watch(watcher) => {
            core.people.person(pending.sign_in, env.now, env.wall) == Some(pending.party)
                && crate::routing::view::marks::watch_visibility(core, *watcher).is_none()
        }
        Destination::Read(reply) => reply.refusal(core, env, pending.sign_in, pending.party).is_none(),
        Destination::Person { key, project, .. } => super::super::person::valid(core, *key, *project, pending.party),
        Destination::RevisionMetadata { .. }
        | Destination::ProjectProposal { .. }
        | Destination::Erase
        | Destination::Restore
        | Destination::Settings { .. }
        | Destination::Proposal { .. }
        | Destination::RunTask { .. }
        | Destination::Done => unreachable!("part reader"),
    };
    if !allowed || !rows::scope_allowed(core, pending.party, &pending.range.scope) {
        return super::finish(core, env, name);
    }
    let pending = core.loads.read_mut(name).expect("part read");
    let making = pending.parts.as_mut().expect("making parts");
    let page = pending.tasks.as_ref().expect("part rows");
    while let Some(facts) = making.facts.get(making.history.index) {
        let line = row(page, making.history.index);
        if facts.delegates_cut
            && (facts.ended.done != 0 || facts.ended.failed != 0 || facts.ended.cancelled.unwrap_or(0) != 0)
        {
            let range = Range {
                party: pending.party,
                scope: Scope::EndedDelegates { task: line.chip.number },
                after,
                backwards: false,
                rows: env.limits.documents.rows,
                bytes: env.limits.load_bytes,
            };
            making.history.range = Some(Box::new(range.clone()));
            let mut out = Queue::uncapped();
            out.push(crate::loads::read(core.loads.continue_read(name), range));
            return out;
        }
        next(making);
    }
    if making.waiting.is_empty() { super::finish(core, env, name) } else { super::emit(core, name) }
}

pub(super) fn loaded(core: &mut Core, env: &Env<Limits>, name: Token, result: store::Answer) -> Queue<Output> {
    let pending = core.loads.read_mut(name).expect("part read");
    let page = pending.tasks.as_ref().expect("part rows");
    let making = pending.parts.as_mut().expect("making parts");
    let range = making.history.range.take().expect("awaited history");
    let line = row(page, making.history.index);
    let facts = making.facts.get_mut(making.history.index).expect("history row");
    if let store::Answer::Rows(store::Rows::Read { rows: raw, next: cursor }) = result
        && rows::validate_rows(&env.limits, &range, &raw, cursor.as_ref()).is_ok()
        && facts::ended_delegates(&env.limits, line.project, facts, &raw)
    {
        if let Some(after) = cursor {
            // An empty page that makes no progress is an incomplete history.
            if range.after.as_ref() != Some(&after) {
                return advance(core, env, name, Some(after));
            }
        } else {
            facts.delegates_cut = false;
        }
    }
    facts::order_delegates(&mut facts.delegates);
    next(making);
    advance(core, env, name, None)
}
