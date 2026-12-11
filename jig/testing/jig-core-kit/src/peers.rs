//! Translations between the test root and independent scripted peers. The
//! workers and parties retain their own observations; this world reads only
//! released root outputs and durable store rows (`domain/testing.md`, 4, `domain/testing-fakes.md`, 1).
use crate::Store;
use jig_domain_core::engine::host::Assemble;
mod worker;
use jig_conformance::peers::{
    party::{closing, party_reply, say, task_number},
    scripted_brief, scripted_message,
};
use jig_domain_core as core;
use jig_domain_fleet as fleet;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use jig_fake_parties as parties;
use jig_fake_workers as workers;
use jig_test_domain as root;
use skein_lib::{ReplyTo, Time, Token};
use std::collections::BTreeMap;
pub use worker::piece;

type OpaqueName = (u64, u64, Box<[u8]>);

/// Scripted peers and the ordinary world's correlation ledger.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Peers {
    pub workers: Vec<workers::Worker>,
    pub parties: Vec<parties::Party>,
    pub upstream: Vec<workers::Up>,
    pub requests: Vec<parties::Up>,
    pub creating: Option<jig_test_profile::fixtures::Creating>,
    party_flights: BTreeMap<u64, usize>,
    party_marks: BTreeMap<usize, (u64, Option<u64>, parties::Role)>,
    call_hosts: BTreeMap<core::CallKey, (u64, u32)>,
    pub protocol: crate::protocol::Stand,
    opaque: BTreeMap<OpaqueName, (u64, u32)>,
}

impl Peers {
    #[must_use]
    pub fn new(workers: Vec<workers::Worker>, parties: Vec<parties::Party>) -> Self {
        Self {
            workers,
            parties,
            upstream: Vec::new(),
            requests: Vec::new(),
            creating: None,
            party_flights: BTreeMap::new(),
            party_marks: BTreeMap::new(),
            call_hosts: BTreeMap::new(),
            protocol: crate::protocol::Stand::new(jig_test_profile::limits().engine),
            opaque: BTreeMap::new(),
        }
    }

    /// Reconnect the independently retained peers to a cold engine.
    pub fn restart(&mut self, own_worker: Option<u32>) {
        self.party_flights.clear();
        self.party_marks.clear();
        for (position, worker) in self.workers.iter_mut().enumerate() {
            worker.restart_engine(own_worker == Some(u32::try_from(position + 1).expect("peer worker number")));
        }
        for party in &mut self.parties {
            party.restart_engine();
        }
    }

    /// Scripts progress only from independently received outputs and store rows.
    pub fn tick(&mut self, store: &Store, now: Time) -> Vec<root::Event> {
        let reports: Vec<_> = self.workers.iter_mut().flat_map(|worker| worker.tick(now)).collect();
        let mut events: Vec<_> = reports.into_iter().filter_map(|up| self.worker_event(store, up)).collect();
        for index in 0..self.parties.len() {
            let party = &self.parties[index];
            let mark = (store.applied, party.person, party.role);
            if self.party_marks.get(&index) != Some(&mark) {
                let entry = waiting(store, party);
                self.parties[index].waiting(entry);
                self.party_marks.insert(index, mark);
            }
            if let Some(up) = self.parties[index].tick(now) {
                events.push(self.party_event(index, up));
            }
        }
        events
    }

