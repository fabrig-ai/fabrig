//! Parse and check everything before constructing a running service (service.md, 3).
use crate::{Agent, Engine, Files, Limits, Seeds, Service, limits, system::System};
use alloc::boxed::Box;
use jig_domain_link::valid_program_endpoints;
use jig_protocol_config::{self as config, Path, Problems, Segment, What, read};
use jig_test_connector as connector;
use jig_test_domain as root;
use skein_json::Document;
use skein_lib::{List, bytes};

type ServerConfiguration = (skein_io::Addr, Option<Box<[u8]>>);

type Initial = Box<[(connector::Path, u64)]>;

const ACCOUNT_APPLICATION: &[u8] = b"jig-test";

#[derive(Clone, Debug)]
pub(super) struct Parsed {
    pub(super) engine: config::Engine,
    pub(super) limits: Limits,
    pub(super) first: connector::Config,
    pub(super) second: connector::Config,
    initial: [Initial; 2],
    credential: Box<[u8]>,
    accounts: bool,
    workers: bool,
    clients: bool,
    listener: skein_io::Addr,
    bundle: Option<Box<[u8]>>,
    worker_defaults: Box<[jig_domain_core::settings::WorkerSetting]>,
    jobs: Box<[jig_domain_link::JobBound]>,
}

fn problem(path: Path, what: What) -> Problems {
    let mut problems = Problems::empty();
    problems.push(path, what);
    problems
}
fn engine_path(path: &Path) -> Path {
    let mut complete = Path::root().member(b"engine");
    for segment in &path.segments {
        complete = complete.child(segment.clone());
    }
    complete
}

fn object(document: &Document, at: u32, path: &Path) -> Result<read::Object, Problems> {
    match read::Object::new(document, at) {
        Ok(value) => Ok(value),
        Err(what) => Err(problem(path.clone(), what)),
    }
}

fn text(document: &Document, at: u32, max: u32, path: &Path) -> Result<Box<[u8]>, Problems> {
    match read::text(document, at, max) {
        Ok(value) => Ok(value),
        Err(what) => Err(problem(path.clone(), what)),
    }
}
fn list(document: &Document, at: u32, max: u32, path: &Path) -> Result<List<u32>, Problems> {
    match read::list(document, at, max) {
        Ok(value) => Ok(value),
        Err(what) => Err(problem(path.clone(), what)),
    }
}
fn integer(document: &Document, at: u32, path: &Path) -> Result<u64, Problems> {
    match read::integer(document, at, u64::MAX) {
        Ok(value) => Ok(value),
        Err(what) => Err(problem(path.clone(), what)),
    }
}

fn components(
    document: &Document,
    whole: &mut read::Object,
    problems: &mut Problems,
) -> Result<(bool, bool, bool), Problems> {
    let mut accounts = false;
    let mut workers = false;
    let mut clients = false;
    if let Some(at) = whole.member(document, b"service") {
        let here = Path::root().member(b"service");
        let mut service = object(document, at, &here)?;
        if let Some(at) = service.member(document, b"components") {
            let items = list(document, at, document.len(), &here.member(b"components"))?;
            for (index, at) in items.iter().enumerate() {
                let here = indexed(&here.member(b"components"), index);
                let name = text(document, *at, 32, &here)?;
                let what = match name.as_ref() {
                    b"accounts" if !accounts => {
                        accounts = true;
                        continue;
                    }
                    b"workers" if !workers => {
                        workers = true;
                        continue;
                    }
                    b"clients" if !clients => {
                        clients = true;
                        continue;
                    }
                    b"accounts" | b"workers" | b"clients" => What::Duplicate,
                    _ => What::Unknown,
                };
                problems.push(here, what);
            }
        }
        service.finish(document, &here, problems);
    }
    Ok((accounts, workers, clients))
}

pub(super) fn parse(input: &[u8]) -> Result<Parsed, Problems> {
    let length = u32::try_from(input.len()).or(Err(problem(Path::root(), What::Bound)))?;
    let bounds = config::DocumentLimits { bytes: length, tokens: length, depth: 32 };
    let document = match config::document(input, &bounds) {
        Ok(value) => value,
        Err(found) => return Err(problem(found.path, found.what)),
    };
    parse_in(&document)
}

