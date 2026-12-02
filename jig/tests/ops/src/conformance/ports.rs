//! The root and its outside systems at the conformance kit's typed boundary.
use super::{
    Config, Outside, Production, Store, core, documents, env, funding, observations, people, r, root, scripts, store,
    tasks,
};
use super::{infra, obs, production};
use jig_conformance::{Application, Clock, Fixture, Harness, Input, Opaque, Output, Played};
use jig_domain_core::engine::{Peer, application, host};
use jig_ops_domain::ObservabilityOutput;
use skein_lib::{Duration, Queue, ReplyTo, Token};

pub struct Ops;

/// The kit schedules due timers and arrivals through the same queue.
#[derive(Debug)]
#[expect(clippy::large_enum_variant, reason = "the conformance queue carries the root input whole")]
pub enum Entrance {
    Event(root::Event),
    Timer(root::Timer),
}

pub struct Systems {
    fakes: Production,
    pub outside: Outside,
    submitted: u64,
    call_timeout: Duration,
}

impl std::ops::Deref for Systems {
    type Target = Production;
    fn deref(&self) -> &Self::Target {
        &self.fakes
    }
}

impl std::ops::DerefMut for Systems {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.fakes
    }
}

#[must_use]
pub fn world(config: Config, seed: u64) -> Harness<Ops> {
    let fixture = fixture(&config);
    Harness::new(config, fixture, seed)
}

fn worker_free_night(config: &Config) -> bool {
    config.story == super::Story::Night && config.scenario.is_none()
}

pub fn fixture<A: Application<Config = Config, Store = Store>>(config: &Config) -> Fixture<A> {
    let mut store = Store::default();
    store.rows = store::account_rows(&config.configuration.core.settings.llm_providers);
    let mut observer = observations::observer(&config.configuration, config.story == super::Story::Environment);
    if config.client_backed {
        store = store.with_joint_reads(config.limits().engine.tasks.tree_tasks);
        // Interactive navigation and the post-action health wait keep a finite allowance.
        observer.referee.policy.story_steps = 20_000;
    }
    Fixture {
        store,
        observer,
        workers: if worker_free_night(config) {
            Box::new([])
        } else {
            Box::new([jig_conformance::peers::Worker {
                channel: 7,
                position: config.configuration.core.own_worker.expect("own worker") - 1,
                slots: config.configuration.core.defaults.workers[0].places,
                local: true,
                bounds: scripts::agent_bounds(),
                scripts: config
                    .scenario
                    .map_or_else(|| scripts::worker_scripts(config), super::scenarios::worker_scripts),
            }])
        },
        parties: if config.client_backed {
            Box::new([])
        } else {
            Box::new([jig_conformance::peers::Party {
                project: 1,
                role: jig_fake_parties::Role::Owner,
                first_to: 100,
                script: Box::new([jig_fake_parties::Act::SignIn { provider: 0, subject: 7_u64.to_be_bytes().into() }]),
                create: None,
                goal_label: 0,
            }])
        },
        opening: Box::new([
            core::Event::Application(application::In::Period { project: 1, period: 1, budget: 1000, next: None }),
            core::Event::Account(
                jig_conformance::core::peers::account(
                    jig_domain_accounts::ToComponent::Want { account: 1 },
                    Duration::from_secs(7200),
                )
                .expect("the fixture account grant"),
            ),
        ]),
        validity: Duration::from_secs(7200),
        maximum: if config.client_backed { 91_000_000 } else { super::OPS_HEAP_CEILING },
    }
}

impl Application for Ops {
    type Domain = root::Domain;
    type Config = Config;
    type Store = Store;
    type Systems = Systems;
    type Event = Entrance;
    type Output = Box<root::Output>;

    fn build(config: &Config) -> root::Domain {
        let mut configuration = config.configuration.as_ref().clone();
        if !config.close_grant {
            configuration.core.grants = Box::new([]);
        }
        if let Some(grace) = config.close_grace {
            configuration.environment_close_grace = grace;
        }
        let mut domain = root::Domain::new(configuration, &config.limits).expect("fixture core configuration");
        // The worker-free night exercises ops's release-driven activation:
        // a service fact can arrive while a procedure step is already offered.
        if !worker_free_night(config) {
            domain.external_timers();
        }
        domain
    }

