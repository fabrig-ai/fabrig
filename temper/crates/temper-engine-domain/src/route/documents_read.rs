//! Read a work's documents at immutable commits (temper/docs/design/domain/documents/README.md, 8).
use super::{Decision, Domain, Env, Limits, Work, emit, forge, people};
use crate::{Delivery, DocumentsRead, ForgeReadAnswer, TaskDetails};
use alloc::boxed::Box;
use jig_domain_core::{
    documents::Document,
    engine::{Event, party},
    reads::{Answer as TaskAnswer, EndedValue, Read as TaskRead, Reader, Why},
};
use skein_forge::api::{Answer, Error};
use skein_lib::{Decimal, ReplyTo, bytes};
use temper_engine_domain_views::documents::{Response, summary};

pub(crate) use temper_engine_domain_views::documents::Reading;

#[derive(Debug, Hash)]
pub(crate) struct Admission {
    pub(super) sign_in: u64,
    pub(super) scope: people::ApplicationScope,
    pub(super) task: u64,
    pub(super) query: DocumentsRead,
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
    if domain.documents_admitting.contains_key(&token) || domain.documents_admitting.insert(token, admission).is_err() {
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
    let project = if let TaskAnswer::Document(document) = &answer
        && let Document::Task(task) = document.as_ref()
    {
        task.project
    } else if let TaskAnswer::Ended(ended) = &answer
        && let EndedValue::Task { document, .. } = &ended.value
    {
        document.project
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
    let task = admission.task;
    let row = domain.forge.documents(task);
    if let DocumentsRead::TaskDetails = admission.query {
        let documents = match row {
            Some(row) => Some(summary(row)),
            None => None,
        };
        let party = match super::page_reads::frame(domain, env, decision, admission.sign_in) {
            Ok(frame) => Some(frame.party),
            Err(_) => None,
        };
        let to = super::copy_read::Destination::Details {
            reply: reply.into_token(),
            details: Box::new(TaskDetails { copy: None, documents }),
        };
        super::copy_read::start(domain, env, decision, party, admission.scope, task, to);
        return;
    }
    let Some(row) = row else { return no_documents(decision, env, reply, task, &admission.query) };
    // Before the first save the chat's ref pins this head, afterward the
    // work's ref pins it. The forge reads files and history by commit either way.
    let Some(head) = row.head else { return no_documents(decision, env, reply, task, &admission.query) };
    let repository = row.repository;
    let reading = match Reading::start(reply, task, repository, head, admission.query) {
        Ok(reading) => reading,
        Err((reply, response)) => return deliver_response(decision, env, reply, response),
    };
    match domain.forge.repository(repository) {
        Some(adopted) if adopted.project == project && adopted.kinds.read => issue(domain, env, decision, reading),
        Some(_) => failed(domain, env, decision, reading, Error::Forbidden),
        None => failed(domain, env, decision, reading, Error::Missing),
    }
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

fn issue(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, reading: Reading) {
    if domain.documents_reading.len() == domain.documents_reading.capacity() {
        return failed(domain, env, decision, reading, Error::Busy);
    }
    let Some(serial) = domain.next_effect_owner.checked_add(1) else {
        return failed(domain, env, decision, reading, Error::Busy);
    };
    let Some(owner) = forge::root_read(serial) else { return failed(domain, env, decision, reading, Error::Busy) };
    domain.next_effect_owner = serial;
    let read = reading.next(env.limits.forge.client.answer_bytes);
    let repository = reading.repository();
    assert!(domain.documents_reading.insert(owner, reading).is_ok(), "room for a fresh read");
    domain.work.push(Work::Forge(forge::Event::Client(skein_forge_client::Event::Read { owner, repository, read })));
}

pub(super) fn answered(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    mut reading: Reading,
    answer: Result<Answer, Error>,
) {
    let answer = match answer {
        Ok(answer) => answer,
        Err(error) => return failed(domain, env, decision, reading, error),
    };
    match reading.accept(&domain.forge, answer) {
        Ok(None) => issue(domain, env, decision, reading),
        Ok(Some(response)) => deliver_response(decision, env, reading.reply(), response),
        Err(error) => failed(domain, env, decision, reading, error),
    }
}

fn failed(domain: &Domain, env: &Env<Limits>, decision: &mut Decision, reading: Reading, error: Error) {
    let response = reading.failed(&domain.forge, error);
    deliver_response(decision, env, reading.reply(), response);
}

fn deliver_response(decision: &mut Decision, env: &Env<Limits>, reply: ReplyTo, response: Response) {
    let answer = match response {
        Response::Show(result) => ForgeReadAnswer::DocumentsShow(result),
        Response::Versions(result) => ForgeReadAnswer::DocumentsVersions(result),
    };
    deliver(decision, env, reply, answer);
}
