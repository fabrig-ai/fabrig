//! Direct root fixture shared by focused routes and the ending sweep.

use crate::observed_run::ObservedRun;
use jig_conformance::store_check::StoreChecks;
use jig_domain_core::engine::store as engine_store;
use jig_domain_core::test_access;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use skein_lib::{Duration, Env, Queue, ReplyTo, Time, Token, Wall};
use std::collections::VecDeque;
use temper_engine_domain as engine;
use temper_engine_domain::{Delivery, Key, Record, Write};

use crate::check;
use crate::protocol::Protocol;
use crate::store::Store;
use crate::walking::{config, limits};

#[derive(Clone, Copy)]
enum TransactionTrace {
    Keep,
    Omit,
}

enum WindowText {
    Fixture,
    Service,
}

pub(crate) enum WorkHome {
    Ordinary,
    Laid(u32),
}

pub struct Driver {
    pub ends: crate::ends::Ends,
    pub(crate) store_checks: check::Run,
    pub(crate) store_finding: Option<String>,
    pub(crate) broken: crate::oracle::Fixture,
    pub(crate) restart_config: engine::Config,
    /// A story started work from a home the cold oracle will have to read again.
    pub(crate) work_home: Option<WorkHome>,
    /// Set to `Some(Default::default())` to capture the next successful oracle close.
    pub close_observation: Option<crate::oracle::CloseObservation>,
    creating: jig_test_profile::fixtures::Creating,
    pub forge: Option<crate::forge_stand::ForgeStand>,
    pub root: engine::Domain,
    pub env: Env<engine::Limits>,
    pub out: Queue<engine::Request>,
    pub events: VecDeque<engine::Event>,
    pub store: Store,
    pub delivered: Vec<Delivery>,
    /// Fake push service at the root boundary.
    pub pushes: Vec<engine::Push>,
    /// Answers in delivery order, Made when the story supplies none.
    pub push_answers: VecDeque<engine::PushAnswer>,
    /// The protocol layer this world plays: decodes, renders, outcomes, accounts.
    pub protocol: Protocol,
    pub serial: u64,
    pub stopped: bool,
    pub fail_archive_once: bool,
    pub transactions: Vec<Vec<Write>>,
    trace_transactions: TransactionTrace,
    pub host_requests: Vec<Box<engine::HostRequest>>,
    /// Load count at each switch ask, to observe its position in the script.
    pub switches: Vec<usize>,
    /// Every store load the root asked for, by its owner, in order.
    pub loads: Vec<(Token, temper_engine_domain::Range)>,
    pub point_loads: Vec<(Token, engine_store::Range)>,
    pub note_loads: Vec<(Token, jig_domain_notes::Range)>,
    /// Each held port window issued to the store, by port token and task number.
    pub windows: Vec<(Token, u64)>,
    window_text: WindowText,
    /// How many inputs `try_step` handed back at the backlog watermark; the
    /// world offers each again later.
    pub returned: u32,
    /// Other outward outputs, including the durable limit-settings word.
    pub immediate: Vec<engine::Request>,
    /// Whether the deployment's first period was sent once the root was ready.
    pub period_sent: bool,
    /// Outputs collected, including deliveries that need no reply or commit.
    pub(crate) collected: u64,
    checks: crate::checks::Checks,
    inspection: skein_world::inspect::Inspection,
    iteration: u64,
}

impl Driver {
    /// Keep service renderings rather than treating fixture turn bodies as text.
    pub fn use_service_window_text(&mut self) {
        self.window_text = WindowText::Service;
    }

    /// Replace the cold-start configuration together with the root it describes.
    pub fn reopen(&mut self, configuration: engine::Config) {
        self.store.crash(0);
        self.stopped = false;
        self.out.clear();
        self.replace_root(configuration);
        self.events.clear();
        self.delivered.clear();
        self.send(engine::Event::Restart { pending: false });
        if self.forge.is_some() {
            self.connect_forges();
        }
    }
    /// Copy the configuration used by this driver's restart oracle.
    #[must_use]
    pub fn restart_configuration(&self) -> engine::Config {
        crate::oracle::config::copy(&self.restart_config)
    }

    /// Replace a root together with the configuration used by its restart oracle.
    pub fn replace_root(&mut self, mut configuration: engine::Config) {
        for worker in &mut configuration.core.defaults.workers {
            worker.places = self.env.limits.fleet.slots;
        }
        self.store_checks.replace_config(&mut self.restart_config, crate::oracle::config::copy(&configuration));
        self.protocol.models.clone_from(&configuration.core.settings.models);
        self.root = engine::Domain::new(configuration, &self.env.limits).expect("restart configuration");
        self.ends.restarted(self.env.now);
    }
    /// Transfer a cold-cut fixture's store; its receiving root runs the oracle.
    pub fn take_store(&mut self) -> Store {
        self.broken = crate::oracle::Fixture::Transferred;
        self.store_finding = None;
        self.store_checks(StoreChecks::none("its store moved on to another driver"));
        self.store.take_for_drop()
    }
    /// Consume a cold-cut driver without opening a replacement store for its destructor.
    pub(crate) fn into_store(mut self) -> Store {
        self.take_store()
    }
    #[must_use]
    pub fn new(store: Store) -> Driver {
        Driver::configured(store, [config(91), config(91)], &limits())
    }
    #[must_use]
    pub fn forge() -> Driver {
        let mut driver = Driver::configured(Store::new(), [config(71), config(71)], &crate::fixtures::forge_limits());
        driver.forge = Some(crate::forge_stand::ForgeStand::new());
        driver.connect_forges();
        driver
    }

