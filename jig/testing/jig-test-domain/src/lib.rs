//! The testing application's root. It owns two numbered test connectors and
//! one commit door; the core owns every cross-child decision. The root only
//! translates connector values and wraps records (`domain/root.md`, 3–4).
//!
//! | State | Input | Next state | Output |
//! | --- | --- | --- | --- |
//! | open | admitted core or connector event | decision held | at most one commit |
//! | decision held | committed number | durable | held outputs may leave |
//! | open | failed number | stopped | stop, no later delivery |

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

extern crate alloc;

use alloc::boxed::Box;
use jig_domain_contract::{self as jig, Connector, Declaration, resources::ResourceKind};
use jig_domain_core as core;
use jig_domain_core::engine::host::{self, Assembled, Channel, Hosting};
use jig_domain_core::engine::{self, Admit, Engine, application, party, store as engine_store};
use jig_domain_tasks as tasks;
use jig_test_connector as connector;
use skein_lib::{Decision, Env, Journal, List, Map, Queue, ReplyTo, Time, Token, Wall};

/// A store address owned by the core or one numbered connector.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Key {
    /// A core or child address.
    Core(core::Key),
    /// A connector-owned address.
    Connector { number: u16, key: connector::RecordKey },
}

/// A durable row owned by the core or one numbered connector.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Record {
    /// A core or child row.
    Core(core::Record),
    /// A connector-owned row.
    Connector { number: u16, record: connector::Record },
}

impl Record {
    /// The row's stable store address.
    #[must_use]
    pub fn key(&self) -> Key {
        match self {
            Self::Core(row) => Key::Core(row.key()),
            Self::Connector { number, record } => Key::Connector { number: *number, key: record.key() },
        }
    }
}

/// One mutation in an atomic decision.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Write {
    Output {
        task: u64,
        record: core::OutputRecord,
    },
    /// Drop a task transcript whole (jig/docs/design/domain/people/acts.md, 2; jig/docs/design/protocol/store/transcripts.md, 5, jig/docs/design/protocol/store/growth.md, 1.1).
    DropTranscript {
        task: u64,
    },
    /// Drop a task history log whole (jig/docs/design/protocol/store/logs.md, 3 and 9).
    DropHistory {
        task: u64,
    },
    /// Copy the old settings revision into history atomically.
    CopySettingsRevision(u32),
    /// The shell-supplied wires, in the start’s own decision.
    Wires,
    /// Replace the row under its key.
    Save(Record),
    /// Remove the row under its key.
    Erase(Key),
}

/// What the journal releases after its commit, or through its read door.
#[derive(Debug)]
pub enum Delivery {
    /// A job and its opaque workspace items, held behind the assignment's commit.
    AssignedJob {
        channel: Token,
        job: jig_domain_host::JobAssignment,
        items: Option<Box<[u8]>>,
    },

    /// The root heard this project made after its commit.
    ProjectMade {
        project: u32,
        period: application::FundingPeriod,
    },
    /// A typed hub record for a worker channel.
    Link {
        channel: Token,
        down: jig_domain_host::LinkDown,
    },
    /// A refusal or retry notice sent below the link records.
    Host {
        channel: Channel,
        down: host::Down,
    },
    /// The host retries this call after the engine drains.
    CallBusy {
        channel: Token,
        task: u64,
        attempt: u64,
        name: Box<[u8]>,
    },
    /// A whole connector-owned document released after every reflected commit.
    ApplicationDocument {
        watcher: Token,
        number: u16,
        document: Box<connector::ClientDocument>,
    },
    /// One connector-owned read terminal, held until durable.
    ApplicationRead {
        reply: ReplyTo,
        number: u16,
        answer: Result<connector::ClientDocument, connector::DocumentMissing>,
    },
    /// The connector's own terminal, released by the journal after durability.
    Application {
        to: ReplyTo,
        number: u16,
        outcome: connector::ApplicationOutcome,
    },
    /// One committed whole-tree projection handoff.
    Projection {
        connector: u16,
        feed: Box<core::ProjectionFeed>,
    },
    /// One committed inbox word for its current host.
    Message {
        channel: Token,
        task: u64,
        attempt: u64,
        word: tasks::Word,
    },
    /// An engine continuation, released with the writes of its decision.
    Resume(engine::Resume),
    Party(party::Out),
    /// A committed host answer to render.
    Assemble(host::Assemble),
    /// A report for the application released by the decision.
    EngineApplication(application::Out),
    /// A connector continuation released back to its owner after the commit.
    Connector(Connector, jig::Released),
    /// A held engine load, released after preceding commits.
    Store(engine_store::Out),
    /// A connector-owned load, released after preceding commits.
    ConnectorLoad {
        number: u16,
        after: Option<Box<[u8]>>,
    },
    /// An answer with its original opaque call name and durability class.
    CallAnswer {
        channel: Token,
        task: u64,
        attempt: u64,
        name: Box<[u8]>,
        call: core::SettledCall,
        /// Writes wait for commitment; reads use the journal's door.
        writes: bool,
    },
    /// A prepared worker assignment, after the claim is durable.
    Assigned {
        channel: Token,
        assignment: Assignment,
    },
    /// A post-commit continuation inside the core's fleet.
    Hosting(Assembled),
    /// Connector output to its fake system.
    System {
        connector: u16,
        call: connector::SystemRequest,
    },
    /// A fresh read owed after this run's loss committed.
    LostRead {
        connector: u16,
        task: u64,
        attempt: u64,
        resource: tasks::Name,
        call: connector::SystemRequest,
    },
    /// A procedure is due at its owning connector.
    Procedure {
        task: u64,
        step: u64,
        connector: u16,
        code: u16,
        context: Box<tasks::RunContext>,
    },
}

pub use jig_domain_core::Assignment;

/// What the root asks its surrounding world to do.
#[derive(Debug)]
pub enum Request {
    Workers(Box<[core::settings::WorkerSetting]>),
    /// The store's names, replaced before the catalogue decision commits (domain/engine/settings-catalogue.md, 1).
    StoreCatalogue {
        names: Box<[core::settings::ModelName]>,
    },
    /// The clients' catalogue, after the store's replacement (domain/engine/settings-catalogue.md, 1).
    ClientsCatalogue {
        models: Box<[core::settings::CatalogueModel]>,
    },
    /// Return a connector input to its owner during the drain.
    Busy {
        event: Box<Event>,
    },
    /// Apply one numbered transaction as a whole.
    Commit {
        number: u64,
        writes: Queue<Write>,
    },
    /// Release one output only after its prerequisite commit.
    Deliver(Delivery),
    /// Take up or drop a typed fixture call in the protocol stand’s connector.
    Staged(jig_domain_contract::requests::Ask),
    Party(party::Out),
    /// A host response to render without waiting for a commit.
    Assemble(host::Assemble),
    /// An immediate application response.
    ApplicationNow(application::Out),
    Account(jig_domain_accounts::Request),
    /// A failed store commit stopped this root.
    Stop,
}

