//! Darwin child creation, observation and harness calls (runtime/readiness.md, 5).
//!
//! # The `unsafe`, and why it is sound
//!
//! Spawn actions, attributes, strings and pointer arrays are initialized and
//! live until `posix_spawn` returns; no borrowed memory is retained. Temporary
//! descriptors have one owner and transfer once on success. Signal sets,
//! usage and wait records are exclusive local C output storage. Kqueue changes
//! borrow local records; its integer handle is kept in the process-wide table.
//!
//! Terminal children fork in a process that may have other threads. Before
//! fork, the parent prepares all strings, pointer arrays, descriptor plans,
//! signal sets, the close bound and the error pipe. The child takes no locks,
//! allocates nothing and runs no destructors. It uses setsid, open, dup2,
//! fchdir, close, sigprocmask, signal, execve, write and _exit (POSIX's
//! async-signal-safe functions), plus Darwin's TIOCSCTTY ioctl on its own
//! freshly opened terminal and the thread-local errno slot. No Rust library
//! formatting, allocation or synchronization runs between fork and execve.
//!
//! Parent-death exec and spawn call posix's watcher with integers prepared
//! before spawn. Its post-fork path is documented in `posix::parent_death`;
//! the exit wait here uses local kevent records and a raw kqueue descriptor,
//! without allocation, locks or destructors in the watcher.

#![expect(
    clippy::disallowed_types,
    reason = "the system boundary owns temporary descriptors and startup Command/Child handles for parent-death exec and spawn"
)]

use super::{kqueue, last_errno, retry, signals};
use crate::posix::process::{action, cpu, cstring, decode_child_wait};
pub(crate) use crate::posix::process::{block_sigpipe, map_error, signal_number, usage};
use skein_io::kernel::{Done, Error, Exit, Fd, Resources, Signal, Spawn, Target, Way};
use std::{
    collections::BTreeMap,
    ffi::{CStr, CString},
    mem::MaybeUninit,
    os::fd::{AsRawFd, FromRawFd, IntoRawFd, OwnedFd},
    ptr,
    sync::Mutex,
};

unsafe extern "C" {
    // Darwin's spawn.h; libc does not expose the inherit file action.
    fn posix_spawn_file_actions_addinherit_np(
        actions: *mut libc::posix_spawn_file_actions_t,
        fd: libc::c_int,
    ) -> libc::c_int;
}

// XNU's bsd/sys/ttycom.h value: _IO('t', 97); libc does not expose it.
const TIOCSCTTY: libc::c_ulong = 0x2000_7461;

#[derive(Clone, Copy)]
struct Child {
    pid: libc::pid_t,
    reaped: bool,
}
// Descriptors are process-wide. Hold the lock across wait/signal so a reap
// cannot race a signal of a recycled pid, even with separately hosted loops.
#[expect(
    clippy::disallowed_types,
    reason = "process-wide child ownership serializes reaping and signalling across hosted loops (runtime/readiness.md, 5)"
)]
static CHILDREN: Mutex<BTreeMap<Fd, Child>> = Mutex::new(BTreeMap::new());

// Kept processes have exit watches but are not ours to reap or signal as groups.
#[expect(clippy::disallowed_types, reason = "keeper descriptors are process-wide, like spawned child handles")]
static KEPT: Mutex<BTreeMap<Fd, libc::pid_t>> = Mutex::new(BTreeMap::new());

/// Makes the process-wide locks and first nodes before a step can use them.
pub(crate) fn warm_tables() {
    let mut children = CHILDREN.lock().expect("child table is not poisoned");
    if children.is_empty() {
        // No live descriptor can name the sentinel, and it never leaves the lock.
        let sentinel = Fd::new(-1);
        let _prior = children.insert(sentinel, Child { pid: -1, reaped: true });
        let _removed = children.remove(&sentinel);
    }
    drop(children);
    signals::warm_table();
}

fn fd(raw: i32) -> Result<OwnedFd, i32> {
    if raw < 0 {
        Err(last_errno())
    } else {
        // SAFETY: this syscall just made `raw`, uniquely owned here.
        Ok(unsafe { OwnedFd::from_raw_fd(raw) })
    }
}

pub(crate) fn exec_dying_with_parent(
    mut command: std::process::Command,
    parent: u32,
    signal: Signal,
) -> crate::process::ExecFailure {
    use crate::posix::parent_death::{close_bound, parent_error, watch_parent};
    use crate::process::ExecFailure;
    use std::os::unix::process::CommandExt;

    let setup = (|| {
        let parent = i32::try_from(parent).map_err(|_| libc::ESRCH)?;
        watch_parent(parent, signal_number(signal), close_bound()?)
    })();
    if let Err(errno) = setup {
        return ExecFailure::Setup(parent_error(errno));
    }
    // SAFETY: getppid takes no arguments and borrows no memory.
    if u32::try_from(unsafe { libc::getppid() }).ok() != Some(parent) {
        return ExecFailure::Setup(parent_error(libc::ESRCH));
    }
    ExecFailure::Exec(command.exec())
}

