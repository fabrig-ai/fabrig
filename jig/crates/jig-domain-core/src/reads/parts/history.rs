//! A row's ended direct delegates are joined through the bounded owner read lane.
//! Each continuation borrows its parent's slot but has a fresh store reply name.

use super::{EndedGroup, Making, Range, Scope, TaskPage, delegate_lines, facts, origin::Source, store};
use crate::{
    Core, Limits, Output, documents,
    reads::{Destination, Position, rows},
};
use alloc::boxed::Box;
use skein_lib::{Env, Map, Queue, Token};

#[derive(Hash, Debug)]
pub(super) struct Pending {
    index: u32,
    pub(super) range: Option<Box<Range>>,
    ended_lines: delegate_lines::Ended,
    pub(super) unread_origins: Map<u64, Source>,
    pub(super) origin: Option<Source>,
    origins_read: Map<(u64, u32), Option<Box<[u8]>>>,
}

impl Pending {
    pub(super) fn new() -> Self {
        Self {
            index: 0,
            range: None,
            ended_lines: delegate_lines::Ended::new(),
            unread_origins: Map::uncapped(),
            origin: None,
            origins_read: Map::uncapped(),
        }
    }
}

fn row(page: &TaskPage, index: u32) -> &documents::TaskLine {
    if let Some(row) = page.live.get(index) {
        return row;
    }
    let EndedGroup::Rows { rows, .. } = &page.ended else { unreachable!("ended part row") };
    rows.get(index.checked_sub(page.live.len()).expect("ended index")).expect("one fact per row")
}

fn keep(core: &mut Core, name: Token, making: Making) {
    core.loads.read_mut(name).expect("part read").parts = Some(making);
}

fn finish_row(core: &Core, env: &Env<Limits>, party: u64, making: &mut Making) {
    let facts = making.facts.get_mut(making.history.index).expect("part row");
    if !making.waiting.is_empty() && jig_domain_tasks::gathering::executor(facts.executor) {
        let ended = core::mem::replace(&mut making.history.ended_lines, delegate_lines::Ended::new());
        ended.finish(core, &env.limits, party, facts);
    }
    making.history.index = making.history.index.checked_add(1).expect("bounded part rows");
}

pub(super) fn advance(
    core: &mut Core,
    env: &Env<Limits>,
    name: Token,
    mut making: Making,
    after: Option<Position>,
) -> Queue<Output> {
    let pending = core.loads.read(name).expect("part read");
    let allowed = match &pending.destination {
        Destination::Watch(watcher) => {
            core.people.person(pending.sign_in, env.now, env.wall) == Some(pending.party)
                && crate::routing::view::marks::watch_visibility(core, *watcher).is_none()
        }
        Destination::Read(reply) => reply.refusal(core, env, pending.sign_in, pending.party).is_none(),
        Destination::Person { key, project, .. } => super::super::person::valid(core, *key, *project, pending.party),
        Destination::Output { .. }
        | Destination::RevisionMetadata { .. }
        | Destination::ProjectProposal { .. }
        | Destination::Erase
        | Destination::Restore
        | Destination::Settings { .. }
        | Destination::Proposal { .. }
        | Destination::RunTask { .. }
        | Destination::Done => unreachable!("part reader"),
    };
    let party = pending.party;
    if !allowed || !rows::scope_allowed(core, party, &pending.range.scope) {
        keep(core, name, making);
        return super::finish(core, env, name);
    }
    let page = pending.tasks.as_ref().expect("part rows");
    while let Some(facts) = making.facts.get_mut(making.history.index) {
        let line = row(page, making.history.index);
        if let Some(origin) = making.history.unread_origins.remove(&line.chip.number) {
            if let Some(name) = making.history.origins_read.get(&(origin.task, origin.project)) {
                if let Some(name) = name {
                    facts.work_origin_title = Some(name.clone());
                }
            } else {
                making.history.origin = Some(origin);
                keep(core, name, making);
                let mut out = Queue::uncapped();
                out.push(crate::loads::held(core.loads.continue_read(name), origin.range()));
                return out;
            }
        }
        if facts.delegates_cut
            && (facts.ended.done != 0 || facts.ended.failed != 0 || facts.ended.cancelled.unwrap_or(0) != 0)
        {
            let range = Range {
                party,
                scope: Scope::EndedDelegates { task: line.chip.number },
                after,
                backwards: false,
                rows: env.limits.documents.rows,
                bytes: env.limits.load_bytes,
            };
            making.history.range = Some(Box::new(range.clone()));
            keep(core, name, making);
            let mut out = Queue::uncapped();
            out.push(crate::loads::read(core.loads.continue_read(name), range));
            return out;
        }
        finish_row(core, env, party, &mut making);
    }
    if making.waiting.is_empty() {
        keep(core, name, making);
        return super::finish(core, env, name);
    }
    let out = super::emit(core, name, &mut making);
    keep(core, name, making);
    out
}

pub(super) fn loaded(core: &mut Core, env: &Env<Limits>, name: Token, result: store::Answer) -> Queue<Output> {
    let pending = core.loads.read_mut(name).expect("part read");
    let page = pending.tasks.as_ref().expect("part rows");
    let mut making = pending.parts.take().expect("making parts");
    if let Some(origin) = making.history.origin.take() {
        let source_name = origin.retained_name(result);
        if let Some(source_name) = &source_name {
            making.facts.get_mut(making.history.index).expect("origin row").work_origin_title =
                Some(source_name.clone());
        }
        let _previous = making
            .history
            .origins_read
            .insert((origin.task, origin.project), source_name)
            .expect("one answer per origin");
        return advance(core, env, name, making, None);
    }
    let range = making.history.range.take().expect("awaited history");
    let project = row(page, making.history.index).project;
    let party = pending.party;
    let facts = making.facts.get_mut(making.history.index).expect("history row");
    let candidates = if !making.waiting.is_empty() && jig_domain_tasks::gathering::executor(facts.executor) {
        Some(&mut making.history.ended_lines)
    } else {
        None
    };
    if let store::Answer::Rows(store::Rows::Read { rows: raw, next: cursor }) = result
        && rows::validate_rows(&env.limits, &range, &raw, cursor.as_ref()).is_ok()
        && facts::ended_delegates(core, &env.limits, party, project, facts, &raw, candidates)
    {
        if let Some(after) = cursor {
            // An empty page that makes no progress is an incomplete history.
            if range.after.as_ref() != Some(&after) {
                return advance(core, env, name, making, Some(after));
            }
        } else {
            facts.delegates_cut = false;
        }
    }
    facts::order_delegates(&mut facts.delegates);
    finish_row(core, env, party, &mut making);
    advance(core, env, name, making, None)
}
