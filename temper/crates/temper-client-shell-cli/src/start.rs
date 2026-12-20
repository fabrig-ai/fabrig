//! `ctl`'s start, which `temper ctl` and `temper-box ctl` run.
use crate::{
    arguments::{self, Class},
    bound::BoundDirectory,
    host::{Invocation, OneShot, Startup},
    mcp::Stdio,
};
use skein_io::kernel::{Exit, Fd};
use skein_lib::Duration;
use skein_shell::{Clock, Config, Host, Kernel};
use std::{
    ffi::OsString,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
};
use temper_client_tools::{
    jig::call::{self, Parsed, Value},
    limits::MCP_WAIT_DEFAULT,
};
use temper_shell::directories::{EnvironmentEntry, state_home};

pub mod skill;
pub use skill::Skill;

#[derive(Debug)]
pub enum Command<'a> {
    Tool { directory: Option<&'a [u8]>, parsed: Parsed },
    Skill(Skill<'a>),
    Mcp { directory: &'a [u8], wait_most: Duration },
}

pub fn parse<'a>(words: &[&'a [u8]]) -> Result<Command<'a>, String> {
    parse_with_status(words).map_err(|(_, text)| text)
}

pub(crate) fn parse_with_status<'a>(words: &[&'a [u8]]) -> Result<Command<'a>, (u8, String)> {
    let (directory, words) = match words.split_first() {
        Some((word, flags)) if *word == b"skill" => return skill::parse(flags).map(Command::Skill),
        Some((word, _)) if *word == b"help" => (None, words),
        Some((directory, words)) => (Some(*directory), words),
        None => return Err((1, String::from_utf8_lossy(temper_client_tools::table::USAGE).into_owned())),
    };
    let parsed = arguments::parse(words).map_err(|why| {
        let size = words.iter().map(|word| word.len()).sum::<usize>() + 256;
        let mut out = skein_lib::Writer::new(size);
        temper_client_tools::table::refusal(why, words, &mut out).expect("usage fits");
        let mut exact = skein_lib::Writer::new(out.written());
        temper_client_tools::table::refusal(why, words, &mut exact).expect("measured usage");
        (arguments::usage_status(why), String::from_utf8_lossy(&exact.finish()).into_owned())
    })?;
    if let Parsed::Call { call, .. } = &parsed
        && arguments::class(call) == arguments::Class::Mcp
    {
        let wait_most = match call::value(call, 0) {
            Some(Value::Duration(most)) => *most,
            None => MCP_WAIT_DEFAULT,
            Some(_) => unreachable!("checked --wait-most"),
        };
        return Ok(Command::Mcp { directory: directory.expect("mcp follows DIRECTORY"), wait_most });
    }
    Ok(Command::Tool { directory, parsed })
}

pub(crate) fn classify_directory(
    directory: &Path,
    state: Option<PathBuf>,
    class: Option<Class>,
) -> Result<Option<BoundDirectory>, String> {
    let bound = BoundDirectory::classify(directory, state)?;
    if bound.is_some()
        && let Some(why) = class.and_then(Class::box_refusal)
    {
        return Err(why.into());
    }
    Ok(bound)
}

