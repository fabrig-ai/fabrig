//! The background try (temper/docs/design/protocol/setup/box.md, 1).
//! Its diagnostics belong only to box.log (temper/docs/design/protocol/setup/box-supervision.md, 1).
use super::{BoxLine, Ripgrep, Service, Settings, spawn_environment};
use crate::{host::LINE_BYTES, lines::joined, pipe};
use alloc::boxed::Box;
use skein_io::{
    Event, Request,
    kernel::{self, Exit},
};
use skein_lib::{
    Decimal, Duration, List, Queue, Time, Token, Wall, bytes,
    stream::{Down, Read, Up},
};

const COMMAND: &[u8] = b"fetch-ripgrep";
const LATER: &[u8] = b"; trying again at the next start\n";
// The longest suffix is LATER. Leave room for the rest of the line and its UTC stamp.
const OVERHEAD: usize = b"00:00:00Z ripgrep  not fetched: ".len().saturating_add(LATER.len());
const RETRY_MINUTES: [u64; 3] = [1, 5, 30];

#[derive(Debug)]
enum Phase {
    Waiting { at: Time, failures: usize },
    Trying(Attempt),
    Done,
}

#[derive(Debug)]
struct Attempt {
    owner: Token,
    failures: usize,
    process: Process,
    stderr: Stderr,
    line: List<u8>,
    last: Option<Box<[u8]>>,
}

