//! The document's shape and its checked startup.
pub mod application;
mod limit_settings;
#[cfg(test)]
pub(crate) use limit_settings::Preflight;
pub use limit_settings::{LeftOut, LimitInputs, LimitKind, Resolved, Take, carrier_floors, resolve_limits, take};
pub use temper_service_core::startup::fixed_worker;
pub mod members;
pub use crate::limits::{engine_reference, reference};

mod checkout;

pub mod checks;
mod problems;
pub use temper_engine_service_vocabulary::startup::*;

use crate::{AccountsRuntime, settings};
use alloc::boxed::Box;
pub use application::sign_in::{Endpoints, SignIn, url as sign_in_url};
pub use application::{Forge, Identity, Transport, USER_BYTES, User};
pub use checks::redirect_ports;
use jig_protocol_config::{self as config, Path, Segment, read};
pub use problems::{EngineWhat, Problem, Problems, What, lines};
use skein_lib::List;

use temper_service_core::agent::Declaration;
use temper_service_core::startup::{CallAnswer, nearest_document};
pub use temper_service_core::startup::{Shape, nearest};

/// Build the core configuration with temper's stock run names.
#[must_use]
pub fn core(engine: &config::Engine, deployment: [u8; 16], seed: u64) -> jig_domain_core::Config {
    let mut core = temper_engine_service_vocabulary::startup::core(engine, deployment, seed);
    core.settings.agent_run_names = crate::stock::agent_run_names();
    core
}

/// Refuse a shape the engine service does not serve.
#[must_use]
pub fn unserved(shape: Shape) -> Option<Problem> {
    match shape {
        Shape::Standalone | Shape::WorkerAlone => Some(Problem {
            path: Path::root().member(b"workers"),
            what: What::Half(EngineWhat::UnbuiltWorker),
            file: None,
        }),
        Shape::EngineAlone => None,
    }
}
fn member(document: &skein_json::Document, at: u32, name: &[u8]) -> Option<u32> {
    read::Object::new(document, at).ok()?.member(document, name)
}
/// Read and check the shape before opening any named file.
pub fn shape_with(
    input: &[u8],
    directories: &config::Directories,
    given: &crate::stock::Given,
) -> Result<Shape, Problems> {
    Ok(load_with(input, directories, true, given)?.0)
}
pub fn shape(input: &[u8], directories: &config::Directories) -> Result<Shape, Problems> {
    shape_with(input, directories, &crate::stock::Given::Stock)
}
fn finish_shape(document: &skein_json::Document, object: members::Object, path: &Path, problems: &mut Problems) {
    let mut found = config::Problems::empty();
    object.finish(document, path, &mut found);
    for found in &found.problems {
        problems.push(
            found.path.clone(),
            if found.what == config::What::Unknown { What::WorkerAlone } else { What::Jig(found.what) },
        );
    }
    problems.past = problems.past.saturating_add(found.past);
}
/// A forge API token's bound, until the forge component supplies it.
pub const API_TOKEN_BYTES: u32 = 4096;
/// A provider's fixed sign-in redirect, with its diagnostic path; no credentials.
#[derive(Debug)]
pub struct RedirectPort {
    pub port: u16,
    pub path: Path,
    pub redirect_path: Box<[u8]>,
}
/// The standalone listeners whose fixed ports a redirect must avoid.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Listener {
    Clients,
    Webhooks,
    Demo,
}
fn redirects(engine: &config::Engine) -> Box<[RedirectPort]> {
    let mut redirects = List::with_capacity(u32::try_from(engine.llm.providers.len()).expect("bounded providers"));
    for (index, provider) in engine.llm.providers.iter().enumerate() {
        if let Some(registration) = &provider.sign_in
            && let Some(port) = registration.redirect_port
        {
            redirects
                .push(RedirectPort {
                    port,
                    path: Path::root()
                        .member(b"providers.setting")
                        .member(b"providers")
                        .child(Segment::Index(u32::try_from(index).expect("bounded providers")))
                        .member(b"sources")
                        .member(b"sign_in")
                        .member(b"redirect_port"),
                    redirect_path: registration.redirect_path.clone(),
                })
                .expect("one redirect per provider");
        }
    }
    redirects.into_boxed()
}
fn check_redirects(engine: &config::Engine, application: &application::Members, problems: &mut Problems) {
    let redirects = redirects(engine);
    redirect_ports(&redirects, checks::port(&application.clients.listener), Listener::Clients, problems);
    let port = match &application.webhooks {
        Some(hooks) => checks::port(&hooks.listener),
        None => None,
    };
    redirect_ports(&redirects, port, Listener::Webhooks, problems);
}

