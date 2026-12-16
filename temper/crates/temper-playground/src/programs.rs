//! The composition's registry and harness seam (temper/docs/design/playground.md, 3–4).
use crate::{
    documents,
    machine::{self, SignalHost},
    service::{Observe, ServiceHost},
    story::Links,
};
use skein_io::kernel::{Complete, Exit, Spawn, Submit};
use skein_lib::{Queue, Time, Wall};
use skein_shell::Host;
use skein_sim_world::{HostedProgram, Inherited, StartupRoot, StartupRoots};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::OnceLock,
};
use temper_engine_service_vocabulary::store::prepare_schemas;
mod issuer;
mod shell;
pub use issuer::Issuer;
pub use shell::Shell;

/// Instrumentation supplied by a world's harness, absent from the playground.
pub trait Harness: 'static {
    type Service: Observe;
    type Process: Host;
    /// Whether git uses the authenticated HTTP route and prepared agent roots,
    /// read at each spawn so one harness may serve worlds of both kinds.
    #[must_use]
    fn github() -> bool {
        false
    }
    /// A harness that supplies box pipes declares their line bound at construction.
    #[must_use]
    fn box_line_bytes() -> Option<u32> {
        None
    }
    fn configure(_document: &mut documents::Configuration) {}
    /// Lay private, seed-derived inputs before admitting the service.
    fn prepare(_disk: &mut skein_fake_machine::Machine, _document: &documents::Configuration, _seed: u64) {}
    /// Worlds may build typed seed configuration after the document's fixed-member checks.
    fn configure_engine(engine: &mut jig_protocol_config::Engine, document: &documents::Configuration) {
        documents::settings::seed_configuration(engine, document);
    }
    #[must_use]
    fn agent_profile() -> smith_agent_service::profile::Profile {
        documents::agent_profile()
    }
    /// Specialize the hosted agent's service configuration and its declared limits together.
    fn configure_agent(
        _service: &mut smith_agent_service::Config,
        _declarations: &mut smith_agent_service::profile::Configuration,
    ) {
    }
    #[must_use]
    fn agent_settings() -> temper_service::settings::Agent {
        documents::agent()
    }
    /// Maximum workspace directories the world supplies to a hosted agent.
    #[must_use]
    fn agent_workspace_roots() -> u32 {
        1
    }
    /// A harness may bind the hosted agent to a different simulated model peer.
    #[must_use]
    fn agent_llm_address() -> Option<std::net::SocketAddr> {
        None
    }
    /// Override sets for a test phase's open; the playground keeps production's sets.
    #[must_use]
    fn owner_sets() -> Option<jig_protocol_store::OwnerSets> {
        None
    }
    /// Override the composition's shared binary texts before open.
    #[must_use]
    fn prepared_schemas() -> Option<&'static [skein_codec::schema::Schema]> {
        None
    }
    /// Let a world keep the live store's checked opening bounds for its copies.
    fn checked_opening_limits(_limits: &jig_protocol_store::Checked) {}
    /// A world's worker may speak chosen versions; the playground keeps the build's ranges.
    fn spawned(_role: Role, _inherited: &Inherited, _base: &[u8]) {}
    fn complete(_role: Role, _complete: &Complete) {}
    /// A routed git world's protocol bounds.
    #[must_use]
    fn git_limits() -> skein_fake_forge_http::git::Limits {
        crate::fakes::forge_limits().git()
    }
    /// A harness may keep its service's independent seed inputs.
    #[must_use]
    fn seeds(one: u64) -> temper_service::settings::Seeds {
        documents::seeds(one).service()
    }
    #[must_use]
    fn agent_seed(one: u64) -> u64 {
        documents::seeds(one).agent
    }
    /// The scripted provider a restartable LLM peer is made, and made again, from.
    #[must_use]
    fn provider(one: u64) -> skein_fake_peers::llm::Peer {
        crate::fakes::scripted_provider(Box::new([]), documents::seeds(one).llm)
    }
    /// The seed a restartable forge peer is made, and made again, with.
    #[must_use]
    fn forge_seed(one: u64) -> u64 {
        documents::seeds(one).forge
    }
    #[must_use]
    fn files() -> temper_service::settings::Files {
        documents::files()
    }
    #[must_use]
    fn given(document: &documents::Configuration) -> temper_service::stock::Given {
        documents::given(document)
    }
}
impl Harness for () {
    type Service = ();
    type Process = Never;
    fn agent_workspace_roots() -> u32 {
        4 // the copy, documents, received and to-hand
    }
}
/// An uninhabited process when there is no harness.
pub enum Never {}
impl Host for Never {
    fn iterate(&mut self, _: Time, _: Wall) {
        match *self {}
    }
    fn completions(&mut self) -> &mut Queue<Complete> {
        match *self {}
    }
    fn submissions(&mut self) -> &mut Queue<Submit> {
        match *self {}
    }
    fn work_pending(&self, _: Time) -> bool {
        match *self {}
    }
    fn next_mechanism_deadline(&self) -> Option<Time> {
        match *self {}
    }
    fn next_policy_deadline(&self) -> Option<Time> {
        match *self {}
    }
    fn is_empty(&self) -> bool {
        match *self {}
    }
    fn operations(&self) -> u32 {
        match *self {}
    }
}
/// Roles whose startup descriptors and completions a harness may observe.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Service,
    Agent,
    Git,
    Shell,
    Provider,
    Forge,
    Visitor,
    Other,
}

