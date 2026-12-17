//! The document's shape and its checked startup (protocol/configuration/README.md, 2).
pub mod application;
pub use temper_service_core::startup::fixed_worker;
pub mod members;
pub use crate::limits::{engine_reference, reference};

use temper_worker_service::startup::worker;

pub use worker::WorkerPart;
#[cfg(test)]
#[path = "tests/startup_calls.rs"]
mod calls_tests;
#[cfg(test)]
#[path = "tests/figures.rs"]
mod figures_tests;

mod checkout {
    use super::{Problems, settings};
    use crate::limits;
    use jig_protocol_config as config;
    pub(super) fn capacity(
        engine: Option<&config::Limits>,
        workers: &[config::Worker],
        own: &limits::Limits,
        agent: Option<&settings::Agent>,
        problems: &mut Problems,
    ) {
        super::worker::checkout::capacity(engine, workers, &limits::worker(own), agent, problems);
    }
}
pub(crate) mod checks;
mod problems;
pub use temper_engine_service::startup::{EngineWhat, LimitInputs, Listener, RedirectPort, Resolved, resolve_limits};
#[cfg(test)]
#[path = "tests/push_configuration.rs"]
mod push_configuration;
#[cfg(test)]
#[path = "tests/welcome_policy.rs"]
mod welcome_policy;
use crate::{AccountsRuntime, Service, WorkerRuntime, settings};
use alloc::boxed::Box;
pub use application::sign_in::{Endpoints, SignIn, url as sign_in_url};
pub use application::{Forge, Identity, Transport, USER_BYTES, User};
pub use checks::redirect_ports;
use jig_protocol_config::{self as config, Path, Segment, read};
use skein_codec::schema::Schema;
use temper_engine_service::startup::{default_local_places, engine_limits, prepare_forges};
pub use temper_engine_service::startup::{engine, engine_over, engine_with, fixed, fleet_grace, worker_fleet_grace};

pub use problems::{Problem, Problems, What, lines};
use skein_lib::List;

use temper_service_core::agent::Declaration;
use temper_service_core::startup::{CallAnswer, nearest_document};
pub use temper_service_core::startup::{Shape, nearest};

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
/// A forge API token's bound, until the forge component supplies it.
pub const API_TOKEN_BYTES: u32 = 4096;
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

pub use worker::NamedWorker;

fn named_worker(directories: &config::Directories, own: &application::Worker) -> NamedWorker {
    NamedWorker {
        root: own.root.clone(),
        agent: directories.join(config::Directory::Data, b"agent.json").expect("bounded data path"),
        program: Box::default(),
        arguments: Box::default(),
    }
}

/// Compose just the box worker's agents' environment, without its engine figures
/// (temper/docs/design/protocol/configuration/figures.md, 6).
pub fn box_worker_environment(
    document: &[u8],
    directories: &config::Directories,
    given: &crate::stock::Given,
    own: &[worker::application::EnvironmentEntry],
) -> Result<Option<Box<[worker::application::EnvironmentEntry]>>, Problems> {
    let parsed = load_with_limits(document, directories, true, given, temper_service_core::derived::STOCK, None)?
        .1
        .ok_or(problem(Path::root().member(b"engine"), What::Standalone))?;
    match parsed.application.workers.first() {
        Some(configured) => Ok(Some(worker::application::agents_environment(Some(&configured.environment), own))),
        None => Ok(None),
    }
}

/// The box composes before opening its store (protocol/configuration/figures.md, 4).
pub fn box_worker(
    document: &[u8],
    directories: &config::Directories,
    given: &crate::stock::Given,
    agents: &temper_client_protocol_wire::v1::AgentFigures,
    places: Option<u32>,
    own: &[worker::application::EnvironmentEntry],
) -> Result<Option<WorkerPart>, Problems> {
    box_worker_over(document, directories, given, agents, places, own, None, None)
}

/// Compose a box's carriers from the same agent declaration its engine starts with
/// (protocol/configuration/derived.md, 2 and 4).
pub fn box_worker_with_agent(
    document: &[u8],
    directories: &config::Directories,
    given: &crate::stock::Given,
    agents: &temper_client_protocol_wire::v1::AgentFigures,
    places: Option<u32>,
    own: &[worker::application::EnvironmentEntry],
    agent: &Declaration,
) -> Result<Option<WorkerPart>, Problems> {
    box_worker_over(document, directories, given, agents, places, own, Some(agent), None)
}