/// A test input at the root boundary.
#[derive(Debug)]
pub enum Event {
    /// An input from a scripted engine peer.
    Engine(core::Event),
    /// A channel opening, record or loss in the hub vocabulary.
    Link { channel: Token, link: link::Event },
    /// The service begins its drain.
    Stop,
    /// Prepare and watch the application's typed subject in the client's declared scope.
    WatchApplication {
        watcher: Token,
        sign_in: u64,
        scope: jig_domain_people::ApplicationScope,
        number: u16,
        subject: connector::ClientSubject,
        window: core::documents::Window,
    },
    /// Prepare and read one typed connector document without a key.
    ReadApplication {
        reply: ReplyTo,
        sign_in: u64,
        scope: jig_domain_people::ApplicationScope,
        number: u16,
        subject: connector::ClientSubject,
        window: core::documents::Window,
    },
    /// A protocol-decoded application value with its independently computed
    /// digest, and the number and digest of a value it carried, already kept
    /// in the secrets' store (`protocol/client/README.md`, section 3).
    Application {
        reply_to: ReplyTo,
        sign_in: u64,
        key: [u8; 16],
        scope: jig_domain_people::ApplicationScope,
        number: u16,
        digest: [u8; 32],
        value: connector::ApplicationRequest,
        carried: Option<core::Carried>,
    },
    /// A correlated reply to the connector's fresh read after a lost writer.
    WriterRead { connector: u16, resource: tasks::Name, event: connector::SystemEvent },
    /// A numbered connector's independent retry deadline elapsed.
    ConnectorTimer { number: u16 },
    /// Begin the start at the store's open.
    StartBegin { pending: bool },
    /// A page of a numbered connector's own live records.
    ConnectorPage { number: u16, records: Box<[connector::Record]>, after: Option<Box<[u8]>> },
    /// The store refused a page with its own typed cause; engine loads also receive `Failed`.
    StartPageRefused { load: Option<Token>, failure: jig_protocol_store::restore::Failure },
    /// Drive one due child timer through the same decision barrier.
    Timer(core::Timer),
    /// A core-owned event from a scripted test peer.
    CoreForTest(test_support::CoreEvent),
    /// An answer on the engine’s store port.
    Store(engine_store::In),
    /// A generation named by the application's credential source.
    Credential { number: u32, generation: u64, valid: skein_lib::Duration },
    /// One numbered connector's input from its system or a scripted peer.
    Connector { number: u16, event: connector::Event },
    /// A scripted connector's projection write for a tracked goal.
    ProjectionEffect { goal: u64, number: u16, effect: connector::Effect },
    /// A decoded call for an offered topic.
    TopicCall { to: ReplyTo, key: core::CallKey, number: u16, topic: u16 },
    /// A decoded named effect call, whose payload stays with its connector.
    EffectCall {
        to: ReplyTo,
        key: core::CallKey,
        number: u16,
        effect: connector::Effect,
        deadline: Wall,
        proposal: Option<Box<[u8]>>,
    },
    /// The rendered answer to a read or an undecodable call, with no durable call record.
    CallAnswered { to: ReplyTo, call: core::SettledCall },
    /// A scripted worker's retained turn, including its opaque body.
    Turn {
        channel: Token,
        task: u64,
        attempt: u64,
        turn: u32,
        cumulative: u64,
        read: Option<u64>,
        opens_window: bool,
        refused: Box<[u64]>,
        transcript: Box<[u8]>,
    },
    /// A scripted worker's retained terminal answer.
    Answer {
        channel: Token,
        task: u64,
        attempt: u64,
        cumulative: u64,
        end: tasks::End,
        read: Option<u64>,
        refused: Box<[u64]>,
    },
    /// A bounded store page of prior opaque turns; pages arrive oldest first.
    /// Store acknowledgement of this exact commit number.
    Committed { number: u64, fill: u64 },
    /// A store failure of this exact commit number.
    Failed { number: u64 },
}

impl Event {
    /// A test peer's answer or observation on the connector port.
    #[must_use]
    pub fn connector_up(number: u16, up: jig::Up) -> Self {
        Self::Engine(core::Event::Connector(Connector(number), up))
    }

    /// A test connector reports a hold without a resource source.
    #[must_use]
    pub fn connector_hold(number: u16, task: u64, why: tasks::Hold) -> Self {
        Self::connector_up(
            number,
            jig::Up::Resources(jig::resources::Up::Hold { fence: None, task, why, source: None }),
        )
    }
}

/// The journal's sizes (`domain/root.md` 4, 10).
#[derive(Clone, Copy, Debug)]
pub struct JournalSizes {
    /// Commits in flight at once: the store's `sizes::Commits::in_flight` and the watermark's first term.
    pub commits: u32,
    /// Unique writes in one commit: the store's commit edge, `sizes::Commits::writes`.
    pub writes: u32,
    /// Outputs the journal's door holds (`Journal::now`): the watermark's second term.
    pub door: u32,
    /// Held outputs the journal releases in one call (`Journal::uncapped`).
    pub release: u32,
}

/// Child bounds, synchronous route capacity and admission pacing for the test root.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// The core's bounded state and route buffers.
    pub engine: core::Limits,
    /// Each test connector's bounded state and output.
    pub connector: connector::Limits,
    /// Journal release pacing and capacities used for conservative pricing.
    pub journal: JournalSizes,
    /// New external work waits while the backlog is at or past this many
    /// entries (skein's `programming-model.md`, 7.1); a pacing limit,
    /// not a memory one.
    pub watermark: u32,
    /// Public admission watermark (jig/docs/design/domain/root.md, 10).
    pub public_watermark: u32,
    /// At most this many synchronous child continuations per decision.
    pub routes: u32,
}

/// The watermark's default: the journal's commits plus the outputs its
/// door holds (`domain/root.md` 10).
#[must_use]
pub fn default_watermark(journal: &JournalSizes) -> u32 {
    journal.commits.checked_add(journal.door).expect("journal commits plus door outputs fit")
}

