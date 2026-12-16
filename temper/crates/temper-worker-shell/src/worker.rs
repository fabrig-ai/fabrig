//! A worker's start: a worker alone's whole, and what a standalone start's worker takes (protocol/binaries.md, 5, and protocol/cluster.md, 1).
mod reach;
use crate::{agent, path};
use skein_codec::schema::{self, Schema};
use skein_io::kernel::{Fd, Stat};
use std::{
    fs,
    io::Write,
    os::unix::{
        ffi::OsStrExt,
        fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt},
    },
    path::Path,
    sync::OnceLock,
};
use temper_service_shell::jig_directories;
use temper_shell::directories::{Directories, EnvironmentEntry, private_root_with};
use temper_worker_service as service;

// The figures opening and the ensuing worker speak these same texts (protocol/wires.md, 4).
fn prepared_schemas() -> &'static [Schema] {
    static SCHEMAS: OnceLock<Box<[Schema]>> = OnceLock::new();
    SCHEMAS.get_or_init(|| {
        let [worker, pieces, charter, transcript] = jig_protocol_worker_wire::TEXTS;
        schema::prepare(&[worker, pieces, charter, transcript, temper_protocol_worker_wire::wire::TEXT])
    })
}

/// Prepare a worker's own directories and program sources, with no deployment.
pub fn alone(
    directories: &Directories,
    bytes: &[u8],
    owned: &mut Vec<skein_io::kernel::Fd>,
    environment: &[EnvironmentEntry],
) -> Result<service::worker_alone::Service, String> {
    alone_with_programs(directories, bytes, owned, environment, &temper_config_shell::Programs::default())
}

/// A TOML start supplies its checked program paths beside the document.
pub(crate) fn alone_with_programs(
    directories: &Directories,
    bytes: &[u8],
    owned: &mut Vec<skein_io::kernel::Fd>,
    environment: &[EnvironmentEntry],
    programs: &temper_config_shell::Programs,
) -> Result<service::worker_alone::Service, String> {
    let mut part = part(directories, bytes, environment, programs)?;
    inputs(&mut part, directories, &std::env::current_exe().map_err(|why| why.to_string())?)?;
    let files = temper_service_shell::read_files(core::mem::take(&mut part.files), skein_shell::effective_user())?;
    let seed = skein_shell::seed().map_err(|errno| format!("random seed: errno {errno}"))?;
    let fetch = service::fetch::Fetch::new(&part.worker, &files, seed, prepared_schemas()).map_err(|why| {
        String::from_utf8_lossy(&service::startup::lines(&service::startup::Problems::jig(
            why,
            &jig_protocol_config::Path::root(),
        )))
        .into_owned()
    })?;
    let figures = crate::fetch::take(fetch, directories, environment)?;
    from_figures_with_programs(part, figures, &files, directories, owned, environment, programs)
}
/// Resolve this worker's machine inputs before asking its engine for figures.
pub(crate) fn part(
    directories: &Directories,
    bytes: &[u8],
    environment: &[EnvironmentEntry],
    programs: &temper_config_shell::Programs,
) -> Result<service::startup::WorkerPart, String> {
    part_with(directories, bytes, environment, programs, || temper_shell::lookup::find(environment, b"git"))
}

pub(crate) fn part_with(
    directories: &Directories,
    bytes: &[u8],
    environment: &[EnvironmentEntry],
    programs: &temper_config_shell::Programs,
    find_git: impl FnOnce() -> Option<std::path::PathBuf>,
) -> Result<service::startup::WorkerPart, String> {
    let git = programs.git.clone().or_else(find_git);
    let mut part = service::startup::worker_part(
        bytes,
        &jig_directories(directories),
        git.as_ref().map(|path| path.as_os_str().as_bytes()),
        environment,
    )
    .map_err(|why| String::from_utf8_lossy(&temper_service_core::startup::problems::lines(&why)).into_owned())?;
    if let Some(claude) = &programs.claude {
        part.claude = Some(claude.as_os_str().as_bytes().into());
    }
    part.worker.cp = cp_program(environment);
    Ok(part)
}