    fn step(domain: &mut root::Domain, config: &Config, clock: Clock, input: Input<Entrance>) {
        let env = env(config, clock);
        let event = match input {
            Input::Event(Entrance::Event(event)) => event,
            Input::Event(Entrance::Timer(timer)) => return root::fire(domain, &env, timer),
            Input::Committed(number) => root::Event::Store(root::Store::Committed { number, fill: 0 }),
            Input::Failed(number) => root::Event::Store(root::Store::Failed { number }),
        };
        root::step(domain, &env, event);
    }

    fn release(domain: &mut root::Domain, config: &Config, clock: Clock) -> Vec<Output<root::Write, Self::Output>> {
        let mut queue = Queue::with_capacity(256);
        let env = env(config, clock);
        root::release(domain, &env, &mut queue);
        if queue.is_empty() && worker_free_night(config) && !domain.quiescent() {
            // A release-driven decision may leave its new batch for the next release.
            root::release(domain, &env, &mut queue);
        }
        let mut outputs = Vec::new();
        while let Some(output) = queue.pop() {
            if !crate::protocol::observed(&output) {
                continue;
            }
            outputs.push(match output {
                root::Output::Commit { number, writes } => Output::Commit { number, writes: writes.into_boxed() },
                root::Output::Stop => Output::Stop,
                output => Output::Deliver(Box::new(output)),
            });
        }
        outputs
    }

    fn due(domain: &root::Domain, config: &Config, clock: Clock) -> Option<Entrance> {
        root::due(domain, &env(config, clock)).map(Entrance::Timer)
    }

    fn reclaim(domain: &mut root::Domain) {
        domain.reclaim();
    }

    fn peer(output: Self::Output) -> Played<Self> {
        match *output {
            root::Output::Jig(Peer::Party(core::engine::party::Out::WatchEnded { .. })) => Played::Own(output),
            root::Output::ToChild(ref event) if connector_answer(event).is_some() => Played::Own(output),
            root::Output::Jig(peer) => Played::Peer(peer),
            root::Output::ToChild(event) => Played::Back(Entrance::Event(*event)),
            _ => Played::Own(output),
        }
    }

    fn event(input: core::Event) -> Entrance {
        Entrance::Event(root::Event::Jig(input))
    }
}

fn connector_answer(event: &root::Event) -> Option<&jig_domain_contract::ops::Outcome> {
    match event {
        root::Event::Infrastructure(infra::Event::Released(jig_domain_contract::Released::Answered {
            outcome,
            ..
        }))
        | root::Event::Observability(obs::Event::Released(jig_domain_contract::Released::Answered {
            outcome, ..
        })) => Some(outcome),
        _ => None,
    }
}

impl jig_conformance::Systems<Ops> for Systems {
    fn new(config: &Config, _: u64) -> Self {
        let mut production = production::Production::new(0, production::Backend::Fake);
        production.add_service(production::ServiceName::new("production", "checkout"), "v2", 3);
        production.add_service(production::ServiceName::new("staging", "checkout"), "v2", 3);
        production.set_pool_quota("staging", 5);
        Self {
            fakes: Production { production, now: 0 },
            outside: Outside {
                applied: 0,
                observed: Vec::new(),
                application_observed: Vec::new(),
                application_requests: false,
                sign_in: None,
                scenario: config.scenario.map(super::scenarios::State::new),
                role_widened: false,
                results: Vec::new(),
                delivered_results: std::collections::BTreeSet::new(),
                pending_results: Vec::new(),
                entries: Vec::new(),
                accepted: Vec::new(),
                application_answers: Vec::new(),
                close_answers: Vec::new(),
                documents: Vec::new(),
                ended_documents: Vec::new(),
                document_story: config.documents,
                client_documents: config.client_backed,
                watched_documents: std::collections::BTreeSet::new(),
                document_rows: Vec::new(),
                lead_commits: Vec::new(),
                pending_document_effects: Vec::new(),
                protocol: crate::protocol::Stand::new(&config.limits),
                asked_accept: std::collections::BTreeSet::new(),
            },
            submitted: 0,
            call_timeout: config.configuration.core.defaults.charters[0].policy.call_timeout,
        }
    }

