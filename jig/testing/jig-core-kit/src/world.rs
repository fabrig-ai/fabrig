//! A scripted caller and two independent systems exercise the root boundary.
mod account_preparation;
mod credentials;
mod grants;
use crate::Store;
use jig_domain_accounts as accounts;
use jig_domain_contract as jig;
use jig_domain_contract::ops;
use jig_domain_core as core;
use jig_domain_core::engine;
use jig_domain_core::engine::application;
use jig_domain_core::engine::host::Assemble;
use jig_domain_core::engine::store as engine_store;
use jig_domain_link::JobBound;
use jig_domain_link::{Grant, Hello};
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use jig_test_connector as connector;
use jig_test_domain as root;
use jig_test_store::{StoreOut, Up};
use jig_test_system::{Fault, System};
use skein_lib::{Duration, Env, Queue, ReplyTo, Time, Token, Wall};
use std::{collections::VecDeque, rc::Rc};
mod admission;
mod constructors;
mod sweep;
mod walking;
pub use walking::{Scenario, Walking};
mod deliveries;
mod holding_wakes;
mod store;
mod store_check;
pub use constructors::fixture;
pub use jig_conformance::store_check::StoreChecks;

pub(crate) mod testing {
    use super::{Cut, World};

    pub fn fork_cut(world: &mut World, cut: Cut) -> Result<bool, String> {
        world.fork_cut(cut)
    }
}

/// Startup of the core world (`jig/docs/design/domain/engine/world.md`, section 1).
#[derive(Debug)]
#[expect(clippy::struct_excessive_bools, reason = "startup options control independent fixture behavior")]
pub struct Setup {
    pub seed: u64,
    pub requirement: bool,
    pub configuration: Option<root::Config>,
    pub limits: root::Limits,
    pub initial: Option<jig_domain_people::PartyIntent>,
    pub rows: Option<Box<[root::Record]>>,
    pub startup: Option<fn(&mut root::Domain)>,
    pub owner_sets: jig_protocol_store::OwnerSets,
    /// Exercise the directory-backed store on the simulated crashing disk.
    pub disk_store: bool,
    /// Reuse checked payload records in the world's memory stores (default on).
    pub keep_reads: bool,
    pub store_page_rows: Option<u32>,
    pub peers: Option<crate::peers::Peers>,
    pub cut: Option<Cut>,
    /// Fork these cuts during the real first start and the following story.
    pub sweep: Vec<Cut>,
    pub clock: Option<(Time, Wall)>,
    pub boot: Boot,
    pub require_assignment: bool,
    pub walking: Option<Scenario>,
    /// Model public documents from the world's records and check public replies.
    pub observe_public: bool,
}

/// Whether startup also signs in a caller and creates its initial task.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Boot {
    Empty,
    Caller,
}

impl Default for Setup {
    fn default() -> Self {
        Self {
            seed: 0,
            requirement: false,
            configuration: None,
            limits: constructors::limits(),
            initial: None,
            rows: None,
            startup: None,
            owner_sets: jig_protocol_store::OwnerSets::NONE,
            disk_store: false,
            keep_reads: true,
            store_page_rows: None,
            peers: None,
            cut: None,
            sweep: Vec::new(),
            clock: None,
            boot: Boot::Caller,
            require_assignment: true,
            walking: None,
            observe_public: false,
        }
    }
}

/// A scenario's cut around one store transaction, before application or reply.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cut {
    /// Submission has left the root but is not durable.
    Submitted(u64),
    /// The rows are durable but the root has not received the completion.
    Durable(u64),
    /// Fail this submitted commit through the store's ordinary failure path.
    Failed(u64),
    /// Stop the simulated disk from a submission or restart open.
    Disk { from: jig_test_store_files::KillFrom, operation: u32 },
}

/// Committed turns supplied to one assignment, captured at the worker boundary.
#[derive(Debug)]
pub struct AssignedTranscript {
    pub task: u64,
    pub attempt: u64,
    pub messages: Box<[tasks::Word]>,
    pub turns: Box<[Box<[u8]>]>,
}

