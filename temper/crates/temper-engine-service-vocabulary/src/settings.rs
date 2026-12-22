//! Typed engine settings on the core's shared settings.
use alloc::boxed::Box;
use skein_lib::{List, Secret};

/// The composed playground story and its scripted provider.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Demo {
    pub provider: u32,
    pub key_file: Box<[u8]>,
    pub cues: Box<[Box<[u8]>]>,
    pub story: temper_engine_domain_forge::playground_story::Story,
}

/// A runtime forge row made from its kept record.
#[derive(Clone, Debug)]
pub struct Forge {
    /// Resolved configured job-log origins; none uses the kind's runtime defaults.
    pub log_origins: Option<List<skein_forge_connection::settings::LogOrigin>>,
    pub mode: temper_engine_domain_forge::Mode,
    pub number: u16,
    pub kind: Kind,
    /// Where the forge component connects, never an in-process name.
    pub api: jig_protocol_config::Address,
    pub transport: Transport,
    /// The base of each remote and the host of the forge's resource paths.
    pub git: Box<[u8]>,
    /// The forge's resolved git program, in place of the worker's git.
    pub git_program: Option<Box<[u8]>>,
    pub web: Option<Box<[u8]>>,
    /// The pasted GitHub App, its hook and installations belong to another owner.
    pub app_read_only: bool,
    /// The forge user the API token belongs to: the forge writer.
    pub user: u64,
    /// The number of this forge's git identity.
    pub identity: u32,
}

/// The documents a forge speaks.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Forgejo,
    GitHub,
}

/// A forge component's connections.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Transport {
    /// Only to a socket address on loopback.
    Plaintext,
    /// The trust file's bytes, or none for the machine's roots.
    Tls { server_name: Box<[u8]>, trust: Option<Box<[u8]>> },
}

/// A runtime git identity made from its kept forge.
#[derive(Clone, Debug)]
pub struct Identity {
    pub number: u32,
    pub forge: u16,
    pub token: Secret,
    pub login: Box<[u8]>,
    pub author: Author,
}

/// The author and committer of the commits made with an identity.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Author {
    pub name: Box<[u8]>,
    pub email: Box<[u8]>,
}

pub use jig_protocol_engine_clients::FirstLink;
pub use temper_service_core::settings::{Adapter, Files, PROGRAM_PATH_BYTES, Program};

/// The seeds the shell draws at start, as jig's reference takes them.
#[derive(Clone, Debug)]
pub struct Seeds {
    pub deployment: [u8; 16],
    pub seed: u64,
    pub crypto: Secret,
    pub first_link: FirstLink,
    /// The first link's secret supplied by the box.
    pub link_secret: Option<Secret>,
    /// The local link's first secret supplied by the box.
    pub local_secret: Option<Secret>,
    /// The installation's identifier drawn for a first start; a later start
    /// sends the one its store keeps.
    pub installation: [u8; 16],
}

/// One setup fixture entry and its handover.
#[derive(Clone, Debug)]
pub struct Setup {
    pub entry: temper_forge_setup::setup::Entry,
    /// The private handover supplied to `TakeOver`.
    pub handover: Option<Secret>,
}

