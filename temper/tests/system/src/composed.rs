//! Engine and worker roots with Smith's agent and fake LLM, on jig's real
//! store and fake parties and skein's fake forge.
//!
//! The world plays what the two sides' own worlds play: the channel between
//! the roots, the protocol layers' translations and hand-outs (`link`), and
//! the agent process (`process`). Smith's payloads cross encoded by smith's
//! codecs; no scripted record chooses a turn, call or ending. Smith's own
//! world supplies filesystem and completion IO below its domain. Each tick
//! advances each domain once, so durable turn ACKs and relayed answers
//! traverse both roots.
use jig_domain_core::engine::store as engine_store;
use std::collections::VecDeque;

use jig_domain_authority as authority;
use jig_domain_host as host;
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use jig_fake_parties as parties;
use skein_fake_forge_domain::api as fake;
use skein_fake_llm_domain::api::{Finish, Line, Script, Turn};
use skein_lib::{Duration, Env, Queue, ReplyTo, Time, Token, Wall};
type Agent = smith_agent_world::World<provider::Provider>;
use smith_domain_run as run;
use temper_engine_domain as engine;
use temper_engine_domain::{Delivery, Key};
use temper_engine_domain_world::checks::Checks;
use temper_engine_domain_world::ends::{Ends, OPENING};
use temper_engine_domain_world::observed_run::ObservedRun;
use temper_engine_domain_world::protocol::Protocol;
use temper_engine_domain_world::store::Store;
use temper_engine_domain_world::walking;
use temper_engine_forge_world::translate as api;
use temper_fake_checkout::Checkout;
use temper_fake_checkout::git::Tree;
#[cfg(test)]
use temper_protocol_worker_wire::v1::Record as _;
use temper_worker_checkout_world::forge::Forge;
use temper_worker_domain as worker;
use temper_worker_domain_world::protocol as worker_protocol;

mod absence;
pub mod accounts;
#[cfg(test)]
mod adoption_hold;
mod agreement;
mod chat;
pub use chat::assert_committed_landing_reply;
#[cfg(test)]
mod checks;
pub mod close_job;
mod delegates;
#[cfg(test)]
mod design_delivery;
#[cfg(test)]
mod documents;
#[cfg(test)]
mod goals;
mod inspection;
mod job_io;
#[cfg(test)]
mod latched;
mod link;
mod long_chat;
pub mod merge_job;
mod next_turn;
mod notes;
mod parked;
pub mod prepare_job;
mod process;
pub mod provider;
pub mod restarts;
mod review;
pub mod stretches;
mod two_workers;
mod walk;
mod work_start;
pub mod workload;
pub use workload::faults::{CAMPAIGN_KINDS, FaultDraw, GATE_KINDS};

pub use agreement::call;
pub use delegates::survey_delegation;
use process::{Around, Process};
pub use review::rule as review_rule;
pub use walk::WalkRepository;

const CHANNEL: Token = Token::new(7);
const TICK: Duration = Duration::from_millis(1);
const STEPS: u64 = 10000;
/// The party's request that adopts the repository.
const ADOPTION: Token = Token::new(900);
const RUN_WATCH: Token = Token::new(901);

// Task rows have two disjoint key ranges, in this order. Other store records
// cannot contribute to a task observation (including its live/ended ordering).
fn task_rows(store: &Store) -> impl Iterator<Item = &tasks::TaskRecord> {
    [tasks::Key::Live(0)..=tasks::Key::Live(u64::MAX), tasks::Key::Ended(0)..=tasks::Key::Ended(u64::MAX)]
        .into_iter()
        .flat_map(|range| {
            store.rows.range(
                Key::Core(jig_domain_core::Key::Tasks(*range.start()))
                    ..=Key::Core(jig_domain_core::Key::Tasks(*range.end())),
            )
        })
        .map(|(_, row)| match row {
            engine::Record::Core(jig_domain_core::Record::Tasks(
                tasks::Stored::Live(row) | tasks::Stored::Ended(row),
            )) => row.as_ref(),
            _ => unreachable!("task key range"),
        })
}

/// What crossed the independently driven roots and process channel.
#[derive(Clone, Default, Debug, PartialEq, Eq)]
pub struct Observed {
    /// Provider-decoded wire queries, with the task and composed clock.
    pub queries: Vec<(u64, Time, skein_fake_llm_domain::api::Query)>,
    /// Transcript checks of opted-in drawn rounds, typed or wire.
    pub stretches: stretches::Audit,
    /// Limit notices Smith emitted after interpreting the provider's response.
    pub limits: Vec<(u32, Option<Duration>)>,
    pub assignments: usize,
    pub checkouts: usize,
    pub spawns: usize,
    /// Turns the worker sent the engine.
    pub turns: usize,
    /// Live pieces the worker sent the engine.
    pub pieces: usize,
    /// Turns the engine told the worker it keeps.
    pub turn_acks: usize,
    #[cfg(test)]
    pub push_asks: Vec<(Token, Token, u64, temper_protocol_worker_wire::v1::Admit)>,
    #[cfg(test)]
    pub push_answers: Vec<(Token, Token, u64)>,
    pub relays: usize,
    pub replies: usize,
    /// Settled host replies replayed byte for byte after a lost delivery.
    pub replays: usize,
    pub messages: Vec<(Token, Box<[u8]>)>,
    pub cancels: usize,
    pub answers: usize,
    pub gone: usize,
    pub killed: usize,
}

/// The party's acknowledged provisional reply, played without a client. The turn is its attempt, number and retry.
#[derive(Default, Debug)]
pub struct RunWatch {
    pub turn: Option<(u64, u32, u32)>,
    pub text: Vec<u8>,
}

/// Whether the chat works in an adopted repository, and how far its
/// adoption got.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Adoption {
    /// The chat works in no repository.
    Without,
    /// The owner adopts the repository once signed in; the chat waits.
    Pending,
    Adopted,
}

/// One worker position and its independent link, queues, process and checkout.
struct Lane {
    channel: Token,
    position: u32,
    worker: worker::Domain,
    worker_env: Env<worker::Limits>,
    worker_out: Queue<worker::Request>,
    worker_events: VecDeque<worker::Event>,
    process: Process,
    assignment: Option<ObservedRun>,
    disk: Checkout,
}

impl Lane {
    fn new(
        channel: Token,
        position: u32,
        seed: u64,
        script: Script,
        limits: worker::Limits,
        kinds: Box<[worker::tooling::Kind]>,
    ) -> Self {
        Self {
            channel,
            position,
            worker: worker::Domain::new(&limits, kinds),
            worker_env: Env { now: Time::ZERO, wall: Wall::EPOCH, limits },
            worker_out: Queue::uncapped(),
            // The worker's link has a channel open to the engine.
            worker_events: VecDeque::from([worker::Event::Ready]),
            process: Process::new(seed, script),
            assignment: None,
            disk: Checkout::new(),
        }
    }
}

/// A composed deployment: all roots retain their own state, with IO outside.
pub struct World {
    store_checks: temper_engine_domain_world::check::Run,
    restart_config: engine::Config,
    seed: u64,
    checks: Checks,
    inspections: inspection::Scratch,
    pub ends: Ends,
    iteration: u64,
    finding: Option<String>,
    absence: absence::Controls,
    account_case: Option<accounts::Story>,
    workload: Option<workload::Story>,
    workload_faults: Option<workload::faults::Faults>,
    notes: notes::Party,
    merge_job: Option<merge_job::Story>,
    prepare_job: Option<prepare_job::Story>,
    close_job: Option<close_job::Story>,
    scripts: VecDeque<Script>,
    playback: Option<provider::Playback>,
    parked: std::collections::BTreeMap<u64, Process>,
    period_budget: u64,
    account_generation: Option<u64>,
    account_read: Option<jig_domain_core::reads::Answer>,
    creating: jig_test_profile::fixtures::Creating,
    work_start: work_start::Party,
    chat_flags: tasks::Flags,
    goal_branch: bool,
    root: engine::Domain,
    env: Env<engine::Limits>,
    root_out: Queue<engine::Request>,
    root_events: VecDeque<engine::Event>,
    pub store: Store,
    pub party: parties::Party,
    protocol: Protocol,
    lanes: Vec<Lane>,
    replay: Option<(Option<host::LinkUp>, Option<host::LinkDown>)>,
    inspecting_runs: std::collections::BTreeMap<(u64, u64), bool>,
    adoption: Adoption,
    /// The root heard its funding period and the git identity once ready.
    funded: bool,
    /// This root has been read ready: the worker and the party may begin.
    opened: bool,
    forge: Forge,
    forge_binding: temper_engine_service_vocabulary::settings::Forge,
    repository_name: Box<[u8]>,
    walk: Option<walk::Party>,
    pub observed: Observed,
    pub run_watch: Option<RunWatch>,
}

impl Drop for World {
    fn drop(&mut self) {
        let result = if std::thread::panicking() { Ok(()) } else { self.finish_store_checks() };
        eprintln!("{}", self.store_checks.counts().report());
        result.unwrap_or_else(|finding| panic!("{finding}"));
    }
}

/// One text-only reply, with no finish call.
#[must_use]
pub fn text_script(reply: &[u8]) -> Script {
    Script {
        pace: None,
        // The host instructions stay in system text when an Open brief moves to user.
        cue: Box::from(&b"Complete the task within its authority."[..]),
        turns: Box::new([Turn {
            lines: Box::new([Line::Text { text: reply.into() }]),
            finish: Finish::Stop,
            tokens: 20,
        }]),
    }
}

