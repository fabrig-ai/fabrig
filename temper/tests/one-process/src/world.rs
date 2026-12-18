//! One real startup, native person, hosted agent and git, and loopback byte peers.
mod line_sign_in;
pub use line_sign_in::{LineSignIn, line_sign_in};

use crate::{
    fixtures,
    referee::{self, Capture, Store, Wire},
    stories,
};
mod hooks;
pub use crate::ctl::Answer as CtlAnswer;
pub use hooks::HookReceipt;
use jig_client_protocol_link::Signing;
use skein_fake_peers::forge::{Delivery, Observation};
use skein_fake_person::{Doing, Face, Find, Found, Next, Step, TreeFace};
use skein_io::kernel::{Complete, Exit, Fd, Submit};
use skein_lib::{Duration, Queue, Time, Wall};
use skein_shell::Host;
use skein_world::{Inherited, Memory};
use std::{cell::RefCell, net::SocketAddr, rc::Rc};
use temper_client_shell_terminal::client::{NativeClient, Settings as ClientSettings, Start};
use temper_playground::{
    Links,
    machine::{self, Machine, SignalHost},
    programs::{self, Harness, Parameters, Role},
    service::Observe,
};
#[derive(Clone, Copy, Debug)]
pub struct Settings {
    pub seed: u64,
    pub config: skein_sim::Config,
    pub memory: Memory,
}
#[derive(Clone, Copy, Debug)]
pub enum Story {
    Chat { words: &'static [u8] },
    ChatReadThenWait { words: &'static [u8] },
    CopyChat { words: &'static [u8], read_then_wait: bool },
    NoWelcome,
    ModelsList,
    Adoption,
    Adopt,
    Merge,
    HeldChange,
    CodingAtStop,
    PlaygroundA,
    PlaygroundReply,
}
impl Story {
    pub(crate) const fn is_copy_chat(self) -> bool {
        matches!(self, Self::CopyChat { .. })
    }

    pub(crate) const fn reads_then_waits(self) -> bool {
        matches!(self, Self::ChatReadThenWait { .. } | Self::CopyChat { read_then_wait: true, .. })
    }

    pub(crate) const fn is_playground(self) -> bool {
        matches!(self, Self::PlaygroundA | Self::PlaygroundReply)
    }
}
#[derive(Debug)]
pub struct Outcome {
    pub stopped: Option<Stopped>,
    pub store_checks: crate::store_check::Report,
    pub verdict: skein_world::domain::Verdict,
    pub peaks: Option<Vec<u64>>,
    /// Names in the same process-index order as `peaks`.
    pub process_names: Vec<&'static str>,
    pub signed_in: u32,
    pub settings_revision: u32,
    pub chats_answered: u32,
    pub adopted: u32,
    pub pushed: Vec<Pushed>,
    pub deliveries: Vec<Delivery>,
    pub drained: bool,
    pub end: Option<temper_service::End>,
    pub restarts: u32,
    pub claims_settled_at_restart: u32,
    pub adoptions_answered: u32,
    pub adoption_pending_at_restart: bool,
    /// Submission window from saving a pending adoption to its durable engine commit.
    pub adoption_window: Option<(u32, u32)>,
    pub playground: Option<stories::playground::Outcome>,
    pub model_list: Option<crate::model_list::Outcome>,
    hook_receipt: Option<HookReceipt>,
    adopt_answer: Option<CtlAnswer>,
}
/// The signal's run and its next start (temper/docs/design/protocol/service-process.md, 1).
#[derive(Debug)]
pub struct Stopped {
    pub task: u64,
    pub attempt: u64,
    pub interrupted: u32,
    pub tries: [jig_domain_tasks::Tries; 2],
    pub saved: [Box<[jig_domain_tasks::SavedResource]>; 2],
    pub change: Option<[Counts; 2]>,
    pub next: Option<u64>,
    /// Slots observed at the restarted agent's Start, before its teardown releases them.
    pub writers: Vec<(u64, bool)>,
    pub workspace: Option<smith_channel::Workspace>,
    pub saved_head: [Option<u64>; 2],
    pub checkout_head: Option<u64>,
    pub checkout_file: Option<Vec<u8>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Counts {
    pub repairs: u32,
    pub resolutions: u32,
    pub updates: u32,
    pub gate_failures: Vec<(u64, u32)>,
}
#[derive(Clone, Copy)]
pub(crate) enum Phase {
    /// Stop after the first durable image, for the store check's isolation comparison.
    #[cfg(test)]
    Committed,
    Story,
    LandedRestart,
    SignIn,
    ForgeReceipt,
    CtlAdopt,
    Drain,
    Restart,
    Refused,
    Fault {
        cut: skein_world::Cut,
        before: u32,
    },
}
#[derive(Default)]
struct Progress {
    setup_party: Option<u64>,
    at: usize,
    life: u32,
    signed: bool,
    sent: Vec<(u32, [u8; 16])>,
    answers: Vec<(u32, [u8; 16])>,
    press_had_frame: Vec<(u32, bool)>,
    cache: referee::client::cache::History,
    playground_answers: u32,
}
#[derive(Debug)]
pub struct Pushed {
    pub branch: Box<[u8]>,
    pub commit: u64,
    pub parents: Vec<u64>,
}

fn process_name(process: &Proc) -> &'static str {
    match process {
        Proc::Service(_) => "service (engine + worker)",
        Proc::Peer(_) => "fake LLM",
        Proc::Issuer(_) => "fake sign-in issuer",
        Proc::Forge(_) => "fake forge HTTP",
        Proc::Git(_) | Proc::GitRoute(_) => "git",
        Proc::Agent(_) | Proc::List(_) => "agent",
        Proc::Shell(_) => "shell",
        Proc::Visitor(_) => "visitor",
        Proc::Other(HarnessProcess::Client(_)) => "terminal client + person",
        Proc::Other(HarnessProcess::Line(_)) => "line terminal",
        Proc::Other(HarnessProcess::Ctl(_) | HarnessProcess::Calls(_)) => "ctl",
        Proc::Other(HarnessProcess::ProgramSource(_)) => "fake program provider",
        Proc::Other(HarnessProcess::Push(_)) => "fake push service",
    }
}
// Smaller than the fixture's stored stock policy, while its shape still decodes.
const REFUSED_POLICY_BYTES: u32 = 512;
thread_local! {
    static REFUSE_START: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static OWNER_SETS: std::cell::Cell<Option<jig_protocol_store::OwnerSets>> = const { std::cell::Cell::new(None) };
    static STORE: RefCell<Option<Rc<RefCell<Store>>>> = const { RefCell::new(None) };
    static PROGRESS: RefCell<Progress> = RefCell::new(Progress::default());
}
pub(crate) fn setup_signed(party: u64) {
    PROGRESS.with(|progress| progress.borrow_mut().setup_party = Some(party));
}
pub(crate) fn playground_answers() -> u32 {
    PROGRESS.with(|progress| progress.borrow().playground_answers)
}
pub(crate) fn playground_records() {
    STORE.with(|store| {
        let store = store.borrow();
        for row in store.as_ref().expect("world store").borrow().rows.values() {
            if let temper_engine_domain::Record::Forge { row } = row {
                eprintln!("story A durable forge: {row:?}");
            }
        }
    });
}
/// The one-process world's harness (temper/docs/design/playground.md, 3).
pub(crate) struct OneProcess;
pub(crate) type Proc = programs::Process<OneProcess>;
pub(crate) type ServiceHost = temper_playground::service::ServiceHost<OneProcess>;
impl Harness for OneProcess {
    type Service = ServiceObserver;
    type Process = HarnessProcess;
    fn agent_workspace_roots() -> u32 {
        4 // the copy, documents, received and to-hand
    }
    fn owner_sets() -> Option<jig_protocol_store::OwnerSets> {
        OWNER_SETS.with(std::cell::Cell::get)
    }
    fn prepared_schemas() -> Option<&'static [skein_codec::schema::Schema]> {
        Some(crate::schemas::binary_schemas())
    }
    fn checked_opening_limits(limits: &jig_protocol_store::Checked) {
        crate::store_check::opening_limits(limits);
    }
    fn github() -> bool {
        crate::lower::github::active() && !crate::lower::github::waiting()
    }
    fn configure(document: &mut temper_playground::documents::Configuration) {
        if REFUSE_START.with(std::cell::Cell::get) {
            document["application"]["webhooks"]["listener"] =
                serde_json::json!({"socket": crate::box_listener::ADDRESS.to_string()});
            // No seed policies on this start; its persisted policy exceeds the smaller read bound.
            document.jig_over("core.policy_bytes", u64::from(REFUSED_POLICY_BYTES));
        }
    }
    fn spawned(role: Role, inherited: &Inherited, base: &[u8]) {
        use crate::m15::observer::{self, Role as Observed};
        match role {
            Role::Service => {
                for (name, fd) in &inherited.roots {
                    observer::root(Observed::Service, *fd, name);
                }
            }
            Role::Agent => observer::process(Observed::Agent, inherited, base),
            Role::Git => observer::process(Observed::Git, inherited, base),
            Role::Shell => observer::process(Observed::Shell, inherited, base),
            Role::Provider | Role::Forge | Role::Visitor | Role::Other => {}
        }
    }
    fn complete(role: Role, complete: &Complete) {
        use crate::m15::observer::{self, Role as Observed};
        crate::restarts::observe(role, complete);
        let role = match role {
            Role::Service => Observed::Service,
            Role::Agent => Observed::Agent,
            Role::Git => Observed::Git,
            Role::Shell => Observed::Shell,
            Role::Provider => Observed::Provider,
            Role::Forge => Observed::Forge,
            Role::Visitor | Role::Other => return,
        };
        observer::complete(role, complete);
    }
    fn git_limits() -> skein_fake_forge_http::git::Limits {
        crate::lower::github::protocol().git()
    }
    fn seeds(_one: u64) -> temper_service::settings::Seeds {
        fixtures::seeds()
    }
    fn agent_seed(_one: u64) -> u64 {
        fixtures::SEED
    }
    fn provider(_one: u64) -> skein_fake_peers::llm::Peer {
        fixtures::provider()
    }
    fn forge_seed(_one: u64) -> u64 {
        fixtures::SEED
    }
    fn files() -> temper_service::settings::Files {
        fixtures::files()
    }
    fn configure_engine(
        engine: &mut jig_protocol_config::Engine,
        document: &temper_playground::documents::Configuration,
    ) {
        if REFUSE_START.with(std::cell::Cell::get) || stories::playground() {
            return;
        }
        let world = fixtures::world_document();
        let mut document = document.clone();
        document["world_settings"] = world["world_settings"].clone();
        temper_playground::documents::settings::seed_configuration(engine, &document);
        if stories::copy_chat() {
            // The seeded chat project otherwise has no repository grants.
            let temper_service::stock::Given::Own { jig, .. } = stories::given(&document) else {
                unreachable!("world defaults")
            };
            let stock = jig.policies.get(&1).expect("stock project policy");
            let project = engine.projects.first_mut().expect("copy chat's project");
            project.policy.clone_from(&stock.policy);
            project.roles.clone_from(&stock.permissions);
            project.templates.clone_from(&stock.templates);
        }
    }
    fn given(document: &temper_playground::documents::Configuration) -> temper_service::stock::Given {
        crate::store_check::given(|| {
            if stories::playground() {
                temper_playground::documents::given(document)
            } else if stories::adoption() {
                fixtures::adoption_given()
            } else {
                stories::given(&fixtures::document())
            }
        })
    }
}
/// Scope the harness's scenario documents and shared forge around its world.
pub(crate) fn parameters(machine: &Machine, forge: temper_fake_git_hosted::Typed) -> Parameters {
    Parameters::new(
        fixtures::document().into(),
        fixtures::SEED,
        Links::Keep,
        forge,
        None,
        machine.0.clone(),
        None,
        false,
    )
}
/// Captures, faults and assertions beside the composition's service.
pub(crate) struct ServiceObserver {
    pub(crate) hooks: Option<SocketAddr>,
    bound_hooks: Option<(Fd, SocketAddr)>,
    hook_listener: Option<Fd>,
    hook_wire: Option<Box<hooks::Hooks>>,
    capture: Capture,
    store: Rc<RefCell<Store>>,
    pub(crate) commits: Vec<crate::referee::durable::Commit>,
    pub(crate) finding: Option<String>,
    pub(crate) wire: Wire,
    pub(crate) attached: bool,
    pub(crate) worker_notes: Option<Vec<temper_service::worker_alone::Note>>,
    pub(crate) cut_before: Option<u32>,
    pub(crate) submitted: u32,
    pub(crate) before_iteration: u32,
    in_flight: std::collections::BTreeSet<skein_lib::Token>,
    reserve: Option<crate::box_listener::Listener>,
    codec: jig_protocol_store::codec::View,
    families: temper_protocol_store::Bounds,
}
impl Observe for ServiceObserver {
    fn started(root: Fd, _inherited: &Inherited) -> Self {
        let mut capture = Capture::default();
        capture.root(root);
        let store = STORE.with(|store| store.borrow().as_ref().expect("world store").clone());
        let sets = OWNER_SETS.with(std::cell::Cell::get).unwrap_or(temper_engine_service::store::OWNER_SETS);
        store.borrow_mut().sets = Some(sets);
        let mut wire = Wire::new(store.clone());
        if stories::copy_reads() {
            wire.keep_run_frames();
        }
        Self {
            hooks: None,
            bound_hooks: None,
            hook_listener: None,
            hook_wire: None,
            capture,
            store: store.clone(),
            commits: Vec::new(),
            finding: None,
            wire,
            attached: false,
            worker_notes: None,
            cut_before: None,
            submitted: 0,
            before_iteration: 0,
            in_flight: std::collections::BTreeSet::new(),
            reserve: REFUSE_START.with(std::cell::Cell::get).then(crate::box_listener::Listener::new),
            codec: if stories::playground() {
                stories::playground::codec()
            } else if stories::adoption() {
                fixtures::adoption_codec()
            } else {
                fixtures::codec()
            },
            families: temper_protocol_store::bounds(
                &temper_limits_fixtures::small().forge,
                jig_protocol_config_fixtures::small().core.tasks.spec_bytes,
            )
            .expect("application codec bounds"),
        }
    }
    fn complete(&mut self, complete: Complete, service: &mut temper_service::Service) -> Option<Complete> {
        assert!(self.in_flight.remove(&complete.op), "completion has an operation in flight");
        if complete.op == crate::box_listener::OWNER {
            if let Some(fd) = self.reserve.as_mut().expect("box listener setup").complete(complete) {
                service.adopt_listener(fd, crate::box_listener::ADDRESS).expect("held webhook listener");
                self.reserve = None;
            }
            return None;
        }
        if let Some(bound) = hooks_address(&mut self.bound_hooks, &complete) {
            let skein_io::kernel::Op::Listen { fd, .. } = complete.kind else { unreachable!("bound listener") };
            self.hooks = Some(bound);
            self.hook_listener = Some(fd);
        }
        if let (Some(listener), Some(wire)) = (self.hook_listener, &mut self.hook_wire) {
            wire.complete(listener, &complete);
        }
        self.capture.complete(&complete);
        if self.finding.is_none() {
            self.finding = self.wire.complete(&complete).err();
        }
        Some(complete)
    }
    fn before_iterate(&mut self, service: &mut temper_service::Service, now: Time, _wall: Wall) -> bool {
        while let Some(note) = service.notes().pop() {
            crate::worker_openings::note(&note);
            if stories::playground() {
                eprintln!("story A at {} ns: service {note:?}", now.as_nanos());
            }
            if let Some(notes) = &mut self.worker_notes
                && let temper_service::Note::Worker(note) = note
            {
                notes.push(note);
            }
        }
        self.before_iteration = self.submitted;
        if self.finding.is_none() {
            let observed = self.store.borrow_mut().observe(
                &mut self.capture.events,
                &self.codec,
                fixtures::store_names(),
                &self.families,
            );
            match observed {
                Ok(commits) => {
                    for commit in &commits {
                        crate::store_check::observed(commit.number);
                    }
                    self.commits.extend(commits);
                }
                Err(why) => self.finding = Some(why),
            }
        }
        if let Some(reserve) = &mut self.reserve {
            reserve.submit(service.submissions());
            true
        } else {
            false
        }
    }
    fn submitted(&mut self, submit: &Submit) {
        assert!(self.in_flight.insert(submit.op), "one operation per token");
        self.capture.pending(&submit.kind);
    }
    fn after_iterate(&mut self, service: &mut temper_service::Service, submitted: u32) {
        self.submitted += submitted;
        if self.cut_before.is_some_and(|before| self.before_iteration <= before && before < self.submitted) {
            if self.finding.is_none() {
                self.finding = referee::Referee::check_roots(service).err();
            }
            self.cut_before = None;
        }
    }
    fn handover_read(
        &mut self,
        read: &temper_service::HandoverRead,
    ) -> Option<Result<Option<skein_lib::Secret>, temper_service::HandoverUnread>> {
        if stories::playground() {
            eprintln!("story A: handover read {}", String::from_utf8_lossy(&read.path));
            return None;
        }
        Some(Ok(stories::first_start().then(|| skein_lib::Secret::new(crate::restart_control::ADMIN_TOKEN.into()))))
    }
    fn drain(&mut self, service: &mut temper_service::Service, now: Time) {
        assert!(
            !self.in_flight.is_empty()
                || service.is_empty()
                || service.work_pending(now)
                || service.next_deadline().is_some(),
            "service would wait forever with nothing in flight: end={:?}; state={:?}; pending={:?}",
            service.end(),
            service.wait_state(),
            service.pending(now)
        );
    }
    fn work_pending(&self, _now: Time) -> Option<bool> {
        self.reserve.as_ref().map(crate::box_listener::Listener::ready)
    }
}
pub(crate) enum HarnessProcess {
    Ctl(Box<crate::ctl::Recorded>),
    Calls(Box<crate::ctl::Caller>),
    Client(Box<SignalHost<Person>>),
    Line(Box<temper_client_shell_terminal::terminal::Terminal>),
    ProgramSource(Box<smith_fake_claude::Fake>),
    Push(Box<skein_fake_peers::push::Peer>),
}
impl HarnessProcess {
    fn host(&self) -> &dyn Host {
        match self {
            Self::Ctl(h) => h.as_ref(),
            Self::Calls(h) => h.as_ref(),
            Self::Client(h) => h.as_ref(),
            Self::Line(h) => h.as_ref(),
            Self::ProgramSource(h) => h.as_ref(),
            Self::Push(h) => h.as_ref(),
        }
    }
    fn host_mut(&mut self) -> &mut dyn Host {
        match self {
            Self::Ctl(h) => h.as_mut(),
            Self::Calls(h) => h.as_mut(),
            Self::Client(h) => h.as_mut(),
            Self::Line(h) => h.as_mut(),
            Self::ProgramSource(h) => h.as_mut(),
            Self::Push(h) => h.as_mut(),
        }
    }
}
impl Host for HarnessProcess {
    fn drain(&mut self) {
        self.host_mut().drain();
    }
    fn iterate(&mut self, now: Time, wall: Wall) {
        if crate::m15::observer::enabled() {
            use crate::m15::observer::{self, Role};
            let role = match self {
                Self::Ctl(_) => Role::Ctl,
                Self::Calls(_) | Self::Push(_) => Role::Caller,
                Self::Client(_) | Self::Line(_) => Role::Client,
                Self::ProgramSource(_) => Role::Agent,
            };
            for complete in self.host_mut().completions().iter() {
                observer::complete(role, complete);
            }
        }
        self.host_mut().iterate(now, wall);
    }
    fn completions(&mut self) -> &mut Queue<Complete> {
        self.host_mut().completions()
    }
    fn submissions(&mut self) -> &mut Queue<Submit> {
        self.host_mut().submissions()
    }
    fn work_pending(&self, now: Time) -> bool {
        self.host().work_pending(now)
    }
    fn next_mechanism_deadline(&self) -> Option<Time> {
        self.host().next_mechanism_deadline()
    }
    fn next_policy_deadline(&self) -> Option<Time> {
        self.host().next_policy_deadline()
    }
    fn is_empty(&self) -> bool {
        self.host().is_empty()
    }
    fn exit(&self) -> Option<Exit> {
        self.host().exit()
    }
    fn operations(&self) -> u32 {
        self.host().operations()
    }
}
pub(crate) struct Person {
    pub(crate) wire: referee::client::Wire,
    cache: referee::client::cache::Cache,
    client: Option<NativeClient>,
    root: Option<Fd>,
    actor: skein_fake_person::Person<temper_client_domain::Address>,
    provision: Option<skein_fake_person::Person<temper_client_domain::Address>>,
    provision_after: u32,
    wake: Option<Time>,
    pub(crate) signed_in: u32,
    pub(crate) finished: bool,
    project_selected: bool,
    setup: Option<crate::ctl::Caller>,
    printed_link: Box<[u8]>,
    completions: Queue<Complete>,
    submissions: Queue<Submit>,
    offset: usize,
    change: ChangeAsk,
    parent: Fd,
    pub(crate) life: u32,
    cutting: bool,
    playground_replies: Vec<u32>,
    story: Story,
    surface: temper_client_view::words::Shell,
}
/// The walk's change is asked directly once the home's ways are read.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ChangeAsk {
    Never,
    Waiting,
    Asking,
}
// The walk's person looks again for the home's ways this often.
const CHANGE_POLL: Duration = Duration::from_millis(50);
const CHAT_WITHIN: Duration = Duration::from_secs(5);
impl Person {
    pub(crate) fn tree(&self) -> &skein_ui::Tree {
        self.client.as_ref().expect("native person is open").tree()
    }

