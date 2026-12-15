//! Scripted parent and observation referee beside a hosted agent. The parent
//! knows channel bytes and kernel terminals, never agent state; the referee
//! reads those bytes and independent provider observations, including facts
//! decoded from the host's channel.
//! Scheduling, replay and process heaps belong to Skein (smith/docs/design/testing-tiers.md and smith/docs/design/testing.md, 3–5).
use crate::fake;
use smith_channel::Record;

mod coding;
mod orphan;
mod parts;
mod peer;
mod setup;
mod signals;
pub(crate) mod silence;

pub use coding::{CODING_LINES, CODING_OUTPUT, large_coding_write};
use peer::child_charter;
pub use peer::{TraceCase, long_child_answer};
pub(crate) use setup::{Mode, ParentOptions, Setup};
pub(crate) mod orders;
pub use orders::{Order, OrderSnapshot};
use skein_io::kernel::{self, Done, Fd, Op, Pipe, Spawn, Way};
use skein_lib::{Duration, Queue, Time, Token, Wall, bytes};
use skein_shell::Host;
use skein_world::{HostedProgram, Inherited, Memory, Outcome};

#[expect(clippy::struct_excessive_bools, reason = "independent kernel operations each own an in-flight bit")]
pub(crate) struct Parent {
    pub(crate) peer: skein_fake_channel::ScriptedPeer,
    completions: Queue<kernel::Complete>,
    submissions: Queue<kernel::Submit>,
    input: Option<Fd>,
    output: Option<Fd>,
    error: Option<Fd>,
    pidfd: Option<Fd>,
    reading: Option<Token>,
    loss: Option<orphan::Loss>,
    abandon_output: bool,
    exited_at: Option<Time>,
    writing_end_at_exit: bool,
    error_reading: bool,
    writing: bool,
    pending: Option<(Box<[u8]>, u32)>,
    pub(crate) status: Option<kernel::Exit>,
    signal: u32,
    signalled: u32,
    hang_up: bool,
    hold_channel: bool,
    silence: Option<silence::Host>,
    pub(crate) errors: Vec<u8>,
    closing: u32,
    next: u64,
    acknowledge_turns: bool,
    acknowledged: u32,
    parts: Option<parts::Host>,
    frames_at_release: usize,
    refreshing: Option<smith_channel::GrantValue>,
    pub(crate) cancel_pending: bool,
    cancel_written: bool,
    pub(crate) program_host_answers: Option<usize>,
    pub(crate) program_model: Option<smith_charter::Llm>,
    pub(crate) program_message: bool,
    order_messages_written: usize,
    coding_deliveries: Option<usize>,
    pub(crate) program_messages: std::collections::VecDeque<skein_channel::Frame>,
}

impl Parent {
    pub(crate) fn new(root: Fd, charter: &[u8], value: &smith_channel::GrantValue, options: ParentOptions<'_>) -> Self {
        let ParentOptions { hang_up, window, message, live, setup, parts_after } = options;
        let Setup { tracing, provider, output, mode, .. } = setup;
        let environment = matches!(mode, Mode::Environment);
        let mut peer = if matches!(tracing, Some((TraceCase::StoppedReasoning, _))) {
            crate::host_with_limits(crate::reasoning_configuration().limits.channel)
        } else if output > 0 {
            crate::host_with_limits(
                crate::configuration_output(provider == skein_llm::Provider::Anthropic, output).limits.channel,
            )
        } else {
            crate::host()
        };
        if !hang_up {
            let start = crate::start_workspace_message(
                charter,
                window,
                environment || matches!(tracing, Some((TraceCase::StoppedReasoning, _))),
                message,
                value,
                live,
            );
            peer.play(crate::wire::edit_start(&start, |start| start.tell_parts = parts_after.is_some()));
        }
        let mut parent = Self {
            peer,
            completions: Queue::with_capacity(16),
            submissions: Queue::with_capacity(16),
            input: None,
            output: None,
            error: None,
            pidfd: None,
            reading: None,
            loss: None,
            abandon_output: false,
            exited_at: None,
            writing_end_at_exit: false,
            error_reading: false,
            writing: false,
            pending: None,
            status: None,
            signal: 0,
            signalled: 0,
            hang_up,
            hold_channel: false,
            silence: None,
            errors: Vec::new(),
            closing: 0,
            next: 0,
            acknowledge_turns: parts_after.is_some() || matches!(tracing, Some((TraceCase::StoppedReasoning, _))),
            acknowledged: 0,
            parts: parts_after.map(parts::Host::new),
            frames_at_release: 0,
            refreshing: None,
            cancel_pending: false,
            cancel_written: false,
            program_host_answers: None,
            program_model: None,
            program_message: false,
            order_messages_written: 0,
            coding_deliveries: None,
            program_messages: std::collections::VecDeque::new(),
        };
        parent.submit(Op::Spawn {
            spawn: Box::new(Spawn {
                reach: None,
                program: b"smith".as_slice().into(),
                args: setup.arguments(),
                env: Box::new([]),
                root,
                dir: Box::new([]),
                pipes: Box::new([
                    Pipe { child: 0, way: Way::In, parent: None },
                    Pipe { child: 1, way: Way::Out, parent: None },
                    Pipe { child: 2, way: Way::Out, parent: None },
                ]),
            }),
        });
        parent
    }

    pub(crate) fn give_environment(&mut self, environment: &[&[u8]]) {
        let mut startup = self.submissions.pop().expect("parent spawn");
        let Op::Spawn { spawn } = &mut startup.kind else { panic!("initial spawn") };
        spawn.env = environment.iter().map(|entry| Box::from(*entry)).collect();
        self.submissions.push(startup);
    }

    pub(crate) fn dump_to(&mut self, settings: &DumpSettings) {
        let mut startup = self.submissions.pop().expect("parent spawn");
        let Op::Spawn { spawn } = &mut startup.kind else { panic!("initial spawn") };
        let mut args = spawn.args.to_vec();
        args.push(serde_json::to_vec(settings).expect("dump settings").into());
        spawn.args = args.into();
        self.submissions.push(startup);
    }

    pub(crate) fn program_arguments(
        &mut self,
        arguments: Box<[Box<[u8]>]>,
        refresh: Option<smith_channel::GrantValue>,
    ) {
        let mut startup = self.submissions.pop().expect("parent's initial spawn");
        let Op::Spawn { spawn } = &mut startup.kind else { panic!("initial operation is Spawn") };
        spawn.args = arguments;
        self.submissions.push(startup);
        self.refreshing = refresh;
    }

    fn submit(&mut self, kind: Op) {
        self.next = self.next.checked_add(1).expect("finite parent tokens");
        self.submissions.push(kernel::Submit { op: Token::new(self.next), kind });
    }

    fn close(&mut self, fd: Fd) {
        self.closing = self.closing.checked_add(1).expect("five parent descriptors");
        self.submit(Op::Close { fd });
    }

    fn acknowledge(&mut self, now: Time) {
        if let Some(parts) = &mut self.parts {
            parts.acknowledge(now, &mut self.peer);
        }
        if self.admitted()
            && let Some(value) = self.refreshing.take()
        {
            self.peer.play(crate::grants::refresh(value));
        }
        if self.acknowledge_turns {
            let turns: Vec<_> = self
                .peer
                .observed()
                .iter()
                .filter(|frame| frame.kind == 0x0109)
                .map(|frame| {
                    smith_channel::Turn::decode(&smith_channel::CEILINGS, &mut skein_lib::Reader::new(&frame.body))
                        .expect("told turn")
                        .number
                })
                .filter(|number| *number > self.acknowledged)
                .collect();
            for number in turns {
                self.peer.play(crate::acknowledge(number));
                self.acknowledged = number;
            }
        }
    }

