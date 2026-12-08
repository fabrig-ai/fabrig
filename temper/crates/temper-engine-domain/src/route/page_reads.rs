//! The application's reads for the party on a page (jig/docs/design/domain/engine/peers.md, 1).
use super::{Decision, Domain, Env, Limits, Queue, core};
use alloc::boxed::Box;
use core::{
    documents,
    engine::{Peer, application, party},
    reads::{Answer, ApplicationFacts, ProjectFacts, Read, Reader, Why},
};
use skein_lib::{ReplyTo, Token};

pub(super) type Terminal = (Answer, Option<Box<ApplicationFacts>>);

/// These reads have no store lane. Only their derived delivery is emitted, at the same
/// held mark as the answer. Other outputs from the engine still take their own routes.
#[expect(clippy::wildcard_enum_match_arm, reason = "only a frame document or a refusal answers this read")]
pub(super) fn frame(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    sign_in: u64,
) -> Result<documents::Frame, Why> {
    let token = domain.fresh_part();
    let reader = Reader::Party { reply: ReplyTo::new(token), sign_in };
    let (answer, _) = step(domain, env, decision, token, reader, Read::Frame).expect("frame has no store lane");
    match answer {
        Answer::Document(document) => {
            let documents::Document::Frame(frame) = *document else { unreachable!("frame answer") };
            Ok(frame)
        }
        Answer::None(why) => Err(why),
        answer => unreachable!("frame answer: {answer:?}"),
    }
}

pub(super) fn frame_for(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    party: u64,
) -> Option<documents::Frame> {
    let token = domain.fresh_part();
    let (answer, _) = read(domain, env, decision, token, party, Read::Frame).expect("frame has no store lane");
    if let Answer::Document(document) = answer {
        let documents::Document::Frame(frame) = *document else { unreachable!("frame answer") };
        Some(frame)
    } else {
        None
    }
}

pub(crate) fn project(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    party: u64,
    project: u32,
) -> Option<Box<ProjectFacts>> {
    let token = domain.fresh_part();
    let (_, facts) =
        read(domain, env, decision, token, party, Read::Project { project }).expect("project has no store lane");
    let facts = facts?;
    let ApplicationFacts::Project(project) = *facts else { unreachable!("project supplement") };
    Some(project)
}

pub(super) fn read(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    token: Token,
    party: u64,
    read: Read,
) -> Option<Terminal> {
    step(domain, env, decision, token, Reader::Application { reply: ReplyTo::new(token), party }, read)
}

#[expect(clippy::wildcard_enum_match_arm, reason = "unrelated engine outputs keep their ordinary routes")]
fn step(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    token: Token,
    reader: Reader,
    read: Read,
) -> Option<Terminal> {
    let mut outputs =
        crate::engine::step(&mut domain.engine, env, core::Event::Party(party::In::Read { reader, read }));
    let mut forward = Queue::uncapped();
    let mut terminal = None;
    while let Some(output) = outputs.pop() {
        let expected = ReplyTo::new(token);
        match output {
            core::Request::Held(Peer::Application(application::Out::Read { reply, answer, facts }))
                if reply == expected =>
            {
                assert!(terminal.replace((*answer, facts)).is_none(), "one terminal per page read");
            }
            core::Request::Held(Peer::Party(party::Out::Read { reply, answer })) if reply == expected => {
                assert!(terminal.replace((answer, None)).is_none(), "one terminal per frame read");
            }
            output => forward.push(output),
        }
    }
    if !forward.is_empty() {
        super::route_engine_requests(domain, env, decision, forward);
    }
    terminal
}

use jig_domain_contract::{Up, requests};
use skein_lib::{List, Lru, Map, Set};
use temper_engine_domain_views::task_lineage::TaskRow;

const KEPT: u32 = 4096;

#[derive(Debug, Hash)]
pub(crate) struct Tasks {
    /// Immutable ended facts (or an unavailable task), scoped to the party who read them.
    kept: Lru<(u64, u64), Option<TaskRow>>,
    pending: Map<Token, TaskFlight>,
    pub(crate) decided: Lru<(u64, u64), Box<[u8]>>,
}

#[derive(Debug, Hash)]
enum TaskFlight {
    Document { party: u64, task: u64, subjects: List<Token> },
    Milestone { project: u32, task: u64, reply: Token },
    Need { project: u32, task: u64, reply: Token },
    Finding { party: u64, project: u32, number: u32, reply: Token },
}

