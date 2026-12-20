//! Skill preflight and installation.
use super::path;
use crate::{
    directory::copy::{Copy as FileCopy, SKILL_LEAF, Target, folder_failed},
    host::{CallStartup, OneShot},
};
use rustix::fs::{self, AtFlags, FileType, Mode, OFlags};
use skein_io::{
    digest::Digest,
    file::Expect,
    kernel::{Error, Fd},
};
use skein_lib::sha256::Sha256;
use skein_shell::Clock;
use std::{
    fs::File,
    io::{self, Read},
    os::{
        fd::{AsRawFd, IntoRawFd, OwnedFd},
        unix::ffi::OsStrExt,
    },
    path::{Path, PathBuf},
};
use temper_docs::skill::{BoundRefusal, MAX_BYTES};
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

/// A rendered bound skill and its preflight expectation. Holds the checked
/// ancestor open, but holds no skill lock while the caller signs in.
#[must_use]
pub struct BoundInstall {
    prepared: Prepared,
}

impl BoundInstall {
    /// Where the installed skill will be visible, in the program's spelling.
    #[must_use]
    pub fn path(&self) -> &Path {
        path(self.prepared.copy.target.path())
    }

    /// Check the destination again under its lock, then publish. Prints nothing.
    pub fn install(self, clock: &Clock) -> Result<(), String> {
        self.prepared.recheck_anchor()?;
        let mut kernel = skein_shell::Kernel::open(skein_shell::Config {
            operations: crate::host::operations(&crate::limits::native().io),
        })
        .map_err(|why| why.to_string())?;
        let seed = skein_shell::seed().map_err(|errno| format!("random seed: errno {errno}"))?;
        self.publish(&mut kernel, clock, seed)
    }

    fn publish(self, kernel: &mut skein_shell::Kernel, clock: &Clock, seed: u64) -> Result<(), String> {
        let Prepared { parent, copy, .. } = self.prepared;
        let mut host = bound_install_host(copy, Fd::new(parent.as_raw_fd()), seed)?;
        let _owned_by_host = parent.into_raw_fd();
        let _exit = skein_shell::drive(kernel, clock, &mut host);
        bound_install_result(&mut host)
    }

    #[cfg(test)]
    pub(crate) fn install_scripted(
        self,
        mut disk: crate::tests::fixtures::charter::Case,
    ) -> Result<crate::tests::fixtures::charter::Case, String> {
        self.prepared.recheck_anchor()?;
        let parent = disk.open_startup(&self.prepared.anchor).map_err(|why| format!("{why:?}"))?;
        let host = bound_install_host(self.prepared.copy, parent, 0)?;
        let mut frame = crate::tests::fixtures::Frame::with_host(host, false, false);
        frame.charter = Some(disk);
        frame.drain();
        bound_install_result(&mut frame.host)?;
        Ok(frame.charter.take().expect("scripted skill destination"))
    }
}

fn bound_install_host(copy: FileCopy, parent: Fd, seed: u64) -> Result<OneShot, String> {
    let startup = CallStartup { parent: None, file_parent: Some(parent), user: skein_shell::effective_user(), seed };
    OneShot::install_skill(startup, None, copy).map_err(|_| "client limits refused".into())
}

fn bound_install_result(host: &mut OneShot) -> Result<(), String> {
    let result = host.take_value();
    if result.status == 0 {
        return Ok(());
    }
    let body = result.stderr.strip_prefix(b"temper ctl: ").unwrap_or(&result.stderr);
    let body = body.strip_suffix(b"\n").unwrap_or(body);
    Err(diagnostic(body))
}

