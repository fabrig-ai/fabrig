//! Scripted agent domain world (smith/docs/design/domain/run.md, section 12).
//! It keeps schedules, pending boundary requests, checkout bytes and observations.
//! It never knows provider grammar or transport bytes. Entry points start a
//! charter, drive the typed fake LLM, inject parent input, and return host
//! terminals. Only public counters are read for final quiescence checks.

mod jobs;
mod trace;

use std::collections::{BTreeMap, BTreeSet, VecDeque, hash_map::DefaultHasher};
use std::hash::{Hash, Hasher};

use skein_fake_checkout::Checkout;
use skein_fake_llm_domain as provider;
use skein_lib::{Duration, ReplyTo, Rng, Time, Token};
use skein_world::domain::{Key, Ledger, Referee, Schedule, Span, Stage, Trace};
use smith_domain::session::llm::Block as SavedBlock;
use smith_domain::{self as agent, Event, Fact, Grant, GrantName, Limits, Request, llm, run, tools};
use smith_tools_world::translate as io;

use crate::backend::{Backend, Typed};

use crate::{
    BUDGET, LIMITS, fixture,
    referee::{Meeting, Seen},
    script::{self, Job},
};

/// Scripted host choice; materialized as a sealed terminal at submission.
/// It is scenario data, not a second protocol or delivery implementation.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[expect(
    clippy::large_enum_variant,
    reason = "scenario choices retain the sealed fixed diagnostic inline and stay Copy"
)]
pub enum HostReply {
    /// Real changed-directory receipt.
    Delivered,
    /// Maximum sealed non-UTF8 receipt, supplied as a successful terminal.
    OpaqueDelivered,
    /// No changed directory.
    Nothing,
    /// Named conflict marker.
    Refused,
    /// Fixed generic failed operation.
    Failed(
        /// Sealed fixed-size reason and diagnostic emitted at the host
        /// Deadline.
        run::DeliveryFailure,
    ),
    /// Moved host context.
    Stale,
}

/// One sealed scripted-host receipt, used only by boundary fixtures.
/// Its opaque text has no domain interpretation; mount zero is writable.
#[must_use]
pub fn delivered() -> run::Delivery {
    run::Delivery::Delivered(
        run::Delivered::new(Box::new([
            run::Receipt::new(0, b"scripted receipt".as_slice().into()).expect("bounded receipt")
        ]))
        .expect("one unique receipt"),
    )
}

impl HostReply {
    fn terminal(self) -> run::Delivery {
        match self {
            Self::Delivered => delivered(),
            Self::OpaqueDelivered => run::Delivery::Delivered(
                run::Delivered::new(Box::new([run::Receipt::new(0, vec![0xff; run::Receipt::CAPACITY].into())
                    .expect("maximum sealed opaque receipt")]))
                .expect("one changed directory"),
            ),
            Self::Nothing => run::Delivery::Nothing(None),
            Self::Refused => run::Delivery::Refused(
                run::DeliveryRefusal::new(
                    Some(run::Marker::new(0, b"src/answer.rs".as_slice().into()).expect("relative marker")),
                    b"conflict markers remain".as_slice().into(),
                )
                .expect("bounded named refusal"),
            ),
            Self::Failed(failure) => run::Delivery::Failed(failure),
            Self::Stale => run::Delivery::Stale,
        }
    }
}

/// Immutable deterministic scenario inputs for the composed agent on a
/// Scripted typed host; terminal choices are sealed only at submission.
#[derive(Clone, Copy, Debug)]
#[expect(clippy::struct_excessive_bools, reason = "the fixture varies independent host, workspace and referee choices")]
pub struct Settings {
    /// Endpoint identity used by this host activation; a resume may choose another.
    pub endpoint: u32,
    /// Usable context window shared by the model declaration and charter.
    pub window: u32,
    /// The fake endpoint's admitted output tokens, independent of the supplied charter.
    pub output: u32,
    /// Host selects supplied history explicitly; false starts fresh even if present.
    pub resume: bool,
    /// Positive idle threshold; independent run wall time never pauses.
    pub waiting: Duration,

    pub host: HostSchedule,
    /// Replay seed for the host, agent and provider, independently derived.
    pub seed: u64,
    /// Script selected by the charter's brief.
    pub job: Job,
    /// Host tool name declared by the fixture charter.
    pub host_tool_name: &'static [u8],
    /// Timeout declared by the opaque host tool, independent of the caller deadline.
    pub host_tool_timeout: Duration,
    pub limits: Limits,
    /// The run's token and wall-time allowance, shared across conversations.
    pub budget: run::Budget,
    pub writable: bool,
    /// Whether the simulated host confined the agent.
    pub host_reach: bool,
    /// The fake provider's latency, failures and ownership limits.
    pub provider: provider::Config,
    /// Latency of host and IO terminals; zero is permitted.
    pub network: Span,
    /// Time spent by the fixture's checks, capped by their request deadline.
    pub check: Span,
    /// The host's reply to each push; refusal feedback remains typed and bounded.
    pub push: HostReply,
    pub cancel_at: Option<Duration>,
    /// A cancel loses to its existing terminal with this chance per mille.
    pub races: u32,
    /// Whether the scripted parent retains drained facts; false drains without a sink.
    pub drain_facts: bool,
    /// Whether the world renders its replay trace, each request and event as text. A world
    /// whose caller never reads [`World::trace`] sets false and pays for none of it.
    pub trace: bool,
}

impl Settings {
    /// A coding charter, ample bounds and a successful typed host, from `seed`.
    #[must_use]
    pub fn calm(seed: u64) -> Settings {
        let provider = smith_session_world::Settings::calm(seed).provider;
        Settings {
            endpoint: 0,
            window: 65_536,
            output: 4096,
            resume: false,
            waiting: Duration::from_secs(30),
            seed,
            job: Job::Coding,
            host_tool_name: b"host_action",
            host_tool_timeout: Duration::from_millis(300),
            limits: LIMITS,
            budget: BUDGET,
            writable: true,
            host_reach: false,
            provider,
            network: Span::millis(1, 20),
            check: Span::millis(100, 500),
            push: HostReply::Delivered,
            host: HostSchedule::Answer,
            cancel_at: None,
            races: 0,
            drain_facts: true,
            trace: true,
        }
    }
}

/// Finite typed host choices; responses settle attempts before recovery.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HostSchedule {
    /// Immediate first recorded answer.
    Answer,
    /// One decided write answer exceeds the receiving cap.
    TooLarge,
    /// Busy, lost committed answer, then replay first recorded answer.
    Replay,
    /// Wait beyond declared deadline, settle withdrawn, then recover.
    Withdraw,
    /// Wait for withdrawal, but replay recorded answer.
    LateAnswer,
    /// Every timed-out withdrawal is known never to have been sent.
    Unsent,
    /// The first timed-out withdrawal is unsent, then the host answers.
    UnsentThenAnswer,
    /// Every timed-out withdrawal settles without revealing an outcome.
    Withdrawn,
}

/// Outside record of a root delivery handed to an opt-in parent bridge.
/// The World retains at most 256 bounded submission records. They expose no private state.
/// The existing flight ledger retains each operation until its terminal.
#[derive(Clone, Debug)]
pub struct DeliverySubmission {
    /// Original parent logical scope, echoed unchanged.
    pub host_run: Token,

    /// Callback right, distinct from the durable name.
    pub owner: Token,

    /// Transcript-derived operation identity.
    pub name: run::CallName,

    /// Whole validated opaque metadata, bounded by root outcome limits.
    pub change: run::outcome::Change,

    /// Operation deadline; withdrawal never consumes this right.
    pub deadline: Time,

    /// Observed root submission clock.
    pub at: Time,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Family {
    Completion,
    Io,
    Read,
    Probe,
    Check,
    Delivery,
}

#[derive(Debug)]
#[expect(
    clippy::large_enum_variant,
    reason = "scheduled copied terminal records retain their fixed diagnostic tails without another allocation"
)]
enum Delivery {
    Message { finish_requested: bool, name: Token, label: Box<[u8]>, text: Box<[u8]> },
    Acknowledge { turn: u32 },
    Terminal { family: Family, owner: Token, event: Event },
    Io { owner: Token, op: tools::Op, deadline: Time },
    Command { owner: Token, process: skein_fake_checkout::Process, head: u32, tail: u32, timed_out: bool },
    Host { relay: run::RelayName, reply: run::HostReply },
    Job { owner: Token },
    Cancel,
    Drain { grace: Option<Duration> },
    PartKept { number: u32 },
    Grant { grant: Grant },
    Input { event: Box<Event> },
}

#[derive(Debug)]
struct Flight {
    key: Option<Key>,
    cancelled: bool,
    completion_message: Option<u32>,
    completion_index: Option<usize>,
}

/// Lower requests observed without inspecting domain state.
#[derive(Clone, Debug)]
pub enum Boundary {
    /// Guide discovery.
    Read { at: run::Place },
    /// Writable check discovery.
    Probe { at: run::Place },
    /// Checked snapshot.
    Check { program: run::Place },
    /// Session filesystem/program operation.
    Io { op: tools::Op },
}

/// One provider admission and terminal, observed outside accounting.
/// A finite turn/conversation/block/retry bound caps this fixture activation; model bytes are
/// copied from the original Complete, never inferred from a Turn.
#[derive(Clone, Debug)]
pub struct CompletionObservation {
    pub owner: Token,

    /// Caller-selected model from Complete.
    pub model: Box<[u8]>,

    /// Grant selected at dispatch, including its generation.
    pub grant: Option<GrantName>,

    pub started: Time,

    /// Terminal clock and typed usage, or failure/cancellation.
    /// Pending is None; failure/cancellation has no invented usage.
    pub terminal: Option<(Time, CompletionTerminal)>,
}

/// Completion terminal class, independent of Session's price calculation.
#[derive(Clone, Copy, Debug)]
pub enum CompletionTerminal {
    /// All four exact accepted provider counters.
    Completed(
        /// Typed usage copied at the terminal.
        llm::Usage,
    ),

    /// Provider failure.
    Failed,

    /// Settled cancellation.
    Cancelled,
}

/// An account notice sent to the host, retained until the outside world drains it.
#[derive(Debug)]
pub enum AccountNotice {
    /// The provider reports the account's allowance spent.
    Limited { account: u32, reset: Option<Duration> },
    /// The provider refuses the account, with its bounded diagnostic.
    Refused { account: u32, code: Box<[u8]>, reason: Box<[u8]> },
}

/// The provider call that submits the next delivery, independent of its fields.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DeliveryCall {
    MidRun,
    Finish,
}

/// The agent on a typed scripted host. [`World::run`]
/// drives every boundary to settlement, then checks its ledgers, referee and facts.
/// The backend owns the typed provider state and queues.
#[derive(Debug)]
pub struct World<B: Backend = Typed> {
    jobs: BTreeMap<Token, jobs::Held>,
    writing_opened: BTreeSet<u32>,
    settings: Settings,
    unauthorized: Vec<(Time, GrantName)>,
    account_notices: Vec<(Time, AccountNotice)>,
    now: Time,
    rng: Rng,
    agent: agent::Domain,
    stage: Stage<Limits, Event, Request>,
    backend: B,
    parent_deliveries: bool,
    parent_host_calls: bool,
    delivery_call: DeliveryCall,
    host_run: Token,
    reply_to: Token,
    delivery_submissions: Vec<DeliverySubmission>,
    schedule: Schedule<Delivery>,
    flights: Ledger<(Family, Token), Flight>,
    disk: Checkout,
    root: Option<u64>,
    boundaries: Vec<(Time, Boundary)>,
    admitted: Option<Token>,
    answer: Option<run::Answer>,
    answer_detail: Box<[u8]>,
    answered: Option<Time>,
    facts_at_answer: usize,
    requests_after_answer: usize,
    checked: Vec<bool>,
    scripted_checks: VecDeque<run::Ran>,
    scripted_hooks: VecDeque<Option<run::Hooks>>,
    check_marker: Option<Vec<u8>>,
    check_results: Vec<(Box<[u8]>, bool)>,
    check_notices: Vec<(Time, bool)>,
    long_notices: Vec<(Time, Option<smith_domain::Operation>, Option<Time>)>,
    check_terminals: Vec<Time>,
    pushes: Vec<run::Delivery>,
    delivery_names: Vec<(run::CallName, Time)>,
    host_history: crate::host_referee::History,
    host_batch: Option<crate::host_referee::Batch>,
    model_calls: Vec<ModelLookup>,
    resumed_host: Option<Box<[u8]>>,
    host_pending: BTreeMap<(u64, u32), Option<Key>>,
    host_decision: Option<run::HostAnswer>,
    host_decisions: u32,
    host_terminals: Vec<(run::RelayName, Time, run::HostReply)>,
    host_withdrawals: Vec<(Time, run::RelayName)>,
    snapshots: BTreeMap<Token, Vec<u8>>,
    landed: Vec<u8>,
    prompts: Vec<provider::api::Query>,
    completions: Vec<CompletionObservation>,
    model_prices: BTreeMap<Box<[u8]>, ModelPrices>,
    main_prices: ModelPrices,
    turns: Vec<agent::Turn>,
    parts: Vec<(Time, u32, u32, agent::session::record::Part)>,
    command_writes: BTreeMap<Vec<u8>, Vec<(Duration, Vec<u8>)>>,
    messages_seen: Vec<(Time, crate::messages_referee::Seen)>,
    turn_metadata: Vec<(u32, Option<Token>, run::Spend)>,
    auto_ack: bool,
    orders: Option<crate::orders::Recorder>,
    held_facts: Option<Vec<Fact>>,
    waiting: Vec<(Time, Option<Token>)>,
    facts: Vec<Fact>,
    agent_facts_not_written: u64,
    trace: Trace,
    referee: Referee<Meeting>,
    terminals: u32,
    pub(crate) fault_runs: Option<crate::faults::Observations>,
}