pub(crate) fn spawn_dying_with_parent(
    command: &mut std::process::Command,
    signal: Signal,
) -> std::io::Result<std::process::Child> {
    use crate::posix::parent_death::{close_bound, parent_error, watch_parent};
    use std::os::unix::process::CommandExt;

    let parent = i32::try_from(std::process::id()).map_err(|_| parent_error(libc::ESRCH))?;
    let number = signal_number(signal);
    let until = close_bound().map_err(parent_error)?;
    let before_exec = move || {
        watch_parent(parent, number, until).map_err(std::io::Error::from_raw_os_error)?;
        // SAFETY: getppid takes no arguments and is async-signal-safe.
        if unsafe { libc::getppid() } != parent {
            return Err(std::io::Error::from_raw_os_error(libc::ESRCH));
        }
        Ok(())
    };
    // SAFETY: only prepared integers are captured. The hook and watcher make
    // only async-signal-safe calls and kqueue calls, with no allocation or locks.
    unsafe { command.pre_exec(before_exec) };
    command.spawn().map_err(
        |error| {
            if error.raw_os_error() == Some(libc::ESRCH) { parent_error(libc::ESRCH) } else { error }
        },
    )
}

/// Register both identities before acknowledging the watcher handshake.
/// The second integer is unused on Darwin: the queue holds both exits.
pub(crate) fn open_exit_watch(parent: i32, program: i32) -> Result<(i32, i32), i32> {
    // SAFETY: kqueue takes no arguments and returns a new descriptor.
    let queue = unsafe { libc::kqueue() };
    if queue < 0 {
        return Err(last_errno());
    }
    let result = (|| {
        // SAFETY: queue is newly owned; fcntl takes integers only.
        super::status(unsafe { libc::fcntl(queue, libc::F_SETFD, libc::FD_CLOEXEC) })?;
        for pid in [parent, program] {
            let event = kqueue::event(
                usize::try_from(pid).map_err(|_| libc::EINVAL)?,
                libc::EVFILT_PROC,
                libc::EV_ADD,
                libc::NOTE_EXIT,
            );
            kqueue::change(queue, event)?;
        }
        Ok((queue, -1))
    })();
    if result.is_err() {
        // SAFETY: queue is uniquely owned and not transferred on failure.
        let _closed = unsafe { libc::close(queue) };
    }
    result
}

/// Bits 1 and 2 name the parent's and program's exits respectively.
pub(crate) fn wait_exit_watch(queue: i32, _second: i32, parent: i32, program: i32) -> Result<i32, i32> {
    let parent = usize::try_from(parent).map_err(|_| libc::EINVAL)?;
    let program = usize::try_from(program).map_err(|_| libc::EINVAL)?;
    let mut events = [kqueue::event(0, 0, 0, 0); 2];
    loop {
        // SAFETY: events is exclusive storage for two initialized records;
        // no changes or timeout are borrowed and queue belongs to the watcher.
        let count = unsafe { libc::kevent(queue, ptr::null(), 0, events.as_mut_ptr(), 2, ptr::null()) };
        if count < 0 {
            let errno = last_errno();
            if errno != libc::EINTR {
                return Err(errno);
            }
            continue;
        }
        let mut exits = 0;
        for event in events.iter().take(usize::try_from(count).map_err(|_| libc::EIO)?) {
            if event.flags & libc::EV_ERROR != 0 {
                return Err(i32::try_from(event.data).unwrap_or(libc::EIO));
            }
            if event.filter == libc::EVFILT_PROC && event.fflags & libc::NOTE_EXIT != 0 {
                if event.ident == parent {
                    exits |= 1;
                }
                if event.ident == program {
                    exits |= 2;
                }
            }
        }
        if exits != 0 {
            return Ok(exits);
        }
    }
}

pub(crate) fn open_signals(watch: crate::Watch) -> Result<Fd, i32> {
    signals::open_signals(watch)
}

fn directory(command: &Spawn) -> Result<OwnedFd, i32> {
    let name = if command.dir.is_empty() { b".".as_slice() } else { command.dir.as_ref() };
    fd(super::files::open_flags(
        command.root,
        name,
        libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC | super::files::O_RESOLVE_BENEATH,
        0,
    )?)
}

fn pipe_pair() -> Result<(OwnedFd, OwnedFd), i32> {
    let mut pair = [0; 2];
    // SAFETY: pair is writable storage for two new descriptors.
    super::status(unsafe { libc::pipe(pair.as_mut_ptr()) })?;
    // SAFETY: pipe returned a newly owned read descriptor.
    let read = unsafe { OwnedFd::from_raw_fd(*pair.first().expect("two pipe ends")) };
    // SAFETY: pipe returned a separate newly owned write descriptor.
    let write = unsafe { OwnedFd::from_raw_fd(*pair.get(1).expect("two pipe ends")) };
    super::cloexec(Fd::new(read.as_raw_fd()))?;
    super::cloexec(Fd::new(write.as_raw_fd()))?;
    Ok((read, write))
}

type PreparedPipes = (OwnedFd, Vec<Option<OwnedFd>>, Vec<Option<OwnedFd>>, Vec<Option<OwnedFd>>);

