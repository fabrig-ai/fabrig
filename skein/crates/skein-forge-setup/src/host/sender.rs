//! The plans' transport (skein/docs/design/forge/setup/README.md, 4.3): each send on a connection of its own,
//! waiting for a forge that is down as `forgejo.md`, 1.4 says, a refusal's words read once.
use super::{
    Forge, Kind, Limits, Settings, configured,
    connection::{self, Connection, Refused},
    limits,
    run::forgejo_pair,
    runs::Outgoing,
};
use crate::reconcile::Reply;
use alloc::boxed::Box;
use skein_lib::{Duration, Env, List, Map, Queue, Time, Token, earliest};

/// What the owner asks of the transport.
#[derive(Clone, Debug)]
pub enum Order {
    Add(Forge),
    Remove { forge: u16 },
    Send { run: Token, forge: u16, send: Outgoing },
    Cancel { run: Token },
    Close,
}
/// What the transport says back.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Heard {
    /// A forge's words for a refused send, before its reply (4.3).
    Said { run: Token, words: Box<[u8]> },
    /// The send's final reply; `None` when it could not be made at all.
    Replied { run: Token, reply: Option<Reply> },
    /// Every socket has settled after `Close`.
    Closed,
}
#[derive(Debug)]
struct Sending {
    forge: u16,
    send: Outgoing,
    connection: Option<Token>,
    again: bool,
    retry_at: Option<Time>,
    backoff: Duration,
    backoff_max: Duration,
}
/// The transport of a service's setup plans: at most `runs` connections at once.
pub struct Sender {
    settings: Settings,
    sends: Map<Token, Sending>,
    connections: Map<Token, Connection>,
    closing_tokens: List<Token>,
    next_token: u64,
    wake: Option<Time>,
    closing: bool,
    ended: bool,
}
impl Sender {
    pub(super) fn checked(limits: &Limits, settings: Settings) -> Self {
        Self {
            settings,
            sends: Map::with_capacity(limits.runs),
            connections: Map::with_capacity(limits.runs),
            closing_tokens: List::with_capacity(limits.runs),
            next_token: 1,
            wake: None,
            closing: false,
            ended: false,
        }
    }
    pub fn down(&mut self, env: &Env<Limits>, order: Order, up: &mut Queue<Heard>, io: &mut Queue<skein_io::Request>) {
        if !self.closing {
            match order {
                Order::Add(forge) => {
                    if self.settings.forges.room() > 0
                        && configured(&self.settings, forge.number()).is_none()
                        && limits::check_forge(&env.limits, &forge, &self.settings.user_agent).is_ok()
                    {
                        self.settings.forges.push(forge).expect("forge room checked");
                    }
                }
                Order::Remove { forge } => self.remove(forge),
                Order::Send { run, forge, send } => {
                    let Some(held) = configured(&self.settings, forge) else {
                        up.push(Heard::Replied { run, reply: None });
                        return;
                    };
                    let times = held.times();
                    let sending = Sending {
                        forge,
                        send,
                        connection: None,
                        again: false,
                        retry_at: None,
                        backoff: times.backoff,
                        backoff_max: times.backoff_max,
                    };
                    let previous = self.sends.insert(run, sending).expect("one send per admitted run");
                    assert!(previous.is_none(), "one send per run at once");
                }
                Order::Cancel { run } => {
                    if let Some(sending) = self.sends.remove(&run)
                        && let Some(token) = sending.connection
                        && let Some(c) = self.connections.get_mut(&token)
                    {
                        c.abort();
                    }
                }
                Order::Close => self.close(),
            }
        }
        self.drive(env, up, io);
    }
    pub fn up(
        &mut self,
        env: &Env<Limits>,
        event: skein_io::Event,
        up: &mut Queue<Heard>,
        io: &mut Queue<skein_io::Request>,
    ) {
        match event {
            skein_io::Event::Connecting { owner, socket } => {
                if let Some(c) = self.connections.get_mut(&owner) {
                    c.link.connecting(socket, io);
                }
            }
            skein_io::Event::Connected { owner } => {
                if let Some(c) = self.connections.get_mut(&owner) {
                    c.connect(env);
                }
            }
            skein_io::Event::Stream { owner, up } => {
                if let Some(c) = self.connections.get_mut(&owner) {
                    c.stream(env, up);
                }
            }
            skein_io::Event::Failed { owner, .. } => {
                if let Some(c) = self.connections.get_mut(&owner) {
                    c.fail();
                }
            }
            skein_io::Event::Closed { owner } => {
                if let Some(c) = self.connections.get_mut(&owner) {
                    c.closed = true;
                    c.link.closed();
                }
            }
            skein_io::Event::Listening { .. }
            | skein_io::Event::Accepted { .. }
            | skein_io::Event::Output { .. }
            | skein_io::Event::Spawned { .. }
            | skein_io::Event::Exited { .. }
            | skein_io::Event::ChildUsage { .. }
            | skein_io::Event::Usage { .. }
            | skein_io::Event::Resized
            | skein_io::Event::Window { .. }
            | skein_io::Event::Shutdown { .. } => (),
        }
        self.drive(env, up, io);
    }
    pub fn fire(&mut self, env: &Env<Limits>, up: &mut Queue<Heard>, io: &mut Queue<skein_io::Request>) {
        self.drive(env, up, io);
    }
    #[must_use]
    pub fn next_deadline(&self) -> Option<Time> {
        let mut next = self.wake;
        for (_, sending) in &self.sends {
            next = earliest(next, sending.retry_at);
        }
        for (_, c) in &self.connections {
            next = earliest(next, c.link.next_deadline());
        }
        next
    }
    /// Aborts the forge's connections, settling ones among them, and forgets its sends (4.3).
    fn remove(&mut self, forge: u16) {
        self.closing_tokens.clear();
        for (token, sending) in &self.sends {
            if sending.forge == forge {
                self.closing_tokens.push(*token).expect("bounded sends");
            }
        }
        for token in &self.closing_tokens {
            let _forgotten = self.sends.remove(token);
        }
        self.closing_tokens.clear();
        for (token, connection) in &self.connections {
            if connection.forge == forge {
                self.closing_tokens.push(*token).expect("bounded connections");
            }
        }
        for token in &self.closing_tokens {
            self.connections.get_mut(token).expect("owned connection").abort();
        }
        self.closing_tokens.clear();
        let capacity = self.settings.forges.capacity();
        let forges = core::mem::replace(&mut self.settings.forges, List::with_capacity(capacity));
        for held in forges.into_boxed() {
            if held.number() != forge {
                self.settings.forges.push(held).expect("removal stays within forge capacity");
            }
        }
    }
    fn close(&mut self) {
        self.closing = true;
        self.sends = Map::with_capacity(self.sends.capacity());
        self.closing_tokens.clear();
        for (token, _) in &self.connections {
            self.closing_tokens.push(*token).expect("bounded connections");
        }
        for token in &self.closing_tokens {
            self.connections.get_mut(token).expect("owned connection").abort();
        }
    }
    fn drive(&mut self, env: &Env<Limits>, up: &mut Queue<Heard>, io: &mut Queue<skein_io::Request>) {
        self.wake = None;
        for _ in 0_u32..256 {
            let mut connection = None;
            for (token, c) in &self.connections {
                if c.ready() || c.result.is_some() || c.closed || c.link.due(env.now) {
                    connection = Some(*token);
                    break;
                }
            }
            if let Some(token) = connection {
                self.drive_connection(token, env, up, io);
                continue;
            }
            let mut next = None;
            if self.connections.len() < self.connections.capacity() {
                for (token, sending) in &self.sends {
                    if can_send(sending, env.now) {
                        next = Some(*token);
                        break;
                    }
                }
            }
            if let Some(token) = next {
                self.open(token, env, up, io);
                continue;
            }
            if self.closing && self.connections.is_empty() && !self.ended {
                self.ended = true;
                up.push(Heard::Closed);
            }
            return;
        }
        self.wake = Some(env.now);
    }
    fn drive_connection(
        &mut self,
        token: Token,
        env: &Env<Limits>,
        up: &mut Queue<Heard>,
        io: &mut Queue<skein_io::Request>,
    ) {
        let c = self.connections.get_mut(&token).expect("owned connection");
        c.link.fire(env.now, io);
        c.pump(env, io);
        let run = c.run;
        if let Some(reply) = c.result.take()
            && let Some(sending) = self.sends.get_mut(&run)
            && sending.connection == Some(token)
        {
            if let Some(words) = c.words.take() {
                up.push(Heard::Said { run, words });
            }
            if sending.send.retry && waits(&reply) {
                sending.again = true;
            } else {
                let _sent = self.sends.remove(&run);
                up.push(Heard::Replied { run, reply: Some(reply) });
            }
        }
        let c = self.connections.get(&token).expect("owned connection");
        if c.closed && !c.ready() {
            let _settled = self.connections.remove(&token);
            if let Some(sending) = self.sends.get_mut(&run)
                && sending.connection == Some(token)
            {
                sending.connection = None;
                if sending.again {
                    sending.again = false;
                    sending.retry_at = Some(env.now.saturating_add(sending.backoff));
                    sending.backoff = sending.backoff.saturating_mul(2).min(sending.backoff_max);
                }
            }
        }
    }
    fn open(&mut self, run: Token, env: &Env<Limits>, up: &mut Queue<Heard>, io: &mut Queue<skein_io::Request>) {
        let sending = self.sends.get(&run).expect("waiting send");
        let forge = configured(&self.settings, sending.forge).expect("a held forge's send");
        let connection = match open(run, forge, &self.settings.user_agent, &sending.send, env) {
            Ok(connection) => connection,
            Err(refused) => {
                let _refused = self.sends.remove(&run);
                let reply = match refused {
                    Refused::Unexpected => None,
                    Refused::Unsigned => Some(Reply::Unsigned),
                };
                up.push(Heard::Replied { run, reply });
                return;
            }
        };
        let owner = Token::new(self.next_token);
        self.next_token = self.next_token.checked_add(1).expect("connection tokens never repeat");
        let address = forge.address;
        let sending = self.sends.get_mut(&run).expect("waiting send");
        sending.connection = Some(owner);
        sending.retry_at = None;
        let previous = self.connections.insert(owner, connection).expect("connection room checked");
        assert!(previous.is_none(), "fresh owner token");
        io.push(skein_io::Request::Connect { owner, addr: address });
    }
}
fn can_send(sending: &Sending, now: Time) -> bool {
    sending.connection.is_none()
        && !sending.again
        && match sending.retry_at {
            Some(at) => at <= now,
            None => true,
        }
}
/// A forge down or answering 5xx before a run's first answer is waited for (`forgejo.md`, 1.4).
fn waits(reply: &Reply) -> bool {
    match reply {
        Reply::Down => true,
        Reply::Status(status) => (500..600).contains(status),
        Reply::Document(_)
        | Reply::Rows(_)
        | Reply::Empty
        | Reply::GitHubDocument(_)
        | Reply::GitHubRows(_)
        | Reply::GitHubWelcome(_)
        | Reply::Unsigned => false,
    }
}
pub(super) fn open(
    run: Token,
    forge: &Forge,
    agent: &[u8],
    send: &Outgoing,
    env: &Env<Limits>,
) -> Result<Connection, Refused> {
    // A call's rows stay within the configured page capacity (6.5).
    match (connection::row_bound(&send.call), limits::largest_page(&env.limits, &forge.kind)) {
        (Some(rows), Some(capacity)) if rows <= capacity => {}
        _ => return Err(Refused::Unexpected),
    }
    match &forge.kind {
        Kind::Forgejo(_) => {
            let (request, credential) =
                forgejo_pair(send.call.clone(), send.auth.clone()).or(Err(Refused::Unexpected))?;
            Connection::new(run, forge, agent, &request.into(), &credential, &env.limits).ok_or(Refused::Unexpected)
        }
        Kind::GitHub(_) => match &send.call {
            crate::call::Call::GitHub(_) => {
                let mut connection =
                    Connection::github(run, forge, agent, &send.call, &send.auth, env.wall, &env.limits)?;
                if send.welcome {
                    connection.welcome();
                }
                Ok(connection)
            }
            crate::call::Call::Forgejo(_) => Err(Refused::Unexpected),
        },
    }
}
impl core::fmt::Debug for Sender {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Sender")
            .field("sends", &self.sends.len())
            .field("connections", &self.connections.len())
            .field("closing", &self.closing)
            .finish_non_exhaustive()
    }
}
