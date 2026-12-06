//! A run's read as its task's person (`jig/docs/design/domain/engine/executors-tools.md`, 1).
use super::{Answer, Destination, Read, RunReadKind, Why};
use crate::engine::host::Assemble;
use crate::engine::store as engine_store;
use crate::engine::{Peer, Request};
use crate::{CallKey, Core, Limits, Output, ToolKind};
use alloc::boxed::Box;
use jig_domain_people::{ApplicationScope, Proposer};
use jig_domain_tasks::{Executor, Funder, Party};
use skein_lib::{Env, Queue, ReplyTo, Token};

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Admission {
    Project,
    Task(u64),
    Refused,
}

pub(crate) fn admitted(read: &Read, project: u32) -> Admission {
    let named = match read {
        Read::Project { project } | Read::Spend { project, .. } | Read::Notes { project, .. } => Some(*project),
        Read::Tasks { query, .. } => query.project,
        Read::Inbox { filter, .. } => filter.project,
        Read::ScopedNotes { scope, .. } => match scope {
            jig_domain_notes::Scope::Project { project } | jig_domain_notes::Scope::Goal { project, .. } => {
                Some(*project)
            }
            jig_domain_notes::Scope::Party { .. }
            | jig_domain_notes::Scope::Deployment
            | jig_domain_notes::Scope::Resources { .. } => None,
        },
        Read::Application { scope, .. } => match scope {
            ApplicationScope::Project(project) => Some(*project),
            ApplicationScope::Own | ApplicationScope::Deployment => None,
        },
        Read::Task { task }
        | Read::TaskText { task, .. }
        | Read::Activity { task, .. }
        | Read::ActivityBeside { task, .. }
        | Read::Turn { task, .. }
        | Read::EndedDelegates { task, .. }
        | Read::Timeline { task, .. }
        | Read::History { task, .. }
        | Read::Result { task }
        | Read::Reply { task, .. }
        | Read::Words { task, .. }
        | Read::Question { task, .. }
        | Read::Escalation { task }
        | Read::PersonTask { task }
        | Read::Proposal { proposer: Proposer::Task(task), .. } => return Admission::Task(*task),
        Read::RunText { .. }
        | Read::RelatedTaskText { .. }
        | Read::Models { .. }
        | Read::Recall { .. }
        | Read::Frame
        | Read::Waits { .. }
        | Read::Processes { .. }
        | Read::Output { .. }
        | Read::Deployment
        | Read::Settings
        | Read::Setting { .. }
        | Read::Revision { .. }
        | Read::RevisionMetadata { .. }
        | Read::ProjectProposal { .. }
        | Read::Revisions { .. }
        | Read::Proposal { proposer: Proposer::Party(_), .. } => None,
    };
    if named == Some(project) && project != jig_domain_people::DEPLOYMENT {
        Admission::Project
    } else {
        Admission::Refused
    }
}

pub(super) fn run(
    core: &mut Core,
    env: &Env<Limits>,
    to: ReplyTo,
    key: CallKey,
    read: Read,
    admission: super::Admission,
) -> Queue<Output> {
    if let Some(part) = core.authorize_tool(key, ToolKind::Ask) {
        let mut out = Queue::uncapped();
        out.push(Output::Port(Request::Now(Peer::Hosting(Assemble::Effect { to, key, part }))));
        return out;
    }
    let Some((project, party)) = reader(core, key) else {
        return unknown(to, key);
    };
    let mut owner = None;
    match admitted(&read, project) {
        Admission::Project => {}
        Admission::Task(number) => match core.tasks.task(number) {
            Some(row) if row.project != project => return unknown(to, key),
            Some(_) => {}
            None => {
                if let Read::Activity { .. }
                | Read::ActivityBeside { .. }
                | Read::Timeline { .. }
                | Read::History { .. }
                | Read::EndedDelegates { .. } = &read
                {
                    owner = Some(number);
                }
            }
        },
        Admission::Refused => return unknown(to, key),
    }
    if let Some(task) = owner {
        let destination = Destination::Person { to, key, project, owner_read: Some(Box::new(read)) };
        return super::start_jig(
            core,
            env,
            destination,
            0,
            party,
            Read::TaskText { task, field: super::TaskTextField::Specification, from: 0 },
            admission,
        );
    }
    let destination = Destination::Person { to, key, project, owner_read: None };
    if let Read::Application { .. } = &read {
        return super::application(core, destination, party, &read);
    }
    super::start_jig(core, env, destination, 0, party, read, admission)
}

