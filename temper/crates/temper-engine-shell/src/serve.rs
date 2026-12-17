//! The engine's start for serve (temper/docs/design/protocol/binaries.md, 1 and 2 and temper/docs/design/protocol/components.md).
use crate::{path, prefixed, setup};
use jig_protocol_config::{self as config, read};
use skein_io::kernel::{Exit, Fd};
use skein_lib::{List, Secret};
use temper_engine_service::{
    self as service,
    settings::{FirstLink, Seeds},
};
use temper_service_shell::{close, jig_directories, read_files_with_asked};
use temper_shell::directories::{Directories, EnvironmentEntry, unread};
mod accounts_runtime;
pub mod bundle;
mod google_runtime;
pub mod printed;
const CONFIG_BYTES: u32 = 1_048_576;
/// Share the binary's parsed store texts across shell openings (protocol/floor.md, 3).
#[must_use]
pub fn prepared_schemas() -> &'static [skein_codec::schema::Schema] {
    static SCHEMAS: std::sync::OnceLock<Box<[skein_codec::schema::Schema]>> = std::sync::OnceLock::new();
    SCHEMAS.get_or_init(service::store::prepare_schemas)
}

/// Words needed by program-login on this deployment (temper/docs/design/client/forge/records.md).
#[must_use]
pub fn program_environment(
    directories: &Directories,
    environment: &[EnvironmentEntry],
    working: &[u8],
    word: &[u8],
) -> Box<[u8]> {
    // temper/docs/design/client/forge/records.md: the answer's byte bound.
    const BOUND: usize = 49_216;
    let defaults: Vec<_> = environment
        .iter()
        .filter(|(name, _)| ![b"TEMPER_CONFIG".as_slice(), b"TEMPER_DATA", b"TEMPER_CACHE"].contains(&name.as_ref()))
        .cloned()
        .collect();
    let defaults = temper_shell::directories::resolve(&[], &defaults, working).ok().map(|(defaults, _)| defaults);
    let home = skein_shell::HOME.value(environment);
    let mut words = Vec::new();
    for (name, path, default) in [
        (b"TEMPER_CONFIG=".as_slice(), &directories.config, defaults.as_ref().map(|dirs| &dirs.config)),
        (b"TEMPER_DATA=", &directories.data, defaults.as_ref().map(|dirs| &dirs.data)),
        (b"TEMPER_CACHE=", &directories.cache, defaults.as_ref().map(|dirs| &dirs.cache)),
    ] {
        if Some(path) != default {
            words.extend_from_slice(name);
            words.extend_from_slice(&printed::path_word(path, home));
            words.push(b' ');
        }
    }
    let word = if word.len() <= BOUND.saturating_sub(words.len()) { word } else { b"temper" };
    if !words.is_empty() || word != b"temper" {
        words.extend_from_slice(word);
    }
    words.into_boxed_slice()
}

fn member(document: &skein_json::Document, at: u32, key: &[u8]) -> u32 {
    read::Object::new(document, at).expect("named checked object").member(document, key).expect("named checked member")
}
pub fn trust(file: Option<&[u8]>) -> Result<skein_tls::Config, String> {
    let source = file
        .map_or(skein_shell::Trust::Machine { ssl_cert_file: None }, |file| skein_shell::Trust::Der(path(file).into()));
    let roots = skein_shell::read_trust_roots(
        &source,
        &skein_shell::RootBounds { bundle_bytes: CONFIG_BYTES, certificates: 1024, certificate_bytes: 65_536 },
    )
    .map_err(|why| match why {
        skein_shell::RootsRefusal::NoBundle => "no trust bundle".into(),
        skein_shell::RootsRefusal::Unread { path, why } => format!("{}: {}", path.display(), unread(why)),
        skein_shell::RootsRefusal::TooMany { bound } => format!("past {bound} trust roots"),
        skein_shell::RootsRefusal::TooLong { index, bound } => format!("trust root {index}: past {bound} bytes"),
    })?;
    let (trust, _) = skein_tls::Config::from_der(&roots.certificates, &[]).map_err(|why| match why {
        skein_tls::Refusal::Roots => "no supported trust roots",
        skein_tls::Refusal::Alpn => "protocol names refused",
        skein_tls::Refusal::Provider => "TLS provider refused",
    })?;
    Ok(trust)
}
fn server_name(bytes: &[u8]) -> Result<skein_tls::Name, String> {
    skein_tls::Name::new(std::str::from_utf8(bytes).map_err(|why| why.to_string())?)
        .ok_or_else(|| "invalid server name".into())
}
pub fn accounts(engine: &config::Engine) -> Result<service::AccountsRuntime, String> {
    use std::net::ToSocketAddrs;
    accounts_runtime::resolve(engine, |host, port| (host, port).to_socket_addrs().ok()?.next())
}

