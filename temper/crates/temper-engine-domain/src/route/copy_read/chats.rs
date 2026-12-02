//! One reader's live copies and their work (temper/docs/design/domain/copies/following.md, 7).
use super::{
    Answer, Decision, Destination, Domain, End, Env, Limits, List, Map, Queue, Stage, Token, copy, forge, people,
};
use alloc::boxed::Box;
use core::cmp::Reverse;
use jig_domain_core::documents;
use jig_domain_core::reads::Why;
use skein_lib::{ReplyTo, Wall};

#[derive(Debug, Hash)]
pub(in crate::route) enum To {
    Read(ReplyTo),
    Watch { watcher: Token, connector: u16, subject: Token },
}

#[derive(Debug, Hash)]
pub(super) struct Selecting {
    pub(super) to: To,
    project: Option<u32>,
    frame: Box<documents::Frame>,
    wanted: Queue<u64>,
    selection: Selection,
}

#[derive(Debug, Hash)]
struct Selection {
    rows: Map<(Reverse<Wall>, u64), Candidate>,
    cut: bool,
}

#[derive(Debug, Hash)]
pub(in crate::route) struct Candidate {
    chat: u64,
    project: u32,
    title: Box<[u8]>,
    last_activity: Wall,
}

#[derive(Debug, Hash)]
pub(in crate::route) struct Join {
    to: To,
    wanted: Map<(Reverse<Wall>, u64), Candidate>,
    rows: List<forge::ChatRow>,
    cut: bool,
}

pub(in crate::route) fn start(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    frame: documents::Frame,
    project: Option<u32>,
    to: To,
) {
    use crate::route::kinds::member;
    if let Some(project) = project
        && !member(domain, env, decision, &frame, project)
    {
        return complete(domain, env, decision, to, Err(End::NotAllowed));
    }
    let mut wanted = Queue::uncapped();
    for task in domain.forge.copy_tasks() {
        if let Some(context) = domain.forge.holding_context(task)
            && (super::context_person(context) != Some(frame.party)
                || if let Some(project) = project { project != context.project } else { false })
        {
            continue;
        }
        wanted.push(task);
    }
    let page = Box::new(Selecting { to, project, frame: Box::new(frame), wanted, selection: Selection::new() });
    next_candidate(domain, env, decision, page);
}

fn next_candidate(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, mut page: Box<Selecting>) {
    let party = page.frame.party;
    if let Some(task) = page.wanted.pop() {
        return super::issue(domain, env, decision, party, Stage::ChatCandidate { page, task });
    }
    let Selection { rows, cut } = page.selection;
    let join = Box::new(Join { to: page.to, rows: List::with_capacity(rows.len()), wanted: rows, cut });
    next_join(domain, env, decision, party, join);
}

pub(super) fn candidate(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    mut page: Box<Selecting>,
    task: u64,
    answer: &Answer,
) {
    if let Some(row) = super::live(answer)
        && owned(domain, row, page.frame.party)
        && match page.project {
            Some(project) => project == row.project,
            None => crate::route::kinds::member(domain, env, decision, &page.frame, row.project),
        }
    {
        page.selection.keep(Candidate {
            chat: task,
            project: row.project,
            title: copy::title(&row.chip.title.bytes),
            last_activity: row.last_activity,
        });
    }
    next_candidate(domain, env, decision, page);
}

pub(super) fn owned(domain: &Domain, row: &documents::Task, party: u64) -> bool {
    let task = row.chip.number;
    domain.forge.copy(task).is_some()
        && super::document_person(row) == Some(party)
        && if let Some(context) = domain.forge.holding_context(task) {
            super::context_person(context) == Some(party)
        } else if let Some(hold) = &row.hold {
            !is_held_closing(&hold.before)
        } else {
            true
        }
}

#[expect(clippy::match_like_matches_macro, reason = "step code matches phases without the macro")]
fn is_held_closing(phase: &documents::PriorPhase) -> bool {
    if let documents::PriorPhase::Closing(_) = phase { true } else { false }
}

impl Selection {
    fn new() -> Self {
        Self { rows: Map::with_capacity(forge::CHAT_ROWS), cut: false }
    }

    fn keep(&mut self, row: Candidate) {
        let key = (Reverse(row.last_activity), row.chat);
        if self.rows.len() == forge::CHAT_ROWS {
            self.cut = true;
            let (&oldest, _) = self.rows.last().expect("full chats selection");
            if key >= oldest {
                return;
            }
            self.rows.remove(&oldest).expect("replace the oldest chat");
        }
        assert!(self.rows.insert(key, row).expect("bounded chats selection").is_none(), "one row per chat");
    }
}

fn next_join(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, party: u64, mut page: Box<Join>) {
    if let Some((&first, _)) = page.wanted.first() {
        let row = page.wanted.remove(&first).expect("next selected chat");
        let task = row.chat;
        let scope = people::ApplicationScope::Project(row.project);
        let to = Destination::ChatRow { page, row, party };
        return super::issue(domain, env, decision, party, Stage::Holder { to, scope, task });
    }
    let chats = forge::Chats { rows: page.rows.into_boxed(), cut: page.cut };
    complete(domain, env, decision, page.to, Ok(chats));
}

pub(super) fn joined(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    party: u64,
    mut page: Box<Join>,
    row: Candidate,
    result: Result<Option<Box<forge::CopyView>>, End>,
) {
    match result {
        Ok(Some(view)) if view.state != forge::CopyState::Closed => {
            let (started, cut) = newest_work(view.started);
            page.rows
                .push(forge::ChatRow {
                    chat: row.chat,
                    project: row.project,
                    title: row.title,
                    last_activity: row.last_activity,
                    state: view.state,
                    change: view.change,
                    started,
                    cut,
                })
                .expect("one row per selected chat");
        }
        Ok(_) | Err(End::NotAllowed) => {}
        Err(why) => return complete(domain, env, decision, page.to, Err(why)),
    }
    next_join(domain, env, decision, party, page);
}

fn newest_work(started: Box<[forge::CopyStartedView]>) -> (Box<[forge::CopyStartedView]>, bool) {
    let skip = started.len().saturating_sub(skein_lib::usize_of(forge::CHAT_ROOTS));
    if skip == 0 {
        return (started, false);
    }
    let mut kept = List::with_capacity(forge::CHAT_ROOTS);
    for work in started.into_iter().skip(skip) {
        kept.push(work).expect("tail of the copy work list");
    }
    (kept.into_boxed(), true)
}

pub(super) fn complete(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    to: To,
    result: Result<forge::Chats, End>,
) {
    use super::{Delivery, emit};
    match to {
        To::Read(reply) => {
            let delivery = match result {
                Ok(chats) => Delivery::ForgeRead { reply, answer: crate::ForgeReadAnswer::Chats(chats) },
                Err(_) => Delivery::Read { reply, answer: Answer::None(Why::Unknown) },
            };
            emit(decision, &env.limits, delivery);
        }
        To::Watch { watcher, connector, subject } => {
            let result = match result {
                Ok(chats) => Ok(forge::Document::Chats(chats)),
                Err(why) => Err(why),
            };
            crate::route::panels::completed(domain, env, decision, watcher, connector, subject, result);
        }
    }
}

#[cfg(test)]
mod tests;