fn link_enabled(document: &Document, at: u32) -> bool {
    let Ok(mut engine) = read::Object::new(document, at) else { return false };
    let Some(at) = engine.member(document, b"clients") else { return false };
    let Ok(mut clients) = read::Object::new(document, at) else { return false };
    let Some(at) = clients.member(document, b"link") else { return false };
    read::boolean(document, at) == Ok(true)
}

fn approval_enabled(document: &Document, at: u32) -> bool {
    let Ok(mut engine) = read::Object::new(document, at) else { return false };
    let Some(at) = engine.member(document, b"clients") else { return false };
    let Ok(mut clients) = read::Object::new(document, at) else { return false };
    let Some(at) = clients.member(document, b"approval") else { return false };
    read::boolean(document, at) == Ok(true)
}

fn parse_in(document: &Document) -> Result<Parsed, Problems> {
    let length = document.text_len();
    let mut problems = Problems::empty();
    let path = Path::root();
    let mut whole = object(document, 0, &path)?;
    let at = whole.required(document, b"engine", &path, &mut problems);
    let application = whole.required(document, b"application", &path, &mut problems);
    if let Some(at) = whole.member(document, b"workers") {
        let items = list(document, at, document.len(), &path.member(b"workers"))?;
        drop(items);
    }
    let (accounts, workers, clients) = components(document, &mut whole, &mut problems)?;
    whole.finish(document, &path, &mut problems);
    if !problems.is_empty() {
        return Err(problems);
    }
    let at = at.expect("required engine checked");
    let application_path = Path::root().member(b"application");
    let mut application = object(document, application.expect("required application checked"), &application_path)?;
    let (listener, bundle) =
        server(document, &mut application, link_enabled(document, at), approval_enabled(document, at), &mut problems)?;
    let engine = match config::engine_over(
        document,
        at,
        &config::Directories::working(),
        config::Defaults::Document,
        &config::Fixed::NONE,
        &jig_protocol_config_fixtures::small(),
    ) {
        Ok(value) => value,
        Err(found) => {
            for found in &found.problems {
                problems.push(engine_path(&found.path), found.what);
            }
            problems.past = problems.past.saturating_add(found.past);
            return Err(problems);
        }
    };
    if engine.clients.provider.is_some() {
        return Err(problem(Path::root().member(b"engine").member(b"clients").member(b"provider"), What::Form));
    }
    let limits = limits::small(&engine.limits);
    let path = Path::root().member(b"application");
    let _workers = application.member(document, b"workers");
    let at = application.required(document, b"credential", &path, &mut problems);
    let credential = match at {
        Some(at) => text(document, at, length, &path.member(b"credential"))?,
        None => Box::default(),
    };
    let at = application.required(document, b"connectors", &path, &mut problems);
    let items = match at {
        Some(at) => list(document, at, 2, &path.member(b"connectors"))?,
        None => List::with_capacity(0),
    };
    if items.len() != 2 {
        problems.push(path.member(b"connectors"), What::Bound);
    }
    application.finish(document, &path, &mut problems);
    if !problems.is_empty() {
        return Err(problems);
    }
    let first = connector_config(document, *items.get(0).expect("two connectors"), 0, &limits.root.connector)?;
    let second = connector_config(document, *items.get(1).expect("two connectors"), 1, &limits.root.connector)?;
    Ok(Parsed {
        engine,
        limits,
        first: first.0,
        second: second.0,
        initial: [first.1, second.1],
        credential,
        accounts,
        workers,
        clients,
        listener,
        bundle,
        worker_defaults: Box::default(),
        jobs: Box::default(),
    })
}