/// Root, store and separate systems, with an answer channel that may disappear.
#[derive(Debug)]
#[expect(clippy::struct_excessive_bools, reason = "independently held peer traffic and crash cuts")]
pub struct World {
    /// Explicit admission tests retain outputs and control each store completion.
    pub manual: bool,
    pub public_referee: crate::referee::public::Referee,
    pub returned: u64,
    pub released: Vec<root::Request>,
    serial: u64,
    pub walking: Option<Walking>,
    pub(crate) broken: bool,
    pub(crate) oracle_closed: bool,
    /// The closing oracle's answers on each side of a successful restart check.
    pub closed_documents: Option<crate::oracle::Documents>,
    seed: u64,
    /// Policy and counts for this run's cold store checks.
    pub store_checks: StoreChecks,
    pub(crate) store_checks_reported: bool,
    kept_check: Option<store_check::Rehearsal>,
    restart_check: Option<(u64, bool)>,
    iteration: u64,
    inspections: u64,
    /// Workload faults, including table saturation at every checked quiet point
    /// (jig/docs/design/domain/testing-workloads.md, 5).
    pub fault_ledger: Option<skein_world::faults::FaultLedger>,
    holding_wakes: Option<holding_wakes::Ledger>,
    pub(crate) restart_config: (Rc<root::Config>, root::Limits),
    startup: Option<fn(&mut root::Domain)>,
    fixture_rows: Box<[root::Record]>,
    pub domain: root::Domain,
    pub store: Store,
    /// Hold ended-row demands while a story supplies intervening decisions.
    pub pending_ended_loads: Option<Vec<engine_store::Out>>,
    internal_reads: std::collections::BTreeSet<Token>,
    pub systems: [System; 2],
    pub(crate) protocol: crate::protocol::Stand,
    pub host_calls: Vec<(Token, u64, u64, crate::protocol::ObservedCall)>,
    pub host_answers: Vec<(Box<[u8]>, core::SettledCall)>,
    pub model_answers: Vec<(Token, jig_domain_link::LinkDown)>,
    pub given_models: Vec<(Token, core::engine::host::GivenModel)>,
    pub inbound: Vec<tasks::Word>,
    /// (Task, attempt, message) for live relays, to distinguish a resumed recipient.
    pub inbound_runs: Vec<(u64, u64, u64)>,
    pub proposal_reads: Vec<(Token, core::CallKey, core::ProposalRead)>,
    pub settings_answers: Vec<(Token, core::CallKey, core::reads::Answer)>,
    pub person_answers: Vec<(Token, core::CallKey, core::reads::Answer)>,
    pub answers: Vec<(Token, core::CallKey, core::CallPart)>,
    pub assigned: Option<root::Assignment>,
    last_read: Option<u64>,
    received_grant: Option<(Token, Token, Token, Grant)>,
    grant_follows_assignment: bool,
    renew_on_running: Option<accounts::FromComponent>,
    pub fail_account_before_workspace: bool,
    pub hold_accounts: bool,
    /// Visit a sign-in, then wait for a scripted pasted address.
    pub wait_for_finish: bool,
    pub finish_script: VecDeque<Option<accounts::SignInRedirectWhy>>,
    pub finishes: Vec<(u32, u64)>,
    /// Fail the next LLM key keep at the scripted accounts component.
    pub fail_llm_key_keep: Option<accounts::KeyFailure>,
    /// Refuse the next moved record as belonging to another application.
    pub fail_move_open: bool,
    moved: std::collections::BTreeMap<u32, skein_lib::Secret>,
    account_generations: std::collections::BTreeMap<u32, u64>,
    kept_llm_keys: std::collections::BTreeSet<u32>,
    move_provider: Option<u32>,
    pub assignments: Vec<(u64, u64)>,
    /// Job assignments released after their claim is durable.
    pub jobs: Vec<(Token, jig_domain_host::JobAssignment)>,
    pub assignment_transcripts: Vec<AssignedTranscript>,
    pub cancellations: Vec<(u64, u64)>,
    pub busy_turns: Vec<(u64, u64, u32)>,
    pub output_kept: Vec<(Token, Token, Token, u32)>,
    pub busy_calls: Vec<Box<[u8]>>,
    pub busy_events: Vec<root::Event>,
    pub stop_deliveries: Vec<root::Delivery>,
    pub commits: Vec<Vec<root::Write>>,
    pub list_reads: Vec<crate::lists::Reading>,
    pub worker_pauses: Vec<(Token, jig_domain_link::PauseMode)>,
    pub usage_reads: Vec<(Token, u64, jig_domain_link::SourceName)>,
    pub projections: Vec<(usize, u16, core::ProjectionFeed)>,
    pub hold_projection_settlements: bool,
    pub sign_in: Option<u64>,
    pub initial_ask: jig_domain_people::PartyIntent,
    pub(crate) creating: jig_test_profile::fixtures::Creating,
    pub people_answers: Vec<people::Reply>,
    pub need_arrivals: Vec<(u64, u32, u64, u32)>,
    /// Correlated replies for independently interleaved workload requests.
    pub people_replies: Vec<(Token, people::Reply)>,
    /// Project notification and the durable store mark at its release.
    pub project_made: Vec<(u64, u32)>,
    pub act_answers: Vec<(Token, people::Outcome)>,
    /// Connector release requests observed across starts.
    pub project_releases: Vec<(u16, u32)>,
    /// Connectors whose project release answer the story withholds.
    pub hold_project_releases: Vec<u16>,
    pub application_answers: Vec<(Token, u16, connector::ApplicationOutcome)>,
    /// Each carried value the core left unused, with how many answers
    /// (people's and applications') were delivered before it.
    pub carried_unused: Vec<(usize, u64)>,
    pub procedure: Option<u64>,
    /// Whole held protocol inputs received by the independent procedure connector.
    pub procedure_inputs: Vec<(u64, u16, u16, Box<tasks::RunContext>)>,
    /// A procedure connector can withhold its reply while a story drives its step.
    pub hold_procedures: bool,
    pub pending_reads: Vec<(u16, connector::SystemRequest)>,
    /// Hold a lost writer's fresh read until the scenario releases it.
    pub hold_lost_reads: bool,
    pub pending_lost_reads: Vec<(u16, tasks::Name, connector::SystemRequest)>,
    pub lost_answers: u32,
    pub hold_writes: bool,
    pub recovery: connector::Recovery,
    pub hold_lookups: bool,
    pub pending_lookups: Vec<(u16, connector::SystemRequest)>,
    pub pending_writes: Vec<(u16, connector::SystemRequest)>,
    pub lose_answer: bool,
    pub trace: Vec<String>,
    tracing: bool,
    pub restart_steps: Vec<core::start::Phase>,
    pub restore_ranges: Vec<core::RestoreRange>,
    pub census_ended: u32,
    pub hold_restart_reads: bool,
    restart_reads: std::collections::BTreeSet<u16>,
    /// Withhold requested whole store pages during a real cold restore.
    pub hold_restore_pages: bool,
    pub hold_switch: bool,
    /// Delay the worker hearing the engine after hello.
    pub hold_logins: bool,
    /// Delay before a submitted store transaction becomes durable.
    pub store_delay: u32,
    /// Store map bytes supplied with subsequent commit answers.
    pub fill: u64,
    /// Whether the root reported a failed commit and stopped.
    pub stopped: bool,
    period_started: bool,
    /// Independent scripted hosts and clients, when this scenario uses them.
    pub peers: Option<crate::peers::Peers>,
    /// Client-facing outputs; their protocol adapter runs in the joint world.
    pub client_peer: Option<crate::client_peer::ClientPeer>,
    /// Whole applied store snapshots, enabled only for external durable observers.
    pub store_peer: Option<crate::store_peer::StorePeer>,
    /// Independent document consumers, enabled only in watch stories.
    pub watches: Option<crate::peers::WatchParties>,
    /// Independent offer observer, enabled for immediately acting scripted parties.
    pub offers: Option<crate::referee::offers::Referee>,
    /// Independent read parties and owner-range store transport, enabled in read stories.
    pub reads: Option<crate::reads::Parties>,
    /// Referee observations, independent of the root state.
    pub observer: crate::conformance::Observer,
    heap: crate::conformance::Heap,
    switch_held: bool,
    pub events: VecDeque<root::Event>,
    limits: root::Limits,
    /// Pause at a selected transaction boundary, with its traffic retained.
    pub cut: Option<Cut>,
    /// The boundary at which the last drain paused.
    pub reached_cut: Option<Cut>,
    /// Cuts whose children completed their checks and closing oracle, in order.
    pub forked: Vec<Cut>,
    sweep: Vec<Cut>,
    fork_child: Option<Cut>,
    case_child: bool,
    wall: u64,
    wall_lag: u64,
    supplied_wall: Option<Wall>,
    record_wall: Wall,
}

