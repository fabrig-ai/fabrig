//! The live Box handoff.
//!
//! The lock pins a publication, not a TCP peer. Neither serve nor a caller
//! should treat an unlocked file as a remembered address.

mod record;
mod source;

use std::{
    fs::{self, File},
    io::{self, Read, Write},
    net::SocketAddr,
    path::{Path, PathBuf},
};

use record::Record;
use rustix::{
    fd::OwnedFd,
    fs::{AtFlags, FlockOperation, Mode, OFlags, RawMode, renameat, statat, unlinkat},
    io::Errno,
};

pub use source::{FallbackBase, ManagedSource};

const LIVE: &str = "live";
/// `Lease::open` has no usable publication, as distinct from a live refusal reason.
pub const UNAVAILABLE: &str = "no usable live Box publication for the selected data directory";
const CHANGED: &str = "the selected Box publication is no longer live";
const UNPUBLISHED: &str = "could not publish the live Box handoff";
const NO_LINK: &str = "the selected Box has no usable private local link";
const DIRECTORY: OFlags = OFlags::RDONLY.union(OFlags::DIRECTORY).union(OFlags::NOFOLLOW).union(OFlags::CLOEXEC);

/// A ready, managed Box that does not admit local connect.
#[derive(Clone, Copy)]
pub enum Reason {
    PublicOrigin,
    NonLoopback,
    LocalSignInDisabled,
}

impl Reason {
    const fn words(self) -> &'static str {
        match self {
            Self::PublicOrigin => "the selected Box has a public origin",
            Self::NonLoopback => "the selected Box does not listen on loopback",
            Self::LocalSignInDisabled => "local sign-in is disabled in the selected Box",
        }
    }
}

/// One publication. The open file keeps its exclusive lock until withdrawal
/// or process death; closing without withdrawal leaves only unlocked residue.
#[must_use]
pub struct Publisher {
    parent: OwnedFd,
    file: File,
}

impl Publisher {
    /// Call only after supervised readiness and a successful keep of this
    /// serve's `LocalLink` at `source.path()`. `data` is serve's absolute spelling.
    pub fn eligible(
        data: &Path,
        deployment: [u8; 16],
        address: SocketAddr,
        source: &ManagedSource,
    ) -> Result<Self, String> {
        let canonical = source::canonical(data).ok_or(UNPUBLISHED)?;
        let choice = source.choice(data, &canonical).ok_or(UNPUBLISHED)?;
        publish(&canonical, Record::Eligible { data, deployment, address, choice })
    }

    /// Publish only a refusal reason, after supervised readiness.
    pub fn ineligible(data: &Path, reason: Reason) -> Result<Self, String> {
        let canonical = source::canonical(data).ok_or(UNPUBLISHED)?;
        publish(&canonical, Record::Ineligible(reason))
    }

    /// Withdraw before submitting listener closes. A newer `live` is left in
    /// place; on any error the old exclusive lock is still released.
    pub fn withdraw(self) -> Result<(), String> {
        self.remove().map_err(|why| format!("could not withdraw the live Box handoff: {why}"))
    }

    fn remove(&self) -> io::Result<()> {
        let _guard = mutation_lock(&self.parent)?;
        match statat(&self.parent, LIVE, AtFlags::SYMLINK_NOFOLLOW) {
            Ok(named) => {
                if same_inode(&self.file, &named)? {
                    unlinkat(&self.parent, LIVE, AtFlags::empty())?;
                }
                Ok(())
            }
            Err(Errno::NOENT) => Ok(()),
            Err(why) => Err(why.into()),
        }
    }
}

/// One invocation's pinned eligible publication. Call `check` before opening
/// each socket and again after connecting, before sending credentials.
pub struct Lease {
    data: PathBuf,
    file: File,
    deployment: [u8; 16],
    address: SocketAddr,
    source: source::Link,
}

impl Lease {
    pub fn open(data: &Path) -> Result<Self, String> {
        Self::open_with_fallback_base(data, &FallbackBase::default())
    }