/// The application's listener is loopback until a TLS server is available (service.md, 7).
fn server(
    document: &Document,
    application: &mut read::Object,
    link: bool,
    approval: bool,
    problems: &mut Problems,
) -> Result<ServerConfiguration, Problems> {
    let path = Path::root().member(b"application").member(b"server");
    let at = application.required(document, b"server", &Path::root().member(b"application"), problems);
    let Some(at) = at else { return Err(core::mem::replace(problems, Problems::empty())) };
    let mut fields = object(document, at, &path)?;
    let at = fields.required(document, b"listener", &path, problems);
    let address = match at {
        Some(at) => config::address::read(document, at, &path.member(b"listener"), problems),
        None => None,
    };
    let bundle = match fields.member(document, b"bundle") {
        Some(at) => Some(text(document, at, 4096, &path.member(b"bundle"))?),
        None => None,
    };
    fields.finish(document, &path, problems);
    let listener = match address {
        Some(config::Address::Addr(addr)) if loopback(&addr) => Some(addr),
        Some(config::Address::Addr(_) | config::Address::Host { .. }) => {
            problems.push(path.member(b"listener"), What::Plaintext);
            if link {
                problems.push(Path::root().member(b"engine").member(b"clients").member(b"link"), What::Plaintext);
            }
            if approval {
                problems.push(Path::root().member(b"engine").member(b"clients").member(b"approval"), What::Plaintext);
            }
            None
        }
        None => None,
    };
    match listener {
        Some(listener) if problems.is_empty() => Ok((listener, bundle)),
        Some(_) | None => Err(core::mem::replace(problems, Problems::empty())),
    }
}

fn loopback(addr: &skein_io::Addr) -> bool {
    match addr.socket() {
        Some(socket) => socket.ip().is_loopback(),
        None => false,
    }
}

fn indexed(path: &Path, index: usize) -> Path {
    path.child(Segment::Index(u32::try_from(index).expect("bounded list")))
}
fn resource(
    document: &Document,
    at: u32,
    path: &Path,
    limits: &connector::Limits,
) -> Result<connector::Path, Problems> {
    let items = list(document, at, limits.path_segments, path)?;
    let mut parts = List::with_capacity(limits.path_segments);
    for at in &items {
        parts.push(text(document, *at, limits.segment_bytes, path)?).expect("bounded path");
    }
    connector::Path::new(parts, limits.segment_bytes).ok_or(problem(path.clone(), What::Bound))
}

fn connector_config(
    document: &Document,
    at: u32,
    index: usize,
    limits: &connector::Limits,
) -> Result<(connector::Config, Initial), Problems> {
    let path = indexed(&Path::root().member(b"application").member(b"connectors"), index);
    let mut problems = Problems::empty();
    let mut fields = object(document, at, &path)?;
    let prefix = fields.required(document, b"prefix", &path, &mut problems);
    let resources = fields.required(document, b"resources", &path, &mut problems);
    fields.finish(document, &path, &mut problems);
    if !problems.is_empty() {
        return Err(problems);
    }
    let prefix = resource(document, prefix.expect("prefix checked"), &path.member(b"prefix"), limits)?;
    let items = list(document, resources.expect("resources checked"), limits.resources, &path.member(b"resources"))?;
    let mut resources = List::<connector::ResourceSpec>::with_capacity(limits.resources);
    let mut initial = List::with_capacity(limits.resources);
    for (index, at) in items.iter().enumerate() {
        let here = indexed(&path.member(b"resources"), index);
        let mut row = object(document, *at, &here)?;
        let name = row.required(document, b"path", &here, &mut problems);
        let state = row.required(document, b"state", &here, &mut problems);
        row.finish(document, &here, &mut problems);
        if !problems.is_empty() {
            return Err(problems);
        }
        let name = resource(document, name.expect("path checked"), &here.member(b"path"), limits)?;
        let state = integer(document, state.expect("state checked"), &here.member(b"state"))?;
        if !name.under(&prefix) {
            return Err(problem(here.member(b"path"), What::Refers));
        }
        for previous in &resources {
            if previous.path == name {
                return Err(problem(here.member(b"path"), What::Duplicate));
            }
        }
        initial.push((name.clone(), state)).expect("resource count checked");
        resources
            .push(connector::ResourceSpec {
                path: name,
                credential: Some(1),
                hold: connector::Hold::None,
                writable: true,
            })
            .expect("resource count checked");
    }
    let config = connector::Config {
        settings: None,
        deployment: [0; 16],
        prefix,
        resources: resources.into_boxed(),
        pools: Box::default(),
        topics: Box::default(),
        kinds: Box::new([connector::KindSpec {
            waits_for_dependencies: false,
            kind: 1,
            form: connector::Form::Set,
            recovery: connector::Recovery::Keyed,
            price: None,
        }]),
        requirements: Box::default(),
        procedures: Box::default(),
    };
    Ok((config, initial.into_boxed()))
}