impl World {
    /// A scripted worker declares the job kinds it can host (domain/engine/executors.md, 5).
    pub fn job_hello(&mut self, channel: Token, worker: u32, kinds: Box<[JobBound]>) {
        let mut bounds = jig_test_profile::fixtures::bounds();
        bounds.endpoints = Box::new([]);
        self.send(root::Event::Link {
            channel,
            link: root::link::Event::Hello {
                worker,

                hello: Hello {
                    fresh: false,
                    application: Box::new([]),
                    reads_usage: true,
                    models: false,
                    jobs: kinds,
                    bounds,
                    stop_bound: Duration::from_millis(100),
                    slots: 1,
                    workstreams: Box::new([]),
                    hosting: Box::new([]),
                },
            },
        });
    }

    /// Answer through the job's host link (jig/docs/design/domain/engine/executors.md, 5).
    pub fn answer_job(&mut self, channel: Token, task: Token, attempt: Token, ending: jig_domain_host::JobEnding) {
        use core::engine::host::Answer;
        self.send(crate::protocol::ended(channel, task, attempt, Answer::Job(Box::new(ending))));
    }

    /// Send a run's failure, refusal or park through the decoded host port.
    pub fn answer_run(&mut self, channel: Token, task: Token, attempt: Token, answer: jig_domain_host::RunAnswer) {
        use core::engine::host::Answer;
        assert!(!matches!(answer.ending, jig_domain_host::Ending::Ended { .. }), "a finished outcome needs decoding");
        self.send(crate::protocol::ended(channel, task, attempt, Answer::Run(Box::new(answer))));
    }

    /// Send a process record from a scripted job host.
    pub fn job_output(&mut self, channel: Token, run: Token, attempt: Token, output: jig_domain_link::Output) {
        self.send(root::Event::Engine(core::Event::Host(
            core::engine::host::Channel(channel),
            core::engine::host::In::Up(jig_domain_link::LinkUp::Output { run, attempt, output }),
        )));
    }

    /// The deployment fixture held for a cold restart.
    #[must_use]
    pub fn configuration(&self) -> &root::Config {
        &self.restart_config.0
    }

    /// Supply monotonic time and wall time independently, including wall corrections.
    pub fn set_clock(&mut self, now: Time, wall: Wall) {
        if self.supplied_wall.is_some() {
            assert!(now.as_nanos() >= self.wall, "elapsed time is monotonic");
        }
        if self.env().wall != wall
            && let Some(offers) = &mut self.offers
        {
            offers.clock_changed();
        }
        self.wall = now.as_nanos();
        self.supplied_wall = Some(wall);
    }

    /// The pair actually supplied to the root and its children.
    #[must_use]
    pub fn clocks(&self) -> (Time, Wall) {
        let env = self.env();
        (env.now, env.wall)
    }

    /// Earliest armed owner deadline at the current supplied clock pair.
    /// Absolute Wall values are sampled again after a correction or delivery.
    #[must_use]
    pub fn next_due(&self) -> Option<Time> {
        let (now, wall) = self.clocks();
        let mut next =
            engine::next_deadline(self.domain.engine(), now, wall, self.domain.timer_admission(&self.limits));
        for deadline in self.domain.connector_deadlines().into_iter().filter_map(|(_, deadline)| deadline) {
            let remaining = deadline.as_nanos().saturating_sub(wall.as_nanos());
            let due = Time::from_nanos(now.as_nanos().checked_add(remaining).expect("world deadline fits"));
            next = Some(next.map_or(due, |prior| prior.min(due)));
        }
        next
    }

    /// Fire only currently due owners through their ordinary root inputs.
    /// The caller supplies clocks; neither draining nor timer delivery advances them.
    pub fn fire_due(&mut self, now: Time, wall: Wall) {
        self.set_clock(now, wall);
        while let Some(timer) = engine::due(self.domain.engine(), now, wall, self.domain.timer_admission(&self.limits))
        {
            if !self.domain.ready()
                || self.stopped
                || timer == core::Timer::Advance
                || timer == core::Timer::Activate && !self.domain.journal_mut().idle()
            {
                break;
            }
            let refused = self.busy_events.len();
            self.send(root::Event::Timer(timer));
            if self.busy_events.len() != refused {
                break;
            }
        }
        let mut events = Vec::new();
        for (number, deadline) in self.domain.connector_deadlines() {
            if deadline.is_some_and(|deadline| deadline <= wall) {
                events.push(root::Event::ConnectorTimer { number });
            }
        }
        self.send_all(events);
    }

    /// Advance simulated time, firing fleet and task deadlines through the root.
    /// Drain at the resulting clock pair, without implicit iteration ticks.
    pub fn advance(&mut self, by: Duration) {
        self.wall = self.wall.checked_add(by.as_nanos()).expect("world time fits");
        self.supplied_wall = self
            .supplied_wall
            .map(|wall| Wall::from_nanos(wall.as_nanos().checked_add(by.as_nanos()).expect("supplied wall fits")));
        self.events.push_back(root::Event::Timer(core::Timer::Fleet));
        self.events.push_back(root::Event::Timer(core::Timer::Tasks));
        self.events.push_back(root::Event::Timer(core::Timer::People));
        self.events.push_back(root::Event::ConnectorTimer { number: 1 });
        self.events.push_back(root::Event::ConnectorTimer { number: 2 });
        self.try_drain_at_clock().unwrap_or_else(|finding| self.fail(&finding));
    }