/// The testing application's two numbered connectors.
#[derive(Debug)]
pub struct Config {
    /// The core's configuration.
    pub core: core::Config,
    /// Connector one.
    pub first: connector::Config,
    /// Connector two.
    pub second: connector::Config,
    /// Resource kinds for connectors one and two, respectively.
    pub resource_kinds: [Box<[ResourceKind]>; 2],
}

impl Config {
    /// Declare just the connectors the core configuration names.
    #[must_use]
    pub fn declarations(&self) -> Box<[Declaration]> {
        let [first, second] = &self.resource_kinds;
        let mut declarations = List::with_capacity(2);
        for number in &self.core.connectors {
            let (config, resources) = match *number {
                1 => (&self.first, first),
                2 => (&self.second, second),
                _ => continue,
            };
            declarations
                .push(routes::declaration(Connector(*number), config, resources))
                .expect("the testing application has two connectors");
        }
        declarations.into_boxed()
    }
}

#[derive(Debug)]
#[expect(clippy::struct_excessive_bools, reason = "catalogue release and restart progress are independent")]
pub struct Domain {
    brief_failures: Queue<(u64, jig_domain_brief::GatherFailure)>,
    next_token: u64,
    topic_calls: Map<Token, (ReplyTo, core::CallKey, u16)>,
    engine: Engine,
    scripted_part: Option<jig_domain_people::PartyIntent>,
    scripted_part_reply: Option<(Token, Option<jig_domain_people::Outcome>)>,
    engine_now: Time,
    engine_wall: Wall,
    stopping: bool,
    settling: bool,
    first: connector::Domain,
    second: connector::Domain,
    journal: Journal<Write, Delivery>,
    now: Queue<Request>,
    catalogue_pending: bool,
    store_answers: Queue<Box<Event>>,
    busy: Queue<Box<Event>>,
    decision_wrote: bool,
    decision_numbering: Option<u64>,
    stopped_reported: bool,
    start_opened: bool,
    restored_deployment: bool,
    start_phase: Option<core::start::Phase>,
    start_failure: Option<(core::start::Phase, core::start::Failure)>,
    rehearsing: bool,
    rehearsed: bool,
    start_page_failure: Option<(core::start::Phase, jig_protocol_store::restore::Failure)>,
}

impl Domain {
    /// Script the next fake application's core part instead of its release.
    pub fn stage_application_part(&mut self, part: jig_domain_people::PartyIntent) {
        assert!(self.scripted_part.is_none() && self.scripted_part_reply.is_none(), "one scripted part at a time");
        self.scripted_part = Some(part);
    }

    /// The scripted application's reply, before the fake translates it to its own outcome.
    pub fn take_application_part_answer(&mut self) -> Option<jig_domain_people::Outcome> {
        self.scripted_part_reply.take()?.1
    }

    /// Retain holdings reports and answers so a world can delay, lose or interleave
    /// connector traffic (jig/docs/design/domain/tasks/holds.md, 2).
    /// Delay selected resource observations while still answering holdings in the decision.
    pub fn delay_holding_reports(&mut self, number: u16, choices: Box<[bool]>) {
        numbered(self, number).delay_holding_reports(choices);
    }

    pub fn take_holding_report(&mut self, number: u16) -> Option<core::Event> {
        let up = numbered(self, number).take_holding_report()?;
        Some(core::Event::Connector(Connector(number), jig::Up::Resources(up)))
    }

    #[must_use]
    pub fn remark_first(&self) -> Event {
        Event::connector_up(1, jig::Up::Requests(jig::requests::Up::Marked { subjects: self.first.document_names() }))
    }

    /// Hold the test connector's per-answer part asks until the world answers.
    pub fn script_parts(&mut self) {
        self.first.script_parts();
        self.second.script_parts();
    }

    pub fn take_parts(&mut self) -> Option<(u16, core::PartsAsk)> {
        if let Some(ask) = self.first.take_parts() {
            return Some((1, ask));
        }
        Some((2, self.second.take_parts()?))
    }

    /// Hold the fake connector's wait reports to expose the view before delivery.
    pub fn script_wait_reports(&mut self) {
        self.first.script_wait_reports();
        self.second.script_wait_reports();
    }

    pub fn take_wait_report(&mut self) -> Option<core::Event> {
        if let Some(up) = self.first.take_wait_report() {
            return Some(core::Event::Connector(Connector(1), jig::Up::Procedures(up)));
        }
        Some(core::Event::Connector(Connector(2), jig::Up::Procedures(self.second.take_wait_report()?)))
    }

    /// The latest report refusal delivered to the selected fake connector.
    #[must_use]
    pub const fn wait_refusal(&self, number: u16) -> Option<(u64, &'static str)> {
        match number {
            1 => self.first.wait_refusal(),
            2 => self.second.wait_refusal(),
            _ => None,
        }
    }

    /// The first connector's last step receipt, including passed messages.
    #[must_use]
    pub fn step_passed(&self) -> Option<(u64, &[(u32, jig::ops::Party)])> {
        self.first.step_passed()
    }

    /// The first connector's last made step.
    #[must_use]
    pub fn step_made(&self) -> Option<(u64, Option<u64>, &[u64])> {
        self.first.step_made()
    }

    /// The first connector's last refused step.
    #[must_use]
    pub const fn step_refused(&self) -> Option<(u64, Option<u64>, jig::ops::Refusal)> {
        self.first.step_refused()
    }

    /// Hold workspace completions for deterministic preparation interleavings.
    pub fn script_workspaces(&mut self) {
        self.first.script_plans();
    }

    pub const fn refuse_next_claim(&mut self) {
        self.first.refuse_next_claim();
    }

    /// Fail each brief assembly until the world clears the script.
    pub fn script_brief_failure(&mut self, failure: Option<jig_domain_brief::GatherFailure>) {
        self.first.script_brief_failure(failure);
    }

    /// Take one failure observed by the application's log route.
    pub fn take_brief_failure(&mut self) -> Option<(u64, jig_domain_brief::GatherFailure)> {
        self.brief_failures.pop()
    }

    /// Take one held completion; the world delivers it through the root's entrance.
    pub fn take_workspace(&mut self) -> Option<Event> {
        let event = self.first.take_plan()?;
        Some(Event::Connector { number: 1, event })
    }

    /// The composed engine, for the world's timer queries.
    #[must_use]
    pub fn engine(&self) -> &Engine {
        &self.engine
    }

    /// Drive the engine past the root in a world that scripts a hand-off.
    pub fn engine_mut(&mut self) -> &mut Engine {
        &mut self.engine
    }