    /// Pin a publication, deriving fallback paths from the supplied base.
    pub fn open_with_fallback_base(data: &Path, base: &FallbackBase) -> Result<Self, String> {
        let user = skein_shell::effective_user();
        let data = fs::canonicalize(data).map_err(|_| UNAVAILABLE)?;
        let parent = publication_parent(&data, user, false).map_err(|_| UNAVAILABLE)?;
        let file = private_file(&parent, Path::new(LIVE), user).map_err(|_| UNAVAILABLE)?;
        check_named(&file, &data, user).map_err(|_| UNAVAILABLE)?;
        let bytes = read_bounded(&file, record::MOST).map_err(|_| UNAVAILABLE)?;
        let record = Record::read(&bytes).ok_or(UNAVAILABLE)?;
        check_named(&file, &data, user).map_err(|_| UNAVAILABLE)?;
        match record {
            Record::Ineligible(reason) => Err(reason.words().into()),
            Record::Eligible { data: spelling, deployment, address, choice } => {
                let source = source::Link::resolve(spelling, &data, choice, base).ok_or(UNAVAILABLE)?;
                Ok(Self { data, file, deployment, address, source })
            }
        }
    }

    #[must_use]
    pub fn data(&self) -> &Path {
        &self.data
    }

    #[must_use]
    pub const fn deployment(&self) -> [u8; 16] {
        self.deployment
    }

    #[must_use]
    pub const fn address(&self) -> SocketAddr {
        self.address
    }

    pub fn check(&self) -> Result<(), String> {
        check_named(&self.file, &self.data, skein_shell::effective_user()).map_err(|_| CHANGED.into())
    }

    /// Read the private native link and let ctl validate it for this listener.
    /// The parser sees bounded bytes without the final LF. Its result is only
    /// returned if the same publication is still live; refusal carries no input.
    pub fn read_link<T>(&self, parse: impl FnOnce(SocketAddr, &[u8]) -> Option<T>) -> Result<T, String> {
        self.check()?;
        let link = self
            .source
            .read(skein_shell::effective_user())
            .and_then(|bytes| parse(self.address, bytes.strip_suffix(b"\n").unwrap_or(&bytes)));
        self.check()?;
        link.ok_or_else(|| NO_LINK.into())
    }
}

fn publish(data: &Path, record: Record<'_>) -> Result<Publisher, String> {
    let bytes = record.encode().ok_or(UNPUBLISHED)?;
    let id = random_id().map_err(|_| UNPUBLISHED)?;
    publish_as(data, &bytes, &format!(".live-{id:032x}.partial")).map_err(|why| format!("{UNPUBLISHED}: {why}"))
}

fn publish_as(data: &Path, bytes: &[u8], temporary: &str) -> io::Result<Publisher> {
    let user = skein_shell::effective_user();
    let parent = publication_parent(data, user, true)?;
    let flags = OFlags::CREATE | OFlags::EXCL | OFlags::WRONLY | OFlags::CLOEXEC;
    let mut file = File::from(rustix::fs::openat(&parent, temporary, flags, Mode::RUSR | Mode::WUSR)?);
    if let Err(why) = install(&parent, temporary, &mut file, bytes) {
        let _ = unlinkat(&parent, temporary, AtFlags::empty());
        return Err(why);
    }
    Ok(Publisher { parent, file })
}

fn install(parent: &OwnedFd, temporary: &str, file: &mut File, bytes: &[u8]) -> io::Result<()> {
    file.write_all(bytes)?;
    file.sync_all()?;
    rustix::fs::flock(&*file, FlockOperation::NonBlockingLockExclusive)?;
    let _guard = mutation_lock(parent)?;
    renameat(parent, temporary, parent, LIVE)?;
    Ok(())
}

