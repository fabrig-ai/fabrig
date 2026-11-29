//! A binary's tree keeper (examples.md, section 6). It keeps delegated cgroup
//! paths, discovered pidfds, or a process group ID and its pre-spawn usage
//! baseline, never service state. `prepare` chooses containment, `refresh` finds adopted children,
//! and `finish` kills leftovers, settles every owned pidfd and returns counts.
//! An abandoned keeper performs the same settlement before releasing its paths.
//! Cgroups with retained leaders or members beyond the kill deadline stay owned
//! until the test process exits.
//! The last Linux keeper restores the observer's prior subreaper setting, so later
//! fixture descendants are not adopted on that binary's behalf.
//! Supervised scenarios keep identities before adoption, survey live members,
//! and choose their own TERM and KILL deadlines (smith/docs/design/benchmarks/isolation.md, section 1).

#[cfg(target_os = "linux")]
use alloc::collections::{BTreeMap, BTreeSet};
use core::cell::Cell;
#[cfg(target_os = "linux")]
use core::cell::RefCell;
#[cfg(target_os = "linux")]
use std::fs;
#[cfg(target_os = "linux")]
use std::io::{Read, Seek, Write};
#[cfg(target_os = "linux")]
use std::os::fd::AsRawFd;
#[cfg(target_os = "linux")]
use std::path::Path;
use std::path::PathBuf;

use skein_io::kernel::{Complete, Done, Error, Fd, Op, Resources, Signal, Submit, Target, Usage};
use skein_lib::{Duration, Queue, Token};
use skein_shell::{Config, Kernel, Wait};

use crate::deadline::{Deadline, Expired};

#[cfg(any(target_os = "macos", test))]
mod kept;
#[cfg(target_os = "macos")]
use kept::KeptProcesses;

// The harness runs on one thread. Linux's walk claims adopted children,
// so it cannot share the observer with another keeper.
std::thread_local! {
    static ACTIVE: Cell<u32> = const { Cell::new(0) };
    static WALK_ACTIVE: Cell<bool> = const { Cell::new(false) };
    #[cfg(target_os = "linux")]
    static SUBREAPER_BEFORE: Cell<bool> = const { Cell::new(false) };
    #[cfg(target_os = "linux")]
    static SUBREAPER_OWNED: Cell<bool> = const { Cell::new(false) };
    #[cfg(target_os = "linux")]
    static CGROUP_BASE: RefCell<Option<CgroupBase>> = const { RefCell::new(None) };
}

/// Registers the keeper's destructor-bearing thread-local before admission.
pub(crate) fn warm_runtime() {
    #[cfg(target_os = "linux")]
    CGROUP_BASE.with(|_| {});
}

/// The settlement a test asks for (examples.md, 6).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Containment {
    /// The best the machine has: on Linux a delegated cgroup, else the walk; on macOS the group.
    Best,
    /// The subreaper's walk of pidfds on Linux; the group and kept descendants on macOS.
    Walk,
    /// The binary's process group (both systems).
    Group,
}

/// The tree settlement method chosen at startup, reported to the scenario.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    /// A delegated cgroup v2 contains every descendant from the spawn.
    Cgroup,
    /// The subreaper waits on pidfds on Linux; macOS watches discovered descendants for exit.
    Walk,
    /// The binary's process group: settled once the binary is reaped and the group has no member.
    Group,
}

/// The resident-size scope of a settled tree's result.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PeakScope {
    /// All members resident at the same time, measured by the cgroup.
    Tree,
    /// The largest single process; a group measurement can carry a prior child's peak.
    LargestProcess { baseline_bytes: u64 },
}

/// The keeper's terminal counts, read only after the whole tree settles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Counts {
    pub method: Method,
    pub user: Duration,
    pub system: Duration,
    pub peak_rss_bytes: u64,
    pub peak_scope: PeakScope,
}

/// What the scenario requires at the leader's exit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Expectation {
    /// An owned service must have ended every descendant; leftovers fail by PID.
    EndsWithBinary,
    /// A measured command may leave children, which the keeper kills and counts.
    Measure,
    /// A referee owns the deadlines and signals; natural settlement never kills.
    Supervise,
}

/// The strongest cleanup signal delivered to a process observed alive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cleanup {
    /// Every process ended without a cleanup signal.
    None,
    /// At least one live process received TERM, and none received KILL.
    Terminate,
    /// At least one live process still needed KILL.
    Kill,
}

/// Outside evidence retained by a supervised observer, including after settlement.
#[derive(Debug)]
pub struct TreeStatus {
    /// The leader and descendants alive at the most recent keeper poll.
    pub live_pids: Vec<u32>,
    /// Live descendants when the leader's exit was first observed; absent before it.
    pub live_at_leader_exit: Option<Vec<u32>>,
    /// Identities observed alive and successfully sent INT by the keeper.
    pub interrupted_pids: Vec<u32>,
    /// Identities observed alive and successfully sent TERM by the keeper.
    pub terminated_pids: Vec<u32>,
    /// Identities observed alive and successfully sent KILL by the keeper.
    pub killed_pids: Vec<u32>,
    /// Identities observed alive and successfully sent STOP by the keeper.
    pub stopped_pids: Vec<u32>,
    /// Identities observed alive and successfully sent CONT by the keeper.
    pub continued_pids: Vec<u32>,
    /// A live member needed KILL, including a cgroup member racing the pidfd scan.
    pub forced_cleanup: bool,
}

impl TreeStatus {
    pub(crate) fn new() -> Self {
        Self {
            live_pids: Vec::new(),
            live_at_leader_exit: None,
            interrupted_pids: Vec::new(),
            terminated_pids: Vec::new(),
            killed_pids: Vec::new(),
            stopped_pids: Vec::new(),
            continued_pids: Vec::new(),
            forced_cleanup: false,
        }
    }

    /// The strongest successful cleanup action, rather than a requested signal.
    #[must_use]
    pub fn cleanup(&self) -> Cleanup {
        if self.forced_cleanup {
            Cleanup::Kill
        } else if !self.terminated_pids.is_empty() {
            Cleanup::Terminate
        } else {
            Cleanup::None
        }
    }
}

// skein-world uses the shell's Error vocabulary without depending on libc.
// EBUSY is 16 on both systems.
const BUSY: Error = Error::Other(16);
const NO_PROCESS: Error = Error::Other(3);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Choice {
    Best,
    Walk,
    Group,
}

fn choose(
    containment: Containment,
    linux: bool,
    subreaper: bool,
    walk_active: bool,
    active: u32,
) -> Result<Choice, Error> {
    let choice = match containment {
        Containment::Best => {
            if linux {
                Choice::Best
            } else {
                Choice::Group
            }
        }
        Containment::Walk => Choice::Walk,
        Containment::Group => Choice::Group,
    };
    if walk_active {
        return Err(BUSY);
    }
    match choice {
        Choice::Group if subreaper => Err(BUSY),
        Choice::Walk if active != 0 => Err(BUSY),
        Choice::Best | Choice::Walk | Choice::Group => Ok(choice),
    }
}

#[cfg(target_os = "linux")]
fn prepare_choice(containment: Containment) -> Result<Choice, Error> {
    choose(containment, true, skein_shell::keeper::subreaper()?, WALK_ACTIVE.get(), ACTIVE.get())
}

