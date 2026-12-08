//! Descriptor-relative startup operations (temper/docs/design/protocol/setup/box-connect.md, 3).
use super::UNSAFE;
use rustix::{
    fs::{self, AtFlags, FileType, Mode, OFlags},
    io::Errno,
};
use skein_shell::Clock;
use std::{
    ffi::OsStr,
    fs::{File, TryLockError},
    io::{Read, Write},
    path::{Component, Path, PathBuf},
};

const DIR: OFlags = OFlags::RDONLY.union(OFlags::DIRECTORY).union(OFlags::CLOEXEC);
const PRIVATE_DIRECTORY: Mode = Mode::from_bits_truncate(0o700);
const PRIVATE_FILE: Mode = Mode::from_bits_truncate(0o600);
const READ: OFlags =
    OFlags::RDONLY.union(OFlags::NOFOLLOW).union(OFlags::CLOEXEC).union(OFlags::NONBLOCK).union(OFlags::NOCTTY);
const CREATE: OFlags =
    OFlags::WRONLY.union(OFlags::NOFOLLOW).union(OFlags::CLOEXEC).union(OFlags::CREATE).union(OFlags::EXCL);
const READ_FAILED: &str = "Box ctl could not read a private record";
const WRITE_FAILED: &str = "Box ctl could not publish a private record";
const SYNC_FAILED: &str = "Box ctl could not sync its directory";
const MAKE_FAILED: &str = "Box ctl could not make its directory";

pub(super) fn namespace(state: &Path, create: bool) -> Result<File, String> {
    let mut parent = open_state(state, create)?;
    for (name, private) in [("temper", false), ("ctl", false), ("boxes", true)] {
        if create {
            let _ = make_directory(&parent, name)?;
        }
        let child = openat_directory(&parent, name.as_ref())?;
        private_directory(&child, private)?;
        if create {
            // Make the path durable even if a previous setup left this child visible without a sync.
            sync_directory(&parent)?;
        }
        parent = child;
    }
    Ok(parent)
}

// State home can have linked ancestors, including at the state home name itself.
// Once inside it, the components of our own namespace must be real directories.
fn open_state(path: &Path, create: bool) -> Result<File, String> {
    match fs::open(path, DIR, Mode::empty()) {
        Ok(fd) => Ok(File::from(fd)),
        Err(Errno::NOENT) if create => {
            let parent = open_state(path.parent().ok_or(MAKE_FAILED)?, true)?;
            let leaf = path.file_name().ok_or(MAKE_FAILED)?;
            let _ = make_directory(&parent, leaf)?;
            let file = openat_directory(&parent, leaf)?;
            sync_directory(&parent)?;
            Ok(file)
        }
        Err(_) => Err(UNSAFE.into()),
    }
}

pub(super) fn make_directory(parent: &File, name: impl AsRef<OsStr>) -> Result<bool, String> {
    match fs::mkdirat(parent, name.as_ref(), PRIVATE_DIRECTORY) {
        Ok(()) => Ok(true),
        Err(Errno::EXIST) => Ok(false),
        Err(_) => Err(MAKE_FAILED.into()),
    }
}

pub(super) fn open_leaf(path: &Path, name: &OsStr) -> Result<File, String> {
    let parent = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let root = fs::open(parent, DIR, Mode::empty()).map_err(|_| UNSAFE)?;
    openat_directory(&File::from(root), name)
}

fn openat_directory(root: &File, name: &OsStr) -> Result<File, String> {
    fs::openat(root, name, DIR | OFlags::NOFOLLOW, Mode::empty()).map(File::from).map_err(|_| UNSAFE.into())
}

pub(super) fn private_child(root: &File, name: &str) -> Result<File, String> {
    let file = openat_directory(root, name.as_ref())?;
    private_directory(&file, true)?;
    Ok(file)
}

pub(super) fn private_directory(file: &File, exact: bool) -> Result<(), String> {
    let stat = fs::fstat(file).map_err(|_| UNSAFE)?;
    let mode = Mode::from_raw_mode(stat.st_mode);
    if FileType::from_raw_mode(stat.st_mode) != FileType::Directory
        || stat.st_uid != skein_shell::effective_user()
        || (if exact { mode != PRIVATE_DIRECTORY } else { mode.intersects(Mode::from_bits_truncate(0o7022)) })
    {
        return Err(UNSAFE.into());
    }
    Ok(())
}

pub(super) fn same_directory(a: &File, b: &File) -> Result<bool, String> {
    let a = fs::fstat(a).map_err(|_| UNSAFE)?;
    let b = fs::fstat(b).map_err(|_| UNSAFE)?;
    Ok(a.st_dev == b.st_dev && a.st_ino == b.st_ino)
}

/// Recognition only, never authority to open. Catch both spellings in the namespace and
/// spellings through linked ancestors, including paths that lead out through a final symlink.
pub(super) fn in_namespace(path: &Path, namespace: &Path) -> bool {
    if let Ok(absolute) = std::path::absolute(path)
        && lexical(&absolute).starts_with(lexical(namespace))
    {
        return true;
    }
    let Ok(real_namespace) = namespace.canonicalize() else { return false };
    for parent in path.ancestors() {
        if parent.canonicalize().is_ok_and(|real| real.starts_with(&real_namespace)) {
            return true;
        }
        if parent.components().next_back() == Some(Component::ParentDir) {
            break; // An explicit step out of the namespace does not make a manual path managed.
        }
    }
    false
}

fn lexical(path: &Path) -> PathBuf {
    let mut result = PathBuf::new();
    for component in path.components() {
        if component == Component::ParentDir {
            let _ = result.pop();
        } else {
            result.push(component.as_os_str());
        }
    }
    result
}

