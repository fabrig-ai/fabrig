//! The real loop (testing-strategy.md, 2.8): the same processes and referee
//! as a simulated world, in one thread and one loop, whose calls go to the
//! real kernel through one backend, on loopback, with deadlines on the real
//! clock (examples.md, section 6). It keeps token bindings, operation limits,
//! hosted factories, descriptor ownership and queued referee signals; it
//! never inspects service state. `World::host` selects a spawn's factory,
//! while `spawn_signalfd` and `spawn_signals` supply roots' signal sources.
//! `run` blocks only when every process and the control queue are idle,
//! and returns once exits, operations and descriptor closures settle. It
//! checks policy deadlines kept before each wait after the referee's last
//! word, before hosts can clear them (testing-strategy.md, 6). It does not
//! replay. Checked constructors meter each process separately; their
//! outcome verifies exact release on drop (testing-strategy.md, section 6).

use alloc::collections::{BTreeMap, BTreeSet, VecDeque};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write;
use core::ops::{Deref, DerefMut};

use crate::ring::{Ring, State};
use skein_heap::Span;
use skein_io::kernel::{Complete, Done, Error, Exit, Fd, Op, Reason, ServiceSignal, Signal, Spawn, Submit};
use skein_lib::{Duration, Queue, Time, Token};
use skein_shell::{Backend, Clock, Kernel, Now, Wait};

use crate::Host;
pub(crate) use crate::deadline::Sched;
use crate::deadline::{Deadline, Expired, Figures, sched_elapsed, starved_passes, thread_sched};
use crate::heap::Heap;
use crate::program::Startup;
pub use crate::referee::Controls;
use crate::referee::{Control, Referee};
use crate::{HostedProgram, Inherited, StartupAppends, StartupRoots};
use std::os::unix::ffi::OsStrExt;

/// A story's Linux bound, doubled on the slower macOS host
/// (skein/docs/design/testing/service-tiers.md, 1). No budget or product deadline scales.
#[must_use]
pub const fn host_bound(linux: Duration) -> Duration {
    host_bound_on(linux, cfg!(target_os = "macos"))
}

/// The pure host-bound reading, including saturation at the duration's maximum.
#[must_use]
pub const fn host_bound_on(linux: Duration, macos: bool) -> Duration {
    if macos { linux.saturating_mul(2) } else { linux }
}

// Hosted identities occupy the high word; kernel PIDs fit in a u32.
const HOSTED_SENDER_BASE: u64 = 1_u64 << 32;

fn hosted_sender(host: usize) -> skein_io::kernel::Sender {
    let identity = HOSTED_SENDER_BASE
        .checked_add(u64::from(u32::try_from(host).expect("host index fits u32")))
        .expect("two u32 words fit u64");
    skein_io::kernel::Sender::new(identity)
}

/// What a real run left.
#[derive(Debug)]
#[expect(clippy::partial_pub_fields, reason = "metered peaks are read only through the outcome accessor")]
pub struct Outcome<P> {
    /// The processes as the run left them, settled.
    pub procs: Vec<P>,
    pub killed: Vec<Killed>,
    /// Each surviving process's peak, in admission order, when memory was checked.
    peaks: Option<Vec<u64>>,
    /// Bytes each surviving process must release when dropped.
    pub held: Option<Vec<i64>>,
    pub iterations: u32,
    /// When the run began and settled, on the real clock.
    pub start: Time,
    pub end: Time,
}

impl<P> Outcome<P> {
    /// The most heap each process held at once, by its index in the world;
    /// `None` when memory was not checked.
    #[must_use]
    pub fn peaks(&self) -> Option<Vec<u64>> {
        self.peaks.clone()
    }
}

/// A checked real outcome, borrowed for assertions; its final drop verifies
/// exact per-process release (testing-strategy.md, section 6).
#[derive(Debug)]
pub struct CheckedOutcome<P>(Outcome<P>);

impl<P> Deref for CheckedOutcome<P> {
    type Target = Outcome<P>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<P> CheckedOutcome<P> {
    /// Drops each process and returns the first ownership finding.
    pub fn try_release(mut self) -> Result<(), String> {
        self.release()
    }

    fn release(&mut self) -> Result<(), String> {
        let Some(held) = self.0.held.take() else { return Ok(()) };
        assert_eq!(self.0.procs.len(), held.len(), "an ownership entry per surviving process");
        let mut finding = Ok(());
        for (at, (proc, held)) in self.0.procs.drain(..).zip(held).enumerate() {
            let span = Span::start();
            drop(proc);
            let freed = span.end().net.checked_neg().expect("a heap within an i64");
            if freed != held && finding.is_ok() {
                finding = Err(format!(
                    "assertion `left == right` failed: real process {at} must release exactly its own metered heap: a leak, or heap made or freed outside its calls\n  left: {freed}\n right: {held}"
                ));
            }
        }
        finding
    }
}

impl<P> Drop for CheckedOutcome<P> {
    fn drop(&mut self) {
        if std::thread::panicking() {
            return;
        }
        if let Err(why) = self.release() {
            crate::fail(&why);
        }
    }
}

/// A real world whose constructors and iterations are metered separately.
/// Its checked outcome verifies final release, while the existing unchecked
/// world permits callers to take surviving processes by value.
#[derive(Debug)]
pub struct CheckedWorld<P, R>(World<P, R>);

impl<P, R> Deref for CheckedWorld<P, R> {
    type Target = World<P, R>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<P, R> DerefMut for CheckedWorld<P, R> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl<P: Host, R: Referee<P>> CheckedWorld<P, R> {
    /// Forces the backend while retaining checked ownership on release.
    #[must_use]
    pub fn on(self, backend: Backend) -> Self {
        Self(self.0.on(backend))
    }

    /// Runs on one kernel and retains final ownership checking in the outcome.
    #[must_use]
    pub fn run(self, clock: &Clock, patience: Duration) -> CheckedOutcome<P> {
        self.try_run(clock, patience).unwrap_or_else(|why| crate::fail(&why))
    }

    /// Returns the run's first finding after forced cleanup.
    pub fn try_run(self, clock: &Clock, patience: Duration) -> Result<CheckedOutcome<P>, String> {
        self.0.try_run(clock, patience).map(CheckedOutcome)
    }
}

/// Runs unhosted processes on the shared real kernel; `World` also hosts spawns.
#[must_use]
pub fn run<P: Host, R: Referee<P>>(procs: Vec<P>, referee: R, clock: &Clock, patience: Duration) -> Outcome<P> {
    try_run(procs, referee, clock, patience).unwrap_or_else(|why| crate::fail(&why))
}

/// Runs unhosted processes, returning the first finding after forced cleanup.
pub fn try_run<P: Host, R: Referee<P>>(
    procs: Vec<P>,
    referee: R,
    clock: &Clock,
    patience: Duration,
) -> Result<Outcome<P>, String> {
    let mut world = World::new(referee);
    for proc in procs {
        world.spawn(|| proc);
    }
    world.try_run(clock, patience)
}

/// A killed hosted child, reported after its operations and descriptors settle
/// (skein/docs/design/testing/service-tiers.md, 1).
#[derive(Debug)]
#[expect(clippy::partial_pub_fields, reason = "metered peaks are read only through the outcome accessor")]
pub struct Killed {
    /// Its admission index.
    pub host: usize,
    pub exit: Exit,
    /// When the kill was submitted: the iteration's `now`, on the clock
    /// `Outcome::start` and `end` read.
    pub at: Time,
    /// Its program and its arguments' first word, as admitted (lossy UTF-8).
    pub program: String,
    pub argument: Option<String>,
    /// The host whose signal killed it, and that host's program as
    /// admitted; `None` for a root.
    pub requester: usize,
    pub requester_program: Option<String>,
    /// The signal's reason (skein/docs/design/runtime/io/processes.md, 5).
    pub reason: Reason,
    /// Its peak after exact metered release, when memory was checked.
    peak: Option<u64>,
}

impl Killed {
    /// The most heap the killed process held at once;
    /// `None` when memory was not checked.
    #[must_use]
    pub fn peak(&self) -> Option<u64> {
        self.peak
    }
}

impl core::fmt::Display for Killed {
    #[expect(
        clippy::use_debug,
        reason = "the kill record's Display names Exit with its Debug form (testing/service-tiers.md, 1)"
    )]
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "host {} ({}", self.host, self.program)?;
        if let Some(argument) = &self.argument {
            write!(f, " {argument}")?;
        }
        write!(
            f,
            ") killed at {} ns by host {} ({}): {}; exit {:?}",
            self.at.as_nanos(),
            self.requester,
            self.requester_program.as_deref().unwrap_or("a root"),
            reason_words(self.reason),
            self.exit,
        )
    }
}

fn reason_words(reason: Reason) -> &'static str {
    match reason {
        Reason::Unknown => "no reason given",
        Reason::Asked => "asked for",
        Reason::Closed => "closed while running",
        Reason::Grace => "forced after its grace",
        Reason::Deadline => "at its deadline",
        Reason::Cancelled => "cancelled",
    }
}

#[derive(Clone, Copy, Debug)]
enum SignalSource {
    Pipe(Fd),
    Real,
}

type Adopted<P> = fn(&mut P, &mut BTreeSet<Fd>);

/// A real world built by the scenario, with factories shared with simulated worlds.
#[derive(Debug)]
pub struct World<P, R> {
    procs: Vec<P>,
    referee: R,
    programs: Vec<HostedProgram<P>>,
    startup: Vec<Startup>,
    inherited: Vec<Vec<Fd>>,
    controls: Controls,
    signals: BTreeMap<usize, SignalSource>,
    signalfd: bool,
    heap: Option<Heap>,
    backend: Option<Backend>,
    helper: Option<Box<[u8]>>,
    adopted: Option<Adopted<P>>,
    allowed_native: BTreeSet<Box<[u8]>>,
}

impl<P: Host, R: Referee<P>> World<P, R> {
    /// Starts an empty real world with its observation referee.
    #[must_use]
    pub fn new(referee: R) -> Self {
        Self::new_controlled(|_| referee)
    }

    /// Constructs a referee with a handle for injecting signals into this world.
    #[must_use]
    pub fn new_controlled<F: FnOnce(Controls) -> R>(make_referee: F) -> Self {
        // The shared kernel's size is known only after roots are admitted.
        // Make its process-wide storage before even their constructors run.
        Kernel::warm();
        crate::end_to_end::warm_runtime();
        crate::tree::warm_runtime();
        let controls = Controls::new();
        let referee = make_referee(controls.clone());
        Self {
            procs: Vec::new(),
            referee,
            programs: Vec::new(),
            startup: Vec::new(),
            inherited: Vec::new(),
            controls,
            signals: BTreeMap::new(),
            signalfd: false,
            heap: None,
            backend: None,
            helper: None,
            adopted: None,
            allowed_native: BTreeSet::new(),
        }
    }

    /// Runs on `backend` rather than the host's (runtime/readiness.md, 1, and runtime/shell.md, 8).
    #[must_use]
    pub fn on(mut self, backend: Backend) -> Self {
        self.backend = Some(backend);
        self
    }

    /// Names the executable that dispatches the kernel's spawn helper.
    pub fn set_helper(&mut self, executable: Box<[u8]>) {
        self.helper = Some(executable);
    }

    /// Refuses a spawn with neither a hosted factory nor a named native program.
    /// `adopted` collects descriptors a shell opens outside the ring during a turn.
    pub fn require_hosted(&mut self, adopted: fn(&mut P, &mut BTreeSet<Fd>)) {
        self.adopted = Some(adopted);
    }

    /// Names a program a hosted-only world may launch on the kernel. A hosted factory takes precedence.
    pub fn allow_native(&mut self, program: &[u8]) {
        self.allowed_native.insert(program.into());
    }

    /// Starts a checked world under skein's counting allocator. Build every
    /// root inside its spawn closure; referee and backend storage is excluded.
    #[must_use]
    pub fn new_checked(referee: R) -> CheckedWorld<P, R> {
        Self::new_controlled_checked(|_| referee)
    }

    /// Starts a checked world with a scenario ceiling on each process's peak.
    /// Build every root inside its spawn closure (testing-strategy.md, 6).
    #[must_use]
    pub fn new_within(referee: R, ceiling: u64) -> CheckedWorld<P, R> {
        let mut world = Self::new(referee);
        world.heap = Some(Heap::new(Some(ceiling)));
        CheckedWorld(world)
    }

