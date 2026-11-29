//! Shipped binaries beside the scripted processes of a real world
//! (testing-strategy.md, section 2.9; examples.md, section 6). This module
//! keeps the child's pidfd, captured stderr and pending kernel operations;
//! it never knows the service's state. `Binary::start` opens its pipes or
//! controlling terminal, `take_streams` transfers the scripted ends for
//! adoption, and the `Host` entry points wait, signal, read and close on
//! the world's shared ring. The referee observes stderr and `exit_status`.
//! A supervised tree retains its keeper after leader exit; `signal_tree` queues
//! member-pidfd delivery by the keeper, while the referee owns the grace.
//! `abandon` cancels observation through the shared kernel before tree cleanup
//! and closure; its host stays in the loop until empty.

use std::ffi::OsString;
use std::os::unix::ffi::OsStrExt;
use std::path::PathBuf;

use skein_io::kernel::{Complete, Done, Error, Exit, Fd, Op, Pipe, Signal, Spawn, Submit, Target, Way};
use skein_lib::{Duration, Queue, Time, Token, Wall, bytes};
use skein_shell::{Config, Kernel, OpenError};

use crate::Host;
use crate::tree::{self, Tree};
pub use crate::tree::{Cleanup, Containment, Counts, Expectation, Method, PeakScope, TreeStatus};

// A run's finding scope is its thread's (skein/docs/design/testing/service-tiers.md, 1).
// Nested runs keep and return their own findings while the outer run waits.
// Keep each run's first finding until its forced cleanup finishes; leaving its
// scope drops later findings and restores what the enclosing run kept.
std::thread_local! {
    static FINDING: core::cell::RefCell<Option<String>> = const { core::cell::RefCell::new(None) };
    static IN_LOOP: core::cell::Cell<usize> = const { core::cell::Cell::new(0) };
}

/// Registers this world's destructor-bearing thread-local before admission.
pub(crate) fn warm_runtime() {
    FINDING.with(|_| {});
}

fn keep_finding(why: String) {
    FINDING.with(|finding| {
        finding.borrow_mut().get_or_insert(why);
    });
}

pub(crate) fn take_finding() -> Option<String> {
    FINDING.with(|finding| finding.borrow_mut().take())
}

// A teardown outside the loop reports only after releasing its owned resources.
// Inside the loop it must leave forced cleanup free to drain pending records.
pub(crate) fn teardown_finding(result: Result<(), String>) {
    if let Err(why) = defer_teardown_finding(result) {
        crate::fail(&why);
    }
}

fn defer_teardown_finding(result: Result<(), String>) -> Result<(), String> {
    if let Err(why) = result {
        if std::thread::panicking() {
            use std::io::Write;
            let _reported = writeln!(std::io::stderr().lock(), "skein-world: {why}");
        } else if IN_LOOP.get() > 0 {
            keep_finding(why);
        } else {
            return Err(why);
        }
    }
    Ok(())
}

pub(crate) struct FindingScope {
    enclosing: Option<String>,
}

impl FindingScope {
    pub(crate) fn enter() -> Self {
        IN_LOOP.set(IN_LOOP.get().checked_add(1).expect("real loop depth overflow"));
        Self { enclosing: take_finding() }
    }
}

impl Drop for FindingScope {
    fn drop(&mut self) {
        FINDING.with(|finding| *finding.borrow_mut() = self.enclosing.take());
        IN_LOOP.set(IN_LOOP.get().checked_sub(1).expect("real loop depth underflow"));
    }
}

/// A scenario's binary command, with an exact environment and working directory.
#[derive(Debug)]
pub struct Command {
    pub program: PathBuf,
    pub arguments: Vec<OsString>,
    pub environment: Vec<(OsString, OsString)>,
    pub directory: PathBuf,
}

/// How the scenario connects its scripted person to the child.
#[derive(Clone, Copy, Debug)]
pub enum Mode {
    /// Separate stdin/stdout pipes, transferred to the scripted hosts.
    Pipes,
    /// One controlling terminal, transferred to the scripted host.
    Terminal,
}

/// Startup failed before a binary joined the loop; the scenario reports why.
#[derive(Debug)]
pub enum StartError {
    /// The real ring is unusable, so no child was started.
    Ring(OpenError),
    /// Opening the command's working directory failed with this errno.
    Directory(i32),
    /// Preparing tree containment failed before spawn.
    Tree(Error),
    /// Making pipes, the terminal or executing the child failed.
    Child(Error),
}

/// Scripted descriptors transferred by the child to their owning hosts.
#[derive(Debug)]
pub enum Streams {
    /// The person's writing end of stdin and reading end of stdout.
    Pipes { input: Fd, output: Fd },
    /// The person's bidirectional terminal master; the child owns the slave.
    Terminal { stream: Fd },
}

impl Streams {
    /// The descriptors a real world declares when admitting the scripted host.
    #[must_use]
    pub fn descriptors(&self) -> Vec<Fd> {
        match *self {
            Self::Pipes { input, output } => vec![input, output],
            Self::Terminal { stream } => vec![stream],
        }
    }
}