fn choose_start(
    settings: &Settings,
    transcript: Option<agent::Transcript>,
    answered: Box<[agent::AnsweredCall]>,
    workspace: Option<run::Workspace>,
    selected_charter: Option<run::Charter>,
    selected_start: Option<Event>,
    renewable: bool,
) -> (Event, Token) {
    match selected_start {
        Some(Event::Start(mut start)) => {
            let token = start.reply_to.into_token();
            start.reply_to = ReplyTo::new(token);
            (Event::Start(start), token)
        }
        Some(_) => panic!("the caller supplies a complete Start event"),
        None => (
            Event::Start(smith_domain::Start {
                activation: if settings.resume { 2 } else { 1 },
                workspace,
                transcript,
                answered,
                ..fixture::start(selected_charter.unwrap_or_else(|| charter(settings)), renewable)
            }),
            Token::new(1),
        ),
    }
}

impl<B: Backend> World<B> {
    /// Queue a host's grant before the pending start, which names no new grant.
    pub fn hold_grant(&mut self, account: u32) {
        let start = self.stage.next_event().expect("pending start");
        self.stage.push(Event::Grant {
            grant: Grant {
                renewable: true,
                name: GrantName { account, generation: 1 },
                valid: Duration::from_secs(7200),
            },
        });
        self.stage.push(start);
    }

    /// Schedule an existing host grant independently of an in-flight provider call.
    pub fn grant_at(&mut self, at: Time, grant: Grant) {
        self.schedule.send(at, Delivery::Grant { grant });
    }

    /// Schedule the host's renewal availability independently of grants.
    pub fn renewals_at(&mut self, at: Time, held: bool) {
        self.schedule.send(at, Delivery::Input { event: Box::new(Event::Renewals { held }) });
    }

    /// Install initial grants now, then delay the pending start to the supplied time.
    pub fn start_at(&mut self, at: Time) {
        let Event::Start(mut start) = self.stage.next_event().expect("pending start") else {
            panic!("start is first");
        };
        for grant in core::mem::take(&mut start.grants) {
            self.stage.push(Event::Grant { grant });
        }
        self.schedule.send(at, Delivery::Input { event: Box::new(Event::Start(start)) });
    }

    /// Long operation starts and terminals, in boundary order.
    #[must_use]
    pub fn long_notices(&self) -> &[(Time, Option<smith_domain::Operation>, Option<Time>)] {
        &self.long_notices
    }

    /// Unauthorized notices, retaining their rejected generations.
    #[must_use]
    pub fn unauthorized(&self) -> &[(Time, GrantName)] {
        &self.unauthorized
    }

    /// The root's remaining alarm after its boundary observations.
    #[must_use]
    pub fn next_deadline(&self) -> Option<Time> {
        self.agent.next_deadline()
    }