    /// Drive welcome forms before the first project exists.
    pub(crate) fn welcome(root: Fd, steps: Box<[Step<temper_client_domain::Address>]>) -> Self {
        let mut person = Self::pages(root, steps);
        person.project_selected = true;
        person
    }
    pub(crate) fn pages(root: Fd, steps: Box<[Step<temper_client_domain::Address>]>) -> Self {
        let mut person = Self::new(root, Story::Chat { words: b"" });
        person.actor = skein_fake_person::Person::new(steps);
        person.provision = None;
        person.wire = referee::client::Wire::capturing();
        crate::m15::observer::root(crate::m15::observer::Role::Client, root, b"client");
        person
    }
    /// The floor maker uses the same browser offer controls as Story A.
    pub(crate) fn playground_welcome(root: Fd, steps: Box<[Step<temper_client_domain::Address>]>) -> Self {
        let mut person = Self::welcome(root, steps);
        person.story = Story::PlaygroundA;
        person.with_browser()
    }

    /// Press the web chat page's Accept on the native transport.
    pub(crate) fn with_browser(mut self) -> Self {
        self.surface = temper_client_view::words::Shell::Browser;
        self
    }

    /// Add an account through the ordinary form, waiting for opening reads first.
    pub(crate) fn with_account_after(mut self, after: u32) -> Self {
        self.provision_after = after;
        self.provision = Some(skein_fake_person::Person::new(fixtures::account_steps()));
        self
    }
    pub(crate) fn saved(&mut self) {
        self.client = Some(
            NativeClient::new(
                ClientSettings {
                    engine: skein_io::Addr::Ip(fixtures::CLIENTS),
                    directory: b"private".as_slice().into(),
                    limits: stories::client_limits(),
                },
                self.root.take().expect("saved client root"),
                1000,
                fixtures::SEED,
                Start::Token,
            )
            .expect("saved native client"),
        );
    }
    /// Open a saved sign-in with an explicit receiving preset for a recovery story.
    pub(crate) fn saved_with_limits(&mut self, limits: &temper_client_shell_terminal::limits::Limits) {
        self.client = Some(
            NativeClient::new(
                ClientSettings {
                    engine: skein_io::Addr::Ip(fixtures::CLIENTS),
                    directory: b"private".as_slice().into(),
                    limits: *limits,
                },
                self.root.take().expect("saved client root"),
                1000,
                fixtures::SEED,
                Start::Token,
            )
            .expect("saved native client with explicit limits"),
        );
    }
    fn new(root: Fd, scenario: Story) -> Self {
        Self::scripted(root, scenario, None)
    }
    #[expect(clippy::too_many_lines, reason = "keep the story's client steps and first sign-in together")]
    fn scripted(root: Fd, scenario: Story, landing_read: Option<bool>) -> Self {
        let after_crash = landing_read == Some(true);
        let (playground_steps, playground_replies) = match scenario {
            Story::PlaygroundA => stories::playground::person(),
            Story::PlaygroundReply => stories::playground::one_reply(),
            _ => (Vec::new(), Vec::new()),
        };
        let mut steps = if scenario.is_copy_chat() { stories::adopt_home() } else { Vec::new() };
        steps.extend(match scenario {
            Story::Chat { words } | Story::ChatReadThenWait { words } => vec![
                Step::Go { address: temper_client_domain::Address::Ask { project: fixtures::PROJECT } },
                Step::See {
                    find: Find::named(skein_ui::Role::TextArea, b"Ask temper, or tell it how you work"),
                    within: CHAT_WITHIN,
                },
                Step::Type {
                    find: Find::named(skein_ui::Role::TextArea, b"Ask temper, or tell it how you work"),
                    words: words.into(),
                },
                Step::Press { find: Find::named(skein_ui::Role::Button, b"Send") },
                Step::See { find: Find::text(fixtures::ANSWER), within: CHAT_WITHIN },
                Step::See { find: Find::text(b"waiting on your words"), within: CHAT_WITHIN },
            ],
            Story::CopyChat { words, .. } => vec![
                Step::Go { address: temper_client_domain::Address::NewChat },
                Step::See {
                    find: Find::named(skein_ui::Role::TextArea, b"What do you want done?"),
                    within: CHAT_WITHIN,
                },
                Step::Type {
                    find: Find::named(skein_ui::Role::TextArea, b"What do you want done?"),
                    words: words.into(),
                },
                Step::Press { find: Find::named(skein_ui::Role::Button, b"Send") },
                Step::See { find: Find::text(fixtures::ANSWER), within: CHAT_WITHIN },
                Step::See { find: Find::text(b"waiting on your words"), within: CHAT_WITHIN },
            ],
            Story::ModelsList => vec![
                Step::Go { address: temper_client_domain::Address::Models { project: fixtures::PROJECT } },
                Step::See { find: Find::text("gpt-future · estimated prices · new".as_bytes()), within: CHAT_WITHIN },
            ],
            Story::Adoption => stories::adoption_person(),
            Story::Adopt if landing_read.is_some() => stories::recovery::person(after_crash),
            Story::HeldChange if !stories::first_start() => Vec::new(),
            Story::Adopt | Story::Merge | Story::CodingAtStop | Story::HeldChange => stories::person(),
            Story::PlaygroundA | Story::PlaygroundReply => playground_steps,
            Story::NoWelcome => vec![
                Step::Go {
                    address: temper_client_domain::Address::Welcome { step: temper_client_domain::Step::Welcome },
                },
                Step::See { find: Find::named(skein_ui::Role::Heading { level: 1 }, b"Inbox"), within: CHAT_WITHIN },
            ],
        });
        let mut offset = if after_crash { 0 } else { PROGRESS.with(|progress| progress.borrow().at) };
        if matches!(scenario, Story::Adoption) && offset < fixtures::ADOPTION_REPLY_STEP {
            offset = 0;
        }
        let mut remaining: Vec<_> = steps.into_iter().skip(offset).collect();
        if matches!(scenario, Story::Adoption) && offset >= fixtures::ADOPTION_REPLY_STEP {
            remaining.clear();
        }
        let life = PROGRESS.with(|progress| {
            progress.borrow_mut().life += 1;
            progress.borrow().life
        });
        let mut wire = referee::client::Wire::default();
        if landing_read.is_some() {
            wire.watch_landing();
        }
        Self {
            wire,
            cache: referee::client::cache::Cache::new(
                root,
                life,
                PROGRESS.with(|progress| progress.borrow().cache.clone()),
            ),
            client: None,
            root: Some(root),
            actor: skein_fake_person::Person::new(remaining.into_boxed_slice()),
            provision_after: 0,
            provision: (!after_crash
                && offset == 0
                && !scenario.is_playground()
                && !matches!(scenario, Story::NoWelcome))
            .then(|| skein_fake_person::Person::new(fixtures::account_steps())),
            wake: None,
            signed_in: 0,
            finished: false,
            project_selected: scenario.is_playground() || matches!(scenario, Story::NoWelcome),
            setup: None,
            printed_link: Box::new([]),
            completions: Queue::with_capacity(512),
            submissions: Queue::with_capacity(512),
            offset,
            change: if landing_read.is_none() && stories::repository_walk() && stories::first_start() {
                ChangeAsk::Waiting
            } else {
                ChangeAsk::Never
            },
            parent: root,
            life,
            cutting: matches!(scenario, Story::Adoption),
            playground_replies,
            story: scenario,
            surface: if scenario.is_playground()
                || matches!(scenario, Story::Adopt | Story::Merge | Story::HeldChange | Story::CodingAtStop)
            {
                temper_client_view::words::Shell::Browser
            } else {
                temper_client_view::words::Shell::Terminal
            },
        }
    }
    pub(crate) fn sign_in(&mut self, link: &[u8]) {
        assert!(self.client.is_none(), "one printed link");
        self.printed_link = link.into();
        if stories::needs_settings() || stories::held_change() || stories::first_start() {
            let root = self.root.expect("client parent");
            self.setup = Some(crate::ctl::Caller::new(root, link, stories::signed_push_walk()));
            return;
        }
        self.client = Some(
            NativeClient::new_for_view(
                ClientSettings {
                    engine: skein_io::Addr::Ip(fixtures::CLIENTS),
                    directory: b"private".as_slice().into(),
                    limits: stories::client_limits(),
                },
                self.root.take().expect("private root"),
                1000,
                fixtures::SEED,
                Start::Link(link.into()),
                self.surface,
            )
            .expect("service's printed link"),
        );
    }
    pub(crate) fn finish(&mut self) {
        self.finished = true;
        if let Some(client) = &mut self.client {
            client.close();
        }
    }
}
// Select the story's project and provision its real account before its own acts.
/// The switcher's button for a project `me` leaves unnamed, "Project N"
/// (client/view-navigation.md, 1).
fn an_unnamed_project(name: Option<&[u8]>) -> bool {
    let Some(number) = name.and_then(|name| name.strip_prefix(b"project-".as_slice())) else { return false };
    !number.is_empty() && number.iter().all(u8::is_ascii_digit)
}
fn prepare_account(
    client: &mut NativeClient,
    selected: &mut bool,
    provision: &mut Option<skein_fake_person::Person<temper_client_domain::Address>>,
    wake: &mut Option<Time>,
    now: Time,
) -> bool {
    if !*selected
        && let Some(node) = client
            .tree()
            .nodes()
            .iter()
            .find(|node| node.role == skein_ui::Role::Button && an_unnamed_project(node.name.as_deref()))
            .map(|node| (node.id, node.states.iter().any(|state| *state == skein_ui::State::Pressed)))
    {
        let (node, pressed) = node;
        if !pressed {
            assert!(client.act(node, skein_ui::Act::Press), "offered project selection");
        }
        *selected = true;
    }
    let Some(actor) = provision else { return false };
    // Finish the session's opening exchanges before the one-shot account setup.
    if client.pending().admission.attempts != 0 {
        *wake = None;
        return true;
    }
    // The goal fact adds a Watch and Read during sign-in; let them finish before carrying the key.
    if actor.at() == 5 {
        let pending = client.pending();
        if pending.shell.active > 1
            || pending.shell.queued != 0
            || pending.shell.held != 0
            || pending.admission.attempts != 0
            || pending.admission.deferred_reads != 0
        {
            return true;
        }
    }
    let before = actor.at();
    match actor.next(&mut TreeFace::new(client.tree()), now) {
        Next::Do(Doing::Act { node, act }) => {
            if before == 5 && stories::model_list() {
                STORE.with(|store| {
                    crate::model_list::before(&store.borrow().as_ref().expect("world store").borrow());
                });
            }
            assert!(client.act(node, act), "offered account setup act");
        }
        Next::Do(Doing::Go { address }) => client.go(address),
        Next::Do(Doing::Reload) => panic!("account setup has no reload"),
        Next::Wait { until } => *wake = until,
        Next::Done => {
            *provision = None;
            *wake = Some(now);
        }
        Next::Failed { step, why } => panic!("account setup step {step}: {why:?}"),
    }
    true
}
impl Person {
    fn prepare_client(&mut self, now: Time, wall: Wall) {
        while let Some(complete) = self.completions.pop() {
            if crate::ctl::Caller::owns(complete.op) {
                self.setup.as_mut().expect("ctl setup").completions().push(complete);
                continue;
            }
            let client = self.client.as_mut().expect("native completion");
            self.cache.complete(&complete);
            let received = self.wire.received.len();
            self.wire.complete(&complete);
            for event in &self.wire.received[received..] {
                if let referee::client::Received::ApplicationSent { key } = event {
                    PROGRESS.with(|progress| progress.borrow_mut().sent.push((self.life, *key)));
                } else if let referee::client::Received::Application { key, .. } = event {
                    PROGRESS.with(|progress| progress.borrow_mut().answers.push((self.life, *key)));
                }
            }
            client.completions().push(complete);
        }
        if let Some(setup) = &mut self.setup {
            setup.iterate(now, wall);
            while let Some(submit) = setup.submissions().pop() {
                self.submissions.push(submit);
            }
            if setup.is_empty() && self.change == ChangeAsk::Asking {
                self.setup = None;
                self.finished = true;
                if let Some(client) = &mut self.client {
                    client.close();
                }
            } else if setup.is_empty() {
                self.setup = None;
                let party = PROGRESS.with(|progress| progress.borrow().setup_party.expect("observed CLI sign-in"));
                self.wire.received.push(referee::client::Received::SignedIn(party));
                self.signed_in = 1;
                PROGRESS.with(|progress| progress.borrow_mut().signed = true);
                // The walk presses the browser view's Accept on the native transport.
                let surface = self.surface;
                self.client = Some(
                    NativeClient::new_for_view(
                        ClientSettings {
                            engine: skein_io::Addr::Ip(fixtures::CLIENTS),
                            directory: b"private".as_slice().into(),
                            limits: stories::client_limits(),
                        },
                        self.root.take().expect("private parent"),
                        1000,
                        fixtures::SEED,
                        Start::Token,
                        surface,
                    )
                    .expect("saved sign-in"),
                );
            }
        }
    }
}
impl Host for Person {
    #[expect(
        clippy::too_many_lines,
        reason = "the account barrier stays in the native person's single ordered act loop"
    )]
    fn iterate(&mut self, now: Time, wall: Wall) {
        self.prepare_client(now, wall);
        let Some(client) = &mut self.client else { return };
        client.iterate(now, wall);
        no_welcome_drawn(client.tree(), self.story);
        if crate::m15::observer::enabled() {
            crate::m15::observer::page(client.tree().nodes());
        }
        while let Some(signing) = client.signing() {
            if matches!(signing, Signing::Again) {
                client.sign_in(&self.printed_link).expect("retry the printed link while startup restores settings");
                continue;
            }
            assert!(matches!(signing, Signing::SignedIn { .. }), "sign-in failed: {signing:?}");
            self.signed_in += 1;
            PROGRESS.with(|progress| progress.borrow_mut().signed = true);
        }
        while let Some(notice) = client.notices() {
            if self.cutting
                && matches!(
                    notice,
                    temper_client_shell_terminal::client::Shown::Notice(
                        temper_client_shell_terminal::route::Notice::Fact(
                            jig_client_protocol_link::Fact::StreamDropped
                        )
                    )
                )
            {
                continue;
            }
            assert!(
                !matches!(
                    notice,
                    temper_client_shell_terminal::client::Shown::Notice(
                        temper_client_shell_terminal::route::Notice::Fact(_)
                    )
                ),
                "client protocol fact: {notice:?}"
            );
        }
        self.wake = None;
        let preparing = client.started()
            && !self.finished
            && self.actor.at() >= self.provision_after
            && prepare_account(client, &mut self.project_selected, &mut self.provision, &mut self.wake, now);
        if client.started() && self.project_selected && !self.finished && !preparing {
            let before = self.actor.at();
            let mut face = TreeFace::new(client.tree());
            // A repository watch can show the adoption before its keyed answer arrives.
            // Keep the caller alive for that answer, including when only the service restarted.
            let next = if self.cutting
                && (self.life > 1 || self.offset + before as usize >= fixtures::ADOPTION_REPLY_STEP)
                && !self
                    .wire
                    .received
                    .iter()
                    .any(|event| matches!(event, referee::client::Received::Application { .. }))
            {
                Next::Wait { until: None }
            } else if self.cutting && self.offset + before as usize + 1 == fixtures::ADOPTION_REPLY_STEP {
                match face.find(&Find::exactly_named(skein_ui::Role::Button, b"Adopt acme/app")) {
                    Found::Node(node) if face.allows(node, &skein_ui::Act::Press) => self.actor.next(&mut face, now),
                    Found::Node(_) | Found::Absent | Found::Pending => Next::Wait { until: None },
                }
            } else {
                self.actor.next(&mut face, now)
            };
            match next {
                Next::Do(Doing::Act { node, act }) => {
                    if self.cutting && self.offset + before as usize + 1 == fixtures::ADOPTION_REPLY_STEP {
                        let frame = self.wire.received.iter().any(|event| {
                            matches!(
                                event,
                                referee::client::Received::Delivery(jig_client::contract::Delivery::Me(_))
                                    | referee::client::Received::Read(jig_client::contract::ReadValue::Me(_))
                            )
                        });
                        PROGRESS.with(|progress| progress.borrow_mut().press_had_frame.push((self.life, frame)));
                    }
                    assert!(client.act(node, act), "offered person act");
                }
                Next::Do(Doing::Go { address }) => client.go(address),
                Next::Do(Doing::Reload) => panic!("chat script has no reload"),
                Next::Wait { until } => self.wake = until,
                Next::Done if self.change == ChangeAsk::Waiting => {
                    if STORE.with(|store| {
                        stories::home_ways_read(&store.borrow().as_ref().expect("world store").borrow().rows)
                    }) {
                        self.change = ChangeAsk::Asking;
                        self.setup = Some(crate::ctl::Caller::start_change(self.parent, stories::WALK_WORDS));
                    }
                    self.wake = Some(now.saturating_add(CHANGE_POLL));
                }
                Next::Done if self.change == ChangeAsk::Asking => {}
                Next::Done => {
                    self.finished = true;
                    client.close();
                }
                Next::Failed { step, why } => {
                    for node in client.tree().nodes().iter().filter(|node| {
                        matches!(
                            node.role,
                            skein_ui::Role::Alert | skein_ui::Role::Status | skein_ui::Role::Heading { .. }
                        )
                    }) {
                        if let Some(name) = &node.name {
                            eprintln!("person {:?}: {}", node.role, String::from_utf8_lossy(name));
                        }
                    }
                    if matches!(self.story, Story::Adopt) {
                        STORE.with(|store| {
                            for row in store.borrow().as_ref().expect("world store").borrow().rows.values() {
                                match row {
                                    temper_engine_domain::Record::Core(jig_domain_core::Record::Tasks(
                                        jig_domain_tasks::Stored::Live(task) | jig_domain_tasks::Stored::Ended(task),
                                    )) => eprintln!("recovery task {} {:?}", task.number, task.phase),
                                    temper_engine_domain::Record::Forge { row }
                                        if matches!(
                                            row.as_ref(),
                                            temper_engine_domain_forge::Stored::ChangeHot(_)
                                                | temper_engine_domain_forge::Stored::Landing(_)
                                                | temper_engine_domain_forge::Stored::ProposedEffect(_)
                                        ) =>
                                    {
                                        eprintln!("recovery forge: {row:?}");
                                    }
                                    _ => {}
                                }
                            }
                        });
                    }
                    stories::playground::failed(now, step, &why, client.tree());
                    person_failed(step, &why, &self.wire, self.life)
                }
            }
            if self.actor.at() != before {
                playground_progress(now, before, &self.playground_replies);
                PROGRESS.with(|progress| {
                    progress.borrow_mut().at = self.offset + usize::try_from(self.actor.at()).expect("person step");
                });
                self.wake = Some(now);
            }
        }
        while let Some(submit) = client.submissions().pop() {
            self.submissions.push(submit);
        }
    }
    fn completions(&mut self) -> &mut Queue<Complete> {
        &mut self.completions
    }
    fn submissions(&mut self) -> &mut Queue<Submit> {
        &mut self.submissions
    }
    fn work_pending(&self, now: Time) -> bool {
        !self.completions.is_empty()
            || self.wake.is_some_and(|at| at <= now)
            || self.client.as_ref().is_some_and(|client| client.work_pending(now))
            || self.setup.as_ref().is_some_and(|setup| setup.work_pending(now))
    }
    fn next_mechanism_deadline(&self) -> Option<Time> {
        [self.client.as_ref().and_then(Host::next_mechanism_deadline), self.wake].into_iter().flatten().min()
    }
    fn next_policy_deadline(&self) -> Option<Time> {
        [self.client.as_ref().and_then(Host::next_policy_deadline), self.wake].into_iter().flatten().min()
    }
    fn is_empty(&self) -> bool {
        self.finished && self.client.as_ref().is_some_and(Host::is_empty)
    }
    fn operations(&self) -> u32 {
        512
    }
}
fn no_welcome_drawn(tree: &skein_ui::Tree, story: Story) {
    if !matches!(story, Story::NoWelcome) {
        return;
    }
    for node in tree.nodes() {
        assert!(
            !(node.role == skein_ui::Role::Heading { level: 1 }
                && [b"Welcome to temper".as_slice(), b"Connect a forge", b"Connect a model", b"Ready"]
                    .contains(&node.name.as_deref().unwrap_or_default())),
            "no welcome heading was ever drawn: {:?}",
            node.name,
        );
        assert!(
            !(node.role == skein_ui::Role::List && node.name.as_deref() == Some(b"Steps")),
            "no welcome steps were ever drawn"
        );
        for run in &node.text {
            assert!(
                !run.text.windows(b"temper box".len()).any(|word| word == b"temper box"),
                "no box line was ever drawn"
            );
        }
    }
}
fn playground_progress(now: Time, before: u32, replies: &[u32]) {
    if stories::playground() {
        eprintln!("story A at {} ns: person step {before} complete", now.as_nanos());
        if replies.contains(&before) {
            PROGRESS.with(|progress| progress.borrow_mut().playground_answers += 1);
        }
    }
}
fn person_failed(step: u32, why: &skein_fake_person::Why, wire: &referee::client::Wire, life: u32) -> ! {
    let sent: Vec<_> = wire
        .received
        .iter()
        .filter_map(|event| match event {
            referee::client::Received::ApplicationSent { key } => Some(*key),
            referee::client::Received::Started { .. }
            | referee::client::Received::SignedIn(_)
            | referee::client::Received::Answer { .. }
            | referee::client::Received::Application { .. }
            | referee::client::Received::Delivery(_)
            | referee::client::Received::Read(_) => None,
        })
        .collect();
    let answered: Vec<_> = wire
        .received
        .iter()
        .filter_map(|event| match event {
            referee::client::Received::Application { key, .. } => Some(*key),
            referee::client::Received::Started { .. }
            | referee::client::Received::SignedIn(_)
            | referee::client::Received::Answer { .. }
            | referee::client::Received::ApplicationSent { .. }
            | referee::client::Received::Delivery(_)
            | referee::client::Received::Read(_) => None,
        })
        .collect();
    let durable = STORE.with(|store| store.borrow().as_ref().expect("world store").borrow().rows.values().filter(|row| matches!(row, temper_engine_domain::Record::Forge { row } if matches!(row.as_ref(), temper_engine_domain_forge::Stored::Application { .. }))).count());
    PROGRESS.with(|progress| {
        let progress = progress.borrow();
        let before: Vec<_> = progress.sent.iter().filter(|(sent_life, _)| *sent_life < life).collect();
        panic!("person step {step}: {why:?}; adoption keys sent {sent:?}, answered {answered:?}, durable outcomes {durable}; pre-cut sent {before:?}; Adopt presses had frame {:?}; private cache {:?}", progress.press_had_frame, progress.cache.borrow());
    })
}
#[must_use]
pub fn run(settings: Settings, scenario: Story) -> Outcome {
    run_phase(
        settings,
        scenario,
        Phase::Story,
        machine::fresh(),
        Store::new(),
        Rc::new(RefCell::new(referee::Run::default())),
    )
    .0
}
/// Run adoption with the fixture equivalence checks used by its pending-window story.
#[must_use]
pub fn adoption(settings: Settings) -> Outcome {
    PROGRESS.with(|progress| *progress.borrow_mut() = Progress::default());
    let mut seen = None;
    assert_eq!(saved_adoptions(&mut seen), Some(std::collections::BTreeSet::new()), "initial empty saved keys");
    stories::set(Story::Adoption);
    stories::setup_settings(Phase::Story);
    let fresh = stories::given(&fixtures::document());
    assert_eq!(format!("{:?}", fixtures::adoption_given()), format!("{fresh:?}"), "cached adoption defaults");
    assert_eq!(
        format!("{:?}", fixtures::adoption_codec()),
        format!("{:?}", fixtures::codec()),
        "cached adoption codec bounds"
    );
    assert_eq!(
        stories::settings_file(),
        temper_playground::documents::settings_file().as_slice(),
        "cached stock settings bytes"
    );
    run(settings, Story::Adoption)
}
#[must_use]
pub fn drain_mid_run(settings: Settings, scenario: Story, restart: bool) -> Outcome {
    drain_run(settings, scenario, restart, &Rc::new(RefCell::new(referee::Run::default())))
}