/// An external child's observer, owned by a real world until exit and closure.
#[derive(Debug)]
pub struct Binary {
    pidfd: Option<Fd>,
    stderr: Option<Fd>,
    streams: Option<Streams>,
    capture: StderrCapture,
    status: Option<Exit>,
    wait_started: bool,
    waiting: Option<Token>,
    reading: Option<Token>,
    abandoning: bool,
    cancelling: u32,
    signal: Option<(Signal, Target)>,
    tree_signal: Option<Signal>,
    tree_sweep: Option<Signal>,
    tree: Option<Box<Tree>>,
    tree_status: Box<TreeStatus>,
    counts: Option<Counts>,
    expectation: Expectation,
    poll_at: Option<Time>,
    signalling: bool,
    closing: u32,
    next: u64,
    completions: Queue<Complete>,
    submissions: Queue<Submit>,
}

// Close the startup root within the binary's shared deadline, ending any
// started tree and its transferred descriptors before an expiry can pass.
fn close_startup(
    kernel: &mut Kernel,
    deadline: &crate::Deadline,
    root: Fd,
    child: Option<(Fd, Option<Fd>)>,
    tree: &mut Tree,
    pipes: &[Pipe],
) {
    if let Err(failure) = tree::call(kernel, Op::Close { fd: root }, deadline) {
        if let Some((pidfd, master)) = child {
            let _cleanup = tree.force_settle(pidfd, false);
            let mut descriptors = Vec::new();
            for pipe in pipes {
                descriptors.extend(pipe.parent);
            }
            descriptors.extend(master);
            descriptors.push(pidfd);
            skein_shell::keeper::abandon_binary(None, &descriptors);
        }
        match failure {
            tree::Failure::Starved(starved) => starved.pass(),
            tree::Failure::Failed(why) | tree::Failure::TimedOut(why) => {
                crate::fail(&format!("startup root close completed: {why}"));
            }
        }
    }
}

/// A bounded prefix and sticky overflow evidence, independent of pipe drainage.
#[derive(Debug)]
pub struct StderrCapture {
    bytes: Vec<u8>,
    limit: usize,
    overflowed: bool,
}

impl StderrCapture {
    /// Start an empty capture with the caller's maximum retained bytes.
    #[must_use]
    pub fn new(limit: usize) -> Self {
        Self { bytes: Vec::with_capacity(limit), limit, overflowed: false }
    }

    /// Retain a completed read's prefix and report overflows under the scenario's expectation.
    pub fn push(&mut self, bytes: &[u8], expectation: Expectation) {
        let room = self.limit.checked_sub(self.bytes.len()).expect("capture stays within its cap");
        if bytes.len() > room {
            match expectation {
                Expectation::Supervise => self.overflowed = true,
                Expectation::EndsWithBinary | Expectation::Measure => {
                    keep_finding(format!("binary stderr exceeds its scenario limit of {} bytes", self.limit));
                }
            }
        }
        let kept = bytes.len().min(room);
        self.bytes.extend_from_slice(bytes.get(..kept).expect("capture fits within the completed read"));
    }

    /// The retained stderr prefix.
    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// Whether a supervised capture discarded bytes beyond its bound.
    #[must_use]
    pub const fn overflowed(&self) -> bool {
        self.overflowed
    }
}

impl Binary {
    pub(crate) const fn leader_handle(&self) -> Option<Fd> {
        self.pidfd
    }

    pub(crate) fn keeper(&self) -> Option<&Tree> {
        self.tree.as_deref()
    }

    /// Starts a binary after probing `io_uring`; temporary startup resources
    /// close before returning. `stderr_limit` bounds captured bytes, and an
    /// overflow fails the scenario. Environment entries are not inherited.
    pub fn start(command: Command, mode: Mode, stderr_limit: usize) -> Result<Self, StartError> {
        Self::start_with_tree(command, mode, stderr_limit, Expectation::EndsWithBinary, false)
    }

    /// Starts a binary with an explicit tree expectation; `force_walk` selects
    /// the walk even on a Linux machine with delegated cgroups, or on macOS. The walk
    /// requires one observer per test process, since its counts are process-wide.
    /// In `Supervise`, stderr overflow retains its bounded prefix and is reported
    /// by `stderr_overflowed`; the referee owns termination while capture drains.
    pub fn start_with_tree(
        command: Command,
        mode: Mode,
        stderr_limit: usize,
        expectation: Expectation,
        force_walk: bool,
    ) -> Result<Self, StartError> {
        Self::start_contained(
            command,
            mode,
            stderr_limit,
            expectation,
            if force_walk { Containment::Walk } else { Containment::Best },
        )
    }

