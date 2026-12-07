//! Startup for temper's standalone binary (protocol/configuration/README.md, section 2).
use skein_io::kernel::{Exit, Fd};
use skein_shell::Clock;
use std::{
    ffi::OsString,
    fmt::Write,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
};
use temper_fake::demo::Playground;
use temper_service::{self as service, settings::FirstLink};
#[cfg(test)]
use temper_worker_shell::agent;

mod binary;
pub use binary::main;

pub mod directories;
use directories::Directories;

pub mod box_command;
pub mod claude_code;
pub mod table;
pub use table::TABLE;
pub mod ctl;
pub mod fake;
mod fake_backends;
pub mod forge;
use temper_engine_shell::{address, forge_sign_in};
use temper_forge_setup_shell::process as forge_exec;
pub mod help;
mod init;
pub use temper_shell::link_file;
pub mod lines;
pub mod open;
mod program_login;
mod ripgrep;
mod scripted;
mod serve;
mod served;
pub mod setup;
pub use serve::{
    operations_in_with_limits, prepare_in_with_inputs_and_limits, prepare_in_with_limits,
    prepare_owned_in_with_inputs_and_limits,
};
pub use served::Service;
#[doc(hidden)]
pub mod testing;
mod upgrade;
const CONFIG_BYTES: u32 = 1 << 20;
#[cfg(test)]
pub(crate) use lines as host;
use temper_shell::directories::{errno, unread};

