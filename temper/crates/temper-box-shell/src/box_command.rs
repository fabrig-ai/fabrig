//! The box's steps and kind slots (temper/docs/design/protocol/setup/box.md, 1).
mod group_host;
use crate::directories::jig_directories;
use group_host::GroupHost;
use skein_io::kernel::{Exit, Fd};
use skein_shell::{Clock, Config, Host, Kernel};
use std::{
    fmt::Write,
    os::{fd::IntoRawFd, unix::ffi::OsStrExt},
};
use temper_box_machine::host::{Echo, FirstLink, Front, Service, Settings};

/// How the box's stdout takes a sign-in link (temper/docs/design/protocol/setup/box-supervision.md, 1).
pub(crate) fn link_form(
    stdout: &impl std::io::IsTerminal,
    environment: &[super::EnvironmentEntry],
) -> temper_box_machine::terminal::LinkForm {
    link_form_with(stdout.is_terminal(), environment)
}

fn link_form_with(terminal: bool, environment: &[super::EnvironmentEntry]) -> temper_box_machine::terminal::LinkForm {
    let term = temper_shell::environment::TERM.value(environment);
    temper_box_machine::terminal::LinkForm::of(terminal, term)
}

pub(crate) const ECHO_SETTINGS: skein_shell::Settings = skein_shell::Settings {
    tool: "temper",
    about: "How the box shows its steps.",
    table: &[skein_shell::Setting {
        name: "echo",
        value: "none|steps",
        about: "Show errors and a failed step's log, or every step's lines too.",
        fallback: skein_shell::Fallback::Text("none"),
        set: skein_shell::Set::Public,
        twin: None,
        notes: "",
    }],
};
type Arguments = Box<[Box<[u8]>]>;
pub(crate) fn echo(
    arguments: &[Box<[u8]>],
    environment: &[super::EnvironmentEntry],
) -> Result<(Echo, Arguments), String> {
    let resolved = skein_shell::resolve(&ECHO_SETTINGS, arguments, environment).map_err(|why| why.to_string())?;
    let value = resolved.value(0);
    let echo = match value.bytes.as_ref() {
        b"none" => Echo::None,
        b"steps" => Echo::Steps,
        _ => {
            return Err("--echo: expected none or steps".into());
        }
    };
    Ok((echo, resolved.rest().into()))
}

/// Checks the document before starting its steps; refusals contain unprefixed lines.
pub fn run(
    directories: &super::Directories,
    echo: Echo,
    fronted: bool,
    record: bool,
    confine: bool,
    environment: &[super::EnvironmentEntry],
) -> Result<Exit, String> {
    run_with_configuration(directories, echo, fronted, record, confine, environment, configuration_read)
}

pub(crate) fn run_with_configuration(
    directories: &super::Directories,
    echo: Echo,
    fronted: bool,
    record: bool,
    confine: bool,
    environment: &[super::EnvironmentEntry],
    configuration: impl FnOnce(&super::Directories, &[super::EnvironmentEntry]) -> Result<ConfigurationRead, String>,
) -> Result<Exit, String> {
    run_with(configuration(directories, environment), |bytes, held, opening| {
        run_configuration(directories, bytes, held, Box::new([]), echo, fronted, record, confine, opening, environment)
    })
}

fn run_with(
    read: Result<ConfigurationRead, String>,
    start: impl FnOnce(&[u8], HeldListeners, Opening) -> Result<Exit, String>,
) -> Result<Exit, String> {
    let (read, held, first_run) = read?;
    let opening = Opening { log_lines: first_run.into_iter().collect(), after_block: Box::new([]) };
    read.prepare(|bytes| start(bytes, held, opening))
}

/// Lines opening the box log and following its sign-in block (protocol/setup/box-supervision.md, 1).
pub(crate) struct Opening {
    pub log_lines: Box<[Box<[u8]>]>,
    pub after_block: Box<[u8]>,
}