/// Compose a world's or resolved start's local worker from the same engine figures.
#[expect(clippy::too_many_arguments, reason = "the box supplies its local places beside resolved engine figures")]
pub fn box_worker_with_limits(
    document: &[u8],
    directories: &config::Directories,
    given: &crate::stock::Given,
    agents: &temper_client_protocol_wire::v1::AgentFigures,
    places: Option<u32>,
    own: &[worker::application::EnvironmentEntry],
    agent: Option<&Declaration>,
    limits: (&config::Limits, &crate::limits::Limits),
) -> Result<Option<WorkerPart>, Problems> {
    box_worker_over(document, directories, given, agents, places, own, agent, Some(limits))
}
#[expect(clippy::too_many_arguments, reason = "the box supplies its local places beside resolved engine figures")]
fn box_worker_over(
    document: &[u8],
    directories: &config::Directories,
    given: &crate::stock::Given,
    agents: &temper_client_protocol_wire::v1::AgentFigures,
    places: Option<u32>,
    own: &[worker::application::EnvironmentEntry],
    agent: Option<&Declaration>,
    limits: Option<(&config::Limits, &crate::limits::Limits)>,
) -> Result<Option<WorkerPart>, Problems> {
    let sources = match agent {
        Some(agent) => temper_service_core::derived::Sources::agent(agent),
        None => temper_service_core::derived::Sources {
            payload: temper_engine_service::figures::tool_payload(agents),
            ..temper_service_core::derived::STOCK
        },
    };
    let mut parsed = load_with_limits(document, directories, true, given, sources, limits)?
        .1
        .ok_or(problem(Path::root().member(b"engine"), What::Standalone))?;
    if let Some(agent) = agent {
        parsed.compose(agent)?;
    }
    let Some(jig) = parsed.workers.into_iter().next() else { return Ok(None) };
    let mut configured = parsed.application.workers.into_iter().next().expect("one application worker checked");
    configured.environment = worker::application::agents_environment(Some(&configured.environment), own);
    let figures =
        temper_engine_service::figures::Composer::new(&parsed.engine, &parsed.application.limits).compose(agents);
    let mut figures = figures;
    figures.places = match places {
        Some(places) => places,
        None => default_local_places(parsed.engine.limits.core.fleet.slots),
    };
    let mut part =
        WorkerPart::in_process(jig, configured, directories, crate::limits::worker(&parsed.application.limits));
    match temper_worker_service::figures::apply(&mut part, figures) {
        Ok(_) => {}
        Err(found) => return Err(problems::from_worker(found)),
    }
    Ok(Some(part))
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
    pub worker: Option<NamedWorker>,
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
pub fn store_limits(
    document: &[u8],
    directories: &config::Directories,
    agent: Option<&Declaration>,
) -> Result<StoreLimits, Problems> {
    store_limits_over(document, directories, agent, None)
}
pub fn store_limits_with_limits(
    document: &[u8],
    directories: &config::Directories,
    agent: Option<&Declaration>,
    jig: &config::Limits,
    own: &crate::limits::Limits,
) -> Result<StoreLimits, Problems> {
    store_limits_over(document, directories, agent, Some((jig, own)))
}
fn store_limits_over(
    document: &[u8],
    directories: &config::Directories,
    agent: Option<&Declaration>,
    limits: Option<(&config::Limits, &crate::limits::Limits)>,
) -> Result<StoreLimits, Problems> {
    let sources = match agent {
        Some(agent) => temper_service_core::derived::Sources::agent(agent),
        None => temper_service_core::derived::STOCK,
    };
    let mut parsed = load_with_limits(document, directories, false, &crate::stock::Given::Stock, sources, limits)?
        .1
        .ok_or(problem(Path::root().member(b"engine"), What::Standalone))?;
    if !parsed.workers.is_empty() {
        let agent = agent.ok_or(problem(indexed(0).member(b"agent"), What::Half(EngineWhat::Agent)))?;
        parsed.compose(agent)?;
        let mut problems = Problems::empty();
        checks::agent_answer(agent, &mut problems);
        if !problems.is_empty() {
            return Err(problems);
        }
    }
    let sources = if parsed.workers.is_empty() { temper_service_core::derived::STOCK } else { sources };
    let typed = match limits {
        Some(_) => Some((&parsed.engine.limits, &parsed.application.limits)),
        None => None,
    };
    let store = temper_engine_service::startup::deployment_store(typed, sources)?;
    Ok(StoreLimits { store: store.store, forge: store.forge })
}

#[derive(Debug)]
struct Parsed {
    engine: config::Engine,
    workers: Box<[config::Worker]>,
    application: application::Members,
    engine_call_answer: CallAnswer,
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
        if !problems.is_empty() {
            return Err(problems);
        }
        for worker in &mut self.workers {
            worker.limits = Some(self.engine.limits);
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
#[cfg(test)]
fn parse_with(
    input: &[u8],
    directories: &config::Directories,
    given: &crate::stock::Given,
) -> Result<Parsed, Problems> {
    load_with(input, directories, true, given)?.1.ok_or(problem(Path::root().member(b"engine"), What::Standalone))
}

#[cfg(test)]
fn parse(input: &[u8], directories: &config::Directories) -> Result<Parsed, Problems> {
    parse_with(input, directories, &crate::stock::Given::Stock)
}

// Readers need the typed document alone. Startup also checks cross-part and
// raw-path constraints here, preserving the order of its accumulated problems.
fn load_with(
    input: &[u8],
    directories: &config::Directories,
    check_start: bool,
    given: &crate::stock::Given,
) -> Result<(Shape, Option<Parsed>), Problems> {
    load_with_sources(input, directories, check_start, given, temper_service_core::derived::STOCK)
}
fn load_with_sources(
    input: &[u8],
    directories: &config::Directories,
    check_start: bool,
    given: &crate::stock::Given,
    sources: temper_service_core::derived::Sources,
) -> Result<(Shape, Option<Parsed>), Problems> {
    load_with_limits(input, directories, check_start, given, sources, None)
}
fn load_with_limits(
    input: &[u8],
    directories: &config::Directories,
    check_start: bool,
    given: &crate::stock::Given,
    sources: temper_service_core::derived::Sources,
    limits: Option<(&config::Limits, &crate::limits::Limits)>,
) -> Result<(Shape, Option<Parsed>), Problems> {
    let length = u32::try_from(input.len()).or(Err(problem(Path::root(), What::Jig(config::What::Bound))))?;
    let document =
        match config::document(input, &config::DocumentLimits { bytes: 1_048_576, tokens: length, depth: 32 }) {
            Ok(document) => document,
            Err(found) => return Err(problem(found.path, What::Jig(found.what))),
        };
    // A remote engine takes the stock agent's sources, not an unused supplied agent
    // (protocol/configuration/derived.md, 1 and 2).
    let workers = match member(&document, 0, b"workers") {
        Some(at) => read::list(&document, at, u32::MAX).ok(),
        None => None,
    };
    let sources = match workers {
        Some(workers) => {
            if workers.is_empty() {
                temper_service_core::derived::STOCK
            } else {
                sources
            }
        }
        None => temper_service_core::derived::STOCK,
    };
    load_document_over(&document, directories, check_start, given, sources, limits)
}
#[cfg(test)]
fn load_document(
    document: &skein_json::Document,
    directories: &config::Directories,
    check_start: bool,
    given: &crate::stock::Given,
) -> Result<(Shape, Option<Parsed>), Problems> {
    load_document_over(document, directories, check_start, given, temper_service_core::derived::STOCK, None)
}
#[expect(clippy::too_many_lines, reason = "one load pass accumulates all cross-part diagnostics")]
fn load_document_over(
    document: &skein_json::Document,
    directories: &config::Directories,
    check_start: bool,
    given: &crate::stock::Given,
    sources: temper_service_core::derived::Sources,
    limits: Option<(&config::Limits, &crate::limits::Limits)>,
) -> Result<(Shape, Option<Parsed>), Problems> {
    let payload = match limits {
        Some((_base, own)) => own.tool_payload,
        None => crate::limits::stock().tool_payload,
    };
    let sources = sources.with_payload(payload);
    let mut whole = match members::object(document, 0, "document") {
        Ok(object) => object,
        Err(what) => return Err(problem(Path::root(), What::Jig(what))),
    };
    let shape = nearest_document(document);
    if shape == Shape::WorkerAlone && document.len() != 2 {
        return match worker::shape_document(document, directories) {
            Ok(shape) => Ok((shape, None)),
            Err(found) => Err(problems::from_worker(found)),
        };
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
    whole.finish(document, &root, &mut found);
    problems.append(found, &root);
    let mut stock_floor = None;
    let engine = match engine_at {
        Some(at) => {
            let parsed = match limits {
                Some((base, _own)) => match engine_over(document, at, directories, given, &mut base.clone()) {
                    Ok(engine) => Ok((engine, None)),
                    Err(found) => Err(found),
                },
                None if check_start => {
                    temper_engine_service::startup::engine_with_stock(document, at, directories, given, sources)
                }
                None => {
                    match temper_engine_service::startup::engine_with_sources(document, at, directories, given, sources)
                    {
                        Ok(engine) => Ok((engine, None)),
                        Err(found) => Err(found),
                    }
                }
            };
            match parsed {
                Ok((mut engine, floor)) => {
                    stock_floor = floor;
                    temper_engine_service::startup::check_fleet_grace(&engine, &mut problems);
                    if check_start {
                        checks::figures(&engine, &mut problems);
                    }
                    engine.limits.clients.watches_per_stream = temper_engine_domain::WATCHES_PER_STREAM;
                    Some(engine)
                }
                Err(found) => {
                    problems.append(found, &root.member(b"engine"));
                    None
                }
            }
        }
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
    for (index, at) in ats.iter().enumerate() {
        if member(document, *at, b"memory_bytes").is_some() {
            problems.push(indexed(index).member(b"memory_bytes"), What::Jig(config::What::Fixed));
            continue;
        }
        if shape == Shape::EngineAlone {
            continue;
        }
        let mut moved = false;
        for (name, words) in [(b"limits".as_slice(), worker::MOVED_LIMITS), (b"agent".as_slice(), worker::MOVED_AGENT)]
        {
            if member(document, *at, name).is_some() {
                problems.push(indexed(index).member(name), What::Jig(config::What::Because(words)));
                moved = true;
            }
        }
        if moved {
            continue;
        }
        let defaults = match &engine {
            Some(engine) => engine.limits,
            None => config::stock(),
        };
        match config::worker_over(document, *at, directories, &fixed_worker(), &defaults) {
            Ok(mut worker) => {
                if let Some(engine) = &engine {
                    worker.limits = Some(engine.limits);
                }
                worker.agent = Some(config::Agent {
                    program: Box::default(),
                    arguments: Box::default(),
                    configuration: directories.join(config::Directory::Data, b"agent.json").expect("bounded data path"),
                });
                workers.push(worker).expect("bounded workers");
            }
            Err(found) => problems.append(found, &indexed(index)),
        }
    }
    if let Some(floor) = stock_floor {
        checks::stock_floor(floor, &mut problems);
    }
    if limits.is_some()
        && check_start
        && let Some(engine) = &engine
    {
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
                None => application::parse_over(document, at, engine, directories, sources, &mut problems),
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
    let engine_call_answer = match limits {
        Some(_) => CallAnswer::Explicit,
        None => CallAnswer::read(document, engine_at.expect("required engine checked")),
    };
    if !check_start {
        return Ok((
            shape,
            Some(Parsed { engine: engine.expect("required engine checked"), workers, application, engine_call_answer }),
        ));
    }
    if shape == Shape::EngineAlone && !ats.is_empty() {
        problems.push(root.member(b"workers"), What::Half(EngineWhat::EngineAlone));
    }
    checks::standalone(
        engine.as_ref().expect("required engine checked"),
        &application.clients,
        &workers,
        &mut problems,
    );
    checks::hub(engine.as_ref().expect("required engine checked"), &mut problems);
    checks::resumed_start(engine.as_ref().expect("required engine checked"), &mut problems);
    checks::provider(engine.as_ref().expect("required engine checked"), &mut problems);
    checks::credentials(
        engine.as_ref().expect("required engine checked"),
        &workers,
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
        Some(Parsed { engine: engine.expect("required engine checked"), workers, application, engine_call_answer }),
    ))
}

#[cfg(test)]
fn load(
    input: &[u8],
    directories: &config::Directories,
    check_start: bool,
) -> Result<(Shape, Option<Parsed>), Problems> {
    load_with(input, directories, check_start, &crate::stock::Given::Stock)
}
fn all_files(parsed: &Parsed) -> Box<[config::File]> {
    let engine = config::files(&parsed.engine);
    let worker: Box<[config::File]> = match parsed.workers.first() {
        Some(worker) => {
            let configuration = Path::root().member(b"agent").member(b"configuration");
            let mut files = List::uncapped();
            for file in config::worker_files(worker) {
                if file.at != configuration {
                    files.push(file).expect("uncapped named files");
                }
            }
            files.into_boxed()
        }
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
/// Kernel credit from the checked document, without constructing either service
/// or opening its named files. Agent composition changes payload sizes, not credit.
pub fn operations_with(
    document: &[u8],
    directories: &config::Directories,
    given: &crate::stock::Given,
) -> Result<u32, Problems> {
    operations_over(document, directories, given, None, None)
}
/// Kernel credit with a world's typed startup figures, without opening named files.
pub fn operations_with_limits(
    document: &[u8],
    directories: &config::Directories,
    given: &crate::stock::Given,
    jig: &config::Limits,
    own: &crate::limits::Limits,
) -> Result<u32, Problems> {
    operations_over(document, directories, given, Some((jig, own)), None)
}
/// Kernel credit at the box's applied places, before the store opens.
pub fn operations_with_worker(
    document: &[u8],
    directories: &config::Directories,
    given: &crate::stock::Given,
    limits: Option<(&config::Limits, &crate::limits::Limits)>,
    part: Option<&WorkerPart>,
) -> Result<u32, Problems> {
    operations_over(document, directories, given, limits, part)
}
fn operations_over(
    document: &[u8],
    directories: &config::Directories,
    given: &crate::stock::Given,
    limits: Option<(&config::Limits, &crate::limits::Limits)>,
    part: Option<&WorkerPart>,
) -> Result<u32, Problems> {
    if shape_with(document, directories, given)? == Shape::WorkerAlone {
        let part = worker_part(document, directories, None, &[])?;
        let worker = crate::worker_settings::configured_operations(&part.limits.git_component, part.worker.jig.slots)
            .ok_or(operations_bound())?;
        return temper_service_core::process::Process::operations_for(
            &part.worker.jig.limits.as_ref().expect("worker limits").io,
            worker,
        )
        .ok_or(operations_bound());
    }
    let parsed = load_with_limits(document, directories, true, given, temper_service_core::derived::STOCK, limits)?
        .1
        .ok_or(problem(Path::root().member(b"engine"), What::Standalone))?;
    let worker_io = match part {
        Some(part) => Some(&part.worker.jig.limits.as_ref().expect("applied worker limits").io),
        None => match parsed.workers.first() {
            Some(worker) => Some(&worker.limits.as_ref().expect("worker limits").io),
            None => None,
        },
    };
    let io = checks::process_io(&parsed.engine.limits.io, worker_io).ok_or(operations_bound())?;
    let worker = match part {
        Some(part) => crate::worker_settings::configured_operations(&part.limits.git_component, part.worker.jig.slots)
            .ok_or(operations_bound())?,
        None => {
            if parsed.workers.is_empty() {
                0
            } else {
                crate::worker_settings::configured_operations(
                    &parsed.application.limits.git_component,
                    parsed.workers.first().expect("worker").slots,
                )
                .ok_or(operations_bound())?
            }
        }
    };
    crate::system::startup_operations(&io, worker).ok_or(operations_bound())
}

fn operations_bound() -> Problems {
    problem(Path::root().member(b"limits"), What::Jig(config::What::Bound))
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
    let parsed = load_with_limits(document, directories, true, given, temper_service_core::derived::STOCK, limits)?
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
        worker: match parsed.workers.first() {
            Some(_) => Some(named_worker(
                directories,
                parsed.application.workers.first().expect("one application worker checked"),
            )),
            None => None,
        },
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
#[derive(Debug)]
pub struct CheckedStart {
    warnings: Problems,
    not_set_up: List<u16>,
    pub(crate) engine: settings::Engine,
    pub(crate) worker: Option<(settings::Worker, crate::worker_settings::Prepared)>,
    pub(crate) worker_limits: crate::worker_settings::Limits,
    io: skein_io::Limits,
    forges: skein_forge_connection::Settings,
    figures: Option<jig_protocol_worker_wire::Figures>,
}
impl CheckedStart {
    /// The typed configuration, before a service is constructed.
    pub fn engine_mut(&mut self) -> &mut settings::Engine {
        &mut self.engine
    }
}
/// Check the box with its already composed worker figures.
#[expect(clippy::too_many_arguments, reason = "the box hands over its composed worker beside startup inputs")]
pub fn checked_start_with_worker(
    document: &[u8],
    directories: &config::Directories,
    files: &settings::Files,
    agent: Option<&settings::Agent>,
    seeds: &settings::Seeds,
    forges: List<crate::ForgeRuntime>,
    setup: Option<&temper_forge_setup::check::Checked>,
    given: &crate::stock::Given,
    git: Option<&[u8]>,
    part: Option<WorkerPart>,
) -> Result<CheckedStart, Problems> {
    checked_start_using(document, directories, files, agent, seeds, forges, setup, given, git, part)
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
    if shape(document, directories)? == Shape::WorkerAlone {
        let mut part = worker_part(document, directories, None, &[])?;
        if let Err(found) = worker::check_worker_part(&mut part, files, agent) {
            return Err(problems::from_worker(found));
        }
        return Ok(());
    }
    checked_start(document, directories, files, Some(agent), seeds, forges, setup)?;
    Ok(())
}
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
    git: Option<&[u8]>,
    schemas: &'static [Schema],
) -> Result<CheckedStart, Problems> {
    checked_start_over(
        document,
        directories,
        files,
        agent,
        seeds,
        forges,
        setup,
        given,
        git,
        None,
        None,
        None,
        None,
        schemas,
    )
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
    git: Option<&[u8]>,
    jig: &config::Limits,
    own: &crate::limits::Limits,
    schemas: &'static [Schema],
) -> Result<CheckedStart, Problems> {
    checked_start_over(
        document,
        directories,
        files,
        agent,
        seeds,
        forges,
        setup,
        given,
        git,
        Some((jig, own)),
        None,
        None,
        None,
        schemas,
    )
}
/// A settings-backed box checks its worker with the engine's resolved figures.
/// Typed-world entries retain their seam.
#[expect(
    clippy::too_many_arguments,
    reason = "settings-backed startup carries its non-setting facts beside the resolution"
)]
pub fn checked_start_with_resolved(
    document: &[u8],
    directories: &config::Directories,
    files: &settings::Files,
    agent: Option<&settings::Agent>,
    seeds: &settings::Seeds,
    forges: List<crate::ForgeRuntime>,
    setup: Option<&temper_forge_setup::check::Checked>,
    given: &crate::stock::Given,
    git: Option<&[u8]>,
    part: Option<WorkerPart>,
    resolved: &Resolved,
    schemas: &'static [Schema],
) -> Result<CheckedStart, Problems> {
    checked_start_over(
        document,
        directories,
        files,
        agent,
        seeds,
        forges,
        setup,
        given,
        git,
        Some((&resolved.jig, &resolved.temper)),
        Some(&resolved.temper),
        part,
        Some(&resolved.store),
        schemas,
    )
}
#[expect(clippy::too_many_arguments, reason = "the box supplies its applied worker beside the checked engine inputs")]
fn checked_start_using(
    document: &[u8],
    directories: &config::Directories,
    files: &settings::Files,
    agent: Option<&settings::Agent>,
    seeds: &settings::Seeds,
    forges: List<crate::ForgeRuntime>,
    setup: Option<&temper_forge_setup::check::Checked>,
    given: &crate::stock::Given,
    git: Option<&[u8]>,
    part: Option<WorkerPart>,
) -> Result<CheckedStart, Problems> {
    checked_start_over(
        document,
        directories,
        files,
        agent,
        seeds,
        forges,
        setup,
        given,
        git,
        None,
        None,
        part,
        None,
        &[],
    )
}
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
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
    git: Option<&[u8]>,
    limits: Option<(&config::Limits, &crate::limits::Limits)>,
    worker_limits: Option<&crate::limits::Limits>,
    part: Option<WorkerPart>,
    envelope: Option<&jig_protocol_store::Limits>,
    schemas: &'static [Schema],
) -> Result<CheckedStart, Problems> {
    let sources = match agent {
        Some(agent) => temper_service_core::derived::Sources::agent(&agent.declaration()),
        None => temper_service_core::derived::STOCK,
    };
    let mut parsed = load_with_limits(document, directories, true, given, sources, limits)?
        .1
        .ok_or(problem(Path::root().member(b"engine"), What::Standalone))?;
    if !parsed.workers.is_empty() {
        let mut found = temper_worker_service::startup::Problems::empty();
        let environment = match &part {
            Some(part) => part.environment.clone(),
            None => parsed.application.workers.first().expect("one application worker checked").environment.clone(),
        };
        let own = worker::application::fixed(directories, git, environment, &mut found);
        if !found.is_empty() {
            return Err(problems::from_worker(found));
        }
        parsed.application.workers = Box::new([own.expect("fixed paths checked")]);
    }
    let figures = match &part {
        Some(part) => part.figures.clone(),
        None => None,
    };
    let agent = match parsed.workers.first() {
        Some(_) => Some(agent.ok_or(problem(indexed(0).member(b"agent"), What::Half(EngineWhat::Agent)))?),
        None => None,
    };
    let declaration = match agent {
        Some(agent) => Some(agent.declaration()),
        None => None,
    };
    if let Some(agent) = &declaration {
        parsed.compose(agent)?;
    }
    let (applied_limits, cp) = match part {
        Some(part) => {
            parsed.workers = Box::new([part.worker.jig]);
            (Some(part.limits), part.worker.cp)
        }
        None => (None, None),
    };
    check_files(&parsed, files)?;
    let mut problems = Problems::empty();
    let resolved = application::resolve(&parsed.application, files, &mut problems);
    if !problems.is_empty() {
        return Err(problems);
    }
    let resolved = resolved.expect("resolved files checked");
    let own = &parsed.application.limits;
    let shared = match applied_limits {
        Some(limits) => limits,
        None => crate::limits::worker(worker_limits.unwrap_or(own)),
    };
    if applied_limits.is_some() || worker_limits.is_some() {
        checkout::capacity(Some(&parsed.engine.limits), &[], own, agent, &mut problems);
        worker::checkout::capacity(None, &parsed.workers, &shared, agent, &mut problems);
    } else {
        checkout::capacity(Some(&parsed.engine.limits), &parsed.workers, own, agent, &mut problems);
    }
    if let Some(worker) = parsed.workers.first() {
        checks::sockets(&parsed.engine, worker, &shared.git_component, &parsed.application, &mut problems);
    }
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
    let mut core = temper_engine_service::startup::core(&parsed.engine, seeds.deployment, seeds.seed);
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

    let worker =
        checked_worker(parsed.workers, parsed.application.workers, &parsed.engine, &shared, agent, cp, schemas)?;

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
            temper_engine_service::startup::deployment_store(typed, sources)?.store
        }
    };
    let mut engine = settings::Engine {
        build: "",
        schemas,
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
    let root = engine_limits(&mut engine.jig.limits, &engine.limits, engine.jig.memory)?;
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
        return Err(temper_engine_service::startup::checks::store_refusal(why));
    }
    let io = match &worker {
        Some((worker, _)) => checks::process_io(
            &engine.jig.limits.io,
            Some(&worker.jig.limits.as_ref().expect("checked worker limits").io),
        ),
        None => checks::process_io(&engine.jig.limits.io, None),
    }
    .ok_or(problem(Path::root().member(b"engine").member(b"limits").member(b"io"), What::Jig(config::What::Bound)))?;
    let prepared_forges = prepare_forges(&engine, forges)?;
    Ok(CheckedStart {
        warnings,
        not_set_up,
        engine,
        worker,
        worker_limits: shared,
        io,
        forges: prepared_forges,
        figures,
    })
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
    checked_start_with(
        document,
        directories,
        files,
        agent,
        seeds,
        forges,
        setup,
        &crate::stock::Given::Stock,
        None,
        &[],
    )
}
/// Check serve's configuration, building only the engine for an upgrade tool (protocol/binaries.md).
pub fn restoring_with(
    document: &[u8],
    directories: &config::Directories,
    files: &settings::Files,
    agent: Option<&settings::Agent>,
    seeds: &settings::Seeds,
    accounts: Option<AccountsRuntime>,
    given: &crate::stock::Given,
) -> Result<Service, Problems> {
    let CheckedStart { engine, io, forges, .. } =
        checked_start_with(document, directories, files, agent, seeds, List::with_capacity(0), None, given, None, &[])?;
    match Service::prepared(engine, seeds, accounts, forges, None, io, None, None, None) {
        Ok(service) => Ok(service),
        Err(found) => Err(Problems::jig(found, &Path::root())),
    }
}

/// Restore with a world's typed limits in place of the stock.
#[expect(
    clippy::too_many_arguments,
    reason = "the restoring entry carries the same world inputs and both typed limit sets"
)]
pub fn restoring_with_limits(
    document: &[u8],
    directories: &config::Directories,
    files: &settings::Files,
    agent: Option<&settings::Agent>,
    seeds: &settings::Seeds,
    accounts: Option<AccountsRuntime>,
    given: &crate::stock::Given,
    jig: &config::Limits,
    own: &crate::limits::Limits,
) -> Result<Service, Problems> {
    restoring_with_opening_limits(document, directories, files, agent, seeds, accounts, given, jig, own, None)
}