#[cfg(not(target_os = "linux"))]
fn prepare_choice(containment: Containment) -> Result<Choice, Error> {
    choose(containment, false, false, WALK_ACTIVE.get(), ACTIVE.get())
}

#[derive(Debug)]
pub(crate) enum Tree {
    #[cfg(target_os = "linux")]
    Linux(LinuxTree),
    Group(GroupTree),
}

impl Tree {
    pub(crate) fn cpu_pressure(&self) -> Option<PathBuf> {
        match self {
            #[cfg(target_os = "linux")]
            Self::Linux(tree) => tree.cgroup.as_ref().map(|group| group.binary.join("cpu.pressure")),
            Self::Group(_) => None,
        }
    }

    pub(crate) fn watch(&self, deadline: &mut Deadline) {
        match self {
            #[cfg(target_os = "linux")]
            Self::Linux(tree) => tree.watch(deadline),
            Self::Group(tree) => tree.watch(deadline),
        }
    }

    pub(crate) fn prepare(containment: Containment, baseline: Usage) -> Result<Self, Error> {
        match prepare_choice(containment)? {
            Choice::Group => Ok(Self::Group(GroupTree::prepare(baseline))),
            #[cfg(target_os = "linux")]
            Choice::Best => LinuxTree::prepare(false).map(Self::Linux),
            #[cfg(target_os = "linux")]
            Choice::Walk => LinuxTree::prepare(true).map(Self::Linux),
            #[cfg(not(target_os = "linux"))]
            Choice::Walk => {
                WALK_ACTIVE.set(true);
                let mut tree = GroupTree::prepare(baseline);
                tree.kept = Some(KeptProcesses::new());
                Ok(Self::Group(tree))
            }
            #[cfg(not(target_os = "linux"))]
            Choice::Best => unreachable!("macOS resolves Best to Group"),
        }
    }

    // Cgroups are Linux's (runtime/readiness.md, 5).
    #[cfg(target_os = "linux")]
    pub(crate) fn cgroup(&self) -> Option<Fd> {
        match self {
            #[cfg(target_os = "linux")]
            Self::Linux(tree) => tree.cgroup(),
            Self::Group(_) => None,
        }
    }

    pub(crate) fn started(&mut self, handle: Fd) {
        match self {
            #[cfg(target_os = "linux")]
            Self::Linux(tree) => tree.started(handle),
            Self::Group(tree) => {
                tree.leader =
                    Some(skein_shell::keeper::child_id(handle).expect("a live child handle names its leader"));
                tree.leader_fd = Some(handle);
            }
        }
    }

    pub(crate) fn refresh(&mut self) {
        match self {
            #[cfg(target_os = "linux")]
            Self::Linux(tree) => tree.refresh(),
            Self::Group(tree) => tree.refresh().unwrap_or_else(|why| crate::fail(&why)),
        }
    }

    pub(crate) fn survey(&mut self, leader: Fd) -> Vec<u32> {
        match self {
            #[cfg(target_os = "linux")]
            Self::Linux(tree) => tree.survey(leader),
            Self::Group(tree) => tree.survey(leader),
        }
    }

    pub(crate) fn leader_exited(&self, live: &[u32]) -> Vec<u32> {
        match self {
            #[cfg(target_os = "linux")]
            Self::Linux(tree) => tree.leader_exited(live),
            Self::Group(tree) => live.iter().copied().filter(|pid| Some(*pid) != tree.leader).collect(),
        }
    }

    pub(crate) fn unpopulated(&mut self) -> bool {
        match self {
            #[cfg(target_os = "linux")]
            Self::Linux(tree) => tree.unpopulated(),
            Self::Group(tree) => tree.unpopulated().unwrap_or_else(|why| crate::fail(&why)),
        }
    }

    pub(crate) fn signal(&mut self, leader: Fd, signal: Signal) -> (Vec<u32>, bool) {
        match self {
            #[cfg(target_os = "linux")]
            Self::Linux(tree) => tree.signal(leader, signal),
            Self::Group(tree) => {
                if tree.finished {
                    return (Vec::new(), false);
                }
                skein_shell::keeper::poll_child(leader, false)
                    .unwrap_or_else(|error| crate::fail(&format!("retaining group leader: {error:?}")));
                let id = tree.leader.expect("a started group has its leader");
                let mut delivered = tree.signal_members(signal).unwrap_or_else(|why| crate::fail(&why));
                if group_live(id).unwrap_or_else(|why| crate::fail(&why)) {
                    match skein_shell::keeper::signal_kept_child(leader, signal, Target::Group) {
                        Ok(()) => delivered.push(id),
                        Err(Error::Other(3_i32)) => {} // The group may end between probe and signal.
                        Err(error) => {
                            crate::fail(&format!("signalling process group {id} (leader {leader:?}): {error:?}"))
                        }
                    }
                }
                let forced = signal == Signal::Kill && !delivered.is_empty();
                (delivered, forced)
            }
        }
    }

    pub(crate) fn finish(&mut self, leader: Fd, expectation: Expectation, observed: bool) -> Result<Counts, String> {
        match self {
            #[cfg(target_os = "linux")]
            Self::Linux(tree) => {
                tree.finish(leader, expectation, if observed { LeaderWait::Observed } else { LeaderWait::Observe })
            }
            Self::Group(tree) => tree.finish(leader, expectation, observed),
        }
    }

    pub(crate) fn abandon(&mut self, leader: Fd, retain_leader: bool) -> Result<(), String> {
        // Cleanup while unwinding cannot turn an assertion or refusal into a pass.
        if std::thread::panicking() {
            return self.force_settle(leader, retain_leader);
        }
        match self {
            #[cfg(target_os = "linux")]
            Self::Linux(tree) => tree.abandon(leader, retain_leader),
            Self::Group(tree) => tree.abandon(leader, retain_leader),
        }
    }
    pub(crate) fn force_settle(&mut self, leader: Fd, retain_leader: bool) -> Result<(), String> {
        match self {
            #[cfg(target_os = "linux")]
            Self::Linux(tree) => tree.force_settle(leader, retain_leader),
            Self::Group(tree) => tree.force_settle(leader, retain_leader),
        }
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        match self {
            #[cfg(target_os = "linux")]
            Self::Linux(_) => {} // LinuxTree releases its registration and subreaper setting.
            Self::Group(tree) => {
                ACTIVE.set(ACTIVE.get().checked_sub(1).expect("a registered observer is released"));
                if tree.method() == Method::Walk {
                    WALK_ACTIVE.set(false);
                }
            }
        }
    }
}

#[derive(Debug)]
pub(crate) struct GroupTree {
    baseline: Resources,
    leader: Option<u32>,
    leader_fd: Option<Fd>,
    #[cfg(target_os = "macos")]
    kept: Option<KeptProcesses>,
    finished: bool,
}

impl GroupTree {
    fn prepare(baseline: Usage) -> Self {
        ACTIVE.set(ACTIVE.get().checked_add(1).expect("observer count fits"));
        Self {
            baseline: baseline.children,
            leader: None,
            leader_fd: None,
            #[cfg(target_os = "macos")]
            kept: None,
            finished: false,
        }
    }

    #[cfg_attr(target_os = "linux", expect(clippy::unused_self, reason = "macOS also keeps a walk in GroupTree"))]
    fn method(&self) -> Method {
        #[cfg(target_os = "macos")]
        if self.kept.is_some() {
            return Method::Walk;
        }
        Method::Group
    }

