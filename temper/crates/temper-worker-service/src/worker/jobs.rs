//! Job file and process operations (temper/docs/design/protocol/tooling.md, 2, 3 and 6).
//! Each kill keeps the job's cause, including across a pending spawn
//! (temper/docs/design/domain/worker/jobs.md, "A command is a process").
mod files;
mod hooks;
mod pre_merge;
use super::Worker;
use alloc::boxed::Box;
use root::tooling::{Event, Exit, Hooks, Request, cut_text, hook_failure, tail_after_line};
use skein_io as io;
use skein_lib::{Decimal, Duration, List, Map, Queue, Time, Token, Writer, stream};
use temper_service_core::limits::HOOK_TIME;
use temper_worker_domain as root;
use temper_worker_protocol_git::ring::ByteRing;

#[derive(Debug)]
pub(super) struct Jobs {
    processes: Map<Token, Process>,
    files: Map<Token, files::File>,
    checks: Map<Token, hooks::Check>,
    pre_merges: Map<Token, pre_merge::Hook>,
}
#[derive(Debug)]
struct Process {
    owner: Token,
    deadline: Option<Time>,
    time: Option<Timeout>,
    child: Option<Token>,
    pipes: [Option<Token>; 2],
    ended: [bool; 2],
    exit: Option<Exit>,
    signal: Option<u32>,
    told: bool,
    killed: Option<io::kernel::Reason>,
    aborted: bool,
    check: bool,
    tail: ByteRing,
    setup: Box<[u8]>,
}
#[derive(Debug)]
struct Timeout {
    line: Option<Box<[u8]>>,
    cut_bytes: u32,
}

struct Timing {
    duration: Duration,
    cut: Option<Box<[u8]>>,
    line: Box<[u8]>,
}