/// Runs a document already retained in its effective directories. Owns all supplied listeners.
#[expect(
    clippy::too_many_arguments,
    reason = "box startup takes the capture beside its retained configuration and listeners"
)]
pub(crate) fn run_configuration(
    directories: &super::Directories,
    bytes: &[u8],
    held: Vec<(Fd, std::num::NonZeroU16)>,
    first: Box<[temper_forge_setup::Step]>,
    echo: Echo,
    fronted: bool,
    record: bool,
    confine: bool,
    opening: Opening,
    environment: &[super::EnvironmentEntry],
) -> Result<Exit, String> {
    let mut owned = held.iter().map(|(fd, _)| *fd).collect::<Vec<_>>();
    let opened = (|| {
        let inherited = skein_shell::inherited_listeners().map_err(super::listeners_refusal)?;
        owned.extend(inherited.iter().map(|(fd, _)| *fd));
        let mut held = held_listeners(held)?;
        let scripted = crate::scripted::choose()?;
        let address = scripted.local_addr().map_err(|why| why.to_string())?;
        let fd = Fd::new(scripted.into_raw_fd());
        owned.push(fd);
        held.push((fd, address));
        let given = crate::scripted::given(directories, &temper_service::stock::Given::Stock, address);
        let directory = super::path(&directories.data);
        let program = std::env::current_exe().map_err(|why| why.to_string())?;
        let child_environment: Box<[Box<[u8]>]> = environment
            .iter()
            .filter(|(name, _)| name.as_ref() != crate::scripted::ADDRESS)
            .map(|(name, value)| {
                let mut entry = name.to_vec();
                entry.push(b'=');
                entry.extend_from_slice(value);
                entry.into_boxed_slice()
            })
            .chain(core::iter::once(
                format!("{}={address}", String::from_utf8_lossy(crate::scripted::ADDRESS))
                    .into_bytes()
                    .into_boxed_slice(),
            ))
            .collect();
        let dirs = jig_directories(directories);
        let deployment = super::setup::check_with(bytes, &dirs, &given)?;
        let ripgrep = temper_service::startup::box_worker_environment(bytes, &dirs, &given, environment)
            .map_err(|why| String::from_utf8_lossy(&temper_service::startup::lines(&why)).into_owned())?
            .and_then(|agents| {
                crate::ripgrep::settings(&agents, directories, smith_agent_document::config::find_agent_rg)
            });
        let (steps, limits) = configuration_steps_checked(directories, &deployment, first, record, confine)?;
        let named = &deployment.named;
        let listeners = open_listeners(directories, &steps, held, &inherited, &mut owned)?;
        let mut first_link = first_link(named, &steps)?;
        let front = configured_front(fronted, named, first_link.as_mut())?;
        let signals = skein_shell::open_signals(skein_shell::Watch::TerminationAndHangup)
            .map_err(|errno| format!("signals: errno {errno}"))?;
        owned.push(signals);
        let root = skein_shell::open_root(directory).map_err(|errno| format!("directory: errno {errno}"))?;
        owned.push(root);
        let settings = Settings {
            word: crate::printed::running_word(environment),
            link_form: link_form(&std::io::stdout(), environment),
            first_link,
            ripgrep,
            front,
            after_block: opening.after_block,
            log_lines: opening.log_lines,
            parent: cfg!(target_os = "linux").then(super::forge_exec::id),
            program: program.as_os_str().as_bytes().into(),
            environment: child_environment,
            listeners: listeners.into_boxed_slice(),
            serve: b"serve".as_slice().into(),
            root,
            echo,
            data: {
                let bytes = directory.as_os_str().as_bytes();
                let mut end = bytes.len();
                while end > 1 && bytes.get(end - 1) == Some(&b'/') {
                    end -= 1;
                }
                bytes[..end].into()
            },
            signals,
            stdout: Fd::new(1),
            stderr: Fd::new(2),
        };
        let service = Service::new(&limits, steps, settings).map_err(|why| format!("box limits: {why:?}"))?;
        let kernel = Kernel::open(Config { operations: service.operations() }).map_err(|why| why.to_string())?;
        Ok((service, kernel))
    })();
    let (service, mut kernel) = match opened {
        Ok(opened) => opened,
        Err(why) => {
            super::close(owned);
            return Err(why);
        }
    };
    Ok(skein_shell::drive(&mut kernel, &Clock::new(), &mut GroupHost(service)))
}

/// Only the explicit internal switch enables the parent's pipes; no terminal is opened.
pub(crate) fn configured_front(
    wanted: bool,
    named: &temper_service::startup::Named,
    first: Option<&mut FirstLink>,
) -> Result<Option<Front>, String> {
    if !wanted {
        return Ok(None);
    }
    let first = first.ok_or("--front: no first sign-in link drawn")?;
    front(named, first).map(Some)
}

/// The front signs in locally, at its own address (temper/docs/design/protocol/setup/box-front.md, 1).
pub(crate) fn front(named: &temper_service::startup::Named, first: &mut FirstLink) -> Result<Front, String> {
    let secret = skein_shell::crypto_seed().map_err(|errno| format!("first link: system randomness: errno {errno}"))?;
    let listener = super::address(&named.clients)?;
    let url = temper_service::clients::first_link_url(listener, None, &secret);
    if url.len() > 4096 {
        return Err("serve: sign-in link too long".into());
    }
    first.local = Some(secret);
    Ok(Front { input: Fd::new(0), link_output: Fd::new(3), lines: Fd::new(4), link: skein_lib::Secret::new(url) })
}