/// The machine's copy program, from the worker process's PATH (temper/docs/design/protocol/git-bases.md, 4).
#[must_use]
pub fn cp_program(environment: &[EnvironmentEntry]) -> Option<Box<[u8]>> {
    temper_shell::lookup::find(environment, b"cp").map(|path| path.as_os_str().as_bytes().into())
}

/// Construct from figures fetched on the shell's or a world's ring.
pub fn from_figures(
    part: service::startup::WorkerPart,
    figures: jig_protocol_worker_wire::Figures,
    files: &service::settings::Files,
    directories: &Directories,
    owned: &mut Vec<skein_io::kernel::Fd>,
    environment: &[EnvironmentEntry],
) -> Result<service::worker_alone::Service, String> {
    from_figures_with_programs(
        part,
        figures,
        files,
        directories,
        owned,
        environment,
        &temper_config_shell::Programs::default(),
    )
}

fn from_figures_with_programs(
    mut part: service::startup::WorkerPart,
    figures: jig_protocol_worker_wire::Figures,
    files: &service::settings::Files,
    directories: &Directories,
    owned: &mut Vec<skein_io::kernel::Fd>,
    environment: &[EnvironmentEntry],
    programs: &temper_config_shell::Programs,
) -> Result<service::worker_alone::Service, String> {
    let unknown = service::figures::apply(&mut part, figures)
        .map_err(|why| String::from_utf8_lossy(&service::startup::lines(&why)).into_owned())?;
    eprint!("{}", figures_line(&part.worker.jig.engine, part.figures.as_ref().expect("applied figures")));
    eprint!("{}", stop_line(part.worker.jig.stop_bound, part.worker.jig.graces.drain));
    for name in &unknown {
        eprintln!("the engine's figures: unknown limit {}; skipped", String::from_utf8_lossy(name));
    }
    let bytes = configuration_with(&part, directories, programs, || find_claude(environment))?;
    let prepared = agent::prepare_bytes(bytes).map_err(|why| format!("the engine's figures: {why}"))?;
    let user = skein_shell::effective_user();
    let mut runtime = root(&part.named, &prepared.bytes, user, owned)?;
    let seed = skein_shell::seed().map_err(|errno| format!("random seed: errno {errno}"))?;
    let sources = sources(
        &prepared.agent,
        prepared.environment.clone(),
        path(&part.named.program),
        path(&directories.cache),
        user,
        environment,
    )?;
    runtime.reach =
        prepare_reach(&part, &runtime, &prepared, directories, programs, sources.dump.as_deref(), None, owned);
    let mut service = service::startup::worker_alone(part, files, &prepared.agent, runtime, seed, prepared_schemas())
        .map_err(|why| {
        String::from_utf8_lossy(&temper_service_core::startup::problems::lines(&why)).into_owned()
    })?;
    service.start_memlock(prepared.memlock(service.operations()));
    if sources.reuse {
        service.reuse_workspaces();
    }
    if let Some(directory) = sources.dump {
        service.dump_llm(&directory);
    }
    if let Some(resources) = sources.resources {
        service.configure_program_sources(resources).map_err(|_| "worker refused program source resources")?;
    }
    Ok(service)
}

pub(crate) fn configuration_with(
    part: &service::startup::WorkerPart,
    directories: &Directories,
    programs: &temper_config_shell::Programs,
    find_claude: impl FnOnce() -> Option<std::path::PathBuf>,
) -> Result<Box<[u8]>, String> {
    let claude = part.claude.as_deref().map(path).map(Path::to_path_buf).or_else(find_claude);
    agent::figures::configuration_in(
        part.figures.as_ref().expect("applied figures"),
        claude.as_deref(),
        &programs.directory_in(path(&directories.data)),
        &part.environment,
    )
}

pub fn root(
    worker: &service::startup::NamedWorker,
    configuration: &[u8],
    user: u32,
    owned: &mut Vec<skein_io::kernel::Fd>,
) -> Result<service::WorkerRuntime, String> {
    root_with(worker, configuration, user, owned, skein_shell::symlink_stat, skein_shell::make_root, pin)
}