/// Restore with the source store's checked opening bounds, if they match the resolved bounds.
#[expect(clippy::too_many_arguments, reason = "the typed restore also carries its source store's opening bounds")]
pub fn restoring_with_opening_limits(
    document: &[u8],
    directories: &config::Directories,
    files: &settings::Files,
    agent: Option<&settings::Agent>,
    seeds: &settings::Seeds,
    accounts: Option<AccountsRuntime>,
    given: &crate::stock::Given,
    jig: &config::Limits,
    own: &crate::limits::Limits,
    opening: Option<&jig_protocol_store::Checked>,
) -> Result<Service, Problems> {
    let CheckedStart { engine, io, forges, .. } = checked_start_with_limits(
        document,
        directories,
        files,
        agent,
        seeds,
        List::with_capacity(0),
        None,
        given,
        None,
        jig,
        own,
        &[],
    )?;
    match Service::prepared(engine, seeds, accounts, forges, None, io, None, None, opening) {
        Ok(service) => Ok(service),
        Err(found) => Err(Problems::jig(found, &Path::root())),
    }
}

/// Check the standalone document for an upgrade, returning only the engine adapter.
#[expect(clippy::too_many_arguments, reason = "the upgrade entry carries its runtime facts beside the document")]
pub fn restoring_engine_with(
    document: &[u8],
    directories: &config::Directories,
    files: &settings::Files,
    agent: Option<&settings::Agent>,
    seeds: &settings::Seeds,
    accounts: Option<AccountsRuntime>,
    given: &crate::stock::Given,
    schemas: &'static [Schema],
) -> Result<temper_engine_service::Service, Problems> {
    let CheckedStart { engine, io, forges, .. } = checked_start_with(
        document,
        directories,
        files,
        agent,
        seeds,
        List::with_capacity(0),
        None,
        given,
        None,
        schemas,
    )?;
    temper_engine_service::startup::restoring_prepared(engine, seeds, accounts, forges, io)
}