/// Hand GitHub's API and job-log family to the serving engine (temper/docs/design/protocol/forge/README.md, 2.6).
pub fn github_runtime(
    machine: Option<&temper_forge_setup::machine::GitHubMachine>,
    roots: &skein_tls::Config,
) -> Result<service::ForgeRuntime, String> {
    let default = config::Address::Host { name: Box::from(b"api.github.com".as_slice()), port: 443 };
    let api = machine.map_or(&default, |machine| &machine.api);
    let address = match api {
        config::Address::Host { .. } => service::forge::HELD_ADDRESS,
        config::Address::Addr(address) => address.socket().ok_or("requires a socket address")?,
    };
    let transport = if machine.is_none_or(|machine| machine.tls) {
        let name = match api {
            config::Address::Host { name, .. } => server_name(name)?,
            config::Address::Addr(address) => {
                server_name(address.socket().ok_or("requires a socket address")?.ip().to_string().as_bytes())?
            }
        };
        skein_forge_connection::settings::Transport::Tls { server_name: name, trust: roots.clone() }
    } else {
        skein_forge_connection::settings::Transport::Plaintext { name: None }
    };
    let log_family = machine.is_none().then_some(skein_forge::github::redirect::RESULTS);
    Ok(service::ForgeRuntime { number: 0, address, transport, log_origins: List::with_capacity(0), log_family })
}
pub(crate) mod limits;
pub(crate) use limits::held_failure;
pub(crate) use limits::limits_hold_with;
pub use limits::{Held, Opening, close_limits_store, limits_hold, open_limits, rehearse_limits};

