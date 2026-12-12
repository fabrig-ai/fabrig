//! Task visibility for documents, copy changes and handed files
//! (temper/docs/design/domain/documents/README.md, 8; temper/docs/design/domain/copies/changes.md, 6;
//! temper/docs/design/domain/copies/files.md, 5.1).
use super::ways::copy_ways;
use super::{Decision, Domain, Env, Limits, Work, emit, forge, people};
use crate::{CopyChangesQuery, CopySince, Delivery, DocumentsRead, ForgeReadAnswer, TaskDetails};
use alloc::boxed::Box;
use jig_domain_core::{
    documents::PhaseLine,
    engine::{Event, party},
    reads::{Answer as TaskAnswer, Read as TaskRead, Reader, Why},
};
use skein_forge::api::{Answer, Error, Read, Repository};
use skein_lib::{Decimal, ReplyTo, Token, bytes};
use temper_engine_domain_views::{
    copy_changes::{Comparison, Step},
    documents::{Reading as Documents, Response, no_documents, scoped_project, summary},
    task_lineage::live_task,
};

#[derive(Debug, Hash)]
pub(crate) enum Query {
    Documents(DocumentsRead),
    CopyChanges(CopyChangesQuery),
    HandedFile { number: u64, from: u32 },
    CopyWays(copy_ways::Ask),
}

#[derive(Debug, Hash)]
pub(crate) enum Reading {
    Documents(Documents),
    CopyChanges { reply: ReplyTo, repository: Repository, comparison: Box<Comparison> },
    CopyWays(Box<copy_ways::Flight>),
}

struct Visible {
    sign_in: u64,
    scope: people::ApplicationScope,
    task: u64,
    project: u32,
    live: bool,
}

#[derive(Debug, Hash)]
pub(crate) struct Admission {
    pub(super) sign_in: u64,
    pub(super) scope: people::ApplicationScope,
    pub(super) task: u64,
    pub(super) query: Query,
}

pub(super) fn start(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    reply: ReplyTo,
    admission: Admission,
) {
    let token = reply.into_token();
    let reply = ReplyTo::new(token);
    let (sign_in, task) = (admission.sign_in, admission.task);
    if domain.task_forge_admitting.contains_key(&token) || domain.task_forge_admitting.insert(token, admission).is_err()
    {
        refuse_task(decision, env, reply, Why::Busy);
        return;
    }
    // Use the same read as task show, including for a task retained only in the store.
    domain.work.push(Work::Engine(Event::Party(party::In::Read {
        reader: Reader::Party { reply, sign_in },
        read: TaskRead::Task { task },
    })));
}

fn refuse_task(decision: &mut Decision, env: &Env<Limits>, reply: ReplyTo, why: Why) {
    emit(decision, &env.limits, Delivery::Read { reply, answer: TaskAnswer::None(why) });
}

pub(super) fn admitted(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    reply: ReplyTo,
    admission: Admission,
    answer: TaskAnswer,
) {
    let project = match scoped_project(&answer, admission.scope) {
        Ok(project) => project,
        Err(why) => return refuse_task(decision, env, reply, why),
    };
    let live = match live_task(&answer) {
        Some(task) => task.chip.phase != PhaseLine::Ended,
        None => false,
    };
    let visible = Visible { sign_in: admission.sign_in, scope: admission.scope, task: admission.task, project, live };
    match admission.query {
        Query::Documents(query) => documents(domain, env, decision, reply, visible, query),
        Query::CopyChanges(query) => copy_changes(domain, env, decision, reply, visible, query),
        Query::HandedFile { number, from } => {
            let read = super::handed_file::Flight { to: reply.into_token(), task: visible.task, number, from };
            super::handed_file::start(domain, env, decision, read);
        }
        Query::CopyWays(ask) => copy_ways::read_visible(domain, env, decision, reply, ask, live),
    }
}

