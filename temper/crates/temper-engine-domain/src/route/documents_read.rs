//! Task visibility and pinned forge reads of documents and copy changes
//! (temper/docs/design/domain/documents/README.md, 8; temper/docs/design/domain/copies/changes.md, 6).
use super::{Decision, Domain, Env, Limits, Work, emit, forge, people};
use crate::{CopyChangesQuery, CopySince, Delivery, DocumentsRead, ForgeReadAnswer, TaskDetails};
use alloc::boxed::Box;
use jig_domain_core::{
    documents::{Document, PhaseLine},
    engine::{Event, party},
    reads::{Answer as TaskAnswer, EndedValue, Read as TaskRead, Reader, Why},
};
use skein_forge::api::{Answer, Error, Read, Repository};
use skein_lib::{Decimal, ReplyTo, bytes};
use temper_engine_domain_views::{
    copy_changes::{Comparison, Step},
    documents::{Reading as Documents, Response, summary},
};

#[derive(Debug, Hash)]
pub(crate) enum Query {
    Documents(DocumentsRead),
    CopyChanges(CopyChangesQuery),
}

#[derive(Debug, Hash)]
pub(crate) enum Reading {
    Documents(Documents),
    CopyChanges { reply: ReplyTo, repository: Repository, comparison: Box<Comparison> },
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
    let (project, live) = if let TaskAnswer::Document(document) = &answer
        && let Document::Task(task) = document.as_ref()
    {
        (task.project, task.chip.phase != PhaseLine::Ended)
    } else if let TaskAnswer::Ended(ended) = &answer
        && let EndedValue::Task { document, .. } = &ended.value
    {
        (document.project, false)
    } else {
        let why = if let TaskAnswer::None(why) = answer { why } else { Why::Unknown };
        return refuse_task(decision, env, reply, why);
    };
    match admission.scope {
        people::ApplicationScope::Deployment => {}
        people::ApplicationScope::Project(scoped) if project == scoped => {}
        people::ApplicationScope::Own | people::ApplicationScope::Project(_) => {
            return refuse_task(decision, env, reply, Why::Unknown);
        }
    }
    let visible = Visible { sign_in: admission.sign_in, scope: admission.scope, task: admission.task, project, live };
    match admission.query {
        Query::Documents(query) => documents(domain, env, decision, reply, visible, query),
        Query::CopyChanges(query) => copy_changes(domain, env, decision, reply, visible, query),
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
    let Some(row) = row else { return no_documents(decision, env, reply, task, &query) };
    // Before the first save the chat's ref pins this head, afterward the
    // work's ref pins it. The forge reads files and history by commit either way.
    let Some(head) = row.head else { return no_documents(decision, env, reply, task, &query) };
    let repository = row.repository;
    let reading = match Documents::start(reply, task, repository, head, query) {
        Ok(reading) => Reading::Documents(reading),
        Err((reply, response)) => return deliver_response(decision, env, reply, response),
    };
    match domain.forge.repository(repository) {
        Some(adopted) if adopted.project == visible.project && adopted.kinds.read => {
            advance(domain, env, decision, reading);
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
    let comparison = Box::new(Comparison::start(from, copy.copy_head, query));
    advance(domain, env, decision, Reading::CopyChanges { reply, comparison, repository });
}

fn no_documents(decision: &mut Decision, env: &Env<Limits>, reply: ReplyTo, task: u64, query: &DocumentsRead) {
    let words = bytes::concat(&[b"task ", Decimal::of(task).as_bytes(), b" has no documents"]);
    let answer = match query {
        DocumentsRead::Show { .. } => ForgeReadAnswer::DocumentsShow(Err(words)),
        DocumentsRead::Versions { .. } => ForgeReadAnswer::DocumentsVersions(Err(words)),
        DocumentsRead::TaskDetails => unreachable!("task details hold optional documents"),
    };
    deliver(decision, env, reply, answer);
}

fn deliver(decision: &mut Decision, env: &Env<Limits>, reply: ReplyTo, answer: ForgeReadAnswer) {
    emit(decision, &env.limits, Delivery::ForgeRead { reply, answer });
}

fn advance(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, reading: Reading) {
    let budget = env.limits.forge.client.answer_bytes;
    match reading {
        Reading::Documents(reading) => {
            let repository = reading.repository();
            let read = reading.next(budget);
            issue(domain, env, decision, Reading::Documents(reading), repository, read);
        }
        Reading::CopyChanges { reply, repository, mut comparison } => match comparison.next(budget) {
            Step::Read(read) => {
                let reading = Reading::CopyChanges { reply, repository, comparison };
                issue(domain, env, decision, reading, repository, read);
            }
            Step::Done(changes) => deliver(decision, env, reply, ForgeReadAnswer::CopyChanges(Ok(changes))),
        },
    }
}

fn issue(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    reading: Reading,
    repository: Repository,
    read: Read,
) {
    if domain.task_forge_reading.len() == domain.task_forge_reading.capacity() {
        return failed(domain, env, decision, reading, Error::Busy);
    }
    let Some(serial) = domain.next_effect_owner.checked_add(1) else {
        return failed(domain, env, decision, reading, Error::Busy);
    };
    let Some(owner) = forge::root_read(serial) else { return failed(domain, env, decision, reading, Error::Busy) };
    domain.next_effect_owner = serial;
    assert!(domain.task_forge_reading.insert(owner, reading).is_ok(), "room for a fresh read");
    domain.work.push(Work::Forge(forge::Event::Client(skein_forge_client::Event::Read { owner, repository, read })));
}

pub(super) fn answered(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    reading: Reading,
    answer: Result<Answer, Error>,
) {
    let answer = match answer {
        Ok(answer) => answer,
        Err(error) => return failed(domain, env, decision, reading, error),
    };
    match reading {
        Reading::Documents(mut documents) => match documents.accept(&domain.forge, answer) {
            Ok(None) => advance(domain, env, decision, Reading::Documents(documents)),
            Ok(Some(response)) => deliver_response(decision, env, documents.reply(), response),
            Err(error) => failed(domain, env, decision, Reading::Documents(documents), error),
        },
        Reading::CopyChanges { reply, repository, mut comparison } => match comparison.accept(answer) {
            Ok(()) => advance(domain, env, decision, Reading::CopyChanges { reply, repository, comparison }),
            Err(error) => copy_changes_failed(decision, env, reply, error),
        },
    }
}

fn failed(domain: &Domain, env: &Env<Limits>, decision: &mut Decision, reading: Reading, error: Error) {
    match reading {
        Reading::Documents(reading) => {
            let response = reading.failed(&domain.forge, error);
            deliver_response(decision, env, reading.reply(), response);
        }
        Reading::CopyChanges { reply, .. } => copy_changes_failed(decision, env, reply, error),
    }
}

fn copy_changes_failed(decision: &mut Decision, env: &Env<Limits>, reply: ReplyTo, error: Error) {
    deliver(decision, env, reply, ForgeReadAnswer::CopyChanges(Err(forge::forge_error_words(error))));
}

fn deliver_response(decision: &mut Decision, env: &Env<Limits>, reply: ReplyTo, response: Response) {
    let answer = match response {
        Response::Show(result) => ForgeReadAnswer::DocumentsShow(result),
        Response::Versions(result) => ForgeReadAnswer::DocumentsVersions(result),
    };
    deliver(decision, env, reply, answer);
}
