//! Actual authenticated role asks on the real root and children, restored from
//! genuine held-chat transactions through the shared ordered fake store. The
//! world retains only outside session/request scripts and durable evidence;
//! no worker claim is invented (jig's domain/people/acts.md, section 1).

use crate::escalation;
use crate::escalation_referee::Story;
use crate::protocol::Protocol;
use crate::replay::{same_digest, same_text};
use crate::roles_referee::{Referee, Replacement};
use crate::store::Store;
use crate::walking;
use jig_domain_authority as authority;
use jig_domain_core::engine::store as engine_store;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use skein_lib::{Env, Queue, ReplyTo, Time, Token, Wall};
use std::collections::{BTreeMap, VecDeque};
use temper_engine_domain as engine;
use temper_engine_domain::{Delivery, Key, Record, Write};

// Past the walking fixture's 60 s lifetime plus its 30 s renewal step.
const PAST_SIGN_IN_WINDOW: u64 = 91_000_000_000;

/// Actual held-chat state at which the previous process stops
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Base {
    /// Requester holds Waiting revision one.
    Requester,

    /// Requester passed to the final policy role at revision two
    FinalRole,

    /// Requester rejected, retaining its durable reason
    Rejected,
}

/// Tiny outside scheduling and startup configuration; child capacities remain
/// immutable throughout the run.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[expect(clippy::struct_excessive_bools, reason = "independent outside fault and observation switches remain explicit")]
pub struct Settings {
    /// Deterministic real-child seed.
    pub seed: u64,

    /// Genuine previous root story.
    pub base: Base,

    /// Lose one successful role commit completion after atomic application
    /// (jig's domain/engine/decisions.md, section 1.1).
    pub cut: bool,

    /// Delay each atomic store application by this many passes
    pub commit_delay: u32,

    /// Delay each captured one-row restore page by this many passes
    pub page_delay: u32,

    /// Drain optional facts or saturate their tiny queues
    pub facts: bool,

    /// Current owner's policy permits Policy as well as Create/Accept
    /// (jig's domain/people/acts.md, section 2).
    pub policy: bool,

    /// Start beyond both saved session expiry clocks
    /// (jig's domain/people/README.md, section 3).
    pub expired: bool,

    /// Restore a service and an unheld identity for temper's forge writer.
    pub non_people: Option<NonPeople>,
}

/// Which initial holding the service fixture has in project one.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum NonPeople {
    Unheld,
    ServiceMember,
}

impl Settings {
    /// Calm authenticated requester-held role story
    #[must_use]
    pub const fn calm(seed: u64, base: Base) -> Settings {
        Settings {
            seed,
            base,
            cut: false,
            commit_delay: 0,
            page_delay: 0,
            facts: true,
            policy: true,
            expired: false,
            non_people: None,
        }
    }
}

#[derive(Clone, Hash, Debug)]
struct Input {
    owner: usize,
    key: [u8; 16],
    ask: jig_domain_people::PartyIntent,
}

/// One loop with actual root outputs, paged Store, authenticated outside people,
/// and the independent transaction observer.
#[derive(Hash, Debug)]
pub struct World {
    ends: crate::ends::Ends,
    settings: Settings,
    domain: engine::Domain,
    environment: Env<engine::Limits>,
    out: Queue<engine::Request>,
    events: VecDeque<(u32, engine::Event)>,
    inputs: BTreeMap<Token, Input>,
    iteration: u32,
    checks: crate::checks::Checks,
    bound_steps: u32,
    commit_wait: u32,
    frozen_cut: bool,
    recovering: bool,
    next_right: u64,
    /// Saved actual sign-in identifiers, including deliberately expired ones
    /// (jig's domain/people/README.md, section 3).
    pub sessions: [u64; 2],

    /// Deployment people created by genuine authenticated sign-ins
    /// (jig's domain/people/README.md, section 3).
    pub people: [u64; 2],

    /// The optional service and writer, in that order.
    pub non_people: Option<[u64; 2]>,

    /// Genuine held-chat identity.
    pub task: u64,