impl Tasks {
    pub(crate) fn new(loads: u32) -> Self {
        Self { kept: Lru::with_capacity(KEPT), pending: Map::with_capacity(loads), decided: Lru::with_capacity(KEPT) }
    }
}

/// One snapshot for a document. Retained rows arrive through the same task read
/// as live rows; a pending answer marks the document to be made again.
pub(crate) fn lineage(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    party: u64,
    project: u32,
    subject: Token,
    wanted: List<u64>,
) -> Map<u64, TaskRow> {
    let mut rows = Map::uncapped();
    let bound = wanted.len().checked_mul(env.limits.tasks.depth.saturating_add(1)).expect("bounded page lineage");
    let mut seen = Set::with_capacity(bound);
    for &task in &wanted {
        let mut next = Some(task);
        for _ in 0..=env.limits.tasks.depth {
            let Some(number) = next else { break };
            if seen.contains(&number) {
                break;
            }
            seen.insert(number).expect("one read per lineage task in the document");
            let Some(row) = task_for(domain, env, decision, party, number, subject) else { break };
            if row.project != project {
                break;
            }
            next = row.parent();
            rows.insert(number, row).expect("one visible row per task");
        }
    }
    rows
}

fn task_for(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    party: u64,
    task: u64,
    subject: Token,
) -> Option<TaskRow> {
    if let Some(row) = domain.page_tasks.kept.get((party, task)) {
        return row.clone();
    }
    let mut pending = None;
    for (token, flight) in &domain.page_tasks.pending {
        if let TaskFlight::Document { party: reader, task: number, .. } = flight
            && *reader == party
            && *number == task
        {
            pending = Some(*token);
            break;
        }
    }
    if let Some(token) = pending {
        let Some(TaskFlight::Document { subjects, .. }) = domain.page_tasks.pending.get_mut(&token) else {
            unreachable!("known document flight")
        };
        if !subjects.as_slice().contains(&subject) {
            subjects.push(subject).expect("bounded subjects naming a task");
        }
        return None;
    }
    let token = domain.fresh_part();
    let mut subjects = List::uncapped();
    subjects.push(subject).expect("the requesting subject");
    domain.page_tasks.pending.insert(token, TaskFlight::Document { party, task, subjects }).ok()?;
    let (answer, _) = read(domain, env, decision, token, party, Read::Task { task })?;
    drop(domain.page_tasks.pending.remove(&token));
    let row = TaskRow::from_answer(answer);
    if let Some(row) = &row
        && row.ended.is_some()
    {
        drop(domain.page_tasks.kept.insert((party, task), Some(row.clone())));
    }
    row
}

pub(super) fn milestone(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    party: u64,
    project: u32,
    task: u64,
    reply: ReplyTo,
) {
    let token = domain.fresh_part();
    let reply = reply.into_token();
    if domain.page_tasks.pending.insert(token, TaskFlight::Milestone { project, task, reply }).is_err() {
        super::emit(
            decision,
            &env.limits,
            crate::Delivery::Read { reply: ReplyTo::new(reply), answer: Answer::None(Why::Busy) },
        );
        return;
    }
    if let Some(terminal) = read(domain, env, decision, token, party, Read::Task { task }) {
        answered(domain, env, decision, token, terminal);
    }
}

pub(super) fn need(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    party: u64,
    project: u32,
    task: u64,
    reply: ReplyTo,
) {
    let token = domain.fresh_part();
    let reply = reply.into_token();
    if domain.page_tasks.pending.insert(token, TaskFlight::Need { project, task, reply }).is_err() {
        super::emit(
            decision,
            &env.limits,
            crate::Delivery::Read { reply: ReplyTo::new(reply), answer: Answer::None(Why::Busy) },
        );
        return;
    }
    if let Some(terminal) = read(domain, env, decision, token, party, Read::PersonTask { task }) {
        answered(domain, env, decision, token, terminal);
    }
}

pub(super) fn finding_funds(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    party: u64,
    (project, number): (u32, u32),
    triager: u64,
    reply: ReplyTo,
) {
    let token = domain.fresh_part();
    let reply = reply.into_token();
    let pending = TaskFlight::Finding { party, project, number, reply };
    if domain.page_tasks.pending.insert(token, pending).is_err() {
        super::emit(
            decision,
            &env.limits,
            crate::Delivery::Read { reply: ReplyTo::new(reply), answer: Answer::None(Why::Busy) },
        );
        return;
    }
    if let Some(terminal) = read(domain, env, decision, token, party, Read::Task { task: triager }) {
        answered(domain, env, decision, token, terminal);
    }
}