/// A two-completion report script; optional host write precedes the report.
#[must_use]
pub fn report_script(host_call: bool) -> Script {
    let finish = Turn {
        lines: Box::new([Line::Call {
            name: Box::from(&b"finish"[..]),
            arguments: Box::from(&br#"{"report":"The composed run answered."}"#[..]),
        }]),
        finish: Finish::ToolCalls,
        tokens: 20,
    };
    let turns = if host_call {
        vec![
            Turn {
                lines: Box::new([Line::Call {
                    name: Box::from(&b"message"[..]),
                    arguments: Box::from(&br#"{"target":1,"form":"words","words":"check the plan"}"#[..]),
                }]),
                finish: Finish::ToolCalls,
                tokens: 20,
            },
            finish,
        ]
    } else {
        vec![finish]
    };
    Script { pace: None, cue: Box::from(&b"@system"[..]), turns: turns.into_boxed_slice() }
}

/// [`report_script`] with its host write, finishing again once the person's
/// words arrive: a wait-granted run rejects a finish that crosses words it
/// has not read, and offers them.
#[must_use]
pub fn crossed_script() -> Script {
    let mut script = report_script(true);
    let mut turns = script.turns.to_vec();
    turns.push(turns.last().expect("a finishing turn").clone());
    script.turns = turns.into_boxed_slice();
    script
}

/// The engine's configuration: the narrow fixtures' charter on smith's one
/// endpoint as the worker world's codecs name it (its account included), a
/// hub window of two turns, and room to resume a conversation.
fn config(seed: u64) -> engine::Config {
    configure(crate::world::config(seed))
}

fn open_config(seed: u64) -> engine::Config {
    configure(crate::world::open_config(seed))
}

fn configure(mut config: engine::Config) -> engine::Config {
    let mut charter = crate::world::charter();
    charter.policy.model.window = 1_048_576;
    config.core.settings.models = Box::new([charter.policy.model.clone()]);
    config.core.defaults.charters = Box::new([charter]);
    config.core.settings.resume_bytes = 32768;
    config.core.hub_turns = 2;
    config
}

/// The worker's limits: one slot, room for smith's concrete charters, turns
/// and transcripts, a turn window of two, and the bounds its hello says,
/// which fit the engine's charter.
fn worker_limits() -> worker::Limits {
    let mut limits = temper_worker_domain_world::limits();
    let largest = temper_protocol_worker_wire::largest(&temper_protocol_worker_wire::v1::CEILINGS)
        .expect("the application layout fits the link");
    limits.host.application_ask_bytes = largest.ask;
    limits.host.application_answer_bytes = largest.answer;
    limits.host.slots = 1;
    limits.host.charter_bytes = 65536;
    limits.agent.charter_bytes = 65536;
    limits.host.turn_bytes = 32768;
    limits.agent.turn_bytes = 32768;
    limits.host.turns = 2;
    limits.agent.turns = 2;
    limits.host.turn_queue_bytes = 65536;
    limits.agent.unacknowledged_bytes = 65536;
    limits.host.transcript_bytes = 32768;
    limits.agent.transcript_bytes = 32768;
    limits.host.event_bytes = 1024;
    limits.agent.message_bytes = 2048;
    limits.host.inbox = 4;
    limits.host.held = 4;
    limits.agent.messages = 4;
    limits.agent.call_bytes = 4096;
    limits.checkout.message_bytes = 4096;
    limits.checkout.conflicts = 2;
    limits.agent.conflicts = 2;
    limits.checkout.path_bytes = 64;
    limits.agent.path_bytes = 64;
    limits.agent.no_progress = Duration::from_secs(120);
    limits.bounds = crate::world::bounds();
    limits.bounds.endpoints[0].window = 1_048_576;
    limits.bounds.inbox = 4;
    limits.bounds.message_bytes = 1024;
    limits.bounds.unacknowledged = 2;
    limits
}

impl World {
    /// Start a keyed chat through jig's independently scripted party.
    #[must_use]
    pub fn chat(seed: u64, script: Script) -> Self {
        let mut world = Self::configured(seed, script, false);
        world.chat_flags.conversation = false;
        world
    }

    /// Read a large family design with unequal engine and receiving allowances.
    #[must_use]
    pub fn forge_reads(seed: u64, mut script: Script, content: &[u8], refused: bool) -> Self {
        let mut world = Self::configured_limits(
            seed,
            report_script(false),
            true,
            config,
            if refused { refused_forge_limits } else { forge_read_limits },
        );
        world.lanes[0].worker_env.limits.reply_bytes = 8192;
        world.lanes[0].worker = worker::Domain::new(&world.lanes[0].worker_env.limits, Box::new([]));
        let before = world.forge.branch(b"org/repo", b"main").expect("base commit");
        world.forge.create_branch(b"org/repo", b"formats", before).expect("head branch");
        let head = world.forge.advance(b"org/repo", b"formats", b"docs/design/formats.md", content);
        let pull = world
            .forge
            .api(
                b"org/repo",
                1,
                fake::Op::Write(fake::Write::OpenPull {
                    opens_empty: false,
                    title: b"Family numbers".as_slice().into(),
                    body: Box::default(),
                    head: b"formats".as_slice().into(),
                    base: b"main".as_slice().into(),
                }),
            )
            .expect("open pull");
        assert!(matches!(pull, fake::Answer::Created(1)));
        let hex =
            |commit| String::from_utf8(engine::commit_text(&api::commit(commit)).into_vec()).expect("commit ASCII");
        for turn in &mut script.turns {
            for line in &mut turn.lines {
                if let Line::Call { arguments, .. } = line {
                    *arguments = String::from_utf8(arguments.to_vec())
                        .expect("fixture JSON")
                        .replace("$BEFORE", &hex(before))
                        .replace("$HEAD", &hex(head))
                        .into_bytes()
                        .into_boxed_slice();
                }
            }
        }
        world.lanes[0].process = Process::new(seed, script);
        world.replay = Some((None, None));
        world
    }

    /// Start a chat whose task is ended by its requester.
    #[must_use]
    pub fn open_chat(seed: u64, script: Script) -> Self {
        Self::configured_with(seed, script, false, open_config)
    }

    /// Start an open chat with the adopted repository mounted for local reads.
    #[must_use]
    pub fn open_chat_with_repository(seed: u64, script: Script) -> Self {
        Self::configured_with(seed, script, true, open_config)
    }

    /// Watch an open chat, holding its reply before each later live piece
    /// and before its turn crosses the process channel.
    #[must_use]
    pub fn open_chat_in_pieces(seed: u64, script: Script, pieces: usize) -> Self {
        let mut world = Self::open_chat(seed, script);
        world.lanes[0].process.in_pieces(pieces);
        world.run_watch = Some(RunWatch::default());
        world
    }

    /// Release one later reply piece, or its turn after all pieces arrived.
    pub fn release_reply(&mut self) {
        let lane = &mut self.lanes[0];
        lane.process.release_reply(&mut lane.worker_events);
    }

    /// Wait at an event-controlled hold until the run watch has this prefix.
    pub fn until_reply(&mut self, expected: &[u8]) {
        for _ in 0..10000 {
            self.wait_tick();
            if self.run_watch.as_ref().expect("a run watch").text == expected {
                return;
            }
        }
        panic!("run watch did not reach {expected:?}: {:?}; {:?}", self.run_watch, self.observed);
    }

    /// Prepare an adopted repository through the worker before starting Smith.
    #[must_use]
    pub fn with_repository(seed: u64, script: Script) -> Self {
        Self::configured(seed, script, true)
    }

    #[cfg(test)]
    pub(crate) fn signed_in_chat(seed: u64, script: Script) -> Self {
        use jig_domain_accounts::{Holder, Kind, Stored};
        let mut world = Self::chat(seed, script);
        let rows = world
            .store
            .rows
            .values()
            .filter_map(|row| {
                let engine::Record::Core(jig_domain_core::Record::Accounts(mut row)) = row.clone() else {
                    return None;
                };
                match &mut row {
                    Stored::Account { holder, .. } => *holder = Holder::Party(1),
                    Stored::Source { kind, .. } => *kind = Kind::SignIn,
                    Stored::Issued { .. } | Stored::Next { .. } | Stored::Facts { .. } => (),
                }
                Some(engine::Record::Core(jig_domain_core::Record::Accounts(row)))
            })
            .collect();
        world.store.seed(rows, Box::new([]));
        world.protocol.sign_in_sources.insert(1);
        world
    }

    /// Two real durable source identities belonging to one billing account.
    #[must_use]
    pub fn two_source_chat(seed: u64, script: Script) -> Self {
        use jig_domain_accounts::{Holder, Kind, Stored};
        let mut world = Self::chat(seed, script);
        let erases = world
            .store
            .rows
            .values()
            .filter_map(|row| {
                if let engine::Record::Core(jig_domain_core::Record::Accounts(_)) = row {
                    Some(row.key())
                } else {
                    None
                }
            })
            .collect();
        let rows = [
            Stored::Account {
                list: None,
                number: BILLING_ACCOUNT,
                provider: 1,
                holder: Holder::Deployment,
                place: 0,
                uses: None,
                subject: Box::new([]),
                display: Box::new([]),
            },
            Stored::Source {
                account: BILLING_ACCOUNT,
                number: FIRST_SOURCE,
                place: 0,
                kind: Kind::Key,
                name: Box::new([]),
                held: None,
            },
            Stored::Source {
                account: BILLING_ACCOUNT,
                number: SECOND_SOURCE,
                place: 1,
                kind: Kind::Key,
                name: Box::new([]),
                held: None,
            },
            Stored::Next { number: SECOND_SOURCE + 1 },
        ]
        .into_iter()
        .map(|row| engine::Record::Core(jig_domain_core::Record::Accounts(row)))
        .collect();
        world.store.seed(rows, erases);
        world
    }

    /// Feed the agent channel's notice through the worker's real process boundary.
    pub fn notice(&mut self, notice: worker::agent::Up) {
        self.lanes[0].process.notice(notice);
    }

    fn configured(seed: u64, script: Script, repository: bool) -> Self {
        Self::configured_with(seed, script, repository, config)
    }

    fn configured_with(seed: u64, script: Script, repository: bool, config: fn(u64) -> engine::Config) -> Self {
        Self::configured_limits(seed, script, repository, config, |_| {})
    }

    fn configured_limits(
        seed: u64,
        script: Script,
        repository: bool,
        config: fn(u64) -> engine::Config,
        limits: fn(&mut engine::Limits),
    ) -> Self {
        Self::configured_values(seed, script, repository, config(seed), limits)
    }

    fn configured_values(
        seed: u64,
        script: Script,
        repository: bool,
        config: engine::Config,
        limits: impl FnOnce(&mut engine::Limits),
    ) -> Self {
        Self::configured_case(seed, script, repository, config, limits, (repository_forge(seed), link::default_forge()))
    }

    fn configured_case(
        seed: u64,
        script: Script,
        repository: bool,
        config: engine::Config,
        limits: impl FnOnce(&mut engine::Limits),
        (forge, forge_binding): (Forge, temper_engine_service_vocabulary::settings::Forge),
    ) -> Self {
        let (mut config, mut bounds) = configured_parts(config, repository);
        limits(&mut bounds);
        for worker in &mut config.core.defaults.workers {
            worker.places = bounds.fleet.slots;
        }
        let bootstrap = temper_engine_domain_world::oracle::config::copy(&config);
        let mut limits = bounds;
        let mut worker_limits =
            if config.core.defaults.charters.len() > 1 { agreement::worker_limits(&limits) } else { worker_limits() };
        if !config.core.jobs.is_empty() {
            // One completed answer can remain on the link while the other slot advances the goal.
            worker_limits.host.slots = 2;
        }
        // Fit to the same charter allowance the worker and its agent receive.
        let receiving = worker_limits.host.charter_bytes.min(worker_limits.agent.charter_bytes);
        limits.assignment.charter_bytes = limits.assignment.charter_bytes.min(receiving);
        // The engine waits for a lost worker longer than it may take to stop.
        limits.fleet.grace = worker_limits.stop_bound.saturating_add(Duration::from_secs(1));
        assert!(engine::valid(&limits));
        assert!(worker::valid(&worker_limits));
        let kinds = close_job::worker_kinds(&config.core.jobs, &mut worker_limits);
        let store =
            temper_engine_domain_world::fixtures::restored_over(Store::with_limits(&limits), bootstrap, &limits);
        let mut ends = Ends::new(seed, OPENING);
        ends.restarted(Time::ZERO);
        Self {
            store_checks: temper_engine_domain_world::check::Run::new(jig_conformance::store_check::StoreChecks::one(
                seed,
            )),
            restart_config: temper_engine_domain_world::oracle::config::copy(&config),
            seed,
            checks: Checks::new(seed),
            inspections: inspection::Scratch::default(),
            ends,
            iteration: 0,
            finding: None,
            absence: absence::Controls::default(),
            account_case: None,
            workload: None,
            workload_faults: None,
            notes: notes::Party::default(),
            merge_job: None,
            prepare_job: None,
            close_job: None,
            scripts: VecDeque::new(),
            playback: None,
            parked: std::collections::BTreeMap::new(),
            period_budget: config.core.defaults.rules.period_spend,
            account_generation: None,
            account_read: None,
            goal_branch: false,
            creating: jig_test_profile::fixtures::Creating::new(&config.core, limits.tasks.tree_tasks),
            work_start: work_start::Party::default(),
            chat_flags: chat_flags(&config),
            root: engine::Domain::new(config, &limits).expect("valid engine configuration"),
            env: Env { now: Time::ZERO, wall: Wall::EPOCH, limits },
            root_out: Queue::uncapped(),
            root_events: opening_events(&forge_binding),
            store,
            party: signed_in_party(b"@system"),
            protocol: Protocol::default(),
            lanes: vec![Lane::new(CHANNEL, 0, seed, script, worker_limits, kinds)],
            replay: None,
            inspecting_runs: std::collections::BTreeMap::new(),
            adoption: if repository { Adoption::Pending } else { Adoption::Without },
            funded: false,
            opened: false,
            forge,
            forge_binding,
            repository_name: b"org/repo".as_slice().into(),
            walk: None,
            observed: Observed::default(),
            run_watch: None,
        }
    }

    fn replace_root(&mut self, config: engine::Config) {
        self.store_checks
            .replace_config(&mut self.restart_config, temper_engine_domain_world::oracle::config::copy(&config));
        self.root = engine::Domain::new(config, &self.env.limits).expect("restart configuration");
        // The credential source reports its generation after every start;
        // the root keeps no credential validity across a restart.
        self.funded = false;
    }

    /// Offer one input through admission; one the journal cannot take
    /// returns to the back of the queue.
    fn root_step(&mut self, event: engine::Event) {
        if let Err(event) = engine::try_step(&mut self.root, &self.env, event) {
            self.root_events.push_back(event);
        }
        engine::release(&mut self.root, &self.env, &mut self.root_out);
        while let Some(request) = self.root_out.pop() {
            self.root_request(request);
        }
        self.root.reclaim();
    }

    /// One step of a loop that waits for something to happen: the next grid tick, or, where
    /// the whole world is frozen until a deadline, the grid tick at that deadline, as
    /// `landing_tick` takes it. A loop that counts ticks keeps `tick`.
    pub(crate) fn wait_tick(&mut self) {
        let until = self.landing_patience();
        self.landing_tick(until);
    }

    /// `wait_tick`, a finding returned.
    fn try_wait_tick(&mut self) -> Result<(), String> {
        let until = self.landing_patience();
        self.try_landing_tick(until).map(drop)
    }

    /// How many iterations the world has driven.
    #[must_use]
    pub fn iterations(&self) -> u64 {
        self.iteration
    }

    /// Drive one domain iteration and the independently observed IO terminals.
    pub fn tick(&mut self) {
        self.try_tick().unwrap_or_else(|finding| panic!("{finding}"));
    }

    /// A store refusal is a run finding, before any peer sees the commit.
    pub fn try_tick(&mut self) -> Result<(), String> {
        self.try_move_to(self.env.now.saturating_add(TICK))?;
        self.tick_at_now()
    }

    fn tick_at_now(&mut self) -> Result<(), String> {
        if let Some(finding) = &self.finding {
            return Err(finding.clone());
        }
        self.iteration += 1;
        let result = self.checks.step(self.env.now, self.iteration);
        self.keep_finding(result)?;
        self.env.wall = Wall::from_nanos(self.env.now.as_nanos());
        for lane in &mut self.lanes {
            lane.worker_env.now = self.env.now;
            lane.worker_env.wall = self.env.wall;
        }
        self.absence_clock();
        if self.absence.engine_running {
            if !self.funded && self.root.ready() {
                self.funded = true;
                self.fund();
            }
            if let Some(event) = self.workload_close_reply().or_else(|| self.root_events.pop_front())
                && let Some(event) = self.current_workload_request(event)
            {
                self.root_step(event);
            }
            let previous = self.store.applied;
            let committed = self.store.tick(false).expect("calm store");
            self.check_commit(previous)?;
            if let Some(number) = committed {
                self.root_step(engine::Event::Store(engine::StoreInput::Committed { number, fill: 0 }));
            }
            // Give train formation an engine turn after the latch opens and before checking for wakes.
            self.release_workload_train();
            engine::fire(&mut self.root, &self.env);
            for pass in 0..32 {
                if pass == 0 {
                    engine::release(&mut self.root, &self.env, &mut self.root_out);
                } else {
                    temper_engine_domain_world::poll(&mut self.root, &self.env, &mut self.root_out);
                }
                // A continuation can stage an immediate read without releasing it yet.
                if self.root_out.is_empty() && pass > 0 && !self.root.immediate_outputs_pending() {
                    break;
                }
                while let Some(request) = self.root_out.pop() {
                    self.root_request(request);
                }
            }
            if !self.opened && self.root.ready() {
                self.opened = true;
                self.ends.opened(self.env.now);
            }
        }
        if self.absence.engine_running
            && self.opened
            && (self.adoption != Adoption::Pending || self.party.sign_in.is_none())
            && self.work_start_ready()
            && let Some(up) = self.party.tick(self.env.now)
        {
            self.party_request(up);
        }
        self.account_party();
        // A surviving worker keeps driving its hello while the engine reopens.
        if (self.opened || self.absence.enabled || self.workload_faults.is_some()) && self.absence.worker_running {
            for lane in 0..self.lanes.len() {
                self.worker_tick(lane);
            }
        }
        self.account_clock();
        for lane in &mut self.lanes {
            let mut around = Around {
                now: self.env.now,
                events: &mut lane.worker_events,
                observed: &mut self.observed,
                disk: &mut lane.disk,
                store: &self.store,
                assignment: lane.assignment.as_deref(),
                repository: self.adoption != Adoption::Without,
                playback: self.playback.as_ref(),
                merge_hook_story: self.merge_job.is_some() || self.prepare_job.is_some(),
            };
            lane.process.tick(lane.worker_env.now, &mut around);
        }
        self.account_observe();
        self.workload_tick();
        let result = self.workload_fault_tick();
        self.keep_finding(result)?;
        for lane in &mut self.lanes {
            lane.worker.reclaim();
        }
        self.root.reclaim();
        let result = self.ends.step(self.env.now, &self.store);
        self.keep_finding(result)?;
        if self.engine_quiet() {
            let result = self.composed_checks();
            self.keep_finding(result)?;
        }
        Ok(())
    }

    fn keep_finding(&mut self, result: Result<(), String>) -> Result<(), String> {
        if self.finding.is_none() {
            self.finding = result.err();
        }
        self.finding.clone().map_or(Ok(()), Err)
    }

    fn engine_quiet(&self) -> bool {
        self.absence.engine_running
            && self.root_events.is_empty()
            && !self.workload_close_waiting()
            && self.root_out.is_empty()
            && self.store.idle()
            && self.root.quiescent()
            && self.root.next_deadline(&self.env).is_none_or(|due| due > self.env.now)
    }

    /// Visit retained bounds before a story's jump or the next grid tick.
    fn try_move_to(&mut self, at: Time) -> Result<(), String> {
        assert!(at >= self.env.now, "the story clock moves forward");
        let at = self.workload_fetch_deadline().map_or(at, |deadline| at.min(deadline));
        if let Some(finding) = &self.finding {
            return Err(finding.clone());
        }
        while let Some(bound) = self.checks.next_bound().filter(|bound| *bound < at) {
            if bound < self.env.now {
                let result = self.checks.step(self.env.now, self.iteration);
                self.keep_finding(result)?;
            }
            self.env.now = bound;
            let mut drained = false;
            for _ in 0..STEPS {
                self.tick_at_now()?;
                if self.engine_quiet() {
                    drained = true;
                    break;
                }
            }
            if !drained {
                let finding = format!(
                    "seed {}: at {} ns, iteration {}: engine bound drain: immediate work did not drain in {STEPS} steps",
                    self.seed,
                    bound.as_nanos(),
                    self.iteration
                );
                return self.keep_finding(Err(finding));
            }
            if self.checks.next_bound().is_some_and(|next| next <= bound) {
                let result = self.checks.step(at, self.iteration);
                self.keep_finding(result)?;
            }
        }
        self.env.now = at;
        Ok(())
    }

    /// The same time limit as the landing stories' `STEPS` one-millisecond turns.
    fn landing_patience(&self) -> Time {
        self.env.now.saturating_add(Duration::from_nanos(TICK.as_nanos().saturating_mul(STEPS)))
    }

    /// Wait for a landing story on the same grid, without driving a frozen world
    /// once per millisecond. `try_move_to` still visits retained check bounds.
    fn landing_tick(&mut self, until: Time) -> bool {
        self.try_landing_tick(until).unwrap_or_else(|finding| panic!("{finding}"))
    }

    /// `landing_tick`, a store refusal or referee finding returned.
    fn try_landing_tick(&mut self, until: Time) -> Result<bool, String> {
        let now = self.env.now;
        if now >= until {
            return Ok(false);
        }
        let mut next = now.saturating_add(TICK).min(until);
        if self.opened
            && self.funded
            && !self.absence.enabled
            && self.account_case.is_none()
            && self.workload.is_none()
            && self.workload_faults.is_none()
            && self.party.quiescent()
            && self.lanes.iter().all(|lane| {
                lane.worker_events.is_empty()
                    && lane.worker_out.is_empty()
                    && !lane.worker.is_ready()
                    && lane.process.idle_for_landing_wait()
            })
            && self.engine_quiet()
        {
            let wake = self
                .lanes
                .iter()
                .filter_map(|lane| lane.worker.next_deadline())
                .chain(self.root.next_deadline(&self.env))
                .min()
                .unwrap_or(until);
            let ticks = wake.saturating_since(now).as_nanos().div_ceil(TICK.as_nanos()).max(1);
            next = now.saturating_add(Duration::from_nanos(ticks.saturating_mul(TICK.as_nanos()))).min(until);
        }
        self.try_move_to(next).and_then(|()| self.tick_at_now())?;
        Ok(true)
    }

    /// Jump controlled time through the engine's retained bounds.
    pub fn jump(&mut self, duration: Duration) {
        self.try_move_to(self.env.now.saturating_add(duration)).unwrap_or_else(|finding| panic!("{finding}"));
    }

    pub fn store_checks(&mut self, checks: jig_conformance::store_check::StoreChecks) {
        self.store_checks = temper_engine_domain_world::check::Run::new(checks);
    }

    #[must_use]
    pub fn store_check_counts(&self) -> &jig_conformance::store_check::StoreChecks {
        self.store_checks.counts()
    }

    fn check_commit(&mut self, previous: u64) -> Result<(), String> {
        self.store_checks.committed(&self.store, &self.restart_config, &self.env, previous)
    }

    pub fn finish_store_checks(&mut self) -> Result<(), String> {
        self.store_checks.finish(&self.restart_config)
    }

    /// Advance controlled time, driving both roots and the process at each tick.
    pub fn advance(&mut self, duration: Duration) {
        let until = self.env.now.saturating_add(duration);
        while self.landing_tick(until) {}
    }

    /// The deployment's first period and its git identity's credential, from
    /// outside the root (domain/root-translation.md, 2.1).
    fn fund(&mut self) {
        let period = engine::PartyInput::Period { project: 1, period: 1, budget: self.period_budget, next: None };
        self.root_events.push_back(engine::Event::Party(period));
        let identity = engine::Event::Credential {
            number: self.forge_binding.identity,
            generation: 1,
            valid: Duration::from_secs(3600),
        };
        self.root_events.push_back(identity);
    }

    fn worker_tick(&mut self, at: usize) {
        self.workload_cut_fetch(at);
        let lane = &mut self.lanes[at];
        if let Some(event) = lane.worker_events.pop_front() {
            worker::step(&mut lane.worker, &lane.worker_env, event, &mut lane.worker_out);
        }
        if lane.worker.is_due(lane.worker_env.now) {
            worker::fire(&mut lane.worker, &lane.worker_env, &mut lane.worker_out);
        }
        for _ in 0..16 {
            let lane = &mut self.lanes[at];
            if !lane.worker.is_ready() {
                break;
            }
            worker::resume(&mut lane.worker, &lane.worker_env, &mut lane.worker_out);
            self.worker_requests(at);
        }
        self.worker_requests(at);
    }

    fn worker_requests(&mut self, at: usize) {
        while let Some(request) = self.lanes[at].worker_out.pop() {
            self.worker_request(at, request);
        }
    }

    /// Finish one activation, including its worker answer and committed ACK.
    pub fn run(&mut self) {
        self.try_run().unwrap_or_else(|finding| panic!("{finding}"));
    }

    /// Run with the first referee finding returned for the check's own tests.
    pub fn try_run(&mut self) -> Result<(), String> {
        for _ in 0..STEPS {
            self.try_wait_tick()?;
            if self.lanes[0].process.answered.is_some()
                && self.party.quiescent()
                && self.observed.answers != 0
                && self.observed.gone != 0
                && self.lanes[0].worker_events.is_empty()
                && self.root_events.is_empty()
                && !self.committing()
                && self.root.quiescent()
            {
                let result = self.ends.close(self.env.now, &self.store);
                return self.keep_finding(result);
            }
        }
        let result = self.ends.close(self.env.now, &self.store);
        self.keep_finding(result)?;
        self.keep_finding(Err(format!(
            "composed run did not settle: {:?}; answered={:?}; adoption={:?}; party={:?}; task={:?}; agent_prompts={:?}",
            self.observed,
            self.lanes[0].process.answered,
            self.adoption,
            self.party.replies,
            self.lanes[0].assignment.as_ref().map(|assignment| assignment.task),
            (!self.lanes[0].process.prepared()).then(|| self.agent().prompts().len())
        )))
    }

    /// Whether the store has commits not yet applied.
    fn committing(&self) -> bool {
        !self.store.pending.is_empty()
    }

    /// Resume a parked activation from concrete history whose bytes the
    /// engine made durable and returned through the worker's next start.
    pub fn resume(&mut self, words: &[u8], script: Script) {
        self.lanes[0].process.resume(script);
        let ask = parties::Ask::Say { task: parties::Task::Last, words: words.into(), release: None };
        self.act(ask, [44; 16]);
    }

    /// Release withheld store terminals in their independently retained order.
    pub fn release_commits(&mut self) {
        while let Some(number) = self.store.release_held() {
            self.root_events.push_back(engine::Event::Store(engine::StoreInput::Committed { number, fill: 0 }));
        }
    }

    /// Add a new authenticated action to the independent party.
    pub fn act(&mut self, ask: parties::Ask, key: [u8; 16]) {
        self.party.extend(Box::new([parties::Act::Request { key, ask }]));
    }

    /// A notice crosses worker output, link, engine input and durable acknowledgement.
    /// Each boundary may have a complete output cohort queued ahead of it.
    #[must_use]
    pub fn notice_steps(&self) -> u32 {
        const BOUNDARIES: u32 = 4;
        // One process notice crosses its channel, the worker root and link;
        // allow the peer driver's 1,000 settling steps at each boundary.
        const WORKER_NOTICE_STEPS: u32 = 3 * 1_000;
        // Steps for one complete root output cohort queued ahead of the notice at a boundary.
        const ROOT_COHORT_STEPS: u32 = 22;
        BOUNDARIES * (WORKER_NOTICE_STEPS + ROOT_COHORT_STEPS)
    }

    /// Wait until the process receives the first Smith host operation.
    pub fn until_call(&mut self) {
        for _ in 0..10000 {
            self.wait_tick();
            if self.lanes[0].process.called() {
                return;
            }
        }
        panic!("Smith host call did not arrive");
    }

    #[must_use]
    pub fn agent(&self) -> &Agent {
        self.lanes[0].process.agent()
    }

    #[must_use]
    pub fn assignment(&self) -> &ObservedRun {
        self.lanes[0].assignment.as_ref().expect("committed assignment")
    }

    fn chat_request(&self, project: u32, words: &[u8]) -> jig_domain_people::PartyIntent {
        let intent = walking::configured_chat(
            &self.creating,
            &self.store.rows,
            self.env.limits.tasks.tree_tasks,
            project,
            words,
        );
        let project = intent.project();
        let Some(jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(mut batch) }) =
            intent.ops.into_boxed().into_iter().next()
        else {
            unreachable!("chat creates a task")
        };
        if self.lanes.len() > 1 {
            // Neither chat may reserve all of their shared party's period.
            batch[0].budget = people::Budget::AsAllowed { cap: Some(two_workers::CHAT_SPEND) };
        }
        if self.account_generation.is_some() {
            batch[0].authority.delegation.depth = 1;
            batch[0].authority.delegation.tasks = 1;
        }
        if !self.scripts.is_empty() {
            agreement::quiet(&mut batch[0]);
            if self.account_generation.is_some() {
                batch[0].wake.as_mut().expect("chat wake policy").results = people::ResultsWake::LastOrFailure;
            }
            if self.merge_job.as_ref().is_some_and(|story| story.row == merge_job::Row::Clean) {
                batch[0].wake.as_mut().expect("goal wake policy").results = people::ResultsWake::LastOrFailure;
            }
        }
        if self.goal_branch {
            batch[0].tracked = Some(1);
            batch[0].symbols = Box::new([people::Symbol { connector: 1, symbol: 1 }]);
        }
        // As jig_client::shapes::chat does, copy the chat's flags into Create.
        batch[0].flags.conversation = self.chat_flags.conversation;
        batch[0].flags.ended_by = match self.chat_flags.ended_by {
            tasks::EndedBy::Result => people::EndedBy::Result,
            tasks::EndedBy::Requester => people::EndedBy::Requester,
            tasks::EndedBy::Standing => people::EndedBy::Standing,
            tasks::EndedBy::Closer(closer) => {
                batch[0].flags.conversation = false;
                batch[0].label = 2;
                people::EndedBy::Closer(people::Closer { connector: closer.connector, code: closer.code })
            }
        };
        jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(project),
            jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(batch) },
        )
    }

    fn party_request(&mut self, request: parties::Up) {
        let event = match request {
            parties::Up::SignIn { to, provider, subject } => engine::Event::Party(engine::PartyInput::SignedIn {
                until: None,
                held: None,
                reply_to: ReplyTo::new(Token::new(to)),
                identity: people::Identity {
                    key: people::IdentityKey { provider, subject },
                    login: Box::from(&b"person"[..]),
                    name: Box::from(&b"Person"[..]),
                },
            }),
            parties::Up::Request { to, sign_in, project, key, ask } => {
                if let parties::Ask::Chat { words } = &ask
                    && let Some(request) = self.work_start.entry.take().or_else(|| self.account_start(words))
                {
                    self.send_work_start(to, sign_in, project, key, request);
                    return;
                }
                let ask = match ask {
                    parties::Ask::Chat { words } => self.chat_request(project, &words),
                    parties::Ask::Say { task: parties::Task::Number(task), words, release } => {
                        say(project, task, words, release)
                    }
                    parties::Ask::Stop { task: parties::Task::Number(task), reason } => {
                        jig_domain_people::PartyIntent::one(
                            jig_domain_contract::requests::ApplicationScope::Project(project),
                            jig_domain_contract::ops::Op::Stop { task, reason },
                        )
                    }
                    parties::Ask::Cancel { task: parties::Task::Number(task), grace } => {
                        jig_domain_people::PartyIntent::one(
                            jig_domain_contract::requests::ApplicationScope::Project(project),
                            jig_domain_contract::ops::Op::Cancel {
                                task,
                                grace,
                                reason: b"Close the chat.".as_slice().into(),
                            },
                        )
                    }
                    parties::Ask::Decision { proposer: parties::Proposer::Task(task), proposal, accept } => {
                        jig_domain_people::PartyIntent::one(
                            jig_domain_contract::requests::ApplicationScope::Project(people::DEPLOYMENT),
                            jig_domain_contract::ops::Op::DecideProposal {
                                proposer: people::Proposer::Task(task),
                                proposal,
                                decision: if accept {
                                    people::ProposalDecision::Accept
                                } else {
                                    people::ProposalDecision::Reject { reason: Box::default() }
                                },
                                running: Some(people::Running::Stays),
                            },
                        )
                    }
                    other @ (parties::Ask::Close { .. }
                    | parties::Ask::Cancel { .. }
                    | parties::Ask::SeeResults { .. }
                    | parties::Ask::SeeConversation { .. }
                    | parties::Ask::Goal { .. }
                    | parties::Ask::Say { .. }
                    | parties::Ask::Stop { .. }
                    | parties::Ask::Release { .. }
                    | parties::Ask::Take { .. }
                    | parties::Ask::Choose { .. }
                    | parties::Ask::Decide { .. }
                    | parties::Ask::Decision { .. }) => panic!("unscripted party request: {other:?}"),
                };
                engine::Event::Party(engine::PartyInput::Act {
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
                    kinds: Box::new([]),
                })
            }
        };
        self.root_events.push_back(event);
    }

    fn store_request(&mut self, request: engine::StoreRequest) {
        match request {
            engine::StoreRequest::Catalogue { .. } => {}
            engine::StoreRequest::Checkpoint { token } => {
                let answer = self.store.checkpoint(token);
                self.root_events.push_back(engine::Event::Store(answer));
            }
            engine::StoreRequest::Switch => {
                let answer = self.store.switch();
                self.root_events.push_back(engine::Event::Store(answer));
            }
            engine::StoreRequest::Commit { number, writes } => {
                self.workload_blame_writes(&writes);
                let delay = u32::try_from(self.seed % 3).expect("small seeded delay");
                self.store.submit(number, writes, delay);
            }
            engine::StoreRequest::PartRead { waiter, range } => {
                let result = self.store.read(range);
                self.root_events.push_back(engine::Event::Store(engine::StoreInput::PartLoaded { waiter, result }));
            }
            engine::StoreRequest::Engine(
                engine_store::Out::Switch | engine_store::Out::Load { range: engine_store::Range::Start { .. }, .. },
            ) => {
                unreachable!("start requests use the bounded page and switch adapter");
            }
            engine::StoreRequest::Engine(engine_store::Out::Load {
                load,
                range:
                    range @ (engine_store::Range::Read(_)
                    | engine_store::Range::Record(_)
                    | engine_store::Range::Proposal { .. }
                    | engine_store::Range::Output { .. }
                    | engine_store::Range::Notes(_)),
            }) => {
                let result = self.store.load(range);
                self.root_events.push_back(engine::Event::Store(engine::StoreInput::Engine(
                    engine_store::In::Loaded { load, result },
                )));
            }
            engine::StoreRequest::Engine(engine_store::Out::Load {
                load,
                range: engine_store::Range::Window { task, from },
            }) => {
                self.root_events.extend(
                    self.store
                        .window(load, task, from)
                        .into_iter()
                        .map(|answer| engine::Event::Store(engine::StoreInput::Engine(answer))),
                );
            }
            engine::StoreRequest::Load { owner, range, after, most, .. } => {
                let (rows, next) = self.store.page(&range, after.as_ref(), most);
                self.root_events.push_back(engine::Event::Store(engine::StoreInput::Loaded { owner, rows, next }));
            }
        }
    }

    /// One root output: the protocol layer's hand-outs first, then the
    /// store, the forge, and deliveries to the worker and the party.
    fn root_request(&mut self, request: engine::Request) {
        let request = temper_engine_domain_world::protocol::Protocol::wire_output(request);
        if let Some(events) = self.provider_account(&request) {
            self.root_events.extend(events);
            return;
        }
        let request = match self.play(request) {
            Ok(events) => {
                self.root_events.extend(events);
                return;
            }
            Err(request) => *request,
        };
        match request {
            engine::Request::Restarting { wait } => {
                assert!(!self.absence.drained, "the word precedes the close");
                if self.absence.link_joined {
                    self.absence.told = Some(wait);
                }
            }
            engine::Request::LayPlayground(_) => panic!("this world does not lay playgrounds"),
            engine::Request::Drained => self.absence.drained = true,
            engine::Request::Busy(event) => {
                // The drain returns an undecided forge reply to its owner. This
                // fake has no connection queue: the reopened root reads again.
                assert!(self.absence.enabled, "a scripted engine drain");
                assert!(
                    matches!(
                        *event,
                        temper_engine_domain_forge::Event::Client(skein_forge_client::Event::Answered { .. })
                    ),
                    "only the fake forge's replies can be returned"
                );
            }
            engine::Request::Worker(engine::WorkerRequest::Settings(_))
            | engine::Request::Party(engine::PartyRequest::Catalogue { .. })
            | engine::Request::Start { .. }
            | engine::Request::StartRefused { .. } => {}
            engine::Request::ToChild(released) => self.root_events.push_back(engine::Event::Released(released)),
            engine::Request::Store(request) => self.store_request(request),
            engine::Request::Forge { call, repository, op } => self.forge(call, repository, &op),
            engine::Request::Worker(engine::WorkerRequest::Deliver(delivery))
            | engine::Request::Party(engine::PartyRequest::Deliver(delivery)) => self.delivery(delivery),
            engine::Request::Party(engine::PartyRequest::RunText {
                watcher,
                turn,
                from,
                to,
                text,
                cut,
                call,
                writing,
            }) => {
                assert_eq!(watcher, RUN_WATCH);
                let watch = self.run_watch.as_mut().expect("a run watch");
                assert_eq!(usize::try_from(from).expect("bounded offset"), watch.text.len());
                assert_eq!(usize::try_from(to).expect("bounded offset"), watch.text.len() + text.len());
                assert!(call.is_none() && writing.is_none(), "the reply contains text only");
                assert!(!cut, "the short reply fits the stream buffer");
                let name = (turn.attempt, turn.turn, turn.retry);
                if let Some(previous) = watch.turn {
                    assert_eq!(previous, name, "one reply turn");
                }
                watch.turn = Some(name);
                watch.text.extend_from_slice(&text);
                self.root_events.push_back(engine::Event::Party(engine::PartyInput::StreamDelivered { watcher }));
            }
            engine::Request::Stop => panic!("engine stopped: {:?}", self.root.start_stop()),
            other @ (engine::Request::Worker(engine::WorkerRequest::Host(_))
            | engine::Request::Party(
                engine::PartyRequest::SignInRefused { .. } | engine::PartyRequest::WatchRefused { .. },
            )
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
            | engine::Request::Unsettled(_)) => panic!("unscripted engine output: {other:?}"),
        }
    }

    /// The protocol layer's part: the engine's host calls decoded and their
    /// answers rendered, ended answers' outcomes read, by `link`; accounts
    /// and core reads as the engine world's protocol plays them.
    #[expect(clippy::too_many_lines, reason = "the protocol dispatcher lists every host delivery beside settings")]
    fn play(&mut self, request: engine::Request) -> Result<Vec<engine::Event>, Box<engine::Request>> {
        let event = match request {
            // Party reads, like internal walks, use this world's store rather
            // than the engine world's scripted read terminal.
            request @ engine::Request::Store(engine::StoreRequest::Engine(_)) => return Err(Box::new(request)),
            engine::Request::Worker(engine::WorkerRequest::Host(host_request)) => match *host_request {
                engine::HostRequest::SettingsNote { to, call, body } => {
                    return Ok(vec![temper_engine_service_vocabulary::tools::settings_note(
                        to,
                        *call,
                        &body,
                        &self.root.catalogue(),
                    )]);
                }
            },
            engine::Request::Worker(engine::WorkerRequest::Deliver(Delivery::Host(delivery))) => match *delivery {
                engine::HostDelivery::Asked { asking, answer, refused_at_fence } => {
                    temper_engine_service_vocabulary::translate::asked(
                        asking,
                        answer,
                        refused_at_fence,
                        &temper_protocol_worker_wire::v1::CEILINGS,
                    )
                }
                engine::HostDelivery::FileAskRefused { asking } => {
                    let down = temper_engine_service_vocabulary::translate::refused_file_ask(
                        asking,
                        &temper_protocol_worker_wire::v1::CEILINGS,
                    );
                    self.delivery(Delivery::Link { channel: asking.channel, down });
                    return Ok(Vec::new());
                }
                engine::HostDelivery::Render { to, answer, tool, key, read, job, page, ask, .. } => {
                    engine::WorkerInput::RenderedHostCall {
                        to,
                        answer: link::render(
                            &answer,
                            &tool,
                            self.env.limits.call_answer_bytes,
                            key.task,
                            self.lanes[0].worker_env.limits.reply_bytes,
                            read.as_deref(),
                            job,
                            page,
                            ask,
                        ),
                    }
                }
                engine::HostDelivery::Ways { to, from, room, answer } => {
                    return Ok(vec![temper_engine_service_vocabulary::tools::render_ways(to, &answer, from, room)]);
                }
                engine::HostDelivery::See { to, line, from, page, answer } => {
                    let (body, error) = temper_engine_smith::see_answer(
                        &line,
                        from,
                        page.as_ref(),
                        &answer,
                        &self.root.catalogue(),
                        self.env.limits.call_answer_bytes.saturating_sub(3),
                        temper_engine_smith::ForgeReadBounds::STOCK,
                    )
                    .into_parts();
                    engine::WorkerInput::RenderedHostCall {
                        to,
                        answer: jig_domain_core::SettledAnswer::Host { body, error },
                    }
                }
                engine::HostDelivery::Settings {
                    to,
                    answer,
                    repositories,
                    people,
                    forge_people,
                    offer,
                    application,
                    from,
                    requested,
                } => {
                    let (body, error) = temper_engine_smith::settings_repository_answer(
                        &answer,
                        from,
                        requested,
                        &self.root.catalogue(),
                        application.as_ref(),
                        &repositories,
                        &people,
                        &forge_people,
                        &offer,
                        self.env.limits.call_answer_bytes.saturating_sub(8),
                    )
                    .into_parts();
                    engine::WorkerInput::RenderedHostCall {
                        to,
                        answer: jig_domain_core::SettledAnswer::Host { body, error },
                    }
                }
                other @ (engine::HostDelivery::Answer { .. } | engine::HostDelivery::Message { .. }) => {
                    panic!("unscripted delivery answer: {other:?}")
                }
            },
            other @ (engine::Request::Store(_)
            | engine::Request::Worker(_)
            | engine::Request::Party(_)
            | engine::Request::Forge { .. }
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
            | engine::Request::ToChild(_)
            | engine::Request::Busy(_)
            | engine::Request::Unsettled(_)
            | engine::Request::Restarting { .. }
            | engine::Request::Start { .. }
            | engine::Request::StartRefused { .. }
            | engine::Request::LayPlayground(_)
            | engine::Request::Drained
            | engine::Request::Stop) => return self.protocol.play(other),
        };
        Ok(vec![engine::Event::Worker(event)])
    }

    fn forge(&mut self, call: Token, repository: skein_forge::api::Repository, op: &skein_forge::api::Op) {
        use skein_forge::api::{Op, Read};
        if (self.merge_job.is_some() || self.close_job.is_some())
            && let Op::Read(Read::File { head, path, .. }) = op
            && (path.as_ref() == b".temper/hooks" || path.starts_with(b".temper/hooks/"))
        {
            assert!(
                self.home_hook_revision_read(*head, path),
                "the worker finds hook executables in its checkout, not through the forge: {op:?}"
            );
        }
        if self.is_close_hook_story()
            && let Op::Read(Read::Compare { before, after }) = op
        {
            self.close_hook_plan_comparison(*before, *after);
        }
        if self.is_close_hook_story()
            && let Op::Write(skein_forge::api::Write::CreateBranch { branch, .. }) = op
            && branch.as_ref() == b"temper/1/g1"
        {
            self.close_hook_restore_plan_hold();
        }
        if self.hold_workload_close(call, repository, op) {
            return;
        }
        let reply = self.forge_event(call, repository, op);
        let notice = match (&reply, op) {
            (engine::Event::Forge(event), Op::Write(skein_forge::api::Write::OpenPull { .. }))
                if self.work_start.pull_news =>
            {
                match event.as_ref() {
                    temper_engine_domain_forge::Event::Client(skein_forge_client::Event::Answered {
                        result: Ok(skein_forge::api::Answer::Created(number)),
                        ..
                    }) => Some(*number),
                    _ => None,
                }
            }
            _ => None,
        };
        self.workload_forge_reply(op, reply);
        if let Some(number) = notice {
            let hint = skein_forge::api::Hint { repository, change: skein_forge::api::Change::Item(number), key: None };
            self.root_events
                .push_back(engine::Event::Forge(Box::new(temper_engine_domain_forge::Event::Hint { hint })));
        }
        self.workload_forge_answer(op);
    }

    fn home_hook_revision_read(&self, head: skein_forge::api::Commit, path: &[u8]) -> bool {
        use temper_fake_checkout::git::Remote;
        let tip = self.forge.branch(b"org/repo", b"main").expect("home landing tip");
        // The home revision reads
        // the pinned hooks listing and its listed config, never a hook executable.
        head == temper_engine_forge_world::translate::commit(tip)
            && (path == b".temper/hooks"
                || (path == b".temper/hooks/config.toml" && self.forge.tree(tip).contains_key(path)))
    }

    fn forge_event(
        &mut self,
        call: Token,
        repository: skein_forge::api::Repository,
        op: &skein_forge::api::Op,
    ) -> engine::Event {
        assert_eq!(repository.forge, self.forge_binding.number);
        let expected = self.walk.as_ref().map_or(temper_engine_forge_world::REPO.repository, |walk| walk.repository);
        assert!(repository.repository == 0 || repository.repository == expected);
        self.forge.at(self.env.now);
        let config = self.workload_forge_call(op);
        let client = &self.env.limits.forge.client;
        let located = temper_engine_forge_world::translate::locate_name(op);
        let name = located.as_deref().unwrap_or(&self.repository_name);
        let raw = api::op(op, client);
        let reopen = self.workload_reopen_point(name, &raw);
        let mut result = match self.forge.api_configured(name, self.forge_binding.user, raw, config) {
            Ok(answer) => {
                let mut answer = api::answer(op, answer, client);
                if let Ok(skein_forge::api::Answer::Run(run)) = &mut answer {
                    let Ok(fake::Answer::Jobs(jobs)) =
                        self.forge.api(name, self.forge_binding.user, fake::Op::Read(fake::Read::Jobs { run: run.id }))
                    else {
                        panic!("run jobs")
                    };
                    run.jobs = api::run_jobs(jobs);
                }
                if let Ok(answer) = &answer
                    && skein_forge::measure::answer(answer).expect("fake answer size") > u64::from(client.answer_bytes)
                {
                    Err(skein_forge::api::Error::TooLarge(skein_forge::api::Excess::unnamed()))
                } else {
                    answer
                }
            }
            Err(error) => Err(api::error(
                error,
                skein_fake_forge_domain::time(&temper_worker_checkout_world::forge::config(), self.env.now),
            )),
        };
        let moves = self.forge.moves();
        if let Some((number, before)) = reopen {
            self.workload_reopen_after_close(number, before);
        }
        match &mut result {
            Ok(skein_forge::api::Answer::Pull(pull)) => self.workload_base_behind_reply(op, pull),
            Ok(skein_forge::api::Answer::Merged(to))
                if matches!(
                    op,
                    skein_forge::api::Op::Write(skein_forge::api::Write::Merge {
                        how: skein_forge::api::MergeHow::Style | skein_forge::api::MergeHow::FastForwardOnly,
                        ..
                    })
                ) =>
            {
                self.workload_base_advance(&moves, *to);
            }
            _ => {}
        }
        engine::Event::Forge(Box::new(temper_engine_domain_forge::Event::Client(skein_forge_client::Event::Answered {
            free: 0,
            rate: None,
            call,
            cost: 1,
            result,
        })))
    }

    fn lane(&self, channel: Token) -> usize {
        self.lanes.iter().position(|lane| lane.channel == channel).expect("known worker channel")
    }

    fn assigned(&mut self, channel: Token, assignment: ObservedRun) {
        let at = self.lane(channel);
        self.absence_admitted();
        if self.merge_job.is_some() {
            self.prepare_clean_goal(assignment.task);
        }
        if let Some(story) = &mut self.merge_job {
            if story.row == merge_job::Row::Clean {
                // One process serves the world's agents. Its answer must cross
                // the worker before the next assignment selects another one.
                if self.lanes[0].assignment.is_some() && !story.clean_answered {
                    assert!(story.pending.is_none(), "one next agent");
                    story.pending = Some((channel, assignment));
                    return;
                }
                story.clean_answered = false;
            }
            // The goal's wait must cross the worker before its producer uses
            // this story's single concrete process.
            if self.lanes[0].assignment.as_ref().is_some_and(|previous| previous.task == 1)
                && self.lanes[0].process.answered.is_none()
                && !self.lanes[0].process.prepared()
            {
                assert!(story.pending.is_none(), "one next agent");
                story.pending = Some((channel, assignment));
                return;
            }
            // This story ends when the resolution is made, before its agent runs.
            if assignment.task > 5 {
                return;
            }
            if assignment.task == 5 && story.held.is_none() && story.base.is_none() {
                story.pending = Some((channel, assignment));
                return;
            }
        }
        let live = Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Live(assignment.task)));
        assert!(self.store.rows.contains_key(&live), "assignment follows durable task");
        if self.playback.is_none() {
            self.bind_review_script();
        }
        self.absence_assignment(&assignment);
        let followed = self.lanes.len() > 1 && self.follow_parked(at, assignment.task);
        if !followed && at == 0 && !self.workload_assignment(&assignment) && !self.account_assignment(&assignment) {
            self.select_process(assignment.task);
        }
        if self.account_generation.is_some() && assignment.task == 2 {
            self.lanes[0].process.wire = true;
            self.lanes[0].process.clocked = true;
        }
        self.observed.assignments += 1;
        let repositories = usize::from(self.adoption != Adoption::Without);
        assert_eq!(assignment.workspace.repositories.len(), repositories);
        let observed = assignment.clone();
        let (hub, items) =
            link::assignment(assignment, self.forge_binding.clone(), self.env.limits.assignment.charter_bytes);
        if self.run_watch.is_some() && self.absence_watch_needed() {
            self.root_events.push_back(engine::Event::Party(engine::PartyInput::WatchRun {
                watcher: RUN_WATCH,
                sign_in: self.party.sign_in.expect("authenticated party"),
                task: observed.task,
                turn: None,
                offset: 0,
            }));
        }
        self.lanes[at].worker_events.push_back(worker::Event::Assign { assignment: hub, items: Ok(items) });
        self.inspecting_runs.insert(
            (observed.task, observed.attempt),
            observed.workspace.repositories.iter().all(|repository| repository.push.is_none()),
        );
        self.lanes[at].assignment = Some(observed);
    }

    /// Where several lanes serve one world, a parked task continues its script in the lane the engine now
    /// places it, its process moving there; the lane's earlier process is kept for its own task.
    fn follow_parked(&mut self, at: usize, task: u64) -> bool {
        let empty = || Script { pace: None, cue: Box::default(), turns: Box::default() };
        let held = self.lanes.iter().position(|lane| {
            lane.assignment.as_ref().is_some_and(|previous| previous.task == task) && lane.process.answered.is_some()
        });
        let moving = match held {
            Some(from) if from == at => {
                self.lanes[at].process.resume(empty());
                return true;
            }
            Some(from) => core::mem::replace(&mut self.lanes[from].process, Process::new(self.seed, empty())),
            None => match self.parked.remove(&task) {
                Some(process) => process,
                None => return false,
            },
        };
        let previous = core::mem::replace(&mut self.lanes[at].process, moving);
        if let Some(assignment) = &self.lanes[at].assignment {
            assert!(
                previous.answered.is_some() || previous.prepared(),
                "the lane taking a parked task is idle: previous {}, next {task}",
                assignment.task
            );
            self.parked.insert(assignment.task, previous);
        }
        self.lanes[at].process.resume(empty());
        true
    }

    #[expect(clippy::too_many_lines, reason = "the fixture observes each typed root delivery")]
    fn delivery(&mut self, delivery: Delivery) {
        match delivery {
            // A run watch first supplies its current document, then streams
            // provisional suffixes. Acknowledge both kinds of delivery.
            Delivery::Document { watcher, document } if watcher == walk::TREE => {
                let walk = self.walk.as_mut().expect("a recorded walk is reading its tree");
                assert!(walk.tree.replace(document).is_none());
                self.root_events.push_back(engine::Event::Party(engine::PartyInput::Delivered { watcher }));
                self.root_events.push_back(engine::Event::Party(engine::PartyInput::Unwatch { watcher }));
            }
            Delivery::WatchEnded { watcher, .. } if watcher == walk::TREE => {
                self.walk.as_mut().expect("a recorded walk ends its tree watch").tree_closed = true;
            }
            Delivery::Document { watcher, .. } => self.acknowledge_run(watcher),
            Delivery::Push(_) => panic!("this story has no push devices"),
            Delivery::SourceSignedOut { .. } => panic!("this story requests no source sign-out"),
            Delivery::Application { to, outcome } if to != ReplyTo::new(ADOPTION) => {
                self.work_start_answer(to.into_token().raw(), outcome);
            }
            Delivery::Application { outcome, .. } => {
                assert!(matches!(
                    outcome,
                    Some(temper_engine_domain::ApplicationAnswer::Adopt(
                        temper_engine_domain_forge::ApplicationOutcome::Adopted(_)
                    ))
                ));
                self.adoption = Adoption::Adopted;
            }
            Delivery::WebReply { to, reply } => self.web_reply(to.into_token(), reply),
            Delivery::Read { reply, answer } => {
                if self.account_generation.is_some() && reply == ReplyTo::new(Token::new(904)) {
                    self.account_read = Some(answer);
                } else {
                    self.notes.read(reply, answer);
                }
            }
            Delivery::Assigned { channel, assignment, fitted } => {
                self.assigned(channel, ObservedRun { assignment: *assignment, fitted });
            }
            Delivery::ModelGiven { channel, given } => {
                let at = self.lane(channel);
                if self.absence.link_joined {
                    self.deliver_link(at, link::model_given(*given));
                }
            }
            Delivery::Link { channel, down } => {
                let at = self.lane(channel);
                if !self.absence.link_joined {
                    return;
                }
                if let host::LinkDown::TurnKept { .. } = down {
                    self.observed.turn_acks += 1;
                }
                self.deliver_link(at, down);
            }
            // The link sends a turn again once the engine's backoff passed.
            Delivery::TurnBusy { channel, task, attempt, turn } => {
                let at = self.lane(channel);
                let (run, attempt) = (Token::new(task), Token::new(attempt));
                self.lanes[at].worker_events.push_back(worker::Event::Resend { run, attempt, turn });
            }
            // A live notice to the requester, with no reply right.
            Delivery::Providers(..) | Delivery::WorkerFigures { .. } | Delivery::Result { .. } => {}
            Delivery::WatchEnded { watcher, .. } if self.absence.enabled => {
                assert_eq!(watcher, RUN_WATCH);
            }
            Delivery::AssignedJob { channel, job, workspace } => {
                if self.prepare_job.is_some() && job.kind.0 == 1 {
                    self.assign_prepare_job(channel, job, workspace.as_ref());
                } else if self.workload.is_some() {
                    self.workload_job(channel, job, workspace.as_ref());
                } else {
                    self.assign_story_job(channel, job, workspace.as_ref());
                }
            }
            other @ (Delivery::PlaygroundNote { .. }
            | Delivery::Host(_)
            | Delivery::Procedure { .. }
            | Delivery::Forges { .. }
            | Delivery::Bases { .. }
            | Delivery::ForgeDocument { .. }
            | Delivery::Trials { .. }
            | Delivery::Ways { .. }
            | Delivery::Approvals { .. }
            | Delivery::Panel { .. }
            | Delivery::Refuse { .. }
            | Delivery::ForgeRead { .. }
            | Delivery::WatchEnded { .. }
            | Delivery::ProjectMade { .. }
            | Delivery::RoleActed { .. }
            | Delivery::ProjectReleased { .. }
            | Delivery::FindingsOwned { .. }
            | Delivery::ForgeCommitted { .. }
            | Delivery::MilestoneNext { .. }
            | Delivery::TakeForgeAdoption { .. }
            | Delivery::ForgeCall { .. }
            | Delivery::Bound { .. }
            | Delivery::Hosting(_)
            | Delivery::PartLoad { .. }
            | Delivery::PartBusy { .. }
            | Delivery::OutputBusy { .. }
            | Delivery::EngineStore(_)
            | Delivery::Public { .. }
            | Delivery::Restarting { .. }
            | Delivery::LimitSettingsCommitted { .. }
            | Delivery::Drained
            | Delivery::Resume(_)
            | Delivery::Load { .. }
            | Delivery::CarriedUnused { .. }) => panic!("unscripted released delivery: {other:?}"),
        }
    }

    fn acknowledge_run(&mut self, watcher: Token) {
        assert_eq!(watcher, RUN_WATCH);
        assert!(self.run_watch.is_some(), "the party's run watch");
        self.root_events.push_back(engine::Event::Party(engine::PartyInput::Delivered { watcher }));
    }

    fn web_reply(&mut self, to: Token, reply: people::Reply) {
        if self.workload_reply(to, &reply) {
            return;
        }
        if self.account_reply(to, &reply) {
            return;
        }
        if self.notes.answered(to, &reply) {
            return;
        }
        if delegates::ranked(to, &reply) || delegates::answered(to, &reply) {
            return;
        }
        if next_turn::picked(to, &reply) {
            return;
        }
        if self.account_generation.is_some() && to == Token::new(903) {
            assert!(matches!(reply, people::Reply::Outcome(people::Outcome::AccountKeyKept { source: 1 })));
            return;
        }
        let signed_in = matches!(reply, people::Reply::SignedIn { .. });
        let reply = match reply {
            people::Reply::SignedIn { person, sign_in, .. } => parties::Reply::SignedIn { person, sign_in },
            people::Reply::Outcome(people::Outcome::Created { first: task, last, given }) => {
                assert_eq!(task, last, "one template task");
                if self.account_case.is_none() {
                    assert!(
                        given.is_some_and(|given| given.task == task && given.amount > 0),
                        "template funding receipt"
                    );
                }
                parties::Reply::Started { task }
            }
            people::Reply::Outcome(people::Outcome::Said { task, message }) => parties::Reply::Said { task, message },
            people::Reply::Outcome(people::Outcome::Compound { first_message, .. }) if self.walk.is_some() => {
                parties::Reply::Said { task: self.party.last_task.expect("recorded chat"), message: first_message }
            }
            people::Reply::Outcome(people::Outcome::Stopped { task } | people::Outcome::Cancelled { task }) => {
                parties::Reply::Changed { task }
            }
            people::Reply::Outcome(people::Outcome::ProposalDecided {
                proposer: people::Proposer::Task(task),
                proposal,
                by,
                at,
                choice,
                ..
            }) => parties::Reply::ProposalDecided {
                proposer: parties::Proposer::Task(task),
                proposal,
                by,
                at,
                choice: match choice {
                    people::ProposalChoice::Accepted => parties::Choice::Accepted,
                    people::ProposalChoice::Rejected => parties::Choice::Rejected,
                    people::ProposalChoice::Withdrawn => parties::Choice::Withdrawn,
                    people::ProposalChoice::Passed => parties::Choice::Passed,
                    people::ProposalChoice::Stale => parties::Choice::Stale,
                },
            },
            other @ (people::Reply::Outcome(_)
            | people::Reply::SignedOut
            | people::Reply::Renewed { .. }
            | people::Reply::Again(_)
            | people::Reply::Full { .. }
            | people::Reply::Signer(_)
            | people::Reply::Refused(_)) => panic!("unscripted party reply: {other:?}"),
        };
        self.party.reply(to.raw(), reply);
        if signed_in && self.adoption == Adoption::Pending {
            self.root_events.push_back(engine::Event::Party(engine::PartyInput::Application {
                scope: jig_domain_people::ApplicationScope::Project(1),
                reply_to: ReplyTo::new(ADOPTION),
                sign_in: self.party.sign_in.expect("authenticated party"),
                key: [90; 16],
                digest: [5; 32],
                carried: None,
                request: temper_engine_domain::Application::Forge(temper_engine_domain_forge::Ask::Adopt(
                    self.walk.as_ref().map_or_else(adoption, |walk| walk.adoption.clone()),
                )),
            }));
        }
    }

    /// One of the worker's requests: up the link to the engine, to the
    /// protocol layer's routing, to io's git, or to the agent process.
    fn worker_answer(
        &mut self,
        at: usize,
        run: Token,
        attempt: Token,
        answer: host::RunAnswer,
        work: &worker::wire::Work,
        preparation: Option<worker::wire::Preparation>,
    ) {
        if self.absence.enabled {
            self.absence.answers.push((run.raw(), attempt.raw(), answer.ending.clone()));
        }
        self.observed.answers += 1;
        // An older terminal may cross the next assignment on the worker link.
        let lane = &self.lanes[at];
        let process = if lane.assignment.as_ref().expect("committed assignment").task == run.raw() {
            &lane.process
        } else {
            self.parked.get(&run.raw()).expect("the answering run's retained process")
        };
        let (turns, spent) = process.answered.unwrap_or((0, 0));
        assert_eq!(
            (answer.turns, answer.spent),
            (turns, spent),
            "answer {run:?}; current assignment {:?}",
            lane.assignment.as_ref().map(|assignment| assignment.task)
        );
        if matches!(
            &answer.ending,
            host::Ending::Refused(_) | host::Ending::Failed { failure: host::Failure::Unprepared(_), .. }
        ) {
            assert!(process.prepared(), "refusal or failed checkout precedes a process");
        } else {
            match (&answer.ending, process.agent().answer()) {
                (host::Ending::Ended { outcome, .. }, run::Answer::Accepted { outcome: declared, .. }) => {
                    let decoded = smith_protocol_channel::decode_declared(outcome, &smith_charter::CEILINGS);
                    assert_eq!(decoded.as_ref(), Ok(declared), "the answer carries smith's own result");
                }
                (host::Ending::Parked { .. }, run::Answer::Parked { .. })
                | (host::Ending::Failed { .. }, run::Answer::Failed { .. }) => {}
                (ending, settled) => panic!("the worker's answer {ending:?} follows smith's {settled:?}"),
            }
        }
        if *self.inspecting_runs.get(&(run.raw(), attempt.raw())).expect("answering run's workspace") {
            assert!(work.landed.is_empty(), "an inspecting run lands nothing");
        }
        let parts = link::parts(work, preparation);
        let link = engine::Link::Up { up: host::LinkUp::Answer { run, attempt, answer }, parts };
        if let Some(story) = &mut self.merge_job
            && run.raw() == if story.row == merge_job::Row::MovedBase { 3 } else { 4 }
            && story.base.is_none()
        {
            story.held = Some(link);
        } else {
            self.up_at(at, link);
        }
        if let Some(story) = &mut self.merge_job
            && (story.row == merge_job::Row::Clean || run.raw() == 1)
        {
            story.clean_answered = true;
            if let Some((channel, assignment)) = story.pending.take() {
                self.assigned(channel, assignment);
            }
        }
    }

    fn remember_call(&mut self, up: &host::LinkUp) {
        if let Some((pending, _)) = &mut self.replay
            && let host::LinkUp::Call { run, attempt, contract, call, tool, writes, input, deadline } = up
        {
            *pending = Some(host::LinkUp::Call {
                contract: *contract,
                run: *run,
                attempt: *attempt,
                call: call.clone(),
                tool: tool.clone(),
                writes: *writes,
                input: input.clone(),
                deadline: *deadline,
            });
        }
    }

    fn deliver_link(&mut self, at: usize, down: host::LinkDown) {
        #[cfg(test)]
        if let host::LinkDown::Asked { run, attempt, number, answer: host::AskAnswer::Bytes(bytes) } = &down
            && let Ok(temper_protocol_worker_wire::v1::Answer::Admitted) =
                temper_protocol_worker_wire::v1::Answer::decode(
                    &temper_protocol_worker_wire::v1::CEILINGS,
                    &mut skein_lib::Reader::new(bytes),
                )
        {
            self.observed.push_answers.push((*run, *attempt, *number));
        }
        if matches!(down, host::LinkDown::Relayed { answer: host::Relayed::Answer { .. }, .. })
            && let Some((pending, previous)) = &mut self.replay
        {
            if let Some(first) = previous.take() {
                assert_eq!(down, first, "settled-call replay preserves the fitted answer");
                self.observed.replays += 1;
            } else if let Some(up) = pending.take() {
                *previous = Some(down);
                self.up_at(at, engine::Link::Up { up, parts: engine::Parts::none() });
                return;
            }
        }
        self.absence_admitted();
        self.lanes[at].worker_events.push_back(worker::Event::Link(down));
    }

    #[expect(
        clippy::too_many_lines,
        reason = "exhaustive worker routing retains independent pause, usage and diagnostic notices"
    )]
    fn worker_request(&mut self, at: usize, request: worker::Request) {
        match request {
            worker::Request::RedsAsk { owner, check, ask } => {
                let bytes = temper_worker_service::translate::ask(ask);
                self.lanes[at].worker_events.push_back(worker::Event::RedsAsk { owner, check, bytes });
            }
            worker::Request::RedsAnswer { owner, check, bytes } => {
                let own = temper_service_core::limits::stock();
                let limits = temper_worker_service::worker_settings::payload_limits(
                    &temper_worker_service::worker_settings::Limits::shared(own),
                )
                .expect("worker payload limits");
                let answer = temper_worker_service::translate::answer(&bytes, &limits);
                self.lanes[at].worker_events.push_back(worker::Event::RedsAnswer { owner, check, answer });
            }
            worker::Request::AdmitAsk { client, cookie, ask } => {
                let bytes = temper_worker_service::translate::ask(ask);
                self.lanes[at].worker_events.push_back(worker::Event::AdmitAsk { client, cookie, bytes });
            }
            worker::Request::EncodeGuides { owner, guides } => {
                let bytes = temper_worker_service::translate::guides(guides);
                self.lanes[at].worker_events.push_back(worker::Event::EncodedGuides { owner, bytes });
            }
            worker::Request::AdmitAnswer { client, cookie, bytes } => {
                let own = temper_service_core::limits::stock();
                let limits = temper_worker_service::worker_settings::payload_limits(
                    &temper_worker_service::worker_settings::Limits::shared(own),
                )
                .expect("worker payload limits");
                let answer = temper_worker_service::translate::answer(&bytes, &limits);
                self.lanes[at].worker_events.push_back(worker::Event::AdmitAnswer { client, cookie, answer });
            }
            worker::Request::ReadUsage { .. }
            | worker::Request::ReadList { .. }
            | worker::Request::CancelRead { .. }
            | worker::Request::Source { .. }
            | worker::Request::SourceFault => {
                panic!("this fixture declares no program sources")
            }
            worker::Request::PreMerge { job, op } if self.prepare_job.is_some() && job.prepare => {
                self.prepare_hook(at, job, op);
            }
            worker::Request::PreMerge { job, op } => match op {
                worker::checkout::PreMerge::Check { .. } => {
                    self.lanes[at].worker_events.push_back(worker::Event::PreMerge {
                        hold: job.hold,
                        answer: worker::checkout::PreMergeAnswer::Absent,
                    });
                }
                worker::checkout::PreMerge::Run { .. } | worker::checkout::PreMerge::Stop => {
                    panic!("system fixtures have no pre-merge hook")
                }
            },
            worker::Request::Job { owner, op } => self.job_operation(owner, op),
            worker::Request::Hello { hello, .. } => {
                if self.absence.enabled {
                    self.absence.hello_pending = true;
                    self.absence.hellos.push(hello.hosting.to_vec());
                }
                self.close_hello(&hello);
                if let Some(story) = &mut self.merge_job {
                    story.hello = hello.jobs.to_vec();
                }
                self.up_at(at, engine::Link::Hello { worker: self.lanes[at].position, hello });
            }
            worker::Request::Link(up) => {
                self.remember_call(&up);
                #[cfg(test)]
                if let host::LinkUp::Ask { run, attempt, number, bytes } = &up
                    && let Ok(temper_protocol_worker_wire::v1::Ask::Admit(ask)) =
                        temper_protocol_worker_wire::v1::Ask::decode(
                            &temper_protocol_worker_wire::v1::CEILINGS,
                            &mut skein_lib::Reader::new(bytes),
                        )
                {
                    self.observed.push_asks.push((*run, *attempt, *number, *ask));
                }
                match &up {
                    host::LinkUp::Turn { .. } => self.observed.turns += 1,
                    host::LinkUp::Piece { .. } => self.observed.pieces += 1,
                    host::LinkUp::Call { .. } | host::LinkUp::Model { .. } => self.observed.relays += 1,
                    host::LinkUp::ListRead { .. }
                    // A paused worker leaves placement too.
                    | host::LinkUp::Paused { .. }
                    | host::LinkUp::UsageRead { .. }
                    | host::LinkUp::Draining
                    | host::LinkUp::Logins { .. }
                    | host::LinkUp::SignedOut { .. }
                    | host::LinkUp::Activity { .. }
                    | host::LinkUp::Background { .. }
                    | host::LinkUp::Unauthorized { .. }
                    | host::LinkUp::Usage { .. }
                    | host::LinkUp::Limited { .. }
                    | host::LinkUp::AccountRefused { .. }
                    | host::LinkUp::Part { .. }
                    | host::LinkUp::Output { .. }
                    | host::LinkUp::JobAnswer { .. }
                    | host::LinkUp::Ask { .. }
                    | host::LinkUp::Guides { .. }
                    | host::LinkUp::Answer { .. } => {}
                }
                self.up_at(at, engine::Link::Up { up, parts: engine::Parts::none() });
            }
            worker::Request::Answer { run, attempt, answer, work, preparation } => {
                self.worker_answer(at, run, attempt, answer, &work, preparation);
            }
            worker::Request::Trial { .. } => panic!("the composed story scripts no trial job"),
            worker::Request::Warm { .. } | worker::Request::WarmNote(_) => {
                panic!("the composed story scripts no warm job")
            }
            worker::Request::EncodeLand { .. } => panic!("the composed story scripts no land job"),
            worker::Request::EncodeFinish { owner, answer } => {
                let own = temper_service_core::limits::stock();
                let limits = temper_worker_service::worker_settings::payload_limits(
                    &temper_worker_service::worker_settings::Limits::shared(own),
                )
                .expect("worker payload limits");
                let result = temper_worker_service::worker_route::finish_answer(answer, &limits);
                self.lanes[at].worker_events.push_back(worker::Event::FinishEncoded { owner, result });
            }
            worker::Request::JobAnswer { run, attempt, mut answer, work, preparation, publication } => {
                if let Some(publication) = publication
                    && let host::JobEnding::Finished { result, .. } = &mut answer
                {
                    *result = temper_worker_service::worker_route::publication(publication);
                }
                self.check_merge_job_answer(run, &answer);
                let parts = link::parts(&work, preparation);
                self.up_at(at, engine::Link::Up { up: host::LinkUp::JobAnswer { run, attempt, answer }, parts });
            }
            // The link cancels a relay's local wait at once.
            worker::Request::CancelRelay { run, attempt, call } => {
                self.lanes[at].worker_events.push_back(worker::Event::RelayCancelled { run, attempt, call });
            }
            worker::Request::Stop => {
                assert!(self.absence.enabled, "the worker stops only once shut down");
                self.absence.worker_running = false;
            }
            worker::Request::Abandon => panic!("the worker must settle without abandoning its runs"),
            worker::Request::Process(request) => self.process_request(at, *request),
            worker::Request::Decode { agent, run, start } => {
                let start =
                    worker_protocol::decode_with_dialect(run, *start, &self.lanes[at].worker_env.limits.agent, 3);
                self.lanes[at].worker_events.push_back(worker::Event::Decoded {
                    agent,
                    start,
                    endpoints: Box::new([]),
                });
            }
            worker::Request::DecodeModel { agent, call, model, bytes } => {
                self.lanes[at].worker_events.push_back(worker_protocol::model_decoded(agent, call, &model, &bytes, 3));
            }
            worker::Request::Encode { owner, value } => {
                let encoded = worker_protocol::encode_with_dialect(value, 3);
                self.lanes[at].worker_events.push_back(worker::Event::Encoded { owner, encoded });
            }
            worker::Request::Fact { owner, fact } => {
                self.lanes[at].worker_events.push_back(worker_protocol::fact(owner, fact));
            }
            worker::Request::Io { owner, op, deadline } => {
                self.observed.checkouts += 1;
                self.forge.at(self.env.now);
                let op = forge_operation(op, &self.forge_binding.git);
                let op = match op {
                    worker::checkout::git::Op::FinishHook { commit, .. } => {
                        use temper_fake_checkout::git::Remote;
                        let tree = self.forge.tree(temper_worker_checkout_world::translate::fake(commit));
                        assert!(!tree.contains_key(b".temper/hooks/finish".as_slice()));
                        assert!(!tree.contains_key(b".temper/hooks/deliver".as_slice()));
                        self.lanes[at].worker_events.push_back(worker::Event::Done {
                            owner,
                            done: worker::checkout::git::Done::FinishHook {
                                present: false,
                                finish: worker::checkout::FinishHook::None,
                                hook: None,
                            },
                        });
                        return;
                    }
                    worker::checkout::git::Op::PushLeased {
                        at,
                        remote,
                        commit,
                        branch,
                        expected,
                        identity,
                        account,
                    } => worker::checkout::git::Op::Push {
                        at,
                        remote,
                        commit,
                        branch,
                        expected: Some(expected),
                        rewind: false,
                        lazy_blobs: false,
                        identity,
                        account,
                    },
                    op => op,
                };
                self.observe_merge_fetch(&op);
                self.observe_close_io(&op);
                let pushed = match &op {
                    worker::checkout::git::Op::Push { commit, .. } => Some(*commit),
                    _ => None,
                };
                let done = self.workload_io(at, owner, op, deadline);
                let moves = self.forge.moves();
                if let Some(to) = pushed
                    && !moves.is_empty()
                {
                    let to = temper_worker_checkout_world::translate::fake(to);
                    self.workload_base_advance(&moves, temper_engine_forge_world::translate::commit(to));
                }
                if let Some(done) = done {
                    self.lanes[at].worker_events.push_back(worker::Event::Done { owner, done });
                }
            }
            worker::Request::CancelIo { owner } => self.workload_cancel_fetch(at, owner),
            // Diagnostics do not affect the story.
            worker::Request::Paused { .. }
            | worker::Request::Git { .. }
            | worker::Request::AgentSignalled { .. }
            | worker::Request::AgentNoRoom { .. }
            | worker::Request::AgentStopped { .. }
            | worker::Request::Unprepared { .. }
            | worker::Request::CopyFailed { .. }
            | worker::Request::FenceRefused { .. }
            | worker::Request::PreMergeNote { .. }
            | worker::Request::ResultsIgnored { .. } => {}
        }
    }

    fn process_request(&mut self, at: usize, request: worker::agent::process::Request) {
        let lane = &mut self.lanes[at];
        let mut around = Around {
            now: self.env.now,
            events: &mut lane.worker_events,
            observed: &mut self.observed,
            disk: &mut lane.disk,
            store: &self.store,
            assignment: lane.assignment.as_deref(),
            repository: self.adoption != Adoption::Without,
            playback: self.playback.as_ref(),
            merge_hook_story: self.merge_job.is_some() || self.prepare_job.is_some(),
        };
        lane.process.request(request, &mut around);
    }

    fn up(&mut self, link: engine::Link) {
        self.up_at(0, link);
    }

    fn up_at(&mut self, at: usize, link: engine::Link) {
        if self.absence.link_joined && self.absence.engine_running {
            if self.absence.enabled && self.absence.hello_pending && matches!(link, engine::Link::Up { .. }) {
                self.absence.outbound.push_back(link);
                return;
            }
            let link = match link {
                engine::Link::Up { up: up @ (host::LinkUp::Answer { .. } | host::LinkUp::JobAnswer { .. }), parts } => {
                    temper_engine_service_vocabulary::tools::answer(&self.root, up, parts)
                }
                other => other,
            };
            let channel = self.lanes[at].channel;
            if let engine::Link::Up {
                up: host::LinkUp::Call { run, attempt, call, tool, input, writes, deadline, contract: _ },
                ..
            } = link
            {
                let decoded = review::decode(&call, &tool, &input);
                #[cfg(test)]
                let decoded = latched::bind_batch(self, run.raw(), decoded);
                let decoded = match decoded {
                    engine::CallInput::Tool(body) => temper_engine_service_vocabulary::tools::typed(
                        body,
                        &self.env.limits,
                        self.root.attempt_reply_bound(channel),
                    ),
                    decoded => decoded,
                };
                self.root_events.push_back(engine::Event::Worker(engine::WorkerInput::Call {
                    channel,
                    call: Box::new(engine::IncomingCall {
                        start_contract: false,
                        run,
                        attempt,
                        name: call,
                        tool,
                        input,
                        writes,
                        deadline,
                        decoded,
                    }),
                }));
                return;
            }
            if let engine::Link::Up { up: host::LinkUp::Ask { run, attempt, number, bytes }, .. } = &link {
                let asking = engine::wire::Asking { channel, run: *run, attempt: *attempt, number: *number };
                self.root_events.push_back(engine::Event::Worker(
                    temper_engine_service_vocabulary::translate::incoming_ask(
                        asking,
                        bytes,
                        &temper_protocol_worker_wire::v1::CEILINGS,
                    ),
                ));
                return;
            }
            if let engine::Link::Up { up: host::LinkUp::Guides { run, attempt, bytes }, .. } = link {
                let guides = temper_engine_service_vocabulary::translate::guides(
                    &bytes,
                    &temper_protocol_worker_wire::v1::CEILINGS,
                )
                .expect("the mock link receives a whole guide report");
                self.root_events.push_back(engine::Event::Worker(engine::WorkerInput::Link {
                    channel,
                    link: engine::Link::Decoded(jig_domain_core::engine::host::In::Guides { run, attempt, guides }),
                }));
            } else {
                self.root_events.push_back(engine::Event::Worker(engine::WorkerInput::Link { channel, link }));
            }
        }
    }
}