    /// Shared atomic fake store, without a second persistence implementation
    pub store: Store,

    /// Exact evidence before the role story, including accepted expense and
    /// original finite funding.
    pub initial_rows: BTreeMap<Key, Record>,

    /// Independent registered asks and observed transactions
    pub referee: Referee,

    /// Actual pre-transaction observer paired with each submitted cohort, for
    /// positive-control and specific corruption negatives
    pub cohorts: Vec<(Referee, Vec<Write>)>,

    /// Exact non-diagnostic boundary trace.
    pub trace: Vec<String>,

    /// Actual captured ordered pages.
    pub pages: u32,

    /// Actual durable role-commit cuts.
    pub restarts: u32,

    protocol: Protocol,
}

fn config(settings: Settings) -> engine::Config {
    let mut config = walking::config(settings.seed);
    config.core.owners = Box::new([
        people::InitialOwner { project: 1, identity: temper_engine_domain_forge::user_key(1, 7_u64) },
        people::InitialOwner { project: 1, identity: temper_engine_domain_forge::user_key(1, 8_u64) },
    ]);
    let mut policy = config.core.seed_projects[0].policy.policy.clone();
    policy.roles[0].requests = authority::Requests(1 | 4 | if settings.policy { 256 } else { 0 });
    config.core.seed_projects[0].policy.policy = policy;
    config
}

/// Exact immutable child/root capacities for this bounded two-person story
#[must_use]
pub fn limits() -> engine::Limits {
    let mut limits = escalation::limits();
    limits.authority.roles = 2;
    limits.people.requests = 24;
    limits
}

fn snapshot(settings: Settings) -> Store {
    let story = if settings.base == Base::FinalRole { Story::PassRelease } else { Story::Reject };
    let mut previous = escalation::World::new(escalation::Settings::calm(settings.seed, story));
    if settings.base == Base::Rejected {
        previous.run();
        return previous.store;
    }
    let mut seen = 0;
    let mut acknowledged = false;
    for _ in 0..300 {
        previous.iterate();
        // The boundary trace only grows; inspect each entry until the required ACK.
        if !acknowledged {
            acknowledged = previous.trace[seen..].iter().any(|entry| entry.contains("down: Acknowledge {"));
            seen = previous.trace.len();
        }
        if acknowledged
            && previous.store.pending.is_empty()
            && previous.store.rows.values().any(|row| {
                matches!(row, Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(record))) if matches!(record.escalation,
                    tasks::Escalation::Waiting { revision: 1, holder: tasks::EscalationHolder::Person(_), .. }
                        if settings.base == Base::Requester)
                    || matches!(record.escalation,
                        tasks::Escalation::Waiting { revision: 1, holder: tasks::EscalationHolder::Role { .. }, .. }
                        if settings.base == Base::FinalRole))
            })
        {
            return previous.store;
        }
    }
    panic!("actual prior held-chat process never reached {:?}", settings.base);
}

/// The first start saved the earlier process's policy, and a durable policy
/// outlives configuration: give it this story's request bits.
fn story_policy(store: &mut Store, settings: Settings) {
    let policy_key = Key::Core(jig_domain_core::Key::People(people::Key::Policy(1)));
    let mut row = store.rows.get(&policy_key).expect("saved policy").clone();
    let Record::Core(jig_domain_core::Record::People(people::Stored::Policy { value, .. })) = &mut row else {
        panic!("the first start saved project one's policy");
    };
    value.roles[0].requests = 1 | 4 | if settings.policy { 256 } else { 0 };
    // The role stories assign Member; its document acts need that policy entry.
    let mut member = value.roles[0].clone();
    member.number = people::Role::Member.number();
    member.requests = 0;
    member.decides = 0;
    value.roles = Box::new([value.roles[0].clone(), member]);
    store.seed(Box::new([row]), Box::new([]));
}

