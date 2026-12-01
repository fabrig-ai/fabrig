//! Complete decided documents and mark changed row facts (temper/docs/design/client/forge/records.md, 6).
use crate::{Decision, Domain, Limits};
use alloc::boxed::Box;
use jig_domain_contract::{Up, requests};
use jig_domain_core as core;
use jig_domain_core_vocabulary::tasks;
use skein_lib::{Env, List, Queue, Set, Token};
use temper_engine_domain_forge as forge;
use temper_engine_domain_views::decided as view;

#[derive(Debug, Hash)]
pub(crate) struct Pending {
    party: u64,
    watcher: Token,
    connector: u16,
    subject: Token,
    view: forge::DecisionsView,
    next: u32,
    field: Field,
}

#[derive(Clone, Copy, Debug, Hash)]
enum Field {
    Facts,
    GoalTitle,
}

#[expect(clippy::too_many_arguments, reason = "the watch's identity accompanies its party read")]
pub(crate) fn start(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    party: u64,
    watcher: Token,
    connector: u16,
    subject: Token,
    view: forge::DecisionsView,
) {
    issue(domain, env, decision, Pending { party, watcher, connector, subject, view, next: 0, field: Field::Facts });
}

fn issue(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, mut pending: Pending) {
    if let Some(task) = next_read(&mut pending)
        && domain.decided_reads.len() < domain.decided_reads.capacity()
    {
        let token = domain.fresh_part();
        let reader = core::reads::Reader::Application { reply: skein_lib::ReplyTo::new(token), party: pending.party };
        let read = core::reads::Read::Task { task };
        domain.decided_reads.insert(token, pending).expect("bounded Decided reads");
        domain
            .work
            .push(crate::boundary::Work::Engine(core::Event::Party(core::engine::party::In::Read { reader, read })));
    } else {
        crate::route::panels::completed(
            domain,
            env,
            decision,
            pending.watcher,
            pending.connector,
            pending.subject,
            Ok(forge::Document::Decisions(pending.view)),
        );
    }
}

/// One party read at a time for the document. The title join can reuse deciding-task
/// facts already read for this document, or a previous row's read of the same goal.
fn next_read(pending: &mut Pending) -> Option<u64> {
    loop {
        let index = skein_lib::usize_of(pending.next);
        let Some(row) = pending.view.rows.get(index) else {
            match pending.field {
                Field::Facts => {
                    pending.field = Field::GoalTitle;
                    pending.next = 0;
                    continue;
                }
                Field::GoalTitle => return None,
            }
        };
        match pending.field {
            Field::Facts => {
                let mut loaded = None;
                for prior in pending.view.rows.iter().take(index) {
                    if prior.task == row.task {
                        loaded = Some(prior.facts.clone());
                        break;
                    }
                }
                let Some(facts) = loaded else { return Some(row.task) };
                pending.view.rows.get_mut(index).expect("the current row").facts = facts;
            }
            Field::GoalTitle => {
                if let Some(goal) = row.goal {
                    let mut loaded = None;
                    for named in &pending.view.rows {
                        if named.task == goal {
                            loaded = Some(match &named.facts {
                                Some(facts) => Some(facts.title.clone()),
                                None => None,
                            });
                            break;
                        }
                    }
                    if loaded.is_none() {
                        for prior in pending.view.rows.iter().take(index) {
                            if prior.goal == Some(goal) {
                                loaded = Some(prior.goal_title.clone());
                                break;
                            }
                        }
                    }
                    let Some(title) = loaded else { return Some(goal) };
                    pending.view.rows.get_mut(index).expect("the current row").goal_title = title;
                }
            }
        }
        pending.next = pending.next.checked_add(1).expect("bounded Decided rows");
    }
}

pub(crate) fn answered(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    mut pending: Pending,
    answer: core::reads::Answer,
    facts: Option<Box<core::reads::ApplicationFacts>>,
) {
    let project = pending.view.project;
    let row = pending.view.rows.get_mut(skein_lib::usize_of(pending.next)).expect("the read names a row");
    let (task, supplement) = match pending.field {
        Field::Facts => (row.task, facts.as_deref()),
        Field::GoalTitle => (row.goal.expect("a title read names a goal"), None),
    };
    let mut joined = view::take(project, task, answer, supplement);
    let mut arrived = false;
    if let Some(facts) = &mut joined
        && facts.ended.is_some()
    {
        let key = (pending.party, task);
        if let Some(title) = domain.page_tasks.decided.get(key) {
            facts.title.clone_from(title);
        } else {
            drop(domain.page_tasks.decided.insert(key, facts.title.clone()));
            arrived = true;
        }
    }
    match pending.field {
        Field::Facts => row.facts = joined,
        Field::GoalTitle => {
            if let Some(facts) = joined {
                row.goal_title = Some(facts.title);
            }
        }
    }
    // Mark when a goal's ended title first enters the cache, even when it
    // arrived as a deciding task's facts. Remaking the watch must not remark it.
    if arrived {
        for row in &pending.view.rows {
            if row.goal == Some(task) {
                mark(domain, pending.subject);
                break;
            }
        }
    }
    pending.next = pending.next.checked_add(1).expect("bounded Decided rows");
    issue(domain, env, decision, pending);
}

/// The history save identifies amendments; the live save names their project and executor.
pub(crate) fn amended(outputs: &Queue<core::Request>) -> Set<u64> {
    let mut amended = Set::with_capacity(outputs.len());
    for output in outputs {
        if let core::Request::Write(core::Write::Save(core::Record::Tasks(tasks::Stored::History(change)))) = output
            && change.change == tasks::Change::Amended
        {
            amended.insert(change.task).expect("at most one task named per output");
        }
    }
    amended
}

pub(crate) fn saved(domain: &mut Domain, record: &core::Record, amended: &Set<u64>) {
    let row = if let core::Record::Tasks(tasks::Stored::Ended(row)) = record {
        row
    } else if let core::Record::Tasks(tasks::Stored::Live(row)) = record
        && amended.contains(&row.number)
    {
        row
    } else {
        return;
    };
    // A milestone's decisions may name any of its descendants, even ended ones.
    let task = if tasks::gathering::executor(row.executor) { None } else { Some(row.number) };
    if !domain.forge.has_decided_for(row.project, task) {
        return;
    }
    mark(domain, Token::new(forge::decided_subject(row.project)));
}

fn mark(domain: &mut Domain, subject: Token) {
    let mut subjects = List::with_capacity(1);
    subjects.push(subject).expect("one project's decided subject");
    crate::route::forge_up(domain, Up::Requests(requests::Up::Marked { subjects }));
}