pub fn prepare(
    binary: &str,
    environment: &[EnvironmentEntry],
    working: &[u8],
    directories: &Directories,
    bytes: &[u8],
    owned: &mut Vec<Fd>,
) -> Result<service::Service, String> {
    prepare_with_store(binary, environment, working, directories, bytes, owned).map(|(service, _)| service)
}
pub fn prepare_with_store(
    binary: &str,
    environment: &[EnvironmentEntry],
    working: &[u8],
    directories: &Directories,
    bytes: &[u8],
    owned: &mut Vec<Fd>,
) -> Result<(service::Service, Box<[u8]>), String> {
    prepare_given(
        binary,
        environment,
        working,
        directories,
        bytes,
        owned,
        &service::stock::Given::Stock,
        false,
        "",
        &[],
        None,
    )
}
#[expect(
    clippy::too_many_arguments,
    reason = "startup carries process facts and the in-process world's optional typed inputs through the same checked start"
)]
fn prepare_given(
    _binary: &str,
    environment: &[EnvironmentEntry],
    working: &[u8],
    directories: &Directories,
    bytes: &[u8],
    owned: &mut Vec<Fd>,
    given: &service::stock::Given,
    record: bool,
    build_name: &'static str,
    projects: &[config::Project],
    limits: Option<(&config::Limits, &service::limits::Limits)>,
) -> Result<(service::Service, Box<[u8]>), String> {
    let providers = temper_service_shell::providers::read(
        &path(&directories.data).join("providers.setting"),
        given.running(),
        &mut std::io::stderr(),
    );
    let given = given.with_providers(providers, Box::new([]));
    let given = &given;
    service::startup::shape_with(bytes, &jig_directories(directories), given)
        .map_err(|why| String::from_utf8_lossy(&service::startup::lines(&why)).into_owned())?;
    let setup::Deployment { mut named, checked, .. } = setup::check_with(bytes, &jig_directories(directories), given)?;
    if let Some((jig, own)) = limits {
        named = service::startup::named_with_limits(bytes, &jig_directories(directories), given, jig, own)
            .map_err(|why| String::from_utf8_lossy(&service::startup::lines(&why)).into_owned())?;
    }
    let engine = settings(bytes, directories, given);
    let Runtimes { roots, github } = runtimes(named.test_github.as_ref())?;
    let user = skein_shell::effective_user();
    let Inputs { files, google, bundle } = before_root(
        &mut named.files,
        &mut named.asked_files,
        named.sign_in.as_ref(),
        named.bundle.as_deref(),
        named.bundle_limits,
        user,
        record,
    )?;
    let accounts = accounts(&engine)?;
    let seeds = seeds(FirstLink::Drawn, None, None)?;
    let landing = landing_hold(path(&directories.data))?;
    let inputs = service::startup::LimitInputs::new(
        bytes,
        &jig_directories(directories),
        &files,
        None,
        &seeds,
        given,
        false,
        limits,
    );
    let models = config::core(&engine, seeds.deployment, seeds.seed).settings.models;
    let (mut store, state) =
        open_limits(inputs, &models, path(&directories.data), &named.deployment, user, build_name, owned)?;
    let start = service::startup::checked_start_with_resolved(
        bytes,
        &jig_directories(directories),
        &files,
        None,
        &seeds,
        List::with_capacity(0),
        Some(&checked),
        given,
        &state.in_force,
    );
    let mut start = match start {
        Ok(start) => start,
        Err(why) => {
            close_limits_store(&mut store)?;
            return Err(String::from_utf8_lossy(&service::startup::lines(&why)).into_owned());
        }
    };
    if !projects.is_empty() {
        start.engine.jig.owners = start
            .engine
            .jig
            .owners
            .iter()
            .flat_map(|owner| {
                projects.iter().map(|project| jig_domain_core::people::InitialOwner {
                    project: project.number,
                    identity: owner.identity.clone(),
                })
            })
            .collect();
        start.engine.jig.projects = projects.into();
    }
    start.engine.build = build_name;
    start.engine.schemas = prepared_schemas();
    start.engine.program_environment =
        program_environment(directories, environment, working, &printed::running_word(environment));
    let mut service =
        match service::startup::restoring_prepared(start.engine, &seeds, Some(accounts), start.forges, start.io) {
            Ok(service) => service,
            Err(why) => {
                close_limits_store(&mut store)?;
                return Err(String::from_utf8_lossy(&service::startup::lines(&why)).into_owned());
            }
        };
    service.engine_component().take_limit_store(store, state);
    if let Some(line) = landing {
        eprintln!("{line}");
        service.engine_component().hold_landings(true);
    }
    service.engine_component().build_name(build_name);
    service.configure_forge_runtime(github, roots);
    service.configure_google_endpoints(google);
    if let Some(bundle) = bundle {
        service.engine_component().adopt_bundle(bundle);
    }
    Ok((service, named.deployment))
}
/// The kernel operations an engine alone keeps in flight at most, without retaining its descriptors.
pub fn operations_in(
    binary: &str,
    environment: &[EnvironmentEntry],
    working: &[u8],
    directories: &Directories,
    config: &[u8],
) -> Result<u32, String> {
    operations_in_with(binary, environment, working, directories, config, &service::stock::Given::Stock)
}
pub fn prepare_in(
    binary: &str,
    environment: &[EnvironmentEntry],
    working: &[u8],
    directories: &Directories,
) -> Result<service::Service, String> {
    let read = temper_service_shell::configuration::read(directories, temper_config_shell::Shape::EngineAlone)
        .map_err(|why| prefixed(&format!("{binary} serve"), &why))?;
    let bytes = &read.document;
    let mut owned = Vec::new();
    let result = prepare(binary, environment, working, directories, bytes, &mut owned);
    if result.is_err() {
        close(owned);
    }
    result.map_err(|why| prefixed(&format!("{binary} serve"), &read.problems(&why)))
}
/// Prepare an in-process world's service with the supplied defaults.
pub fn prepare_in_with(
    binary: &str,
    environment: &[EnvironmentEntry],
    working: &[u8],
    directories: &Directories,
    given: &service::stock::Given,
) -> Result<service::Service, String> {
    prepare_in_with_read(binary, environment, working, directories, given, temper_service_shell::configuration::read)
}

pub(crate) fn prepare_in_with_read(
    binary: &str,
    environment: &[EnvironmentEntry],
    working: &[u8],
    directories: &Directories,
    given: &service::stock::Given,
    read: impl FnOnce(&Directories, temper_config_shell::Shape) -> Result<temper_service_shell::configuration::Read, String>,
) -> Result<service::Service, String> {
    let read = read(directories, temper_config_shell::Shape::EngineAlone)
        .map_err(|why| prefixed(&format!("{binary} serve"), &why))?;
    let bytes = &read.document;
    let mut owned = Vec::new();
    let result =
        prepare_given(binary, environment, working, directories, bytes, &mut owned, given, false, "", &[], None)
            .map(|(service, _)| service);
    if result.is_err() {
        close(owned);
    }
    result.map_err(|why| prefixed(&format!("{binary} serve"), &read.problems(&why)))
}
/// Prepare an in-process world's engine with typed seeds and limits beside its file.
pub fn prepare_in_with_inputs_and_limits(
    binary: &str,
    environment: &[EnvironmentEntry],
    working: &[u8],
    directories: &Directories,
    given: &service::stock::Given,
    projects: &[config::Project],
    limits: Option<(&config::Limits, &service::limits::Limits)>,
) -> Result<service::Service, String> {
    prepare_owned_in_with_inputs_and_limits(binary, environment, working, directories, given, projects, limits)
        .map(|(service, _)| service)
}

