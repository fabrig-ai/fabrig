//! Route child work to completion within one decision, producing marked engine outputs
//! (`jig/docs/design/domain/engine/vocabulary.md`, 1.4 and 2.3).

#![expect(clippy::mod_module_files, reason = "the route split keeps dispatch in routing/mod.rs")]

pub(crate) mod application_routes;
pub(crate) mod children;
pub(crate) mod connectors;
pub(crate) mod effect;
pub(crate) mod ended_marks;
pub(crate) mod flight;
mod lists;
pub(crate) mod party;
pub(crate) mod refusals;
pub(crate) mod run;
pub(crate) mod settings;
pub(crate) mod sibling_routes;
mod standing;
pub(crate) mod step;
pub(crate) mod stopping;
pub(crate) mod task;
pub(crate) mod timers;
pub(crate) mod view;

use crate::engine::application;
use crate::engine::host::Hosting;
use crate::engine::{Peer, Request};
pub(crate) use crate::vocabulary::{CoreEvent, HoldingsNeed, Limits, Output, Timer, ToolKind};
use crate::{
    CallHolder, CallKey, CallPart, Core, RoutedCall,
    engine::party::{In as PartyIn, Out as PartyOut},
    routing::{
        children::{route_account, route_fleet, tag_account, tag_fleet},
        effect::note::route_notes,
        party::people::{route_people, sign_in},
        run::{
            calls::route_named_answer,
            delegation::{route_period, route_start_recurring},
            preparation::{
                plan_brief, plan_preparation, route_activate, route_preparation_failed, start_brief, workspace_ready,
            },
        },
        task::{route_person_task, route_tasks, tag_task_outputs},
        view::routes::{open, route_view},
    },
};
pub(crate) use crate::{
    routing::{run::calls::named_propose, view::marks::finish_watches},
    vocabulary::Work,
};
use alloc::boxed::Box;
use jig_domain_accounts as accounts;
use jig_domain_authority as authority;
use jig_domain_contract::ops::{Actor, Op};
use jig_domain_notes as notes;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use jig_domain_views as views;
use skein_lib::{Env, List, Queue, ReplyTo, Token};

/// Only a widening replaces the funder (jig/docs/design/domain/authority-budgets.md, 1).
pub(crate) fn amendment_funder(
    core: &Core,
    before: &tasks::Authority,
    amendment: &tasks::Amendment,
    giver: tasks::Funder,
) -> Option<tasks::Funder> {
    let after = amendment.authority.as_ref()?;
    let before = crate::translate::tasks_authority(before);
    let after = crate::translate::tasks_authority(after);
    if authority::at_most(&after, &before, &core.authority.rules().implies) { None } else { Some(giver) }
}

/// A widening through a gathering draws from that gathering, not the maker.
pub(crate) fn task_amendment_funder(
    core: &Core,
    by: u64,
    target: &tasks::TaskRecord,
    amendment: &tasks::Amendment,
) -> Option<tasks::Funder> {
    let giver = match core.tasks.amendment_gathering(target.number, by) {
        Some(gathering) => gathering.number,
        None => by,
    };
    amendment_funder(core, &target.authority, amendment, tasks::Funder::Task(giver))
}

impl Core {
    /// Retain a numbered connector call until its translated answer arrives.
    #[must_use]
    pub(crate) fn reserve_connector_call(&mut self, key: CallKey) -> bool {
        self.start_runtime_input();
        self.calls.reserve_call(key, CallHolder::Application)
    }

    /// Retain a connector subscription's task-hub continuation with its named call.
    #[must_use]
    pub(crate) fn reserve_connector_subscription(
        &mut self,
        token: Token,
        key: CallKey,
        subscription: u64,
        connector: u16,
        topic: u64,
    ) -> Option<Token> {
        self.start_runtime_input();
        if !self.calls.reserve_call(key, CallHolder::Routed) {
            return None;
        }
        Some(self.flights.fly_call(token, RoutedCall::Subscribe { key, subscription, topic: Some((connector, topic)) }))
    }
}

/// Person choice retained only while the task child decides its exact revision.
#[derive(PartialEq, Eq, Hash, Debug)]
pub(crate) struct PersonEscalation {
    pub(crate) request: Token,
    pub(crate) requester: u64,
    pub(crate) person: u64,
    pub(crate) project: u32,
    pub(crate) task: u64,
    pub(crate) revision: u64,
    pub(crate) decision: people::EscalationDecision,
    pub(crate) notice: Option<tasks::Message>,
}

#[derive(Hash, Debug, PartialEq, Eq)]
pub(crate) enum CreationBy {
    Person,
    Standing { name: Option<Box<[u8]>> },
}

#[derive(Hash, Debug)]
pub(crate) enum CreationKind {
    Batch {
        by: CreationBy,
        beneath: Option<u64>,
        person: u64,
        given: Option<people::Given>,
        stubs: Box<[tasks::Stub]>,
        executors: Box<[tasks::Executor]>,
    },
    Propose {
        person: u64,
        reason: Box<[u8]>,
        to: u32,
        stubs: Box<[tasks::Stub]>,
    },
}

/// A party's batch waiting for the task child's make result.
#[derive(Hash, Debug, PartialEq, Eq)]
pub(crate) struct Made {
    pub by: CreationBy,
    pub first: u64,
    pub given: Option<people::Given>,
    pub stubs: Box<[tasks::Stub]>,
    pub dependencies: Option<party::batch_reads::Admission>,
    pub executors: Box<[tasks::Executor]>,
}

/// One person task pending all numbered connector holdings in this decision.
#[derive(Hash, Debug)]
pub(crate) struct Creation {
    kind: CreationKind,
    root: Option<u64>,
    members: Box<[tasks::New]>,
    symbols: Box<[Box<[people::Symbol]>]>,
    at: usize,
    remaining: u32,
    holdings: List<tasks::Holding>,
    answered: List<u16>,
    failed: bool,
    refused: Option<crate::HoldingsRefusal>,
}