/// Parameters shared by function-pointer factories during one world's steps.
#[derive(Clone)]
pub struct Parameters {
    pub deployment: Rc<documents::Configuration>,
    pub seed: u64,
    pub links: Links,
    pub forge: temper_fake_git::Typed,
    pub route: Option<skein_fake_forge_http::git::Limits>,
    pub disk: Rc<RefCell<skein_fake_machine::Machine>>,
    pub output: Option<skein_sim_world::Printer>,
    pub(crate) lay_attempted: Rc<Cell<bool>>,
    pub(crate) standing_forge: bool,
}
impl Parameters {
    /// A world's factory inputs. A standing forge shares the domain the service lays on.
    #[must_use]
    #[expect(clippy::too_many_arguments, reason = "the composition supplies all factory inputs together")]
    pub fn new(
        deployment: Rc<documents::Configuration>,
        seed: u64,
        links: Links,
        forge: temper_fake_git::Typed,
        route: Option<skein_fake_forge_http::git::Limits>,
        disk: Rc<RefCell<skein_fake_machine::Machine>>,
        output: Option<skein_sim_world::Printer>,
        standing_forge: bool,
    ) -> Self {
        Self { deployment, seed, links, forge, route, disk, output, lay_attempted: Rc::default(), standing_forge }
    }
}
thread_local! { static PARAMETERS: RefCell<Option<Parameters>> = const { RefCell::new(None) }; }
/// Install factory parameters for the worker's one world, with no end.
pub fn install(parameters: Parameters) {
    PARAMETERS.with(|at| *at.borrow_mut() = Some(parameters));
}

/// Scope factory parameters around construction or steps; restore them even on unwind.
pub fn with<R>(parameters: Parameters, run: impl FnOnce() -> R) -> R {
    struct Reset(Option<Parameters>);
    impl Drop for Reset {
        fn drop(&mut self) {
            PARAMETERS.with(|at| *at.borrow_mut() = self.0.take());
        }
    }
    let reset = Reset(PARAMETERS.with(|at| at.replace(Some(parameters))));
    let result = run();
    drop(reset);
    result
}
/// Read the parameters scoped around a hosted program's factory or turn.
#[must_use]
pub fn parameters() -> Parameters {
    PARAMETERS.with(|at| at.borrow().as_ref().expect("factory parameters scoped around the world's steps").clone())
}