fn start_tool(
    directory: Option<&[u8]>,
    parsed: Parsed,
    environment: &[EnvironmentEntry],
    clock: &Clock,
) -> Result<u8, String> {
    let class = match &parsed {
        Parsed::Call { call, .. } => Some(arguments::class(call)),
        Parsed::File { .. } => None,
    };
    let selection = directory.filter(|_| class.is_none()).map(path);
    let bound = match (directory, class) {
        (Some(directory), Some(class)) => classify_directory(path(directory), state_home(environment), Some(class))?,
        _ => None,
    };
    let offline = matches!(class, Some(Class::Help | Class::SettingsUpgrade));
    let mut owned = Vec::new();
    let result = (|| {
        let (parent, directory) = if let Some(directory) = directory.filter(|_| !offline && bound.is_none()) {
            let (root, leaf) = directory_parent(directory, &mut owned)?;
            (Some(root), Some(leaf))
        } else {
            (None, None)
        };
        let file_parent = open_file_parent(&parsed)?;
        owned.extend(file_parent);
        let mut text_files = Vec::new();
        for (index, directory) in arguments::text_files(&parsed) {
            let root =
                skein_shell::open_root(path(&directory)).map_err(|errno| format!("FILE parent: errno {errno}"))?;
            owned.push(root);
            text_files.push((index, root));
        }
        let startup = startup(parent, file_parent, &mut owned)?;
        let invocation = Invocation { directory, parsed };
        if let Some(bound) = bound {
            let mut host =
                OneShot::for_box(invocation, startup, text_files, bound).map_err(|_| "client limits refused")?;
            drive_selected(&mut host, clock, &mut owned)
        } else {
            let mut host =
                OneShot::with_text_files(invocation, startup, text_files).map_err(|_| "client limits refused")?;
            if let Some(path) = selection {
                host.classify_after_decode(path, state_home(environment));
                drive_selected(&mut host, clock, &mut owned)
            } else {
                drive(&mut host, clock, &mut owned)
            }
        }
    })();
    close(owned);
    result
}

fn open_file_parent(parsed: &Parsed) -> Result<Option<Fd>, String> {
    use arguments::FileParent;
    arguments::file_parent(parsed)
        .map(|parent| match parent {
            FileParent::File(directory) => skein_shell::open_root(path(&directory)),
            FileParent::Copy(anchor) => {
                #[cfg(target_os = "linux")]
                let open = skein_shell::open_path_root;
                #[cfg(target_os = "macos")]
                let open = skein_shell::open_root;
                open(path(&anchor))
            }
        })
        .transpose()
        .map_err(|errno| format!("FILE parent: errno {errno}"))
}

fn start_skill(
    form: Skill<'_>,
    environment: &[EnvironmentEntry],
    version: &str,
    commit: &str,
    clock: &Clock,
) -> Result<u8, String> {
    let text = temper_docs::skill::text(version, commit);
    let mut owned = Vec::new();
    let result = (|| {
        let mut host = if matches!(form, Skill::Stdout) {
            OneShot::skill(startup(None, None, &mut owned)?, text)
        } else {
            use std::os::fd::IntoRawFd;
            let install = skill::prepare(form, environment, text, skill::Policy::Explicit)?
                .expect("an install form names a destination");
            install.recheck_anchor()?;
            let parent = Fd::new(install.parent.into_raw_fd());
            owned.push(parent);
            let startup = startup(None, Some(parent), &mut owned)?;
            OneShot::install_skill(startup.call_startup(), Some(startup), install.copy)
        }
        .map_err(|_| "client limits refused")?;
        drive(&mut host, clock, &mut owned)
    })();
    close(owned);
    result
}

fn start_mcp(
    directory: &[u8],
    wait_most: Duration,
    environment: &[EnvironmentEntry],
    version: &str,
    clock: &Clock,
) -> Result<u8, String> {
    classify_directory(path(directory), state_home(environment), Some(Class::Mcp))?;
    let mut owned = Vec::new();
    let result = (|| {
        let (parent, leaf) = directory_parent(directory, &mut owned)?;
        let startup = startup(Some(parent), None, &mut owned)?;
        let mut host = Stdio::new(startup, leaf, wait_most, version.as_bytes())
            .map_err(|why| format!("MCP tool definitions refused: {why:?}"))?;
        drive(&mut host, clock, &mut owned)
    })();
    close(owned);
    result
}

fn directory_parent(directory: &[u8], owned: &mut Vec<Fd>) -> Result<(Fd, Box<[u8]>), String> {
    let path = path(directory);
    let leaf = path.file_name().ok_or("DIRECTORY requires a last component")?;
    let parent = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let root = skein_shell::open_root(parent).map_err(|errno| format!("DIRECTORY parent: errno {errno}"))?;
    owned.push(root);
    Ok((root, leaf.as_bytes().into()))
}