    /// Inspect the testing root through the core's test-access gate.
    #[must_use]
    pub fn core(&self) -> &core::Core {
        core::test_access::core(&self.engine)
    }

    /// Let a world supply connector release answers (jig/docs/design/domain/people/acts.md, 2).
    pub fn script_project_releases(&mut self) {
        self.first.script_project_releases();
        self.second.script_project_releases();
    }

    /// One configured connector asked to release a project during this start.
    pub fn take_project_release(&mut self) -> Option<(u16, u32)> {
        if let Some(project) = self.first.take_project_release() {
            return Some((1, project));
        }
        Some((2, self.second.take_project_release()?))
    }

    /// Borrow the core's settings; the testing root only translates this lookup.
    #[must_use]
    pub fn settings(&self) -> &core::settings::Current {
        core::test_access::core(&self.engine).settings.current()
    }

    /// Read the newest value through its owning connector (connectors.md, 17).
    pub fn setting(
        &mut self,
        env: &Env<Limits>,
        connector: u16,
        kind: u32,
        scope: u32,
        number: u32,
    ) -> Option<Box<[u8]>> {
        let token = Token::new(0);
        let mut out = Queue::uncapped();
        connector::step_system(
            numbered(self, connector),
            &env.with(env.limits.connector),
            connector::Event::ReadSetting { token, kind, scope, number },
            &mut out,
        );
        let Some(connector::Request::SettingValue { token: answered, value }) = out.pop() else {
            unreachable!("a setting read returns its value synchronously")
        };
        assert_eq!(answered, token, "the connector answers this read");
        assert!(out.is_empty(), "a setting read has one answer");
        value
    }

    /// Whether the journal has no commit or output left to drain.
    #[must_use]
    pub fn journal_idle(&self) -> bool {
        self.journal.idle()
    }

    /// The fixture's journal, for numbered writes made outside a root decision.
    #[must_use]
    pub fn journal_mut(&mut self) -> &mut Journal<Write, Delivery> {
        &mut self.journal
    }

    /// Stop this start at the switch, before its mark or any external effects
    /// (`jig/docs/design/domain/testing-fakes.md`, 1).
    pub fn rehearse(&mut self) {
        self.rehearsing = true;
    }

    /// The rehearsal served every phase through the sweep and reached the switch.
    #[must_use]
    pub const fn rehearsed(&self) -> bool {
        self.rehearsed
    }

    /// Whether startup has accepted a stored deployment header.
    #[must_use]
    pub const fn restored_deployment(&self) -> bool {
        self.restored_deployment
    }

    /// The phase last reported on the engine's application port.
    #[must_use]
    pub const fn start_phase(&self) -> Option<core::start::Phase> {
        self.start_phase
    }

    /// The engine's start refusal with the phase it refused at.
    #[must_use]
    pub fn start_failure(&self) -> Option<(Option<core::start::Phase>, core::start::Failure)> {
        let (phase, failure) = self.start_failure.as_ref()?;
        Some((Some(*phase), failure.clone()))
    }

    /// The application's store-page cause and the phase at which it stopped.
    #[must_use]
    pub fn start_page_failure(&self) -> Option<&(core::start::Phase, jig_protocol_store::restore::Failure)> {
        self.start_page_failure.as_ref()
    }

    /// Project the two connector owners' existing absolute deadlines unchanged.
    #[must_use]
    pub fn connector_deadlines(&self) -> [(u16, Option<Wall>); 2] {
        [(1, connector::next_deadline(&self.first)), (2, connector::next_deadline(&self.second))]
    }

    /// The accounts child, for a world that reads what a restart restored.
    #[must_use]
    pub fn accounts(&self) -> &jig_domain_accounts::Domain {
        &core::test_access::core(&self.engine).accounts
    }

    /// Pieces whose kind or offset the core cannot keep (domain/engine/views.md).
    #[must_use]
    pub const fn pieces_dropped(&self) -> u64 {
        core::test_access::host_pieces_dropped(&self.engine)
    }

    /// Build the testing application without issuing a store request.
    #[must_use]
    pub fn new(config: Config, limits: &Limits) -> Domain {
        assert!(limits.routes > 0, "synchronous route bound is positive");
        let declarations = config.declarations();
        let mut first = connector::Domain::new(config.first, &limits.connector);
        let mut second = connector::Domain::new(config.second, &limits.connector);
        second.address(Connector(2));
        for kind in &config.core.kinds {
            match kind.connector {
                1 => first.settings_owner(),
                2 => second.settings_owner(),
                _ => {} // Engine configuration checks the owners.
            }
        }
        let engine = Engine::new(config.core, &declarations, &limits.engine).expect("fixture core configuration");
        Domain {
            brief_failures: Queue::uncapped(),
            next_token: 1,
            topic_calls: Map::uncapped(),
            engine,
            scripted_part: None,
            scripted_part_reply: None,
            engine_now: Time::ZERO,
            engine_wall: Wall::EPOCH,
            stopping: false,
            settling: false,
            first,
            second,
            journal: Journal::uncapped(limits.journal.release, 0),
            now: Queue::uncapped(),
            catalogue_pending: false,
            store_answers: Queue::uncapped(),
            busy: Queue::uncapped(),
            decision_wrote: false,
            decision_numbering: None,
            stopped_reported: false,
            start_opened: false,
            restored_deployment: false,
            start_phase: None,
            start_failure: None,
            rehearsing: false,
            rehearsed: false,
            start_page_failure: None,
        }
    }

    #[must_use]
    pub fn ready(&self) -> bool {
        self.start_opened
    }

    /// Release retired child slots after every complete application iteration.
    pub fn reclaim(&mut self) {
        core::reclaim(&mut self.engine);
    }

    fn engine_at(&mut self, env: &Env<Limits>) -> &mut Engine {
        self.engine_now = env.now;
        self.engine_wall = env.wall;
        &mut self.engine
    }

    fn step_engine(&mut self, env: &Env<Limits>, input: core::Event, out: &mut Queue<engine::Request>) {
        match &input {
            core::Event::Application(application::In::Stopping) => self.stopping = true,
            core::Event::Application(application::In::Settling) => self.settling = true,
            core::Event::Application(
                application::In::Act { .. }
                | application::In::Charters { .. }
                | application::In::MoveRecipes { .. }
                | application::In::StartRecurring { .. }
                | application::In::PersonTask { .. }
                | application::In::Period { .. }
                | application::In::Index { .. }
                | application::In::Recall { .. }
                | application::In::EraseCharterNotes { .. }
                | application::In::Status { .. }
                | application::In::EntranceJudged { .. },
            )
            | core::Event::Account(_)
            | core::Event::Connector(..)
            | core::Event::Host(..)
            | core::Event::Hosting(_)
            | core::Event::Party(_)
            | core::Event::Resume(_)
            | core::Event::Store(_) => {}
        }
        core::step(self.engine_at(env), &env.with(env.limits.engine), input, out);
    }