#[derive(Hash, Debug)]
pub(crate) struct DelegateCreation {
    key: CallKey,
    kind: BatchKind,
    members: Box<[tasks::New]>,
    remaining: u32,
    answered: List<u16>,
    failed: bool,
    refused: Option<crate::HoldingsRefusal>,
}

#[derive(Hash, Debug)]
enum BatchKind {
    Delegation { stubs: Box<[tasks::Stub]>, given: Option<people::Given>, checked: Box<[tasks::Executor]> },
    Proposal { reason: Box<[u8]>, as_holder: bool },
}

#[derive(Hash, Debug)]
pub(crate) struct ProcedureCreation {
    task: u64,
    step: u64,
    decision: tasks::ProcedureDecision,
    members: Box<[tasks::New]>,
    checked: Box<[tasks::Executor]>,
    remaining: u32,
    answered: List<u16>,
    failed: bool,
    refused: Option<crate::HoldingsRefusal>,
}

impl Core {
    /// Build the act for a translated call, in its task's project.
    #[must_use]
    pub fn run_act(&self, call: CallKey, reply: ReplyTo, op: Op, carrying: Option<crate::Carrying>) -> Option<Hosting> {
        let project = self.tasks.task(call.task)?.project;
        let act = crate::vocabulary::run_act(call, reply, project, op);
        Some(Hosting::Act { act: Box::new(act), carrying, models: Box::new([]) })
    }

    /// Answer the asker's question as this conversation, for a host-tool call the application judged.
    #[must_use]
    pub fn run_answer(
        &self,
        call: CallKey,
        reply: ReplyTo,
        asker: u64,
        question: u64,
        words: Box<[u8]>,
    ) -> Option<Hosting> {
        let project = self.tasks.task(call.task)?.project;
        Some(Hosting::ApplicationAnswer { to: reply, key: call, project, asker, question, words })
    }

    /// Build the act that asks this conversation's person about one question, for a judged host call.
    #[must_use]
    pub fn run_card(
        &self,
        call: CallKey,
        reply: ReplyTo,
        asker: u64,
        question: u64,
        words: Box<[u8]>,
    ) -> Option<Hosting> {
        let project = self.tasks.task(call.task)?.project;
        Some(Hosting::ApplicationCard { to: reply, key: call, project, asker, question, words })
    }

    /// The question a live task serves as a card.
    #[must_use]
    pub fn card_link(&self, task: u64) -> Option<tasks::CardLink> {
        self.tasks.task(task)?.card
    }

    /// The conversation's live delegates that are cards.
    #[must_use]
    pub fn live_cards(&self, conversation: u64) -> List<u64> {
        self.tasks.live_cards(conversation)
    }

    /// Check a named run call against its live task and policy before routing it.
    #[must_use]
    pub fn authorize_tool(&self, key: CallKey, kind: ToolKind) -> Option<CallPart> {
        let Some(task) = self.tasks.task(key.task) else {
            return Some(CallPart::ToolDenied {
                answer: authority::Answer::Refuse,
                findings: Box::new([authority::Finding::UnknownProject]),
            });
        };
        let family = self.tool_family(&kind);
        let call = match kind {
            ToolKind::Message { target } => {
                authority::Call::Message { referenced: self.tasks.message_reference(key.task, target) }
            }
            ToolKind::AnswerQuestion { target, question } => authority::Call::Message {
                referenced: self.tasks.message_reference(key.task, target)
                    || self.tasks.question_answer_reference(target, key.task, question),
            },
            ToolKind::DeferHolding => authority::Call::Message { referenced: true },
            ToolKind::DeferQuestion { target, question } => authority::Call::Message {
                referenced: self.tasks.message_reference(key.task, target)
                    || self.tasks.question_defer_reference(target, key.task, question),
            },
            ToolKind::Note { scope } => {
                let scope = match scope {
                    notes::Scope::Deployment => authority::NoteScope::Deployment,
                    notes::Scope::Project { project } if project == task.project => authority::NoteScope::Project,
                    notes::Scope::Goal { project, goal }
                        if project == task.project && Some(goal) == self.note_goal(task) =>
                    {
                        authority::NoteScope::Goal
                    }
                    notes::Scope::Resources { project, connector, pattern } if project == task.project => {
                        let last = match pattern.last {
                            notes::Last::Exact(value) => authority::Last::Exact(value),
                            notes::Last::Open(value) => authority::Last::Open(value),
                        };
                        authority::NoteScope::Resources(authority::ResourceScope {
                            connector,
                            pattern: authority::Pattern { segments: pattern.segments, last },
                        })
                    }
                    notes::Scope::Party { party: person } => return party::authorize_note(self, key, person),
                    notes::Scope::Project { .. } | notes::Scope::Goal { .. } | notes::Scope::Resources { .. } => {
                        return Some(CallPart::ToolDenied {
                            answer: authority::Answer::Refuse,
                            findings: Box::new([authority::Finding::Scope { source: authority::Source::Task }]),
                        });
                    }
                };
                authority::Call::Note(scope)
            }
            ToolKind::Recall { by } => {
                let readable = match by {
                    notes::Recall::Name { .. } => true,
                    notes::Recall::Search { scopes, .. } => {
                        let mut readable = true;
                        for scope in &scopes {
                            if !self.note_readable(key.task, scope) {
                                readable = false;
                            }
                        }
                        readable
                    }
                };
                if !readable {
                    return Some(CallPart::ToolDenied {
                        answer: authority::Answer::Refuse,
                        findings: Box::new([authority::Finding::Scope { source: authority::Source::Task }]),
                    });
                }
                authority::Call::Tool
            }
            ToolKind::Delegate
            | ToolKind::MarkRead
            | ToolKind::Control
            | ToolKind::Decide
            | ToolKind::Propose
            | ToolKind::Subscribe
            | ToolKind::Effect
            | ToolKind::Read
            | ToolKind::Ask
            | ToolKind::Settings => authority::Call::Tool,
        };
        let mut why = Queue::uncapped();
        let answer = authority::check_call(
            &self.authority,
            &authority::CallAsk {
                project: task.project,
                authority: crate::translate::tasks_authority(&task.authority),
                family,
                call,
            },
            &mut why,
        );
        if answer == authority::Answer::Allow {
            return None;
        }
        let mut findings = List::with_capacity(why.len());
        for _ in 0..why.len() {
            findings.push(why.pop().expect("finding count")).expect("finding room");
        }
        Some(CallPart::ToolDenied { answer, findings: findings.into_boxed() })
    }

