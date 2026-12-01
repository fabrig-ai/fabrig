//! A holder's readable copy (temper/docs/design/domain/copies/README.md, 6; offers.md, 7).
use super::{Decision, Delivery, Domain, Limits, Work, emit, forge, people};
use alloc::boxed::Box;
use jig_domain_core::{
    self as core, documents,
    reads::{Answer, ApplicationFacts, Reader},
};
use jig_domain_core_vocabulary::views::End;

use skein_lib::{Env, List, ReplyTo, Token};

use temper_engine_domain_reporting::copies;
use temper_engine_domain_views::copy::{self, Copies};

pub(super) fn chat_person(domain: &Domain, task: u64) -> Option<u64> {
    domain.engine.live_conversation_requester(task)
}

pub(super) fn scope(domain: &Domain) -> Copies<'_> {
    Copies { engine: &domain.engine, forge: &domain.forge, depth: domain.limits.tasks.depth }
}

#[derive(Debug, Hash)]
pub(super) enum Destination {
    Copy(Token),
    Details { reply: Token, details: Box<crate::TaskDetails> },
    Panel { watcher: Token, connector: u16, subject: Token },
}

#[derive(Debug, Hash)]
pub(crate) struct Pending {
    to: Destination,
    party: u64,
    scope: people::ApplicationScope,
    task: u64,
    holder: Option<Box<forge::CopyView>>,
}

pub(super) fn start(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    party: Option<u64>,
    scope: people::ApplicationScope,
    task: u64,
    to: Destination,
) {
    let Some(party) = party else { return deliver(domain, env, decision, to, Err(End::NotAllowed)) };
    issue(domain, env, decision, Pending { to, party, scope, task, holder: None });
}

fn issue(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, pending: Pending) {
    if domain.copy_reads.len() == domain.copy_reads.capacity() {
        return deliver(domain, env, decision, pending.to, Err(End::Gone));
    }
    let token = domain.fresh_part();
    let reader = Reader::Application { reply: ReplyTo::new(token), party: pending.party };
    let read = core::reads::Read::Task { task: pending.task };
    domain.copy_reads.insert(token, pending).expect("bounded copy reads");
    domain.work.push(Work::Engine(core::Event::Party(core::engine::party::In::Read { reader, read })));
}

pub(super) fn answered(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    pending: Pending,
    answer: Answer,
    facts: Option<Box<ApplicationFacts>>,
) {
    if let Some(mut view) = pending.holder {
        if let Answer::Document(document) = answer
            && let documents::Document::Task(row) = document.as_ref()
            && let people::ApplicationScope::Project(project) = pending.scope
            && row.project == project
            && let Some(ask) = copies::ask(row, hold_words(facts.as_deref()))
        {
            let mut asks = List::with_capacity(2);
            for previous in view.asks {
                asks.push(previous).expect("at most one holder ask");
            }
            asks.push(ask).expect("one linked change ask");
            view.asks = asks.into_boxed();
            if view.state != forge::CopyState::Closed {
                view.state = forge::CopyState::AsksYou;
            }
        }
        return deliver(domain, env, decision, pending.to, Ok(Some(view)));
    }
    let Answer::Document(document) = answer else {
        let why = if let Answer::None(_) = answer
            && domain.forge.copy(pending.task).is_some()
        {
            End::NotAllowed
        } else {
            End::Gone
        };
        return deliver(domain, env, decision, pending.to, Err(why));
    };
    let documents::Document::Task(row) = document.as_ref() else { unreachable!("task read returns a task") };
    match pending.scope {
        people::ApplicationScope::Project(project) if project == row.project => {}
        people::ApplicationScope::Deployment => {}
        people::ApplicationScope::Own | people::ApplicationScope::Project(_) => {
            return deliver(domain, env, decision, pending.to, Err(End::NotAllowed));
        }
    }
    let Some(ApplicationFacts::Task(facts)) = facts.as_deref() else {
        return deliver(domain, env, decision, pending.to, Err(End::Gone));
    };
    let Some(root) = facts.root else { return deliver(domain, env, decision, pending.to, Err(End::Gone)) };
    let Some((mut view, change)) = view(domain, env, row, root, facts.hold_words.as_deref()) else {
        return deliver(domain, env, decision, pending.to, Ok(None));
    };
    let task = pending.task;
    if let Some(person) = chat_person(domain, task) {
        view.attended = domain.forge.attended(person, task, env.wall);
    }
    let copy = domain.forge.copy(task).expect("the copy used for this view");
    view.started = copy::started(&scope(domain), copy, row.project, task, pending.party);
    if let Some(task) = change {
        issue(
            domain,
            env,
            decision,
            Pending { task, scope: people::ApplicationScope::Project(row.project), holder: Some(view), ..pending },
        );
    } else {
        deliver(domain, env, decision, pending.to, Ok(Some(view)));
    }
}

fn deliver(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    to: Destination,
    result: Result<Option<Box<forge::CopyView>>, End>,
) {
    match to {
        Destination::Copy(reply) => emit(
            decision,
            &env.limits,
            Delivery::ForgeRead {
                reply: ReplyTo::new(reply),
                answer: crate::ForgeReadAnswer::Copy(result.ok().flatten()),
            },
        ),
        Destination::Details { reply, mut details } => {
            details.copy = result.ok().flatten();
            emit(
                decision,
                &env.limits,
                Delivery::ForgeRead {
                    reply: ReplyTo::new(reply),
                    answer: crate::ForgeReadAnswer::TaskDetails(details),
                },
            );
        }
        Destination::Panel { watcher, connector, subject } => {
            let document = match result {
                Ok(copy) => Ok(forge::Document::Copy(copy)),
                Err(why) => Err(why),
            };
            super::panels::completed(domain, env, decision, watcher, connector, subject, document);
        }
    }
}

fn view(
    domain: &Domain,
    env: &Env<Limits>,
    holder: &documents::Task,
    root: u64,
    raw: Option<&[u8]>,
) -> Option<(Box<forge::CopyView>, Option<u64>)> {
    copies::view(&domain.forge, &domain.work_settings, &domain.models, env, holder, root, raw)
}

fn hold_words(facts: Option<&ApplicationFacts>) -> Option<&[u8]> {
    copies::hold_words(facts)
}