fn engine_named(document: &[u8]) -> Result<List<Box<[u8]>>, Problems> {
    let parsed = parse(document)?;
    let files = config::files(&parsed.engine);
    let mut names =
        List::with_capacity(u32::try_from(files.len()).expect("file count").checked_add(1).expect("credential file"));
    for file in files {
        if !names.as_slice().contains(&file.path) {
            names.push(file.path).expect("file count");
        }
    }
    if !names.as_slice().contains(&parsed.credential) {
        names.push(parsed.credential).expect("credential file");
    }
    Ok(names)
}

fn check_files(parsed: &Parsed, files: &Files) -> Result<(), Problems> {
    let mut problems = Problems::empty();
    for file in config::files(&parsed.engine) {
        let mut found = None;
        for (name, contents) in &files.entries {
            if *name == file.path {
                found = Some(contents.expose());
            }
        }
        match found {
            Some(contents) if contents.len() <= skein_lib::length::usize_of(file.max) => {}
            Some(_) => problems.push(engine_path(&file.at), What::Bound),
            None => problems.push(engine_path(&file.at), What::Unreadable),
        }
    }
    let mut credential = false;
    for (name, _) in &files.entries {
        credential |= *name == parsed.credential;
    }
    if !credential {
        problems.push(Path::root().member(b"application").member(b"credential"), What::Unreadable);
    }
    if !problems.is_empty() {
        return Err(problems);
    }
    Ok(())
}

/// The application's credential table: generation 1 from its file, room for two generations of each number.
fn application(parsed: &Parsed, files: &Files) -> Result<skein_lib::Map<(u32, u64), skein_lib::Secret>, Problems> {
    let mut application = skein_lib::Map::with_capacity(
        parsed.limits.root.engine.accounts.credentials.checked_mul(2).expect("two application generations"),
    );
    let credential = files.contents(&parsed.credential).expect("credential file checked");
    if credential.len() > skein_lib::length::usize_of(parsed.limits.root.connector.value_bytes) {
        return Err(problem(Path::root().member(b"application").member(b"credential"), What::Bound));
    }
    application.insert((1, 1), config::secret(credential.into())).expect("one application credential");
    Ok(application)
}