fn documents(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    reply: ReplyTo,
    visible: Visible,
    query: DocumentsRead,
) {
    let task = visible.task;
    let row = domain.forge.documents(task);
    if let DocumentsRead::TaskDetails = query {
        let documents = match row {
            Some(row) => Some(summary(row)),
            None => None,
        };
        let party = match super::page_reads::frame(domain, env, decision, visible.sign_in) {
            Ok(frame) => Some(frame.party),
            Err(_) => None,
        };
        let to = super::copy_read::Destination::Details {
            reply: reply.into_token(),
            details: Box::new(TaskDetails { copy: None, documents }),
        };
        super::copy_read::start(domain, env, decision, party, visible.scope, task, to);
        return;
    }
    let Some(row) = row else { return deliver_response(decision, env, reply, no_documents(task, &query)) };
    // Before the first save the chat's ref pins this head, afterward the
    // work's ref pins it. The forge reads files and history by commit either way.
    let Some(head) = row.head else {
        return deliver_response(decision, env, reply, no_documents(task, &query));
    };
    let repository = row.repository;
    let reading = match Documents::start(reply, task, repository, head, query) {
        Ok(reading) => Reading::Documents(reading),
        Err((reply, response)) => return deliver_response(decision, env, reply, response),
    };
    match domain.forge.repository(repository) {
        Some(adopted) if adopted.project == visible.project && adopted.kinds.read => {
            advance(domain, env, decision, reading, false);
        }
        Some(_) => failed(domain, env, decision, reading, Error::Forbidden),
        None => failed(domain, env, decision, reading, Error::Missing),
    }
}

fn copy_changes(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    reply: ReplyTo,
    visible: Visible,
    query: CopyChangesQuery,
) {
    let task = visible.task;
    let copy = if visible.live { domain.forge.copy(task) } else { None };
    let Some(copy) = copy else {
        let words = bytes::concat(&[b"task ", Decimal::of(task).as_bytes(), b" holds no copy"]);
        return deliver(decision, env, reply, ForgeReadAnswer::CopyChanges(Err(words)));
    };
    let from = match query.since {
        CopySince::Base => copy.base,
        CopySince::Turn => {
            let Some(from) = copy.last_turn_start() else {
                let words = bytes::concat(&[b"task ", Decimal::of(task).as_bytes(), b"'s last turn is not known yet"]);
                return deliver(decision, env, reply, ForgeReadAnswer::CopyChanges(Err(words)));
            };
            from
        }
    };
    let repository = match domain.forge.repository_tag(visible.project, copy.repository) {
        Some(repository) if repository.kinds.read => Ok(repository.provider),
        Some(_) => Err(Error::Forbidden),
        None => Err(Error::Missing),
    };
    let repository = match repository {
        Ok(repository) => repository,
        Err(error) => return copy_changes_failed(decision, env, reply, error),
    };
    let to = copy.copy_head;
    let comparison = if let Some(walked) = domain.copy_walks.get((repository, from, to)) {
        Comparison::from_walked(from, to, query, walked)
    } else {
        Comparison::start(from, to, query)
    };
    let comparison = Box::new(comparison);
    advance(domain, env, decision, Reading::CopyChanges { reply, comparison, repository }, false);
}

fn deliver(decision: &mut Decision, env: &Env<Limits>, reply: ReplyTo, answer: ForgeReadAnswer) {
    emit(decision, &env.limits, Delivery::ForgeRead { reply, answer });
}