/// Connection state is rebuilt from routing events at every start, never from
/// the store.
fn opening_events(binding: &temper_engine_service_vocabulary::settings::Forge) -> VecDeque<engine::Event> {
    VecDeque::from([
        engine::Event::Restart { pending: false },
        engine::Event::Forge(Box::new(temper_engine_domain_forge::Event::Connection {
            forge: binding.number,
            state: temper_engine_domain_forge::Connection::Connected {
                id: binding.user,
                login: b"bot".as_slice().into(),
            },
        })),
    ])
}

impl World {
    /// A goal's producer delivers, asks its change a question, then continues when answered.
    #[must_use]
    pub fn questioning_producer(seed: u64) -> Self {
        let goal = Script {
            pace: None,
            cue: b"You run one goal.".as_slice().into(),
            turns: Box::new([
                call(b"start", br#"{"batch":[{"recipe":"waiting","words":"Make two edits","questions":"up"},{"recipe":"change","words":"Advance the goal"}]}"#),
                call(b"wait", b"{}"),
            ]),
        };
        let mut world = Self::configured_with(seed, goal.clone(), true, questioning_config);
        questioning_way(&mut world);
        world.work_start.entry = Some(work_start::work(b"goal", b"Run the goal and its changes.", 600));
        let moving = Script {
            pace: None,
            cue: b"Run only what your change needs".as_slice().into(),
            turns: Box::new([
                call(b"write", br#"{"path":"goal.txt","content":"goal moved\n"}"#),
                call(b"finish", br#"{"title":"Advance the goal","body":"Give the waiting producer new context."}"#),
            ]),
        };
        world.scripts = VecDeque::from([goal, questioning_script(), moving]);
        world
    }

    /// Advance the goal while its producer parks, then verify that producer's next delivery.
    pub fn continue_delivered_producer(&mut self) {
        self.until_producer_answer(0);
        assert_eq!(self.assignment().task, 4);
        assert!(matches!(self.agent().answer(), run::Answer::Parked { .. }), "{:?}", self.agent().answer());
        let attempt = self.assignment().attempt;
        let branch = self.assignment().workspace.repositories[0].push.clone().expect("producer push branch");
        let first = self.forge.branch(b"org/repo", &branch).expect("first delivery exists");
        let base = self.reviewed_change().base.clone();
        let goal = self.advance_goal_for_producer(&base);
        self.answer_producer_question();
        self.until_producer_answer(attempt);
        assert!(matches!(self.agent().answer(), run::Answer::Parked { .. }));
        let second = self.forge.branch(b"org/repo", &branch).expect("second delivery exists");
        self.assert_producer_history(first, goal, second);
        self.run();
        self.answer_producer_question();
        let attempt = self.assignment().attempt;
        self.until_producer_answer(attempt);
        assert!(
            matches!(self.agent().answer(), run::Answer::Accepted { .. }),
            "task {}: {:?}",
            self.assignment().task,
            self.agent().answer()
        );
        let third = self.forge.branch(b"org/repo", &branch).expect("third delivery exists");
        self.assert_producer_history(second, goal, third);
        self.assert_producer_file(third, b"third.txt", b"third delivery\n");
        let key = Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Ended(4)));
        let until = self.landing_patience();
        while !self.store.rows.contains_key(&key) && self.landing_tick(until) {}
        let Some(engine::Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Ended(row)))) =
            self.store.rows.get(&key)
        else {
            panic!("the same producer finished")
        };
        assert_eq!(row.tries(), tasks::Tries::NONE, "question resumes spend no failure tries");
        let producers = self
            .store
            .rows
            .values()
            .filter(|record| {
                matches!(record,
            engine::Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(row) | tasks::Stored::Ended(row)))
                if row.executor() == (tasks::Executor::Agent { charter: 2 }))
            })
            .count();
        assert_eq!(producers, 2, "the waiting producer and the independent producer; no replacement");
    }

    fn until_producer_answer(&mut self, after: u64) {
        let until = self.landing_patience();
        while self.landing_tick(until) {
            if self.lanes[0]
                .assignment
                .as_ref()
                .is_some_and(|assignment| assignment.task == 4 && assignment.attempt > after)
                && self.lanes[0].process.answered.is_some()
            {
                return;
            }
        }
        let phases: Vec<_> = task_rows(&self.store).map(|row| (row.number, &row.phase)).collect();
        panic!(
            "producer did not answer: {:?}; phases {phases:?}; relay {:?}; coordinator {:?}",
            self.observed,
            self.store.change(2).map(|row| row.questions),
            self.task_agent(1).prompts().last().map(|query| &query.messages)
        );
    }

    fn assert_producer_history(&mut self, previous: u64, goal: u64, head: u64) {
        assert_ne!(previous, head);
        assert!(self.forge.is_ancestor(previous, head), "the delivery retains the preceding delivery");
        assert!(self.forge.is_ancestor(goal, head), "the producer merges the moved goal tip");
        self.assert_producer_file(head, b"first.txt", b"first delivery\n");
        self.assert_producer_file(head, b"second.txt", b"second delivery\n");
        self.assert_producer_file(head, b"goal.txt", b"goal moved\n");
    }

    fn assert_producer_file(&mut self, head: u64, path: &[u8], content: &[u8]) {
        assert_eq!(
            self.forge.api(b"org/repo", 1, fake::Op::Read(fake::Read::File { commit: head, path: path.into() })),
            Ok(fake::Answer::File(content.into()))
        );
    }

    fn advance_goal_for_producer(&mut self, base: &[u8]) -> u64 {
        let before = self.forge.branch(b"org/repo", base).expect("goal branch exists");
        for _ in 0..10000 {
            if self.lanes[0].process.answered.is_some()
                && self.root_events.is_empty()
                && self.lanes[0].worker_events.is_empty()
                && !self.committing()
            {
                self.jump(Duration::from_secs(1));
            }
            self.wait_tick();
            let head = self.forge.branch(b"org/repo", base).expect("goal branch stays live");
            if head != before {
                return head;
            }
        }
        panic!("the independent change did not advance the goal");
    }

    fn answer_producer_question(&mut self) {
        let ended = Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Ended(3)));
        for _ in 0..STEPS {
            if self.store.rows.contains_key(&ended) {
                break;
            }
            self.wait_tick();
        }
        assert!(self.store.rows.contains_key(&ended), "the independent change has released its holds before answering");
        let key = Key::Core(jig_domain_core::Key::Tasks(tasks::Key::Live(2)));
        let until = self.landing_patience();
        while !task_rows(&self.store).any(|row| row.number == 2 && !row.questions.is_empty())
            && self.landing_tick(until)
        {}
        let Some(engine::Record::Core(jig_domain_core::Record::Tasks(tasks::Stored::Live(row)))) =
            self.store.rows.get(&key)
        else {
            panic!("live change")
        };
        let credit = row.questions.first().expect("standing change question");
        let tasks::Party::Task(goal) = credit.asked else { panic!("a question routed to the goal") };
        let goal_row = task_rows(&self.store).find(|row| row.number == goal).expect("goal live");
        let question = goal_row
            .inbox
            .iter()
            .find(|word| word.from == tasks::Party::Task(2) && word.kind == tasks::MessageKind::Question)
            .expect("question from the change in the goal's inbox")
            .number;
        assert_eq!(credit.number, question, "the relay answer uses the change's credit on the goal");
        self.answer_from_goal(goal, 2, question, b"Continue with the second edit.", Vec::new());
    }
}