    pub(crate) fn tool_family(&self, kind: &ToolKind) -> authority::Tools {
        use crate::ToolFamily;
        match kind.family() {
            ToolFamily::Delegate => self.settings.configured().tools.delegate,
            ToolFamily::Message => self.settings.configured().tools.message,
            ToolFamily::Control => self.settings.configured().tools.control,
            ToolFamily::Decide => self.settings.configured().tools.decide,
            ToolFamily::Propose => self.settings.configured().tools.propose,
            ToolFamily::Subscribe => self.settings.configured().tools.subscribe,
            ToolFamily::Effect => self.settings.configured().tools.effect,
            ToolFamily::Note => self.settings.configured().tools.note,
            ToolFamily::Recall => self.settings.configured().tools.recall,
            ToolFamily::Read => self.settings.configured().tools.read,
            ToolFamily::Settings => authority::Tools(self.settings.configured().tools.settings),
            ToolFamily::Ask => self.settings.configured().tools.ask,
        }
    }

    /// A named recall may read only notes in this task's project and goal, or deployment notes.
    #[must_use]
    pub fn note_readable(&self, task: u64, scope: &notes::Scope) -> bool {
        let Some(row) = self.tasks.task(task) else { return false };
        match scope {
            notes::Scope::Party { party: person } => party::note_readable(self, task, *person),
            notes::Scope::Deployment => true,
            notes::Scope::Project { project } | notes::Scope::Resources { project, .. } => *project == row.project,
            notes::Scope::Goal { project, goal } => *project == row.project && Some(*goal) == self.note_goal(row),
        }
    }
}

/// The parent caller held while the notes child reads its store pages.
#[derive(Hash, Debug)]
pub(crate) enum NoteRoute {
    Deletion { project: u32 },
    Call { to: ReplyTo, key: CallKey, records: Box<[u64]>, is_now: bool },
    CheckNow { to: ReplyTo, key: CallKey, write: Box<run::now::Write> },
    Person { request: Token },
    Brief { task: u64 },
    Preferences { task: u64 },
    Now { task: u64 },
    AbandonedPreparation,
}

impl Core {
    pub(crate) fn begin_note_route(&mut self, route: NoteRoute) -> Token {
        self.flights.fly(flight::Flight::Note(route))
    }
}

/// Route one entrance and each sibling continuation within one core decision.
pub(crate) fn step(core: &mut Core, env: &Env<Limits>, event: CoreEvent) -> Queue<Output> {
    if let CoreEvent::Application(application::In::Status { request }) = event {
        let mut out = Queue::with_capacity(1);
        out.push(Output::Port(Request::Now(Peer::Application(application::Out::Status {
            request,
            deployment: Box::new(core.counters.deployment()),
            transcript_bytes: core.transcript_bytes(),
            header_pending: core.counters.dirty(),
        }))));
        return out;
    }
    core.start_input();
    let phase = core.start_phase();
    #[expect(clippy::wildcard_enum_match_arm, reason = "only restore entrances and kind installation need validation")]
    match &event {
        CoreEvent::Tasks(tasks::Event::Kinds { .. }) => unreachable!("connector kinds are declared at construction"),
        _ if core.start_failure().is_some() => return Queue::uncapped(),
        CoreEvent::Account(accounts::Event::Want) if phase.is_some() => return want_accounts(core, env),
        CoreEvent::Account(accounts::Event::Restore { .. })
        | CoreEvent::People(people::Event::Restore { .. })
        | CoreEvent::Tasks(tasks::Event::Restore { .. })
            if phase.is_some() =>
        {
            assert!(core.start_loading(), "rows load before Link and outside a seed commit");
        }
        _ => {}
    }
    decide(core, env, event)
}

/// Store completions take the same decision entrance, including during stopping.
pub(crate) fn step_store(core: &mut Core, env: &Env<Limits>, input: crate::engine::store::In) -> Queue<Output> {
    use crate::engine::store::In;
    let event = match input {
        In::Loaded { load, result } => {
            if !crate::loads::awaited(core, load) {
                return Queue::uncapped();
            }
            CoreEvent::StoreLoaded { load, result }
        }
        In::Fill { bytes } => {
            if hold_store_report(core) {
                if !core.stopping() && core.start_failure().is_none() {
                    core.lifecycle.script_mut().report_fill(bytes);
                }
                return Queue::uncapped();
            }
            CoreEvent::StoreFill { bytes }
        }
        In::Census(value) => {
            if hold_store_report(core) {
                if !core.stopping() && core.start_failure().is_none() {
                    core.lifecycle.script_mut().report_census(value);
                }
                return Queue::uncapped();
            }
            CoreEvent::StoreCensus(value)
        }
        In::Opened { .. } | In::Switched => return Queue::uncapped(),
    };
    step(core, env, event)
}

fn hold_store_report(core: &Core) -> bool {
    use crate::start::Phase;
    match core.start_phase() {
        Some(
            Phase::LoadCore
            | Phase::LoadInbox
            | Phase::RestoreConnector { .. }
            | Phase::Link
            | Phase::Sweep
            | Phase::Switch
            | Phase::Wires,
        ) => true,
        Some(Phase::AdoptRuns | Phase::Open) | None => false,
    }
}