/// The files and directories the binary reads and opens before startup.
#[derive(Debug)]
pub struct Named {
    pub provider: bool,
    pub test_github: Option<temper_forge_setup::machine::GitHubMachine>,
    pub files: Box<[config::File]>,
    pub asked_files: Box<[config::File]>,
    pub redirects: Box<[RedirectPort]>,
    pub deployment: Box<[u8]>,
    pub llm: config::Llm,
    pub projects: Box<[config::Project]>,
    pub forges: Box<[Forge]>,
    pub identities: Box<[Identity]>,
    pub clients: config::Address,
    /// `engine.clients.link`: the deployment prints a sign-in link.
    pub link: bool,
    /// `application.clients.public`.
    pub public: Option<application::Origin>,
    pub sign_in: Option<SignIn>,
    pub push: Option<application::push::Push>,
    /// `application.clients.bundle`, for the binary's read.
    pub bundle: Option<Box<[u8]>>,
    /// The bundle's limits, overrides applied.
    pub bundle_limits: crate::limits::Clients,
    pub webhooks: Option<application::Webhooks>,
    pub overrides: Box<[(Box<[u8]>, u64)]>,
}
/// The limits serve opens the deployment's store at, for a reader of a copy of it.
#[derive(Debug)]
pub struct StoreLimits {
    pub store: jig_protocol_store::Limits,
    pub forge: temper_engine_domain_forge::Limits,
}
/// Derive the store's opening limits without reading named files or checking runtime facts.
pub fn store_limits(document: &[u8], directories: &config::Directories) -> Result<StoreLimits, Problems> {
    store_limits_over(document, directories, None)
}
pub fn store_limits_with_limits(
    document: &[u8],
    directories: &config::Directories,
    jig: &config::Limits,
    own: &crate::limits::Limits,
) -> Result<StoreLimits, Problems> {
    store_limits_over(document, directories, Some((jig, own)))
}
fn store_limits_over(
    document: &[u8],
    directories: &config::Directories,
    limits: Option<(&config::Limits, &crate::limits::Limits)>,
) -> Result<StoreLimits, Problems> {
    let parsed = load_with_limits(document, directories, false, &crate::stock::Given::Stock, limits)?
        .1
        .ok_or(problem(Path::root().member(b"engine"), What::Standalone))?;
    let typed = match limits {
        Some(_) => Some((&parsed.engine.limits, &parsed.application.limits)),
        None => None,
    };
    deployment_store(typed, temper_service_core::derived::STOCK)
}

/// Lay out the deployment envelope once, independently of runtime overrides.
pub fn deployment_store(
    typed: Option<(&config::Limits, &crate::limits::Limits)>,
    sources: temper_service_core::derived::Sources,
) -> Result<StoreLimits, Problems> {
    let (mut jig, own) = match crate::limits::store_base(typed, sources) {
        Ok(base) => base,
        Err(found) => return Err(problem(found.path, What::Jig(found.what))),
    };
    let root = engine_limits(&mut jig, &own, None)?;
    let store = checked_store(&root, &jig.store, None)?;
    Ok(StoreLimits { store: *store.limits(), forge: root.forge })
}

pub fn checked_store(
    root: &temper_engine_domain::Limits,
    profile: &jig_protocol_store::Limits,
    turn: Option<u32>,
) -> Result<jig_protocol_store::Checked, Problems> {
    match crate::store::admit(root, &root.forge, profile, turn) {
        Ok(store) => Ok(store),
        Err(why) => Err(checks::store_refusal(why)),
    }
}

pub fn engine_limits(
    jig: &mut config::Limits,
    own: &crate::limits::Limits,
    _memory_bytes: Option<u64>,
) -> Result<temper_engine_domain::Limits, Problems> {
    engine_limits_with_agent(jig, own, None)
}