#[derive(Debug, PartialEq, Eq)]
pub enum Command {
    Overview,
    Version,
    Versions,
    ConfigUpgrade {
        directories: Directories,
    },
    Upgrade {
        directories: Directories,
        request: temper_engine_shell::upgrade::Request,
    },
    Checkpoint {
        directories: Directories,
        request: temper_engine_shell::checkpoint::Request,
    },
    Restore {
        directories: Directories,
        name: jig_protocol_store::CheckpointName,
    },
    Usage(&'static skein_shell::Command),
    Claude {
        program: OsString,
        arguments: Box<[Box<[u8]>]>,
    },
    Relay,
    ProgramChild,
    Init {
        directories: Directories,
        boxed: bool,
    },
    Serve {
        directories: Directories,
        boxed: bool,
        record: bool,
        confine: bool,
        first_link: FirstLink,
    },
    Box {
        directories: Directories,
        echo: temper_box_machine::host::Echo,
        front: bool,
        record: bool,
        confine: bool,
    },
    BoxFakeBackends {
        directories: Directories,
        bundle: Option<PathBuf>,
        scripts: Vec<PathBuf>,
        strict: bool,
        echo: temper_box_machine::host::Echo,
        front: bool,
        record: bool,
        confine: bool,
    },
    ProgramLogin {
        directories: Directories,
        name: OsString,
    },
    Agent {
        configuration: PathBuf,
    },
    AgentList {
        configuration: PathBuf,
    },
    FetchRipgrep {
        directories: Directories,
    },
    Open {
        arguments: Vec<OsString>,
    },
    Ctl {
        arguments: Vec<OsString>,
    },
    Help {
        request: help::Request,
    },
    Fake {
        arguments: fake::Arguments,
    },
    FakeCheck {
        directories: Directories,
        check: fake::Check,
    },
    FakeGit {
        arguments: Box<[Box<[u8]>]>,
    },
    ForgeChild {
        parent: u32,
        signal: skein_io::kernel::Signal,
        program: OsString,
        arguments: Vec<OsString>,
    },
    Forge {
        directories: Directories,
        arguments: Vec<OsString>,
        ssl_cert_file: Option<PathBuf>,
        environment: Box<[EnvironmentEntry]>,
    },
}
fn dispatch_box(exit: Result<Exit, String>) -> Result<Exit, String> {
    exit.map_err(|why| box_error(&why))
}

fn prefixed(command: &str, why: &str) -> String {
    let mut lines = String::new();
    for line in why.lines() {
        writeln!(lines, "{command}: {line}").expect("writing into a string");
    }
    lines
}
fn box_error(why: &str) -> String {
    prefixed("temper-box", why)
}
type EnvironmentEntry = (Box<[u8]>, Box<[u8]>);
pub fn configure_with(
    arguments: &[Box<[u8]>],
    environment: &[EnvironmentEntry],
    working: &[u8],
) -> Result<Command, String> {
    configure_as(b"temper-box", arguments, environment, working)
}
fn configure_as(
    run_as: &[u8],
    arguments: &[Box<[u8]>],
    environment: &[EnvironmentEntry],
    working: &[u8],
) -> Result<Command, String> {
    match TABLE.reach(run_as, arguments) {
        skein_shell::Reached::Help => Ok(Command::Overview),
        skein_shell::Reached::Version => Ok(Command::Version),
        skein_shell::Reached::CommandHelp(command) => Ok(Command::Usage(command)),
        skein_shell::Reached::Unknown(why) => Err(why),
        skein_shell::Reached::Command(command, rest) => {
            configure_command(command, rest, arguments, environment, working)
        }
    }
}
fn configure_command(
    command: &skein_shell::Command,
    rest: &[Box<[u8]>],
    arguments: &[Box<[u8]>],
    environment: &[EnvironmentEntry],
    working: &[u8],
) -> Result<Command, String> {
    if command.reach == skein_shell::Reach::Words(&[]) {
        return configure_box(arguments, environment, working);
    }
    configure_row(command, rest, environment, working)
        .map_err(|why| temper_shell::table::refused(&TABLE, command, &why))
}
fn configure_box(arguments: &[Box<[u8]>], environment: &[EnvironmentEntry], working: &[u8]) -> Result<Command, String> {
    let refused = |why: &str| temper_shell::table::refused(&TABLE, &table::BOX, why);
    if arguments.first().is_some_and(|word| !word.starts_with(b"-")) {
        return Err(TABLE.unknown(arguments));
    }
    let (directories, rest) =
        directories::resolve(arguments, environment, working).map_err(|why| refused(&why.to_string()))?;
    let record_count = rest.iter().filter(|word| word.as_ref() == b"--record").count();
    if record_count > 1 {
        return Err(refused("invalid arguments"));
    }
    let record = record_count == 1;
    let rest: Box<[_]> = rest.into_vec().into_iter().filter(|word| word.as_ref() != b"--record").collect();
    let confine_count = rest.iter().filter(|word| word.as_ref() == b"--confine").count();
    if confine_count > 1 {
        return Err(refused("invalid arguments"));
    }
    let confine = confine_count == 1;
    let rest: Box<[_]> = rest.into_vec().into_iter().filter(|word| word.as_ref() != b"--confine").collect();
    let front_count = rest.iter().filter(|word| word.as_ref() == b"--front").count();
    if front_count > 1 {
        return Err(refused("invalid arguments"));
    }
    let rest: Box<[_]> = rest.into_vec().into_iter().filter(|word| word.as_ref() != b"--front").collect();
    let (echo, rest) = box_command::echo(&rest, environment).map_err(|why| refused(&why))?;
    let front = front_count == 1;
    if front && echo == temper_box_machine::host::Echo::Steps {
        return Err(refused("--front cannot be used with --echo steps"));
    }
    if rest.is_empty() {
        return Ok(Command::Box { directories, echo, front, record, confine });
    }
    let mut words = rest.iter();
    while let Some(word) = words.next() {
        if [b"--bundle".as_slice(), b"--scripts"].contains(&word.as_ref()) {
            words.next();
        } else if !word.starts_with(b"-") {
            return Err(TABLE.unknown(arguments));
        } else if word.as_ref() != b"--fake-backends" && word.as_ref() != b"--strict" {
            return Err(refused(&format!("unknown flag {}", String::from_utf8_lossy(word))));
        }
    }
    let rest: Vec<_> = rest.iter().map(|arg| std::ffi::OsStr::from_bytes(arg).to_owned()).collect();
    let fake_backends::Options { bundle, scripts, strict } =
        fake_backends::configure(&rest, working).map_err(|why| refused(&why))?;
    Ok(Command::BoxFakeBackends { directories, bundle, scripts, strict, echo, front, record, confine })
}

fn configure_row(
    row: &skein_shell::Command,
    arguments: &[Box<[u8]>],
    environment: &[EnvironmentEntry],
    working: &[u8],
) -> Result<Command, String> {
    let invalid = || "invalid arguments".to_string();
    let os =
        |args: &[Box<[u8]>]| args.iter().map(|arg| std::ffi::OsStr::from_bytes(arg).to_owned()).collect::<Vec<_>>();
    let words = match row.reach {
        skein_shell::Reach::RunAs("git") => return Ok(Command::FakeGit { arguments: arguments.into() }),
        skein_shell::Reach::RunAs("claude") => {
            return Ok(Command::Claude { program: "claude".into(), arguments: arguments.into() });
        }
        skein_shell::Reach::RunAs(_) => return Err(invalid()),
        skein_shell::Reach::Words(words) => words,
    };
    match words {
        ["versions"] => return if arguments.is_empty() { Ok(Command::Versions) } else { Err(invalid()) },
        ["config", "upgrade"] => {
            return temper_service_shell::config_upgrade::configure(arguments, environment, working)
                .map(|directories| Command::ConfigUpgrade { directories });
        }
        ["upgrade", mode @ ("--check" | "--workers" | "--back")] => {
            return temper_engine_shell::upgrade::configure(mode, arguments, environment, working)
                .map(|(directories, request)| Command::Upgrade { directories, request });
        }
        ["checkpoint"] => {
            return temper_engine_shell::checkpoint::configure(arguments, environment, working)
                .map(|(directories, request)| Command::Checkpoint { directories, request });
        }
        ["restore"] => {
            return temper_engine_shell::restore::configure(arguments, environment, working)
                .map(|(directories, name)| Command::Restore { directories, name });
        }
        ["--mcp-relay"] => return Ok(Command::Relay),
        ["--program-child"] => return Ok(Command::ProgramChild),
        ["fake", ..] => return fake::configure(row, arguments, environment, working),
        ["ctl"] => return Ok(Command::Ctl { arguments: os(arguments) }),
        ["help"] => return help::request(arguments).map(|request| Command::Help { request }).ok_or_else(invalid),
        ["open"] => return Ok(Command::Open { arguments: os(arguments) }),
        ["internal", "agent"] => {
            return match arguments {
                [configuration] => Ok(Command::Agent { configuration: path(configuration).into() }),
                _ => Err(invalid()),
            };
        }
        ["internal", "agent-list"] | ["--list", "internal", "agent-list"] => {
            return match arguments {
                [configuration] => Ok(Command::AgentList { configuration: path(configuration).into() }),
                _ => Err(invalid()),
            };
        }
        ["forge", _] | ["internal", "forge-child"] => {
            let legacy = match words {
                ["forge", "fetch"] => &forge::FETCH,
                ["forge", "prepare"] => &forge::PREPARE,
                ["forge", "run"] => &forge::RUN,
                ["forge", "remove"] => &forge::REMOVE,
                ["forge", "source"] => &forge::SOURCE,
                ["forge", "sign-in"] => &forge::SIGN_IN,
                ["internal", "forge-child"] => &forge::FORGE_CHILD,
                _ => unreachable!("the table dispatches forge commands"),
            };
            return temper_engine_shell::forge::configure(legacy, arguments, environment, working).map(|command| {
                match command {
                    forge::Command::Forge { directories, arguments, ssl_cert_file, environment } => {
                        Command::Forge { directories, arguments, ssl_cert_file, environment }
                    }
                    forge::Command::ForgeChild { parent, signal, program, arguments } => {
                        Command::ForgeChild { parent, signal, program, arguments }
                    }
                }
            });
        }
        _ => {}
    }
    let (directories, rest) = directories::resolve(arguments, environment, working).map_err(|why| why.to_string())?;
    let rest = os(&rest);
    let (rest, record, confine) = if matches!(words, ["serve"] | ["internal", "serve"]) {
        let record = rest.iter().filter(|word| *word == "--record").count();
        let confine = rest.iter().filter(|word| *word == "--confine").count();
        if record > 1 || confine > 1 {
            return Err(invalid());
        }
        let rest = rest.into_iter().filter(|word| word != "--record" && word != "--confine").collect::<Vec<_>>();
        (rest, record == 1, confine == 1)
    } else {
        (rest, false, false)
    };
    match words {
        ["init"] if rest.is_empty() => Ok(Command::Init { directories, boxed: false }),
        ["init"] if rest == ["--box"] => Ok(Command::Init { directories, boxed: true }),
        ["serve"] if rest.is_empty() => {
            Ok(Command::Serve { directories, boxed: false, record, confine, first_link: FirstLink::Drawn })
        }
        ["internal", "serve"] if rest == ["--box"] => {
            Ok(Command::Serve { directories, boxed: true, record, confine, first_link: FirstLink::Drawn })
        }
        ["internal", "serve"] if rest == ["--box", "--no-first-link"] || rest == ["--no-first-link", "--box"] => {
            Ok(Command::Serve { directories, boxed: true, record, confine, first_link: FirstLink::Absent })
        }
        ["internal", "fetch-ripgrep"] if rest.is_empty() => Ok(Command::FetchRipgrep { directories }),
        ["program-login"] if rest.len() == 1 => Ok(Command::ProgramLogin { directories, name: rest[0].clone() }),
        _ => Err(invalid()),
    }
}

pub fn run(
    command: Command,
    environment: &[EnvironmentEntry],
    working: &[u8],
    run_as: &[u8],
    version: &'static str,
    commit: &'static str,
) -> Result<u8, String> {
    run_with_stdout(command, environment, working, run_as, version, commit, Playground::Whiteboard, |text| {
        print!("{text}");
    })
}

#[expect(clippy::too_many_arguments, reason = "the composition names its playground separately from process facts")]
fn run_with_stdout(
    command: Command,
    environment: &[EnvironmentEntry],
    working: &[u8],
    run_as: &[u8],
    version: &'static str,
    commit: &'static str,
    playground: Playground,
    stdout: impl FnOnce(&str),
) -> Result<u8, String> {
    let exit = match command {
        Command::ConfigUpgrade { directories } => return print_config_upgrade(&directories, stdout),
        Command::Upgrade { directories, request } => {
            return upgrade::run(&directories, &request);
        }
        Command::Checkpoint { directories, request } => {
            let (mut service, deployment) =
                upgrade::prepare(&directories).map_err(|why| prefixed("temper-box checkpoint", &why))?;
            service.engine_component().build_name(commit);
            return temper_engine_shell::checkpoint::run_prepared(
                "temper-box",
                &directories,
                &request,
                environment,
                working,
                service,
                &deployment,
            );
        }
        Command::Restore { directories, name } => {
            let (mut service, deployment) =
                upgrade::prepare(&directories).map_err(|why| prefixed(&format!("{} restore", TABLE.binary), &why))?;
            service.engine_component().build_name(commit);
            return temper_engine_shell::restore::run_prepared(TABLE.binary, &directories, name, service, &deployment);
        }
        Command::Overview => {
            stdout(&TABLE.help());
            return Ok(0);
        }
        Command::Versions => {
            stdout(&temper_engine_shell::versions());
            return Ok(0);
        }
        Command::Version => {
            stdout(&skein_shell::Table { version, commit, ..TABLE }.version_line());
            return Ok(0);
        }
        Command::Claude { program, arguments } => return Ok(claude_code::run(&program, &arguments, environment)),
        Command::Relay | Command::ProgramChild => unreachable!("smith modes are dispatched by main"),
        Command::Usage(row) => {
            stdout(&TABLE.command_help(row));
            return Ok(0);
        }
        Command::Init { directories, boxed } => {
            return init::run(&directories, boxed, environment).map_err(|why| prefixed("temper init", &why));
        }
        Command::Serve { directories, boxed, record, confine, first_link } => {
            let invocation = serve::Invocation { boxed, record, confine, first_link };
            serve::run("temper-box", environment, working, &directories, invocation, commit, playground)?
        }
        Command::BoxFakeBackends { directories, bundle, scripts, strict, echo, front, record, confine } => {
            dispatch_box(fake_backends::run(
                &directories,
                &fake_backends::Options { bundle, scripts, strict },
                echo,
                front,
                record,
                confine,
                environment,
            ))?
        }
        Command::Box { directories, echo, front, record, confine } => {
            return box_status(box_command::run(&directories, echo, front, record, confine, environment));
        }
        Command::Agent { configuration } => {
            return temper_agent_shell::run(
                "temper internal agent",
                &configuration,
                environment,
                &Ok(path(working).into()),
            );
        }
        Command::AgentList { configuration } => {
            return temper_agent_shell::list("temper internal agent-list", &configuration);
        }
        Command::FetchRipgrep { directories } => return ripgrep::fetch(&directories, environment),
        Command::ProgramLogin { directories, name } => {
            return program_login::run(&directories, &name, environment);
        }
        Command::Fake { arguments } => return fake::run(&arguments, playground),
        Command::FakeCheck { directories, check } => return Ok(fake::check::run(&directories, &check)),
        Command::FakeGit { arguments } => return Ok(fake::git::run(&arguments, run_as, environment, working)),
        Command::ForgeChild { parent, signal, program, arguments } => {
            return forge::command("temper", forge::Command::ForgeChild { parent, signal, program, arguments });
        }
        Command::Forge { directories, arguments, ssl_cert_file, environment } => {
            return forge::command(
                "temper-box",
                forge::Command::Forge { directories, arguments, ssl_cert_file, environment },
            );
        }
        Command::Help { request } => {
            stdout(&help::answer(&request)?);
            return Ok(0);
        }
        Command::Ctl { arguments } => return Ok(ctl::run(&arguments, environment, version, commit, &Clock::new())),
        Command::Open { arguments } => return Ok(open::run(&arguments, &Clock::new())),
    };
    Ok(exit_status(exit))
}

fn print_config_upgrade(directories: &Directories, stdout: impl FnOnce(&str)) -> Result<u8, String> {
    stdout(&temper_service_shell::config_upgrade::answer(
        TABLE.binary,
        directories,
        temper_config_shell::Shape::Standalone,
    )?);
    Ok(0)
}

fn box_status(result: Result<Exit, String>) -> Result<u8, String> {
    dispatch_box(result).map(exit_status)
}

fn exit_status(exit: Exit) -> u8 {
    match exit {
        Exit::Code(code) => code,
        Exit::Signal(_) => 1,
    }
}
fn path(bytes: &[u8]) -> &Path {
    Path::new(std::ffi::OsStr::from_bytes(bytes))
}
pub use temper_engine_shell::serve::{bundle, github_logs, printed};
pub type Host = temper_service_shell::Host<Service>;
pub(crate) use temper_service_shell::{close, file_path, held_refusal, listeners_refusal};
/// Prepare the standalone service from its document, returning descriptor ownership
/// to the caller so a checked start can be discarded without retaining roots.
pub fn prepare(
    environment: &[EnvironmentEntry],
    working: &[u8],
    directories: &Directories,
    bytes: &[u8],
    owned: &mut Vec<Fd>,
) -> Result<Service, String> {
    prepare_with_store(environment, working, directories, bytes, owned).map(|(service, _)| service)
}
fn prepare_with_store(
    environment: &[EnvironmentEntry],
    working: &[u8],
    directories: &Directories,
    bytes: &[u8],
    owned: &mut Vec<Fd>,
) -> Result<(Service, Box<[u8]>), String> {
    serve::prepare_with_store(
        "temper",
        environment,
        working,
        directories,
        bytes,
        owned,
        true,
        &temper_config_shell::Programs::default(),
        &temper_config_shell::Reach::default(),
    )
}
/// The kernel operations a standalone start keeps in flight at most (its ring's size),
/// derived without retaining its descriptors.
pub fn operations_in(
    environment: &[EnvironmentEntry],
    working: &[u8],
    directories: &Directories,
    config: &[u8],
) -> Result<u32, String> {
    serve::operations_in("temper", environment, working, directories, config)
}
/// The same for a boxed start.
pub fn boxed_operations_in(
    environment: &[EnvironmentEntry],
    working: &[u8],
    directories: &Directories,
    config: &[u8],
) -> Result<u32, String> {
    serve::boxed_operations_in("temper", environment, working, directories, config)
}
pub fn prepare_in(
    environment: &[EnvironmentEntry],
    working: &[u8],
    directories: &Directories,
) -> Result<Service, String> {
    serve::prepare_in("temper", environment, working, directories)
}
/// Prepare an in-process world's service with the supplied defaults.
/// A world's typed seed configuration, after the same checked document start.
pub fn prepare_in_with_projects(
    environment: &[EnvironmentEntry],
    working: &[u8],
    directories: &Directories,
    given: &temper_service::stock::Given,
    projects: &[jig_protocol_config::Project],
) -> Result<Service, String> {
    serve::prepare_in_with_projects("temper", environment, working, directories, given, projects)
}
pub fn prepare_in_with(
    environment: &[EnvironmentEntry],
    working: &[u8],
    directories: &Directories,
    given: &service::stock::Given,
) -> Result<Service, String> {
    serve::prepare_in_with("temper", environment, working, directories, given)
}
/// A world supplies its fake agent through typed startup facts, never a document.
pub fn prepare_in_with_program(
    environment: &[EnvironmentEntry],
    working: &[u8],
    directories: &Directories,
    given: &service::stock::Given,
    program: Option<&std::path::Path>,
) -> Result<Service, String> {
    serve::prepare_in_with_program("temper", environment, working, directories, given, program)
}
/// The same for an in-process world's service, with the supplied defaults.
pub fn operations_in_with(
    environment: &[EnvironmentEntry],
    working: &[u8],
    directories: &Directories,
    config: &[u8],
    given: &service::stock::Given,
) -> Result<u32, String> {
    serve::operations_in_with("temper", environment, working, directories, config, given)
}
/// The effective user's login (protocol/setup/init.md, 5); macOS users need not appear in passwd.
pub(crate) fn login(user: u32) -> Result<Box<[u8]>, String> {
    skein_shell::login(user)
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod box_tests {
    use super::{Command, FirstLink, configure_with};

    fn configure_serve(words: &[&str], flags: &[&str]) -> Result<Command, String> {
        let args = words
            .iter()
            .chain(flags)
            .copied()
            .chain(["--config", "/c", "--data", "/d", "--cache", "/k"])
            .map(|word| Box::from(word.as_bytes()))
            .collect::<Vec<_>>();
        configure_with(&args, &[], b"/")
    }

    #[test]
    fn serve_switches_are_carried_to_the_command() {
        for (boxed, record, confine) in
            [(false, false, false), (false, true, true), (true, false, false), (true, true, true)]
        {
            let words: &[&str] = if boxed { &["internal", "serve"] } else { &["serve"] };
            let mut flags = Vec::new();
            if boxed {
                flags.push("--box");
            }
            if record {
                flags.push("--record");
            }
            if confine {
                flags.push("--confine");
            }
            let Command::Serve { boxed: found, record: found_record, confine: found_confine, first_link, .. } =
                configure_serve(words, &flags).expect("serve arguments")
            else {
                panic!("serve command");
            };
            assert_eq!(found, boxed);
            assert_eq!(found_record, record);
            assert_eq!(found_confine, confine);
            assert_eq!(first_link, FirstLink::Drawn);
        }
    }

    #[test]
    fn boxed_serve_accepts_no_first_link() {
        for (flags, record, confine) in [
            (&["--box", "--no-first-link"][..], false, false),
            (&["--confine", "--no-first-link", "--box", "--record"][..], true, true),
        ] {
            let Command::Serve { boxed, record: found_record, confine: found_confine, first_link, .. } =
                configure_serve(&["internal", "serve"], flags).expect("boxed serve arguments")
            else {
                panic!("serve command");
            };
            assert_eq!((boxed, found_record, found_confine, first_link), (true, record, confine, FirstLink::Absent));
        }
    }

    #[test]
    fn no_first_link_requires_box_and_cannot_repeat() {
        for (words, flags, error) in [
            (&["serve"][..], &["--no-first-link"][..], "temper-box serve: invalid arguments"),
            (&["internal", "serve"][..], &["--no-first-link"][..], "temper-box internal serve: invalid arguments"),
            (
                &["internal", "serve"][..],
                &["--box", "--no-first-link", "--no-first-link"][..],
                "temper-box internal serve: invalid arguments",
            ),
        ] {
            let refusal = configure_serve(words, flags).expect_err("invalid no-first-link flag");
            assert_eq!(refusal.lines().next(), Some(error));
        }
    }

    #[test]
    fn boxed_serve_refuses_the_removed_start_flag() {
        let refusal = configure_serve(&["internal", "serve"], &["--box", "--fixed\x2dstart", "1767690000,7"])
            .expect_err("removed flag");
        assert_eq!(refusal.lines().next(), Some("temper-box internal serve: invalid arguments"));
    }

    #[test]
    fn serve_refuses_unknown_or_repeated_flags() {
        for flags in
            [&["--other"][..], &["--box", "--box"][..], &["--record", "--record"][..], &["--confine", "--confine"][..]]
        {
            assert!(configure_serve(&["serve"], flags).is_err());
        }
    }
}

/// The box's ending, preserving its public call path.
#[must_use]
pub fn service_ending(
    end: Option<&temper_service::End>,
    output_failed: bool,
    directories: &Directories,
    store: &[u8],
    unsettled: &[temper_service::Unsettled],
) -> (String, u8) {
    lines::ending_with_binary("temper", end, output_failed, directories, store, unsettled)
}

#[cfg(test)]
mod worker_lines_tests;

/// Prepare a world's agent program and typed project seeds together.
pub fn prepare_in_with_program_and_projects(
    environment: &[EnvironmentEntry],
    working: &[u8],
    directories: &Directories,
    given: &temper_service::stock::Given,
    program: Option<&std::path::Path>,
    projects: &[jig_protocol_config::Project],
) -> Result<Service, String> {
    serve::prepare_in_with_inputs("temper", environment, working, directories, given, program, projects)
}