    /// Start with the seeded checkout and the selected provider face.
    #[must_use]
    pub fn with_backend(
        settings: &Settings,
        transcript: Option<agent::Transcript>,
        answered: Box<[agent::AnsweredCall]>,
        backend: B,
    ) -> Self {
        let mut disk = Checkout::new();
        let root = fixture::seed(&mut disk);
        let workspace = Some(run::Workspace {
            directories: Box::new([run::Directory {
                results: None,
                hooks: None,
                host: Box::from(b"/host".as_slice()),
                name: b"work".as_slice().into(),
                root: Token::new(root),
                writable: settings.writable,
                git: true,
                conflicts: Box::new([]),
            }]),
        });
        Self::with_selected_backend(settings, transcript, answered, workspace, disk, backend, None, None)
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "the scripted world accepts each independent Start and backend fixture"
    )]
    /// Start with caller-owned checkout, history and optional complete Start.
    #[must_use]
    #[expect(
        clippy::too_many_lines,
        reason = "one world initializer binds the fake boundary, its observations and the selected host start"
    )]
    pub fn with_selected_backend(
        settings: &Settings,
        transcript: Option<agent::Transcript>,
        answered: Box<[agent::AnsweredCall]>,
        workspace: Option<run::Workspace>,
        disk: Checkout,
        mut backend: B,
        selected_charter: Option<run::Charter>,
        selected_start: Option<Event>,
    ) -> Self {
        let mut stage = Stage::uncapped(settings.limits);
        let supplied_start = selected_start.is_some();
        let (start, reply_to) = choose_start(
            settings,
            transcript,
            answered,
            workspace,
            selected_charter,
            selected_start,
            backend.renewable(),
        );
        let Event::Start(smith_domain::Start { host_run, charter, workspace, messages, .. }) = &start else {
            unreachable!("the selected event is Start")
        };
        let root = workspace
            .as_ref()
            .and_then(|workspace| workspace.directories.first().map(|directory| directory.root.raw()));
        backend.contract(charter.outcome.clone(), charter.grants.deliver.clone());
        let observed_contract = charter.outcome.clone();
        let delivery = charter.grants.deliver.is_some();
        let checks = !supplied_start
            && matches!(
                settings.job,
                Job::Coding | Job::Delegating | Job::Wandering | Job::MidReport | Job::MidChange | Job::MarkerReport
            );
        let within = charter.budget.time.saturating_add(Duration::from_secs(120));
        let config = configuration(settings.endpoint, settings.window, settings.output);
        let main_prices = ModelPrices::of(&charter.llm);
        let mut model_prices = BTreeMap::new();
        model_prices.insert(charter.llm.model.clone(), main_prices);
        for model in &charter.models {
            model_prices.insert(model.model.clone(), ModelPrices::of(model));
        }
        let messages_seen = opening_observations(charter, messages);
        let host_run = *host_run;
        stage.push(start);
        let mut schedule = Schedule::new();
        if let Some(after) = settings.cancel_at {
            schedule.send(Time::ZERO.saturating_add(after), Delivery::Cancel);
        }
        let mut referee = Referee::new(Meeting::default());
        referee.observe(
            Time::ZERO,
            Seen::Started {
                contract: observed_contract,
                outcome_bytes: settings.limits.run.outcome_bytes,
                checks,
                delivery,
                within,
            },
            &mut Vec::new(),
        );
        World {
            settings: *settings,
            now: Time::ZERO,
            rng: Rng::new(settings.seed ^ 0x0b),
            agent: agent::Domain::new(&settings.limits, config, true, settings.seed ^ 0x17)
                .with_host_reach(settings.host_reach),
            stage,
            backend,
            parent_deliveries: false,
            parent_host_calls: false,
            delivery_call: DeliveryCall::MidRun,
            host_run,
            reply_to,
            delivery_submissions: Vec::new(),
            schedule,
            flights: Ledger::new("agent request"),
            disk,
            root,
            boundaries: Vec::new(),
            admitted: None,
            answer: None,
            answer_detail: Box::new([]),
            answered: None,
            facts_at_answer: 0,
            requests_after_answer: 0,
            checked: Vec::new(),
            scripted_checks: VecDeque::new(),
            scripted_hooks: VecDeque::new(),
            check_marker: None,
            check_results: Vec::new(),
            check_notices: Vec::new(),
            long_notices: Vec::new(),
            check_terminals: Vec::new(),
            pushes: Vec::new(),
            delivery_names: Vec::new(),
            host_history: crate::host_referee::History::with_reply_cap(settings.limits.run.host_reply_bytes),
            host_batch: None,
            model_calls: Vec::new(),
            resumed_host: None,
            host_pending: BTreeMap::new(),
            host_decision: None,
            host_decisions: 0,
            host_terminals: Vec::new(),
            host_withdrawals: Vec::new(),
            snapshots: BTreeMap::new(),
            landed: Vec::new(),
            prompts: Vec::new(),
            completions: Vec::new(),
            model_prices,
            main_prices,
            turns: Vec::new(),
            parts: Vec::new(),
            command_writes: BTreeMap::new(),
            messages_seen,
            turn_metadata: Vec::new(),
            auto_ack: false,
            orders: None,
            held_facts: None,
            waiting: Vec::new(),
            facts: Vec::new(),
            agent_facts_not_written: 0,
            jobs: BTreeMap::new(),
            writing_opened: BTreeSet::new(),
            trace: Trace::default(),
            referee,
            terminals: 0,
            fault_runs: None,
            unauthorized: Vec::new(),
            account_notices: Vec::new(),
        }
    }

    /// Record this host's run and account, and project response records for its fault judge.
    /// Call before the first iteration; judging is once per seed.
    pub fn record_fault_runs(&mut self, run: &str, account: &str) {
        assert!(self.admitted.is_none() && self.fault_runs.is_none());
        self.fault_runs = Some(crate::faults::Observations::new(self.now, run, account));
    }

    /// Judge recorded retries and the host's answer against this seed's ledger.
    /// # Errors
    /// Returns each finding from smith's run-blame table.
    pub fn judge_faults(&mut self, ledger: &mut skein_world::faults::FaultLedger) -> Result<(), String> {
        self.fault_runs.as_mut().expect("run observations enabled").judge(ledger)
    }

    /// Drain account notices; at most 1,024 may wait between drains.
    pub fn take_account_notices(&mut self) -> Vec<(Time, AccountNotice)> {
        core::mem::take(&mut self.account_notices)
    }

    fn account_notice(&mut self, notice: AccountNotice) {
        assert!(self.account_notices.len() < 1024, "drain the bounded account notices");
        self.account_notices.push((self.now, notice));
    }

    /// Read only the selected lower backend's outside observations.
    pub fn backend(&self) -> &B {
        &self.backend
    }

    /// Return the settled provider face for a following process activation.
    pub fn into_backend(self) -> B {
        self.backend
    }

    /// Configure the selected fake backend at a boundary between iterations.
    pub fn backend_mut(&mut self) -> &mut B {
        &mut self.backend
    }

    /// Inject the host wall clock independently of monotonic time.
    pub fn wall_at(&mut self, wall: skein_lib::Wall) {
        self.stage.env.wall = wall;
    }

    /// Route subsequent checked submissions to the outside parent.
    pub fn enable_parent_deliveries(&mut self) {
        self.parent_deliveries = true;
    }

    /// Hands host calls to the caller instead of the fixture's canned host.
    /// Call before driving the world.
    pub fn enable_parent_host_calls(&mut self) {
        self.parent_host_calls = true;
    }

    /// Hand batches of independent host calls to the composing world.
    pub fn enable_parent_host_batches(&mut self) {
        self.enable_parent_host_calls();
        self.host_batch = Some(crate::host_referee::Batch::new(self.settings.limits.run.host_reply_bytes));
    }

    /// The frozen domain at the caller's observation point.
    #[must_use]
    pub fn domain(&self) -> &agent::Domain {
        &self.agent
    }

    /// Host calls awaiting a caller terminal, in submission order. Each record
    /// contains the complete emitted call, including relay, input and deadline.
    #[must_use]
    pub fn pending_host_calls(&self) -> Vec<&crate::host_referee::Submission> {
        self.host_submissions()
            .iter()
            .filter(|call| self.host_pending.get(&(call.relay.owner.raw(), call.relay.attempt)) == Some(&None))
            .collect()
    }

    /// Model lookups waiting on the same parent terminal bridge as host tools.
    #[must_use]
    pub fn pending_model_calls(&self) -> Vec<&ModelLookup> {
        self.model_calls
            .iter()
            .filter(|call| self.host_pending.get(&(call.relay.owner.raw(), call.relay.attempt)) == Some(&None))
            .collect()
    }

    /// The caller's host reply held by the schedule until the next delivery.
    #[must_use]
    pub fn queued_host_reply(&self) -> Option<run::CallName> {
        let call = self.host_submissions().last()?;
        self.host_pending.get(&(call.relay.owner.raw(), call.relay.attempt))?.as_ref()?;
        Some(call.name)
    }

    /// Queues the caller's terminal for a pending host relay. Withdrawal keeps
    /// this right alive; the scheduled terminal settles it in the next drive.
    /// # Errors
    /// Refuses non-bridge worlds, unknown relays and duplicate replies.
    pub fn return_host_reply(&mut self, relay: run::RelayName, reply: run::HostReply) -> Result<(), &'static str> {
        if !self.parent_host_calls {
            return Err("parent host-call bridge is disabled");
        }
        let Some(pending) = self.host_pending.get_mut(&(relay.owner.raw(), relay.attempt)) else {
            return Err("no pending host relay");
        };
        if pending.is_some() {
            return Err("host relay terminal is already queued");
        }
        *pending = Some(self.schedule.send(self.now, Delivery::Host { relay, reply }));
        Ok(())
    }

    /// Fake filesystem state, with no domain-private authority inspection.
    #[must_use]
    pub fn disk(&self) -> &Checkout {
        &self.disk
    }

    /// A parent submission grants access to its current exclusive snapshot.
    /// The host terminal remains owed and is supplied by `return_delivery`.
    pub fn delivery_checkout(&mut self, owner: Token) -> &mut Checkout {
        assert!(
            self.parent_deliveries && self.snapshots.contains_key(&owner),
            "only a pending parent submission exposes its checkout"
        );
        &mut self.disk
    }

    /// Lower boundary observations, in emission order at injected time.
    #[must_use]
    pub fn boundaries(&self) -> &[(Time, Boundary)] {
        &self.boundaries
    }

    /// Root submissions observed by the opt-in parent; default worlds
    /// expose none. Records carry the whole bounded request and no extra right.
    #[must_use]
    pub fn delivery_submissions(&self) -> &[DeliverySubmission] {
        &self.delivery_submissions
    }

    /// Parent supplies one sealed operation terminal for an
    /// observed root submission. It enters the existing shared schedule at now;
    /// Only its delivery consumes the existing flight/snapshot/referee.
    /// Cancellation never substitutes a reply or removes the operation right.
    /// # Errors
    /// Refuses non-bridge worlds, unknown callbacks and already queued terminals
    /// before scheduling any effect. The refused supplied value is dropped.
    pub fn return_delivery(&mut self, owner: Token, push: run::Delivery) -> Result<(), &'static str> {
        if !self.parent_deliveries {
            return Err("parent delivery bridge is disabled");
        }
        let Some(flight) = self.flights.get_mut((Family::Delivery, owner)) else {
            return Err("no parent delivery right");
        };
        if flight.key.is_some() {
            return Err("parent terminal is already queued");
        }
        flight.key = Some(self.schedule.send(
            self.now,
            Delivery::Terminal { family: Family::Delivery, owner, event: Event::Delivered { owner, delivery: push } },
        ));
        Ok(())
    }

    /// Queue a parent cancellation for the admitted original run. Its
    /// Start reply and all lower terminals remain owed through close.
    pub fn cancel_run(&mut self) {
        assert!(self.admitted.is_some(), "parent cancellation follows admission");
        self.schedule.send(self.now, Delivery::Cancel);
    }

    /// The session policy's shortest first backoff, for fault exclusion conditions.
    #[must_use]
    pub fn shortest_backoff(&self) -> Duration {
        let limits = &self.settings.limits.session;
        Duration::from_nanos(limits.backoff_base.min(limits.backoff_max).as_nanos() / 2)
    }

    /// Current injected monotonic clock, for outside chronology controls.
    #[must_use]
    pub const fn now(&self) -> Time {
        self.now
    }

    /// Script a parent input; delivery requires prior Admitted, as the host does.
    pub fn message_at(&mut self, at: Time, name: Token, label: Box<[u8]>, text: Box<[u8]>) {
        self.schedule.send(at, Delivery::Message { finish_requested: false, name, label, text });
    }

    /// Ask the host to finish the current main turn, without cutting its calls.
    pub fn drain_at(&mut self, at: Time) {
        self.drain_with_grace_at(at, None);
    }

    /// Ask for parts before the pending start is admitted.
    pub fn tell_parts(&mut self) {
        let Event::Start(mut start) = self.stage.next_event().expect("pending start") else { panic!("start pending") };
        start.tell_parts = true;
        self.stage.push(Event::Start(start));
    }

    /// Resume the cut turn from the host's durable parts.
    pub fn resume_parts(&mut self, parts: Box<[agent::session::record::Resumed]>, activation: u64) {
        let Event::Start(mut start) = self.stage.next_event().expect("pending start") else { panic!("start pending") };
        start.parts = parts;
        start.activation = activation;
        start.tell_parts = true;
        self.stage.push(Event::Start(start));
    }

    /// Return the settled fake checkout for a later activation.
    pub fn take_checkout(&mut self) -> Checkout {
        assert!(self.answer.is_some(), "only a settled activation releases its tree");
        std::mem::take(&mut self.disk)
    }

    /// Take the checkout at a crash, without draining any in-flight work.
    /// The abandoned activation must not be driven again.
    pub fn take_crashed_checkout(&mut self) -> Checkout {
        std::mem::take(&mut self.disk)
    }

    /// Supply the next check terminals at the typed machine boundary, in request order.
    pub fn script_checks(&mut self, checks: Vec<run::Ran>) {
        self.scripted_checks.extend(checks);
    }

    /// Override hooks discovery in request order. Unscripted probes use the checkout fixture.
    pub fn script_hooks(&mut self, hooks: Vec<Option<run::Hooks>>) {
        self.scripted_hooks.extend(hooks);
    }

    /// A scripted check writes a persistent marker under `SMITH_CHECK_RESULTS`.
    pub fn check_marker(&mut self, name: &[u8]) {
        self.check_marker = Some(name.into());
    }

    /// Results directory and whether the check found the previous marker.
    pub fn check_results(&self) -> &[(Box<[u8]>, bool)] {
        &self.check_results
    }

    /// Set the host's answered calls on the pending activation.
    pub fn resume_answers(&mut self, answered: Box<[agent::AnsweredCall]>) {
        let Event::Start(mut start) = self.stage.next_event().expect("pending start") else { panic!("start pending") };
        start.answered = answered;
        self.stage.push(Event::Start(start));
    }

    /// Grant the saved-turn fixture its unchecked-save tool.
    pub fn grant_save(&mut self) {
        let Event::Start(mut start) = self.stage.next_event().expect("pending start") else { panic!("start pending") };
        start.charter.grants.save = true;
        self.stage.push(Event::Start(start));
    }

    /// Messages carried by a resumed start, before any scheduling.
    pub fn waking_messages(&mut self, messages: Box<[run::Message]>) {
        let Event::Start(mut start) = self.stage.next_event().expect("pending start") else { panic!("start pending") };
        start.messages = messages;
        self.stage.push(Event::Start(start));
    }

    /// Supply the prefix the host kept before the cut answer.
    pub fn resume_history(&mut self, transcript: agent::Transcript) {
        let Event::Start(mut start) = self.stage.next_event().expect("pending start") else { panic!("start pending") };
        start.transcript = Some(transcript);
        self.stage.push(Event::Start(start));
    }

    /// Set one directory's persistent check-results path.
    pub fn results_directory(&mut self, path: &[u8]) {
        let Event::Start(mut start) = self.stage.next_event().expect("pending start") else { panic!("start pending") };
        start.workspace.as_mut().expect("mounted workspace").directories[0].results = Some(path.into());
        self.stage.push(Event::Start(start));
    }

    /// Set the pending start's durable record window.
    pub fn record_window(&mut self, window: agent::Window) {
        let Event::Start(mut start) = self.stage.next_event().expect("pending start") else { panic!("start pending") };
        start.window = window;
        self.stage.push(Event::Start(start));
    }

    /// Supply the host's grace for an answer-boundary drain.
    pub fn drain_with_grace_at(&mut self, at: Time, grace: Option<Duration>) {
        self.schedule.send(at, Delivery::Drain { grace });
    }

    /// A scripted command's bytes written at each elapsed time.
    pub fn command_writes(&mut self, command: &[u8], writes: Vec<(Duration, Vec<u8>)>) {
        self.command_writes.insert(command.to_vec(), writes);
    }

    /// Durable prefix of parts, independently of whole turns.
    pub fn part_kept_at(&mut self, at: Time, number: u32) {
        self.schedule.send(at, Delivery::PartKept { number });
    }

    /// Script durable host acknowledgement of this turn and its prefix.
    pub fn acknowledge_at(&mut self, at: Time, turn: u32) {
        self.schedule.send(at, Delivery::Acknowledge { turn });
    }

    /// Make a host with no transcript commit each turn as soon as it is told.
    pub fn acknowledge_each_turn(&mut self) {
        self.auto_ack = true;
    }

    /// Record root entrance outputs and facts without changing their scheduling.
    pub fn record_entrances(&mut self) {
        self.orders = Some(crate::orders::Recorder::default());
    }

    /// Recorded entrance boundaries in iteration order.
    #[must_use]
    pub fn entrances(&self) -> &[crate::orders::EntranceObservation] {
        self.orders.as_ref().map(|orders| orders.entrances.as_slice()).unwrap_or_default()
    }

    /// Hold the outer sink's writes while continuing to drain root facts normally.
    pub fn hold_fact_writes(&mut self) {
        assert!(self.held_facts.is_none(), "one pending outer fact sink");
        self.held_facts = Some(Vec::new());
    }

    /// Write the held facts to the recorded outer sink in their original order.
    pub fn flush_fact_writes(&mut self) {
        self.facts.extend(self.held_facts.take().expect("outer writes were held"));
    }

    fn record_entrance(&mut self, entrance: crate::orders::Entrance, mark: u32) {
        if let Some(orders) = &mut self.orders {
            orders.entrances.push(crate::orders::EntranceObservation {
                round: orders.round,
                at: self.now,
                entrance,
                ready: self.agent.is_ready(),
                facts: std::mem::take(&mut orders.facts),
                requests: self
                    .stage
                    .out
                    .iter()
                    .skip(usize::try_from(mark).expect("queue index fits"))
                    .filter_map(crate::orders::HandoffRequest::from_request)
                    .collect(),
            });
        }
    }

    /// Runs at most `iterations` deterministic shell rounds. Success means the
    /// one start answered, every boundary settled, and every expectation passed.
    pub fn run(&mut self, iterations: u32) {
        assert!(
            self.drive(iterations),
            "seed {}: world did not settle within {iterations} rounds\n{}",
            self.settings.seed,
            self.trace.lines().join("\n")
        );
    }

    /// Advance up to this many loop rounds, allowing another domain
    /// to translate the emitted boundary records before the next round. Returns
    /// True only after the original root/provider/IO ledgers settle.
    /// An opt-in parent delivery awaiting its external terminal keeps the current
    /// clock and returns control; it never advances a deadline in place of that
    /// Parent. The caller schedules the reply before driving settlement.
    pub fn drive(&mut self, iterations: u32) -> bool {
        self.drive_bounded(iterations, None)
    }

    /// Drive with an outer world's clock horizon, leaving later timers pending.
    pub fn drive_until(&mut self, iterations: u32, until: Time) -> bool {
        assert!(until >= self.now, "the outer clock never moves backward");
        self.drive_bounded(iterations, Some(until))
    }

    fn drive_bounded(&mut self, iterations: u32, until: Option<Time>) -> bool {
        for _ in 0..iterations {
            if let Some(orders) = &mut self.orders {
                orders.round += 1;
            }
            self.stage.tick(self.now);

            while let Some(delivery) = self.schedule.next(self.now) {
                self.deliver(delivery);
            }
            while self.agent.is_ready() {
                let mark = self.stage.out.len();
                agent::resume(&mut self.agent, &self.stage.env, &mut self.stage.out);
                self.gather();
                self.record_entrance(crate::orders::Entrance::Resume, mark);
            }
            while let Some(mut event) = self.stage.next_event() {
                self.log_event(&mut event);
                let entrance = if matches!(&event, Event::Cancel { .. }) {
                    self.messages_seen.push((self.now, crate::messages_referee::Seen::ParentCancelled));
                    crate::orders::Entrance::Cancel
                } else {
                    crate::orders::Entrance::Step
                };
                let mark = self.stage.out.len();
                agent::step(&mut self.agent, &self.stage.env, event, &mut self.stage.out);
                self.gather();
                self.record_entrance(entrance, mark);
            }
            while self.agent.is_due(self.now) {
                let mark = self.stage.out.len();
                agent::fire(&mut self.agent, &self.stage.env, &mut self.stage.out);
                self.gather();
                self.record_entrance(crate::orders::Entrance::Fire, mark);
            }
            while let Some(request) = self.stage.out.pop() {
                if self.settings.trace {
                    self.trace.log(self.now, format_args!("agent -> {:?}", trace::Outgoing(&request)));
                }
                self.request(request);
            }
            let lower_immediate = self.advance_provider();
            self.agent.reclaim();
            self.record_entrance(crate::orders::Entrance::Reclaim, self.stage.out.len());

            if self.referee.is_due(self.now) {
                self.referee.fire(self.now, &mut Vec::new());
            }
            self.referee.assert_holding(self.settings.seed);
            assert!(
                self.trace.lines().len() <= 20_000 && self.schedule.len() <= 256,
                "seed {}: fixture trace and deliveries stay bounded",
                self.settings.seed
            );
            if self.answer.is_some()
                && self.schedule.is_empty()
                && !self.stage.has_events()
                && !self.backend.has_events()
                && !self.agent.is_ready()
                && self.backend.is_settled()
            {
                self.settled();
                return true;
            }
            if self.parent_host_calls && self.host_pending.values().any(Option::is_none) {
                return false;
            }
            let immediate = lower_immediate
                || (self.parent_deliveries
                    && self.flights.keys().any(|key| {
                        key.0 == Family::Delivery && self.flights.get(*key).is_some_and(|flight| flight.key.is_none())
                    }))
                || self.stage.has_events()
                || self.backend.has_events()
                || self.agent.is_ready();
            if !immediate {
                let next = [
                    self.schedule.next_time(),
                    self.agent.next_deadline(),
                    self.backend.next_deadline(),
                    self.referee.next_deadline(),
                ]
                .into_iter()
                .flatten()
                .min()
                .expect("an unsettled world has a next boundary");
                self.now = until.map_or(next, |until| next.min(until));
            }
        }
        false
    }

    fn log_event(&mut self, event: &mut Event) {
        if !self.settings.trace {
            return;
        }
        let saved =
            if let Event::Start(smith_domain::Start { transcript, .. }) = event { transcript.clone() } else { None };
        let mut lengths = Vec::new();
        let mut digest = DefaultHasher::new();
        if let Event::Start(smith_domain::Start { transcript: Some(transcript), .. }) = event {
            for block in
                transcript.turns.iter_mut().flat_map(|turn| &mut turn.messages).flat_map(|message| &mut message.content)
            {
                let payload = match block {
                    SavedBlock::Text { text, .. }
                    | SavedBlock::Refusal { text, .. }
                    | SavedBlock::Opaque { bytes: text }
                    | SavedBlock::ToolCall(smith_domain::session::llm::ToolCall { input: text, .. }) => Some(text),
                    SavedBlock::ToolResult { .. } => None,
                };
                let Some(payload) = payload.filter(|payload| payload.len() > 1024) else { continue };
                (payload.len(), &payload[..512], &payload[payload.len() - 512..]).hash(&mut digest);
                lengths.push(payload.len());
                *payload = Box::new([]);
            }
            transcript.hash(&mut digest);
        }
        if lengths.is_empty() {
            self.trace.log(self.now, format!("agent <- {event:?}"));
        } else {
            self.trace.log(self.now, format!("agent <- {event:?}; large payload lengths {lengths:?}, envelope and first/last 512-byte fingerprint {:016x}", digest.finish()));
        }
        if let Event::Start(smith_domain::Start { transcript, .. }) = event {
            *transcript = saved;
        }
    }

    fn advance_provider(&mut self) -> bool {
        let progress = self.backend.advance(self.now, self.stage.env.wall, self.answer.is_some());
        for query in progress.queries {
            self.record_query(query);
        }
        for (owner, event) in progress.terminals {
            if self.flights.get((Family::Completion, owner)).is_some_and(|flight| !flight.cancelled) {
                if progress.delay_terminals {
                    self.send(Family::Completion, owner, event);
                } else {
                    self.terminal(Family::Completion, owner, event);
                }
            }
        }
        progress.immediate
    }

    fn record_query(&mut self, query: provider::api::Query) {
        self.messages_seen.push((self.now, crate::messages_referee::Seen::Prompt { query: query.clone() }));
        self.prompts.push(query);
    }

    fn observe(&mut self, seen: Seen) {
        self.referee.observe(self.now, seen, &mut Vec::new());
    }

    fn gather(&mut self) {
        while let Some(fact) = self.agent.pop_fact() {
            if let Some(observations) = &mut self.fault_runs {
                observations.fact(&fact);
            }
            if let Some(orders) = &mut self.orders {
                orders.facts.push(fact.clone());
            }
            match &fact {
                Fact::Session { fact } => self.observe(Seen::Jobs { fact: fact.kind.clone() }),
                Fact::Run { .. } => {}
            }
            if self.settings.drain_facts {
                if let Some(held) = &mut self.held_facts {
                    held.push(fact);
                } else {
                    self.facts.push(fact);
                }
            } else {
                self.agent_facts_not_written += 1;
            }
        }
        while self.agent.pop_content().is_some() {}
    }

    #[expect(
        clippy::too_many_lines,
        reason = "one exhaustive fixture routing table keeps each copied request and its terminal ownership together"
    )]
    fn request(&mut self, request: Request) {
        self.requests_after_answer += usize::from(self.answer.is_some());
        match request {
            Request::Part { host_run, number, turn, part } => {
                assert_eq!(host_run, self.host_run);
                assert_eq!(usize::try_from(number).expect("part number"), self.parts.len() + 1);
                assert_eq!(usize::try_from(turn).expect("turn number"), self.turns.len() + 1);
                self.parts.push((self.now, number, turn, part));
                if self.auto_ack {
                    let run = self.admitted.expect("part follows admission");
                    self.stage.push(Event::PartKept { run, number });
                }
            }
            Request::Turn { host_run, number, position, read, spent, opens_window, mut turn, display } => {
                if let Some(mut display) = display {
                    assert!(display.exchange(&mut turn), "whole handoff names the copied assistant block");
                }
                assert_eq!(host_run, self.host_run);
                assert_eq!(usize::try_from(number).expect("bounded output number"), self.turns.len() + 1);
                assert_eq!(position, turn.sequence);
                self.observe(Seen::Turn { number });
                if let Some(batch) = &mut self.host_batch {
                    batch.turn(&turn);
                }
                if let smith_domain::session::record::Kind::Window(opener) = &turn.kind {
                    self.observe(Seen::Window {
                        caching: skein_fake_llm_domain::api::Caching::Scope(opener.affinity.key),
                        messages: turn
                            .messages
                            .iter()
                            .map(|message| skein_fake_llm_domain::api::Message {
                                role: skein_fake_llm_domain::api::Role::User,
                                parts: crate::messages_referee::recorded_parts(&message.content).into(),
                            })
                            .collect(),
                    });
                }
                self.messages_seen.push((
                    self.now,
                    crate::messages_referee::Seen::Turn {
                        number,
                        read,
                        spent,
                        opens_window,
                        turn: Box::new(turn.clone()),
                    },
                ));
                self.turn_metadata.push((number, read, spent));
                self.turns.push(turn);
                if self.auto_ack {
                    let run = self.admitted.expect("turn follows admission");
                    self.stage.push(Event::Acknowledge { run, turn: number });
                }
            }
            Request::Waiting { host_run, read } => {
                assert_eq!(host_run, self.host_run);
                self.messages_seen.push((self.now, crate::messages_referee::Seen::Waiting { read }));
                self.waiting.push((self.now, read));
            }
            Request::Admitted { host_run, run } => {
                assert_eq!(host_run, self.host_run, "the host's admitted identity is echoed");
                assert!(self.admitted.replace(run).is_none(), "a start is admitted at most once");
                self.messages_seen.push((self.now, crate::messages_referee::Seen::Admitted));
            }
            Request::Answer { to, answer, read, detail, .. } => {
                if let Some(observations) = &mut self.fault_runs {
                    observations.ended(self.now, &answer);
                }
                if matches!(&answer, run::Answer::Failed { .. }) {
                    self.observe_host_shutdown();
                }
                assert_eq!(to, ReplyTo::new(self.reply_to), "the host receives its own answer");
                self.observe(Seen::Answered {
                    answer: copy_answer(&answer),
                    pending: self.flights.keys().count() + self.host_pending.len(),
                });
                let (turns, parked) = match &answer {
                    run::Answer::Parked { turns, .. } => (*turns, true),
                    run::Answer::Accepted { turns, .. } | run::Answer::Failed { turns, .. } => (*turns, false),
                    run::Answer::Refused(_) => (0, false),
                };
                let spent = match &answer {
                    run::Answer::Refused(_) => run::Spend::ZERO,
                    run::Answer::Parked { spent, .. }
                    | run::Answer::Accepted { spent, .. }
                    | run::Answer::Failed { spent, .. } => *spent,
                };
                assert!(self.answer.replace(answer).is_none(), "one answer per host start");
                self.answer_detail = detail;
                self.messages_seen
                    .push((self.now, crate::messages_referee::Seen::Answer { turns, parked, spent, read }));
                self.answered = Some(self.now);
                self.facts_at_answer = self.facts.len();
            }
            Request::Long { host_run, operation, until } => {
                self.long_notices.push((self.now, Some(operation), Some(until)));
                assert_eq!(host_run, self.host_run, "long notice echoes the host identity");
                match operation {
                    smith_domain::Operation::Checks => self.check_notices.push((self.now, true)),
                    smith_domain::Operation::Completion
                    | smith_domain::Operation::Command
                    | smith_domain::Operation::Grant => {}
                }
            }
            Request::Background { host_run, .. } | Request::BackgroundEnded { host_run, .. } => {
                assert_eq!(host_run, self.host_run);
            }
            Request::LongDone { host_run } => {
                self.long_notices.push((self.now, None, None));
                assert_eq!(host_run, self.host_run, "ended notice echoes the host identity");
                if self.check_notices.last().is_some_and(|(_, open)| *open) {
                    self.check_notices.push((self.now, false));
                }
            }
            Request::Lower(smith_domain::Lower::Classify { owner, content, tools, served, asker, .. }) => {
                let completion = crate::translate::classify(content, tools, &served, asker);
                if let Some(completion) = &completion {
                    for block in &completion.content {
                        if let llm::Said::ToolCall { id, call: llm::Decoded::Served { ask }, .. } = block {
                            match ask {
                                run::Ask::Host { .. } => self.resumed_host = Some(id.clone()),
                                run::Ask::Deliver { .. } => self.delivery_call = DeliveryCall::MidRun,
                                run::Ask::Finish { .. } => self.delivery_call = DeliveryCall::Finish,
                                run::Ask::Save | run::Ask::Wait | run::Ask::SubAgent { .. } => {}
                            }
                        }
                    }
                }
                self.stage.push(Event::Below(agent::Below::Classified { owner, completion }));
            }
            request @ Request::Lower(smith_domain::Lower::Complete { .. }) => {
                let Request::Lower(smith_domain::Lower::Complete { owner, ref prompt, grant, .. }) = request else {
                    unreachable!("completion")
                };
                if let Some(observations) = &mut self.fault_runs {
                    let name = observations.request(self.now, owner, prompt);
                    self.backend.name_call(owner, &name);
                }
                if prompt.asker == llm::Asker::Child
                    && (prompt.tools.modify || prompt.tools.shell)
                    && self.writing_opened.insert(prompt.affinity.thread)
                {
                    self.observe(Seen::WritingChild);
                }
                if let Some(saved_id) = self.resumed_host.take()
                    && !self.host_history.submissions().is_empty()
                {
                    for (message, value) in prompt.messages.iter().enumerate() {
                        for (position, block) in value.content.iter().enumerate() {
                            if let llm::Block::ToolCall { id, name, input, .. } = block
                                && *id == saved_id
                            {
                                self.host_history
                                    .called(
                                        u32::try_from(message).expect("bounded"),
                                        u32::try_from(position).expect("bounded"),
                                        id.clone(),
                                        name.clone(),
                                        input.clone(),
                                    )
                                    .expect("resumed host call");
                            }
                        }
                    }
                }
                if let Some(batch) = &mut self.host_batch {
                    batch.prompt(prompt);
                } else {
                    self.host_history.prompt(prompt).expect("exact feedback for observed provider host call");
                }
                self.observe(Seen::Completing { owner });
                let starts = u64::from(self.settings.limits.run.budget.turns)
                    .checked_add(u64::from(self.settings.limits.run.conversations))
                    .expect("fixture concurrent turns")
                    .checked_mul(u64::from(self.settings.limits.session.completion_blocks) + 1)
                    .expect("fixture child openings across all delegate batches")
                    .checked_add(1)
                    .expect("fixture initial main completion")
                    .checked_mul(u64::from(self.settings.limits.session.retries) + 1)
                    .expect("fixture retry attempts");
                assert!(
                    skein_lib::len_u64(self.completions.len()) < starts,
                    "bounded provider chronology from receiving turn/concurrency/retry limits"
                );
                let completion_index = self.completions.len();
                self.completions.push(CompletionObservation {
                    owner,
                    model: prompt.model.clone(),
                    grant,
                    started: self.now,
                    terminal: None,
                });
                let completion_message = u32::try_from(prompt.messages.len()).expect("bounded prompt message count");
                self.flights.open(
                    (Family::Completion, owner),
                    Flight {
                        key: None,
                        cancelled: false,
                        completion_message: Some(completion_message),
                        completion_index: Some(completion_index),
                    },
                );
                let queries = self.backend.start(request, self.now, self.stage.env.wall);
                for query in queries {
                    self.observe(Seen::Prompt { owner, query: query.clone() });
                    self.record_query(query);
                }
            }
            Request::Lower(smith_domain::Lower::Cancel { owner }) => {
                if !self.backend.cancel(owner, self.now, self.stage.env.wall) {
                    self.cancel(Family::Completion, owner, Event::Below(smith_domain::Below::Cancelled { owner }));
                }
            }
            Request::Lower(smith_domain::Lower::Io { owner, op, deadline }) => {
                if self.start_job(owner, &op, deadline) {
                    return;
                }
                self.boundaries.push((self.now, Boundary::Io { op: op.clone() }));
                self.flights.open(
                    (Family::Io, owner),
                    Flight { key: None, cancelled: false, completion_message: None, completion_index: None },
                );
                let delivery = match op {
                    tools::Op::Spawn { cwd, command, head, tail, after: _ } => {
                        match io::spawn(&self.disk, &cwd, &command, &[], (head, tail)) {
                            Ok(started) => {
                                let duration = Duration::from_nanos(
                                    u64::try_from(started.process.program.duration.as_nanos())
                                        .expect("fixture command duration fits"),
                                );
                                let complete = self.now.saturating_add(duration);
                                let key = self.schedule.send(
                                    complete.min(deadline),
                                    Delivery::Command {
                                        owner,
                                        process: started.process,
                                        head,
                                        tail,
                                        timed_out: complete > deadline,
                                    },
                                );
                                self.flights.get_mut((Family::Io, owner)).expect("the command is pending").key =
                                    Some(key);
                                return;
                            }
                            Err(done) => Delivery::Terminal {
                                family: Family::Io,
                                owner,
                                event: Event::Below(smith_domain::Below::Done { owner, done }),
                            },
                        }
                    }
                    op @ (tools::Op::Load { .. }
                    | tools::Op::List { .. }
                    | tools::Op::Remove { .. }
                    | tools::Op::Store { .. }
                    | tools::Op::Search { .. }) => Delivery::Io { owner, op, deadline },
                };
                self.schedule_flight(Family::Io, owner, delivery);
            }
            Request::Lower(smith_domain::Lower::Job { owner, act }) => self.job_act(owner, act),
            Request::Lower(smith_domain::Lower::CancelIo { owner }) => {
                if self.cancel_job(owner) {
                    return;
                }
                self.cancel(
                    Family::Io,
                    owner,
                    Event::Below(smith_domain::Below::Done { owner, done: tools::Done::Cancelled }),
                );
            }
            Request::Lower(smith_domain::Lower::Read { owner, at, max, deadline }) => {
                self.boundaries.push((self.now, Boundary::Read { at: at.clone() }));
                let complete = self.now.saturating_add(self.settings.network.draw(&mut self.rng));
                let read = if complete > deadline {
                    run::Read::Failed
                } else {
                    match self.disk.load(at.root.raw(), &at.path, u64::from(max)) {
                        Ok((text, _)) => run::Read::Text { text: text.into(), whole: true },
                        Err(_) => run::Read::Missing,
                    }
                };
                let key = self.schedule.send(
                    complete.min(deadline),
                    Delivery::Terminal {
                        family: Family::Read,
                        owner,
                        event: Event::Below(smith_domain::Below::Read { owner, read }),
                    },
                );
                self.flights.open(
                    (Family::Read, owner),
                    Flight { key: Some(key), cancelled: false, completion_message: None, completion_index: None },
                );
            }
            Request::Lower(smith_domain::Lower::ProbeHooks { owner, at, deadline }) => {
                let complete = self.now.saturating_add(self.settings.network.draw(&mut self.rng));
                let hooks = if complete <= deadline {
                    self.scripted_hooks.pop_front().unwrap_or_else(|| fixture::hooks(&self.disk, &at))
                } else {
                    Some(run::Hooks::UNREADABLE)
                };
                self.boundaries.push((self.now, Boundary::Probe { at }));
                let key = self.schedule.send(
                    complete.min(deadline),
                    Delivery::Terminal {
                        family: Family::Probe,
                        owner,
                        event: Event::Below(smith_domain::Below::HooksProbed { owner, hooks }),
                    },
                );
                self.flights.open(
                    (Family::Probe, owner),
                    Flight { key: Some(key), cancelled: false, completion_message: None, completion_index: None },
                );
            }
            Request::Lower(smith_domain::Lower::Check { owner, program, results, bound, cap, tail }) => {
                if let Some(marker) = &self.check_marker {
                    let results = results.expect("scripted check requires its results directory");
                    let path = results.strip_prefix(b"/").unwrap_or(&results);
                    let root = self.disk.root(path);
                    let present = self.disk.load(root, marker, 4096).is_ok();
                    let mut file = path.to_vec();
                    file.push(b'/');
                    file.extend_from_slice(marker);
                    self.disk.write(&file, b"passed earlier check step");
                    self.check_results.push((results, present));
                }
                let deadline = self.now.saturating_add(bound).min(cap);
                self.boundaries.push((self.now, Boundary::Check { program: program.clone() }));
                self.observe(Seen::Checking { owner, tree: self.code() });
                let complete = self.now.saturating_add(self.settings.check.draw(&mut self.rng));
                let ran = self.scripted_checks.pop_front().unwrap_or_else(|| {
                    assert!(
                        matches!(program.path.as_ref(), b".temper/hooks/deliver" | b".temper/hooks/finish"),
                        "the host explicitly selected its Temper fixture hooks"
                    );
                    let (passed, output) = fixture::check(&self.disk, program.root.raw());
                    let exit = if complete > deadline {
                        run::Exit::TimedOut
                    } else {
                        run::Exit::Code { code: u8::from(!passed) }
                    };
                    let cut = output.len().saturating_sub(usize::try_from(tail).expect("fixture output bound fits"));
                    run::Ran {
                        exit,
                        said_not_judged: false,
                        output: output[cut..].into(),
                        cut: skein_lib::len_u64(cut),
                    }
                });
                let ended = if ran.exit == run::Exit::TimedOut { deadline } else { complete.min(deadline) };
                let key = self.schedule.send(
                    ended,
                    Delivery::Terminal {
                        family: Family::Check,
                        owner,
                        event: Event::Below(smith_domain::Below::Checked { owner, ran }),
                    },
                );
                self.flights.open(
                    (Family::Check, owner),
                    Flight { key: Some(key), cancelled: false, completion_message: None, completion_index: None },
                );
            }
            Request::Lower(smith_domain::Lower::Abort { owner }) => {
                self.cancel(Family::Check, owner, Event::Below(smith_domain::Below::Aborted { owner }));
            }
            Request::Save { host_run, owner, name, deadline } => {
                assert_eq!(host_run, self.host_run);
                assert!(self.now < deadline);
                self.delivery_names.push((name, self.now));
                let tree = self.code();
                self.observe(Seen::Pushing { owner, name, tree: tree.clone(), finishing: false, checked: false });
                self.snapshots.insert(owner, tree);
                self.flights.open(
                    (Family::Delivery, owner),
                    Flight { key: None, cancelled: false, completion_message: None, completion_index: None },
                );
                self.send(Family::Delivery, owner, Event::Delivered { owner, delivery: self.settings.push.terminal() });
            }
            Request::Deliver { host_run, owner, change, name, deadline } => {
                // The fixture host takes title/body for change deliveries and
                // an opaque ticket for its report-only delivery policy.
                let required: &[&[u8]] = if change.fields.iter().any(|field| field.name.as_ref() == b"ticket") {
                    &[b"ticket"]
                } else {
                    &[b"title", b"body"]
                };
                for &name in required {
                    let value = change
                        .fields
                        .iter()
                        .find(|field| &*field.name == name)
                        .expect("the scripted host requires this field");
                    assert!(!value.value.is_empty(), "the host receives the metadata its own contract required");
                }
                assert_eq!(host_run, self.host_run, "the push names the scripted host's request");
                self.delivery_names.push((name, self.now));
                // The parent owns the full checkout and its evidence. A parent workspace
                // need not contain the standalone referee's example file.
                let tree = if self.parent_deliveries {
                    self.root
                        .and_then(|root| self.disk.load(root, fixture::CODE, u64::MAX).ok())
                        .map_or_else(Vec::new, |(bytes, _)| bytes)
                } else {
                    self.code()
                };
                let finishing = self.delivery_call == DeliveryCall::Finish;
                self.observe(Seen::Pushing { owner, name, tree: tree.clone(), finishing, checked: true });
                self.snapshots.insert(owner, tree);
                self.flights.open(
                    (Family::Delivery, owner),
                    Flight { key: None, cancelled: false, completion_message: None, completion_index: None },
                );
                if self.parent_deliveries {
                    assert!(self.delivery_submissions.len() < 256, "finite parent delivery story ceiling");
                    self.delivery_submissions.push(DeliverySubmission {
                        host_run,
                        owner,
                        name,
                        change,
                        deadline,
                        at: self.now,
                    });
                    return;
                }
                let after = self.settings.network.draw(&mut self.rng);
                let complete = self.now.saturating_add(after);
                let push = if complete > deadline {
                    run::Delivery::Failed(run::DeliveryFailure::new(0, run::DeliveryReason::TimedOut))
                } else if self.settings.job == Job::MarkerReport
                    && self
                        .disk
                        .load(self.root.expect("marker scenario has a workspace"), b"conflict.txt", u64::MAX)
                        .is_ok_and(|(bytes, _)| skein_lib::bytes::find(&bytes, b"<<<<<<<").is_some())
                {
                    run::Delivery::Refused(
                        run::DeliveryRefusal::new(
                            Some(
                                run::Marker::new(0, b"conflict.txt".as_slice().into()).expect("relative fixture path"),
                            ),
                            b"conflict markers remain".as_slice().into(),
                        )
                        .expect("bounded feedback"),
                    )
                } else {
                    self.settings.push.terminal()
                };
                let key = self.schedule.send(
                    complete.min(deadline),
                    Delivery::Terminal {
                        family: Family::Delivery,
                        owner,
                        event: Event::Delivered { owner, delivery: push },
                    },
                );
                self.flights.get_mut((Family::Delivery, owner)).expect("submitted delivery").key = Some(key);
            }
            Request::HostCall { host_run, relay, name, ask: run::HostAsk::Model { model }, deadline } => {
                assert_eq!(host_run, self.host_run, "lookup keeps its logical run scope");
                assert!(self.now < deadline);
                assert!(self.parent_host_calls, "model story must supply its own host decision");
                self.model_calls.push(ModelLookup { relay, name, model, at: self.now, deadline });
                assert!(self.host_pending.insert((relay.owner.raw(), relay.attempt), None).is_none());
            }
            Request::HostCall { host_run, relay, name, ask: run::HostAsk::Tool { tool, effect, input }, deadline } => {
                assert_eq!(host_run, self.host_run, "the host call keeps the caller's logical run scope");
                let submission = crate::host_referee::Submission {
                    host_run,
                    relay,
                    name,
                    tool,
                    effect,
                    input,
                    at: self.now,
                    deadline,
                };
                if let Some(batch) = &mut self.host_batch {
                    batch.submit(submission);
                } else {
                    self.host_history.submit(submission).expect("valid recovery history");
                }
                if self.parent_host_calls {
                    assert!(self.host_pending.insert((relay.owner.raw(), relay.attempt), None).is_none());
                    return;
                }
                let answer = match self.settings.host {
                    HostSchedule::TooLarge => {
                        run::HostAnswer::new(vec![b'x'; 128].into(), false).expect("bounded oversized host text")
                    }
                    HostSchedule::Answer
                    | HostSchedule::Replay
                    | HostSchedule::Withdraw
                    | HostSchedule::LateAnswer
                    | HostSchedule::Unsent
                    | HostSchedule::UnsentThenAnswer
                    | HostSchedule::Withdrawn => {
                        run::HostAnswer::new(b"opaque host answer: first decision".as_slice().into(), false)
                            .expect("bounded host text")
                    }
                };
                let reply = match self.settings.host {
                    HostSchedule::Answer | HostSchedule::LateAnswer | HostSchedule::TooLarge => {
                        run::HostReply::Answered(answer)
                    }
                    HostSchedule::Replay => match relay.attempt {
                        1 => run::HostReply::Busy,
                        2 => run::HostReply::Unanswered(run::Unanswered::Lost),
                        _ => run::HostReply::Answered(answer),
                    },
                    HostSchedule::Unsent => run::HostReply::Unsent,
                    HostSchedule::UnsentThenAnswer => {
                        if relay.attempt == 1 {
                            run::HostReply::Unsent
                        } else {
                            run::HostReply::Answered(answer)
                        }
                    }
                    HostSchedule::Withdrawn => run::HostReply::Withdrawn,
                    HostSchedule::Withdraw => {
                        if relay.attempt == 1 {
                            run::HostReply::Unanswered(run::Unanswered::Withdrawn)
                        } else {
                            run::HostReply::Answered(answer)
                        }
                    }
                };
                let reply = match reply {
                    run::HostReply::Answered(answer) => {
                        let recorded = self.record_host(answer);
                        run::HostReply::Answered(recorded)
                    }
                    run::HostReply::Unanswered(run::Unanswered::Lost) => {
                        self.record_host(
                            run::HostAnswer::new(b"opaque host answer: first decision".as_slice().into(), false)
                                .expect("bounded first record"),
                        );
                        run::HostReply::Unanswered(run::Unanswered::Lost)
                    }
                    run::HostReply::Busy => run::HostReply::Busy,
                    run::HostReply::Model(_) => unreachable!("canned replies answer host tools only"),
                    run::HostReply::Withdrawn => run::HostReply::Withdrawn,
                    run::HostReply::Unsent => run::HostReply::Unsent,
                    run::HostReply::TooLarge => run::HostReply::TooLarge,
                    run::HostReply::Unanswered(run::Unanswered::Withdrawn) => {
                        run::HostReply::Unanswered(run::Unanswered::Withdrawn)
                    }
                };
                let at = if matches!(self.settings.host, HostSchedule::Unsent | HostSchedule::Withdrawn)
                    || (matches!(
                        self.settings.host,
                        HostSchedule::LateAnswer | HostSchedule::Withdraw | HostSchedule::UnsentThenAnswer
                    ) && relay.attempt == 1)
                {
                    deadline.saturating_add(Duration::from_millis(20))
                } else {
                    self.now.saturating_add(self.settings.network.draw(&mut self.rng))
                };
                let key = self.schedule.send(at, Delivery::Host { relay, reply });
                assert!(self.host_pending.insert((relay.owner.raw(), relay.attempt), Some(key)).is_none());
            }
            Request::WithdrawHost { relay } => {
                self.host_withdrawals.push((self.now, relay));
                if !self.model_calls.iter().any(|call| call.relay == relay) {
                    if let Some(batch) = &self.host_batch {
                        batch.withdraw(relay);
                    } else {
                        self.host_history.withdraw(relay).expect("withdraw retains terminal");
                    }
                }
                assert!(self.host_pending.contains_key(&(relay.owner.raw(), relay.attempt)));
            }
            Request::Unauthorized { grant } => self.unauthorized.push((self.now, grant)),
            Request::Limited { account, reset } => self.account_notice(AccountNotice::Limited { account, reset }),
            Request::Refused { account, code, reason } => {
                self.account_notice(AccountNotice::Refused { account, code, reason });
            }
            Request::MessageRefused { .. }
            | Request::Usage { .. }
            | Request::Lower(smith_domain::Lower::Yield { .. } | smith_domain::Lower::Close { .. }) => {}
        }
    }

    fn record_host(&mut self, answer: run::HostAnswer) -> run::HostAnswer {
        if let Some(recorded) = &self.host_decision {
            return recorded.clone();
        }
        self.host_decisions = self.host_decisions.checked_add(1).expect("one immutable host decision");
        self.host_decision = Some(answer.clone());
        answer
    }

    fn send(&mut self, family: Family, owner: Token, event: Event) {
        self.schedule_flight(family, owner, Delivery::Terminal { family, owner, event });
    }

    fn schedule_flight(&mut self, family: Family, owner: Token, delivery: Delivery) {
        let at = self.now.saturating_add(self.settings.network.draw(&mut self.rng));
        let key = self.schedule.send(at, delivery);
        self.flights.get_mut((family, owner)).expect("the terminal is for a pending request").key = Some(key);
    }

    fn cancel(&mut self, family: Family, owner: Token, event: Event) {
        let Some(flight) = self.flights.get((family, owner)) else { return };
        if flight.cancelled {
            return;
        }
        if (flight.key.is_some() || family == Family::Completion) && self.rng.chance(self.settings.races) {
            return;
        }
        if let Some(key) = flight.key {
            self.schedule.withdraw(key).expect("a pending terminal can be withdrawn");
        }
        self.flights.get_mut((family, owner)).expect("the cancellation owns the pending request").cancelled = true;
        self.send(family, owner, event);
    }

    fn deliver(&mut self, delivery: Delivery) {
        match delivery {
            Delivery::Input { event } => self.stage.push(*event),
            Delivery::Grant { grant } => self.stage.push(Event::Grant { grant }),
            Delivery::Message { finish_requested, name, label, text } => {
                let mut rendered = label.to_vec();
                rendered.extend_from_slice(b": ");
                rendered.extend_from_slice(&text);
                self.messages_seen
                    .push((self.now, crate::messages_referee::Seen::Input { name, text: rendered.into_boxed_slice() }));
                let run = self.admitted.expect("parent sends only after admission");
                self.stage.push(Event::Message { finish_requested, label, run, name, text });
            }
            Delivery::Acknowledge { turn } => {
                let run = self.admitted.expect("parent acknowledges only an admitted run");
                self.stage.push(Event::Acknowledge { run, turn });
            }
            Delivery::Host { relay, reply } => {
                self.host_terminals.push((relay, self.now, reply.clone()));
                if let Some(call) = self.model_calls.iter().find(|call| call.relay == relay) {
                    if let run::HostReply::Model(run::ModelReply::Llm(llm)) = &reply
                        && llm.model == call.model
                    {
                        self.model_prices.insert(llm.model.clone(), ModelPrices::of(llm));
                    }
                } else if let Some(batch) = &mut self.host_batch {
                    batch.terminal(self.now, relay, &reply);
                } else {
                    self.host_history.terminal(self.now, relay, &reply).expect("one host terminal");
                }
                self.host_pending.remove(&(relay.owner.raw(), relay.attempt)).expect("host relay pending");
                self.stage.push(Event::HostReturned { relay, reply });
                self.terminals += 1;
            }
            Delivery::PartKept { number } => {
                let run = self.admitted.expect("part follows admission");
                self.stage.push(Event::PartKept { run, number });
            }
            Delivery::Drain { grace } => {
                if let Some(run) = self.admitted {
                    self.stage.push(Event::Drain { run, grace });
                }
            }
            Delivery::Cancel => {
                if let Some(run) = self.admitted {
                    self.observe_host_shutdown();
                    self.stage.push(Event::Cancel { run });
                }
            }
            Delivery::Terminal { family, owner, event } => self.terminal(family, owner, event),
            Delivery::Io { owner, op, deadline } => {
                let done = if self.now > deadline { tools::Done::TimedOut } else { io::perform(&mut self.disk, op) };
                self.terminal(Family::Io, owner, Event::Below(smith_domain::Below::Done { owner, done }));
            }
            Delivery::Command { owner, process, head, tail, timed_out } => {
                if !timed_out {
                    io::finish(&mut self.disk, &process);
                }
                let exit = if timed_out { None } else { Some(process.program.exit) };
                let done = io::exited(exit, &process.program.output, head, tail);
                self.terminal(Family::Io, owner, Event::Below(smith_domain::Below::Done { owner, done }));
            }
            Delivery::Job { owner } => self.job_tick(owner),
        }
    }

    fn observe_host_call(&mut self, completion: &llm::Completion, message: Option<u32>) {
        for (position, part) in completion.content.iter().enumerate() {
            match part {
                llm::Said::ToolCall {
                    id,
                    name,
                    input,
                    call: llm::Decoded::Served { ask: run::Ask::Host { .. } },
                    ..
                } if completion.stop == llm::Stop::ToolUse => {
                    let message = message.expect("completion flight retains its prompt origin");
                    let position = u32::try_from(position).expect("bounded completion block position");
                    if let Some(batch) = &mut self.host_batch {
                        batch.called(message, position, id.clone(), name.clone(), input.clone());
                    } else {
                        self.host_history
                            .called(message, position, id.clone(), name.clone(), input.clone())
                            .expect("observed single executable provider host operation");
                    }
                }
                llm::Said::Text { .. }
                | llm::Said::Refusal { .. }
                | llm::Said::Opaque { .. }
                | llm::Said::ToolCall { .. } => {}
            }
        }
    }

    /// Observe the original owner's terminal before forwarding its event.
    /// Usage is the exact typed callback value. No event or completion body is cloned.
    fn observe_completion_terminal(&mut self, index: usize, event: &Event) {
        let outcome = match event {
            Event::Below(smith_domain::Below::Completed { completion, .. }) => {
                for said in &completion.content {
                    if let llm::Said::ToolCall { call: llm::Decoded::Served { ask }, .. } = said {
                        match ask {
                            run::Ask::Finish { .. } => self.delivery_call = DeliveryCall::Finish,
                            run::Ask::Deliver { .. } => self.delivery_call = DeliveryCall::MidRun,
                            run::Ask::Save | run::Ask::Host { .. } | run::Ask::SubAgent { .. } | run::Ask::Wait => {}
                        }
                    }
                }
                let usage = completion.usage;
                CompletionTerminal::Completed(usage)
            }
            Event::Below(smith_domain::Below::Failed { .. }) => CompletionTerminal::Failed,
            Event::Below(smith_domain::Below::Cancelled { .. }) => CompletionTerminal::Cancelled,
            Event::HostReturned { .. }
            | Event::Start(_)
            | Event::Message { .. }
            | Event::PartKept { .. }
            | Event::Acknowledge { .. }
            | Event::Renewals { .. }
            | Event::Grant { .. }
            | Event::Cancel { .. }
            | Event::Drain { .. }
            | Event::Disconnected { .. }
            | Event::Delivered { .. }
            | Event::Below(
                smith_domain::Below::Usage { .. }
                | smith_domain::Below::BuiltinResult { .. }
                | smith_domain::Below::JobEnded { .. }
                | smith_domain::Below::ProgramBackgroundEnded { .. }
                | smith_domain::Below::Classified { .. }
                | smith_domain::Below::ReadVersion { .. }
                | smith_domain::Below::Done { .. }
                | smith_domain::Below::Read { .. }
                | smith_domain::Below::HooksProbed { .. }
                | smith_domain::Below::Checked { .. }
                | smith_domain::Below::Aborted { .. },
            ) => {
                panic!("completion flight receives only provider terminals")
            }
        };
        assert!(self.completions[index].terminal.replace((self.now, outcome)).is_none());
    }

    #[expect(
        clippy::too_many_lines,
        reason = "one terminal feeds the boundary and message observations before delivery"
    )]
    fn terminal(&mut self, family: Family, owner: Token, event: Event) {
        if family == Family::Completion
            && let Some(observations) = &mut self.fault_runs
        {
            observations.terminal(&event);
        }
        let flight = self.flights.end((family, owner));
        self.terminals += 1;
        if let Some(index) = flight.completion_index {
            self.observe_completion_terminal(index, &event);
        }
        match &event {
            Event::Below(smith_domain::Below::Completed { completion, .. }) => {
                self.observe_host_call(completion, flight.completion_message);
                let index = flight.completion_index.expect("completion observation");
                let prices = self.model_prices.get(&self.completions[index].model).copied().unwrap_or(self.main_prices);
                let usage = completion.usage;
                let units = observed_price(prices.for_speed(&completion.served), usage).unwrap_or(0);
                self.observe(Seen::Completed {
                    owner,
                    spent: run::Spend {
                        units,
                        turns: 1,
                        input: completion.usage.input_tokens,
                        output: completion.usage.output_tokens,
                        cache_read: completion.usage.cache_read_tokens,
                        cache_write: completion.usage.cache_write_tokens,
                        reasoning: completion.usage.reasoning_tokens,
                    },
                });
            }
            Event::Below(smith_domain::Below::Failed { .. } | smith_domain::Below::Cancelled { .. }) => {
                self.observe(Seen::CompletionEnded { owner });
            }
            Event::Below(smith_domain::Below::Checked { ran, .. }) => {
                self.checked.push(ran.exit == (run::Exit::Code { code: 0 }));
                self.check_terminals.push(self.now);
                self.observe(Seen::Checked { owner, exit: Some(ran.exit) });
            }
            Event::Delivered { delivery: push, .. } => {
                self.pushes.push(push.clone());
                let tree = self.snapshots.remove(&owner).expect("a push snapshots its checkout");
                let landed = if matches!(push, run::Delivery::Delivered(_)) { tree } else { Vec::new() };
                if !landed.is_empty() {
                    self.landed.clone_from(&landed);
                }
                self.observe(Seen::Delivered { owner, push: push.clone(), tree: landed });
            }
            Event::Below(smith_domain::Below::Aborted { .. }) => {
                self.check_terminals.push(self.now);
                self.observe(Seen::Checked { owner, exit: None });
            }
            Event::HostReturned { .. }
            | Event::Message { .. }
            | Event::PartKept { .. }
            | Event::Acknowledge { .. }
            | Event::Start(_)
            | Event::Renewals { .. }
            | Event::Grant { .. }
            | Event::Cancel { .. }
            | Event::Drain { .. }
            | Event::Disconnected { .. }
            | Event::Below(
                smith_domain::Below::Usage { .. }
                | smith_domain::Below::BuiltinResult { .. }
                | smith_domain::Below::JobEnded { .. }
                | smith_domain::Below::ProgramBackgroundEnded { .. }
                | smith_domain::Below::Classified { .. }
                | smith_domain::Below::ReadVersion { .. }
                | smith_domain::Below::Done { .. }
                | smith_domain::Below::Read { .. }
                | smith_domain::Below::HooksProbed { .. },
            ) => {}
        }
        match &event {
            Event::Below(smith_domain::Below::Completed { completion, .. }) => self.messages_seen.push((
                self.now,
                crate::messages_referee::Seen::Completed {
                    parts: crate::messages_referee::completion_parts(&completion.content),
                },
            )),
            Event::Below(smith_domain::Below::Failed { .. } | smith_domain::Below::Cancelled { .. }) => {
                self.messages_seen.push((self.now, crate::messages_referee::Seen::CompletionEnded));
            }
            Event::Cancel { .. }
            | Event::Drain { .. }
            | Event::Disconnected { .. }
            | Event::Start(_)
            | Event::Message { .. }
            | Event::PartKept { .. }
            | Event::Acknowledge { .. }
            | Event::Renewals { .. }
            | Event::Grant { .. }
            | Event::HostReturned { .. }
            | Event::Delivered { .. }
            | Event::Below(
                smith_domain::Below::Usage { .. }
                | smith_domain::Below::BuiltinResult { .. }
                | smith_domain::Below::JobEnded { .. }
                | smith_domain::Below::ProgramBackgroundEnded { .. }
                | smith_domain::Below::Classified { .. }
                | smith_domain::Below::ReadVersion { .. }
                | smith_domain::Below::Read { .. }
                | smith_domain::Below::HooksProbed { .. }
                | smith_domain::Below::Checked { .. }
                | smith_domain::Below::Aborted { .. }
                | smith_domain::Below::Done { .. },
            ) => {}
        }
        self.stage.push(event);
    }

    fn observe_host_shutdown(&mut self) {
        self.host_history.shutdown(self.now);
        if let Some(batch) = &mut self.host_batch {
            batch.shutdown(self.now);
        }
    }

    fn settled(&self) {
        let continuation = match self.answer() {
            run::Answer::Accepted { .. } | run::Answer::Parked { .. } => true,
            run::Answer::Failed { .. } | run::Answer::Refused(_) => false,
        };
        if let Some(batch) = &self.host_batch {
            batch.finish(continuation);
        } else {
            self.host_history
                .finish(continuation)
                .expect("normal continuation owes exact host feedback; shutdown settles relays");
        }
        assert!(self.host_pending.is_empty());
        self.flights.assert_settled();
        self.backend.assert_settled();
        self.referee.assert_passed(self.settings.seed);
        assert_eq!(
            (self.agent.run().runs(), self.agent.run().conversations(), self.agent.run().calls()),
            (0, 0, 0),
            "the run tree settled"
        );
        assert_eq!(
            (
                self.agent.session().sessions(),
                self.agent.session().runs(),
                self.agent.session().kits(),
                self.agent.session().flights()
            ),
            (0, 0, 0, 0),
            "sessions and tools settled"
        );
        assert_eq!(
            (self.agent.peers(), self.agent.flights(), self.agent.tickets()),
            (0, 0, 0),
            "root routing holds nothing"
        );
        if self.settings.drain_facts {
            self.check_facts();
        }
    }

    fn check_facts(&self) {
        use agent::{run::facts as rf, session::Fact as sf};
        let mut used = run::Spend::ZERO;
        let (mut opened, mut ended, mut answered) = (0_u32, 0_u32, 0_u32);
        for fact in self.facts.iter().chain(self.held_facts.iter().flatten()) {
            match fact {
                Fact::Session { fact: sf { kind: smith_domain::session::FactKind::Used { usage, .. }, .. } } => {
                    used = used
                        .accumulate(run::Spend {
                            units: 0,
                            turns: 1,
                            input: usage.input_tokens,
                            output: usage.output_tokens,
                            cache_read: usage.cache_read_tokens,
                            cache_write: usage.cache_write_tokens,
                            reasoning: usage.reasoning_tokens,
                        })
                        .expect("bounded observed usage");
                }
                Fact::Run { fact: rf::Fact { kind: rf::FactKind::Opened { .. }, .. }, opening: _ } => opened += 1,
                Fact::Run { fact: rf::Fact { kind: rf::FactKind::Ended { .. }, .. }, opening: _ } => ended += 1,
                Fact::Run { fact: rf::Fact { kind: rf::FactKind::Answered { .. }, .. }, opening: _ } => answered += 1,
                Fact::Run { .. } | Fact::Session { .. } => {}
            }
        }
        let spent = match self.answer() {
            run::Answer::Refused(_) => run::Spend::ZERO,
            run::Answer::Parked { spent, .. }
            | run::Answer::Accepted { spent, .. }
            | run::Answer::Failed { spent, .. } => *spent,
        };
        assert_eq!(
            used,
            run::Spend { units: 0, ..spent },
            "facts match independently accepted provider raw usage and the host answer"
        );
        assert_eq!(opened, ended, "every conversation fact has one terminal");
        assert_eq!(answered, u32::from(self.admitted.is_some()), "every admitted run answers once in its facts");
    }

    /// Exact time-ordered outside observations for the independent chat oracle.
    #[must_use]
    pub fn messages_seen(&self) -> &[(Time, crate::messages_referee::Seen)] {
        &self.messages_seen
    }

    /// Main concrete turns, in emitted order.
    #[must_use]
    pub fn turns(&self) -> &[agent::Turn] {
        &self.turns
    }

    /// Shapes of the main conversation's emitted turns.
    #[must_use]
    pub fn reached(&self) -> smith_session_world::shapes::Reached {
        let mut reached = smith_session_world::shapes::Reached::new();
        reached.turns(&self.turns);
        reached
    }

    /// Told parts with their clock, number and owning main turn.
    #[must_use]
    pub fn parts(&self) -> &[(Time, u32, u32, agent::session::record::Part)] {
        &self.parts
    }

    /// Activation numbers/read fences/token usage.
    #[must_use]
    pub fn turn_metadata(&self) -> &[(u32, Option<Token>, run::Spend)] {
        &self.turn_metadata
    }

    /// Host calls withdrawn, with the withdrawal's clock.
    #[must_use]
    pub fn host_withdrawals(&self) -> &[(Time, run::RelayName)] {
        &self.host_withdrawals
    }

    /// Settled Waiting notices.
    #[must_use]
    pub fn waiting(&self) -> &[(Time, Option<Token>)] {
        &self.waiting
    }

    /// Final root output after every lower terminal and main Turn.
    #[must_use]
    pub fn answer(&self) -> &run::Answer {
        self.answer.as_ref().expect("the world has settled")
    }

    /// Return the settled terminal to the world driving this agent.
    #[must_use]
    pub fn into_answer(self) -> run::Answer {
        self.answer.expect("the world has settled")
    }

    /// The last completion failure's operator detail, kept with the final answer.
    #[must_use]
    pub fn answer_detail(&self) -> &[u8] {
        &self.answer_detail
    }

    /// Check outcomes delivered to the agent, in request order.
    #[must_use]
    pub fn checked(&self) -> &[bool] {
        &self.checked
    }

    /// Time-ordered host check notices; true starts a span and false ends it.
    #[must_use]
    pub fn check_notices(&self) -> &[(Time, bool)] {
        &self.check_notices
    }

    /// Check and abort terminal times, for outside span checks.
    #[must_use]
    pub fn check_terminals(&self) -> &[Time] {
        &self.check_terminals
    }

    /// Typed push replies delivered by the scripted host.
    #[must_use]
    pub fn pushes(&self) -> &[run::Delivery] {
        &self.pushes
    }

    /// Bytes of the fixture code in the shared checkout, independent of the agent.
    #[must_use]
    pub fn code(&self) -> Vec<u8> {
        self.root
            .map_or_else(Vec::new, |root| self.disk.load(root, fixture::CODE, u64::MAX).expect("fixture code exists").0)
    }

    /// Bytes retained by a successful host push; empty when nothing landed.
    #[must_use]
    pub fn landed(&self) -> &[u8] {
        &self.landed
    }

    /// Native observations drained and counted when this parent has no retained sink.
    #[must_use]
    pub fn agent_facts_not_written(&self) -> u64 {
        self.agent_facts_not_written
    }

    /// Native observations retained by this scripted parent.
    #[must_use]
    pub fn facts(&self) -> &[Fact] {
        &self.facts
    }

    /// Native facts collected before the host's answer, including those at its clock.
    #[must_use]
    pub fn facts_at_answer(&self) -> &[Fact] {
        assert!(self.answer.is_some(), "answer boundary has not arrived");
        &self.facts[..self.facts_at_answer]
    }

    /// Requests and notices emitted after the host received the answer.
    #[must_use]
    pub const fn requests_after_answer(&self) -> usize {
        self.requests_after_answer
    }

    /// Optional content observations omitted by the capture buffer.
    #[must_use]
    pub fn lost(&self) -> u64 {
        self.agent.content_lost()
    }

    /// Provider queries observed at its boundary, including returned tool IDs.
    #[must_use]
    pub fn prompts(&self) -> &[provider::api::Query] {
        &self.prompts
    }

    /// Host-owned recorded decisions, distinct from relay attempts.
    #[must_use]
    pub const fn host_decisions(&self) -> u32 {
        self.host_decisions
    }

    /// Host relay terminals, retained only by this outside world.
    #[must_use]
    pub fn host_terminals(&self) -> &[(run::RelayName, Time, run::HostReply)] {
        &self.host_terminals
    }

    /// Observed cancellation/failed-run boundary time.
    #[must_use]
    pub const fn host_shutdown_at(&self) -> Option<Time> {
        self.host_history.shutdown_at()
    }

    /// Immutable opaque relay observations for replay and recovery checks.
    #[must_use]
    pub fn host_submissions(&self) -> &[crate::host_referee::Submission] {
        self.host_batch
            .as_ref()
            .map_or_else(|| self.host_history.submissions(), crate::host_referee::Batch::submissions)
    }

    /// Stable host names and submission times observed from delivery.
    #[must_use]
    pub fn delivery_names(&self) -> &[(run::CallName, Time)] {
        &self.delivery_names
    }

    /// Ordered boundary trace for same-seed replay comparisons.
    #[must_use]
    pub fn trace(&self) -> &[String] {
        self.trace.lines()
    }

    /// Injected monotonic time when the host received the answer.
    #[must_use]
    pub fn answered_at(&self) -> Time {
        self.answered.expect("the world has settled")
    }

    /// Safety checks and met liveness obligations from the shared referee.
    #[must_use]
    pub fn judged(&self) -> (u64, u64) {
        self.referee.judged()
    }
}

