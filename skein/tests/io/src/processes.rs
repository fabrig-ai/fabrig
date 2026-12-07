//! io's group lifetime over the shared world harness (runtime/io/processes.md and runtime/io/README.md, section 5).
//! The scripted owner sees tokens, pipe EOF and exit, never service state.
//! The same owner runs against the minimal machine and the real fixture.

use skein_io::kernel::{Complete, Fd, Op, Pipe, Signal, Spawn, Submit, Target, Way};
use skein_io::{Event, Io, Limits, MAX_OUT_DOWN, MAX_OUT_FIRE, MAX_OUT_RESUME, MAX_OUT_UP, MaxOut, Request};
use skein_lib::stream::{Down, Read, Up};
use skein_lib::{Duration, Env, Queue, Time, Token, Wall};
use skein_sim::{Config, Handle};
use skein_world::{Host, Memory, Referee, World};

const OWNER: Token = Token::new(1);
const ROOT_CLOSE: Token = Token::new(u64::MAX);

/// The owner's action against a group whose descendant keeps stdout open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Story {
    /// Signal the live leader's group after the fixture's descendant starts.
    SignalRunning,
    /// Close the exited leader, which must kill its remaining group.
    CloseExited,
    /// Signal the group after the leader's observed exit, before its close.
    SignalExited,
    /// Read a megabyte of patterned output, then close the exited child.
    Megabyte,
    /// Read the restricted probe's answers from its output pipe.
    Reach,
    /// Observe a machine's reach refusal, then the owner's close.
    ReachAbsent,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Lifecycle {
    Running,
    Failed,
    Exited,
    Closed,
}

/// A scripted process holding io and its queues until every terminal settles.
#[derive(Debug)]
pub struct Process {
    io: Io,
    env: Env<Limits>,
    story: Story,
    root: Option<Fd>,
    root_closing: bool,
    child: Option<Token>,
    pipes: Vec<Token>,
    ready: bool,
    acted: bool,
    lifecycle: Lifecycle,
    ended: u32,
    pipe_closed: u32,
    output_bytes: usize,
    output_deliveries: u32,
    probe_bytes: Vec<u8>,
    completions: Queue<Complete>,
    submissions: Queue<Submit>,
    events: Queue<Event>,
    requests: Queue<Request>,
}

impl Process {
    fn mark(&self, max: MaxOut) -> u32 {
        assert!(self.submissions.room() >= max.submissions);
        self.submissions.len()
    }

    fn within(&self, before: u32, max: MaxOut) {
        assert!(self.submissions.len().checked_sub(before).expect("submissions append") <= max.submissions);
    }

    /// Starts the actual owner; `real` requires the fixture's complete readiness line.
    #[must_use]
    pub fn new(root: Fd, program: &[u8], story: Story, real: bool) -> Self {
        let limits = Limits { intake: 65_536, receive: 65_536, ..crate::scenarios::limits(3) };
        let mut requests = Queue::with_capacity(32);
        let mut pipes = vec![Pipe { child: 1, way: Way::Out, parent: None }];
        if real {
            pipes.push(Pipe { child: 2, way: Way::Out, parent: None });
        }
        let reached = story == Story::Reach || story == Story::ReachAbsent;
        let reach = reached.then(|| {
            Box::new(skein_io::kernel::Reach {
                abi: skein_io::kernel::Reach::ABI,
                rules: Box::new([skein_io::kernel::Rule {
                    root,
                    path: b"granted".as_slice().into(),
                    rights: skein_io::kernel::Rights::FULL,
                }]),
            })
        });
        let args = if reached {
            use skein_fake_machine::probe::{self, Question};
            probe::arguments(&[
                Question::Read(b"../canary".as_slice().into()),
                Question::Read(b"file".as_slice().into()),
            ])
        } else {
            Box::from([Box::from(match story {
                Story::Megabyte => b"megabyte".as_slice(),
                Story::SignalRunning => b"fork-live".as_slice(),
                Story::CloseExited | Story::SignalExited => b"fork-exit".as_slice(),
                Story::Reach | Story::ReachAbsent => unreachable!("probe arguments above"),
            })])
        };
        requests.push(Request::Spawn {
            owner: OWNER,
            spawn: Spawn {
                reach,
                root,
                dir: Box::from(if reached { b"granted".as_slice() } else { b".".as_slice() }),
                program: Box::from(program),
                args,
                env: Box::new([]),
                pipes: pipes.into_boxed_slice(),
            },
        });
        Self {
            io: Io::new(&limits),
            env: Env { now: Time::ZERO, wall: Wall::EPOCH, limits },
            story,
            root: Some(root),
            root_closing: false,
            child: None,
            pipes: Vec::with_capacity(2),
            ready: !real || story == Story::Megabyte,
            acted: false,
            lifecycle: Lifecycle::Running,
            ended: 0,
            pipe_closed: 0,
            output_bytes: 0,
            output_deliveries: 0,
            probe_bytes: Vec::new(),
            completions: Queue::with_capacity(32),
            submissions: Queue::with_capacity(32),
            events: Queue::uncapped(),
            requests,
        }
    }