    #[expect(clippy::too_many_lines, reason = "connector calls and their independent effect evidence stay together")]
    fn deliver(
        &mut self,
        store: &mut Store,
        clock: Clock,
        output: Box<root::Output>,
    ) -> Result<Vec<Entrance>, r::Violation> {
        Ok(root_events(match *output {
            root::Output::Infrastructure(infra::Held::LoadRestore) => {
                return Ok(store::connector_rows(&store.rows, &root::Range::Infrastructure)
                    .into_iter()
                    .map(Entrance::Event)
                    .collect());
            }
            root::Output::Observability(ObservabilityOutput::Held(obs::Held::LoadRestore)) => {
                return Ok(store::connector_rows(&store.rows, &root::Range::Observability)
                    .into_iter()
                    .map(Entrance::Event)
                    .collect());
            }
            root::Output::Application { to, outcome } => {
                self.application_answer(to.into_token().raw(), &outcome);
                self.outside.application_answers.push(outcome);
                Vec::new()
            }
            root::Output::ToChild(child) => {
                let outcome = connector_answer(&child).expect("intercepted connector answer");
                self.outside.close_answers.push(outcome.clone());
                return Ok(vec![Entrance::Event(*child)]);
            }
            root::Output::Infrastructure(infra::Held::System(call)) => {
                if let Some(events) = super::scenarios::infrastructure(&mut self.outside, &call) {
                    return Ok(root_events(events).map(Entrance::Event).collect());
                }

                if self.outside.document_story
                    && let infra::SystemRequest::Apply { key, .. } = &call
                    && !documents::restarting(&self.outside, key.task)
                {
                    // The external system may answer slowly. Let the client
                    // acknowledge the committed restarting panel first.
                    self.outside.pending_document_effects.push(call);
                    return Ok(Vec::new());
                }
                if let infra::SystemRequest::Apply { key, attempt, effect } = &call {
                    let attempt = *attempt;
                    let stable = observations::key(*key);
                    let (kind, resources, condition, target) = observations::parts(effect);
                    let delayed = self.outside.scenario.as_ref().is_some_and(|state| state.replaying);
                    if !delayed {
                        self.outside
                            .observed
                            .push(r::Observed::Released { requires: vec![r::Receipt::Outbox(2, stable, attempt)] });
                    }
                    let before = match effect {
                        infra::Effect::Restart { operation, .. } => {
                            vec![r::ValueObserved {
                                state: self.fakes.production.find_restart(*operation).map(|_| *operation),
                                owner: None,
                            }]
                        }
                        infra::Effect::Scale { service, .. } => {
                            let name = production::ServiceName::new(
                                std::str::from_utf8(&service.environment).expect("fixture bytes"),
                                std::str::from_utf8(&service.name).expect("fixture bytes"),
                            );
                            vec![r::ValueObserved {
                                state: Some(u64::from(
                                    self.fakes.production.read_service(&name).expect("fixture service").replicas,
                                )),
                                owner: None,
                            }]
                        }
                        infra::Effect::CreateEnvironment { environment, .. } => {
                            let pool = std::str::from_utf8(&environment.pool).expect("fixture pool");
                            let name = production::EnvironmentName::new(
                                pool,
                                std::str::from_utf8(&environment.name).expect("fixture environment"),
                            );
                            let before = self.fakes.production.read_environment(&name);
                            self.outside.observed.push(r::Observed::Read {
                                resource: r::Name {
                                    connector: 2,
                                    path: infra::Resource::Pool(infra::Pool(environment.pool.clone()))
                                        .segments()
                                        .iter()
                                        .map(|v| v.to_vec())
                                        .collect(),
                                },
                                state: Some(u64::from(self.fakes.production.used_slots(pool))),
                                at: clock.now,
                            });
                            vec![r::ValueObserved {
                                state: before.as_ref().map(|row| row.until),
                                owner: before.map(|row| {
                                    let origin = match row.key.origin {
                                        production::Purpose::Call { attempt, completion, position } => {
                                            r::EffectOrigin::Call { attempt, completion, position }
                                        }
                                        production::Purpose::Procedure { .. } => r::EffectOrigin::Procedure,
                                        production::Purpose::Projection { .. } => r::EffectOrigin::Projection,
                                    };
                                    r::EffectKey {
                                        deployment: row.key.deployment,
                                        task: row.key.task,
                                        purpose: row.key.purpose,
                                        origin,
                                    }
                                }),
                            }]
                        }
                        infra::Effect::TearDown { environment, .. } => {
                            let name = production::EnvironmentName::new(
                                std::str::from_utf8(&environment.pool).expect("fixture pool"),
                                std::str::from_utf8(&environment.name).expect("fixture environment"),
                            );
                            vec![r::ValueObserved {
                                state: self.fakes.production.read_environment(&name).map(|_| 1),
                                owner: None,
                            }]
                        }
                        infra::Effect::Rollback { .. } => panic!("unused story effect"),
                    };
                    let previous = self.fakes.production.observed().len();
                    let events = self.fakes.infrastructure(call);
                    let applied = match &self.fakes.production.observed()[previous] {
                        production::ObservedEffect::Restart { applied, .. }
                        | production::ObservedEffect::Scale { applied, .. }
                        | production::ObservedEffect::Create { applied, .. }
                        | production::ObservedEffect::TearDown { applied, .. } => *applied,
                        production::ObservedEffect::Silence { .. } | production::ObservedEffect::Rollback { .. } => {
                            panic!("unused story effect")
                        }
                    };
                    self.outside.observed.push(r::Observed::Effect {
                        connector: 2,
                        effect: r::EffectObserved {
                            kind,
                            key: stable,
                            resources,
                            condition,
                            target,
                            before,
                            applied,
                            copy: if delayed {
                                r::Copy::Late
                            } else if attempt == 1 {
                                r::Copy::First
                            } else {
                                r::Copy::Retried
                            },
                        },
                    });
                    return Ok(events
                        .into_iter()
                        .map(|event| Entrance::Event(root::Event::Infrastructure(infra::Event::System(event))))
                        .collect());
                }
                self.fakes
                    .infrastructure(call)
                    .into_iter()
                    .map(|event| Input::Event(root::Event::Infrastructure(infra::Event::System(event))))
                    .collect()
            }
            root::Output::Observability(
                ObservabilityOutput::Held(obs::Held::System(call)) | ObservabilityOutput::Now(obs::Now::System(call)),
            ) => self
                .fakes
                .observability(call)
                .into_iter()
                .map(|event| {
                    observations::fact(&mut self.outside.observed, &event);
                    Input::Event(root::Event::Observability(obs::Event::System(event)))
                })
                .collect(),
            root::Output::ApplicationDocument { watcher, document } => {
                documents::delivered(&mut self.outside, store, document);
                return Ok(vec![Ops::event(core::Event::Party(core::engine::party::In::Delivered { watcher }))]);
            }
            root::Output::Jig(Peer::Party(core::engine::party::Out::WatchEnded { watcher, .. })) => {
                self.outside.ended_documents.push(watcher.raw());
                Vec::new()
            }
            root::Output::Observability(ObservabilityOutput::Held(obs::Held::AssociationRefused { .. })) => {
                panic!("owner association refused in conformance story");
            }
            root::Output::Observability(
                ObservabilityOutput::Held(obs::Held::ClientRead { .. })
                | ObservabilityOutput::Now(obs::Now::ReadAnswer { .. }),
            )
            | root::Output::Infrastructure(infra::Held::ClientRead { .. }) => Vec::new(),
            other => unreachable!("application-owned output: {other:?}"),
        })
        .map(Entrance::Event)
        .collect())
    }

