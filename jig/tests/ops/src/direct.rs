//! The real ops root with withheld store commit answers (skein's programming-model.md, 7.2).
use crate::conformance::{self, store};
use crate::protocol::host::{Encoder, HostOutput};
use crate::worker::{self, AgentEvent, Worker};
use jig_conformance::Durable;
use jig_domain_accounts as accounts;
use jig_domain_core as core;
use jig_domain_core::engine::{Peer, application};
use jig_domain_host as host;
use jig_domain_link::{Form, Scheme};
use jig_domain_people as people;
use jig_ops_domain::{self as root, ObservabilityOutput};
use jig_ops_domain_infrastructure as infrastructure;
use jig_ops_domain_observability as observability;
use skein_lib::{Duration, Env, Queue, ReplyTo, Time, Token, Wall};
use std::collections::VecDeque;

// More than the finite cold-start and turn continuation chains need.
const STEPS: usize = 256;
// One reserved output batch and the optional commit it accompanies.
const OUTPUTS: u32 = 256;
// An isolated reliance row, reused by the pressure setup.
const PRESSURE_TASK: u64 = 900;

pub struct Driver {
    start_rows: std::collections::BTreeMap<root::Key, root::Record>,
    committed_store: Option<(u64, store::Store)>,
    pub domain: root::Domain,
    pub env: Env<root::Limits>,
    /// Inputs not yet offered; a handed-back input waits at the head.
    pub events: VecDeque<root::Event>,
    pub returned: u64,
    pub released: Vec<root::Output>,
    pub agent_requests: Vec<host::ToAgent>,
    worker: Worker,
    protocol: crate::protocol::Stand,
    encoder: Encoder,
    down: VecDeque<(core::engine::host::Channel, HostOutput)>,
    pub pending: VecDeque<u64>,
    /// The store's transactions, in submission order, with answers withheld.
    pub transactions: Vec<(u64, Vec<root::Write>)>,
    /// Worker notices at release, before their child continuations are offered.
    pub notices: Vec<host::LinkDown>,
    pub sign_in: u64,
    pub owner: Token,
    pub assignment: Option<(Token, Token)>,
}

impl Driver {
    #[must_use]
    pub fn started(seed: u64) -> Self {
        Self::start(seed, None, false)
    }

    /// Keep a durable mirror from the first commit for an independent cold start.
    #[must_use]
    pub fn started_with_store(seed: u64) -> Self {
        Self::start(seed, None, true)
    }

    /// Configure the read lane before the core allocates its table.
    #[must_use]
    pub fn started_with_read_slots(seed: u64, slots: u32) -> Self {
        Self::start(seed, Some(slots), false)
    }