/// Processes common to every world, plus the harness's own.
pub enum Process<H: Harness> {
    Service(Box<ServiceHost<H>>),
    Agent(Box<machine::Rooted<skein_sim_world::PipeHost<smith_agent_shell::Agent>>>),
    List(Box<smith_agent_shell::list::Process>),
    GitRoute(Box<temper_fake_git::Git<temper_fake_git::Route>>),
    Git(Box<temper_fake_git_hosted::Git<temper_fake_git_hosted::Typed>>),
    Shell(Box<Shell>),
    Peer(Box<SignalHost<skein_fake_peers::llm::Peer>>),
    Forge(Box<SignalHost<skein_fake_peers::forge::Peer>>),
    Visitor(Box<skein_playground::visitor::Visitor>),
    Issuer(Box<SignalHost<Issuer>>),
    Other(H::Process),
}
impl<H: Harness> Process<H> {
    fn host(&self) -> &dyn Host {
        match self {
            Self::Service(h) => h.as_ref(),
            Self::Agent(h) => h.as_ref(),
            Self::List(h) => h.as_ref(),
            Self::GitRoute(h) => h.as_ref(),
            Self::Git(h) => h.as_ref(),
            Self::Shell(h) => h.as_ref(),
            Self::Peer(h) => h.as_ref(),
            Self::Forge(h) => h.as_ref(),
            Self::Visitor(h) => h.as_ref(),
            Self::Issuer(h) => h.as_ref(),
            Self::Other(h) => h,
        }
    }
    fn host_mut(&mut self) -> &mut dyn Host {
        match self {
            Self::Service(h) => h.as_mut(),
            Self::Agent(h) => h.as_mut(),
            Self::List(h) => h.as_mut(),
            Self::GitRoute(h) => h.as_mut(),
            Self::Git(h) => h.as_mut(),
            Self::Shell(h) => h.as_mut(),
            Self::Peer(h) => h.as_mut(),
            Self::Forge(h) => h.as_mut(),
            Self::Visitor(h) => h.as_mut(),
            Self::Issuer(h) => h.as_mut(),
            Self::Other(h) => h,
        }
    }
    fn role(&self) -> Role {
        match self {
            Self::Service(_) => Role::Service,
            Self::Agent(_) | Self::List(_) => Role::Agent,
            Self::GitRoute(_) | Self::Git(_) => Role::Git,
            Self::Shell(_) => Role::Shell,
            Self::Peer(_) => Role::Provider,
            Self::Forge(_) => Role::Forge,
            Self::Visitor(_) => Role::Visitor,
            Self::Issuer(_) | Self::Other(_) => Role::Other,
        }
    }
}
impl<H: Harness> Host for Process<H> {
    fn state_digest(&self) -> Option<[u8; 32]> {
        self.host().state_digest()
    }
    fn drain(&mut self) {
        self.host_mut().drain();
    }
    fn iterate(&mut self, now: Time, wall: Wall) {
        let role = self.role();
        for complete in self.host_mut().completions().iter() {
            H::complete(role, complete);
        }
        #[cfg(not(target_arch = "wasm32"))]
        let clone = crate::timing::enabled() && matches!(self, Self::GitRoute(git) if git.clone_remote().is_some());
        #[cfg(not(target_arch = "wasm32"))]
        if clone {
            crate::timing::mark(crate::timing::Mark::CloneStarted, Some(now));
        }
        self.host_mut().iterate(now, wall);
        #[cfg(not(target_arch = "wasm32"))]
        if clone && self.exit() == Some(Exit::Code(0)) {
            crate::timing::mark(crate::timing::Mark::CloneEnded, Some(now));
        }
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
    fn operations(&self) -> u32 {
        self.host().operations()
    }
    fn exit(&self) -> Option<Exit> {
        self.host().exit()
    }
}
/// The service owns independent state and worker directories.
#[must_use]
pub fn service_roots() -> Vec<StartupRoot> {
    vec![
        StartupRoot { name: b"state".as_slice().into(), path: b"state".as_slice().into() },
        StartupRoot { name: b"worker".as_slice().into(), path: b"worker".as_slice().into() },
    ]
}
/// Share the binary's parsed store texts across this process's opens.
#[must_use]
pub fn prepared_schemas() -> &'static [skein_codec::schema::Schema] {
    static SCHEMAS: OnceLock<Box<[skein_codec::schema::Schema]>> = OnceLock::new();
    SCHEMAS.get_or_init(prepare_schemas)
}
/// Start the same service from deployment bytes as `temper serve`.
#[must_use]
pub fn service<H: Harness>(inherited: &Inherited) -> Process<H> {
    let parameters = parameters();
    let root = inherited.roots.iter().find(|(name, _)| name.as_ref() == b"state").expect("state root").1;
    let worker = inherited.roots.iter().find(|(name, _)| name.as_ref() == b"worker").expect("worker root").1;
    H::spawned(Role::Service, inherited, b"state");
    let mut document = parameters.deployment.as_ref().clone();
    H::configure(&mut document);
    let mut given = H::given(&document);
    if let Some(providers) = document["world_settings"].get("providers") {
        let bytes = serde_json::to_vec(providers).expect("walk providers");
        let parsed = jig_protocol_config::document(
            &bytes,
            &jig_protocol_config::DocumentLimits { bytes: temper_fake::DOCUMENT_BYTES, tokens: 65_536, depth: 32 },
        )
        .expect("walk provider document");
        let values = jig_protocol_config::llm::providers_setting(
            &parsed,
            0,
            &jig_protocol_config::Path::root(),
            &mut jig_protocol_config::Problems::empty(),
        )
        .expect("walk providers");
        given = given.with_providers(values, Box::new([]));
    }
    let typed_document = document.clone();
    documents::settings::strip_models(&mut document);
    document.as_object_mut().expect("deployment").remove("world_settings");
    let bytes = serde_json::to_vec(&document).expect("deployment JSON");
    let seeds = H::seeds(parameters.seed);
    let files = H::files();
    let mut agent =
        typed_document.agent.map_or_else(H::agent_settings, documents::configuration::HostedAgent::settings);
    if typed_document["world_settings"]["issuer"].is_string() {
        agent.endpoints = issuer::endpoints();
        // The box's provider offer includes its Claude program choice as well
        // as the signed-in model; startup checks that offer against the worker.
        agent.programs = Box::new([temper_service::settings::Program {
            adapter: temper_service::settings::Adapter::ClaudeCode,
            path: b"/bin/fake-claude".as_slice().into(),
            directory: b"/programs".as_slice().into(),
        }]);
    }
    let mut checked = temper_service::startup::checked_start_with_limits(
        &bytes,
        &jig_protocol_config::Directories::working(),
        &files,
        Some(&agent),
        &seeds,
        documents::forges_at(parameters.deployment.forge),
        None,
        &given,
        Some(b"/usr/bin/git"),
        &document.jig,
        &document.limits,
    )
    .unwrap_or_else(|problems| panic!("{}", String::from_utf8_lossy(&temper_service::startup::lines(&problems))));
    checked.engine_mut().demo = documents::playground(&typed_document);
    checked.engine_mut().welcome_without_box = typed_document["world_settings"]["playground"] == true;
    checked.engine_mut().schemas = H::prepared_schemas().unwrap_or_else(prepared_schemas);
    H::configure_engine(&mut checked.engine_mut().jig, &typed_document);
    checked.engine_mut().directories =
        jig_protocol_config::Directories::given(b"/config", b"/setup", b"/cache").expect("world directories");
    let mut service = temper_service::startup::from_checked(
        checked,
        &files,
        Some(&agent),
        &seeds,
        issuer::runtime(&typed_document),
        Some(temper_service::WorkerRuntime {
            reach: Err(b"stock fence not prepared".as_slice().into()),
            root: worker,
            path: b"/worker".as_slice().into(),
            agent: documents::pinned_agent(),
        }),
        H::box_line_bytes(),
        None,
        Box::new([]),
    )
    .unwrap_or_else(|problems| panic!("{}", String::from_utf8_lossy(&temper_service::startup::lines(&problems))));
    if let Some(page) = typed_document["world_settings"]["page"].as_str() {
        let mut bundle = temper_service::clients::bundle::Bundle {
            page: page.as_bytes().into(),
            forge_meta_bytes: 0,
            etag: Box::new([]),
            digest: b"0000000000000000".as_slice().into(),
            files: skein_lib::Map::with_capacity(0),
        };
        bundle.fill_sign_in(false).expect("native mount has a head");
        service.adopt_bundle(bundle);
    }
    if let Some(sets) = H::owner_sets() {
        service.owner_sets(sets);
    }
    if let Some(limits) = service.checked_opening_limits() {
        H::checked_opening_limits(limits);
    }
    service.adopt_store(root, 1000).expect("deployment store");
    service.adopt_signals(inherited.signal).expect("service signal");
    let service =
        Process::Service(Box::new(ServiceHost::new(service, H::Service::started(root, inherited), parameters)));
    #[cfg(not(target_arch = "wasm32"))]
    crate::timing::mark(crate::timing::Mark::Admitted, None);
    service
}
/// Host smith with its own configuration and a product diagnostic pipe.
#[must_use]
pub fn agent<H: Harness>(spawn: &Spawn, inherited: &Inherited) -> Process<H> {
    H::spawned(Role::Agent, inherited, b"worker/agent");
    let hosted = parameters().deployment.agent;
    let profile = hosted.map_or_else(H::agent_profile, |agent| agent.profile);
    let mut service = match hosted {
        Some(agent) => agent.configuration(),
        None => H::agent_llm_address().map_or_else(
            || documents::agent_configuration_for(&profile),
            |address| documents::agent_configuration_at(&profile, address),
        ),
    };
    if list_arguments(&spawn.args) {
        return Process::List(Box::new(smith_agent_shell::list::Process::with_endpoints(
            service.llm_endpoints,
            smith_agent_shell::list::Faces {
                stdin: inherited.pipes.iter().find(|(child, _)| *child == 0).expect("stdin").1,
                stdout: inherited.pipes.iter().find(|(child, _)| *child == 1).expect("stdout").1,
                stderr: Some(inherited.pipes.iter().find(|(child, _)| *child == 2).expect("stderr").1),
                signal: inherited.signal,
            },
        )));
    }
    let mut declarations = documents::agent_declarations_for(&profile);
    H::configure_agent(&mut service, &mut declarations);
    if parameters().deployment["world_settings"]["issuer"].is_string() {
        service.channel_endpoints = issuer::endpoints();
    }
    let stderr = inherited.pipes.iter().find(|(child, _)| *child == 2).expect("stderr").1;
    let (errors, capture) = skein_sim_world::PipeWriter::new(stderr, 4096);
    let agent = smith_agent_shell::Agent::new(
        smith_agent_shell::config::Configuration {
            service,
            memory: profile.declared.memory,
            trace: None,
            profile,
            declarations,
            program: None,
            program_endpoints: std::collections::BTreeSet::new(),
        },
        smith_agent_shell::Resources {
            input: inherited.pipes.iter().find(|(child, _)| *child == 0).expect("stdin").1,
            output: inherited.pipes.iter().find(|(child, _)| *child == 1).expect("stdout").1,
            error: Some(stderr),
            signals: inherited.signal,
            seed: H::agent_seed(parameters().seed),
            pid: 101,
            trace: None,
            roots: Some(inherited.roots.iter().map(|(_, fd)| *fd).collect()),
            programs: None,
        },
        Box::new(errors),
    )
    .expect("hosted agent");
    Process::Agent(Box::new(machine::Rooted::new(capture.host(agent), inherited)))
}
#[must_use]
pub fn git<H: Harness>(spawn: &Spawn, inherited: &Inherited) -> Process<H> {
    H::spawned(Role::Git, inherited, b"worker");
    let route = if H::github() { Some(H::git_limits()) } else { parameters().route };
    if let Some(limits) = route {
        Process::GitRoute(Box::new(temper_fake_git::Git::new(
            spawn,
            temper_fake_git_hosted::start(inherited),
            temper_fake_git::Route::new(limits),
        )))
    } else {
        Process::Git(Box::new(temper_fake_git_hosted::git(spawn, inherited, parameters().forge)))
    }
}
#[must_use]
pub fn shell<H: Harness>(spawn: &Spawn, inherited: &Inherited) -> Process<H> {
    H::spawned(Role::Shell, inherited, b"worker/shell");
    Process::Shell(Box::new(Shell::new(spawn, inherited)))
}
#[must_use]
pub fn worker_root(_spawn: &Spawn) -> Vec<StartupRoot> {
    vec![StartupRoot { name: b"worker".as_slice().into(), path: b"worker".as_slice().into() }]
}
fn list_arguments(arguments: &[Box<[u8]>]) -> bool {
    let arguments = match arguments {
        [flag, rest @ ..] if flag.as_ref() == b"--list" => rest,
        _ => arguments,
    };
    match arguments {
        [internal, list, _] => internal.as_ref() == b"internal" && list.as_ref() == b"agent-list",
        _ => false,
    }
}
fn agent_roots<H: Harness>(spawn: &Spawn) -> Vec<StartupRoot> {
    if list_arguments(&spawn.args) { Vec::new() } else { machine::agent_roots::<H>(spawn) }
}
#[must_use]
pub fn agent_root<H: Harness>(spawn: &Spawn) -> Vec<StartupRoot> {
    if H::github() {
        vec![StartupRoot { name: b"worker".as_slice().into(), path: b"agent".as_slice().into() }]
    } else {
        worker_root(spawn)
    }
}
#[must_use]
pub fn llm_peer<H: Harness>(peer: skein_fake_peers::llm::Peer, inherited: &Inherited) -> Process<H> {
    Process::Peer(Box::new(SignalHost::new(peer, Some(inherited.signal))))
}
#[must_use]
pub fn fake_forge<H: Harness>(peer: skein_fake_peers::forge::Peer, inherited: &Inherited) -> Process<H> {
    Process::Forge(Box::new(SignalHost::new(peer, Some(inherited.signal))))
}
/// A restartable LLM peer: a power loss makes it again from the harness's provider.
#[must_use]
pub fn llm<H: Harness>(inherited: &Inherited) -> Process<H> {
    llm_peer(H::provider(parameters().seed), inherited)
}
/// A restartable forge peer on the world's forge, which git shares.
#[must_use]
pub fn forge<H: Harness>(inherited: &Inherited) -> Process<H> {
    let parameters = parameters();
    fake_forge(
        crate::fakes::forge_peer_at(&parameters.forge, H::forge_seed(parameters.seed), parameters.deployment.forge),
        inherited,
    )
}
/// Register the agent, git (typed or routed) and scripted shell.
#[must_use]
pub fn programs<H: Harness>() -> Vec<(HostedProgram<Process<H>>, StartupRoots)> {
    registered::<H>(documents::agent_limits().routes, documents::AGENTS, 1)
}