/// Prepare a hosted service and name the descriptors opened by its shell.
pub fn prepare_owned_in_with_inputs_and_limits(
    binary: &str,
    environment: &[EnvironmentEntry],
    working: &[u8],
    directories: &Directories,
    given: &service::stock::Given,
    projects: &[config::Project],
    limits: Option<(&config::Limits, &service::limits::Limits)>,
) -> Result<(service::Service, Vec<Fd>), String> {
    let read = temper_service_shell::configuration::read(directories, temper_config_shell::Shape::EngineAlone)
        .map_err(|why| prefixed(&format!("{binary} serve"), &why))?;
    let mut owned = Vec::new();
    let result = prepare_given(
        binary,
        environment,
        working,
        directories,
        &read.document,
        &mut owned,
        given,
        false,
        "",
        projects,
        limits,
    )
    .map(|(service, _)| service);
    match result {
        Ok(service) => Ok((service, owned)),
        Err(why) => {
            close(owned);
            Err(prefixed(&format!("{binary} serve"), &read.problems(&why)))
        }
    }
}

/// The same for an in-process world's service, with the supplied defaults.
pub fn operations_in_with(
    binary: &str,
    environment: &[EnvironmentEntry],
    working: &[u8],
    directories: &Directories,
    config: &[u8],
    given: &service::stock::Given,
) -> Result<u32, String> {
    directories.open(skein_shell::effective_user())?;
    let mut owned = Vec::new();
    let result =
        prepare_given(binary, environment, working, directories, config, &mut owned, given, false, "", &[], None)
            .and_then(|(mut service, _)| {
                let operations = service.operations();
                close_limits_store(service.engine_component().store())?;
                Ok(operations)
            });
    close(owned);
    result.map_err(|why| prefixed(&format!("{binary} serve"), &why))
}
pub fn run(
    binary: &str,
    environment: &[EnvironmentEntry],
    working: &[u8],
    directories: &Directories,
    record: bool,
    build_name: &'static str,
) -> Result<Exit, String> {
    temper_service_shell::run(
        binary,
        directories,
        temper_config_shell::Shape::EngineAlone,
        environment,
        crate::served::SERVED,
        &skein_shell::Clock::new(),
        |_| Ok(()),
        |read, _programs, owned, ()| {
            let bytes = &read.document;
            prepare_given(
                binary,
                environment,
                working,
                directories,
                bytes,
                owned,
                &service::stock::Given::Stock,
                record,
                build_name,
                &[],
                None,
            )
            .map(|(service, store)| temper_service_shell::Prepared { service, store, adoption: () })
        },
        |_, _, ()| Ok(()),
    )
}

/// The engine settings after the setup check has named the document.
#[must_use]
pub fn settings(bytes: &[u8], directories: &Directories, given: &service::stock::Given) -> config::Engine {
    let document =
        config::document(bytes, &config::DocumentLimits { bytes: CONFIG_BYTES, tokens: CONFIG_BYTES, depth: 32 })
            .expect("named checked document");
    temper_engine_service::startup::engine_with(
        &document,
        member(&document, 0, b"engine"),
        &jig_directories(directories),
        given,
    )
    .expect("named checked engine")
}
/// Forge runtimes checked before any agent preflight.
pub struct Runtimes {
    pub roots: skein_tls::Config,
    pub github: service::ForgeRuntime,
}
pub fn runtimes(test_github: Option<&temper_forge_setup::machine::GitHubMachine>) -> Result<Runtimes, String> {
    let roots = trust(None)?;
    let github = github_runtime(test_github, &roots)?;
    Ok(Runtimes { roots, github })
}
/// Engine inputs checked after agent preflight and before the worker root.
pub struct Inputs {
    pub files: service::settings::Files,
    pub google: service::clients::fetch::Runtime,
    pub bundle: Option<service::clients::bundle::Bundle>,
}
pub fn before_root(
    required: &mut Box<[config::File]>,
    asked: &mut Box<[config::File]>,
    sign_in: Option<&service::startup::SignIn>,
    configured_bundle: Option<&[u8]>,
    bundle_limits: service::limits::Clients,
    user: u32,
    record: bool,
) -> Result<Inputs, String> {
    before_root_using(
        required,
        asked,
        sign_in,
        configured_bundle,
        bundle_limits,
        record,
        |required, asked| read_files_with_asked(required, asked, user),
        bundle::read,
    )
}