    #[cfg_attr(
        target_os = "linux",
        expect(
            clippy::unused_self,
            clippy::unnecessary_wraps,
            reason = "only macOS augments the group with a fallible walk"
        )
    )]
    fn refresh(&mut self) -> Result<(), String> {
        #[cfg(target_os = "macos")]
        if !self.finished
            && let Some(kept) = &mut self.kept
            && let Some((pid, handle)) = self.leader.zip(self.leader_fd)
        {
            kept.discover(Some((pid, handle)), skein_shell::keeper::process_children)?;
        }
        Ok(())
    }

    fn survey(&mut self, leader: Fd) -> Vec<u32> {
        let mut live = self.live_members().unwrap_or_else(|why| crate::fail(&why));
        if skein_shell::keeper::poll_child(leader, false).is_ok_and(|exit| exit.is_none()) {
            live.extend(self.leader);
        }
        live.sort_unstable();
        live
    }

    fn live_members(&mut self) -> Result<Vec<u32>, String> {
        self.refresh()?;
        #[cfg(target_os = "macos")]
        if let Some(kept) = &self.kept {
            return Ok(kept.live());
        }
        Ok(Vec::new())
    }

    fn unpopulated(&mut self) -> Result<bool, String> {
        if self.method() == Method::Walk {
            return Ok(self.live_members()?.is_empty() && !self.group_has_others()?);
        }
        Ok(true)
    }

    fn group_has_others(&self) -> Result<bool, String> {
        let id = self.leader.expect("a started group has its leader");
        skein_shell::keeper::group_has_other_members(id)
            .map_err(|error| format!("observing process group {id}: {error:?}"))
    }

    fn signal_members(&mut self, signal: Signal) -> Result<Vec<u32>, String> {
        self.refresh()?;
        #[cfg(target_os = "macos")]
        if let Some(kept) = &self.kept {
            return kept.signal(signal);
        }
        #[cfg(target_os = "linux")]
        let _: Signal = signal;
        Ok(Vec::new())
    }

    fn kill(&mut self, leader: Fd) -> Result<(), String> {
        let members = self.signal_members(Signal::Kill);
        let group = skein_shell::keeper::signal_kept_child(leader, Signal::Kill, Target::Group);
        let _delivered = members?;
        match group {
            Ok(()) | Err(NO_PROCESS) => Ok(()),
            Err(error) => Err(format!("killing process group {:?}: {error:?}", self.leader)),
        }
    }

    fn abandon(&mut self, leader: Fd, retain_leader: bool) -> Result<(), String> {
        if self.finished {
            return Ok(());
        }
        if retain_leader {
            return self.force_settle(leader, true);
        }
        let _killed = self.kill(leader);
        let settled = self.finish(leader, Expectation::Measure, false).map(|_| ());
        if settled.is_err() {
            crate::end_to_end::teardown_finding(self.force_settle(leader, false));
        }
        settled
    }

    #[cfg_attr(
        target_os = "linux",
        expect(clippy::unnecessary_wraps, reason = "only the macOS walk reports kept survivors here")
    )]
    fn force_settle(&mut self, leader: Fd, retain_leader: bool) -> Result<(), String> {
        if self.finished {
            return Ok(());
        }
        let _killed = self.kill(leader);
        if !retain_leader {
            skein_shell::keeper::abandon_binary(Some(leader), &[]);
        }
        self.finished = true;
        #[cfg(target_os = "macos")]
        if let Some(kept) = &mut self.kept {
            return kept.finish_killing();
        }
        Ok(())
    }

    #[cfg_attr(
        target_os = "macos",
        expect(clippy::unused_self, reason = "only Linux reads scheduler data for named processes")
    )]
    fn watch(&self, deadline: &mut Deadline) {
        #[cfg(target_os = "linux")]
        watch_owned(deadline, &self.leader.zip(self.leader_fd).into_iter().collect::<Vec<_>>());
        #[cfg(not(target_os = "linux"))]
        deadline.watch_threads(&[]);
    }

    fn finish(&mut self, leader: Fd, expectation: Expectation, observed: bool) -> Result<Counts, String> {
        match self.finish_wait(leader, expectation, observed) {
            Ok(counts) => Ok(counts),
            Err(Failure::Starved(starved)) => {
                crate::end_to_end::teardown_finding(self.force_settle(leader, false));
                starved.pass();
            }
            Err(Failure::Failed(why) | Failure::TimedOut(why)) => Err(why),
        }
    }

    fn finish_wait(&mut self, leader: Fd, expectation: Expectation, observed: bool) -> Result<Counts, Failure> {
        let mut kernel = Kernel::open(Config { operations: 4 }).map_err(|error| format!("tree ring: {error}"))?;
        let mut deadline = Deadline::arm("the process group settlement", Duration::from_secs(2));
        self.watch(&mut deadline);
        if observed {
            skein_shell::keeper::poll_child(leader, false)
                .map_err(|error| format!("retaining group leader before settlement: {error:?}"))?;
        } else {
            call(&mut kernel, Op::Wait { pidfd: leader, reap: false }, &deadline)?;
        }
        let id = self.leader.expect("a started group has its leader");
        let mut lingering_pids = self.live_members()?;
        let lingering = settle_group(expectation, |step| {
            match step {
                GroupStep::Reap => {
                    call(&mut kernel, Op::Wait { pidfd: leader, reap: true }, &deadline)?;
                }
                GroupStep::Others => {
                    return Ok(self.group_has_others()? || !self.live_members()?.is_empty());
                }
                GroupStep::Kill => self.kill(leader)?,
                GroupStep::Pause => {
                    if deadline.passed() {
                        return Err(Failure::expired(&deadline, "tree did not settle within its kill deadline"));
                    }
                    std::thread::sleep(core::time::Duration::from_millis(10));
                }
            }
            Ok(false)
        })?;
        // A later usage failure must not authorize emergency group signals
        // after the final reap has released the leader's identity.
        self.finished = true;
        let Done::Usage(usage) = call(&mut kernel, Op::Usage, &deadline)? else { unreachable!("Usage returns usage") };
        let counts = Counts {
            method: self.method(),
            user: difference(usage.children.user, self.baseline.user),
            system: difference(usage.children.system, self.baseline.system),
            peak_rss_bytes: usage.children.peak_rss_bytes,
            peak_scope: PeakScope::LargestProcess { baseline_bytes: self.baseline.peak_rss_bytes },
        };
        expected_tree_end(expectation, &mut lingering_pids)?;
        expected_group_end(expectation, id, lingering)?;
        Ok(counts)
    }
}

// The shell supplies the membership observed before cleanup (examples.md, 6).
pub(crate) fn expected_group_end(expectation: Expectation, id: u32, lingering: bool) -> Result<(), String> {
    if expectation == Expectation::EndsWithBinary && lingering {
        return Err(format!("binary exited while its process group {id} still had members"));
    }
    Ok(())
}

pub(crate) fn expected_tree_end(expectation: Expectation, lingering: &mut Vec<u32>) -> Result<(), String> {
    if expectation == Expectation::EndsWithBinary && !lingering.is_empty() {
        lingering.sort_unstable();
        lingering.dedup();
        return Err(format!("binary exited while tree processes still ran: {lingering:?}"));
    }
    Ok(())
}

