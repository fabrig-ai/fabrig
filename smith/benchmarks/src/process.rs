//! Attempt output and caller-owned deadlines on Skein's real world.
//! The pipe observer retains bounded bytes and parsed agent records, never
//! agent state. Binary owns process-tree discovery, signals and settlement.
//! Ended terminal masters stay held until Binary settles the tree.
//! Contract: ../../docs/design/benchmarks/agents.md, section 1, and ../../docs/design/benchmarks/results.md, section 1, and ../../docs/design/benchmarks/isolation.md, section 1.

use crate::{Fault, bound, format, io};
use std::os::fd::IntoRawFd;

use skein_io::kernel::{Complete, Done, Fd, Op, Signal, Submit};
use skein_lib::{Duration, Queue, Time, Token, Wall};
use skein_shell::{Clock, Now};
use skein_world::end_to_end::{Binary, Cleanup, Command, Containment, Counts, Expectation, Mode, Streams, TreeStatus};
use skein_world::{Delegate, Host, Referee, real};

/// Application output interpretation selected by the prepared invocation.
#[derive(Debug)]
pub enum Capture {
    /// Setup or grading output with no agent terminal vocabulary.
    Raw,
    /// The adapter's selected stream and any pinned preparation.
    Agent(Box<crate::agent::Observing>),
}

/// The caller's complete deadline and retained-log bounds.
#[derive(Clone, Copy, Debug)]
pub struct Bounds {
    pub hard: Duration,
    pub teardown: Duration,
    pub grace: Duration,
    pub settlement: Duration,
    pub stdout: usize,
    pub stderr: usize,
    pub force_walk: bool,
}

/// Choose the platform's tree containment (smith/docs/design/benchmarks/isolation.md, section 1).
fn containment(force_walk: bool, linux: bool) -> Containment {
    if force_walk && linux { Containment::Walk } else { Containment::Best }
}