pub(super) fn engine_startup(
    mut parsed: Parsed,
    files: &Files,
    worker_host: Option<crate::workers::PreparedHost>,
    seeds: &Seeds,
    runtime: Option<crate::AccountsRuntime>,
    own_workers: bool,
) -> Result<(Engine, skein_io::Limits), Problems> {
    parsed.workers |= own_workers;
    check_files(&parsed, files)?;
    let charter_room = crate::tools::charter_room(&parsed.engine);
    for (index, charter) in parsed.engine.charters.iter_mut().enumerate() {
        for (name, contents) in &files.entries {
            if *name == charter.policy.instructions {
                charter.policy.instructions = bytes::copy_of(contents.expose());
                break;
            }
        }
        for part in &mut charter.parts {
            for (name, contents) in &files.entries {
                if *name == part.instructions {
                    part.instructions = bytes::copy_of(contents.expose());
                    break;
                }
            }
        }
        let bytes = match (
            jig_domain_core::policy_owned_bytes(&charter.policy),
            jig_domain_core::parts_owned_bytes(&charter.parts),
        ) {
            (Some(policy), Some(parts)) => policy.checked_add(parts),
            (Some(_), None) | (None, Some(_) | None) => None,
        };
        let fits = match bytes {
            Some(bytes) => bytes <= u64::from(parsed.engine.limits.core.run_bytes),
            None => false,
        };
        if !fits {
            let at =
                Path::root().member(b"charters").child(Segment::Index(u32::try_from(index).expect("bounded charters")));
            return Err(problem(engine_path(&at), What::Bound));
        }
    }
    check_charter_room(&parsed.engine, &charter_room)?;
    let store_limits = configured_store_limits(&parsed)?;
    parsed.limits.store = *store_limits.limits();
    parsed.first.deployment = seeds.deployment;
    parsed.second.deployment = seeds.deployment;
    let accounts = if parsed.accounts {
        Some(crate::accounts::Accounts::new(
            ACCOUNT_APPLICATION.into(),
            &parsed.engine,
            &seeds.crypto,
            &seeds.installation,
            runtime,
            &store_limits.limits().secrets,
        )?)
    } else {
        None
    };
    let workers = if parsed.workers {
        Some(crate::workers::Workers::new(&parsed.engine, seeds.deployment, &parsed.limits.workers, worker_host)?)
    } else {
        None
    };
    let clients = clients_child(&parsed, seeds)?;
    let values = crate::values::Values {
        application: application(&parsed, files)?,
        accounts: jig_protocol_accounts::table::Table::new(
            parsed.limits.accounts.accounts,
            parsed.limits.accounts.client.document.token_bytes,
        ),
    };
    let mut core = config::core(&parsed.engine, seeds.deployment, seeds.seed);
    core.defaults.workers = parsed.worker_defaults;
    let root = root_config(core, parsed.first, parsed.second, parsed.jobs);
    let mut first_periods = List::with_capacity(parsed.limits.root.engine.authority.projects);
    for project in &root.core.seed_projects {
        first_periods.push((project.number, project.policy.policy.period_spend)).expect("seed project bound");
    }
    let connector = parsed.limits.root.connector;
    let mut systems =
        [System::new(connector.resources, connector.made), System::new(connector.resources, connector.made)];
    for (index, initial) in parsed.initial.into_iter().enumerate() {
        let system = systems.get_mut(index).expect("two systems");
        for (resource, state) in initial {
            system.seed(resource, state).expect("configuration checked resource count");
        }
    }
    let store = crate::store::Store::new(
        &parsed.limits.root,
        &store_limits,
        &root.core.settings.models,
        seeds.installation,
        seeds.seed,
    );
    let mut engine = Engine::new(
        root,
        &parsed.limits.root,
        systems,
        crate::engine::Children { accounts, workers, clients },
        values,
        store,
        charter_room,
    );
    // configuration.md, 5: the smallest source opens only an empty deployment.
    engine.first_periods = first_periods;
    Ok((engine, parsed.limits.io))
}

fn root_config(
    mut core: jig_domain_core::Config,
    first: connector::Config,
    second: connector::Config,
    jobs: Box<[jig_domain_link::JobBound]>,
) -> root::Config {
    core.jobs = jobs;
    root::Config { core, first, second, resource_kinds: [Box::new([]), Box::new([])] }
}

fn check_charter_room(engine: &config::Engine, room: &jig_protocol_charter::Room) -> Result<(), Problems> {
    const MEMBER: &[u8] = b"hub.charter_bytes";
    for (index, charter) in engine.charters.iter().enumerate() {
        if let Err(failure) = room.check(charter, &engine.llm.models) {
            let path = Path::root()
                .member(b"engine")
                .member(b"charters")
                .child(Segment::Index(u32::try_from(index).expect("configured charters")));
            let what = match failure.bound {
                Some(bound) => What::Capacity {
                    member: MEMBER,
                    configured: u32::try_from(failure.room).expect("configured channel byte bound"),
                    requires: MEMBER,
                    required: bound,
                },
                None => What::Bound,
            };
            return Err(problem(path, what));
        }
    }
    Ok(())
}

fn clients_child(parsed: &Parsed, seeds: &Seeds) -> Result<Option<crate::clients::Clients>, Problems> {
    Ok(if parsed.clients {
        Some(crate::clients::Clients::new(&parsed.engine, parsed.listener, seeds, &parsed.limits.server)?)
    } else {
        None
    })
}

#[derive(Clone, Debug)]
struct WorkerSpec {
    config: config::Worker,
    schema: Option<skein_channel::Schema>,
}
fn document(input: &[u8]) -> Result<Document, Problems> {
    let length = u32::try_from(input.len()).or(Err(problem(Path::root(), What::Bound)))?;
    match config::document(input, &config::DocumentLimits { bytes: length, tokens: length, depth: 32 }) {
        Ok(document) => Ok(document),
        Err(found) => Err(problem(found.path, found.what)),
    }
}

fn worker_specs(input: &[u8]) -> Result<(bool, List<WorkerSpec>), Problems> {
    worker_specs_in(&document(input)?)
}