fn prepare(command: &Spawn) -> Result<PreparedPipes, i32> {
    let dir = directory(command)?;
    let maximum = command.pipes.iter().map(|pipe| pipe.child).max().unwrap_or(2).max(2);
    let start = i32::try_from(maximum).map_err(|_| libc::EINVAL)?.checked_add(1).ok_or(libc::EINVAL)?;
    let mut parents = Vec::with_capacity(command.pipes.len());
    let mut children = Vec::with_capacity(command.pipes.len());
    for pipe in &command.pipes {
        if pipe.way == Way::Null || pipe.way == Way::Inherit {
            parents.push(None);
            children.push(None);
            continue;
        }
        if let Way::Given(_) = pipe.way {
            let source = pipe.parent.ok_or(libc::EINVAL)?;
            // Keep every source above every target so file actions cannot
            // overwrite another entry's source. io retains the original fd.
            // SAFETY: fcntl duplicates the borrowed source with CLOEXEC.
            let high = fd(unsafe { libc::fcntl(source.raw(), libc::F_DUPFD_CLOEXEC, start) })?;
            parents.push(None);
            children.push(Some(high));
            continue;
        }
        let (read, write) = pipe_pair()?;
        let (parent, child) = match pipe.way {
            Way::In => (write, read),
            Way::Out => (read, write),
            Way::Given(_) | Way::Null | Way::Inherit => unreachable!("only In and Out make pipes"),
        };
        // Move the source above every child target: ordered dup2 actions can
        // then never overwrite the source of a later action.
        // SAFETY: `child` is open, and fcntl duplicates it with CLOEXEC.
        let high = fd(unsafe { libc::fcntl(child.as_raw_fd(), libc::F_DUPFD_CLOEXEC, start) })?;
        parents.push(Some(parent));
        children.push(Some(high));
    }
    let mut nulls = Vec::with_capacity(3);
    for standard in 0..3_u32 {
        if command.pipes.iter().any(|pipe| pipe.child == standard) {
            nulls.push(None);
            continue;
        }
        let flags = if standard == 0 { libc::O_RDONLY } else { libc::O_WRONLY };
        let name = c"/dev/null";
        // SAFETY: static NUL-terminated path.
        let null = fd(unsafe { libc::open(name.as_ptr(), flags | libc::O_CLOEXEC) })?;
        // Keep every source above every child target, including /dev/null.
        // SAFETY: `null` is open and fcntl makes a separate CLOEXEC source.
        let high = fd(unsafe { libc::fcntl(null.as_raw_fd(), libc::F_DUPFD_CLOEXEC, start) })?;
        nulls.push(Some(high));
    }
    Ok((dir, parents, children, nulls))
}

fn child_actions(
    actions: &mut libc::posix_spawn_file_actions_t,
    command: &Spawn,
    children: &[Option<OwnedFd>],
) -> Result<(), i32> {
    for (pipe, child) in command.pipes.iter().zip(children) {
        let to = i32::try_from(pipe.child).map_err(|_| libc::EINVAL)?;
        if pipe.way == Way::Inherit {
            // SAFETY: actions is initialized; inherit exempts this descriptor from
            // POSIX_SPAWN_CLOEXEC_DEFAULT without opening or duplicating it.
            action(unsafe { posix_spawn_file_actions_addinherit_np(ptr::from_mut(actions), to) })?;
            continue;
        }
        match child {
            Some(child) => {
                // SAFETY: both descriptors are valid, and actions is initialized.
                action(unsafe {
                    libc::posix_spawn_file_actions_adddup2(ptr::from_mut(actions), child.as_raw_fd(), to)
                })?;
            }
            None => {
                // SAFETY: the static path and initialized actions remain live through spawn.
                action(unsafe {
                    libc::posix_spawn_file_actions_addopen(
                        ptr::from_mut(actions),
                        to,
                        c"/dev/null".as_ptr(),
                        libc::O_RDWR,
                        0,
                    )
                })?;
            }
        }
    }
    Ok(())
}

pub(crate) fn spawn(command: &mut Spawn) -> Result<Done, Error> {
    if command.reach.is_some() {
        return Err(Error::Reach(skein_io::kernel::Unenforced::Unsupported));
    }
    spawn_prepared(command, None).map_err(map_error)
}

