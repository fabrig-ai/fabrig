//! Connections on sockets, with private durable storage (protocol/client/shells.md, 1).
//! Paths and printed links use the application's mapping (protocol/client/default-http.md, 4).
use crate::socket::Socket;
use crate::{Conn, Connections, Limits, files::Files};
use jig_client as client;
use jig_client_protocol_http::{Mapping, Unlinked};
use skein_io::{
    self as io,
    kernel::{Complete, Fd, Submit},
};
use skein_lib::{
    Env, Queue, Secret, Time, Token, Wall,
    stream::{Down, Fault, Up},
};
use skein_tls::client as tls;
use std::collections::{BTreeMap, VecDeque};

/// The engine supplied by the host (protocol/client/shells.md, 1).
#[derive(Clone, Debug)]
pub enum Engine {
    Plain(io::Addr),
    Tls(Tls),
}
#[derive(Clone, Debug)]
pub struct Tls {
    pub name: skein_tls::Name,
    pub host: Box<[u8]>,
    pub addresses: Box<[core::net::SocketAddr]>,
    pub config: skein_tls::Config,
}
impl Engine {
    fn host(&self) -> String {
        match self {
            Self::Plain(addr) => addr.socket().expect("HTTP engine has an IP address").to_string(),
            Self::Tls(tls) => {
                assert!(!tls.addresses.is_empty(), "TLS engine has an address");
                std::str::from_utf8(&tls.host).expect("HTTP host is text").to_owned()
            }
        }
    }
    pub(crate) fn address(&self, attempt: usize) -> Option<io::Addr> {
        match self {
            Self::Plain(addr) => (attempt == 0).then_some(*addr),
            Self::Tls(tls) => tls.addresses.get(attempt).copied().map(io::Addr::Ip),
        }
    }
}
pub struct Settings {
    pub engine: Engine,
    pub directory: Box<[u8]>,
    pub limits: Limits,
    pub io: io::Limits,
    pub mapping: Mapping,
}
/// The shared socket loop for native clients (protocol/client/shells.md, 1).
/// `owner` reserves the high 32 bits of socket tokens; zero uses bare connection names.
pub struct Transport {
    pub(super) connections: Connections,
    engine: Engine,
    tls_limits: tls::Limits,
    refused: Option<tls::Error>,
    incoming: Queue<(Time, io::Event)>,
    sockets: BTreeMap<Conn, Socket>,
    below: Queue<(Conn, Down)>,
    owner: u64,
    closing: bool,
    max: u32,
}
pub struct Shell {
    pub(super) transport: Transport,
    max: u32,
    pub(super) files: Files,
    io: io::Io,
    env: Env<io::Limits>,
    complete: Queue<Complete>,
    submit: Queue<Submit>,
    raw: Queue<Submit>,
    told: Queue<io::Event>,
    requests: Queue<io::Request>,
    events: Queue<client::Event>,
    held: VecDeque<client::Request>,
    closing: bool,
}
impl Shell {
    #[must_use]
    pub fn new(settings: Settings) -> Self {
        assert!(
            settings.io.is_usable()
                && settings.io.intake >= settings.limits.http.head.max(settings.limits.http.read)
                && settings.io.output >= settings.limits.http.request.max(settings.limits.http.send),
            "transport fits io"
        );
        if let Engine::Tls(_) = &settings.engine {
            assert!(
                settings.io.intake >= tls::LARGEST_READ
                    && settings.io.output >= tls::largest_room(&settings.limits.tls),
                "TLS fits io"
            );
        }
        let max = settings.io.sockets;
        let room = max.checked_mul(64).expect("queue bound");
        Self {
            transport: Transport::new(settings.engine, &settings.limits, max, 0, settings.mapping),
            files: Files::new(settings.directory, settings.limits.body_bytes),
            io: io::Io::new(&settings.io),
            env: Env { now: Time::ZERO, wall: Wall::EPOCH, limits: settings.io },
            complete: Queue::with_capacity(room),
            submit: Queue::with_capacity(room),
            raw: Queue::with_capacity(room),
            told: Queue::uncapped(),
            requests: Queue::uncapped(),
            events: Queue::uncapped(),
            held: VecDeque::new(),
            max,
            closing: false,
        }
    }
    /// Point at an engine before the first network request. Files may already be loaded.
    pub fn point(&mut self, engine: io::Addr) {
        assert!(!self.closing && self.held.is_empty() && self.requests.is_empty(), "point before requests");
        assert!(self.transport.sockets.is_empty() && self.transport.below.is_empty(), "point before sockets");
        self.transport.connections.point(engine.socket().expect("HTTP engine has an IP address").to_string());
        self.transport.engine = Engine::Plain(engine);
        self.transport.refused = None;
    }
    #[must_use]
    pub fn refused(&self) -> Option<tls::Error> {
        self.transport.refused
    }
    /// Choose the private directory beneath the adopted root before the first iteration.
    pub fn use_directory(&mut self, directory: Box<[u8]>) {
        self.files.use_directory(directory);
    }
    /// Adopt the caller's directory descriptor and effective user, before startup.
    pub fn adopt(&mut self, root: Fd, user: u32, seed: u64) {
        self.files.adopt(root, user, seed);
    }
    /// Before startup or keeping any credential, adopt a checked private directory and select its small store.
    /// `name` is a private leaf chosen by the caller, not an input path. No credential file is read or written.
    pub fn adopt_store(&mut self, root: Fd, user: u32, seed: u64, name: Box<[u8]>) {
        assert!(
            !name.is_empty()
                && !name.contains(&b'/')
                && !name.contains(&0)
                && !matches!(&*name, b"." | b".." | b"token" | b"store"),
            "choose a distinct store leaf"
        );
        self.files.adopt_store(root, user, seed, name);
    }
    /// Read records once after storage startup. Store-only startup returns no credential.
    pub fn loaded(&mut self) -> Option<(Option<Secret>, Vec<client::Record>)> {
        let records = self.files.loaded()?;
        Some((self.files.token(), records))
    }
    pub fn events(&mut self) -> &mut Queue<client::Event> {
        &mut self.events
    }
    /// Keep a credential in the private file; `kept` reports its durability (false in store-only mode).
    pub fn keep(&mut self, credential: Option<Secret>) {
        self.files.credential(credential);
    }
    pub fn kept(&mut self) -> Option<bool> {
        self.files.credential_written.take()
    }
    /// # Errors
    /// Refuses a printed link whose address differs from the configured engine.
    pub fn sign_in(&mut self, printed: &[u8]) -> Result<Secret, Unlinked> {
        if !matches!(self.transport.engine, Engine::Plain(_)) {
            return Err(Unlinked::Address);
        }
        self.transport.connections.printed(printed)
    }
    /// Route one link output; call iterate after the whole step's outputs.
    pub fn down(&mut self, request: client::Request) {
        match request {
            client::Request::Save { records } => {
                self.files.batch();
                for record in records.into_boxed() {
                    self.files.edit(record.key, Some(record.bytes));
                }
            }
            client::Request::Erase { records } => {
                self.files.batch();
                for key in records.into_boxed() {
                    self.files.edit(key, None);
                }
            }
            request @ (client::Request::Exchange { .. } | client::Request::OpenStream { .. }) => {
                assert!(self.held.len() < skein_lib::length::usize_of(self.max * 64), "step output bound");
                self.held.push_back(request);
            }
            request @ client::Request::CloseStream => {
                self.transport.down(self.env.now, request);
            }
            client::Request::Told { .. }
            | client::Request::AskedLink(_)
            | client::Request::Approval(_)
            | client::Request::Authorized(_)
            | client::Request::ServiceCredential { .. } => {}
        }
    }
    /// Inspect admission without progressing files, sockets or the request queue.
    #[must_use]
    pub fn pending(&self) -> crate::diagnostics::Pending {
        use crate::diagnostics::{Kind, Pending};
        let held = u32::try_from(self.held.len()).expect("bounded held requests");
        let mut held_kinds = skein_lib::List::with_capacity(held);
        for request in &self.held {
            let kind = match request {
                client::Request::Exchange { message, .. } => Kind::message(message),
                client::Request::OpenStream { .. } => Kind::Stream,
                client::Request::CloseStream
                | client::Request::Save { .. }
                | client::Request::Erase { .. }
                | client::Request::Told { .. }
                | client::Request::AskedLink(_)
                | client::Request::Approval(_)
                | client::Request::Authorized(_)
                | client::Request::ServiceCredential { .. } => unreachable!("only exchanges and streams held"),
            };
            held_kinds.push(kind).expect("one kind per held request");
        }
        let (active_kinds, queued_kinds) = self.transport.connections.kinds();
        Pending {
            held,
            held_kinds,
            active: active_kinds.len(),
            active_kinds,
            queued: queued_kinds.len(),
            queued_kinds,
            files_ready: self.files.ready(),
        }
    }
    fn held_ready(&self) -> bool {
        match self.held.front() {
            Some(client::Request::Exchange { .. }) => self.transport.connections.has_exchange_room(),
            Some(client::Request::OpenStream { .. }) => true,
            Some(_) => unreachable!("only exchanges and streams held"),
            None => false,
        }
    }
    fn release_held(&mut self, now: Time) {
        // A forgotten watch's HTTP call may still own a transport slot after
        // the link released its logical slot. Its completion wakes admission;
        // local pressure must keep the original demand, not report Lost.
        while self.held_ready() {
            let request = self.held.pop_front().expect("ready held request");
            self.transport.down(now, request);
        }
    }
    pub fn close(&mut self) {
        self.transport.close(self.env.now);
        self.closing = true;
        self.files.close();
    }
    fn request(&mut self, request: io::Request) {
        io::down(&mut self.io, &self.env, request, &mut self.raw);
    }
}
impl Transport {
    /// `sockets` is the capacity reserved for this transport on the caller's io.
    #[must_use]
    pub fn new(engine: Engine, limits: &Limits, sockets: u32, owner: u64, mapping: Mapping) -> Self {
        assert!(sockets > limits.exchanges, "io fits exchanges and the stream");
        assert_eq!(owner & u64::from(u32::MAX), 0, "owner tag leaves connection bits free");
        Self {
            connections: Connections::new(limits, &engine.host(), mapping),
            tls_limits: limits.tls,
            refused: None,
            incoming: Queue::uncapped(),
            engine,
            sockets: BTreeMap::new(),
            below: Queue::uncapped(),
            owner,
            closing: false,
            max: sockets,
        }
    }
    pub fn down(&mut self, now: Time, request: client::Request) {
        if !self.closing {
            self.connections.queue(now, request, &mut self.below);
        }
    }
    #[must_use]
    pub fn owns(&self, owner: Token) -> bool {
        owner.raw() & !u64::from(u32::MAX) == self.owner
    }
    fn conn(&self, owner: Token) -> Conn {
        assert!(self.owns(owner), "transport socket owner");
        Conn(u32::try_from(owner.raw() & u64::from(u32::MAX)).expect("connection name"))
    }
    pub fn close(&mut self, now: Time) {
        if !self.closing {
            self.connections.close_all(now, &mut self.below);
        }
        self.closing = true;
    }
    /// Feed only this transport's socket events, before `iterate`.
    pub fn event(&mut self, now: Time, event: io::Event) {
        self.incoming.push((now, event));
    }
    fn receive(&mut self, now: Time, wall: Wall, event: io::Event) {
        let env = Env { now, wall, limits: self.tls_limits };
        match event {
            io::Event::Connecting { owner, socket } => {
                let conn = self.conn(owner);
                self.sockets.get_mut(&conn).expect("connecting socket").entity = Some(socket);
            }
            io::Event::Connected { owner } => {
                let conn = self.conn(owner);
                self.sockets.get_mut(&conn).expect("connected socket").connected(&env);
                self.tls_events(conn, now);
            }
            io::Event::Stream { .. } | io::Event::Failed { .. } if self.closing => {}
            io::Event::Stream { owner, up } => {
                self.socket_up(self.conn(owner), &env, up);
            }
            io::Event::Failed { owner, .. } => {
                self.socket_up(self.conn(owner), &env, Up::Failed(Fault::Reset));
            }
            io::Event::Closed { owner } => {
                let conn = self.conn(owner);
                self.sockets.get_mut(&conn).expect("closed socket").closed = true;
            }
            io::Event::Listening { .. }
            | io::Event::Accepted { .. }
            | io::Event::Output { .. }
            | io::Event::Spawned { .. }
            | io::Event::Exited { .. }
            | io::Event::ChildUsage { .. }
            | io::Event::Usage { .. }
            | io::Event::Resized
            | io::Event::Window { .. }
            | io::Event::Shutdown { .. } => unreachable!("the client's io carries its sockets alone"),
        }
    }
    /// Call once per host iteration, after io events and before io's reclaim.
    pub fn iterate(
        &mut self,
        now: Time,
        wall: Wall,
        events: &mut Queue<client::Event>,
        requests: &mut Queue<io::Request>,
    ) {
        while let Some((at, event)) = self.incoming.pop() {
            self.receive(at, wall, event);
        }
        if self.closing {
            while self.below.pop().is_some() {}
            for socket in self.sockets.values_mut() {
                socket.below.clear();
                if let Some(entity) = socket.entity.take() {
                    requests.push(io::Request::Abort { entity });
                }
            }
        } else {
            // Closed sockets still occupy io's slab until the host reclaims it.
            let free = self.max - u32::try_from(self.sockets.len()).expect("socket bound");
            self.connections.take_with_room(now, free, events, &mut self.below);
            self.pump(&Env { now, wall, limits: self.tls_limits }, requests);
        }
        self.sockets
            .retain(|_, socket| (!socket.closed || socket.retry && !self.closing) && (!self.closing || socket.started));
        // Wait until the host has reclaimed the old socket before reconnecting.
        for socket in self.sockets.values_mut() {
            if socket.closed && socket.retry {
                socket.next(&self.engine, &self.tls_limits);
            }
        }
    }
    fn socket_up(&mut self, conn: Conn, env: &Env<tls::Limits>, up: Up) {
        let socket = self.sockets.get_mut(&conn).expect("socket event");
        socket.up(&self.engine, env, up);
        self.tls_events(conn, env.now);
    }
    fn tls_events(&mut self, conn: Conn, now: Time) {
        while let Some(event) = self.sockets.get_mut(&conn).expect("socket name").above.pop() {
            match event {
                tls::Event::Ready(_) => {
                    self.sockets.get_mut(&conn).expect("ready socket").readied();
                    self.refused = None;
                }
                tls::Event::Failed(error) => {
                    if !matches!(error, tls::Error::Stream(_)) {
                        self.refused = Some(error);
                    }
                    self.connections.receive(now, conn, Up::Failed(error.fault()), &mut self.below);
                }
                tls::Event::Stream(up) => self.connections.receive(now, conn, up, &mut self.below),
                tls::Event::Closed => {}
            }
        }
    }
    fn pump(&mut self, env: &Env<tls::Limits>, requests: &mut Queue<io::Request>) {
        while let Some((conn, down)) = self.below.pop() {
            if !self.sockets.contains_key(&conn) {
                if matches!(down, Down::Finish) {
                    continue;
                }
                assert!(self.sockets.len() < skein_lib::length::usize_of(self.max), "bounded sockets");
                self.sockets.insert(conn, Socket::new(&self.engine, &self.tls_limits));
            }
            self.sockets.get_mut(&conn).expect("socket exists").below.push_back(down);
        }
        let names: Vec<_> = self.sockets.keys().copied().collect();
        for conn in names {
            let socket = self.sockets.get_mut(&conn).expect("socket name");
            if !socket.started {
                socket.started = true;
                requests.push(io::Request::Connect {
                    owner: Token::new(self.owner | u64::from(conn.0)),
                    addr: self.engine.address(socket.attempt).expect("engine address"),
                });
            }

            self.sockets.get_mut(&conn).expect("socket name").pump(env, requests);
            self.tls_events(conn, env.now);
        }
    }
}
impl Shell {
    pub fn iterate(&mut self, now: Time, wall: Wall) {
        self.env.now = now;
        self.env.wall = wall;
        while self.io.is_ready() && self.raw.room() >= io::MAX_OUT_RESUME.submissions {
            io::resume(&mut self.io, &self.env, &mut self.told, &mut self.raw);
        }
        while !self.io.is_ready() && self.raw.room() >= io::MAX_OUT_UP.submissions {
            let Some(complete) = self.complete.pop() else { break };
            if Files::owns(complete.op) {
                self.files.complete(complete);
            } else {
                io::up(&mut self.io, &self.env, complete, &mut self.told, &mut self.raw);
            }
        }
        while self.io.is_due(now) && self.raw.room() >= io::MAX_OUT_FIRE.submissions {
            io::fire(&mut self.io, &self.env, &mut self.told, &mut self.raw);
        }
        while let Some(event) = self.told.pop() {
            self.transport.event(now, event);
        }
        self.files.progress(now);
        if let Some((ok, batches)) = self.files.written.take() {
            for _ in 0..batches {
                self.events.push(if ok { client::Event::Stored } else { client::Event::NotStored });
            }
            if !ok {
                while let Some(request) = self.held.pop_front() {
                    if let client::Request::Exchange { exchange, .. } = request {
                        self.events.push(client::Event::Lost { exchange });
                    } else {
                        assert!(
                            matches!(request, client::Request::OpenStream { .. }),
                            "only exchanges and streams held"
                        );
                        self.events.push(client::Event::StreamGone);
                    }
                }
            }
        }
        if self.files.ready() && !self.closing {
            self.release_held(now);
        }
        self.transport.iterate(now, wall, &mut self.events, &mut self.requests);
        if self.closing {
            self.held.clear();
        }
        while self.io.takes() && self.raw.room() >= io::MAX_OUT_DOWN.submissions {
            let Some(request) = self.requests.pop() else { break };
            self.request(request);
        }
        self.files.publish(&mut self.submit);
        while self.submit.room() > 0 {
            let Some(submit) = self.raw.pop() else { break };
            self.submit.push(submit);
        }
        self.io.reclaim();
    }
    pub fn completions(&mut self) -> &mut Queue<Complete> {
        &mut self.complete
    }
    pub fn submissions(&mut self) -> &mut Queue<Submit> {
        &mut self.submit
    }
    #[must_use]
    pub fn work_pending(&self, now: Time) -> bool {
        self.io.is_ready()
            || self.io.is_due(now)
            || !self.complete.is_empty()
            || !self.raw.is_empty()
            || self.files.pending()
            || (!self.closing && self.files.ready() && self.held_ready())
            || !self.requests.is_empty()
            || self.transport.work_pending(now)
    }
    #[must_use]
    pub fn next_deadline(&self) -> Option<Time> {
        [self.io.next_deadline(), self.files.deadline(), self.transport.next_deadline()].into_iter().flatten().min()
    }
    #[must_use]
    pub fn next_policy_deadline(&self) -> Option<Time> {
        None
    }
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.closing
            && self.io.is_empty()
            && self.files.is_empty()
            && self.transport.is_empty()
            && self.requests.is_empty()
            && self.complete.is_empty()
            && self.submit.is_empty()
            && self.raw.is_empty()
    }
    #[must_use]
    pub fn operations(&self) -> u32 {
        io::operations(&self.env.limits).expect("io operations") + 2
    }
}
impl Transport {
    #[must_use]
    pub fn work_pending(&self, now: Time) -> bool {
        if self.closing {
            !self.incoming.is_empty() || self.sockets.values().any(|s| s.entity.is_some())
        } else {
            !self.incoming.is_empty()
                || (self.sockets.len() < skein_lib::length::usize_of(self.max) && self.connections.waiting())
                || !self.below.is_empty()
                || self.sockets.values().any(|s| !s.started || s.pending())
                || self.next_deadline().is_some_and(|until| now >= until)
        }
    }
    #[must_use]
    pub fn next_deadline(&self) -> Option<Time> {
        self.connections.next_deadline()
    }
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.sockets.is_empty() && self.below.is_empty() && self.incoming.is_empty() && !self.connections.waiting()
    }
}

#[cfg(test)]
mod tests;