fn worker_specs_in(document: &Document) -> Result<(bool, List<WorkerSpec>), Problems> {
    let path = Path::root();
    let mut whole = object(document, 0, &path)?;
    let engine_at = whole.member(document, b"engine");
    let engine = engine_at.is_some();
    let application = whole.member(document, b"application");
    let workers = match whole.member(document, b"workers") {
        Some(at) => list(document, at, document.len(), &path.member(b"workers"))?,
        None => List::with_capacity(0),
    };
    let listeners = match engine_at {
        Some(_) if !workers.is_empty() => parse_in(document)?.engine.hosts.listener,
        Some(_) | None => Box::default(),
    };
    let mut problems = Problems::empty();
    if !engine {
        let _service = components(document, &mut whole, &mut problems)?;
        whole.finish(document, &path, &mut problems);
    }
    let root_path = path.member(b"application").member(b"workers");
    let roots = match application {
        Some(at) => {
            let mut fields = object(document, at, &path.member(b"application"))?;
            let roots = match fields.member(document, b"workers") {
                Some(at) => list(document, at, workers.len(), &root_path)?,
                None => List::with_capacity(0),
            };
            if !engine {
                fields.finish(document, &path.member(b"application"), &mut problems);
            }
            roots
        }
        None => List::with_capacity(0),
    };
    if workers.len() != roots.len() {
        problems.push(root_path.clone(), What::Missing);
    }
    if !engine && workers.is_empty() {
        problems.push(path.member(b"engine"), What::Missing);
    }
    if !problems.is_empty() {
        return Err(problems);
    }
    let mut specs = List::with_capacity(workers.len());
    for (index, at) in workers.iter().enumerate() {
        let here = indexed(&path.member(b"workers"), index);
        let worker = match config::worker_over(
            document,
            *at,
            &config::Directories::working(),
            &jig_protocol_config::FixedWorker::NONE,
            &jig_protocol_config_fixtures::small(),
        ) {
            Ok(worker) => worker,
            Err(found) => {
                for found in &found.problems {
                    let mut complete = here.clone();
                    for segment in &found.path.segments {
                        complete = complete.child(segment.clone());
                    }
                    problems.push(complete, found.what);
                }
                return Err(problems);
            }
        };
        if worker.agent.is_none() {
            problems.push(here.member(b"agent"), What::Missing);
        }
        if worker.limits.is_none() {
            problems.push(here.member(b"limits"), What::Missing);
        }
        if !problems.is_empty() {
            return Err(problems);
        }
        if let config::Address::Addr(skein_io::Addr::InProcess(_)) = &worker.engine
            && !listeners.contains(&worker.engine)
        {
            return Err(problem(here.member(b"engine"), What::Refers));
        }
        let here = indexed(&root_path, index);
        let mut fields =
            object(document, *roots.get(u32::try_from(index).expect("worker index")).expect("root count"), &here)?;
        let at = fields.required(document, b"root", &here, &mut problems);
        fields.finish(document, &here, &mut problems);
        if !problems.is_empty() {
            return Err(problems);
        }
        text(document, at.expect("root checked"), 4096, &here.member(b"root"))?;
        specs.push(WorkerSpec { config: worker, schema: None }).expect("worker count");
    }
    Ok((engine, specs))
}

pub fn named(document: &[u8]) -> Result<List<Box<[u8]>>, Problems> {
    let (engine, specs) = worker_specs(document)?;
    let names = if engine { engine_named(document)? } else { List::with_capacity(0) };
    let capacity = names.len().checked_add(specs.len().checked_mul(2).expect("worker files")).expect("named files");
    let mut files = List::with_capacity(capacity);
    for name in names.into_boxed() {
        files.push(name).expect("named files");
    }
    for spec in specs.into_boxed() {
        for name in [spec.config.secret, spec.config.agent.expect("checked worker agent").configuration] {
            if !files.as_slice().contains(&name) {
                files.push(name).expect("named files");
            }
        }
    }
    Ok(files)
}

pub fn startup(
    document: &[u8],
    files: &Files,
    agent: Option<&Agent>,
    seeds: &Seeds,
    accounts: Option<crate::AccountsRuntime>,
    runtime: Option<crate::WorkerRuntime>,
) -> Result<Service, Problems> {
    parsed_startup(document)?.start(files, agent, seeds, accounts, runtime, Box::default())
}

