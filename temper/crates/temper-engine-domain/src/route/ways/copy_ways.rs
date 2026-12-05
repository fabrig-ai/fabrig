//! The shared read of a chat's copy (temper/docs/design/domain/copies/ways.md, 2–5).
use super::{Decision, Domain, Env, Limits, forge, inputs, page_reads};
use crate::WaysAnswer;
use crate::route::documents_read::{self, Admission, Query};
use alloc::boxed::Box;
use jig_domain_contract::requests::Caller;
use jig_domain_core::{
    engine::application::{Facts, Read},
    reads::{ProjectFacts, Why},
};
use jig_domain_core_vocabulary::people::{ApplicationScope, Kind};
use skein_forge::api::{Answer, Commit, Error};
use skein_lib::{Decimal, Map, ReplyTo, Token, bytes};
use temper_engine_domain_reporting::way_pages::copy::{self, CopyWays};
use temper_protocol_temper_dir::Reading;

mod view;

#[derive(Clone, Copy, Debug, Hash)]
pub(crate) struct Reader {
    pub party: u64,
    pub kind: Kind,
}

#[derive(Debug, Hash)]
pub(crate) enum Asker {
    View { name: Box<[u8]> },
    Copy { from: u32 },
}

#[derive(Debug, Hash)]
pub(crate) struct Ask {
    pub reader: Reader,
    pub project: u32,
    pub task: u64,
    pub asker: Asker,
}

#[derive(Debug, Hash)]
pub(crate) struct Flight {
    key: forge::CopyTree,
    tree: Reading,
}

#[derive(Debug, Hash)]
pub(crate) struct Waiting(Map<(forge::CopyTree, Token), Ask>);