    fn start(seed: u64, read_slots: Option<u32>, check_store: bool) -> Self {
        let (configuration, mut limits) = conformance::config::root(seed);
        if let Some(slots) = read_slots {
            limits.engine.load_slots = slots;
            // The order story signs in each reader and a separate commit writer.
            let parties = slots.checked_add(1).expect("readers and one writer");
            limits.engine.people.people = parties;
            limits.engine.people.sign_ins = parties;
        }
        let start_rows = store::account_rows(&configuration.core.settings.llm_providers);
        let committed_store = check_store.then(|| {
            let mut store = store::Store::default();
            store.rows.clone_from(&start_rows);
            (seed, store)
        });
        let mut world = Self {
            start_rows,
            committed_store,
            worker: Worker::new(&configuration, &limits),
            protocol: crate::protocol::Stand::new(&limits),
            encoder: Encoder::new(&configuration, &limits),
            domain: root::Domain::new(configuration, &limits).expect("fixture core configuration"),
            env: Env { now: Time::ZERO, wall: Wall::EPOCH, limits },
            events: VecDeque::new(),
            returned: 0,
            released: Vec::new(),
            agent_requests: Vec::new(),
            down: VecDeque::new(),
            pending: VecDeque::new(),
            transactions: Vec::new(),
            notices: Vec::new(),
            sign_in: 0,
            owner: Token::new(0),
            assignment: None,
        };
        world.send(root::Event::Jig(core::Event::Store(jig_domain_core::engine::store::In::Opened { pending: false })));
        world.settle();
        for event in [
            root::Event::Jig(core::Event::Application(application::In::Period {
                project: 1,
                period: 1,
                budget: 1000,
                next: None,
            })),
            root::Event::Jig(core::Event::Account(accounts::Event::Want)),
            root::Event::Jig(core::Event::Account(accounts::Event::Component(accounts::FromComponent::Granted {
                form: Form::Credential(Scheme::Bearer),
                account: 1,
                generation: 1,
                valid: Duration::from_secs(60),
            }))),
        ] {
            world.send(event);
            world.settle();
        }
        world.send(root::Event::Jig(core::Event::Party(core::engine::party::In::SignIn {
            until: None,
            held: None,
            reply_to: ReplyTo::new(Token::new(101)),
            identity: people::Identity {
                key: people::IdentityKey { provider: 0, subject: 7_u64.to_be_bytes().into() },
                login: b"person".as_slice().into(),
                name: b"Person".as_slice().into(),
            },
        })));
        world.settle();
        world.sign_in = world
            .released
            .iter()
            .find_map(|output| {
                if let root::Output::Jig(Peer::Party(core::engine::party::Out::Reply {
                    reply: people::Reply::SignedIn { sign_in, .. },
                    ..
                })) = output
                {
                    Some(*sign_in)
                } else {
                    None
                }
            })
            .expect("signed in");
        world.released.clear();
        world.transactions.clear();
        world
    }

    /// Cold-start independently on this story's final committed rows.
    pub fn check_store(mut self) {
        assert!(self.pending.is_empty(), "rehearsal needs a settled store");
        let (seed, store) = self.committed_store.take().expect("driver started with store");
        assert!(store.applied > 0, "rehearsal needs a committed snapshot");
        let config = conformance::Config::new(seed, conformance::Story::Alert);
        let mut fixture = conformance::fixture::<conformance::Ops>(&config);
        fixture.store = store;
        let world = jig_conformance::Harness::new(config, fixture, seed);
        world.check_store().expect("cold start on the direct story's store");
    }

    /// Start a chat with the configured project and account.
    pub fn chat(&mut self) {
        self.request_chat();
        self.settle();
        self.owner = self
            .agent_requests
            .iter()
            .find_map(|output| if let host::ToAgent::Start { owner, .. } = output { Some(*owner) } else { None })
            .expect("started chat");
        self.send_agent(host::FromAgent::Decoded { owner: self.owner, contract: 1 });
        self.send_agent(host::FromAgent::Started { owner: self.owner, agent: self.owner });
        self.settle();
        self.released.clear();
        self.agent_requests.clear();
        self.transactions.clear();
        self.notices.clear();
    }

    fn request_chat(&mut self) {
        self.send(root::Event::Jig(core::Event::Party(core::engine::party::In::Act {
            act: Box::new({
                let intent = crate::conformance::config::chat(b"order story");
                jig_domain_contract::ops::Act {
                    by: jig_domain_contract::ops::Actor::Party {
                        reply: ReplyTo::new(Token::new(102)),
                        sign_in: self.sign_in,
                        key: [2; 16],
                    },
                    scope: intent.scope,
                    ops: intent.ops,
                    compound: intent.compound,
                }
            }),
            carrying: None,
            models: Box::new([]),
        })));
    }

    /// Read a worker record with the same decoder as the link driver.
    #[must_use]
    pub fn host_up(&mut self, record: host::LinkUp) -> root::Event {
        self.protocol.arrival(crate::worker::up_event(record))
    }

    /// Take the agent report at the hub, then offer everything it says to the engine.
    pub fn send_agent(&mut self, report: host::FromAgent) {
        self.report(AgentEvent::Report(report));
    }