/// Supply the application's default worker settings before the first store restore.
pub fn startup_with_workers(
    document: &[u8],
    files: &Files,
    agent: Option<&Agent>,
    seeds: &Seeds,
    accounts: Option<crate::AccountsRuntime>,
    runtime: Option<crate::WorkerRuntime>,
    workers: Box<[jig_domain_core::settings::WorkerSetting]>,
) -> Result<Service, Problems> {
    parsed_startup(document)?.start(files, agent, seeds, accounts, runtime, workers)
}

/// Immutable admitted documents and channel tables, with no files, seeds or runtime state.
/// Every startup copies these values and constructs fresh service components.
#[derive(Debug)]
pub struct Prepared {
    engine: Option<Parsed>,
    workers: List<WorkerSpec>,
    worker_host: Option<crate::workers::PreparedHost>,
}

fn parsed_startup(input: &[u8]) -> Result<Prepared, Problems> {
    let document = document(input)?;
    let (has_engine, workers) = worker_specs_in(&document)?;
    let engine = if has_engine { Some(parse_in(&document)?) } else { None };
    Ok(Prepared { engine, workers, worker_host: None })
}

/// Prepare immutable configuration and wire tables; file and runtime checks remain at startup.
pub fn prepare(document: &[u8]) -> Result<Prepared, Problems> {
    let mut prepared = parsed_startup(document)?;
    if let Some(parsed) = &prepared.engine
        && (parsed.workers || !prepared.workers.is_empty())
    {
        prepared.worker_host = Some(crate::workers::PreparedHost::new(&parsed.limits.workers)?);
    }
    for (index, spec) in prepared.workers.iter_mut().enumerate() {
        let path = Path::root()
            .member(b"workers")
            .child(Segment::Index(u32::try_from(index).expect("worker index")))
            .member(b"limits");
        let limits = limits::worker_link(&spec.config);
        let codec = jig_protocol_worker_wire::sizes::limits(&limits.sizes).ok_or(problem(path.clone(), What::Bound))?;
        spec.schema = Some(jig_protocol_worker_wire::schema(&codec).or(Err(problem(path, What::Bound)))?);
    }
    Ok(prepared)
}

impl Prepared {
    /// Program the first test connector's procedure to delegate one scripted job.
    #[must_use]
    pub fn with_scripted_job(mut self, spec: Box<[u8]>) -> Self {
        let parsed = self.engine.as_mut().expect("scripted job engine");
        let bound = jig_test_worker::SCRIPTED_JOB;
        parsed.jobs = Box::new([bound]);
        parsed.first.procedures = Box::new([connector::ProcedureSpec {
            number: 1,
            actions: Box::new([
                connector::ProcedureAction::Job { kind: bound.kind.0, spec, deadline: bound.deadline },
                connector::ProcedureAction::Finish { result: connector::ProcedureResult::Succeeded },
            ]),
            max_steps: 2,
            stall: bound.deadline,
        }]);
        self
    }

    #[expect(clippy::manual_map, reason = "step code matches optional fields without closures")]
    fn fresh(&self) -> Self {
        let worker_host = match &self.worker_host {
            Some(host) => Some(host.fresh()),
            None => None,
        };
        Self { engine: self.engine.clone(), workers: self.workers.clone(), worker_host }
    }

    pub fn startup(
        &self,
        files: &Files,
        agent: Option<&Agent>,
        seeds: &Seeds,
        accounts: Option<crate::AccountsRuntime>,
        runtime: Option<crate::WorkerRuntime>,
    ) -> Result<Service, Problems> {
        self.fresh().start(files, agent, seeds, accounts, runtime, Box::default())
    }

    /// Supply fresh default worker settings for this service instance.
    pub fn startup_with_workers(
        &self,
        files: &Files,
        agent: Option<&Agent>,
        seeds: &Seeds,
        accounts: Option<crate::AccountsRuntime>,
        runtime: Option<crate::WorkerRuntime>,
        workers: Box<[jig_domain_core::settings::WorkerSetting]>,
    ) -> Result<Service, Problems> {
        self.fresh().start(files, agent, seeds, accounts, runtime, workers)
    }