    /// Independent constructions of the same full configuration: bootstrap and cold restore.
    /// Fixture-only array builders keep that constructor in one place rather than cloning
    /// jig's Config field by field (a test-only closure departure from programming-model.md, 1).
    #[must_use]
    pub fn configured(mut store: Store, configs: [engine::Config; 2], limits: &engine::Limits) -> Driver {
        let [bootstrap, config] = configs;
        if store.rows.is_empty() {
            store = crate::fixtures::restored_over(store, bootstrap, limits);
        }
        Self::cold(store, config, limits)
    }

    /// A kept deployment with budgets on, before its root opens the store.
    #[must_use]
    pub fn with_budgets_on(mut self) -> Self {
        assert_eq!(self.iteration, 0, "seed budgets before the first step");
        self.store.seed_budgets_on();
        self
    }

    /// A cold root with a story's byte budget, shared by its construction and environment.
    #[must_use]
    pub fn with_budget(
        store: Store,
        config: engine::Config,
        limits: &engine::Limits,
        transcript_memory: u64,
    ) -> Driver {
        let limits = engine::Limits { transcript_memory, ..*limits };
        Self::cold(store, config, &limits)
    }

    /// An empty deployment for stories that exercise the real first-start cut itself.
    #[must_use]
    pub fn cold(store: Store, config: engine::Config, limits: &engine::Limits) -> Driver {
        Self::cold_tracing(store, config, limits, TransactionTrace::Keep)
    }

    /// Bootstraps a store for another driver; it observes the same start and
    /// commit outcomes, but no story reads this driver's transaction trace.
    pub(crate) fn bootstrap(store: Store, config: engine::Config, limits: &engine::Limits) -> Driver {
        Self::cold_tracing(store, config, limits, TransactionTrace::Omit)
    }

    fn cold_tracing(
        store: Store,
        mut config: engine::Config,
        limits: &engine::Limits,
        trace_transactions: TransactionTrace,
    ) -> Driver {
        // Nominal fixture workers offer the scenario's full fleet capacity.
        for worker in &mut config.core.defaults.workers {
            worker.places = limits.fleet.slots;
        }
        let config_seed = config.core.seed;
        let mut protocol = Protocol::default();
        protocol.models.clone_from(&config.core.settings.models);
        let mut ends = crate::ends::Ends::new(config.core.seed, crate::ends::OPENING);
        ends.restarted(Time::ZERO);
        Driver {
            ends,
            store_checks: check::Run::new(StoreChecks::one(config_seed)),
            store_finding: None,
            broken: crate::oracle::Fixture::Checked,
            restart_config: crate::oracle::config::copy(&config),
            work_home: None,
            close_observation: None,
            creating: jig_test_profile::fixtures::Creating::new(&config.core, limits.tasks.tree_tasks),
            forge: None,
            root: engine::Domain::new(config, limits).expect("valid engine configuration"),
            env: Env { now: Time::ZERO, wall: Wall::EPOCH, limits: *limits },
            out: Queue::uncapped(),
            events: VecDeque::from([engine::Event::Restart { pending: store.pending_generation }]),
            store,
            delivered: Vec::new(),
            pushes: Vec::new(),
            push_answers: VecDeque::new(),
            protocol,
            serial: 100,
            stopped: false,
            fail_archive_once: false,
            transactions: Vec::new(),
            trace_transactions,
            host_requests: Vec::new(),
            switches: Vec::new(),
            loads: Vec::new(),
            point_loads: Vec::new(),
            note_loads: Vec::new(),
            windows: Vec::new(),
            window_text: WindowText::Fixture,
            returned: 0,
            immediate: Vec::new(),
            period_sent: false,
            collected: 0,
            checks: crate::checks::Checks::new(config_seed),
            inspection: skein_world::inspect::Inspection::new("engine", temper_engine_inspect::KINDS),
            iteration: 0,
        }
    }
    #[must_use]
    pub fn with_repositories(
        store: Store,
        configs: [engine::Config; 2],
        limits: &engine::Limits,
        repositories: &[(&[u8], &[u8], u32)],
    ) -> Driver {
        let mut driver = Self::configured(store, configs, limits);
        driver.forge = Some(crate::forge_stand::ForgeStand::with(repositories));
        driver.connect_forges();
        driver
    }

    /// Reconnect the forge when the oracle reopens a home with laid work.
    pub fn keep_work_home(&mut self, _project: u32) {
        if !matches!(self.work_home, Some(WorkHome::Laid(_))) {
            self.work_home = Some(WorkHome::Ordinary);
        }
    }

    /// The cold readback of laid work opens on the same laid site, not a
    /// restarted running playground (whose reset is tested separately).
    pub fn keep_laid_playground(&mut self, project: u32) {
        self.work_home = Some(WorkHome::Laid(project));
    }

    /// Play routing access for this fixture's configured fake forges.
    pub fn connect_forges(&mut self) {
        for configured in &self.restart_config.forges {
            if let Some(event) = crate::fixtures::connection(&self.restart_config, configured.number) {
                self.events.push_back(event);
            }
        }
        // A playground creates its fake after configuration, not from a seed entry.
        if let Some(row) = self.root.playground()
            && row.state == temper_engine_domain_forge::PlaygroundState::Laid
            && !self.restart_config.forges.iter().any(|forge| forge.number == row.forge)
        {
            self.events.push_back(engine::Event::Forge(Box::new(temper_engine_domain_forge::Event::Connection {
                forge: row.forge,
                state: temper_engine_domain_forge::Connection::Connected { id: 1, login: b"temper".as_slice().into() },
            })));
        }
    }