/// Check the root's limits with the local agent's charter allowance, if known.
pub fn engine_limits_with_agent(
    jig: &mut config::Limits,
    own: &crate::limits::Limits,
    agent_charter_bytes: Option<u64>,
) -> Result<temper_engine_domain::Limits, Problems> {
    jig.clients.wire.keyed_value_some = crate::limits::client_value_bytes(jig, own);
    let root = crate::limits::engine_candidate_with_agent(jig, own, agent_charter_bytes);
    let mut problems = Problems::empty();
    checks::call_answer(Path::root().member(b"engine"), jig.core.call_answer_bytes, &mut problems);
    checks::engine_envelope(&root, &mut problems);
    checks::chat_files(&root.forge, &mut problems);
    if !problems.is_empty() {
        return Err(problems);
    }
    if !temper_engine_domain::valid(&root) {
        return Err(problem(Path::root().member(b"engine").member(b"limits"), What::Jig(config::What::Bound)));
    }
    Ok(root)
}
#[derive(Debug)]
struct Parsed {
    engine: config::Engine,
    workers: Box<[config::Worker]>,
    application: application::Members,
    engine_call_answer: CallAnswer,
    worker_call_answers: Box<[CallAnswer]>,
}
impl Parsed {
    fn compose(&mut self, agent: &Declaration) -> Result<(), Problems> {
        let mut problems = Problems::empty();
        if let Err(what) = self.engine_call_answer.compose(
            &mut self.engine.limits,
            agent.tool_payload,
            agent.host_ask_input,
            agent.host_reply_text,
        ) {
            problems.push(call_input_path(Path::root().member(b"engine")), what.extend());
        }
        checks::call_answer(Path::root().member(b"engine"), self.engine.limits.core.call_answer_bytes, &mut problems);
        for (index, worker) in self.workers.iter_mut().enumerate() {
            if let Err(what) = self.worker_call_answers.get(index).expect("one provenance per parsed worker").compose(
                worker.limits.as_mut().expect("checked worker limits"),
                agent.tool_payload,
                agent.host_ask_input,
                agent.host_reply_text,
            ) {
                problems.push(call_input_path(indexed(index)), what.extend());
            }
            checks::call_answer(
                indexed(index),
                worker.limits.as_ref().expect("checked worker limits").core.call_answer_bytes,
                &mut problems,
            );
        }
        if problems.is_empty() { Ok(()) } else { Err(problems) }
    }
}
use temper_service_core::startup::{call_input_path, indexed};
fn problem(path: Path, what: What) -> Problems {
    let mut problems = Problems::empty();
    problems.push(path, what);
    problems
}
/// Worker stop bound plus a margin, rounded up to a minute.
#[must_use]
pub fn fleet_grace(stop_bound: skein_lib::Duration) -> skein_lib::Duration {
    use skein_lib::Duration;
    let minute = Duration::from_secs(60).as_nanos();
    let nanos = stop_bound.as_nanos().saturating_add(Duration::from_secs(30).as_nanos());
    let minutes = nanos.div_ceil(minute);
    Duration::from_nanos(minutes.saturating_mul(minute))
}
/// The fleet grace derived from the fixed worker graces and these link timings.
#[must_use]
pub fn worker_fleet_grace(limits: &config::Limits) -> skein_lib::Duration {
    let graces = fixed_worker().graces.expect("temper fixes worker graces");
    fleet_grace(
        config::stop_bound(&graces, limits.link.ping, limits.link.silence)
            .unwrap_or(skein_lib::Duration::from_nanos(u64::MAX)),
    )
}
/// Check the override against the derived minimum in every engine shape.
pub fn check_fleet_grace(engine: &config::Engine, problems: &mut Problems) {
    let derived = worker_fleet_grace(&engine.limits);
    if engine.limits.core.fleet.grace < derived {
        problems.push(
            Path::root().member(b"engine").member(b"limits").member(b"overrides").member(b"fleet.grace_ms"),
            What::Half(EngineWhat::FleetGrace { offered: engine.limits.core.fleet.grace, derived }),
        );
    }
}
/// temper's engine constants.
/// # Errors
/// A data directory whose joined store path exceeds the path bound.
pub fn fixed(directories: &config::Directories) -> Result<config::Fixed, config::Problems> {
    let directory = match directories.join(config::Directory::Data, b"state") {
        Ok(directory) => directory,
        Err(what) => {
            let mut problems = config::Problems::empty();
            problems.push(Path::root().member(b"deployment").member(b"directory"), what);
            return Err(problems);
        }
    };
    Ok(config::Fixed {
        deployment: Some(config::Deployment { directory, seed: Some(7) }),
        providers: Some(Box::new([
            config::IdentityProvider { number: 1, kind: config::ProviderKind::Link },
            config::IdentityProvider { number: 2, kind: config::ProviderKind::Deployment },
            config::IdentityProvider { number: 3, kind: config::ProviderKind::Application },
        ])),
        connectors: Some(Box::new([1])),
        acts: Some(Box::new([jig_domain_core::people::ActGrant {
            connector: 1,
            may: Box::new([
                jig_domain_core::people::ActKind::RemoveProject,
                jig_domain_core::people::ActKind::RemoveAccount,
                jig_domain_core::people::ActKind::Adopt,
                jig_domain_core::people::ActKind::Close,
                jig_domain_core::people::ActKind::MakeStanding,
                jig_domain_core::people::ActKind::AmendStanding,
            ]),
        }])),
        projects: Some(Box::new([])),
        reserved: temper_client_protocol_wire::RESERVED_NAMES,
        clients: Some(config::FixedClients {
            heartbeat: skein_lib::Duration::from_millis(10_000),
            link: true,
            approval: true,
        }),
    })
}
/// Parse jig's engine member and pass the supplied defaults, refusing document
/// settings members.
/// # Errors
/// The document's problems at its paths under `engine`.
pub fn engine_with(
    document: &skein_json::Document,
    at: u32,
    directories: &config::Directories,
    given: &crate::stock::Given,
) -> Result<config::Engine, config::Problems> {
    engine_with_sources(document, at, directories, given, temper_service_core::derived::STOCK)
}
pub fn engine_with_sources(
    document: &skein_json::Document,
    at: u32,
    directories: &config::Directories,
    given: &crate::stock::Given,
    sources: temper_service_core::derived::Sources,
) -> Result<config::Engine, config::Problems> {
    let (engine, _) = engine_and_stock(document, at, directories, given, sources, false)?;
    Ok(engine)
}

/// Parse the engine and retain its stock floor before handing the same defaults to jig.
/// The caller publishes the floor at its stock check's place in diagnostic order.
pub fn engine_with_stock(
    document: &skein_json::Document,
    at: u32,
    directories: &config::Directories,
    given: &crate::stock::Given,
    sources: temper_service_core::derived::Sources,
) -> Result<(config::Engine, Option<crate::stock::Floor>), config::Problems> {
    engine_and_stock(document, at, directories, given, sources, true)
}

