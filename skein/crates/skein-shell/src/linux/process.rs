//! Synchronous child creation, signalling and polling for both Linux backends.
//!
//! # The `unsafe`, and why it is sound
//!
//! Spawn actions, attributes, strings and pointer arrays stay initialized
//! and live until spawn returns; the kernel retains no borrowed memory.
//! Temporary descriptors have one owner and are transferred once on success.
//! Signal sets, status records, usage records and poll records are local
//! initialized C storage, borrowed only for each synchronous call. Signal,
//! descriptor and process-control calls otherwise take integer arguments.

#![expect(
    clippy::disallowed_types,
    reason = "OwnedFd closes temporary spawn descriptors on failure; Command is consumed only by child-side exec"
)]

use crate::posix::process::{action, cpu, cstring};
pub(crate) use crate::posix::process::{block_sigpipe, map_error, signal_number, usage};
use std::ffi::CString;
use std::mem::MaybeUninit;
use std::os::fd::{AsRawFd, FromRawFd, IntoRawFd, OwnedFd};
use std::ptr;

use skein_io::kernel::{Done, Error, Fd, Resources, Signal, Spawn, Target, Way};

pub(super) mod spawned;

unsafe extern "C" {
    fn pidfd_getpid(pidfd: libc::c_int) -> libc::pid_t;
    fn posix_spawnattr_setcgroup_np(attributes: *mut libc::posix_spawnattr_t, cgroup: libc::c_int) -> libc::c_int;
    fn pidfd_spawn(
        pidfd: *mut libc::c_int,
        path: *const libc::c_char,
        actions: *const libc::posix_spawn_file_actions_t,
        attr: *const libc::posix_spawnattr_t,
        argv: *const *mut libc::c_char,
        envp: *const *mut libc::c_char,
    ) -> libc::c_int;
}