/// The scripted host's complete charter, supplied to root admission by its world.
#[must_use]
pub fn charter(settings: &Settings) -> run::Charter {
    use run::charter::Llm;

    use run::outcome::{ChangeSpec, FieldRule, OutcomeSpec, TextSpec};
    let change = matches!(settings.job, Job::Coding | Job::Delegating | Job::Wandering | Job::MidChange);
    let review = settings.job == Job::Review;
    let llm = main_model(settings.endpoint, settings.window);
    run::Charter {
        check_timeout: None,
        more: None,
        mode: run::Mode::Finite,
        conversation: false,
        reserve: finishing_reserve(settings, change),
        instructions: Box::new([]),
        brief: run::Brief {
            sections: Box::new([run::Section {
                title: b"Task".as_slice().into(),
                text: script::cue(settings.job).unwrap_or(b"Look into the code.").into(),
            }]),
        },

        grants: charter_grants(settings),
        outcome: OutcomeSpec {
            change: if change {
                Some(ChangeSpec {
                    checks_must_pass: true,
                    fields: Box::new([
                        smith_domain::run::outcome::FieldRule {
                            optional: false,
                            name: b"title".as_slice().into(),
                            max: 1024,
                            line: None,
                        },
                        smith_domain::run::outcome::FieldRule {
                            optional: false,
                            name: b"body".as_slice().into(),
                            max: 1024,
                            line: None,
                        },
                    ]),
                })
            } else {
                None
            },
            verdicts: if review { Box::new([review_rule()]) } else { Box::new([]) },
            report: if !change && !review && settings.job != Job::Failing {
                Some(TextSpec {
                    max: 1024,
                    fields: Box::new([FieldRule {
                        optional: false,
                        name: b"source".as_slice().into(),
                        max: 128,
                        line: None,
                    }]),
                })
            } else {
                None
            },
            failure: if settings.job == Job::Failing {
                Some(TextSpec {
                    max: 1024,
                    fields: Box::new([FieldRule {
                        optional: false,
                        name: b"cause".as_slice().into(),
                        max: 128,
                        line: None,
                    }]),
                })
            } else {
                None
            },
        },
        budget: settings.budget,
        models: Box::new([Llm { effort: None, model: b"fake-2".as_slice().into(), ..llm.clone() }]),
        llm,
        conventions: Some(smith_domain::run::Conventions {
            guide: b"AGENTS.md".as_slice().into(),
            hooks: Some(b".temper/hooks".as_slice().into()),
        }),
        resume: settings.resume,
        waiting: settings.waiting,
    }
}