    /// Set the fake tool decoder's bounds independently of the core's admission bounds.
    pub fn settings_input_limits(&mut self, limits: core::Limits, models: &[core::Model]) {
        self.protocol = crate::protocol::Stand::with_models(limits, models);
    }

    /// Correct wall time backwards while elapsed time continues monotonically.
    pub fn correct_wall_backwards(&mut self, by: Duration) {
        self.wall_lag = self.wall_lag.checked_add(by.as_nanos()).expect("wall correction fits");
    }

    #[must_use]
    pub fn env(&self) -> Env<root::Limits> {
        Env {
            now: Time::from_nanos(self.wall),
            wall: self.supplied_wall.unwrap_or_else(|| Wall::from_nanos(self.wall.saturating_sub(self.wall_lag))),
            limits: self.limits,
        }
    }

    /// Queue a burst so independent parties draw their pace between its inputs.
    pub fn send_all(&mut self, events: Vec<root::Event>) {
        self.events.extend(events);
        self.drain();
    }

    /// Build a translated run call using the live task's project.
    #[must_use]
    pub fn run_act(
        &self,
        key: core::CallKey,
        to: ReplyTo,
        op: jig_domain_contract::ops::Op,
        carrying: Option<core::Carrying>,
    ) -> root::Event {
        let project = self.domain.core().tasks.task(key.task).expect("fixture run task").project;
        root::Event::Engine(crate::fixtures::run_act(key, to, project, op, carrying))
    }

    pub fn send(&mut self, event: root::Event) {
        self.events.push_back(event);
        self.drain();
    }

    /// Retain diagnostics for a focused story that asserts on trace text.
    pub fn enable_tracing(&mut self) {
        self.tracing = true;
    }

    pub fn drain(&mut self) {
        self.try_drain().unwrap_or_else(|finding| self.fail(&finding));
    }

    /// Drain immediate work, returning the first referee or quiet-point finding.
    pub fn try_drain(&mut self) -> Result<(), String> {
        self.try_drain_restarting(false)
    }

    fn try_drain_restarting(&mut self, restarting: bool) -> Result<(), String> {
        self.domain.script_project_releases();
        self.drive(300, true, true, restarting, &mut |_| Ok(()))
    }

    /// Run a workload between drain iterations, after committed rows can be inspected.
    /// The callback queues inputs with `enqueue`; it must not drain recursively.
    pub fn try_drain_with(&mut self, step: &mut dyn FnMut(&mut Self) -> Result<(), String>) -> Result<(), String> {
        self.domain.script_project_releases();
        self.drive(300, true, true, false, step)
    }

    /// Queue one workload input without advancing its loop.
    pub fn enqueue(&mut self, event: root::Event) {
        self.events.push_back(event);
    }

    #[must_use]
    pub fn iterations(&self) -> u64 {
        self.iteration
    }

    /// Explicit advancement keeps one clock pair through its drain.
    /// Ordinary drains resume implicit iteration ticks when no clock was supplied.
    fn try_drain_at_clock(&mut self) -> Result<(), String> {
        let supplied = self.supplied_wall;
        self.supplied_wall = Some(self.env().wall);
        let result = self.try_drain();
        self.supplied_wall = supplied;
        result
    }

    /// Number of quiet-point inspections, across drains and restarts.
    #[must_use]
    pub fn inspections(&self) -> u64 {
        self.inspections
    }

    /// Add the world's replay key and the last boundary events.
    #[must_use]
    pub fn diagnostic(&self, finding: &str) -> String {
        let tail = &self.trace[self.trace.len().saturating_sub(30)..];
        format!("seed {}: {finding}\n{}", self.seed, tail.join("\n"))
    }

    fn fail(&self, finding: &str) -> ! {
        panic!("{}", self.diagnostic(finding));
    }