    /// Starts with explicit containment. `Containment::Best` uses a delegated
    /// cgroup on Linux, falling back to the walk, and the group on macOS.
    /// `Containment::Walk` uses Linux's subreaper or, on macOS, keeps observed
    /// descendants as well as the group. `Containment::Group` uses only the
    /// binary's group and adopts no descendants. A containment
    /// the machine cannot run fails the start with `StartError::Tree`.
    pub fn start_contained(
        command: Command,
        mode: Mode,
        stderr_limit: usize,
        expectation: Expectation,
        containment: Containment,
    ) -> Result<Self, StartError> {
        let mut startup = Kernel::open(Config { operations: 1 }).map_err(StartError::Ring)?;
        let mut deadline = crate::Deadline::arm("the binary's start", Duration::from_secs(2));
        let baseline = match tree::call(&mut startup, Op::Usage, &deadline) {
            Ok(usage) => usage,
            Err(tree::Failure::Starved(starved)) => starved.pass(),
            Err(tree::Failure::Failed(why) | tree::Failure::TimedOut(why)) => {
                crate::fail(&format!("startup usage succeeds: {why}"))
            }
        };
        let Done::Usage(baseline) = baseline else { unreachable!("Usage returns usage") };
        let mut tree = Tree::prepare(containment, baseline).map_err(StartError::Tree)?;
        let root = skein_shell::open_root(&command.directory).map_err(StartError::Directory)?;
        let terminal = matches!(mode, Mode::Terminal);
        let mut pipes = Vec::new();
        if !terminal {
            pipes.push(Pipe { child: 0, way: Way::In, parent: None });
            pipes.push(Pipe { child: 1, way: Way::Out, parent: None });
        }
        pipes.push(Pipe { child: 2, way: Way::Out, parent: None });
        let mut spawn = Spawn {
            reach: None,
            root,
            dir: Box::from([]),
            program: Box::from(command.program.as_os_str().as_bytes()),
            args: command.arguments.iter().map(|argument| Box::from(argument.as_bytes())).collect(),
            env: command
                .environment
                .iter()
                .map(|(name, value)| {
                    let mut entry = name.as_bytes().to_vec();
                    entry.push(b'=');
                    entry.extend_from_slice(value.as_bytes());
                    entry.into_boxed_slice()
                })
                .collect(),
            pipes: pipes.into_boxed_slice(),
        };
        // Cgroups are Linux's (runtime/readiness.md, 5).
        #[cfg(target_os = "linux")]
        let child = match tree.cgroup() {
            Some(cgroup) => skein_shell::keeper::start_binary_in_cgroup(&mut spawn, terminal, cgroup),
            None => skein_shell::keeper::start_binary(&mut spawn, terminal),
        };
        #[cfg(not(target_os = "linux"))]
        let child = skein_shell::keeper::start_binary(&mut spawn, terminal);
        let child = child.map_err(StartError::Child);
        if let Ok((pidfd, _)) = &child {
            tree.started(*pidfd);
        }
        deadline.watch_tree(&tree);
        close_startup(&mut startup, &deadline, root, child.as_ref().ok().copied(), &mut tree, &spawn.pipes);
        let (pidfd, master) = child?;
        let stderr = spawn.pipes.last().and_then(|pipe| pipe.parent).expect("stderr was requested");
        let streams = match master {
            Some(stream) => Streams::Terminal { stream },
            None => Streams::Pipes {
                input: spawn.pipes.first().and_then(|pipe| pipe.parent).expect("stdin was requested"),
                output: spawn.pipes.get(1).and_then(|pipe| pipe.parent).expect("stdout was requested"),
            },
        };
        Ok(Self {
            pidfd: Some(pidfd),
            stderr: Some(stderr),
            streams: Some(streams),
            capture: StderrCapture::new(stderr_limit),
            status: None,
            wait_started: false,
            waiting: None,
            reading: None,
            abandoning: false,
            cancelling: 0,
            signal: None,
            tree_signal: None,
            tree_sweep: None,
            tree: Some(Box::new(tree)),
            tree_status: Box::new(TreeStatus::new()),
            counts: None,
            expectation,
            poll_at: Some(Time::ZERO),
            signalling: false,
            closing: 0,
            next: 0,
            completions: Queue::with_capacity(8),
            submissions: Queue::with_capacity(8),
        })
    }

    /// Transfers stdin/stdout or the terminal for adoption by scripted hosts.
    /// Unclaimed ends close on the binary observer's first iteration.
    pub fn take_streams(&mut self) -> Option<Streams> {
        self.streams.take()
    }

    /// The descriptors declared by the real world when it admits this observer.
    #[must_use]
    pub fn descriptors(&self) -> Vec<Fd> {
        self.pidfd.into_iter().chain(self.stderr).chain(self.streams.iter().flat_map(Streams::descriptors)).collect()
    }

    /// Queues a referee's pidfd signal for the next shared-ring iteration.
    pub fn signal(&mut self, signal: Signal) {
        assert!(!self.abandoning, "an abandoned observer accepts no signals");
        assert!(self.status.is_none(), "the referee signals a child before its exit");
        assert!(self.signal.is_none(), "one pending referee signal at a time");
        self.signal = Some((signal, Target::Child));
    }