    #[expect(
        clippy::too_many_lines,
        reason = "the party peer builds each scripted operation and checks its reply envelope"
    )]
    fn party_event(&mut self, index: usize, up: parties::Up) -> root::Event {
        self.requests.push(up.clone());
        match up {
            parties::Up::SignIn { to, provider, subject } => {
                assert!(self.party_flights.insert(to, index).is_none());
                root::Event::Engine(core::Event::Party(core::engine::party::In::SignIn {
                    until: None,
                    held: None,
                    reply_to: ReplyTo::new(Token::new(to)),
                    identity: people::Identity {
                        key: people::IdentityKey { provider, subject },
                        login: b"person".as_slice().into(),
                        name: b"Person".as_slice().into(),
                    },
                }))
            }
            parties::Up::Request { to, sign_in, project, key, ask } => {
                assert!(self.party_flights.insert(to, index).is_none());
                let ask = match ask {
                    parties::Ask::SeeResults { through } => jig_domain_people::PartyIntent::one(
                        jig_domain_contract::requests::ApplicationScope::Own,
                        jig_domain_contract::ops::Op::Seen { seen: people::Seen::Results { through } },
                    ),
                    parties::Ask::SeeConversation { task, through } => jig_domain_people::PartyIntent::one(
                        jig_domain_contract::requests::ApplicationScope::Own,
                        jig_domain_contract::ops::Op::Seen {
                            seen: people::Seen::Conversation { task: task_number(task), through },
                        },
                    ),
                    parties::Ask::Chat { words } => jig_test_profile::fixtures::create_chat(
                        self.creating.as_ref().expect("fixture creating authority"),
                        project,
                        role_number(self.parties[index].role),
                        words,
                    ),
                    parties::Ask::Goal { words, budget, priority, deadline } => {
                        let Some(jig_domain_contract::ops::Op::Create {
                            batch: jig_domain_contract::ops::Batch::People(mut batch),
                        }) = jig_test_profile::fixtures::create_chat(
                            self.creating.as_ref().expect("fixture creating authority"),
                            project,
                            role_number(self.parties[index].role),
                            words,
                        )
                        .ops
                        .into_boxed()
                        .into_iter()
                        .next()
                        else {
                            unreachable!()
                        };
                        let member = &mut batch[0];
                        member.budget = people::Budget::Named;
                        member.authority.spend = budget;
                        member.authority.deadline = deadline;
                        member.flags.conversation = false;
                        member.flags.listed = true;
                        member.label = jig_client_test_records::GOAL;
                        member.tracked = Some(priority);
                        jig_domain_people::PartyIntent::one(
                            jig_domain_contract::requests::ApplicationScope::Project(project),
                            jig_domain_contract::ops::Op::Create {
                                batch: jig_domain_contract::ops::Batch::People(batch),
                            },
                        )
                    }
                    parties::Ask::Say { task, words, release, .. } => say(project, task_number(task), words, release),
                    parties::Ask::Cancel { task, grace } => jig_domain_people::PartyIntent::one(
                        jig_domain_contract::requests::ApplicationScope::Project(project),
                        jig_domain_contract::ops::Op::Cancel {
                            task: task_number(task),
                            reason: b"cancelled".as_slice().into(),
                            grace,
                        },
                    ),
                    parties::Ask::Stop { task, reason } => jig_domain_people::PartyIntent::one(
                        jig_domain_contract::requests::ApplicationScope::Project(project),
                        jig_domain_contract::ops::Op::Stop { task: task_number(task), reason },
                    ),
                    parties::Ask::Release { task, revision, again } => jig_domain_people::PartyIntent::one(
                        jig_domain_contract::requests::ApplicationScope::Project(project),
                        jig_domain_contract::ops::Op::Release { task: task_number(task), revision, again },
                    ),
                    parties::Ask::Close { task, disposals } => closing(project, task, disposals),
                    parties::Ask::Take { task } => jig_domain_people::PartyIntent::one(
                        jig_domain_contract::requests::ApplicationScope::Project(project),
                        jig_domain_contract::ops::Op::TakePerson { task: task_number(task) },
                    ),
                    parties::Ask::Choose { task, revision, code, words } => jig_domain_people::PartyIntent::one(
                        jig_domain_contract::requests::ApplicationScope::Project(project),
                        jig_domain_contract::ops::Op::AnswerPerson {
                            task: task_number(task),
                            revision,
                            result: people::PersonResult::Verdict { code, words },
                        },
                    ),
                    parties::Ask::Decide { .. } => panic!("party resolves its visible proposal"),
                    parties::Ask::Decision { proposer, proposal, accept } => jig_domain_people::PartyIntent::one(
                        jig_domain_contract::requests::ApplicationScope::Project(project),
                        jig_domain_contract::ops::Op::DecideProposal {
                            proposer: match proposer {
                                parties::Proposer::Task(number) => people::Proposer::Task(number),
                                parties::Proposer::Party(number) => people::Proposer::Party(number),
                            },
                            proposal,
                            decision: if accept {
                                people::ProposalDecision::Accept
                            } else {
                                people::ProposalDecision::Reject { reason: b"not now".as_slice().into() }
                            },
                            running: None,
                        },
                    ),
                };
                root::Event::Engine(core::Event::Party(core::engine::party::In::Act {
                    act: Box::new({
                        let intent = ask;
                        jig_domain_contract::ops::Act {
                            by: jig_domain_contract::ops::Actor::Party {
                                reply: ReplyTo::new(Token::new(to)),
                                sign_in,
                                key,
                            },
                            scope: intent.scope,
                            ops: intent.ops,
                            compound: intent.compound,
                        }
                    }),
                    carrying: None,
                    models: Box::new([]),
                }))
            }
        }
    }

    /// Deliver post-commit observations to the peer that owns the flight.
    pub fn delivered(&mut self, delivery: &root::Delivery) {
        match delivery {
            root::Delivery::Assigned { channel, assignment } => {
                self.worker(channel.raw()).assign(workers::Assignment {
                    task: assignment.task,
                    attempt: assignment.attempt,
                    conversation: assignment.conversation,
                    budget: assignment.run.budget,
                    brief: scripted_brief(assignment).into(),
                    transcript: assignment.transcript.clone(),
                    messages: assignment.messages.iter().map(scripted_message).collect(),
                });
            }
            root::Delivery::Link { channel, down: jig_domain_link::LinkDown::TurnKept { run, attempt, turn } } => {
                self.worker(channel.raw()).acknowledge_turn(run.raw(), attempt.raw(), *turn);
            }
            root::Delivery::Link { channel, down: jig_domain_link::LinkDown::Acknowledge { run, attempt } } => {
                self.worker(channel.raw()).acknowledge_answer(run.raw(), attempt.raw());
            }
            root::Delivery::Link { channel, down: jig_domain_link::LinkDown::Cancel { run, attempt } } => {
                self.worker(channel.raw()).cancel(run.raw(), attempt.raw());
            }
            root::Delivery::Message { channel, task, attempt, word } => {
                self.worker(channel.raw()).message_kind(*task, *attempt, scripted_message(word), word.words.clone());
            }
            root::Delivery::Assemble(Assemble::Answer { key, part, .. }) => {
                if let Some((channel, number)) = self.call_hosts.remove(key) {
                    let bytes = format!("{part:?}").into_bytes().into_boxed_slice();
                    self.worker(channel).call_answer(key.task, key.attempt, number, bytes);
                }
            }
            root::Delivery::CallBusy { channel, task, attempt, name } => {
                self.protocol.forget_relay(*channel, *task, *attempt, name);
                if let Some((channel, number)) = self.opaque.remove(&(*task, *attempt, name.clone())) {
                    self.worker(channel).call_answer(*task, *attempt, number, b"busy".as_slice().into());
                }
            }
            root::Delivery::CallAnswer { channel, task, attempt, name, call, .. } => {
                self.protocol.forget_relay(*channel, *task, *attempt, name);
                if let Some((channel, number)) = self.opaque.remove(&(*task, *attempt, name.clone())) {
                    self.worker(channel).call_answer(
                        *task,
                        *attempt,
                        number,
                        match &call.answer {
                            core::SettledAnswer::Host { body, .. } => body.clone(),
                            core::SettledAnswer::Delivery { evidence, .. } => evidence.clone(),
                        },
                    );
                }
            }
            root::Delivery::Application { .. }
            | root::Delivery::LostRead { .. }
            | root::Delivery::Party(_)
            | root::Delivery::Assemble(_)
            | root::Delivery::Hosting(_)
            | root::Delivery::ApplicationDocument { .. }
            | root::Delivery::ApplicationRead { .. }
            | root::Delivery::Projection { .. }
            | root::Delivery::AssignedJob { .. }
            | root::Delivery::Link { .. }
            | root::Delivery::ProjectMade { .. }
            | root::Delivery::EngineApplication(_)
            | root::Delivery::Host { .. }
            | root::Delivery::System { .. }
            | root::Delivery::Store(_)
            | root::Delivery::Connector(..)
            | root::Delivery::Resume(_)
            | root::Delivery::ConnectorLoad { .. }
            | root::Delivery::Procedure { .. } => {}
        }
    }

    pub fn reply(&mut self, to: ReplyTo, reply: &people::Reply) {
        let number = to.into_token().raw();
        if let Some(index) = self.party_flights.remove(&number) {
            let translated = match reply {
                people::Reply::Outcome(people::Outcome::Compound { .. }) => {
                    match self
                        .requests
                        .iter()
                        .rev()
                        .find(|up| matches!(up, parties::Up::Request { to, .. } if *to == number))
                    {
                        Some(parties::Up::Request { ask: parties::Ask::Close { task, disposals }, .. }) => {
                            parties::Reply::Closed {
                                chat: task_number(*task),
                                cancelled: u32::try_from(
                                    disposals.iter().filter(|d| d.keep == parties::Keep::Cancel).count(),
                                )
                                .expect("bounded disposals"),
                                kept: u32::try_from(
                                    disposals.iter().filter(|d| d.keep == parties::Keep::MakeMine).count(),
                                )
                                .expect("bounded disposals"),
                            }
                        }
                        _ => parties::Reply::Done,
                    }
                }
                reply @ (people::Reply::Signer(_)
                | people::Reply::Full { .. }
                | people::Reply::SignedIn { .. }
                | people::Reply::SignedOut
                | people::Reply::Renewed { .. }
                | people::Reply::Outcome(_)
                | people::Reply::Refused(_)
                | people::Reply::Again(_)) => party_reply(reply),
            };
            self.parties[index].reply(number, translated);
        }
    }

    fn worker(&mut self, channel: u64) -> &mut workers::Worker {
        self.workers.iter_mut().find(|worker| worker.channel == channel).expect("configured host")
    }

    /// Deliver a tool the fixture connector already read at arrival.
    pub fn take_up(&mut self, ask: jig_domain_contract::requests::Ask) -> Vec<root::Event> {
        self.protocol.scripted_take_up(ask)
    }

    #[must_use]
    pub fn quiescent(&self) -> bool {
        self.workers.iter().all(workers::Worker::quiescent) && self.parties.iter().all(parties::Party::quiescent)
    }
}