    fn demand(&mut self, pipe: Token, read: Read) {
        self.requests.push(Request::Stream { stream: pipe, down: Down::Demand { read, room: 0 } });
    }

    fn observe(&mut self, event: Event) {
        match event {
            Event::Spawned { owner, child, pipes } => {
                assert_eq!(owner, OWNER);
                assert!(self.child.replace(child).is_none(), "one child admitted");
                self.pipes.extend(pipes.iter().copied());
                self.demand(pipes[0], Read::Arrived { max: 65_536 });
                if let Some(&stderr) = pipes.get(1) {
                    self.demand(stderr, Read::Line { max: 64 });
                }
            }
            Event::Exited { owner, .. } => {
                assert_eq!(owner, OWNER);
                assert_eq!(self.lifecycle, Lifecycle::Running, "one observed exit");
                self.lifecycle = Lifecycle::Exited;
            }
            Event::Stream { owner, up: Up::Bytes(bytes) } => {
                if self.pipes.first() == Some(&owner) {
                    if self.story == Story::Reach {
                        self.probe_bytes.extend_from_slice(&bytes);
                    } else {
                        assert_eq!(self.story, Story::Megabyte, "only the megabyte fixture or probe writes stdout");
                        for (offset, &byte) in bytes.iter().enumerate() {
                            assert_eq!(byte, u8::try_from((self.output_bytes + offset) % 256).expect("pattern byte"));
                        }
                    }
                    self.output_bytes += bytes.len();
                    self.output_deliveries += 1;
                    self.demand(owner, Read::Arrived { max: 65_536 });
                } else {
                    assert_eq!(self.pipes.get(1), Some(&owner), "only stderr carries readiness");
                    assert!(bytes.starts_with(b"descendant:") && bytes.ends_with(b"\n"));
                    self.ready = true;
                    self.demand(owner, Read::Line { max: 64 });
                }
            }
            Event::Stream { owner, up: Up::End } => {
                assert!(self.pipes.contains(&owner));
                self.ended = self.ended.checked_add(1).expect("two pipes");
                self.requests.push(Request::Close { entity: owner });
            }
            Event::Closed { owner } => {
                if owner == OWNER {
                    let expected = if self.story == Story::ReachAbsent { Lifecycle::Failed } else { Lifecycle::Exited };
                    assert_eq!(self.lifecycle, expected, "one child terminal follows exit or refusal");
                    assert_eq!(self.pipe_closed, u32::try_from(self.pipes.len()).expect("two pipes"));
                    self.lifecycle = Lifecycle::Closed;
                } else {
                    assert!(self.pipes.contains(&owner));
                    self.pipe_closed = self.pipe_closed.checked_add(1).expect("two pipes");
                }
            }
            Event::Failed { owner, error } => {
                assert_eq!(owner, OWNER);
                assert_eq!(self.story, Story::ReachAbsent);
                assert_eq!(error, skein_io::Error::Reach(skein_io::kernel::Unenforced::Absent));
                assert_eq!(self.lifecycle, Lifecycle::Running, "one failure before Closed");
                self.lifecycle = Lifecycle::Failed;
                self.acted = true;
            }
            Event::Stream { up: Up::Failed(_) | Up::Room, .. }
            | Event::Output { .. }
            | Event::Listening { .. }
            | Event::Accepted { .. }
            | Event::Connecting { .. }
            | Event::Connected { .. }
            | Event::Usage { .. }
            | Event::ChildUsage { .. }
            | Event::Resized
            | Event::Window { .. }
            | Event::Shutdown { .. } => panic!("unexpected process event: {event:?}"),
        }
    }