fn charter_grants(settings: &Settings) -> run::charter::Grants {
    use run::charter::{Grants, Tools};
    use run::outcome::{ChangeSpec, FieldRule};

    Grants {
        contract: 1,
        save: false,
        wait: true,
        deliver: if matches!(settings.job, Job::MidReport | Job::MidChange | Job::MarkerReport) {
            Some(ChangeSpec {
                checks_must_pass: true,
                fields: Box::new([FieldRule {
                    optional: false,
                    name: b"ticket".as_slice().into(),
                    max: 128,
                    line: None,
                }]),
            })
        } else {
            None
        },
        tools: Tools { inspect: true, modify: settings.writable, shell: settings.writable },

        agents: true,
        host_tools: if settings.job == Job::HostTools {
            Box::new([run::HostTool {
                reserve: false,
                name: settings.host_tool_name.into(),
                description: b"Opaque host write".as_slice().into(),
                schema: br#"{"type":"object"}"#.as_slice().into(),
                effect: run::HostEffect::Write,
                timeout: settings.host_tool_timeout,
            }])
        } else {
            Box::new([])
        },
    }
}

fn review_rule() -> run::outcome::VerdictRule {
    use run::outcome::{FieldRule, ItemRule, ItemSpec, VerdictRule};
    VerdictRule {
        name: b"request-changes".as_slice().into(),
        text_max: 1024,
        fields: Box::new([]),
        items: ItemSpec {
            min: 1,
            max: 4,
            kinds: Box::new([ItemRule {
                kind: b"blocking".as_slice().into(),
                fields: Box::new([
                    FieldRule { optional: false, name: b"path".as_slice().into(), max: 1024, line: None },
                    FieldRule { optional: false, name: b"body".as_slice().into(), max: 1024, line: None },
                ]),
            }]),
        },
    }
}