fn questioning_script() -> Script {
    Script {
        pace: None,
        cue: b"Run only what your change needs".as_slice().into(),
        turns: Box::new([
            call(b"write", br#"{"path":"first.txt","content":"first delivery\n"}"#),
            call(b"deliver", br#"{"title":"First edit","body":"Keep this work."}"#),
            call(b"message", br#"{"target":2,"form":"question","words":"Add the second edit? I recommend yes."}"#),
            call(b"wait", b"{}"),
            call(b"write", br#"{"path":"second.txt","content":"second delivery\n"}"#),
            call(b"deliver", br#"{"title":"Both edits","body":"Keep both edits."}"#),
            call(b"message", br#"{"target":2,"form":"question","words":"Keep both edits? I recommend yes."}"#),
            call(b"wait", b"{}"),
            call(b"write", br#"{"path":"third.txt","content":"third delivery\n"}"#),
            call(b"finish", br#"{"title":"Both edits","body":"Both edits are ready."}"#),
        ]),
    }
}

// The first change's interim deliveries must not land while the story
// keeps its producer in the question/answer cycle. The other recipe can land.
fn questioning_way(world: &mut World) {
    world.work_start.pull_news = true;
    let mut checks = agreement::checks();
    checks.silent = u32::MAX;
    world.forge = repository_forge_with_checks(world.seed, checks);
    let mut recipe = temper_engine_domain_world::starting::words_documents_way(b"goal")
        .replace("delegates = { change = {} }", "delegates = { waiting = {}, change = {} }");
    recipe.push_str(
        r#"
[tasks.waiting]
executor = "change"
into = "parent"
producer = "build"
questions = "up"
landing = { ci = true, up_to_date = false }
"#,
    );
    work_start::goal_recipe(world, &recipe);
}

fn questioning_config(seed: u64) -> engine::Config {
    let mut config = agreement::config(seed);
    let goal = config.core.defaults.charters.iter_mut().find(|charter| charter.number == 5).expect("goal charter");
    goal.policy.resume = true;
    goal.wake.questions = false;
    goal.wake.news = tasks::WakeRule::Never;
    goal.wake.results = tasks::ResultsWake::Never;
    let rule = engine::LandingRule {
        sets: Box::new([]),
        connector: 1,
        kind: 4,
        enforce: true,
        ci: false,
        up_to_date: false,
        pull_request: true,
        pattern: authority::Pattern {
            segments: Box::new([b"forge".as_slice().into()]),
            last: authority::Last::Open(Box::default()),
        },
        gates: Box::default(),
        approvals: Box::default(),
    };
    config.kinds_stock = engine::landing_stock(&[rule], &skein_lib::Map::with_capacity(0), 2, 4);
    config
}

fn signed_in_party(words: &[u8]) -> parties::Party {
    signed_in_forge_party(words, temper_engine_domain_forge::user_key(1, 7))
}

fn signed_in_forge_party(words: &[u8], key: people::IdentityKey) -> parties::Party {
    parties::Party::new(
        1,
        parties::Role::Owner,
        400,
        Box::new([
            parties::Act::SignIn { provider: key.provider, subject: key.subject },
            parties::Act::Request { key: [41; 16], ask: parties::Ask::Chat { words: words.into() } },
        ]),
    )
}

/// Map the service's git remote to the fake forge's repository name.
fn forge_operation(mut op: worker::checkout::git::Op, git_base: &[u8]) -> worker::checkout::git::Op {
    use worker::checkout::git::Op;
    let remote = match &mut op {
        Op::Base { operation, .. } => {
            use worker::checkout::bases::Operation;
            match operation.as_mut() {
                Operation::Look { remote, .. } | Operation::Make { remote } => remote,
                Operation::Copy { .. }
                | Operation::CheckOut { .. }
                | Operation::Contents { .. }
                | Operation::Check { .. }
                | Operation::Pack { .. }
                | Operation::Place { .. }
                | Operation::Discard
                | Operation::Retire => return op,
            }
        }
        Op::Documents { operation, .. } => {
            use worker::checkout::documents::Operation;
            match operation.as_mut() {
                Operation::Prepare { remote, .. } | Operation::Push { remote, .. } | Operation::Tip { remote, .. } => {
                    remote
                }
                Operation::Empty | Operation::Scan | Operation::Commit { .. } => return op,
            }
        }

        Op::Store { remote, .. }
        | Op::Clone { remote, .. }
        | Op::Fetch { remote, .. }
        | Op::Counts { remote, .. }
        | Op::Create { remote, .. }
        | Op::Push { remote, .. }
        | Op::PushLeased { remote, .. } => remote,
        Op::Commit { snapshot: Some(snapshot), .. } => &mut snapshot.remote,
        Op::ChatFiles { .. }
        | Op::Reds { .. }
        | Op::Reset { .. }
        | Op::Pack { .. }
        | Op::Point { .. }
        | Op::Keep { .. }
        | Op::Make { .. }
        | Op::CopyBase { .. }
        | Op::Replay { .. }
        | Op::FinishHook { .. }
        | Op::CheckOut { .. }
        | Op::DiffPaths { .. }
        | Op::Tracked { .. }
        | Op::Message { .. }
        | Op::CommitMessages { .. }
        | Op::Brings { .. }
        | Op::IsAncestor { .. }
        | Op::Contents { .. }
        | Op::Merge { .. }
        | Op::ProjectHead { .. }
        | Op::WriteFiles { .. }
        | Op::Commit { snapshot: None, .. } => return op,
    };
    *remote = remote
        .strip_prefix(git_base)
        .and_then(|path| path.strip_prefix(b"/"))
        .and_then(|path| path.strip_suffix(b".git"))
        .expect("the world's configured git remote")
        .into();
    op
}

/// The owner's adoption of the forge's one repository.
fn adoption() -> temper_engine_domain_forge::Adoption {
    temper_engine_domain_forge::Adoption {
        project: 1,
        home: true,
        forge: temper_engine_forge_world::REPO.forge,
        host: Box::from(&b"forge.example"[..]),
        owner: Box::from(&b"org"[..]),
        name: Box::from(&b"repo"[..]),
        prefix: Box::from(&b"temper/"[..]),
        role: temper_engine_domain_forge::Role::Owned,
        checks: Box::new([]),
        ci: true,
        landing: Box::from(&b"main"[..]),
    }
}

/// Read access to the repository for the chat's role, and room for it.
fn grant_read(config: &mut engine::Config, limits: &mut engine::Limits) {
    let tools = authority::Tools(1 | jig_domain_core::ToolFamilies::JIG.read.0);
    let grant = authority::Grant {
        connector: 0,
        kind: 1,
        pattern: authority::Pattern {
            segments: Box::new([Box::from(&b"forge"[..]), Box::from(&b"forge.example"[..]), Box::from(&b"org"[..])]),
            last: authority::Last::Open(Box::from(&b"repo"[..])),
        },
    };
    limits.people.people = 4;
    limits.people.holdings = 4;
    limits.authority.roles = 4;
    limits.journal.writes += 128;
    limits.authority.segments = 8;
    limits.authority.segment_bytes = 64;
    limits.tasks.authority_segments = 9;
    limits.tasks.authority_bytes = 128;
    limits.notes.scopes = 4;
    let mut authority_rules = config.core.defaults.rules.clone();
    authority_rules.ceiling.grants = Box::new([grant.clone()]);
    authority_rules.ceiling.tools = tools;
    let mut policy = config.core.seed_projects[0].policy.policy.clone();
    policy.ceiling.grants = Box::new([grant.clone()]);
    policy.ceiling.tools = tools;
    policy.projections = Box::new([grant.clone()]);
    // A chat's authority is its role's, one level shallower.
    policy.roles[0].authority.grants = Box::new([grant]);
    policy.roles[0].authority.tools = tools;
    let mut roles = policy.roles.to_vec();
    for number in 1..4 {
        let mut role = roles[0].clone();
        role.number = number;
        roles.push(role);
    }
    policy.roles = roles.into_boxed_slice();
    let mut domain = authority::Domain::new(authority_rules, limits.authority).expect("read authority");
    let mut out = Queue::uncapped();
    authority::step(&mut domain, authority::Event::Policy { project: 1, policy }, &mut out);
    assert_eq!(out.pop(), Some(authority::PolicyFact::Added { project: 1 }));
    config.core.seed_projects[0].policy.policy = domain.policy(1).expect("configured seed policy").clone();
    config.core.defaults.rules = domain.rules().clone();
}

fn say(project: u32, task: u64, words: Box<[u8]>, release: Option<u64>) -> jig_domain_people::PartyIntent {
    match release {
        Some(revision) => {
            let mut operations = skein_lib::List::with_capacity(2);
            operations
                .push(jig_domain_contract::ops::Op::Message {
                    task,
                    words,
                    kind: jig_domain_contract::ops::MessageKind::Words,
                })
                .expect("two operations");
            operations
                .push(jig_domain_contract::ops::Op::Release { task, revision, again: None })
                .expect("two operations");
            jig_domain_people::PartyIntent {
                scope: jig_domain_contract::requests::ApplicationScope::Project(project),
                ops: operations,
                compound: true,
            }
        }
        None => jig_domain_people::PartyIntent::one(
            jig_domain_contract::requests::ApplicationScope::Project(project),
            jig_domain_contract::ops::Op::Message { task, words, kind: jig_domain_contract::ops::MessageKind::Words },
        ),
    }
}

// Independent durable identities exercise the account/source translation in both roots.
pub const BILLING_ACCOUNT: u32 = 43;
pub const FIRST_SOURCE: u32 = 17;
pub const SECOND_SOURCE: u32 = 71;

fn configured_parts(mut config: engine::Config, repository: bool) -> (engine::Config, engine::Limits) {
    let mut limits = if config.core.defaults.charters.len() > 1 {
        temper_engine_domain_world::forge_routes::box_limits()
    } else {
        walking::limits()
    };
    if config.core.defaults.charters.len() == 1 {
        limits.journal.transcript_bytes = 32768;
        limits.loads.transcript_bytes = 32768;
        limits.fleet.turns = 64;
        limits.tasks.inbox_bytes = 1024;
        limits.journal.result_bytes = 4096;
    }
    if repository && config.core.defaults.charters.len() == 1 {
        grant_read(&mut config, &mut limits);
    }
    (config, limits)
}

fn forge_read_limits(limits: &mut engine::Limits) {
    limits.call_answer_bytes = 32768;
    limits.forge.client.answer_bytes = 65_536;
    limits.journal.transcript_bytes = 131_072;
    limits.loads.transcript_bytes = 131_072;
}

fn refused_forge_limits(limits: &mut engine::Limits) {
    forge_read_limits(limits);
    limits.forge.client.answer_bytes = 4096;
}

pub(super) const FIXTURE_LANDING: &[u8] = b"[[rules]]\npattern = { segments = ['branch'], last = 'exact', value = 'fixture-unused' }\nenforce = false\nci = false\nup_to_date = false\n";

fn repository_forge(seed: u64) -> Forge {
    repository_forge_with_checks(seed, agreement::checks())
}

fn repository_forge_with_checks(seed: u64, checks: fake::Checks) -> Forge {
    let mut forge = Forge::new(seed);
    forge.repository_with_checks(
        b"org/repo",
        b"main",
        Tree::from([
            (b".temper/landing.toml".to_vec(), FIXTURE_LANDING.to_vec()),
            (b"README.md".to_vec(), b"The answer is 42.\n".to_vec()),
            (b"AGENTS.md".to_vec(), b"Report what you found.\n".to_vec()),
            (b"src/lib.rs".to_vec(), b"pub fn answer() -> u32 { 42 }\n".to_vec()),
            (b"src/main.rs".to_vec(), b"fn main() {}\n".to_vec()),
        ]),
        checks,
    );
    forge.grant(b"org/repo", 1, fake::Permission::Admin);
    forge.grant(b"org/repo", 7, fake::Permission::Read);
    forge
}

fn chat_flags(config: &engine::Config) -> tasks::Flags {
    config.core.defaults.templates.iter().find(|template| template.number == 1).expect("chat template").flags
}