    pub fn send_piece(&mut self, owner: Token, piece: host::Piece) {
        self.report(AgentEvent::Content { owner, piece });
    }

    fn report(&mut self, report: AgentEvent) {
        for output in self.worker.agent(self.env.now, report) {
            match output {
                worker::Output::Link(value) => {
                    let event = self.protocol.arrival(worker::input(value));
                    self.send(event);
                }
                worker::Output::Agent(request) => self.agent_requests.push(request),
            }
        }
    }

    /// A pending call from the hub, before the engine's admission step.
    pub fn worker_call(&mut self, report: host::FromAgent) -> root::Event {
        self.protocol.arrival(self.worker.call(self.env.now, report))
    }

    /// Root continuations and host deliveries are both drained by the next iteration.
    #[must_use]
    pub fn callbacks_empty(&self) -> bool {
        self.down.is_empty() && self.events.is_empty()
    }

    fn worker_outputs(&mut self, outputs: Vec<worker::Output>) {
        for output in outputs {
            match output {
                worker::Output::Link(value) => self.events.push_back(self.protocol.arrival(worker::input(value))),
                worker::Output::Agent(request) => self.agent_requests.push(request),
            }
        }
    }

    /// Offer once; a refused input is counted and dropped.
    pub fn send(&mut self, event: root::Event) {
        if self.offer(event).is_err() {
            self.returned += 1;
        }
        self.collect();
    }

    /// Fire a timer through the same admission as an input.
    pub fn fire(&mut self, timer: root::Timer) {
        root::fire(&mut self.domain, &self.env, timer);
        self.collect();
    }

    /// A refused input waits at the head for the next offer.
    pub fn send_retaining(&mut self, event: root::Event) {
        if let Err(event) = self.offer(event) {
            self.returned += 1;
            self.events.push_front(event);
        }
        self.collect();
    }

    #[expect(clippy::result_large_err, reason = "the service admission boundary returns the original event by value")]
    fn offer(&mut self, event: root::Event) -> Result<(), root::Event> {
        root::try_step(&mut self.domain, &self.env, event)
    }

    /// Release once; store submissions wait, child callbacks join the input tail.
    pub fn collect(&mut self) {
        let mut out = Queue::with_capacity(OUTPUTS);
        root::release(&mut self.domain, &self.env, &mut out);
        while let Some(output) = out.pop() {
            if !crate::protocol::observed(&output) {
                continue;
            }
            match output {
                root::Output::Commit { number, mut writes } => {
                    let mut transaction = Vec::new();
                    while let Some(write) = writes.pop() {
                        transaction.push(write);
                    }
                    if let Some((_, store)) = &mut self.committed_store {
                        Durable::submit(store, number, transaction.clone().into_boxed_slice(), 0);
                    }
                    self.transactions.push((number, transaction));
                    self.pending.push_back(number);
                }
                root::Output::ToChild(child) => self.events.push_back(*child),
                root::Output::Jig(Peer::Host(channel, down)) => {
                    let output = match self.encoder.delivery(channel, down) {
                        Ok(output) => output,
                        Err(input) => {
                            self.events.push_back(root::Event::Jig(input));
                            continue;
                        }
                    };
                    self.protocol.forget_relay(channel, &output);
                    match &output {
                        HostOutput::Link(host::LinkDown::Assign { assignment }) => {
                            self.assignment = Some((assignment.assignment.run, assignment.assignment.attempt));
                        }
                        HostOutput::Link(host::LinkDown::TurnKept { run, attempt, turn }) => {
                            self.notices.push(host::LinkDown::TurnKept { run: *run, attempt: *attempt, turn: *turn });
                        }
                        HostOutput::Link(host::LinkDown::Acknowledge { run, attempt }) => {
                            self.notices.push(host::LinkDown::Acknowledge { run: *run, attempt: *attempt });
                        }
                        _ => {}
                    }
                    self.down.push_back((channel, output));
                }
                root::Output::Jig(Peer::Store(core::engine::store::Out::Load {
                    load,
                    range: core::engine::store::Range::Notes(_),
                })) => {
                    let result = core::engine::store::Answer::Rows(core::engine::store::Rows::Records {
                        records: Box::new([]),
                        more: false,
                    });
                    self.events.push_back(root::Event::Jig(core::Event::Store(core::engine::store::In::Loaded {
                        load,
                        result,
                    })));
                }
                root::Output::Jig(Peer::Store(core::engine::store::Out::Load {
                    load,
                    range: core::engine::store::Range::Start { ranges, after },
                })) => self.events.push_back(store::start_page(&self.start_rows, load, &ranges, after.as_ref())),
                root::Output::Infrastructure(infrastructure::Held::LoadRestore) => {
                    self.events.extend(store::connector_rows(&self.start_rows, &root::Range::Infrastructure));
                }
                root::Output::Observability(ObservabilityOutput::Held(observability::Held::LoadRestore)) => {
                    self.events.extend(store::connector_rows(&self.start_rows, &root::Range::Observability));
                }
                root::Output::Jig(Peer::Store(core::engine::store::Out::Switch)) => {
                    self.events.push_back(store::switched());
                }
                other @ (root::Output::ApplicationDocument { .. }
                | root::Output::Application { .. }
                | root::Output::Jig(_)
                | root::Output::Observability(_)
                | root::Output::Infrastructure(_)
                | root::Output::Stop) => self.released.push(other),
            }
        }
        self.domain.reclaim();
    }