    /// Offer one input through admission; an input the journal cannot take
    /// is handed back to the world, which keeps it.
    pub fn send(&mut self, event: engine::Event) {
        let event = self.protocol.arrival(event, &self.root, &self.env.limits);
        if crate::waits_for_start(&self.root, &event) {
            self.events.push_back(event);
            return;
        }
        if let Err(event) = engine::try_step(&mut self.root, &self.env, event) {
            self.returned += 1;
            self.events.push_back(event);
        }
        engine::release(&mut self.root, &self.env, &mut self.out);
        self.collect();
        self.root.reclaim();
    }

    /// Offer an input with the service's retained-head discipline: a refusal
    /// waits ahead of later root inputs (temper-engine-service's `engine.rs:124`,
    /// retried at `engine.rs:320`). Store terminals can still advance durability.
    pub fn send_retaining(&mut self, event: engine::Event) {
        let event = self.protocol.arrival(event, &self.root, &self.env.limits);
        if crate::waits_for_start(&self.root, &event) {
            self.events.push_back(event);
            return;
        }
        if let Err(event) = engine::try_step(&mut self.root, &self.env, event) {
            self.returned += 1;
            self.events.push_front(event);
        }
        engine::release(&mut self.root, &self.env, &mut self.out);
        self.collect();
        self.root.reclaim();
    }

    /// Take the selected window's queued replies, leaving every other event in order.
    pub fn take_window_replies(&mut self, load: Token) -> Vec<engine::Event> {
        let (window, other) =
            std::mem::take(&mut self.events).into_iter().partition(|event| answer_token(event) == Some(load));
        self.events = other;
        window.into()
    }