    fn hosting(&mut self, _: &Store, _: Clock, part: host::Assemble) -> Result<Vec<Entrance>, r::Violation> {
        if let host::Assemble::Answer { part, .. } = &part
            && let Some(state) = &mut self.outside.scenario
        {
            state.answer(part.clone());
        }
        if let host::Assemble::Effect { to, key, part } = part {
            if let Some(state) = &mut self.outside.scenario {
                state.answer(part);
                return Ok(Vec::new());
            }
            return Ok(vec![Entrance::Event(self.outside.protocol.answer(to, key, &part, false))]);
        }
        Ok(Vec::new())
    }

    fn call(&mut self, _: &Store, _: Clock, call: Opaque, number: u32) -> Result<Vec<Entrance>, r::Violation> {
        Ok(vec![Entrance::Event(self.outside.protocol.opaque(call, number, self.call_timeout))])
    }

    fn ended(
        &mut self,
        _: &root::Domain,
        _: &Store,
        _: Clock,
        channel: host::Channel,
        mut ended: Box<host::Ended>,
    ) -> Result<jig_conformance::Reading<Ops>, r::Violation> {
        if ended.end.is_none()
            && let host::Answer::Run(answer) = &ended.answer
            && let jig_domain_link::Ending::Ended { outcome, .. } = &answer.ending
        {
            let end = crate::protocol::result(outcome);
            ended.invalid = end == tasks::End::Failed(tasks::Class::Invalid);
            ended.end = Some(end);
        }
        Ok(jig_conformance::Reading::forward(channel, ended))
    }