pub(super) fn lock(file: &File, clock: &Clock) -> Result<(), String> {
    let expires = clock.now().now.saturating_add(crate::limits::LOCK);
    loop {
        let now = clock.now().now;
        if now >= expires {
            return Err("DIRECTORY is busy with another call".into());
        }
        if try_acquire(file)? {
            return Ok(());
        }
        // The same flock, cadence and deadline as Directory's file::Request::Lock.
        let retry = now.saturating_add(crate::limits::LOCK_TRY).min(expires);
        if let Some(native) = clock.until(Some(retry)) {
            let remaining = native.as_nanos().saturating_sub(Clock::new().now().now.as_nanos());
            std::thread::sleep(std::time::Duration::from_nanos(remaining));
        }
    }
}

pub(super) fn try_acquire(file: &File) -> Result<bool, String> {
    match file.try_lock() {
        Ok(()) => Ok(true),
        Err(TryLockError::WouldBlock) => Ok(false),
        Err(TryLockError::Error(_)) => Err("Box ctl could not lock its directory".into()),
    }
}

fn stat(root: &File, name: &str) -> Result<Option<fs::Stat>, String> {
    match fs::statat(root, name, AtFlags::SYMLINK_NOFOLLOW) {
        Ok(stat) => Ok(Some(stat)),
        Err(Errno::NOENT) => Ok(None),
        Err(_) => Err(UNSAFE.into()),
    }
}

pub(super) fn has_any(root: &File, names: &[&str]) -> Result<bool, String> {
    for name in names {
        if stat(root, name)?.is_some() {
            return Ok(true);
        }
    }
    Ok(false)
}

pub(super) fn check_entry(root: &File, name: &str) -> Result<(), String> {
    stat(root, name)?.as_ref().map_or(Ok(()), private_file)
}

fn private_file(stat: &fs::Stat) -> Result<(), String> {
    if FileType::from_raw_mode(stat.st_mode) != FileType::RegularFile
        || Mode::from_raw_mode(stat.st_mode) != PRIVATE_FILE
        || stat.st_nlink != 1
        || stat.st_uid != skein_shell::effective_user()
    {
        return Err("Box ctl has an unsafe private record".into());
    }
    Ok(())
}

pub(super) fn read(root: &File, name: &str, max: usize) -> Result<Option<Box<[u8]>>, String> {
    Ok(read_open(root, name, max)?.map(|record| record.bytes))
}

pub(super) struct OpenRecord {
    file: File,
    pub(super) bytes: Box<[u8]>,
}

impl OpenRecord {
    pub(super) fn sync(&self) -> Result<(), String> {
        self.file.sync_all().map_err(|_| "Box ctl could not sync its private record".into())
    }
}

pub(super) fn read_open(root: &File, name: &str, max: usize) -> Result<Option<OpenRecord>, String> {
    for attempt in 0..2 {
        let file = match fs::openat(root, name, READ, Mode::empty()) {
            Ok(fd) => File::from(fd),
            Err(Errno::NOENT) => return Ok(None),
            Err(_) => return Err(READ_FAILED.into()),
        };
        let stat = fs::fstat(&file).map_err(|_| READ_FAILED)?;
        if stat.st_nlink == 0 && attempt == 0 {
            // An unlocked read can open the old inode just as a writer replaces its name.
            continue;
        }
        private_file(&stat)?;
        let mut bytes = Vec::new();
        (&file).take(skein_lib::len_u64(max) + 1).read_to_end(&mut bytes).map_err(|_| READ_FAILED)?;
        if bytes.len() > max {
            return Err(READ_FAILED.into());
        }
        return Ok(Some(OpenRecord { file, bytes: bytes.into_boxed_slice() }));
    }
    Err(READ_FAILED.into())
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Checkpoint {
    BeforeRename,
    BeforeDirectorySync,
}

pub(super) fn publish(
    directory: &File,
    name: &str,
    bytes: &[u8],
    new: bool,
    mut checkpoint: impl FnMut(Checkpoint) -> Result<(), String>,
) -> Result<(), String> {
    let seed = skein_shell::seed().map_err(|_| WRITE_FAILED)?;
    let temporary = format!(".box-write-{seed:016x}");
    let mut file = File::from(fs::openat(directory, &*temporary, CREATE, PRIVATE_FILE).map_err(|_| WRITE_FAILED)?);
    let result = (|| {
        fs::fchmod(&file, PRIVATE_FILE).map_err(|_| WRITE_FAILED)?;
        file.write_all(bytes).and_then(|()| file.sync_all()).map_err(|_| WRITE_FAILED)?;
        drop(file);
        checkpoint(Checkpoint::BeforeRename)?;
        if new {
            // A binding is published only on a fresh directory, without replacing an entry.
            fs::linkat(directory, &*temporary, directory, name, AtFlags::empty()).map_err(|_| WRITE_FAILED)?;
            fs::unlinkat(directory, &*temporary, AtFlags::empty()).map_err(|_| WRITE_FAILED)?;
        } else {
            fs::renameat(directory, &*temporary, directory, name).map_err(|_| WRITE_FAILED)?;
        }
        checkpoint(Checkpoint::BeforeDirectorySync)?;
        sync_directory(directory)
    })();
    if result.is_err() {
        let _ = fs::unlinkat(directory, &*temporary, AtFlags::empty());
    }
    result
}

pub(super) fn sync_directory(file: &File) -> Result<(), String> {
    file.sync_all().map_err(|_| SYNC_FAILED.into())
}