fn fd(raw: i32) -> Result<OwnedFd, i32> {
    if raw < 0 {
        Err(super::last_errno())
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
    use crate::process::ExecFailure;
    use std::os::unix::process::CommandExt;

    // SAFETY: PR_SET_PDEATHSIG takes a signal number and unused integer
    // arguments; it borrows no memory and changes only the calling process.
    if unsafe { libc::prctl(libc::PR_SET_PDEATHSIG, signal_number(signal), 0, 0, 0) } != 0 {
        return ExecFailure::Setup(std::io::Error::last_os_error());
    }
    // SAFETY: getppid takes no arguments and borrows no memory.
    let current_parent = unsafe { libc::getppid() };
    if u32::try_from(current_parent).ok() != Some(parent) {
        return ExecFailure::Setup(std::io::Error::new(std::io::ErrorKind::NotFound, "parent changed before exec"));
    }
    ExecFailure::Exec(command.exec())
}

#[expect(clippy::disallowed_types, reason = "a test kit needs a Command and Child without its own exec binary")]
pub(crate) fn spawn_dying_with_parent(
    command: &mut std::process::Command,
    signal: Signal,
) -> std::io::Result<std::process::Child> {
    use std::os::unix::process::CommandExt;

    let parent = std::process::id();
    let number = signal_number(signal);
    let before_exec = move || {
        // SAFETY: PR_SET_PDEATHSIG takes only integers and borrows no
        // memory; this async-signal-safe syscall may run between fork and exec.
        if unsafe { libc::prctl(libc::PR_SET_PDEATHSIG, number, 0, 0, 0) } != 0 {
            return Err(std::io::Error::last_os_error());
        }
        // SAFETY: getppid borrows no memory and is async-signal-safe,
        // so it may run between fork and exec.
        let current_parent = unsafe { libc::getppid() };
        if u32::try_from(current_parent).ok() != Some(parent) {
            // Spawn carries only errno across its child error pipe.
            // ESRCH marks the missing parent without allocating here;
            // the spawning process supplies the diagnostic below.
            return Err(std::io::Error::from_raw_os_error(libc::ESRCH));
        }
        Ok(())
    };
    // SAFETY: the hook calls only async-signal-safe prctl and getppid,
    // which borrow no memory, and returns allocation-free errno errors.
    unsafe { command.pre_exec(before_exec) };

    command.spawn().map_err(|error| {
        if error.raw_os_error() == Some(libc::ESRCH) {
            std::io::Error::new(std::io::ErrorKind::NotFound, "parent changed before exec")
        } else {
            error
        }
    })
}

/// The real-loop watcher tests use Linux's process-exit handles.
/// Raw descriptors keep the post-fork watcher free of Rust destructors.
pub(crate) fn open_exit_watch(parent: i32, program: i32) -> Result<(i32, i32), i32> {
    let open = |pid: i32| {
        // SAFETY: pidfd_open takes a numeric pid and returns a fresh descriptor.
        let raw = unsafe { libc::syscall(libc::SYS_pidfd_open, pid, 0) };
        if raw < 0 { Err(super::last_errno()) } else { i32::try_from(raw).map_err(|_| libc::EOVERFLOW) }
    };
    let first = open(parent)?;
    match open(program) {
        Ok(second) => Ok((first, second)),
        Err(errno) => {
            // SAFETY: first is uniquely owned here and not transferred on failure.
            let _closed = unsafe { libc::close(first) };
            Err(errno)
        }
    }
}

/// Bits 1 and 2 name the parent's and program's exits respectively.
pub(crate) fn wait_exit_watch(first: i32, second: i32, _parent: i32, _program: i32) -> Result<i32, i32> {
    let mut events = [
        libc::pollfd { fd: first, events: libc::POLLIN, revents: 0 },
        libc::pollfd { fd: second, events: libc::POLLIN, revents: 0 },
    ];
    loop {
        // SAFETY: events has two initialized, exclusive records borrowed until
        // poll returns. Both descriptors belong to this watcher.
        let count = unsafe { libc::poll(events.as_mut_ptr(), 2, -1) };
        if count < 0 {
            let errno = super::last_errno();
            if errno != libc::EINTR {
                return Err(errno);
            }
            continue;
        }
        let mut exits = 0;
        for (event, bit) in events.iter().zip([1, 2]) {
            if event.revents & (libc::POLLERR | libc::POLLNVAL) != 0 {
                return Err(libc::EIO);
            }
            if event.revents & (libc::POLLIN | libc::POLLHUP) != 0 {
                exits |= bit;
            }
        }
        if exits != 0 {
            return Ok(exits);
        }
    }
}

pub(crate) fn open_signals(watch: crate::Watch) -> Result<Fd, i32> {
    // SAFETY: sigemptyset initializes this plain C signal set.
    let mut set: libc::sigset_t = unsafe { std::mem::zeroed() };
    // SAFETY: each call writes only within the live signal set.
    if unsafe { libc::sigemptyset(ptr::from_mut(&mut set)) } != 0 {
        return Err(super::last_errno());
    }
    for signal in [libc::SIGINT, libc::SIGTERM] {
        // SAFETY: set is initialized and writable.
        if unsafe { libc::sigaddset(ptr::from_mut(&mut set), signal) } != 0 {
            return Err(super::last_errno());
        }
    }
    if let crate::Watch::TerminationAndWindow = watch {
        // SAFETY: set remains initialized and writable.
        if unsafe { libc::sigaddset(ptr::from_mut(&mut set), libc::SIGWINCH) } != 0 {
            return Err(super::last_errno());
        }
    }
    if let crate::Watch::TerminationAndHangup = watch {
        // SAFETY: sigaction is a plain C record, valid output storage when zeroed.
        let mut disposition: libc::sigaction = unsafe { std::mem::zeroed() };
        // SAFETY: a null new action reads the disposition into the live output record.
        if unsafe { libc::sigaction(libc::SIGHUP, ptr::null(), ptr::from_mut(&mut disposition)) } != 0 {
            return Err(super::last_errno());
        }
        // Blocked signals reach signalfd even when ignored (runtime/shell-startup.md, 1.3).
        if disposition.sa_sigaction != libc::SIG_IGN {
            // SAFETY: set remains initialized and writable.
            if unsafe { libc::sigaddset(ptr::from_mut(&mut set), libc::SIGHUP) } != 0 {
                return Err(super::last_errno());
            }
        }
    }
    // SAFETY: sigset_t is a plain C signal set, initialized below by pthread_sigmask.
    let mut old: libc::sigset_t = unsafe { std::mem::zeroed() };
    // SAFETY: pthread_sigmask writes the prior mask into old and changes
    // only this thread's mask. The child spawn path clears its mask.
    action(unsafe { libc::pthread_sigmask(libc::SIG_BLOCK, ptr::from_ref(&set), ptr::from_mut(&mut old)) })?;
    // SAFETY: signalfd reads the initialized mask and returns a new owned fd.
    let raw = unsafe { libc::signalfd(-1, ptr::from_ref(&set), libc::SFD_CLOEXEC) };
    if raw < 0 {
        let errno = super::last_errno();
        // SAFETY: restore the prior mask after failing to create a source.
        let _restored = unsafe { libc::pthread_sigmask(libc::SIG_SETMASK, ptr::from_ref(&old), ptr::null_mut()) };
        return Err(errno);
    }
    Ok(Fd::new(raw))
}

fn directory(command: &Spawn) -> Result<OwnedFd, i32> {
    let name = if command.dir.is_empty() { b".".as_slice() } else { command.dir.as_ref() };
    let path = cstring(name)?;
    // SAFETY: open_how is a plain Linux integer structure; zero is valid.
    let mut how: libc::open_how = unsafe { std::mem::zeroed() };
    how.flags = u64::try_from(libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC).expect("positive flags");
    how.resolve = libc::RESOLVE_BENEATH | libc::RESOLVE_NO_MAGICLINKS;
    // SAFETY: the path and open_how are valid for the duration of the syscall.
    let opened = unsafe {
        libc::syscall(libc::SYS_openat2, command.root.raw(), path.as_ptr(), &how, size_of::<libc::open_how>())
    };
    fd(i32::try_from(opened).unwrap_or(-1))
}

use std::mem::size_of;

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
        let mut pair = [0_i32; 2];
        // SAFETY: `pair` has two writable descriptor slots.
        if unsafe { libc::pipe2(pair.as_mut_ptr(), libc::O_CLOEXEC) } != 0 {
            return Err(super::last_errno());
        }
        // SAFETY: `pipe2` made both ends, now owned exactly once.
        let read = unsafe { OwnedFd::from_raw_fd(pair[0]) };
        // SAFETY: pipe2 made the second descriptor separately.
        let write = unsafe { OwnedFd::from_raw_fd(pair[1]) };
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
        // closefrom starts above every requested target; standard descriptors stay open.
        if pipe.way == Way::Inherit {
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
        return spawn_reached(command, &mut crate::helper::Launcher::new());
    }
    spawn_inner(command).map_err(map_error)
}