pub(crate) fn step_connector(
    core: &mut Core,
    env: &Env<Limits>,
    jig_domain_contract::Connector(connector): jig_domain_contract::Connector,
    up: jig_domain_contract::Up,
) -> Queue<Output> {
    use jig_domain_contract::{Up, effects, lifecycle};
    match up {
        Up::Lifecycle(lifecycle::Up::Adopt { .. }) => {
            unreachable!("adoption preflight is answered by the engine port")
        }
        Up::Effects(request @ effects::Up::Owner { .. }) => {
            // Giving a staging owner does not run the decision's other continuations.
            crate::effects::up(core, env, &mut Queue::uncapped(), connector, request)
        }
        Up::Lifecycle(lifecycle::Up::Done { stage }) => {
            let mut out = Queue::uncapped();
            match stage {
                lifecycle::RestartStage::Restored => {}
                lifecycle::RestartStage::ReadAfresh | lifecycle::RestartStage::Settled => {
                    let was_caught_up = core.caught_up(connector);
                    core.catch_up_done(connector, stage);
                    if !was_caught_up && core.caught_up(connector) {
                        out.push(Output::Port(Request::Now(Peer::Application(application::Out::CaughtUp {
                            connector,
                        }))));
                    }
                }
            }
            out
        }
        Up::Topics(up) => {
            if !take_connector_input(core) {
                return Queue::uncapped();
            }
            step_topics(core, env, connector, up)
        }
        up @ (Up::Lifecycle(
            lifecycle::Up::Released { .. }
            | lifecycle::Up::Adopted { .. }
            | lifecycle::Up::Decided { .. }
            | lifecycle::Up::Collaborators { .. },
        )
        | Up::Resources(_)
        | Up::Effects(_)
        | Up::Parts(_)
        | Up::Procedures(_)
        | Up::Projections(_)
        | Up::Settings(_)
        | Up::Requests(_)
        | Up::Act { .. }) => {
            if !take_connector_input(core) {
                return Queue::uncapped();
            }
            decide(core, env, CoreEvent::Connector(connector, up))
        }
    }
}

fn take_connector_input(core: &mut Core) -> bool {
    core.start_input();
    core.start_failure().is_none()
}

fn step_topics(
    core: &mut Core,
    env: &Env<Limits>,
    connector: u16,
    up: jig_domain_contract::topics::Up,
) -> Queue<Output> {
    use jig_domain_contract::{Ask, Up, topics};
    // These exchanges replace acquiring a number or a flight in place. They
    // do not advance unrelated work before the connector preflights its row.
    let answer = match up {
        topics::Up::NumberTopic { request, task } => effect::topics::number_topic(core, request, task),
        topics::Up::NumberCall { request, reply, key } => effect::topics::number_call(core, request, reply, key),
        topics::Up::ReserveCall { request, reply, key, subscription, topic } => {
            match core.reserve_connector_subscription(reply.into_token(), key, subscription, connector, topic) {
                Some(reply) => topics::Ask::CallReserved { request, reply },
                None => topics::Ask::Refused { request },
            }
        }
        up @ (topics::Up::Subscribe { .. }
        | topics::Up::Unsubscribe { .. }
        | topics::Up::News { .. }
        | topics::Up::Hold { .. }
        | topics::Up::Settle { .. }
        | topics::Up::Defer { .. }
        | topics::Up::Notice { .. }) => return decide(core, env, CoreEvent::Connector(connector, Up::Topics(up))),
    };
    let mut out = Queue::uncapped();
    out.push(Output::Port(Request::Ask(jig_domain_contract::Connector(connector), Ask::Topics(answer))));
    out
}

fn decide(core: &mut Core, env: &Env<Limits>, event: CoreEvent) -> Queue<Output> {
    let decision = Decision::begin(core, env);
    let mut work = Queue::uncapped();
    let out = step_one(core, env, event, &mut work);
    decision.drain(core, env, work, out)
}

/// The host output drain feeds back work after start filtering, not another port input.
pub(crate) fn host_follow_up(core: &mut Core, env: &Env<Limits>, first: Work) -> Queue<Output> {
    core.start_input();
    if core.start_failure().is_some() {
        return Queue::uncapped();
    }
    decide_work(core, env, first)
}

pub(crate) fn decide_work(core: &mut Core, env: &Env<Limits>, first: Work) -> Queue<Output> {
    let decision = Decision::begin(core, env);
    let mut work = Queue::uncapped();
    let out = step_work(core, env, first, &mut work);
    decision.drain(core, env, work, out)
}

struct Decision {
    oldest: u32,
    remaining: u32,
}

impl Decision {
    fn begin(core: &mut Core, env: &Env<Limits>) -> Self {
        let oldest = core.settings.current().oldest;
        core.decision.set_clock(env.now, env.wall);
        // The first dispatch takes one route; only its continuations need queuing.
        let remaining = env.limits.routes.checked_sub(1).expect("sibling_routes_drained");
        Self { oldest, remaining }
    }

    fn drain(self, core: &mut Core, env: &Env<Limits>, mut work: Queue<Work>, mut out: Queue<Output>) -> Queue<Output> {
        drain_siblings(core, env, &mut work, &mut out, self.remaining, true);
        crate::loads::resume_waiting(core, &env.limits, &mut out);
        crate::runs::waits::alarm::refresh(core);
        core.finish_extent(self.oldest, &mut out);
        core.start_collect_failure();
        if core.start_failure().is_some() {
            return Queue::uncapped();
        }
        core.decision.judgements_mut().issued(&out);
        out
    }
}

pub(crate) fn drain_siblings(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    out: &mut Queue<Output>,
    remaining: u32,
    resume_notes: bool,
) {
    out.raise(u32::MAX);
    for _ in 0..remaining {
        // A resumed preparation may be stale or need no notes operation.
        // Drain its continuations before waking the next waiter while notes is idle.
        if resume_notes
            && work.is_empty()
            && !effect::note::charter::resume(core, work)
            && !core.stopping()
            && !core.settling()
        {
            effect::note::resume_brief(core, work);
        }
        let Some(next) = work.pop() else { break };
        let mut batch = step_work(core, env, next, work);
        if out.is_empty() {
            batch.raise(out.capacity());
            *out = batch;
        } else {
            for _ in 0..batch.len() {
                let request = batch.pop().expect("core route output count");
                out.push(request);
            }
        }
    }
    assert!(work.is_empty(), "sibling_routes_drained");
}