    /// Queues a group signal while the binary's leader is retained.
    pub fn signal_group(&mut self, signal: Signal) {
        assert!(!self.abandoning, "an abandoned observer accepts no signals");
        assert!(self.pidfd.is_some(), "the leader remains owned until tree settlement");
        assert!(self.signal.is_none(), "one pending referee signal at a time");
        self.signal = Some((signal, Target::Group));
    }

    /// Queues a keeper signal to every discovered live tree member, including
    /// detached descendants after leader exit. `Supervise` leaves its grace and
    /// escalation deadlines to the referee. Membership is refreshed at delivery.
    pub fn signal_tree(&mut self, signal: Signal) {
        assert!(!self.abandoning, "an abandoned observer accepts no signals");
        assert_eq!(self.expectation, Expectation::Supervise, "whole-tree policy belongs to a supervised observer");
        assert!(self.tree.is_some(), "a signal needs a retained tree keeper");
        assert!(self.tree_signal.is_none(), "one pending tree signal at a time");
        self.tree_signal = Some(signal);
    }

    /// The supervised tree's last poll and delivered signals. Its
    /// history remains available after `counts` reports settlement.
    #[must_use]
    pub fn tree_status(&self) -> &TreeStatus {
        &self.tree_status
    }

    /// Ends a measured command; final counts arrive after its tree settles.
    pub fn end(&mut self) {
        match self.expectation {
            Expectation::Supervise => self.signal_tree(Signal::Kill),
            Expectation::EndsWithBinary | Expectation::Measure => self.signal_group(Signal::Kill),
        }
    }

    /// Abandons observation and cancels its pending reads and wait. Keep driving
    /// this host until `is_empty`: target and cancel completions precede tree
    /// reaping and descriptor closure, on every kernel backend (runtime/kernel.md, 7).
    /// Repeating the request while it settles has no effect.
    pub fn abandon(&mut self) {
        if self.abandoning {
            return;
        }
        self.abandoning = true;
        self.signal = None;
        self.tree_signal = None;
        self.tree_sweep = None;
        self.poll_at = None;
        for target in [self.waiting, self.reading].into_iter().flatten() {
            self.cancelling = self.cancelling.checked_add(1).expect("at most two cancels");
            let _op = self.submit(Op::Cancel { target });
        }
    }

    /// The terminal counts, present only once the binary and every descendant settled.
    #[must_use]
    pub const fn counts(&self) -> Option<Counts> {
        self.counts
    }

    /// What the child wrote to stderr; it is outside observation, not service state.
    #[must_use]
    pub fn stderr(&self) -> &[u8] {
        self.capture.bytes()
    }

    /// Whether stderr has ended; captured bytes no longer wait on a pipe read.
    /// Descriptor closure may still be pending. An abandoned capture is ended too.
    #[must_use]
    pub const fn stderr_ended(&self) -> bool {
        self.stderr.is_none() && self.reading.is_none()
    }

    /// Whether supervised stderr exceeded its capture limit. The captured prefix
    /// remains bounded and subsequent bytes drain without retention. This flag
    /// stays set after settlement; the referee chooses the failure and tree ladder.
    #[must_use]
    pub const fn stderr_overflowed(&self) -> bool {
        self.capture.overflowed()
    }

    /// The ring's child-exit event, available before final descriptor closure.
    #[must_use]
    pub const fn exit_status(&self) -> Option<Exit> {
        self.status
    }

    fn submit(&mut self, kind: Op) -> Token {
        self.next = self.next.checked_add(1).expect("binary operation tokens do not wrap");
        let op = Token::new(self.next);
        self.submissions.push(Submit { op, kind });
        op
    }

    fn close(&mut self, fd: Fd) {
        self.closing = self.closing.checked_add(1).expect("a small number of descriptors");
        let _op = self.submit(Op::Close { fd });
    }

    // Tree settlement is supplied by the keeper; records and descriptor ownership
    // remain the observer's (skein/docs/design/examples.md, 6).
    fn finished(&mut self, counts: Result<Option<Counts>, String>) {
        self.counts = match counts {
            Ok(counts) => counts,
            Err(why) => {
                keep_finding(why);
                if let Some(tree) = &mut self.tree
                    && let Some(pidfd) = self.pidfd
                    && let Err(why) = tree.force_settle(pidfd, false)
                {
                    keep_finding(why);
                }
                None
            }
        };
        self.tree = None;
        let pidfd = self.pidfd.take().expect("a settled binary owns its leader descriptor");
        self.poll_at = None;
        self.close(pidfd);
    }

    fn observation_pending(&self) -> bool {
        self.waiting.is_some() || self.reading.is_some() || self.signalling || self.cancelling != 0 || self.closing != 0
    }