pub(crate) fn drain_run(
    settings: Settings,
    scenario: Story,
    restart: bool,
    run: &Rc<RefCell<referee::Run>>,
) -> Outcome {
    let first = || run_phase(settings, scenario, Phase::Drain, machine::fresh(), Store::new(), run.clone());
    // The restart's phase checks the same disk once more, so a restarted drain checks it only there.
    let (mut outcome, disk, store) = if restart { unchecked_first(first) } else { first() };
    if restart {
        let (next, _, _) = run_phase(settings, scenario, Phase::Restart, disk, store, run.clone());
        if scenario.reads_then_waits() {
            assert_eq!(outcome.settings_revision, 2, "one hosted ctl settings change before the signal");
        }
        assert_eq!(next.settings_revision, outcome.settings_revision, "the changed settings survive restart");
        outcome.restarts = next.restarts;
        outcome.claims_settled_at_restart = next.claims_settled_at_restart;
        outcome.drained &= next.drained;
    }
    outcome.stopped = run.borrow_mut().stopped.take();
    outcome
}
#[must_use]
pub fn crash(settings: Settings, cut: skein_world::Cut, draw: &mut skein_lib::Rng) -> (u32, Outcome) {
    // The pinned world arms cuts before running. Observe the deterministic
    // pending window on fresh disk, then replay that scenario with its cut.
    let setup = Rc::new(RefCell::new(referee::Run::default()));
    run_phase(settings, Story::Adoption, Phase::Story, machine::fresh(), Store::new(), setup.clone());
    let (start, end) = setup.borrow().window.expect("saved pending adoption window");
    let length = end.checked_sub(start).expect("pending window ordering");
    assert!(length > 0, "pending window has a submission");
    let before = start + u32::try_from(draw.below(u64::from(length))).expect("bounded pending draw");
    crate::oracle::begin();
    let run = Rc::new(RefCell::new(referee::Run::default()));
    let (outcome, disk, store) =
        run_phase(settings, Story::Adoption, Phase::Fault { cut, before }, machine::fresh(), Store::new(), run.clone());
    crate::oracle::cold(settings, disk, store, &run);
    (before, outcome)
}
pub(crate) fn saved_adoptions(seen: &mut Option<usize>) -> Option<std::collections::BTreeSet<[u8; 16]>> {
    PROGRESS.with(|progress| {
        let progress = progress.borrow();
        let length = progress.cache.borrow().len();
        if *seen == Some(length) {
            return None;
        }
        *seen = Some(length);
        Some(referee::client::cache::saved(&progress.cache))
    })
}
pub fn require_pending_at_cut(outcome: &Outcome, seed: u64, before: u32) {
    if !outcome.adoption_pending_at_restart {
        PROGRESS.with(|progress| {
            let progress = progress.borrow();
            panic!("seed {seed}, before {before}: pending adoption at cut; original sent {:?}; answers {:?}; frames {:?}; private cache {:?}", progress.sent, progress.answers, progress.press_had_frame, progress.cache.borrow());
        });
    }
}
pub(crate) fn landing_person(inherited: &Inherited) -> Proc {
    let root = inherited.roots.first().expect("client root").1;
    let restarted = PROGRESS.with(|progress| progress.borrow().life != 0);
    let mut person = Person::scripted(root, Story::Adopt, Some(restarted));
    if restarted {
        person.saved();
        // No new printed link: the read must be authorized by the saved sign-in.
        person.signed_in = 1;
    }
    Proc::Other(HarnessProcess::Client(Box::new(SignalHost::new(person, Some(inherited.signal)))))
}
fn person(inherited: &Inherited) -> Proc {
    let root = inherited.roots.first().expect("client root").1;
    let signed = PROGRESS.with(|progress| progress.borrow().signed);
    let mut person = Person::new(root, Story::Adoption);
    if signed {
        person.client = Some(
            NativeClient::new(
                ClientSettings {
                    engine: skein_io::Addr::Ip(fixtures::CLIENTS),
                    directory: b"private".as_slice().into(),
                    limits: stories::client_limits(),
                },
                person.root.take().expect("private root"),
                1000,
                fixtures::SEED,
                Start::Token,
            )
            .expect("stored sign-in"),
        );
        person.signed_in = 1;
    }
    Proc::Other(HarnessProcess::Client(Box::new(SignalHost::new(person, Some(inherited.signal)))))
}
fn hooks_address(bound: &mut Option<(Fd, SocketAddr)>, complete: &Complete) -> Option<SocketAddr> {
    use skein_io::kernel::{Done, Op};
    match (&complete.kind, &complete.result) {
        (Op::Bind { fd, addr: asked }, Ok(Done::Bound(addr))) if asked.port() == 0 => {
            *bound = Some((*fd, *addr));
            None
        }
        (Op::Listen { fd, .. }, Ok(_)) if bound.is_some_and(|(at, _)| at == *fd) => bound.take().map(|(_, addr)| addr),
        _ => None,
    }
}
fn deliveries(procs: &[Proc]) -> Vec<Delivery> {
    procs
        .iter()
        .filter_map(|proc| if let Proc::Forge(peer) = proc { Some(peer.observations()) } else { None })
        .flatten()
        .filter_map(|observation| {
            if let Observation::Delivery { outcome, .. } = observation {
                Some(match outcome {
                    Delivery::Written => Delivery::Written,
                    Delivery::NoAddress => Delivery::NoAddress,
                    Delivery::NoRoom => Delivery::NoRoom,
                    Delivery::Refused => Delivery::Refused,
                    Delivery::Reset => Delivery::Reset,
                })
            } else {
                None
            }
        })
        .collect()
}