    #[expect(clippy::too_many_lines, reason = "one loop routes root, store and peer work in order")]
    fn drive(
        &mut self,
        steps: usize,
        tick: bool,
        consume: bool,
        restarting: bool,
        step: &mut dyn FnMut(&mut Self) -> Result<(), String>,
    ) -> Result<(), String> {
        if let Some(Cut::Disk { from: from @ jig_test_store_files::KillFrom::Commit(_), operation }) = self.cut {
            self.store.fault(jig_test_store_files::Fault::Kill { from, operation });
        }
        for _ in 0..steps {
            self.iteration = self.iteration.checked_add(1).expect("world iteration fits");
            if self.store.reached_kill() {
                self.reached_cut = self.cut.take();
                return Ok(());
            }
            if self.stopped {
                return Ok(());
            }
            // Loading and switching may take simulated time; adoption and its
            // following drains share the clock that arms the restored claims.
            let adoption_clock = restarting
                && (self.domain.ready()
                    || matches!(
                        self.domain.start_phase(),
                        Some(core::start::Phase::AdoptRuns | core::start::Phase::Open)
                    ));
            if self.supplied_wall.is_none() && !adoption_clock {
                self.wall += 1_000_000;
            }
            self.observer.observe(self.wall, crate::referee::Observed::Tick)?;
            let env = self.env();
            self.record_wall = self.record_wall.max(env.wall);
            self.observer.systems(self.wall, &self.systems)?;
            if consume && let Some(mut event) = self.events.pop_front() {
                self.start_input(&event);
                if let root::Event::Engine(engine::Event::Connector(
                    _,
                    jig::Up::Procedures(jig::procedures::Up::Step { decision, .. }),
                )) = &event
                {
                    self.observer.procedure_step(self.wall, decision)?;
                }
                if !matches!(
                    event,
                    root::Event::StartBegin { .. }
                        | root::Event::ConnectorPage { .. }
                        | root::Event::Store(
                            engine_store::In::Loaded {
                                result: engine_store::Answer::Rows(engine_store::Rows::Start { .. }),
                                ..
                            } | engine_store::In::Switched
                                | engine_store::In::Census(_)
                        )
                        | root::Event::StartPageRefused { .. }
                        | root::Event::Engine(
                            core::Event::Store(_)
                                | core::Event::Connector(..)
                                | core::Event::Host(..)
                                | core::Event::Hosting(
                                    core::engine::host::Hosting::Assembled(_)
                                        | core::engine::host::Hosting::Answered { .. }
                                        | core::engine::host::Hosting::Rendered { .. }
                                        | core::engine::host::Hosting::Asked { .. }
                                        | core::engine::host::Hosting::Read { .. }
                                        | core::engine::host::Hosting::Decided { .. }
                                        | core::engine::host::Hosting::Subscribe { .. }
                                )
                                | core::Event::Resume(_)
                        )
                ) {
                    self.observer.inbound(&self.store, self.wall, &mut event)?;
                    if let Some(offers) = &mut self.offers {
                        offers.inbound(&mut event);
                    }
                    if let Some(watches) = &mut self.watches {
                        watches.inbound(&event);
                    }
                    let internal_read = if let root::Event::Store(engine_store::In::Loaded { load, .. }) = &event {
                        self.internal_reads.remove(load)
                    } else {
                        false
                    };
                    if !internal_read && let Some(reads) = &mut self.reads {
                        reads.inbound(&event);
                    }
                }
                if self.tracing {
                    self.trace.push(format!("input {event:?}"));
                }
                self.public_rule_input(&mut event);
                if self.manual {
                    if let Err(event) = root::try_step(&mut self.domain, &env, event) {
                        self.returned += 1;
                        self.events.push_front(event);
                    }
                } else {
                    root::step(&mut self.domain, &env, event);
                }
            }
            let mut out = Queue::with_capacity(128);
            root::release(&mut self.domain, &env, &mut out);
            self.check_restarted_child()?;
            let empty = out.is_empty();
            for _ in 0..out.len() {
                let mut request = out.pop().expect("root output count");
                self.public_rule_output(&mut request);
                if self.tracing {
                    self.trace.push(format!("output {request:?}"));
                }
                match request {
                    root::Request::Account(accounts::Request::Closed) => {}

                    root::Request::Commit { number, mut writes } => {
                        let mut rows = Vec::new();
                        while let Some(write) = writes.pop() {
                            rows.push(write);
                        }
                        rows.extend(
                            std::mem::take(&mut self.fixture_rows).into_vec().into_iter().map(root::Write::Save),
                        );
                        if let Some(watches) = &mut self.watches {
                            watches.commit(number, &rows);
                        }
                        if let Some(offers) = &mut self.offers {
                            offers.committed(number);
                        }
                        if let Some(reads) = &mut self.reads {
                            reads.commit(number);
                        }
                        self.inject_assignment_renewal(&rows);
                        self.commits.push(rows.clone());
                        self.store.submit(number, rows.into_boxed_slice(), self.store_delay);
                        self.observer.submitted(self.wall, &self.store)?;
                        if self.cut == Some(Cut::Failed(number))
                            || (!self.sweep.is_empty() && self.fork_cut(Cut::Failed(number))?)
                        {
                            self.store.fault(jig_test_store_files::Fault::Fail { commit: number });
                        }
                        if self.cut == Some(Cut::Submitted(number))
                            || (!self.sweep.is_empty() && self.fork_cut(Cut::Submitted(number))?)
                        {
                            self.reached_cut = self.cut.take();
                            return Ok(());
                        }
                    }
                    root::Request::Deliver(delivery) => {
                        if self.manual {
                            self.capture(delivery)?;
                        } else {
                            self.delivered(delivery)?;
                        }
                    }

                    value @ (root::Request::Party(_) | root::Request::Account(_)) if self.manual => {
                        self.released.push(value);
                    }
                    root::Request::Staged(ask) => {
                        let protocol = self.peers.as_mut().map_or(&mut self.protocol, |peer| &mut peer.protocol);
                        match protocol.take_up(ask) {
                            crate::protocol::TakeUp::Manual(to, run, attempt, call) => {
                                self.host_calls.push((to, run, attempt, call));
                            }
                            crate::protocol::TakeUp::Echo(events) => self.events.extend(events),
                            crate::protocol::TakeUp::Dropped => {}
                        }
                    }
                    root::Request::Assemble(Assemble::Read { to, key, kind, answer, .. }) => {
                        let token = to.into_token();
                        let protocol = self.peers.as_mut().map_or(&mut self.protocol, |peers| &mut peers.protocol);
                        match kind {
                            core::reads::RunReadKind::Proposal => {
                                let answer = core::ProposalRead::from_read(*answer).expect("settings proposal answer");
                                if let Some(event) = protocol.proposal_read(token, key, &answer) {
                                    self.events.push_back(event);
                                }
                                self.proposal_reads.push((token, key, answer));
                            }
                            core::reads::RunReadKind::Requester => {
                                if let Some(reads) = &mut self.reads {
                                    reads.replied(ReplyTo::new(token), (*answer).clone(), &self.store);
                                }
                                self.person_answers.push((token, key, *answer));
                            }
                            core::reads::RunReadKind::Settings => {
                                let rendered =
                                    core::SettingsAnswer::from_read((*answer).clone()).expect("settings answer");
                                if let Some(event) = protocol.settings_answer(token, key, &rendered) {
                                    self.events.push_back(event);
                                }
                                self.settings_answers.push((token, key, *answer));
                            }
                            core::reads::RunReadKind::RelatedTaskText | core::reads::RunReadKind::Models => {}
                        }
                    }
                    root::Request::Assemble(Assemble::Effect { to, key, part }) => {
                        let token = to.into_token();
                        if let Some(event) = self
                            .peers
                            .as_mut()
                            .map_or(&mut self.protocol, |peers| &mut peers.protocol)
                            .answer(token, key, &part, false)
                        {
                            self.events.push_back(event);
                        }
                        self.answers.push((token, key, part));
                    }
                    root::Request::Assemble(_) => unreachable!("the root only forwards renderable host answers"),
                    root::Request::Account(accounts::Request::Component(request)) => {
                        self.account_request(request);
                    }
                    root::Request::Account(accounts::Request::Signing(signing)) => {
                        self.account_signing(signing);
                    }
                    root::Request::Account(_) => unreachable!("the accounts port sends only component requests"),
                    root::Request::Party(value) => {
                        if let Some(peer) = &mut self.client_peer {
                            peer.now.push(value);
                        } else if let Some(watches) = &mut self.watches {
                            watches.now(&value);
                        }
                    }
                    notice @ root::Request::ApplicationNow(_) if self.manual => self.released.push(notice),
                    root::Request::StoreCatalogue { names } => self.store.catalogue(names),
                    root::Request::Workers(_)
                    | root::Request::ClientsCatalogue { .. }
                    | root::Request::ApplicationNow(_) => {}
                    root::Request::Busy { event } => self.busy_events.push(*event),
                    root::Request::Stop => {
                        self.stopped = true;
                        if self.manual {
                            self.released.push(root::Request::Stop);
                        }
                    }
                }
            }
            if !self.hold_restart_reads && !self.restart_reads.is_empty() && self.domain.quiescent() {
                self.answer_restart_reads();
            }
            while let Some((connector, project)) = self.domain.take_project_release() {
                self.project_releases.push((connector, project));
                if !self.hold_project_releases.contains(&connector) {
                    self.events.push_back(root::Event::connector_up(
                        connector,
                        jig::Up::Lifecycle(jig::lifecycle::Up::Released { project }),
                    ));
                }
            }
            if !self.stopped {
                if tick {
                    self.tick_store()?;
                }
                if let Some(peer) = &mut self.store_peer {
                    peer.capture(Time::from_nanos(self.wall), &self.store);
                }
                if !self.sweep.is_empty() {
                    self.collect_disk_forks();
                }
                if self.store.reached_kill() {
                    self.reached_cut = self.cut.take();
                    return Ok(());
                }
                if self.cut == Some(Cut::Durable(self.store.applied))
                    || (!self.sweep.is_empty() && self.fork_cut(Cut::Durable(self.store.applied))?)
                {
                    self.reached_cut = self.cut.take();
                    return Ok(());
                }
                self.observer.systems(self.wall, &self.systems)?;
                self.restore_pages();
                if let Some(watches) = &mut self.watches {
                    self.events.extend(watches.tick());
                }
                if self.domain.ready()
                    && let Some(peers) = &mut self.peers
                {
                    if self.period_started {
                        self.events.extend(peers.tick(&self.store, env.now));
                    } else {
                        self.period_started = true;
                        self.events.push_front(root::Event::Engine(jig_domain_core::Event::Application(
                            application::In::Period { project: 1, period: 1, budget: 1000, next: None },
                        )));
                    }
                }
            }
            if let Some(peers) = &self.peers {
                self.observer.workers(self.wall, &peers.workers)?;
            }
            if let Some(mut walking) = self.walking.take() {
                walking.tick(self);
                self.walking = Some(walking);
            }
            self.domain.reclaim();
            self.observer.observe(self.wall, self.heap.observed())?;
            step(self)?;
            if steps == 1 {
                return Ok(());
            }
            let held_restore = self.hold_restore_pages && !self.domain.ready() && self.store.loading();
            if empty
                && self.events.is_empty()
                && self.store.pending.is_empty()
                && (!self.store.loading() || held_restore)
                // Holding a read outside the root does not pause work the root still owes.
                && (self.domain.quiescent() || held_restore || self.switch_held || !self.store.held.is_empty())
                && self.watches.as_ref().is_none_or(crate::peers::WatchParties::quiescent)
            {
                if !self.store.loading() && self.domain.ready() {
                    if let Some(timer) =
                        engine::due(self.domain.engine(), env.now, env.wall, self.domain.timer_admission(&env.limits))
                        && timer != core::Timer::Advance
                        && (timer != core::Timer::Activate || self.domain.journal_mut().idle())
                    {
                        self.events.push_back(root::Event::Timer(timer));
                        continue;
                    }
                    let mut inspection = skein_world::inspect::Inspection::new("jig", jig_inspect::KINDS);
                    jig_inspect::core(self.domain.core(), &mut inspection);
                    let moment =
                        skein_world::inspect::Moment { seed: self.seed, at: env.now, iteration: self.iteration };
                    self.inspections = self.inspections.checked_add(1).expect("world inspection count fits");
                    skein_world::inspect::check_waits(&[&inspection], moment)?;
                    skein_world::inspect::check_tables(&[&inspection], moment)?;
                    jig_inspect::records(self.domain.core(), moment, self.record_wall)?;
                    if let Some(wakes) = &mut self.holding_wakes {
                        wakes.check(&self.store, self.domain.core(), self.seed)?;
                        if let Some(faults) = &mut self.fault_ledger {
                            wakes.report(faults, env.now)?;
                        }
                    }
                    if let Some(ledger) = &mut self.fault_ledger {
                        ledger.saturation(
                            &[
                                crate::bounds::SUBSCRIPTIONS,
                                crate::bounds::CREATION_REPORTS,
                                crate::bounds::KEPT_ANSWERS,
                            ],
                            &[&inspection],
                            env.now,
                        )?;
                    }
                }
                return Ok(());
            }
        }
        Err("effect world did not settle".into())
    }

