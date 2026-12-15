//! Durable parent and scripted executors at the retained tasks boundary
//! (domain/tasks/README.md, 6; domain/engine/executors.md).
mod compound;
use crate::PERSON;
use crate::referee::{Seen, Stimulus, Tasks};
use crate::stories::{ChildResult, Restart, RetryEnd, Story, TurnState};
use crate::trace::Trace;
use jig_domain_tasks::{
    self as tasks, Accepted, Authority, Budget, Cause, CharterModels, Contract, Delegation, Domain, End, Ending, Event,
    Executor, Fact, Funder, Key, Limits, MessageKind, Models, New, Numbers, Party, Problem, Request, ResultKind,
    Retries, Retry, RunContext, Scopes, Spec, Stored, TaskResult, Tools, Word,
};
use skein_lib::{Duration, Env, Queue, ReplyTo, Rng, Time, Token, Wall};
use skein_world::domain::Referee;
use std::collections::{BTreeMap, BTreeSet};

pub const RETRY: Retry = Retry { retries: 2, base: Duration::from_millis(10), max: Duration::from_secs(1) };

pub const LIMITS: Limits = Limits {
    charter_parts: 8,
    placed_holds: 16,
    project_placed_holds: 8,
    party_placed_holds: 4,
    exemptions: 1,
    tasks: 16,
    funders: 32,
    project_tasks: 16,
    project_goals: 2,
    tree_tasks: 16,
    depth: 4,
    delegates: 8,
    references: 8,
    subscriptions: 8,
    batch: 8,
    batch_bytes: 131_072,
    dependencies: 8,
    holdings: 4,
    hold_kinds: 4,
    resource_reports: 64,
    pools: 8,
    hold_segments: 4,
    hold_bytes: 64,
    hold_waiters: 8,
    grace: skein_lib::Duration::from_secs(600),
    hold_wait: Duration::from_secs(10),
    circle: 8,
    inputs: 4,
    spec_bytes: 64,
    parameters: 4,
    result_bytes: 32,
    run_inbox: 8,
    inbox_messages: 8,
    inbox_bytes: 512,
    message_bytes: 32,
    proposal_stall: Duration::from_millis(10),
    escalation_stall: Duration::from_secs(3600),
    person_stall: Duration::from_secs(3600),
    saved_resources: 2,
    contract_choices: 4,
    charters: 2,
    charter_documents: 2,
    authority_grants: 4,
    authority_segments: 4,
    authority_bytes: 64,
    executor_kinds: 3,
    retries: Retries {
        transient: RETRY,
        permanent: RETRY,
        run: RETRY,
        agent: RETRY,
        lost: RETRY,
        invalid: RETRY,
        infrastructure: RETRY,
    },
    facts: 16,
    room_refusals: 2,
};

#[must_use]
pub fn authority() -> Authority {
    Authority {
        tools: Tools(0),
        models: Models::All,
        grants: Box::new([]),
        delegation: Delegation { kinds: Box::new([]), tasks: 16, depth: 4 },
        budget: Budget { spend: 100, deadline: None },
        notes: Scopes(0),
        note_resources: Box::new([]),
    }
}

fn levels(names: &[&[u8]]) -> tasks::EffortLevels {
    let names: Box<[_]> = names.iter().map(|name| Box::from(*name)).collect();
    tasks::EffortLevels::new(&names)
}

/// The configured models' declared efforts, in configuration's order: model 0 declares two,
/// model 1 none, model 2 one and model 3 none (domain/tasks/README.md, section 3).
#[must_use]
pub fn efforts() -> Box<[tasks::EffortLevels]> {
    Box::new([
        levels(&[b"low", b"high"]),
        tasks::EffortLevels::empty(),
        levels(&[b"low"]),
        tasks::EffortLevels::empty(),
    ])
}

/// The fixture model names and the efforts each declares.
#[must_use]
pub fn catalogue() -> Box<[tasks::CatalogueModel]> {
    efforts()
        .into_vec()
        .into_iter()
        .enumerate()
        .map(|(index, efforts)| tasks::CatalogueModel {
            name: format!("model-{index}").into_bytes().into_boxed_slice(),
            efforts,
        })
        .collect()
}

/// The configured charters and their models: charter 1 lists models 0, 1 and 2, in that order,
/// and charter 2 model 3.
#[must_use]
pub fn charters() -> Box<[CharterModels]> {
    let efforts = efforts();
    Box::new([
        CharterModels {
            resumes: false,
            number: 1,
            revision: 1,
            models: Some(Box::new([0, 1, 2])),
            later: None,
            extra: Box::default(),
            efforts: efforts[..3].into(),
            speeds: Box::default(),
        },
        CharterModels {
            resumes: false,
            number: 2,
            revision: 1,
            models: Some(Box::new([3])),
            later: None,
            extra: Box::default(),
            efforts: efforts[3..].into(),
            speeds: Box::default(),
        },
    ])
}

/// A tasks domain configured with `charters` and `efforts`.
#[must_use]
pub fn domain(limits: &Limits, seed: u64) -> Domain {
    Domain::new(limits, jig_domain_tasks::Kept { revisions: 4, versions: 8 }, seed, 1, charters(), catalogue())
}

