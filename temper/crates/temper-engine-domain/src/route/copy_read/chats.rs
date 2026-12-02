//! One reader's live copies and their work (temper/docs/design/domain/copies/following.md, 7).
use super::{
    Answer, Decision, Destination, Domain, End, Env, Limits, List, Queue, Stage, Token, forge, live_task, people,
};
use alloc::boxed::Box;
use jig_domain_core::documents;
use jig_domain_core::reads::Why;
use skein_lib::ReplyTo;
use temper_engine_domain_views::copy::chats::{Candidate, Selection, candidates, owned};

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
pub(in crate::route) struct Join {
    to: To,
    wanted: Selection,
    rows: List<forge::ChatRow>,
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
    let wanted = candidates(&domain.forge, frame.party, project);
    let page = Box::new(Selecting { to, project, frame: Box::new(frame), wanted, selection: Selection::bounded() });
    next_candidate(domain, env, decision, page);
}

fn next_candidate(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, mut page: Box<Selecting>) {
    let party = page.frame.party;
    if let Some(task) = page.wanted.pop() {
        return super::issue(domain, env, decision, party, Stage::ChatCandidate { page, task });
    }
    let join =
        Box::new(Join { to: page.to, rows: List::with_capacity(page.selection.selected()), wanted: page.selection });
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
    if let Some(row) = live_task(answer)
        && owned(&domain.forge, row, page.frame.party)
        && match page.project {
            Some(project) => project == row.project,
            None => crate::route::kinds::member(domain, env, decision, &page.frame, row.project),
        }
    {
        page.selection.keep(Candidate::new(task, row));
    }
    next_candidate(domain, env, decision, page);
}

fn next_join(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, party: u64, mut page: Box<Join>) {
    if let Some(row) = page.wanted.next_candidate() {
        let task = row.chat();
        let scope = people::ApplicationScope::Project(row.project());
        let to = Destination::ChatRow { page, row, party };
        return super::issue(domain, env, decision, party, Stage::Holder { to, scope, task });
    }
    let chats = forge::Chats { rows: page.rows.into_boxed(), cut: page.wanted.cut() };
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
        Ok(Some(view)) => {
            if let Some(row) = row.join(*view) {
                page.rows.push(row).expect("one row per selected chat");
            }
        }
        Ok(None) | Err(End::NotAllowed) => {}
        Err(why) => return complete(domain, env, decision, page.to, Err(why)),
    }
    next_join(domain, env, decision, party, page);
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