    #[must_use]
    pub fn call_key(&self, completion: u32) -> core::CallKey {
        let assignment = self.assigned.as_ref().expect("assigned caller");
        core::CallKey { task: assignment.task, attempt: assignment.attempt, completion, position: 0 }
    }

    #[must_use]
    pub fn effect() -> connector::Effect {
        connector::Effect {
            kind: 5,
            resources: Box::new([jig_test_connector_kit::path(1, 1)]),
            purpose: 19,
            condition: None,
            target: 13,
            state: 13,
        }
    }

    pub fn call(&mut self, completion: u32, right: u64) {
        self.send(root::Event::EffectCall {
            to: ReplyTo::new(Token::new(right)),
            key: self.call_key(completion),
            number: 1,
            effect: Self::effect(),
            deadline: Wall::from_nanos(self.wall + 1_000_000_000),
            proposal: None,
        });
    }

    /// The caller's independently stored expense, including made effects.
    #[must_use]
    pub fn spent(&self) -> u64 {
        let task = self.call_key(1).task;
        match self.store.rows.get(&root::Key::Core(core::Key::Tasks(tasks::Key::Live(task)))) {
            Some(root::Record::Core(core::Record::Tasks(tasks::Stored::Live(row)))) => row.numbers.spent,
            row => panic!("live caller's stored balance: {row:?}"),
        }
    }