fn spawn_prepared(command: &mut Spawn, terminal: Option<&CString>) -> Result<Done, i32> {
    let path = cstring(&command.program)?;
    let (dir, parents, children, nulls) = prepare(command)?;
    let argv = std::iter::once(&command.program)
        .chain(command.args.iter())
        .map(|v| cstring(v))
        .collect::<Result<Vec<_>, _>>()?;
    let env = command.env.iter().map(|v| cstring(v)).collect::<Result<Vec<_>, _>>()?;
    let mut argv_ptrs: Vec<*mut libc::c_char> = argv.iter().map(|v| v.as_ptr().cast_mut()).collect();
    argv_ptrs.push(ptr::null_mut());
    let mut env_ptrs: Vec<*mut libc::c_char> = env.iter().map(|v| v.as_ptr().cast_mut()).collect();
    env_ptrs.push(ptr::null_mut());
    if let Some(name) = terminal {
        let mut sources = Vec::with_capacity(children.len());
        let maximum = command.pipes.iter().map(|pipe| pipe.child).max().unwrap_or(2).max(2);
        let from = i32::try_from(maximum).map_err(|_| libc::EINVAL)?.checked_add(1).ok_or(libc::EINVAL)?;
        for child in children {
            sources.push(if let Some(child) = child {
                child
            } else {
                // SAFETY: static NUL-terminated path; prepared before fork.
                let null = fd(unsafe { libc::open(c"/dev/null".as_ptr(), libc::O_RDWR | libc::O_CLOEXEC) })?;
                high_fd(&null, from)?
            });
        }
        let pid = fork_terminal(command, &path, name, &dir, &sources, &nulls, &argv_ptrs, &env_ptrs)?;
        return finish_spawn(command, pid, parents);
    }
    let mut actions = MaybeUninit::<libc::posix_spawn_file_actions_t>::uninit();
    // SAFETY: initialization writes the action structure and returns 0 when valid.
    action(unsafe { libc::posix_spawn_file_actions_init(actions.as_mut_ptr()) })?;
    // SAFETY: initialized above; destroy after all additions and spawn.
    let mut actions = unsafe { actions.assume_init() };
    let result = (|| {
        // SAFETY: the actions pointer stays live through posix_spawn.
        action(unsafe { libc::posix_spawn_file_actions_addfchdir_np(ptr::from_mut(&mut actions), dir.as_raw_fd()) })?;
        child_actions(&mut actions, command, &children)?;
        for (to, maybe_null) in nulls.iter().enumerate() {
            if let Some(null) = maybe_null {
                // SAFETY: the /dev/null descriptor is valid.
                action(unsafe {
                    libc::posix_spawn_file_actions_adddup2(
                        ptr::from_mut(&mut actions),
                        null.as_raw_fd(),
                        i32::try_from(to).expect("0..3"),
                    )
                })?;
            }
        }
        let mut attributes = MaybeUninit::<libc::posix_spawnattr_t>::uninit();
        // SAFETY: init writes the structure, which is used only on success.
        action(unsafe { libc::posix_spawnattr_init(attributes.as_mut_ptr()) })?;
        // SAFETY: initialized above; destroyed after the spawn attempt.
        let mut attributes = unsafe { attributes.assume_init() };
        let spawned: Result<libc::pid_t, i32> = (|| {
            // SAFETY: sigemptyset initializes this plain C signal set.
            let mut empty: libc::sigset_t = unsafe { std::mem::zeroed() };
            // SAFETY: empty is writable and lives through the attribute copy.
            action(unsafe { libc::sigemptyset(ptr::from_mut(&mut empty)) })?;
            // SAFETY: the initialized attributes receive a copy of the mask.
            action(unsafe { libc::posix_spawnattr_setsigmask(ptr::from_mut(&mut attributes), ptr::from_ref(&empty)) })?;
            // SAFETY: defaults is initialized before being copied to the attributes.
            let mut defaults: libc::sigset_t = unsafe { std::mem::zeroed() };
            // SAFETY: defaults is live writable signal-set storage.
            super::status(unsafe { libc::sigemptyset(ptr::from_mut(&mut defaults)) })?;
            for signal in [libc::SIGINT, libc::SIGTERM, libc::SIGHUP, libc::SIGWINCH, libc::SIGPIPE] {
                // SAFETY: defaults remains live initialized storage.
                super::status(unsafe { libc::sigaddset(ptr::from_mut(&mut defaults), signal) })?;
            }
            // SAFETY: initialized attributes copy the live default signal set.
            action(unsafe {
                libc::posix_spawnattr_setsigdefault(ptr::from_mut(&mut attributes), ptr::from_ref(&defaults))
            })?;
            // SAFETY: pgroup zero makes this child its own group leader.
            action(unsafe { libc::posix_spawnattr_setpgroup(ptr::from_mut(&mut attributes), 0) })?;
            // SAFETY: the initialized attributes accept the flags.
            action(unsafe {
                libc::posix_spawnattr_setflags(
                    ptr::from_mut(&mut attributes),
                    i16::try_from(
                        libc::POSIX_SPAWN_SETSIGMASK
                            | libc::POSIX_SPAWN_SETSIGDEF
                            | libc::POSIX_SPAWN_SETPGROUP
                            | libc::POSIX_SPAWN_CLOEXEC_DEFAULT,
                    )
                    .expect("spawn flag fits i16"),
                )
            })?;
            let mut pid = 0;
            // SAFETY: all arrays are NUL-terminated and stable for the call;
            // the initialized actions and attributes live through it.
            let rc = unsafe {
                libc::posix_spawn(
                    ptr::from_mut(&mut pid),
                    path.as_ptr(),
                    ptr::from_ref(&actions),
                    ptr::from_ref(&attributes),
                    argv_ptrs.as_ptr(),
                    env_ptrs.as_ptr(),
                )
            };
            action(rc)?;
            Ok(pid)
        })();
        // SAFETY: no spawn call can still read the attributes.
        let _destroyed = unsafe { libc::posix_spawnattr_destroy(ptr::from_mut(&mut attributes)) };
        finish_spawn(command, spawned?, parents)
    })();
    // SAFETY: the actions object was initialized and is no longer used.
    let _destroyed = unsafe { libc::posix_spawn_file_actions_destroy(ptr::from_mut(&mut actions)) };
    result
}

pub(crate) fn resources(who: i32) -> Result<Resources, Error> {
    // SAFETY: rusage is a C output record initialized before its fields are read.
    let mut value: libc::rusage = unsafe { std::mem::zeroed() };
    // SAFETY: value is writable for the duration of this synchronous call.
    if unsafe { libc::getrusage(who, ptr::from_mut(&mut value)) } != 0 {
        return Err(Error::Other(last_errno()));
    }
    decode_resources(value)
}

fn decode_resources(value: libc::rusage) -> Result<Resources, Error> {
    Ok(Resources {
        user: cpu(value.ru_utime)?,
        system: cpu(value.ru_stime)?,
        peak_rss_bytes: u64::try_from(value.ru_maxrss).map_err(|_| Error::Other(libc::EOVERFLOW))?,
    })
}

fn finish_spawn(command: &mut Spawn, pid: libc::pid_t, parents: Vec<Option<OwnedFd>>) -> Result<Done, i32> {
    let handle = match child_handle(pid) {
        Ok(handle) => handle,
        Err(errno) => {
            // SAFETY: this is our newly created, unreaped child's group.
            let _killed = unsafe { libc::killpg(pid, libc::SIGKILL) };
            reap_pid(pid);
            return Err(errno);
        }
    };
    for (pipe, parent) in command.pipes.iter_mut().zip(parents) {
        if let Some(parent) = parent {
            pipe.parent = Some(Fd::new(parent.into_raw_fd()));
        }
    }
    Ok(Done::Spawned {
        pidfd: handle,
        sender: skein_io::kernel::Sender::new(u64::try_from(pid).expect("a child pid is positive")),
    })
}