pub(crate) fn spawn_reached(command: &mut Spawn, launcher: &mut crate::helper::Launcher) -> Result<Done, Error> {
    use skein_io::kernel::Unenforced;
    let reach = command.reach.as_ref().expect("the reached path has a reach");
    launcher.admit(reach.abi).map_err(Error::Reach)?;
    let ruleset = super::helper::domain(reach).map_err(Error::Reach)?;
    let spec = crate::helper::Spec {
        program: command.program.clone(),
        args: command.args.clone(),
        env: command.env.clone(),
        named: command.pipes.iter().map(|pipe| pipe.child).collect(),
    };
    let spec = super::helper::spec_pipe(&spec).map_err(map_error)?;
    let (read, write) = super::helper::pipe().map_err(map_error)?;
    let helper = Helper { executable: &launcher.executable, sources: [spec, write, ruleset] };
    let done = spawn_prepared(command, None, None, Some(helper)).map_err(map_error)?;
    let Done::Spawned { pidfd, .. } = done else { unreachable!("spawn makes a child") };
    if let Err(error) = super::helper::report(read) {
        let _killed = signal_child(pidfd, Signal::Kill, Target::Group);
        let _reaped = reap_helper(pidfd);
        close_keeper_fd(pidfd);
        for pipe in &mut command.pipes {
            if (pipe.way == Way::In || pipe.way == Way::Out)
                && let Some(parent) = pipe.parent.take()
            {
                close_keeper_fd(parent);
            }
        }
        return Err(error);
    }
    // No command means the startup probe: wait for its successful exit too.
    if command.program.is_empty() {
        let result = reap_helper(pidfd);
        close_keeper_fd(pidfd);
        if result != Ok(true) {
            return Err(Error::Reach(Unenforced::Helper));
        }
    }
    Ok(done)
}

fn reap_helper(pidfd: Fd) -> Result<bool, i32> {
    // SAFETY: siginfo_t is plain C output storage, zero is valid.
    let mut info: libc::siginfo_t = unsafe { std::mem::zeroed() };
    loop {
        // SAFETY: pidfd identifies our unreaped child, info lives across the call.
        let result = unsafe {
            libc::waitid(
                libc::P_PIDFD,
                u32::try_from(pidfd.raw()).expect("positive pidfd"),
                ptr::from_mut(&mut info),
                libc::WEXITED,
            )
        };
        if result == 0 {
            spawned::reaped(pidfd);
            // SAFETY: successful waitid initialized the SIGCHLD union member.
            let status = unsafe { info.si_status() };
            return Ok(info.si_code == libc::CLD_EXITED && status == 0);
        }
        let errno = super::last_errno();
        if errno != libc::EINTR {
            return Err(errno);
        }
    }
}

pub(crate) fn can_restrict(launcher: &mut crate::helper::Launcher) -> Result<(), skein_io::kernel::Unenforced> {
    use skein_io::kernel::{Reach, Unenforced};
    let mut command = Spawn {
        program: Box::new([]),
        args: Box::new([]),
        env: Box::new([]),
        root: Fd::new(libc::AT_FDCWD),
        dir: Box::new([]),
        pipes: Box::new([]),
        reach: Some(Box::new(Reach { abi: Reach::ABI, rules: Box::new([]) })),
    };
    match spawn_reached(&mut command, launcher) {
        Ok(_) => Ok(()),
        Err(Error::Reach(reason)) => Err(reason),
        Err(_) => Err(Unenforced::Helper),
    }
}

fn spawn_inner(command: &mut Spawn) -> Result<Done, i32> {
    spawn_prepared(command, None, None, None)
}

/// The helper's three sources, all close-on-exec in the service.
struct Helper<'a> {
    executable: &'a [u8],
    sources: [OwnedFd; 3],
}