    /// Engine timers use the same admission as new inputs.
    #[must_use]
    pub fn timer_admission(&self, limits: &Limits) -> Admit {
        if admission::admits(self, limits) { Admit::All } else { Admit::Finishing }
    }

    /// Whether no work can advance without another input. An assignment may
    /// still wait for a host whose next hello supplies its capacity.
    #[must_use]
    pub fn quiescent(&self) -> bool {
        self.journal.idle()
            && self.now.is_empty()
            && (!self.ready()
                || (core::due(&self.engine, self.engine_now, self.engine_wall, Admit::All)
                    != Some(core::Timer::Activate)
                    && core::idle(&self.engine)))
    }
}

use link::Work;

/// Strip the test fixture's host and engine wrappers at a story's port boundary.
#[expect(clippy::result_large_err, reason = "the input moves to its owner unchanged")]
pub fn port_input(event: Event) -> Result<core::Event, Event> {
    match event {
        Event::Engine(input) => Ok(input),
        Event::Store(input) => Ok(core::Event::Store(input)),
        Event::Link { channel, link } => Ok(core::Event::Host(Channel(channel), link)),
        Event::Turn { channel, task, attempt, turn, cumulative, read, transcript, opens_window, refused } => {
            let up = jig_domain_link::LinkUp::Turn {
                run: Token::new(task),
                attempt: Token::new(attempt),
                turn: jig_domain_link::Turn {
                    turn,
                    spent: cumulative,
                    read: messages::read(read),
                    body: transcript,
                    opens_window,
                    refused: messages::refusals(refused),
                },
            };
            Ok(core::Event::Host(Channel(channel), host::In::Up(up)))
        }
        Event::Answer { channel, task, attempt, cumulative, end, read, refused } => {
            Ok(host_end(channel, task, attempt, cumulative, end, read, refused))
        }
        other @ (Event::StartBegin { .. }
        | Event::ConnectorPage { .. }
        | Event::StartPageRefused { .. }
        | Event::Stop
        | Event::ConnectorTimer { .. }
        | Event::WriterRead { .. }
        | Event::Committed { .. }
        | Event::Failed { .. }
        | Event::ProjectionEffect { .. }
        | Event::TopicCall { .. }
        | Event::EffectCall { .. }
        | Event::Timer(_)
        | Event::CoreForTest(_)
        | Event::Credential { .. }
        | Event::WatchApplication { .. }
        | Event::ReadApplication { .. }
        | Event::Application { .. }
        | Event::CallAnswered { .. }
        | Event::Connector { .. }) => Err(other),
    }
}

fn host_end(
    channel: Token,
    task: u64,
    attempt: u64,
    cumulative: u64,
    end: tasks::End,
    read: Option<u64>,
    refused: Box<[u64]>,
) -> core::Event {
    let ended = host::Ended {
        run: Token::new(task),
        attempt: Token::new(attempt),
        answer: host::Answer::Run(Box::new(jig_domain_link::RunAnswer {
            bound: None,
            cut: Box::new([]),
            turns: 0,
            spent: cumulative,
            read: messages::read(read),
            refused: messages::refusals(refused),
            ending: messages::ending(),
        })),
        end: Some(end),
        saved: None,
        invalid_saved: false,
        invalid: false,
        part: None,
        stopped: tasks::RunStop::empty(),
    };
    core::Event::Host(Channel(channel), host::In::Ended(Box::new(ended)))
}

/// Admit one input and route all synchronous continuations inside one decision.
pub fn step(domain: &mut Domain, env: &Env<Limits>, event: Event) {
    let Ok(event) = stopping::defer(domain, event) else { return };
    match event {
        Event::StartBegin { pending } => {
            decide(domain, env, Work::Engine(core::Event::Store(engine_store::In::Opened { pending })));
        }
        Event::ConnectorPage { number, records, after } => {
            let event = connector::Event::RestoredPage { rows: records, after };
            decide(domain, env, Work::Connector { number, event });
        }
        Event::StartPageRefused { load, failure } => {
            if !domain.start_stopped() && !domain.stopping() {
                let phase = domain.start_phase().expect("page belongs to the start");
                if let Some(load) = load {
                    let result = engine_store::Answer::Failed(engine_store::Failure::Failed);
                    decide(domain, env, Work::Engine(core::Event::Store(engine_store::In::Loaded { load, result })));
                }
                domain.start_page_failure = Some((phase, failure));
            }
        }
        Event::Link { channel, link } => decide(domain, env, Work::Engine(core::Event::Host(Channel(channel), link))),
        Event::Stop => decide(domain, env, Work::Engine(core::Event::Application(application::In::Stopping))),
        Event::Application { reply_to, sign_in, key, scope, number, digest, value, carried } => {
            decide(domain, env, Work::Application { reply_to, sign_in, key, scope, number, digest, value, carried });
        }
        Event::ConnectorTimer { number } => decide(domain, env, Work::ConnectorFire { number }),
        Event::WriterRead { connector, resource, event } => {
            decide(
                domain,
                env,
                Work::Connector { number: connector, event: connector::Event::WriterRead { resource, event } },
            );
        }
        Event::Committed { number, fill } => {
            domain.journal.committed(number);
            decide(domain, env, Work::Engine(core::Event::Store(engine_store::In::Fill { bytes: fill })));
        }
        Event::Failed { number } => domain.journal.failed(number),
        Event::ProjectionEffect { goal, number, effect } => {
            decide(domain, env, Work::ProjectionEffect { goal, number, effect });
        }
        Event::TopicCall { to, key, number, topic } => decide(domain, env, Work::TopicCall { to, key, number, topic }),
        Event::EffectCall { to, key, number, effect, deadline, proposal } => {
            decide(domain, env, Work::EffectCall { to, key, number, effect, deadline, proposal });
        }
        Event::Timer(timer) => decide(domain, env, Work::Timer(timer)),
        Event::CoreForTest(event) => decide(domain, env, Work::CoreForTest(event)),
        Event::Engine(input) => decide(domain, env, Work::Engine(input)),
        Event::Store(answer) => decide(domain, env, Work::Engine(core::Event::Store(answer))),
        Event::Credential { number, generation, valid } => decide(
            domain,
            env,
            Work::Engine(core::Event::Account(jig_domain_accounts::Event::Credential { number, generation, valid })),
        ),
        Event::WatchApplication { watcher, sign_in, scope, number, subject, window } => {
            decide(domain, env, Work::WatchApplication { watcher, sign_in, scope, number, subject, window });
        }
        Event::ReadApplication { reply, sign_in, scope, number, subject, window } => {
            decide(domain, env, Work::ReadApplication { reply, sign_in, scope, number, subject, window });
        }
        Event::CallAnswered { to, call } => {
            decide(domain, env, Work::Engine(core::Event::Hosting(Hosting::Answered { to, answer: Some(call) })));
        }
        Event::Connector { number, event } => decide(domain, env, Work::Connector { number, event }),
        event @ Event::Turn { .. } => {
            let Ok(input) = port_input(event) else { unreachable!("a turn is a hosts' port input") };
            decide(domain, env, Work::Engine(input));
        }
        Event::Answer { channel, task, attempt, cumulative, end, read, refused } => {
            decide(domain, env, Work::Answer { channel, task, attempt, cumulative, end, read, refused });
        }
    }
}

