//! Standing roles' Nows in status words (domain/forge/status-agent.md, 1; domain/agent/standing.md, 8).
use alloc::boxed::Box;
use forge::routing::append;
use jig_domain_core::{
    documents::{PhaseLine, QueryOrder, TaskQuery},
    engine::{self, application},
    reads::{Answer, ApplicationFacts, Cursor, Read, Reader},
};
use jig_domain_core_vocabulary::notes;
use jig_domain_core_vocabulary::tasks;
use skein_lib::{Decimal, List, ReplyTo, Token};
use skein_lib::{Env, Map, Queue};
use temper_engine_domain_boundary::routing::{PartNames, Work};
use temper_engine_domain_forge as forge;
use temper_engine_domain_limits::Limits;

const MOST: u32 = 8;
const NOW_BYTES: usize = 1024;

#[derive(PartialEq, Eq, Hash, Debug)]
struct Role {
    task: u64,
    questions: u32,
}

/// One status run reads its roles in order: the notes child serves one read at a time.
#[derive(PartialEq, Eq, Hash, Debug)]
struct Reading {
    project: u32,
    party: u64,
    words: List<u8>,
    findings: Box<[u8]>,
    signers: Box<[u64]>,
    roles: List<Role>,
    at: u32,
    name: Option<u64>,
    heading: bool,
}

#[expect(
    clippy::too_many_arguments,
    reason = "the status opening carries its words, signers and finding text beside its reader"
)]
pub fn start(
    state: &mut Reads,
    work: &mut Queue<Work>,
    names: &mut PartNames,
    project: u32,
    party: u64,
    words: Box<[u8]>,
    findings: Box<[u8]>,
    signers: Box<[u64]>,
) {
    let mut prefix = List::uncapped();
    append(&mut prefix, &words);
    let read = Reading {
        project,
        party,
        words: prefix,
        findings,
        signers,
        roles: List::with_capacity(MOST),
        at: 0,
        name: None,
        heading: false,
    };
    if read.signers.is_empty() {
        read_roles(state, work, names, read, None);
    } else {
        let project = read.project;
        ask(state, work, names, read, Read::Project { project });
    }
}

fn ask(state: &mut Reads, work: &mut Queue<Work>, names: &mut PartNames, reading: Reading, read: Read) {
    let token = names.fresh();
    let reader = Reader::Application { reply: ReplyTo::new(token), party: reading.party };
    assert!(state.reading.insert(token, reading) == Ok(None), "one pending status read");
    work.push(Work::Engine(engine::Event::Party(engine::party::In::Read { reader, read })));
}

fn read_roles(state: &mut Reads, work: &mut Queue<Work>, names: &mut PartNames, read: Reading, live: Option<Cursor>) {
    // The Tasks read has separate live and ended groups. Only its live group supplies roles.
    let query = TaskQuery {
        project: Some(read.project),
        requester: None,
        root: None,
        parent: None,
        label: Some(3),
        phase: None,
        executor: None,
        tracked: None,
        work_roots: false,
        order: QueryOrder::Number,
        parts: List::with_capacity(0),
    };
    ask(state, work, names, read, Read::Tasks { query, live, ended: None });
}

pub fn answered(
    state: &mut Reads,
    work: &mut Queue<Work>,
    names: &mut PartNames,
    env: &Env<Limits>,
    reply: Token,
    answer: Answer,
    facts: Option<Box<ApplicationFacts>>,
) -> Option<Ready> {
    let mut read = state.reading.remove(&reply)?;
    if !read.signers.is_empty() {
        if let Some(ApplicationFacts::Project(project)) = facts.as_deref() {
            append_signers(&mut read.words, &read.signers, &project.members);
        }
        read.signers = Box::new([]);
        read_roles(state, work, names, read, None);
        return None;
    }
    if let Answer::Tasks(page) = answer
        && let Some(ApplicationFacts::Tasks(rows)) = facts.as_deref()
    {
        for (line, row) in page.live.iter().zip(rows.iter()) {
            if read.roles.room() == 0 {
                break;
            }
            if let PhaseLine::Closing(_) | PhaseLine::Ended = line.chip.phase {
                continue;
            }
            let questions = open_questions(&row.delegates);
            read.roles.push(Role { task: row.task, questions }).expect("at most eight roles");
        }
        if read.roles.room() != 0
            && let Some(live) = page.live_next
        {
            read_roles(state, work, names, read, Some(live));
            return None;
        }
    }
    append(&mut read.words, &read.findings);
    if read.roles.is_empty() {
        return Some(Ready { project: read.project, party: read.party, words: read.words });
    }
    let Some(serial) = state.next_owner.checked_add(1) else {
        return Some(Ready { project: read.project, party: read.party, words: read.words });
    };
    state.next_owner = serial;
    // Slot u32::MAX is outside any slab: a root owner cannot take a core note flight.
    let owner = Token::new(u64::MAX.saturating_sub(u64::from(serial)));
    next(state, work, env, owner, read)
}