    fn settle_abandoned(&mut self) {
        if self.observation_pending() {
            return;
        }
        let finding = if let Some(tree) = &mut self.tree
            && let Some(pidfd) = self.pidfd
        {
            tree.abandon(pidfd, false)
        } else {
            Ok(())
        };
        self.tree = None;
        if let Some(pidfd) = self.pidfd.take() {
            self.close(pidfd);
        }
        if let Some(stderr) = self.stderr.take() {
            self.close(stderr);
        }
        if let Some(streams) = self.streams.take() {
            for fd in streams.descriptors() {
                self.close(fd);
            }
        }
        teardown_finding(finding);
    }

    fn completed(&mut self, complete: Complete) {
        if let Op::Wait { .. } = complete.kind {
            assert_eq!(self.waiting.take(), Some(complete.op), "the pending wait completed");
            if self.abandoning && complete.result == Err(Error::Cancelled) {
                return;
            }
            let Ok(Done::Exit(status)) = complete.result else {
                crate::fail(&format!("binary wait failed: {complete:?}"))
            };
            self.status = Some(status);
        } else if let Op::PipeRead { buf, .. } = complete.kind {
            assert_eq!(self.reading.take(), Some(complete.op), "the pending read completed");
            if self.abandoning {
                assert!(
                    matches!(complete.result, Ok(Done::Count(_)) | Err(Error::Cancelled)),
                    "abandoned stderr read failed: {:?}",
                    complete.result
                );
                return;
            }
            let Ok(Done::Count(count)) = complete.result else {
                crate::fail(&format!("binary stderr read failed: {:?}", complete.result))
            };
            if count == 0 {
                let fd = self.stderr.take().expect("stderr remains open through its read");
                self.close(fd);
            } else {
                let count = usize::try_from(count).expect("a read count fits memory");
                let bytes = buf.get(..count).expect("the kernel returned no more than requested");
                self.capture.push(bytes, self.expectation);
            }
        } else if let Op::Signal { .. } = complete.kind {
            self.signalling = false;
            if let Err(error) = complete.result {
                // Exit and a referee's signal may cross in the kernel.
                assert!(error == Error::NotFound || error == Error::Other(3), "binary signal failed: {error:?}");
            }
        } else if let Op::Cancel { .. } = complete.kind {
            self.cancelling = self.cancelling.checked_sub(1).expect("a submitted cancel completed");
            assert!(
                matches!(complete.result, Ok(Done::Nothing) | Err(Error::TooLate)),
                "binary cancel failed: {:?}",
                complete.result
            );
        } else if let Op::Close { .. } = complete.kind {
            self.closing = self.closing.checked_sub(1).expect("a submitted close completed");
        } else {
            unreachable!("the binary observer submits only wait, read, signal, cancel and close");
        }
    }
}

// Ordinary test code may unwind (programming-model.md, section 10.2).
// A failed scenario must not leave a shipped service running after its
// observer is discarded; a normally settled observer owns no descriptors.
impl Drop for Binary {
    fn drop(&mut self) {
        let retain_leader = self.waiting.is_some() || self.signalling;
        let finding = if let Some(tree) = &mut self.tree
            && let Some(pidfd) = self.pidfd
        {
            tree.abandon(pidfd, retain_leader)
        } else {
            Ok(())
        };
        // Drop cannot drain the driver's kernel. Leave descriptors with an
        // outstanding record open; explicit abandonment settles them first.
        let descriptors = self
            .descriptors()
            .into_iter()
            .filter(|fd| {
                !(Some(*fd) == self.pidfd && retain_leader || Some(*fd) == self.stderr && self.reading.is_some())
            })
            .collect::<Vec<_>>();
        let leader = if retain_leader { None } else { self.pidfd.take() };
        if !descriptors.is_empty() {
            skein_shell::keeper::abandon_binary(leader, &descriptors);
        }
        drop(self.tree.take());
        teardown_finding(finding);
    }
}