/// The selected screenplay's hosted profiles and concurrent places also provision the simulator.
#[must_use]
pub(crate) fn programs_for<H: Harness>(
    deployment: &documents::Configuration,
) -> Vec<(HostedProgram<Process<H>>, StartupRoots)> {
    if let Some(agent) = deployment.agent {
        registered::<H>(
            documents::agent_limits_for(&agent.profile).routes,
            deployment.limits.checkout.workspaces,
            deployment.limits.git_component.operations,
        )
    } else {
        programs::<H>()
    }
}

fn registered<H: Harness>(
    agent_routes: u32,
    agents: u32,
    git_commands: u32,
) -> Vec<(HostedProgram<Process<H>>, StartupRoots)> {
    vec![
        (
            HostedProgram {
                program: documents::PINNED_AGENT_PROGRAM.into(),
                make: agent::<H>,
                instances: agents,
                operations: (agent_routes + H::agent_workspace_roots() + 2).max(smith_agent_shell::list::operations()),
            },
            agent_roots::<H>,
        ),
        (
            HostedProgram {
                program: b"/setup/demo/bin/git".as_slice().into(),
                make: git::<H>,
                instances: git_commands,
                operations: 1,
            },
            worker_root,
        ),
        (
            HostedProgram {
                program: b"/usr/bin/git".as_slice().into(),
                make: git::<H>,
                instances: git_commands,
                operations: 1,
            },
            worker_root,
        ),
        (
            HostedProgram { program: b"/bin/sh".as_slice().into(), make: shell::<H>, instances: 1, operations: 1 },
            agent_root::<H>,
        ),
    ]
}

#[cfg(test)]
#[path = "tests/programs.rs"]
mod tests;

#[cfg(test)]
#[path = "programs/spawn_tests.rs"]
mod spawn_tests;
