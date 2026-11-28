//! Child entry points and their requests in the core's vocabulary
//! (`domain/engine/README.md`, section 3, and `domain/engine/vocabulary.md`, section 1). A root receives a whole child
//! request batch and routes it within the same decision.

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
pub(crate) mod step;
pub(crate) mod stopping;
pub(crate) mod task;
pub(crate) mod timers;
pub(crate) mod view;

pub use crate::vocabulary::{Event, Held, HoldingsNeed, Limits, Request, Timer, ToolKind};
use crate::{
    CallHolder, CallKey, CallPart, Core, RoutedCall,
    routing::{
        children::{route_account, route_fleet, tag_account, tag_fleet},
        effect::note::route_notes,
        party::people::{route_people, sign_in},
        run::{
            calls::{named_action, route_named_answer, route_refused_payload},
            delegation::{delegate, route_period, route_start_recurring},
            payloads::{route_answer_payload, route_turn_payload},
            preparation::{
                plan_brief, route_activate, route_claim_prepared, route_claim_refused, route_preparation_failed,
                start_brief, workspace_prepared,
            },
        },
        task::{route_connector_repair, route_person_task, route_tasks, tag_task_outputs},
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
use jig_domain_notes as notes;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use jig_domain_views as views;
use skein_lib::{Env, List, Queue, ReplyTo, Token};

use crate::routing::run::turns::route_accepted_turn;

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

impl Core {
    /// Retain a numbered connector call until its translated answer arrives.
    #[must_use]
    pub fn reserve_connector_call(&mut self, key: CallKey) -> bool {
        self.start_runtime_input();
        self.reserve_call(key, CallHolder::Application)
    }

    /// Retain a connector subscription's task-hub continuation with its named call.
    #[must_use]
    pub fn reserve_connector_subscription(
        &mut self,
        token: Token,
        key: CallKey,
        subscription: u64,
        connector: u16,
        topic: u64,
    ) -> Option<Token> {
        self.start_runtime_input();
        if !self.reserve_call(key, CallHolder::Routed) {
            return None;
        }
        Some(self.fly_call(token, RoutedCall::Subscribe { key, subscription, topic: Some((connector, topic)) }))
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

#[derive(Hash, Debug)]
pub(crate) enum CreationKind {
    Batch {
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
    decision: tasks::ProcedureDecision,
    members: Box<[tasks::New]>,
    checked: Box<[tasks::Executor]>,
    remaining: u32,
    answered: List<u16>,
    failed: bool,
    refused: Option<crate::HoldingsRefusal>,
}

impl Core {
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
            ToolKind::Message { target } => authority::Call::Message { referenced: message_reference(task, target) },
            ToolKind::AnswerQuestion { target, question } => authority::Call::Message {
                referenced: message_reference(task, target)
                    || self.tasks.question_answer_reference(target, key.task, question),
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

    fn tool_family(&self, kind: &ToolKind) -> authority::Tools {
        match kind {
            ToolKind::Delegate => self.settings.tools.delegate,
            ToolKind::Message { .. } | ToolKind::AnswerQuestion { .. } | ToolKind::MarkRead => {
                self.settings.tools.message
            }
            ToolKind::Control => self.settings.tools.control,
            ToolKind::Decide => self.settings.tools.decide,
            ToolKind::Propose => self.settings.tools.propose,
            ToolKind::Subscribe => self.settings.tools.subscribe,
            ToolKind::Effect => self.settings.tools.effect,
            ToolKind::Note { .. } => self.settings.tools.note,
            ToolKind::Recall { .. } => self.settings.tools.recall,
            ToolKind::Read => self.settings.tools.read,
            ToolKind::Settings => authority::Tools(self.settings.tools.settings),
            ToolKind::Ask => self.settings.tools.ask,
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
    Call { to: ReplyTo, key: CallKey, records: Box<[u64]> },
    Person { request: Token },
    Brief { task: u64 },
    Preferences { task: u64 },
    Now { task: u64 },
    AbandonedPreparation,
}

/// One task's wait within the live-tasks bound (`limits.tasks.tasks`)
/// (`jig/docs/design/domain/engine/briefs.md`, 2.2).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum NoteBrief {
    Operation,
    /// The tasks child's next Activate returns to the owner's due queue.
    Activation,
}

impl Core {
    pub(crate) fn begin_note_route(&mut self, route: NoteRoute) -> Token {
        self.fly(flight::Flight::Note(route))
    }
}

/// Route one child event and each sibling continuation within one core decision.
pub fn step(core: &mut Core, env: &Env<Limits>, event: Event) -> Queue<Request> {
    core.start_input();
    let phase = core.start_phase();
    #[expect(clippy::wildcard_enum_match_arm, reason = "only restore entrances and kind installation need validation")]
    match &event {
        Event::Tasks(tasks::Event::Kinds { .. }) => unreachable!("connector kinds are declared at construction"),
        _ if core.start_failure().is_some() => return Queue::uncapped(),
        Event::Account(accounts::Event::Want) if phase.is_some() => return want_accounts(core, env),
        Event::Account(accounts::Event::Restore { .. })
        | Event::People(people::Event::Restore { .. })
        | Event::Tasks(tasks::Event::Restore { .. })
            if phase.is_some() =>
        {
            assert!(core.start_loading(), "rows load before Link and outside a seed commit");
        }
        Event::SettingsCommit { .. } if phase.is_some() => unreachable!("the start commits settings itself"),
        _ => {}
    }
    decide(core, env, Work::Event(event))
}

/// Store completions take the same decision entrance, including during stopping.
pub(crate) fn step_store(core: &mut Core, env: &Env<Limits>, input: crate::engine::store::In) -> Queue<Request> {
    use crate::engine::store::In;
    match &input {
        In::Loaded { load, .. } => {
            if !crate::loads::awaited(core, *load) {
                return Queue::uncapped();
            }
        }
        In::Fill { .. } | In::Census(..) => {
            use crate::start::Phase;
            if let Some(
                Phase::LoadCore
                | Phase::LoadInbox
                | Phase::RestoreConnector { .. }
                | Phase::Link
                | Phase::Sweep
                | Phase::Switch
                | Phase::Wires,
            ) = core.start_phase()
            {
                if !core.stopping && core.start_failure().is_none() {
                    match input {
                        In::Fill { bytes } => core.start.fill = Some(bytes),
                        In::Census(value) => core.start.census = Some(value),
                        In::Loaded { .. } | In::Opened { .. } | In::Switched => {
                            unreachable!("only reports wait for adoption")
                        }
                    }
                }
                return Queue::uncapped();
            }
        }
        In::Opened { .. } | In::Switched => return Queue::uncapped(),
    }
    core.start_input();
    if core.start_failure().is_some() {
        return Queue::uncapped();
    }
    decide(core, env, Work::Store(input))
}

pub(crate) fn step_connector(
    core: &mut Core,
    env: &Env<Limits>,
    jig_domain_contract::Connector(connector): jig_domain_contract::Connector,
    up: jig_domain_contract::Up,
) -> Queue<Request> {
    if let jig_domain_contract::Up::Lifecycle(jig_domain_contract::lifecycle::Up::Done { stage }) = up {
        use jig_domain_contract::lifecycle::RestartStage;
        match stage {
            RestartStage::Restored => {}
            RestartStage::ReadAfresh | RestartStage::Settled => core.catch_up_done(connector, stage),
        }
        return Queue::uncapped();
    }
    core.start_input();
    if core.start_failure().is_some() {
        return Queue::uncapped();
    }
    decide(core, env, Work::Connector(connector, up))
}

fn decide(core: &mut Core, env: &Env<Limits>, first: Work) -> Queue<Request> {
    let oldest = core.current.oldest;
    core.run_now = env.now;
    core.run_wall = env.wall;
    // The input takes the first route; only its continuations need queuing.
    let remaining = env.limits.routes.checked_sub(1).expect("sibling_routes_drained");
    let mut work = Queue::uncapped();
    let mut out = step_work(core, env, first, &mut work);
    out.raise(u32::MAX);
    for _ in 0..remaining {
        // A resumed preparation may be stale or need no notes operation.
        // Drain its continuations before waking the next waiter while notes is idle.
        if work.is_empty() && !core.stopping && !core.settling {
            effect::note::resume_brief(core, &mut work);
        }
        let Some(next) = work.pop() else { break };
        let mut batch = step_work(core, env, next, &mut work);
        if out.is_empty() {
            batch.raise(out.capacity());
            out = batch;
        } else {
            for _ in 0..batch.len() {
                let request = batch.pop().expect("core route output count");
                out.push(request);
            }
        }
    }
    assert!(work.is_empty(), "sibling_routes_drained");
    crate::loads::resume_waiting(core, &env.limits, &mut out);
    crate::runs::waits::alarm::refresh(core, env);
    core.finish_extent(oldest, &mut out);
    core.start_collect_failure();
    if core.start_failure().is_some() {
        return Queue::uncapped();
    }
    core.judgements.issued(&out);
    out
}

/// Want every configured account once, after the restart has restored the core's own ranges.
pub fn want_accounts(core: &mut Core, env: &Env<Limits>) -> Queue<Request> {
    core.start_input();
    if let Some(phase) = core.start_phase() {
        assert!(phase == crate::start::Phase::Link, "account wants attach after all loading");
        assert!(!core.accounts.restore_finished(), "account wants link once");
    }
    let oldest = core.current.oldest;
    core.run_now = env.now;
    core.run_wall = env.wall;
    let mut work = Queue::uncapped();
    let mut out = route_account(core, env, &mut work, accounts::Event::Want);
    assert!(work.is_empty(), "wanting the accounts answers no party");
    crate::runs::waits::alarm::refresh(core, env);
    core.finish_extent(oldest, &mut out);
    if core.start_phase().is_some() {
        let mut writes = Queue::uncapped();
        for _ in 0..out.len() {
            let request = out.pop().expect("bounded restored accounts output");
            match request {
                Request::Write(_) => writes.push(request),

                Request::ProjectMade { .. } | Request::Ask { .. } | Request::Held(_) | Request::Now(_) => {
                    core.start.held.push(request);
                }
            }
        }
        core.start_collect_failure();
        return writes;
    }
    core.judgements.issued(&out);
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
    out: &mut Queue<Request>,
) {
    let mut routed = tag_task_outputs(core, env, child);
    core.judgements.issued(&routed);
    for _ in 0..routed.len() {
        let request = routed.pop().expect("bounded restored task outputs");
        out.push(request);
    }
}

/// Resume the fleet's next held placement or relay through the core's sibling routes.
pub fn resume_fleet(core: &mut Core, env: &Env<Limits>) -> Queue<Request> {
    core.start_runtime_input();
    let oldest = core.current.oldest;
    core.run_now = env.now;
    core.run_wall = env.wall;
    if core.stopping {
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
    crate::runs::waits::alarm::refresh(core, env);
    core.finish_extent(oldest, &mut out);
    core.judgements.issued(&out);
    out
}

fn step_work(core: &mut Core, env: &Env<Limits>, next: Work, work: &mut Queue<Work>) -> Queue<Request> {
    match next {
        Work::StartBrief { .. } | Work::BriefNotes { .. } | Work::PreparationFailed { .. }
            if core.stopping || core.settling =>
        {
            stopping::empty()
        }
        Work::Event(event) => step_one(core, env, event, work),
        Work::Connector(connector, up) => connectors::step(core, env, work, connector, up),
        Work::Store(event) => match event {
            crate::engine::store::In::Loaded { load, result } => crate::loads::loaded(core, env, work, load, result),
            crate::engine::store::In::Fill { bytes } => {
                core.fill = bytes;
                stopping::empty()
            }
            crate::engine::store::In::Census(value) => {
                core.census = Some(value);
                core.touch_deployment();
                stopping::empty()
            }
            crate::engine::store::In::Opened { .. } | crate::engine::store::In::Switched => {
                unreachable!("start handshakes do not enter runtime routing")
            }
        },
        Work::Resources(batch) => {
            let mut out = task::resume_resources(core, env, work, batch);
            crate::admission::deletion::advance(core, env, &mut out);
            out
        }
        Work::StartBrief { task } => start_brief(core, env, work, task),
        Work::BriefNotes { task, lines, more } => plan_brief(core, env, work, task, lines, more),
        Work::PreparationFailed { task, failure } => route_preparation_failed(core, work, task, failure),
        Work::Forget { owner } => crate::reads::forget::forget(core, env.wall, work, &owner),
    }
}

#[expect(clippy::too_many_lines, reason = "exhaustive event dispatch delegates each concern")]
fn step_one(core: &mut Core, env: &Env<Limits>, event: Event, work: &mut Queue<Work>) -> Queue<Request> {
    let event = match stopping::gate(core, event) {
        Ok(event) => event,
        Err(answer) => return answer,
    };
    match event {
        Event::ChangeModel { reply_to, sign_in, key, digest, act } => settings::dispatch::model_start(
            core,
            env,
            work,
            party::dispatch::Signed { reply_to, sign_in, key },
            digest,
            act,
        ),
        Event::ChangeSettings { reply_to, sign_in, key, digest, change } => settings::dispatch::start(
            core,
            env,
            work,
            party::dispatch::Signed { reply_to, sign_in, key },
            digest,
            change,
        ),
        Event::ProposeSettings { reply_to, sign_in, key, digest, change } => settings::dispatch::propose_start(
            core,
            env,
            work,
            party::dispatch::Signed { reply_to, sign_in, key },
            digest,
            *change,
        ),
        Event::MoveRecipes { root, recipes } => {
            let mut child = Queue::uncapped();
            let result = core.tasks.move_recipes(&env.with(env.limits.tasks), root, recipes, &mut child);
            let mut out = tag_task_outputs(core, env, child);
            out.push(Request::Now(Box::new(crate::Now::RecipesMoved { root, result })));
            out
        }
        Event::ProjectCharters(set) => core.take_project_charters(&env.limits, set),
        Event::SettingsCommit { room } => core.commit_restored_settings(env, room.saturating_sub(1)),
        Event::Settling => {
            core.settling = true;
            stopping::empty()
        }
        Event::WorkspacePrepared { .. }
        | Event::ClaimPrepared { .. }
        | Event::ClaimRefused { .. }
        | Event::StartRecurring { .. }
        | Event::Period { .. }
            if core.settling =>
        {
            stopping::empty()
        }
        Event::Stopping => stopping::start(core, env),
        Event::Act { reply_to, connector, key, act, carried } => party::deployment_acts::start(
            core,
            env,
            work,
            Some(reply_to),
            people::ActKey { connector, key },
            act,
            carried,
        ),
        Event::Key { reply_to, sign_in, key, ask, carried } => {
            party::key_routes::start(core, env, work, party::dispatch::Signed { reply_to, sign_in, key }, *ask, carried)
        }
        Event::Application { reply_to, sign_in, key, scope, connector, digest, owner, carried } => {
            let input = application_routes::Input { connector, owner, carried: application_routes::number(carried) };
            application_routes::start(
                core,
                env,
                work,
                party::dispatch::Signed { reply_to, sign_in, key },
                scope,
                digest,
                input,
            )
        }
        Event::ApplicationPart { request, ask } => application_routes::part(core, env, work, request, *ask),
        Event::SettledCall { to, key, name, call } => {
            crate::runs::conversation::settle(core, &env.limits, to, key, name, call)
        }
        Event::EffectStart { owner, connector, origin } => crate::effects::start(core, env, owner, connector, origin),
        Event::SubscribeTopic { to, key, connector, topic, resources } => {
            effect::topics::subscribe(core, env, work, to, key, (connector, topic), &resources)
        }
        Event::EffectDeadline if !core.ready() => stopping::empty(),
        Event::EffectDeadline => crate::effects::deadline(core, env),
        Event::SignIn { reply_to, .. } | Event::People(people::Event::Ask { reply_to, .. }) if !core.ready() => {
            let mut out = Queue::uncapped();
            out.push(Request::Held(Box::new(Held::PeopleReply {
                to: reply_to,
                reply: people::Reply::Again(people::Again::NotReady),
            })));
            out
        }
        Event::SignIn { until, reply_to, identity, held } => sign_in(core, env, work, reply_to, identity, held, until),
        Event::PublicRead { reply, read } => crate::public::reads::start(core, reply, read),
        Event::PublicDurable { read } => crate::public::reads::durable(core, env, read),
        Event::Read { reply, sign_in, read } => crate::reads::start(core, env, reply, sign_in, read),
        Event::Watch { watcher, sign_in, subject, window } => open(core, env, watcher, sign_in, subject, window),
        Event::WatchRun { watcher, sign_in, task, turn, offset } => {
            view::routes::open_run(core, env, watcher, sign_in, task, turn, offset)
        }
        Event::Unwatch { watcher } => {
            let Some(watcher) = core.watch_token(watcher) else {
                let mut out = Queue::uncapped();
                out.push(Request::Held(Box::new(Held::WatchEnded { watcher, why: views::End::Unwatched })));
                return out;
            };
            route_view(core, env, views::Event::EndWatch { watcher, end: views::End::Unwatched })
        }
        Event::Delivered { watcher } => {
            let Some(watcher) = core.watch_token(watcher) else { return Queue::uncapped() };
            route_view(core, env, views::Event::Delivered { watcher })
        }
        Event::StreamDelivered { watcher } => {
            let Some(watcher) = core.watch_token(watcher) else { return Queue::uncapped() };
            view::routes::stream_delivered(core, env, watcher)
        }
        Event::RunCall { run, attempt, call } => view::routes::run_call(core, env, run, attempt, call),
        Event::RunInput { run, attempt, turn, retry, offset, id, tool, input } => {
            let written =
                view::routes::Written { run, turn: views::TurnName { attempt: attempt.raw(), turn, retry }, offset };
            view::routes::run_input(core, env, written, id, tool, input)
        }
        Event::RunText { run, attempt, turn, retry, offset, text, call } => {
            let written =
                view::routes::Written { run, turn: views::TurnName { attempt: attempt.raw(), turn, retry }, offset };
            view::routes::run_text(core, env, written, text, call)
        }
        Event::RunGuides { task, attempt, guides } => {
            route_tasks(core, env, work, tasks::Event::RunGuides { task, attempt, guides })
        }
        Event::Tasks(event) => {
            let mut out = route_tasks(core, env, work, event);
            crate::admission::deletion::advance(core, env, &mut out);
            out
        }
        Event::StartRecurring { project, authority, template } => {
            route_start_recurring(core, work, project, authority, template)
        }
        Event::WorkspacePrepared { task, attempt, writes, holds, credentials, guide_limit, workspace } => {
            workspace_prepared(
                core,
                env,
                work,
                task,
                attempt,
                run::preparation::Prepared { writes, holds, credentials, guide_limit, workspace },
            )
        }
        Event::ClaimPrepared { task, attempt, budget, writes } => {
            route_claim_prepared(core, env, work, task, attempt, budget, writes)
        }
        Event::ClaimRefused { task } => route_claim_refused(core, work, task),
        Event::PersonTask { seed, executor, llm, spec, contract } => {
            route_person_task(core, work, seed, executor, llm, spec, contract)
        }
        Event::ConnectorRepair { seed, executor, spec, contract, holdings } => {
            route_connector_repair(core, work, seed, executor, spec, contract, holdings)
        }
        Event::Period { project, period, budget, next } => route_period(core, work, project, period, budget, next),
        Event::People(event) => route_people(core, env, work, event),
        Event::Fleet(event) => {
            let mut out = route_fleet(core, env, work, event);
            crate::admission::deletion::advance(core, env, &mut out);
            out
        }
        Event::PartPayload { record } => core.keep_part(record),
        Event::TurnPayload { run, attempt, turn, body, read, cumulative, refused } => {
            route_turn_payload(core, work, run, attempt, crate::TurnProof { turn, cumulative, read }, body, refused)
        }
        Event::AnswerPayload {
            run,
            attempt,
            payload,
            cumulative,
            end,
            saved,
            invalid_saved,
            unusable_history,
            untooled,
            read,
            refused,
        } => route_answer_payload(
            core,
            &env.limits.tasks,
            work,
            run,
            attempt,
            run::payloads::Answer {
                payload,
                cumulative,
                end,
                saved,
                invalid_saved,
                unusable_history,
                untooled,
                read,
                refused,
            },
        ),
        Event::AcceptedTurn { task, attempt, turn, accepted, cumulative, read, transcript, opens_window } => {
            let record = crate::TurnRecord {
                task,
                attempt,
                turn,
                spent: cumulative,
                read,
                transcript,
                opens_window,
                at: env.wall,
            };
            route_accepted_turn(core, env, accepted, record)
        }
        Event::RefusedPayload { request, problem, payload } => {
            route_refused_payload(core, work, request, problem, payload)
        }
        Event::Activate { context, ready } => route_activate(core, env, work, context, ready),
        Event::NamedAnswer { to, key, part } => route_named_answer(core, to, key, part),
        Event::NamedAction { to, key, action } => named_action(core, env, work, to, key, action),
        Event::Delegate { to, key, batch } => delegate(core, env, work, to, key, batch),
        Event::Account(event) => route_account(core, env, work, event),
        Event::View(event) => route_view(core, env, event),
        Event::Notes(event) => route_notes(core, env, work, event),
        Event::Waits { connector, task, waits } => crate::runs::waits::report(core, env, connector, task, waits),
        Event::Marked { connector, subjects } => view::routes::marked(core, connector, subjects),
        Event::ProjectionSettled { goal, connector } => children::route_projection_settled(core, goal, connector),
        Event::ProcedureStep { task, step, code, decision, connector } => {
            if core.settling {
                return stopping::empty();
            }
            run::delegation::procedure_step(
                core,
                env,
                work,
                effect::procedure::ProcedureCall { task, step, connector },
                code,
                decision,
            )
        }
    }
}

/// Fire one due child timer, returning its whole bounded request batch.
pub fn fire(core: &mut Core, env: &Env<Limits>, timer: Timer) -> Queue<Request> {
    core.start_input();
    if !core.ready() {
        return stopping::empty();
    }
    core.run_now = env.now;
    core.run_wall = env.wall;
    if core.inspection_timer_withheld(timer) {
        return stopping::empty();
    }
    let oldest = core.current.oldest;
    let mut out = match timer {
        Timer::People => {
            let mut out = Queue::uncapped();
            step::fire_people(core, env, &mut out);
            let mut work = Queue::uncapped();
            let requests = party::people::tag_people(core, env, out, &mut work);
            assert!(work.is_empty(), "people expirations produce no sibling continuations");
            requests
        }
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
            run::briefs::tag(core, env, out)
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
    crate::runs::waits::alarm::refresh(core, env);
    core.finish_extent(oldest, &mut out);
    core.judgements.issued(&out);
    out
}

pub(crate) fn tag_ended_mark(
    core: &mut Core,
    env: &Env<Limits>,
    child: Queue<people::Request>,
    work: &mut Queue<Work>,
) -> Queue<Request> {
    party::people::tag_people(core, env, child, work)
}

/// Drain deletion's bounded sibling decisions without a new root input or extent.
pub(crate) fn deletion_people(core: &mut Core, env: &Env<Limits>, event: people::Event, out: &mut Queue<Request>) {
    children::append_people(core, env, event, out);
}

/// Drain deletion's bounded sibling decisions without a new root input or extent.
pub(crate) fn deletion_event(core: &mut Core, env: &Env<Limits>, event: Event, out: &mut Queue<Request>) {
    let previous = core.deletions.route(true);
    let mut work = Queue::uncapped();
    work.push(Work::Event(event));
    for _ in 0..env.limits.routes {
        let Some(event) = work.pop() else { break };
        let mut batch = step_work(core, env, event, &mut work);
        for _ in 0..batch.len() {
            let request = batch.pop().expect("deletion child output count");
            match request {
                request @ (Request::ProjectMade { .. }
                | Request::Write(_)
                | Request::Ask { .. }
                | Request::Held(_)
                | Request::Now(_)) => out.push(request),
            }
        }
    }
    assert!(work.is_empty(), "deletion sibling routes drained");
    let _previous = core.deletions.route(previous);
}

fn message_reference(task: &tasks::TaskRecord, target: u64) -> bool {
    task.requester == tasks::Party::Task(target)
        || task.delegates.contains(&target)
        || task.references.contains(&target)
}