fn seed_non_people(store: &mut Store, fixture: NonPeople) -> [u64; 2] {
    let mut header = store.header();
    let service = header.people + 1;
    let writer = header.people + 2;
    header.people = writer;
    let records = [
        Record::Core(jig_domain_core::Record::People(people::Stored::Person {
            number: service,
            identity: people::Identity {
                key: people::IdentityKey { provider: 1, subject: service.to_be_bytes().into() },
                login: Box::new([]),
                name: b"Service".as_slice().into(),
            },
        })),
        Record::Core(jig_domain_core::Record::People(people::Stored::Person {
            number: writer,
            identity: people::Identity {
                key: temper_engine_domain_forge::user_key(1, 1),
                login: Box::new([]),
                name: b"Writer".as_slice().into(),
            },
        })),
        Record::Core(jig_domain_core::Record::Core(jig_domain_core::CoreRecord::Deployment(header))),
    ];
    let mut records = Vec::from(records);
    if fixture == NonPeople::ServiceMember {
        let key = Key::Core(jig_domain_core::Key::People(people::Key::Roles(1)));
        let Some(Record::Core(jig_domain_core::Record::People(people::Stored::Roles { holdings, .. }))) =
            store.rows.get(&key)
        else {
            panic!("saved project roster");
        };
        let mut holdings = holdings.to_vec();
        holdings.push(people::Holding { person: service, role: people::Role::Member });
        records.push(Record::Core(jig_domain_core::Record::People(people::Stored::Roles {
            project: 1,
            holdings: holdings.into_boxed_slice(),
        })));
    }
    store.seed(records.into_boxed_slice(), Box::new([]));
    [service, writer]
}