/// The questions a role has open to a person: its live delegates a person answers.
fn open_questions(delegates: &List<jig_domain_contract::parts::RelatedTask>) -> u32 {
    let mut questions = 0_u32;
    for delegate in delegates {
        if delegate.ended_at.is_none()
            && let tasks::Executor::Person(_) = delegate.executor
        {
            questions = questions.checked_add(1).expect("bounded live delegates");
        }
    }
    questions
}

fn append_signers(words: &mut List<u8>, signers: &[u64], members: &List<jig_domain_core::documents::Member>) {
    append(words, b"People who signed:\n");
    for &person in signers {
        let mut name = b"no longer a member".as_slice();
        for member in members {
            if member.party == person {
                name = if member.name.bytes.is_empty() { &member.login.bytes } else { &member.name.bytes };
                break;
            }
        }
        append(words, b"- person ");
        append(words, Decimal::of(person).as_bytes());
        append(words, b": ");
        append(words, name);
        append(words, b"\n");
    }
}

fn next(
    state: &mut Reads,
    work: &mut Queue<Work>,
    env: &Env<Limits>,
    owner: Token,
    mut read: Reading,
) -> Option<Ready> {
    read.name = None;
    let Some(role) = read.roles.get(read.at) else {
        return Some(Ready { project: read.project, party: read.party, words: read.words });
    };
    let mut scopes = List::with_capacity(1);
    scopes.push(notes::Scope::Goal { project: read.project, goal: role.task }).expect("one role scope");
    assert!(state.reading.insert(owner, read) == Ok(None), "one pending status notes read");
    work.push(Work::Engine(jig_domain_core::Event::Application(application::In::Index {
        owner,
        scopes,
        most: env.limits.notes.lines,
    })));
    None
}

pub fn indexed(
    state: &mut Reads,
    work: &mut Queue<Work>,
    env: &Env<Limits>,
    owner: Token,
    lines: List<notes::Line>,
    more: u32,
) -> Option<Ready> {
    let mut read = state.reading.remove(&owner)?;
    let role = read.roles.get(read.at).expect("pending role");
    let scope = notes::Scope::Goal { project: read.project, goal: role.task };
    for line in &lines {
        if line.scope == scope && line.description.as_ref() == b"now" {
            read.name = Some(match read.name {
                Some(prior) => prior.min(line.name),
                None => line.name,
            });
        }
    }
    if let Some(name) = read.name {
        assert!(state.reading.insert(owner, read) == Ok(None), "role recall owns its flight");
        work.push(Work::Engine(jig_domain_core::Event::Application(application::In::Recall {
            owner,
            by: notes::Recall::Name { name },
            page: 0,
        })));
    } else {
        // An incomplete index cannot establish that there is no Now.
        if more == 0 {
            append_role(&mut read, b"no Now yet");
        }
        return advance(state, work, env, owner, read);
    }
    None
}

pub fn recalled(
    state: &mut Reads,
    work: &mut Queue<Work>,
    env: &Env<Limits>,
    owner: Token,
    entries: List<notes::Entry>,
) -> Option<Ready> {
    let mut read = state.reading.remove(&owner)?;
    let role = read.roles.get(read.at).expect("pending role");
    let scope = notes::Scope::Goal { project: read.project, goal: role.task };
    for entry in &entries {
        if Some(entry.name) == read.name && entry.scope == scope && entry.description.as_ref() == b"now" {
            let body = forge::text::fit(&entry.body, NOW_BYTES, b"");
            append_role(&mut read, &body);
            break;
        }
    }
    advance(state, work, env, owner, read)
}