    /// Constructs a checked world with referee-controlled signal injection.
    #[must_use]
    pub fn new_controlled_checked<F: FnOnce(Controls) -> R>(make_referee: F) -> CheckedWorld<P, R> {
        let mut world = Self::new_controlled(make_referee);
        world.heap = Some(Heap::new(None));
        CheckedWorld(world)
    }

    /// Adds a service whose signal records arrive through its own real pipe.
    pub fn spawn_signals<F: FnOnce(Fd) -> P>(&mut self, make: F) -> usize {
        self.spawn_signals_with_fds(Vec::new(), make)
    }

    /// Adds a service with a signal pipe and the descriptors opened by its preparation.
    pub fn spawn_signals_with_fds<F: FnOnce(Fd) -> P>(&mut self, mut fds: Vec<Fd>, make: F) -> usize {
        let (reader, writer) = skein_shell::keeper::open_signal_pipe().expect("open the service signal pipe");
        fds.push(reader);
        let host = self.spawn_with_fds(fds, || make(reader));
        self.signals.insert(host, SignalSource::Pipe(writer));
        host
    }

    /// Adds the one service that owns this process's blocked termination signalfd.
    /// Construct and run the world on the same thread.
    pub fn spawn_signalfd<F: FnOnce(Fd) -> P>(&mut self, make: F) -> usize {
        assert!(!self.signalfd, "only one service reads the process signalfd");
        let reader = skein_shell::open_termination_signals().expect("block termination signals and open signalfd");
        let host = self.spawn_with_fds(vec![reader], || make(reader));
        self.signals.insert(host, SignalSource::Real);
        self.signalfd = true;
        host
    }

    /// Registers a program and its maximum simultaneous instances before execution.
    pub fn host(&mut self, program: HostedProgram<P>) {
        self.host_roots(program, crate::program::no_roots);
    }

    /// Registers independently opened startup directories selected from each
    /// spawn, shared with simulated scenarios (testing-strategy.md, section 2.8).
    pub fn host_roots(&mut self, program: HostedProgram<P>, roots: StartupRoots) {
        self.host_startup(program, roots, crate::program::no_appends);
    }

    /// Registers independently opened roots and append files for each launch.
    pub fn host_startup(&mut self, program: HostedProgram<P>, roots: StartupRoots, appends: StartupAppends) {
        assert!(program.instances > 0 && program.operations > 0, "a hosted program has room to run");
        assert!(!self.programs.iter().any(|entry| entry.program == program.program), "one factory per program");
        self.programs.push(program);
        self.startup.push(Startup { roots, appends });
    }

    /// Adds a root host; descriptors opened at startup may be declared with `spawn_with_fds`.
    pub fn spawn<F: FnOnce() -> P>(&mut self, make: F) -> usize {
        self.spawn_with_fds(Vec::new(), make)
    }

    /// Adds a root host with descriptors it inherits and owns until close or exit.
    pub fn spawn_with_fds<F: FnOnce() -> P>(&mut self, fds: Vec<Fd>, make: F) -> usize {
        let host = self.procs.len();
        let proc = match &mut self.heap {
            Some(heap) => heap.admit(make),
            None => make(),
        };
        self.procs.push(proc);
        self.inherited.push(fds);
        host
    }

    /// Opens one kernel with room for every root, hosted instance and teardown operation.
    #[must_use]
    pub fn run(self, clock: &Clock, patience: Duration) -> Outcome<P> {
        self.try_run(clock, patience).unwrap_or_else(|why| crate::fail(&why))
    }

    /// Admits a shipped binary and accounts for its owned tree during real waits.
    pub fn spawn_binary<F: FnOnce(crate::end_to_end::Binary) -> P>(
        &mut self,
        binary: crate::end_to_end::Binary,
        wrap: F,
    ) -> usize {
        if let Some(handle) = binary.leader_handle() {
            self.controls.owned.admit(handle, binary.keeper().and_then(crate::tree::Tree::cpu_pressure), None);
        }
        self.spawn_with_fds(binary.descriptors(), || wrap(binary))
    }

    /// Access to this world's signals and owned process accounting.
    #[must_use]
    pub fn controls(&self) -> Controls {
        self.controls.clone()
    }

    /// Runs until settled, returning the first finding after forced cleanup.
    pub fn try_run(mut self, clock: &Clock, patience: Duration) -> Result<Outcome<P>, String> {
        assert!(!self.procs.is_empty(), "a real loop runs at least one process");
        let limits: Vec<u32> = self.procs.iter().map(Host::operations).collect();
        let roots = limits.iter().try_fold(0_u32, |sum, limit| sum.checked_add(*limit)).expect("root operations fit");
        let hosted = self
            .programs
            .iter()
            .try_fold(0_u32, |sum, program| sum.checked_add(program.operations.checked_mul(program.instances)?))
            .expect("hosted operations fit");
        // One cancellation for every outstanding hosted operation, plus one
        // close, ensures a killed child can settle even at its admission limit.
        let operations = roots
            .checked_add(hosted.checked_mul(2).expect("cleanup operations fit"))
            .and_then(|sum| sum.checked_add(1))
            .expect("world operations fit");
        let ring = match self.backend {
            Some(backend) => Ring::new_on(operations, limits, backend).map_err(|error| {
                format!("forced backend {backend:?} is not usable here, so the real loop cannot run: {error}")
            })?,
            None => Ring::new(operations, limits).map_err(|error| {
                format!("the host's backend is not usable here, so the real loop cannot run: {error}")
            })?,
        };
        let Ring { mut kernel, state: ring } = ring;
        if let Some(helper) = self.helper.take() {
            kernel.set_helper(helper);
        }
        let ids: Vec<usize> = (0..self.procs.len()).collect();
        let living_hosts = ids.iter().copied().collect();
        let positions = ids.iter().copied().map(Some).collect();
        let root_signals = self.signals.keys().copied().collect();
        let instances = vec![0; self.programs.len()];
        let processes = self
            .inherited
            .iter()
            .map(|fds| Process {
                fds: fds.iter().copied().collect(),
                exit: None,
                cleanup: 0,
                queued_cleanup: 0,
                cleaned: false,
                pending_recent: 0,
            })
            .collect();
        Running {
            world: self,
            ring,
            ids,
            positions,
            living_hosts,
            root_signals,
            instances,
            settling_children: BTreeSet::new(),
            unsettled_children: 0,
            submits: Queue::with_capacity(operations),
            processes,
            children: BTreeMap::new(),
            placeholders: BTreeMap::new(),
            unhosted: None,
            waiting_children: BTreeMap::new(),
            reap_after_sample: BTreeSet::new(),
            spawn_started: BTreeMap::new(),
            native_children: BTreeSet::new(),
            housekeeping: BTreeMap::new(),
            cleanup: VecDeque::new(),
            killed: Vec::new(),
            dying: BTreeMap::new(),
            iterations: 0,
        }
        .run(&mut kernel, clock, patience)
    }
}

struct Process {
    fds: BTreeSet<Fd>,
    exit: Option<Exit>,
    cleanup: u32,
    queued_cleanup: u32,
    cleaned: bool,
    // One bit per completed pass, newest low: a fixed eight-pass window.
    pending_recent: u8,
}

impl Process {
    fn submitted(&mut self, operation: &Op) {
        // Close releases ownership at submission. Its completion may arrive
        // after another operation returned a newly reused descriptor number.
        if let Op::Close { fd } = operation {
            self.fds.remove(fd);
        }
    }

    fn completed(&mut self, complete: &Complete) {
        match &complete.result {
            Ok(Done::Fd(fd) | Done::Accepted { fd, .. } | Done::Spawned { pidfd: fd, .. }) => {
                self.fds.insert(*fd);
            }
            Ok(
                Done::Nothing
                | Done::Count(_)
                | Done::Bound(_)
                | Done::Stat(_)
                | Done::Exit(_)
                | Done::ChildUsage(_)
                | Done::Usage(_)
                | Done::Signalled(_)
                | Done::Window(_),
            )
            | Err(_) => {}
        }
        if let Op::Spawn { spawn } = &complete.kind {
            for pipe in &spawn.pipes {
                if let Some(fd) = pipe.parent {
                    self.fds.insert(fd);
                }
            }
        }
    }
}

struct Child {
    host: usize,
    program: usize,
    argument: Option<String>,
    signal_writer: Fd,
    exit: Option<Exit>,
    waiters: Vec<Submit>,
    placeholder_open: bool,
}

impl Child {
    fn admitted(host: usize, program: usize, args: &[Box<[u8]>], signal_writer: Fd) -> Self {
        Self {
            host,
            program,
            argument: args.first().map(|arg| String::from_utf8_lossy(arg).into_owned()),
            signal_writer,
            exit: None,
            waiters: Vec::new(),
            placeholder_open: true,
        }
    }
}

struct Running<P, R> {
    world: World<P, R>,
    ring: State,
    ids: Vec<usize>,
    // Stable host identities name the ledger; positions follow surviving hosts.
    positions: Vec<Option<usize>>,
    // Roots keep running; killed children stay here until their buffers return.
    living_hosts: BTreeSet<usize>,
    root_signals: Vec<usize>,
    instances: Vec<usize>,
    // Only children with a process exit need settlement checks.
    settling_children: BTreeSet<usize>,
    unsettled_children: usize,
    submits: Queue<Submit>,
    processes: Vec<Process>,
    children: BTreeMap<usize, Child>,
    placeholders: BTreeMap<Fd, usize>,
    unhosted: Option<String>,
    waiting_children: BTreeMap<Token, usize>,
    reap_after_sample: BTreeSet<Token>,
    spawn_started: BTreeMap<Token, Time>,
    // Hosted-only cleanup tracks real handles independently of scheduler sampling.
    native_children: BTreeSet<Fd>,
    housekeeping: BTreeMap<Token, usize>,
    cleanup: VecDeque<(usize, Op)>,
    killed: Vec<Killed>,
    // Submission time, requester and reason stay with the host until release.
    dying: BTreeMap<usize, (Time, usize, Reason)>,
    iterations: u32,
}

impl Controls {
    /// This loop thread's runnable wait since the real-world run began, using
    /// the same scheduler origin and measurement as its patience verdict.
    /// Returns `None` before a real run or without usable scheduler accounting.
    #[must_use]
    pub fn runnable_wait(&self) -> Option<Duration> {
        self.runnable_wait_at(thread_sched())
    }

    fn runnable_wait_at(&self, end: Option<Sched>) -> Option<Duration> {
        let elapsed = sched_elapsed(self.sched_start.get(), end)?;
        elapsed.waited.map(Duration::from_nanos)
    }
}

#[derive(Clone, Copy)]
enum CpuSource {
    Schedstat,
    ThreadClock,
}

impl CpuSource {
    const fn host() -> Self {
        if cfg!(target_os = "linux") { Self::Schedstat } else { Self::ThreadClock }
    }
}

fn deadline_diagnostic(
    patience: Duration,
    iterations: u32,
    source: CpuSource,
    cpu: Option<Duration>,
    waited: Option<Duration>,
) -> String {
    let nanos = |value: Option<Duration>| match value {
        Some(value) => format!("{} ns", value.as_nanos()),
        None => String::from("UNAVAILABLE (ns)"),
    };
    let accounting = match source {
        CpuSource::Schedstat => format!(
            "thread CPU elapsed (schedstat): {}; thread runnable wait elapsed (schedstat): {}",
            nanos(cpu),
            nanos(waited),
        ),
        CpuSource::ThreadClock => format!(
            "thread CPU elapsed (thread clock): {}; thread runnable wait elapsed: UNAVAILABLE on macOS",
            nanos(cpu),
        ),
    };
    format!(
        "the real loop settles within {} ms; iterations (including failing iteration): {iterations}; {accounting}",
        patience.as_nanos().div_euclid(1_000_000),
    )
}

fn referee_diagnostic(elapsed: Duration, why: &str, figures: Option<&Figures>) -> String {
    let mut text =
        format!("at {} ms, the referee failed the real loop:\n{why}", elapsed.as_nanos().div_euclid(1_000_000));
    if let Some(figures) = figures {
        write!(&mut text, "\n{figures}").expect("String formatting");
    }
    text
}