pub(super) fn waiting(domain: &Domain, token: Token) -> bool {
    domain.page_tasks.pending.contains_key(&token)
}

pub(super) fn answered(
    domain: &mut Domain,
    env: &Env<Limits>,
    decision: &mut Decision,
    token: Token,
    terminal: Terminal,
) {
    let flight = domain.page_tasks.pending.remove(&token).expect("owned page read");
    let (answer, facts) = terminal;
    match flight {
        TaskFlight::Document { party, task, subjects } => {
            let row = TaskRow::from_answer(answer);
            drop(domain.page_tasks.kept.insert((party, task), row));
            super::forge_up(domain, Up::Requests(requests::Up::Marked { subjects }));
        }
        TaskFlight::Finding { party, project, number, reply } => {
            let roster = super::findings::roster(domain, env, project);
            let available = if let Answer::Document(document) = answer
                && let documents::Document::Task(row) = document.as_ref()
                && row.project == project
            {
                let left = row.budget.left;
                let triager = super::work::repair::Triager { requester: row.requester, words: &row.words.bytes };
                let spend = super::work::repair::budget(domain, env, project, triager, roster.as_ref(), left);
                Some((left, spend))
            } else {
                None
            };
            let by = super::forge::Filer::Party(party);
            let finding = super::findings::read_by(domain, env, project, number, by, roster.as_ref(), None, available);
            super::kinds::finding_reply(env, decision, ReplyTo::new(reply), finding);
        }
        TaskFlight::Need { project, task, reply } => {
            let reply = ReplyTo::new(reply);
            let part = if let Answer::Document(document) = &answer
                && let documents::Document::PersonTask(row) = document.as_ref()
                && row.task.number == task
                && row.task.details.project == project
                && let Some(ApplicationFacts::Task(facts)) = facts.as_deref()
            {
                let path = super::parts::card_path(domain, env, project, task, row.requester);
                temper_engine_domain_views::parts::need_part(
                    &domain.forge,
                    &row.task,
                    row.requester,
                    facts,
                    path.as_ref(),
                )
            } else {
                None
            };
            let delivery = if let Some(part) = part {
                crate::Delivery::ForgeRead { reply, answer: crate::ForgeReadAnswer::Need(Box::new(part)) }
            } else {
                let why = if let Answer::None(why) = answer { why } else { Why::Unknown };
                crate::Delivery::Read { reply, answer: Answer::None(why) }
            };
            super::emit(decision, &env.limits, delivery);
        }
        TaskFlight::Milestone { project, task, reply } => {
            let totals = if let Some(row) = TaskRow::from_answer(answer)
                && row.project == project
                && let Some(ApplicationFacts::Task(facts)) = facts.as_deref()
            {
                temper_engine_domain_views::milestones::read(&domain.forge, project, task, row.ended_at(), facts)
            } else {
                None
            };
            super::emit(
                decision,
                &env.limits,
                crate::Delivery::ForgeRead {
                    reply: ReplyTo::new(reply),
                    answer: crate::ForgeReadAnswer::Milestone(totals),
                },
            );
        }
    }
}

/// The application setting readable without a deployment role also keeps its own revision mark.
pub(super) fn keep_public_setting(domain: &mut Domain, facts: &jig_domain_contract::settings::Facts) {
    for value in &facts.applications {
        if (value.kind, value.scope, value.number) == (20, 0, 1) {
            use jig_domain_contract::settings::Follows;
            domain.public_setting_revision = match value.follows {
                Follows::Changed { revision } | Follows::Removed { revision } => Some(revision),
                Follows::Default => None,
            };
            break;
        }
    }
}

#[cfg(test)]
#[test]
fn provenance_evicts_the_least_recent_document_use_at_4096_changes() {
    let mut tasks = Tasks::new(1);
    let party = 7;
    for number in 1..=u64::from(KEPT) {
        drop(tasks.kept.insert((party, number), None));
    }
    assert_eq!(tasks.kept.len(), KEPT);
    assert!(tasks.kept.get((party, 1)).is_some());
    let next = u64::from(KEPT) + 1;
    drop(tasks.kept.insert((party, next), None));
    assert_eq!(tasks.kept.len(), KEPT);
    assert!(tasks.kept.get((party, 1)).is_some(), "a document refreshed the oldest change");
    assert!(tasks.kept.get((party, 2)).is_none(), "the next least-recently-used change left");
    assert!(tasks.kept.get((party, next)).is_some());
}