#[derive(Clone, Copy)]
enum GroupStep {
    Others,
    Kill,
    Pause,
    Reap,
}

// The adapter supplies group observations, signals and the final child wait.
fn settle_group<F: FnMut(GroupStep) -> Result<bool, Failure>>(
    expectation: Expectation,
    mut act: F,
) -> Result<bool, Failure> {
    let lingering = act(GroupStep::Others)?;
    // A proc census can race forks and exits. Fence further forks with the
    // final group kill even when that first census found no descendant.
    if expectation != Expectation::Supervise {
        act(GroupStep::Kill)?;
    }
    while act(GroupStep::Others)? {
        if expectation != Expectation::Supervise {
            act(GroupStep::Kill)?;
        }
        act(GroupStep::Pause)?;
    }
    act(GroupStep::Reap)?;
    Ok(lingering)
}

fn group_live(id: u32) -> Result<bool, String> {
    skein_shell::keeper::group_live(id).map_err(|error| format!("probing process group {id}: {error:?}"))
}

// An emergency destructor cannot reap a leader while its driver's wait or
// signal record remains outstanding. Its keeper can still settle descendants.
#[cfg(target_os = "linux")]
#[derive(Clone, Copy, PartialEq, Eq)]
enum LeaderWait {
    Observe,
    Observed,
    Retain,
}

#[cfg(target_os = "linux")]
#[derive(Debug)]
pub(crate) struct LinuxTree {
    cgroup: Option<Cgroup>,
    ignored: BTreeSet<u32>,
    children: BTreeMap<u32, Fd>,
    // Descendants still parented beneath the leader cannot be waited on yet.
    members: BTreeMap<u32, Fd>,
    leader: Option<u32>,
    leader_fd: Option<Fd>,
    leader_reaped: bool,
    finished: bool,
}

#[cfg(target_os = "linux")]
#[derive(Debug)]
struct CgroupBase {
    original: PathBuf,
    parent: PathBuf,
    observer: PathBuf,
    users: u32,
    next: u64,
}

#[cfg(target_os = "linux")]
#[derive(Debug)]
struct Cgroup {
    binary: PathBuf,
    descriptor: Fd,
    events: fs::File,
}

#[cfg(target_os = "linux")]
impl LinuxTree {
    fn watch(&self, deadline: &mut Deadline) {
        if let Some(group) = &self.cgroup {
            deadline.watch_cgroup(group.binary.join("cpu.pressure"));
        } else {
            let mut roots: Vec<_> = self.leader.zip(self.leader_fd).into_iter().collect();
            for (&pid, &descriptor) in self.children.iter().chain(&self.members) {
                roots.push((pid, descriptor));
            }
            watch_owned(deadline, &roots);
        }
    }

    fn prepare(walk: bool) -> Result<Self, Error> {
        if WALK_ACTIVE.get() {
            return Err(Error::Other(16));
        }
        if ACTIVE.get() == 0 {
            let previous = skein_shell::keeper::subreaper()?;
            skein_shell::keeper::make_subreaper()?;
            SUBREAPER_BEFORE.set(previous);
            SUBREAPER_OWNED.set(true);
        }
        let ignored = children();
        let cgroup = if walk { None } else { Cgroup::prepare() };
        if cgroup.is_none() && ACTIVE.get() != 0 {
            return Err(Error::Other(16));
        }
        ACTIVE.set(ACTIVE.get().checked_add(1).expect("observer count fits"));
        WALK_ACTIVE.set(cgroup.is_none());
        Ok(Self {
            cgroup,
            ignored,
            children: BTreeMap::new(),
            members: BTreeMap::new(),
            leader: None,
            leader_fd: None,
            leader_reaped: false,
            finished: false,
        })
    }

    pub(crate) fn cgroup(&self) -> Option<Fd> {
        self.cgroup.as_ref().map(|group| group.descriptor)
    }

    pub(crate) fn started(&mut self, pidfd: Fd) {
        let leader = skein_shell::keeper::child_id(pidfd).expect("a live child handle names its leader");
        self.leader = Some(leader);
        self.leader_fd = Some(pidfd);
    }

    pub(crate) fn refresh(&mut self) {
        for pid in children() {
            if pid <= 1 || Some(pid) == self.leader || self.ignored.contains(&pid) || self.children.contains_key(&pid) {
                continue;
            }
            let descriptor = match self.members.remove(&pid) {
                Some(descriptor) => descriptor,
                None => match skein_shell::keeper::open_pidfd(pid) {
                    Ok(descriptor) => descriptor,
                    Err(Error::Other(3_i32)) => continue,
                    Err(error) => crate::fail(&format!("opening tree member {pid}: {error:?}")),
                },
            };
            // The process-wide listing includes other parts' direct spawns.
            // Check ownership before even probing a wait. The probe then
            // validates the opened identity, including after adoption.
            let spawned = skein_shell::keeper::spawned_here(descriptor)
                .unwrap_or_else(|error| crate::fail(&format!("checking ownership of child {pid}: {error:?}")));
            let ours = !spawned
                && self.cgroup.as_ref().is_none_or(|group| in_cgroup(pid, &group.binary))
                && skein_shell::keeper::poll_child(descriptor, false).is_ok();
            if ours {
                self.children.insert(pid, descriptor);
            } else {
                skein_shell::keeper::close_keeper_fd(descriptor);
            }
        }
    }

    /// Keeps identities below the leader before they are orphaned, including
    /// other sessions. A cgroup additionally finds every contained generation.
    fn discover(&mut self) {
        self.refresh();
        self.members.retain(|_, descriptor| {
            if exited(*descriptor) {
                skein_shell::keeper::close_keeper_fd(*descriptor);
                false
            } else {
                true
            }
        });
        let mut pending: Vec<_> = self
            .leader
            .into_iter()
            .chain(self.children.keys().copied())
            .chain(self.members.keys().copied())
            .map(|pid| (pid, None))
            .collect();
        if let Some(group) = &self.cgroup {
            pending.extend(group.members().into_iter().map(|pid| (pid, None)));
        }
        let mut visited = BTreeSet::new();
        while let Some((pid, parent)) = pending.pop() {
            if pid <= 1 || !visited.insert(pid) || self.ignored.contains(&pid) {
                continue;
            }
            if Some(pid) != self.leader && !self.children.contains_key(&pid) && !self.members.contains_key(&pid) {
                let descriptor =
                    match open_tree_member(pid, parent, self.cgroup.as_ref().map(|group| group.binary.as_path())) {
                        Ok(Some(descriptor)) => descriptor,
                        Ok(None) | Err(Error::NotFound | Error::InvalidArgument | Error::Other(3_i32 | 22_i32)) => {
                            continue;
                        }
                        Err(error) => crate::fail(&format!("opening supervised tree member {pid}: {error:?}")),
                    };
                self.members.insert(pid, descriptor);
            }
            let descriptor = if Some(pid) == self.leader {
                self.leader_fd.expect("a started leader has its handle")
            } else {
                *self.children.get(&pid).or_else(|| self.members.get(&pid)).expect("an admitted identity")
            };
            let found = process_children(pid);
            // The enumerated parent must still be this opened identity.
            if !exited(descriptor) {
                pending.extend(found.into_iter().map(|child| (child, Some((pid, descriptor)))));
            }
        }
        self.refresh();
    }