fn deadline_status(deadline: Option<Time>, now: Time) -> String {
    match deadline {
        Some(at) if at <= now => {
            format!("Some({} ns) (due {} ns ago)", at.as_nanos(), now.saturating_since(at).as_nanos())
        }
        Some(at) => format!("Some({} ns) (in {} ns)", at.as_nanos(), at.saturating_since(now).as_nanos()),
        None => String::from("None"),
    }
}

impl<P: Host, R: Referee<P>> Running<P, R> {
    fn deadline_diagnostic(&self, figures: &Figures, iterations: u32, now: Time, last_word: Option<Time>) -> String {
        let mut text = deadline_diagnostic(
            figures.patience,
            iterations,
            CpuSource::host(),
            figures.thread_cpu,
            figures.thread_waited,
        );
        writeln!(&mut text, "\n{figures}").expect("String formatting");
        writeln!(&mut text, "\nnow: {} ns", now.as_nanos()).expect("String formatting");
        let word = match last_word {
            Some(at) => format!("Some({} ns)", at.as_nanos()),
            None => String::from("None"),
        };
        writeln!(
            &mut text,
            "referee: passed={}; last_word={word}; next_deadline={}",
            self.world.referee.passed(),
            deadline_status(self.world.referee.next_deadline(), now),
        )
        .expect("String formatting");
        for host in &self.living_hosts {
            let proc = self.proc(*host);
            let recent = self.processes.get(*host).expect("a process per host").pending_recent.count_ones();
            writeln!(
                &mut text,
                "host {host}: work_pending={}; next_deadline={}; next_policy_deadline={}; is_empty={}; ring_count={}; work_pending_last_8={recent}/8",
                proc.work_pending(now),
                deadline_status(proc.next_deadline(), now),
                deadline_status(proc.next_policy_deadline(), now),
                proc.is_empty(),
                self.ring.counts.get(*host).expect("a ring count per host"),
            ).expect("String formatting");
        }
        text
    }

    fn work_pending(&mut self, now: Time) -> bool {
        // Sample every living host, including those after the first pending one.
        let mut any = false;
        for host in &self.living_hosts {
            let pending = self.proc(*host).work_pending(now);
            let recent = &mut self.processes.get_mut(*host).expect("a process per host").pending_recent;
            *recent = recent.wrapping_shl(1) | u8::from(pending);
            any |= pending;
        }
        any
    }

    fn deadline_reached(
        self,
        kernel: &mut Kernel,
        deadline: &Deadline,
        iterations: u32,
        now: Time,
        last_word: Option<Time>,
    ) -> String {
        let expired = deadline.expired();
        let figures = match &expired {
            Expired::Starved(starved) => starved.figures(),
            Expired::Failed(figures) => figures,
        };
        let diagnostic = self.deadline_diagnostic(figures, iterations, now, last_word);
        self.forced_cleanup(kernel);
        match expired {
            Expired::Starved(starved) if starved_passes() => {
                starved.pass();
            }
            Expired::Starved(_) | Expired::Failed(_) => diagnostic,
        }
    }

    fn referee_deadline_reached(self, kernel: &mut Kernel, deadline: &Deadline, now: Time, why: &str) -> String {
        let Some(until) = self.referee_deadline(now) else {
            let diagnostic = referee_diagnostic(now.saturating_since(deadline.start()), why, None);
            self.forced_cleanup(kernel);
            return diagnostic;
        };
        let expired = deadline.expired_at("the referee's expectation", until);
        let figures = match &expired {
            Expired::Starved(starved) => starved.figures(),
            Expired::Failed(figures) => figures,
        };
        let diagnostic = referee_diagnostic(now.saturating_since(deadline.start()), why, Some(figures));
        self.forced_cleanup(kernel);
        match expired {
            Expired::Starved(starved) if starved_passes() => {
                starved.pass();
            }
            Expired::Starved(_) | Expired::Failed(_) => diagnostic,
        }
    }

    fn referee_deadline(&self, now: Time) -> Option<Time> {
        match self.world.referee.next_deadline() {
            Some(until) if until <= now => Some(until),
            Some(_) | None => None,
        }
    }

    fn settled(&self, in_flight: u32) -> bool {
        self.living_hosts.iter().all(|host| self.proc(*host).is_empty())
            && in_flight == 0
            && !self.ring.has_ready()
            && self.cleanup.is_empty()
            && self.unsettled_children == 0
            && self.placeholders.is_empty()
            && self.world.referee.passed()
    }

    fn begin_iteration(&mut self, now: Time, until: Time) -> bool {
        self.iterations = self.iterations.checked_add(1).expect("fewer than 2^32 iterations");
        now >= until
    }

    fn run(mut self, kernel: &mut Kernel, clock: &Clock, patience: Duration) -> Result<Outcome<P>, String> {
        let _findings = crate::end_to_end::FindingScope::enter();
        let deadline = self.world.controls.arm_deadline("the real loop", patience);
        let start = deadline.start();
        self.world.controls.sched_start.set(deadline.thread_start());
        if let Some(heap) = &self.world.heap
            && let Err(why) = heap.findings.check()
        {
            self.forced_cleanup(kernel);
            return Err(why);
        }
        let mut last_word = None;
        let mut policy_wake: Vec<(usize, Time)> = Vec::new();
        loop {
            let Now { now, wall } = clock.now();
            if let Some(why) = check_policy_wake(&mut policy_wake, now) {
                self.forced_cleanup(kernel);
                return Err(why);
            }
            let due = self.begin_iteration(now, deadline.until());
            if due && patience == Duration::ZERO {
                let iterations = self.iterations;
                return Err(self.deadline_reached(kernel, &deadline, iterations, now, last_word));
            }
            self.reap(kernel);
            self.world.controls.owned.sample_due(now);
            self.world.referee.act(now, &mut self.world.procs);
            self.signals();
            match self.drive(now, wall) {
                Ok(Some(starved)) => {
                    self.forced_cleanup(kernel);
                    starved.pass();
                }
                Ok(None) => {}
                Err(why) => {
                    self.forced_cleanup(kernel);
                    return Err(why);
                }
            }
            if last_word.is_none() && self.world.referee.passed() {
                last_word = Some(self.world.referee.last_word().at(now));
            }
            self.settle_children();
            if let Some(heap) = &self.world.heap
                && let Err(why) = heap.findings.check()
            {
                self.forced_cleanup(kernel);
                return Err(why);
            }
            self.settle_root_signals();
            self.submit_cleanup(kernel.room());
            self.ring.enter(kernel, Wait::No);
            let ready =
                self.work_pending(now) || self.ring.has_ready() || !self.world.controls.pending.borrow().is_empty();
            if !ready && self.settled(kernel.in_flight()) {
                if let Some(finding) = self.descriptor_finding() {
                    self.forced_cleanup(kernel);
                    return Err(finding);
                }
                return Ok(Outcome {
                    peaks: self.world.heap.as_ref().map(Heap::report),
                    held: self.world.heap.as_ref().map(Heap::held),
                    procs: self.world.procs,
                    killed: self.killed,
                    iterations: self.iterations,
                    start,
                    end: now,
                });
            }
            if due {
                let iterations = self.iterations;
                return Err(self.deadline_reached(kernel, &deadline, iterations, now, last_word));
            }
            if ready {
                continue;
            }
            if let Some(why) = self.world.referee.overdue(now) {
                return Err(self.referee_deadline_reached(kernel, &deadline, now, &why));
            }
            let until = self.wait_until(deadline.until());
            self.policy_wake(last_word, &mut policy_wake);
            self.ring.enter(kernel, Wait::Until(until));
        }
    }

    // Supplied completions have been reaped; this pass only drives host state.
    fn drive(&mut self, now: Time, wall: skein_lib::Wall) -> Result<Option<crate::Starved>, String> {
        let mut at = 0;
        let mut observed = false;
        while at < self.world.procs.len() {
            let host = *self.ids.get(at).expect("an id per host");
            let mut ran = self.processes.get(host).expect("a process per host").exit.is_none();
            if ran {
                let proc = self.world.procs.get_mut(at).expect("a process per host");
                let mut turn = || {
                    self.ring.deliver(host, proc.completions());
                    proc.iterate(now, wall);
                    proc.drain();
                };
                match &mut self.world.heap {
                    Some(heap) => heap.around(at, turn),
                    None => turn(),
                }
                if let Some(adopted) = self.world.adopted {
                    adopted(proc, &mut self.processes.get_mut(host).expect("a process per host").fds);
                }
                if let Some(heap) = &self.world.heap {
                    heap.findings.check()?;
                }
                while let Some(record) = proc.submissions().pop() {
                    self.submits.push(record);
                }
                while let Some(record) = self.submits.pop() {
                    let record = self.ring.register(host, record);
                    self.submit(record, now);
                }
                if let Some(finding) = self.unhosted.take() {
                    return Err(finding);
                }
                self.check_exit(at, host);
            }
            if self.dying.contains_key(&host) {
                self.discard(at, host);
                ran = true;
            }
            if self.ids.get(at) == Some(&host) {
                at = at.checked_add(1).expect("bounded host count");
            }
            if let Some(heap) = &self.world.heap {
                heap.findings.check()?;
            }
            if let Some(why) = crate::end_to_end::take_finding() {
                return Err(why);
            }
            if ran {
                self.world.referee.watch(now, &self.world.procs)?;
                observed = true;
            }
        }
        if !observed {
            // Even a pass with only retained exits observes what act did.
            self.world.referee.watch(now, &self.world.procs)?;
        }
        Ok(self.world.referee.starved())
    }

    fn descriptor_finding(&self) -> Option<String> {
        let mut finding = String::new();
        for (host, process) in self.processes.iter().enumerate() {
            if !process.fds.is_empty() {
                write!(finding, "settled host {host} left open descriptors:").expect("string writer");
                for fd in &process.fds {
                    write!(finding, " {}", fd.raw()).expect("string writer");
                }
                finding.push('\n');
            }
        }
        assert!(self.world.adopted.is_some() || finding.is_empty(), "{finding}");
        (!finding.is_empty()).then_some(finding)
    }

    fn forced_cleanup(mut self, kernel: &mut Kernel) {
        // End owned trees before reporting a verdict, including when the verdict
        // aborts. Observers retain descriptors still named by pending records.
        let hosted_only = self.world.adopted.is_some();
        let mut children =
            if hosted_only { core::mem::take(&mut self.native_children) } else { self.world.controls.owned.spawned() };
        let mut descriptors = children.clone();
        if hosted_only {
            descriptors.extend(self.world.signals.iter().filter_map(|(host, source)| {
                let process = self.processes.get(*host).expect("a signal has an owner");
                match source {
                    SignalSource::Pipe(writer) if !process.cleaned => Some(*writer),
                    SignalSource::Pipe(_) | SignalSource::Real => None,
                }
            }));
        }
        drop(self.world);
        let mut abandoned = Vec::new();
        if !hosted_only {
            for ready in &mut self.ring.ready {
                abandoned.extend(ready.drain(..));
            }
        }
        let mut targets: VecDeque<Token> = self
            .ring
            .bindings
            .keys()
            .filter(|token| !self.waiting_children.contains_key(token))
            .chain(self.housekeeping.keys())
            .copied()
            .collect();
        self.ring.enter(kernel, Wait::No);
        loop {
            kernel.reap(&mut self.ring.arrived);
            while let Some(complete) = self.ring.arrived.pop() {
                if !hosted_only {
                    abandoned.push(complete);
                } else if let Some(binding) = self.ring.bindings.get(&complete.op) {
                    // Returns already in `ready` recorded ownership when reaped.
                    self.processes.get_mut(binding.host).expect("a completion has an owner").completed(&complete);
                    children.extend(native_pidfd(&complete));
                }
            }
            if kernel.in_flight() == 0 {
                break;
            }
            if kernel.room() > 0
                && let Some(target) = targets.pop_front()
            {
                let op = self.ring.fresh();
                self.ring.queue(Submit { op, kind: Op::Cancel { target } });
                self.ring.enter(kernel, Wait::No);
            } else {
                self.ring.enter(kernel, Wait::Forever);
            }
        }
        // No kernel record can still use an observer's retained leader or
        // stderr descriptor. Reap the leader as well as its tree, and release
        // those descriptors before a later test can start.
        if hosted_only {
            collect_owned(&self.processes, &self.cleanup, &mut descriptors);
        } else {
            for complete in abandoned {
                if let Op::Wait { pidfd, .. } | Op::ReapWithUsage { pidfd } | Op::Signal { pidfd, .. } = &complete.kind
                    && !self.placeholders.contains_key(pidfd)
                {
                    children.insert(*pidfd);
                    descriptors.insert(*pidfd);
                }
                if let Op::PipeRead { fd, .. } = &complete.kind {
                    descriptors.insert(*fd);
                }
                if let Ok(Done::Spawned { pidfd, .. }) = &complete.result
                    && !self.placeholders.contains_key(pidfd)
                {
                    children.insert(*pidfd);
                    descriptors.insert(*pidfd);
                    if let Op::Spawn { spawn } = &complete.kind {
                        descriptors.extend(spawn.pipes.iter().filter_map(|pipe| pipe.parent));
                    }
                }
            }
        }
        for child in children {
            skein_shell::keeper::abandon_binary(Some(child), &[]);
        }
        for descriptor in descriptors {
            skein_shell::keeper::close_keeper_fd(descriptor);
        }
    }