fn child_handle(pid: libc::pid_t) -> Result<Fd, i32> {
    let queue = kqueue::open()?;
    // XNU bsd_kern_kern_event.c:1213-1218 records only requested notes.
    // A stop posts NOTE_SIGNAL (bsd_kern_kern_sig.c:2124-2125), not the
    // NOTE_EXIT posted at termination (bsd_kern_kern_exit.c:2561-2562).
    match watch_exit(queue.as_raw_fd(), pid) {
        Ok(()) => {}
        Err(libc::ESRCH) => {
            // An already exited child is still ours and unreaped. Keep its
            // handle readable even though EVFILT_PROC can no longer attach.
            kqueue::change(queue.as_raw_fd(), kqueue::event(1, libc::EVFILT_USER, libc::EV_ADD, 0))?;
            kqueue::change(queue.as_raw_fd(), kqueue::event(1, libc::EVFILT_USER, 0, libc::NOTE_TRIGGER))?;
        }
        Err(errno) => return Err(errno),
    }
    let handle = Fd::new(queue.into_raw_fd());
    let prior = CHILDREN.lock().expect("child table is not poisoned").insert(handle, Child { pid, reaped: false });
    assert!(prior.is_none(), "a new descriptor has no child table entry");
    Ok(handle)
}

fn watch_exit(queue: i32, pid: libc::pid_t) -> Result<(), i32> {
    let ident = usize::try_from(pid).map_err(|_| libc::EINVAL)?;
    kqueue::change(queue, kqueue::event(ident, libc::EVFILT_PROC, libc::EV_ADD, libc::NOTE_EXIT))
}

pub(crate) fn open_child_pidfd(pid: u32, parent: u32) -> Result<Fd, Error> {
    let pid = libc::pid_t::try_from(pid).map_err(|_| Error::InvalidArgument)?;
    if pid <= 1 || parent <= 1 || libc::pid_t::try_from(parent).is_err() {
        return Err(Error::InvalidArgument);
    }
    let queue = kqueue::open().map_err(map_error)?;
    watch_exit(queue.as_raw_fd(), pid).map_err(map_error)?;
    let actual = super::group::process_parent(pid);
    // Check the watch even if libproc missed the process: an exit posted
    // after binding is NotFound, not a failure to bind it (ESRCH).
    if pidfd_exited(Fd::new(queue.as_raw_fd()))? || actual.map_err(map_error)? != parent {
        return Err(Error::NotFound);
    }
    let handle = Fd::new(queue.into_raw_fd());
    let prior = KEPT.lock().expect("keeper table is not poisoned").insert(handle, pid);
    assert!(prior.is_none(), "a new descriptor has no keeper table entry");
    Ok(handle)
}

pub(crate) fn pidfd_exited(handle: Fd) -> Result<bool, Error> {
    super::wait_readable(handle, skein_lib::Duration::ZERO).map_err(map_error)
}

pub(crate) fn signal_kept_child(handle: Fd, signal: Signal, to: Target) -> Result<(), Error> {
    let kept = KEPT.lock().expect("keeper table is not poisoned");
    if let Some(&pid) = kept.get(&handle) {
        if to == Target::Group {
            return Err(Error::InvalidArgument);
        }
        if pidfd_exited(handle)? {
            return Err(Error::Other(libc::ESRCH));
        }
        // SAFETY: kill takes only integers. Unlike a pidfd it cannot bind
        // this signal to the watch; the exit poll is immediately before kill.
        return action(unsafe { libc::kill(pid, signal_number(signal)) }).map_err(map_error);
    }
    drop(kept);
    signal_child(handle, signal, to).map(|_| ())
}

pub(crate) fn forget(handle: Fd) {
    let _removed = CHILDREN.lock().expect("child table is not poisoned").remove(&handle);
    signals::forget(handle);
}

pub(super) fn child_id(handle: Fd) -> Result<u32, Error> {
    let children = CHILDREN.lock().expect("child table is not poisoned");
    let child = children.get(&handle).ok_or(Error::Other(libc::EBADF))?;
    u32::try_from(child.pid).map_err(|_| Error::Other(libc::EOVERFLOW))
}

// Diagnostic Other values for macOS run 40003540284's stopped-child Wait.
// Negative values cannot collide with Darwin errno numbers (runtime/readiness.md, 5).
const WAIT_REAPED: i32 = -10_001;
const WAITID_NO_CHILD: i32 = -10_002;

/// An `EINTR` is returned, not retried (runtime/readiness.md, 4).
pub(crate) fn poll_child(handle: Fd, reap: bool) -> Result<Option<Exit>, Error> {
    let mut children = CHILDREN.lock().expect("child table is not poisoned");
    let child = children.get_mut(&handle).ok_or(Error::Other(libc::EBADF))?;
    if child.reaped {
        return Err(Error::Other(WAIT_REAPED));
    }
    // SAFETY: siginfo_t is local C output storage, valid when zeroed.
    let mut info: libc::siginfo_t = unsafe { std::mem::zeroed() };
    // XNU bsd_kern_kern_exit.c:3270-3276 skips stops without WSTOPPED;
    // 3364-3380 leaves info untouched when WNOHANG finds no exit.
    // SAFETY: pid names this table's unreaped child; info is exclusive
    // writable storage. Holding the lock excludes signal/reap races.
    super::status(unsafe {
        libc::waitid(
            libc::P_PID,
            u32::try_from(child.pid).expect("positive pid"),
            ptr::from_mut(&mut info),
            libc::WEXITED | libc::WNOHANG | if reap { 0 } else { libc::WNOWAIT },
        )
    })
    .map_err(|errno| Error::Other(if errno == libc::ECHILD { WAITID_NO_CHILD } else { errno }))?;
    if info.si_pid == 0 {
        return Ok(None);
    }
    // SAFETY: waitid filled the child-status union when si_pid is nonzero.
    let status = unsafe { info.si_status() };
    let (result, mark_reaped) = decode_child_wait(reap, info.si_code, status);
    if mark_reaped {
        child.reaped = true;
    }
    if result.is_err() {
        eprintln!(
            "Darwin poll_child: unexpected waitid status: handle={handle:?}, pid={}, reap={reap}, si_pid={}, si_code={}, si_status={status}",
            child.pid, info.si_pid, info.si_code,
        );
    }
    result
}