impl Host for Binary {
    fn iterate(&mut self, now: Time, _wall: Wall) {
        if self.abandoning {
            while let Some(complete) = self.completions.pop() {
                self.completed(complete);
            }
            self.settle_abandoned();
            return;
        }
        let poll_tree = self.poll_at.is_some_and(|at| at <= now);
        if poll_tree {
            if let Some(tree) = &mut self.tree {
                tree.refresh();
            }
            self.poll_at = Some(now.saturating_add(Duration::from_millis(10)));
        }
        while let Some(complete) = self.completions.pop() {
            self.completed(complete);
        }
        if self.expectation == Expectation::Supervise
            && (poll_tree || self.status.is_some() && self.tree_status.live_at_leader_exit.is_none())
            && let Some(tree) = &mut self.tree
        {
            self.tree_status.live_pids = tree.survey(self.pidfd.expect("a retained tree has its leader pidfd"));
            if self.status.is_some() && self.tree_status.live_at_leader_exit.is_none() {
                self.tree_status.live_at_leader_exit = Some(tree.leader_exited(&self.tree_status.live_pids));
            }
        }
        if let Some(signal) = self.tree_signal.take().or(if poll_tree { self.tree_sweep } else { None }) {
            if signal == Signal::Kill {
                self.tree_sweep = Some(Signal::Kill);
            }
            let tree = self.tree.as_mut().expect("a pending signal has a tree");
            let (delivered, forced) = tree.signal(self.pidfd.expect("a retained tree has its leader pidfd"), signal);
            self.tree_status.forced_cleanup |= forced;
            let history = match signal {
                Signal::Interrupt => &mut self.tree_status.interrupted_pids,
                Signal::Terminate => &mut self.tree_status.terminated_pids,
                Signal::Kill => &mut self.tree_status.killed_pids,
                Signal::Stop => &mut self.tree_status.stopped_pids,
                Signal::Continue => &mut self.tree_status.continued_pids,
            };
            history.extend(delivered);
            history.sort_unstable();
            history.dedup();
            self.tree_status.live_pids = tree.survey(self.pidfd.expect("a retained tree has its leader pidfd"));
        }
        if let Some(streams) = self.streams.take() {
            for fd in streams.descriptors() {
                self.close(fd);
            }
        }
        if !self.wait_started {
            self.wait_started = true;
            self.waiting =
                Some(self.submit(Op::Wait { pidfd: self.pidfd.expect("a child has its pidfd"), reap: false }));
        }
        if self.reading.is_none()
            && let Some(fd) = self.stderr
        {
            self.reading = Some(self.submit(Op::PipeRead { fd, buf: bytes::zeroed(4096) }));
        }
        if !self.signalling
            && let Some((signal, to)) = self.signal.take()
        {
            self.signalling = true;
            let _op = self.submit(Op::Signal {
                pidfd: self.pidfd.expect("a running child has its pidfd"),
                signal,
                to,
                reason: match signal {
                    Signal::Kill => skein_io::kernel::Reason::Asked,
                    Signal::Interrupt | Signal::Terminate | Signal::Stop | Signal::Continue => {
                        skein_io::kernel::Reason::Unknown
                    }
                },
            });
        }
        if self.status.is_some()
            && !self.signalling
            && let Some(pidfd) = self.pidfd
        {
            if self.expectation == Expectation::Supervise {
                let tree = self.tree.as_mut().expect("a retained leader has a tree");
                if !self.tree_status.live_pids.is_empty() || !tree.unpopulated() {
                    return;
                }
            }
            let counts = self.tree.as_mut().map(|tree| tree.finish(pidfd, self.expectation, true)).transpose();
            self.finished(counts);
        }
    }

    fn completions(&mut self) -> &mut Queue<Complete> {
        &mut self.completions
    }

    fn submissions(&mut self) -> &mut Queue<Submit> {
        &mut self.submissions
    }

    fn work_pending(&self, now: Time) -> bool {
        if self.abandoning {
            return !self.completions.is_empty()
                || !self.submissions.is_empty()
                || (!self.observation_pending()
                    && (self.pidfd.is_some() || self.stderr.is_some() || self.streams.is_some()));
        }
        self.poll_at.is_some_and(|at| at <= now)
            || !self.completions.is_empty()
            || !self.wait_started
            || self.streams.is_some()
            || (self.signal.is_some() && !self.signalling)
            || self.tree_signal.is_some()
            || (self.stderr.is_some() && self.reading.is_none())
            || (self.expectation != Expectation::Supervise
                && self.status.is_some()
                && self.pidfd.is_some()
                && !self.signalling)
    }

    fn next_mechanism_deadline(&self) -> Option<Time> {
        self.poll_at
    }

    fn next_policy_deadline(&self) -> Option<Time> {
        None
    }

    fn is_empty(&self) -> bool {
        self.pidfd.is_none()
            && self.stderr.is_none()
            && self.streams.is_none()
            && self.waiting.is_none()
            && self.reading.is_none()
            && self.cancelling == 0
            && self.closing == 0
            && !self.signalling
            && self.signal.is_none()
            && self.tree_signal.is_none()
            && self.completions.is_empty()
            && self.submissions.is_empty()
    }

    fn operations(&self) -> u32 {
        8
    }
}

#[cfg(test)]
mod tests {
    use super::{Binary, Counts, Expectation, Method, PeakScope, StderrCapture, TreeStatus, take_finding};
    use crate::Host;
    use skein_io::kernel::{Complete, Done, Exit, Fd, Op};
    use skein_lib::{Duration, Queue, Time, Wall};

    fn observer(expectation: Expectation) -> Binary {
        Binary {
            pidfd: Some(Fd::new(-1)),
            stderr: Some(Fd::new(-2)),
            streams: None,
            capture: StderrCapture::new(32),
            status: None,
            wait_started: false,
            waiting: None,
            reading: None,
            abandoning: false,
            cancelling: 0,
            signal: None,
            tree_signal: None,
            tree_sweep: None,
            tree: None,
            tree_status: Box::new(TreeStatus::new()),
            counts: None,
            expectation,
            poll_at: None,
            signalling: false,
            closing: 0,
            next: 0,
            completions: Queue::with_capacity(8),
            submissions: Queue::with_capacity(8),
        }
    }