fn copy_answer(answer: &run::Answer) -> run::Answer {
    use run::outcome::Declared;
    match answer {
        run::Answer::Refused(refusal) => run::Answer::Refused(refusal.clone()),
        run::Answer::Parked { budget, spent, turns } => {
            run::Answer::Parked { budget: *budget, spent: *spent, turns: *turns }
        }
        run::Answer::Failed { failure, spent, turns } => {
            run::Answer::Failed { failure: failure.clone(), spent: *spent, turns: *turns }
        }
        run::Answer::Accepted { outcome, spent, turns } => {
            let outcome = match outcome {
                Declared::Change(change) => Declared::Change(change.clone()),
                Declared::Verdict(verdict) => Declared::Verdict(verdict.clone()),
                Declared::Report(report) => Declared::Report(report.clone()),
                Declared::Failure(failure) => Declared::Failure(failure.clone()),
            };
            run::Answer::Accepted { outcome, spent: *spent, turns: *turns }
        }
    }
}

impl<B: Backend> World<B> {
    /// Bounded start/terminal chronology from Complete and callbacks.
    #[must_use]
    pub fn completions(&self) -> &[CompletionObservation] {
        &self.completions
    }
}

// Independent outside scalar oracle from caller data and provider counts.
#[derive(Clone, Copy, Debug)]
struct ModelPrices {
    standard: run::Prices,
    selected: Option<run::Prices>,
}