    fn check_exit(&mut self, at: usize, host: usize) {
        // Killed hosts remain admitted until their records return.
        if self.ids.get(at) == Some(&host) {
            let proc = self.world.procs.get(at).expect("a process per host");
            if self.children.contains_key(&host)
                && let Some(exit) = proc.exit()
            {
                assert!(proc.is_empty(), "normal hosted exit releases every entity");
                self.processes.get_mut(host).expect("a process per host").exit = Some(exit);
                self.living_hosts.remove(&host);
                self.settling_children.insert(host);
            }
        }
    }

    fn wait_until(&self, patience: Time) -> Time {
        self.living_hosts
            .iter()
            .map(|host| self.proc(*host).next_deadline())
            .chain([self.world.referee.next_deadline(), self.world.controls.owned.next_sample()])
            .flatten()
            .fold(patience, Time::min)
    }

    fn proc(&self, host: usize) -> &P {
        let at = self.positions.get(host).expect("a position per host").expect("a living host remains admitted");
        self.world.procs.get(at).expect("a process per position")
    }

    fn policy_wake(&self, last_word: Option<Time>, deadlines: &mut Vec<(usize, Time)>) {
        if let Some(last_word) = last_word {
            for host in &self.living_hosts {
                let proc = self.proc(*host);
                if !proc.is_empty()
                    && let Some(deadline) = proc.next_policy_deadline()
                    && deadline > last_word
                {
                    deadlines.push((*host, deadline));
                }
            }
        }
    }

    fn signals(&mut self) {
        loop {
            let Some(control) = self.world.controls.pending.borrow_mut().pop() else { break };
            let (host, signal) = match control {
                Control::Signal { host, signal } => (host, signal),
                Control::Cut { .. } | Control::KillUnit { .. } => crate::fail("referee cuts need a simulated world"),
            };
            assert!(
                self.processes.get(host).expect("a signal names an admitted host").exit.is_none(),
                "a signal names a running service"
            );
            match self.world.signals.get(&host).expect("a service declares its signal source") {
                SignalSource::Pipe(writer) => {
                    skein_shell::keeper::write_service_signal(*writer, signal).expect("deliver the referee signal");
                }
                SignalSource::Real => {
                    skein_shell::keeper::signal_current_thread(signal).expect("deliver the real termination signal");
                }
            }
        }
    }

    fn settle_root_signals(&mut self) {
        let mut at = 0;
        while let Some(host) = self.root_signals.get(at).copied() {
            if self.proc(host).is_empty() && self.ring.count(host) == 0 {
                if let Some(SignalSource::Pipe(writer)) = self.world.signals.remove(&host) {
                    self.queue_cleanup(host, Op::Close { fd: writer });
                }
                self.root_signals.remove(at);
            } else {
                at = at.checked_add(1).expect("bounded root count");
            }
        }
    }

    fn reap(&mut self, kernel: &mut Kernel) {
        kernel.reap(&mut self.ring.arrived);
        self.accept_reaped();
    }

    fn accept_reaped(&mut self) {
        while let Some(mut complete) = self.ring.arrived.pop() {
            let owned = &self.world.controls.owned;
            if matches!(complete.kind, Op::Spawn { .. }) {
                let launched = self.spawn_started.remove(&complete.op);
                if let Some(pidfd) = native_pidfd(&complete) {
                    if let Some(launched) = launched {
                        owned.admit(pidfd, None, Some(launched));
                    }
                    if self.world.adopted.is_some() {
                        self.native_children.insert(pidfd);
                    }
                }
            }
            if let Op::Wait { pidfd, reap } = &mut complete.kind {
                if owned.watches(*pidfd) && matches!(complete.result, Ok(Done::Exit(_))) {
                    owned.sample();
                }
                if self.reap_after_sample.remove(&complete.op) {
                    *reap = true;
                    if matches!(complete.result, Ok(Done::Exit(_))) {
                        complete.result = skein_shell::keeper::poll_child(*pidfd, true)
                            .and_then(|exit| exit.map(Done::Exit).ok_or(Error::NotFound));
                    }
                }
            }
            if let Some(host) = self.housekeeping.remove(&complete.op) {
                let process = self.processes.get_mut(host).expect("cleanup names a process");
                process.cleanup = process.cleanup.checked_sub(1).expect("cleanup was in flight");
            } else {
                self.answer(complete);
            }
        }
    }

    fn answer(&mut self, complete: Complete) {
        let (host, complete) = self.ring.complete(complete);
        let process = self.processes.get_mut(host).expect("a process per host");
        process.completed(&complete);
        self.ring.returned(host, complete);
    }

    fn synthetic(&mut self, record: Submit, result: Result<Done, Error>) {
        self.answer(Complete { op: record.op, kind: record.kind, result });
    }

    #[expect(clippy::too_many_lines, reason = "classify kernel records at the hosted and native process boundaries")]
    fn submit(&mut self, mut record: Submit, now: Time) {
        assert!(record.kind.is_valid(), "only valid records cross the kernel boundary");
        let host = self.ring.bindings.get(&record.op).expect("a registered operation").host;
        self.processes.get_mut(host).expect("an operation owner").submitted(&record.kind);
        match &mut record.kind {
            Op::Spawn { spawn } => {
                if let Some(result) = self.try_hosted_spawn(host, spawn) {
                    self.synthetic(record, result);
                    return;
                }
                if cfg!(target_os = "linux") {
                    self.spawn_started.insert(record.op, Clock::new().now().now);
                }
            }
            Op::Wait { pidfd, .. } | Op::ReapWithUsage { pidfd } | Op::Signal { pidfd, .. }
                if self.world.adopted.is_some()
                    && !self.processes.get(host).expect("an operation owner").fds.contains(pidfd) =>
            {
                self.synthetic(record, Err(Error::Other(9)));
                return;
            }
            Op::Wait { pidfd, reap } => {
                if let Some(child) = self.placeholders.get(pidfd).and_then(|child| self.children.get_mut(child)) {
                    match child.exit {
                        Some(exit) => self.synthetic(record, Ok(Done::Exit(exit))),
                        None => {
                            self.waiting_children.insert(record.op, child.host);
                            child.waiters.push(record);
                        }
                    }
                    return;
                }
                if *reap && self.world.controls.owned.watches(*pidfd) {
                    // Observe the zombie before Linux removes its schedstat.
                    self.reap_after_sample.insert(record.op);
                    *reap = false;
                }
            }
            Op::Signal { pidfd, signal, reason, .. } => {
                if let Some(child) = self.placeholders.get(pidfd).and_then(|child| self.children.get(child)) {
                    let child_host = child.host;
                    let writer = child.signal_writer;
                    let result = if child.exit.is_some()
                        || self.processes.get(child_host).expect("child process").exit.is_some()
                    {
                        Err(Error::Other(3))
                    } else {
                        match signal {
                            Signal::Interrupt => {
                                skein_shell::keeper::write_service_signal(writer, ServiceSignal::Interrupt)
                                    .map(|()| Done::Nothing)
                            }
                            Signal::Terminate => {
                                skein_shell::keeper::write_service_signal(writer, ServiceSignal::Terminate)
                                    .map(|()| Done::Nothing)
                            }
                            Signal::Stop | Signal::Continue => Err(Error::InvalidArgument),
                            Signal::Kill => {
                                self.kill(child_host, host, *reason, now);
                                Ok(Done::Nothing)
                            }
                        }
                    };
                    self.synthetic(record, result);
                    return;
                }
            }
            Op::Close { fd } => {
                self.native_children.remove(fd);
                self.world.controls.owned.forget(*fd);
                if let Some(host) = self.placeholders.remove(fd) {
                    let child = self.children.get_mut(&host).expect("registered placeholder");
                    assert!(child.placeholder_open, "a placeholder closes once");
                    child.placeholder_open = false;
                    // A placeholder is a real descriptor, released by a real ring close.
                }
            }
            Op::Cancel { target } => {
                if let Some(waiter) = self.take_waiter(*target) {
                    self.synthetic(waiter, Err(Error::Cancelled));
                    self.synthetic(record, Ok(Done::Nothing));
                    return;
                }
            }
            Op::Socket { .. }
            | Op::Bind { .. }
            | Op::Listen { .. }
            | Op::Accept { .. }
            | Op::Connect { .. }
            | Op::Recv { .. }
            | Op::Send { .. }
            | Op::Shutdown { .. }
            | Op::Open { .. }
            | Op::Read { .. }
            | Op::Write { .. }
            | Op::Append { .. }
            | Op::Truncate { .. }
            | Op::Sync { .. }
            | Op::Lock { .. }
            | Op::Stat { .. }
            | Op::HardLink { .. }
            | Op::ReadLink { .. }
            | Op::Rename { .. }
            | Op::Remove { .. }
            | Op::MakeDirectory { .. }
            | Op::List { .. }
            | Op::Usage
            | Op::ReapWithUsage { .. }
            | Op::Window { .. }
            | Op::ReadSignal { .. }
            | Op::PipeRead { .. }
            | Op::PipeWrite { .. } => {}
        }
        self.ring.submits.push(record);
    }

    fn try_hosted_spawn(&mut self, host: usize, spawn: &mut Spawn) -> Option<Result<Done, Error>> {
        if let Some(program) = self.world.programs.iter().position(|entry| entry.program == spawn.program) {
            return Some(self.spawn(host, program, spawn));
        }
        self.world.adopted?;
        if self.world.allowed_native.contains(&spawn.program) {
            return None;
        }
        self.unhosted.get_or_insert_with(|| {
            format!("host {host} tried to spawn unregistered program {}", String::from_utf8_lossy(&spawn.program))
        });
        Some(Err(Error::NotFound))
    }