/// Serialize rename against matching-name withdrawal, never against a reader
/// or for the life of a Box. Use a separate open description for this lock.
fn mutation_lock(parent: &OwnedFd) -> io::Result<OwnedFd> {
    let guard = rustix::fs::openat(parent, ".", DIRECTORY, Mode::empty())?;
    loop {
        match rustix::fs::flock(&guard, FlockOperation::LockExclusive) {
            Ok(()) => return Ok(guard),
            Err(Errno::INTR) => (),
            Err(why) => return Err(why.into()),
        }
    }
}

fn check_named(file: &File, data: &Path, user: u32) -> io::Result<()> {
    match rustix::fs::flock(file, FlockOperation::NonBlockingLockShared) {
        Err(Errno::WOULDBLOCK) => (),
        Err(why) => return Err(why.into()),
        Ok(()) => {
            rustix::fs::flock(file, FlockOperation::Unlock)?;
            return Err(Errno::STALE.into());
        }
    }
    // Reopen the parent by name too. A held directory moved aside confers no authority.
    let parent = publication_parent(data, user, false)?;
    let named = statat(&parent, LIVE, AtFlags::SYMLINK_NOFOLLOW)?;
    if private_leaf(&named, user) && same_inode(file, &named)? { Ok(()) } else { Err(Errno::STALE.into()) }
}

fn same_inode(file: &File, named: &rustix::fs::Stat) -> io::Result<bool> {
    let held = rustix::fs::fstat(file)?;
    Ok(held.st_dev == named.st_dev && held.st_ino == named.st_ino)
}

fn publication_parent(data: &Path, user: u32, create: bool) -> io::Result<OwnedFd> {
    let data = rustix::fs::open(data, DIRECTORY, Mode::empty())?;
    let area = child_directory(&data, "box", create)?;
    let parent = child_directory(&area, "connect", create)?;
    check_private_directory(&parent, user)?;
    Ok(parent)
}

fn child_directory(parent: &OwnedFd, name: &str, create: bool) -> io::Result<OwnedFd> {
    if create {
        match rustix::fs::mkdirat(parent, name, Mode::RWXU) {
            Ok(()) | Err(Errno::EXIST) => (),
            Err(why) => return Err(why.into()),
        }
    }
    Ok(rustix::fs::openat(parent, name, DIRECTORY, Mode::empty())?)
}

fn check_private_directory(fd: &OwnedFd, user: u32) -> io::Result<()> {
    let stat = rustix::fs::fstat(fd)?;
    if private(&stat, user) { Ok(()) } else { Err(Errno::ACCESS.into()) }
}

fn private_file(parent: &OwnedFd, name: &Path, user: u32) -> io::Result<File> {
    let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::NOCTTY | OFlags::CLOEXEC;
    let file = File::from(rustix::fs::openat(parent, name, flags, Mode::empty())?);
    let stat = rustix::fs::fstat(&file)?;
    if private_leaf(&stat, user) { Ok(file) } else { Err(Errno::ACCESS.into()) }
}

fn private_leaf(stat: &rustix::fs::Stat, user: u32) -> bool {
    rustix::fs::FileType::from_raw_mode(stat.st_mode as RawMode).is_file() && stat.st_nlink == 1 && private(stat, user)
}

fn private(stat: &rustix::fs::Stat, user: u32) -> bool {
    stat.st_uid == user && !Mode::from_raw_mode(stat.st_mode as RawMode).intersects(Mode::RWXG | Mode::RWXO)
}

fn read_bounded(file: &File, most: usize) -> io::Result<Box<[u8]>> {
    let mut bytes = Vec::new();
    file.take(u64::try_from(most + 1).expect("bounded file read")).read_to_end(&mut bytes)?;
    if bytes.len() <= most { Ok(bytes.into_boxed_slice()) } else { Err(Errno::FBIG.into()) }
}

fn random_id() -> Result<u128, i32> {
    let seed = skein_shell::crypto_seed()?;
    Ok(u128::from_be_bytes(*seed.expose().first_chunk().expect("system seed has at least 16 bytes")))
}

#[cfg(test)]
mod tests;