fn startup(parent: Option<Fd>, file_parent: Option<Fd>, owned: &mut Vec<Fd>) -> Result<Startup, String> {
    let seed = skein_shell::seed().map_err(|errno| format!("random seed: errno {errno}"))?;
    let signals = skein_shell::open_termination_signals().map_err(|errno| format!("signals: errno {errno}"))?;
    owned.push(signals);
    Ok(Startup {
        parent,
        file_parent,
        stdin: Fd::new(0),
        stdout: Fd::new(1),
        stderr: Fd::new(2),
        signals,
        user: skein_shell::effective_user(),
        seed,
    })
}

fn drive(host: &mut impl Host, clock: &Clock, owned: &mut Vec<Fd>) -> Result<u8, String> {
    let mut kernel = Kernel::open(Config { operations: host.operations() }).map_err(|why| why.to_string())?;
    owned.clear();
    Ok(exit_code(skein_shell::drive(&mut kernel, clock, host)))
}

fn drive_selected(host: &mut OneShot, clock: &Clock, owned: &mut Vec<Fd>) -> Result<u8, String> {
    let mut kernel = Kernel::open(Config { operations: host.operations() }).map_err(|why| why.to_string())?;
    owned.clear();
    crate::box_session::drive_bound(host, &mut kernel, clock).map(exit_code)
}

fn exit_code(exit: Exit) -> u8 {
    match exit {
        Exit::Code(code) => code,
        Exit::Signal(_) => 1,
    }
}

#[must_use]
pub fn run(arguments: &[OsString], environment: &[EnvironmentEntry], version: &str, commit: &str, clock: &Clock) -> u8 {
    let words: Vec<_> = arguments.iter().map(|word| word.as_bytes()).collect();
    let call = match parse_with_status(&words) {
        Ok(call) => call,
        Err((status, why)) => {
            eprintln!("temper ctl: {why}");
            return status;
        }
    };
    let result = match call {
        Command::Tool { directory, parsed } => start_tool(directory, parsed, environment, clock),
        Command::Skill(form) => start_skill(form, environment, version, commit, clock),
        Command::Mcp { directory, wait_most } => start_mcp(directory, wait_most, environment, version, clock),
    };
    match result {
        Ok(code) => code,
        Err(why) => {
            eprintln!("temper ctl: {why}");
            1
        }
    }
}

fn path(bytes: &[u8]) -> &Path {
    Path::new(std::ffi::OsStr::from_bytes(bytes))
}

fn close(owned: Vec<Fd>) {
    for fd in owned {
        skein_shell::close_startup_fd(fd);
    }
}

#[cfg(all(test, target_os = "linux"))]
#[test]
fn absolute_copy_anchors_do_not_open_root_for_reading() {
    for tool in [b"charter".as_slice(), b"way"] {
        let parsed = arguments::parse(&[tool, b"copy", b"example", b"--into", b"/work/project"]).expect("copy call");
        let fd = open_file_parent(&parsed)
            .expect("open the copy anchor without directory read access")
            .expect("copy anchor");
        let flags = skein_shell::testing::system::status_flags(fd.raw());
        skein_shell::close_startup_fd(fd);
        assert_ne!(flags.expect("anchor descriptor flags") & libc::O_PATH, 0, "{tool:?}");
    }
}

#[cfg(test)]
#[test]
fn a_stop_without_a_reason_is_usage_exit_two() {
    let (status, why) = parse_with_status(&[b"unused", b"task", b"stop", b"41"]).unwrap_err();
    assert_eq!(status, 2);
    assert!(why.contains("REASON"), "{why}");
}

#[cfg(test)]
#[test]
fn chat_start_refuses_way_before_a_directory_opens() {
    for template in [&[][..], &[b"--template".as_slice(), b"ask-temper"][..]] {
        let mut argv: Vec<&[u8]> =
            vec![b"unused", b"chat", b"start", b"--project", b"shop", b"hello", b"--key", b"chat"];
        argv.extend_from_slice(template);
        argv.extend_from_slice(&[b"--way", b"pair"]);
        let (status, why) = parse_with_status(&argv).unwrap_err();
        assert_eq!(status, 1);
        assert_eq!(why, "chat start takes no --way: a chat's exits are the project's ways");
    }
}