/// Build the engine and worker together from the parsed document and read files.
#[expect(clippy::too_many_arguments, reason = "startup receives the same directories as named plus the runtime facts")]
pub fn startup_with(
    document: &[u8],
    directories: &config::Directories,
    files: &settings::Files,
    agent: &settings::Agent,
    seeds: &settings::Seeds,
    accounts: Option<AccountsRuntime>,
    runtime: WorkerRuntime,
    forges: List<crate::ForgeRuntime>,
    given: &crate::stock::Given,
) -> Result<Service, Problems> {
    with_setup_given(
        document,
        directories,
        files,
        Some(agent),
        seeds,
        accounts,
        Some(runtime),
        forges,
        None,
        None,
        None,
        given,
        Box::new([]),
    )
}
#[expect(clippy::too_many_arguments, reason = "the Stock entry retains the existing startup inputs")]
pub fn startup(
    document: &[u8],
    directories: &config::Directories,
    files: &settings::Files,
    agent: &settings::Agent,
    seeds: &settings::Seeds,
    accounts: Option<AccountsRuntime>,
    runtime: WorkerRuntime,
    forges: List<crate::ForgeRuntime>,
) -> Result<Service, Problems> {
    startup_with(document, directories, files, agent, seeds, accounts, runtime, forges, &crate::stock::Given::Stock)
}
/// Build the standalone service with the binary's checked, resolved forge setup.
#[expect(clippy::too_many_arguments, reason = "startup receives the checked setup beside the same runtime facts")]
pub fn with_setup_given(
    document: &[u8],
    directories: &config::Directories,
    files: &settings::Files,
    agent: Option<&settings::Agent>,
    seeds: &settings::Seeds,
    accounts: Option<AccountsRuntime>,
    runtime: Option<WorkerRuntime>,
    forges: List<crate::ForgeRuntime>,
    setup: Option<&temper_forge_setup::check::Checked>,
    box_line_bytes: Option<u32>,
    program_login: Option<Box<[u8]>>,
    given: &crate::stock::Given,
    program_environment: Box<[u8]>,
) -> Result<Service, Problems> {
    let checked = checked_start_with(document, directories, files, agent, seeds, forges, setup, given, None, &[])?;
    from_checked(checked, files, agent, seeds, accounts, runtime, box_line_bytes, program_login, program_environment)
}
/// Construct the box with its worker already composed from engine figures.
#[expect(clippy::too_many_arguments, reason = "startup accepts the composed worker beside its runtime facts")]
pub fn with_setup_worker_given(
    document: &[u8],
    directories: &config::Directories,
    files: &settings::Files,
    agent: Option<&settings::Agent>,
    seeds: &settings::Seeds,
    accounts: Option<AccountsRuntime>,
    runtime: Option<WorkerRuntime>,
    forges: List<crate::ForgeRuntime>,
    setup: Option<&temper_forge_setup::check::Checked>,
    box_line_bytes: Option<u32>,
    program_login: Option<Box<[u8]>>,
    given: &crate::stock::Given,
    program_environment: Box<[u8]>,
    part: Option<WorkerPart>,
) -> Result<Service, Problems> {
    let checked = checked_start_using(document, directories, files, agent, seeds, forges, setup, given, None, part)?;
    from_checked(checked, files, agent, seeds, accounts, runtime, box_line_bytes, program_login, program_environment)
}
/// Construct from typed startup configuration (protocol/configuration/moved.md, 2).
#[expect(clippy::too_many_arguments, reason = "the prepared start takes the same runtime facts as its document entry")]
pub fn from_checked(
    checked: CheckedStart,
    files: &settings::Files,
    agent: Option<&settings::Agent>,
    seeds: &settings::Seeds,
    accounts: Option<AccountsRuntime>,
    runtime: Option<WorkerRuntime>,
    box_line_bytes: Option<u32>,
    program_login: Option<Box<[u8]>>,
    program_environment: Box<[u8]>,
) -> Result<Service, Problems> {
    let CheckedStart { mut engine, worker, io, forges, not_set_up, warnings, worker_limits, figures } = checked;
    engine.program_environment = program_environment;

    let mut worker = match worker::build(worker, agent, &worker_limits, files, runtime, seeds.seed) {
        Ok(worker) => worker,
        Err(found) => return Err(problems::from_worker(found)),
    };
    if let (Some(worker), Some(figures)) = (&mut worker, figures) {
        worker.built_from(figures);
    }
    match Service::prepared(engine, seeds, accounts, forges, worker, io, box_line_bytes, program_login, None) {
        Ok(mut service) => {
            for warning in &warnings.problems {
                let mut found = Problems::empty();
                found.push(warning.path.clone(), warning.what);
                let line = lines(&found);
                service.notes().push(crate::Note::Engine(temper_engine_service::Note::StartupWarning {
                    line: line.strip_suffix(b"\n").expect("one warning line").into(),
                }));
            }
            for number in &not_set_up {
                service
                    .engine
                    .as_mut()
                    .expect("engine startup")
                    .setup_state(*number, temper_engine_domain_forge::Connection::NotSetUp);
            }
            Ok(service)
        }
        Err(found) => Err(Problems::jig(found, &Path::root())),
    }
}
#[expect(clippy::too_many_arguments, reason = "the Stock entry retains the existing startup inputs")]
pub fn with_setup(
    document: &[u8],
    directories: &config::Directories,
    files: &settings::Files,
    agent: Option<&settings::Agent>,
    seeds: &settings::Seeds,
    accounts: Option<AccountsRuntime>,
    runtime: Option<WorkerRuntime>,
    forges: List<crate::ForgeRuntime>,
    setup: Option<&temper_forge_setup::check::Checked>,
    box_line_bytes: Option<u32>,
) -> Result<Service, Problems> {
    with_setup_given(
        document,
        directories,
        files,
        agent,
        seeds,
        accounts,
        runtime,
        forges,
        setup,
        box_line_bytes,
        None,
        &crate::stock::Given::Stock,
        Box::new([]),
    )
}