impl ModelPrices {
    fn of(model: &run::charter::Llm) -> Self {
        Self { standard: model.prices, selected: model.speed.as_ref().map(|speed| speed.prices) }
    }

    fn for_speed(self, served: &llm::ServedSpeed) -> run::Prices {
        match served {
            llm::ServedSpeed::Standard => self.standard,
            llm::ServedSpeed::Named(_) | llm::ServedSpeed::Unreported => self.selected.unwrap_or(self.standard),
        }
    }
}

fn observed_price(prices: run::Prices, usage: llm::Usage) -> Option<u64> {
    let denominator = u128::from(prices.unit);
    let fresh = u128::from(usage.input_tokens.expect("scripted peer supplies count"));
    let numerator = fresh
        .checked_mul(u128::from(prices.input))?
        .checked_add(
            u128::from(usage.cache_write_tokens.unwrap_or(0))
                .checked_mul(u128::from(prices.cache_write.unwrap_or(prices.input)))?,
        )?
        .checked_add(u128::from(usage.cache_read_tokens.unwrap_or(0)).checked_mul(u128::from(prices.cached))?)?
        .checked_add(
            u128::from(usage.output_tokens.expect("scripted peer supplies count"))
                .checked_mul(u128::from(prices.output))?,
        )?;
    let rounded = (numerator / denominator).checked_add(u128::from(numerator % denominator != 0))?;
    u64::try_from(rounded).ok()
}