    pub(crate) fn survey(&mut self, leader: Fd) -> Vec<u32> {
        self.discover();
        let mut live = Vec::new();
        if !exited(leader) {
            live.extend(self.leader);
        }
        for (&pid, &descriptor) in &self.children {
            if !exited(descriptor) {
                live.push(pid);
            }
        }
        for (&pid, &descriptor) in &self.members {
            if !exited(descriptor) {
                live.push(pid);
            }
        }
        live.sort_unstable();
        live
    }

    pub(crate) fn leader_exited(&self, live: &[u32]) -> Vec<u32> {
        live.iter().copied().filter(|pid| Some(*pid) != self.leader).collect()
    }

    pub(crate) fn unpopulated(&mut self) -> bool {
        !self.cgroup.as_mut().is_some_and(Cgroup::populated)
    }

    pub(crate) fn signal(&mut self, leader: Fd, signal: Signal) -> (Vec<u32>, bool) {
        self.discover();
        let mut delivered = Vec::new();
        // Signal descendants first: a leader's TERM handler may exit immediately.
        for (&pid, &descriptor) in self.children.iter().chain(&self.members) {
            if deliver(descriptor, signal) {
                delivered.push(pid);
            }
        }
        if deliver(leader, signal) {
            delivered.extend(self.leader);
        }
        let mut forced = signal == Signal::Kill && !delivered.is_empty();
        if signal == Signal::Kill
            && let Some(group) = &mut self.cgroup
        {
            forced |= group.populated();
        }
        if signal == Signal::Kill
            && let Some(group) = &self.cgroup
        {
            // Cover forks racing the pidfd scan; cgroup.kill is recursive.
            fs::write(group.binary.join("cgroup.kill"), b"1")
                .unwrap_or_else(|error| crate::fail(&format!("killing supervised tree: {error}")));
        }
        delivered.sort_unstable();
        (delivered, forced)
    }

    fn finish(&mut self, leader: Fd, expectation: Expectation, wait: LeaderWait) -> Result<Counts, String> {
        match self.finish_wait(leader, expectation, wait) {
            Ok(counts) => Ok(counts),
            Err(Failure::Starved(starved)) => {
                crate::end_to_end::teardown_finding(self.force_settle(leader, wait == LeaderWait::Retain));
                starved.pass();
            }
            Err(Failure::Failed(why) | Failure::TimedOut(why)) => Err(why),
        }
    }

    #[expect(clippy::too_many_lines, reason = "Tree settlement keeps group and descendant teardown in one path.")]
    fn finish_wait(&mut self, leader: Fd, expectation: Expectation, wait: LeaderWait) -> Result<Counts, Failure> {
        let mut kernel = Kernel::open(Config { operations: 4 }).map_err(|error| format!("tree ring: {error}"))?;
        let mut deadline = Deadline::arm("the Linux tree settlement", Duration::from_secs(2));
        self.refresh();
        self.watch(&mut deadline);
        let mut lingering = Vec::new();
        for (&pid, &descriptor) in &self.children {
            if skein_shell::keeper::poll_child(descriptor, false).is_ok_and(|status| status.is_none()) {
                lingering.push(pid);
            }
        }
        if let Some(group) = &self.cgroup {
            if let Ok(pids) = fs::read_to_string(group.binary.join("cgroup.procs")) {
                for pid in pids.split_whitespace().filter_map(|pid| pid.parse::<u32>().ok()) {
                    if Some(pid) != self.leader {
                        lingering.push(pid);
                    }
                }
            }
            if expectation != Expectation::Supervise {
                fs::write(group.binary.join("cgroup.kill"), b"1").map_err(|error| format!("killing tree: {error}"))?;
            }
        }
        if expectation != Expectation::Supervise {
            ignore_signal_error(call(
                &mut kernel,
                Op::Signal {
                    pidfd: leader,
                    signal: Signal::Kill,
                    to: Target::Group,
                    reason: skein_io::kernel::Reason::Closed,
                },
                &deadline,
            ))?;
        }
        let mut usage = Resources::ZERO;
        // Reaping adopted children may expose another generation. Scan after every
        // batch, including an empty batch while cgroup.events remains populated.
        loop {
            self.refresh();
            let discovered: Vec<_> = self.children.iter().map(|(&pid, &fd)| (pid, fd)).collect();
            for (pid, descriptor) in discovered {
                if skein_shell::keeper::poll_child(descriptor, false).is_ok_and(|status| status.is_none()) {
                    lingering.push(pid);
                }
                if expectation != Expectation::Supervise {
                    ignore_signal_error(call(
                        &mut kernel,
                        Op::Signal {
                            pidfd: descriptor,
                            signal: Signal::Kill,
                            to: Target::Child,
                            reason: skein_io::kernel::Reason::Closed,
                        },
                        &deadline,
                    ))?;
                }
                call(&mut kernel, Op::Wait { pidfd: descriptor, reap: false }, &deadline)?;
                if self.cgroup.is_none() {
                    count_child(&mut usage, descriptor)?;
                }
                call(&mut kernel, Op::Wait { pidfd: descriptor, reap: true }, &deadline)?;
                call(&mut kernel, Op::Close { fd: descriptor }, &deadline)?;
                self.children.remove(&pid);
            }
            if wait == LeaderWait::Observe && self.leader.is_some() {
                call(&mut kernel, Op::Wait { pidfd: leader, reap: false }, &deadline)?;
            }
            self.refresh();
            let populated = self.cgroup.as_mut().is_some_and(Cgroup::populated);
            if self.children.is_empty() && !populated {
                break;
            }
            if let Some(group) = &self.cgroup {
                skein_shell::keeper::wait_cgroup_change(Fd::new(group.events.as_raw_fd()), 10)
                    .map_err(|error| format!("cgroup notification: {error:?}"))?;
            }
            if deadline.passed() {
                return Err(Failure::expired(&deadline, "tree did not settle within its kill deadline"));
            }
        }
        if wait != LeaderWait::Retain {
            if self.cgroup.is_none() {
                count_child(&mut usage, leader)?;
            }
            call(&mut kernel, Op::Wait { pidfd: leader, reap: true }, &deadline)?;
            self.leader_reaped = true;
        }
        for descriptor in core::mem::take(&mut self.members).into_values() {
            call(&mut kernel, Op::Close { fd: descriptor }, &deadline)?;
        }
        let counts = match &self.cgroup {
            Some(group) => group.counts()?,
            None => Counts {
                method: Method::Walk,
                user: usage.user,
                system: usage.system,
                peak_rss_bytes: usage.peak_rss_bytes,
                peak_scope: PeakScope::LargestProcess { baseline_bytes: 0 },
            },
        };
        self.finished = true;
        if let Some(group) = self.cgroup.take() {
            group.remove(wait == LeaderWait::Retain)?;
        }
        expected_tree_end(expectation, &mut lingering)?;
        Ok(counts)
    }