    fn act(&mut self) {
        if self.acted || !self.ready {
            return;
        }
        let Some(child) = self.child else { return };
        let request = match self.story {
            Story::SignalRunning => Request::Signal {
                child,
                signal: Signal::Kill,
                to: Target::Group,
                reason: skein_io::kernel::Reason::Unknown,
            },
            Story::SignalExited if self.lifecycle == Lifecycle::Exited => Request::Signal {
                child,
                signal: Signal::Kill,
                to: Target::Group,
                reason: skein_io::kernel::Reason::Unknown,
            },
            Story::CloseExited if self.lifecycle == Lifecycle::Exited => Request::Close { entity: child },
            Story::Megabyte if self.lifecycle == Lifecycle::Exited && self.pipe_closed == 2 => {
                Request::Close { entity: child }
            }
            Story::Reach if self.lifecycle == Lifecycle::Exited && self.pipe_closed == 1 => {
                Request::Close { entity: child }
            }
            Story::SignalExited | Story::CloseExited | Story::Megabyte | Story::Reach | Story::ReachAbsent => return,
        };
        self.acted = true;
        self.requests.push(request);
    }

    /// The referee checks exact exit, EOF and close counts, independent of internal phases.
    pub fn check(&self) -> Result<(), String> {
        if !self.acted || self.lifecycle != Lifecycle::Closed {
            return Err(format!("the child acted and closed: acted {}, lifecycle {:?}", self.acted, self.lifecycle));
        }
        if self.ended != u32::try_from(self.pipes.len()).expect("two pipes") {
            return Err(format!("every pipe has EOF: {} pipes, {} EOFs", self.pipes.len(), self.ended));
        }
        if self.pipe_closed != self.ended {
            return Err(format!("every ended pipe closed: {} EOFs, {} pipe closes", self.ended, self.pipe_closed));
        }
        if !self.is_empty() {
            return Err("the owner and io hold nothing".into());
        }
        if self.story == Story::Reach {
            use skein_fake_machine::probe::{self, Answer, Report};
            let expected =
                Report { answers: Box::new([Answer::Refused(skein_io::kernel::Error::Permission), Answer::Granted]) };
            if probe::decode(&self.probe_bytes) != Ok(expected) {
                return Err(format!("restricted probe report: {:?}", self.probe_bytes));
            }
        }
        if self.story == Story::Megabyte {
            if self.output_bytes != 1_048_576 {
                return Err(format!("a megabyte of output: {} bytes, expected 1048576", self.output_bytes));
            }
            if self.output_deliveries > 4_096 {
                return Err(format!(
                    "one delivery per 256 bytes or more: {} deliveries, at most 4096",
                    self.output_deliveries
                ));
            }
        }
        Ok(())
    }
}

impl Host for Process {
    fn iterate(&mut self, now: Time, wall: Wall) {
        self.env.now = now;
        self.env.wall = wall;
        while self.io.is_ready() {
            let before = self.mark(MAX_OUT_RESUME);
            skein_io::resume(&mut self.io, &self.env, &mut self.events, &mut self.submissions);
            self.within(before, MAX_OUT_RESUME);
        }
        while let Some(complete) = self.completions.pop() {
            if complete.op == ROOT_CLOSE {
                assert!(complete.result.is_ok());
                self.root_closing = false;
            } else {
                let before = self.mark(MAX_OUT_UP);
                skein_io::up(&mut self.io, &self.env, complete, &mut self.events, &mut self.submissions);
                self.within(before, MAX_OUT_UP);
            }
        }
        while self.io.is_due(now) {
            let before = self.mark(MAX_OUT_FIRE);
            skein_io::fire(&mut self.io, &self.env, &mut self.events, &mut self.submissions);
            self.within(before, MAX_OUT_FIRE);
        }
        while let Some(event) = self.events.pop() {
            self.observe(event);
        }
        self.act();
        while let Some(request) = self.requests.pop() {
            let before = self.mark(MAX_OUT_DOWN);
            skein_io::down(&mut self.io, &self.env, request, &mut self.submissions);
            self.within(before, MAX_OUT_DOWN);
        }
        self.io.reclaim();
        if self.io.is_empty()
            && self.lifecycle == Lifecycle::Closed
            && let Some(fd) = self.root.take()
        {
            self.root_closing = true;
            self.submissions.push(Submit { op: ROOT_CLOSE, kind: Op::Close { fd } });
        }
    }
    fn completions(&mut self) -> &mut Queue<Complete> {
        &mut self.completions
    }
    fn submissions(&mut self) -> &mut Queue<Submit> {
        &mut self.submissions
    }
    fn work_pending(&self, now: Time) -> bool {
        self.io.is_ready() || self.io.is_due(now) || !self.completions.is_empty() || !self.requests.is_empty()
    }
    fn next_mechanism_deadline(&self) -> Option<Time> {
        self.io.next_deadline()
    }