pub fn refused(state: &mut Reads, work: &mut Queue<Work>, env: &Env<Limits>, owner: Token) -> Option<Ready> {
    let read = state.reading.remove(&owner)?;
    advance(state, work, env, owner, read)
}

fn advance(
    state: &mut Reads,
    work: &mut Queue<Work>,
    env: &Env<Limits>,
    owner: Token,
    mut read: Reading,
) -> Option<Ready> {
    read.at = read.at.checked_add(1).expect("at most eight roles");
    next(state, work, env, owner, read)
}

fn append_role(read: &mut Reading, body: &[u8]) {
    if !read.heading {
        append(&mut read.words, b"Standing roles:\n");
        read.heading = true;
    }
    append(&mut read.words, b"Role ");
    let role = read.roles.get(read.at).expect("pending role");
    append(&mut read.words, Decimal::of(role.task).as_bytes());
    if role.questions != 0 {
        append(&mut read.words, b", ");
        append(&mut read.words, Decimal::of(u64::from(role.questions)).as_bytes());
        let label =
            if role.questions == 1 { b" question open to a person".as_slice() } else { b" questions open to a person" };
        append(&mut read.words, label);
    }
    append(&mut read.words, b":\n");
    append(&mut read.words, body);
    if !body.ends_with(b"\n") {
        append(&mut read.words, b"\n");
    }
}

#[cfg(test)]
mod tests;

#[derive(Hash, Debug)]
pub struct Reads {
    reading: Map<Token, Reading>,
    next_owner: u32,
}
impl Default for Reads {
    fn default() -> Self {
        Self { reading: Map::uncapped(), next_owner: 0 }
    }
}
impl Reads {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.reading.is_empty()
    }
    #[must_use]
    pub fn contains_key(&self, owner: &Token) -> bool {
        self.reading.contains_key(owner)
    }
}

#[derive(Debug)]
pub struct Ready {
    pub project: u32,
    pub party: u64,
    pub words: List<u8>,
}

use crate::workspace::RunWorkspace;
use jig_domain_contract::ops::{Batch, Op};
use jig_domain_contract::procedures::{Delegate, ProcedureStep, StepEnd};
use temper_engine_domain_boundary::{ForgeWorkspace, routing::procedure_step};
const STATUS_CHARTER: u32 = 9;

#[must_use]
pub fn admission(forge: &forge::Domain, project: u32, party: u64, task: u64) -> forge::Event {
    // Repair drains the funding opens and Make before the queued StatusTask.
    match forge.procedure_context(task) {
        Some(_) => forge::Event::StatusTask { project, party, task },
        None => forge::Event::StatusRefused { project, party },
    }
}

pub fn start_status_step(
    forge: &forge::Domain,
    work: &mut Queue<Work>,
    env: &Env<Limits>,
    context: &tasks::RunContext,
    budgets: jig_domain_contract::settings::Budgets,
) {
    let task = context.task;
    let row = context;
    let offered = row.procedure_offered.unwrap_or(0);
    for word in &row.inbox {
        if word.number > offered {
            continue;
        }
        if let tasks::Party::Task(_) = word.from {
            match &word.kind {
                tasks::MessageKind::Result(tasks::ResultKind::Report { .. }) => {
                    finish(forge, work, task, Some(word.words.clone()));
                    return;
                }
                tasks::MessageKind::Result(tasks::ResultKind::Failed | tasks::ResultKind::Cancelled) => {
                    finish(forge, work, task, None);
                    return;
                }
                tasks::MessageKind::Result(
                    tasks::ResultKind::Job
                    | tasks::ResultKind::Approved { .. }
                    | tasks::ResultKind::NoChange { .. }
                    | tasks::ResultKind::Verdict { .. }
                    | tasks::ResultKind::Change { .. },
                )
                | tasks::MessageKind::Escalation { .. }
                | tasks::MessageKind::Proposal { .. }
                | tasks::MessageKind::PersonStalled { .. }
                | tasks::MessageKind::ProposalDecision { .. }
                | tasks::MessageKind::SettingsDecision { .. }
                | tasks::MessageKind::Words
                | tasks::MessageKind::EffectNotMade { .. }
                | tasks::MessageKind::Amendment { .. }
                | tasks::MessageKind::FinishRequested { .. }
                | tasks::MessageKind::Question
                | tasks::MessageKind::Answer { .. }
                | tasks::MessageKind::Notice { .. }
                | tasks::MessageKind::Cadence { .. }
                | tasks::MessageKind::Timer { .. }
                | tasks::MessageKind::News { .. }
                | tasks::MessageKind::Met { .. }
                | tasks::MessageKind::QuestionEnded { .. }
                | tasks::MessageKind::DeferralMet { .. }
                | tasks::MessageKind::Holding
                | tasks::MessageKind::HoldingReminder
                | tasks::MessageKind::HoldingMet
                | tasks::MessageKind::QuestionReminder { .. }
                | tasks::MessageKind::PassedQuestion { .. }
                | tasks::MessageKind::PassedAnswer { .. }
                | tasks::MessageKind::QuestionAnswered { .. }
                | tasks::MessageKind::QuestionOwed
                | tasks::MessageKind::NothingAwaited => {}
            }
        }
    }
    let delegated = !row.delegates.is_empty() || row.ended_delegates != tasks::Endings::ZERO;
    let mut decision = ProcedureStep::new(StepEnd::Wait);
    if !delegated {
        let Some(delegate) = delegate(forge, env, task, budgets) else {
            finish(forge, work, task, None);
            return;
        };
        decision.ops = Box::new([Op::Create { batch: Batch::Tasks(Box::new([delegate])) }]);
    }
    step(forge, work, task, decision);
}