/// Route a scripted engine decision's outputs through the normal journal boundary.
/// Test peers may step the engine several times before giving the decision back.
pub fn accept_engine_outputs(domain: &mut Domain, env: &Env<Limits>, out: Queue<engine::Request>) {
    decide(domain, env, Work::EngineOutputs(out));
}

#[expect(clippy::too_many_lines, reason = "one bounded decision routes the complete root work vocabulary")]
fn decide(domain: &mut Domain, env: &Env<Limits>, first: Work) {
    // A refused start leaves its decision unaccepted; the root takes no other.
    if domain.journal.stopped() || domain.start_stopped() {
        return;
    }
    let mut decision = domain.journal.decide();
    domain.decision_wrote = false;
    let mut stopping_finish = false;
    let mut work = Queue::uncapped();
    work.push(first);
    for _ in 0..env.limits.routes {
        let Some(next) = work.pop() else {
            if !domain.ready() {
                break;
            }
            let mut out = Queue::uncapped();
            core::finish(&mut domain.engine, &env.with(env.limits.engine), &mut out);
            let done = out.is_empty();
            route_engine(domain, &mut decision, out, &mut work);
            if done && work.is_empty() {
                break;
            }
            continue;
        };
        match next {
            Work::WatchApplication { watcher, sign_in, scope, number, subject, window } => {
                let token = domain.fresh();
                if number == 1 || number == 2 {
                    work.push(Work::Connector { number, event: connector::Event::DocumentPrepare { token, subject } });
                }
                work.push(Work::Engine(core::Event::Party(party::In::Watch {
                    watcher,
                    sign_in,
                    subject: core::documents::Watched::Application { scope, connector: number, subject: token },
                    window,
                })));
            }
            Work::ReadApplication { reply, sign_in, scope, number, subject, window } => {
                let token = domain.fresh();
                if number == 1 || number == 2 {
                    work.push(Work::Connector { number, event: connector::Event::DocumentPrepare { token, subject } });
                }
                work.push(Work::Engine(core::Event::Party(party::In::Read {
                    reader: core::reads::Reader::Party { reply, sign_in },
                    read: core::reads::Read::Application { scope, connector: number, read: token, window },
                })));
            }
            Work::Application { reply_to, sign_in, key, scope, number, digest, value, carried } => {
                let owner = domain.fresh();
                if number == 1 || number == 2 {
                    work.push(Work::Connector { number, event: connector::Event::ApplicationPrepare { owner, value } });
                }
                work.push(Work::Engine(core::Event::Party(party::In::Act {
                    act: Box::new(jig_domain_contract::ops::Act::one(
                        jig_domain_contract::ops::Actor::Party { reply: reply_to, sign_in, key },
                        scope,
                        jig_domain_contract::ops::Op::Application { connector: number, digest },
                    )),
                    carrying: Some(core::Carrying::Application { owner, carried, named_tasks: Box::new([]) }),
                    models: Box::new([]),
                })));
            }
            Work::ConnectorFire { number } => {
                let mut out = Queue::uncapped();
                connector::fire(numbered(domain, number), &env.with(env.limits.connector), &mut out);
                route_connector(domain, env, &mut decision, number, &mut out, &mut work);
            }
            Work::ProjectionEffect { goal, number, effect } => {
                let owner = routes::ask_effect_owner(domain, env, number);
                work.push(Work::Connector {
                    number,
                    event: connector::Event::StageEffect {
                        owner,
                        effect,
                        start: Some(jig::effects::EffectOrigin::Projection { goal, entry: None }),
                    },
                });
            }
            Work::TopicCall { to, key, number, topic } => topics::start(domain, to, key, number, topic, &mut work),
            Work::EffectCall { to, key, number, effect, deadline, proposal } => {
                let owner = routes::ask_effect_owner(domain, env, number);
                work.push(Work::Connector {
                    number,
                    event: connector::Event::StageEffect { owner, effect, start: None },
                });
                let origin = match proposal {
                    Some(reason) => core::EffectOrigin::Propose { to, key, reason, as_holder: false },
                    None => core::EffectOrigin::Call { to, key, deadline },
                };
                work.push(Work::Engine(core::Event::Connector(
                    Connector(number),
                    jig::Up::Effects(jig::effects::Up::Start { owner, origin }),
                )));
            }
            Work::Timer(timer) => {
                let mut out = Queue::uncapped();
                core::fire(domain.engine_at(env), &env.with(env.limits.engine), timer, &mut out);
                route_engine(domain, &mut decision, out, &mut work);
            }
            Work::Engine(core::Event::Party(party::In::PublicRead { reply, read })) => {
                client_documents::public_start(domain, env, &mut decision, reply, read, &mut work);
            }
            Work::CoreForTest(event) => {
                let mut out = Queue::uncapped();
                test_support::step_core_for_test(domain.engine_at(env), &env.with(env.limits.engine), event, &mut out);
                route_engine(domain, &mut decision, out, &mut work);
            }
            Work::Engine(input) => routes::step_engine(domain, env, &mut decision, input, &mut work),
            Work::EngineOutputs(out) => route_engine(domain, &mut decision, out, &mut work),
            Work::Finish => stopping_finish = domain.stopping(),
            Work::Connector { number, event } => {
                let mut requests = Queue::uncapped();
                let connector = numbered(domain, number);
                connector::step(connector, &env.with(env.limits.connector), event, &mut requests);
                route_connector(domain, env, &mut decision, number, &mut requests, &mut work);
            }
            Work::ConnectorResume { number } => {
                let mut requests = Queue::uncapped();
                connector::resume(numbered(domain, number), &mut requests);
                route_connector(domain, env, &mut decision, number, &mut requests, &mut work);
            }
            Work::Answer { channel, task, attempt, cumulative, end, read, refused } => {
                let input = host_end(channel, task, attempt, cumulative, end, read, refused);
                let mut out = Queue::uncapped();
                domain.step_engine(env, input, &mut out);
                route_engine(domain, &mut decision, out, &mut work);
            }
        }
    }
    assert!(work.is_empty(), "decision_work_finished: synchronous hand-offs finish before the next entrance");
    let mut out = Queue::uncapped();
    core::seal(&mut domain.engine, domain.decision_wrote, &mut out);
    if stopping_finish {
        assert!(!domain.decision_wrote && out.is_empty(), "stopping continuation makes no commit");
    }
    route_engine(domain, &mut decision, out, &mut work);
    if !domain.start_stopped() {
        domain.journal.accept(decision);
        if let Some(commits) = domain.decision_numbering.take() {
            domain.journal.restore_numbering(commits);
            domain.restored_deployment = true;
        }
    }
}