    fn spawn(&mut self, parent: usize, program: usize, spawn: &mut Spawn) -> Result<Done, Error> {
        let entry = self.world.programs.get(program).expect("a registered program");
        let active = *self.instances.get(program).expect("a count per program");
        assert!(
            active < usize::try_from(entry.instances).expect("instances fit"),
            "hosted instances fit their provision"
        );
        let make = entry.make;
        let operations = entry.operations;
        let startup = self.world.startup.get(program).expect("startup selector per program");
        let declarations = (startup.roots)(spawn);
        let append_declarations = (startup.appends)(spawn);
        crate::program::check_appends(&append_declarations);
        crate::program::check_roots(&declarations);
        let mut roots = Vec::new();
        for declaration in declarations {
            let path = std::path::Path::new(std::ffi::OsStr::from_bytes(&declaration.path));
            match skein_shell::open_root(path) {
                Ok(fd) => roots.push((declaration.name, fd)),
                Err(errno) => {
                    for (_, fd) in roots {
                        self.queue_cleanup(parent, Op::Close { fd });
                    }
                    return Err(match errno {
                        2 => Error::NotFound,
                        13 => Error::Permission,
                        20 => Error::NotADirectory,
                        22 => Error::InvalidArgument,
                        24 => Error::TooManyOpenFiles,
                        _ => Error::Other(errno),
                    });
                }
            }
        }
        let mut appends = Vec::new();
        for declaration in append_declarations {
            match open_startup_append(&declaration) {
                Ok(fd) => appends.push((declaration.name, fd)),
                Err(error) => {
                    for (_, fd) in roots.into_iter().chain(appends) {
                        self.queue_cleanup(parent, Op::Close { fd });
                    }
                    return Err(error);
                }
            }
        }
        match skein_shell::keeper::hosted_pipes(spawn) {
            Ok(pipes) => {
                let inherited = Inherited { pipes: pipes.pipes, roots, appends, signal: pipes.signal };
                let mut proc = match &mut self.world.heap {
                    Some(heap) => heap.admit(|| make(spawn, &inherited)),
                    None => make(spawn, &inherited),
                };
                let mut fds = inherited
                    .pipes
                    .iter()
                    .map(|(_, fd)| *fd)
                    .chain(inherited.roots.iter().map(|(_, fd)| *fd))
                    .chain(inherited.appends.iter().map(|(_, fd)| *fd))
                    .chain([inherited.signal])
                    .collect();
                if let Some(adopted) = self.world.adopted {
                    adopted(&mut proc, &mut fds);
                }
                assert!(proc.operations() <= operations, "hosted operations fit their provision");
                let child = self.ring.admit(proc.operations());
                self.world.procs.push(proc);
                self.ids.push(child);
                self.positions.push(Some(self.world.procs.len().checked_sub(1).expect("an admitted child")));
                self.living_hosts.insert(child);
                self.unsettled_children = self.unsettled_children.checked_add(1).expect("bounded child count");
                let active = self.instances.get_mut(program).expect("a count per program");
                *active = active.checked_add(1).expect("bounded instance count");
                self.processes.push(Process {
                    fds,
                    exit: None,
                    cleanup: 0,
                    queued_cleanup: 0,
                    cleaned: false,
                    pending_recent: 0,
                });
                self.world.signals.insert(child, SignalSource::Pipe(pipes.signal_writer));
                self.placeholders.insert(pipes.pidfd, child);
                self.children.insert(child, Child::admitted(child, program, &spawn.args, pipes.signal_writer));
                Ok(Done::Spawned { pidfd: pipes.pidfd, sender: hosted_sender(child) })
            }
            Err(error) => {
                for (_, fd) in roots.into_iter().chain(appends) {
                    self.queue_cleanup(parent, Op::Close { fd });
                }
                Err(error)
            }
        }
    }

    fn kill(&mut self, host: usize, requester: usize, reason: Reason, now: Time) {
        let exit = Exit::Signal(9);
        self.processes.get_mut(host).expect("child process").exit = Some(exit);
        assert!(self.dying.insert(host, (now, requester, reason)).is_none(), "a hosted child is killed once");
        self.settling_children.insert(host);
        // Keep the child until every submitted buffer returns. Returned records
        // are discarded under that child's meter, never by the backend.
        let targets: Vec<Token> =
            self.ring.bindings.iter().filter_map(|(token, binding)| (binding.host == host).then_some(*token)).collect();
        for target in targets {
            if let Some(waiter) = self.take_waiter(target) {
                self.synthetic(waiter, Err(Error::Cancelled));
            } else {
                self.queue_cleanup(host, Op::Cancel { target });
            }
        }
    }

    fn take_waiter(&mut self, token: Token) -> Option<Submit> {
        let host = self.waiting_children.remove(&token)?;
        let child = self.children.get_mut(&host).expect("a waiter names its child");
        let at = child.waiters.iter().position(|waiter| waiter.op == token).expect("an indexed waiter");
        Some(child.waiters.remove(at))
    }

    fn discard(&mut self, at: usize, host: usize) {
        let proc = self.world.procs.get_mut(at).expect("a dying process");
        let mut discard = || {
            self.ring.deliver(host, proc.completions());
            while let Some(complete) = proc.completions().pop() {
                drop(complete);
            }
        };
        match &mut self.world.heap {
            Some(heap) => heap.around(at, discard),
            None => discard(),
        }
    }

    fn release_killed(&mut self, host: usize, exit: Exit, submitted: (Time, usize, Reason)) {
        let at =
            self.positions.get_mut(host).expect("a position per host").take().expect("a dying child remains admitted");
        self.living_hosts.remove(&host);
        let proc = self.world.procs.remove(at);
        self.ids.remove(at);
        for (at, host) in self.ids.iter().enumerate().skip(at) {
            *self.positions.get_mut(*host).expect("a position per host") = Some(at);
        }
        let peak = match &mut self.world.heap {
            Some(heap) => match heap.release(at, proc) {
                Ok(peak) => Some(peak),
                Err(why) => {
                    heap.findings.keep(Err(why));
                    None
                }
            },
            None => {
                drop(proc);
                None
            }
        };
        let (at, requester, reason) = submitted;
        let child = self.children.get_mut(&host).expect("a killed child");
        let program =
            String::from_utf8_lossy(&self.world.programs.get(child.program).expect("a registered program").program)
                .into_owned();
        let argument = child.argument.take();
        let requester_program = self.children.get(&requester).map(|child| {
            String::from_utf8_lossy(&self.world.programs.get(child.program).expect("a registered program").program)
                .into_owned()
        });
        self.killed.push(Killed { host, exit, at, program, argument, requester, requester_program, reason, peak });
    }

    fn settle_children(&mut self) {
        let mut after = None;
        loop {
            let next = match after {
                Some(host) => {
                    self.settling_children.range((core::ops::Bound::Excluded(host), core::ops::Bound::Unbounded)).next()
                }
                None => self.settling_children.first(),
            };
            let Some(host) = next.copied() else { break };
            after = Some(host);
            let process = self.processes.get_mut(host).expect("child process");
            let exit = process.exit.expect("only exited children settle");
            if self.ring.count(host) != 0 {
                continue;
            }
            if !process.cleaned {
                let fds = core::mem::take(&mut process.fds);
                process.cleaned = true;
                for fd in fds {
                    if self.native_children.remove(&fd) {
                        // An exited hosted process cannot finish closing its own child.
                        skein_shell::keeper::abandon_binary(Some(fd), &[]);
                        self.world.controls.owned.forget(fd);
                    }
                    self.queue_cleanup(host, Op::Close { fd });
                }
                let child = self.children.get(&host).expect("registered child");
                self.queue_cleanup(host, Op::Close { fd: child.signal_writer });
            }
            let process = self.processes.get(host).expect("child process");
            if process.cleanup != 0 || process.queued_cleanup != 0 {
                continue;
            }
            if let Some(submitted) = self.dying.remove(&host) {
                self.release_killed(host, exit, submitted);
            }
            let child = self.children.get_mut(&host).expect("registered child");
            child.exit = Some(exit);
            let active = self.instances.get_mut(child.program).expect("a count per program");
            *active = active.checked_sub(1).expect("a settled child was active");
            self.unsettled_children = self.unsettled_children.checked_sub(1).expect("a child settles once");
            self.settling_children.remove(&host);
            self.world.signals.remove(&host);
            let waiters = core::mem::take(&mut child.waiters);
            for waiter in waiters {
                self.waiting_children.remove(&waiter.op).expect("an indexed waiter");
                self.synthetic(waiter, Ok(Done::Exit(exit)));
            }
        }
    }

    fn queue_cleanup(&mut self, host: usize, kind: Op) {
        let process = self.processes.get_mut(host).expect("cleanup owner");
        process.queued_cleanup = process.queued_cleanup.checked_add(1).expect("cleanup operations fit");
        self.cleanup.push_back((host, kind));
    }

    fn submit_cleanup(&mut self, room: u32) {
        let room = room.checked_sub(self.ring.submits.len()).expect("pending submissions fit the ring");
        for _ in 0..room {
            let Some((host, kind)) = self.cleanup.pop_front() else { break };
            if let Op::Close { fd } = &kind
                && let Some(child_host) = self.placeholders.remove(fd)
            {
                self.children.get_mut(&child_host).expect("registered placeholder").placeholder_open = false;
            }
            let op = self.ring.fresh();
            self.housekeeping.insert(op, host);
            let process = self.processes.get_mut(host).expect("cleanup owner");
            process.queued_cleanup = process.queued_cleanup.checked_sub(1).expect("cleanup was queued");
            process.cleanup = process.cleanup.checked_add(1).expect("cleanup operations fit");
            self.ring.submits.push(Submit { op, kind });
        }
    }
}

fn native_pidfd(complete: &Complete) -> Option<Fd> {
    if let (Op::Spawn { .. }, Ok(Done::Spawned { pidfd, .. })) = (&complete.kind, &complete.result) {
        Some(*pidfd)
    } else {
        None
    }
}

fn collect_owned(processes: &[Process], cleanup: &VecDeque<(usize, Op)>, descriptors: &mut BTreeSet<Fd>) {
    descriptors.extend(processes.iter().flat_map(|process| process.fds.iter().copied()));
    // These closes have not reached the kernel, but their descriptors already
    // left their hosts' tables. Cleanup still owns them.
    descriptors.extend(cleanup.iter().filter_map(
        |(_, operation)| {
            if let Op::Close { fd } = operation { Some(*fd) } else { None }
        },
    ));
}

fn open_startup_append(declaration: &crate::StartupAppend) -> Result<Fd, Error> {
    let path = std::path::Path::new(std::ffi::OsStr::from_bytes(&declaration.root));
    let root = skein_shell::open_root(path).map_err(|errno| match errno {
        2_i32 => Error::NotFound,
        13_i32 => Error::Permission,
        20_i32 => Error::NotADirectory,
        22_i32 => Error::InvalidArgument,
        24_i32 => Error::TooManyOpenFiles,
        _ => Error::Other(errno),
    })?;
    let opened = skein_shell::open_append(root, &declaration.path, declaration.mode);
    skein_shell::keeper::close_keeper_fd(root);
    opened
}

/// Checks deadlines kept before the wait, before a host can fire and clear them.
fn check_policy_wake(deadlines: &mut Vec<(usize, Time)>, now: Time) -> Option<String> {
    for (process, deadline) in deadlines.drain(..) {
        if now >= deadline {
            return Some(format!(
                "process {process} woke for policy deadline {} ns after the last word",
                deadline.as_nanos()
            ));
        }
    }
    None
}

#[cfg(test)]
mod owned_tests;

#[cfg(test)]
mod tests {
    use super::{Child, Process, Running, Sched, World, deadline_diagnostic, referee_diagnostic};
    use crate::{Figures, Host, HostedProgram, Referee, ring::State};
    use alloc::collections::{BTreeMap, BTreeSet, VecDeque};
    use alloc::rc::Rc;
    use core::cell::RefCell;
    use skein_io::kernel::{Complete, Done, Error, Exit, Family, Fd, Op, Reason, Signal, Submit, Target};
    use skein_lib::{Duration, Queue, Time, Token, Wall};

    #[test]
    fn host_bounds_double_only_on_macos_and_saturate() {
        const LINUX: Duration = super::host_bound_on(Duration::from_secs(20), false);
        const MACOS: Duration = super::host_bound_on(Duration::from_secs(20), true);
        const MAX: Duration = super::host_bound_on(Duration::from_nanos(u64::MAX), true);
        assert_eq!(LINUX, Duration::from_secs(20));
        assert_eq!(MACOS, Duration::from_secs(40));
        assert_eq!(MAX, Duration::from_nanos(u64::MAX));
        assert_eq!(super::host_bound(LINUX), if cfg!(target_os = "macos") { MACOS } else { LINUX });
    }

    #[test]
    fn referee_runnable_wait_uses_the_worlds_scheduler_origin() {
        let controls = crate::Controls::new();
        let start = Sched { cpu: 100, waited: Some(200) };
        controls.sched_start.set(Some(start));
        let copy = controls.clone();
        for (end, waited) in [(Sched { cpu: 110, waited: Some(250) }, 50), (Sched { cpu: 120, waited: Some(300) }, 100)]
        {
            assert_eq!(copy.runnable_wait_at(Some(end)), Some(Duration::from_nanos(waited)));
        }
        assert_eq!(controls.sched_start.get(), Some(start), "reading never advances the world's origin");
    }

    #[test]
    fn referee_runnable_wait_without_usable_accounting_is_unknown() {
        let first = Sched { cpu: 1, waited: Some(1) };
        let second = Sched { cpu: 2, waited: Some(2) };
        for (start, end) in [(None, Some(second)), (Some(first), None), (None, None), (Some(second), Some(first))] {
            let controls = crate::Controls::new();
            controls.sched_start.set(start);
            assert_eq!(controls.runnable_wait_at(end), None);
        }
    }

