//! The public kernel and its startup choice (runtime/readiness.md, 1).

use std::{fmt, io};

use skein_io::kernel::{Complete, Submit};
use skein_lib::{Queue, Time};

#[cfg(target_os = "linux")]
use crate::linux::ring;
use crate::{readiness, system};

/// How large a [`crate::Kernel`] is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Config {
    /// The most operations in flight at once, cancels included, as io's
    /// operation slab counts them (runtime/kernel.md, 5). The ring's
    /// completion queue holds them all; its submission queue only stages a
    /// batch of up to 64. [`crate::Kernel::submit`] takes no record past the
    /// in-flight bound.
    pub operations: u32,
}

/// Bytes pinned by the Linux ring for this operation bound, using 4096-byte
/// pages (runtime/shell.md, 3). Returns zero on macOS, which has no ring.
#[must_use]
pub fn ring_bytes(operations: u32) -> u64 {
    #[cfg(target_os = "linux")]
    {
        ring::ring_bytes(operations)
    }
    #[cfg(target_os = "macos")]
    {
        let _ = operations;
        0
    }
}

/// The process's soft locked-memory limit in bytes. Returns `None` when
/// unlimited, unreadable, or on macOS, which has no ring.
#[must_use]
pub fn locked_memory_limit() -> Option<u64> {
    #[cfg(target_os = "linux")]
    {
        crate::posix::parent_death::locked_memory_limit()
    }
    #[cfg(target_os = "macos")]
    {
        None
    }
}

/// Whether [`crate::Kernel::submit`] blocks for a completion, and until when.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Wait {
    /// Submit and return: work is pending above.
    No,
    /// Block until a completion arrives or the native monotonic deadline passes:
    /// the earliest deadline over every layer, translated by [`crate::Clock::until`]
    /// (skein/docs/design/runtime/shell.md, 5).
    Until(Time),
    /// Block until a completion arrives: no deadline is armed. Asserts that
    /// something is in flight or ready, since otherwise it never returns.
    Forever,
}

/// Why [`crate::Kernel::open`] refused: the shell does not start (runtime/shell.md, 4).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum OpenError {
    /// A config of no operations, which could never submit one.
    NoOperations,
    /// The ring could not be set up, with the error number: io_uring is
    /// missing, disabled (`io_uring_disabled`) or refused by a seccomp
    /// profile (`ENOSYS`, `EPERM`), or `EINVAL`: the config is past the
    /// ring's sizes, or the kernel is below the floor and does not know
    /// `SINGLE_ISSUER`, `DEFER_TASKRUN` or `SUBMIT_ALL`.
    Setup(i32),
    /// The kernel is below the floor, 6.12: its ring lacks this operation.
    Missing(&'static str),
    /// The kernel's release is below this system's floor (runtime/shell.md, 4, and runtime/readiness.md, 6).
    BelowFloor,
    /// This system has no completion ring.
    Unsupported,
}

impl fmt::Display for OpenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OpenError::NoOperations => write!(f, "the kernel is configured for no operations"),
            OpenError::Setup(errno) => {
                write!(f, "io_uring could not be set up: {}", io::Error::from_raw_os_error(*errno))?;
                if *errno == libc::ENOMEM {
                    f.write_str("; the user's locked-memory limit, ulimit -l, may be full")?;
                }
                Ok(())
            }
            OpenError::Missing(name) => write!(f, "the kernel is below 6.12: io_uring has no {name}"),
            OpenError::BelowFloor => {
                write!(f, "the kernel is below the floor, {}.{}", system::FLOOR.0, system::FLOOR.1)
            }
            OpenError::Unsupported => f.write_str("the ring is not available on this system"),
        }
    }
}

impl std::error::Error for OpenError {}

/// The implementation to run, forced by tests at startup.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Backend {
    /// Linux's completion ring.
    Ring,
    /// Non-blocking calls and descriptor readiness.
    Readiness,
}

/// What runs, and when the ring was refused, its error number.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Chosen {
    /// The running implementation.
    pub backend: Backend,
    /// The ring's setup refusal, when startup fell back to readiness.
    pub ring_refused: Option<i32>,
}

impl fmt::Display for Chosen {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.backend {
            Backend::Ring => f.write_str("io_uring"),
            Backend::Readiness => {
                #[cfg(target_os = "linux")]
                f.write_str("readiness (epoll)")?;
                #[cfg(target_os = "macos")]
                f.write_str("readiness (kqueue)")?;
                if let Some(errno) = self.ring_refused {
                    f.write_str(": io_uring refused (")?;
                    match errno {
                        libc::EPERM => f.write_str("EPERM")?,
                        libc::ENOSYS => f.write_str("ENOSYS")?,
                        other => write!(f, "{other}")?,
                    }
                    f.write_str(")")?;
                }
                Ok(())
            }
        }
    }
}