    fn answered(&self) -> bool {
        self.peer.observed().iter().any(|frame| frame.kind == 0x0110)
    }
    fn admitted(&self) -> bool {
        self.peer.observed().iter().any(|frame| frame.kind == 0x0106)
    }

    #[expect(clippy::too_many_lines, reason = "the complete kernel dispatch stays together")]
    fn completed(&mut self, now: Time, complete: kernel::Complete) {
        match complete.kind {
            Op::Spawn { spawn } => {
                let Ok(Done::Spawned { pidfd, .. }) = complete.result else { panic!("hosted startup failed") };
                self.close(spawn.root);
                self.pidfd = Some(pidfd);
                self.input = spawn.pipes[0].parent;
                if self.hang_up {
                    let input = self.input.take().expect("child input");
                    self.close(input);
                }
                self.output = spawn.pipes[1].parent;
                self.error = spawn.pipes[2].parent;
                self.submit(Op::Wait { pidfd, reap: false });
            }
            Op::Wait { pidfd, reap } => {
                let Ok(Done::Exit(status)) = complete.result else { panic!("agent wait failed") };
                if reap {
                    assert_eq!(self.status, Some(status), "reap preserves observed exit");
                    let pidfd = self.pidfd.take().expect("live child pidfd");
                    self.close(pidfd);
                } else {
                    self.status = Some(status);
                    self.exited_at = Some(now);
                    self.writing_end_at_exit = self.input.is_some();
                    self.submit(Op::Wait { pidfd, reap: true });
                }
            }
            Op::PipeRead { fd, buf } => {
                let error = self.error == Some(fd);
                if error {
                    self.error_reading = false;
                } else {
                    self.reading = None;
                }
                let count = match complete.result {
                    Ok(Done::Count(count)) => count,
                    Err(kernel::Error::Cancelled) if !error && self.loss.is_some() => return,
                    result => panic!("agent read failed: {result:?}"),
                };
                if count == 0 {
                    if error {
                        self.error = None;
                    } else {
                        self.output = None;
                    }
                    self.close(fd);
                } else {
                    let bytes = &buf[..usize::try_from(count).expect("read count")];
                    if error {
                        self.errors.extend_from_slice(bytes);
                    } else if self.status.is_none() || !self.silence.as_ref().is_some_and(|host| host.stopped) {
                        self.peer.feed(bytes).expect("valid channel");
                    }
                    // A silent reader drains to EOF only after the exit, discarding the truncated tail.
                }
            }
            Op::PipeWrite { bytes, from, .. } => {
                self.writing = false;
                let count = match complete.result {
                    Ok(Done::Count(count)) => count,
                    Err(kernel::Error::BrokenPipe) if self.acknowledge_turns && bytes.get(..2) == Some(&[1, 3]) => {
                        // The final turn's ACK can meet input close before the answer is read.
                        if let Some(fd) = self.input.take() {
                            self.close(fd);
                        }
                        return;
                    }
                    _ => panic!("agent write failed"),
                };
                let offset = from.checked_add(count).expect("bounded frame offset");
                if usize::try_from(offset).expect("offset") == bytes.len() && bytes.get(..2) == Some(&[1, 1]) {
                    self.order_messages_written += 1;
                }
                if usize::try_from(offset).expect("offset") == bytes.len() && bytes.get(..2) == Some(&[1, 5]) {
                    self.cancel_written = true;
                }
                self.pending =
                    if usize::try_from(offset).expect("offset") == bytes.len() { None } else { Some((bytes, offset)) };
            }
            Op::Cancel { .. } => {}
            Op::Close { .. } => {
                assert!(complete.result.is_ok(), "parent close succeeds");
                self.closing = self.closing.checked_sub(1).expect("submitted close");
            }
            Op::Signal { .. } => {
                assert!(complete.result.is_ok(), "live child signal succeeds");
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
            | Op::Lock { .. }
            | Op::Append { .. }
            | Op::Read { .. }
            | Op::Write { .. }
            | Op::Truncate { .. }
            | Op::Sync { .. }
            | Op::Stat { .. }
            | Op::HardLink { .. }
            | Op::ReadLink { .. }
            | Op::Rename { .. }
            | Op::Remove { .. }
            | Op::MakeDirectory { .. }
            | Op::List { .. }
            | Op::ReapWithUsage { .. }
            | Op::ReadSignal { .. }
            | Op::Window { .. }
            | Op::Usage => unreachable!("scripted parent owns only process pipes"),
        }
    }
}

impl Host for Parent {
    fn iterate(&mut self, now: Time, _wall: Wall) {
        if self.program_message {
            self.program_message = false;
            let message = self.program_messages.pop_front().unwrap_or_else(crate::program_world::message);
            self.peer.play(message);
        }
        if self.cancel_pending {
            self.cancel_pending = false;
            self.peer.play(crate::program_world::cancel());
        }
        while let Some(complete) = self.completions.pop() {
            self.completed(now, complete);
        }
        if let Some(host) = &mut self.silence {
            host.step(now, &mut self.peer, self.status.is_some());
        }
        if !self.silence.as_ref().is_some_and(silence::Host::withholds) {
            crate::program_world::answer_host(self);
            coding::answer_delivery(self);
            self.acknowledge(now);
        }
        for _ in self.signalled..self.signal {
            self.signalled = self.signalled.checked_add(1).expect("finite requested signals");
            self.submit(Op::Signal {
                pidfd: self.pidfd.expect("admitted child"),
                to: kernel::Target::Child,
                signal: kernel::Signal::Terminate,
                reason: skein_io::kernel::Reason::Unknown,
            });
        }
        if self.reading.is_none()
            && (self.status.is_some() || !self.silence.as_ref().is_some_and(|host| host.stopped))
            && let Some(fd) = self.output
        {
            if self.loss.is_some() {
                self.output = None;
                self.abandon_output = true;
            } else {
                self.submit(Op::PipeRead { fd, buf: bytes::zeroed(4096) });
                self.reading = Some(Token::new(self.next));
            }
        }
        if !self.error_reading
            && let Some(fd) = self.error
        {
            self.error_reading = true;
            self.submit(Op::PipeRead { fd, buf: bytes::zeroed(256) });
        }
        if self.input.is_some() && self.pending.is_none() && !self.writing {
            self.pending = self.peer.pop_output().map(|bytes| (bytes, 0));
        }
        if !self.writing
            && let Some((bytes, from)) = self.pending.take()
        {
            self.writing = true;
            self.submit(Op::PipeWrite { fd: self.input.expect("child stdin"), bytes, from });
        }
        if (self.status.is_some() || (self.answered() && !self.hold_channel))
            && !self.writing
            && self.pending.is_none()
            && let Some(fd) = self.input.take()
        {
            self.close(fd);
        }
    }
    fn completions(&mut self) -> &mut Queue<kernel::Complete> {
        &mut self.completions
    }
    fn submissions(&mut self) -> &mut Queue<kernel::Submit> {
        &mut self.submissions
    }
    fn work_pending(&self, now: Time) -> bool {
        self.next_policy_deadline().is_some_and(|at| at <= now)
            || !self.completions.is_empty()
            || !self.submissions.is_empty()
            || self.program_message
            || self.cancel_pending
            || (self.signal > self.signalled)
            || (self.output.is_some()
                && self.reading.is_none()
                && (self.status.is_some() || !self.silence.as_ref().is_some_and(|host| host.stopped)))
            || (self.error.is_some() && !self.error_reading)
            || (self.pending.is_some() && !self.writing)
    }
    fn next_mechanism_deadline(&self) -> Option<Time> {
        None
    }
    fn next_policy_deadline(&self) -> Option<Time> {
        skein_lib::earliest(
            self.parts.as_ref().and_then(parts::Host::deadline),
            self.silence.as_ref().and_then(silence::Host::deadline),
        )
    }
    fn is_empty(&self) -> bool {
        self.status.is_some()
            && self.input.is_none()
            && self.output.is_none()
            && self.error.is_none()
            && self.pidfd.is_none()
            && self.closing == 0
            && self.submissions.is_empty()
            && self.completions.is_empty()
    }
    fn operations(&self) -> u32 {
        16
    }
}

#[derive(Clone, Copy)]
struct ReleaseName {
    bytes: [u8; 64],
    length: usize,
}

impl ReleaseName {
    fn new(name: &[u8]) -> Self {
        let mut bytes = [0; 64];
        bytes.get_mut(..name.len()).expect("hold-name bound").copy_from_slice(name);
        Self { bytes, length: name.len() }
    }
}

enum Proc {
    Parent(Box<Parent>),
    Agent(Box<skein_world::PipeHost<smith_agent_shell::Agent>>, crate::AgentErrors),
    Peer(Box<skein_fake_peers::llm::Peer>, Option<ReleaseName>),
    Tracing(Box<crate::tracing::Tracing>),
}
impl Proc {
    fn host(&self) -> &dyn Host {
        match self {
            Self::Parent(p) => p.as_ref(),
            Self::Agent(p, _) => p.as_ref(),
            Self::Peer(p, _) => p.as_ref(),
            Self::Tracing(p) => p.as_ref(),
        }
    }
    fn host_mut(&mut self) -> &mut dyn Host {
        match self {
            Self::Parent(p) => p.as_mut(),
            Self::Agent(p, _) => p.as_mut(),
            Self::Peer(p, _) => p.as_mut(),
            Self::Tracing(p) => p.as_mut(),
        }
    }
}
impl Host for Proc {
    fn drain(&mut self) {
        self.host_mut().drain();
    }