    fn terminal_counts() -> Counts {
        Counts {
            method: Method::Walk,
            user: Duration::from_nanos(3),
            system: Duration::from_nanos(4),
            peak_rss_bytes: 5,
            peak_scope: PeakScope::LargestProcess { baseline_bytes: 0 },
        }
    }

    fn close_completions(binary: &mut Binary) {
        while let Some(record) = binary.submissions.pop() {
            assert!(matches!(record.kind, Op::Close { .. }), "only descriptor closures remain");
            binary.completed(Complete { op: record.op, kind: record.kind, result: Ok(Done::Nothing) });
        }
    }

    #[test]
    fn a_run_keeps_its_first_finding_and_discards_later_cleanup_findings() {
        let scope = super::FindingScope::enter();
        super::teardown_finding(Err("first".into()));
        super::teardown_finding(Err("second".into()));
        assert_eq!(take_finding().as_deref(), Some("first"));
        assert_eq!(take_finding(), None, "the loop reads its finding once");
        super::teardown_finding(Err("cleanup".into()));
        drop(scope);
        assert_eq!(take_finding(), None, "cleanup cannot fail a later run");
    }

    #[test]
    fn nested_runs_keep_their_own_findings_and_restore_the_outer_finding() {
        let outer = super::FindingScope::enter();
        super::teardown_finding(Err("outer".into()));
        let inner = super::FindingScope::enter();
        assert_eq!(take_finding(), None, "the inner run starts clean");
        super::teardown_finding(Err("inner".into()));
        assert_eq!(take_finding().as_deref(), Some("inner"));
        drop(inner);
        assert_eq!(take_finding().as_deref(), Some("outer"));
        drop(outer);
    }

    #[test]
    fn an_inner_runs_unreturned_finding_cannot_reach_the_outer_run() {
        let outer = super::FindingScope::enter();
        let inner = super::FindingScope::enter();
        super::teardown_finding(Err("late".into()));
        drop(inner);
        assert_eq!(take_finding(), None, "the inner cleanup cannot fail the outer run");
        drop(outer);
    }

    #[test]
    fn a_teardown_outside_every_run_returns_its_finding_at_once() {
        assert_eq!(super::defer_teardown_finding(Ok(())), Ok(()));
        assert_eq!(super::defer_teardown_finding(Err("outside every run".into())), Err("outside every run".into()));
        assert_eq!(take_finding(), None, "no run can receive the teardown finding");
    }

    #[test]
    fn supervised_observation_waits_for_stderr_eof_and_descriptor_closures() {
        for exit_first in [false, true] {
            let mut binary = observer(Expectation::Supervise);
            // Drive observation without a keeper: tree settlement is supplied below.
            // Before the wait returns, iterate only queues operations.
            binary.iterate(Time::ZERO, Wall::EPOCH);
            let wait = binary.submissions.pop().expect("leader wait");
            let read = binary.submissions.pop().expect("stderr read");
            assert!(matches!(wait.kind, Op::Wait { reap: false, .. }));
            assert!(matches!(read.kind, Op::PipeRead { .. }));
            assert_eq!(binary.counts(), None);
            assert!(!binary.stderr_ended(), "a pending read has not ended stderr");
            let mut exit = Some(Complete { op: wait.op, kind: wait.kind, result: Ok(Done::Exit(Exit::Code(0))) });
            let data = Complete {
                op: read.op,
                kind: Op::PipeRead { fd: Fd::new(-2), buf: Box::from(&b"diagnostic"[..]) },
                result: Ok(Done::Count(10)),
            };
            if exit_first {
                binary.completed(exit.take().expect("one leader exit"));
                binary.finished(Ok(Some(terminal_counts())));
                assert_eq!(binary.counts(), Some(terminal_counts()), "settlement publishes counts before closure");
                assert!(!binary.is_empty(), "the leader closure and stderr read remain pending");
                close_completions(&mut binary);
                assert_eq!(binary.counts(), Some(terminal_counts()), "a pending stderr read cannot hide settlement");
                assert!(!binary.stderr_ended(), "exit alone does not end stderr");
            }
            binary.completed(data);
            assert_eq!(binary.stderr(), b"diagnostic");
            assert!(!binary.stderr_ended(), "data alone does not end stderr");
            assert!(!binary.is_empty(), "captured bytes precede EOF");
            binary.iterate(Time::ZERO, Wall::EPOCH);
            let eof = binary.submissions.pop().expect("next stderr read");
            assert!(matches!(eof.kind, Op::PipeRead { .. }));
            binary.completed(Complete { op: eof.op, kind: eof.kind, result: Ok(Done::Count(0)) });
            assert!(binary.stderr_ended(), "EOF ends stderr before descriptor closure or leader exit");
            assert!(!binary.is_empty(), "the EOF closure still has to drain");
            close_completions(&mut binary);
            if !exit_first {
                assert_eq!(binary.counts(), None, "EOF alone cannot publish terminal counts before exit");
                binary.completed(exit.take().expect("one leader exit"));
                binary.finished(Ok(Some(terminal_counts())));
                assert_eq!(binary.counts(), Some(terminal_counts()), "settlement publishes counts before closure");
                assert!(!binary.is_empty(), "the leader descriptor still has to close");
                close_completions(&mut binary);
            }
            assert_eq!(binary.exit_status(), Some(Exit::Code(0)));
            assert_eq!(binary.stderr(), b"diagnostic");
            assert!(binary.stderr_ended(), "stderr stays ended after settlement");
            assert_eq!(binary.counts(), Some(terminal_counts()));
            assert!(binary.is_empty(), "terminal observation has drained every record and descriptor");
        }
    }