    pub(crate) fn abandon(&mut self, leader: Fd, retain_leader: bool) -> Result<(), String> {
        if self.finished {
            return Ok(());
        }
        let wait = if retain_leader {
            let _killed = self.signal(leader, Signal::Kill);
            let mut deadline = Deadline::arm("the abandoned tree leader", Duration::from_secs(2));
            self.watch(&mut deadline);
            // Poll without reaping: the shared kernel still owns its wait.
            while skein_shell::keeper::poll_child(leader, false).is_ok_and(|exit| exit.is_none()) {
                if deadline.passed() {
                    match deadline.expired() {
                        Expired::Starved(starved) => {
                            crate::end_to_end::teardown_finding(self.force_settle(leader, retain_leader));
                            starved.pass();
                        }
                        Expired::Failed(figures) => {
                            let _cleanup = self.force_settle(leader, retain_leader);
                            return Err(format!("tree did not settle within its kill deadline: {figures}"));
                        }
                    }
                }
                std::thread::sleep(core::time::Duration::from_millis(1));
            }
            LeaderWait::Retain
        } else {
            LeaderWait::Observe
        };
        let settled = self.finish(leader, Expectation::Measure, wait).map(|_| ());
        let forced = self.force_settle(leader, retain_leader);
        settled.and(forced)
    }

    fn force_settle(&mut self, leader: Fd, retain_leader: bool) -> Result<(), String> {
        if self.finished {
            return Ok(());
        }
        // No starvation verdict here: cleanup must preserve an unwinding failure.
        let deadline = Deadline::arm("the forced tree settlement", Duration::from_secs(2));
        self.discover();
        if let Some(group) = &self.cgroup {
            let _kill = fs::write(group.binary.join("cgroup.kill"), b"1");
        }
        for &descriptor in self.children.values().chain(self.members.values()) {
            let _killed = skein_shell::keeper::signal_kept_child(descriptor, Signal::Kill, Target::Child);
        }
        if !self.leader_reaped {
            let _group = skein_shell::keeper::signal_kept_child(leader, Signal::Kill, Target::Group);
            let _leader = skein_shell::keeper::signal_kept_child(leader, Signal::Kill, Target::Child);
            // The shared kernel owns a retained leader's wait. Observe its exit
            // without reaping before listing the orphans it leaves to us.
            while !exited(leader) && !deadline.passed() {
                std::thread::sleep(core::time::Duration::from_millis(1));
            }
            if !retain_leader && exited(leader) {
                self.leader_reaped = skein_shell::keeper::poll_child(leader, true).is_ok();
            }
        }
        loop {
            self.refresh();
            for &descriptor in self.children.values().chain(self.members.values()) {
                let _killed = skein_shell::keeper::signal_kept_child(descriptor, Signal::Kill, Target::Child);
            }
            self.children.retain(|_, descriptor| {
                if exited(*descriptor) {
                    let _reaped = skein_shell::keeper::poll_child(*descriptor, true);
                    skein_shell::keeper::close_keeper_fd(*descriptor);
                    false
                } else {
                    true
                }
            });
            // A child's exit may expose another generation. List again before
            // deciding the tree is empty, even when the batch just reaped was empty.
            self.refresh();
            let live_members = self.members.values().any(|&descriptor| !exited(descriptor));
            let populated = self.cgroup.as_mut().is_some_and(Cgroup::populated);
            if self.children.is_empty() && !live_members && !populated || deadline.passed() {
                break;
            }
            std::thread::sleep(core::time::Duration::from_millis(1));
        }
        let mut survivors = BTreeSet::new();
        if !self.leader_reaped && !exited(leader) {
            survivors.extend(self.leader);
        }
        for (&pid, &descriptor) in self.children.iter().chain(&self.members) {
            if !exited(descriptor) {
                survivors.insert(pid);
            }
        }
        if let Some(group) = &self.cgroup {
            survivors.extend(group.members());
        }
        for descriptor in
            core::mem::take(&mut self.children).into_values().chain(core::mem::take(&mut self.members).into_values())
        {
            skein_shell::keeper::close_keeper_fd(descriptor);
        }
        self.finished = true;
        let survivors = report_left_running(&survivors.into_iter().collect::<Vec<_>>(), &mut std::io::stderr().lock());
        let removal = match self.cgroup.take() {
            Some(group) => group.remove(retain_leader && !self.leader_reaped),
            None => Ok(()),
        };
        survivors.and(removal)
    }
}

#[cfg(target_os = "linux")]
fn count_child(total: &mut Resources, pidfd: Fd) -> Result<(), String> {
    let usage = skein_shell::keeper::child_usage(pidfd)
        .map_err(|error| format!("reading usage for exited child {pidfd:?}: {error:?}"))?
        .expect("the wait already observed this child's exit");
    total.user = total.user.checked_add(usage.user).expect("tree user time fits");
    total.system = total.system.checked_add(usage.system).expect("tree system time fits");
    total.peak_rss_bytes = total.peak_rss_bytes.max(usage.peak_rss_bytes);
    Ok(())
}

// Read only retained identities and descendants whose opened parent still
// proves ownership. Keep the temporary pidfds through the scheduler snapshot.
#[cfg(target_os = "linux")]
fn watch_owned(deadline: &mut Deadline, roots: &[(u32, Fd)]) {
    let mut pending = roots.to_vec();
    let mut visited = BTreeSet::new();
    let mut opened = Vec::new();
    while let Some((pid, descriptor)) = pending.pop() {
        if exited(descriptor) || !visited.insert(pid) {
            continue;
        }
        for child in process_children(pid) {
            if visited.contains(&child) {
                continue;
            }
            if let Ok(Some(child_fd)) = open_tree_member(child, Some((pid, descriptor)), None) {
                opened.push(child_fd);
                pending.push((child, child_fd));
            }
        }
    }
    deadline.watch_threads(&visited.into_iter().collect::<Vec<_>>());
    for descriptor in opened {
        skein_shell::keeper::close_keeper_fd(descriptor);
    }
}

fn difference(after: Duration, before: Duration) -> Duration {
    Duration::from_nanos(after.as_nanos().checked_sub(before.as_nanos()).expect("resource CPU never falls"))
}

#[cfg(target_os = "linux")]
fn exited(descriptor: Fd) -> bool {
    skein_shell::keeper::pidfd_exited(descriptor)
        .unwrap_or_else(|error| crate::fail(&format!("polling tree identity: {error:?}")))
}

#[cfg(target_os = "linux")]
fn deliver(descriptor: Fd, signal: Signal) -> bool {
    if exited(descriptor) {
        return false;
    }
    match skein_shell::keeper::signal_kept_child(descriptor, signal, Target::Child) {
        Ok(()) => true,
        Err(Error::NotFound | Error::Other(3_i32)) => false,
        Err(error) => crate::fail(&format!("signalling tree identity: {error:?}")),
    }
}

#[cfg(target_os = "linux")]
fn open_tree_member(pid: u32, parent: Option<(u32, Fd)>, cgroup: Option<&Path>) -> Result<Option<Fd>, Error> {
    let descriptor = match parent {
        Some((parent, _descriptor)) => skein_shell::keeper::open_child_pidfd(pid, parent)?,
        None => skein_shell::keeper::open_pidfd(pid)?,
    };
    // Ownership is checked after open. A final poll binds every proc read
    // to that identity even if exit, reap and reuse raced the read.
    let ours = match parent {
        Some((_parent, parent_fd)) => !exited(parent_fd),
        None => cgroup.is_some_and(|binary| in_cgroup(pid, binary)),
    };
    if !ours || exited(descriptor) {
        skein_shell::keeper::close_keeper_fd(descriptor);
        return Ok(None);
    }
    Ok(Some(descriptor))
}

