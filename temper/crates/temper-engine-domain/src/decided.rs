//! Complete decided documents and mark changed row facts (temper/docs/design/client/forge/records.md, 6).
#[cfg(test)]
use crate::archive;
use crate::{Decision, Domain, Limits};
use alloc::boxed::Box;
use jig_domain_contract::{Up, requests};
use jig_domain_core as core;
use jig_domain_tasks as tasks;
use skein_lib::{Env, List, Queue, Set, Token};
use temper_engine_domain_forge as forge;
#[cfg(test)]
use temper_engine_domain_views::decided as view;

#[derive(Debug, Hash)]
pub(crate) struct Pending {
    party: u64,
    watcher: Token,
    connector: u16,
    subject: Token,
    view: forge::DecisionsView,
    next: u32,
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
    issue(domain, env, decision, Pending { party, watcher, connector, subject, view, next: 0 });
}

fn issue(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, mut pending: Pending) {
    while let Some(row) = pending.view.rows.get(skein_lib::usize_of(pending.next)) {
        let mut loaded = None;
        for prior in pending.view.rows.iter().take(skein_lib::usize_of(pending.next)) {
            if prior.task == row.task {
                loaded = Some(prior.facts.clone());
                break;
            }
        }
        let Some(facts) = loaded else { break };
        pending.view.rows.get_mut(skein_lib::usize_of(pending.next)).expect("the current row").facts = facts;
        pending.next = pending.next.checked_add(1).expect("bounded Decided rows");
    }
    let index = skein_lib::usize_of(pending.next);
    if let Some(row) = pending.view.rows.get(index)
        && domain.decided_reads.len() < domain.decided_reads.capacity()
    {
        let token = domain.fresh_part();
        let reader = core::reads::Reader::Application { reply: skein_lib::ReplyTo::new(token), party: pending.party };
        let read = core::reads::Read::Task { task: row.task };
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

pub(crate) fn answered(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    mut pending: Pending,
    answer: core::reads::Answer,
    facts: Option<Box<core::reads::ApplicationFacts>>,
) {
    let project = pending.view.project;
    if let Some(row) = pending.view.rows.get_mut(skein_lib::usize_of(pending.next)) {
        row.facts = take(project, row.task, answer, facts.as_deref());
        if let Some(facts) = &mut row.facts
            && facts.ended.is_some()
            && let Some(title) = domain.decided.authorized_title(project, row.task)
        {
            facts.title = title;
        }
    }
    pending.next = pending.next.checked_add(1).expect("bounded Decided rows");
    issue(domain, env, decision, pending);
}

#[expect(clippy::match_like_matches_macro, reason = "step code matches ended results without the macro")]
fn take(
    project: u32,
    task: u64,
    answer: core::reads::Answer,
    facts: Option<&core::reads::ApplicationFacts>,
) -> Option<forge::DecidedTask> {
    use core::{
        documents::Document,
        reads::{Answer, ApplicationFacts, EndedValue},
    };
    let (row, ended) = if let Answer::Document(document) = answer {
        let Document::Task(row) = *document else { return None };
        (row, None)
    } else if let Answer::Ended(ended) = answer {
        let EndedValue::Task { document, result } = ended.value else { return None };
        let done = if let jig_domain_contract::parts::Ending::Done(_) = result.ending { true } else { false };
        (document, Some(forge::DecidedEnd { at: ended.at?, done }))
    } else {
        return None;
    };
    if row.project != project || row.chip.number != task {
        return None;
    }
    let mut milestone = None;
    if let Some(ApplicationFacts::Task(facts)) = facts {
        for parent in &facts.requester_chain {
            if tasks::gathering::executor(parent.executor) {
                milestone = Some(forge::ChangeFrom { task: parent.number, title: title(&parent.title.bytes) });
            }
        }
    }
    Some(forge::DecidedTask { title: title(&row.chip.title.bytes), milestone, ended })
}

fn title(words: &[u8]) -> Box<[u8]> {
    skein_lib::bytes::copy_of(skein_lib::bytes::utf8_prefix(words, 256))
}

#[cfg(test)]
pub(crate) fn fill(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, view: &mut forge::DecisionsView) {
    let mut reads = view::fill(&mut domain.decided, domain.engine.core(), &crate::core_limits(&domain.limits), view);
    let subject = Token::new(forge::decided_subject(view.project));
    for _ in 0..reads.len() {
        let task = reads.pop().expect("decided task read intent");
        archive::task_facts(domain, env, decision, task, Some(subject));
    }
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
    let (row, ended) = if let core::Record::Tasks(tasks::Stored::Ended(row)) = record {
        (row, true)
    } else if let core::Record::Tasks(tasks::Stored::Live(row)) = record
        && amended.contains(&row.number)
    {
        (row, false)
    } else {
        return;
    };
    // A milestone's decisions may name any of its descendants, even ended ones.
    let task = if tasks::gathering::executor(row.executor) { None } else { Some(row.number) };
    if !domain.forge.has_decided_for(row.project, task) {
        return;
    }
    if ended {
        domain.decided.loaded(&crate::core_limits(&domain.limits), row.number, Some(row));
    }
    let mut subjects = List::with_capacity(1);
    subjects.push(Token::new(forge::decided_subject(row.project))).expect("one project's decided subject");
    crate::route::forge_up(domain, Up::Requests(requests::Up::Marked { subjects }));
}