    fn iterate(&mut self, now: Time, wall: Wall) {
        if let Self::Peer(peer, pending) = self
            && let Some(name) = pending.take()
        {
            peer.release(&name.bytes[..name.length]).expect("named release fits the peer");
        }
        self.host_mut().iterate(now, wall);
    }
    fn completions(&mut self) -> &mut Queue<kernel::Complete> {
        self.host_mut().completions()
    }
    fn submissions(&mut self) -> &mut Queue<kernel::Submit> {
        self.host_mut().submissions()
    }
    fn work_pending(&self, now: Time) -> bool {
        matches!(self, Self::Peer(_, Some(_))) || self.host().work_pending(now)
    }
    fn next_mechanism_deadline(&self) -> Option<Time> {
        self.host().next_mechanism_deadline()
    }
    fn next_policy_deadline(&self) -> Option<Time> {
        self.host().next_policy_deadline()
    }
    fn is_empty(&self) -> bool {
        self.host().is_empty()
    }
    fn exit(&self) -> Option<kernel::Exit> {
        self.host().exit()
    }
    fn operations(&self) -> u32 {
        self.host().operations()
    }
}
fn agent_configuration(setup: Setup) -> smith_agent_service::Config {
    let mut configuration = if setup.tracing.is_some() {
        if setup.output > 0 {
            crate::configuration_output(setup.provider == skein_llm::Provider::Anthropic, setup.output)
        } else if matches!(setup.tracing, Some((TraceCase::StoppedReasoning, _))) {
            crate::reasoning_configuration()
        } else {
            crate::configuration_for(setup.provider)
        }
    } else {
        match setup.mode {
            Mode::Coding => coding::configuration(),
            Mode::Ordinary | Mode::Environment | Mode::Roots => crate::configuration_for(setup.provider),
        }
    };
    match setup.mode {
        Mode::Environment => {
            configuration.limits.machine.env_bytes = 128;
            configuration.environment = smith_protocol_machine::Environment::encode(
                &[
                    smith_protocol_machine::Variable {
                        name: b"BUILD_FLAG".as_slice().into(),
                        value: b"configured=value".as_slice().into(),
                    },
                    smith_protocol_machine::Variable { name: b"EMPTY".as_slice().into(), value: Box::new([]) },
                    smith_protocol_machine::Variable {
                        name: b"HOME".as_slice().into(),
                        value: b"/h".as_slice().into(),
                    },
                    smith_protocol_machine::Variable {
                        name: b"PATH".as_slice().into(),
                        value: b"/usr/bin".as_slice().into(),
                    },
                ],
                &configuration.limits.machine,
            )
            .expect("configured command environment");
        }
        Mode::Roots => configuration.limits.machine.file_bytes = configuration.limits.domain.session.tools.file_bytes,
        Mode::Ordinary | Mode::Coding => {}
    }
    if let Some((case, frames)) = setup.tracing {
        if case == TraceCase::ThreeChildren {
            configuration.limits.llm.connection.connections = 3;
            configuration.limits.llm.connection.calls = 3;
            configuration.limits.llm.connection.per_endpoint = 3;
        }
        configuration.limits.channel.channel.output_frames = frames;
        if setup.order_requests {
            configuration.limits.io.sends = orders::OUTPUT_SENDS;
            configuration.limits.llm.connection.io.sends = orders::OUTPUT_SENDS;
        }
    }
    if setup.without_rg {
        configuration.rg = None;
    }
    configuration
}

fn make(spawn: &Spawn, inherited: &Inherited) -> Proc {
    let setup = Setup::read(spawn);
    let configuration = agent_configuration(setup);
    if setup.tracing.is_some() {
        Proc::Tracing(Box::new(crate::tracing::Tracing::new(
            configuration,
            inherited,
            setup.capture,
            setup.watch_channel,
        )))
    } else {
        let fd = inherited.pipes.iter().find(|(child, _)| *child == 2).expect("stderr").1;
        let (errors, capture) = crate::AgentErrors::pipe(fd);
        let mut agent = crate::configured(configuration, 7, inherited, errors.clone(), spawn);
        dump_agent(&mut agent, spawn);
        Proc::Agent(Box::new(capture.host(agent)), errors)
    }
}

fn unused_roots(_spawn: &Spawn) -> Vec<skein_world::StartupRoot> {
    let roots: Vec<_> = [b"unused-a", b"unused-b"]
        .into_iter()
        .map(|name| skein_world::StartupRoot {
            name: name.as_slice().into(),
            path: [b"/", name.as_slice()].concat().into(),
        })
        .collect();
    roots
}

struct Spawned {
    program: Box<[u8]>,
    environment: Box<[Box<[u8]>]>,
}

struct Machine {
    files: skein_fake_machine::Machine,
    spawns: Vec<Spawned>,
    next_root: u32,
    trace_root: Option<u32>,
    problem_file: bool,
    coding: bool,
    hold_command: bool,
    checked_files: Vec<Vec<u8>>,
}
impl skein_world::Machine for Machine {
    fn open_root(&mut self, path: &[u8]) -> Result<skein_sim::Handle, kernel::Error> {
        assert!(matches!(path, b"/unused-a" | b"/unused-b" | b"event-trace"), "scenario startup roots");
        if path == b"event-trace" {
            self.trace_root = Some(self.next_root);
        }
        self.next_root += 1;
        let items = if self.coding && path == b"/unused-a" {
            coding::files()
        } else if self.problem_file && path == b"/unused-a" {
            vec![skein_fake_machine::Item::file(b"problem.txt", b"problem")]
        } else {
            Vec::new()
        };
        Ok(skein_sim::Handle::new(self.files.lay(&items).raw()))
    }

    fn close_root(&mut self, root: skein_sim::Handle) {
        self.files.close(skein_fake_machine::Opened::new(root.raw()));
    }