/// Checks the listeners the box holds itself, which it was never given.
pub(super) fn held_listeners(held: Vec<(Fd, std::num::NonZeroU16)>) -> Result<Vec<(Fd, std::net::SocketAddr)>, String> {
    held.into_iter()
        .map(|(fd, _)| skein_shell::listener_at(fd).map(|address| (fd, address)))
        .collect::<Result<Vec<_>, _>>()
        .map_err(super::held_refusal)
}

/// The first link, where the box prints one (temper/docs/design/protocol/setup/box-supervision.md, 1).
pub(super) fn first_link(
    named: &temper_service::startup::Named,
    steps: &temper_forge_setup::Steps,
) -> Result<Option<FirstLink>, String> {
    first_link_with_seed(named, steps, skein_shell::crypto_seed)
}

pub(super) fn first_link_with_seed(
    named: &temper_service::startup::Named,
    steps: &temper_forge_setup::Steps,
    seed: fn() -> Result<skein_lib::Secret, i32>,
) -> Result<Option<FirstLink>, String> {
    if !named.link
        || steps
            .always
            .iter()
            .chain(steps.asked.iter().flat_map(|group| group.steps.iter().map(|(_, step)| step)))
            .any(|step| step.kind() == temper_forge_setup::Kind::Link)
    {
        return Ok(None);
    }
    let address = super::address(&named.clients)?;
    if address.port() == 0 {
        return Ok(None);
    }
    let secret = seed().map_err(|errno| format!("first link: system randomness: errno {errno}"))?;
    let url = temper_service::clients::first_link_url(address, named.public.as_ref(), &secret);
    if url.len() > 4096 {
        return Err("serve: sign-in link too long".into());
    }
    Ok(Some(FirstLink { url, secret, local: None }))
}

fn open_listeners(
    directories: &super::Directories,
    steps: &temper_forge_setup::Steps,
    held: Vec<(Fd, std::net::SocketAddr)>,
    inherited: &[(Fd, std::net::SocketAddr)],
    owned: &mut Vec<Fd>,
) -> Result<Vec<(Fd, std::net::SocketAddr)>, String> {
    for (fd, address) in inherited {
        if !steps
            .always
            .iter()
            .chain(steps.asked.iter().flat_map(|group| group.steps.iter().map(|(_, step)| step)))
            .any(|step| step.listeners().contains(address))
        {
            return Err(format!(
                "{}: inherited listener fd {} at {address}: no step names this listener",
                configuration_path(directories).display(),
                fd.raw()
            ));
        }
    }
    let mut listeners = Vec::new();
    for step in steps.always.iter().chain(steps.asked.iter().flat_map(|group| group.steps.iter().map(|(_, step)| step)))
    {
        for addr in step.listeners() {
            if listeners.iter().any(|(_, previous)| previous == addr) {
                return Err(format!(
                    "{}: port {} ({addr}): two steps name the same listener",
                    configuration_path(directories).display(),
                    addr.port()
                ));
            }
            let fd = if let Some((fd, _)) = inherited.iter().chain(&held).find(|(_, address)| address == addr) {
                *fd
            } else {
                let (fd, _) =
                    skein_shell::open_listener(*addr, jig_protocol_config::stock().io.backlog).map_err(|why| {
                        format!(
                            "{}: port {} ({addr}): cannot listen: {why:?}",
                            configuration_path(directories).display(),
                            addr.port()
                        )
                    })?;
                owned.push(fd);
                fd
            };
            listeners.push((fd, *addr));
        }
    }
    // Forgejo's port must be free for Forgejo to bind (M3a, protocol/setup/box.md 1).
    for (fd, _) in held {
        if !listeners.iter().any(|(listener, _)| *listener == fd) {
            super::close(vec![fd]);
            owned.retain(|owned| *owned != fd);
        }
    }
    Ok(listeners)
}

fn configuration_path(directories: &super::Directories) -> std::path::PathBuf {
    super::path(&directories.config).join(temper_config_shell::FILE)
}