    #[test]
    fn deadline_header_names_cpu_and_runnable_wait_even_without_accounting() {
        let header = deadline_diagnostic(
            Duration::from_millis(1),
            2,
            super::CpuSource::Schedstat,
            Some(Duration::from_nanos(3)),
            Some(Duration::from_nanos(4)),
        );
        assert!(
            header.ends_with("thread CPU elapsed (schedstat): 3 ns; thread runnable wait elapsed (schedstat): 4 ns")
        );
        let header = deadline_diagnostic(Duration::from_millis(1), 2, super::CpuSource::Schedstat, None, None);
        assert!(header.ends_with("thread CPU elapsed (schedstat): UNAVAILABLE (ns); thread runnable wait elapsed (schedstat): UNAVAILABLE (ns)"));
    }

    #[test]
    fn thread_clock_header_keeps_cpu_without_claiming_runnable_wait() {
        let header = deadline_diagnostic(
            Duration::from_millis(1),
            2,
            super::CpuSource::ThreadClock,
            Some(Duration::from_nanos(3)),
            None,
        );
        assert_eq!(
            header,
            "the real loop settles within 1 ms; iterations (including failing iteration): 2; thread CPU elapsed (thread clock): 3 ns; thread runnable wait elapsed: UNAVAILABLE on macOS"
        );
        let unavailable = deadline_diagnostic(Duration::from_millis(1), 2, super::CpuSource::ThreadClock, None, None);
        assert!(unavailable.ends_with(
            "thread CPU elapsed (thread clock): UNAVAILABLE (ns); thread runnable wait elapsed: UNAVAILABLE on macOS"
        ));
    }

    #[test]
    fn referee_failure_keeps_its_prefix_and_appends_the_figures() {
        let figures = Figures {
            what: "the referee's expectation",
            patience: Duration::from_millis(10),
            elapsed: Duration::from_millis(12),
            thread_waited: Some(Duration::from_millis(1)),
            thread_cpu: Some(Duration::from_millis(2)),
            tree_waited: None,
        };
        let message = referee_diagnostic(figures.elapsed, "  unmet: answer", Some(&figures));
        assert_eq!(
            message,
            "at 12 ms, the referee failed the real loop:\n  unmet: answer\nthe referee's expectation: patience 10000000 ns; elapsed 12000000 ns; thread runnable wait 1000000 ns; thread CPU 2000000 ns; tree runnable wait UNAVAILABLE (ns)"
        );
    }

    #[derive(Debug)]
    struct Idle {
        completions: Queue<Complete>,
        submissions: Queue<Submit>,
        iterations: u32,
        marked: bool,
        work: bool,
        deadline: Option<Time>,
        policy: Option<Time>,
    }

    impl Host for Idle {
        fn iterate(&mut self, _now: Time, _wall: Wall) {
            self.iterations = self.iterations.checked_add(1).expect("bounded test iterations");
        }
        fn completions(&mut self) -> &mut Queue<Complete> {
            &mut self.completions
        }
        fn submissions(&mut self) -> &mut Queue<Submit> {
            &mut self.submissions
        }
        fn work_pending(&self, _now: Time) -> bool {
            self.work
        }
        fn next_mechanism_deadline(&self) -> Option<Time> {
            self.deadline
        }
        fn next_policy_deadline(&self) -> Option<Time> {
            self.policy
        }
        fn is_empty(&self) -> bool {
            !self.work && self.deadline.is_none() && self.policy.is_none()
        }
        fn operations(&self) -> u32 {
            2
        }
    }

    struct Quiet {
        deadline: Option<Time>,
        passed: bool,
    }

    impl Referee<Idle> for Quiet {
        fn watch(&mut self, _now: Time, _procs: &[Idle]) -> Result<(), String> {
            Ok(())
        }
        fn next_deadline(&self) -> Option<Time> {
            self.deadline
        }
        fn passed(&self) -> bool {
            self.passed
        }
    }

    fn children_after_descriptor_cleanup() -> Running<Idle, Quiet> {
        children_with(Quiet { deadline: None, passed: true })
    }

    #[test]
    fn a_referee_failure_without_a_due_deadline_stays_a_plain_failure() {
        let start = Time::ZERO;
        for until in [None, Some(start.saturating_add(Duration::from_secs(1)))] {
            let mut running = children_after_descriptor_cleanup();
            running.world.referee.deadline = until;
            assert_eq!(running.referee_deadline(start), None, "a terminal failure is never starved");
            assert_eq!(
                referee_diagnostic(Duration::ZERO, "startup failed", None),
                "at 0 ms, the referee failed the real loop:\nstartup failed"
            );
        }
    }

    fn children_with<R: Referee<Idle>>(referee: R) -> Running<Idle, R> {
        let mut world = World::new(referee);
        world.host(HostedProgram {
            program: Box::from(&b"hosted"[..]),
            make: |_, _| idle(),
            instances: 2,
            operations: 2,
        });
        for _ in 0_usize..3 {
            world.spawn(|| Idle {
                completions: Queue::with_capacity(2),
                submissions: Queue::with_capacity(2),
                iterations: 0,
                marked: false,
                work: false,
                deadline: None,
                policy: None,
            });
        }
        Running {
            world,
            ring: State::new(8, vec![2; 3]),
            ids: vec![0, 1, 2],
            positions: vec![Some(0), Some(1), Some(2)],
            living_hosts: [0, 1, 2].into_iter().collect(),
            root_signals: Vec::new(),
            instances: vec![2],
            settling_children: BTreeSet::new(),
            unsettled_children: 2,
            submits: Queue::with_capacity(8),
            processes: (0..3)
                .map(|_| Process {
                    fds: BTreeSet::new(),
                    exit: None,
                    cleanup: 0,
                    queued_cleanup: 0,
                    cleaned: true,
                    pending_recent: 0,
                })
                .collect(),
            children: (1..3)
                .map(|host| {
                    (
                        host,
                        Child {
                            host,
                            program: 0,
                            argument: None,
                            signal_writer: Fd::new(-1),
                            exit: None,
                            waiters: Vec::new(),
                            placeholder_open: false,
                        },
                    )
                })
                .collect(),
            placeholders: BTreeMap::new(),
            unhosted: None,
            waiting_children: BTreeMap::new(),
            reap_after_sample: BTreeSet::new(),
            spawn_started: BTreeMap::new(),
            native_children: BTreeSet::new(),
            housekeeping: BTreeMap::new(),
            cleanup: VecDeque::new(),
            killed: Vec::new(),
            dying: BTreeMap::new(),
            iterations: 0,
        }
    }

    struct Observations(Rc<RefCell<Vec<Vec<u32>>>>);

    impl Referee<Idle> for Observations {
        fn act(&mut self, _now: Time, procs: &mut [Idle]) {
            for proc in procs {
                proc.marked = true;
            }
        }
        fn watch(&mut self, _now: Time, procs: &[Idle]) -> Result<(), String> {
            if !procs.iter().all(|proc| proc.marked) {
                return Err(String::from("act is visible to observe"));
            }
            self.0.borrow_mut().push(procs.iter().map(|proc| proc.iterations).collect());
            Ok(())
        }
        fn passed(&self) -> bool {
            !self.0.borrow().is_empty()
        }
    }

    fn retain_exited(running: &mut Running<Idle, Observations>, host: usize) {
        running.processes.get_mut(host).expect("test process").exit = Some(Exit::Code(0));
        running.living_hosts.remove(&host);
        if let Some(child) = running.children.get_mut(&host) {
            child.exit = Some(Exit::Code(0));
            running.unsettled_children = running.unsettled_children.checked_sub(1).expect("live test child");
            let instances = running.instances.first_mut().expect("test program");
            *instances = instances.checked_sub(1).expect("live test instance");
        }
    }

    #[test]
    fn observes_a_drive_but_not_retained_exited_positions() {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let mut running = children_with(Observations(seen.clone()));
        retain_exited(&mut running, 1);
        retain_exited(&mut running, 2);
        assert!(!running.begin_iteration(Time::ZERO, Time::from_nanos(1)));
        running.world.referee.act(Time::ZERO, &mut running.world.procs);
        assert!(running.drive(Time::ZERO, Wall::from_nanos(0)).expect("the referee holds").is_none());
        running.settle_children();
        assert!(running.settled(0));
        assert_eq!(running.iterations, 1);
        assert_eq!(*seen.borrow(), [vec![1_u32, 0_u32, 0_u32]]);
    }

    #[test]
    fn observes_act_once_when_only_retained_exits_remain() {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let mut running = children_with(Observations(seen.clone()));
        for host in 0_usize..3 {
            retain_exited(&mut running, host);
        }
        assert!(!running.begin_iteration(Time::ZERO, Time::from_nanos(1)));
        running.world.referee.act(Time::ZERO, &mut running.world.procs);
        assert!(running.drive(Time::ZERO, Wall::from_nanos(0)).expect("the referee holds").is_none());
        running.settle_children();
        assert!(running.settled(0));
        assert_eq!(running.iterations, 1);
        assert_eq!(*seen.borrow(), [vec![0_u32, 0_u32, 0_u32]]);
    }

    #[test]
    fn observes_a_discard_even_without_a_drive() {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let mut running = children_with(Observations(seen.clone()));
        retain_exited(&mut running, 2);
        running.kill(1, 0, Reason::Asked, Time::ZERO);
        assert!(!running.begin_iteration(Time::ZERO, Time::from_nanos(1)));
        running.world.referee.act(Time::ZERO, &mut running.world.procs);
        assert!(running.drive(Time::ZERO, Wall::from_nanos(0)).expect("the referee holds").is_none());
        running.settle_children();
        assert!(running.settled(0));
        assert_eq!(running.iterations, 1);
        assert_eq!(running.killed.len(), 1);
        assert_eq!(*seen.borrow(), [vec![1_u32, 0_u32, 0_u32], vec![1_u32, 0_u32, 0_u32]]);
    }

    #[test]
    fn simulated_empty_pass_observes_before_testing_passed() {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let world = crate::World::<Idle, _>::new(
            7,
            skein_sim::Config::calm(),
            Observations(seen.clone()),
            crate::Memory::Unchecked,
        );
        let outcome = world.run();
        assert_eq!(outcome.iterations, 1);
        assert_eq!(*seen.borrow(), [Vec::<u32>::new()]);
    }

    struct Third(Rc<core::cell::Cell<u32>>);

    impl Referee<Idle> for Third {
        fn watch(&mut self, _now: Time, _procs: &[Idle]) -> Result<(), String> {
            let calls = self.0.get().checked_add(1).expect("bounded test observations");
            self.0.set(calls);
            if calls >= 3 {
                return Err(String::from("seed 7: the third observation failed"));
            }
            Ok(())
        }
        fn passed(&self) -> bool {
            false
        }
    }

    fn idle() -> Idle {
        Idle {
            completions: Queue::with_capacity(2),
            submissions: Queue::with_capacity(2),
            iterations: 0,
            marked: false,
            work: false,
            deadline: None,
            policy: None,
        }
    }

    #[test]
    fn simulated_watch_returns_the_first_finding_and_stops_observing() {
        let calls = Rc::new(core::cell::Cell::new(0));
        let mut world = crate::World::new(7, skein_sim::Config::calm(), Third(calls.clone()), crate::Memory::Unchecked);
        for _ in 0_u32..4 {
            world.spawn(idle);
        }
        let finding = world.try_run().expect_err("the third watch fails");
        assert_eq!(finding, "seed 7: the third observation failed");
        assert_eq!(calls.get(), 3);
    }

    #[test]
    fn an_idle_simulated_world_returns_its_whole_finding() {
        let mut world = crate::World::new(
            7,
            skein_sim::Config::calm(),
            Quiet { deadline: None, passed: false },
            crate::Memory::Unchecked,
        );
        world.spawn(idle);
        let finding = world.try_run().expect_err("nothing can meet the referee's expectation");
        assert_eq!(
            finding,
            "seed 7: at 0 ns, the world is idle, unsettled, with nothing due\nthe last 1 lines of the trace:\nskein-sim seed 7\n"
        );
    }

    #[test]
    fn real_drive_returns_a_watch_finding_before_another_host_runs() {
        let calls = Rc::new(core::cell::Cell::new(2));
        let mut running = children_with(Third(calls.clone()));
        let finding = running.drive(Time::ZERO, Wall::from_nanos(0)).expect_err("the first host's observation fails");
        assert_eq!(finding, "seed 7: the third observation failed");
        assert_eq!(calls.get(), 3);
        assert_eq!(running.world.procs.iter().map(|proc| proc.iterations).collect::<Vec<_>>(), [1, 0, 0]);
    }