impl World {
    /// Restore genuine held-chat rows and saved sessions through actual root
    /// startup pages; no direct child inputs are used
    #[must_use]
    #[expect(
        clippy::too_many_lines,
        reason = "one fixture restores the role world and initializes its independent opening referee before the first input"
    )]
    pub fn new(settings: Settings) -> World {
        let mut store = snapshot(settings);
        story_policy(&mut store, settings);
        let non_people = settings.non_people.map(|fixture| seed_non_people(&mut store, fixture));
        let mut people = [0; 2];
        let mut task = 0;
        for row in store.rows.values() {
            match row {
                Record::Core(jig_domain_core::Record::People(people::Stored::Person { number, identity })) => {
                    if identity.key == temper_engine_domain_forge::user_key(1, 7_u64) {
                        people[0] = *number;
                    } else if identity.key == temper_engine_domain_forge::user_key(1, 8_u64) {
                        people[1] = *number;
                    }
                }
                Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(record))) => task = record.number,
                Record::Core(
                    jig_domain_core::Record::People(
                        people::Stored::SignIn { .. }
                        | people::Stored::ReadResults { .. }
                        | people::Stored::ReadConversation { .. }
                        | people::Stored::EndedRead { .. }
                        | people::Stored::Roles { .. }
                        | people::Stored::Acted { .. }
                        | people::Stored::Deletion { .. }
                        | people::Stored::Deleted { .. }
                        | people::Stored::Public { .. }
                        | people::Stored::Policy { .. }
                        | people::Stored::Answer { .. },
                    )
                    | jig_domain_core::Record::Tasks(
                        tasks::Stored::Ended(_)
                        | tasks::Stored::Summary(_)
                        | tasks::Stored::Retention(_)
                        | tasks::Stored::Work(_)
                        | tasks::Stored::LiveCold { .. }
                        | tasks::Stored::Stub(_)
                        | tasks::Stored::Ledger(_)
                        | tasks::Stored::Writer(_)
                        | tasks::Stored::PlacedHold(_)
                        | tasks::Stored::Pool(_)
                        | tasks::Stored::Attempt(_)
                        | tasks::Stored::Hold(_)
                        | tasks::Stored::History(_)
                        | tasks::Stored::Timeline(_)
                        | tasks::Stored::PersonProposal(_)
                        | tasks::Stored::Update(_)
                        | tasks::Stored::Result(_)
                        | tasks::Stored::EndedByParty(_)
                        | tasks::Stored::EndedByProject(_)
                        | tasks::Stored::EndedWorkByProject(_)
                        | tasks::Stored::EndedTrackedByProject(_)
                        | tasks::Stored::EndedDelegate(_)
                        | tasks::Stored::Delegate(_)
                        | tasks::Stored::Activity(_)
                        | tasks::Stored::DecidedProposal(_)
                        | tasks::Stored::ClosedLedger(_),
                    )
                    | jig_domain_core::Record::Core(
                        jig_domain_core::CoreRecord::Settings(_)
                        | jig_domain_core::CoreRecord::Projection(_)
                        | jig_domain_core::CoreRecord::Part(_)
                        | jig_domain_core::CoreRecord::Call(_)
                        | jig_domain_core::CoreRecord::Deployment(_)
                        | jig_domain_core::CoreRecord::Turn(_)
                        | jig_domain_core::CoreRecord::RunProof(_)
                        | jig_domain_core::CoreRecord::Terminal(_)
                        | jig_domain_core::CoreRecord::EscalationDecision(_)
                        | jig_domain_core::CoreRecord::ProposalDecision(_),
                    )
                    | jig_domain_core::Record::Notes(_)
                    | jig_domain_core::Record::Accounts(_),
                )
                | Record::Forge { .. } => {}
            }
        }
        let sessions = signed_in(&store, people);
        assert!(task != 0 && people.iter().all(|person| *person != 0) && sessions.iter().all(|session| *session != 0));
        let initial_rows = store.rows.clone();
        let mut limits = limits();
        if settings.non_people.is_some() {
            limits.people.people += 2;
            limits.people.holdings += 2;
            limits.tasks.holdings += 2;
        }
        let mut ends = crate::ends::Ends::new(settings.seed, crate::ends::OPENING);
        // Expired-session stories start their clock beyond the saved lifetime.
        ends.restarted(Time::from_nanos(if settings.expired { PAST_SIGN_IN_WINDOW } else { 0 }));
        let mut world = World {
            ends,
            domain: engine::Domain::new(config(settings), &limits).expect("valid engine configuration"),
            environment: Env { now: Time::ZERO, wall: Wall::EPOCH, limits },
            out: Queue::uncapped(),
            events: VecDeque::new(),
            inputs: BTreeMap::new(),
            iteration: 0,
            checks: crate::checks::Checks::new(settings.seed),
            bound_steps: 0,
            commit_wait: 0,
            frozen_cut: false,
            recovering: false,
            next_right: 1000,
            people,
            sessions,
            non_people,
            task,
            referee: Referee::new(initial_rows.clone()),
            initial_rows,
            cohorts: Vec::new(),
            trace: Vec::new(),
            pages: 0,
            restarts: 0,
            protocol: Protocol::default(),
            store,
            settings,
        };
        world.queue(engine::Event::Restart { pending: world.store.pending_generation }, 0);
        world.bootstrap();
        world
    }

    fn queue(&mut self, event: engine::Event, delay: u32) {
        self.events.push_back((self.iteration + delay + 1, event));
    }

    fn bootstrap(&mut self) {
        for _ in 0..300 {
            if self.domain.ready() && self.settled() {
                return;
            }
            self.iterate();
        }
        panic!("paged role root did not restore: {:?}", self.trace);
    }

    fn dispatch(&mut self, to: Token, input: &Input) {
        self.queue(
            engine::Event::Party(engine::PartyInput::Act {
                act: Box::new({
                    let intent = input.ask.clone();
                    jig_domain_contract::ops::Act {
                        by: jig_domain_contract::ops::Actor::Party {
                            reply: ReplyTo::new(to),
                            sign_in: self.sessions[input.owner],
                            key: input.key,
                        },
                        scope: intent.scope,
                        ops: intent.ops,
                        compound: intent.compound,
                    }
                }),
                carrying: None,
                models: Box::new([]),
                kinds: Box::new([]),
            }),
            0,
        );
    }

    /// Register one outside keyed ask and its exact expected wrapper. `reroute`
    /// names the scenario's independently expected requester-to-final-role move;
    /// unchanged/final/rejected rows are expected to emit no task writes
    /// (jig's domain/people/acts.md, section 1).
    pub fn ask(
        &mut self,
        owner: usize,
        key: u8,
        ask: jig_domain_people::PartyIntent,
        reply: people::Reply,
        reroute: bool,
    ) {
        let replacement = if matches!(reply, people::Reply::Outcome(people::Outcome::RolesSet { .. })) {
            let Some(jig_domain_contract::ops::Op::SetRoles { holdings }) = ask.single() else {
                panic!("role success requires SetRoles");
            };
            let mut changed = BTreeMap::new();
            if reroute {
                let mut record = self.task_record().clone();
                let tasks::Escalation::Waiting { revision, holder: tasks::EscalationHolder::Person(_), .. } =
                    record.escalation
                else {
                    panic!("scripted reroute starts at actual requester Waiting");
                };
                // Rerouting keeps the hold's revision (jig's domain/people/acts.md, 1).
                record.escalation = tasks::Escalation::Waiting {
                    revision,
                    holder: tasks::EscalationHolder::Role { project: 1, role: 0 },
                    entry: self.store.header().messages.checked_add(1).expect("next durable message"),
                    since: self.environment.wall,
                    holding: None,
                };
                record.changed = self.environment.wall;
                changed.insert(record.number, record);
            }
            Some(Replacement { holdings: holdings.clone(), tasks: changed })
        } else {
            None
        };
        let to = Token::new(self.next_right);
        self.next_right += 1;
        let input = Input { owner, key: [key; 16], ask: ask.clone() };
        self.referee.ask(to, self.people[owner], input.key, ask, reply, replacement);
        self.inputs.insert(to, input.clone());
        self.dispatch(to, &input);
    }

    /// Current task from the fake store's observable durable evidence, never the
    /// child's private state.
    #[must_use]
    pub fn task_record(&self) -> &tasks::TaskRecord {
        let Some(Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(record)))) =
            self.store.rows.get(&Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Live(self.task))))
        else {
            panic!("role story retains one actual held task");
        };
        record.as_ref()
    }

    /// Close this story through the shared cold restart oracle.
    pub fn close(&mut self) {
        self.run();
        self.ends.close(self.environment.now, &self.store).unwrap_or_else(|finding| panic!("{finding}"));
        crate::oracle::close_world(
            &mut self.domain,
            &self.environment,
            &mut self.store,
            &mut self.protocol,
            config(self.settings),
        )
        .unwrap_or_else(|finding| panic!("{finding}"));
    }

    /// Complete registered outside replies and pending store IO within a bounded number of iterations.
    pub fn run(&mut self) {
        for _ in 0..500 {
            if self.settled() {
                self.ends.close(self.environment.now, &self.store).unwrap_or_else(|finding| panic!("{finding}"));
                return;
            }
            self.iterate();
        }
        panic!("role story did not settle: inputs {:?}; trace {:?}", self.inputs, self.trace);
    }

    /// One real root iteration, with later fake-store terminals and optional
    /// fact draining.
    pub fn iterate(&mut self) {
        self.iterate_inner();
        if self.ends.awaiting_open() && self.domain.ready() {
            self.ends.opened(self.environment.now);
        }
        self.ends.step(self.environment.now, &self.store).unwrap_or_else(|finding| panic!("{finding}"));
    }

    fn iterate_inner(&mut self) {
        self.check_quiet();
        self.iteration += 1;
        let mut at = Time::from_nanos(
            u64::from(self.iteration) * 1_000_000 + if self.settings.expired { PAST_SIGN_IN_WINDOW } else { 0 },
        );
        if let Some(bound) = self.checks.next_bound().filter(|bound| *bound < at) {
            if self.environment.now >= bound && self.quiet() {
                self.checks.step(at, u64::from(self.iteration)).unwrap_or_else(|finding| panic!("{finding}"));
            }
            at = bound.max(self.environment.now);
            self.bound_steps += 1;
            assert!(
                self.bound_steps <= 500,
                "seed {}: at {} ns, iteration {}: engine bound drain: immediate work did not drain in 500 steps",
                self.settings.seed,
                at.as_nanos(),
                self.iteration
            );
        } else {
            self.bound_steps = 0;
        }
        self.environment.now = at;
        self.environment.wall = Wall::from_nanos(at.as_nanos());
        self.checks.step(self.environment.now, u64::from(self.iteration)).unwrap_or_else(|finding| panic!("{finding}"));
        if !self.frozen_cut {
            crate::poll(&mut self.domain, &self.environment, &mut self.out);
            self.observe();
            if !self.frozen_cut && self.events.front().is_some_and(|(due, _)| *due <= self.iteration) {
                let (_, event) = self.events.pop_front().expect("one due outside event");
                self.trace.push(format!("input {event:?}"));
                let event = self.protocol.arrival(event, &self.domain, &self.environment.limits);
                if let Err(event) = engine::try_step(&mut self.domain, &self.environment, event) {
                    self.queue(event, 1);
                }
                engine::release(&mut self.domain, &self.environment, &mut self.out);
                self.observe();
            }
            if !self.frozen_cut {
                engine::fire(&mut self.domain, &self.environment);
                engine::release(&mut self.domain, &self.environment, &mut self.out);
                self.observe();
                if self.settings.facts {
                    self.domain.drain_facts();
                }
                self.domain.reclaim();
            }
        }
        self.apply_store();
        if self.recovering && self.domain.ready() {
            self.recovering = false;
            let pending: Vec<_> = self.inputs.iter().map(|(to, input)| (*to, input.clone())).collect();
            for (to, input) in pending {
                self.dispatch(to, &input);
            }
        }
        self.check_quiet();
    }

    fn quiet(&self) -> bool {
        self.events.is_empty() && self.out.is_empty() && self.store.idle() && self.domain.quiescent()
    }

    fn check_quiet(&mut self) {
        if self.quiet() {
            self.checks.observe_wall(self.store.record_wall);
            self.checks
                .quiet(&self.domain, self.environment.now, u64::from(self.iteration))
                .unwrap_or_else(|finding| panic!("{finding}"));
        }
    }

    fn apply_store(&mut self) {
        if self.store.pending.is_empty() {
            return;
        }
        if self.commit_wait != 0 {
            self.commit_wait -= 1;
            return;
        }
        let roles = self.store.pending.front().expect("actual pending commit").1.iter().any(|write| {
            matches!(
                write,
                Write::Save(Record::Core(jig_domain_core::Record::People(people::Stored::Answer {
                    outcome: people::Outcome::RolesSet { .. },
                    ..
                })))
            )
        });
        let number = self.store.apply();
        self.trace.push(format!("applied {number}"));
        self.commit_wait = self.settings.commit_delay;
        if self.settings.cut && self.restarts == 0 && roles {
            assert!(self.store.pending.is_empty(), "cut follows one complete role cohort");
            self.domain = engine::Domain::new(config(self.settings), &self.environment.limits)
                .expect("valid engine configuration");
            self.out = Queue::uncapped();
            self.events.clear();
            self.frozen_cut = false;
            self.recovering = true;
            self.ends.restarted(self.environment.now);
            self.restarts += 1;
            self.trace.push("restart after atomic role application".into());
            self.queue(engine::Event::Restart { pending: self.store.pending_generation }, 0);
        } else {
            self.queue(engine::Event::Store(engine::StoreInput::Committed { number, fill: 0 }), 0);
        }
    }

    #[expect(clippy::too_many_lines, reason = "one exhaustive root-output routing pass")]
    fn observe(&mut self) {
        while let Some(request) = self.out.pop() {
            self.trace.push(format!("output {request:?}"));
            let request = match self.protocol.play(request) {
                Ok(events) => {
                    for event in events {
                        self.queue(event, 0);
                    }
                    continue;
                }
                Err(request) => *request,
            };
            match request {
                engine::Request::ToChild(released) => self.queue(engine::Event::Released(released), 0),
                engine::Request::Store(engine::StoreRequest::Catalogue { names }) => self.store.catalogue(names),
                engine::Request::Store(engine::StoreRequest::Switch) => {
                    let answer = self.store.switch();
                    self.queue(engine::Event::Store(answer), 0);
                }
                engine::Request::Store(engine::StoreRequest::Commit { number, writes }) => {
                    self.cohorts.push((self.referee.clone(), writes.to_vec()));
                    self.referee.commit(&writes).expect("independent role transaction observer");
                    let roles = writes.iter().any(|write| {
                        matches!(
                            write,
                            Write::Save(Record::Core(jig_domain_core::Record::People(people::Stored::Answer {
                                outcome: people::Outcome::RolesSet { .. },
                                ..
                            })))
                        )
                    });
                    if self.store.pending.is_empty() {
                        self.commit_wait = self.settings.commit_delay;
                    }
                    self.store.pending.push_back((number, writes));
                    if self.settings.cut && self.restarts == 0 && roles {
                        self.frozen_cut = true;
                        return;
                    }
                }
                engine::Request::Store(engine::StoreRequest::PartRead { waiter, range }) => {
                    let result = self.store.read(range);
                    self.queue(engine::Event::Store(engine::StoreInput::PartLoaded { waiter, result }), 0);
                }
                engine::Request::Store(engine::StoreRequest::Engine(
                    engine_store::Out::Switch
                    | engine_store::Out::Load { range: engine_store::Range::Start { .. }, .. },
                )) => {
                    unreachable!("start requests use the bounded page and switch adapter");
                }
                engine::Request::Store(engine::StoreRequest::Engine(engine_store::Out::Load {
                    load,
                    range:
                        range @ (engine_store::Range::Read(_)
                        | engine_store::Range::Record(_)
                        | engine_store::Range::Proposal { .. }
                        | engine_store::Range::Output { .. }
                        | engine_store::Range::Notes(_)),
                })) => {
                    let result = self.store.load(range);
                    self.queue(
                        engine::Event::Store(engine::StoreInput::Engine(engine_store::In::Loaded { load, result })),
                        0,
                    );
                }
                engine::Request::Store(engine::StoreRequest::Engine(engine_store::Out::Load {
                    load,
                    range: engine_store::Range::Window { task, from },
                })) => {
                    let pages = self.store.window(load, task, from);
                    for answer in pages {
                        self.queue(engine::Event::Store(engine::StoreInput::Engine(answer)), self.settings.page_delay);
                    }
                }
                engine::Request::Store(engine::StoreRequest::Load { owner, range, after, most, .. }) => {
                    self.pages += 1;
                    let (rows, next) = self.store.page(&range, after.as_ref(), most);
                    for missing in self.store.take_missing(owner) {
                        self.queue(engine::Event::Store(missing), self.settings.page_delay);
                    }
                    self.queue(
                        engine::Event::Store(engine::StoreInput::Loaded { owner, rows, next }),
                        self.settings.page_delay,
                    );
                }
                engine::Request::Worker(engine::WorkerRequest::Deliver(Delivery::WebReply { to, reply, .. }))
                | engine::Request::Party(engine::PartyRequest::Deliver(Delivery::WebReply { to, reply, .. })) => {
                    let token = to.into_token();
                    assert_eq!(
                        self.referee.replied(&self.store.rows, token, reply.clone()),
                        Ok(()),
                        "exact durable role terminal: {token:?} {reply:?}"
                    );
                    self.inputs.remove(&token).expect("one pending outside reply right");
                }
                engine::Request::Worker(
                    engine::WorkerRequest::Deliver(Delivery::Providers(_)) | engine::WorkerRequest::Settings(_),
                )
                | engine::Request::Party(engine::PartyRequest::Deliver(Delivery::Providers(_)))
                | engine::Request::Start { .. }
                | engine::Request::StartRefused { .. } => {}
                engine::Request::Worker(engine::WorkerRequest::Deliver(delivery))
                | engine::Request::Party(engine::PartyRequest::Deliver(delivery)) => {
                    panic!("unexpected role-world delivery {delivery:?}")
                }
                engine::Request::Stop => panic!("role root stopped: {:?}", self.trace),
                other @ (engine::Request::Forge { .. }
                | engine::Request::Worker(_)
                | engine::Request::Party(_)
                | engine::Request::Account(_)
                | engine::Request::LimitSettingsCommitted { .. }
                | engine::Request::ForgeKept(_)
                | engine::Request::ForgeGone { .. }
                | engine::Request::ChoosePlace { .. }
                | engine::Request::BoxGroup { .. }
                | engine::Request::PlaygroundActs { .. }
                | engine::Request::ResetAct { .. }
                | engine::Request::BoxRemove { .. }
                | engine::Request::Connect { .. }
                | engine::Request::Replace { .. }
                | engine::Request::Manifest { .. }
                | engine::Request::AdoptAccess { .. }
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
                | engine::Request::Store(engine::StoreRequest::Checkpoint { .. })
                | engine::Request::Restarting { .. }
                | engine::Request::LayPlayground(_)
                | engine::Request::Drained) => panic!("unexpected role output {other:?}"),
            }
        }
    }

    fn settled(&self) -> bool {
        self.referee.done()
            && self.inputs.is_empty()
            && self.events.is_empty()
            && self.store.pending.is_empty()
            && self.out.is_empty()
            && self.domain.quiescent()
    }
}