    #[expect(clippy::too_many_lines, reason = "the world routes each root request in its collection pass")]
    pub fn collect(&mut self) {
        self.store.record_wall =
            self.store.record_wall.max(test_access::core(self.root.test_engine()).inspection_wall());
        self.collected += u64::from(self.out.len());
        for _ in 0..self.out.len() {
            let request = self.out.pop().expect("output count");
            let request = if let engine::Request::Store(engine::StoreRequest::PartRead { waiter, range }) = request {
                let result = self.store.read(range);
                self.events.push_back(engine::Event::Store(engine::StoreInput::PartLoaded { waiter, result }));
                continue;
            } else {
                request
            };
            let request =
                if let engine::Request::Store(engine::StoreRequest::Engine(engine_store::Out::Load { load, range })) =
                    request
                {
                    let range = match range {
                        engine_store::Range::Window { task, from } => {
                            self.windows.push((load, task));
                            self.events.extend(self.store.window(load, task, from).into_iter().map(|answer| {
                                let answer = match self.window_text {
                                    WindowText::Fixture => transcript_text(answer),
                                    WindowText::Service => answer,
                                };
                                engine::Event::Store(engine::StoreInput::Engine(answer))
                            }));
                            continue;
                        }
                        other => other,
                    };
                    match &range {
                        engine_store::Range::Read(_) | engine_store::Range::Output { .. } => {}
                        engine_store::Range::Notes(range) => self.note_loads.push((load, range.clone())),
                        engine_store::Range::Start { .. } => {
                            unreachable!("start requests use the bounded page and switch adapter")
                        }
                        engine_store::Range::Window { .. } => unreachable!("window answered above"),
                        engine_store::Range::Record(key) => {
                            self.point_loads.push((load, engine_store::Range::Record(key.clone())));
                        }
                        engine_store::Range::Proposal { task, proposal } => self
                            .point_loads
                            .push((load, engine_store::Range::Proposal { task: *task, proposal: *proposal })),
                    }
                    let result = if self.fail_archive_once
                        && matches!(
                            range,
                            engine_store::Range::Record(jig_domain_core::Key::Core(
                                jig_domain_core::CoreKey::EscalationDecision { .. }
                            ))
                        ) {
                        self.fail_archive_once = false;
                        engine_store::Answer::Failed(engine_store::Failure::Failed)
                    } else {
                        self.store.load(range)
                    };
                    self.events.push_back(engine::Event::Store(engine::StoreInput::Engine(engine_store::In::Loaded {
                        load,
                        result,
                    })));
                    continue;
                } else {
                    request
                };
            let request = match self.protocol.play(request) {
                Ok(events) => {
                    self.events.extend(events);
                    continue;
                }
                Err(request) => *request,
            };
            match request {
                engine::Request::ToChild(released) => self.events.push_back(engine::Event::Released(released)),
                engine::Request::Store(engine::StoreRequest::Catalogue { names }) => self.store.catalogue(names),
                engine::Request::Store(engine::StoreRequest::Switch) => {
                    self.switches.push(self.loads.len());
                    let answer = self.store.switch();
                    self.events.push_back(engine::Event::Store(answer));
                }
                engine::Request::Store(engine::StoreRequest::Commit { number, writes }) => {
                    if matches!(self.trace_transactions, TransactionTrace::Keep) {
                        self.transactions.push(writes.to_vec());
                    }
                    self.store.pending.push_back((number, writes));
                }
                engine::Request::Store(engine::StoreRequest::Checkpoint { token }) => {
                    let terminal = self.store.checkpoint(token);
                    self.events.push_back(engine::Event::Store(terminal));
                }
                engine::Request::Store(engine::StoreRequest::Load { owner, range, after, most, bytes }) => {
                    self.loads.push((owner, range.clone()));
                    let terminal = self.store.page_terminal(&range, after.as_ref(), most);
                    self.events.extend(self.store.take_missing(owner).into_iter().map(engine::Event::Store));

                    assert!(bytes >= self.env.limits.loads.bytes);
                    self.events.push_back(engine::Event::Store(page_at_owner(terminal, owner, most)));
                }
                engine::Request::Party(engine::PartyRequest::Deliver(Delivery::Push(push))) => {
                    self.events.push_back(engine::Event::Forge(Box::new(temper_engine_domain_forge::Event::Pushed {
                        party: push.party,
                        device: push.device,
                        endpoint: push.endpoint.clone(),
                        answer: self.push_answers.pop_front().unwrap_or(engine::PushAnswer::Made),
                    })));
                    self.pushes.push(push);
                }
                engine::Request::Worker(
                    engine::WorkerRequest::Deliver(Delivery::Providers(_)) | engine::WorkerRequest::Settings(_),
                )
                | engine::Request::Party(engine::PartyRequest::Deliver(Delivery::Providers(_)))
                | engine::Request::Start { .. }
                | engine::Request::StartRefused { .. } => {}
                engine::Request::Worker(engine::WorkerRequest::Deliver(delivery))
                | engine::Request::Party(engine::PartyRequest::Deliver(delivery)) => {
                    self.delivered.push(delivery);
                }
                engine::Request::Forge { call, repository, op } => {
                    self.forge.as_mut().expect("root route fixture has a forge").call(
                        call,
                        repository,
                        op,
                        &self.env.limits.forge.client,
                    );
                }
                engine::Request::ChoosePlace { request, kind, .. } => {
                    let port = 3000;
                    let place = temper_engine_domain_forge::Place {
                        api: temper_engine_domain_forge::Address {
                            host: b"127.0.0.1".as_slice().into(),
                            port,
                            tls: None,
                        },
                        git: format!("http://127.0.0.1:{port}").into_bytes().into_boxed_slice(),
                        web: None,
                    };
                    let git_program = match kind {
                        temper_engine_domain_forge::BoxKind::Owned => None,
                        temper_engine_domain_forge::BoxKind::Fake => Some(b"/data/demo/bin/git".as_slice().into()),
                    };
                    self.events.push_back(engine::Event::Forge(Box::new(
                        temper_engine_domain_forge::Event::PlaceChosen { request, place: Some(place), git_program },
                    )));
                }
                engine::Request::AdoptAccess { forge, request, .. } => {
                    self.events.push_back(engine::Event::Forge(Box::new(
                        temper_engine_domain_forge::Event::AccessAnswered { forge, request, answer: Ok(()) },
                    )));
                }
                engine::Request::Stop => self.stopped = true,
                engine::Request::Worker(engine::WorkerRequest::Host(request)) => self.host_requests.push(request),
                other @ (engine::Request::Party(_)
                | engine::Request::Store(_)
                | engine::Request::Account(_)
                | engine::Request::LimitSettingsCommitted { .. }
                | engine::Request::ForgeKept(_)
                | engine::Request::ForgeGone { .. }
                | engine::Request::BoxGroup { .. }
                | engine::Request::PlaygroundActs { .. }
                | engine::Request::ResetAct { .. }
                | engine::Request::BoxRemove { .. }
                | engine::Request::Connect { .. }
                | engine::Request::Replace { .. }
                | engine::Request::Manifest { .. }
                | engine::Request::WelcomeRepository { .. }
                | engine::Request::Reachable { .. }
                | engine::Request::LinkStart { .. }
                | engine::Request::LinkFinish { .. }
                | engine::Request::Install { .. }
                | engine::Request::Accept { .. }
                | engine::Request::EraseCarried { .. }
                | engine::Request::MakingCopied { .. }
                | engine::Request::SetUp { .. }
                | engine::Request::Bound { .. }
                | engine::Request::Setup { .. }
                | engine::Request::Busy(_)
                | engine::Request::Unsettled(_)
                | engine::Request::Restarting { .. }
                | engine::Request::LayPlayground(_)
                | engine::Request::Drained) => self.immediate.push(other),
            }
            assert!(
                self.store.pending.len() <= usize::try_from(self.env.limits.journal.commits).expect("commit edge fits"),
                "the root never sends more commits than the store takes in flight: pending={} edge={}",
                self.store.pending.len(),
                self.env.limits.journal.commits,
            );
        }
    }

    pub fn advance(&mut self, apply: bool) {
        self.iteration += 1;
        self.checks.step(self.env.now, self.iteration).unwrap_or_else(|finding| panic!("{finding}"));
        if let Some(forge) = &mut self.forge {
            self.events.extend(forge.replies());
        }
        if self.ends.awaiting_open() && self.root.ready() {
            self.ends.opened(self.env.now);
        }
        if !self.period_sent && self.root.ready() {
            self.period_sent = true;
            self.period();
        }
        if let Some(index) = self.events.iter().position(|event| !crate::waits_for_start(&self.root, event)) {
            let event = self.events.remove(index).expect("eligible queued input");
            self.send(event);
        }
        if apply {
            let previous = self.store.applied;
            let committed = self.store.tick(false).expect("direct store commit");
            self.check_commit(previous);
            if let Some(number) = committed {
                self.send(engine::Event::Store(engine::StoreInput::Committed { number, fill: 0 }));
            }
        }
        crate::poll(&mut self.root, &self.env, &mut self.out);
        self.collect();
        self.root.reclaim();
        if self.ends.awaiting_open() && self.root.ready() {
            self.ends.opened(self.env.now);
        }
        self.ends.step(self.env.now, &self.store).unwrap_or_else(|finding| panic!("{finding}"));
    }