/// Reap a child whose exit has already been observed, including its accounting.
pub(crate) fn reap_with_usage(handle: Fd) -> Result<Resources, Error> {
    let mut children = CHILDREN.lock().expect("child table is not poisoned");
    let child = children.get_mut(&handle).ok_or(Error::Other(libc::EBADF))?;
    if child.reaped {
        return Err(Error::Other(WAIT_REAPED));
    }
    let mut status = 0;
    // SAFETY: rusage is a C output record; wait4 fills it on a successful reap.
    let mut usage: libc::rusage = unsafe { std::mem::zeroed() };
    // SAFETY: under the lock the pid names this unreaped child; wait4 writes
    // only to these live output records, and WNOHANG makes the call nonblocking.
    let waited = unsafe { libc::wait4(child.pid, &mut status, libc::WNOHANG, &mut usage) };
    if waited <= 0 {
        return Err(Error::Other(if waited == 0 { libc::EAGAIN } else { last_errno() }));
    }
    child.reaped = true;
    decode_resources(usage)
}

pub(crate) fn signal_child(handle: Fd, signal: Signal, to: Target) -> Result<Done, Error> {
    let children = CHILDREN.lock().expect("child table is not poisoned");
    let child = children.get(&handle).ok_or(Error::Other(libc::EBADF))?;
    if child.reaped {
        return Err(Error::Other(libc::ESRCH));
    }
    let number = signal_number(signal);
    match to {
        Target::Child => {
            // SAFETY: the lock keeps this pid unreaped throughout kill.
            let rc = unsafe { libc::kill(child.pid, number) };
            super::status(rc).map_err(map_error)?;
        }
        Target::Group => {
            // SAFETY: this unreaped child leads its own group; killpg takes integers.
            let rc = unsafe { libc::killpg(child.pid, number) };
            if rc != 0 {
                let errno = last_errno();
                crate::posix::group::refused_group_signal(errno, || {
                    // The table lock also keeps the leader unreaped during this reading.
                    let group = u32::try_from(child.pid).map_err(|_| Error::InvalidArgument)?;
                    super::group::group_has_running_member(group, number)
                })?;
            }
        }
    }
    Ok(Done::Nothing)
}

/// Descriptors made for a service hosted by a real-world harness.
#[derive(Debug)]
pub struct HostedPipes {
    pub pidfd: Fd,
    pub pipes: Vec<(u32, Fd)>,
    pub signal: Fd,
    pub signal_writer: Fd,
}

pub(crate) fn hosted_pipes(command: &mut Spawn) -> Result<HostedPipes, Error> {
    let (_dir, parents, children, _nulls) = prepare(command).map_err(map_error)?;
    let (signal, signal_writer) = signal_pipe()?;
    let placeholder = match kqueue::open() {
        Ok(queue) => queue,
        Err(errno) => {
            close_keeper_fd(signal);
            close_keeper_fd(signal_writer);
            return Err(map_error(errno));
        }
    };
    let mut sources = Vec::with_capacity(children.len());
    for child in children {
        sources.push(match child {
            Some(child) => child,
            None => {
                // SAFETY: a static NUL-terminated path; this is the hosted child's descriptor.
                fd(unsafe { libc::open(c"/dev/null".as_ptr(), libc::O_RDWR | libc::O_CLOEXEC) }).map_err(map_error)?
            }
        });
    }
    let pipes =
        command.pipes.iter().zip(sources).map(|(pipe, child)| (pipe.child, Fd::new(child.into_raw_fd()))).collect();
    for (pipe, parent) in command.pipes.iter_mut().zip(parents) {
        if let Some(parent) = parent {
            pipe.parent = Some(Fd::new(parent.into_raw_fd()));
        }
    }
    Ok(HostedPipes { pidfd: Fd::new(placeholder.into_raw_fd()), pipes, signal, signal_writer })
}

pub(crate) fn signal_pipe() -> Result<(Fd, Fd), Error> {
    let (reader, writer) = pipe_pair().map_err(map_error)?;
    super::nonblocking(Fd::new(writer.as_raw_fd())).map_err(map_error)?;
    let reader = Fd::new(reader.into_raw_fd());
    signals::remember_pipe(reader);
    Ok((reader, Fd::new(writer.into_raw_fd())))
}

pub(crate) fn write_signal(writer: Fd, signal: skein_io::kernel::ServiceSignal) -> Result<(), Error> {
    let number = match signal {
        skein_io::kernel::ServiceSignal::Interrupt => libc::SIGINT,
        skein_io::kernel::ServiceSignal::Terminate => libc::SIGTERM,
        skein_io::kernel::ServiceSignal::Hangup => libc::SIGHUP,
    };
    let bytes = number.to_ne_bytes();
    let count = super::write(writer, &bytes).map_err(map_error)?;
    if skein_lib::usize_of(count) == bytes.len() { Ok(()) } else { Err(Error::Other(libc::EIO)) }
}