    /// Expense debited to the accepting person's finite pool.
    #[must_use]
    pub fn holder_spent(&self) -> u64 {
        let funder = tasks::Funder::Pool { project: 1, person: 1, period: 1 };
        let live = root::Key::Core(core::Key::Tasks(tasks::Key::Ledger(funder)));
        let past = root::Key::Core(core::Key::Tasks(tasks::Key::ClosedLedger(funder)));
        match self.store.rows.get(&live).or_else(|| self.store.rows.get(&past)) {
            Some(root::Record::Core(core::Record::Tasks(
                tasks::Stored::Ledger(row) | tasks::Stored::ClosedLedger(row),
            ))) => row.numbers.spent,
            row => panic!("holder's stored balance: {row:?}"),
        }
    }

    /// Explicitly propose the connector payload instead of making it.
    pub fn propose(&mut self, completion: u32) -> u64 {
        self.send(root::Event::EffectCall {
            to: ReplyTo::new(Token::new(220)),
            key: self.call_key(completion),
            number: 1,
            effect: Self::effect(),
            deadline: Wall::from_nanos(self.wall + 1_000_000_000),
            proposal: Some(b"ask the holder".as_slice().into()),
        });
        match self.answers.last() {
            Some((_, _, core::CallPart::Proposed { proposal, .. })) => *proposal,
            answer => panic!("effect proposed: {answer:?}; {:?}", self.trace),
        }
    }

    /// The signed-in person decides the caller's proposal through people.
    pub fn decide_proposal(&mut self, proposal: u64, accept: bool, request: u8) {
        let decision = if accept {
            people::ProposalDecision::Accept
        } else {
            people::ProposalDecision::Reject { reason: b"not now".as_slice().into() }
        };
        self.send(root::Event::Engine(core::Event::Party(core::engine::party::In::Act {
            act: Box::new(jig_domain_contract::ops::Act::one(
                jig_domain_contract::ops::Actor::Party {
                    reply: ReplyTo::new(Token::new(u64::from(request) + 230)),
                    sign_in: self.sign_in.expect("signed-in person"),
                    key: [request; 16],
                },
                jig_domain_contract::requests::ApplicationScope::Project(1),
                jig_domain_contract::ops::Op::DecideProposal {
                    proposer: people::Proposer::Task(self.call_key(1).task),
                    proposal,
                    decision,
                    running: None,
                },
            )),
            carrying: None,
            models: Box::new([]),
        })));
    }

    /// Cross the call's absolute deadline while its committed write is pending.
    pub fn deadline(&mut self) {
        self.wall += 1_000_000_000;
        self.send(root::Event::Timer(core::Timer::Answers));
    }

    /// Deliver the system answers held past the caller's deadline.
    pub fn release_writes(&mut self) {
        self.hold_writes = false;
        for (number, call) in std::mem::take(&mut self.pending_writes) {
            let event = self.systems[usize::from(number - 1)].answer(call, Fault::None);
            self.queue_system_answer(number, event, None);
        }
        self.drain();
    }

    pub fn delegate(&mut self) {
        let assignment = self.assigned.as_ref().expect("assigned caller");
        let mut authority = assignment.run.authority.clone();
        authority.delegation = tasks::Delegation { kinds: Box::new([]), tasks: 0, depth: 0 };
        authority.budget.spend = 20;
        authority.tools = tasks::Tools(0);
        self.send(self.run_act(
            self.call_key(1),
            ReplyTo::new(Token::new(201)),
            ops::Op::Create {
                batch: ops::Batch::Tasks(Box::new([core::Delegate {
                    wake_mark: false,
                    recipe: None,
                    recipes: None,
                    charter: None,
                    charter_scope: tasks::CharterScope::Project,
                    deadline: jig_domain_tasks::Deadline::Named,
                    label: 0,
                    flags: jig_domain_tasks::Flags::PLAIN,
                    tracked: None,
                    budget: jig_domain_people::Budget::Named,
                    executor: tasks::Executor::Procedure { connector: 1, code: 1 },
                    spec: tasks::Spec {
                        job: None,
                        asks: false,
                        words: b"make a checked effect".as_slice().into(),
                        parameters: Box::new([]),
                        inputs: Box::new([]),
                    },
                    contract: tasks::Contract::Report { words: 128 },
                    authority,
                    llm: None,
                    symbolic_grants: Box::new([]),
                    dependencies: Box::new([]),
                    wake: Some(tasks::WakePolicy::DEFAULT),
                }])),
            },
            None,
        ));
        assert!(self.procedure.is_some(), "delegated procedure admitted: {:?}", self.trace);
    }

    fn queue_system_answer(&mut self, number: u16, event: connector::SystemEvent, writer: Option<tasks::Name>) {
        let drift = if let connector::SystemEvent::Fact { resource, origin: connector::Origin::Other, .. } = &event {
            Some(connector::SystemEvent::Drift { resource: resource.clone() })
        } else {
            None
        };
        let settlement = match writer {
            Some(resource) => root::Event::WriterRead { connector: number, resource, event },
            None => root::Event::Connector { number, event: connector::Event::System(event) },
        };
        self.events.push_back(settlement);
        if let Some(event) = drift {
            self.events.push_back(root::Event::Connector { number, event: connector::Event::System(event) });
        }
    }

    /// Read the observer's system, then give the idle procedure another step.
    pub fn observed(&mut self, state: u64) {
        self.systems[1].other_hand(&jig_test_connector_kit::path(1, 1), state);
        let reads = std::mem::take(&mut self.pending_reads);
        for (number, call) in reads {
            let event = self.systems[usize::from(number - 1)].answer(call, Fault::None);
            self.queue_system_answer(number, event, None);
        }
        self.drain();
        if let Some(task) = self.procedure {
            self.send(root::Event::connector_up(1, jig::Up::Procedures(jig::procedures::Up::Wake { task })));
        }
    }
}