type HeldListeners = Vec<(Fd, std::num::NonZeroU16)>;
type Configuration = (Box<[u8]>, HeldListeners, Option<Box<[u8]>>);
/// Prepare a first configuration, keeping init's listeners, or read the existing one.
pub fn configuration(
    directories: &super::Directories,
    environment: &[super::EnvironmentEntry],
) -> Result<Configuration, String> {
    configuration_read(directories, environment).map(|(read, held, first)| (read.document, held, first))
}
type ConfigurationRead = (temper_service_shell::configuration::Read, HeldListeners, Option<Box<[u8]>>);
fn configuration_read(
    directories: &super::Directories,
    environment: &[super::EnvironmentEntry],
) -> Result<ConfigurationRead, String> {
    let config = super::path(&directories.config);
    configuration_read_with(
        config,
        std::fs::read_dir(config).map(|mut entries| entries.next().map(|entry| entry.map(|_| ()))),
        || super::init::core(directories, environment),
        || temper_service_shell::configuration::read(directories, temper_config_shell::Shape::Standalone),
        super::close,
    )
}

fn configuration_read_with(
    config: &std::path::Path,
    first_entry: std::io::Result<Option<std::io::Result<()>>>,
    init: impl FnOnce() -> Result<super::init::Written, String>,
    read: impl FnOnce() -> Result<temper_service_shell::configuration::Read, String>,
    close: impl FnOnce(Vec<Fd>),
) -> Result<ConfigurationRead, String> {
    let empty = match first_entry {
        Ok(None) => true,
        Ok(Some(Ok(()))) => false,
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => true,
        Ok(Some(Err(why))) | Err(why) => return Err(format!("{}: {why}", config.display())),
    };
    let mut held = Vec::new();
    let first_run = if empty {
        let written = init()?;
        held = written.listeners;
        let mut opening =
            written.no_sign_in.map_or_else(String::new, |why| format!("First run: no sign-in through temper: {why}\n"));
        writeln!(opening, "First run: wrote the configuration, {}", config.join(temper_config_shell::FILE).display())
            .expect("string");
        if temper_client_bundle::FILES.is_empty() {
            writeln!(opening, "{}", super::init::NO_BROWSER).expect("string");
        }
        Some(opening.into_bytes().into())
    } else {
        None
    };
    match read() {
        Ok(read) => Ok((read, held, first_run)),
        Err(why) => {
            close(held.into_iter().map(|(fd, _)| fd).collect());
            Err(why)
        }
    }
}

/// Builds the box's always steps and kind slots from its checked document (7.1).
pub fn configuration_steps(
    directories: &super::Directories,
    bytes: &[u8],
    first: Box<[temper_forge_setup::Step]>,
) -> Result<(temper_forge_setup::Steps, temper_box_machine::limits::Limits), String> {
    configuration_steps_recording(directories, bytes, first, false, false)
}
pub(crate) fn configuration_steps_recording(
    directories: &super::Directories,
    bytes: &[u8],
    first: Box<[temper_forge_setup::Step]>,
    record: bool,
    confine: bool,
) -> Result<(temper_forge_setup::Steps, temper_box_machine::limits::Limits), String> {
    let deployment = super::setup::check(bytes, &jig_directories(directories))?;
    configuration_steps_checked(directories, &deployment, first, record, confine)
}
/// Builds steps from the admission already performed for these effective directories.
pub(crate) fn configuration_steps_checked(
    directories: &super::Directories,
    deployment: &super::setup::Deployment,
    first: Box<[temper_forge_setup::Step]>,
    record: bool,
    confine: bool,
) -> Result<(temper_forge_setup::Steps, temper_box_machine::limits::Limits), String> {
    let super::setup::Deployment { named, demo, limits, .. } = deployment;
    let mut serve = vec![super::address(&named.clients)?];
    if let Some(webhooks) = &named.webhooks {
        serve.push(super::address(&webhooks.listener)?);
    }
    let dirs = jig_directories(directories);
    let temper_forge_setup::setup_file::SetupFile::Owned(owned) = temper_forge_setup::setup_file::chosen(
        temper_forge_setup::machine::BoxKind::Owned,
        0,
        b"person",
        named.provider,
        &dirs,
    )
    .expect("stock setup slot") else {
        unreachable!("owned slot")
    };
    let steps = {
        let mut steps = temper_forge_setup::step::kinds(
            Some(&owned),
            &directories.flags(),
            serve.into_boxed_slice(),
            cfg!(target_os = "linux"),
            record,
            confine,
        );
        if let Some(demo) = &demo {
            let mut asked = steps.asked.into_vec();
            asked.push(temper_fake::steps::fake_slot(demo.llm().listen(), &directories.flags()));
            steps.asked = asked.into_boxed_slice();
        }
        let mut always = first.into_vec();
        always.extend(steps.always);
        for group in &mut steps.asked {
            group.before = group
                .before
                .checked_add(u32::try_from(always.len().saturating_sub(1)).expect("bounded first steps"))
                .expect("bounded insertion");
        }
        steps.always = always.into_boxed_slice();
        steps
    };
    Ok((steps, *limits))
}

#[cfg(test)]
mod tests;