#[cfg(target_os = "linux")]
pub(crate) mod testing {
    use super::{Error, Fd, Path, open_tree_member};

    pub fn open_cgroup_member(pid: u32, cgroup: Option<&Path>) -> Result<Option<Fd>, Error> {
        open_tree_member(pid, None, cgroup)
    }
}

#[cfg(target_os = "linux")]
fn in_cgroup(pid: u32, binary: &Path) -> bool {
    let Ok(membership) = fs::read_to_string(format!("/proc/{pid}/cgroup")) else { return false };
    let path = binary.strip_prefix("/sys/fs/cgroup").expect("a cgroup beneath its mount");
    membership
        .lines()
        .filter_map(|line| line.strip_prefix("0::"))
        .any(|member| Path::new(member.trim_start_matches('/')).starts_with(path))
}

#[cfg(target_os = "linux")]
fn process_children(pid: u32) -> BTreeSet<u32> {
    let mut result = BTreeSet::new();
    if let Ok(tasks) = fs::read_dir(format!("/proc/{pid}/task")) {
        for task in tasks.flatten() {
            if let Ok(list) = fs::read_to_string(task.path().join("children")) {
                result.extend(list.split_whitespace().filter_map(|pid| pid.parse::<u32>().ok()));
            }
        }
    }
    result
}

#[cfg(target_os = "linux")]
fn children() -> BTreeSet<u32> {
    let mut result = BTreeSet::new();
    for task in fs::read_dir("/proc/self/task").expect("the observer has a proc task directory").flatten() {
        if let Ok(list) = fs::read_to_string(task.path().join("children")) {
            result.extend(list.split_whitespace().filter_map(|pid| pid.parse::<u32>().ok()));
        }
    }
    result
}

/// Deadline expiry stays distinct from an operation error until its owner
/// has ended its tree; assertions and kernel refusals never become passes.
#[derive(Debug)]
pub(crate) enum Failure {
    Failed(String),
    TimedOut(String),
    Starved(crate::Starved),
}

impl From<String> for Failure {
    fn from(why: String) -> Self {
        Self::Failed(why)
    }
}

impl Failure {
    fn expired(deadline: &Deadline, why: &str) -> Self {
        match deadline.expired() {
            Expired::Starved(starved) => Self::Starved(starved),
            Expired::Failed(figures) => Self::TimedOut(format!("{why}: {figures}")),
        }
    }
}

#[cfg(target_os = "linux")]
fn ignore_signal_error(result: Result<Done, Failure>) -> Result<(), Failure> {
    match result {
        Ok(_) | Err(Failure::Failed(_)) => Ok(()),
        Err(expired @ (Failure::Starved(_) | Failure::TimedOut(_))) => Err(expired),
    }
}

pub(crate) fn call(kernel: &mut Kernel, operation: Op, deadline: &Deadline) -> Result<Done, Failure> {
    let mut submissions = Queue::with_capacity(1);
    let mut completions = Queue::<Complete>::with_capacity(1);
    submissions.push(Submit { op: Token::new(1), kind: operation });
    loop {
        kernel.submit(&mut submissions, Wait::No);
        kernel.reap(&mut completions);
        if let Some(complete) = completions.pop() {
            return complete
                .result
                .map_err(|error| Failure::Failed(format!("tree operation {:?}: {error:?}", complete.kind)));
        }
        if deadline.passed() {
            return Err(Failure::expired(deadline, "tree operation exceeded its deadline"));
        }
        kernel.submit(&mut submissions, Wait::Until(deadline.until()));
    }
}

#[cfg(target_os = "linux")]
impl Cgroup {
    fn members(&self) -> BTreeSet<u32> {
        let mut result = BTreeSet::new();
        let mut pending = vec![self.binary.clone()];
        while let Some(directory) = pending.pop() {
            if let Ok(list) = fs::read_to_string(directory.join("cgroup.procs")) {
                result.extend(list.split_whitespace().filter_map(|pid| pid.parse::<u32>().ok()));
            }
            if let Ok(entries) = fs::read_dir(directory) {
                for entry in entries.flatten() {
                    if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                        pending.push(entry.path());
                    }
                }
            }
        }
        result
    }

    fn prepare() -> Option<Self> {
        if CGROUP_BASE.with(|base| base.borrow().is_some()) {
            return CGROUP_BASE.with(|base| {
                let mut base = base.borrow_mut();
                let base = base.as_mut().expect("a prepared cgroup base");
                let binary = base.parent.join(format!("binary-{}", base.next));
                base.next = base.next.checked_add(1).expect("binary names fit");
                fs::create_dir(&binary).ok()?;
                let Ok(descriptor) = skein_shell::keeper::open_cgroup(&binary) else {
                    let _removed = fs::remove_dir(&binary);
                    return None;
                };
                let events = fs::File::open(binary.join("cgroup.events")).expect("a cgroup has its event file");
                base.users = base.users.checked_add(1).expect("observer count fits");
                Some(Self { binary, descriptor, events })
            });
        }
        let proc = fs::read_to_string("/proc/self/cgroup").ok()?;
        let relative = proc.lines().find_map(|line| line.strip_prefix("0::"))?;
        let original = Path::new("/sys/fs/cgroup").join(relative.trim_start_matches('/'));
        for ancestor in original.ancestors() {
            if !ancestor.starts_with("/sys/fs/cgroup") {
                break;
            }
            let parent = ancestor.join(format!("skein-test-{}", std::process::id()));
            if fs::create_dir(&parent).is_err() {
                continue;
            }
            let observer = parent.join("observer");
            let binary = parent.join("binary-0");
            let setup = (|| {
                fs::create_dir(&observer)?;
                fs::write(observer.join("cgroup.procs"), std::process::id().to_string())?;
                fs::write(parent.join("cgroup.subtree_control"), b"+cpu +memory")?;
                fs::create_dir(&binary)?;
                if !binary.join("memory.peak").exists() {
                    return Err(std::io::Error::other("memory controller is not delegated"));
                }
                Ok(())
            })();
            if setup.is_err() {
                let _restored = fs::write(original.join("cgroup.procs"), std::process::id().to_string());
                let _removed = fs::remove_dir(&binary);
                let _removed = fs::remove_dir(&observer);
                let _removed = fs::remove_dir(&parent);
                continue;
            }
            match skein_shell::keeper::open_cgroup(&binary) {
                Ok(descriptor) => {
                    let events = fs::File::open(binary.join("cgroup.events")).expect("a new cgroup has its event file");
                    CGROUP_BASE.with(|base| {
                        *base.borrow_mut() = Some(CgroupBase { original, parent, observer, users: 1, next: 1 });
                    });
                    return Some(Self { binary, descriptor, events });
                }
                Err(_) => {
                    let _restored = fs::write(original.join("cgroup.procs"), std::process::id().to_string());
                    let _removed = fs::remove_dir(&binary);
                    let _removed = fs::remove_dir(&observer);
                    let _removed = fs::remove_dir(&parent);
                }
            }
        }
        None
    }

    fn populated(&mut self) -> bool {
        self.events.rewind().expect("the cgroup event file rewinds");
        let mut text = String::new();
        self.events.read_to_string(&mut text).expect("the cgroup event file reads");
        text.lines().any(|line| line == "populated 1")
    }

    fn counts(&self) -> Result<Counts, String> {
        let cpu = fs::read_to_string(self.binary.join("cpu.stat")).map_err(|error| error.to_string())?;
        let value = |name: &str| -> Result<u64, String> {
            cpu.lines()
                .find_map(|line| line.strip_prefix(name).and_then(|value| value.trim().parse().ok()))
                .ok_or_else(|| format!("cpu.stat has no {name}"))
        };
        let nanos = |micros: u64| -> Result<Duration, String> {
            micros.checked_mul(1000).map(Duration::from_nanos).ok_or_else(|| "cgroup CPU overflow".into())
        };
        let peak_rss_bytes = fs::read_to_string(self.binary.join("memory.peak"))
            .map_err(|error| error.to_string())?
            .trim()
            .parse::<u64>()
            .map_err(|error| error.to_string())?;
        Ok(Counts {
            method: Method::Cgroup,
            user: nanos(value("user_usec")?)?,
            system: nanos(value("system_usec")?)?,
            peak_rss_bytes,
            peak_scope: PeakScope::Tree,
        })
    }

    fn remove(mut self, retain_leader: bool) -> Result<(), String> {
        let mut empty = !self.populated();
        if !empty {
            let mut deadline = Deadline::arm("the abandoned tree cgroup", Duration::from_secs(2));
            deadline.watch_cgroup(self.binary.join("cpu.pressure"));
            let _killed = fs::write(self.binary.join("cgroup.kill"), b"1");
            loop {
                if !self.populated() {
                    empty = true;
                    break;
                }
                if deadline.passed()
                    || skein_shell::keeper::wait_cgroup_change(Fd::new(self.events.as_raw_fd()), 10).is_err()
                {
                    break;
                }
            }
        }
        skein_shell::keeper::close_keeper_fd(self.descriptor);
        drop(self.events);
        if !empty || retain_leader {
            // The shared kernel owns a retained leader's reap. Keep this
            // directory's share of the base, including the observer, until
            // process exit; the same holds when killed members outlive the wait.
            return Ok(());
        }
        let binary = remove_cgroup(&self.binary);
        let last = CGROUP_BASE.with(|base| {
            let mut base = base.borrow_mut();
            let shared = base.as_mut().expect("a prepared cgroup base");
            shared.users = shared.users.checked_sub(1).expect("an admitted binary is removed");
            if shared.users == 0 { base.take() } else { None }
        });
        if let Some(base) = last {
            fs::write(base.original.join("cgroup.procs"), std::process::id().to_string())
                .expect("the observer returns to its original cgroup");
            let observer = remove_cgroup(&base.observer);
            let parent = remove_cgroup(&base.parent);
            return binary.and(observer).and(parent);
        }
        binary
    }
}