impl Waiting {
    pub(crate) fn new(capacity: u32) -> Self {
        Self(Map::with_capacity(capacity))
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    fn first(&self, key: forge::CopyTree) -> Option<(forge::CopyTree, Token)> {
        let (&first, _) = self.0.range((key, Token::new(0))..=(key, Token::new(u64::MAX))).next()?;
        Some(first)
    }
}

/// The view has admitted its reader; now ask the core whether they can read this task.
pub(crate) fn start(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    reply: ReplyTo,
    sign_in: u64,
    ask: Ask,
) {
    let admission = Admission {
        sign_in,
        scope: ApplicationScope::Project(ask.project),
        task: ask.task,
        query: Query::CopyWays(ask),
    };
    documents_read::start(domain, env, decision, reply, admission);
}

/// Read the task's copy after task visibility and project scope have been checked.
pub(crate) fn read_visible(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    reply: ReplyTo,
    ask: Ask,
    live: bool,
) {
    let task = Decimal::of(ask.task);
    if !live {
        let words = bytes::concat(&[b"chat ", task.as_bytes(), b" is closed; How work runs shows what landed"]);
        return finish(domain, env, decision, reply, ask, Err(Refusal::Words(words)));
    }
    let Some(copy) = domain.forge.copy(ask.task) else {
        let words = bytes::concat(&[b"task ", task.as_bytes(), b" holds no copy"]);
        return finish(domain, env, decision, reply, ask, Err(Refusal::Words(words)));
    };
    if let Err(words) = copy::last_good(&domain.forge, ask.project) {
        return finish(domain, env, decision, reply, ask, Err(Refusal::Words(words)));
    }
    read_head(domain, env, decision, reply, ask, copy.repository, copy.copy_head);
}

/// A run reads only its own live task's copy, without a view's sign-in.
pub(super) fn read_run(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    reply: ReplyTo,
    caller: &Caller,
    from: u32,
) {
    let task = caller.context.task;
    let project = caller.delegation.project;
    let Some(copy) = domain.forge.copy(task) else {
        return super::deliver(domain, env, decision, reply, from, WaysAnswer::Refused(super::NO_COPY.into()));
    };
    let (repository, commit) = (copy.repository, copy.copy_head);
    if let Err(words) = copy::last_good(&domain.forge, project) {
        return super::deliver(domain, env, decision, reply, from, WaysAnswer::Refused(words));
    }
    // Check access before reading the tree; judge reads the project's facts again when it draws.
    if let Some(party) = super::reader(caller)
        && page_reads::project(domain, env, decision, party, project).is_some()
    {
        let ask = Ask { reader: Reader { party, kind: Kind::Person }, project, task, asker: Asker::Copy { from } };
        read_head(domain, env, decision, reply, ask, repository, commit);
    } else {
        super::deliver(domain, env, decision, reply, from, WaysAnswer::Refused(super::NO_READER.into()));
    }
}

fn read_head(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    reply: ReplyTo,
    ask: Ask,
    tag: u64,
    commit: Commit,
) {
    let repository = match domain.forge.repository_tag(ask.project, tag) {
        Some(repository) if repository.kinds.read => Ok(repository.provider),
        Some(_) => Err(Error::Forbidden),
        None => Err(Error::Missing),
    };
    let repository = match repository {
        Ok(repository) => repository,
        Err(error) => {
            let refusal = failed(ask.task, commit, error);
            return finish(domain, env, decision, reply, ask, Err(refusal));
        }
    };
    begin(domain, env, decision, reply, ask, forge::CopyTree { repository, commit });
}

fn begin(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    reply: ReplyTo,
    ask: Ask,
    key: forge::CopyTree,
) {
    if let Some(tree) = domain.forge.kept_copy_tree(key) {
        return judge(domain, env, decision, reply, ask, tree);
    }
    let shared = domain.copy_ways_waiting.first(key).is_some();
    let token = reply.into_token();
    let waiting = &mut domain.copy_ways_waiting.0;
    if waiting.len() == waiting.capacity() || waiting.contains_key(&(key, token)) {
        return finish(domain, env, decision, ReplyTo::new(token), ask, Err(Refusal::Busy));
    }
    let _prior = waiting.insert((key, token), ask).expect("room for another asker");
    if shared {
        return;
    }
    let Some(tree) = domain.forge.begin_copy_tree(&env.with(env.limits.forge), key) else {
        return complete(domain, env, decision, key, Err(Error::NotConnected));
    };
    advance(domain, env, decision, Flight { key, tree });
}

pub(in crate::route) fn advance(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, flight: Flight) {
    let key = flight.key;
    if let Some(read) = flight.tree.next() {
        let reading = documents_read::Reading::CopyWays(Box::new(flight));
        documents_read::issue(domain, env, decision, reading, key.repository, read);
    } else {
        complete(domain, env, decision, key, Ok(flight.tree));
    }
}

pub(in crate::route) fn answered(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    mut flight: Flight,
    answer: Result<Answer, Error>,
) {
    if flight.tree.take(&answer).is_ok() {
        advance(domain, env, decision, flight);
    } else {
        let error = if let Err(error) = answer { error } else { Error::InvalidAnswer };
        complete(domain, env, decision, flight.key, Err(error));
    }
}

pub(in crate::route) fn read_failed(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    flight: &Flight,
    error: Error,
) {
    complete(domain, env, decision, flight.key, Err(error));
}

fn complete(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    key: forge::CopyTree,
    result: Result<Reading, Error>,
) {
    let failure = match result {
        Ok(tree) => {
            domain.forge.keep_copy_tree(key, tree);
            None
        }
        Err(error) => Some(error),
    };
    for _ in 0..domain.copy_ways_waiting.0.len() {
        let Some(slot) = domain.copy_ways_waiting.first(key) else { break };
        let ask = domain.copy_ways_waiting.0.remove(&slot).expect("joined asker");
        let reply = ReplyTo::new(slot.1);
        if let Some(error) = failure {
            let refusal = failed(ask.task, key.commit, error);
            finish(domain, env, decision, reply, ask, Err(refusal));
        } else {
            let tree = domain.forge.kept_copy_tree(key).expect("the completed tree was kept");
            judge(domain, env, decision, reply, ask, tree);
        }
    }
}

fn judge(domain: &mut Domain, env: &Env<Limits>, decision: &mut Decision, reply: ReplyTo, ask: Ask, tree: Reading) {
    let prepared = match copy::prepare(&domain.forge, ask.project, tree) {
        Ok(prepared) => prepared,
        Err(words) => return finish(domain, env, decision, reply, ask, Err(Refusal::Words(words))),
    };
    let names = prepared.missing_charters();
    let composed = if names.is_empty() {
        prepared.compose(&[])
    } else {
        let Facts::DeploymentCharterBases(charters) =
            crate::route::application::facts(domain, env, Read::DeploymentCharterBases { names })
        else {
            unreachable!("deployment charter bases answer their read");
        };
        prepared.compose(&charters)
    };
    let Some(facts) = page_reads::project(domain, env, decision, ask.reader.party, ask.project) else {
        return finish(domain, env, decision, reply, ask, Err(Refusal::MissingReader));
    };
    let inputs = inputs(domain, ask.project, &facts, ask.reader.kind, &[], None, None);
    let ways = copy::draw(&domain.forge, &env.limits.forge, composed, &inputs, &facts);
    finish(domain, env, decision, reply, ask, Ok(Judged { ways, facts }));
}

struct Judged {
    ways: CopyWays,
    facts: Box<ProjectFacts>,
}

enum Refusal {
    Busy,
    MissingReader,
    Words(Box<[u8]>),
}

fn failed(task: u64, commit: Commit, error: Error) -> Refusal {
    if error == Error::Busy {
        return Refusal::Busy;
    }
    let commit = forge::commit_text(&commit);
    Refusal::Words(bytes::concat(&[
        b"chat ",
        Decimal::of(task).as_bytes(),
        b"'s copy couldn't be read at ",
        commit.get(..12).expect("short commit"),
        b": ",
        &forge::forge_error_words(error),
    ]))
}

fn finish(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    reply: ReplyTo,
    ask: Ask,
    result: Result<Judged, Refusal>,
) {
    match &ask.asker {
        Asker::View { name } => {
            use temper_engine_domain_translate::project_ways::not_drawn;
            let view = match result {
                Ok(judged) => view::draw(domain, &ask, name, judged),
                Err(Refusal::Words(words)) => not_drawn(&[&words]),
                Err(Refusal::Busy) => return refuse_view(env, decision, reply, Why::Busy),
                Err(Refusal::MissingReader) => return refuse_view(env, decision, reply, Why::Unknown),
            };
            super::view::deliver(env, decision, reply, view);
        }
        Asker::Copy { from } => {
            let answer = match result {
                Ok(judged) => WaysAnswer::Copy { task: ask.task, judged: Box::new(judged.ways) },
                Err(Refusal::Words(words)) => WaysAnswer::Refused(words),
                Err(Refusal::Busy) => WaysAnswer::Refused(b"busy".as_slice().into()),
                Err(Refusal::MissingReader) => WaysAnswer::Refused(super::NO_READER.into()),
            };
            super::deliver(domain, env, decision, reply, *from, answer);
        }
    }
}

fn refuse_view(env: &Env<Limits>, decision: &mut Decision, reply: ReplyTo, why: Why) {
    let answer = jig_domain_core::reads::Answer::None(why);
    crate::route::emit(decision, &env.limits, crate::Delivery::Read { reply, answer });
}