fn waiting(store: &Store, party: &parties::Party) -> Option<parties::Waiting> {
    let person = party.person?;
    for record in store.rows.values() {
        let root::Record::Core(core::Record::Tasks(tasks::Stored::Live(task))) = record else { continue };
        if let Some(proposal) = &task.proposal {
            let visible = match proposal.state {
                tasks::ProposalState::Pending { holder: tasks::ProposalHolder::Person(holder), .. } => holder == person,
                tasks::ProposalState::Pending { holder: tasks::ProposalHolder::Policy { .. }, .. } => {
                    matches!(party.role, parties::Role::Owner | parties::Role::Maintainer)
                }
                tasks::ProposalState::Pending { .. }
                | tasks::ProposalState::Accepted { .. }
                | tasks::ProposalState::Rejected { .. }
                | tasks::ProposalState::Withdrawn => false,
            };
            if visible {
                return Some(parties::Waiting::Proposal {
                    proposer: parties::Proposer::Task(task.number),
                    proposal: proposal.number,
                });
            }
        }
        let visible = match task.executor() {
            tasks::Executor::Person(tasks::PersonAddress::Person(holder)) => holder == person,
            tasks::Executor::Person(tasks::PersonAddress::Role(role)) => role == role_number(party.role),
            tasks::Executor::Agent { .. } | tasks::Executor::Procedure { .. } | tasks::Executor::Job { .. } => false,
        };
        if visible
            && task.taken_by().is_none_or(|holder| holder == person)
            && matches!(task.phase, tasks::Phase::Active(_))
        {
            return Some(parties::Waiting::Choice { task: task.number, revision: task.revisions.person });
        }
    }
    None
}