    /// Make one pending commit durable and check it, leaving its acknowledgement to the caller.
    pub fn apply_commit(&mut self) -> u64 {
        let previous = self.store.applied;
        let number = self.store.apply();
        self.check_commit(previous);
        number
    }

    /// Choose which of this run's subsequent commits rehearse a start.
    pub fn store_checks(&mut self, checks: StoreChecks) {
        self.store_checks = check::Run::new(checks);
    }

    #[must_use]
    pub fn store_check_counts(&self) -> &StoreChecks {
        self.store_checks.counts()
    }

    /// Read and consume the first store-check finding, as a referee reads its run.
    pub fn check_store(&mut self) -> Result<(), String> {
        self.store_finding.take().map_or(Ok(()), Err)
    }

    fn check_commit(&mut self, previous: u64) {
        let result = self.store_checks.committed(&self.store, &self.restart_config, &self.env, previous);
        if self.store_finding.is_none() {
            self.store_finding = result.err();
        }
    }

    /// Drive immediate work while a story deliberately keeps a fleet deadline armed.
    pub fn pump(&mut self) {
        self.drain(200);
        assert!(self.events.is_empty() && self.store.pending.is_empty(), "immediate work drained: {:?}", self.root);
    }

    /// Drain without firing timers or changing either injected clock. Even an
    /// already due timer waits for the story's explicit `fire_at` or `settle`.
    pub(crate) fn drain(&mut self, steps: usize) {
        let mut quiet = 0;
        for _ in 0..steps {
            let commit = self.store.applied;
            // A delivery-only pass still makes progress even without a commit.
            let collected = self.collected;
            self.advance(true);
            if self.collected == collected && self.idle_since(commit) {
                quiet += 1;
                if quiet == 2 {
                    self.check_quiet();
                    return;
                }
            } else {
                quiet = 0;
            }
        }
    }

    pub(crate) fn check_quiet(&mut self) {
        self.checks.observe_wall(self.store.record_wall);
        self.checks
            .quiet_reusing(&self.root, self.env.now, self.iteration, &mut self.inspection, &[])
            .unwrap_or_else(|finding| panic!("{finding}"));
    }

    /// The restart oracle's immediate-work fence. Quiescent also waits for
    /// fleet alarms; this fence leaves firing and advancing clocks to the caller.
    pub(crate) fn idle_since(&self, commit: u64) -> bool {
        self.root.ready()
            && !self.root.forge_work_ready()
            && self.root.held_bytes() == 0
            && self.events.is_empty()
            && self.out.is_empty()
            && self.store.idle()
            && self.store.held.is_empty()
            && self.forge.as_ref().is_none_or(crate::forge_stand::ForgeStand::quiescent)
            && self.store.applied == commit
    }

    /// Move through every kept bound, draining its immediate work before going on.
    pub fn advance_to(&mut self, at: Time) {
        assert!(at >= self.env.now, "the story clock moves forward");
        while let Some(bound) = self.checks.next_bound().filter(|bound| *bound < at) {
            if bound < self.env.now {
                self.checks.step(self.env.now, self.iteration).unwrap_or_else(|finding| panic!("{finding}"));
            }
            self.move_clock(bound);
            self.fire();
            self.settle();
            if self.checks.next_bound().is_some_and(|next| next <= bound) {
                self.checks.step(at, self.iteration).unwrap_or_else(|finding| panic!("{finding}"));
            }
        }
        self.move_clock(at);
        self.checks.step(at, self.iteration).unwrap_or_else(|finding| panic!("{finding}"));
    }

    fn advance_rate_wait(&mut self, due: Option<Time>, within: Time) {
        let fake_due = self.forge.as_mut().and_then(|forge| forge.laying().0.next_deadline());
        let next = skein_lib::earliest(skein_lib::earliest(due, fake_due), self.checks.next_bound());
        if let Some(next) = next.filter(|&next| self.env.now < next && next <= within) {
            self.advance_to(next);
            if let Some(forge) = &mut self.forge {
                let (_, env) = forge.laying();
                env.now = self.env.now;
                env.wall = self.env.wall;
            }
        }
    }

    fn move_clock(&mut self, at: Time) {
        let elapsed = at.as_nanos().saturating_sub(self.env.now.as_nanos());
        self.env.wall = Wall::from_nanos(self.env.wall.as_nanos().saturating_add(elapsed));
        self.env.now = at;
    }

    /// Fire timers at an absolute simulated time; the caller drives their outputs.
    pub fn fire_at(&mut self, elapsed: Duration) {
        self.advance_to(Time::from_nanos(elapsed.as_nanos()));
        self.env.wall = Wall::from_nanos(elapsed.as_nanos());
        self.fire();
    }

    fn fire(&mut self) {
        engine::fire(&mut self.root, &self.env);
        engine::release(&mut self.root, &self.env, &mut self.out);
        self.collect();
    }

    pub fn settle(&mut self) {
        self.settle_with_parts(0);
    }