    fn open_append(
        &mut self,
        root: skein_sim::Handle,
        path: &[u8],
        mode: u32,
    ) -> Result<skein_sim::Handle, kernel::Error> {
        self.files
            .open(skein_fake_machine::Opened::new(root.raw()), path, skein_fake_machine::How::Append { mode })
            .map(|file| skein_sim::Handle::new(file.raw()))
            .map_err(skein_fake_machine::kernel_error)
    }

    fn step(&mut self, call: skein_sim::Call, answers: &mut Queue<skein_sim::Answer>) {
        if let skein_sim::Ask::Spawn { reach: Some(_), .. } = &call.ask {
            answers.push(skein_sim::Answer {
                ticket: call.ticket,
                result: Err(kernel::Error::Reach(kernel::Unenforced::Unsupported)),
            });
            return;
        }
        if self.coding && coding::check(self, &call, answers) {
            return;
        }
        if let skein_sim::Ask::Spawn { program, env, .. } = &call.ask {
            self.spawns.push(Spawned { program: program.clone(), environment: env.clone() });
            if program.as_ref() == b"/bin/sh" {
                answers.push(skein_sim::Answer {
                    ticket: call.ticket,
                    result: Ok(skein_sim::Reply::Program(if self.hold_command {
                        skein_sim::Program::Fork { exit_leader: false }
                    } else {
                        skein_sim::Program::Exit(0)
                    })),
                });
                return;
            }
        }
        skein_fake_machine::step(&mut self.files, call, answers);
    }
}

// Reads the closed append file; no service or simulator decision is consulted.
fn read_records(machine: &mut Machine) -> (Vec<smith_events::Record>, Box<[u8]>) {
    let mut records = Vec::new();
    let mut seen = Box::new([]) as Box<[u8]>;
    if let Some(index) = machine.trace_root {
        let root = machine.files.reopen_root(index);
        let file = machine
            .files
            .open(root, b"events.jsonl", skein_fake_machine::How::ReadNoFollow)
            .expect("settled trace exists");
        let size = u32::try_from(machine.files.stat(file).size).expect("finite trace bytes");
        let bytes = machine.files.read(file, 0, size).expect("read trace file");
        machine.files.close(file);
        machine.files.close(root);
        let events = crate::tracing::event_limits(&crate::limits());
        records = crate::events::read(&bytes, &events);
        seen = bytes.into();
    }
    (records, seen)
}

#[derive(Debug)]
struct Terminal {
    hang_up: bool,
    by: Time,
}
impl skein_world::Expectation<Proc> for Terminal {
    fn check(&self, _now: Time, procs: &[Proc]) -> Result<bool, String> {
        let parent = procs.iter().find_map(|p| if let Proc::Parent(p) = p { Some(p) } else { None }).expect("parent");
        let answers = parent.peer.observed().iter().filter(|frame| frame.kind == 0x0110).count();
        if answers > 1 {
            return Err("more than one Answer".into());
        }
        Ok(if self.hang_up {
            answers == 0 && parent.status == Some(kernel::Exit::Code(1))
        } else {
            answers == 1 && parent.status == Some(kernel::Exit::Code(0))
        })
    }
    fn deadline(&self) -> Time {
        self.by
    }
}
#[derive(Clone, Copy)]
enum HangUp {
    Never,
    BeforeStart,
    MidCall,
    Live,
    Command,
    Waiting,
    ReadEnd,
}

#[derive(Clone)]
struct Release {
    name: Box<[u8]>,
    queries: usize,
    after: Duration,
    at: Option<Time>,
    released: bool,
}

#[derive(Clone, Copy)]
enum CredentialStory {
    Ordinary,
    Supplied,
    Refresh,
}

struct Referee {
    finding: Option<String>,
    release: Option<Release>,
    cancel: bool,
    signal_plan: signals::Plan,
    provider_rejected: bool,
    after_answer: u32,
    hang_up: HangUp,
    reviewed: usize,
    admitted_facts: usize,
    answer_facts: usize,
    full_completion: bool,
    tracing: Option<(TraceCase, u32)>,
    maximum_queries: usize,
    credential_story: CredentialStory,
    start_refusal: Option<smith_channel::InvalidStart>,
    orders: Option<orders::Referee>,
    expected: skein_world::Expectations<Proc, Terminal>,
}
impl Referee {
    fn act_checked(&mut self, now: Time, procs: &mut [Proc]) -> Result<(), String> {
        if let Some(orders) = &mut self.orders {
            orders.act(now, procs)?;
        }
        let mut release = None;
        if let Some(waiting) = &mut self.release {
            let queries = procs
                .iter()
                .find_map(|proc| match proc {
                    Proc::Peer(peer, _) => Some(fake::queries(peer).count()),
                    Proc::Parent(_) | Proc::Agent(..) | Proc::Tracing(_) => None,
                })
                .unwrap_or(0);
            if queries >= waiting.queries && waiting.at.is_none() {
                waiting.at = Some(now.saturating_add(waiting.after));
            }
            if !waiting.released && waiting.at.is_some_and(|at| at <= now) {
                waiting.released = true;
                release = Some(waiting.name.as_ref());
            }
        }
        let admitted = procs.iter().any(|p| matches!(p, Proc::Parent(parent) if parent.admitted()));
        let exited = procs.iter().any(|p| matches!(p, Proc::Parent(parent) if parent.status.is_some()));
        let queries = procs
            .iter()
            .find_map(|p| match p {
                Proc::Peer(peer, _) => Some(fake::queries(peer).count()),
                Proc::Parent(_) | Proc::Agent(..) | Proc::Tracing(_) => None,
            })
            .unwrap_or(0);
        let calling = queries > 0;
        let command = procs.iter().any(|p| matches!(p, Proc::Tracing(trace) if trace.command_spawned));
        for proc in procs {
            match proc {
                Proc::Parent(parent) => {
                    if release.is_some() {
                        parent.frames_at_release = parent.peer.observed().len();
                    }
                    if matches!(self.hang_up, HangUp::MidCall)
                        && self.signal_plan.word != signals::Word::HangUp
                        && calling
                        && let Some(input) = parent.input.take()
                    {
                        parent.close(input);
                    }
                    if parent.loss.is_none() && orphan::reached(self.hang_up, parent, command) {
                        parent.lose_host(now, queries, matches!(self.hang_up, HangUp::ReadEnd));
                    }
                    if self.cancel && self.signal_plan.count == 0 && admitted {
                        parent.signal = parent.signal.max(1);
                        if parent.peer.observed().iter().any(|frame| frame.kind == smith_channel::kind::SIGNALLED) {
                            self.signal_plan.word = signals::Word::Cancel;
                        }
                    }
                    self.signal_plan.act(parent, calling);
                    if parent.answered() && parent.status.is_none() {
                        parent.signal = parent.signal.max(self.after_answer);
                    }
                }
                Proc::Peer(peer, pending) => {
                    if let Some(name) = release {
                        *pending = Some(ReleaseName::new(name));
                    }
                    if exited {
                        if matches!(self.hang_up, HangUp::Live | HangUp::ReadEnd) && peer.is_held(orphan::HELD_ANSWER) {
                            *pending = Some(ReleaseName::new(orphan::HELD_ANSWER));
                        }
                        peer.shutdown();
                    }
                }
                Proc::Agent(_, _) | Proc::Tracing(_) => {}
            }
        }
        Ok(())
    }
}

impl skein_world::Referee<Proc> for Referee {
    fn act(&mut self, now: Time, procs: &mut [Proc]) {
        if self.finding.is_none() {
            self.finding = self.act_checked(now, procs).err();
        }
    }
    #[expect(clippy::too_many_lines, reason = "the ordered channel and provider checks return their first finding")]
    fn watch(&mut self, now: Time, procs: &[Proc]) -> Result<(), String> {
        if let Some(why) = &self.finding {
            return Err(why.clone());
        }
        let parent = procs.iter().find_map(|p| if let Proc::Parent(p) = p { Some(p) } else { None }).ok_or("parent")?;
        let answers = parent.peer.observed().iter().filter(|frame| frame.kind == 0x0110).count();
        if answers > 1 {
            return Err(String::from("one Answer for one Start"));
        }
        if parent.peer.observed().iter().filter(|frame| frame.kind == 0x0106).count() > 1 {
            return Err(String::from("one admission for one Start"));
        }
        let peer = procs.iter().find_map(|p| if let Proc::Peer(p, _) = p { Some(p) } else { None }).ok_or("peer")?;
        if fake::queries(peer).count() > self.maximum_queries {
            return Err(String::from("bounded completion scenario"));
        }
        let entrance_refused = self.start_refusal.is_some()
            || (matches!(self.credential_story, CredentialStory::Supplied) && !parent.admitted())
            || matches!(self.tracing, Some((TraceCase::Refused, _)));
        if matches!(self.hang_up, HangUp::Never)
            && parent.status.is_some()
            && !parent.silence.as_ref().is_some_and(silence::Host::expects_failure)
        {
            if entrance_refused {
                if parent.admitted() {
                    return Err(String::from("an entrance refusal has no admission"));
                }
            } else if !parent.admitted() {
                return Err(format!("the host observed admission; answer={:?}", parent.peer.observed()));
            }
            let peer =
                procs.iter().find_map(|p| if let Proc::Peer(p, _) = p { Some(p) } else { None }).ok_or("peer")?;
            if matches!(self.tracing, Some((TraceCase::Parked, _))) {
                if fake::queries(peer).count() != 0 {
                    return Err(format!(
                        "empty zero-waiting work parks without a provider request\nleft: {:?}\nright: {:?}",
                        fake::queries(peer).count(),
                        0
                    ));
                }
            } else if self.provider_rejected || matches!(self.tracing, Some((TraceCase::ProviderRejected, _))) {
                if !(fake::context_rejected(peer)) {
                    return Err(String::from("the independent provider rejected the request"));
                }
            } else if !self.cancel
                && !matches!(self.credential_story, CredentialStory::Refresh)
                && !entrance_refused
                && !(fake::replied(peer))
            {
                return Err(String::from("provider answered before agent exit"));
            }
        }
        for frame in parent.peer.observed().get(self.reviewed..).ok_or("channel observations only grow")? {
            if frame.kind == 0x010f {
                let fact =
                    smith_channel::Fact::decode(&smith_channel::CEILINGS, &mut skein_lib::Reader::new(&frame.body))
                        .map_err(|_| String::from("host's validated Fact"))?;
                match &fact.kind {
                    smith_channel::FactKind::Admitted => self.admitted_facts += 1,
                    smith_channel::FactKind::Ended => self.answer_facts += 1,
                    smith_channel::FactKind::LlmFinished => {
                        if self.full_completion
                            && fact.count != u64::from(crate::limits().llm.translation.client.output_items)
                        {
                            return Err(format!(
                                "all maximum provider parts decoded\nleft: {:?}\nright: {:?}",
                                fact.count,
                                u64::from(crate::limits().llm.translation.client.output_items)
                            ));
                        }
                    }
                    smith_channel::FactKind::LlmStarted
                    | smith_channel::FactKind::LlmRetried
                    | smith_channel::FactKind::ToolStarted
                    | smith_channel::FactKind::ToolFinished
                    | smith_channel::FactKind::CheckStarted
                    | smith_channel::FactKind::CheckFinished
                    | smith_channel::FactKind::TextArrived => {}
                }
            }
        }
        if parent.is_empty() {
            for proc in procs {
                if let Proc::Agent(agent, errors) = proc {
                    if agent.failure().is_some() {
                        return Err(String::from("diagnostic pipe succeeds"));
                    }
                    if parent.errors != errors.bytes() {
                        return Err(format!(
                            "the parent receives exactly the shipped writer's bytes\nleft: {:?}\nright: {:?}",
                            parent.errors,
                            errors.bytes()
                        ));
                    }
                }
            }
        }
        self.reviewed = parent.peer.observed().len();
        if !(self.admitted_facts <= 1 && self.answer_facts <= 1) {
            return Err(String::from("one fact terminal per activation"));
        }
        if matches!(self.hang_up, HangUp::Never)
            && parent.status.is_some()
            && self.tracing.is_none()
            && !entrance_refused
            && parent.peer.observed().iter().filter(|frame| frame.kind == 0x0106).count() != 1
        {
            return Err(format!(
                "the reliable admission frame agrees with the host; its fact projection is best effort\nleft: {:?}\nright: {:?}",
                parent.peer.observed().iter().filter(|frame| frame.kind == 0x0106).count(),
                1
            ));
        }
        self.expected.check(now, procs)
    }
    fn next_deadline(&self) -> Option<Time> {
        let release = self.release.as_ref().filter(|release| !release.released).and_then(|release| release.at);
        self.expected
            .next_deadline()
            .into_iter()
            .chain(release)
            .chain(self.orders.as_ref().and_then(orders::Referee::deadline))
            .min()
    }
    fn overdue(&self, now: Time) -> Option<String> {
        self.expected.overdue(now)
    }
    fn passed(&self) -> bool {
        self.finding.is_none() && (self.expected.passed())
    }
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "independent cancellation, hangup, completion and environment scenarios"
)]
pub struct World {
    seed: u64,
    setup: Setup,
    provider_rejected: bool,
    charter: Box<[u8]>,
    cancel: bool,
    signal_plan: signals::Plan,
    after_answer: u32,
    hang_up: HangUp,
    hold_channel: bool,
    silence: Option<silence::Plan>,
    memory: Memory,
    full_completion: bool,
    outcome: Option<Outcome<Proc, Machine>>,
    window: u32,
    parts_after: Option<Duration>,
    environment: bool,
    own_environment: &'static [&'static [u8]],
    records: Vec<smith_events::Record>,
    trace_bytes: Box<[u8]>,
    message: Option<smith_channel::Message>,
    anthropic: bool,
    private_grant: bool,
    grant: Option<smith_channel::GrantValue>,
    refreshing: Option<smith_channel::GrantValue>,
    openai: bool,
    live: Option<smith_channel::LiveAsk>,
    script: Option<Box<[skein_fake_llm_domain::api::Turn]>>,
    release: Option<Release>,
    saved_window: Option<Vec<Box<[u8]>>>,
    root_path: Option<Box<[u8]>>,
    start_refusal: Option<smith_channel::InvalidStart>,
    order: Option<Order>,
    coding: bool,
    dumps: Option<DumpSettings>,
}
impl World {
    /// Enables real filesystem capture while the rest of the world stays simulated.
    pub fn dump_to(&mut self, directory: std::path::PathBuf, bound: u64) {
        self.dumps = Some(DumpSettings { directory, bound });
    }