#[derive(Debug)]
enum Process {
    Starting,
    Live { child: Token, signal: Signal },
    Ending(Ending),
    Closed(Ending),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stderr {
    Absent,
    Ready(Token),
    Reading(Token),
    Closing(Token),
}

impl Stderr {
    fn owns(self, stream: Token) -> bool {
        match self {
            Self::Ready(token) | Self::Reading(token) | Self::Closing(token) => token == stream,
            Self::Absent => false,
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Ending {
    exit: Option<Exit>,
    now: Time,
    wall: Wall,
}

#[derive(Clone, Copy, Debug)]
enum Signal {
    None,
    First(Time),
    Second(Time),
    Closing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stop {
    No,
    Graceful,
    Forced,
}

#[derive(Debug)]
pub(super) struct Background {
    fetch: Ripgrep,
    phase: Phase,
    stop: Stop,
    grace: Duration,
    line_bytes: u32,
}

impl Background {
    pub fn new(fetch: Ripgrep, grace: Duration, log_bytes: u32) -> Self {
        let fixed = OVERHEAD.saturating_add(fetch.version.len());
        let room = usize::try_from(log_bytes).expect("log bound fits usize").saturating_sub(fixed);
        assert!(
            room >= b"fetch-ripgrep killed by signal 4294967295".len(),
            "the pinned version and fallback fit box.log"
        );
        let line_bytes = u32::try_from(room).expect("room within log bound").min(LINE_BYTES);
        Self { fetch, phase: Phase::Waiting { at: Time::ZERO, failures: 0 }, stop: Stop::No, grace, line_bytes }
    }

    pub fn stop(&mut self, force: bool) {
        if force {
            self.stop = Stop::Forced;
        } else if self.stop == Stop::No {
            self.stop = Stop::Graceful;
        }
        if self.settled() {
            self.phase = Phase::Done;
        }
    }

    pub fn settled(&self) -> bool {
        match self.phase {
            Phase::Trying(_) => false,
            Phase::Waiting { .. } | Phase::Done => true,
        }
    }

    pub fn deadline(&self, running: bool) -> Option<Time> {
        match &self.phase {
            Phase::Waiting { at, .. } if running => Some(*at),
            Phase::Waiting { .. } | Phase::Done => None,
            Phase::Trying(attempt) => attempt.deadline(self.stop),
        }
    }
}

impl Attempt {
    fn deadline(&self, stop: Stop) -> Option<Time> {
        match self.stderr {
            Stderr::Ready(_) => return Some(Time::ZERO),
            Stderr::Absent | Stderr::Reading(_) | Stderr::Closing(_) => {}
        }
        match &self.process {
            Process::Live { signal, .. } => match signal {
                Signal::Closing => None,
                Signal::None if stop == Stop::No => None,
                Signal::None => Some(Time::ZERO),
                Signal::First(_) | Signal::Second(_) if stop == Stop::Forced => Some(Time::ZERO),
                Signal::First(at) | Signal::Second(at) => Some(*at),
            },
            Process::Closed(_) if self.stderr == Stderr::Absent => Some(Time::ZERO),
            Process::Starting | Process::Ending(_) | Process::Closed(_) => None,
        }
    }

    fn signal(&mut self, stop: Stop, now: Time, grace: Duration, requests: &mut Queue<Request>) {
        let (child, signal) = match &mut self.process {
            Process::Live { child, signal } => (child, signal),
            Process::Starting | Process::Ending(_) | Process::Closed(_) => return,
        };
        let at = now.saturating_add(grace);
        let next = match *signal {
            Signal::None | Signal::First(_) | Signal::Second(_) if stop == Stop::Forced => Signal::Closing,
            Signal::None if stop != Stop::No => Signal::First(at),
            Signal::First(due) if due <= now => Signal::Second(at),
            Signal::Second(due) if due <= now => Signal::Closing,
            Signal::Closing | Signal::None | Signal::First(_) | Signal::Second(_) => return,
        };
        match next {
            Signal::First(_) | Signal::Second(_) => super::terminate_child(*child, requests),
            Signal::Closing => requests.push(Request::Close { entity: *child }),
            Signal::None => unreachable!("stop never disarms a live try"),
        }
        *signal = next;
    }

    fn stream(&mut self, owner: Token, up: Up, requests: &mut Queue<Request>) {
        match up {
            Up::Bytes(chunk) => {
                self.stderr = Stderr::Ready(owner);
                for byte in &chunk {
                    if *byte == b'\n' {
                        self.last = Some(bytes::copy_of(self.line.as_slice()));
                        self.line.clear();
                    } else if self.line.room() > 0 {
                        self.line.push(*byte).expect("bounded stderr line");
                    }
                }
            }
            Up::End | Up::Failed(_) => {
                self.stderr = Stderr::Closing(owner);
                requests.push(Request::Close { entity: owner });
            }
            Up::Room => {}
        }
    }

    fn ending(&mut self, ending: Ending, requests: &mut Queue<Request>) {
        let (child, signal) = match self.process {
            Process::Live { child, signal } => (child, signal),
            Process::Starting | Process::Ending(_) | Process::Closed(_) => return,
        };
        match signal {
            Signal::None | Signal::First(_) | Signal::Second(_) => requests.push(Request::Close { entity: child }),
            Signal::Closing => {}
        }
        self.process = Process::Ending(ending);
    }

    fn failure_line(&self, version: &[u8], exit: Option<Exit>, retry: Option<u64>) -> Box<[u8]> {
        let why = if !self.line.is_empty() {
            bytes::copy_of(self.line.as_slice())
        } else if let Some(last) = &self.last {
            last.clone()
        } else {
            match exit {
                Some(exit) => pipe::exited(COMMAND, exit),
                None => pipe::not_started(COMMAND),
            }
        };
        let suffix = match retry {
            Some(minutes) => joined(&[b"; trying again in ", Decimal::of(minutes).as_bytes(), b" min\n"]),
            None => bytes::copy_of(LATER),
        };
        joined(&[b"ripgrep ", version, b" not fetched: ", &why, &suffix])
    }
}

fn spawn(settings: &Settings, fetch: &Ripgrep) -> kernel::Spawn {
    kernel::Spawn {
        reach: None,
        program: settings.program.clone(),
        args: fetch.args.clone(),
        env: spawn_environment(&settings.environment, 0),
        root: settings.root,
        dir: Box::new([]),
        pipes: Box::new([
            kernel::Pipe { child: 0, way: kernel::Way::Null, parent: None },
            kernel::Pipe { child: 1, way: kernel::Way::Null, parent: None },
            kernel::Pipe { child: 2, way: kernel::Way::Out, parent: None },
        ]),
    }
}

impl Service {
    pub(super) fn ripgrep_event(&mut self, event: Event) -> Option<Event> {
        let Some(background) = &mut self.ripgrep else { return Some(event) };
        let attempt = match &mut background.phase {
            Phase::Trying(attempt) => attempt,
            Phase::Waiting { .. } | Phase::Done => return Some(event),
        };
        let now = self.env.now;
        let wall = self.env.wall;
        match event {
            Event::Spawned { owner, child, pipes } if attempt.owner == owner => {
                attempt.process = Process::Live { child, signal: Signal::None };
                attempt.stderr = Stderr::Ready(*pipes.first().expect("the try has one stderr pipe"));
            }
            Event::Stream { owner, up } if attempt.stderr.owns(owner) => attempt.stream(owner, up, &mut self.requests),
            Event::Exited { owner, exit } if attempt.owner == owner => {
                attempt.ending(Ending { exit: Some(exit), now, wall }, &mut self.requests);
            }
            Event::Failed { owner, .. } if attempt.owner == owner => {
                attempt.ending(Ending { exit: None, now, wall }, &mut self.requests);
            }
            Event::Closed { owner } if attempt.owner == owner => {
                let ending = match attempt.process {
                    Process::Starting => Ending { exit: None, now, wall },
                    Process::Ending(ending) => ending,
                    Process::Live { .. } | Process::Closed(_) => unreachable!("one child close follows its ending"),
                };
                attempt.process = Process::Closed(ending);
            }
            Event::Closed { owner } if attempt.stderr.owns(owner) => attempt.stderr = Stderr::Absent,
            other @ (Event::Shutdown { .. }
            | Event::Spawned { .. }
            | Event::Stream { .. }
            | Event::Exited { .. }
            | Event::Failed { .. }
            | Event::Closed { .. }
            | Event::Listening { .. }
            | Event::Accepted { .. }
            | Event::Connecting { .. }
            | Event::Connected { .. }
            | Event::Output { .. }
            | Event::Usage { .. }
            | Event::ChildUsage { .. }
            | Event::Resized
            | Event::Window { .. }) => return Some(other),
        }
        None
    }

    pub(super) fn ripgrep_work(&mut self) {
        let running = self.phase == super::Phase::Running;
        let timers_ready = self.policy_timers_ready();
        let Some(background) = &mut self.ripgrep else { return };
        if self.machine.outcome().is_some() {
            background.stop(false);
        }
        if self.requests.room() < 2 || !timers_ready {
            return;
        }
        let now = self.env.now;
        let wall = self.env.wall;
        let version = &background.fetch.version;
        let notice = match &mut background.phase {
            Phase::Waiting { at, failures } if running && *at <= now => {
                self.serial = self.serial.checked_add(1).expect("spawn serial");
                let owner = Token::new(self.serial);
                self.requests.push(Request::Spawn { owner, spawn: spawn(&self.settings, &background.fetch) });
                background.phase = Phase::Trying(Attempt {
                    owner,
                    failures: *failures,
                    process: Process::Starting,
                    stderr: Stderr::Absent,
                    line: List::with_capacity(background.line_bytes),
                    last: None,
                });
                self.formatter.notice(&joined(&[b"Fetching ripgrep ", version, b"\n"]), wall)
            }
            Phase::Trying(attempt) => {
                attempt.signal(background.stop, now, background.grace, &mut self.requests);
                match attempt.stderr {
                    Stderr::Ready(stream) => {
                        self.requests.push(Request::Stream {
                            stream,
                            down: Down::Demand { read: Read::Arrived { max: LINE_BYTES }, room: 0 },
                        });
                        attempt.stderr = Stderr::Reading(stream);
                        return;
                    }
                    Stderr::Reading(_) | Stderr::Closing(_) => return,
                    Stderr::Absent => {}
                }
                let ending = match attempt.process {
                    Process::Closed(ending) => ending,
                    Process::Starting | Process::Live { .. } | Process::Ending(_) => return,
                };
                let mut next = Phase::Done;
                let words = if ending.exit == Some(Exit::Code(0)) {
                    joined(&[b"Fetched ripgrep ", version, b"\n"])
                } else {
                    let retry =
                        if background.stop == Stop::No { RETRY_MINUTES.get(attempt.failures).copied() } else { None };
                    if let Some(minutes) = retry {
                        // The pipe may close later; the delay is from the exit, not the drain.
                        next = Phase::Waiting {
                            at: ending.now.saturating_add(Duration::from_secs(minutes.saturating_mul(60))),
                            failures: attempt.failures.saturating_add(1),
                        };
                    }
                    attempt.failure_line(version, ending.exit, retry)
                };
                background.phase = next;
                self.formatter.notice(&words, ending.wall)
            }
            Phase::Waiting { .. } | Phase::Done => return,
        };
        self.box_lines.push(BoxLine::Private(notice));
    }

    pub(super) fn ripgrep_deadline(&self) -> Option<Time> {
        let background = self.ripgrep.as_ref()?;
        if self.requests.room() < 2 {
            return None;
        }
        let stopping = self.machine.outcome().is_some();
        if stopping && background.stop == Stop::No && !background.settled() {
            return Some(Time::ZERO);
        }
        background.deadline(self.phase == super::Phase::Running && !stopping)
    }

    pub(super) fn ripgrep_settled(&self) -> bool {
        match &self.ripgrep {
            Some(background) => background.settled(),
            None => true,
        }
    }
}