    /// Settle the world, letting forge requests wait for their rate window within the story's deadline.
    pub fn settle_before(&mut self, deadline: Time) {
        self.settle_with_clock(0, Some(deadline));
    }

    /// A quiescent root may still own the story's durable, not yet retired run parts.
    pub fn settle_with_parts(&mut self, part_bytes: u64) {
        self.settle_with_clock(part_bytes, None);
    }

    fn settle_with_clock(&mut self, part_bytes: u64, within: Option<Time>) {
        for _ in 0..200 {
            let collected = self.collected;
            let applied = self.store.applied;
            self.advance(true);
            let mut deadline = self.root.next_deadline(&self.env);
            if deadline.is_some_and(|due| due <= self.env.now) {
                // A timer pass cannot advance released work. Give a ready
                // continuation or store reply the extra pass instead.
                match engine::due(&self.root, &self.env) {
                    Some(engine::Due::Resume) => self.advance(true),
                    Some(engine::Due::Fire) | None => self.fire(),
                }
                deadline = self.root.next_deadline(&self.env);
            }
            if deadline.is_none_or(|due| due > self.env.now)
                && self.events.is_empty()
                && self.store.pending.is_empty()
                && self.forge.as_ref().is_none_or(crate::forge_stand::ForgeStand::quiescent)
            {
                if self.root.quiescent() {
                    // A stopped root is never quiescent: Domain::quiescent requires ready(),
                    // false once the journal stops. Bytes it drops uncounted never reach this check.
                    assert_eq!(
                        self.root.held_bytes(),
                        part_bytes,
                        "a quiescent root holds only the named durable parts"
                    );
                    self.check_quiet();
                    return;
                }
                if let Some(within) = within
                    && collected == self.collected
                    && applied == self.store.applied
                    && !self.root.forge_work_ready()
                    && self.root.forge().inspection_client().is_held(self.env.now)
                {
                    self.advance_rate_wait(deadline, within);
                }
            }
        }
        panic!(
            "seed {}: at {} ns, iteration {}: engine direct drain: immediate work did not settle in 200 steps: {:?}",
            self.restart_config.core.seed,
            self.env.now.as_nanos(),
            self.iteration,
            self.root
        );
    }

    /// One worker's empty hello on `channel`.
    pub fn hello(&mut self, channel: Token) {
        self.send(crate::protocol::hello(channel, Box::new([])));
    }

    /// A run's call of one engine tool, named by `call`.
    pub fn call(&mut self, channel: Token, task: u64, attempt: u64, call: u64, body: engine::Call) {
        let event = self.protocol.call(channel, task, attempt, call, body);
        self.send(event);
    }

    /// A run's answer, its outcome read back as `end`, temper's parts beside it.
    pub fn answer(
        &mut self,
        channel: Token,
        task: u64,
        attempt: u64,
        cumulative: u64,
        end: tasks::End,
        parts: engine::Parts,
    ) {
        let event = self.answer_event(channel, task, attempt, cumulative, end, parts);
        self.send(event);
    }

    /// Prepare an answer without offering it, so a story can retain it behind
    /// earlier channel records or choose its admission discipline.
    #[must_use]
    pub fn answer_event(
        &mut self,
        channel: Token,
        task: u64,
        attempt: u64,
        cumulative: u64,
        end: tasks::End,
        parts: engine::Parts,
    ) -> engine::Event {
        self.protocol.answer(channel, task, attempt, cumulative, end, parts)
    }

    /// The typed answer the root decided for the call named `call`, once rendered.
    #[must_use]
    pub fn answered(&self, call: u64) -> Option<&engine::CallAnswer> {
        let name = call.to_be_bytes();
        self.protocol.answers.iter().rev().find_map(|(named, answer)| (named.as_ref() == name).then_some(answer))
    }

    /// A fresh root over an independent copy of this driver's committed store.
    #[must_use]
    pub fn cold_fork(&self) -> Driver {
        Self::from_store_at(
            self.store.fork(),
            crate::oracle::config::copy(&self.restart_config),
            &self.env.limits,
            self.env.wall,
        )
    }

    /// Restart from a store at a chosen wall, without replaying the first-start source.
    #[must_use]
    pub fn from_store_at(store: Store, config: engine::Config, limits: &engine::Limits, wall: Wall) -> Driver {
        let mut driver = Self::cold(store, config, limits);
        driver.period_sent = true;
        driver.env.wall = wall;
        driver.env.now = Time::from_nanos(wall.as_nanos());
        driver.ends.no_opening(driver.env.now);
        driver.ends.restarted(driver.env.now);
        driver
    }

    /// The deployment's first period for project one, at its first start.
    pub fn period(&mut self) {
        self.send(engine::Event::Party(engine::PartyInput::Period { project: 1, period: 1, budget: 1000, next: None }));
    }

    pub fn sign_in(&mut self) {
        self.serial += 1;
        self.send(engine::Event::Party(engine::PartyInput::SignedIn {
            until: None,
            held: None,
            reply_to: ReplyTo::new(Token::new(self.serial)),
            identity: people::Identity {
                key: temper_engine_domain_forge::user_key(1, 7_u64),
                login: b"person".as_slice().into(),
                name: b"Person".as_slice().into(),
            },
        }));
    }