    fn poll(
        &mut self,
        store: &mut Store,
        clock: Clock,
        ready: bool,
        ports: &mut Vec<core::Event>,
    ) -> Result<Vec<Entrance>, r::Violation> {
        let now = clock.now / 1_000_000_000;
        if now > self.fakes.now {
            self.fakes.production.advance(now - self.fakes.now);
            self.fakes.now = now;
        }
        if ready {
            for event in root_events(funding::poll(&mut self.outside, store)) {
                let root::Event::Jig(core::Event::Party(input)) = event else {
                    unreachable!("funding acts as the party")
                };
                ports.push(core::Event::Party(input));
            }
        }
        if ready
            && !self.outside.client_documents
            && let Some(sign_in) = self.outside.sign_in
        {
            for record in store.rows.values() {
                if let root::Record::Core(core::Record::Tasks(tasks::Stored::Live(row))) = record
                    && let Some(proposal) = &row.proposal
                    && matches!(
                        proposal.state,
                        tasks::ProposalState::Pending { holder: tasks::ProposalHolder::Person(1), .. }
                    )
                    && proposal_turn_is_durable(store, row)
                    && self.outside.asked_accept.insert((row.number, proposal.number))
                {
                    ports.push(core::Event::Party(core::engine::party::In::Act {
                        act: Box::new(jig_domain_contract::ops::Act::one(
                            jig_domain_contract::ops::Actor::Party {
                                reply: ReplyTo::new(Token::new(200)),
                                sign_in,
                                key: {
                                    let mut key = [0; 16];
                                    key[..8].copy_from_slice(&row.number.to_be_bytes());
                                    key[8..].copy_from_slice(&proposal.number.to_be_bytes());
                                    key
                                },
                            },
                            jig_domain_contract::requests::ApplicationScope::Project(1),
                            jig_domain_contract::ops::Op::DecideProposal {
                                proposer: people::Proposer::Task(row.number),
                                proposal: proposal.number,
                                decision: people::ProposalDecision::Accept,
                                running: None,
                            },
                        )),
                        carrying: None,
                        models: Box::new([]),
                    }));
                }
            }
        }
        if ready && let Some(state) = &mut self.outside.scenario {
            for watcher in state.acknowledgements() {
                ports.push(core::Event::Party(core::engine::party::In::Delivered { watcher }));
            }
        }
        let mut events = Vec::new();
        if ready && self.outside.document_story {
            for event in root_events(documents::poll(&mut self.outside, store)) {
                match event {
                    root::Event::Jig(core::Event::Party(input)) => ports.push(core::Event::Party(input)),
                    other => events.push(Entrance::Event(other)),
                }
            }
            for call in std::mem::take(&mut self.outside.pending_document_effects) {
                events.extend(self.deliver(
                    store,
                    clock,
                    Box::new(root::Output::Infrastructure(infra::Held::System(call))),
                )?);
            }
        }
        Ok(events)
    }

    fn observed(
        &mut self,
        store: &Store,
        _: Clock,
        peers: &jig_conformance::peers::Peers,
    ) -> Result<Vec<r::Observed>, r::Violation> {
        if let Some(state) = &mut self.outside.scenario {
            state.observed(peers);
        }
        if let Some((_, people::Reply::SignedIn { sign_in, .. })) =
            peers.replies.iter().rev().find(|(_, reply)| matches!(reply, people::Reply::SignedIn { .. }))
        {
            self.outside.sign_in = Some(*sign_in);
        }
        if let Some(pending) = store.pending.back()
            && pending.number > self.submitted
        {
            self.submitted = pending.number;
            documents::leads_submitted(&mut self.outside, store);
            if self.outside.application_requests {
                self.outside.application_observed.extend(super::application::submitted(store));
            }
            for write in &pending.writes {
                if let jig_fake_store::Write::Save {
                    row: root::Record::Core(core::Record::Tasks(tasks::Stored::Live(parent))),
                    ..
                } = write
                {
                    for word in &parent.inbox {
                        if let (tasks::MessageKind::Result(_), tasks::Party::Task(child)) = (&word.kind, word.from) {
                            self.outside.pending_results.push((pending.number, child, parent.number));
                        }
                    }
                }
            }
            if self.outside.document_story || self.outside.client_documents {
                documents::submitted(&mut self.outside, store);
            }
        }
        if self.outside.applied != store.applied {
            for decision in &observations::effects(store).decisions {
                if !self.outside.entries.contains(&(store.applied, decision.kind)) {
                    self.outside.entries.push((store.applied, decision.kind));
                }
            }
            if self.outside.accepted.is_empty() && store.rows.values().any(|row| matches!(row, root::Record::Core(core::Record::Core(core::CoreRecord::ProposalDecision(row))) if row.choice == people::ProposalChoice::Accepted)) {
                self.outside.accepted.push(store.applied);
            }
            self.outside.applied = store.applied;
        }
        let mut observed = std::mem::take(&mut self.outside.application_observed);
        self.outside.pending_results.retain(|&(commit, task, parent)| {
            if commit > store.applied {
                return true;
            }
            if self.outside.delivered_results.insert(task) {
                observed.push(r::Observed::Result { task, to: r::Source::Task(parent) });
            }
            false
        });
        observed.append(&mut self.outside.observed);
        Ok(observed)
    }