/// Settled process evidence, on one clock, with raw output bounded in flight.
#[derive(Debug)]
pub struct ProcessResult {
    pub exit: crate::Exit,
    pub forced: crate::Forced,
    pub start: Time,
    pub start_wall: Wall,
    pub end: Time,
    pub answered: Option<Time>,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    /// Raw native file trace, retained before any parsing fault is reported.
    pub trace: Vec<u8>,
    pub observing: Option<Box<crate::agent::Observing>>,
    pub error: Option<String>,
    pub counts: skein_world::end_to_end::Counts,
    pub tree: skein_world::end_to_end::TreeStatus,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum InputClose {
    AfterPrompt,
    AfterAnswer,
    Sent,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tree {
    Running,
    Settled,
}

#[derive(Debug)]
struct Output {
    input: Option<Fd>,
    stream: Option<Fd>,
    input_close: InputClose,
    ended_terminal: Option<Fd>,
    tree: Tree,
    trace: Option<Fd>,
    tracing: bool,
    trace_at: u64,
    trace_poll: Option<Time>,
    trace_bytes: Vec<u8>,
    writing: bool,
    reading: bool,
    closing: u32,
    prompt: Box<[u8]>,
    person: crate::agent::Person,
    from: u32,
    next: u64,
    maximum: usize,
    bytes: Vec<u8>,
    line: Vec<u8>,
    capture: Capture,
    answered: Option<Time>,
    error: Option<String>,
    completions: Queue<Complete>,
    submissions: Queue<Submit>,
}

impl Output {
    fn new(input: Fd, output: Fd, mut person: crate::agent::Person, maximum: usize, capture: Capture) -> Self {
        let prompt = person.line().unwrap_or_else(|| Box::new([]));
        Self {
            input: Some(input),
            stream: Some(output),
            input_close: if input == output { InputClose::AfterAnswer } else { InputClose::AfterPrompt },
            ended_terminal: None,
            tree: Tree::Running,
            trace: None,
            tracing: false,
            trace_at: 0,
            trace_poll: None,
            trace_bytes: Vec::new(),
            writing: false,
            reading: false,
            closing: 0,
            prompt,
            person,
            from: 0,
            next: 1,
            maximum,
            bytes: Vec::new(),
            line: Vec::new(),
            capture,
            answered: None,
            error: None,
            completions: Queue::with_capacity(8),
            submissions: Queue::with_capacity(8),
        }
    }

    fn submit(&mut self, kind: Op) {
        self.submissions.push(Submit { op: Token::new(self.next), kind });
        self.next = self.next.checked_add(1).expect("bounded attempt operation count");
    }

    fn close(&mut self, fd: Fd) {
        self.closing = self.closing.checked_add(1).expect("two stream descriptors");
        self.submit(Op::Close { fd });
    }

    fn line(&mut self, now: Time) {
        if self.error.is_none() {
            match &mut self.capture {
                Capture::Raw => {}
                Capture::Agent(observing) => match std::str::from_utf8(&self.line) {
                    Ok(line) => match observing.feed_line(line) {
                        Ok(seen) => {
                            for observation in &seen {
                                self.person.see(observation);
                            }
                            if self.answered.is_none()
                                && seen.contains(&crate::agent::Seen::Answer)
                                && self.person.all_cues()
                                && usize::try_from(self.from).expect("bounded prompt") == self.prompt.len()
                            {
                                self.answered = Some(now);
                            }
                        }
                        Err(error) => self.error = Some(error.detail),
                    },
                    Err(error) => self.error = Some(format!("stdout UTF-8: {error}")),
                },
            }
        }
        self.line.clear();
    }

    fn stderr_overflow(&mut self, overflowed: bool) {
        if overflowed {
            self.error.get_or_insert_with(|| "stderr exceeds the attempt log bound".into());
        }
    }

    fn receive(&mut self, bytes: &[u8], now: Time) {
        let available = self.maximum.saturating_sub(self.bytes.len());
        let retained = bytes.len().min(available);
        self.bytes.extend_from_slice(&bytes[..retained]);
        if retained < bytes.len() && self.error.is_none() {
            self.error = Some("stdout exceeds the attempt log bound".into());
        }
        if self.terminal() {
            return;
        }
        self.lines(&bytes[..retained], now);
    }

    fn lines(&mut self, bytes: &[u8], now: Time) {
        for byte in bytes {
            if *byte == b'\n' {
                self.line(now);
            } else {
                self.line.push(*byte);
            }
        }
    }

    fn trace_receive(&mut self, bytes: &[u8], now: Time) {
        let available = self.maximum.saturating_sub(self.trace_bytes.len());
        let retained = bytes.len().min(available);
        self.trace_bytes.extend_from_slice(&bytes[..retained]);
        if retained < bytes.len() {
            self.error.get_or_insert_with(|| "trace exceeds the attempt log bound".into());
        }
        self.lines(&bytes[..retained], now);
    }

    fn terminal(&self) -> bool {
        self.input_close != InputClose::AfterPrompt
    }

    fn trace_done(&mut self, buf: &[u8], result: Result<Done, skein_io::kernel::Error>, now: Time) {
        self.tracing = false;
        match result {
            Ok(Done::Count(0)) if self.tree == Tree::Running => {
                self.trace_poll = Some(now.checked_add(Duration::from_millis(10)).expect("trace polling deadline"));
            }
            Ok(Done::Count(0)) => {
                if !self.line.is_empty() {
                    self.error.get_or_insert_with(|| "native trace ended with a partial record".into());
                    self.line.clear();
                }
                let fd = self.trace.take().expect("retained trace");
                self.close(fd);
                self.trace_poll = None;
            }
            Ok(Done::Count(count)) => {
                self.trace_at = self.trace_at.checked_add(u64::from(count)).expect("bounded trace offset");
                self.trace_receive(&buf[..usize::try_from(count).expect("bounded read")], now);
            }
            other => {
                self.error.get_or_insert_with(|| format!("trace read: {other:?}"));
                let fd = self.trace.take().expect("retained trace");
                self.close(fd);
            }
        }
    }

    fn write_input(&mut self) {
        if !self.writing
            && let Some(fd) = self.input
        {
            if usize::try_from(self.from).expect("bounded prompt") < self.prompt.len() {
                self.writing = true;
                self.submit(Op::PipeWrite { fd, bytes: self.prompt.clone(), from: self.from });
            } else if self.person.ready() {
                self.prompt = self.person.line().expect("queued scripted line");
                self.from = 0;
                self.writing = true;
                self.submit(Op::PipeWrite { fd, bytes: self.prompt.clone(), from: 0 });
            } else if self.terminal() {
                if self.person.closing() && self.input_close == InputClose::AfterAnswer {
                    self.input_close = InputClose::Sent;
                    self.prompt = Box::from(&b"\x04"[..]);
                    self.from = 0;
                    self.writing = true;
                    self.submit(Op::PipeWrite { fd, bytes: self.prompt.clone(), from: 0 });
                }
            } else if self.person.closing() {
                self.input = None;
                self.close(fd);
            }
        }
    }

    fn stream_end(&mut self) {
        let fd = self.stream.take().expect("one retained output descriptor");
        if self.terminal() {
            self.input = None;
            // Closing the master can hang up a leader that has closed its tty
            // descriptors but has not exited. Binary still owns settlement.
            self.ended_terminal = Some(fd);
        } else {
            self.close(fd);
        }
    }
}

impl Host for Output {
    fn iterate(&mut self, now: Time, _wall: Wall) {
        while let Some(complete) = self.completions.pop() {
            match complete.kind {
                Op::PipeWrite { .. } => {
                    self.writing = false;
                    match complete.result {
                        Ok(Done::Count(count)) if count > 0 => {
                            self.from = self.from.checked_add(count).expect("prompt length fits u32");
                        }
                        other => {
                            self.error.get_or_insert_with(|| format!("prompt write: {other:?}"));
                            self.from = u32::try_from(self.prompt.len()).expect("bounded prompt");
                        }
                    }
                }
                Op::PipeRead { buf, .. } => {
                    self.reading = false;
                    match complete.result {
                        Ok(Done::Count(0)) => {
                            if !self.terminal() && !self.line.is_empty() {
                                self.line(now);
                            }
                            self.stream_end();
                        }
                        Ok(Done::Count(count)) => {
                            self.receive(&buf[..usize::try_from(count).expect("bounded read")], now);
                        }
                        other => {
                            if !self.terminal() {
                                self.error.get_or_insert_with(|| format!("stdout read: {other:?}"));
                            }
                            self.stream_end();
                        }
                    }
                }
                Op::Read { buf, .. } => self.trace_done(&buf, complete.result, now),
                Op::Close { .. } => {
                    self.closing = self.closing.checked_sub(1).expect("a submitted close");
                    if let Err(error) = complete.result {
                        self.error.get_or_insert_with(|| format!("stream close: {error:?}"));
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
                | Op::Lock { .. }
                | Op::Write { .. }
                | Op::Append { .. }
                | Op::Truncate { .. }
                | Op::Sync { .. }
                | Op::Stat { .. }
                | Op::HardLink { .. }
                | Op::ReadLink { .. }
                | Op::Rename { .. }
                | Op::Remove { .. }
                | Op::MakeDirectory { .. }
                | Op::List { .. }
                | Op::Spawn { .. }
                | Op::Wait { .. }
                | Op::ReapWithUsage { .. }
                | Op::Signal { .. }
                | Op::Window { .. }
                | Op::Usage
                | Op::ReadSignal { .. }
                | Op::Cancel { .. } => unreachable!("output submits only pipe operations and closes"),
            }
        }
        self.write_input();
        if self.tree == Tree::Settled
            && let Some(fd) = self.ended_terminal.take()
        {
            self.close(fd);
        }
        if !self.tracing
            && self.trace_poll.is_none_or(|deadline| deadline <= now)
            && let Some(fd) = self.trace
        {
            self.trace_poll = None;
            self.tracing = true;
            self.submit(Op::Read { fd, buf: Box::new([0; 4096]), at: self.trace_at });
        }
        if !self.reading
            && let Some(fd) = self.stream
        {
            self.reading = true;
            self.submit(Op::PipeRead { fd, buf: Box::new([0; 4096]) });
        }
    }

    fn completions(&mut self) -> &mut Queue<Complete> {
        &mut self.completions
    }
    fn submissions(&mut self) -> &mut Queue<Submit> {
        &mut self.submissions
    }
    fn work_pending(&self, now: Time) -> bool {
        !self.completions.is_empty()
            || !self.writing
                && self.input.is_some()
                && (!self.terminal()
                    || usize::try_from(self.from).expect("bounded prompt") < self.prompt.len()
                    || self.person.ready()
                    || self.person.closing() && self.input_close == InputClose::AfterAnswer)
            || !self.reading && self.stream.is_some()
            || self.tree == Tree::Settled && self.ended_terminal.is_some()
            || !self.tracing && self.trace.is_some() && self.trace_poll.is_none_or(|deadline| deadline <= now)
    }
    fn next_mechanism_deadline(&self) -> Option<Time> {
        self.trace_poll
    }
    /// The trace poll paces settlement; it is no policy deadline.
    fn next_policy_deadline(&self) -> Option<Time> {
        None
    }
    fn is_empty(&self) -> bool {
        self.input.is_none()
            && self.stream.is_none()
            && self.ended_terminal.is_none()
            && self.trace.is_none()
            && !self.tracing
            && !self.reading
            && !self.writing
            && self.closing == 0
            && self.completions.is_empty()
            && self.submissions.is_empty()
    }
    fn operations(&self) -> u32 {
        6
    }
}

#[derive(Debug)]
enum Process {
    Binary(Box<Binary>),
    Output(Box<Output>),
}

impl Delegate for Process {
    fn host(&self) -> &dyn Host {
        match self {
            Self::Binary(binary) => binary.as_ref(),
            Self::Output(output) => output.as_ref(),
        }
    }

    fn host_mut(&mut self) -> &mut dyn Host {
        match self {
            Self::Binary(binary) => binary.as_mut(),
            Self::Output(output) => output.as_mut(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ladder {
    Watching,
    Terminated,
    Killed,
}

#[derive(Debug)]
struct Policy {
    finding: Option<String>,
    deadline: Option<Time>,
    teardown: Duration,
    grace: Duration,
    answer_seen: bool,
    ladder: Ladder,
    settled: bool,
}

impl Policy {
    fn observe(&mut self, now: Time, output: &mut Output, settled: bool, stderr_overflowed: bool) -> Option<Signal> {
        output.stderr_overflow(stderr_overflowed);
        if settled {
            output.tree = Tree::Settled;
            output.trace_poll = None;
        }
        self.advance(now, output.answered, settled, output.error.is_some())
    }

    // Settlement and answer observations arrive from the shared supervisor and output host.
    fn advance(&mut self, now: Time, answered: Option<Time>, settled: bool, fault: bool) -> Option<Signal> {
        if settled {
            self.settled = true;
            self.deadline = None;
            return None;
        }
        if !self.answer_seen
            && let Some(answered) = answered
        {
            self.answer_seen = true;
            let Some(deadline) = answered.checked_add(self.teardown) else {
                self.finding = Some("validated teardown deadline".into());
                return None;
            };
            self.deadline = Some(deadline);
        }
        let due = self.deadline.is_some_and(|deadline| deadline <= now) || fault;
        if due && self.ladder == Ladder::Watching {
            self.ladder = Ladder::Terminated;
            let Some(deadline) = now.checked_add(self.grace) else {
                self.finding = Some("validated grace deadline".into());
                return None;
            };
            self.deadline = Some(deadline);
            Some(Signal::Terminate)
        } else if self.ladder == Ladder::Terminated && self.deadline.is_some_and(|deadline| deadline <= now) {
            self.ladder = Ladder::Killed;
            self.deadline = None;
            Some(Signal::Kill)
        } else {
            None
        }
    }
}

impl Referee<Process> for Policy {
    fn act(&mut self, now: Time, processes: &mut [Process]) {
        if self.finding.is_some() {
            return;
        }
        let Some((first, outputs)) = processes.split_first_mut() else {
            self.finding = Some("first host is Binary".into());
            return;
        };
        let Process::Binary(binary) = first else {
            self.finding = Some("first host is Binary".into());
            return;
        };
        let Some(Process::Output(output)) = outputs.first_mut() else {
            self.finding = Some("second host is output".into());
            return;
        };
        if let Some(signal) = self.observe(now, output, binary.counts().is_some(), binary.stderr_overflowed()) {
            binary.signal_tree(signal);
        }
    }

    fn watch(&mut self, _now: Time, processes: &[Process]) -> Result<(), String> {
        if let Some(why) = &self.finding {
            return Err(why.clone());
        }
        let Some(Process::Binary(binary)) = processes.first() else {
            return Err("first host is Binary".into());
        };
        if binary.counts().is_some() {
            self.settled = true;
            self.deadline = None;
        }
        Ok(())
    }
    fn next_deadline(&self) -> Option<Time> {
        self.deadline
    }
    fn passed(&self) -> bool {
        self.finding.is_none() && self.settled
    }
}

fn trace_file(capture: &Capture) -> Result<Option<std::fs::File>, Fault> {
    match capture {
        Capture::Agent(observing) => observing.trace_file(),
        Capture::Raw => Ok(None),
    }
}

/// Run one prepared pipe invocation. Every tree signal and count comes from
/// Binary; the policy supplies only its deadlines and output observations.
pub fn execute(
    clock: &Clock,
    command: Command,
    prompt: Box<[u8]>,
    capture: Capture,
    bounds: Bounds,
) -> Result<ProcessResult, Fault> {
    execute_script(clock, command, prompt_script(prompt, &capture)?, capture, bounds)
}

fn prompt_script(prompt: Box<[u8]>, capture: &Capture) -> Result<crate::agent::Script, Fault> {
    let close = match capture {
        Capture::Agent(observing) => observing.close(),
        Capture::Raw => crate::agent::Close::AfterPrompt,
    };
    let cues = if prompt.is_empty() {
        Vec::new()
    } else {
        vec![crate::agent::Cue {
            when: crate::agent::Trigger::Start,
            text: String::from_utf8(prompt.into_vec()).map_err(|_| format("prompt must be UTF-8"))?,
        }]
    };
    Ok(crate::agent::Script { cues, close })
}

/// Run a bounded scripted person through the same process-tree supervisor.
pub fn execute_script(
    clock: &Clock,
    command: Command,
    script: crate::agent::Script,
    capture: Capture,
    bounds: Bounds,
) -> Result<ProcessResult, Fault> {
    let person = crate::agent::Person::new(script)?;
    if bounds.stdout == 0 || bounds.stderr == 0 || bounds.hard == Duration::ZERO {
        return Err(bound("invalid attempt prompt, log bound or hard deadline"));
    }
    let trace_file = trace_file(&capture)?;
    let started = clock.now();
    let start = started.now;
    let deadline = start.checked_add(bounds.hard).ok_or_else(|| bound("hard deadline overflow"))?;
    deadline
        .checked_add(bounds.teardown)
        .and_then(|at| at.checked_add(bounds.grace))
        .ok_or_else(|| bound("teardown overflow"))?;
    let patience = bounds
        .hard
        .checked_add(bounds.teardown)
        .and_then(|span| span.checked_add(bounds.grace))
        .and_then(|span| span.checked_add(bounds.settlement))
        .ok_or_else(|| bound("settlement patience overflow"))?;
    let mode = if trace_file.is_some() { Mode::Terminal } else { Mode::Pipes };
    let containment = containment(bounds.force_walk, cfg!(target_os = "linux"));
    let mut binary = Binary::start_contained(command, mode, bounds.stderr, Expectation::Supervise, containment)
        .map_err(|error| io(format!("binary start: {error:?}")))?;
    let streams = binary.take_streams().expect("new binary retains its streams");
    let (input, output) = match streams {
        Streams::Pipes { input, output } => (input, output),
        Streams::Terminal { stream } => (stream, stream),
    };
    let trace = trace_file.map(|file| Fd::new(file.into_raw_fd()));
    let policy = Policy {
        finding: None,
        deadline: Some(deadline),
        teardown: bounds.teardown,
        grace: bounds.grace,
        answer_seen: false,
        ladder: Ladder::Watching,
        settled: false,
    };
    let mut world = real::World::new(policy);
    world.spawn_with_fds(binary.descriptors(), || Process::Binary(Box::new(binary)));
    let mut descriptors = vec![input];
    if output != input {
        descriptors.push(output);
    }
    descriptors.extend(trace);
    world.spawn_with_fds(descriptors, || {
        let mut output_host = Output::new(input, output, person, bounds.stdout, capture);
        output_host.trace = trace;
        Process::Output(Box::new(output_host))
    });
    let outcome = world.run(clock, patience);
    let mut processes = outcome.procs.into_iter();
    let Process::Binary(binary) = processes.next().expect("retained Binary") else { unreachable!("first host") };
    let Process::Output(output) = processes.next().expect("retained output") else { unreachable!("second host") };
    let tree = binary.tree_status();
    Ok(receipt(
        *output,
        started,
        outcome.end,
        Settlement {
            exit: binary.exit_status().expect("settled leader has an exit"),
            stderr: binary.stderr().to_vec(),
            stderr_overflowed: binary.stderr_overflowed(),
            counts: binary.counts().expect("tree settlement"),
            tree: TreeStatus {
                live_pids: tree.live_pids.clone(),
                live_at_leader_exit: tree.live_at_leader_exit.clone(),
                interrupted_pids: tree.interrupted_pids.clone(),
                stopped_pids: tree.stopped_pids.clone(),
                continued_pids: tree.continued_pids.clone(),
                terminated_pids: tree.terminated_pids.clone(),
                killed_pids: tree.killed_pids.clone(),
                forced_cleanup: tree.forced_cleanup,
            },
        },
    ))
}

// The keeper supplies the settled tree and its bounded stderr. The output
// host supplies all stream observations, including the answer's timestamp.
struct Settlement {
    exit: skein_io::kernel::Exit,
    stderr: Vec<u8>,
    stderr_overflowed: bool,
    counts: Counts,
    tree: TreeStatus,
}

fn receipt(mut output: Output, started: Now, end: Time, settled: Settlement) -> ProcessResult {
    output.stderr_overflow(settled.stderr_overflowed);
    let forced = match settled.tree.cleanup() {
        Cleanup::None => crate::Forced::No,
        Cleanup::Terminate => crate::Forced::Terminated,
        Cleanup::Kill => crate::Forced::Killed,
    };
    let exit = match settled.exit {
        skein_io::kernel::Exit::Code(code) => crate::Exit::Code(i32::from(code)),
        skein_io::kernel::Exit::Signal(signal) => crate::Exit::Signal(i32::try_from(signal).expect("kernel signal")),
    };
    ProcessResult {
        exit,
        forced,
        start: started.now,
        start_wall: started.wall,
        end,
        answered: output.answered,
        stdout: output.bytes,
        stderr: settled.stderr,
        trace: output.trace_bytes,
        observing: match output.capture {
            Capture::Agent(observing) => Some(observing),
            Capture::Raw => None,
        },
        error: output.error,
        counts: settled.counts,
        tree: settled.tree,
    }
}

#[cfg(test)]
pub(crate) mod lower_tests;