/// Probe prepared stock confinement before starting admission.
pub fn check_reach(kernel: &mut skein_shell::Kernel, prepared: bool) -> Result<(), skein_io::kernel::Unenforced> {
    reach::check::check(prepared, || kernel.can_restrict())
}

/// Resolve the stock grants and prepare their roots, independently of policy.
#[expect(
    clippy::too_many_arguments,
    reason = "preflight checks both worker roots and the agent’s pinned launch inputs"
)]
pub fn prepare_reach(
    part: &service::startup::WorkerPart,
    runtime: &service::WorkerRuntime,
    agent: &agent::Prepared,
    directories: &Directories,
    programs: &temper_config_shell::Programs,
    dump: Option<&[u8]>,
    ripgrep: Option<&Path>,
    owned: &mut Vec<Fd>,
) -> Result<service::ReachRuntime, Box<[u8]>> {
    reach::prepare(
        part.limits.checkout.repositories,
        runtime,
        agent,
        directories,
        &programs.directory_in(path(&directories.data)),
        dump,
        ripgrep,
        owned,
    )
    .map_err(|why| why.into_bytes().into_boxed_slice())
}

fn root_with(
    worker: &service::startup::NamedWorker,
    configuration: &[u8],
    user: u32,
    owned: &mut Vec<Fd>,
    mut inspect: impl FnMut(&Path) -> std::io::Result<Stat>,
    make: impl FnOnce(&Path, u32) -> Result<Fd, i32>,
    pin: impl FnOnce(&Path, &jig_protocol_config::Agent, &[u8]) -> Result<jig_protocol_config::Agent, String>,
) -> Result<service::WorkerRuntime, String> {
    let root_path = path(&worker.root);
    let check =
        |metadata| private_root_with(user, metadata).map_err(|why| format!("application.workers[0].root: {why}"));
    if inspect(root_path).is_ok() {
        check(inspect(root_path))?;
    }
    let root = make(root_path, 0o700).map_err(|errno| format!("application.workers[0].root: errno {errno}"))?;
    owned.push(root);
    check(inspect(root_path))?;
    let agent = pin(
        root_path,
        &jig_protocol_config::Agent {
            program: worker.program.clone(),
            arguments: worker.arguments.clone(),
            configuration: worker.agent.clone(),
        },
        configuration,
    )?;
    Ok(service::WorkerRuntime {
        reach: Err(b"stock fence not prepared".as_slice().into()),
        root,
        path: root_path.as_os_str().as_bytes().into(),
        agent,
    })
}

/// Write a fresh, private agent from the start's checked bytes
/// (domain/worker/agent-processes.md, 1). Only exact configuration arguments are replaced.
pub fn pin(
    root: &Path,
    agent: &jig_protocol_config::Agent,
    configuration: &[u8],
) -> Result<jig_protocol_config::Agent, String> {
    let root = std::path::absolute(root).map_err(|why| format!("{}: {why}", root.display()))?;
    pin_with(&root, agent, configuration, pin_directory, pin_program, pin_configuration)
}

pub(crate) fn pin_with(
    root: &Path,
    agent: &jig_protocol_config::Agent,
    configuration: &[u8],
    prepare_directory: impl FnOnce(&Path) -> Result<(), String>,
    copy_program: impl FnOnce(&Path, &Path) -> Result<(), String>,
    write_configuration: impl FnOnce(&Path, &[u8]) -> Result<(), String>,
) -> Result<jig_protocol_config::Agent, String> {
    let directory = root.join("agent");
    prepare_directory(&directory)?;
    let program = path(&agent.program);
    let document = path(&agent.configuration);
    let program_copy =
        directory.join(program.file_name().ok_or_else(|| format!("{}: no file name", program.display()))?);
    let document_copy =
        directory.join(document.file_name().ok_or_else(|| format!("{}: no file name", document.display()))?);
    if program_copy == document_copy {
        return Err(format!("{}: program and configuration have the same file name", document.display()));
    }
    copy_program(program, &program_copy)?;
    write_configuration(&document_copy, configuration)?;
    let pinned_configuration: Box<[u8]> = document_copy.as_os_str().as_bytes().into();
    let arguments = agent
        .arguments
        .iter()
        .map(|argument| if *argument == agent.configuration { pinned_configuration.clone() } else { argument.clone() })
        .collect();
    Ok(jig_protocol_config::Agent {
        program: program_copy.as_os_str().as_bytes().into(),
        arguments,
        configuration: pinned_configuration,
    })
}