fn delegate(
    forge: &forge::Domain,
    env: &Env<Limits>,
    task: u64,
    budgets: jig_domain_contract::settings::Budgets,
) -> Option<Delegate> {
    let context = forge.procedure_context(task)?;
    let mut authority = forge::routing::child_authority(&crate::delegates::delegation(context), budgets)?;
    authority.tools.0 &= jig_domain_core::ToolFamilies::JIG.ask.0;
    authority.grants = Box::new([]);
    authority.notes = tasks::Scopes(0);
    authority.note_resources = Box::new([]);
    authority.delegation = tasks::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
    Some(Delegate {
        wake_mark: false,
        recipe: None,
        recipes: None,
        charter: None,
        charter_scope: tasks::CharterScope::Project,
        executor: tasks::Executor::Agent { charter: STATUS_CHARTER },
        spec: tasks::Spec {
            job: None,
            asks: false,
            words: context.spec.words.clone(),
            parameters: Box::new([]),
            inputs: Box::new([]),
        },
        contract: tasks::Contract::Report { words: env.limits.tasks.result_bytes },
        authority,
        deadline: tasks::Deadline::Named,
        llm: None,
        symbolic_grants: Box::new([]),
        dependencies: Box::new([]),
        wake: Some(tasks::WakePolicy::DEFAULT),
        tracked: None,
        label: 0,
        flags: tasks::Flags::PLAIN,
        budget: jig_domain_core_vocabulary::people::Budget::Named,
    })
}

fn step(forge: &forge::Domain, work: &mut Queue<Work>, task: u64, decision: ProcedureStep) {
    let Some((connector, code, step)) = forge.offered_step(task) else { return };
    work.push(procedure_step(connector, task, step, code, decision));
}

fn finish(forge: &forge::Domain, work: &mut Queue<Work>, task: u64, report: Option<Box<[u8]>>) {
    let Some(offer) = forge.offered_step(task) else { return };
    finish_offered(work, task, offer, report);
}

pub fn finish_offered(work: &mut Queue<Work>, task: u64, offer: (u16, u32, u64), report: Option<Box<[u8]>>) {
    work.push(Work::Forge(forge::Event::StatusHeard { task, report }));
    let (connector, code, step) = offer;
    work.push(procedure_step(
        connector,
        task,
        step,
        code,
        ProcedureStep::new(StepEnd::Result(tasks::TaskResult::Report { raised: Box::new([]), words: Box::new([]) })),
    ));
}

#[must_use]
pub fn workspace(limits: &forge::Limits, task: u64) -> RunWorkspace {
    RunWorkspace {
        size: 0,
        workspace: ForgeWorkspace {
            hook_timeout_max_seconds: limits.hook_ceiling_seconds(),
            ..ForgeWorkspace::default()
        },
        workstream: task,
        writes: Box::new([]),
        names: Box::new([]),
        designs: Box::new([]),
        own_holds: Box::new([]),
    }
}