    pub fn commit_one(&mut self) {
        let number = self.pending.pop_front().expect("oldest withheld commit");
        if let Some((_, store)) = &mut self.committed_store {
            assert_eq!(Durable::tick(store, false), Ok(Some(number)), "apply before acknowledging the commit");
        }
        self.send(root::Event::Store(root::Store::Committed { number, fill: 0 }));
    }

    /// Queue an input behind those waiting, in arrival order.
    pub fn enqueue(&mut self, event: root::Event) {
        self.events.push_back(event);
    }

    /// Retry the oldest held input, then let admitted inputs pass in arrival
    /// order until the next new input. Answer no commit.
    pub fn drive_inputs_once(&mut self) {
        while let Some((channel, down)) = self.down.pop_front() {
            let outputs = self.worker.deliver(self.env.now, channel, down);
            self.worker_outputs(outputs);
        }
        let outputs = self.worker.poll(self.env.now, self.domain.ready());
        self.worker_outputs(outputs);
        let arrivals = self.events.len();
        let mut held = false;
        let mut index = 0;
        for _ in 0..arrivals {
            let Some(event) = self.events.get(index) else { break };
            if held && root::class(event) != root::Class::Taken {
                break;
            }
            let event = self.events.remove(index).expect("queued input");
            if let Err(rest) = self.offer(event) {
                self.returned += 1;
                self.events.insert(index, rest);
                index += 1;
                held = true;
                self.collect();
            } else {
                self.collect();
            }
        }
    }

    pub fn settle(&mut self) {
        for _ in 0..STEPS {
            self.drive_inputs_once();
            if !self.pending.is_empty() {
                self.commit_one();
            }
            self.collect();
            if self.callbacks_empty() && self.pending.is_empty() && self.domain.quiescent() {
                return;
            }
        }
        panic!("direct root did not settle: {:?}", self.domain);
    }

    pub fn fill_to_watermark(&mut self) {
        let returned = self.returned;
        for _ in 0..=self.env.limits.watermark {
            self.send(root::Event::Observability(observability::Event::Subscribe {
                task: PRESSURE_TASK,
                topic: observability::Topic::Alerts(crate::service()),
                wake_at: 5,
                keep_at: 1,
            }));
            if self.returned > returned {
                return;
            }
        }
        panic!("admission binds within watermark + 1 writing probes");
    }
}

#[cfg(test)]
mod tests;