/// io's kernel, opened once on one thread (runtime/shell.md, 3 and runtime/readiness.md).
#[derive(Debug)]
pub struct Kernel {
    running: Running,
    ring_refused: Option<i32>,
}

#[derive(Debug)]
#[cfg_attr(
    target_os = "linux",
    expect(
        clippy::large_enum_variant,
        reason = "the startup choice holds the ring inline so its path adds no allocation or indirection (runtime/readiness.md, 1)"
    )
)]
enum Running {
    #[cfg(target_os = "linux")]
    Ring(ring::Ring),
    Readiness(readiness::Readiness),
}

/// The ring's refusal that falls back to readiness (runtime/readiness.md, 1):
/// `Setup(ENOSYS)` or `Setup(EPERM)`, its errno; anything else, None.
#[cfg(any(target_os = "linux", test))]
fn falls_back(refused: &OpenError) -> Option<i32> {
    match refused {
        OpenError::Setup(errno) => match *errno {
            libc::ENOSYS | libc::EPERM => Some(*errno),
            _ => None,
        },
        OpenError::Missing(_) | OpenError::BelowFloor | OpenError::NoOperations | OpenError::Unsupported => None,
    }
}

impl Kernel {
    /// Makes the backend's process-wide storage before metered startup calls
    /// (runtime/readiness.md, 5). Repeated calls allocate nothing; Linux has
    /// no such tables.
    pub fn warm() {
        #[cfg(target_os = "macos")]
        crate::darwin::process::warm_tables();
    }

    /// The host's backend (runtime/readiness.md, 1).
    #[cfg(target_os = "linux")]
    pub fn open(config: Config) -> Result<Self, OpenError> {
        match ring::Ring::open(config) {
            Ok(ring) => Ok(Self { running: Running::Ring(ring), ring_refused: None }),
            Err(refused) => match falls_back(&refused) {
                Some(errno) => Ok(Self {
                    running: Running::Readiness(readiness::Readiness::open(config)?),
                    ring_refused: Some(errno),
                }),
                None => Err(refused),
            },
        }
    }

    /// The host's readiness backend (runtime/readiness.md, 1).
    #[cfg(target_os = "macos")]
    pub fn open(config: Config) -> Result<Self, OpenError> {
        Self::open_on(config, Backend::Readiness)
    }

    /// Forces a backend, so its conformance cannot silently use another.
    pub fn open_on(config: Config, backend: Backend) -> Result<Self, OpenError> {
        let running = match backend {
            #[cfg(target_os = "linux")]
            Backend::Ring => Running::Ring(ring::Ring::open(config)?),
            #[cfg(target_os = "macos")]
            Backend::Ring => return Err(OpenError::Unsupported),
            Backend::Readiness => Running::Readiness(readiness::Readiness::open(config)?),
        };
        Ok(Self { running, ring_refused: None })
    }

    /// Names the executable whose main dispatches the helper first (runtime/kernel-cgroups.md, 1).
    /// Defaults to `/proc/self/exe` on Linux.
    pub fn set_helper(&mut self, executable: Box<[u8]>) {
        self.helper().executable = executable;
    }

    /// Checks that a child can enforce ABI 6's reach, without changing this process.
    pub fn can_restrict(&mut self) -> Result<(), skein_io::kernel::Unenforced> {
        self.helper().check()
    }

    fn helper(&mut self) -> &mut crate::helper::Launcher {
        match &mut self.running {
            #[cfg(target_os = "linux")]
            Running::Ring(ring) => &mut ring.helper,
            Running::Readiness(readiness) => &mut readiness.helper,
        }
    }

    /// The backend selected at startup.
    #[must_use]
    pub fn chosen(&self) -> Chosen {
        let backend = match &self.running {
            #[cfg(target_os = "linux")]
            Running::Ring(_) => Backend::Ring,
            Running::Readiness(_) => Backend::Readiness,
        };
        Chosen { backend, ring_refused: self.ring_refused }
    }

    /// Operations in flight, including completions not yet reaped.
    #[must_use]
    pub fn in_flight(&self) -> u32 {
        match &self.running {
            #[cfg(target_os = "linux")]
            Running::Ring(ring) => ring.in_flight(),
            Running::Readiness(readiness) => readiness.in_flight(),
        }
    }