/// Want every configured account once, after the restart has restored the core's own ranges.
pub(crate) fn want_accounts(core: &mut Core, env: &Env<Limits>) -> Queue<Output> {
    core.start_input();
    if let Some(phase) = core.start_phase() {
        assert!(phase == crate::start::Phase::Link, "account wants attach after all loading");
        assert!(!core.accounts.restore_finished(), "account wants link once");
    }
    let oldest = core.settings.current().oldest;
    core.decision.set_clock(env.now, env.wall);
    let mut work = Queue::uncapped();
    let mut out = route_account(core, env, &mut work, accounts::Event::Want);
    assert!(work.is_empty(), "wanting the accounts answers no party");
    crate::runs::waits::alarm::refresh(core);
    core.finish_extent(oldest, &mut out);
    if core.start_phase().is_some() {
        let mut writes = Queue::uncapped();
        for _ in 0..out.len() {
            let request = out.pop().expect("bounded restored accounts output");
            match request {
                Output::Port(Request::Write(_)) => writes.push(request),
                Output::Port(
                    Request::Ask(..)
                    | Request::AskApplication(_)
                    | Request::AskDecided(..)
                    | Request::Held(_)
                    | Request::Now(_),
                )
                | Output::Host(_) => {
                    core.lifecycle.script_mut().hold(request);
                }
            }
        }
        core.start_collect_failure();
        return writes;
    }
    core.decision.judgements_mut().issued(&out);
    out
}

fn takes_connector_resource(phase: crate::start::Phase, connector: u16) -> bool {
    match phase {
        crate::start::Phase::RestoreConnector { connector: expected } => connector == expected,
        crate::start::Phase::AdoptRuns | crate::start::Phase::Open => true,
        crate::start::Phase::LoadCore
        | crate::start::Phase::LoadInbox
        | crate::start::Phase::Link
        | crate::start::Phase::Sweep
        | crate::start::Phase::Switch
        | crate::start::Phase::Wires => false,
    }
}

pub(crate) fn start_task_outputs(
    core: &mut Core,
    env: &Env<Limits>,
    child: Queue<tasks::Request>,
    out: &mut Queue<Output>,
) {
    let mut routed = tag_task_outputs(core, env, child);
    core.decision.judgements_mut().issued(&routed);
    for _ in 0..routed.len() {
        let request = routed.pop().expect("bounded restored task outputs");
        out.push(request);
    }
}

/// Resume the fleet's next held placement or relay through the core's sibling routes.
pub(crate) fn resume_fleet(core: &mut Core, env: &Env<Limits>) -> Queue<Output> {
    core.start_runtime_input();
    let oldest = core.settings.current().oldest;
    core.decision.set_clock(env.now, env.wall);
    if core.stopping() {
        return stopping::empty();
    }
    let mut child = Queue::uncapped();
    step::resume_fleet(core, env, &mut child);
    if !child.is_empty() {
        core.touch_deployment();
        core.touch_run_waits();
    }
    let mut work = Queue::uncapped();
    let mut out = tag_fleet(core, env, &mut work, child);
    assert!(work.is_empty(), "fleet resumption produces no sibling continuations");
    crate::admission::deletion::advance(core, env, &mut out);
    crate::loads::resume_waiting(core, &env.limits, &mut out);
    crate::reads::resume_waiting(core, env, &mut out);
    crate::runs::waits::alarm::refresh(core);
    core.finish_extent(oldest, &mut out);
    core.decision.judgements_mut().issued(&out);
    out
}

fn step_work(core: &mut Core, env: &Env<Limits>, next: Work, work: &mut Queue<Work>) -> Queue<Output> {
    let next = match stopping::gate_work(core, next) {
        Ok(next) => next,
        Err(answer) => return answer,
    };
    match next {
        Work::RunCallEnded { key, identity } => view::routes::run_call_ended(core, env, key, identity),
        Work::Answer { run, attempt, worker, terminal } => {
            run::payloads::route_answer(core, &env.limits, work, run, attempt, *terminal, worker)
        }
        Work::Tasks(event) => dispatch_tasks(core, env, work, event),
        Work::CloseForPerson { request, task, operations, context } => {
            party::deployment_acts::apply_close(core, env, work, request, task, operations, context)
        }
        Work::RecheckBudgetsOff => {
            let mut out = Queue::uncapped();
            for view in core.tasks.view_tasks() {
                // Rerouting can wake another proposer and advance its row revision.
                if let Some(event) = core.proposal_recheck(&env.limits, view.number, env.wall, true) {
                    let mut routed = route_tasks(core, env, work, event);
                    while let Some(output) = routed.pop() {
                        out.push(output);
                    }
                }
            }
            out
        }
        Work::People(event) => dispatch_people(core, env, work, event),
        Work::Fleet(event) => dispatch_fleet(core, env, work, event),
        Work::Account(event) => route_account(core, env, work, event),
        Work::Notes(event) => route_notes(core, env, work, event),
        Work::EffectStart { owner, connector, origin } => crate::effects::start(core, env, owner, connector, origin),
        Work::ObserveFundingPeriod { project, period, next, before } => {
            let mut out = dispatch_tasks(core, env, work, tasks::Event::PeriodNext { project, period, next });
            core.tell_funding_period_change(project, period, before, &mut out);
            out
        }
        Work::MoveStanding { project, preferred, period } => {
            standing::move_leavers(core, env, project, preferred, period)
        }
        Work::Activate(context) => route_activate(core, env, work, context),
        Work::Connector(connector, up) => connectors::step(core, env, work, connector, up),
        Work::Resources(batch) => {
            let mut out = task::resume_resources(core, env, work, batch);
            crate::admission::deletion::advance(core, env, &mut out);
            out
        }
        Work::PlanPreparation { task, moved } => plan_preparation(core, env, work, task, moved),
        Work::WorkspaceReady { task } => workspace_ready(core, env, work, task),
        Work::StartBrief { task } => start_brief(core, env, work, task),
        Work::BriefNotes { task, lines, more } => plan_brief(core, env, work, task, lines, more),
        Work::PreparationFailed { task, failure } => route_preparation_failed(core, work, task, failure),
        Work::Forget { owner } => crate::reads::forget::forget(core, env.wall, work, &owner),
    }
}