impl Jobs {
    pub(super) fn new(slots: u32) -> Self {
        Self {
            processes: Map::with_capacity(slots),
            files: Map::with_capacity(slots),
            checks: Map::with_capacity(slots),
            pre_merges: Map::with_capacity(slots),
        }
    }
    pub(super) fn accepts(&self, owner: Token) -> bool {
        for (token, process) in &self.processes {
            if *token == owner || process.child == Some(owner) || process.pipes.contains(&Some(owner)) {
                return true;
            }
        }
        false
    }
    pub(super) fn empty(&self) -> bool {
        self.processes.is_empty() && self.files.is_empty() && self.checks.is_empty() && self.pre_merges.is_empty()
    }
    pub(super) fn deadline(&self) -> Option<Time> {
        let mut next: Option<Time> = None;
        for (_, check) in &self.checks {
            if let Some(at) = check.deadline {
                next = Some(match next {
                    Some(next) => next.min(at),
                    None => at,
                });
            }
        }
        for (_, process) in &self.processes {
            if let Some(at) = process.deadline {
                next = Some(match next {
                    Some(next) => next.min(at),
                    None => at,
                });
            }
        }
        next
    }
}
impl Worker {
    fn job_token(&mut self) -> Token {
        let token = Token::new(self.prefix.checked_add(self.next).expect("worker owner range"));
        self.next = self.next.checked_add(1).expect("worker owner sequence");
        assert!(self.next < (1_u64 << 48_u32), "worker owner range");
        token
    }
    pub(crate) fn job_request(&mut self, owner: Token, op: Request) {
        match op {
            Request::Write { path, bytes, .. } => {
                let bounds = &self.env.limits.tooling;
                if self.jobs.files.len() == self.jobs.files.capacity()
                    || bytes.len() > usize::try_from(bounds.file_bytes).expect("file bound")
                    || !relative(&path, bounds.path_bytes)
                {
                    above(&mut self.events, owner, Event::Written { owner, written: false });
                    return;
                }
                let (file, op) = files::File::write(owner, self.directory.expect("worker root"), path, bytes);
                self.job_file(file, op);
            }
            Request::Read { path, most, .. } => {
                let bounds = &self.env.limits.tooling;
                if self.jobs.files.len() == self.jobs.files.capacity() || !relative(&path, bounds.path_bytes) {
                    above(&mut self.events, owner, Event::Read { owner, bytes: None });
                    return;
                }
                let (file, op) =
                    files::File::read(owner, self.directory.expect("worker root"), path, most.min(bounds.file_bytes));
                self.job_file(file, op);
            }
            Request::Spawn { program, args, env, dir, deadline, hooks, .. } => {
                let bound = self.env.limits.tooling.path_bytes;
                if !relative(&program, bound) || !relative(&dir, bound) || args.first() != Some(&program) {
                    above(
                        &mut self.events,
                        owner,
                        Event::Exited {
                            owner,
                            exit: Exit::Signal,
                            tail: b"spawn: invalid command, directory or argv".as_slice().into(),
                        },
                    );
                    above(&mut self.events, owner, Event::Gone { owner });
                    return;
                }
                let mut arguments = List::with_capacity(u32::try_from(args.len()).expect("bounded job arguments"));
                for (index, argument) in args.into_iter().enumerate() {
                    if index == 0 {
                        continue;
                    }
                    // The capability's request path is relative to the worker root.
                    arguments
                        .push(if index == 2 { joined(&[&self.path, b"/", &argument]) } else { argument })
                        .expect("job arguments");
                }
                let mut environment = List::with_capacity(u32::try_from(env.len()).expect("bounded job environment"));
                for (name, value) in env {
                    let value = if name.as_ref() == b"HOME" || name.as_ref() == b"TEMPER_JOB" {
                        joined(&[&self.path, b"/", &value])
                    } else {
                        value
                    };
                    environment.push(joined(&[&name, b"=", &value])).expect("job environment");
                }
                let spawn = io::kernel::Spawn {
                    reach: None,
                    program: joined(&[&self.path, b"/", &program]),
                    args: arguments.into_boxed(),
                    env: environment.into_boxed(),
                    root: self.directory.expect("worker root"),
                    dir,
                    pipes: Box::new([
                        io::kernel::Pipe { child: 1, way: io::kernel::Way::Out, parent: None },
                        io::kernel::Pipe { child: 2, way: io::kernel::Way::Out, parent: None },
                    ]),
                };
                self.job_command(owner, spawn, deadline, &program, hooks);
            }
            Request::Kill { .. } => {
                self.stop_hook(owner, Exit::Signal);
                let mut found = None;
                for (token, process) in &self.jobs.processes {
                    if process.owner == owner {
                        found = Some(*token);
                        break;
                    }
                }
                if let Some(token) = found {
                    self.jobs
                        .processes
                        .get_mut(&token)
                        .expect("owned job")
                        .kill(io::kernel::Reason::Cancelled, &mut self.io);
                }
            }
            Request::Started { .. } | Request::StartRefused { .. } | Request::Ended { .. } | Request::Gone { .. } => {}
        }
    }
    fn job_command(&mut self, owner: Token, spawn: io::kernel::Spawn, deadline: Time, program: &[u8], hooks: Hooks) {
        let hook = job_hook(program, &spawn.dir, spawn.args.is_empty());
        if let Some(hook) = hook {
            if let Err(tail) = self.job_check(owner, spawn, deadline, program, hook, hooks) {
                self.job_not_run(owner, Exit::NotRun, tail);
            }
        } else {
            self.job_spawn(owner, spawn, deadline, None, false);
        }
    }
    fn job_check(
        &mut self,
        owner: Token,
        spawn: io::kernel::Spawn,
        deadline: Time,
        program: &[u8],
        hook: &[u8],
        hooks: Hooks,
    ) -> Result<(), Box<[u8]>> {
        let op = self.job_token();
        let (check, kind) = hooks::Check::start(op, deadline, spawn, program, hook, hooks)?;
        self.jobs.checks.insert(owner, check).expect("root bounds job checks");
        self.submitted.push(io::kernel::Submit { op, kind });
        Ok(())
    }
    fn job_spawn(
        &mut self,
        owner: Token,
        spawn: io::kernel::Spawn,
        deadline: Time,
        time: Option<Timeout>,
        check: bool,
    ) {
        let token = self.job_token();
        let tail = self.env.limits.tooling.tail_bytes;
        let tail = if check { tail.min(self.payload.diagnostic_output) } else { tail };
        let mut process = Process::new(owner, deadline, tail, &self.path, &spawn);
        process.time = time;
        process.check = check;
        self.jobs.processes.insert(token, process).expect("root bounds jobs");
        self.io.push(io::Request::Spawn { owner: token, spawn });
    }
    fn job_not_run(&mut self, owner: Token, exit: Exit, tail: Box<[u8]>) {
        above(&mut self.events, owner, Event::Exited { owner, exit, tail });
        above(&mut self.events, owner, Event::Gone { owner });
    }
    fn stop_hook(&mut self, owner: Token, exit: Exit) {
        if let Some(check) = self.jobs.checks.get_mut(&owner)
            && let Some(target) = check.stop(exit)
        {
            let op = self.job_token();
            self.jobs.checks.get_mut(&owner).expect("owned hook check").cancel = Some(op);
            self.submitted.push(io::kernel::Submit { op, kind: io::kernel::Op::Cancel { target } });
        }
    }
    fn hook_complete(&mut self, now: Time, answer: io::kernel::Complete) -> Result<(), io::kernel::Complete> {
        let mut owner = None;
        for (token, check) in &self.jobs.checks {
            if check.op == answer.op || check.cancel == Some(answer.op) {
                owner = Some(*token);
                break;
            }
        }
        let Some(owner) = owner else { return Err(answer) };
        let check = self.jobs.checks.get_mut(&owner).expect("owned hook check");
        if check.cancel == Some(answer.op) {
            check.cancel = None;
        } else {
            if is_due(check.deadline, now) {
                // This operation already completed; only its descriptors need to drain.
                let _target = check.stop(Exit::Deadline);
            }
            if let Some(kind) = check.complete(answer) {
                let op = self.job_token();
                self.jobs.checks.get_mut(&owner).expect("owned hook check").op = op;
                self.submitted.push(io::kernel::Submit { op, kind });
                return Ok(());
            }
        }
        if check.ended() {
            let end = self.jobs.checks.remove(&owner).expect("drained hook check").end(&self.path);
            if self.jobs.pre_merges.contains_key(&owner) {
                self.pre_merge_checked(owner, end);
                return Ok(());
            }
            match end {
                hooks::End::Run { spawn, deadline, time } => {
                    let check = spawn.args.is_empty();
                    let default = if check { self.agent.run_limits.check_timeout } else { HOOK_TIME };
                    let Timing { duration, cut, line } = command_time(time, hooks::moment(&spawn), default);
                    let cut_bytes = if let Some(line) = cut {
                        let size = u32::try_from(line.len()).expect("bounded cut line");
                        above(&mut self.events, owner, Event::TimeCut { owner, line });
                        size.checked_add(1).expect("cut line and newline")
                    } else {
                        0
                    };
                    let at = now.saturating_add(duration);
                    // Finish is a check within the assignment's deadline; tooling keeps its existing tie order.
                    let time = if at < deadline || (at == deadline && !check) {
                        Some(Timeout { line: Some(line), cut_bytes })
                    } else {
                        None
                    };
                    self.job_spawn(owner, spawn, deadline.min(at), time, check);
                }
                hooks::End::NotRun { exit, tail } => self.job_not_run(owner, exit, tail),
            }
        }
        Ok(())
    }
    fn job_file(&mut self, file: files::File, kind: io::kernel::Op) {
        let op = self.job_token();
        self.jobs.files.insert(op, file).expect("root bounds job files");
        self.submitted.push(io::kernel::Submit { op, kind });
    }
    pub(super) fn job_complete(
        &mut self,
        now: Time,
        complete: io::kernel::Complete,
    ) -> Result<(), io::kernel::Complete> {
        let complete = match self.hook_complete(now, complete) {
            Ok(()) => return Ok(()),
            Err(complete) => complete,
        };
        let Some(mut file) = self.jobs.files.remove(&complete.op) else {
            return Err(complete);
        };
        match file.complete(complete, self.aborted.is_some()) {
            files::Next::Run(op) => self.job_file(file, op),
            files::Next::End(event) => {
                if self.jobs.pre_merges.contains_key(&file.owner()) {
                    self.pre_merge_event(file.owner(), event, None);
                } else {
                    above(&mut self.events, file.owner(), event);
                }
            }
            files::Next::Removed(removed) => self.pre_merge_removed(file.owner(), removed),
        }
        Ok(())
    }
    pub(super) fn job_up(&mut self, event: io::Event) {
        let owner = event.owner().expect("job io owner");
        let mut found = None;
        for (token, process) in &self.jobs.processes {
            if *token == owner || process.child == Some(owner) || process.pipes.contains(&Some(owner)) {
                found = Some(*token);
                break;
            }
        }
        let token = found.expect("owned job event");
        let process = self.jobs.processes.get_mut(&token).expect("job process");
        let most = self.env.limits.tooling.tail_bytes.min(if process.check {
            self.payload.diagnostic_output
        } else {
            self.env.limits.host.detail_bytes
        });
        let owner = process.owner;
        if self.jobs.pre_merges.contains_key(&owner) {
            let mut events = Queue::uncapped();
            let gone = process.up(token, event, most, &mut self.io, &mut events);
            let signal = process.signal;
            if gone {
                drop(self.jobs.processes.remove(&token));
            }
            for _ in 0..events.len() {
                let event = events.pop().expect("each process event is drained once");
                let root::Event::Job { event, .. } = event else { unreachable!("process produces job events") };
                self.pre_merge_event(owner, event, signal);
            }
        } else if process.up(token, event, most, &mut self.io, &mut self.events) {
            drop(self.jobs.processes.remove(&token));
        }
    }
    pub(super) fn jobs_fire(&mut self, now: Time, abort: bool) {
        self.hooks_fire(now, abort);
        let mut due = List::with_capacity(self.jobs.processes.len());
        for (token, process) in &self.jobs.processes {
            if abort
                || match process.deadline {
                    Some(at) => at <= now,
                    None => false,
                }
            {
                due.push(*token).expect("job count");
            }
        }
        for token in &due {
            let process = self.jobs.processes.get_mut(token).expect("owned job");
            if abort {
                process.abort(&mut self.io);
            } else {
                process.fire(now, &mut self.io);
            }
        }
    }
    fn hooks_fire(&mut self, now: Time, abort: bool) {
        let mut due = List::with_capacity(self.jobs.checks.len());
        for (owner, check) in &self.jobs.checks {
            if abort || is_due(check.deadline, now) {
                due.push(*owner).expect("hook check count");
            }
        }
        for owner in &due {
            self.stop_hook(*owner, if abort { Exit::Signal } else { Exit::Deadline });
        }
    }
}
fn command_time(time: hooks::CommandTime, moment: &[u8], default: Duration) -> Timing {
    let (duration, cut, path) = match time {
        hooks::CommandTime::Hook { path, asked, ceiling } => {
            let cut = match asked {
                Some(asked) if asked > ceiling => Some(cut_text(moment, asked, ceiling)),
                Some(_) | None => None,
            };
            let ceiling = Duration::from_secs(u64::from(ceiling));
            let duration = match asked {
                Some(asked) => Duration::from_secs(u64::from(asked)),
                None => default,
            };
            (duration.min(ceiling), cut, Some(path))
        }
        hooks::CommandTime::Fallback { ceiling } => (default.min(Duration::from_secs(u64::from(ceiling))), None, None),
    };
    let millis = duration.as_millis();
    let (count, unit) =
        if millis % 1_000 == 0 { (millis / 1_000, b" s".as_slice()) } else { (millis, b" ms".as_slice()) };
    let number = Decimal::of(count);
    let why = joined(&[b"ran past its ", number.as_bytes(), unit]);
    let line = match path {
        Some(path) => hook_failure(&path, &why),
        None => joined(&[b"fallback command: ", &why]),
    };
    Timing { duration, cut, line }
}