    const ROOT: usize = 0;
    const HOSTED: usize = 1;
    const GRANDCHILD: usize = 2;
    const HOSTED_PROGRAM: usize = 0;
    const REQUESTER_PROGRAM: usize = 1;
    const HOSTED_PIDFD: Fd = Fd::new(41);
    const HOSTED_SIGNAL_WRITER: Fd = Fd::new(42);
    const KILL_AT: Time = Time::from_nanos(13);
    const CLEANUP_AT: Time = Time::from_nanos(29);
    const WAIT: Token = Token::new(1);
    const SIGNAL: Token = Token::new(2);

    fn supply_admission(running: &mut Running<Idle, Quiet>, child: Child, pidfd: Fd) {
        let host = child.host;
        *running.children.get_mut(&host).expect("a provisioned child") = child;
        running.placeholders.insert(pidfd, host);
    }

    fn root_with_hosted_child(program: &[u8], args: &[Box<[u8]>]) -> Running<Idle, Quiet> {
        let mut running = children_after_descriptor_cleanup();
        running.world.programs.get_mut(HOSTED_PROGRAM).expect("a registered program").program = Box::from(program);
        let child = Child::admitted(HOSTED, HOSTED_PROGRAM, args, HOSTED_SIGNAL_WRITER);
        supply_admission(&mut running, child, HOSTED_PIDFD);
        running
    }

    fn send(running: &mut Running<Idle, Quiet>, host: usize, op: Token, kind: Op, now: Time) {
        let record = running.ring.register(host, Submit { op, kind });
        running.submit(record, now);
    }

    fn wait_for(running: &mut Running<Idle, Quiet>, host: usize, pidfd: Fd) {
        send(running, host, WAIT, Op::Wait { pidfd, reap: false }, Time::ZERO);
    }

    fn send_kill(running: &mut Running<Idle, Quiet>, requester: usize, pidfd: Fd, to: Target, reason: Reason) {
        send(running, requester, SIGNAL, Op::Signal { pidfd, to, signal: Signal::Kill, reason }, KILL_AT);
    }

    fn wait_exit(running: &mut Running<Idle, Quiet>, host: usize) -> Option<Exit> {
        let mut returned = Queue::with_capacity(2);
        running.ring.deliver(host, &mut returned);
        while let Some(complete) = returned.pop() {
            if complete.op == WAIT
                && let Ok(Done::Exit(exit)) = complete.result
            {
                return Some(exit);
            }
        }
        None
    }

    fn only_kill(running: &Running<Idle, Quiet>) -> &super::Killed {
        const ONE_KILL: usize = 1;
        assert_eq!(running.killed.len(), ONE_KILL, "one kill record: {:?}", running.killed);
        let killed = running.killed.first().expect("the settled kill");
        assert_eq!(killed.exit, Exit::Signal(9));
        assert_eq!(killed.at, KILL_AT, "the record reads the kill's submission, not its settlement");
        killed
    }

    fn reap_record(running: &mut Running<Idle, Quiet>, record: Submit, result: Result<Done, Error>) {
        running.ring.arrived.push(Complete { op: record.op, kind: record.kind, result });
        running.accept_reaped();
    }

    #[test]
    fn an_asked_kill_is_recorded_at_submission_only_after_the_child_settles() {
        let mut running = root_with_hosted_child(b"hosted", &[Box::from(&b"argument"[..])]);
        let read_fd = Fd::new(43);
        let process = running.processes.get_mut(HOSTED).expect("the hosted child");
        process.cleaned = false;
        process.fds.insert(read_fd);
        send(&mut running, HOSTED, Token::new(1), Op::PipeRead { fd: read_fd, buf: Box::new([0; 1]) }, Time::ZERO);
        let read = running.ring.submits.pop().expect("the child's pending read");
        wait_for(&mut running, ROOT, HOSTED_PIDFD);
        send_kill(&mut running, ROOT, HOSTED_PIDFD, Target::Child, Reason::Asked);
        running.settle_children();
        assert!(running.killed.is_empty(), "the pending read holds settlement");
        running.submit_cleanup(8);
        let cancel = running.ring.submits.pop().expect("cancellation of the pending read");
        assert_eq!(cancel.kind, Op::Cancel { target: read.op });
        reap_record(&mut running, cancel, Ok(Done::Nothing));
        running.settle_children();
        assert!(running.killed.is_empty(), "acknowledging cancellation does not return the read");

        reap_record(&mut running, read, Err(Error::Cancelled));
        running.settle_children();
        assert!(running.killed.is_empty(), "the read's terminal is not yet discarded");
        assert!(running.drive(CLEANUP_AT, Wall::from_nanos(0)).expect("discard the killed child's return").is_none());
        running.settle_children();
        assert!(running.killed.is_empty(), "the descriptor closes are only queued");
        assert!(running.waiting_children.values().any(|host| *host == HOSTED), "the parent's wait still waits");
        running.submit_cleanup(8);
        let read_close = running.ring.submits.pop().expect("close the read descriptor");
        assert_eq!(read_close.kind, Op::Close { fd: read_fd });
        reap_record(&mut running, read_close, Ok(Done::Nothing));
        running.settle_children();
        assert!(running.killed.is_empty(), "the signal writer still has a close in flight");
        let signal_close = running.ring.submits.pop().expect("close the signal writer");
        assert_eq!(signal_close.kind, Op::Close { fd: HOSTED_SIGNAL_WRITER });
        reap_record(&mut running, signal_close, Ok(Done::Nothing));
        assert!(running.drive(CLEANUP_AT, Wall::from_nanos(0)).expect("drive the cleanup turn").is_none());
        running.settle_children();

        let exit = wait_exit(&mut running, ROOT);
        let killed = only_kill(&running);
        assert_eq!(Some(killed.exit), exit);
        assert_eq!(killed.host, HOSTED);
        assert_eq!(killed.program, "hosted");
        assert_eq!(killed.argument.as_deref(), Some("argument"));
        assert_eq!(killed.requester, ROOT);
        assert_eq!(killed.requester_program, None);
        assert_eq!(killed.reason, Reason::Asked);
        assert_eq!(
            killed.to_string(),
            "host 1 (hosted argument) killed at 13 ns by host 0 (a root): asked for; exit Signal(9)"
        );
    }

    #[test]
    fn a_group_kill_records_the_close_while_running_reason() {
        let mut running = root_with_hosted_child(b"hosted", &[Box::from(&b"argument"[..])]);
        wait_for(&mut running, ROOT, HOSTED_PIDFD);
        send_kill(&mut running, ROOT, HOSTED_PIDFD, Target::Group, Reason::Closed);
        running.settle_children();
        assert_eq!(wait_exit(&mut running, ROOT), Some(Exit::Signal(9)));
        let killed = only_kill(&running);
        assert_eq!(killed.reason, Reason::Closed);
        assert!(killed.to_string().ends_with(": closed while running; exit Signal(9)"));
    }

    #[test]
    fn a_deadline_kill_records_the_hosted_requester_and_lossy_admitted_words() {
        let mut running = children_after_descriptor_cleanup();
        running.world.host(HostedProgram {
            program: Box::from(&b"parent\xff"[..]),
            make: |_, _| idle(),
            instances: 1,
            operations: 2,
        });
        running.instances = vec![1, 1];
        let requester = Child::admitted(HOSTED, REQUESTER_PROGRAM, &[], HOSTED_SIGNAL_WRITER);
        supply_admission(&mut running, requester, HOSTED_PIDFD);
        let pidfd = Fd::new(43);
        let child = Child::admitted(
            GRANDCHILD,
            HOSTED_PROGRAM,
            &[Box::from(&b"run\xff"[..]), Box::from(&b"not the first word"[..])],
            Fd::new(44),
        );
        supply_admission(&mut running, child, pidfd);
        wait_for(&mut running, ROOT, HOSTED_PIDFD);
        wait_for(&mut running, HOSTED, pidfd);
        send_kill(&mut running, HOSTED, pidfd, Target::Group, Reason::Deadline);
        running.settle_children();
        assert_eq!(wait_exit(&mut running, HOSTED), Some(Exit::Signal(9)));
        running.processes.get_mut(HOSTED).expect("the hosted requester").exit = Some(Exit::Code(0));
        running.settling_children.insert(HOSTED);
        running.settle_children();
        assert_eq!(wait_exit(&mut running, ROOT), Some(Exit::Code(0)));
        let killed = only_kill(&running);
        assert_eq!(killed.host, GRANDCHILD);
        assert_eq!(killed.program, "hosted");
        assert_eq!(killed.argument.as_deref(), Some("run\u{fffd}"));
        assert_eq!(killed.requester, HOSTED);
        assert_eq!(killed.requester_program.as_deref(), Some("parent\u{fffd}"));
        assert_eq!(killed.reason, Reason::Deadline);
        assert_eq!(
            killed.to_string(),
            "host 2 (hosted run\u{fffd}) killed at 13 ns by host 1 (parent\u{fffd}): at its deadline; exit Signal(9)"
        );
    }

    #[test]
    fn kills_without_an_argument_record_the_remaining_reasons() {
        for (reason, words) in [
            (Reason::Unknown, "no reason given"),
            (Reason::Grace, "forced after its grace"),
            (Reason::Cancelled, "cancelled"),
        ] {
            let mut running = root_with_hosted_child(b"hosted\xff", &[]);
            send_kill(&mut running, ROOT, HOSTED_PIDFD, Target::Group, reason);
            running.settle_children();
            let killed = only_kill(&running);
            assert_eq!(killed.argument, None);
            assert_eq!(killed.reason, reason);
            assert_eq!(
                killed.to_string(),
                format!("host 1 (hosted\u{fffd}) killed at 13 ns by host 0 (a root): {words}; exit Signal(9)")
            );
        }
    }

    #[test]
    fn releasing_a_killed_child_keeps_the_other_childs_position_and_instance() {
        let mut running = children_after_descriptor_cleanup();
        running.kill(1, 0, Reason::Asked, Time::ZERO);
        running.settle_children();
        assert_eq!(running.ids, [0, 2]);
        assert_eq!(running.positions, [Some(0), None, Some(1)]);
        assert_eq!(running.living_hosts.into_iter().collect::<Vec<_>>(), [0, 2]);
        assert_eq!(running.instances, [1]);
        assert_eq!(running.unsettled_children, 1);
        assert!(running.children.get(&2).expect("living child").exit.is_none(), "the other child remains live");
        assert_eq!(running.killed.first().expect("released child").host, 1);
    }

    #[test]
    fn another_hosts_queued_cleanup_does_not_hold_a_settling_child() {
        let mut running = children_after_descriptor_cleanup();
        running.kill(1, 0, Reason::Asked, Time::ZERO);
        running.kill(2, 0, Reason::Asked, Time::ZERO);
        running.queue_cleanup(2, Op::Close { fd: Fd::new(-1) });
        running.settle_children();
        assert_eq!(running.killed.len(), 1);
        assert_eq!(running.killed.first().expect("released child").host, 1);
        assert_eq!(running.children.get(&1).expect("settled child").exit, Some(Exit::Signal(9)));
        assert!(
            running.children.get(&2).expect("pending child").exit.is_none(),
            "its own cleanup holds the second child"
        );
        assert_eq!(running.processes.get(2).expect("cleanup owner").queued_cleanup, 1);
        running.submit_cleanup(8);
        let process = running.processes.get(2).expect("cleanup owner");
        assert_eq!((process.queued_cleanup, process.cleanup), (0, 1));
        running.settle_children();
        assert_eq!(running.killed.len(), 1, "submitted cleanup still belongs to the second child");
    }