    fn start(
        self,
        files: &Files,
        agent: Option<&Agent>,
        seeds: &Seeds,
        accounts: Option<crate::AccountsRuntime>,
        runtime: Option<crate::WorkerRuntime>,
        worker_defaults: Box<[jig_domain_core::settings::WorkerSetting]>,
    ) -> Result<Service, Problems> {
        let specs = self.workers;
        let mut bundle = None;
        let engine = if let Some(mut parsed) = self.engine {
            parsed.worker_defaults = worker_defaults;
            bundle = parsed.bundle.take();
            Some(engine_startup(parsed, files, self.worker_host, seeds, accounts, !specs.is_empty())?)
        } else {
            None
        };
        let mut io = match &engine {
            Some((_, io)) => *io,
            None => {
                let mut io = specs.get(0).expect("engine or worker").config.limits.expect("checked worker limits").io;
                io.sockets = 0;
                io.names = 0;
                io
            }
        };
        let mut workers = List::with_capacity(specs.len());
        let mut queue = 1;
        for (index, spec) in specs.into_boxed().into_iter().enumerate() {
            let path = indexed(&Path::root().member(b"application").member(b"workers"), index).member(b"root");
            let index = u32::try_from(index).expect("worker index");
            let runtime = runtime.as_ref().ok_or(problem(path.clone(), What::Refers))?;
            let directory = *runtime.roots.get(index).ok_or(problem(path.clone(), What::Refers))?;
            for prior in 0..index {
                if runtime.roots.get(prior) == Some(&directory) {
                    return Err(problem(path.clone(), What::Duplicate));
                }
            }
            let agent = agent.ok_or(problem(
                Path::root().member(b"workers").child(Segment::Index(index)).member(b"agent"),
                What::Refers,
            ))?;
            if files.contents(&spec.config.agent.as_ref().expect("checked worker agent").configuration).is_none() {
                return Err(problem(
                    Path::root()
                        .member(b"workers")
                        .child(Segment::Index(index))
                        .member(b"agent")
                        .member(b"configuration"),
                    What::Unreadable,
                ));
            }
            if !valid_program_endpoints(&agent.bounds.program_endpoints) {
                return Err(problem(path.clone(), What::Bound));
            }
            io.sockets = io
                .sockets
                .checked_add(spec.config.limits.expect("checked worker limits").io.sockets)
                .ok_or(problem(path.clone(), What::Bound))?;
            io.names = io
                .names
                .checked_add(spec.config.limits.expect("checked worker limits").io.names)
                .ok_or(problem(path.clone(), What::Bound))?;
            io.intake = io.intake.max(spec.config.limits.expect("checked worker limits").io.intake);
            io.receive = io.receive.max(spec.config.limits.expect("checked worker limits").io.receive);
            io.output = io.output.max(spec.config.limits.expect("checked worker limits").io.output);
            io.sends = io.sends.max(spec.config.limits.expect("checked worker limits").io.sends);
            let worker = crate::Worker::new(spec.config, agent, files, directory, index, seeds.seed, spec.schema)?;
            queue = queue.max(crate::Worker::queue_room());
            workers.push(worker).expect("worker count");
        }
        queue = queue.max(crate::kernel_queue(&io));
        let mut service = match engine {
            Some((engine, _)) => Service::new(Some(engine), workers, io, queue),
            None => Service::new(None, workers, io, queue),
        };
        service.bundle_directory = bundle;
        Ok(service)
    }
}

#[cfg(test)]
pub(super) fn fixture_connectors(document: &[u8]) -> (config::Engine, [connector::Config; 2]) {
    let parsed = parse(document).expect("fixture configuration");
    (parsed.engine, [parsed.first, parsed.second])
}

/// The store reserves the same number of held values as the clients' carried table.
fn configured_store_limits(parsed: &Parsed) -> Result<jig_protocol_store::Checked, Problems> {
    let mut limits = parsed.limits.store;
    limits.held = parsed
        .limits
        .clients
        .exchanges
        .checked_mul(2)
        .ok_or(problem(Path::root().member(b"engine").member(b"limits"), What::Bound))?;
    crate::store::limits(&parsed.limits.root, &limits)
        .ok_or(problem(Path::root().member(b"engine").member(b"limits"), What::Bound))
}