    /// Bodies read by the independent provider, in order.
    #[must_use]
    pub fn bodies(&self) -> &[Box<[u8]>] {
        self.peer().bodies()
    }

    /// Hold one real output completion while the parent sends Message entrances.
    pub fn order_pressure(&mut self, order: Order) {
        self.observe_facts(TraceCase::Failed, orders::OUTPUT_FRAMES);
        self.order = Some(order);
    }

    /// Observations taken before the held output completion is released.
    #[must_use]
    pub fn order_snapshot(&self) -> &OrderSnapshot {
        &self.observations().pressure.as_ref().expect("order pressure configured").snapshot
    }

    /// Prepare one Start; the harness owns startup and settlement.
    #[must_use]
    pub fn new(seed: u64, charter: &[u8]) -> Self {
        Self {
            seed,
            setup: Setup::default(),
            provider_rejected: false,
            charter: charter.into(),
            cancel: false,
            signal_plan: signals::Plan::new(),
            after_answer: 0,
            hang_up: HangUp::Never,
            hold_channel: false,
            silence: None,
            memory: Memory::Unchecked,
            full_completion: false,
            outcome: None,
            window: 8,
            parts_after: None,
            environment: false,
            own_environment: &[],
            records: Vec::new(),
            trace_bytes: Box::new([]),
            message: None,
            anthropic: false,
            private_grant: false,
            grant: None,
            refreshing: None,
            openai: false,
            live: None,
            script: None,
            release: None,
            saved_window: None,
            root_path: None,
            start_refusal: None,
            order: None,
            coding: false,
            dumps: None,
        }
    }