#[expect(clippy::too_many_lines, reason = "one exhaustive dispatcher for core events")]
fn step_one(core: &mut Core, env: &Env<Limits>, event: CoreEvent, work: &mut Queue<Work>) -> Queue<Output> {
    let event = match stopping::gate(core, event) {
        Ok(event) => event,
        Err(answer) => return answer,
    };
    match event {
        CoreEvent::Application(input) => route_application(core, env, work, input),
        CoreEvent::StoreLoaded { load, result } => crate::loads::loaded(core, env, work, load, result),
        CoreEvent::StoreFill { bytes } => {
            core.store.report_fill(bytes);
            stopping::empty()
        }
        CoreEvent::StoreCensus(value) => {
            core.store.report_census(value);
            core.touch_deployment();
            stopping::empty()
        }
        CoreEvent::Connector(connector, up) => connectors::step(core, env, work, connector, up),
        CoreEvent::Act { act, carrying, models }
        | CoreEvent::Party(PartyIn::Act { act, carrying, models })
        | CoreEvent::Hosting(Hosting::Act { act, carrying, models }) => match act.by {
            Actor::Party { .. } => party::acts::start(core, env, work, act, carrying, models),
            Actor::Run { .. } => run::calls::act(core, env, work, *act, carrying, &models, false),
            Actor::Deployment { .. } => party::deployment_acts::start(core, env, work, None, act, carrying, models),
            Actor::Procedure { task, step } => refuse_procedure_act(core, task, step, carrying),
        },
        CoreEvent::Hosting(Hosting::ApplicationCard { to, key, project, asker, question, words }) => {
            run::calls::card(core, env, run::Call { to, key }, project, tasks::CardLink { asker, question }, words)
        }
        CoreEvent::Hosting(Hosting::ApplicationAnswer { to, key, project, asker, question, words }) => {
            let op = Op::Message { task: asker, kind: tasks::MessageKind::Answer { question }, words };
            let act = crate::vocabulary::run_act(key, to, project, op);
            run::calls::act(core, env, work, act, None, &[], true)
        }
        CoreEvent::EffectStart { owner, connector, origin } => {
            crate::effects::start(core, env, owner, connector, origin)
        }
        CoreEvent::Hosting(Hosting::Subscribe { to, key, connector, topic, resources }) => {
            effect::topics::subscribe(core, env, work, to, key, (connector, topic), &resources)
        }
        CoreEvent::Party(PartyIn::SignIn { reply_to, .. }) if !core.ready() => {
            let mut out = Queue::uncapped();
            out.push(Output::Port(Request::Held(Peer::Party(PartyOut::Reply {
                to: reply_to,
                reply: people::Reply::Again(people::Again::NotReady),
            }))));
            out
        }
        CoreEvent::Party(PartyIn::SignIn { until, reply_to, identity, held }) => {
            sign_in(core, env, work, reply_to, identity, held, until)
        }
        CoreEvent::Party(PartyIn::PublicRead { reply, read }) => crate::public::reads::start(core, reply, read),
        CoreEvent::PublicResume { read } => crate::public::reads::durable(core, env, read),
        CoreEvent::Read { reader, read }
        | CoreEvent::Party(PartyIn::Read { reader, read })
        | CoreEvent::Hosting(Hosting::Read { reader, read }) => crate::reads::start(core, env, work, reader, read),
        CoreEvent::Party(PartyIn::ReadFacts { .. }) => unreachable!("facts are read without advancing work"),
        CoreEvent::Party(PartyIn::WatchTaskForApplication { task, party, account }) => {
            crate::reads::application_watch::open(core, task, party, account)
        }
        CoreEvent::Party(PartyIn::UnwatchTaskForApplication { task }) => {
            core.watches.application_mut().close(task);
            Queue::uncapped()
        }
        CoreEvent::Party(PartyIn::Watch { watcher, sign_in, subject, window }) => {
            open(core, env, watcher, sign_in, subject, window)
        }
        CoreEvent::Party(PartyIn::WatchRun { watcher, sign_in, task, turn, offset }) => {
            view::routes::open_run(core, env, watcher, sign_in, task, turn, offset)
        }
        CoreEvent::Party(PartyIn::Unwatch { watcher }) => {
            let Some(watcher) = core.flights.watch_flight_id(watcher) else {
                let mut out = Queue::uncapped();
                out.push(Output::Port(Request::Held(Peer::Party(PartyOut::WatchEnded {
                    watcher,
                    why: views::End::Unwatched,
                }))));
                return out;
            };
            route_view(core, env, views::Event::EndWatch { watcher, end: views::End::Unwatched })
        }
        CoreEvent::Party(PartyIn::Delivered { watcher }) => {
            let Some(watcher) = core.flights.watch_flight_id(watcher) else { return Queue::uncapped() };
            route_view(core, env, views::Event::Delivered { watcher })
        }
        CoreEvent::Party(PartyIn::StreamDelivered { watcher }) => {
            let Some(watcher) = core.flights.watch_flight_id(watcher) else { return Queue::uncapped() };
            view::routes::stream_delivered(core, env, watcher)
        }
        CoreEvent::RunCall { run, attempt, call } => view::routes::run_call(core, env, run, attempt, call),
        CoreEvent::RunBackground { channel, run, attempt, change } => {
            if core.fleet.owns_attempt(channel, run, attempt) {
                view::routes::run_background(core, env, channel, run, attempt, change)
            } else {
                Queue::uncapped()
            }
        }
        CoreEvent::RunInput { run, attempt, turn, retry, offset, id, tool, input } => {
            let written =
                view::routes::Written { run, turn: views::TurnName { attempt: attempt.raw(), turn, retry }, offset };
            view::routes::run_input(core, env, written, id, tool, input)
        }
        CoreEvent::RunText { run, attempt, turn, retry, offset, text, call } => {
            let written =
                view::routes::Written { run, turn: views::TurnName { attempt: attempt.raw(), turn, retry }, offset };
            view::routes::run_text(core, env, written, text, call)
        }
        CoreEvent::Tasks(event) => dispatch_tasks(core, env, work, event),
        CoreEvent::Party(PartyIn::Whose { reply_to, sign_in }) => {
            route_people(core, env, work, people::Event::Whose { reply_to, sign_in })
        }
        CoreEvent::Party(PartyIn::Renew { reply_to, sign_in }) => {
            route_people(core, env, work, people::Event::Renew { reply_to, sign_in })
        }
        CoreEvent::Party(PartyIn::SignOut { reply_to, sign_in }) => {
            route_people(core, env, work, people::Event::SignOut { reply_to, sign_in })
        }
        CoreEvent::People(event) => dispatch_people(core, env, work, event),
        CoreEvent::Fleet(event) => dispatch_fleet(core, env, work, event),
        CoreEvent::Hosting(Hosting::Decided { to, key, part }) => route_named_answer(core, to, key, part),
        CoreEvent::Hosting(
            Hosting::Assembled(_)
            | Hosting::Answered { .. }
            | Hosting::Rendered { .. }
            | Hosting::Asked { .. }
            | Hosting::RecallLoadedNote { .. }
            | Hosting::ConnectorDecided { .. },
        ) => {
            unreachable!("host continuations enter through the engine")
        }
        CoreEvent::Account(event) => route_account(core, env, work, event),
        CoreEvent::Notes(event) => route_notes(core, env, work, event),
    }
}