fn engine_and_stock(
    document: &skein_json::Document,
    at: u32,
    directories: &config::Directories,
    given: &crate::stock::Given,
    sources: temper_service_core::derived::Sources,
    check_stock: bool,
) -> Result<(config::Engine, Option<crate::stock::Floor>), config::Problems> {
    let own = crate::limits::stock();
    let (live_goals, tool_payload) = (own.live_goals, own.tool_payload);
    let mut base = match crate::limits::base(live_goals, tool_payload, sources) {
        Ok((jig, _own)) => jig,
        Err(found) => {
            let mut problems = config::Problems::empty();
            problems.push(found.path, found.what);
            return Err(problems);
        }
    };
    base.core.fleet.grace = worker_fleet_grace(&base);
    engine_over_and_stock(document, at, directories, given, &mut base, check_stock)
}
/// Read an engine with a world's typed base in place of the stock.
pub fn engine_over(
    document: &skein_json::Document,
    at: u32,
    directories: &config::Directories,
    given: &crate::stock::Given,
    base: &mut config::Limits,
) -> Result<config::Engine, config::Problems> {
    let (engine, _) = engine_over_and_stock(document, at, directories, given, base, false)?;
    Ok(engine)
}
fn engine_over_and_stock(
    document: &skein_json::Document,
    at: u32,
    directories: &config::Directories,
    given: &crate::stock::Given,
    base: &mut config::Limits,
    check_stock: bool,
) -> Result<(config::Engine, Option<crate::stock::Floor>), config::Problems> {
    let mut problems = config::Problems::empty();
    for name in [b"limits".as_slice(), b"memory_bytes"] {
        if member(document, at, name).is_some() {
            problems.push(Path::root().member(name), config::What::Fixed);
        }
    }
    if !jig_domain_core::views::valid(&temper_engine_domain::views_for(base.clients.streams)) {
        problems.push(
            Path::root().member(b"limits").member(b"overrides").member(b"clients.streams"),
            config::What::Because(
                b"must agree with representable watch rooms (clients.streams times 48, with two slots per watch)",
            ),
        );
    }
    if !problems.is_empty() {
        return Err(problems);
    }
    let mut engine =
        config::engine_over(document, at, directories, config::Defaults::PassedProviders, &fixed(directories)?, base)?;
    if engine.agent_kind_marks.is_none() {
        engine.agent_kind_marks = Some(crate::stock::agent_kind_marks());
    }
    let running = given.running();
    let fixed = given.fixed();
    let mut providers = List::uncapped();
    let mut endpoints = List::uncapped();
    for value in running.iter().chain(fixed.iter()) {
        providers.push(value.provider.clone()).expect("running providers");
        for endpoint in &value.endpoints {
            endpoints.push(endpoint.clone()).expect("running endpoints");
        }
    }
    engine.llm.providers = providers.into_boxed();
    engine.llm.endpoints = endpoints.into_boxed();
    let Some(defaults) = given.defaults(&engine.llm, engine.limits.core.tasks.result_bytes) else {
        let mut problems = config::Problems::empty();
        problems.push(
            Path::root().member(b"llm").member(b"models").child(Segment::Index(0)).member(b"prices"),
            config::What::Bound,
        );
        return Err(problems);
    };
    let stock_floor = if check_stock {
        match given.source() {
            crate::stock::Given::Running { .. } => unreachable!("unwrapped source"),
            crate::stock::Given::Stock => crate::stock::floors(&defaults, &engine.limits).err(),
            crate::stock::Given::Own { .. } => None,
        }
    } else {
        None
    };
    // Check the workers' bound before jig's bounded provider handoff.
    if engine.llm.endpoints.len() > skein_lib::usize_of(config::llm::ENDPOINTS) {
        engine.fixed_llm_providers = fixed;
        config::pass(&mut engine, defaults)?;
        return Ok((engine, stock_floor));
    }
    config::pass_providers(&mut engine, defaults, &running, fixed)?;
    resolve_provider_trust(&mut engine.llm, directories)?;
    Ok((engine, stock_floor))
}
fn resolve_provider_trust(llm: &mut config::Llm, directories: &config::Directories) -> Result<(), config::Problems> {
    for (index, endpoint) in llm.endpoints.iter_mut().enumerate() {
        resolve_trust(
            &mut endpoint.transport,
            directories,
            Path::root()
                .member(b"providers.setting")
                .member(b"endpoints")
                .child(Segment::Index(u32::try_from(index).expect("bounded endpoints"))),
        )?;
    }
    for (index, provider) in llm.providers.iter_mut().enumerate() {
        if let Some(registration) = &mut provider.sign_in {
            resolve_trust(
                &mut registration.endpoint_transport,
                directories,
                Path::root()
                    .member(b"providers.setting")
                    .member(b"providers")
                    .child(Segment::Index(u32::try_from(index).expect("bounded providers")))
                    .member(b"sources")
                    .member(b"sign_in"),
            )?;
        }
    }
    Ok(())
}
fn resolve_trust(
    transport: &mut config::Transport,
    directories: &config::Directories,
    at: Path,
) -> Result<(), config::Problems> {
    match transport {
        config::Transport::Plaintext => {}
        config::Transport::Tls { trust, .. } => {
            if let Some(path) = trust {
                match directories.join(config::Directory::Config, path) {
                    Ok(joined) => *path = joined,
                    Err(what) => {
                        let mut problems = config::Problems::empty();
                        problems.push(at.member(b"trust"), what);
                        return Err(problems);
                    }
                }
            }
        }
    }
    Ok(())
}
pub fn engine(
    document: &skein_json::Document,
    at: u32,
    directories: &config::Directories,
) -> Result<config::Engine, config::Problems> {
    engine_with(document, at, directories, &crate::stock::Given::Stock)
}