/// Observe the Start batch before its admission and first provider query.
fn opening_observations(
    charter: &run::Charter,
    messages: &[run::Message],
) -> Vec<(Time, crate::messages_referee::Seen)> {
    let mut messages_seen = vec![(
        Time::ZERO,
        crate::messages_referee::Seen::Started {
            brief: charter.brief.sections.iter().any(|section| !section.title.is_empty() || !section.text.is_empty()),
            wait: charter.grants.wait,
            time: charter.budget.time,
        },
    )];
    for message in messages {
        let mut rendered = message.label.to_vec();
        rendered.extend_from_slice(b": ");
        rendered.extend_from_slice(&message.text);
        messages_seen.push((
            Time::ZERO,
            crate::messages_referee::Seen::Input { name: message.name, text: rendered.into_boxed_slice() },
        ));
    }
    messages_seen
}

fn configuration(endpoint: u32, window: u32, output: u32) -> agent::Config {
    agent::Config {
        programs: Box::new([]),
        endpoints: Box::new([run::charter::Endpoint(endpoint)]),
        limits: Box::new([smith_domain::EndpointLimits {
            protocol_allowance: 0,
            endpoint: run::charter::Endpoint(endpoint),
            window,
            output,
            head: Duration::from_secs(60),
            idle: Duration::from_secs(30),
        }]),
    }
}

fn main_model(endpoint: u32, window: u32) -> run::charter::Llm {
    use run::charter::{Endpoint, Llm};
    Llm {
        context_reference: None,
        effort: None,
        speed: None,
        prices: run::Prices { input: 1, cached: 1, cache_write: None, output: 1, unit: 1_000_000 },
        account: Some(0),
        endpoint: Endpoint(endpoint),
        model: b"fake-1".as_slice().into(),
        window,
        output: 4096,
        dialect: 1,
    }
}

/// Host fixture allowance for every contract that can run checks.
fn finishing_reserve(settings: &Settings, change: bool) -> run::charter::Reserve {
    run::charter::Reserve {
        turns: 0,
        time: if change || matches!(settings.job, Job::MidReport | Job::MarkerReport) {
            settings.limits.run.check_timeout
        } else {
            Duration::ZERO
        },
    }
}

/// Build a reporting world with exactly these host account grants.
#[must_use]
pub fn world(settings: &Settings, charter: run::Charter, granted: &[u32]) -> World {
    let grants = granted
        .iter()
        .map(|account| Grant {
            renewable: true,
            name: GrantName { account: *account, generation: 1 },
            valid: Duration::from_secs(7200),
        })
        .collect();
    World::with_start(
        *settings,
        Event::Start(smith_domain::Start { grants, ..smith_domain_fixtures::start(Token::new(1), charter) }),
    )
}

impl World<Typed> {
    /// The typed fake's account-fault entrances, on the same provider that answers queries.
    pub fn provider_mut(&mut self) -> &mut provider::Domain {
        &mut self.backend.provider
    }

    /// Creates one host request and a fresh agent tree. Fixed queue slack
    /// exercises output pressure; finite trace and delivery caps fail fast.
    #[must_use]
    pub fn new(settings: Settings) -> World {
        Self::with_history(settings, None)
    }

    /// A real fake-provider failure with the selected typed terminal metadata.
    #[must_use]
    pub fn with_failure(mut settings: Settings, failure: agent::llm::Failure, evidence: agent::llm::Evidence) -> Self {
        settings.provider.overloaded = 1000;
        let mut world = Self::new(settings);
        world.backend.failure = Some((failure, evidence));
        world
    }

    /// Script this many fake-provider failures before its ordinary successful script.
    /// Uses the same typed terminal metadata as `with_failure`; the referee still sees every call.
    pub fn fail_calls(&mut self, count: u32, failure: agent::llm::Failure, evidence: agent::llm::Evidence) {
        self.backend.failure_count = Some(count);
        self.backend.failure = Some((failure, evidence));
    }

    /// Installs the bounded report accompanying scripted provider failures.
    pub fn failure_report(&mut self, report: agent::llm::Report) {
        self.backend.failure_report = report;
    }

    /// Typed entrance from saved turns, with no later answers supplied.
    /// History is host-owned; root/session admission decides before provider work.
    #[must_use]
    pub fn with_history(settings: Settings, transcript: Option<agent::Transcript>) -> World {
        Self::with_backend(&settings, transcript, Box::default(), Typed::new(&settings))
    }

    /// Starts from saved turns and host decisions made after their last turn.
    #[must_use]
    pub fn with_history_answers(
        settings: Settings,
        transcript: Option<agent::Transcript>,
        answered: Box<[agent::AnsweredCall]>,
    ) -> World {
        Self::with_backend(&settings, transcript, answered, Typed::new(&settings))
    }

    /// Starts with the caller's complete host event and the usual fixture
    /// checkout and typed provider. The caller may enable the host-call bridge
    /// before driving this world.
    #[must_use]
    pub fn with_start(settings: Settings, start: Event) -> World {
        let mut disk = Checkout::new();
        fixture::seed(&mut disk);
        Self::with_selected_backend(
            &settings,
            None,
            Box::default(),
            None,
            disk,
            Typed::new(&settings),
            None,
            Some(start),
        )
    }

    /// Start before any work arrives, with the host's waiting authority.
    #[must_use]
    pub fn with_empty_brief(settings: Settings) -> World {
        let mut charter = charter(&settings);
        charter.brief.sections = Box::default();
        charter.instructions = script::cue(settings.job).unwrap_or(b"Look into the code.").into();
        charter.grants.wait = true;
        let start = Event::Start(smith_domain::Start {
            window: agent::Window { turns: 100, bytes: u64::MAX },
            ..fixture::start(charter, true)
        });
        Self::with_start(settings, start)
    }

    /// Start a scripted run with the host's specified acknowledgement credit.
    #[must_use]
    pub fn with_window(settings: Settings, window: agent::Window) -> World {
        let start = Event::Start(smith_domain::Start { window, ..fixture::start(charter(&settings), true) });
        Self::with_start(settings, start)
    }

    /// Caller-selected workspace/disk and typed scripts; no default roots
    /// are seeded. All accepted metadata and lower terminals use the existing world.
    #[must_use]
    pub fn with_workspace_scripts(
        settings: Settings,
        transcript: Option<agent::Transcript>,
        workspace: Option<run::Workspace>,
        disk: Checkout,
        scripts: Box<[provider::api::Script]>,
    ) -> World {
        let backend = Typed::scripted(&settings, scripts);
        Self::with_selected_backend(&settings, transcript, Box::default(), workspace, disk, backend, None, None)
    }

    /// Caller supplies the complete typed Charter before the original Start;
    /// sections and instructions are never derived from the job settings. The
    /// admission path decides refusal, or one terminal Answer after settling.
    /// Existing receiving bounds and history apply.
    #[must_use]
    pub fn with_workspace_scripts_charter(
        settings: Settings,
        transcript: Option<agent::Transcript>,
        workspace: Option<run::Workspace>,
        disk: Checkout,
        scripts: Box<[provider::api::Script]>,
        charter: run::Charter,
    ) -> World {
        let backend = Typed::scripted(&settings, scripts);
        Self::with_selected_backend(
            &settings,
            transcript,
            Box::default(),
            workspace,
            disk,
            backend,
            Some(charter),
            None,
        )
    }

    /// Starts with the caller's complete host event, checkout and provider
    /// scripts. The world does not replace any Start field from the settings.
    #[must_use]
    pub fn with_workspace_scripts_start(
        settings: Settings,
        disk: Checkout,
        scripts: Box<[provider::api::Script]>,
        start: Event,
    ) -> World {
        let backend = Typed::scripted(&settings, scripts);
        Self::with_selected_backend(&settings, None, Box::default(), None, disk, backend, None, Some(start))
    }

    /// Original Start/discovery with delivery rights routed to the outside
    /// parent rather than automatically answered. Existing schedule and ledger
    /// retain ownership; drive yields at the current clock while a parent reply
    /// Is owed. Caller must supply that terminal through `return_delivery`.
    /// At most 256 bounded submission records are retained by this fixture.
    #[must_use]
    pub fn with_parent_deliveries(settings: Settings) -> World {
        let mut world = Self::new(settings);
        world.parent_deliveries = true;
        world
    }
}

/// A model lookup as observed at the parent boundary.
#[derive(Debug)]
pub struct ModelLookup {
    pub relay: run::RelayName,
    pub name: run::CallName,
    pub model: Box<[u8]>,
    pub at: Time,
    pub deadline: Time,
}

#[cfg(test)]
mod bridge_tests {
    use super::*;
    use provider::api::{Line, Script};

    #[test]
    fn a_caller_start_and_host_reply_cross_the_parent_bridge() {
        let settings = Settings { job: Job::HostTools, ..Settings::calm(811) };
        let start = Event::Start(smith_domain::Start {
            host_run: Token::new(73),
            activation: 4,
            grants: Box::new([Grant {
                renewable: true,
                name: GrantName { account: 0, generation: 1 },
                valid: Duration::from_secs(7200),
            }]),
            ..smith_domain_fixtures::start(Token::new(71), charter(&settings))
        });
        let mut world = World::with_start(settings, start);
        world.enable_parent_host_calls();
        assert!(!world.drive(20_000), "the world yields before answering the host call");
        let pending = world.pending_host_calls();
        let [call] = pending.as_slice() else {
            panic!("one pending host call");
        };
        assert_eq!(call.host_run, Token::new(73));
        assert_eq!(call.name.activation, 4);
        assert_eq!(world.host_submissions().len(), 1);
        let relay = call.relay;
        let answer = run::HostAnswer::new(b"parent decision".as_slice().into(), false).expect("bounded answer");
        assert_eq!(
            world.return_host_reply(run::RelayName { owner: Token::new(999), attempt: 1 }, run::HostReply::Busy),
            Err("no pending host relay")
        );
        world.return_host_reply(relay, run::HostReply::Answered(answer.clone())).expect("pending relay");
        assert_eq!(world.return_host_reply(relay, run::HostReply::Busy), Err("host relay terminal is already queued"));
        assert_eq!(world.pending_host_calls().len(), 0);
        assert!(world.drive(20_000));
        assert!(matches!(world.answer(), run::Answer::Accepted { .. }));
        assert_eq!(world.host_terminals().len(), 1);
        assert_eq!(world.host_terminals()[0].2, run::HostReply::Answered(answer));
    }

    #[test]
    fn a_caller_named_message_host_tool_keeps_its_feedback() {
        let settings = Settings { job: Job::HostTools, ..Settings::calm(819) };
        let mut charter = charter(&settings);
        charter.grants.host_tools[0].name = b"message".as_slice().into();
        let start = Event::Start(smith_domain::Start {
            host_run: Token::new(73),
            activation: 4,
            grants: Box::new([Grant {
                renewable: true,
                name: GrantName { account: 0, generation: 1 },
                valid: Duration::from_secs(7200),
            }]),
            ..smith_domain_fixtures::start(Token::new(71), charter)
        });
        let scripts = Box::new([Script {
            pace: None,
            cue: b"@hosttools".as_slice().into(),
            turns: Box::new([
                crate::fixture::calls(
                    Box::new([Line::Call { name: b"message".as_slice().into(), arguments: b"{}".as_slice().into() }]),
                    8,
                ),
                crate::fixture::calls(
                    Box::new([Line::Call {
                        name: b"finish".as_slice().into(),
                        arguments: br#"{"report":"Host completed.","source":"host"}"#.as_slice().into(),
                    }]),
                    8,
                ),
            ]),
        }]);
        let mut world = World::with_workspace_scripts_start(settings, Checkout::new(), scripts, start);
        world.enable_parent_host_calls();
        assert!(!world.drive(20_000), "the world yields before answering the host call");
        let pending = world.pending_host_calls();
        let [call] = pending.as_slice() else { panic!("one pending host call") };
        assert_eq!(call.tool.as_ref(), b"message");
        let relay = call.relay;
        let answer = run::HostAnswer::new(b"parent decision".as_slice().into(), false).expect("bounded answer");
        world.return_host_reply(relay, run::HostReply::Answered(answer.clone())).expect("pending relay");
        assert!(world.drive(20_000));
        assert!(matches!(world.answer(), run::Answer::Accepted { .. }));
        assert_eq!(world.host_terminals()[0].2, run::HostReply::Answered(answer));
    }
}