#[must_use]
pub fn task(number: u64, dependencies: &[u64]) -> New {
    New {
        wake_mark: false,
        recipe: None,
        recipes: None,
        symbols: Box::new([]),
        charter: None,
        cadence: None,
        charter_scope: tasks::CharterScope::Project,
        deadline: jig_domain_tasks::Deadline::Named,
        label: 0,
        flags: jig_domain_tasks::Flags::PLAIN,
        number,
        project: 1,
        executor: Executor::Agent { charter: 1 },
        llm: None,
        spec: Spec { job: None, asks: false, words: Box::new([1]), parameters: Box::new([]), inputs: Box::new([]) },
        contract: Contract::Report { words: 32 },
        authority: authority(),
        numbers: Numbers { budget: 100, spent: 0, spent_below: 0, reserved: 0 },
        funder: Funder::Period { project: 1, period: 0 },
        dependencies: dependencies.into(),
        holdings: Box::new([]),
        wake: tasks::WakePolicy::DEFAULT,
        recurring: None,
        tracked: None,
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Reply {
    WordsRecorded { recorded: Box<[u64]>, unknown: Box<[u64]> },
    Lifted { released: u32 },
    Made(Vec<u64>),
    Done,
    Refused(Problem),
    Acknowledged(Accepted),
    Turn(Accepted),
    WriterWaiting(tasks::Name),
}

/// Complete frozen run evidence, including internal deterministic state and all
/// parent/executor state; facts are diagnostic only (domain/tasks/README.md, 6).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Frozen {
    /// Durable parent rows (domain/tasks/lifecycle.md).
    pub records: BTreeMap<Key, Stored>,
    /// Committed call replies (domain/tasks/lifecycle.md).
    pub replies: BTreeMap<u64, Reply>,
    /// Pending executor preparations (domain/engine/executors.md).
    pub activations: BTreeSet<u64>,
    activation_counts: BTreeMap<u64, u32>,
    /// Owned activation briefs (domain/engine/briefs.md, 1).
    pub contexts: BTreeMap<u64, RunContext>,
    /// Physical executor attempts (domain/engine/executors.md).
    pub runs: BTreeMap<u64, u64>,
    /// Requested stops awaiting terminal work (domain/tasks/lifecycle.md, 1).
    pub stops: BTreeSet<(u64, u64)>,
    /// Relayed words by task, attempt and message (domain/tasks/changes.md).
    pub relays: BTreeSet<(u64, u64, u64)>,
    /// Effects settlement gates (domain/tasks/lifecycle.md, 1).
    pub closing: BTreeSet<u64>,
    /// Committed requester outcomes (domain/tasks/lifecycle.md, 7).
    pub results: BTreeMap<u64, Ending>,
    ended_topics: Vec<(u64, u64, u16)>,
    deadlines: BTreeMap<u64, (Wall, Time)>,
    kept_starts: Box<[tasks::KeptStart]>,
    kinds: Vec<(u16, tasks::ResourceKind)>,
    reports: BTreeMap<tasks::Name, tasks::HoldKind>,
    person_stall_route: [Option<tasks::PersonAddress>; 2],
    restoring: bool,
    facts: Vec<Fact>,
    consume_facts: bool,
    limits: Limits,
    seed: u64,
    priced: Option<(u64, u64)>,
    internal: std::sync::Arc<Internal>,
    now: Time,
    wall: Wall,
    call: u64,
    message: u64,
    commit: u64,
}

/// Retain complete non-cloneable deterministic state without eager dumps.
#[derive(Debug)]
struct Internal {
    domain: Domain,
    referee: Referee<Tasks>,
    accounting: crate::accounting_referee::Accounting,
    pending: Vec<Request>,
    out: Queue<Request>,
}
impl PartialEq for Internal {
    fn eq(&self, other: &Self) -> bool {
        // Equality explicitly asks for the complete private-state evidence.
        // This matches the former frozen strings, but routine sweeps format nothing.
        format!("{:?}", (&self.domain, &self.referee, &self.accounting, &self.pending, &self.out))
            == format!("{:?}", (&other.domain, &other.referee, &other.accounting, &other.pending, &other.out))
    }
}
impl Eq for Internal {}

#[derive(Debug)]
pub struct World {
    pub env: Env<Limits>,
    domain: Domain,
    out: Queue<Request>,
    pending: Vec<Request>,
    pub records: BTreeMap<Key, Stored>,
    pub replies: BTreeMap<u64, Reply>,
    pub activations: BTreeSet<u64>,
    activation_counts: BTreeMap<u64, u32>,
    /// Owned activation brief supplied by the child (domain/engine/briefs.md, 1).
    pub contexts: BTreeMap<u64, RunContext>,
    pub runs: BTreeMap<u64, u64>,
    pub stops: BTreeSet<(u64, u64)>,
    /// Relayed words by task, attempt and message (domain/tasks/changes.md).
    pub relays: BTreeSet<(u64, u64, u64)>,
    pub closing: BTreeSet<u64>,
    pub results: BTreeMap<u64, Ending>,
    pub ended_topics: Vec<(u64, u64, u16)>,
    pub facts: Vec<Fact>,
    pub accounting_referee: crate::accounting_referee::Accounting,
    pub consume_facts: bool,
    /// First and final parties supplied by the fake parent for person stalls.
    pub person_stall_route: [Option<tasks::PersonAddress>; 2],
    pub referee: Referee<Tasks>,
    pub trace: Trace,
    seed: u64,
    /// Stories read the referee's kept finding at their top.
    defer_checks: bool,
    call: u64,
    message: u64,
    commit: u64,
    priced: Option<(u64, u64)>,
    restoring: bool,
    deadlines: BTreeMap<u64, (Wall, Time)>,
    kept_starts: Box<[tasks::KeptStart]>,
    kinds: Vec<(u16, tasks::ResourceKind)>,
    reports: BTreeMap<tasks::Name, tasks::HoldKind>,
}

impl World {
    #[must_use]
    pub fn new(seed: u64, limits: Limits) -> World {
        Self::start(seed, &limits, Trace::default())
    }

    fn start(seed: u64, limits: &Limits, trace: Trace) -> World {
        let mut world = World {
            env: Env { now: Time::ZERO, wall: Wall::EPOCH, limits: *limits },
            domain: domain(limits, seed),
            out: Queue::uncapped(),
            pending: Vec::new(),
            records: BTreeMap::new(),
            replies: BTreeMap::new(),
            activations: BTreeSet::new(),
            activation_counts: BTreeMap::new(),
            contexts: BTreeMap::new(),
            runs: BTreeMap::new(),
            stops: BTreeSet::new(),
            relays: BTreeSet::new(),
            closing: BTreeSet::new(),
            results: BTreeMap::new(),
            ended_topics: Vec::new(),
            facts: Vec::new(),
            accounting_referee: crate::accounting_referee::Accounting::default(),
            consume_facts: true,
            person_stall_route: [None; 2],
            referee: Referee::new(Tasks::default()),
            trace,
            seed,
            defer_checks: false,
            call: 0,
            message: 0,
            commit: 0,
            priced: None,
            restoring: true,
            deadlines: BTreeMap::new(),
            kept_starts: Box::new([]),
            kinds: Vec::new(),
            reports: BTreeMap::new(),
        };
        world.observe(Seen::Newest { revision: 1 });
        world.send(Event::Check);
        world.send(Event::Restored);
        world.open_period(0, 100_000);
        world
    }

    #[must_use]
    /// Capture all retained domain, parent and executor state between steps
    /// (domain/tasks/README.md, 6).
    pub fn frozen(self) -> Frozen {
        Frozen {
            records: self.records,
            replies: self.replies,
            activations: self.activations,
            activation_counts: self.activation_counts,
            contexts: self.contexts,
            runs: self.runs,
            stops: self.stops,
            relays: self.relays,
            closing: self.closing,
            results: self.results,
            ended_topics: self.ended_topics,
            deadlines: self.deadlines,
            kept_starts: self.kept_starts,
            kinds: self.kinds,
            reports: self.reports,
            restoring: self.restoring,
            facts: self.facts,
            consume_facts: self.consume_facts,
            person_stall_route: self.person_stall_route,
            limits: self.env.limits,
            seed: self.seed,
            priced: self.priced,
            internal: std::sync::Arc::new(Internal {
                domain: self.domain,
                referee: self.referee,
                accounting: self.accounting_referee,
                pending: self.pending,
                out: self.out,
            }),
            now: self.env.now,
            wall: self.env.wall,
            call: self.call,
            message: self.message,
            commit: self.commit,
        }
    }

    pub fn open_period(&mut self, period: u64, budget: u64) {
        let reply_to = self.to();
        self.send(Event::OpenPeriod { reply_to, project: 1, period, budget });
    }

    /// Route a period's standing renewals as the parent does.
    pub fn renew_standing(&mut self, period: u64) {
        for task in self.domain.standing_tasks(1) {
            self.send(Event::RenewStanding { task, period });
        }
    }

    /// Configure procedures that start kept, including after a restart.
    pub fn set_kept_starts(&mut self, starts: Box<[tasks::KeptStart]>) {
        self.domain.set_kept_starts(starts.clone());
        self.kept_starts = starts;
    }

    /// Install connector hold rules, replayed before live rows on restart.
    pub fn configure_holds(&mut self, connector: u16, kinds: Vec<tasks::ResourceKind>) {
        self.kinds.extend(kinds.iter().map(|kind| (connector, *kind)));
        self.send(Event::Kinds { connector, kinds: kinds.into_boxed_slice() });
    }

    pub fn carve_pool(&mut self, period: u64, budget: u64) {
        let reply_to = self.to();
        self.send(Event::CarvePool { reply_to, project: 1, person: PERSON, period, budget });
    }

    pub fn to(&mut self) -> ReplyTo {
        self.call += 1;
        ReplyTo::new(Token::new(self.call))
    }

    pub fn observe(&mut self, seen: Seen) {
        self.trace.observed(self.env.now, &seen);
        let mut stimuli = Vec::new();
        self.referee.observe(self.env.now, seen, &mut stimuli);
        if !self.defer_checks {
            self.referee.check_holding(self.seed).unwrap_or_else(|finding| panic!("{finding}"));
        }
        for stimulus in stimuli {
            match stimulus {
                Stimulus::Restart => self.restart(),
            }
        }
    }

    fn route_numbered_hint(&mut self, task: u64, from: Party, kind: MessageKind) {
        self.message = self.message.checked_add(1).expect("message number room");
        tasks::step(
            &mut self.domain,
            &self.env,
            Event::Notice {
                task,
                word: Word {
                    forced: false,
                    number: self.message,
                    from,
                    kind,
                    words: Box::new([]),
                    at: self.env.wall,
                    hits: 1,
                    eligible: false,
                    each: false,
                    passed: None,
                },
            },
            &mut self.out,
        );
    }

    fn question_ended(&mut self, task: u64, questions: &[u64]) {
        let notices = questions
            .iter()
            .map(|question| {
                self.message = self.message.checked_add(1).expect("question notice number room");
                tasks::QuestionNotice { question: *question, message: self.message }
            })
            .collect();
        tasks::step(&mut self.domain, &self.env, Event::QuestionEndedNotice { task, notices }, &mut self.out);
    }

    fn closer_due(&mut self, task: u64) {
        if self.domain.closer_due(task) {
            let number = self
                .pending
                .iter()
                .filter_map(|request| match request {
                    Request::Save { record: Stored::Live(row) } => Some(row.number),
                    _ => None,
                })
                .chain(self.records.keys().filter_map(|key| match key {
                    Key::Live(number) | Key::Ended(number) => Some(*number),
                    _ => None,
                }))
                .max()
                .unwrap_or(0)
                .checked_add(1)
                .expect("closer number room");
            tasks::step(&mut self.domain, &self.env, Event::CloserBatch { task, number }, &mut self.out);
        }
    }

    fn holding_entries_due(&mut self, task: u64, entries: &[tasks::HoldingEntry]) {
        // A decision's original entry can have been supplied by a scripted root route.
        self.message = self.message.max(self.domain.run_message(task).expect("entry holder live"));
        let entries = entries
            .iter()
            .cloned()
            .map(|entry| {
                self.message = self.message.checked_add(1).expect("holding entry number room");
                tasks::NumberedEntry { entry, number: self.message }
            })
            .collect();
        tasks::step(&mut self.domain, &self.env, Event::HoldingEntries { task, entries }, &mut self.out);
    }

    #[must_use]
    pub fn next_deadline(&self) -> Option<Time> {
        self.domain.next_deadline()
    }

    fn person_stall_next(&self, wait: tasks::PersonWait) -> Option<tasks::PersonAddress> {
        let [first, last] = self.person_stall_route;
        if wait.offer.is_some() { last } else { first.or(last) }
    }

    fn person_stall_due(&mut self, task: u64) {
        let wait = self.record(task).person_wait().expect("due person task");
        let offer = self.person_stall_next(wait);
        let message = if wait.notice.is_none() {
            self.message = self.message.checked_add(1).expect("stall message number room");
            Some(self.message)
        } else {
            None
        };
        tasks::step(&mut self.domain, &self.env, Event::PersonStallNotice { task, message, offer }, &mut self.out);
    }

    #[expect(clippy::too_many_lines, reason = "the task world classifies every child output")]
    fn route_hint(&mut self, request: &Request) {
        match request {
            Request::PersonStallDue { task } => self.person_stall_due(*task),
            Request::PersonStallRestored { task } => {
                let wait = self.record(*task).person_wait().expect("restored person task");
                let may_pass = self.person_stall_next(wait).is_some();
                tasks::step(
                    &mut self.domain,
                    &self.env,
                    Event::RearmPersonStall { task: *task, may_pass },
                    &mut self.out,
                );
            }
            Request::CloserDue { task } => self.closer_due(*task),
            Request::RecheckStuck => tasks::step(&mut self.domain, &self.env, Event::RecheckStuck, &mut self.out),
            Request::HoldingEntriesDue { task, entries } => self.holding_entries_due(*task, entries),
            Request::QuestionOwedDue { task } | Request::NothingAwaitedDue { task } => {
                self.message = self.message.checked_add(1).expect("reminder number room");
                let event = if matches!(request, Request::QuestionOwedDue { .. }) {
                    Event::QuestionOwedNotice { task: *task, message: self.message }
                } else {
                    Event::NothingAwaitedNotice { task: *task, message: self.message }
                };
                tasks::step(&mut self.domain, &self.env, event, &mut self.out);
            }
            Request::QuestionEndedDue { task, questions } => self.question_ended(*task, questions),
            Request::MetDue { task, dependency, removed, by } => {
                self.message = self.message.checked_add(1).expect("met message number room");
                tasks::step(
                    &mut self.domain,
                    &self.env,
                    Event::MetNotice {
                        task: *task,
                        dependency: *dependency,
                        removed: *removed,
                        by: *by,
                        message: self.message,
                    },
                    &mut self.out,
                );
            }
            Request::Notify { task, subscription, target, state, words } => {
                self.message = self.message.checked_add(1).expect("message number room");
                tasks::step(
                    &mut self.domain,
                    &self.env,
                    Event::Notice {
                        task: *task,
                        word: Word {
                            forced: false,
                            number: self.message,
                            from: Party::Task(*target),
                            kind: MessageKind::Notice { subscription: *subscription, target: *target, state: *state },
                            words: words.clone(),
                            at: self.env.wall,
                            hits: 1,
                            eligible: false,
                            each: false,
                            passed: None,
                        },
                    },
                    &mut self.out,
                );
            }
            Request::Timer { task, subscription } => {
                self.route_numbered_hint(*task, Party::Task(*task), MessageKind::Timer { subscription: *subscription });
            }
            Request::CadenceDue { task, turn } => self.route_numbered_hint(
                *task,
                Party::Deployment { project: self.record(*task).project },
                MessageKind::Cadence { turn: *turn },
            ),
            Request::Taken { .. }
            | Request::Waiting { .. }
            | Request::HoldReleased { .. }
            | Request::WriterTaken { .. }
            | Request::WriterFreed { .. }
            | Request::WriterWaiting { .. }
            | Request::HoldingNews { .. }
            | Request::EndTopic { .. }
            | Request::ResolveUncertain { .. }
            | Request::WordsRecorded { .. }
            | Request::Sent { .. }
            | Request::Deferred { .. }
            | Request::RecurringDue { .. }
            | Request::Relay { .. }
            | Request::EscalationsInspected { .. }
            | Request::EscalationsRechecked { .. }
            | Request::EscalationNeeded { .. }
            | Request::EscalationDecided { .. }
            | Request::ProposalDecided { .. }
            | Request::PersonProposed { .. }
            | Request::PersonProposalDecided { .. }
            | Request::ProposalRerouteNeeded { .. }
            | Request::ProposalStalled { .. }
            | Request::EscalationStalled { .. }
            | Request::Made { .. }
            | Request::ProcedureNotice { .. }
            | Request::ResourceNotice { .. }
            | Request::ProcedureQuestions { .. }
            | Request::Card(_)
            | Request::ProcedureRefused { .. }
            | Request::CompoundRefused { .. }
            | Request::Refused { .. }
            | Request::Lifted { .. }
            | Request::Done { .. }
            | Request::Acknowledged { .. }
            | Request::TurnAcknowledged { .. }
            | Request::Activate { .. }
            | Request::Stop { .. }
            | Request::Adopt { .. }
            | Request::Close { .. }
            | Request::Release { .. }
            | Request::Ended { .. }
            | Request::Save { .. }
            | Request::Erase { .. }
            | Request::MovedToNewest { .. }
            | Request::Released { .. }
            | Request::ReleasedProjectCharters { .. }
            | Request::RestoreRefused { .. } => {}
        }
    }

    #[expect(clippy::too_many_lines, reason = "the world records every closed task input family")]
    fn remember_input(&mut self, event: &Event) {
        self.priced = match event {
            Event::Amend { operation: tasks::Amend { task, amendment, funder, .. }, .. }
            | Event::AmendStanding { operation: tasks::Amend { task, amendment, funder, .. }, .. } => {
                if let Some(Stored::Live(row)) = self.records.get(&Key::Live(*task)) {
                    let destination = funder.unwrap_or(row.funder);
                    let budget = match &amendment.authority {
                        Some(authority) => authority.budget.spend,
                        None => row.numbers.budget,
                    };
                    self.accounting_referee.amending(*task, destination, budget);
                }
                None
            }

            Event::Move { operation: tasks::Move { task, .. }, person, period, .. } => {
                self.accounting_referee.moving(*task, *person, *period);
                None
            }
            Event::Compound { by, period, operations, .. } => {
                let person = match by {
                    Party::Person(person) => *person,
                    Party::Task(_) | Party::Deployment { .. } => 0,
                };
                self.remember_compound(person, *period, operations);
                None
            }
            Event::Turn { task, cumulative, .. }
            | Event::Activation {
                task,
                cause: Cause::Priced { cumulative } | Cause::Parked { cumulative: Some(cumulative) },
                ..
            } => Some((*task, *cumulative)),
            Event::Leave { .. }
            | Event::CloseProject { .. }
            | Event::Place { .. }
            | Event::Lift { .. }
            | Event::MoveToNewest { .. }
            | Event::ModelsMoved { .. }
            | Event::Charters { .. }
            | Event::ResourceAccess { .. }
            | Event::Resource { .. }
            | Event::Kinds { .. }
            | Event::Slots { .. }
            | Event::AllocationGone { .. }
            | Event::ReadAfresh { .. }
            | Event::ChargeEffect { .. }
            | Event::ReleaseBudgetHolds
            | Event::EffectInFlight { .. }
            | Event::EffectSettled { .. }
            | Event::OpenPeriod { .. }
            | Event::PeriodNext { .. }
            | Event::TickRecurring { .. }
            | Event::RenewStanding { .. }
            | Event::CloserBatch { .. }
            | Event::RecurringBatch { .. }
            | Event::Procedure { .. }
            | Event::WakeProcedure { .. }
            | Event::TakeWords { .. }
            | Event::TakePerson { .. }
            | Event::HandBackPerson { .. }
            | Event::AnswerPerson { .. }
            | Event::Conclude { .. }
            | Event::Cancel { .. }
            | Event::Fail { .. }
            | Event::Release { .. }
            | Event::Measure { .. }
            | Event::Propose { .. }
            | Event::ProposePerson { .. }
            | Event::WithdrawPersonProposal { .. }
            | Event::DecidePersonProposal { .. }
            | Event::DecideProposal { .. }
            | Event::DecideSettingsProposal { .. }
            | Event::WithdrawProposal { .. }
            | Event::StalledProposal { .. }
            | Event::CloseForPerson { .. }
            | Event::CarvePool { .. }
            | Event::ResizePool { .. }
            | Event::ResizePeriod { .. }
            | Event::Make { .. }
            | Event::MakeApplicationDelegate { .. }
            | Event::MakeCard(_)
            | Event::MakeResultFollowups { .. }
            | Event::Prepare { .. }
            | Event::Claim { .. }
            | Event::Started { .. }
            | Event::RunGuides { .. }
            | Event::NowWritten { .. }
            | Event::RecordWords { .. }
            | Event::Refusals { .. }
            | Event::Activation { cause: Cause::Unpriced | Cause::Parked { cumulative: None }, .. }
            | Event::PreparationWaiting { .. }
            | Event::PreparationPaused { .. }
            | Event::PreparationCounted { .. }
            | Event::Hold { .. }
            | Event::Settle { .. }
            | Event::DeferHolding { .. }
            | Event::DeferSubject { .. }
            | Event::HoldTask { .. }
            | Event::HoldFrom { .. }
            | Event::EffectsSettled { .. }
            | Event::IdleBound { .. }
            | Event::Retained { .. }
            | Event::Settled { .. }
            | Event::Restore { .. }
            | Event::Check
            | Event::Restored
            | Event::InspectEscalations { .. }
            | Event::RecheckEscalations { .. }
            | Event::RoutedEscalation { .. }
            | Event::DecideEscalation { .. }
            | Event::Message { .. }
            | Event::Defer { .. }
            | Event::PersonQuestion { .. }
            | Event::PersonQuestionAnswer { .. }
            | Event::ApplicationQuestionAnswer { .. }
            | Event::PassQuestion { .. }
            | Event::RecheckQuestionLinks { .. }
            | Event::AnswerOfferedQuestion { .. }
            | Event::Talk { .. }
            | Event::AuthorizedMessage { .. }
            | Event::Introduce { .. }
            | Event::DelegateResult { .. }
            | Event::RememberStub { .. }
            | Event::Subscribe { .. }
            | Event::SubscribeTopic { .. }
            | Event::Unsubscribe { .. }
            | Event::MetNotice { .. }
            | Event::QuestionOwedNotice { .. }
            | Event::HoldingEntries { .. }
            | Event::RecheckStuck
            | Event::NothingAwaitedNotice { .. }
            | Event::QuestionEndedNotice { .. }
            | Event::CancelQuestion { .. }
            | Event::PersonStallNotice { .. }
            | Event::ReadingLost { .. }
            | Event::RearmPersonStall { .. }
            | Event::Notice { .. } => None,
        };
        match event {
            Event::PassQuestion { offer, .. } => {
                if let Some(relay) = &offer.relay {
                    self.message = self.message.max(relay.entry);
                }
            }
            Event::HoldingEntries { entries, .. } => {
                for entry in entries {
                    self.message = self.message.max(entry.number);
                }
            }
            Event::QuestionEndedNotice { notices, .. } => {
                for notice in notices {
                    self.message = self.message.max(notice.message);
                }
            }
            Event::DecideSettingsProposal { decision, .. } => {
                self.message = self.message.max(decision.message);
            }
            Event::Amend { operation: tasks::Amend { message, .. }, .. }
            | Event::AmendStanding { operation: tasks::Amend { message, .. }, .. }
            | Event::QuestionOwedNotice { message, .. }
            | Event::NothingAwaitedNotice { message, .. } => {
                self.message = self.message.max(*message);
            }
            Event::Defer { subscription, .. } => {
                if let Some(number) = subscription {
                    self.message = self.message.max(*number);
                }
            }
            Event::Message { operation: tasks::Message { word, .. }, .. }
            | Event::PersonQuestion { word, .. }
            | Event::PersonQuestionAnswer { word, .. }
            | Event::ApplicationQuestionAnswer { operation: tasks::Message { word, .. }, .. }
            | Event::AnswerOfferedQuestion { word, .. }
            | Event::Talk { operation: tasks::Message { word, .. }, .. }
            | Event::AuthorizedMessage { operation: tasks::Message { word, .. }, .. }
            | Event::DelegateResult { word, .. }
            | Event::Notice { word, .. } => {
                self.message = self.message.max(word.number);
            }
            Event::Leave { .. }
            | Event::CloseProject { .. }
            | Event::Place { .. }
            | Event::Lift { .. }
            | Event::Charters { .. }
            | Event::ResourceAccess { .. }
            | Event::Resource { .. }
            | Event::Kinds { .. }
            | Event::Slots { .. }
            | Event::AllocationGone { .. }
            | Event::ReadAfresh { .. }
            | Event::ChargeEffect { .. }
            | Event::ReleaseBudgetHolds
            | Event::EffectInFlight { .. }
            | Event::EffectSettled { .. }
            | Event::OpenPeriod { .. }
            | Event::PeriodNext { .. }
            | Event::TickRecurring { .. }
            | Event::RenewStanding { .. }
            | Event::CloserBatch { .. }
            | Event::RecurringBatch { .. }
            | Event::Procedure { .. }
            | Event::WakeProcedure { .. }
            | Event::TakeWords { .. }
            | Event::TakePerson { .. }
            | Event::HandBackPerson { .. }
            | Event::AnswerPerson { .. }
            | Event::Conclude { .. }
            | Event::Cancel { .. }
            | Event::Fail { .. }
            | Event::Release { .. }
            | Event::Measure { .. }
            | Event::MoveToNewest { .. }
            | Event::ModelsMoved { .. }
            | Event::Move { .. }
            | Event::Compound { .. }
            | Event::CloseForPerson { .. }
            | Event::Propose { .. }
            | Event::ProposePerson { .. }
            | Event::WithdrawPersonProposal { .. }
            | Event::DecidePersonProposal { .. }
            | Event::DecideProposal { .. }
            | Event::WithdrawProposal { .. }
            | Event::StalledProposal { .. }
            | Event::CarvePool { .. }
            | Event::ResizePool { .. }
            | Event::ResizePeriod { .. }
            | Event::Make { .. }
            | Event::MakeApplicationDelegate { .. }
            | Event::MakeCard(_)
            | Event::MakeResultFollowups { .. }
            | Event::Prepare { .. }
            | Event::Claim { .. }
            | Event::Started { .. }
            | Event::RunGuides { .. }
            | Event::NowWritten { .. }
            | Event::RecordWords { .. }
            | Event::Refusals { .. }
            | Event::Activation { .. }
            | Event::PreparationWaiting { .. }
            | Event::PreparationPaused { .. }
            | Event::PreparationCounted { .. }
            | Event::Hold { .. }
            | Event::Settle { .. }
            | Event::DeferHolding { .. }
            | Event::DeferSubject { .. }
            | Event::HoldTask { .. }
            | Event::HoldFrom { .. }
            | Event::EffectsSettled { .. }
            | Event::IdleBound { .. }
            | Event::Retained { .. }
            | Event::Settled { .. }
            | Event::Restore { .. }
            | Event::Check
            | Event::Restored
            | Event::InspectEscalations { .. }
            | Event::RecheckEscalations { .. }
            | Event::RoutedEscalation { .. }
            | Event::DecideEscalation { .. }
            | Event::Introduce { .. }
            | Event::RememberStub { .. }
            | Event::Subscribe { .. }
            | Event::SubscribeTopic { .. }
            | Event::Unsubscribe { .. }
            | Event::MetNotice { .. }
            | Event::RecheckStuck
            | Event::RecheckQuestionLinks { .. }
            | Event::CancelQuestion { .. }
            | Event::PersonStallNotice { .. }
            | Event::ReadingLost { .. }
            | Event::RearmPersonStall { .. }
            | Event::Turn { .. } => {}
        }
    }

    pub fn stage(&mut self, event: Event) {
        self.stage_with_holding_reads(event, false);
    }

    /// Supply the tree requester's project read access for a holding deferral.
    pub fn stage_with_holding_reads(&mut self, event: Event, reads_project: bool) {
        assert!(self.pending.is_empty(), "one parent decision at a time");
        if matches!(event, Event::Restored) {
            self.restoring = false;
        }
        if let Event::Procedure { task, step, read, .. } = &event {
            self.accounting_referee.procedure(*task, *step, *read);
        }
        let (event, procedure_reply) = if let Event::Procedure { reply_to, task, step, read, decision, reads_project } =
            event
        {
            let token = reply_to.into_token();
            (Event::Procedure { reads_project, reply_to: ReplyTo::new(token), task, step, read, decision }, Some(token))
        } else {
            (event, None)
        };
        if let Event::Resource { name, hold } = &event {
            self.reports.insert(name.clone(), *hold);
        }
        if let Event::Charters { newest, .. } = &event {
            self.observe(Seen::Newest { revision: *newest });
        }
        if let Event::Prepare { task, .. } = &event {
            self.observe(Seen::PreparationAsked { task: *task });
        }
        self.remember_input(&event);
        self.trace.input(self.env.now, &event);
        if let Event::DeferHolding { until, .. } | Event::DeferSubject { until, .. } = &event {
            let subscription = match until {
                tasks::DeferUntil::Answer { .. } => None,
                tasks::DeferUntil::Task { .. } | tasks::DeferUntil::At { .. } => {
                    self.message = self.message.checked_add(1).expect("condition number room");
                    Some(self.message)
                }
            };
            let admission = tasks::HoldingAdmission { subscription, reads_project };
            tasks::step_with_holding_admission(&mut self.domain, &self.env, event, admission, &mut self.out);
        } else {
            tasks::step(&mut self.domain, &self.env, event, &mut self.out);
        }
        self.stage_outputs(procedure_reply);
    }

    /// Admit a connector's assignments to one holder before numbering their offers.
    pub fn stage_holdings(&mut self, holder: u64, events: impl IntoIterator<Item = Event>) {
        assert!(self.pending.is_empty(), "one parent decision at a time");
        for event in events {
            assert!(matches!(event, Event::Hold { task, .. } if task == holder));
            self.trace.input(self.env.now, &event);
            tasks::step(&mut self.domain, &self.env, event, &mut self.out);
        }
        let mut batch = Vec::new();
        for _ in 0..self.out.len() {
            let request = self.out.pop().expect("batch output");
            if let Request::HoldingEntriesDue { task, entries } = request {
                assert_eq!(task, holder);
                batch.extend(entries);
            } else {
                self.out.push(request);
            }
        }
        if !batch.is_empty() {
            self.out.push(Request::HoldingEntriesDue { task: holder, entries: batch.into_boxed_slice() });
        }
        self.stage_outputs(None);
    }

    /// The next candidate for the fake parent's relay.
    #[must_use]
    pub fn next_waiting(&self, task: u64, after: Option<u64>) -> Option<Word> {
        self.domain.next_waiting(task, after)
    }

    fn stage_outputs(&mut self, procedure_reply: Option<Token>) {
        while let Some(request) = self.out.pop() {
            let request = if let Request::ProcedureRefused { problem, .. } = request {
                Request::Refused {
                    reply_to: ReplyTo::new(procedure_reply.expect("procedure refusal has its input")),
                    problem,
                }
            } else {
                request
            };
            self.route_hint(&request);
            if let Request::EscalationNeeded { context } = &request {
                tasks::step(
                    &mut self.domain,
                    &self.env,
                    Event::RoutedEscalation {
                        task: context.task,
                        revision: context.escalation.revision(),
                        holder: tasks::EscalationHolder::Person(context.requester),
                        entry: 1,
                    },
                    &mut self.out,
                );
            }
            if let Request::Ended { task, requester: Party::Task(parent), ending, wake, forced } = &request {
                let last = self.pending.iter().rev().find_map(|pending| {
                    if let Request::Save { record: Stored::Live(row) } = pending
                        && row.number == *parent
                    {
                        return Some(row.last_message);
                    }
                    None
                });
                let last = last.unwrap_or_else(|| self.record(*parent).last_message);
                let (kind, words) = result_notice(ending.clone());
                self.message = self.message.max(last).checked_add(1).expect("message number room");
                tasks::step(
                    &mut self.domain,
                    &self.env,
                    Event::DelegateResult {
                        task: *parent,
                        wake: *wake,
                        word: Word {
                            number: self.message,
                            from: Party::Task(*task),
                            kind: MessageKind::Result(kind),
                            forced: *forced,
                            words,
                            at: self.env.wall,
                            hits: 1,
                            eligible: false,
                            each: false,
                            passed: None,
                        },
                    },
                    &mut self.out,
                );
            }
            self.pending.push(request);
        }
        if self.consume_facts {
            while let Some(fact) = self.domain.pop_fact() {
                self.facts.push(fact);
            }
        }
    }

    /// Outputs awaiting the simulated durable commit.
    #[must_use]
    pub fn staged_requests(&self) -> &[Request] {
        &self.pending
    }

    pub fn move_recipes(&mut self, root: u64, recipes: tasks::Recipes) -> Result<u64, tasks::MoveRefusal> {
        assert!(self.pending.is_empty(), "commit a staged decision before moving the work");
        let result =
            self.domain.move_recipes(&self.env, root, Box::new(recipes), &mut self.out).map(|(revision, _)| revision);
        while let Some(request) = self.out.pop() {
            self.pending.push(request);
        }
        self.durable();
        self.deliver();
        result
    }

    pub fn send(&mut self, event: Event) {
        self.stage(event);
        self.durable();
        self.deliver();
    }

    /// Commit state and requester results together before executor delivery
    /// (domain/tasks/lifecycle.md; domain/engine/executors.md).
    #[expect(clippy::too_many_lines, reason = "the fake commits or classifies every request in the same decision")]
    pub fn durable(&mut self) {
        self.commit += 1;
        let mut terminals = Vec::new();
        let mut ordered = Vec::new();
        for request in &self.pending {
            match request {
                Request::Save { record } => {
                    self.saved_observations(record, &mut ordered);
                    self.records.insert(record.key(), record.clone());
                }
                Request::Erase { key } => {
                    self.records.remove(key);
                }
                Request::Ended { task, ending, .. } => {
                    assert!(self.results.insert(*task, ending.clone()).is_none(), "requester result committed once");
                    ordered.push(Seen::Ended { task: *task, status: status(ending), after: self.commit });
                }
                Request::Acknowledged { task, attempt, accepted: Accepted::New, .. } => {
                    terminals.push((*task, *attempt));
                }
                Request::Taken { .. }
                | Request::Waiting { .. }
                | Request::HoldReleased { .. }
                | Request::WriterTaken { .. }
                | Request::WriterFreed { .. }
                | Request::Made { .. }
                | Request::RecurringDue { .. }
                | Request::ProcedureNotice { .. }
                | Request::ResourceNotice { .. }
                | Request::ProcedureQuestions { .. }
                | Request::Card(_)
                | Request::ProcedureRefused { .. }
                | Request::CompoundRefused { .. }
                | Request::Refused { .. }
                | Request::Lifted { .. }
                | Request::Done { .. }
                | Request::Acknowledged { accepted: Accepted::Already, .. }
                | Request::TurnAcknowledged { .. }
                | Request::Activate { .. }
                | Request::Stop { .. }
                | Request::Adopt { .. }
                | Request::Close { .. }
                | Request::Release { .. }
                | Request::MovedToNewest { .. }
                | Request::Released { .. }
                | Request::ReleasedProjectCharters { .. }
                | Request::RestoreRefused { .. }
                | Request::EscalationNeeded { .. }
                | Request::EscalationsInspected { .. }
                | Request::EscalationsRechecked { .. }
                | Request::EscalationDecided { .. }
                | Request::ProposalDecided { .. }
                | Request::PersonProposed { .. }
                | Request::PersonProposalDecided { .. }
                | Request::ProposalRerouteNeeded { .. }
                | Request::ProposalStalled { .. }
                | Request::EscalationStalled { .. }
                | Request::ResolveUncertain { .. }
                | Request::WordsRecorded { .. }
                | Request::Sent { .. }
                | Request::Deferred { .. }
                | Request::Relay { .. }
                | Request::MetDue { .. }
                | Request::QuestionOwedDue { .. }
                | Request::HoldingEntriesDue { .. }
                | Request::RecheckStuck
                | Request::CloserDue { .. }
                | Request::NothingAwaitedDue { .. }
                | Request::QuestionEndedDue { .. }
                | Request::PersonStallDue { .. }
                | Request::PersonStallRestored { .. }
                | Request::Notify { .. }
                | Request::Timer { .. }
                | Request::CadenceDue { .. }
                | Request::HoldingNews { .. }
                | Request::EndTopic { .. }
                | Request::WriterWaiting { .. } => {}
            }
        }
        if self.pending.iter().any(|request| {
            matches!(
                request,
                Request::Acknowledged { accepted: Accepted::New, .. }
                    | Request::TurnAcknowledged { accepted: Accepted::New, .. }
            )
        }) && let Some((task, cumulative)) = self.priced
        {
            self.accounting_referee.charged(task, cumulative);
        }
        self.priced = None;
        self.project_deadlines();
        if !self.restoring {
            self.accounting_referee.committed(&self.records, &self.pending).expect("independent conservation");
        }
        self.observe(Seen::Durable { commit: self.commit });
        self.observe_made();
        for (task, attempt) in terminals {
            self.runs.remove(&task);
            self.observe(Seen::Terminal { task, attempt });
        }
        for seen in ordered {
            self.observe(seen);
        }
    }

    fn saved_observations(&self, record: &Stored, ordered: &mut Vec<Seen>) {
        if let Stored::Live(row) = record
            && let Some(Stored::Live(before)) = self.records.get(&record.key())
            && row.requester != before.requester
        {
            ordered.push(Seen::Moved { task: row.number, parent: row.requester });
        }
        if let Stored::Live(row) = record
            && let Some(Stored::Live(before)) = self.records.get(&record.key())
        {
            if row.settings.task != before.settings.task {
                ordered.push(Seen::MovedToNewest { task: row.number, revision: row.settings.task });
            }
            if row.settings.run != before.settings.run
                && let Some(revision) = row.settings.run
            {
                ordered.push(Seen::Prepared { task: row.number, revision });
            }
        }
        if let Stored::History(history) = record
            && let Some(amendment) = &history.amendment
        {
            ordered.push(Seen::Amended { task: history.task, dependencies: amendment.after.dependencies.to_vec() });
        }
    }

    /// Each live row the referee has not met yet is made, as it was committed.
    fn observe_made(&mut self) {
        let made = self
            .records
            .values()
            .filter_map(live_row)
            .filter(|record| !self.referee.expectations().has_task(record.number))
            .map(|record| Seen::Made {
                task: record.number,
                parent: record.requester,
                dependencies: record.dependencies.to_vec(),
                depth: record.depth,
                settings: record.settings,
                newest: self.domain.newest(),
            })
            .collect::<Vec<_>>();
        for seen in made {
            self.observe(seen);
        }
    }

    #[expect(clippy::too_many_lines, reason = "the world dispatches every child output to its scripted owner")]
    pub fn deliver(&mut self) {
        for request in std::mem::take(&mut self.pending) {
            match request {
                Request::Taken { .. }
                | Request::Waiting { .. }
                | Request::HoldReleased { .. }
                | Request::WriterTaken { .. }
                | Request::WriterFreed { .. }
                | Request::Save { .. }
                | Request::RecurringDue { .. }
                | Request::Erase { .. }
                | Request::Ended { .. }
                | Request::EscalationNeeded { .. }
                | Request::MetDue { .. }
                | Request::QuestionOwedDue { .. }
                | Request::HoldingEntriesDue { .. }
                | Request::RecheckStuck
                | Request::CloserDue { .. }
                | Request::NothingAwaitedDue { .. }
                | Request::QuestionEndedDue { .. }
                | Request::PersonStallDue { .. }
                | Request::PersonStallRestored { .. }
                | Request::Notify { .. }
                | Request::Timer { .. }
                | Request::CadenceDue { .. }
                | Request::ProposalRerouteNeeded { .. }
                | Request::ProposalStalled { .. }
                | Request::EscalationStalled { .. }
                | Request::ResolveUncertain { .. }
                | Request::MovedToNewest { .. }
                | Request::Released { .. }
                | Request::ReleasedProjectCharters { .. }
                | Request::ProcedureNotice { .. }
                | Request::ResourceNotice { .. }
                | Request::ProcedureQuestions { .. }
                | Request::Card(_)
                | Request::Release { .. }
                | Request::HoldingNews { .. } => {}
                Request::EndTopic { task, subscription, connector } => {
                    self.ended_topics.push((task, subscription, connector));
                }
                Request::WriterWaiting { reply_to, resource, .. } => {
                    self.reply(reply_to, Reply::WriterWaiting(resource));
                }
                Request::PersonProposalDecided { reply_to, .. } => {
                    if let Some(reply_to) = reply_to {
                        self.reply(reply_to, Reply::Done);
                    }
                }
                Request::WordsRecorded { reply_to, recorded, unknown, .. } => {
                    self.reply(reply_to, Reply::WordsRecorded { recorded, unknown });
                }
                Request::Lifted { reply_to, released } => self.reply(reply_to, Reply::Lifted { released }),
                Request::PersonProposed { reply_to, .. }
                | Request::Sent { reply_to, .. }
                | Request::Deferred { reply_to, .. }
                | Request::Done { reply_to }
                | Request::ProposalDecided { reply_to, .. }
                | Request::EscalationDecided { reply_to, .. } => self.reply(reply_to, Reply::Done),
                Request::Made { reply_to, tasks } => {
                    let token = reply_to.into_token();
                    if token.raw() != u64::MAX - 1 {
                        self.reply(ReplyTo::new(token), Reply::Made(tasks.into_vec()));
                    }
                }
                Request::Refused { reply_to, problem } | Request::CompoundRefused { reply_to, problem, .. } => {
                    self.reply(reply_to, Reply::Refused(problem));
                }
                Request::ProcedureRefused { .. } => unreachable!("stage translates procedure terminal"),
                Request::Acknowledged { reply_to, accepted, .. } => self.reply(reply_to, Reply::Acknowledged(accepted)),
                Request::TurnAcknowledged { reply_to, accepted, .. } => self.reply(reply_to, Reply::Turn(accepted)),
                Request::Activate { context } => {
                    self.activate(*context);
                }
                Request::Relay { task, attempt, word, .. } => {
                    self.relays.insert((task, attempt, word.number));
                }
                Request::Stop { task, attempt } => {
                    self.stops.insert((task, attempt));
                }
                Request::Adopt { task, attempt, kept } => {
                    assert_eq!(kept, self.record(task).turn(), "adoption carries durable turn fence");
                    self.runs.insert(task, attempt);
                    self.observe(Seen::Assigned {
                        task,
                        attempt,
                        after: self.commit,
                        adopted: true,
                        settings: self.record(task).settings.run.expect("adopted run revision"),
                    });
                }
                Request::Close { task, .. } => {
                    self.closing.insert(task);
                    self.observe(Seen::Closing { task });
                }
                Request::RestoreRefused { problem } => panic!("world store corrupted: {problem:?}"),
                Request::EscalationsInspected { .. } | Request::EscalationsRechecked { .. } => {
                    panic!("this child world sends no escalation decisions")
                }
            }
        }
        self.observe(Seen::Limit { live: self.live(), cap: self.env.limits.tasks });
        let live: Vec<_> = self.records.values().filter_map(live_row).cloned().collect();
        let holds = self
            .records
            .values()
            .filter_map(|row| match row {
                Stored::PlacedHold(hold) => Some(*hold.clone()),
                Stored::Update(_)
                | Stored::Result(_)
                | Stored::EndedByParty(_)
                | Stored::EndedByProject(_)
                | Stored::EndedWorkByProject(_)
                | Stored::EndedTrackedByProject(_)
                | Stored::EndedDelegate(_)
                | Stored::Delegate(_)
                | Stored::Activity(_)
                | Stored::Attempt(_)
                | Stored::Hold(_)
                | Stored::PersonProposal(_)
                | Stored::DecidedProposal(_)
                | Stored::ClosedLedger(_)
                | Stored::History(_)
                | Stored::Timeline(_)
                | Stored::Live(_)
                | Stored::Ended(_)
                | Stored::Summary(_)
                | Stored::Retention(_)
                | Stored::Work(_)
                | Stored::LiveCold { .. }
                | Stored::Stub(_)
                | Stored::Ledger(_)
                | Stored::Writer(_)
                | Stored::Pool(_) => None,
            })
            .collect();
        if !self.restoring {
            self.observe(Seen::Placed {
                live: live.clone(),
                holds,
                stops: self.stops.clone(),
                limits: Box::new(self.env.limits),
            });
        }
        self.observe(Seen::Stored { live, limits: Box::new(self.env.limits) });
        let mut live = Vec::new();
        let mut pools = Vec::new();
        let mut writers = Vec::new();
        for record in self.records.values() {
            match record {
                Stored::Live(row) => live.push(*row.clone()),
                Stored::Pool(row) => pools.push(row.clone()),
                Stored::Writer(row) => writers.push(row.clone()),
                Stored::Ended(_)
                | Stored::Summary(_)
                | Stored::Retention(_)
                | Stored::Work(_)
                | Stored::LiveCold { .. }
                | Stored::Stub(_)
                | Stored::Ledger(_)
                | Stored::ClosedLedger(_)
                | Stored::DecidedProposal(_)
                | Stored::Activity(_)
                | Stored::Attempt(_)
                | Stored::Hold(_)
                | Stored::History(_)
                | Stored::Timeline(_)
                | Stored::Result(_)
                | Stored::EndedByParty(_)
                | Stored::EndedByProject(_)
                | Stored::EndedWorkByProject(_)
                | Stored::EndedTrackedByProject(_)
                | Stored::EndedDelegate(_)
                | Stored::Delegate(_)
                | Stored::Update(_)
                | Stored::PlacedHold(_)
                | Stored::PersonProposal(_) => {}
            }
        }
        let mut reports = Vec::new();
        for (name, hold) in &self.reports {
            reports.push((name.clone(), *hold));
        }
        self.observe(Seen::Resources { live, pools, writers, kinds: self.kinds.clone(), reports });
        self.domain.reclaim();
    }

    fn reply(&mut self, to: ReplyTo, reply: Reply) {
        let call = to.into_token().raw();
        assert!(self.replies.insert(call, reply).is_none(), "one reply per call");
        self.observe(Seen::Replied { call, after: self.commit });
    }

    #[must_use]
    pub fn live(&self) -> usize {
        self.records.keys().filter(|key| matches!(key, Key::Live(_))).count()
    }

    /// Current holder eligibility as the core reads it (domain/tasks/lifecycle-endings.md, 1 and domain/tasks/proposals.md).
    #[must_use]
    pub fn delegation(&self, number: u64) -> tasks::DelegationContext {
        self.domain.delegation(number).expect("live task's delegation context")
    }

    #[must_use]
    pub fn may_lift(&self, hold: u64, by: Party, outranks: bool) -> bool {
        self.domain.may_lift(hold, by, outranks)
    }

    #[must_use]
    pub fn placed_hold(&self, number: u64) -> Option<&tasks::PlacedHold> {
        self.domain.placed_hold(number)
    }

    #[must_use]
    pub fn capacity_refusals(&self) -> skein_lib::List<tasks::CapacityRefusal> {
        self.domain.capacity_refusals()
    }

    /// Read what a run would receive now, independently of its last activation.
    #[must_use]
    pub fn run_context(&self, number: u64) -> Box<RunContext> {
        self.domain.run_context(number).expect("agent task context")
    }

    #[must_use]
    pub fn record(&self, number: u64) -> &tasks::TaskRecord {
        match &self.records[&Key::Live(number)] {
            Stored::Live(record) => record,
            Stored::Ended(_)
            | Stored::Writer(_)
            | Stored::Result(_)
            | Stored::EndedByParty(_)
            | Stored::EndedByProject(_)
            | Stored::EndedWorkByProject(_)
            | Stored::EndedTrackedByProject(_)
            | Stored::EndedDelegate(_)
            | Stored::Delegate(_)
            | Stored::Update(_)
            | Stored::Pool(_)
            | Stored::ClosedLedger(_)
            | Stored::DecidedProposal(_)
            | Stored::Summary(_)
            | Stored::Retention(_)
            | Stored::Work(_)
            | Stored::LiveCold { .. }
            | Stored::Stub(_)
            | Stored::Ledger(_)
            | Stored::Activity(_)
            | Stored::Attempt(_)
            | Stored::Hold(_)
            | Stored::History(_)
            | Stored::Timeline(_)
            | Stored::PlacedHold(_)
            | Stored::PersonProposal(_) => {
                unreachable!("live key")
            }
        }
    }

    /// The connector step the tasks child would request, if any.
    #[must_use]
    pub fn procedure_due(&self, task: u64) -> Option<(u16, u32, u64)> {
        self.domain.procedure_due(task)
    }

    pub fn make(&mut self, creator: Party, batch: Vec<New>) -> Reply {
        // When filling a gathering, the ordinary scripted maker is its party.
        let maker = match creator {
            Party::Task(task)
                if self
                    .domain
                    .task(task)
                    .is_some_and(|row| row.executor() == Executor::Procedure { connector: u16::MAX, code: 2 }) =>
            {
                Some(PERSON)
            }
            _ => None,
        };
        self.make_with_maker(creator, maker, batch)
    }

    pub fn make_with_maker(&mut self, creator: Party, maker: Option<u64>, batch: Vec<New>) -> Reply {
        let before = self.records.keys().copied().collect::<BTreeSet<_>>();
        let members = batch.iter().map(|task| task.number).collect();
        let reply_to = self.to();
        let call = self.call;
        self.send(Event::Make {
            reads_project: false,
            maker,
            places: Box::new([]),
            reply_to,
            creator,
            batch: batch.into_boxed_slice(),
        });
        let reply = self.replies[&call].clone();
        let made = self
            .records
            .keys()
            .filter_map(|key| match key {
                Key::Live(number) if !before.contains(key) => Some(*number),
                Key::Live(_)
                | Key::Writer(_)
                | Key::Pool(_)
                | Key::ClosedLedger(_)
                | Key::DecidedProposal(_)
                | Key::Ended(_)
                | Key::Summary(_)
                | Key::Retention { .. }
                | Key::Work(_)
                | Key::LiveCold(_)
                | Key::Stub(_)
                | Key::Ledger(_)
                | Key::Attempt { .. }
                | Key::Hold { .. }
                | Key::Activity { .. }
                | Key::History { .. }
                | Key::Timeline { .. }
                | Key::Result { .. }
                | Key::EndedByParty { .. }
                | Key::EndedByProject { .. }
                | Key::EndedWorkByProject { .. }
                | Key::EndedTrackedByProject { .. }
                | Key::EndedDelegate { .. }
                | Key::Delegate { .. }
                | Key::Update { .. }
                | Key::PlacedHold(_)
                | Key::PersonProposal(_) => None,
            })
            .collect();
        self.observe(Seen::Batch { members, accepted: matches!(reply, Reply::Made(_)), made });
        reply
    }

    /// Claim a task with its own number as the attempt number.
    pub fn claim_task(&mut self, task: u64) {
        self.claim(task, task);
    }

    pub fn claim(&mut self, task: u64, attempt: u64) {
        let numbers = self.record(task).numbers;
        let budget = numbers.budget - numbers.spent - numbers.spent_below - numbers.reserved;
        self.claim_budget(task, attempt, budget);
    }

    pub fn claim_budget(&mut self, task: u64, attempt: u64, budget: u64) {
        assert_eq!(self.claim_budget_writing(task, attempt, budget, Box::new([])), Reply::Done);
    }

    pub fn claim_budget_writing(&mut self, task: u64, attempt: u64, budget: u64, writes: Box<[tasks::Name]>) -> Reply {
        self.claim_prepared(task, attempt, budget, writes, None)
    }

    pub fn claim_prepared(
        &mut self,
        task: u64,
        attempt: u64,
        budget: u64,
        writes: Box<[tasks::Name]>,
        sources: Option<tasks::ClaimSources>,
    ) -> Reply {
        assert!(self.activations.remove(&task), "activated before preparation");
        let context = &self.contexts[&task];
        let record = self.record(task);
        assert_eq!(context.spec, record.spec);
        assert_eq!(context.contract, record.contract);
        assert_eq!(context.authority, record.authority);
        let reply_to = self.to();
        self.send(Event::Prepare { reply_to, task });
        let reply_to = self.to();
        let call = self.call;
        self.send(Event::Claim {
            sources,
            fresh: None,
            session_end: None,
            offered: jig_domain_tasks::Reasons::ALL,
            reasons: jig_domain_tasks::Reasons::FIRST,
            account: None,
            reply_to,
            task,
            attempt,
            resumed: false,
            budget,
            writes,
        });
        let reply = self.replies[&call].clone();
        if reply == Reply::Done {
            assert!(self.runs.insert(task, attempt).is_none());
            self.observe(Seen::Assigned {
                task,
                attempt,
                after: self.commit,
                adopted: false,
                settings: self.record(task).settings.run.expect("claimed run revision"),
            });
            self.send(Event::Started { task, attempt });
        }
        reply
    }

    pub fn terminal(&mut self, task: u64, end: End) -> Reply {
        self.terminal_cause(task, end, Cause::Unpriced)
    }

    /// Submit a priced or recovery terminal (domain/tasks/lifecycle.md).
    pub fn terminal_cause(&mut self, task: u64, end: End, cause: Cause) -> Reply {
        let attempt = self.runs[&task];
        let reply_to = self.to();
        let call = self.call;
        self.send(Event::Activation {
            reads_project: false,
            reply_to,
            task,
            attempt,
            end,
            saved: None,
            cause,
            stopped: jig_domain_tasks::RunStop::empty(),
        });
        self.replies[&call].clone()
    }

    pub fn claim_fresh(&mut self, task: u64) {
        let attempt = self
            .records
            .values()
            .filter_map(|row| match row {
                Stored::Live(record) | Stored::Ended(record) => Some(record.attempt),
                Stored::Ledger(_)
                | Stored::Writer(_)
                | Stored::Result(_)
                | Stored::EndedByParty(_)
                | Stored::EndedByProject(_)
                | Stored::EndedWorkByProject(_)
                | Stored::EndedTrackedByProject(_)
                | Stored::EndedDelegate(_)
                | Stored::Delegate(_)
                | Stored::Update(_)
                | Stored::Pool(_)
                | Stored::ClosedLedger(_)
                | Stored::DecidedProposal(_)
                | Stored::Summary(_)
                | Stored::Retention(_)
                | Stored::Work(_)
                | Stored::LiveCold { .. }
                | Stored::Stub(_)
                | Stored::Activity(_)
                | Stored::Attempt(_)
                | Stored::Hold(_)
                | Stored::History(_)
                | Stored::Timeline(_)
                | Stored::PlacedHold(_)
                | Stored::PersonProposal(_) => None,
            })
            .max()
            .unwrap_or(0)
            + 1;
        self.claim(task, attempt);
    }

    /// Claim, finish and settle a task in its numbered attempt.
    pub fn finish_task(&mut self, task: u64) {
        self.claim_task(task);
        self.finish(task);
        self.settle(task);
    }

    pub fn finish(&mut self, task: u64) {
        self.terminal(
            task,
            End::Finished {
                result: TaskResult::Report { raised: Box::new([]), words: Box::new([1]) },
                cancel_delegates: false,
            },
        );
    }

    pub fn settle(&mut self, task: u64) {
        self.settle_effects(task);
        self.release(task);
    }

    pub fn settle_effects(&mut self, task: u64) {
        assert!(self.closing.contains(&task));
        self.send(Event::EffectsSettled { task });
    }

    pub fn release(&mut self, task: u64) {
        assert!(self.closing.remove(&task));
        self.observe(Seen::Settled { task });
        self.send(Event::Settled { task });
    }

    fn activate(&mut self, context: RunContext) {
        if self.domain.procedure_due(context.task).is_some() {
            self.domain.offer_procedure(&context);
        }
        *self.activation_counts.entry(context.task).or_default() += 1;
        self.activations.insert(context.task);
        self.contexts.insert(context.task, context);
    }

    /// Count delivered preparations, including deliveries before a restart.
    #[must_use]
    pub fn activations(&self, task: u64) -> u32 {
        self.activation_counts.get(&task).copied().unwrap_or(0)
    }

    pub fn advance(&mut self) {
        let at = self.deadlines.values().map(|(_, at)| *at).min().expect("backoff pending");
        self.elapse(Duration::from_nanos(at.as_nanos().saturating_sub(self.env.now.as_nanos())));
    }

    /// Advance the controlled world clock and run the task timers once.
    pub fn elapse(&mut self, by: Duration) {
        self.stage_elapse(by);
        self.durable();
        self.deliver();
    }

    /// Advance once but hold the timer decision for inspection before commitment.
    pub fn stage_elapse(&mut self, by: Duration) {
        self.env.wall = Wall::from_nanos(self.env.wall.as_nanos().saturating_add(by.as_nanos()));
        self.env.now = self.env.now.saturating_add(by);
        tasks::fire(&mut self.domain, &self.env, &mut self.out);
        while let Some(request) = self.out.pop() {
            self.route_hint(&request);
            self.pending.push(request);
        }
    }

    fn project_deadlines(&mut self) {
        let mut projected = BTreeMap::new();
        for row in self.records.values() {
            if let Stored::Live(task) = row
                && let tasks::Phase::Active(tasks::Active::BackingOff { until }) = task.phase
            {
                let at = match self.deadlines.get(&task.number) {
                    Some((old, at)) if *old == until => *at,
                    Some(_) | None => self.env.now.saturating_add(Duration::from_nanos(
                        until.as_nanos().saturating_sub(self.env.wall.as_nanos()),
                    )),
                };
                projected.insert(task.number, (until, at));
            }
        }
        self.deadlines = projected;
    }

    pub fn restart(&mut self) {
        self.stage_restart();
        self.durable();
        self.deliver();
    }

    /// Restore and link durable rows, leaving the completion decision staged.
    pub fn stage_restart(&mut self) {
        self.pending.clear();
        self.priced = None;
        self.restoring = true;
        self.deadlines.clear();
        self.accounting_referee.reset(&self.records);
        self.domain = domain(&self.env.limits, self.seed);
        self.domain.set_kept_starts(self.kept_starts.clone());
        let kinds = self.kinds.clone();
        for (connector, kind) in kinds {
            self.send(Event::Kinds { connector, kinds: Box::new([kind]) });
        }
        for (name, hold) in self.reports.clone() {
            self.send(Event::Resource { name, hold });
        }
        self.activations.clear();
        self.contexts.clear();
        self.stops.clear();
        self.closing.clear();
        let rows = self.records.values().filter(|row| row.key().live()).cloned().collect::<Vec<_>>();
        for record in rows {
            self.send(Event::Restore { record });
        }
        for row in self.records.values() {
            if let Stored::Live(expected) = row {
                assert_eq!(
                    self.domain.task(expected.number),
                    Some(expected.as_ref()),
                    "seed {}: restored live task",
                    self.seed
                );
            }
        }
        self.send(Event::Check);
        self.stage(Event::Restored);
    }

    /// Complete the stopped descendants after an accepted delegate-cancelling
    /// terminal (domain/tasks/lifecycle.md, 7).
    pub fn complete_cancel(&mut self) {
        for (task, _) in self.stops.clone() {
            if self.runs.contains_key(&task) {
                self.terminal(task, End::Parked);
            }
        }
        while let Some(task) = self.closing.iter().next().copied() {
            self.settle(task);
        }
        self.observe(Seen::Finished);
        if !self.defer_checks {
            self.referee.check_passed(self.seed).unwrap_or_else(|finding| panic!("{finding}"));
        }
    }

    /// Report and retain the connector's latest named rule (domain/tasks/holds.md).
    pub fn report_resource(&mut self, name: tasks::Name, hold: tasks::HoldKind) {
        self.send(Event::Resource { name, hold });
    }
}

fn status(ending: &Ending) -> tasks::Status {
    match ending {
        Ending::Done(_) => tasks::Status::Done,
        Ending::Failed { .. } => tasks::Status::Failed,
        Ending::Cancelled { .. } => tasks::Status::Cancelled,
    }
}

fn result_notice(ending: Ending) -> (ResultKind, Box<[u8]>) {
    match ending {
        Ending::Done(result) => match result {
            TaskResult::Job { bytes } => (ResultKind::Job, bytes),
            TaskResult::Approved { state, words } => {
                let words_present = words.is_some();
                let words = match words {
                    Some(words) => words,
                    None => Box::new([]),
                };
                (ResultKind::Approved { state, words_present }, words)
            }
            TaskResult::NoChange { words, raised } => (ResultKind::NoChange { raised }, words),
            TaskResult::Report { words, raised } => (ResultKind::Report { raised }, words),
            TaskResult::Verdict { code, words, fields, raised } => {
                (ResultKind::Verdict { code, fields, raised }, words)
            }
            TaskResult::Change { connector, kind, resource, words, raised, .. } => {
                (ResultKind::Change { connector, kind, resource, raised }, words)
            }
            TaskResult::Failure { reason } => (ResultKind::Failed, reason),
        },
        Ending::Failed { reason } => (ResultKind::Failed, reason),
        Ending::Cancelled { reason, .. } => (ResultKind::Cancelled, reason),
    }
}

/// Seeded dependency, priced work, retry, crash and delegate-close story
/// (domain/tasks/README.md, 6). Replay includes complete frozen state.
#[must_use]
pub fn run_story(seed: u64) -> (Trace, Frozen) {
    run_story_facts(seed, true)
}

#[must_use]
pub fn run_story_facts(seed: u64, consume_facts: bool) -> (Trace, Frozen) {
    story(seed, consume_facts, Trace::default(), None)
}

/// Replay one complete story with an explicit diagnostic setting.
#[must_use]
pub fn run_story_traced(seed: u64, consume_facts: bool, enabled: bool) -> (Trace, Frozen) {
    story(seed, consume_facts, Trace::with_enabled(enabled), None)
}

/// Run one enumerated choice combination with drawn arrival/pricing times.
#[must_use]
pub fn run_story_choices(seed: u64, choices: Story) -> (Trace, Frozen) {
    story(seed, true, Trace::default(), Some(choices))
}

fn story(seed: u64, consume_facts: bool, trace: Trace, choices: Option<Story>) -> (Trace, Frozen) {
    eprintln!("task seed {seed}, choices {choices:?}");
    let mut w = World::start(seed, &LIMITS, trace);
    w.consume_facts = consume_facts;
    w.defer_checks = true;
    story_run(seed, &mut w, choices).unwrap_or_else(|finding| {
        panic!("task seed {seed}, choices {choices:?}: {finding}\n{}", w.trace.lines.join("\n"));
    });
    (std::mem::take(&mut w.trace), w.frozen())
}

#[expect(clippy::too_many_lines, reason = "the story returns each action's referee finding before its next action")]
fn story_run(seed: u64, w: &mut World, choices: Option<Story>) -> Result<(), String> {
    let mut rng = Rng::new(seed);
    let arrival = Duration::from_millis(rng.between(1, 20));
    w.env.now = w.env.now.saturating_add(arrival);
    w.env.wall = Wall::from_nanos(arrival.as_nanos());
    w.make(Party::Person(1), vec![task(1, &[])]);
    w.referee.check_holding(seed)?;
    w.claim_task(1);
    w.referee.check_holding(seed)?;
    w.make(Party::Task(1), vec![task(2, &[]), task(3, &[2])]);
    w.referee.check_holding(seed)?;
    w.claim_fresh(2);
    w.referee.check_holding(seed)?;
    let reply_to = w.to();
    w.stage(Event::Turn {
        refused: Box::new([]),
        reply_to,
        task: 1,
        attempt: 1,
        turn: 1,
        read: None,
        offered: None,
        outstanding: Box::new([]),
        holding_offers: Box::new([]),
        cumulative: 5,
    });
    w.referee.check_holding(seed)?;
    // Defaults remain eager draws at their original positions: an ordinary
    // seeded replay's random stream and every action stay unchanged.
    if choices.map_or(rng.chance(500), |story| story.turn == TurnState::Committed) {
        w.durable();
        w.referee.check_holding(seed)?;
    }
    w.restart();
    w.referee.check_holding(seed)?;
    let drawn_retry = match rng.below(3) {
        0 => RetryEnd::Refused,
        1 => RetryEnd::Lost,
        2 => RetryEnd::None,
        _ => unreachable!(),
    };
    match choices.map_or(drawn_retry, |story| story.retry) {
        RetryEnd::Refused => {
            w.terminal(2, End::Refused);
            w.referee.check_holding(seed)?;
            w.advance();
            w.referee.check_holding(seed)?;
            w.claim_fresh(2);
            w.referee.check_holding(seed)?;
        }
        RetryEnd::Lost => {
            w.terminal(2, End::Failed(tasks::Class::Lost));
            w.referee.check_holding(seed)?;
            w.advance();
            w.referee.check_holding(seed)?;
            w.claim_fresh(2);
            w.referee.check_holding(seed)?;
        }
        RetryEnd::None => {}
    }
    if choices.map_or(rng.chance(500), |story| story.restart_after_retry == Restart::Restore) {
        w.restart();
        w.referee.check_holding(seed)?;
    }
    if choices.map_or(rng.chance(200), |story| story.child == ChildResult::Failed) {
        w.terminal(2, End::Finished { result: TaskResult::Failure { reason: Box::new([1]) }, cancel_delegates: false });
        w.referee.check_holding(seed)?;
        w.settle(2);
        w.referee.check_holding(seed)?;
        assert!(matches!(w.record(3).phase, tasks::Phase::Held { .. }));
    } else {
        w.terminal_cause(
            2,
            End::Finished {
                result: TaskResult::Report { raised: Box::new([]), words: Box::new([1]) },
                cancel_delegates: false,
            },
            Cause::Priced { cumulative: rng.between(1, 10) },
        );
        w.referee.check_holding(seed)?;
        w.settle(2);
        w.referee.check_holding(seed)?;
        w.claim_fresh(3);
        w.referee.check_holding(seed)?;
        w.finish(3);
        w.referee.check_holding(seed)?;
        w.settle(3);
        w.referee.check_holding(seed)?;
    }
    w.make(Party::Task(1), vec![task(4, &[])]);
    w.referee.check_holding(seed)?;
    w.claim_fresh(4);
    w.referee.check_holding(seed)?;
    w.make(Party::Task(4), vec![task(5, &[])]);
    w.referee.check_holding(seed)?;
    w.claim_fresh(5);
    w.referee.check_holding(seed)?;
    if choices.map_or(rng.chance(500), |story| story.restart_before_close == Restart::Restore) {
        w.restart();
        w.referee.check_holding(seed)?;
    }
    for task in [3, 4] {
        if w.records.contains_key(&Key::Live(task)) {
            w.observe(Seen::Cancelled { task });
            w.referee.check_holding(seed)?;
        }
    }
    w.terminal(
        1,
        End::Finished {
            result: TaskResult::Report { raised: Box::new([]), words: Box::new([1]) },
            cancel_delegates: true,
        },
    );
    w.referee.check_holding(seed)?;
    w.complete_cancel();
    w.referee.check_holding(seed)?;
    w.referee.check_passed(seed)?;
    assert_eq!(w.results.len(), 5);
    assert_eq!(w.live(), 0);
    Ok(())
}

fn live_row(record: &Stored) -> Option<&jig_domain_tasks::TaskRecord> {
    match record {
        Stored::Live(record) => Some(record),
        Stored::Ended(_)
        | Stored::Summary(_)
        | Stored::Retention(_)
        | Stored::Work(_)
        | Stored::LiveCold { .. }
        | Stored::Stub(_)
        | Stored::Ledger(_)
        | Stored::Writer(_)
        | Stored::Pool(_)
        | Stored::PlacedHold(_)
        | Stored::PersonProposal(_)
        | Stored::History(_)
        | Stored::Timeline(_)
        | Stored::Attempt(_)
        | Stored::Hold(_)
        | Stored::Activity(_)
        | Stored::Result(_)
        | Stored::EndedByParty(_)
        | Stored::EndedByProject(_)
        | Stored::EndedWorkByProject(_)
        | Stored::EndedTrackedByProject(_)
        | Stored::EndedDelegate(_)
        | Stored::Delegate(_)
        | Stored::Update(_)
        | Stored::ClosedLedger(_)
        | Stored::DecidedProposal(_) => None,
    }
}