impl World {
    pub fn say(&mut self, key: u8) -> u64 {
        let mut text = [0; 4];
        let words = char::from(key).encode_utf8(&mut text);
        let task = self.assigned.as_ref().expect("assigned chat").task;
        self.send(root::Event::Engine(core::Event::Party(core::engine::party::In::Act {
            act: Box::new(jig_domain_contract::ops::Act::one(
                jig_domain_contract::ops::Actor::Party {
                    reply: ReplyTo::new(Token::new(3000 + u64::from(key))),
                    sign_in: self.sign_in.expect("signed in"),
                    key: [key; 16],
                },
                jig_domain_contract::requests::ApplicationScope::Project(1),
                jig_domain_contract::ops::Op::Message {
                    task,
                    words: Box::from(words.as_bytes()),
                    kind: jig_domain_contract::ops::MessageKind::Words,
                },
            )),
            carrying: None,
            models: Box::new([]),
        })));
        self.people_answers
            .iter()
            .rev()
            .find_map(|reply| match reply {
                people::Reply::Outcome(people::Outcome::Said { message, .. }) => Some(*message),
                people::Reply::Signer(_)
                | people::Reply::Full { .. }
                | people::Reply::SignedIn { .. }
                | people::Reply::SignedOut
                | people::Reply::Renewed { .. }
                | people::Reply::Outcome(_)
                | people::Reply::Refused(_)
                | people::Reply::Again(_) => None,
            })
            .expect("durable words")
    }

    pub fn turn(&mut self, number: u32, spent: u64, read: Option<u64>, body: &[u8]) {
        self.send_turn(number, spent, read, body, None, &[]);
    }

    pub fn window_turn(&mut self, number: u32, spent: u64, read: Option<u64>, body: &[u8]) {
        self.send_turn(number, spent, read, body, Some(true), &[]);
    }

    pub fn turn_refusing(&mut self, number: u32, spent: u64, read: Option<u64>, refused: &[u64], body: &[u8]) {
        self.send_turn(number, spent, read, body, None, refused);
    }

    fn send_turn(
        &mut self,
        number: u32,
        spent: u64,
        read: Option<u64>,
        body: &[u8],
        opens: Option<bool>,
        refused: &[u64],
    ) {
        self.last_read = read;
        let assignment = self.assigned.as_ref().expect("assigned chat");
        self.send(root::Event::Turn {
            opens_window: opens.unwrap_or(number == 1 && assignment.transcript.is_empty()),
            refused: refused.into(),
            channel: Token::new(7),
            task: assignment.task,
            attempt: assignment.attempt,
            turn: number,
            cumulative: spent,
            read,
            transcript: body.into(),
        });
    }

    /// A scripted executor takes a timer so its later park can await input.
    pub fn await_timer(&mut self, task: u64) {
        let subscription = u64::MAX.checked_sub(task).expect("scripted subscription number");
        if self
            .domain
            .core()
            .tasks
            .task(task)
            .expect("timer task")
            .subscriptions
            .iter()
            .any(|item| item.number == subscription)
        {
            return;
        }
        self.send(jig_test_domain::test_support::drive(jig_test_domain::test_support::task_input(
            tasks::Event::Subscribe {
                reads_project: false,
                reply_to: ReplyTo::new(Token::new(subscription)),
                task,
                subscription: tasks::Subscription {
                    number: subscription,
                    kind: tasks::SubscriptionKind::Timer { at: Wall::from_nanos(u64::MAX), period: None },
                },
            },
        )));
    }

    /// Park a scripted executor that is waiting for a later input.
    pub fn park_for_message(&mut self, cumulative: u64) {
        let task = self.assigned.as_ref().expect("assigned chat").task;
        self.await_timer(task);
        self.end(tasks::End::Parked, cumulative);
    }

    pub fn end(&mut self, end: tasks::End, cumulative: u64) {
        let event = self.end_event(end, cumulative);
        self.send(event);
    }

    #[must_use]
    pub fn end_event(&self, end: tasks::End, cumulative: u64) -> root::Event {
        let assignment = self.assigned.as_ref().expect("assigned chat");
        root::Event::Answer {
            read: self.last_read,
            refused: Box::new([]),
            channel: Token::new(7),
            task: assignment.task,
            attempt: assignment.attempt,
            cumulative,
            end,
        }
    }

    pub fn host_call(&mut self, name: &[u8], tool: &[u8], input: &[u8], writes: bool) -> Token {
        let before = self.host_calls.len();
        self.send_host_call(1, name, tool, input, writes);
        assert_eq!(self.host_calls.len(), before + 1, "one fresh call reaches its handler");
        self.host_calls[before].0
    }

    pub fn send_host_call(&mut self, completion: u32, name: &[u8], tool: &[u8], input: &[u8], writes: bool) {
        let address = (Token::new(self.task()), Token::new(self.attempt()));
        let protocol = self.peers.as_mut().map_or(&mut self.protocol, |peer| &mut peer.protocol);
        let event = protocol.manual(
            Token::new(7),
            address,
            completion,
            crate::protocol::ObservedCall { name: name.into(), tool: tool.into(), input: input.into(), writes },
        );
        self.send(event);
    }
}

impl World {
    pub fn retry_due(&mut self) {
        self.wall += 1_000_000_000;
        self.send(root::Event::Timer(core::Timer::Tasks));
    }
}

impl World {
    #[must_use]
    pub fn wall_time(&self) -> Wall {
        Wall::from_nanos(self.wall)
    }

    pub fn finish_lookups(&mut self) {
        self.hold_lookups = false;
        for (number, call) in std::mem::take(&mut self.pending_lookups) {
            let event = self.systems[usize::from(number - 1)].answer(call, Fault::None);
            self.queue_system_answer(number, event, None);
        }
        self.drain();
    }

    pub fn waiting_judge(&mut self) {
        self.queue_system_answer(
            2,
            connector::SystemEvent::Fact {
                resource: jig_test_connector_kit::path(1, 1),
                fact: connector::Fact { state: None, observed: Wall::from_nanos(self.wall), pending: true },
                origin: connector::Origin::Other,
            },
            None,
        );
        self.drain();
    }
}

mod stopping;

impl World {
    /// Offer a public story's controlled input without releasing or applying commits.
    pub fn public_offer(&mut self, mut event: root::Event) {
        self.public_rule_input(&mut event);
        self.offer(event);
    }
}