// Only the immediate requester can supply a person, either directly or through
// a deployment procedure's own funding record.
fn reader(core: &Core, key: CallKey) -> Option<(u32, u64)> {
    if !core.current_proof(key.task, key.attempt) {
        return None;
    }
    let task = core.tasks.task(key.task)?;
    let project = task.project;
    let party = match task.requester {
        Party::Person(person) => person,
        Party::Task(requester) => {
            let procedure = core.tasks.task(requester)?;
            if procedure.project != project || procedure.requester != (Party::Deployment { project }) {
                return None;
            }
            match procedure.executor() {
                Executor::Procedure { .. } => {}
                Executor::Agent { .. } | Executor::Person(_) | Executor::Job { .. } => return None,
            }
            match procedure.funder {
                Funder::Pool { project: pool_project, person, .. } => {
                    if pool_project != project {
                        return None;
                    }
                    person
                }
                Funder::Task(_) | Funder::Recurring { .. } | Funder::Period { .. } => return None,
            }
        }
        Party::Deployment { .. } => return None,
    };
    if !core.open_project(project) {
        return None;
    }
    core.people.role(party, project)?;
    Some((project, party))
}

pub(super) fn valid(core: &Core, key: CallKey, project: u32, party: u64) -> bool {
    reader(core, key) == Some((project, party))
}

pub(super) fn answer(to: ReplyTo, key: CallKey, answer: Answer) -> Queue<Output> {
    super::run_answer(to, key, RunReadKind::Requester, super::withheld::person_answer(answer))
}

fn unknown(to: ReplyTo, key: CallKey) -> Queue<Output> {
    answer(to, key, Answer::None(Why::Unknown))
}

/// An empty retained page still needs its task's project proved before paging.
pub(super) fn owner_loaded(
    core: &mut Core,
    env: &Env<Limits>,
    name: Token,
    result: engine_store::Answer,
) -> Queue<Output> {
    let pending = core.loads.read_mut(name).expect("pending owner check");
    let Destination::Person { to, key, project, owner_read: Some(read) } =
        core::mem::replace(&mut pending.destination, Destination::Done)
    else {
        unreachable!("person owner check")
    };
    let range = pending.range.clone();
    let party = pending.party;
    if !core.current_proof(key.task, key.attempt) {
        core.loads.retire(name);
        return Queue::uncapped();
    }
    if !valid(core, key, project, party) {
        core.loads.retire(name);
        return unknown(to, key);
    }
    let checked = match result {
        engine_store::Answer::Rows(engine_store::Rows::Read { rows, next }) => {
            super::rows::person_owner(core, &env.limits, &range, &rows, next.as_ref(), project)
        }
        engine_store::Answer::Rows(
            engine_store::Rows::Timeline(_)
            | engine_store::Rows::Records { .. }
            | engine_store::Rows::Turns { .. }
            | engine_store::Rows::ReadStart
            | engine_store::Rows::Start { .. },
        )
        | engine_store::Answer::Cut { .. }
        | engine_store::Answer::Output(_)
        | engine_store::Answer::Failed(
            engine_store::Failure::Busy | engine_store::Failure::Failed | engine_store::Failure::Unread,
        ) => Err(Why::Busy),
        engine_store::Answer::Failed(engine_store::Failure::TooLinked { joins }) => Err(Why::TooLinked { joins }),
        engine_store::Answer::Failed(engine_store::Failure::Gone) => Err(Why::Gone),
        engine_store::Answer::Failed(engine_store::Failure::TurnProblem { .. }) => Err(Why::Unknown),
    };
    if let Err(why) = checked {
        core.loads.retire(name);
        return answer(to, key, Answer::None(why));
    }
    let out = super::start_jig(
        core,
        env,
        Destination::Person { to, key, project, owner_read: None },
        0,
        party,
        *read,
        super::Admission::Continuing(name),
    );
    if core.loads.read(name).is_some() {
        core.loads.retire(name);
    }
    out
}