    #[test]
    fn an_expected_end_fails_naming_a_process_group_still_running() {
        for live in [false, true] {
            let mut binary = observer(Expectation::EndsWithBinary);
            binary.stderr = None;
            binary.iterate(Time::ZERO, Wall::EPOCH);
            let wait = binary.submissions.pop().expect("leader wait");
            binary.completed(Complete { op: wait.op, kind: wait.kind, result: Ok(Done::Exit(Exit::Code(0))) });
            let result =
                crate::tree::expected_group_end(binary.expectation, 42, live).map(|()| Some(terminal_counts()));
            binary.finished(result);
            assert_eq!(
                take_finding(),
                live.then(|| "binary exited while its process group 42 still had members".into())
            );
            assert_eq!(take_finding(), None, "the finding is taken once");
            close_completions(&mut binary);
            assert_eq!(binary.counts(), if live { None } else { Some(terminal_counts()) });
            assert!(binary.is_empty());
        }
        crate::tree::expected_group_end(Expectation::Measure, 42, true)
            .expect("measurement permits live group members before cleanup");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn an_expected_end_fails_naming_each_tree_process_still_running() {
        for live in [vec![], vec![43], vec![44, 43, 44]] {
            let mut binary = observer(Expectation::EndsWithBinary);
            binary.stderr = None;
            binary.iterate(Time::ZERO, Wall::EPOCH);
            let wait = binary.submissions.pop().expect("leader wait");
            binary.completed(Complete { op: wait.op, kind: wait.kind, result: Ok(Done::Exit(Exit::Code(0))) });
            let mut pids = live.clone();
            let result =
                crate::tree::expected_tree_end(binary.expectation, &mut pids).map(|()| Some(terminal_counts()));
            binary.finished(result);
            let expected = match live.len() {
                0 => None,
                1 => Some("binary exited while tree processes still ran: [43]".into()),
                _ => Some("binary exited while tree processes still ran: [43, 44]".into()),
            };
            assert_eq!(take_finding(), expected);
            assert_eq!(take_finding(), None, "the finding is taken once");
            close_completions(&mut binary);
            assert_eq!(binary.counts(), if live.is_empty() { Some(terminal_counts()) } else { None });
            assert!(binary.is_empty());
        }
        crate::tree::expected_tree_end(Expectation::Measure, &mut vec![43])
            .expect("measurement permits live descendants before cleanup");
    }

    #[test]
    fn supervised_capture_keeps_an_exact_prefix_and_overflow_stays_set() {
        let mut capture = StderrCapture::new(5);
        capture.push(b"ab", Expectation::Supervise);
        capture.push(b"cde", Expectation::Supervise);
        assert!(!capture.overflowed, "exactly the cap is not overflow");
        capture.push(b"fg", Expectation::Supervise);
        capture.push(b"later", Expectation::Supervise);
        capture.push(b"", Expectation::Supervise);
        assert_eq!(capture.bytes, b"abcde");
        assert_eq!(capture.bytes.capacity(), 5, "overflow never grows the capture allocation");
        assert!(capture.overflowed, "overflow remains visible after subsequent reads and EOF");
    }

    #[test]
    fn a_zero_capture_distinguishes_no_bytes_from_discarded_bytes() {
        let mut capture = StderrCapture::new(0);
        capture.push(b"", Expectation::Supervise);
        assert!(!capture.overflowed);
        capture.push(b"x", Expectation::Supervise);
        assert!(capture.overflowed);
        assert_eq!(capture.bytes.len(), 0);
        assert_eq!(capture.bytes.capacity(), 0);
    }

    #[test]
    fn measured_capture_keeps_its_scenario_finding() {
        for expectation in [Expectation::Measure, Expectation::EndsWithBinary] {
            let _scope = super::FindingScope::enter();
            StderrCapture::new(2).push(b"abc", expectation);
            let finding = take_finding().expect("overflow is kept for the run");
            assert!(finding.contains("binary stderr exceeds its scenario limit of 2 bytes"), "{finding}");
        }
    }
}