pub(crate) fn signal_current_thread(signal: skein_io::kernel::ServiceSignal) -> Result<(), Error> {
    let number = match signal {
        skein_io::kernel::ServiceSignal::Interrupt => libc::SIGINT,
        skein_io::kernel::ServiceSignal::Terminate => libc::SIGTERM,
        skein_io::kernel::ServiceSignal::Hangup => libc::SIGHUP,
    };
    // The signal goes to the process: XNU reports a signal to EVFILT_SIGNAL
    // only when it is sent to the process, never one sent to a thread
    // (bsd/kern/kern_sig.c, psignal_internal: `PSIG_THREAD` skips
    // `proc_knote`). Ignored, it then reaches no thread.
    let process = libc::pid_t::try_from(std::process::id()).expect("a process id fits pid_t");
    // SAFETY: kill names this process, whose caller has already installed
    // its signal kqueue and dispositions.
    action(unsafe { libc::kill(process, number) }).map_err(map_error)
}

pub(crate) fn close_keeper_fd(descriptor: Fd) {
    let _removed = KEPT.lock().expect("keeper table is not poisoned").remove(&descriptor);
    forget(descriptor);
    let _closed = super::close(descriptor);
}

pub(crate) fn abandon_binary(handle: Option<Fd>, descriptors: &[Fd]) {
    if let Some(handle) = handle {
        let mut children = CHILDREN.lock().expect("child table is not poisoned");
        if let Some(child) = children.get_mut(&handle)
            && !child.reaped
        {
            // SAFETY: this table entry still owns the unreaped child identity.
            let _killed = unsafe { libc::killpg(child.pid, libc::SIGKILL) };
            reap_pid(child.pid);
            child.reaped = true;
        }
    }
    for descriptor in descriptors {
        close_keeper_fd(*descriptor);
    }
}

fn reap_pid(pid: libc::pid_t) {
    let _waited = retry(|| {
        // SAFETY: waitpid targets only this parent's child; status is not requested.
        let rc = unsafe { libc::waitpid(pid, ptr::null_mut(), 0) };
        if rc < 0 { Err(last_errno()) } else { Ok(()) }
    });
}

pub(crate) fn start_binary(command: &mut Spawn, terminal: bool, cgroup: Option<Fd>) -> Result<(Fd, Option<Fd>), Error> {
    if cgroup.is_some() {
        return Err(Error::InvalidArgument);
    }
    let terminal = if terminal { Some(open_terminal().map_err(map_error)?) } else { None };
    if terminal.is_some() && command.pipes.iter().any(|pipe| pipe.child < 2) {
        return Err(Error::InvalidArgument);
    }
    let done = spawn_prepared(command, terminal.as_ref().map(|(_, name)| name)).map_err(map_error)?;
    let Done::Spawned { pidfd, .. } = done else { unreachable!("a spawn returns a child handle") };
    Ok((pidfd, terminal.map(|(master, _)| Fd::new(master.into_raw_fd()))))
}

fn open_terminal() -> Result<(OwnedFd, CString), i32> {
    // SAFETY: posix_openpt returns a fresh, uniquely owned terminal master.
    let master = fd(unsafe { libc::posix_openpt(libc::O_RDWR | libc::O_NOCTTY) })?;
    super::cloexec(Fd::new(master.as_raw_fd()))?;
    // SAFETY: the live descriptor is a pseudo-terminal master.
    super::status(unsafe { libc::grantpt(master.as_raw_fd()) })?;
    // SAFETY: grantpt succeeded on the live master.
    super::status(unsafe { libc::unlockpt(master.as_raw_fd()) })?;
    // SAFETY: ptsname returns a terminated name on success, copied before
    // any other ptsname call; the shell serializes terminal creation.
    let name = unsafe { libc::ptsname(master.as_raw_fd()) };
    if name.is_null() {
        return Err(last_errno());
    }
    // SAFETY: successful ptsname returned a live NUL-terminated name.
    let name = unsafe { CStr::from_ptr(name) }.to_owned();
    Ok((master, name))
}

fn high_fd(descriptor: &OwnedFd, from: i32) -> Result<OwnedFd, i32> {
    // SAFETY: descriptor is live; fcntl creates a separate close-on-exec fd.
    fd(unsafe { libc::fcntl(descriptor.as_raw_fd(), libc::F_DUPFD_CLOEXEC, from) })
}

// All borrowed data and every descriptor in this plan exist before fork.
struct TerminalPlan<'a> {
    path: &'a CString,
    slave: &'a CString,
    argv: &'a [*mut libc::c_char],
    env: &'a [*mut libc::c_char],
    dup: &'a [(i32, i32)],
    cwd: i32,
    error: i32,
    from: i32,
    until: i32,
    empty: libc::sigset_t,
}