    /// Derive the scripted model's output capacity through the shipped profile.
    pub fn output_tokens(&mut self, output: u32) {
        self.setup.output = output;
    }

    /// Restore independently observed turns through the host's Start frame.
    pub fn restore(&mut self, turns: Vec<Box<[u8]>>) {
        self.saved_window = Some(turns);
    }

    /// Send this root path in Start while adopting the fixture's supplied descriptors.
    pub fn root_path(&mut self, path: &[u8]) {
        self.root_path = Some(path.into());
    }

    /// Start with no rg finding; `expect_refusal` is the referee's expected entrance disposition.
    pub fn without_rg(&mut self, expect_refusal: bool) {
        self.setup.without_rg = true;
        self.start_refusal = expect_refusal.then_some(smith_channel::InvalidStart::Ripgrep);
    }

    /// Supply the provider's turns in place of the scenario's default script.
    pub fn script(&mut self, turns: Box<[skein_fake_llm_domain::api::Turn]>) {
        self.script = Some(turns);
    }

    /// Release one named hold after the given query has waited in virtual time.
    pub fn release_after(&mut self, name: &[u8], queries: usize, after: Duration) {
        self.release = Some(Release { name: name.into(), queries, after, at: None, released: false });
    }

    /// Channel frames the host had read when the held reply was released.
    #[must_use]
    pub fn frames_at_release(&self) -> &[skein_fake_channel::Observed] {
        self.observed().get(..self.parent().frames_at_release).expect("the observed prefix at release remains")
    }

    /// Put the host's live-content ask in its Start.
    pub fn ask(&mut self, text: bool, reasoning: bool, input: bool) {
        self.live = Some(smith_channel::LiveAsk { text, reasoning, input });
    }

    /// Decode the live records on the parent's channel.
    #[must_use]
    pub fn pieces(&self) -> Vec<smith_channel::Live> {
        Self::decode_pieces(self.observed())
    }

    /// Decode the pieces already read before releasing the reply.
    #[must_use]
    pub fn pieces_at_release(&self) -> Vec<smith_channel::Live> {
        Self::decode_pieces(self.frames_at_release())
    }

    fn decode_pieces(frames: &[skein_fake_channel::Observed]) -> Vec<smith_channel::Live> {
        frames
            .iter()
            .filter(|frame| frame.kind == 0x0112)
            .map(|frame| {
                smith_channel::Live::decode(&smith_channel::CEILINGS, &mut skein_lib::Reader::new(&frame.body))
                    .expect("host's live record")
            })
            .collect()
    }

    /// Keep the host's input open until the agent's exit is observed.
    pub fn hold_channel(&mut self) {
        self.hold_channel = true;
    }

    /// Make the independent byte provider refuse the model request.
    pub fn reject_provider(&mut self) {
        self.provider_rejected = true;
    }

    /// Hang up only once the provider has decoded an active call.
    pub fn hang_up_mid_call(&mut self) {
        self.hang_up = HangUp::MidCall;
    }

    /// Send this concrete message in the channel Start.
    pub fn initial_message(&mut self, name: u64, label: &[u8], text: &[u8]) {
        self.message =
            Some(smith_channel::Message { finish_requested: false, name, label: label.into(), text: text.into() });
    }

    /// Select the event destination's capture policy before spawning.
    pub fn capture(&mut self, capture: smith_protocol_events::sinks::Capture) {
        self.setup.capture = capture;
    }

    /// Run the same agent against the independent Anthropic byte peer.
    pub fn anthropic(&mut self) {
        self.anthropic = true;
    }

    /// Give the Start and byte peer distinctive secret values for leak checks.
    pub fn private_grant(&mut self) {
        self.private_grant = true;
    }

    /// Grant a shell over startup roots and ask the peer to call it once.
    pub fn configured_environment(&mut self) {
        self.environment = true;
        self.charter = crate::wire::edit_charter(&self.charter, |parts| {
            let mut budget = parts.budget.clone();
            budget.turns = 2;
            parts.budget = budget;
            let mut tools = parts.tools.clone();
            tools.families = smith_charter::Families { inspect: true, modify: false, shell: true, agents: false };
            parts.tools = tools;
        });
    }