#[expect(clippy::too_many_lines, reason = "keep the ordered spawn actions and their cleanup together")]
#[expect(
    clippy::needless_pass_by_value,
    reason = "helper sources must close on return, before the parent reads the report"
)]
fn spawn_prepared(
    command: &mut Spawn,
    terminal: Option<&CString>,
    cgroup: Option<Fd>,
    helper: Option<Helper<'_>>,
) -> Result<Done, i32> {
    let path = cstring(helper.as_ref().map_or(command.program.as_ref(), |helper| helper.executable))?;
    let (dir, parents, children, nulls) = prepare(command)?;
    // Put helper targets above every source too, so no dup2 overwrites a
    // source another action still needs. Ordinary spawns keep their old path.
    let helper_start = if let Some(helper) = &helper {
        let maximum = children
            .iter()
            .chain(&nulls)
            .filter_map(Option::as_ref)
            .map(AsRawFd::as_raw_fd)
            .chain(helper.sources.iter().map(AsRawFd::as_raw_fd))
            .chain(std::iter::once(dir.as_raw_fd()))
            .chain(command.pipes.iter().map(|pipe| i32::try_from(pipe.child).expect("valid child number")))
            .max()
            .unwrap_or(2)
            .max(2);
        maximum.checked_add(1).ok_or(libc::EINVAL)?
    } else {
        0
    };
    let argv = if helper.is_some() {
        let mut args = vec![path.clone(), cstring(crate::helper::MARKER.as_bytes())?];
        for offset in 0..3 {
            args.push(cstring(helper_start.checked_add(offset).ok_or(libc::EINVAL)?.to_string().as_bytes())?);
        }
        args
    } else {
        std::iter::once(&command.program)
            .chain(command.args.iter())
            .map(|v| cstring(v))
            .collect::<Result<Vec<_>, _>>()?
    };
    let env = if helper.is_some() {
        Vec::new()
    } else {
        command.env.iter().map(|v| cstring(v)).collect::<Result<Vec<_>, _>>()?
    };
    let mut argv_ptrs: Vec<*mut libc::c_char> = argv.iter().map(|v| v.as_ptr().cast_mut()).collect();
    argv_ptrs.push(ptr::null_mut());
    let mut env_ptrs: Vec<*mut libc::c_char> = env.iter().map(|v| v.as_ptr().cast_mut()).collect();
    env_ptrs.push(ptr::null_mut());
    let mut actions = MaybeUninit::<libc::posix_spawn_file_actions_t>::uninit();
    // SAFETY: initialization writes the action structure and returns 0 when valid.
    action(unsafe { libc::posix_spawn_file_actions_init(actions.as_mut_ptr()) })?;
    // SAFETY: initialized above; destroy after all additions and spawn.
    let mut actions = unsafe { actions.assume_init() };
    let result = (|| {
        // SAFETY: the actions pointer stays live through pidfd_spawn.
        action(unsafe { libc::posix_spawn_file_actions_addfchdir_np(ptr::from_mut(&mut actions), dir.as_raw_fd()) })?;
        child_actions(&mut actions, command, &children)?;
        if let Some(name) = terminal {
            // SAFETY: the child opens the slave after setsid, acquiring its
            // controlling terminal. The name and initialized actions remain live.
            action(unsafe {
                libc::posix_spawn_file_actions_addopen(ptr::from_mut(&mut actions), 0, name.as_ptr(), libc::O_RDWR, 0)
            })?;
            // SAFETY: action zero opened stdin before this duplication.
            action(unsafe { libc::posix_spawn_file_actions_adddup2(ptr::from_mut(&mut actions), 0, 1) })?;
        }
        for (to, maybe_null) in nulls.iter().enumerate() {
            if terminal.is_some() && to < 2 {
                continue;
            }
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
        let after = command.pipes.iter().map(|pipe| pipe.child).max().unwrap_or(2).max(2);
        let from = if let Some(helper) = &helper {
            for (offset, source) in helper.sources.iter().enumerate() {
                let target =
                    helper_start.checked_add(i32::try_from(offset).expect("three descriptors")).ok_or(libc::EINVAL)?;
                // SAFETY: the source is open and the target is above every source and named descriptor.
                action(unsafe {
                    libc::posix_spawn_file_actions_adddup2(ptr::from_mut(&mut actions), source.as_raw_fd(), target)
                })?;
            }
            helper_start.checked_add(3).ok_or(libc::EINVAL)?
        } else {
            i32::try_from(after).map_err(|_| libc::EINVAL)?.checked_add(1).ok_or(libc::EINVAL)?
        };
        // SAFETY: close all inherited descriptors above the requested child
        // targets, including the temporary pipe sources and cwd descriptor.
        action(unsafe { libc::posix_spawn_file_actions_addclosefrom_np(ptr::from_mut(&mut actions), from) })?;
        let mut attributes = MaybeUninit::<libc::posix_spawnattr_t>::uninit();
        // SAFETY: init writes the structure, which is used only on success.
        action(unsafe { libc::posix_spawnattr_init(attributes.as_mut_ptr()) })?;
        // SAFETY: initialized above; destroyed after the spawn attempt.
        let mut attributes = unsafe { attributes.assume_init() };
        let spawned = (|| {
            // SAFETY: sigemptyset initializes this plain C signal set.
            let mut empty: libc::sigset_t = unsafe { std::mem::zeroed() };
            // SAFETY: empty is writable and lives through the attribute copy.
            action(unsafe { libc::sigemptyset(ptr::from_mut(&mut empty)) })?;
            // SAFETY: the initialized attributes receive a copy of the mask.
            action(unsafe { libc::posix_spawnattr_setsigmask(ptr::from_mut(&mut attributes), ptr::from_ref(&empty)) })?;
            let mut group_flag = if terminal.is_some() {
                i32::from(libc::POSIX_SPAWN_SETSID)
            } else {
                // SAFETY: the initialized attributes receive zero, requesting
                // a new process group whose leader is the child (runtime/io/processes.md).
                action(unsafe { libc::posix_spawnattr_setpgroup(ptr::from_mut(&mut attributes), 0) })?;
                libc::POSIX_SPAWN_SETPGROUP
            };
            if let Some(cgroup) = cgroup {
                // SAFETY: the initialized spawn attributes receive an open cgroup descriptor;
                // glibc starts the child with CLONE_INTO_CGROUP before its exec.
                action(unsafe { posix_spawnattr_setcgroup_np(ptr::from_mut(&mut attributes), cgroup.raw()) })?;
                group_flag |= 0x100; // POSIX_SPAWN_SETCGROUP, from glibc's spawn.h.
            }
            // SAFETY: the initialized attributes accept the flags.
            action(unsafe {
                libc::posix_spawnattr_setflags(
                    ptr::from_mut(&mut attributes),
                    i16::try_from(libc::POSIX_SPAWN_SETSIGMASK | group_flag).expect("spawn flag fits i16"),
                )
            })?;
            spawned::record(|| {
                let mut pidfd = -1_i32;
                // SAFETY: all arrays are NUL-terminated and stable for the call;
                // the initialized actions and attributes live through it.
                let rc = unsafe {
                    pidfd_spawn(
                        ptr::from_mut(&mut pidfd),
                        path.as_ptr(),
                        ptr::from_ref(&actions),
                        ptr::from_ref(&attributes),
                        argv_ptrs.as_ptr(),
                        env_ptrs.as_ptr(),
                    )
                };
                action(rc)?;
                fd(pidfd)
            })
        })();
        // SAFETY: no spawn call can still read the attributes.
        let _destroyed = unsafe { libc::posix_spawnattr_destroy(ptr::from_mut(&mut attributes)) };
        let pidfd = spawned?;
        // SAFETY: pidfd_spawn returned this owned descriptor; the child is
        // unreaped, so its identity cannot be reused while io retains it.
        let pid = unsafe { pidfd_getpid(pidfd.as_raw_fd()) };
        if pid < 0 {
            let errno = super::last_errno();
            abandon_binary(Some(Fd::new(pidfd.as_raw_fd())), &[]);
            return Err(errno);
        }
        let sender = skein_io::kernel::Sender::new(u64::try_from(pid).expect("a child pid is positive"));
        for (pipe, parent) in command.pipes.iter_mut().zip(parents) {
            if let Some(parent) = parent {
                pipe.parent = Some(Fd::new(parent.into_raw_fd()));
            }
        }
        Ok(Done::Spawned { pidfd: Fd::new(pidfd.into_raw_fd()), sender })
    })();
    // SAFETY: the actions object was initialized and is no longer used.
    let _destroyed = unsafe { libc::posix_spawn_file_actions_destroy(ptr::from_mut(&mut actions)) };
    result
}

pub(crate) fn signal_child(pidfd: Fd, signal: Signal, to: Target) -> Result<Done, Error> {
    let number = signal_number(signal);
    // SAFETY: pidfd_send_signal takes no borrowed memory when siginfo is null.
    let sent = unsafe {
        libc::syscall(
            libc::SYS_pidfd_send_signal,
            pidfd.raw(),
            number,
            ptr::null::<libc::siginfo_t>(),
            match to {
                Target::Child => 0,
                Target::Group => libc::PIDFD_SIGNAL_PROCESS_GROUP,
            },
        )
    };
    if sent == 0 { Ok(Done::Nothing) } else { Err(map_error(super::last_errno())) }
}

/// Descriptors made for a service hosted by a real-world harness.
#[derive(Debug)]
pub struct HostedPipes {
    pub pidfd: Fd,
    pub pipes: Vec<(u32, Fd)>,
    pub signal: Fd,
    pub signal_writer: Fd,
}

/// Makes the same parent/child pipe pairs as spawn, without executing a program.
pub(crate) fn hosted_pipes(command: &mut Spawn) -> Result<HostedPipes, Error> {
    hosted_pipes_inner(command).map_err(map_error)
}

fn hosted_pipes_inner(command: &mut Spawn) -> Result<HostedPipes, i32> {
    let (_dir, parents, children, _nulls) = prepare(command)?;
    let (signal, signal_writer) = signal_pipe_inner()?;
    // SAFETY: eventfd makes a separate CLOEXEC descriptor used only as an
    // identity placeholder; the harness intercepts wait, signal and close.
    let placeholder = fd(unsafe { libc::eventfd(0, libc::EFD_CLOEXEC) })?;
    let mut sources = Vec::with_capacity(children.len());
    for child in children {
        sources.push(match child {
            Some(child) => child,
            // SAFETY: a static NUL-terminated path; this is the hosted child's descriptor.
            None => fd(unsafe { libc::open(c"/dev/null".as_ptr(), libc::O_RDWR | libc::O_CLOEXEC) })?,
        });
    }
    let pipes =
        command.pipes.iter().zip(sources).map(|(pipe, child)| (pipe.child, Fd::new(child.into_raw_fd()))).collect();
    for (pipe, parent) in command.pipes.iter_mut().zip(parents) {
        if let Some(parent) = parent {
            pipe.parent = Some(Fd::new(parent.into_raw_fd()));
        }
    }
    Ok(HostedPipes {
        pidfd: Fd::new(placeholder.into_raw_fd()),
        pipes,
        signal: Fd::new(signal.into_raw_fd()),
        signal_writer: Fd::new(signal_writer.into_raw_fd()),
    })
}

fn signal_pipe_inner() -> Result<(OwnedFd, OwnedFd), i32> {
    let mut pair = [0_i32; 2];
    // SAFETY: pair has two writable descriptor slots.
    if unsafe { libc::pipe2(pair.as_mut_ptr(), libc::O_CLOEXEC) } != 0 {
        return Err(super::last_errno());
    }
    // SAFETY: pipe2 returned two separately owned descriptors.
    let read = unsafe { OwnedFd::from_raw_fd(pair[0]) };
    // SAFETY: pipe2 made this separate writing descriptor.
    let write = unsafe { OwnedFd::from_raw_fd(pair[1]) };
    // Keep a referee sending repeated signals from blocking this one loop.
    // SAFETY: write is open, and these are integer status flags.
    action(if unsafe { libc::fcntl(write.as_raw_fd(), libc::F_SETFL, libc::O_NONBLOCK) } < 0 {
        super::last_errno()
    } else {
        0
    })?;
    Ok((read, write))
}

/// A harness signal uses the same record that a signalfd read returns.
pub(crate) fn write_signal(writer: Fd, signal: skein_io::kernel::ServiceSignal) -> Result<(), Error> {
    // SAFETY: signalfd_siginfo is a plain C integer record; zero is valid.
    let mut record: libc::signalfd_siginfo = unsafe { std::mem::zeroed() };
    record.ssi_signo = u32::try_from(match signal {
        skein_io::kernel::ServiceSignal::Interrupt => libc::SIGINT,
        skein_io::kernel::ServiceSignal::Terminate => libc::SIGTERM,
        skein_io::kernel::ServiceSignal::Hangup => libc::SIGHUP,
    })
    .expect("positive signal");
    // SAFETY: the pointer names one initialized record, alive for this call.
    // Its size is below PIPE_BUF, so a successful write is atomic and whole.
    let wrote =
        unsafe { libc::write(writer.raw(), ptr::from_ref(&record).cast(), size_of::<libc::signalfd_siginfo>()) };
    if wrote < 0 { Err(map_error(super::last_errno())) } else { Ok(()) }
}

/// Makes a signal-record pipe for a second service in the same real loop.
pub(crate) fn signal_pipe() -> Result<(Fd, Fd), Error> {
    let (reader, writer) = signal_pipe_inner().map_err(map_error)?;
    Ok((Fd::new(reader.into_raw_fd()), Fd::new(writer.into_raw_fd())))
}

/// Queues a termination signal for this thread's already-opened signalfd.
pub(crate) fn signal_current_thread(signal: skein_io::kernel::ServiceSignal) -> Result<(), Error> {
    let number = match signal {
        skein_io::kernel::ServiceSignal::Interrupt => libc::SIGINT,
        skein_io::kernel::ServiceSignal::Terminate => libc::SIGTERM,
        skein_io::kernel::ServiceSignal::Hangup => libc::SIGHUP,
    };
    // SAFETY: pthread_self returns the live calling thread's identifier.
    let thread = unsafe { libc::pthread_self() };
    // SAFETY: the caller opened its termination signalfd before sending,
    // so this signal is blocked on the live thread.
    let result = unsafe { libc::pthread_kill(thread, number) };
    action(result).map_err(map_error)
}

/// Starts an external binary for the end-to-end harness. A terminal owns
/// stdin/stdout; stderr remains a separate requested pipe (examples.md, 6).
pub(crate) fn start_binary(command: &mut Spawn, terminal: bool, cgroup: Option<Fd>) -> Result<(Fd, Option<Fd>), Error> {
    let terminal = if terminal { Some(open_terminal().map_err(map_error)?) } else { None };
    if terminal.is_some() && command.pipes.iter().any(|pipe| pipe.child < 2) {
        return Err(Error::InvalidArgument);
    }
    let done = spawn_prepared(command, terminal.as_ref().map(|(_, name)| name), cgroup, None).map_err(map_error)?;
    let Done::Spawned { pidfd, .. } = done else { unreachable!("a spawn returns a pidfd") };
    Ok((pidfd, terminal.map(|(master, _)| Fd::new(master.into_raw_fd()))))
}

fn open_terminal() -> Result<(OwnedFd, CString), i32> {
    // SAFETY: posix_openpt makes a uniquely owned master descriptor.
    let master = fd(unsafe { libc::posix_openpt(libc::O_RDWR | libc::O_CLOEXEC) })?;
    // SAFETY: master is an open pseudo-terminal master.
    if unsafe { libc::grantpt(master.as_raw_fd()) } != 0 {
        return Err(super::last_errno());
    }
    // SAFETY: grantpt succeeded on the live master.
    if unsafe { libc::unlockpt(master.as_raw_fd()) } != 0 {
        return Err(super::last_errno());
    }
    let mut name = [0_u8; 128];
    // SAFETY: the writable buffer and its actual size are supplied together.
    action(unsafe { libc::ptsname_r(master.as_raw_fd(), name.as_mut_ptr().cast(), name.len()) })?;
    let end = name.iter().position(|byte| *byte == 0).ok_or(libc::ENAMETOOLONG)?;
    Ok((master, cstring(name.get(..end).expect("the terminator is within the terminal name"))?))
}

/// Failure-path cleanup for a test that abandons a binary observer. Normal
/// exit, waits and descriptor closure still go through the shared ring.
pub(crate) fn abandon_binary(pidfd: Option<Fd>, descriptors: &[Fd]) {
    if let Some(pidfd) = pidfd {
        let _signalled = signal_child(pidfd, Signal::Kill, Target::Group);
        // SAFETY: siginfo_t is an integer C record initialized for waitid.
        let mut info: libc::siginfo_t = unsafe { std::mem::zeroed() };
        // SAFETY: the uniquely owned pidfd identifies this observer's child,
        // and info is writable for the whole synchronous cleanup call. A
        // concurrent ring wait may already have reaped it (ECHILD is harmless).
        let waited = unsafe {
            libc::waitid(
                libc::P_PIDFD,
                u32::try_from(pidfd.raw()).expect("a positive pidfd"),
                ptr::from_mut(&mut info),
                libc::WEXITED,
            )
        };
        if waited == 0 {
            spawned::reaped(pidfd);
        }
    }
    for descriptor in descriptors {
        // SAFETY: the observer owns these quiescent descriptors: no record
        // remains outstanding on them (runtime/kernel.md, section 7).
        let _closed = unsafe { libc::close(descriptor.raw()) };
    }
}

pub(crate) fn resources(who: i32) -> Result<Resources, Error> {
    // SAFETY: rusage is a C output record initialized before its fields are read.
    let mut value: libc::rusage = unsafe { std::mem::zeroed() };
    // SAFETY: value is writable for the duration of this synchronous call.
    if unsafe { libc::getrusage(who, ptr::from_mut(&mut value)) } != 0 {
        return Err(Error::Other(super::last_errno()));
    }
    decode_resources(value)
}

fn decode_resources(value: libc::rusage) -> Result<Resources, Error> {
    Ok(Resources {
        user: cpu(value.ru_utime)?,
        system: cpu(value.ru_stime)?,
        peak_rss_bytes: u64::try_from(value.ru_maxrss)
            .ok()
            .and_then(|kib| kib.checked_mul(1024))
            .ok_or(Error::Other(libc::EOVERFLOW))?,
    })
}

/// Makes orphaned descendants children of the end-to-end observer (examples.md, section 6).
pub(crate) fn make_subreaper() -> Result<(), Error> {
    set_subreaper(true)
}

/// Reads the observer's process-wide orphan adoption setting.
pub(crate) fn subreaper() -> Result<bool, Error> {
    let mut enabled = 0_i32;
    // SAFETY: prctl writes one integer to the live output pointer.
    if unsafe { libc::prctl(libc::PR_GET_CHILD_SUBREAPER, ptr::from_mut(&mut enabled), 0, 0, 0) } == 0 {
        Ok(enabled != 0)
    } else {
        Err(Error::Other(super::last_errno()))
    }
}

/// Changes only the observer's process-wide orphan adoption setting.
pub(crate) fn set_subreaper(enabled: bool) -> Result<(), Error> {
    // SAFETY: prctl changes this process's subreaper setting, with no borrowed pointer.
    if unsafe { libc::prctl(libc::PR_SET_CHILD_SUBREAPER, i32::from(enabled), 0, 0, 0) } == 0 {
        Ok(())
    } else {
        Err(Error::Other(super::last_errno()))
    }
}

/// Opens one discovered child's stable identity; no wait on any child is used.
pub(crate) fn open_pidfd(pid: u32) -> Result<Fd, Error> {
    if pid <= 1 || i32::try_from(pid).is_err() {
        return Err(Error::InvalidArgument);
    }
    // SAFETY: pidfd_open accepts a numeric PID and returns a uniquely owned descriptor.
    let raw = unsafe { libc::syscall(libc::SYS_pidfd_open, pid, 0) };
    if raw < 0 {
        Err(Error::Other(super::last_errno()))
    } else {
        Ok(Fd::new(i32::try_from(raw).expect("a descriptor fits i32")))
    }
}

/// Bind first, then check the opened identity's current parent. A final poll
/// rejects a proc read that raced exit, reaping and numeric PID reuse.
pub(crate) fn open_child_pidfd(pid: u32, parent: u32) -> Result<Fd, Error> {
    if parent <= 1 || i32::try_from(parent).is_err() {
        return Err(Error::InvalidArgument);
    }
    let descriptor = open_pidfd(pid)?;
    let validation = (|| {
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat"))
            .map_err(|error| map_error(error.raw_os_error().unwrap_or(libc::ENOENT)))?;
        let actual = stat
            .rsplit_once(") ")
            .and_then(|(_, fields)| fields.split_whitespace().nth(1))
            .and_then(|field| field.parse::<u32>().ok());
        if actual != Some(parent) || pidfd_exited(descriptor)? {
            return Err(Error::NotFound);
        }
        Ok(descriptor)
    })();
    if validation.is_err() {
        close_keeper_fd(descriptor);
    }
    validation
}

/// Opens a cgroup directory for `CLONE_INTO_CGROUP` at binary startup.
pub(crate) fn open_cgroup(path: &std::path::Path) -> Result<Fd, Error> {
    use std::os::unix::ffi::OsStrExt;
    let name = cstring(path.as_os_str().as_bytes()).map_err(map_error)?;
    // SAFETY: name is NUL-terminated and stays live throughout open.
    let raw = unsafe { libc::open(name.as_ptr(), libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC) };
    if raw < 0 { Err(map_error(super::last_errno())) } else { Ok(Fd::new(raw)) }
}

/// Polls a known pidfd without blocking or taking another owner's child.
/// An `EINTR` is returned, not retried (runtime/readiness.md, 4).
pub(crate) fn poll_child(pidfd: Fd, reap: bool) -> Result<Option<skein_io::kernel::Exit>, Error> {
    // SAFETY: siginfo_t is initialized for waitid to fill.
    let mut info: libc::siginfo_t = unsafe { std::mem::zeroed() };
    // SAFETY: the caller owns pidfd and info is writable for the whole call.
    let result = unsafe {
        libc::waitid(
            libc::P_PIDFD,
            u32::try_from(pidfd.raw()).expect("a descriptor is positive"),
            ptr::from_mut(&mut info),
            libc::WEXITED | libc::WNOHANG | if reap { 0 } else { libc::WNOWAIT },
        )
    };
    if result < 0 { Err(super::last_errno()) } else { Ok(()) }.map_err(Error::Other)?;
    // SAFETY: waitid filled the child-status union, or cleared the PID when no exit is ready.
    let pid = unsafe { info.si_pid() };
    if pid == 0 {
        return Ok(None);
    }
    if reap {
        spawned::reaped(pidfd);
    }
    super::sync::child_exit(&info).map(Some)
}

/// Whether this pidfd names a child spawned by this process's shell.
pub(crate) fn spawned_here(pidfd: Fd) -> Result<bool, Error> {
    spawned::contains(pidfd)
}

/// Observes an exited child's resources without reaping it. Linux includes
/// the resources of descendants already reaped by this child.
pub(crate) fn child_usage(pidfd: Fd) -> Result<Option<Resources>, Error> {
    wait_usage(pidfd, false)
}

pub(crate) fn reap_with_usage(pidfd: Fd) -> Result<Resources, Error> {
    wait_usage(pidfd, true)?.ok_or(Error::Other(libc::EAGAIN))
}

fn wait_usage(pidfd: Fd, reap: bool) -> Result<Option<Resources>, Error> {
    // SAFETY: these C records are zero-initialized output storage.
    let (mut info, mut usage): (libc::siginfo_t, libc::rusage) = unsafe { std::mem::zeroed() };
    // SAFETY: Linux's waitid syscall accepts a fifth argument for rusage.
    // Both outputs stay writable, and the owned pidfd names just this child.
    let result = unsafe {
        libc::syscall(
            libc::SYS_waitid,
            libc::P_PIDFD,
            pidfd.raw(),
            ptr::from_mut(&mut info),
            libc::WEXITED | libc::WNOHANG | if reap { 0 } else { libc::WNOWAIT },
            ptr::from_mut(&mut usage),
        )
    };
    if result < 0 {
        return Err(Error::Other(super::last_errno()));
    }
    // SAFETY: successful waitid filled the child status, or cleared si_pid.
    if unsafe { info.si_pid() } == 0 {
        return Ok(None);
    }
    if reap {
        spawned::reaped(pidfd);
    }
    decode_resources(usage).map(Some)
}

/// Tests exit readiness without requiring the process to be this observer's child.
pub(crate) fn pidfd_exited(pidfd: Fd) -> Result<bool, Error> {
    let mut watched = libc::pollfd { fd: pidfd.raw(), events: libc::POLLIN, revents: 0 };
    // SAFETY: watched names one owned pidfd and remains writable throughout poll.
    let result = unsafe { libc::poll(ptr::from_mut(&mut watched), 1, 0) };
    if result < 0 {
        return Err(Error::Other(super::last_errno()));
    }
    if watched.revents & libc::POLLNVAL != 0 {
        return Err(Error::InvalidArgument);
    }
    Ok(watched.revents & (libc::POLLIN | libc::POLLHUP) != 0)
}

/// Closes a test keeper's descriptor on startup or abandonment, outside normal ring settlement.
pub(crate) fn close_keeper_fd(descriptor: Fd) {
    // SAFETY: the keeper relinquishes its exclusively owned descriptor here.
    let _closed = unsafe { libc::close(descriptor.raw()) };
}

/// Waits for a cgroup event file's change notification during tree settlement.
pub(crate) fn wait_cgroup_change(descriptor: Fd, millis: u32) -> Result<(), Error> {
    let mut watched = libc::pollfd { fd: descriptor.raw(), events: libc::POLLPRI | libc::POLLERR, revents: 0 };
    // SAFETY: watched names one live event descriptor and is writable throughout poll.
    let result = unsafe {
        libc::poll(ptr::from_mut(&mut watched), 1, i32::try_from(millis).map_err(|_| Error::InvalidArgument)?)
    };
    if result < 0 { Err(Error::Other(super::last_errno())) } else { Ok(()) }
}

pub(crate) fn forget(_handle: Fd) {}

#[cfg(test)]
#[path = "../process_actions_tests.rs"]
mod tests;
