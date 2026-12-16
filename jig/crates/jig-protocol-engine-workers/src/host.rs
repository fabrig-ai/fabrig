//! Accepted streams and the workers' component (jig/docs/design/protocol/channel/worker-link.md, 1.2).
//! The owner's pull and listener lifecycle (jig/docs/design/protocol/service-parts.md, 1.3).
use crate::{Component, Event, Limits, Loss, PreparedWires, Request};
use alloc::boxed::Box;
use jig_domain_host as hub;
use jig_domain_link::Grant;
use jig_protocol_config::{self as config, Path, Problems, What};
use jig_protocol_worker_wire::Part;
pub use jig_protocol_worker_wire::convert::Converting;
use skein_channel::{Lower, LowerEvent};
use skein_codec::schema::Schema;
use skein_io as io;
use skein_lib::{Duration, List, Map, Queue, Time, Token, stream};

/// The owner's namespaces for this part's io (skein/docs/design/runtime/lib.md, 4).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Tokens {
    pub listeners: u8,
    pub connections: u8,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Closing {
    Drain,
    Abort,
}

/// What the channel hands its root, in the component's order; the owner routes each before the next.
#[derive(Debug)]
pub enum Output {
    /// The oldest value waits for a written converter.
    Convert,
    /// A pause ask the worker's layout cannot carry (protocol/channel/pause.md, 3).
    Unpaused {
        worker: Box<[u8]>,
        version: u16,
        mode: jig_domain_link::PauseMode,
    },
    Told {
        worker: Box<[u8]>,
        version: u16,
        wait: Option<Duration>,
    },
    /// The engine logs `worker NAME took its figures` (protocol/channel/figures.md, 3).
    FiguresTaken {
        worker: Box<[u8]>,
    },
    Opened {
        worker: Box<[u8]>,
        converted: List<Box<str>>,
        statement: crate::Statement,
    },
    Refused {
        worker: Option<Box<[u8]>>,
        reason: u16,
        text: Box<[u8]>,
    },
    Hello {
        channel: Token,
        worker: u32,
        hello: jig_domain_link::Hello,
    },
    Up {
        channel: Token,
        up: hub::LinkUp,
        parts: Box<[Part]>,
    },
    Lost {
        channel: Token,
    },
    Unsent {
        worker: Box<[u8]>,
        channel: Token,
        unsent: crate::Unsent,
    },
    Unread {
        worker: Box<[u8]>,
        kind: jig_protocol_worker_wire::Kind,
        problem: jig_protocol_worker_wire::layouts::Unconverted,
    },
    Ended {
        worker: Option<Box<[u8]>>,
        channel: Option<Token>,
        why: Loss,
    },
}

/// What became of an event `up` was given.
#[must_use]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Seen {
    Taken,
    /// An event this part has no use for.
    Unknown,
    /// A listener closed: `ending` says whether the part was already closing.
    ListenerClosed {
        ending: bool,
    },
}