// Readers need the typed document alone. Startup also checks cross-part and
// raw-path constraints here, preserving the order of its accumulated problems.
fn load_with(
    input: &[u8],
    directories: &config::Directories,
    check_start: bool,
    given: &crate::stock::Given,
) -> Result<(Shape, Option<Parsed>), Problems> {
    load_with_limits(input, directories, check_start, given, None)
}
fn load_with_limits(
    input: &[u8],
    directories: &config::Directories,
    check_start: bool,
    given: &crate::stock::Given,
    limits: Option<(&config::Limits, &crate::limits::Limits)>,
) -> Result<(Shape, Option<Parsed>), Problems> {
    let length = u32::try_from(input.len()).or(Err(problem(Path::root(), What::Jig(config::What::Bound))))?;
    let document =
        match config::document(input, &config::DocumentLimits { bytes: 1_048_576, tokens: length, depth: 32 }) {
            Ok(document) => document,
            Err(found) => return Err(problem(found.path, What::Jig(found.what))),
        };
    load_document_over(&document, directories, check_start, given, limits)
}
fn load_document_over(
    document: &skein_json::Document,
    directories: &config::Directories,
    check_start: bool,
    given: &crate::stock::Given,
    limits: Option<(&config::Limits, &crate::limits::Limits)>,
) -> Result<(Shape, Option<Parsed>), Problems> {
    load_document_limits(document, directories, check_start, given, limits, false)
}
#[expect(clippy::too_many_lines, reason = "one load pass accumulates all cross-part diagnostics")]
fn load_document_limits(
    document: &skein_json::Document,
    directories: &config::Directories,
    check_start: bool,
    given: &crate::stock::Given,
    limits: Option<(&config::Limits, &crate::limits::Limits)>,
    is_box: bool,
) -> Result<(Shape, Option<Parsed>), Problems> {
    let mut whole = match members::object(document, 0, "document") {
        Ok(object) => object,
        Err(what) => return Err(problem(Path::root(), What::Jig(what))),
    };
    let shape = nearest_document(document);
    if !is_box && let Some(found) = unserved(shape) {
        return Err(problem(found.path, found.what));
    }
    let mut problems = Problems::empty();
    let mut found = config::Problems::empty();
    let root = Path::root();
    // Keep the empty object's established missing-member diagnostics.
    let engine_at = if document.len() == 2 {
        whole.required(document, b"engine", &root, &mut found)
    } else {
        whole.member(document, b"engine")
    };
    let worker_at = whole.required(document, b"workers", &root, &mut found);
    let application_at = whole.required(document, b"application", &root, &mut found);
    if shape == Shape::WorkerAlone {
        finish_shape(document, whole, &root, &mut problems);
    } else {
        whole.finish(document, &root, &mut found);
    }
    problems.append(found, &root);
    let engine = match engine_at {
        Some(at) => match match limits {
            Some((base, _own)) => engine_over(document, at, directories, given, &mut base.clone()),
            None => engine_with(document, at, directories, given),
        } {
            Ok(mut engine) => {
                if check_start {
                    checks::figures(&engine, &mut problems);
                }
                check_fleet_grace(&engine, &mut problems);
                engine.limits.clients.watches_per_stream = temper_engine_domain::WATCHES_PER_STREAM;
                Some(engine)
            }
            Err(found) => {
                problems.append(found, &root.member(b"engine"));
                None
            }
        },
        None => None,
    };
    let ats = match worker_at {
        Some(at) => match read::list(document, at, document.len()) {
            Ok(ats) => ats,
            Err(what) => {
                problems.push(root.member(b"workers"), What::Jig(what));
                List::with_capacity(0)
            }
        },
        None => List::with_capacity(0),
    };
    let mut workers = List::with_capacity(ats.len());
    let mut worker_call_answers = List::with_capacity(ats.len());
    for (index, at) in ats.iter().enumerate() {
        if member(document, *at, b"memory_bytes").is_some() {
            problems.push(indexed(index).member(b"memory_bytes"), What::Jig(config::What::Fixed));
            continue;
        }
        if shape == Shape::EngineAlone || is_box {
            continue;
        }
        if check_start {
            checks::raw_worker(document, *at, &indexed(index), &mut problems);
        }
        match temper_service_core::derived::worker_document(
            document,
            *at,
            directories,
            temper_service_core::derived::STOCK,
        ) {
            Ok(worker) => {
                if worker.agent.is_none() {
                    problems.push(indexed(index).member(b"agent"), What::Jig(config::What::Missing));
                }
                if worker.limits.is_none() {
                    problems.push(indexed(index).member(b"limits"), What::Jig(config::What::Missing));
                }
                if worker.agent.is_none() || worker.limits.is_none() {
                    continue;
                }
                workers.push(worker).expect("bounded workers");
                worker_call_answers.push(CallAnswer::read(document, *at)).expect("bounded workers");
            }
            Err(found) => problems.append(found, &indexed(index)),
        }
    }
    if shape == Shape::WorkerAlone {
        if worker_at.is_some() && ats.len() != 1 {
            problems.push(root.member(b"workers"), What::WorkerAlone);
        }
        for (index, worker) in workers.iter().enumerate() {
            if !checks::loopback(&worker.engine) {
                problems.push(indexed(index).member(b"engine"), What::WorkerAlone);
            }
        }

        return if problems.is_empty() { Ok((shape, None)) } else { Err(problems) };
    }
    if check_start && let Some(engine) = &engine {
        match given.source() {
            crate::stock::Given::Running { .. } => unreachable!("unwrapped source"),
            crate::stock::Given::Stock => checks::stock(engine, &mut problems),
            crate::stock::Given::Own { .. } => {}
        }
    }
    let application = match &engine {
        Some(engine) => match application_at {
            Some(at) => match limits {
                Some((_base, own)) => {
                    application::parse_with_limits(document, at, engine, directories, own, &mut problems)
                }
                None => application::parse(document, at, engine, directories, &mut problems),
            },
            None => None,
        },
        None => None,
    };
    if !problems.is_empty() {
        return Err(problems);
    }
    let application = application.expect("required application checked");
    let workers = workers.into_boxed();
    let worker_call_answers = worker_call_answers.into_boxed();
    let engine_call_answer = match limits {
        Some(_) => CallAnswer::Explicit,
        None => CallAnswer::read(document, engine_at.expect("required engine checked")),
    };
    if !check_start {
        return Ok((
            shape,
            Some(Parsed {
                engine: engine.expect("required engine checked"),
                workers,
                application,
                engine_call_answer,
                worker_call_answers,
            }),
        ));
    }
    if shape == Shape::EngineAlone && !ats.is_empty() {
        problems.push(root.member(b"workers"), What::Half(EngineWhat::EngineAlone));
    }
    if !is_box {
        checks::standalone(
            engine.as_ref().expect("required engine checked"),
            &application.clients,
            &workers,
            &mut problems,
        );
    }
    checks::hub(engine.as_ref().expect("required engine checked"), &mut problems);
    checks::resumed_start(engine.as_ref().expect("required engine checked"), &mut problems);
    checks::provider(engine.as_ref().expect("required engine checked"), &mut problems);
    checks::credentials(
        engine.as_ref().expect("required engine checked"),
        application.limits.forge.forges,
        &mut problems,
    );
    checks::webhooks(&application, &mut problems);
    check_redirects(engine.as_ref().expect("required engine checked"), &application, &mut problems);
    checks::records(engine.as_ref().expect("required engine checked"), &application.limits, &mut problems);
    checks::limits(&application.limits, &application.limits.git_component, &mut problems);
    checks::names(
        checks::machine_remote(application.test_github.as_ref(), application.limits.forge.name_bytes),
        &application.limits,
        &mut problems,
    );
    if !problems.is_empty() {
        return Err(problems);
    }
    Ok((
        shape,
        Some(Parsed {
            engine: engine.expect("required engine checked"),
            workers,
            application,
            engine_call_answer,
            worker_call_answers,
        }),
    ))
}