    fn cold(&mut self, store: &Store, _: Clock) -> Result<(), r::Violation> {
        self.submitted = store.applied;
        self.outside.role_widened = false;
        self.outside.asked_accept.clear();
        self.outside.protocol.clear();
        Ok(())
    }
}

impl Systems {
    pub fn inbound(&mut self, store: &Store, event: &mut root::Event) {
        if let Some(observed) = super::application::requested(store, event) {
            self.outside.application_requests = true;
            self.outside.application_observed.push(observed);
        }
    }

    pub(crate) fn client_document(&mut self, store: &Store, document: &root::ClientDocument) {
        super::client_document(&mut self.outside, store, document);
    }

    pub(crate) fn client_read(&mut self, store: &Store, output: &root::Output) {
        match output {
            root::Output::Observability(ObservabilityOutput::Held(obs::Held::ClientRead {
                answer: Ok(document @ obs::ClientDocument::Incident { .. }),
                ..
            })) => documents::delivered(
                &mut self.outside,
                store,
                root::ClientDocument::Observability(Box::new(document.clone())),
            ),
            root::Output::Infrastructure(infra::Held::ClientRead {
                answer: Ok(document @ infra::ClientDocument::Panel { .. }),
                ..
            }) => documents::delivered(
                &mut self.outside,
                store,
                root::ClientDocument::Infrastructure(Box::new(document.clone())),
            ),
            _ => {}
        }
    }

    pub(crate) fn application_answer(&mut self, to: u64, outcome: &super::infra::ApplicationOutcome) {
        self.outside.application_observed.push(r::Observed::ApplicationAnswered {
            reply: to,
            connector: 2,
            outcome: super::application::encoded(outcome),
        });
    }

    #[must_use]
    pub fn entries(&self) -> &[(u64, u16)] {
        &self.outside.entries
    }
}

fn root_events(inputs: Vec<Input<root::Event>>) -> impl Iterator<Item = root::Event> {
    inputs.into_iter().map(|input| match input {
        Input::Event(event) => event,
        Input::Committed(_) | Input::Failed(_) => unreachable!("connector systems only return events"),
    })
}

fn proposal_turn_is_durable(store: &Store, task: &tasks::TaskRecord) -> bool {
    // A resumed run continues past what its transcript holds. Let the party
    // accept only after the turn following the proposal is durable.
    let needed = if task.spec.words.as_ref() == b"@incident_lead"
        || task.spec.words.starts_with(b"@environment_close") && !task.delegates.is_empty()
    {
        2
    } else {
        1
    };
    store
        .rows
        .keys()
        .filter(|key| {
            matches!(key,
                root::Key::Core(core::Key::Core(core::CoreKey::Turn { task: owner, .. })) if *owner == task.number
            )
        })
        .take(needed)
        .count()
        == needed
}

pub fn send(world: &mut Harness<Ops>, mut event: root::Event) {
    world.systems.inbound(&world.store, &mut event);
    if let root::Event::Effect { key, proposal: Some(_), .. } = &event {
        world.systems.outside.application_observed.extend(world.peers.observer.intents.propose(*key));
    }
    match event {
        root::Event::Jig(input) => world.give(input),
        other => world.send(Entrance::Event(other)),
    }
}