#[expect(clippy::partial_pub_fields, reason = "the owner reads io, the bound address and the component")]
pub struct Workers {
    /// Bound address awaiting the owner's report.
    pub listening: Option<core::net::SocketAddr>,
    pub component: Component,
    pub io: Queue<io::Request>,
    out: Queue<Request>,
    listeners: List<(Token, io::Addr, Option<Token>)>,
    sockets: Map<Token, Token>,
    tokens: Tokens,
    next: u64,
    now: Time,
    opened: bool,
    ending: Option<Closing>,
    component_closed: bool,
}
impl core::fmt::Debug for Workers {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Workers")
            .field("listening", &self.listening)
            .field("opened", &self.opened)
            .field("ending", &self.ending)
            .field("io", &self.io.len())
            .field("out", &self.out.len())
            .field("sockets", &self.sockets.len())
            .field("listeners", &self.listeners.len())
            .finish_non_exhaustive()
    }
}
/// A problem at `engine.hosts`.
#[must_use]
pub fn invalid(what: What) -> Problems {
    let mut found = Problems::empty();
    found.push(Path::root().member(b"engine").member(b"hosts"), what);
    found
}
impl Workers {
    pub fn new(
        config: &config::Engine,
        tokens: Tokens,
        application: jig_protocol_worker_wire::Application,
        limits: &Limits,
        prepared: &'static [Schema],
    ) -> Result<Self, Problems> {
        Self::build(config, tokens, application, limits, None, prepared)
    }
    /// Constructs a fresh host with the immutable full channel table prepared for these limits.
    pub fn with_schema(
        config: &config::Engine,
        tokens: Tokens,
        application: jig_protocol_worker_wire::Application,
        limits: &Limits,
        schema: skein_channel::Schema,
        prepared: &'static [Schema],
    ) -> Result<Self, Problems> {
        Self::build(config, tokens, application, limits, Some(schema), prepared)
    }
    /// Constructs a fresh host without parsing its prepared wire texts again.
    pub fn with_prepared_wires(
        config: &config::Engine,
        tokens: Tokens,
        limits: &Limits,
        schema: skein_channel::Schema,
        wires: PreparedWires,
    ) -> Result<Self, Problems> {
        let component =
            Component::with_prepared_wires(limits, Box::new([]), wires, schema).or(Err(invalid(What::Bound)))?;
        Self::from_component(config, tokens, limits, component)
    }
    fn build(
        config: &config::Engine,
        tokens: Tokens,
        application: jig_protocol_worker_wire::Application,
        limits: &Limits,
        schema: Option<skein_channel::Schema>,
        prepared: &'static [Schema],
    ) -> Result<Self, Problems> {
        let codec = jig_protocol_worker_wire::sizes::limits(&limits.sizes).ok_or(invalid(What::Bound))?;
        let (schema, spoken) = match schema {
            Some(schema) => (schema, jig_protocol_worker_wire::spoken(prepared)),
            None => jig_protocol_worker_wire::schema_and_spoken(&codec, prepared).or(Err(invalid(What::Bound)))?,
        };
        let component = Component::with_schema(limits, Box::new([]), spoken, application, schema, prepared)
            .or(Err(invalid(What::Bound)))?;
        Self::from_component(config, tokens, limits, component)
    }
    fn from_component(
        config: &config::Engine,
        tokens: Tokens,
        limits: &Limits,
        component: Component,
    ) -> Result<Self, Problems> {
        let count = u32::try_from(config.hosts.listener.len()).or(Err(invalid(What::Bound)))?;
        if count == 0 || count > config.limits.io.sockets {
            return Err(invalid(What::Bound));
        }
        let mut listeners = List::with_capacity(count);
        let mut io = Queue::uncapped();
        for (index, address) in config.hosts.listener.iter().enumerate() {
            let config::Address::Addr(address) = address else {
                return Err(invalid(What::Form));
            };
            let owner = Token::tagged(tokens.listeners, u64::try_from(index).expect("listener count"))
                .expect("service token fits its namespace");
            io.push(io::Request::Listen { owner, addr: *address });
            listeners.push((owner, *address, None)).expect("listener count");
        }
        Ok(Self {
            listening: None,
            component,
            out: Queue::uncapped(),
            io,
            listeners,
            sockets: Map::with_capacity(limits.workers.checked_add(limits.opening).expect("connections")),
            next: 1,
            now: Time::ZERO,
            opened: false,
            ending: None,
            component_closed: false,
            tokens,
        })
    }
    #[must_use]
    pub fn next_deadline(&self) -> Option<Time> {
        self.component.next_deadline()
    }
    #[must_use]
    pub fn opened(&self) -> bool {
        self.opened
    }
    #[must_use]
    pub fn work_pending(&self, now: Time) -> bool {
        let deadline = self.next_deadline();
        !self.io.is_empty() || !self.out.is_empty() || (deadline.is_some() && deadline <= Some(now))
    }
    #[must_use]
    pub fn ending(&self) -> Option<Closing> {
        self.ending
    }
    #[must_use]
    pub fn listener_address(&self, owner: Option<Token>) -> Option<io::Addr> {
        for (name, address, _) in &self.listeners {
            if Some(*name) == owner {
                return Some(*address);
            }
        }
        None
    }
    /// Takes timers for the next operation (protocol/channel/figures.md, 3).
    #[must_use]
    pub fn retime(&mut self, timers: crate::Timers) -> bool {
        self.component.retime(timers)
    }
    /// Tell each admitted worker the restart wait (protocol/channel/restart.md, 3).
    pub fn restarting(&mut self, wait: Duration) {
        self.component.down(self.now, Event::Restarting { wait }, &mut self.out);
    }
    pub fn down(&mut self, now: Time, event: Event) {
        self.now = now;
        self.component.down(now, event, &mut self.out);
    }
    pub fn up(&mut self, now: Time, event: io::Event) -> Seen {
        let Some(owner) = event.owner() else {
            return Seen::Unknown;
        };
        match event {
            io::Event::Listening { listener, addr, .. } => {
                self.listening = addr.socket();
                for index in 0..self.listeners.len() {
                    let (name, _, slot) = self.listeners.get_mut(index).expect("listener index");
                    if *name == owner {
                        *slot = Some(listener);
                    }
                }
                self.opened = listeners_open(&self.listeners);
                self.late_listener(listener);
            }
            io::Event::Accepted { socket, .. } => {
                let connection =
                    Token::tagged(self.tokens.connections, self.next).expect("service token fits its namespace");
                self.next = self.next.checked_add(1).expect("connection owner sequence");
                if self.sockets.insert(connection, socket).is_err() {
                    self.io.push(io::Request::Reject { socket });
                    self.out.push(Request::Ended { connection, worker: None, channel: None, why: Loss::NoRoom });
                } else {
                    let in_process = match self.listener_address(Some(owner)) {
                        Some(io::Addr::InProcess(_)) => true,
                        Some(io::Addr::Ip(_)) | None => false,
                    };
                    self.down(now, Event::Accepted { connection, in_process });
                }
            }
            io::Event::Stream { up, .. } => {
                self.down(now, Event::Lower { connection: owner, event: LowerEvent::Read(up) });
            }
            io::Event::Output { up, .. } => {
                self.down(now, Event::Lower { connection: owner, event: LowerEvent::Write(up) });
            }
            io::Event::Closed { .. } => {
                if self.listener_closed(owner) {
                    return Seen::ListenerClosed { ending: self.ending.is_some() };
                }
                let _socket = self.sockets.remove(&owner);
                self.down(now, Event::Gone { connection: owner });
            }
            io::Event::Failed { .. }
            | io::Event::Connecting { .. }
            | io::Event::Connected { .. }
            | io::Event::Spawned { .. }
            | io::Event::Exited { .. }
            | io::Event::ChildUsage { .. }
            | io::Event::Usage { .. }
            | io::Event::Resized
            | io::Event::Window { .. }
            | io::Event::Shutdown { .. } => return Seen::Unknown,
        }
        Seen::Taken
    }
    /// The time of the last input, also used while routing its outputs.
    #[must_use]
    pub fn now(&self) -> Time {
        self.now
    }