fn role_number(role: parties::Role) -> u32 {
    match role {
        parties::Role::Owner => 0,
        parties::Role::Maintainer => 1,
        parties::Role::Member => 2,
        parties::Role::Observer => 3,
    }
}

/// The test channel used by the local host. Its position is configured separately.
pub const ENGINE_CHANNEL: u64 = 6;

/// Supply the engine's digest-less default worker in a story.
pub fn own_worker(configuration: &mut root::Config, number: u32) {
    configuration.core.own_worker = Some(number);
    let defaults = &mut configuration.core.defaults.workers;
    if let Some(own) = defaults.iter_mut().find(|worker| worker.number == number) {
        own.digest = None;
    } else {
        let mut workers = defaults.to_vec();
        workers.push(core::settings::WorkerSetting {
            number,
            name: b"engine".as_slice().into(),
            places: 1,
            digest: None,
            withdrawn: false,
        });
        *defaults = workers.into_boxed_slice();
    }
}

/// Tiny limits with enough roles, hosts and person verdicts for the peer stories.
#[must_use]
pub fn fixture(seed: u64, engine_slots: u32) -> (root::Config, root::Limits) {
    use jig_domain_authority as policy;
    let (mut configuration, mut limits) = crate::world::fixture(seed, false);
    limits.engine.tasks.tasks = 5;
    limits.engine.tasks.project_tasks = 5;
    limits.engine.tasks.tree_tasks = 5;
    limits.engine.tasks.depth = 2;
    limits.engine.tasks.delegates = 3;
    limits.engine.tasks.funders = 16;
    limits.engine.tasks.executor_kinds = 3;
    limits.engine.tasks.contract_choices = 2;
    limits.engine.people.people = 4;
    limits.engine.people.sign_ins = 4;
    limits.engine.people.holdings = 4;
    limits.engine.people.inbox_entries = 4;
    limits.engine.people.inbox_recipients = 16;
    limits.engine.people.requests = 32;
    limits.engine.people.operations = 4;
    limits.engine.people.amendment_bytes = 256;
    limits.engine.authority.roles = 4;
    limits.engine.authority.executors = 3;
    limits.engine.documents.executors = 3;
    limits.engine.fleet.workers = 3 + u32::from(engine_slots > 0);
    limits.engine.fleet.slots = 1;
    limits.engine.fleet.engine_slots = engine_slots;
    if engine_slots > 0 {
        own_worker(&mut configuration, 1);
    }
    limits.engine.fleet.attempts = 5;
    limits.engine.fleet.calls = 5;
    limits.engine.brief.briefs = 5;
    limits.engine.views.runs = 5;
    limits.engine.call_records = 16;
    journal(&mut limits);
    configuration.core.defaults.charters[0].hosts = fleet::Kinds::Both;
    let kinds = Box::new([policy::Executor::Charter(1), policy::Executor::Procedure(1), policy::Executor::Role(1)]);
    let mut rules = configuration.core.defaults.rules.clone();
    rules.ceiling.delegation = policy::Delegation { kinds, tasks: 6, depth: 3 };
    rules.maximum_run_spend = 20;
    let mut project = configuration.core.seed_projects[0].policy.policy.clone();
    project.ceiling = rules.ceiling.clone();
    let mut owner = project.roles[0].clone();
    owner.authority.delegation =
        policy::Delegation { kinds: rules.ceiling.delegation.kinds.clone(), tasks: 4, depth: 3 };
    owner.authority.budget.spend = 40;
    let mut maintainer = owner.clone();
    maintainer.number = 1;
    maintainer.authority.budget.spend = 500;
    let mut member = owner.clone();
    member.number = 2;
    member.authority.budget.spend = 50;
    member.decides = policy::Proposals(0);
    let mut observer = owner.clone();
    observer.number = 3;
    observer.requests = policy::Requests(128);
    observer.decides = policy::Proposals(0);
    project.roles = Box::new([owner, maintainer, member, observer]);
    let mut checked = policy::Domain::new(rules, limits.engine.authority).expect("peer policy limits");
    let mut out = skein_lib::Queue::uncapped();
    policy::step(&mut checked, policy::Event::Policy { project: 1, policy: project }, &mut out);
    assert_eq!(out.pop(), Some(policy::PolicyFact::Added { project: 1 }));
    configuration.core.seed_projects[0].policy.policy = checked.policy(1).expect("checked seed policy").clone();
    configuration.core.defaults.rules = (jig_domain_authority::Domain::new(checked.rules().clone(), *checked.limits())
        .expect("checked rules"))
    .rules()
    .clone();
    (configuration, limits)
}

pub fn journal(limits: &mut root::Limits) {
    let room = limits.engine.routes;
    let connectors = jig_test_connector::OUTPUTS_BOUND * 2;
    limits.journal.writes = (room + connectors).max(2000);
}

// Words and a named release share one atomic party request.
pub use crate::watches::Parties as WatchParties;