    /// The number of records submit can take now.
    #[must_use]
    pub fn room(&self) -> u32 {
        match &self.running {
            #[cfg(target_os = "linux")]
            Running::Ring(ring) => ring.room(),
            Running::Readiness(readiness) => readiness.room(),
        }
    }

    /// Takes records while there is room, then waits as requested.
    pub fn submit(&mut self, records: &mut Queue<Submit>, wait: Wait) {
        match &mut self.running {
            #[cfg(target_os = "linux")]
            Running::Ring(ring) => ring.submit(records, wait),
            Running::Readiness(readiness) => readiness.submit(records, wait),
        }
    }

    /// Hands back completions and their records while `out` has room.
    pub fn reap(&mut self, out: &mut Queue<Complete>) {
        match &mut self.running {
            #[cfg(target_os = "linux")]
            Running::Ring(ring) => ring.reap(out),
            Running::Readiness(readiness) => readiness.reap(out),
        }
    }

    /// Open retries after a path resolution raced a rename or mount.
    #[must_use]
    pub const fn resubmitted(&self) -> u64 {
        match &self.running {
            #[cfg(target_os = "linux")]
            Running::Ring(ring) => ring.resubmitted(),
            Running::Readiness(readiness) => readiness.resubmitted(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::falls_back;
    use super::{Backend, Chosen};
    use crate::OpenError;
    #[cfg(target_os = "linux")]
    use crate::{locked_memory_limit, ring_bytes};

    #[cfg(target_os = "linux")]
    #[test]
    fn ring_bytes_matches_the_planned_figures() {
        // Pinned bytes for the two page-aligned regions.
        for (operations, bytes) in [(4942, 139_264), (3534, 73_728), (512, 16_384), (64, 8192), (22, 8192)] {
            assert_eq!(ring_bytes(operations), bytes, "ring for {operations} operations");
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn locked_memory_limit_reads_the_soft_process_limit() {
        let limits = std::fs::read_to_string("/proc/self/limits").expect("read this process's limits");
        let locked = limits.lines().find_map(|line| line.strip_prefix("Max locked memory")).expect("memlock row");
        let soft = locked.split_whitespace().next().expect("soft limit column");
        let expected = if soft == "unlimited" { None } else { Some(soft.parse().expect("soft limit in bytes")) };
        assert_eq!(locked_memory_limit(), expected, "the process's soft limit, not the hard limit");
    }

    #[test]
    fn ring_setup_memory_failure_names_the_locked_memory_limit() {
        assert_eq!(
            OpenError::Setup(libc::ENOMEM).to_string(),
            "io_uring could not be set up: Cannot allocate memory (os error 12); the user's locked-memory limit, ulimit -l, may be full",
            "only a memory refusal points at the locked-memory limit"
        );
    }

    #[test]
    fn ring_setup_permission_failure_still_names_the_errno() {
        let errno = std::io::Error::from_raw_os_error(libc::EPERM);
        assert_eq!(
            OpenError::Setup(libc::EPERM).to_string(),
            format!("io_uring could not be set up: {errno}"),
            "a permission refusal does not point at the locked-memory limit"
        );
    }

    #[test]
    fn only_setup_refusals_fall_back() {
        for (refused, expected) in [
            (OpenError::Setup(libc::ENOSYS), Some(libc::ENOSYS)),
            (OpenError::Setup(libc::EPERM), Some(libc::EPERM)),
            (OpenError::Setup(libc::EINVAL), None),
            (OpenError::Setup(libc::ENOMEM), None),
            (OpenError::Missing("x"), None),
            (OpenError::BelowFloor, None),
            (OpenError::NoOperations, None),
            (OpenError::Unsupported, None),
        ] {
            assert_eq!(falls_back(&refused), expected, "{refused:?}");
        }
    }

    #[test]
    fn chosen_names_the_backend_and_the_ring_refusal() {
        #[cfg(target_os = "linux")]
        let readiness = "readiness (epoll)";
        #[cfg(target_os = "macos")]
        let readiness = "readiness (kqueue)";
        for (backend, ring_refused, expected) in [
            (Backend::Ring, None, "io_uring".to_owned()),
            (Backend::Readiness, None, readiness.to_owned()),
            (Backend::Readiness, Some(libc::EPERM), format!("{readiness}: io_uring refused (EPERM)")),
            (Backend::Readiness, Some(libc::ENOSYS), format!("{readiness}: io_uring refused (ENOSYS)")),
            (Backend::Readiness, Some(1234), format!("{readiness}: io_uring refused (1234)")),
        ] {
            assert_eq!(Chosen { backend, ring_refused }.to_string(), expected);
        }
    }
}