fn dispatch_tasks(core: &mut Core, env: &Env<Limits>, work: &mut Queue<Work>, event: tasks::Event) -> Queue<Output> {
    // Guides are an intermediate read in preparation, not a deletion checkpoint.
    if let tasks::Event::RunGuides { .. } = event {
        return route_tasks(core, env, work, event);
    }
    let mut out = route_tasks(core, env, work, event);
    crate::admission::deletion::advance(core, env, &mut out);
    out
}

fn dispatch_people(core: &mut Core, env: &Env<Limits>, work: &mut Queue<Work>, event: people::Event) -> Queue<Output> {
    if let people::Event::Act { .. } = event {
        unreachable!("outside acts enter through CoreEvent::Act or Up::Act");
    }
    route_people(core, env, work, event)
}

fn dispatch_fleet(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    event: jig_domain_fleet::Event,
) -> Queue<Output> {
    let mut out = route_fleet(core, env, work, event);
    crate::admission::deletion::advance(core, env, &mut out);
    out
}

fn route_application(
    core: &mut Core,
    env: &Env<Limits>,
    work: &mut Queue<Work>,
    input: application::In,
) -> Queue<Output> {
    use application::In;
    match input {
        In::Status { .. } | In::EntranceJudged { .. } => unreachable!("local port exchanges do not advance work"),
        In::MoveRecipes { root, recipes } => {
            let mut child = Queue::uncapped();
            let result = match core.tasks.move_recipes(&env.with(env.limits.tasks), root, recipes, &mut child) {
                Ok((revision, changed)) => {
                    if core.tasks.task(root).is_some() {
                        core.touch_task_number(&env.limits, root);
                    } else {
                        // The ended root's query keys belong to its stored row.
                        core.ended_rows_changed();
                    }
                    for task in changed.into_boxed() {
                        core.touch_task_number(&env.limits, task);
                    }
                    Ok(revision)
                }
                Err(why) => Err(why),
            };
            let mut out = tag_task_outputs(core, env, child);
            out.push(Output::Port(Request::Now(Peer::Application(application::Out::RecipesMoved { root, result }))));
            out
        }
        In::Charters { set, followers } => core.take_project_charters(env, set, &followers),
        In::Settling => {
            core.lifecycle.begin_settling();
            stopping::empty()
        }
        In::StartRecurring { .. } | In::Period { .. } if core.settling() => stopping::empty(),
        In::Stopping => stopping::start(core, env, work),
        In::Act { act, carrying, models } => match act.by {
            Actor::Deployment { reply: Some(_), .. } => {
                party::deployment_acts::start(core, env, work, None, act, carrying, models)
            }
            Actor::Procedure { task, step } => refuse_procedure_act(core, task, step, carrying),
            Actor::Deployment { reply: None, .. } | Actor::Party { .. } | Actor::Run { .. } => {
                unused_act_carrying(carrying, Queue::uncapped())
            }
        },
        In::StartRecurring { project, authority, template } => {
            route_start_recurring(core, work, project, authority, template)
        }
        In::PersonTask { seed, executor, llm, spec, contract } => {
            route_person_task(core, work, seed, executor, llm, spec, contract)
        }
        In::Period { project, period, budget, next } => route_period(core, work, project, period, budget, next),
        In::Index { owner, scopes, most } => route_notes(core, env, work, notes::Event::Index { owner, scopes, most }),
        In::Recall { owner, by, page } => route_notes(core, env, work, notes::Event::Recall { owner, by, page }),
        In::EraseCharterNotes { owner, charter } => effect::note::charter::start(core, env, work, owner, charter),
    }
}

fn refuse_procedure_act(core: &Core, task: u64, step: u64, carrying: Option<crate::Carrying>) -> Queue<Output> {
    let out = effect::procedure::refused(
        core,
        task,
        step,
        jig_domain_contract::ops::Why::Refusal(people::Refusal::NotOffered),
    );
    unused_act_carrying(carrying, out)
}