    /// Give the spawned agent a fixture environment for the command scenario.
    pub fn own_environment(&mut self, environment: &'static [&'static [u8]]) {
        self.own_environment = environment;
    }

    /// Machine-seam observations of commands spawned by the agent.
    #[must_use]
    pub fn command_environments(&self) -> Vec<Box<[Box<[u8]>]>> {
        self.outcome
            .as_ref()
            .expect("settled world")
            .machine
            .spawns
            .iter()
            .filter(|spawn| spawn.program.as_ref() == b"/bin/sh")
            .map(|spawn| spawn.environment.clone())
            .collect()
    }

    /// Ask for parts and keep each after the supplied simulated delay.
    pub fn tell_parts(&mut self, after: Duration) {
        self.parts_after = Some(after);
    }

    /// Part acknowledgements: clock, number, and count of preceding output frames.
    #[must_use]
    pub fn part_acknowledgements(&self) -> &[(Time, u32, usize)] {
        &self.parent().parts.as_ref().expect("parts requested").acknowledgements
    }

    /// Bound outstanding turns while the independent host withholds acknowledgements.
    pub fn acknowledgement_window(&mut self, turns: u32) {
        self.window = turns;
    }

    /// Observe every native trace fact while constraining channel output slots.
    pub fn observe_facts(&mut self, case: TraceCase, frames: u32) {
        self.setup.tracing = Some((case, frames));
        self.cancel = case == TraceCase::Cancelled;
        if case == TraceCase::ChildAnswered || case == TraceCase::LongChildAnswered || case == TraceCase::ThreeChildren
        {
            self.charter = child_charter(&self.charter);
        }
        if case == TraceCase::Parked || case == TraceCase::Refused {
            self.charter = crate::wire::edit_charter(&self.charter, |parts| {
                if case == TraceCase::Refused {
                    let mut main = parts.main.clone();
                    main.window =
                        crate::declarations(0).endpoints[0].limits.window.checked_add(1).expect("past endpoint window");
                    parts.main = main;
                }
                let mut budget = parts.budget.clone();
                budget.turns = if case == TraceCase::Parked { 4 } else { 1 };
                parts.budget = budget;
                let mut tools = parts.tools.clone();
                tools.wait = case == TraceCase::Parked;
                parts.tools = tools;
                parts.waiting = Duration::ZERO;
            });
        }
    }

    fn observations(&self) -> &crate::tracing::Tracing {
        self.outcome
            .as_ref()
            .expect("settled world")
            .procs
            .iter()
            .find_map(|proc| if let Proc::Tracing(trace) = proc { Some(trace.as_ref()) } else { None })
            .expect("native trace observer")
    }

    /// Typed records decoded from the settled append file, independently of service state.
    #[must_use]
    pub fn records(&self) -> &[smith_events::Record] {
        &self.records
    }

    /// Exact append-file bytes read after the writer has closed.
    #[must_use]
    pub fn trace_bytes(&self) -> &[u8] {
        &self.trace_bytes
    }

    /// Check record pairings, per-type counts and response totals from the file.
    pub fn assert_event_conformance(&self) {
        crate::assert_event_conformance(&self.records);
    }

    /// Facts refused by the channel projection, as counted by that component.
    #[must_use]
    pub fn channel_loss(&self) -> u64 {
        self.observations().agent.inner().lost_channel_facts()
    }

    /// Live bytes omitted from the owner's channel by the service.
    #[must_use]
    pub fn lost_live_bytes(&self) -> u64 {
        self.observations().agent.inner().lost_live_bytes()
    }

    /// Destination loss reported in the last stream record.
    #[must_use]
    pub fn trace_loss(&self) -> u64 {
        let Some(smith_events::Record { event: smith_events::Event::SessionEnded(end), .. }) = self.records.last()
        else {
            panic!("session end is last")
        };
        end.loss.events
    }

    /// Request a pidfd termination signal after observed admission.
    pub fn signal(&mut self) {
        self.signal_plan.count += 1;
    }

    /// Let the host choose cancellation after hearing the signal notice.
    pub fn cancel_after_signal(&mut self) {
        self.cancel = true;
        self.signal_plan.word = signals::Word::Cancel;
    }

    /// Let the host drain at the turn boundary after hearing the notice.
    pub fn drain_after_signal(&mut self) {
        self.signal_plan.word = signals::Word::Drain;
    }

    /// Hang up the host's writing half after hearing the signal notice.
    pub fn hang_up_after_signal(&mut self) {
        self.cancel = true;
        self.hang_up = HangUp::MidCall;
        self.signal_plan.word = signals::Word::HangUp;
    }

    /// Signal before admission, retaining the notice until the host admits the run.
    pub fn signal_before_admission(&mut self) {
        self.signal();
        self.signal_plan.before_admission = true;
    }

    /// Have the host cancel first, then send a signal after its cancel can be read.
    pub fn cancel_before_signal(&mut self) {
        self.cancel = true;
        self.signal_plan.word = signals::Word::CancelFirst;
        self.signal();
    }

    /// Request one more termination signal after the parent's channel answer.
    pub fn signal_after_answer(&mut self) {
        self.after_answer = self.after_answer.checked_add(1).expect("bounded signal scenario");
        self.setup.tracing = Some((TraceCase::Failed, 8));
    }

    /// The parent's submitted signal count.
    #[must_use]
    pub fn signals(&self) -> u32 {
        self.parent().signalled
    }

    /// Close the channel before Start, without signalling the process.
    pub fn hang_up(&mut self) {
        self.hang_up = HangUp::BeforeStart;
    }

    /// Ask the provider for the full configured decoded completion payload.
    pub fn full_completion(&mut self) {
        self.full_completion = true;
    }

    /// Meter every process iteration and drop with the shared allocator.
    pub fn check_memory(&mut self) {
        self.memory = Memory::Checked;
    }

    fn hold_peer(&self, mut peer: skein_fake_peers::llm::Peer) -> skein_fake_peers::llm::Peer {
        if self.provider_rejected {
            peer = fake::rejected();
        }
        if self.after_answer > 0 {
            peer.ignore_half_close();
        }
        peer
    }

    fn maximum_queries(&self) -> usize {
        let scenario = if matches!(self.setup.tracing, Some((TraceCase::ThreeChildren, _))) {
            5
        } else if matches!(
            self.setup.tracing,
            Some((TraceCase::ChildAnswered | TraceCase::LongChildAnswered | TraceCase::StoppedReasoning, _))
        ) {
            3
        } else if self.environment || self.setup.tracing.is_some() || self.saved_window.is_some() {
            2
        } else {
            1
        };
        scenario
            .max(self.script.as_ref().map_or(0, |turns| turns.len()))
            .max(self.release.as_ref().map_or(0, |release| release.queries))
    }
    fn expects_unsent(&self) -> bool {
        !matches!(self.hang_up, HangUp::Never) || self.refreshing.is_some() || self.silence_expected()
    }

    fn settlement_deadline(&self) -> Time {
        let Some(plan) = self.silence else { return Time::ZERO.saturating_add(Duration::from_secs(120)) };
        let link = self.link();
        let wait = match plan {
            silence::Plan::StopAfter(_) | silence::Plan::Withhold => link.no_progress,
            silence::Plan::WakeAfter(delay) => delay,
        };
        Time::ZERO
            .saturating_add(wait)
            .saturating_add(link.no_progress)
            .saturating_add(smith_agent_profile::orphan_exit(&link).expect("derived orphan exit"))
    }

    fn referee(&self) -> Referee {
        Referee {
            finding: None,
            release: self.release.clone(),
            cancel: self.cancel,
            signal_plan: self.signal_plan,
            provider_rejected: self.provider_rejected,
            after_answer: self.after_answer,
            hang_up: self.hang_up,
            reviewed: 0,
            admitted_facts: 0,
            answer_facts: 0,
            full_completion: self.full_completion,
            tracing: self.setup.tracing,
            maximum_queries: self.maximum_queries(),
            start_refusal: self.start_refusal.clone().or_else(|| {
                self.root_path
                    .as_ref()
                    .filter(|path| path.first() != Some(&b'/'))
                    .map(|_| smith_channel::InvalidStart::Workspace)
            }),
            credential_story: if self.refreshing.is_some() {
                CredentialStory::Refresh
            } else if self.grant.is_some() {
                CredentialStory::Supplied
            } else {
                CredentialStory::Ordinary
            },
            orders: self.order.map(orders::Referee::new),
            expected: skein_world::Expectations::new(
                self.seed,
                vec![Terminal { hang_up: self.expects_unsent(), by: self.settlement_deadline() }],
            ),
        }
    }

    /// Run until the one Answer and complete descriptor settlement.
    pub fn settle(&mut self) -> bool {
        let mut config = skein_sim::Config::calm();
        config.wall = skein_tls_kit::pki::VALID;
        if matches!(self.silence, Some(silence::Plan::StopAfter(_))) {
            // A small native pipe makes the backpressure independent of socket buffering.
            config.buffer = 64;
        }
        let mut machine = skein_fake_machine::Machine::new();
        let root = machine.lay(&[]);
        let referee = self.referee();
        let mut world = skein_world::World::new(self.seed, config, referee, self.memory).with_machine(Machine {
            files: machine,
            spawns: Vec::new(),
            next_root: 1,
            trace_root: None,
            problem_file: self.root_path.is_some()
                || matches!(self.setup.tracing, Some((TraceCase::StoppedReasoning, _))),
            coding: self.coding,
            hold_command: matches!(self.hang_up, HangUp::Command),
            checked_files: Vec::new(),
        });
        world.host_startup(
            HostedProgram {
                program: b"smith".as_slice().into(),
                make,
                instances: 1,
                operations: crate::limits().routes.checked_add(8).expect("routes, startup trace and inherited closes"),
            },
            unused_roots,
            |spawn| {
                if Setup::read(spawn).tracing.is_some() {
                    vec![skein_world::StartupAppend {
                        name: b"trace".as_slice().into(),
                        root: b"event-trace".as_slice().into(),
                        path: b"events.jsonl".as_slice().into(),
                        mode: 0o600,
                    }]
                } else {
                    Vec::new()
                }
            },
        );
        world.spawn_root(skein_sim::Handle::new(root.raw()), |root| {
            let setup = self.launch_setup();
            let mut parent = Parent::new(
                root,
                &self.charter,
                &self.grant_value(),
                ParentOptions {
                    hang_up: matches!(self.hang_up, HangUp::BeforeStart),
                    window: self.window,
                    message: self.message.as_ref(),
                    live: self.live.clone(),
                    setup,
                    parts_after: self.parts_after,
                },
            );
            if !self.own_environment.is_empty() {
                parent.give_environment(self.own_environment);
            }
            if let Some(dumps) = &self.dumps {
                parent.dump_to(dumps);
            }
            if self.coding {
                coding::start(&mut parent, &self.charter);
            }
            if let Some(path) = &self.root_path {
                parent.peer = crate::host();
                parent.peer.play(crate::start_root(&self.charter, path));
            }
            if let Some(turns) = &self.saved_window {
                parent.peer = crate::host();
                parent.peer.play(crate::program_world::start_with_window(&self.charter, &self.grant_value(), turns));
            }
            parent.hold_channel = self.hold_channel;
            parent.silence = self.silence.map(silence::Host::new);
            parent.refreshing.clone_from(&self.refreshing);
            Proc::Parent(Box::new(parent))
        });
        world.spawn(|| Proc::Peer(Box::new(self.hold_peer(self.make_peer())), None));

        let mut abandoned = false;
        let mut outcome = world.run_with_inputs(|sim, pids, procs| {
            for (pid, proc) in pids.iter().zip(procs) {
                if let Proc::Parent(parent) = proc
                    && parent.abandon_output
                    && !abandoned
                {
                    sim.abandon_hosted_output(*pid, parent.pidfd.expect("agent pidfd"), 1);
                    abandoned = true;
                }
            }
        });
        (self.records, self.trace_bytes) = read_records(&mut outcome.machine);
        self.outcome = Some(outcome);
        self.parent().status == Some(kernel::Exit::Code(u8::from(self.expects_unsent())))
    }
    fn launch_setup(&self) -> Setup {
        let mut setup = self.setup;
        setup.mode = if self.coding {
            Mode::Coding
        } else if self.root_path.is_some() {
            Mode::Roots
        } else if self.environment {
            Mode::Environment
        } else {
            Mode::Ordinary
        };
        setup.provider = if self.openai {
            skein_llm::Provider::OpenAi
        } else if self.anthropic {
            skein_llm::Provider::Anthropic
        } else {
            skein_llm::Provider::OpenAi
        };
        setup.order_requests = matches!(self.order, Some(Order::Requests));
        setup
    }

    fn make_peer(&self) -> skein_fake_peers::llm::Peer {
        let peer = peer::Peer::select(self).make(self);
        if self.dumps.is_some() { peer.keeping_bodies() } else { peer }
    }
    fn parent(&self) -> &Parent {
        self.outcome
            .as_ref()
            .expect("settled world")
            .procs
            .iter()
            .find_map(|p| if let Proc::Parent(p) = p { Some(p.as_ref()) } else { None })
            .expect("parent survives")
    }
    fn peer(&self) -> &skein_fake_peers::llm::Peer {
        self.outcome
            .as_ref()
            .expect("settled world")
            .procs
            .iter()
            .find_map(|p| if let Proc::Peer(p, _) = p { Some(p.as_ref()) } else { None })
            .expect("peer survives")
    }
    /// Validated frames seen by the scripted host.
    #[must_use]
    pub fn observed(&self) -> &[skein_fake_channel::Observed] {
        self.parent().peer.observed()
    }
    /// The host's terminal Answer, independently decoded.
    #[must_use]
    pub fn answer(&self) -> Option<smith_channel::Answer> {
        self.observed().iter().find(|frame| frame.kind == 0x0110).map(|frame| {
            smith_channel::Answer::decode(&smith_channel::CEILINGS, &mut skein_lib::Reader::new(&frame.body))
                .expect("validated Answer")
        })
    }
    /// The independent provider's observations.
    #[must_use]
    pub fn peer_observations(&self) -> &[skein_fake_peers::llm::Observation] {
        self.peer().observations()
    }
    /// Whether the provider emitted a successful terminal.
    #[must_use]
    pub fn peer_replied(&self) -> bool {
        fake::replied(self.peer())
    }
    /// Independently decoded model requests.
    #[must_use]
    pub fn peer_queries(&self) -> Vec<&skein_fake_llm_domain::api::Query> {
        fake::queries(self.peer()).collect()
    }
    /// Decoded provider parts and aggregate text/replay-token bytes in the host Turn.
    #[must_use]
    pub fn provider_answer_shape(&self) -> (usize, usize) {
        let mut count = 0;
        let mut bytes = 0;
        for frame in self.observed().iter().filter(|frame| frame.kind == 0x0109) {
            let envelope =
                smith_channel::Turn::decode(&smith_channel::CEILINGS, &mut skein_lib::Reader::new(&frame.body))
                    .expect("validated turn envelope");
            let turn = smith_transcript::Turn::decode(
                &smith_transcript::CEILINGS,
                &mut skein_lib::Reader::new(envelope.body.as_ref()),
            )
            .expect("validated transcript");
            for message in &turn.messages {
                if message.role == smith_transcript::Role::Assistant {
                    for block in &message.blocks {
                        if let smith_transcript::Block::Text(text) = block {
                            count += 1;
                            bytes += text.text.as_ref().len();
                            let metadata = skein_llm::Replay::from_bytes(
                                text.replay.as_ref().expect("text replay").bytes.as_ref(),
                                &crate::limits().llm.translation.client.native().document(),
                            )
                            .expect("provider metadata");
                            let document = metadata.value.document();
                            for index in 0..document.len() {
                                let token = document.token(index).expect("within provider metadata");
                                bytes += match token.kind {
                                    skein_json::Kind::Long => panic!("owned metadata does not skip a scalar"),
                                    skein_json::Kind::Key | skein_json::Kind::String | skein_json::Kind::Number => {
                                        document.text(token).expect("text-bearing metadata record").len()
                                    }
                                    skein_json::Kind::ObjectStart
                                    | skein_json::Kind::ObjectEnd
                                    | skein_json::Kind::ArrayStart
                                    | skein_json::Kind::ArrayEnd
                                    | skein_json::Kind::True
                                    | skein_json::Kind::False
                                    | skein_json::Kind::Null => 1,
                                };
                            }
                        }
                    }
                }
            }
        }
        (count, bytes)
    }

    /// Settlement already checked all descriptors and in-flight operations.
    pub fn assert_agent_clean(&self) {
        assert!(self.outcome.as_ref().expect("settled world").killed.is_empty());
    }
    /// The process status received by its parent.
    #[must_use]
    pub fn exit(&self) -> Option<kernel::Exit> {
        self.parent().status
    }

    /// Diagnostic bytes read from the child's standard-error pipe.
    #[must_use]
    pub fn errors(&self) -> Vec<u8> {
        self.parent().errors.clone()
    }

    /// Whether the scripted host sent a termination signal.
    #[must_use]
    pub fn signalled(&self) -> bool {
        self.parent().signalled > 0
    }

    /// Complete kernel trace for the generic replay assertion.
    #[must_use]
    pub fn trace(&self) -> Vec<String> {
        self.outcome.as_ref().expect("settled world").trace.iter().map(|entry| format!("{entry:?}")).collect()
    }
}

mod grants;

#[derive(serde::Serialize, serde::Deserialize)]
pub(crate) struct DumpSettings {
    pub directory: std::path::PathBuf,
    pub bound: u64,
}

pub(crate) fn dump_agent(agent: &mut smith_agent_shell::Agent, spawn: &Spawn) {
    if let Some(bytes) = spawn.args.get(1) {
        let settings: DumpSettings = serde_json::from_slice(bytes).expect("dump settings");
        agent.dump_to(smith_agent_shell::dump::Dumps::new(settings.directory, settings.bound));
    }
}