    /// Lends the value announced by `Output::Convert`, if its channel still exists.
    #[must_use]
    pub fn converting(&self) -> Option<Converting<'_>> {
        self.component.converting()
    }

    /// Answers `Output::Convert` before taking the next output.
    pub fn converted(&mut self, now: Time, answer: Result<Box<[u8]>, skein_codec::layout::Refusal>) {
        self.now = now;
        self.component.converted(now, answer, &mut self.out);
    }

    /// The component's requests waiting for `output`.
    #[must_use]
    pub fn pending(&self) -> u32 {
        self.out.len()
    }
    /// Takes one request, doing itself what needs no owner.
    pub fn output(&mut self) -> Option<Output> {
        match self.out.pop()? {
            Request::Convert => return Some(Output::Convert),
            Request::Unpaused { worker, version, mode } => return Some(Output::Unpaused { worker, version, mode }),
            Request::Told { worker, version, wait } => return Some(Output::Told { worker, version, wait }),
            Request::Take { connection } => self.io.push(io::Request::Bind {
                socket: *self.sockets.get(&connection).expect("accepted socket"),
                owner: connection,
            }),
            Request::TurnAway { connection } => {
                if let Some(socket) = self.sockets.remove(&connection) {
                    self.io.push(io::Request::Reject { socket });
                }
            }
            Request::Close { connection } => {
                if let Some(socket) = self.sockets.get(&connection) {
                    self.io.push(io::Request::Close { entity: *socket });
                }
            }
            Request::Abort { connection } => {
                if let Some(socket) = self.sockets.get(&connection) {
                    self.io.push(io::Request::Abort { entity: *socket });
                }
            }
            Request::Lower { connection, lower } => {
                if let Some(socket) = self.sockets.get(&connection) {
                    self.io.push(match lower {
                        Lower::Read(down) => io::Request::Stream { stream: *socket, down },
                        Lower::Write(down) => io::Request::Output { stream: *socket, down },
                        Lower::FinishWrite => io::Request::Stream { stream: *socket, down: stream::Down::Finish },
                    });
                }
            }
            Request::Opened { worker, converted, statement } => {
                return Some(Output::Opened {
                    worker: skein_lib::bytes::copy_of(
                        self.component.worker_name(worker).expect("authenticated worker name"),
                    ),
                    converted,
                    statement,
                });
            }
            Request::Refused { worker, reason, text } => {
                let worker = match worker {
                    Some(index) => Some(skein_lib::bytes::copy_of(
                        self.component.worker_name(index).expect("authenticated worker name"),
                    )),
                    None => None,
                };
                return Some(Output::Refused { worker, reason, text });
            }
            Request::FiguresTaken { worker } => {
                let worker =
                    self.component.workers.get(skein_lib::usize_of(worker)).expect("configured worker").name.clone();
                return Some(Output::FiguresTaken { worker });
            }
            Request::Hello { channel, worker, hello } => return Some(Output::Hello { channel, worker, hello }),
            Request::Up { channel, up, parts } => return Some(Output::Up { channel, up, parts }),
            Request::Lost { channel } => return Some(Output::Lost { channel }),
            Request::Unsent { worker, channel, unsent } => {
                let worker =
                    skein_lib::bytes::copy_of(self.component.worker_name(worker).expect("authenticated worker name"));
                return Some(Output::Unsent { worker, channel, unsent });
            }
            Request::Unread { worker, kind, problem } => {
                let worker =
                    skein_lib::bytes::copy_of(self.component.worker_name(worker).expect("authenticated worker name"));
                return Some(Output::Unread { worker, kind, problem });
            }
            Request::Ended { worker, channel, why, .. } => {
                let worker = match worker {
                    Some(worker) => Some(skein_lib::bytes::copy_of(
                        self.component.worker_name(worker).expect("authenticated worker name"),
                    )),
                    None => None,
                };
                return Some(Output::Ended { worker, channel, why });
            }
            Request::Closed => self.component_closed = true,
        }
        None
    }
    pub fn iterate(&mut self, now: Time) {
        self.now = now;
        self.component.fire(now, &mut self.out);
    }
    pub fn abort(&mut self, now: Time) {
        if self.ending != Some(Closing::Abort) {
            self.ending = Some(Closing::Abort);
            for (_, _, listener) in &self.listeners {
                if let Some(listener) = listener {
                    self.io.push(io::Request::Abort { entity: *listener });
                }
            }
            self.down(now, Event::Abort);
        }
    }
    fn listener_closed(&mut self, owner: Token) -> bool {
        for index in 0..self.listeners.len() {
            let (name, _, listener) = self.listeners.get_mut(index).expect("listener index");
            if *name == owner {
                *listener = None;
                return true;
            }
        }
        false
    }
    fn late_listener(&mut self, listener: Token) {
        match self.ending {
            Some(Closing::Abort) => self.io.push(io::Request::Abort { entity: listener }),
            Some(Closing::Drain) => self.io.push(io::Request::Close { entity: listener }),
            None => {}
        }
    }
    /// Close listeners and drain the channel component.
    pub fn close(&mut self, now: Time) {
        self.ending = Some(Closing::Drain);
        for (_, _, listener) in &self.listeners {
            if let Some(listener) = listener {
                self.io.push(io::Request::Close { entity: *listener });
            }
        }
        self.down(now, Event::Close);
    }
    /// Every listener, accepted socket and queued request has closed.
    #[must_use]
    pub fn closed(&self) -> bool {
        if !self.component_closed || !self.sockets.is_empty() || !self.io.is_empty() {
            return false;
        }
        for (_, _, listener) in &self.listeners {
            if listener.is_some() {
                return false;
            }
        }
        true
    }
}
fn listeners_open(listeners: &List<(Token, io::Addr, Option<Token>)>) -> bool {
    for (_, _, entity) in listeners {
        if entity.is_none() {
            return false;
        }
    }
    true
}

/// The grants a down carries, whose values the owner holds, in order.
#[must_use]
pub fn grants(down: &hub::LinkDown) -> &[Grant] {
    match down {
        hub::LinkDown::AssignJob { job } => &job.grants,
        hub::LinkDown::Assign { assignment } => &assignment.assignment.grants,
        hub::LinkDown::ReadList { grant, .. } | hub::LinkDown::Grant { grant, .. } => ::core::slice::from_ref(grant),
        hub::LinkDown::Pause { .. }
        | hub::LinkDown::ReadUsage { .. }
        | hub::LinkDown::Sources { .. }
        | hub::LinkDown::Check { .. }
        | hub::LinkDown::SignOut { .. }
        | hub::LinkDown::Message { .. }
        | hub::LinkDown::Asked { .. }
        | hub::LinkDown::Relayed { .. }
        | hub::LinkDown::ModelGiven { .. }
        | hub::LinkDown::PartKept { .. }
        | hub::LinkDown::OutputKept { .. }
        | hub::LinkDown::TurnKept { .. }
        | hub::LinkDown::Acknowledge { .. }
        | hub::LinkDown::Cancel { .. } => &[],
    }
}