fn advance(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, reading: Reading, continuing: bool) {
    let budget = env.limits.forge.client.answer_bytes;
    match reading {
        Reading::Documents(reading) => {
            let repository = reading.repository();
            let read = reading.next(budget);
            issue(domain, env, decision, Reading::Documents(reading), repository, read);
        }
        Reading::CopyChanges { reply, repository, mut comparison } => {
            let step = comparison.next(budget);
            if let Some(walked) = comparison.take_walked() {
                let (from, to) = comparison.span();
                drop(domain.copy_walks.insert((repository, from, to), walked));
            }
            match step {
                Step::Read(read) => {
                    if !continuing && !domain.forge.can_start_copy_read(env.now) {
                        return refuse_task(decision, env, reply, Why::Busy);
                    }
                    let reading = Reading::CopyChanges { reply, repository, comparison };
                    if continuing {
                        if let Some(owner) = register(domain, env, decision, reading) {
                            domain.forge.continue_copy_read(owner, repository, read);
                        }
                    } else {
                        issue(domain, env, decision, reading, repository, read);
                    }
                }
                Step::Done(changes) => deliver(decision, env, reply, ForgeReadAnswer::CopyChanges(Ok(changes))),
            }
        }
        Reading::CopyWays(flight) => copy_ways::advance(domain, env, decision, *flight),
    }
}

pub(super) fn issue(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    reading: Reading,
    repository: Repository,
    read: Read,
) {
    if let Some(owner) = register(domain, env, decision, reading) {
        domain.work.push(Work::Forge(forge::Event::Client(skein_forge_client::Event::Read {
            owner,
            repository,
            read,
        })));
    }
}

fn register(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, reading: Reading) -> Option<Token> {
    if domain.task_forge_reading.len() == domain.task_forge_reading.capacity() {
        failed(domain, env, decision, reading, Error::Busy);
        return None;
    }
    let Some(serial) = domain.next_effect_owner.checked_add(1) else {
        failed(domain, env, decision, reading, Error::Busy);
        return None;
    };
    let Some(owner) = forge::root_read(serial) else {
        failed(domain, env, decision, reading, Error::Busy);
        return None;
    };
    domain.next_effect_owner = serial;
    assert!(domain.task_forge_reading.insert(owner, reading).is_ok(), "room for a fresh read");
    Some(owner)
}

pub(super) fn answered(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    reading: Reading,
    answer: Result<Answer, Error>,
) {
    match reading {
        Reading::CopyWays(flight) => copy_ways::answered(domain, env, decision, *flight, answer),
        Reading::Documents(mut documents) => {
            let response = match answer {
                Ok(answer) => documents.accept(&domain.forge, answer),
                Err(error) => Err(error),
            };
            match response {
                Ok(None) => advance(domain, env, decision, Reading::Documents(documents), true),
                Ok(Some(response)) => deliver_response(decision, env, documents.reply(), response),
                Err(error) => failed(domain, env, decision, Reading::Documents(documents), error),
            }
        }
        Reading::CopyChanges { reply, repository, mut comparison } => {
            let accepted = match answer {
                Ok(answer) => comparison.accept(answer),
                Err(error) => Err(error),
            };
            match accepted {
                Ok(()) => advance(domain, env, decision, Reading::CopyChanges { reply, repository, comparison }, true),
                Err(error) => copy_changes_failed(decision, env, reply, error),
            }
        }
    }
}

fn failed(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, reading: Reading, error: Error) {
    match reading {
        Reading::Documents(reading) => {
            let response = reading.failed(&domain.forge, error);
            deliver_response(decision, env, reading.reply(), response);
        }
        Reading::CopyChanges { reply, .. } => copy_changes_failed(decision, env, reply, error),
        Reading::CopyWays(flight) => copy_ways::read_failed(domain, env, decision, &flight, error),
    }
}

fn copy_changes_failed(decision: &mut Decision, env: &Env<Limits>, reply: ReplyTo, error: Error) {
    if error == Error::Busy {
        refuse_task(decision, env, reply, Why::Busy);
    } else {
        deliver(decision, env, reply, ForgeReadAnswer::CopyChanges(Err(forge::forge_error_words(error))));
    }
}

fn deliver_response(decision: &mut Decision, env: &Env<Limits>, reply: ReplyTo, response: Response) {
    let answer = match response {
        Response::Show(result) => ForgeReadAnswer::DocumentsShow(result),
        Response::Versions(result) => ForgeReadAnswer::DocumentsVersions(result),
    };
    deliver(decision, env, reply, answer);
}
