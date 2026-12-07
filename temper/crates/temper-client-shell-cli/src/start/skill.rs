//! Offline skill arguments and startup root (temper/docs/design/client/ctl/command-line.md, 1.1).
use super::path;
use crate::directory::copy::{SKILL_LEAF, Target, folder_failed};
use skein_io::kernel::{Error, Fd};
use std::{os::unix::ffi::OsStrExt, path::Path};
use temper_shell::{directories::EnvironmentEntry, table::CLAUDE_CONFIG_DIR};

const USAGE: &str = "usage: temper ctl skill [--for claude|codex | --out DIR]";

#[derive(Clone, Copy, Debug)]
pub enum Skill<'a> {
    Stdout,
    For(&'a [u8]),
    Out(&'a [u8]),
}

pub(super) fn parse<'a>(words: &[&'a [u8]]) -> Result<Skill<'a>, (u8, String)> {
    match words {
        [] => Ok(Skill::Stdout),
        [flag, value] if !value.is_empty() && !value.starts_with(b"--") => match *flag {
            b"--for" => Ok(Skill::For(value)),
            b"--out" => Ok(Skill::Out(value)),
            _ => Err((1, USAGE.into())),
        },
        _ => Err((1, USAGE.into())),
    }
}

pub(crate) struct Install {
    pub(crate) parent: Fd,
    pub(crate) target: Target,
}

pub(crate) fn prepare(
    skill: Skill<'_>,
    environment: &[EnvironmentEntry],
    mut open: impl FnMut(&Path) -> Result<Fd, Error>,
    mut close: impl FnMut(Fd),
) -> Result<Option<Install>, Box<[u8]>> {
    let folder = match skill {
        Skill::Stdout => return Ok(None),
        Skill::Out(folder) => Box::from(folder),
        Skill::For(program) => {
            folder(program, CLAUDE_CONFIG_DIR.value(environment), skein_shell::HOME.value(environment))?
        }
    };
    let slash = if folder.ends_with(b"/") { b"".as_slice() } else { b"/".as_slice() };
    let destination = [folder.as_ref(), slash, b"temper/", SKILL_LEAF].concat().into_boxed_slice();
    let mut ancestors: Vec<_> = path(&destination).ancestors().skip(1).collect();
    let mut parent = None;
    // Resolve every existing prefix through the host, including links outside the eventual root.
    // Starting at the first missing folder, the loop uses the same walk as charter copy.
    while let Some(folder) = ancestors.pop() {
        let prefix = if folder.as_os_str().is_empty() { Path::new(".") } else { folder };
        match open(prefix) {
            Ok(fd) => {
                if let Some(previous) = parent.replace(fd) {
                    close(previous);
                }
            }
            Err(Error::NotFound) if parent.is_some() => {
                ancestors.push(folder);
                break;
            }
            Err(error) => {
                if let Some(parent) = parent {
                    close(parent);
                }
                return Err(folder_failed(prefix.as_os_str().as_bytes(), &format!("{error:?}")).into_boxed_slice());
            }
        }
    }
    let components = ancestors
        .iter()
        .map(|folder| {
            Box::from(folder.components().next_back().expect("missing folder has a name").as_os_str().as_bytes())
        })
        .collect();
    let target = Target::skill(destination, components);
    Ok(Some(Install { parent: parent.expect("startup anchor was opened"), target }))
}

/// The named program's folder of skills. An empty variable is unset.
/// The error is ctl's diagnostic without the `temper ctl: ` prefix or line end.
pub(crate) fn folder(
    program: &[u8],
    claude_config_dir: Option<&[u8]>,
    home: Option<&[u8]>,
) -> Result<Box<[u8]>, Box<[u8]>> {
    let (base, suffix) = match program {
        b"claude" => match claude_config_dir {
            Some(path) if !path.is_empty() => {
                if !path.starts_with(b"/") {
                    return Err(Box::from(b"skill: CLAUDE_CONFIG_DIR is not an absolute path".as_slice()));
                }
                (path, b"skills".as_slice())
            }
            Some(_) | None => (required_home(home)?, b".claude/skills".as_slice()),
        },
        b"codex" => (required_home(home)?, b".agents/skills".as_slice()),
        name => {
            return Err([b"skill: no program ".as_slice(), name, b"; --for takes claude or codex"]
                .concat()
                .into_boxed_slice());
        }
    };
    let slash = if base.ends_with(b"/") { b"".as_slice() } else { b"/".as_slice() };
    Ok([base, slash, suffix].concat().into_boxed_slice())
}

fn required_home(home: Option<&[u8]>) -> Result<&[u8], Box<[u8]>> {
    match home {
        Some(path) if path.starts_with(b"/") => Ok(path),
        Some(path) if !path.is_empty() => Err(Box::from(b"skill: HOME is not an absolute path".as_slice())),
        Some(_) | None => Err(Box::from(b"skill: HOME is not set; name the folder with --out DIR".as_slice())),
    }
}

pub(super) fn open_root(path: &Path) -> Result<Fd, Error> {
    skein_shell::open_root(path).map_err(|errno| match errno {
        libc::ENOENT => Error::NotFound,
        libc::ENOTDIR => Error::NotADirectory,
        libc::EACCES | libc::EPERM => Error::Permission,
        libc::ELOOP => Error::TooManyLinks,
        libc::ENAMETOOLONG => Error::NameTooLong,
        libc::EMFILE | libc::ENFILE => Error::TooManyOpenFiles,
        libc::EINVAL => Error::InvalidArgument,
        libc::ENOBUFS | libc::ENOMEM => Error::NoBufferSpace,
        other => Error::Other(other),
    })
}