    /// Adopt this fixture's fake home, including its initial `.temper` files.
    pub fn adopt_way_home(&mut self, key: u8, files: &[(&[u8], &[u8])], checks: &[&[u8]]) {
        const REPOSITORY: u32 = 2;
        let files: Vec<_> = files.iter().map(|(path, words)| (REPOSITORY, *path, *words)).collect();
        self.forge = Some(crate::forge_stand::ForgeStand::with_checks_and_files(
            &[(b"org", b"repo", REPOSITORY)],
            checks,
            &files,
        ));
        self.connect_forges();
        self.send(engine::Event::Credential { number: 1, generation: 1, valid: Duration::from_secs(3600) });
        self.settle();
        let adoption = crate::fixtures::adoption(1);
        let project = adoption.project;
        let reply = Token::new(u64::from(key));
        self.send(engine::Event::Party(engine::PartyInput::Application {
            scope: people::ApplicationScope::Project(project),
            reply_to: ReplyTo::new(reply),
            sign_in: self.session(),
            key: [key; 16],
            digest: [key; 32],
            carried: None,
            request: engine::Application::Forge(temper_engine_domain_forge::Ask::Adopt(adoption)),
        }));
        self.settle();
        let revision = self.root.project_temper_revision(project).expect("the adopted home's method read");
        assert!(revision.method && revision.refused.is_none(), "fixture method: {revision:?}");
    }

    /// Keep a test delegate's narrowed authority and supply the shape of its named edge.
    pub fn recipe_member(&self, parent: u64, name: &[u8], mut member: engine::Delegate) -> engine::Delegate {
        let work = test_access::core(self.root.test_engine()).work(parent).expect("work with recipes");
        let recipe = work.named(name).expect("fixture recipe");
        member.recipe = Some(recipe.name.clone());
        member.charter = recipe.charter_ref(&work.name);
        member.contract = recipe.template.contract.clone();
        member.flags = recipe.template.flags;
        member.label = recipe.template.label;
        member.tracked = recipe.template.tracked;
        member.wake = recipe.template.wake;
        member
    }

    /// Start a piece of work through the party application, without filling a jig task batch.
    pub fn start_work(&mut self, key: u8, work: engine::StartWork) -> u64 {
        if self.root.project_temper_revision(work.project).is_some() {
            self.keep_work_home(work.project);
        }
        let reply = Token::new(u64::from(key));
        self.send(engine::Event::Party(engine::PartyInput::Application {
            scope: people::ApplicationScope::Project(work.project),
            reply_to: ReplyTo::new(reply),
            sign_in: self.session(),
            key: [key; 16],
            digest: [key; 32],
            carried: None,
            request: engine::Application::StartWork(Box::new(work)),
        }));
        self.settle();
        let answer = self.delivered.iter().rev().find_map(|delivery| match delivery {
            Delivery::Application { to, outcome, .. } if *to == ReplyTo::new(reply) => outcome.as_ref(),
            _ => None,
        });
        let Some(engine::ApplicationAnswer::Work(temper_engine_domain_forge::WorkOutcome::Started { task, .. })) =
            answer
        else {
            panic!("start work {key}: {answer:?}");
        };
        *task
    }

    /// A signed-in owner's chat, assigned to the one worker on channel 7.
    #[must_use]
    pub fn chat() -> (Driver, engine::Assignment) {
        Self::configured_chat([config(91), config(91)], &limits())
    }