fn checked_worker(
    workers: Box<[config::Worker]>,
    own: Box<[application::Worker]>,
    engine: &config::Engine,
    limits: &crate::worker_settings::Limits,
    agent: Option<&settings::Agent>,
    cp: Option<Box<[u8]>>,
    schemas: &[Schema],
) -> Result<Option<(settings::Worker, crate::worker_settings::Prepared)>, Problems> {
    let mut problems = Problems::empty();
    if let Some(agent) = agent {
        let worker = workers.into_iter().next().expect("one worker checked");
        let own = own.into_iter().next().expect("one application worker checked");
        let mut worker = settings::Worker { jig: worker, root: own.root, git: own.git, cp };
        worker.jig.limits.as_mut().expect("checked worker limits").hub.source_interval = worker.jig.check_interval;
        checks::worker(&crate::worker_settings::root_limits(&worker, agent, limits), &mut problems);
        checks::grants(engine, worker.jig.limits.as_ref().expect("checked worker limits"), agent, &mut problems);
        if !problems.is_empty() {
            return Err(problems);
        }
        let prepared = match crate::worker_settings::prepare(&worker, agent, limits, schemas) {
            Ok(prepared) => prepared.with_agents_environment(&own.environment),
            Err(found) => return Err(Problems::jig(found, &Path::root())),
        };
        Ok(Some((worker, prepared)))
    } else {
        Ok(None)
    }
}