fn pin_directory(directory: &Path) -> Result<(), String> {
    match fs::symlink_metadata(directory) {
        Ok(metadata) => {
            let removed = if metadata.is_dir() { fs::remove_dir_all(directory) } else { fs::remove_file(directory) };
            removed.map_err(|why| format!("{}: {why}", directory.display()))?;
        }
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => {}
        Err(why) => return Err(format!("{}: {why}", directory.display())),
    }
    fs::DirBuilder::new().mode(0o700).create(directory).map_err(|why| format!("{}: {why}", directory.display()))?;
    fs::set_permissions(directory, fs::Permissions::from_mode(0o700))
        .map_err(|why| format!("{}: {why}", directory.display()))
}

fn pin_program(program: &Path, copy: &Path) -> Result<(), String> {
    fs::copy(program, copy).map_err(|why| format!("{} -> {}: {why}", program.display(), copy.display()))?;
    fs::set_permissions(copy, fs::Permissions::from_mode(0o700)).map_err(|why| format!("{}: {why}", copy.display()))
}

fn pin_configuration(copy: &Path, configuration: &[u8]) -> Result<(), String> {
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(copy)
        .map_err(|why| format!("{}: {why}", copy.display()))?;
    file.write_all(configuration).map_err(|why| format!("{}: {why}", copy.display()))?;
    file.set_permissions(fs::Permissions::from_mode(0o600)).map_err(|why| format!("{}: {why}", copy.display()))
}

/// Resources and switches the caller installs on its own service.
pub struct Sources {
    pub resources: Option<service::program_sources::Resources>,
    pub reuse: bool,
    pub dump: Option<Box<[u8]>>,
}
pub fn sources(
    agent: &service::settings::Agent,
    command_environment: Box<[Box<[u8]>]>,
    agent_program: &std::path::Path,
    cache: &std::path::Path,
    user: u32,
    environment: &[EnvironmentEntry],
) -> Result<Sources, String> {
    source_inputs(agent, command_environment, agent_program, cache, user, environment, true)
}
/// Compute source resources without opening the borrowed parent used only while running.
pub fn sources_without_parent(
    agent: &service::settings::Agent,
    command_environment: Box<[Box<[u8]>]>,
    agent_program: &std::path::Path,
    cache: &std::path::Path,
    user: u32,
    environment: &[EnvironmentEntry],
) -> Result<Sources, String> {
    source_inputs(agent, command_environment, agent_program, cache, user, environment, false)
}
fn source_inputs(
    agent: &service::settings::Agent,
    command_environment: Box<[Box<[u8]>]>,
    agent_program: &std::path::Path,
    cache: &std::path::Path,
    user: u32,
    environment: &[EnvironmentEntry],
    open_parent: bool,
) -> Result<Sources, String> {
    source_inputs_with(agent, command_environment, user, environment, open_parent, |directory| {
        temper_launcher::place(directory, cache, agent_program)
    })
}