/// Replay complete frozen real-root/store/script state after every iteration.
/// The supplied outside operation is retained in both worlds before stepping
/// (testing-strategy.md, section 6).
#[must_use]
pub fn reroute_replayed(settings: Settings, winner: usize) -> World {
    let mut first = World::new(settings);
    let mut replay = World::new(settings);
    for world in [&mut first, &mut replay] {
        if let Some(parties) = world.non_people {
            let party = parties[usize::try_from(settings.seed % 2).expect("two non-people")];
            let ask = jig_domain_people::PartyIntent::one(
                jig_domain_contract::requests::ApplicationScope::Project(1),
                jig_domain_contract::ops::Op::SetRoles {
                    holdings: Box::new([
                        people::Holding { person: world.people[winner], role: people::Role::Owner },
                        people::Holding { person: party, role: people::Role::Member },
                    ]),
                },
            );
            world.ask(winner, 69, ask, people::Reply::Refused(people::Refusal::NotAPerson { party }), false);
        }
        let ask = jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(1),
            jig_domain_contract::ops::Op::SetRoles {
                holdings: Box::new([people::Holding { person: world.people[winner], role: people::Role::Owner }]),
            },
        );
        world.ask(
            winner,
            70,
            ask,
            people::Reply::Outcome(people::Outcome::RolesSet { project: 1 }),
            winner == 1 && settings.base == Base::Requester,
        );
    }
    for _ in 0..500 {
        if first.settled() {
            assert!(replay.settled(), "replay settles at identical cut");
            same_text(&first, &replay, &format_args!("settled roles: {settings:?}"));
            first.close();
            replay.close();
            return first;
        }
        first.iterate();
        replay.iterate();
        // Compare the trace exactly outside the frozen-state digest.
        let first_trace = std::mem::take(&mut first.trace);
        let replay_trace = std::mem::take(&mut replay.trace);
        assert_eq!(first_trace, replay_trace, "role trace: {settings:?}");
        same_digest(&first, &replay, &format_args!("roles iteration {}: {settings:?}", first.iteration));
        first.trace = first_trace;
        replay.trace = replay_trace;
    }
    panic!("role replay did not settle: {:?}", first.trace);
}

fn signed_in(store: &Store, people: [u64; 2]) -> [u64; 2] {
    let mut sessions = [0; 2];
    for row in store.rows.values() {
        if let Record::Core(jig_domain_core::Record::People(people::Stored::SignIn { number, person, .. })) = row {
            for index in 0..2 {
                if *person == people[index] {
                    sessions[index] = *number;
                }
            }
        }
    }
    sessions
}