impl Domain {
    fn fresh(&mut self) -> Token {
        let token = Token::tagged(0, self.next_token).expect("root continuation names");
        self.next_token = self.next_token.checked_add(1).expect("root continuation names");
        token
    }

    fn start_stopped(&self) -> bool {
        self.start_page_failure.is_some() || self.start_failure.is_some()
    }
}

fn numbered(domain: &mut Domain, number: u16) -> &mut connector::Domain {
    match number {
        1 => &mut domain.first,
        2 => &mut domain.second,
        _ => unreachable!("testing application has exactly two connectors"),
    }
}

/// Drain at most one commit and all currently durable outputs.
pub fn release(domain: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    release_inner(domain, env, out, false);
}

/// Release continuations at the journal boundary for the conformance loop.
pub fn release_ports(domain: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>) {
    release_inner(domain, env, out, true);
}

/// The next due engine or connector timer, under this root's admission.
#[must_use]
pub fn due(domain: &Domain, env: &Env<Limits>) -> Option<Event> {
    if !domain.ready() || domain.stopping() {
        return None;
    }
    if let Some(timer) = core::due(&domain.engine, env.now, env.wall, domain.timer_admission(&env.limits)) {
        return Some(Event::Timer(timer));
    }
    for (number, deadline) in domain.connector_deadlines() {
        if let Some(deadline) = deadline
            && deadline <= env.wall
        {
            return Some(Event::ConnectorTimer { number });
        }
    }
    None
}

fn release_inner(domain: &mut Domain, env: &Env<Limits>, out: &mut Queue<Request>, ports: bool) {
    admission::resume(domain, env);
    if ports {
        continue_ready(domain, env, false);
    }
    stopping::release(domain, out);

    if domain.journal.stopped() || domain.start_stopped() {
        while let Some(request) = domain.now.pop() {
            if let report @ Request::ApplicationNow(application::Out::Start { .. } | application::Out::Refused { .. }) =
                request
            {
                out.push(report);
            }
        }
        if !domain.stopped_reported {
            domain.stopped_reported = true;
            out.push(Request::Stop);
        }
        return;
    }
    if domain.catalogue_pending {
        domain.catalogue_pending = false;
        for _ in 0..domain.now.len() {
            let request = domain.now.pop().expect("catalogue output count");
            out.push(request);
        }
    }
    if let Some(commit) = domain.journal.commit() {
        out.push(Request::Commit { number: commit.number, writes: commit.writes });
    }
    let mut ready = Queue::uncapped();
    let _released = domain.journal.release(&mut ready);
    for _ in 0..ready.len() {
        let delivery = ready.pop().expect("release count");
        match delivery {
            continuation @ (Delivery::Resume(_) | Delivery::Connector(..) | Delivery::Hosting(_)) if ports => {
                out.push(Request::Deliver(continuation));
            }
            Delivery::Resume(resume) => decide(domain, env, Work::Engine(core::Event::Resume(resume))),
            Delivery::Store(engine_store::Out::Switch) if domain.rehearsing => domain.rehearsed = true,
            Delivery::Assemble(answer) => out.push(Request::Deliver(Delivery::Assemble(answer))),
            Delivery::Connector(number, released) => match number.0 {
                1 => decide(domain, env, Work::Connector { number: 1, event: connector::Event::Released(released) }),
                2 => decide(domain, env, Work::Connector { number: 2, event: connector::Event::Released(released) }),
                _ => unreachable!("engine releases to a configured connector"),
            },
            Delivery::Hosting(input) => {
                step(domain, env, Event::Engine(core::Event::Hosting(Hosting::Assembled(input))));
            }
            other @ (Delivery::Party(_)
            | Delivery::Store(_)
            | Delivery::ConnectorLoad { .. }
            | Delivery::ApplicationDocument { .. }
            | Delivery::AssignedJob { .. }
            | Delivery::Link { .. }
            | Delivery::Host { .. }
            | Delivery::ApplicationRead { .. }
            | Delivery::Application { .. }
            | Delivery::ProjectMade { .. }
            | Delivery::EngineApplication(_)
            | Delivery::Projection { .. }
            | Delivery::Message { .. }
            | Delivery::CallBusy { .. }
            | Delivery::CallAnswer { .. }
            | Delivery::Assigned { .. }
            | Delivery::System { .. }
            | Delivery::LostRead { .. }
            | Delivery::Procedure { .. }) => out.push(Request::Deliver(other)),
        }
    }
    for _ in 0..domain.now.len() {
        let now = domain.now.pop().expect("bounded now count");
        out.push(now);
    }
    if !ports {
        continue_ready(domain, env, true);
    }
}