/// Two native starts on one disk, checking the held sign-in's stored identity and credential.
#[must_use]
pub fn sign_in_again(settings: Settings) -> [Outcome; 2] {
    let scenario = Story::Chat { words: b"Hello" };
    let run = Rc::new(RefCell::new(referee::Run::default()));
    let (first, mut disk, store) =
        run_phase(settings, scenario, Phase::SignIn, machine::fresh(), Store::new(), run.clone());
    let before = sign_ins(&store);
    assert_eq!(before.len(), 1, "one live sign-in before the fresh link");
    let token = token_bytes(&mut disk);
    assert_eq!(token.len(), 40, "the native bearer is saved on disk");
    let (again, mut disk, store) = run_phase(settings, scenario, Phase::SignIn, disk, store, run);
    assert_eq!(token_bytes(&mut disk), token, "same directory keeps every token byte");
    assert_eq!(sign_ins(&store), before, "same sign-in number and expiry, pool unchanged");
    [first, again]
}

/// The same hooked Forgejo fixture as the adoption-and-git story, with just an outside push.
#[must_use]
pub fn signed_push(settings: Settings) -> (Vec<Delivery>, HookReceipt) {
    let (outcome, _, _) =
        run_phase(settings, Story::Adopt, Phase::ForgeReceipt, machine::fresh(), Store::new(), Rc::default());
    (outcome.deliveries, outcome.hook_receipt.expect("push receipt"))
}

