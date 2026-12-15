//! Startup and keeper process calls (runtime/readiness.md, 5).

#[cfg(target_os = "linux")]
use std::path::Path;

use skein_io::kernel::{Error, Exit, Fd, ServiceSignal};

use crate::system;

/// Pipe descriptors for a spawned service hosted in the real loop (examples.md, section 6).
pub use crate::system::process::HostedPipes;

/// Executes a command with a parent-death signal, returning only on failure.
/// On Linux the signal survives exec of a non-setuid binary and is cleared
/// by a setuid/setgid exec. It fires when the parent's thread that forked
/// the child exits, rather than when the parent process exits. With io,
/// that thread runs the shell's kernel and lives as long as the loop.
/// `parent` must be the PID the caller's parent gave it, for example as an
/// argument, so the re-check after installing the signal detects a parent
/// that already died. On macOS a watcher forked before exec sends the
/// signal when the parent process exits; the parent re-check is the same.
/// The watcher lives in the program's group and session, ends with it, and
/// cannot signal a setuid/setgid program. A program waiting for every child
/// until none is left waits for the watcher too.
#[expect(clippy::disallowed_types, reason = "the child consumes Command only to exec, without a Child handle")]
#[must_use]
pub fn exec_dying_with_parent(
    command: std::process::Command,
    parent: u32,
    signal: skein_io::kernel::Signal,
) -> std::io::Error {
    match exec_dying_with_parent_staged(command, parent, signal) {
        ExecFailure::Setup(error) | ExecFailure::Exec(error) => error,
    }
}

/// The stage at which a child-side exec failed (runtime/shell.md, 3).
#[derive(Debug)]
pub enum ExecFailure {
    /// Installing parent-death handling or checking the parent failed before exec.
    Setup(std::io::Error),
    /// The command's exec failed after parent-death handling was installed.
    Exec(std::io::Error),
}

/// Like [`exec_dying_with_parent`], but distinguishes setup from exec failures.
#[expect(clippy::disallowed_types, reason = "the child consumes Command only to exec, without a Child handle")]
#[must_use]
pub fn exec_dying_with_parent_staged(
    command: std::process::Command,
    parent: u32,
    signal: skein_io::kernel::Signal,
) -> ExecFailure {
    system::process::exec_dying_with_parent(command, parent, signal)
}

/// Spawns a command with a parent-death signal (runtime/shell.md, 3).
/// On Linux the signal survives exec of a non-setuid binary and is cleared
/// by a setuid/setgid exec. It fires when the spawning thread exits, rather
/// than when the spawning process exits: spawn on the thread that keeps
/// the process. A parent re-check before exec refuses a changed parent.
/// On macOS a watcher forked in the child's pre-exec hook sends the signal
/// when the spawning process exits, with the watcher's limits described by
/// [`exec_dying_with_parent`].
#[expect(clippy::disallowed_types, reason = "a test kit needs a Command and Child without its own exec binary")]
pub fn spawn_dying_with_parent(
    command: &mut std::process::Command,
    signal: skein_io::kernel::Signal,
) -> std::io::Result<std::process::Child> {
    system::process::spawn_dying_with_parent(command, signal)
}

/// The effective user's login from the system command at startup (runtime/shell-startup.md, 1).
/// Kept on every Unix platform so tests can compare macOS's lookup with passwd's.
#[expect(clippy::disallowed_types, reason = "startup waits for id to finish before the service loop starts")]
pub fn login_id() -> Result<Box<[u8]>, String> {
    let output = std::process::Command::new("/usr/bin/id")
        .arg("-un")
        .stdin(std::process::Stdio::null())
        .env_clear()
        .output()
        .map_err(|why| format!("user: /usr/bin/id -un: {why}"))?;
    if !output.status.success() {
        return Err(format!("user: /usr/bin/id -un: {}", output.status));
    }
    let name = output.stdout.strip_suffix(b"\n").ok_or("user: /usr/bin/id -un: missing line feed")?;
    if name.is_empty() || name.contains(&b'\n') {
        return Err("user: /usr/bin/id -un: expected one login line".into());
    }
    Ok(name.into())
}

/// Opens the service's termination signal source for io
/// to adopt before the loop starts (runtime/shell-startup.md, section 1; runtime/io/README.md, section 4).
pub fn open_termination_signals() -> Result<Fd, i32> {
    system::process::open_signals(crate::Watch::Termination)
}

/// Makes a hosted spawn's real pipes and identity placeholder, without exec.
pub fn hosted_pipes(command: &mut skein_io::kernel::Spawn) -> Result<HostedPipes, Error> {
    system::process::hosted_pipes(command)
}

/// Starts a shipped binary on pipes or a controlling pseudo-terminal for
/// an end-to-end world; stderr is always separate (examples.md, section 6).
pub fn start_binary(command: &mut skein_io::kernel::Spawn, terminal: bool) -> Result<(Fd, Option<Fd>), Error> {
    system::process::start_binary(command, terminal, None)
}