/// Prepare the same inputs with supplied file and configured bundle readers.
#[expect(clippy::too_many_arguments, reason = "the startup facts are supplied beside their two readers")]
pub fn before_root_using(
    required: &mut Box<[config::File]>,
    asked: &mut Box<[config::File]>,
    sign_in: Option<&service::startup::SignIn>,
    configured_bundle: Option<&[u8]>,
    bundle_limits: service::limits::Clients,
    record: bool,
    read_files: impl FnOnce(Box<[config::File]>, Box<[config::File]>) -> Result<service::settings::Files, String>,
    read_bundle: impl FnOnce(&[u8], service::limits::Clients) -> Result<service::clients::bundle::Bundle, String>,
) -> Result<Inputs, String> {
    let files = read_files(core::mem::take(required), core::mem::take(asked))?;
    let google = google_runtime::resolve(sign_in)?;
    let bundle = bundle::prepare(configured_bundle, bundle_limits, sign_in.is_some(), record, read_bundle)?;
    Ok(Inputs { files, google, bundle })
}
pub fn seeds(
    first_link: FirstLink,
    link_secret: Option<Secret>,
    local_secret: Option<Secret>,
) -> Result<Seeds, String> {
    seeds_with(first_link, link_secret, local_secret, skein_shell::seed, skein_shell::crypto_seed)
}
fn seeds_with(
    first_link: FirstLink,
    link_secret: Option<Secret>,
    local_secret: Option<Secret>,
    draw: impl FnOnce() -> Result<u64, i32>,
    mut draw_crypto: impl FnMut() -> Result<Secret, i32>,
) -> Result<Seeds, String> {
    let seed = draw().map_err(|errno| format!("random seed: errno {errno}"))?;
    let crypto = draw_crypto().map_err(|errno| format!("cryptographic seed: errno {errno}"))?;
    let drawn = draw_crypto().map_err(|errno| format!("deployment id: errno {errno}"))?;
    let mut deployment = [0_u8; 16];
    deployment.copy_from_slice(drawn.expose().get(..16).expect("32-byte seed"));
    // Drawn at every start; the service keeps it at the first and restores
    // the kept one at every later start (jig's configuration.md 7).
    let drawn = draw_crypto().map_err(|errno| format!("installation id: errno {errno}"))?;
    let mut installation = [0_u8; 16];
    installation.copy_from_slice(drawn.expose().get(..16).expect("32-byte seed"));
    Ok(Seeds { deployment, installation, seed, crypto, first_link, link_secret, local_secret })
}
/// Adopt the engine's store and page after the caller has configured its service.
pub fn adopt(
    service: &mut service::Engine,
    deployment: &[u8],
    bundle: Option<service::clients::bundle::Bundle>,
    user: u32,
    owned: &mut Vec<Fd>,
) -> Result<(), String> {
    let root = skein_shell::make_root(path(deployment), 0o700)
        .map_err(|errno| format!("engine.deployment.directory: errno {errno}"))?;
    owned.push(root);
    service.adopt_store(root, user).map_err(|_| "store refused its deployment root")?;
    if let Some(bundle) = bundle {
        service.adopt_bundle(bundle);
    }
    Ok(())
}

#[cfg(test)]
#[path = "serve/tests/program_environment.rs"]
mod program_environment;

#[cfg(test)]
mod tests;

/// Check presence alone, never content; the result belongs to the whole run
/// (temper/docs/design/domain/landing-settings.md, 1.3).
pub fn landing_hold(data: &std::path::Path) -> Result<Option<String>, String> {
    let path = data.join("landing-held");
    match std::fs::symlink_metadata(&path) {
        Ok(_) => Ok(Some(format!("landing held: {}; remove it and restart to land", path.display()))),
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(why) => Err(format!("{}: {why}", path.display())),
    }
}

#[cfg(test)]
mod landing_hold_tests {
    #[test]
    fn landing_held_is_presence_only_and_names_its_path() {
        let scratch = skein_scratch::Scratch::new("landing-held");
        assert_eq!(super::landing_hold(scratch.path()).expect("absent hold"), None);
        let path = scratch.path().join("landing-held");
        for content in [b"".as_slice(), b"any content\n"] {
            std::fs::write(&path, content).expect("hold file");
            assert_eq!(
                super::landing_hold(scratch.path()).expect("present hold"),
                Some(format!("landing held: {}; remove it and restart to land", path.display()))
            );
        }
        std::fs::remove_file(&path).expect("release for the next start");
        assert_eq!(super::landing_hold(scratch.path()).expect("removed hold"), None);
    }
}