/// Adopt the fixture through the hosted ctl and read the repository rows from committed storage.
#[must_use]
pub fn ctl_adoption(settings: Settings) -> (CtlAnswer, Vec<temper_engine_domain_forge::Repository>) {
    let (outcome, _, store) =
        run_phase(settings, Story::Adopt, Phase::CtlAdopt, machine::fresh(), Store::new(), Rc::default());
    let repositories = store
        .rows
        .into_values()
        .filter_map(|record| {
            let temper_engine_domain::Record::Forge { row } = record else {
                return None;
            };
            let temper_engine_domain_forge::Stored::Repository(repository) = *row else {
                return None;
            };
            Some(repository)
        })
        .collect();
    (outcome.adopt_answer.expect("adoption answer"), repositories)
}

fn sign_ins(store: &Store) -> Vec<(u64, u64, Wall)> {
    store
        .rows
        .values()
        .filter_map(|row| match row {
            temper_engine_domain::Record::Core(jig_domain_core::Record::People(
                jig_domain_people::Stored::SignIn { number, person, expires },
            )) => Some((*number, *person, *expires)),
            _ => None,
        })
        .collect()
}

fn token_bytes(disk: &mut skein_fake_machine::Machine) -> Vec<u8> {
    let root = disk.reopen_root(2);
    let file = disk.open(root, b"private/token", skein_fake_machine::How::ReadNoFollow).expect("native token file");
    let size = u32::try_from(disk.stat(file).size).expect("bounded token");
    let bytes = disk.read(file, 0, size).expect("read native token");
    disk.close(file);
    disk.close(root);
    bytes
}