/// Polls a child handle during observer cleanup, observing or reaping only that child.
pub fn poll_child(pidfd: Fd, reap: bool) -> Result<Option<Exit>, Error> {
    loop {
        match system::process::poll_child(pidfd, reap) {
            Err(Error::Other(libc::EINTR)) => {}
            result => return result,
        }
    }
}

/// Sends a keeper's signal through its owned child handle, including its group.
pub fn signal_kept_child(
    pidfd: Fd,
    signal: skein_io::kernel::Signal,
    to: skein_io::kernel::Target,
) -> Result<(), Error> {
    #[cfg(target_os = "linux")]
    let result = system::process::signal_child(pidfd, signal, to).map(|_| ());
    #[cfg(target_os = "macos")]
    let result = system::process::signal_kept_child(pidfd, signal, to);
    result
}

/// Closes a descriptor opened at startup and never given to io (runtime/readiness.md, 5).
pub fn close_startup_fd(descriptor: Fd) {
    system::process::close_keeper_fd(descriptor);
}

/// Closes an exclusively owned test keeper descriptor during cleanup.
pub fn close_keeper_fd(descriptor: Fd) {
    system::process::close_keeper_fd(descriptor);
}

/// Reaps and releases an external child abandoned by a failing test. Normal
/// end-to-end settlement uses the kernel (testing-strategy.md, section 2.9).
/// Every descriptor must be quiescent: an observer with outstanding records
/// cancels and drains them before closure, or leaves their descriptors open
/// in its emergency destructor (runtime/kernel.md, section 7).
pub fn abandon_binary(pidfd: Option<Fd>, descriptors: &[Fd]) {
    system::process::abandon_binary(pidfd, descriptors);
}

/// Sends a signal record to a hosted service's signal pipe (examples.md, section 6).
pub fn write_service_signal(writer: Fd, signal: ServiceSignal) -> Result<(), Error> {
    system::process::write_signal(writer, signal)
}

/// Opens a signal-record pipe, returning its reader and writer (examples.md, section 6).
pub fn open_signal_pipe() -> Result<(Fd, Fd), Error> {
    system::process::signal_pipe()
}

/// Sends to this thread's termination signal source (runtime/io/README.md, section 4).
/// Call only after `open_termination_signals` on the same thread. On macOS
/// it signals the process, which every signal kqueue in it hears (runtime/readiness.md, 5).
pub fn signal_current_thread(signal: ServiceSignal) -> Result<(), Error> {
    system::process::signal_current_thread(signal)
}

// Linux's own (runtime/readiness.md, 5)

/// Starts the binary in an already-open delegated cgroup, before its exec.
#[cfg(target_os = "linux")]
pub fn start_binary_in_cgroup(
    command: &mut skein_io::kernel::Spawn,
    terminal: bool,
    cgroup: Fd,
) -> Result<(Fd, Option<Fd>), Error> {
    system::process::start_binary(command, terminal, Some(cgroup))
}

/// Makes the test process a subreaper for its binary's descendants.
#[cfg(target_os = "linux")]
pub fn make_subreaper() -> Result<(), Error> {
    system::process::make_subreaper()
}

/// Reads whether this test process adopts orphaned descendants.
#[cfg(target_os = "linux")]
pub fn subreaper() -> Result<bool, Error> {
    system::process::subreaper()
}

/// Restores or enables this test process's orphan adoption setting.
#[cfg(target_os = "linux")]
pub fn set_subreaper(enabled: bool) -> Result<(), Error> {
    system::process::set_subreaper(enabled)
}

/// Opens a discovered process's pidfd for the test keeper.
#[cfg(target_os = "linux")]
pub fn open_pidfd(pid: u32) -> Result<Fd, Error> {
    system::process::open_pidfd(pid)
}

/// Keeps a discovered child by pidfd on Linux and by a kqueue exit watch
/// on macOS. The caller must hold the parent unended (or name itself).
/// The parent is checked after binding the handle; a mismatched parent or
/// a posted exit refuses admission. PIDs and parent IDs <= 1 are refused.
pub fn open_child_pidfd(pid: u32, parent: u32) -> Result<Fd, Error> {
    system::process::open_child_pidfd(pid, parent)
}

/// Opens a cgroup directory for the binary's atomic placement at spawn.
#[cfg(target_os = "linux")]
pub fn open_cgroup(path: &Path) -> Result<Fd, Error> {
    system::process::open_cgroup(path)
}

/// Tests a discovered child's handle for exit without consuming the exit.
pub fn pidfd_exited(pidfd: Fd) -> Result<bool, Error> {
    system::process::pidfd_exited(pidfd)
}

/// Waits for a keeper's cgroup event file to change, within the given milliseconds.
#[cfg(target_os = "linux")]
pub fn wait_cgroup_change(descriptor: Fd, millis: u32) -> Result<(), Error> {
    system::process::wait_cgroup_change(descriptor, millis)
}