fn source_inputs_with(
    agent: &service::settings::Agent,
    command_environment: Box<[Box<[u8]>]>,
    user: u32,
    environment: &[EnvironmentEntry],
    open_parent: bool,
    place: impl FnOnce(&Path) -> Result<(), String>,
) -> Result<Sources, String> {
    let reuse = crate::workspace_reuse(environment);
    let dump = crate::dump_llm(environment).map(|directory| directory.as_os_str().as_bytes().into());
    let resources = if let Some(program) = agent.programs.first() {
        if agent::launcher(path(&program.directory)).as_deref() == Some(path(&program.path)) {
            place(path(&program.path).parent().expect("launcher parent"))
                .map_err(|why| format!("programs.claude_code: {why}"))?;
        }
        // Source commands use the agent's explicit command environment.
        let environment = command_environment;
        let parent = if open_parent {
            skein_shell::open_root(path(&program.directory).parent().unwrap_or(std::path::Path::new("/"))).ok()
        } else {
            None
        };
        let resources = service::program_sources::configured(program, environment, user, parent)
            .ok_or("workers[0].agent.configuration: program source resources exceed their bounds")?;
        Some(resources)
    } else {
        None
    };
    Ok(Sources { resources, reuse, dump })
}

/// Machine-only checks before the opening. No agent document is read.
pub fn inputs(
    part: &mut service::startup::WorkerPart,
    directories: &Directories,
    executable: &Path,
) -> Result<(), String> {
    let former = fs::symlink_metadata(path(&directories.config).join("agent.json")).map(|_| ());
    inputs_with(part, executable, former, temper_shell::lookup::is_executable)
}

pub(crate) fn inputs_with(
    part: &mut service::startup::WorkerPart,
    executable: &Path,
    former: std::io::Result<()>,
    is_executable: impl Fn(&Path) -> bool,
) -> Result<(), String> {
    match former {
        Ok(()) => {
            return Err(
                "agent.json: moved: temper writes the agent's configuration under the worker's root; remove it".into(),
            );
        }
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => {}
        Err(why) => return Err(format!("agent.json: {why}")),
    }
    if let Some(claude) = &part.claude {
        executable_file(path(claude), "application.workers[0].claude", &is_executable)?;
    }
    let program = executable.parent().ok_or("worker executable has no directory")?.join("temper-agent");
    executable_file(&program, "the derived agent program", is_executable)?;
    part.named.program = program.as_os_str().as_bytes().into();
    part.named.arguments = Box::new([part.named.agent.clone()]);
    Ok(())
}
pub(crate) fn executable_file(
    program: &Path,
    name: &str,
    is_executable: impl FnOnce(&Path) -> bool,
) -> Result<(), String> {
    if !is_executable(program) {
        return Err(format!("{name}: {}: must be an absolute path to an executable file", program.display()));
    }
    Ok(())
}
#[must_use]
pub fn find_claude(environment: &[EnvironmentEntry]) -> Option<std::path::PathBuf> {
    find_claude_with(environment, temper_shell::lookup::is_executable)
}

pub(crate) fn find_claude_with(
    environment: &[EnvironmentEntry],
    is_executable: impl Fn(&Path) -> bool,
) -> Option<std::path::PathBuf> {
    temper_shell::lookup::candidates(environment, b"claude").into_iter().find(|candidate| is_executable(candidate))
}
#[must_use]
pub fn figures_line(engine: &jig_protocol_config::Address, figures: &jig_protocol_worker_wire::Figures) -> String {
    let engine = match engine {
        jig_protocol_config::Address::Addr(skein_io::Addr::Ip(address)) => address.to_string(),
        jig_protocol_config::Address::Addr(skein_io::Addr::InProcess(name)) => format!("{name:?}"),
        jig_protocol_config::Address::Host { name, port } => format!("{}:{port}", String::from_utf8_lossy(name)),
    };
    format!(
        "figures taken from {engine}: {} places, {} limits, {} endpoints\n",
        figures.places,
        figures.limits.len(),
        figures.agents.endpoints.len()
    )
}

/// Startup's stop and drain bounds, rounded up (domain/worker/README.md, 2).
#[must_use]
pub fn stop_line(stop_bound: skein_lib::Duration, drain: skein_lib::Duration) -> String {
    let stop = stop_bound.as_nanos().div_ceil(1_000_000_000);
    let drain = drain.as_nanos().div_ceil(1_000_000_000);
    format!("stop bound {stop} s, drain {drain} s\n")
}

#[cfg(test)]
mod root_tests;

#[cfg(test)]
#[path = "worker_sources_tests.rs"]
mod sources_tests;