fn continue_ready(domain: &mut Domain, env: &Env<Limits>, timers: bool) {
    if domain.stopping() {
        if !core::idle(&domain.engine) {
            decide(domain, env, Work::Finish);
        }
        return;
    }
    if resume_restart_outbox(domain, env) {
        return;
    }
    if domain.journal.idle() && domain.ready() {
        if let Some(number) = closing_connector(domain) {
            decide(domain, env, Work::ConnectorResume { number });
            return;
        }
        if !timers {
            return;
        }
        let admit = domain.timer_admission(&env.limits);
        let timer = core::due(&domain.engine, env.now, env.wall, admit);
        if let Some(timer @ (core::Timer::Activate | core::Timer::Advance)) = timer {
            decide(domain, env, Work::Timer(timer));
        } else if !core::idle(&domain.engine) {
            // Other timers are delivered outside release. Resume here even when
            // one of them masks Advance in the timer query.
            decide(domain, env, Work::Timer(core::Timer::Advance));
        } else if timers_due(domain, env, admit, timer) {
            decide(domain, env, Work::Finish);
        }
    }
}

fn timers_due(domain: &Domain, env: &Env<Limits>, admit: Admit, timer: Option<core::Timer>) -> bool {
    if timer.is_some()
        || (admit == Admit::Finishing && core::due(&domain.engine, env.now, env.wall, Admit::All).is_some())
    {
        return true;
    }
    for (_, due) in domain.connector_deadlines() {
        if let Some(due) = due
            && due <= env.wall
        {
            return true;
        }
    }
    false
}

fn closing_connector(domain: &Domain) -> Option<u16> {
    if connector::closing_ready(&domain.first) {
        Some(1)
    } else if connector::closing_ready(&domain.second) {
        Some(2)
    } else {
        None
    }
}

fn resume_restart_outbox(domain: &mut Domain, env: &Env<Limits>) -> bool {
    if !domain.journal.idle() {
        return false;
    }
    let number = if connector::restart_ready(&domain.first, &env.with(env.limits.connector)) {
        1
    } else if connector::restart_ready(&domain.second, &env.with(env.limits.connector)) {
        2
    } else {
        return false;
    };
    decide(
        domain,
        env,
        Work::Connector { number, event: connector::Event::Restart(connector::RestartStep::SettleOutbox) },
    );
    true
}

fn write(domain: &mut Domain, decision: &mut Decision<Write, Delivery>, value: Write) {
    domain.decision_wrote = true;
    decision.push_write(value);
}

fn hold(decision: &mut Decision<Write, Delivery>, value: Delivery) {
    decision.push_held(value);
}

// The translations below are deliberately exhaustive: a new boundary variant
// must make the testing application say how it crosses its root.
mod assemble;
mod client_documents;
pub mod link;
mod messages;
pub mod parts;
mod routes;
pub use connector::procedure_input;
mod stopping;
#[cfg(test)]
mod tests;
mod topics;
use routes::{route_connector, route_engine};
#[path = "tests/support.rs"]
pub mod test_support;

mod limits;
pub use limits::valid;
mod admission;
pub use admission::{Class, class, try_step};

/// Settings rows accompanying a deployment header in a seeded test store.
#[must_use]
pub fn initial_settings(defaults: &core::settings::Defaults) -> Box<[core::Record]> {
    use core::settings as s;
    let count = u32::try_from(defaults.charters.len())
        .expect("fixture charters")
        .checked_add(u32::try_from(defaults.templates.len()).expect("fixture templates"))
        .expect("fixture settings count")
        .checked_add(defaults.policies.len())
        .expect("fixture settings count")
        .checked_add(4)
        .expect("fixture settings count");
    let mut rows = List::with_capacity(count);
    for charter in &defaults.charters {
        rows.push(core::Record::Core(core::CoreRecord::Settings(s::Record::Default {
            setting: s::Setting::Charter(charter.number),
            default: s::Default { value: s::Value::Charter(Box::new(charter.clone())), revision: 1 },
        })))
        .expect("fixture settings count");
    }
    for template in &defaults.templates {
        rows.push(core::Record::Core(core::CoreRecord::Settings(s::Record::Default {
            setting: s::Setting::Template(template.number),
            default: s::Default { value: s::Value::Template(Box::new(template.clone())), revision: 1 },
        })))
        .expect("fixture settings count");
    }
    for (&number, policy) in &defaults.policies {
        rows.push(core::Record::Core(core::CoreRecord::Settings(s::Record::Default {
            setting: s::Setting::Policy(number),
            default: s::Default { value: s::Value::Policy(Box::new(policy.clone())), revision: 1 },
        })))
        .expect("fixture settings count");
    }
    rows.push(core::Record::Core(core::CoreRecord::Settings(s::Record::Default {
        setting: s::Setting::Rules,
        default: s::Default { value: s::Value::Rules(Box::new(defaults.rules.clone())), revision: 1 },
    })))
    .expect("fixture settings count");
    rows.push(core::Record::Core(core::CoreRecord::Settings(s::Record::Default {
        setting: s::Setting::Limits,
        default: s::Default { value: s::Value::Limits(defaults.limits.clone()), revision: 1 },
    })))
    .expect("fixture settings count");
    rows.push(core::Record::Core(core::CoreRecord::Settings(s::Record::Revision {
        history: false,
        revision: s::Revision {
            applications: Box::default(),
            head: s::Head {
                number: 1,
                against: 0,
                at: Wall::EPOCH,
                by: s::Decider::FirstStart,
                proposal: None,
                moved: false,
            },
            items: Box::new([]),
        },
    })))
    .expect("fixture settings count");
    rows.push(core::Record::Core(core::CoreRecord::Settings(s::Record::Extent { oldest: 0, keys: 1 })))
        .expect("fixture settings count");
    rows.into_boxed()
}

/// The same fixture rows from an unmodified core's already loaded binary defaults.
#[must_use]
pub fn initial_settings_current(current: &core::settings::Current) -> Box<[core::Record]> {
    use core::settings as s;
    let names = current.offered();
    let mut rows = List::with_capacity(names.len().checked_add(2).expect("fixture settings count"));
    for &setting in &names {
        rows.push(core::Record::Core(core::CoreRecord::Settings(s::Record::Default {
            setting,
            default: s::Default {
                value: current.value(setting).expect("offered fixture default").clone(),
                revision: 1,
            },
        })))
        .expect("fixture settings count");
    }
    rows.push(core::Record::Core(core::CoreRecord::Settings(s::Record::Revision {
        history: false,
        revision: s::Revision {
            applications: Box::default(),
            head: s::Head {
                number: 1,
                against: 0,
                at: Wall::EPOCH,
                by: s::Decider::FirstStart,
                proposal: None,
                moved: false,
            },
            items: Box::new([]),
        },
    })))
    .expect("fixture settings count");
    rows.push(core::Record::Core(core::CoreRecord::Settings(s::Record::Extent { oldest: 0, keys: 1 })))
        .expect("fixture settings count");
    rows.into_boxed()
}