pub fn worker_part(
    input: &[u8],
    directories: &config::Directories,
    git: Option<&[u8]>,
    own: &[worker::application::EnvironmentEntry],
) -> Result<WorkerPart, Problems> {
    match worker::worker_part(input, directories, git, own) {
        Ok(part) => Ok(part),
        Err(found) => Err(problems::from_worker(found)),
    }
}

pub fn worker_alone(
    part: WorkerPart,
    files: &settings::Files,
    agent: &settings::Agent,
    runtime: WorkerRuntime,
    seed: u64,
    schemas: &[Schema],
) -> Result<crate::worker_alone::Service, Problems> {
    match worker::worker_alone(part, files, agent, runtime, seed, schemas) {
        Ok(service) => Ok(service),
        Err(found) => Err(problems::from_worker(found)),
    }
}

impl Named {
    /// The checked engine member, without the local worker declaration.
    #[must_use]
    pub fn into_engine(self) -> temper_engine_service::startup::Named {
        temper_engine_service::startup::Named {
            provider: self.provider,
            test_github: self.test_github,
            files: self.files,
            asked_files: self.asked_files,
            redirects: self.redirects,
            deployment: self.deployment,
            llm: self.llm,
            projects: self.projects,
            forges: self.forges,
            identities: self.identities,
            clients: self.clients,
            link: self.link,
            public: self.public,
            sign_in: self.sign_in,
            push: self.push,
            bundle: self.bundle,
            bundle_limits: self.bundle_limits,
            webhooks: self.webhooks,
            overrides: self.overrides,
        }
    }
}