/// The engine's settings: jig's part, typed by jig-protocol-config, and
/// temper's members.
#[derive(Debug)]
pub struct Engine {
    /// The composing binary's build name, not read from the deployment document.
    pub build: &'static str,
    /// The composing binary's parsed texts, not read from the deployment document.
    pub schemas: &'static [skein_codec::schema::Schema],
    pub landing_held: bool,
    /// Checked receiving agent reply allowance; none when no local agent is configured.
    pub host_reply_bytes: Option<u32>,
    /// The local agent's charter allowance, smith's `run_bytes`; none when no local agent is configured.
    pub agent_charter_bytes: Option<u64>,
    /// Measured charter costs, also without a local agent.
    pub host_part: temper_engine_domain::room::HostPart,
    /// Kept setup files supplied by a world; a shell reads them through `PlaceIo`.
    pub setups: Box<[(u16, temper_forge_setup::setup_file::SetupFile)]>,
    /// Checked file-only paths for new owned forges.
    pub owned_forgejo: Option<Box<[u8]>>,
    pub owned_runner: Option<Box<[u8]>>,
    pub test_github: Option<temper_forge_setup::machine::GitHubMachine>,
    pub directories: jig_protocol_config::Directories,
    pub jig: jig_protocol_config::Engine,
    pub clients: crate::startup::application::Clients,
    pub sign_in: Option<SignIn>,
    pub push: Option<Push>,
    pub webhooks: Option<skein_forge_connection::hooks::Webhooks>,
    pub files: Files,
    pub demo: Option<Demo>,
    /// A composition can offer the welcome without being supervised by a box.
    pub welcome_without_box: bool,
    pub program_environment: Box<[u8]>,
    /// Core kinds carried by startup at the start's limits and first connector.
    pub kinds: Box<[jig_domain_core::settings::Kind]>,
    /// The stock period span carried by startup.
    pub period_span: skein_lib::Duration,
    pub kinds_stock: Box<[temper_engine_domain_forge::settings::Stock]>,
    pub limits: super::limits::Limits,
    /// Deployment envelope laid out over the store base before runtime overrides.
    /// Typed component fixtures may leave it absent to lay out their own profile.
    pub store_limits: Option<jig_protocol_store::Limits>,
}

pub use temper_service_core::agent::Declaration as Agent;

/// Checked push key and destinations.
#[derive(Debug)]
pub struct Push {
    pub key: skein_push::Vapid,
    pub subject: Box<[u8]>,
    pub services: Box<[Box<[u8]>]>,
}

/// Checked Google registration; the client secret is private startup input.
#[derive(Debug)]
pub struct SignIn {
    pub provider: u16,
    pub client: Box<[u8]>,
    pub secret: Secret,
    pub issuer: Box<[u8]>,
    pub authorization: Box<[u8]>,
    pub token: Box<[u8]>,
    pub keys: Box<[u8]>,
    pub transport: Option<Transport>,
    pub members: Box<[crate::startup::application::sign_in::Member]>,
    pub forges: Box<[crate::startup::application::sign_in::ForgeSignIn]>,
}

/// The encoding's configured endpoint names, without addresses.
#[must_use]
pub fn charter_endpoints(engine: &jig_protocol_config::Engine) -> smith_protocol_translate::Endpoints {
    let mut entries = List::with_capacity(u32::try_from(engine.llm.endpoints.len()).expect("endpoint count"));
    for endpoint in &engine.llm.endpoints {
        entries
            .push(smith_protocol_translate::Endpoint {
                name: endpoint.name.clone(),
                number: endpoint.number,
                dialect: endpoint.dialect,
            })
            .expect("endpoint count");
    }
    smith_protocol_translate::Endpoints::new(entries)
}

/// Project the checked bindings used to measure a charter, without keeping any names or addresses.
#[must_use]
pub fn charter_bindings(engine: &jig_protocol_config::Engine) -> temper_engine_domain::charter_fit::Bindings {
    use temper_engine_domain::charter_fit::{Bindings, EndpointSize};

    let endpoints = &engine.llm.endpoints;
    let mut sizes = List::with_capacity(u32::try_from(endpoints.len()).expect("endpoint count"));
    for endpoint in endpoints {
        sizes
            .push(EndpointSize {
                number: endpoint.number,
                dialect: endpoint.dialect,
                name_bytes: u32::try_from(endpoint.name.len()).expect("checked endpoint name"),
            })
            .expect("one size per endpoint");
    }
    Bindings {
        endpoints: sizes.into_boxed(),
        context_routes: crate::assignment::ContextRoutes::configured(endpoints).facts(),
    }
}

/// Measure both charter checks, even without a local agent.
#[must_use]
pub fn host_part(engine: &jig_protocol_config::Engine, agent: Option<&Agent>) -> temper_engine_domain::room::HostPart {
    let (limits, allowance) = match agent {
        Some(agent) => (Some(&agent.run_limits), Some(agent.charter_bytes)),
        None => (None, None),
    };
    temper_engine_smith::room::host_part(
        limits,
        crate::limits::charter_bound(engine.limits.hub.charter_bytes, allowance),
        &charter_endpoints(engine),
        &engine.limits.core.brief_core_budgets,
    )
}