    /// A standing chat that parks until its requester speaks again.
    #[must_use]
    pub fn open_chat() -> (Driver, engine::Assignment) {
        Self::assigned_task([config(91), config(91)], &limits(), |mut ask| {
            let Some(jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(batch) }) =
                ask.ops.get_mut(0)
            else {
                unreachable!()
            };
            batch[0].flags.ended_by = people::EndedBy::Requester;
            ask
        })
    }

    /// A chat with the story's bounded configuration.
    #[must_use]
    pub fn configured_chat(
        configuration: [engine::Config; 2],
        bounds: &engine::Limits,
    ) -> (Driver, engine::Assignment) {
        Self::assigned_task(configuration, bounds, |ask| ask)
    }

    /// A Finite report on the same worker, for stories that require a judged result.
    #[must_use]
    pub fn report() -> (Driver, engine::Assignment) {
        Self::assigned_task([config(91), config(91)], &limits(), crate::walking::as_report)
    }

    fn assigned_task(
        configuration: [engine::Config; 2],
        bounds: &engine::Limits,
        initial: fn(people::PartyIntent) -> people::PartyIntent,
    ) -> (Driver, engine::Assignment) {
        let mut driver = Driver::configured(Store::new(), configuration, bounds);
        driver.hello(Token::new(7));
        driver.settle();
        driver.sign_in();
        driver.settle();
        let ask = initial(driver.chat_ask(1, crate::walking_referee::QUESTION));
        driver.send(engine::Event::Party(engine::PartyInput::Act {
            act: Box::new({
                let intent = ask;
                jig_domain_contract::ops::Act {
                    by: jig_domain_contract::ops::Actor::Party {
                        reply: ReplyTo::new(Token::new(1001)),
                        sign_in: driver.session(),
                        key: [31; 16],
                    },
                    scope: intent.scope,
                    ops: intent.ops,
                    compound: intent.compound,
                }
            }),
            carrying: None,
            models: Box::new([]),
            kinds: Box::new([]),
        }));
        driver.settle();
        let assignment = driver.last_assignment();
        (driver, assignment)
    }

    #[must_use]
    pub fn chat_ask(&self, project: u32, words: &[u8]) -> jig_domain_people::PartyIntent {
        crate::walking::configured_chat(
            &self.creating,
            &self.store.rows,
            self.env.limits.tasks.tree_tasks,
            project,
            words,
        )
    }

    /// `task`'s durable live row, if it is live.
    #[must_use]
    pub fn task(&self, task: u64) -> Option<&tasks::TaskRecord> {
        let key = Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Live(task)));
        if let Some(Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(row)))) = self.store.rows.get(&key)
        {
            Some(row)
        } else {
            None
        }
    }

    /// The latest durable assignment.
    #[must_use]
    pub fn last_assignment(&self) -> engine::Assignment {
        self.delivered
            .iter()
            .rev()
            .find_map(|delivery| {
                if let Delivery::Assigned { assignment, .. } = delivery {
                    Some(assignment.as_ref().clone())
                } else {
                    None
                }
            })
            .expect("durable assignment")
    }

    /// The latest durable assignment with the charter handed to the worker.
    #[must_use]
    pub fn last_run(&self) -> ObservedRun {
        self.delivered
            .iter()
            .rev()
            .find_map(|delivery| match delivery {
                Delivery::Assigned { assignment, fitted, .. } => Some(ObservedRun::from_delivery(assignment, fitted)),
                _ => None,
            })
            .expect("durable assignment")
    }

    /// The owner's words `[key]` to `task`, settled; the message's number.
    pub fn say(&mut self, task: u64, key: u8) -> u64 {
        self.send(say_ask(self.session(), task, key));
        self.settle();
        self.delivered
            .iter()
            .rev()
            .find_map(|delivery| {
                if let Delivery::WebReply {
                    reply: people::Reply::Outcome(people::Outcome::Said { task: named, message, .. }),
                    ..
                } = delivery
                    && *named == task
                {
                    Some(*message)
                } else {
                    None
                }
            })
            .expect("committed keyed word")
    }

    #[must_use]
    pub fn session(&self) -> u64 {
        self.delivered
            .iter()
            .find_map(|delivery| {
                if let Delivery::WebReply { reply: people::Reply::SignedIn { sign_in, .. }, .. } = delivery {
                    Some(*sign_in)
                } else {
                    None
                }
            })
            .expect("durable sign-in reply")
    }

    /// Reach the watermark, removing only this setup's unadmitted probe.
    /// Release may append callbacks after the probe; those stay in arrival order.
    pub fn fill_to_watermark(&mut self) {
        let returned = self.returned;
        for _ in 0..=self.env.limits.watermark {
            let probe_at = self.events.len();
            self.sign_in();
            if self.returned > returned {
                self.events.remove(probe_at).expect("unadmitted pressure probe");
                return;
            }
        }
        panic!("the backlog reaches the watermark within its configured watermark");
    }

    // Withhold the story's commit while external admission reaches the watermark.
    // Admitted callbacks need no reservation; durability still gates their release.
    pub fn pressure(&mut self) {
        assert_eq!(self.store.pending.len(), 1);
        self.fill_to_watermark();
        for _ in 0..20 {
            self.advance(false);
        }
        assert!(!self.root.quiescent(), "owed callback and store terminals prevent completion");
    }
}

/// The owner's words `[key]` to `task`.
#[must_use]
pub fn say_ask(sign_in: u64, task: u64, key: u8) -> engine::Event {
    engine::Event::Party(engine::PartyInput::Act {
        act: Box::new(jig_domain_contract::ops::Act::one(
            jig_domain_contract::ops::Actor::Party {
                reply: ReplyTo::new(Token::new(2000 + u64::from(key))),
                sign_in,
                key: [key; 16],
            },
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::Message {
                task,
                words: Box::from([key]),
                kind: jig_domain_contract::ops::MessageKind::Words,
            },
        )),
        carrying: None,
        models: Box::new([]),
        kinds: Box::new([]),
    })
}

pub(crate) fn page_at_owner(terminal: engine::StoreInput, owner: Token, most: u32) -> engine::StoreInput {
    match terminal {
        engine::StoreInput::Loaded { rows, next, .. } => {
            assert!(rows.len() <= usize::try_from(most).expect("small count"));
            engine::StoreInput::Loaded { owner, rows, next }
        }
        engine::StoreInput::Unloaded { .. } => engine::StoreInput::Unloaded { owner },
        terminal @ engine::StoreInput::Uncommitted { .. } => terminal,
        terminal => panic!("page terminal: {terminal:?}"),
    }
}

/// The service renders protocol frames; this fixture already supplies text bodies.
fn transcript_text(mut answer: engine_store::In) -> engine_store::In {
    if let engine_store::In::Loaded {
        result: engine_store::Answer::Rows(engine_store::Rows::Turns { turns, .. }),
        ..
    } = &mut answer
    {
        let tail = usize::try_from(engine::TRANSCRIPT_TAIL_BYTES).expect("tail fits usize");
        for (turn, text) in turns {
            let start = turn.transcript.len().saturating_sub(tail);
            *text = Some(Box::from(&turn.transcript[start..]));
        }
    }
    answer
}

/// Answer a named engine window at the root's store boundary.
#[must_use]
pub fn window_reply(load: Token, result: engine_store::Answer) -> engine::Event {
    engine::Event::Store(engine::StoreInput::Engine(engine_store::In::Loaded { load, result }))
}

/// The port token on a store answer (read answers and window answers share the carrier).
#[must_use]
pub fn answer_token(event: &engine::Event) -> Option<Token> {
    if let engine::Event::Store(engine::StoreInput::Engine(engine_store::In::Loaded { load, .. })) = event {
        Some(*load)
    } else {
        None
    }
}