fn write_settings(disk: &mut skein_fake_machine::Machine, phase: Phase) {
    if stories::needs_settings() || stories::first_start() {
        let mut files = vec![skein_fake_machine::Item::file(b"settings.json", stories::settings_file())];
        if matches!(phase, Phase::ForgeReceipt) || stories::signed_push_walk() {
            // A connected Forgejo's pasted credentials include the listener's shared secret.
            let tokens = temper_playground::documents::hosted_git::TOKEN;
            let file =
                [b"api ", tokens, b"\ngit ", tokens, b"\nwebhook_secret ", fixtures::HOOK_SECRET, b"\n"].concat();
            files.push(skein_fake_machine::Item::file(b"forge.tokens", &file).mode(0o600));
        } else {
            files.push(skein_fake_machine::Item::file(b"admin.token", crate::restart_control::ADMIN_TOKEN).mode(0o600));
        }
        let root = disk.lay(&files);
        disk.close(root);
    }
}

fn settings_revision(records: &Store) -> u32 {
    records
        .rows
        .values()
        .filter_map(|row| {
            if let temper_engine_domain::Record::Core(jig_domain_core::Record::Core(
                jig_domain_core::CoreRecord::Settings(jig_domain_core::settings::Record::Revision {
                    history: false,
                    revision,
                }),
            )) = row
            {
                Some(revision.head.number)
            } else {
                None
            }
        })
        .max()
        .unwrap_or(0)
}