#[cfg(target_os = "linux")]
fn report_left_running(pids: &[u32], stderr: &mut impl Write) -> Result<(), String> {
    if pids.is_empty() {
        return Ok(());
    }
    let pids = pids.iter().map(u32::to_string).collect::<Vec<_>>().join(" ");
    if std::thread::panicking() {
        let _reported = writeln!(stderr, "skein-world: left running: {pids}");
    } else {
        return Err(format!("left running: {pids}"));
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn remove_cgroup(path: &Path) -> Result<(), String> {
    if let Err(error) = fs::remove_dir(path) {
        if std::thread::panicking() {
            let _reported = writeln!(std::io::stderr().lock(), "removing cgroup {}: {error}", path.display());
        } else {
            return Err(format!("removing cgroup {}: {error}", path.display()));
        }
    }
    Ok(())
}

#[cfg(target_os = "linux")]
impl Drop for LinuxTree {
    fn drop(&mut self) {
        ACTIVE.set(ACTIVE.get().checked_sub(1).expect("a registered observer is released"));
        if self.cgroup.is_none() {
            WALK_ACTIVE.set(false);
        }
        let removal = match self.cgroup.take() {
            Some(group) => group.remove(self.leader.is_some() && !self.leader_reaped),
            None => Ok(()),
        };
        if ACTIVE.get() == 0 && SUBREAPER_OWNED.replace(false) {
            skein_shell::keeper::set_subreaper(SUBREAPER_BEFORE.get())
                .expect("the observer restores its subreaper setting");
        }
        crate::end_to_end::teardown_finding(removal);
    }
}

#[cfg(test)]
mod tests {
    use super::{BUSY, Choice, Containment, choose};

    // Linux adopts this fixture so the test can reap every process it starts (examples.md, 6).
    #[cfg(target_os = "linux")]
    #[test]
    fn a_kept_walk_outlives_its_leader_and_signals_the_descendants() {
        super::kept::tests::check_kept_family();
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn survivors_fail_outside_unwinding() {
        let mut stderr = Vec::new();
        assert_eq!(super::report_left_running(&[], &mut stderr), Ok(()));
        assert_eq!(super::report_left_running(&[41, 73], &mut stderr), Err("left running: 41 73".into()));
        assert!(stderr.is_empty(), "ordinary-return findings are values, not stderr reports");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_cgroup_removal_error_fails_outside_unwinding() {
        let path = std::path::Path::new("/missing-skein-cgroup");
        let error = std::fs::remove_dir(path).expect_err("no such cgroup");
        assert_eq!(super::remove_cgroup(path), Err(format!("removing cgroup {}: {error}", path.display())));
    }

    #[test]
    fn group_signals_precede_the_leaders_reap() {
        for present in [false, true] {
            let mut owned = true;
            let mut killed = false;
            super::settle_group(super::Expectation::Measure, |step| {
                match step {
                    super::GroupStep::Others => return Ok(present && !killed),
                    super::GroupStep::Kill => {
                        assert!(owned, "a reaped leader cannot authorize a signal");
                        killed = true;
                    }
                    super::GroupStep::Reap => {
                        assert!(killed, "settle the group before releasing its leader");
                        owned = false;
                    }
                    super::GroupStep::Pause => {}
                }
                Ok(false)
            })
            .expect("recorded settlement");
            assert!(!owned && killed, "the recorded group settled before the leader was released");
        }
    }

    #[test]
    fn containment_choice_respects_platform_and_accounting() {
        use Containment::{Best, Group, Walk};
        let cases = [
            (Group, true, false, false, 0, Ok(Choice::Group)),
            (Group, true, true, false, 0, Err(BUSY)),
            (Group, true, false, true, 1, Err(BUSY)),
            (Group, true, false, false, 1, Ok(Choice::Group)),
            (Best, false, false, false, 0, Ok(Choice::Group)),
            (Walk, false, false, false, 0, Ok(Choice::Walk)),
            (Walk, false, false, false, 1, Err(BUSY)),
            (Walk, true, false, true, 1, Err(BUSY)),
            (Best, true, true, true, 1, Err(BUSY)),
            (Walk, true, false, false, 1, Err(BUSY)),
            (Walk, true, true, false, 0, Ok(Choice::Walk)),
            (Best, true, false, false, 0, Ok(Choice::Best)),
            (Best, true, true, false, 1, Ok(Choice::Best)),
        ];
        for (containment, linux, subreaper, walk_active, active, expected) in cases {
            assert_eq!(
                choose(containment, linux, subreaper, walk_active, active),
                expected,
                "{containment:?}, linux={linux}, subreaper={subreaper}, walk={walk_active}, active={active}"
            );
        }
    }
}