#[expect(clippy::too_many_arguments, reason = "all spawn storage is prepared before fork and borrowed through exec")]
fn fork_terminal(
    command: &Spawn,
    path: &CString,
    slave: &CString,
    dir: &OwnedFd,
    children: &[OwnedFd],
    nulls: &[Option<OwnedFd>],
    argv: &[*mut libc::c_char],
    env: &[*mut libc::c_char],
) -> Result<libc::pid_t, i32> {
    let maximum = command.pipes.iter().map(|pipe| pipe.child).max().unwrap_or(2).max(2);
    let from = i32::try_from(maximum).map_err(|_| libc::EINVAL)?.checked_add(1).ok_or(libc::EINVAL)?;
    let cwd = high_fd(dir, from)?;
    let mut dup = Vec::new();
    for (pipe, source) in command.pipes.iter().zip(children) {
        dup.push((source.as_raw_fd(), i32::try_from(pipe.child).map_err(|_| libc::EINVAL)?));
    }
    for (to, source) in nulls.iter().enumerate().skip(2) {
        if let Some(source) = source {
            dup.push((source.as_raw_fd(), i32::try_from(to).map_err(|_| libc::EINVAL)?));
        }
    }
    let (reader, writer) = pipe_pair()?;
    let high_writer = high_fd(&writer, from)?;
    drop(writer);
    let writer = high_writer;
    let until = crate::posix::parent_death::close_bound()?;
    // SAFETY: sigset_t is writable C storage initialized by sigemptyset.
    let mut empty: libc::sigset_t = unsafe { std::mem::zeroed() };
    // SAFETY: empty remains exclusive until this initialization returns.
    super::status(unsafe { libc::sigemptyset(ptr::from_mut(&mut empty)) })?;
    let plan = TerminalPlan {
        path,
        slave,
        argv,
        env,
        dup: &dup,
        cwd: cwd.as_raw_fd(),
        error: writer.as_raw_fd(),
        from,
        until,
        empty,
    };
    // SAFETY: the child uses only the prepared plan and async-signal-safe
    // calls, plus the terminal ioctl; it never returns into Rust destructors.
    let pid = unsafe { libc::fork() };
    if pid < 0 {
        return Err(last_errno());
    }
    if pid == 0 {
        terminal_child(&plan);
    }
    drop(writer);
    let mut bytes = [0; size_of::<i32>()];
    let mut used = 0;
    let result = loop {
        let room = bytes.get_mut(used..).expect("error record has remaining capacity");
        match super::read(Fd::new(reader.as_raw_fd()), room) {
            Ok(0) if used == 0 => break Ok(pid),
            Ok(0) => break Err(libc::EIO),
            Ok(count) => {
                used = used.checked_add(skein_lib::usize_of(count)).expect("read fits the remaining buffer");
                if used == bytes.len() {
                    break Err(i32::from_ne_bytes(bytes));
                }
            }
            Err(errno) => break Err(errno),
        }
    };
    if result.is_err() {
        // SAFETY: pid is the newly forked child, still ours until reap_pid.
        let _killed = unsafe { libc::kill(pid, libc::SIGKILL) };
        reap_pid(pid);
    }
    result
}

fn terminal_child(plan: &TerminalPlan<'_>) -> ! {
    // SAFETY: setsid uses no pointers and runs before any terminal open.
    if unsafe { libc::setsid() } < 0 {
        child_failed(plan.error);
    }
    // Close-on-exec, so that this descriptor, below the closing range when a
    // target is high, is not inherited: its duplicates as 0 and 1 are.
    // SAFETY: slave is prepared, terminated and live across the fork.
    let terminal = unsafe { libc::open(plan.slave.as_ptr(), libc::O_RDWR | libc::O_CLOEXEC) };
    if terminal < 0 {
        child_failed(plan.error);
    }
    // SAFETY: the child owns this terminal and is a new session leader.
    if unsafe { libc::ioctl(terminal, TIOCSCTTY, 0) } < 0 {
        child_failed(plan.error);
    }
    for to in [0, 1] {
        // SAFETY: terminal is live; these integer targets are stdin/stdout.
        if unsafe { libc::dup2(terminal, to) } < 0 {
            child_failed(plan.error);
        }
    }
    for &(source, to) in plan.dup {
        // SAFETY: prepared sources lie above every target and remain open.
        if unsafe { libc::dup2(source, to) } < 0 {
            child_failed(plan.error);
        }
    }
    // SAFETY: cwd was duplicated above all child targets before fork.
    if unsafe { libc::fchdir(plan.cwd) } < 0 {
        child_failed(plan.error);
    }
    for descriptor in plan.from..plan.until {
        if descriptor != plan.error {
            // SAFETY: close only takes an integer; EBADF for a hole is harmless.
            let _closed = unsafe { libc::close(descriptor) };
        }
    }
    // SAFETY: empty is a preinitialized empty signal mask, live through the call.
    if unsafe { libc::sigprocmask(libc::SIG_SETMASK, ptr::from_ref(&plan.empty), ptr::null_mut()) } < 0 {
        child_failed(plan.error);
    }
    for signal in [libc::SIGINT, libc::SIGTERM, libc::SIGHUP, libc::SIGWINCH, libc::SIGPIPE] {
        // SAFETY: SIG_DFL is a fixed disposition, no callback or allocation.
        if unsafe { libc::signal(signal, libc::SIG_DFL) } == libc::SIG_ERR {
            child_failed(plan.error);
        }
    }
    // SAFETY: all strings and terminated arrays were prepared before fork.
    let _failed = unsafe { libc::execve(plan.path.as_ptr(), plan.argv.as_ptr().cast(), plan.env.as_ptr().cast()) };
    child_failed(plan.error)
}

fn child_failed(writer: i32) -> ! {
    // SAFETY: __error is this thread's errno slot; read it before another call.
    let errno_slot = unsafe { libc::__error() };
    // SAFETY: errno_slot names the live thread-local errno integer.
    let errno = unsafe { *errno_slot };
    let bytes = errno.to_ne_bytes();
    // SAFETY: four initialized bytes are below PIPE_BUF and the descriptor
    // is the child's dedicated blocking error-pipe writer.
    while unsafe { libc::write(writer, bytes.as_ptr().cast(), bytes.len()) } < 0 {
        // SAFETY: errno is thread-local; retry only an interrupted write.
        if unsafe { *errno_slot } != libc::EINTR {
            break;
        }
    }
    // SAFETY: _exit terminates the child without destructors or libc cleanup.
    unsafe { libc::_exit(127) }
}

#[cfg(test)]
#[path = "../process_actions_tests.rs"]
mod tests;