fn forge_for_run(run: &Rc<RefCell<referee::Run>>, scenario: Story, phase: Phase) -> temper_fake_git_hosted::Typed {
    let transport = run.borrow().forge.clone().unwrap_or_else(|| {
        if matches!(phase, Phase::LandedRestart) {
            stories::forge_with_readme(scenario, Some((stories::recovery::README, stories::recovery::README)))
        } else if stories::repository_walk() {
            let files = stories::walk_files(scenario);
            let files = files.each_ref().map(|(path, bytes)| (path.as_slice(), bytes.as_slice()));
            stories::forge_with_files(scenario, None, &files)
        } else {
            stories::forge(scenario)
        }
    });
    if scenario.is_copy_chat()
        || matches!(scenario, Story::HeldChange | Story::CodingAtStop)
        || matches!(phase, Phase::Fault { .. })
    {
        run.borrow_mut().forge = Some(transport.clone());
    }
    transport
}
/// Run a restarted story's first phase without a store check: its restart checks the same disk once.
fn unchecked_first<R>(first: impl FnOnce() -> R) -> R {
    crate::store_check::with_policy(
        jig_conformance::store_check::StoreChecks::none("the restart's phase checks the same disk"),
        first,
    )
}

/// Restart over the held change on the same disk, store and fake forge, then sign in again.
#[must_use]
pub fn restart_held_change(settings: Settings) -> Outcome {
    let run = Rc::new(RefCell::new(referee::Run::default()));
    let (_, disk, store) = unchecked_first(|| {
        run_phase(settings, Story::HeldChange, Phase::Story, machine::fresh(), Store::new(), run.clone())
    });
    let (outcome, _, restored) = run_phase(settings, Story::HeldChange, Phase::SignIn, disk, store, run);
    assert!(stories::change_held(&restored.rows), "the accepted change is still held after sign-in");
    outcome
}

/// Read an adopted home's landing, cut every process and read it on the kept sign-in.
#[must_use]
pub fn restart_landed_change(settings: Settings) -> Outcome {
    stories::recovery::with_merge(|| {
        run_phase(
            settings,
            Story::Adopt,
            Phase::LandedRestart,
            machine::fresh(),
            Store::new(),
            Rc::new(RefCell::new(referee::Run::default())),
        )
        .0
    })
}

/// Restore a persisted policy past a smaller read bound, with the box's held listener.
#[must_use]
pub fn refused_restore(settings: Settings) -> Outcome {
    let scenario = Story::Chat { words: b"Hello" };
    let run = Rc::new(RefCell::new(referee::Run::default()));
    let (_, disk, store) = run_phase(settings, scenario, Phase::SignIn, machine::fresh(), Store::new(), run.clone());
    crate::store_check::with_policy(
        jig_conformance::store_check::StoreChecks::none("persisted policy exceeds the smaller restore bound"),
        || run_phase(settings, scenario, Phase::Refused, disk, store, run).0,
    )
}

fn ended(procs: &[Proc], phase: Phase) -> Option<temper_service::End> {
    assert!(procs.iter().all(Host::is_empty), "all processes drain");
    for proc in procs {
        if let Proc::Service(service) = proc {
            if matches!(phase, Phase::Refused) {
                let pending = service.service.pending(Time::ZERO);
                assert!(!pending.engine.expect("engine").release_pending, "an ended engine owes no release");
                assert!(pending.worker.expect("in-process worker").aborted);
            }
            return service.service.end().cloned();
        }
    }
    None
}

fn model_list_agent(spawn: &skein_io::kernel::Spawn, inherited: &Inherited) -> Proc {
    assert!(spawn.args.iter().any(|arg| arg.as_ref() == b"--list"), "the worker asks an agent-list process");
    OneProcess::spawned(Role::Agent, inherited, b"worker/agent");
    crate::model_list::agent(inherited)
}

pub(crate) fn run_phase(
    settings: Settings,
    scenario: Story,
    phase: Phase,
    disk: skein_fake_machine::Machine,
    previous: Store,
    run: Rc<RefCell<referee::Run>>,
) -> (Outcome, skein_fake_machine::Machine, Store) {
    try_run_phase(settings, scenario, phase, disk, previous, run).unwrap_or_else(|why| panic!("{why}"))
}