    fn next_policy_deadline(&self) -> Option<Time> {
        None
    }

    fn is_empty(&self) -> bool {
        self.lifecycle == Lifecycle::Closed
            && self.io.is_empty()
            && self.root.is_none()
            && !self.root_closing
            && self.completions.is_empty()
            && self.submissions.is_empty()
            && self.requests.is_empty()
    }
    fn operations(&self) -> u32 {
        skein_io::operations(&self.env.limits).expect("small io limits").checked_add(1).expect("one startup root")
    }
}

/// The process referee requires every actual pipe to end and the child to close.
#[derive(Debug, Default)]
pub struct Judge {
    passed: bool,
}
impl Referee<Process> for Judge {
    fn watch(&mut self, _now: Time, procs: &[Process]) -> Result<(), String> {
        if procs[0].is_empty() {
            procs[0].check()?;
            self.passed = true;
        }
        Ok(())
    }
    fn passed(&self) -> bool {
        self.passed
    }
}

/// The minimal fake machine behind the world's generic machine face.
#[derive(Debug)]
pub struct Machine(skein_fake_machine::Machine);
impl skein_world::Machine for Machine {
    fn step(&mut self, call: skein_sim::Call, answers: &mut Queue<skein_sim::Answer>) {
        skein_fake_machine::step(&mut self.0, call, answers);
    }
}

/// Runs the process story with the shared loop, exact kernel trace and memory checking available.
#[must_use]
pub fn run(seed: u64, config: Config, story: Story, memory: Memory) -> skein_world::Outcome<Process, Machine> {
    let mut machine = skein_fake_machine::Machine::new();
    let reached = story == Story::Reach || story == Story::ReachAbsent;
    let items = if reached {
        vec![
            skein_fake_machine::Item::directory(b"granted"),
            skein_fake_machine::Item::file(b"granted/file", b"data"),
            skein_fake_machine::Item::file(b"canary", b"canary"),
        ]
    } else {
        Vec::new()
    };
    let root = machine.lay(&items);
    if story == Story::ReachAbsent {
        machine.set_landlock(skein_fake_machine::Landlock::Absent);
    }
    let program = if reached { b"reach_probe".as_slice() } else { b"process_fixture".as_slice() };
    let mut world = World::new(seed, config, Judge::default(), memory).with_machine(Machine(machine));
    world.spawn_root(Handle::new(root.raw()), |root| Process::new(root, program, story, false));
    let outcome = world.run();
    outcome.procs[0].check().expect("the process story settled");
    outcome
}

/// Only completion latency changes the order in these process stories.
#[must_use]
pub fn chaos() -> Config {
    Config {
        faults: skein_sim::Faults { latency: 1000, latency_max: Duration::from_millis(2), ..skein_sim::Faults::NONE },
        ..Config::calm()
    }
}

#[cfg(test)]
mod tests {
    use super::{Judge, Lifecycle, Process, Story};
    use skein_io::kernel::Fd;
    use skein_lib::{Time, Token};
    use skein_world::Referee;

    fn terminal(ended: u32, pipe_closed: u32) -> Process {
        let mut process = Process::new(Fd::new(3), b"process_fixture", Story::SignalExited, false);
        process.root = None;
        process.lifecycle = Lifecycle::Closed;
        process.acted = true;
        process.pipes.push(Token::new(7));
        process.ended = ended;
        process.pipe_closed = pipe_closed;
        while process.requests.pop().is_some() {}
        process
    }

    #[test]
    fn the_referee_rejects_a_child_terminal_without_the_pipes_eof() {
        let finding = Judge::default().watch(Time::ZERO, &[terminal(0, 1)]).expect_err("missing pipe EOF");
        assert!(finding.contains("every pipe has EOF"), "{finding}");
        assert!(finding.contains("1 pipes, 0 EOFs"), "{finding}");
    }

    #[test]
    fn the_referee_rejects_a_child_terminal_before_its_pipe_closed() {
        let finding = Judge::default().watch(Time::ZERO, &[terminal(1, 0)]).expect_err("missing pipe close");
        assert!(finding.contains("every ended pipe closed"), "{finding}");
        assert!(finding.contains("1 EOFs, 0 pipe closes"), "{finding}");
    }

    #[test]
    fn the_referee_passes_only_after_the_whole_group_lifetime_settles() {
        let mut judge = Judge::default();
        assert!(!judge.passed());
        judge.watch(Time::ZERO, &[terminal(1, 1)]).expect("every pipe ended and closed");
        assert!(judge.passed());
    }
}