/// Resolve the program folder and check the skill without making any directory
/// or replacing any file. The caller must pass the prospective bound directory.
pub fn preflight_bound(
    program: &[u8],
    environment: &[EnvironmentEntry],
    version: &str,
    commit: &str,
    directory: &Path,
    key: &str,
    replace: bool,
) -> Result<BoundInstall, String> {
    let bytes = bound_text(version, commit, directory, key)?;
    let policy = Policy::bound(key, replace);
    let prepared = prepare(Skill::For(program), environment, bytes, policy)?.expect("a program has a destination");
    Ok(BoundInstall { prepared })
}

pub(crate) fn bound_text(version: &str, commit: &str, directory: &Path, key: &str) -> Result<Box<[u8]>, String> {
    let directory = directory.to_str().ok_or("skill: the Box ctl directory cannot be represented safely")?;
    temper_docs::skill::bound_text(version, commit, directory, key).map_err(|why| {
        match why {
            BoundRefusal::Path => "skill: the Box ctl directory cannot be represented safely",
            BoundRefusal::Key => "skill: invalid Box binding key",
            BoundRefusal::Size => "skill: the Box ctl directory does not fit the skill",
        }
        .into()
    })
}

pub(super) struct Prepared {
    pub(super) parent: OwnedFd,
    pub(super) copy: FileCopy,
    anchor: PathBuf,
}