fn timeout_why(seconds: u64) -> Box<[u8]> {
    let number = Decimal::of(seconds);
    joined(&[b"ran past its ", number.as_bytes(), b" s"])
}

fn above(events: &mut Queue<root::Event>, owner: Token, event: Event) {
    events.push(root::Event::Job { owner, event });
}
fn is_due(deadline: Option<Time>, now: Time) -> bool {
    match deadline {
        Some(at) => at <= now,
        None => false,
    }
}
fn job_hook<'a>(program: &'a [u8], directory: &[u8], check: bool) -> Option<&'a [u8]> {
    let command = program.strip_prefix(directory)?.strip_prefix(b"/")?;
    if check {
        return if command == root::tooling::FINISH_HOOK { Some(command) } else { None };
    }
    let (_, hook) = root::tooling::hook_path(command)?;
    Some(hook)
}
fn relative(path: &[u8], bound: u32) -> bool {
    if path.is_empty()
        || path.starts_with(b"/")
        || path.contains(&0)
        || path.len() > usize::try_from(bound).expect("path bound")
    {
        return false;
    }
    let mut start = 0;
    for (index, byte) in path.iter().enumerate() {
        if *byte == b'/' {
            if index == start || path.get(start..index) == Some(b"..".as_slice()) {
                return false;
            }
            start = index.checked_add(1).expect("bounded path");
        }
    }
    !(path.get(start..) == Some(b"..".as_slice()) || start == path.len())
}
fn joined(parts: &[&[u8]]) -> Box<[u8]> {
    let mut size = 0_usize;
    for part in parts {
        size = size.checked_add(part.len()).expect("bounded job path");
    }
    let mut writer = Writer::new(size);
    for part in parts {
        writer.put(part).expect("measured bytes");
    }
    writer.finish()
}
impl Process {
    fn new(owner: Token, deadline: Time, tail_bytes: u32, root: &[u8], spawn: &io::kernel::Spawn) -> Self {
        Self {
            owner,
            deadline: Some(deadline),
            time: None,
            child: None,
            pipes: [None; 2],
            ended: [false; 2],
            exit: None,
            signal: None,
            told: false,
            killed: None,
            aborted: false,
            check: false,
            tail: ByteRing::new(tail_bytes),
            setup: joined(&[b"spawn command ", &spawn.program, b" in ", root, b"/", &spawn.dir]),
        }
    }
    fn fire(&mut self, now: Time, io: &mut Queue<io::Request>) {
        if is_due(self.deadline, now) {
            self.exit = Some(if self.time.is_some() { Exit::Time } else { Exit::Deadline });
            self.kill(io::kernel::Reason::Deadline, io);
        }
    }
    fn abort(&mut self, io: &mut Queue<io::Request>) {
        if self.aborted {
            return;
        }
        self.aborted = true;
        self.kill(io::kernel::Reason::Closed, io);
        self.close_aborted(io);
    }
    fn close_aborted(&self, io: &mut Queue<io::Request>) {
        if let Some(child) = self.child {
            io.push(io::Request::Abort { entity: child });
        }
        for pipe in self.pipes.iter().flatten() {
            io.push(io::Request::Abort { entity: *pipe });
        }
    }
    fn kill(&mut self, reason: io::kernel::Reason, io: &mut Queue<io::Request>) {
        if self.killed.is_some() {
            return;
        }
        self.killed = Some(reason);
        self.deadline = None;
        if let Some(child) = self.child {
            io.push(io::Request::Signal {
                child,
                signal: io::kernel::Signal::Kill,
                to: io::kernel::Target::Group,
                reason,
            });
        }
    }
    fn demand(pipe: Token, io: &mut Queue<io::Request>) {
        io.push(io::Request::Stream {
            stream: pipe,
            down: stream::Down::Demand { read: stream::Read::Arrived { max: 4096 }, room: 0 },
        });
    }
    fn up(
        &mut self,
        token: Token,
        event: io::Event,
        most: u32,
        io: &mut Queue<io::Request>,
        events: &mut Queue<root::Event>,
    ) -> bool {
        match event {
            io::Event::Spawned { child, pipes, .. } => {
                assert_eq!(pipes.len(), 2, "job output pipes");
                self.child = Some(child);
                self.pipes = [pipes.first().copied(), pipes.get(1).copied()];
                above(events, self.owner, Event::Spawned { owner: self.owner });
                if let Some(reason) = self.killed {
                    io.push(io::Request::Signal {
                        child,
                        signal: io::kernel::Signal::Kill,
                        to: io::kernel::Target::Group,
                        reason,
                    });
                }
                if self.aborted {
                    self.close_aborted(io);
                } else {
                    for pipe in &pipes {
                        Self::demand(*pipe, io);
                    }
                }
            }
            io::Event::Exited { exit, .. } => {
                if self.exit.is_none() {
                    self.exit = Some(match exit {
                        io::kernel::Exit::Code(code) => Exit::Code(code),
                        io::kernel::Exit::Signal(signal) => {
                            self.signal = Some(signal);
                            Exit::Signal
                        }
                    });
                }
            }
            io::Event::Stream { owner, up } => {
                let index = usize::from(self.pipes.first() != Some(&Some(owner)));
                match up {
                    stream::Up::Bytes(bytes) => {
                        if index == 1 || self.check {
                            self.tail.write(&bytes);
                        }
                        if !self.aborted {
                            Self::demand(owner, io);
                        }
                    }
                    stream::Up::End | stream::Up::Failed(_) => {
                        *self.ended.get_mut(index).expect("output pipe") = true;
                        io.push(io::Request::Close { entity: owner });
                    }
                    stream::Up::Room => {}
                }
            }
            io::Event::Closed { owner } if owner == token || self.child == Some(owner) => {
                self.tell(most, events);
                above(events, self.owner, Event::Gone { owner: self.owner });
                return true;
            }
            io::Event::Failed { error, .. } => {
                self.tail.write(&self.setup);
                self.tail.write(b" failed: ");
                self.tail.write(match error {
                    io::Error::Refused => b"Refused",
                    io::Error::Unreachable => b"Unreachable",
                    io::Error::TimedOut => b"TimedOut",
                    io::Error::Reset => b"Reset",
                    io::Error::Busy => b"Busy",
                    io::Error::Reach(_) => b"Reach",
                    io::Error::Other => b"Other",
                });
                if self.exit.is_none() {
                    self.exit = Some(Exit::Signal);
                }
                self.deadline = None;
            }
            io::Event::Listening { .. }
            | io::Event::Accepted { .. }
            | io::Event::Connecting { .. }
            | io::Event::Connected { .. }
            | io::Event::Output { .. }
            | io::Event::Usage { .. }
            | io::Event::Window { .. }
            | io::Event::Resized
            | io::Event::Shutdown { .. }
            | io::Event::Closed { .. } => {}
        }
        if self.exit.is_some() && self.ended == [true; 2] && !self.told {
            self.tell(most, events);
            if let Some(child) = self.child {
                io.push(io::Request::Close { entity: child });
            }
        }
        false
    }
    fn tell(&mut self, most: u32, events: &mut Queue<root::Event>) {
        if self.told {
            return;
        }
        self.told = true;
        self.deadline = None;
        let exit = self.exit.take().unwrap_or(Exit::Signal);
        let ring = core::mem::replace(&mut self.tail, ByteRing::new(0));
        let mut cut = ring.dropped();
        let mut tail = ring.tail();
        if exit == Exit::Time {
            let timeout = self.time.take().expect("timed command");
            if let Some(line) = timeout.line {
                let bound = most.saturating_sub(timeout.cut_bytes);
                let keep = skein_lib::usize_of(bound).saturating_sub(line.len().saturating_add(1));
                cut = cut.saturating_add(skein_lib::len_u64(tail.len().saturating_sub(keep)));
                tail = tail_after_line(&line, &tail, bound);
            }
        }
        let event = if self.check {
            Event::CheckExited { owner: self.owner, exit, tail, cut }
        } else {
            Event::Exited { owner: self.owner, exit, tail }
        };
        above(events, self.owner, event);
    }
}