#[expect(clippy::too_many_lines, reason = "the scenario owns its registry, restartable processes and outcome together")]
pub(crate) fn try_run_phase(
    settings: Settings,
    scenario: Story,
    phase: Phase,
    mut disk: skein_fake_machine::Machine,
    previous: Store,
    run: Rc<RefCell<referee::Run>>,
) -> Result<(Outcome, skein_fake_machine::Machine, Store), String> {
    stories::set_walk(scenario, phase);
    REFUSE_START.with(|refused| refused.set(matches!(phase, Phase::Refused)));
    stories::setup_settings(phase);
    write_settings(&mut disk, phase);
    PROGRESS.with(|progress| *progress.borrow_mut() = Progress::default());
    let client = matches!(phase, Phase::Story | Phase::SignIn | Phase::Drain | Phase::ForgeReceipt | Phase::CtlAdopt)
        .then(|| disk.reopen_root(2));
    let store = Rc::new(RefCell::new(previous));
    STORE.with(|cell| {
        *cell.borrow_mut() = Some(store.clone());
    });
    let start = scenario.is_playground().then(|| {
        let mut start = temper_playground::stories::A.start(fixtures::SEED, settings.config.wall);
        start.links = Links::Keep;
        temper_playground::story::prepare(&mut disk, &start.deployment, start.seed);
        start
    });
    let transport =
        start.as_ref().map_or_else(|| forge_for_run(&run, scenario, phase), |start| start.fakes.forge.clone());
    let observed_forge = referee::forge::Forge::new(transport.clone(), scenario);
    let observed_forge =
        if matches!(phase, Phase::LandedRestart) { observed_forge.keeping_ledger() } else { observed_forge };
    let observed_forge = Rc::new(RefCell::new(observed_forge));

    let machine = Machine::new(disk);
    run.borrow_mut().disk = Some(machine.0.clone());
    let mut parameters = parameters(&machine, transport.clone());
    let peers = start.map(|start| {
        parameters.route = temper_playground::story::route(&start.deployment);
        parameters.deployment = start.deployment.into();
        parameters.seed = start.seed;
        parameters.links = start.links;
        (start.fakes.llm, start.fakes.peer)
    });
    let (outcome, store_checks) =
        crate::store_check::scope(settings, machine.0.clone(), parameters.deployment.clone(), || {
            programs::with(parameters, || {
                let mut world =
                    skein_world::World::new_controlled(settings.seed, settings.config, settings.memory, |controls| {
                        if let Some(injector) = &run.borrow().restart_faults {
                            injector.borrow_mut().attach(controls.clone());
                        }
                        referee::Referee::new(
                            controls,
                            store.clone(),
                            scenario,
                            observed_forge.clone(),
                            run.clone(),
                            phase,
                        )
                    })
                    .with_machine(machine);
                for (mut program, roots) in programs::programs::<OneProcess>() {
                    if matches!(scenario, Story::ModelsList)
                        && program.program.as_ref() == temper_playground::documents::PINNED_AGENT_PROGRAM
                    {
                        program.make = model_list_agent;
                    }
                    world.host_roots(program, roots);
                }
                world.host_roots(
                    crate::ctl::program(|spawn, inherited| {
                        Proc::Other(HarnessProcess::Ctl(Box::new(crate::ctl::host(spawn, inherited))))
                    }),
                    crate::ctl::roots,
                );
                let service = world.spawn_restartable(programs::service_roots(), programs::service::<OneProcess>);
                if scenario.is_playground() {
                    // The service exits with the box's planned restart after laying the playground.
                    world.restart_on_exit(service, Exit::Code(75));
                }
                match phase {
                    #[cfg(test)]
                    Phase::Committed => {}
                    Phase::Fault { cut, before } => {
                        world.spawn_restartable(
                            vec![skein_world::StartupRoot {
                                name: b"private".as_slice().into(),
                                path: b"client".as_slice().into(),
                            }],
                            person,
                        );
                        world.spawn_restartable(vec![], programs::llm::<OneProcess>);
                        world.spawn_restartable(vec![], programs::forge::<OneProcess>);
                        crate::oracle::spawn(&mut world);
                        world.cut(0, before, cut);
                    }
                    Phase::Restart | Phase::Refused => {
                        world.spawn(|| Proc::Peer(Box::new(SignalHost::new(stories::provider(scenario), None))));
                        world.spawn(|| Proc::Forge(Box::new(SignalHost::new(stories::forge_peer(&transport), None))));
                    }
                    Phase::LandedRestart => {
                        stories::recovery::spawn(&mut world);
                    }
                    Phase::Story | Phase::SignIn | Phase::Drain | Phase::ForgeReceipt | Phase::CtlAdopt => {
                        world.spawn_root(skein_sim::Handle::new(client.expect("story client root").raw()), |root| {
                            if matches!(phase, Phase::ForgeReceipt | Phase::CtlAdopt) {
                                Proc::Other(HarnessProcess::Calls(Box::new(crate::ctl::Caller::scripted(root))))
                            } else {
                                Proc::Other(HarnessProcess::Client(Box::new(SignalHost::new(
                                    Person::new(root, scenario),
                                    None,
                                ))))
                            }
                        });
                        let (llm, forge) =
                            peers.unwrap_or_else(|| (stories::provider(scenario), stories::forge_peer(&transport)));
                        world.spawn(|| Proc::Peer(Box::new(SignalHost::new(llm, None))));
                        world.spawn(|| Proc::Forge(Box::new(SignalHost::new(forge, None))));
                    }
                }
                let injector = run.borrow().restart_faults.clone();
                if let Some(injector) = injector {
                    world.try_run_with_inputs(|sim, pids, procs| injector.borrow_mut().inputs(sim, pids, procs))
                } else {
                    world.try_run()
                }
            })
        });
    let mut outcome = outcome.inspect_err(|_| STORE.with(|cell| *cell.borrow_mut() = None))?;
    if let Some(injector) = &run.borrow().restart_faults {
        injector.borrow_mut().end_phase(outcome.end);
    }
    if matches!(scenario, Story::Adopt) && matches!(phase, Phase::Story) {
        assert!(referee::forge::Forge::hooks_complete(&outcome.procs), "the required push-hook prefix was delivered");
        let forge = observed_forge.borrow();
        let [push] = forge.pushed.as_slice() else { panic!("one coding push: {:?}", forge.pushed) };
        assert!(referee::forge::Forge::signed_push(&outcome.procs, Some(push)), "signed hook for the coding push");
    }
    let signed_in = outcome
        .procs
        .iter()
        .filter_map(|proc| match proc {
            Proc::Other(HarnessProcess::Client(person)) => Some(person.signed_in),
            Proc::Service(_)
            | Proc::Agent(_)
            | Proc::List(_)
            | Proc::GitRoute(_)
            | Proc::Git(_)
            | Proc::Shell(_)
            | Proc::Peer(_)
            | Proc::Issuer(_)
            | Proc::Forge(_)
            | Proc::Visitor(_)
            | Proc::Other(
                HarnessProcess::Ctl(_)
                | HarnessProcess::Calls(_)
                | HarnessProcess::Line(_)
                | HarnessProcess::ProgramSource(_)
                | HarnessProcess::Push(_),
            ) => None,
        })
        .sum();
    let chats_answered = if scenario.reads_then_waits() {
        u32::from(referee::chat_waited(&store.borrow()))
    } else {
        referee::answered_chats(&store.borrow())
    };
    let adopted = stories::adopted(&store.borrow().rows);
    if matches!(phase, Phase::Fault { .. }) {
        referee::require_replayed(&run.borrow(), &store.borrow());
    }
    let pushed = std::mem::take(&mut observed_forge.borrow_mut().pushed);
    let deliveries = deliveries(&outcome.procs);
    let end = ended(&outcome.procs, phase);

    STORE.with(|cell| {
        *cell.borrow_mut() = None;
    });
    let records = std::mem::take(&mut *store.borrow_mut());
    let hook_receipt = if matches!(phase, Phase::ForgeReceipt) {
        let signed_push = referee::forge::Forge::signed_push(&outcome.procs, None);
        let Proc::Service(service) = &mut outcome.procs[0] else { unreachable!("service first") };
        let mut receipt = service.observer.hook_wire.take().expect("recorded hook wire").receipt;
        receipt.signed_push = signed_push;
        Some(receipt)
    } else {
        None
    };
    let adopt_answer = if matches!(phase, Phase::CtlAdopt) {
        let caller = outcome
            .procs
            .iter_mut()
            .find_map(|proc| match proc {
                Proc::Other(HarnessProcess::Calls(caller)) => Some(caller),
                _ => None,
            })
            .expect("hosted forge caller");
        let answer = caller.answers.pop().expect("repository adopt answer");
        assert_eq!(caller.answers.len(), 3, "sign-in, forge connect, then forge list");
        for setup in &caller.answers {
            assert_eq!(setup.exit, Exit::Code(0), "forge setup: {setup:?}");
        }
        Some(answer)
    } else {
        None
    };
    let result = Outcome {
        stopped: None,
        hook_receipt,
        adopt_answer,
        store_checks,
        peaks: outcome.peaks(),
        process_names: outcome.procs.iter().map(process_name).collect(),
        verdict: skein_world::domain::Verdict::Passed,
        signed_in,
        settings_revision: settings_revision(&records),
        chats_answered,
        adopted,
        pushed,
        deliveries,
        drained: run.borrow().drained,
        end,
        restarts: run.borrow().restarts,
        claims_settled_at_restart: run.borrow().settled,
        adoptions_answered: u32::try_from(run.borrow().answers.len()).expect("adoption answers"),
        adoption_pending_at_restart: run.borrow().pending_adoption,
        adoption_window: run.borrow().window,
        playground: matches!(scenario, Story::PlaygroundA).then(|| stories::playground::outcome(&transport)),
        model_list: matches!(scenario, Story::ModelsList).then(|| crate::model_list::outcome(&outcome.procs, &records)),
    };
    drop(run);
    Ok((result, std::mem::replace(&mut outcome.machine.0.borrow_mut(), machine::fresh()), records))
}

#[cfg(test)]
mod tests;

/// Scope an override to this world's phase, including on an assertion's unwind.
pub(crate) fn with_owner_sets<R>(sets: jig_protocol_store::OwnerSets, run: impl FnOnce() -> R) -> R {
    struct Reset(Option<jig_protocol_store::OwnerSets>);
    impl Drop for Reset {
        fn drop(&mut self) {
            OWNER_SETS.with(|at| at.set(self.0));
        }
    }
    let _reset = Reset(OWNER_SETS.with(|at| at.replace(Some(sets))));
    run()
}

pub(crate) fn lower_store(store: Option<Rc<RefCell<Store>>>) {
    STORE.with(|cell| *cell.borrow_mut() = store);
}

impl ServiceObserver {
    pub(crate) fn use_capture(&mut self, capture: Capture) {
        self.capture = capture;
    }

    pub(crate) fn record_hooks(&mut self) {
        self.hook_wire.get_or_insert_with(Box::default);
    }

    pub(crate) fn hook_answered(&self) -> bool {
        self.hook_wire.as_ref().is_some_and(|wire| !wire.receipt.responses.is_empty())
    }

    /// Decode durable records under the scenario's configured record bounds.
    pub(crate) fn with_codec(
        mut self,
        codec: &jig_protocol_store::codec::View,
        families: &temper_protocol_store::Bounds,
    ) -> Self {
        self.set_codec(codec, families);
        self
    }

    pub(crate) fn set_codec(
        &mut self,
        codec: &jig_protocol_store::codec::View,
        families: &temper_protocol_store::Bounds,
    ) {
        self.codec = *codec;
        self.families = families.clone();
    }
}