fn unused_act_carrying(carrying: Option<crate::Carrying>, out: Queue<Output>) -> Queue<Output> {
    let carried = match carrying {
        Some(crate::Carrying::Key(value)) => Some(value),
        Some(crate::Carrying::Application { carried, .. }) => carried,
        Some(crate::Carrying::Settings(_) | crate::Carrying::Proposed(_) | crate::Carrying::Model(_)) | None => None,
    };
    application_routes::first(application_routes::number(carried), out)
}

/// Fire one due timer, returning its whole bounded request batch.
#[expect(clippy::too_many_lines, reason = "the timer vocabulary routes each owner's requests exhaustively")]
pub(crate) fn fire(core: &mut Core, env: &Env<Limits>, timer: Timer) -> Queue<Output> {
    if timer == Timer::Advance {
        if core.stopping() {
            return stopping::empty();
        }
        return resume_fleet(core, env);
    }
    core.start_input();
    if !core.ready() {
        return stopping::empty();
    }
    core.decision.set_clock(env.now, env.wall);
    if core.inspection_timer_withheld(timer) {
        return stopping::empty();
    }
    let oldest = core.settings.current().oldest;
    let mut out = match timer {
        Timer::Advance => unreachable!("advance uses the resumption route"),
        Timer::Activate => {
            let Some(context) = core.take_due(env.now, env.wall) else { return stopping::empty() };
            return decide_work(core, env, Work::Activate(context));
        }
        Timer::People => {
            core.watches.release_summary_pace(env.now);
            let mut out = Queue::uncapped();
            step::fire_people(core, env, &mut out);
            let mut work = Queue::uncapped();
            let requests = party::people::tag_people(core, env, out, &mut work);
            assert!(work.is_empty(), "people expirations produce no sibling continuations");
            requests
        }
        Timer::Answers => crate::effects::deadline(core, env),
        Timer::WaitBounds => crate::runs::waits::alarm::fire(core, env),
        Timer::Tasks => {
            let mut out = Queue::uncapped();
            step::fire_tasks(core, env, &mut out);
            tag_task_outputs(core, env, out)
        }
        Timer::Resources => {
            let out = crate::effects::resources::expire(core, env);
            tag_task_outputs(core, env, out)
        }
        Timer::Fleet => {
            let mut out = Queue::uncapped();
            step::fire_fleet(core, env, &mut out);
            if !out.is_empty() {
                core.touch_deployment();
                core.touch_run_waits();
                core.touch_accounts(None);
            }
            let mut work = Queue::uncapped();
            let requests = tag_fleet(core, env, &mut work, out);
            assert!(work.is_empty(), "fleet expirations produce no sibling continuations");
            requests
        }
        Timer::Brief => {
            let mut out = Queue::uncapped();
            step::fire_brief(core, env, &mut out);
            let mut work = Queue::uncapped();
            let mut requests = run::briefs::tag(core, env, &mut work, out);
            let remaining = env.limits.routes.checked_sub(1).expect("sibling_routes_drained");
            drain_siblings(core, env, &mut work, &mut requests, remaining, false);
            requests
        }
        Timer::Retention => {
            let mut out = Queue::uncapped();
            task::erase::scan(core, env, &mut out, task::erase::Select::Retention);
            out
        }
        Timer::Account if !core.accounts.is_due(env.now) => stopping::empty(),
        Timer::Account => {
            let mut out = Queue::uncapped();
            step::fire_accounts(core, env, &mut out);
            let mut changed = false;
            for request in &out {
                match request {
                    accounts::Request::CancelUsage { .. }
                    | accounts::Request::ReadUsage { .. }
                    | accounts::Request::ReadList { .. } => {}
                    accounts::Request::Answer { .. }
                    | accounts::Request::Programs { .. }
                    | accounts::Request::CheckProgram { .. }
                    | accounts::Request::SignOutProgram { .. }
                    | accounts::Request::Component(_)
                    | accounts::Request::Signing(_)
                    | accounts::Request::Granted { .. }
                    | accounts::Request::Save { .. }
                    | accounts::Request::Erase { .. }
                    | accounts::Request::Closed => changed = true,
                }
            }
            if changed {
                core.touch_deployment();
                core.touch_run_waits();
                core.touch_accounts(None);
            }
            let mut work = Queue::uncapped();
            let requests = tag_account(core, env, &mut work, out);
            assert!(work.is_empty(), "an account's alarm answers no party");
            requests
        }
    };
    crate::admission::deletion::advance(core, env, &mut out);
    crate::loads::resume_waiting(core, &env.limits, &mut out);
    crate::runs::waits::alarm::refresh(core);
    core.finish_extent(oldest, &mut out);
    core.decision.judgements_mut().issued(&out);
    out
}

pub(crate) fn tag_ended_mark(
    core: &mut Core,
    env: &Env<Limits>,
    child: Queue<people::Request>,
    work: &mut Queue<Work>,
) -> Queue<Output> {
    party::people::tag_people(core, env, child, work)
}

/// Drain deletion's bounded sibling decisions without a new root input or extent.
pub(crate) fn deletion_people(core: &mut Core, env: &Env<Limits>, event: people::Event, out: &mut Queue<Output>) {
    children::append_people(core, env, event, out);
}

/// Drain deletion's bounded sibling decisions without a new root input or extent.
pub(crate) fn deletion_work(core: &mut Core, env: &Env<Limits>, first: Work, out: &mut Queue<Output>) {
    let previous = core.projects.deletions_mut().route(true);
    let mut work = Queue::uncapped();
    work.push(first);
    for _ in 0..env.limits.routes {
        let Some(next) = work.pop() else { break };
        let mut batch = step_work(core, env, next, &mut work);
        for _ in 0..batch.len() {
            out.push(batch.pop().expect("deletion child output count"));
        }
    }
    assert!(work.is_empty(), "deletion sibling routes drained");
    let _previous = core.projects.deletions_mut().route(previous);
}