impl Prepared {
    pub(super) fn recheck_anchor(&self) -> Result<(), String> {
        let held = fs::fstat(&self.parent).ok();
        let visible = fs::stat(&self.anchor).ok();
        if let (Some(held), Some(visible)) = (held, visible)
            && (held.st_dev, held.st_ino) == (visible.st_dev, visible.st_ino)
        {
            return Ok(());
        }
        Err(diagnostic(&self.copy.target.conflict()))
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Policy<'a> {
    Explicit,
    SameBinding(&'a str),
}

impl<'a> Policy<'a> {
    pub(crate) fn bound(key: &'a str, replace: bool) -> Self {
        if replace { Self::Explicit } else { Self::SameBinding(key) }
    }
}

pub(super) fn prepare(
    form: Skill<'_>,
    environment: &[EnvironmentEntry],
    bytes: Box<[u8]>,
    policy: Policy<'_>,
) -> Result<Option<Prepared>, String> {
    let Some((parent, target)) = resolve(form, environment, open_anchor, drop).map_err(|why| diagnostic(&why))? else {
        return Ok(None);
    };
    let anchor = path(target.path())
        .ancestors()
        .nth(target.missing_folders().saturating_add(1))
        .expect("an anchor precedes the remaining folders and file");
    let anchor = if anchor.as_os_str().is_empty() { Path::new(".") } else { anchor }.to_owned();
    // If the walk is already at the skill directory, the copy locks this fd itself.
    // Reopen the held directory, not its spelling, so the lock is on the checked inode.
    #[cfg(target_os = "linux")]
    let parent = if target.complete_parent() {
        fs::openat(&parent, ".", OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC, Mode::empty()).map_err(
            |error| {
                diagnostic(&folder_failed(
                    anchor.as_os_str().as_bytes(),
                    &format!("{:?}", open_error(error.raw_os_error())),
                ))
            },
        )?
    } else {
        parent
    };
    let copy = checked(target, bytes, || inspect(&parent, policy)).map_err(|why| diagnostic(&why))?;
    Ok(Some(Prepared { parent, copy, anchor }))
}

pub(crate) fn resolve<T>(
    skill: Skill<'_>,
    environment: &[EnvironmentEntry],
    mut open: impl FnMut(&Path) -> Result<T, Error>,
    mut close: impl FnMut(T),
) -> Result<Option<(T, Target)>, Box<[u8]>> {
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
    Ok(Some((parent.expect("startup anchor was opened"), target)))
}

pub(crate) enum InspectError {
    Conflict,
    NonRegular(Error),
    Kernel(io::Error),
}

pub(crate) fn checked(
    target: Target,
    bytes: Box<[u8]>,
    inspect: impl FnOnce() -> Result<Expect, InspectError>,
) -> Result<FileCopy, Box<[u8]>> {
    let expected =
        if target.complete_parent() { inspect().map_err(|why| inspect_failed(&target, why))? } else { Expect::Absent };
    Ok(FileCopy { target, bytes, expected })
}

fn inspect_failed(target: &Target, why: InspectError) -> Box<[u8]> {
    let detail = match why {
        InspectError::Conflict => {
            return [
                target.path(),
                b" conflicts with this Box's skill; --replace-skill replaces this program's one Temper skill without changing either Box or signing out the other directory",
            ]
            .concat()
            .into_boxed_slice();
        }
        InspectError::NonRegular(error) => format!("{error:?}"),
        InspectError::Kernel(error) => {
            error.raw_os_error().map_or_else(|| error.to_string(), |errno| format!("{:?}", open_error(errno)))
        }
    };
    [target.path(), b" could not be written: ", detail.as_bytes()].concat().into_boxed_slice()
}

fn diagnostic(why: &[u8]) -> String {
    let mut line = String::new();
    for c in String::from_utf8_lossy(why).chars() {
        if c.is_control() {
            line.extend(c.escape_default());
        } else {
            line.push(c);
        }
    }
    line
}

fn inspect(parent: &OwnedFd, policy: Policy<'_>) -> Result<Expect, InspectError> {
    let leaf = std::ffi::OsStr::from_bytes(SKILL_LEAF);
    match fs::statat(parent, leaf, AtFlags::SYMLINK_NOFOLLOW) {
        Ok(stat) => match FileType::from_raw_mode(stat.st_mode) {
            FileType::RegularFile => {}
            FileType::Directory => return Err(InspectError::NonRegular(Error::IsADirectory)),
            FileType::Symlink => return Err(InspectError::NonRegular(Error::TooManyLinks)),
            FileType::Fifo
            | FileType::Socket
            | FileType::CharacterDevice
            | FileType::BlockDevice
            | FileType::Unknown => {
                return Err(InspectError::NonRegular(Error::InvalidArgument));
            }
        },
        Err(rustix::io::Errno::NOENT) => return Ok(Expect::Absent),
        Err(error) => return Err(InspectError::Kernel(error.into())),
    }
    let flags = OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::NOCTTY;
    let mut file =
        File::from(fs::openat(parent, leaf, flags, Mode::empty()).map_err(|e| InspectError::Kernel(e.into()))?);
    let stat = file.metadata().map_err(InspectError::Kernel)?;
    if !stat.is_file() {
        return Err(InspectError::NonRegular(Error::InvalidArgument));
    }
    inspect_contents(&mut file, stat.len(), policy)
}

pub(crate) fn inspect_contents(input: &mut impl Read, len: u64, policy: Policy<'_>) -> Result<Expect, InspectError> {
    match policy {
        Policy::Explicit => {
            // Hash the preflight bytes without allocating the size of an unknown file.
            // Read no more than its observed size, plus a byte to notice growth.
            if len > u64::MAX / 8 {
                return Err(InspectError::Kernel(io::Error::other("too large to check the previous skill")));
            }
            let mut input = input.take(len.saturating_add(1));
            let mut sha = Sha256::new();
            let mut count = 0_u64;
            let mut block = [0; 4096];
            loop {
                let size = input.read(&mut block).map_err(InspectError::Kernel)?;
                if size == 0 {
                    break;
                }
                count = count.saturating_add(skein_lib::len_u64(size));
                if count > len {
                    return Err(InspectError::Kernel(io::Error::other("size changed during skill preflight")));
                }
                sha.update(&block[..size]);
            }
            if count != len {
                return Err(InspectError::Kernel(io::Error::other("size changed during skill preflight")));
            }
            let mut words = [0; 4];
            for (word, bytes) in words.iter_mut().zip(sha.finish().as_chunks::<8>().0) {
                *word = u64::from_be_bytes(*bytes);
            }
            Ok(Expect::Digest(Digest(words)))
        }
        Policy::SameBinding(key) => {
            let cap = skein_lib::len_u64(MAX_BYTES);
            if len > cap {
                return Err(InspectError::Conflict);
            }
            let mut bytes = Vec::new();
            let _count = input.take(cap.saturating_add(1)).read_to_end(&mut bytes).map_err(InspectError::Kernel)?;
            if !temper_docs::skill::is_bound_to(&bytes, key) {
                return Err(InspectError::Conflict);
            }
            Ok(Expect::Digest(skein_io::digest::digest(&bytes)))
        }
    }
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

fn open_anchor(path: &Path) -> Result<OwnedFd, Error> {
    #[cfg(target_os = "linux")]
    let access = OFlags::PATH;
    #[cfg(target_os = "macos")]
    let access = OFlags::RDONLY;
    fs::open(path, access | OFlags::DIRECTORY | OFlags::CLOEXEC, Mode::empty())
        .map_err(|error| open_error(error.raw_os_error()))
}

fn open_error(errno: i32) -> Error {
    match errno {
        libc::ENOENT => Error::NotFound,
        libc::ENOTDIR => Error::NotADirectory,
        libc::EISDIR => Error::IsADirectory,
        libc::EACCES | libc::EPERM => Error::Permission,
        libc::ELOOP => Error::TooManyLinks,
        libc::ENAMETOOLONG => Error::NameTooLong,
        libc::EMFILE | libc::ENFILE => Error::TooManyOpenFiles,
        libc::EINVAL => Error::InvalidArgument,
        libc::ENOBUFS | libc::ENOMEM => Error::NoBufferSpace,
        other => Error::Other(other),
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use crate::tests::fixtures::skill::BINDING;
    use skein_lib::{FixedStart, Wall};
    use skein_scratch::Scratch;
    use skein_shell::{Backend, Config, Kernel};
    use std::{
        fs,
        os::unix::fs::{PermissionsExt, symlink},
    };

    #[test]
    fn absolute_skill_installs_through_a_search_only_linked_prefix() {
        let scratch = Scratch::new("skill-anchor");
        let ancestor = scratch.path().join("search-only");
        let config = scratch.path().join("claude");
        let directory = scratch.path().join("ctl");
        let alias = ancestor.join("config");
        fs::create_dir(&ancestor).expect("scratch ancestor");
        fs::create_dir(&config).expect("writable configuration directory");
        symlink(&config, &alias).expect("linked configuration directory");
        fs::set_permissions(&ancestor, fs::Permissions::from_mode(0o100)).expect("search-only ancestor");
        let environment = [(Box::from(b"CLAUDE_CONFIG_DIR".as_slice()), Box::from(alias.as_os_str().as_bytes()))];
        let clock = Clock::fixed(&FixedStart { wall: Wall::EPOCH, seed: 1 });
        let mut kernel = Kernel::open_on(
            Config { operations: crate::host::operations(&crate::limits::native().io) },
            Backend::Readiness,
        )
        .expect("readiness kernel");
        let leaf = "skills/temper/SKILL.md";
        for version in ["9.9.8", "9.9.9"] {
            let install = preflight_bound(b"claude", &environment, version, "abc123", &directory, BINDING, false)
                .expect("preflight traverses the searchable ancestor");
            assert_eq!(install.path(), alias.join(leaf));
            install.prepared.recheck_anchor().expect("the anchor still names the same directory");
            install.publish(&mut kernel, &clock, 1).expect("install locks and publishes on the real filesystem");
            let expected = bound_text(version, "abc123", &directory, BINDING).expect("fixture skill text");
            assert_eq!(fs::read(config.join(leaf)).expect("installed skill"), expected.as_ref());
        }
        let root = open_anchor(Path::new("/")).expect("open the root without reading it");
        assert!(rustix::fs::fcntl_getfl(&root).expect("root descriptor flags").contains(OFlags::PATH));
    }
}