fn all_files(parsed: &Parsed) -> Box<[config::File]> {
    let engine = config::files(&parsed.engine);
    let worker = match parsed.workers.first() {
        Some(worker) => config::worker_files(worker),
        None => Box::new([]),
    };
    let application = application::files(&parsed.application);
    let count = engine
        .len()
        .checked_add(worker.len())
        .expect("bounded files")
        .checked_add(application.len())
        .expect("bounded files");
    let mut files = List::with_capacity(u32::try_from(count).expect("bounded file count"));
    for (named, prefix) in [(engine, Path::root().member(b"engine")), (worker, indexed(0)), (application, Path::root())]
    {
        for mut file in named {
            let mut path = prefix.clone();
            for segment in &file.at.segments {
                path = path.child(segment.clone());
            }
            if prefix == Path::root().member(b"engine")
                && file.at.segments.as_slice().first() == Some(&Segment::Member(b"llm".as_slice().into()))
            {
                path = Path::root().member(b"providers.setting");
                for segment in file.at.segments.iter().skip(1) {
                    path = path.child(segment.clone());
                }
            }
            file.at = path;
            files.push(file).expect("capacity includes every named file");
        }
    }
    files.into_boxed()
}
/// Parse every member before the binary reads any named file.
pub fn named_with(
    document: &[u8],
    directories: &config::Directories,
    given: &crate::stock::Given,
) -> Result<Named, Problems> {
    named_over(document, directories, given, None)
}
/// Name a world's files with typed jig and temper limits in place of the stock.
pub fn named_with_limits(
    document: &[u8],
    directories: &config::Directories,
    given: &crate::stock::Given,
    jig: &config::Limits,
    own: &crate::limits::Limits,
) -> Result<Named, Problems> {
    named_over(document, directories, given, Some((jig, own)))
}
fn named_over(
    document: &[u8],
    directories: &config::Directories,
    given: &crate::stock::Given,
    limits: Option<(&config::Limits, &crate::limits::Limits)>,
) -> Result<Named, Problems> {
    let parsed = load_with_limits(document, directories, true, given, limits)?
        .1
        .ok_or(problem(Path::root().member(b"engine"), What::Standalone))?;
    let files = all_files(&parsed);
    Ok(Named {
        provider: parsed.engine.clients.provider.is_some(),
        test_github: parsed.application.test_github,
        files,
        asked_files: Box::new([]),
        redirects: redirects(&parsed.engine),
        clients: parsed.application.clients.listener,
        link: parsed.engine.clients.link,
        public: parsed.application.clients.public,
        sign_in: parsed.application.sign_in,
        push: parsed.application.push,
        bundle: parsed.application.clients.bundle,
        bundle_limits: parsed.application.limits.clients,
        webhooks: parsed.application.webhooks,
        forges: Box::new([]),
        identities: Box::new([]),
        overrides: parsed.application.overrides,
        deployment: parsed.engine.deployment.directory,
        llm: parsed.engine.llm,
        projects: parsed.engine.projects,
    })
}
pub fn named(document: &[u8], directories: &config::Directories) -> Result<Named, Problems> {
    named_with(document, directories, &crate::stock::Given::Stock)
}
fn check_files(parsed: &Parsed, files: &settings::Files) -> Result<(), Problems> {
    let mut problems = Problems::empty();
    for file in all_files(parsed) {
        match files.contents(&file.path) {
            Some(contents) if contents.len() <= usize::try_from(file.max).expect("file bound") => {}
            Some(_) => problems.push(file.at, What::Jig(config::What::Bound)),
            None => problems.push(file.at, What::Jig(config::What::Unreadable)),
        }
    }
    if problems.is_empty() { Ok(()) } else { Err(problems) }
}
/// The checked settings and runtime facts handed from startup to the engine's start.
#[derive(Debug)]
pub struct CheckedStart {
    pub warnings: Problems,
    pub not_set_up: List<u16>,
    pub engine: settings::Engine,
    pub io: skein_io::Limits,
    pub forges: skein_forge_connection::Settings,
}
/// Every check startup makes, without constructing a service.
/// # Errors
/// The problems startup would refuse with, in its order.
#[expect(clippy::too_many_arguments, reason = "the same inputs as startup, including its checked setup")]
pub fn check(
    document: &[u8],
    directories: &config::Directories,
    files: &settings::Files,
    agent: &settings::Agent,
    seeds: &settings::Seeds,
    _accounts: Option<&AccountsRuntime>,
    forges: List<crate::ForgeRuntime>,
    setup: Option<&temper_forge_setup::check::Checked>,
) -> Result<(), Problems> {
    checked_start(document, directories, files, Some(agent), seeds, forges, setup)?;
    Ok(())
}
/// Check the document and runtime facts into settings for the engine's start.
#[expect(
    clippy::too_many_arguments,
    reason = "one checked startup pass preserves diagnostic order beside resolved setup and runtime facts"
)]
pub fn checked_start_with(
    document: &[u8],
    directories: &config::Directories,
    files: &settings::Files,
    agent: Option<&settings::Agent>,
    seeds: &settings::Seeds,
    forges: List<crate::ForgeRuntime>,
    setup: Option<&temper_forge_setup::check::Checked>,
    given: &crate::stock::Given,
) -> Result<CheckedStart, Problems> {
    checked_start_over(document, directories, files, agent, seeds, forges, setup, given, None)
}
/// Check a start with a world's typed jig and temper limits instead of the stock.
#[expect(
    clippy::too_many_arguments,
    reason = "one checked startup pass preserves diagnostic order beside resolved setup and runtime facts"
)]
pub fn checked_start_with_limits(
    document: &[u8],
    directories: &config::Directories,
    files: &settings::Files,
    agent: Option<&settings::Agent>,
    seeds: &settings::Seeds,
    forges: List<crate::ForgeRuntime>,
    setup: Option<&temper_forge_setup::check::Checked>,
    given: &crate::stock::Given,
    jig: &config::Limits,
    own: &crate::limits::Limits,
) -> Result<CheckedStart, Problems> {
    checked_start_over(document, directories, files, agent, seeds, forges, setup, given, Some((jig, own)))
}
#[expect(
    clippy::too_many_arguments,
    reason = "one checked startup pass preserves diagnostic order beside resolved setup and runtime facts"
)]
fn checked_start_over(
    document: &[u8],
    directories: &config::Directories,
    files: &settings::Files,
    agent: Option<&settings::Agent>,
    seeds: &settings::Seeds,
    forges: List<crate::ForgeRuntime>,
    _setup: Option<&temper_forge_setup::check::Checked>,
    given: &crate::stock::Given,
    limits: Option<(&config::Limits, &crate::limits::Limits)>,
) -> Result<CheckedStart, Problems> {
    checked_start_limits(document, directories, files, agent, seeds, forges, given, limits, false, None)
}
/// Reuse the deployment envelope already laid out by the settings resolver.
#[expect(clippy::too_many_arguments, reason = "the resolved start retains the checked start's immutable facts")]
pub fn checked_start_with_resolved(
    document: &[u8],
    directories: &config::Directories,
    files: &settings::Files,
    agent: Option<&settings::Agent>,
    seeds: &settings::Seeds,
    forges: List<crate::ForgeRuntime>,
    _setup: Option<&temper_forge_setup::check::Checked>,
    given: &crate::stock::Given,
    resolved: &Resolved,
) -> Result<CheckedStart, Problems> {
    checked_start_limits(
        document,
        directories,
        files,
        agent,
        seeds,
        forges,
        given,
        Some((&resolved.jig, &resolved.temper)),
        false,
        Some(&resolved.store),
    )
}
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "the shared limit checker carries the immutable startup facts"
)]
fn checked_start_limits(
    document: &[u8],
    directories: &config::Directories,
    files: &settings::Files,
    agent: Option<&settings::Agent>,
    seeds: &settings::Seeds,
    forges: List<crate::ForgeRuntime>,
    given: &crate::stock::Given,
    limits: Option<(&config::Limits, &crate::limits::Limits)>,
    is_box: bool,
    envelope: Option<&jig_protocol_store::Limits>,
) -> Result<CheckedStart, Problems> {
    let length = u32::try_from(document.len()).or(Err(problem(Path::root(), What::Jig(config::What::Bound))))?;
    let document =
        match config::document(document, &config::DocumentLimits { bytes: 1_048_576, tokens: length, depth: 32 }) {
            Ok(document) => document,
            Err(found) => return Err(problem(found.path, What::Jig(found.what))),
        };
    let mut parsed = load_document_limits(&document, directories, true, given, limits, is_box)?
        .1
        .ok_or(problem(Path::root().member(b"engine"), What::Standalone))?;
    let agent = if is_box {
        Some(agent.ok_or(problem(indexed(0).member(b"agent"), What::Half(EngineWhat::Agent)))?)
    } else {
        match parsed.workers.first() {
            Some(_) => Some(agent.ok_or(problem(indexed(0).member(b"agent"), What::Half(EngineWhat::Agent)))?),
            None => None,
        }
    };
    let declaration = match agent {
        Some(agent) => Some(agent.clone()),
        None => None,
    };
    if let Some(agent) = &declaration {
        parsed.compose(agent)?;
    }
    check_files(&parsed, files)?;
    let mut problems = Problems::empty();
    let resolved = application::resolve(&parsed.application, files, &mut problems);
    if !problems.is_empty() {
        return Err(problems);
    }
    let resolved = resolved.expect("resolved files checked");
    let own = &parsed.application.limits;
    checkout::capacity(Some(&parsed.engine.limits), &parsed.workers, own, agent, &mut problems);
    checks::turns(Some(&parsed.engine.limits), &parsed.workers, own, declaration.as_ref(), &mut problems);
    let remote = u32::try_from(
        checks::longest_remote(parsed.application.test_github.as_ref(), own.forge.name_bytes).unwrap_or(u64::MAX),
    )
    .ok();
    let engine_bounds = temper_protocol_worker_wire::Bounds {
        repositories: own.checkout.repositories,
        name_bytes: own.forge.name_bytes,
        remote_bytes: remote.unwrap_or(u32::MAX).min(own.checkout.name_bytes),
        conflicts: own.checkout.conflicts,
        path_bytes: own.checkout.path_bytes,
        token_bytes: temper_protocol_worker_wire::v1::CEILINGS.token_token,
        entries: own.forges.installations,
        entry_token_bytes: own.forge_component.token_bytes,
        text_bytes: temper_protocol_worker_wire::v1::CEILINGS.identity_name,
        reds: own.forge.branch_reds,
        red_key_bytes: own.forge.red_key_bytes,
    };
    let worker_bounds = temper_protocol_worker_wire::Bounds {
        repositories: own.checkout.repositories,
        name_bytes: own.checkout.name_bytes,
        remote_bytes: own.checkout.name_bytes,
        reds: temper_protocol_worker_wire::v1::CEILINGS.reds_reds,
        red_key_bytes: temper_protocol_worker_wire::v1::CEILINGS.red_key,
        ..engine_bounds
    };
    checks::channel(
        Some(&engine_bounds),
        if agent.is_some() { Some(&worker_bounds) } else { None },
        parsed.application.test_github.as_ref(),
        own,
        &mut problems,
    );
    let host_part = settings::host_part(&parsed.engine, declaration.as_ref());
    if let Some(agent) = &declaration {
        checks::agent(&parsed.engine, agent, &mut problems);
    }
    checks::room(&parsed.engine, own.root.journal.run_bytes, host_part, &mut problems);
    if !problems.is_empty() {
        return Err(problems);
    }
    let mut core = core(&parsed.engine, seeds.deployment, seeds.seed);
    core.jobs = crate::limits::jobs(&parsed.engine.limits);
    let mut warnings = Problems::empty();
    if let Some(agent) = &declaration {
        warnings = checks::admission(&core, &parsed.engine, agent, &mut problems);
        checks::agent_answer(agent, &mut problems);
    }
    if !problems.is_empty() {
        return Err(problems);
    }
    let not_set_up = List::with_capacity(0);

    let store_limits = match envelope {
        Some(store) => *store,
        None => {
            let sources = match &declaration {
                Some(agent) => temper_service_core::derived::Sources::agent(agent),
                None => temper_service_core::derived::STOCK,
            };
            let typed = match limits {
                Some(_) => Some((&parsed.engine.limits, &parsed.application.limits)),
                None => None,
            };
            deployment_store(typed, sources)?.store
        }
    };
    let mut engine = settings::Engine {
        build: "",
        schemas: &[],
        landing_held: false,
        setups: Box::new([]),
        owned_forgejo: None,
        owned_runner: None,
        host_reply_bytes: match &declaration {
            Some(agent) => Some(agent.host_reply_text),
            None => None,
        },
        agent_charter_bytes: match &declaration {
            Some(agent) => Some(agent.charter_bytes),
            None => None,
        },
        host_part,
        test_github: parsed.application.test_github,
        directories: directories.clone(),
        jig: parsed.engine,
        clients: parsed.application.clients,
        sign_in: resolved.sign_in,
        push: resolved.push,
        webhooks: resolved.webhooks,
        files: settings::Files { entries: files.entries.clone() },
        demo: parsed.application.demo,
        welcome_without_box: false,
        program_environment: Box::new([]),
        kinds: Box::default(),
        period_span: crate::stock::PERIOD_SPAN,
        kinds_stock: Box::default(),
        limits: parsed.application.limits,
        store_limits: Some(store_limits),
    };
    let root = engine_limits_with_agent(&mut engine.jig.limits, &engine.limits, engine.agent_charter_bytes)?;
    if let Some(&connector) = core.connectors.first() {
        engine.kinds = crate::stock::kinds(&root, connector);
    }
    engine.kinds_stock = match given.source() {
        crate::stock::Given::Running { .. } => unreachable!("unwrapped source"),
        crate::stock::Given::Stock => crate::stock::forge(&root),
        crate::stock::Given::Own { forge, .. } => crate::stock::with_run_confinement(forge),
    };
    checks::root(core, &engine, seeds, &[], &root, &mut problems);
    if !problems.is_empty() {
        return Err(problems);
    }
    let mut turn = None;
    if let Some(agent) = &declaration {
        turn = Some(agent.turn_body);
    }
    let envelope = engine.store_limits.expect("checked deployment envelope");
    if let Err(why) = crate::store::admit(&root, &root.forge, &envelope, turn) {
        return Err(checks::store_refusal(why));
    }
    let io = checks::engine_io(&engine.jig.limits.io);
    let prepared_forges = prepare_forges(&engine, forges)?;
    Ok(CheckedStart { warnings, not_set_up, engine, io, forges: prepared_forges })
}
fn checked_start(
    document: &[u8],
    directories: &config::Directories,
    files: &settings::Files,
    agent: Option<&settings::Agent>,
    seeds: &settings::Seeds,
    forges: List<crate::ForgeRuntime>,
    setup: Option<&temper_forge_setup::check::Checked>,
) -> Result<CheckedStart, Problems> {
    checked_start_with(document, directories, files, agent, seeds, forges, setup, &crate::stock::Given::Stock)
}
pub fn prepare_forges(
    engine: &settings::Engine,
    forges: List<crate::ForgeRuntime>,
) -> Result<skein_forge_connection::Settings, Problems> {
    match crate::forge::prepare(engine, forges) {
        Ok(settings) => Ok(settings),
        Err(found) => Err(Problems::jig(found, &Path::root())),
    }
}