    #[test]
    fn cancelling_and_killing_waiters_keep_the_other_hosts_local_token() {
        let mut running = children_after_descriptor_cleanup();
        let pidfd = Fd::new(41);
        running.placeholders.insert(pidfd, 2);
        running.children.get_mut(&2).expect("waited child").placeholder_open = true;
        let local = Token::new(10);
        for host in [0, 1] {
            let record = running.ring.register(host, Submit { op: local, kind: Op::Wait { pidfd, reap: false } });
            running.submit(record, Time::ZERO);
        }
        let cancel = Token::new(11);
        let record = running.ring.register(0, Submit { op: cancel, kind: Op::Cancel { target: local } });
        running.submit(record, Time::ZERO);
        assert_eq!(running.waiting_children.len(), 1);
        assert_eq!(running.children.get(&2).expect("waited child").waiters.len(), 1);
        let mut returned = Queue::with_capacity(2);
        running.ring.deliver(0, &mut returned);
        let terminal = returned.pop().expect("cancelled wait");
        assert_eq!(terminal.op, local);
        assert_eq!(terminal.result, Err(Error::Cancelled));
        let terminal = returned.pop().expect("cancel answer");
        assert_eq!(terminal.op, cancel);
        assert_eq!(terminal.kind, Op::Cancel { target: local });
        assert_eq!(terminal.result, Ok(Done::Nothing));
        assert!(!running.ring.has_ready(), "the other wait still waits on its child");
        running.kill(1, 0, Reason::Asked, Time::ZERO);
        assert!(running.waiting_children.is_empty(), "kill removes the killed hosts waiter");
        assert!(running.children.get(&2).expect("waited child").waiters.is_empty(), "both waits have terminals");
        assert!(running.ring.has_ready(), "kill returns its cancelled wait before releasing the child");
        running.ring.deliver(1, &mut returned);
        let terminal = returned.pop().expect("killed hosts cancelled wait");
        assert_eq!(terminal.op, local);
        assert_eq!(terminal.result, Err(Error::Cancelled));
        assert!(!running.ring.has_ready(), "every returned record has been delivered");
        running.settle_children();
        assert_eq!(running.killed.first().expect("released child").host, 1);
        assert!(running.children.get(&2).expect("waited child").exit.is_none(), "cancelling its waits leaves it live");
    }

    #[test]
    fn a_never_settling_world_names_each_hosts_pending_work_and_deadlines() {
        let mut running = children_after_descriptor_cleanup();
        running.world.referee.passed = false;
        running.world.referee.deadline = Some(Time::ZERO);
        running.world.procs.get_mut(1).expect("pending host").work = true;
        running.world.procs.get_mut(2).expect("timer host").deadline = Some(Time::ZERO);
        running.world.procs.get_mut(2).expect("timer host").policy = Some(Time::from_nanos(20));
        let record = running.ring.register(2, Submit { op: Token::new(1), kind: Op::Close { fd: Fd::new(-1) } });
        running.answer(Complete { op: record.op, kind: record.kind, result: Ok(Done::Nothing) });
        // Sample every host past the eight-pass window, even after a pending host.
        for pass in 0_u8..10 {
            running.world.procs.get_mut(2).expect("timer host").work = pass % 2 == 0;
            assert!(running.work_pending(Time::from_nanos(10)));
        }
        let figures = Figures {
            what: "the real loop",
            patience: Duration::from_millis(1),
            elapsed: Duration::from_millis(2),
            thread_waited: None,
            thread_cpu: None,
            tree_waited: None,
        };
        let text = running.deadline_diagnostic(&figures, 11, Time::from_nanos(10), None);
        let header = if cfg!(target_os = "linux") {
            "the real loop settles within 1 ms; iterations (including failing iteration): 11; thread CPU elapsed (schedstat): UNAVAILABLE (ns); thread runnable wait elapsed (schedstat): UNAVAILABLE (ns)"
        } else {
            "the real loop settles within 1 ms; iterations (including failing iteration): 11; thread CPU elapsed (thread clock): UNAVAILABLE (ns); thread runnable wait elapsed: UNAVAILABLE on macOS"
        };
        assert_eq!(
            text,
            format!(
                concat!(
                    "{}\n",
                    "the real loop: patience 1000000 ns; elapsed 2000000 ns; thread runnable wait UNAVAILABLE (ns); thread CPU UNAVAILABLE (ns); tree runnable wait UNAVAILABLE (ns)\n\n",
                    "now: 10 ns\n",
                    "referee: passed=false; last_word=None; next_deadline=Some(0 ns) (due 10 ns ago)\n",
                    "host 0: work_pending=false; next_deadline=None; next_policy_deadline=None; is_empty=true; ring_count=0; work_pending_last_8=0/8\n",
                    "host 1: work_pending=true; next_deadline=None; next_policy_deadline=None; is_empty=false; ring_count=0; work_pending_last_8=8/8\n",
                    "host 2: work_pending=false; next_deadline=Some(0 ns) (due 10 ns ago); next_policy_deadline=Some(20 ns) (in 10 ns); is_empty=false; ring_count=1; work_pending_last_8=4/8\n",
                ),
                header
            )
        );
        running.living_hosts.remove(&1);
        let text = running.deadline_diagnostic(&figures, 11, Time::from_nanos(20), Some(Time::from_nanos(5)));
        assert!(text.contains("last_word=Some(5 ns)"));
        assert!(!text.contains("host 1:"), "retained exits are absent from the pending-host diagnostic");
        assert!(text.contains("next_policy_deadline=Some(20 ns) (due 0 ns ago)"));
    }

    #[test]
    fn a_zero_patience_deadline_reports_the_failing_iteration_before_driving_hosts() {
        let mut running = children_after_descriptor_cleanup();
        let now = Time::from_nanos(10);
        assert!(running.begin_iteration(now, now), "zero patience fails at the first boundary");
        let figures = Figures {
            what: "the real loop",
            patience: Duration::ZERO,
            elapsed: Duration::ZERO,
            thread_waited: Some(Duration::ZERO),
            thread_cpu: Some(Duration::ZERO),
            tree_waited: None,
        };
        let text = running.deadline_diagnostic(&figures, running.iterations, now, None);
        let header = if cfg!(target_os = "linux") {
            "the real loop settles within 0 ms; iterations (including failing iteration): 1; thread CPU elapsed (schedstat): 0 ns; thread runnable wait elapsed (schedstat): 0 ns\n"
        } else {
            "the real loop settles within 0 ms; iterations (including failing iteration): 1; thread CPU elapsed (thread clock): 0 ns; thread runnable wait elapsed: UNAVAILABLE on macOS\n"
        };
        assert!(text.starts_with(header));
        assert!(running.world.procs.iter().all(|proc| proc.iterations == 0));
        assert!(!running.begin_iteration(now, Time::from_nanos(11)), "one nanosecond of patience admits the pass");
        assert!(running.begin_iteration(Time::from_nanos(11), Time::from_nanos(11)));
        assert_eq!(running.iterations, 3, "the failing pass is counted after admitted passes too");
    }

    #[test]
    fn a_hosted_only_world_refuses_a_native_spawn_before_submission() {
        let mut running = children_after_descriptor_cleanup();
        running.world.require_hosted(|_, _| {});
        let spawn = skein_io::kernel::Spawn {
            program: b"/unregistered".as_slice().into(),
            args: Box::new([]),
            env: Box::new([]),
            root: Fd::new(3),
            dir: b".".as_slice().into(),
            pipes: Box::new([]),
            reach: None,
        };
        send(&mut running, 0, Token::new(1), Op::Spawn { spawn: Box::new(spawn) }, Time::ZERO);
        assert_eq!(running.unhosted.as_deref(), Some("host 0 tried to spawn unregistered program /unregistered"));
        assert!(running.ring.submits.is_empty(), "the kernel must not receive a native spawn");
    }

    #[test]
    fn a_hosted_only_world_submits_only_named_native_programs() {
        const GIT: &[u8] = b"/usr/bin/git";
        let mut running = children_after_descriptor_cleanup();
        running.world.require_hosted(|_, _| {});
        running.world.allow_native(GIT);
        let spawn = |program: &[u8]| Op::Spawn {
            spawn: Box::new(skein_io::kernel::Spawn {
                program: program.into(),
                args: Box::new([]),
                env: Box::new([]),
                root: Fd::new(3),
                dir: b".".as_slice().into(),
                pipes: Box::new([]),
                reach: None,
            }),
        };
        send(&mut running, ROOT, Token::new(1), spawn(GIT), Time::ZERO);
        assert_eq!(running.unhosted, None);
        let submitted = running.ring.submits.pop().expect("git reaches the kernel");
        assert!(matches!(submitted.kind, Op::Spawn { spawn } if spawn.program.as_ref() == GIT));

        send(&mut running, ROOT, Token::new(2), spawn(b"/unregistered"), Time::ZERO);
        assert_eq!(running.unhosted.as_deref(), Some("host 0 tried to spawn unregistered program /unregistered"));
        assert!(running.ring.submits.is_empty(), "only the named program can reach the kernel");
    }

    #[test]
    fn only_the_owner_can_submit_wait_and_signal_on_a_native_child() {
        const NATIVE: Fd = Fd::new(41);
        let mut running = children_after_descriptor_cleanup();
        running.world.require_hosted(|_, _| {});
        running.processes.get_mut(ROOT).expect("native child owner").fds.insert(NATIVE);

        wait_for(&mut running, HOSTED, NATIVE);
        send_kill(&mut running, HOSTED, NATIVE, Target::Group, Reason::Closed);
        assert!(running.ring.submits.is_empty(), "neither request from a non-owner reaches the kernel");
        let mut returned = Queue::with_capacity(2);
        running.ring.deliver(HOSTED, &mut returned);
        for op in [WAIT, SIGNAL] {
            let complete = returned.pop().expect("each refused operation returns");
            assert_eq!(complete.op, op);
            assert_eq!(complete.result, Err(Error::Other(9)));
        }

        wait_for(&mut running, ROOT, NATIVE);
        send_kill(&mut running, ROOT, NATIVE, Target::Group, Reason::Closed);
        let wait = running.ring.submits.pop().expect("owner's wait reaches the kernel");
        assert!(matches!(wait.kind, Op::Wait { pidfd: NATIVE, reap: false }));
        let signal = running.ring.submits.pop().expect("owner's signal reaches the kernel");
        assert!(matches!(signal.kind, Op::Signal { pidfd: NATIVE, to: Target::Group, signal: Signal::Kill, .. }));
    }

    #[test]
    fn a_stale_descriptor_cannot_kill_another_hosts_child() {
        let mut running = root_with_hosted_child(b"reusing child", &[]);
        running.world.require_hosted(|_, _| {});
        running.processes.get_mut(ROOT).expect("new descriptor owner").fds.insert(HOSTED_PIDFD);
        send_kill(&mut running, GRANDCHILD, HOSTED_PIDFD, Target::Group, Reason::Closed);
        assert!(!running.dying.contains_key(&HOSTED), "a stale signal must not kill the new child");
    }

    #[test]
    fn settled_descriptor_leaks_name_the_owner_and_descriptor() {
        let mut running = children_after_descriptor_cleanup();
        running.world.require_hosted(|_, _| {});
        let retained = Fd::new(41);
        running.processes.first_mut().expect("root process").fds.insert(retained);
        assert_eq!(running.descriptor_finding().as_deref(), Some("settled host 0 left open descriptors: 41\n"));
    }

    #[test]
    fn forced_cleanup_collects_owned_and_not_yet_closed_descriptors() {
        let mut running = children_after_descriptor_cleanup();
        let retained = Fd::new(41);
        let queued = Fd::new(42);
        let released = Fd::new(43);
        let process = running.processes.first_mut().expect("root process");
        process.fds.extend([retained, released]);
        process.submitted(&Op::Close { fd: released });
        running.queue_cleanup(0, Op::Close { fd: queued });
        let mut descriptors = BTreeSet::new();
        super::collect_owned(&running.processes, &running.cleanup, &mut descriptors);
        assert_eq!(descriptors, BTreeSet::from([retained, queued]));
    }

    #[test]
    fn a_late_close_completion_does_not_erase_a_reused_descriptor() {
        let fd = Fd::new(42);
        let mut process = Process {
            fds: [fd].into_iter().collect(),
            exit: None,
            cleanup: 0,
            queued_cleanup: 0,
            cleaned: false,
            pending_recent: 0,
        };
        process.submitted(&Op::Close { fd });
        process.completed(&Complete {
            op: Token::new(2),
            kind: Op::Socket { family: Family::Ipv4 },
            result: Ok(Done::Fd(fd)),
        });
        process.completed(&Complete { op: Token::new(1), kind: Op::Close { fd }, result: Ok(Done::Nothing) });
        assert!(
            process.fds.contains(&fd),
            "kernel.md: completions may arrive in any order; the new descriptor remains owned"
        );
    }
}
