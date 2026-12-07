//! The run's MCP listener (protocol/programs-claude-code.md, sections 1.3 and 1.4, and protocol/programs.md, section 9).
//! Keeps one secret, two authentication slots and ordered output lines;
//! skein-mcp keeps the negotiation and calls in flight. Knows no tool policy.
//! `from_io`/`fire` tell calls and cancels through
//! `above`, and `answer`/`verdict` return the owner's decisions. Drain
//! `above` after each entry point and reserve eight downward records before calling one.

use crate::backend::Below;
use alloc::boxed::Box;
use core::net::{Ipv4Addr, SocketAddr};
use skein_io::{self as io, Addr};
use skein_lib::{Duration, List, Queue, Secret, Time, Token, sha256, stream, usize_of};
use skein_mcp::{About, Bounds, Line, Out};

pub(crate) mod json;
#[cfg(test)]
mod tests;

/// MCP configuration name and tool prefix (protocol/programs-claude-code.md, section 1.3).
pub const SERVER: &[u8] = b"smith";

/// Reserved permission tool (protocol/programs-claude-code.md, sections 1.3 and 1.4).
pub const PROMPT_TOOL: &[u8] = b"permission_prompt";

/// Acceptance line telling the relay it was accepted (protocol/programs.md, section 9).
pub const ACK: &[u8] = b"smith-mcp ok\n";

/// Agent binary's relay mode (protocol/programs.md, section 9).
pub const RELAY_FLAG: &str = "--mcp-relay";

/// Private configuration environment entry (protocol/programs.md, section 9).
pub const SECRET_ENV: &str = "SMITH_MCP_SECRET";

/// Lowercase hexadecimal bytes for 256 bits of entropy (smith/docs/design/protocol/programs.md, section 9).
pub const SECRET_BYTES: usize = 64;

/// An owner's tool exposed to Claude Code (protocol/programs-claude-code.md, section 1.3).
#[derive(Debug)]
pub struct Tool {
    pub name: Box<[u8]>,
    pub description: Box<[u8]>,
    /// One complete JSON Schema object; MCP adds an absent object type.
    pub input_schema: Box<[u8]>,
}

/// Startup bounds supplied by the backend (protocol/programs.md, section 9).
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub message_bytes: u32,
    pub answer_bytes: u32,
    /// Maximum encoded bytes in each delegated tool's input schema.
    pub schema_bytes: u32,
    pub calls: u16,
    /// A span in monotonic nanoseconds, measured from acceptance.
    pub unauthenticated: Time,
}

/// One unanswered call, sent by the server to its owner (smith/docs/design/protocol/programs-claude-code.md, 1.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CallId(skein_mcp::CallId);

/// The server's events to its backend (protocol/programs-claude-code.md, section 1.3, and protocol/programs.md, section 9).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Up {
    /// The loopback listener is ready at its resolved port.
    Listening { port: u16 },
    /// The run's one client supplied its secret.
    Connected,
    /// A declared tool waits for `answer` from the backend.
    Call { call: CallId, tool: Box<[u8]>, input: Box<[u8]> },
    /// A built-in tool waits for `verdict` from the backend.
    Prompt { call: CallId, tool_name: Box<[u8]>, input: Box<[u8]>, tool_use_id: Option<Box<[u8]>> },
    /// The program gave up a call in flight (`notifications/cancelled`):
    /// its slot is already free and nothing is sent for it again.
    Cancel { call: CallId },
    /// Every listener and connection has settled.
    Ended(Ended),
}

/// The settled server's outcome (protocol/programs.md, section 9).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ended {
    /// The peer or owner closed the server.
    Closed,
    /// The loopback listener could not start or continue.
    ListenFailed,
    /// The authenticated stream broke or exceeded its framing bound.
    Failed,
}

/// A backend's tool answer (protocol/programs-claude-code.md, section 1.3).
#[derive(Debug)]
pub enum Answer {
    /// Successful tool text sent to the model.
    Text(Box<[u8]>),
    /// Failed tool text sent to the model.
    Error(Box<[u8]>),
}

/// A backend's built-in permission decision (protocol/programs-claude-code.md, section 1.4).
#[derive(Debug)]
pub enum Verdict {
    /// Allow the supplied JSON input.
    Allow { updated_input: Box<[u8]> },
    /// Deny with a message for the model.
    Deny { message: Box<[u8]> },
}

/// Startup refusal returned to the backend before any listener (smith/docs/design/protocol/programs-claude-code.md, 1.3).
#[derive(Debug)]
pub enum Refused {
    /// The inventory cannot be rendered within the configured bounds.
    TooLarge,
    /// The named tool cannot be served as an MCP object schema.
    Schema { tool: Box<[u8]> },
    /// The named tool has an empty, overlong or duplicate name.
    Name { tool: Box<[u8]> },
}

#[derive(Debug)]
struct Pending {
    owner: Token,
    socket: Option<Token>,
    deadline: Option<Time>,
}

struct Sending {
    bytes: Box<[u8]>,
    sent: usize,
}

/// Sans-io run server driven by its backend (protocol/programs-claude-code.md, 1.3, 1.4, protocol/programs.md, 9).
#[expect(
    clippy::struct_excessive_bools,
    reason = "listener, authentication, read, output and terminal states advance independently"
)]
pub struct Server {
    first: Token,
    listener: Option<Token>,
    listening: bool,
    pending: [Pending; 2],
    connected: Option<Token>,
    acknowledging: bool,
    secret: Secret,
    layer: skein_mcp::Server,
    layer_out: Queue<Out>,
    tool_list: Box<[u8]>,
    limits: Limits,
    output: Queue<Box<[u8]>>,
    sending: Option<Sending>,
    demanding: bool,
    writing: bool,
    write_sequence: u64,
    ending: Option<Ended>,
    told_end: bool,
}

impl core::fmt::Debug for Server {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter
            .debug_struct("Server")
            .field("first", &self.first)
            .field("secret_length", &self.secret.len())
            .field("connected", &self.connected)
            .field("ending", &self.ending)
            .finish_non_exhaustive()
    }
}

/// Hexadecimal text used only for authentication and the private MCP file (9).
#[must_use]
pub fn secret_text(entropy: &[u8; 32]) -> [u8; SECRET_BYTES] {
    let mut text = [0; SECRET_BYTES];
    for ([high, low], byte) in text.as_chunks_mut::<2>().0.iter_mut().zip(entropy) {
        *high = skein_lib::bytes::hex_digit(byte >> 4_u8);
        *low = skein_lib::bytes::hex_digit(*byte);
    }
    text
}

impl Server {
    /// The tool inventory in the spelling recorded as `Given::Tools`.
    #[must_use]
    pub fn tool_list(&self) -> &[u8] {
        &self.tool_list
    }

    /// Listen on IPv4 loopback; tool-list refusal has no I/O effects (smith/docs/design/protocol/programs.md, 9).
    pub fn new(
        first: Token,
        port: u16,
        entropy: &[u8; 32],
        tools: Box<[Tool]>,
        limits: Limits,
        below: &mut Queue<Below>,
    ) -> Result<Self, Refused> {
        assert!(limits.calls > 0 && limits.message_bytes > 0, "positive MCP admission bounds");
        if limits.answer_bytes == 0 {
            return Err(Refused::TooLarge);
        }
        let calls = u32::from(limits.calls);
        let bounds = Bounds {
            line_bytes: limits.message_bytes,
            answer_bytes: limits.answer_bytes,
            calls,
            batch: calls,
            id_bytes: 64,
            depth: 64,
            name_bytes: 128,
        };
        #[expect(
            clippy::disallowed_macros,
            reason = "MCP serverInfo reports the package version required by the protocol"
        )]
        let version = Box::from(env!("CARGO_PKG_VERSION").as_bytes());
        let about = About { name: Box::from(SERVER), version, instructions: None, ttl_ms: 300_000 };
        let tools = json::tools(tools, limits.schema_bytes.min(limits.answer_bytes))?;
        let tool_list = json::tool_list(&tools, limits.answer_bytes);
        let layer = match skein_mcp::Server::new(about, tools, bounds) {
            Ok(layer) => layer,
            Err(skein_mcp::Refused::TooLarge) => return Err(Refused::TooLarge),
            Err(skein_mcp::Refused::Name { tool }) => return Err(Refused::Name { tool }),
            Err(skein_mcp::Refused::Schema { tool }) => return Err(Refused::Schema { tool }),
        };
        let tool_list = tool_list?;
        let second = Token::new(first.raw().checked_add(1).expect("MCP token range"));
        let third = Token::new(first.raw().checked_add(2).expect("MCP token range"));
        let output_slots = calls.checked_mul(2).expect("u16 calls").checked_add(1).expect("output sentinel");
        below.push(Below::Io(io::Request::Listen {
            owner: first,
            addr: Addr::Ip(SocketAddr::from((Ipv4Addr::LOCALHOST, port))),
        }));
        Ok(Self {
            first,
            listener: None,
            listening: true,
            pending: [
                Pending { owner: second, socket: None, deadline: None },
                Pending { owner: third, socket: None, deadline: None },
            ],
            connected: None,
            acknowledging: false,
            secret: Secret::new(Box::from(secret_text(entropy).as_slice())),
            layer,
            layer_out: Queue::with_capacity(output_slots),
            tool_list,
            limits,
            output: Queue::with_capacity(output_slots),
            sending: None,
            demanding: false,
            writing: false,
            write_sequence: 0,
            ending: None,
            told_end: false,
        })
    }

    /// Whether an owner belongs to this listener or its two connection slots (9).
    #[must_use]
    pub fn owns(&self, owner: Token) -> bool {
        owner == self.first
            || self.pending.first().expect("pending slot").owner == owner
            || self.pending.last().expect("pending slot").owner == owner
    }

    /// Secret bytes for the private MCP configuration file alone (smith/docs/design/protocol/programs.md, 9).
    #[must_use]
    pub fn secret(&self) -> &[u8] {
        self.secret.expose()
    }

    /// Consume a listener or stream event, with the caller's monotonic time (9).
    pub fn from_io(&mut self, now: Time, event: io::Event, above: &mut Queue<Up>, below: &mut Queue<Below>) {
        match event {
            io::Event::Listening { listener, addr, .. } => {
                self.listener = Some(listener);
                if self.ending.is_some() {
                    below.push(Below::Io(io::Request::Close { entity: listener }));
                } else {
                    above.push(Up::Listening { port: addr.socket().expect("IP loopback listener").port() });
                }
            }
            io::Event::Accepted { socket, .. } => self.accept(now, socket, below),
            io::Event::Stream { owner, up } => {
                if self.ending.is_none() {
                    if self.connected == Some(owner) {
                        self.message_event(up, above, below);
                    } else {
                        self.authenticate(owner, up, below);
                    }
                }
            }
            io::Event::Failed { owner, .. } => {
                if owner == self.first {
                    self.stop(Ended::ListenFailed, false, below);
                } else if self.connected == Some(owner) {
                    self.stop(Ended::Failed, true, below);
                } else {
                    self.abort_pending(owner, below);
                }
            }
            io::Event::Closed { owner } => {
                if owner == self.first {
                    self.listening = false;
                    self.listener = None;
                } else {
                    for pending in &mut self.pending {
                        if pending.owner == owner {
                            pending.socket = None;
                            pending.deadline = None;
                        }
                    }
                }
            }
            io::Event::Output { up: stream::OutputUp::Settled { right, outcome }, .. } => {
                self.writing = false;
                if self.ending.is_none() {
                    match outcome {
                        stream::OutputOutcome::Granted => {
                            let bytes = self.take_part();
                            below.push(Below::Io(io::Request::Output {
                                stream: self.socket(),
                                down: stream::OutputDown::Send { right, bytes },
                            }));
                            if self.acknowledging {
                                self.acknowledging = false;
                                above.push(Up::Connected);
                            }
                        }
                        stream::OutputOutcome::Cancelled | stream::OutputOutcome::Failed(_) => {
                            self.stop(Ended::Failed, true, below);
                        }
                    }
                }
            }
            io::Event::Connecting { .. }
            | io::Event::Connected { .. }
            | io::Event::Spawned { .. }
            | io::Event::Exited { .. }
            | io::Event::Resized
            | io::Event::Window { .. }
            | io::Event::Shutdown { .. }
            | io::Event::ChildUsage { .. }
            | io::Event::Usage { .. } => unreachable!("only server-owned events route here"),
        }
        self.progress(below);
        self.settle(above);
    }

    fn accept(&mut self, now: Time, socket: Token, below: &mut Queue<Below>) {
        if self.ending.is_none() && self.connected.is_none() {
            for pending in &mut self.pending {
                if pending.socket.is_none() {
                    pending.socket = Some(socket);
                    pending.deadline =
                        Some(now.saturating_add(Duration::from_nanos(self.limits.unauthenticated.as_nanos())));
                    below.push(Below::Io(io::Request::Bind { socket, owner: pending.owner }));
                    below.push(Below::Io(io::Request::Stream {
                        stream: socket,
                        down: stream::Down::Demand {
                            read: stream::Read::Line {
                                max: u32::try_from(SECRET_BYTES)
                                    .expect("secret length")
                                    .checked_add(1)
                                    .expect("secret newline"),
                            },
                            room: 0,
                        },
                    }));
                    return;
                }
            }
        }
        below.push(Below::Io(io::Request::Reject { socket }));
    }

    fn abort_pending(&mut self, owner: Token, below: &mut Queue<Below>) {
        for pending in &mut self.pending {
            if pending.owner == owner {
                pending.deadline = None;
                if let Some(socket) = pending.socket {
                    below.push(Below::Io(io::Request::Abort { entity: socket }));
                }
            }
        }
    }

    fn authenticate(&mut self, owner: Token, up: stream::Up, below: &mut Queue<Below>) {
        let valid = match up {
            stream::Up::Bytes(bytes) => {
                bytes.len() == SECRET_BYTES.checked_add(1).expect("secret newline")
                    && bytes.last() == Some(&b'\n')
                    && sha256::equal(bytes.get(..SECRET_BYTES).expect("64 authentication bytes"), self.secret.expose())
            }
            stream::Up::End | stream::Up::Failed(_) => false,
            stream::Up::Room => unreachable!("authentication asks for no output room"),
        };
        let mut active = false;
        for pending in &self.pending {
            if pending.owner == owner && pending.deadline.is_some() {
                active = true;
            }
        }
        if !valid || !active {
            self.abort_pending(owner, below);
            return;
        }
        self.connected = Some(owner);
        for pending in &mut self.pending {
            pending.deadline = None;
            if pending.owner != owner
                && let Some(socket) = pending.socket
            {
                below.push(Below::Io(io::Request::Abort { entity: socket }));
            }
        }
        if let Some(listener) = self.listener {
            below.push(Below::Io(io::Request::Close { entity: listener }));
        }
        self.acknowledging = true;
        self.output.push(Box::from(ACK));
    }

    fn message_event(&mut self, up: stream::Up, above: &mut Queue<Up>, below: &mut Queue<Below>) {
        match up {
            stream::Up::Bytes(bytes) => {
                self.demanding = false;
                match bytes.last() {
                    Some(b'\n' | b'\r') => {
                        let line = bytes.get(..bytes.len().checked_sub(1).expect("line end")).expect("line prefix");
                        if !line.is_empty() {
                            self.line(Box::from(line), above);
                        }
                    }
                    Some(_) | None => self.stop(Ended::Failed, true, below),
                }
            }
            stream::Up::Room => unreachable!("server output uses independent grants"),
            stream::Up::End => self.stop(Ended::Closed, false, below),
            stream::Up::Failed(_) => self.stop(Ended::Failed, true, below),
        }
    }

    fn socket(&self) -> Token {
        let owner = self.connected.expect("authenticated connection");
        for pending in &self.pending {
            if pending.owner == owner {
                return pending.socket.expect("connection is open");
            }
        }
        unreachable!("authenticated pending slot")
    }

    fn line(&mut self, line: Box<[u8]>, above: &mut Queue<Up>) {
        self.layer.line(Line::Message(line), &mut self.layer_out);
        let mut rejected = List::with_capacity(u32::from(self.limits.calls));
        for _ in 0..self.layer_out.len() {
            match self.layer_out.pop().expect("one of the line's outputs") {
                Out::Write(bytes) => self.output.push(bytes),
                Out::Call { call, tool, arguments } => {
                    if tool.as_ref() == PROMPT_TOOL {
                        match json::prompt(CallId(call), &arguments, self.limits.message_bytes) {
                            Some(prompt) => above.push(prompt),
                            None => {
                                self.layer.answer(
                                    call,
                                    tool_answer(Answer::Error(Box::from(
                                        b"smith: invalid permission prompt parameters".as_slice(),
                                    ))),
                                    &mut self.layer_out,
                                );
                                // A cancel later in this batch may name the rejected prompt.
                                rejected.push(call).expect("at most one rejection per call");
                            }
                        }
                    } else {
                        above.push(Up::Call { call: CallId(call), tool, input: arguments });
                    }
                }
                Out::Cancel { call } => {
                    self.layer.answer(call, cancelled(), &mut self.layer_out);
                    if !rejected.as_slice().contains(&call) {
                        above.push(Up::Cancel { call: CallId(call) });
                    }
                }
            }
        }
        self.take_writes();
    }

    fn take_writes(&mut self) {
        for _ in 0..self.layer_out.len() {
            match self.layer_out.pop().expect("one of the answer's outputs") {
                Out::Write(bytes) => self.output.push(bytes),
                Out::Call { .. } | Out::Cancel { .. } => unreachable!("an answer can only produce a write"),
            }
        }
    }

    // A batch is one line, possibly larger than the I/O grant for one answer.
    fn take_part(&mut self) -> Box<[u8]> {
        let sending = self.sending.as_mut().expect("requested output line");
        let limit = usize_of(self.limits.answer_bytes);
        if sending.sent == 0 && sending.bytes.len() <= limit {
            return self.sending.take().expect("requested output line").bytes;
        }
        let remaining = sending.bytes.len().checked_sub(sending.sent).expect("sent part is within the line");
        let end = sending.sent.checked_add(remaining.min(limit)).expect("part ends within the line");
        let part = Box::from(sending.bytes.get(sending.sent..end).expect("part within the line"));
        sending.sent = end;
        if end == sending.bytes.len() {
            self.sending = None;
        }
        part
    }

    fn progress(&mut self, below: &mut Queue<Below>) {
        if self.ending.is_some() || self.connected.is_none() {
            return;
        }
        if !self.writing {
            if self.sending.is_none()
                && let Some(bytes) = self.output.pop()
            {
                self.sending = Some(Sending { bytes, sent: 0 });
            }
            if let Some(sending) = &self.sending {
                let remaining = sending.bytes.len().checked_sub(sending.sent).expect("sent part is within the line");
                let bytes = remaining.min(usize_of(self.limits.answer_bytes));
                self.write_sequence = self.write_sequence.checked_add(1).expect("output rights fit process lifetime");
                self.writing = true;
                below.push(Below::Io(io::Request::Output {
                    stream: self.socket(),
                    down: stream::OutputDown::Room {
                        right: Token::new(self.write_sequence),
                        bytes: u32::try_from(bytes).expect("bounded part"),
                    },
                }));
            }
        }
        // Beyond the read watermark, room remains for one answer per call
        // and for the line already demanded, even if it is refused at once.
        let output_count = self.output.len().checked_add(u32::from(self.sending.is_some())).expect("output count");
        if !self.acknowledging && !self.demanding && output_count <= u32::from(self.limits.calls) {
            self.demanding = true;
            below.push(Below::Io(io::Request::Stream {
                stream: self.socket(),
                down: stream::Down::Demand { read: stream::Read::Line { max: self.limits.message_bytes }, room: 0 },
            }));
        }
    }

    /// Return text for a live call; duplicate and late answers are ignored (5.3).
    pub fn answer(&mut self, call: CallId, answer: Answer, below: &mut Queue<Below>) {
        self.layer.answer(call.0, tool_answer(answer), &mut self.layer_out);
        self.take_writes();
        self.progress(below);
    }

    /// Return the backend's permission decision to a live prompt call (5.4).
    pub fn verdict(&mut self, call: CallId, verdict: Verdict, below: &mut Queue<Below>) {
        let bound = self.limits.answer_bytes;
        let text = match verdict {
            Verdict::Allow { updated_input } => {
                if updated_input.len() <= usize::try_from(bound).expect("u32 fits usize")
                    && json::collect(&updated_input).is_some()
                {
                    Some(skein_lib::bytes::concat(&[
                        b"{\"behavior\":\"allow\",\"updatedInput\":",
                        &updated_input,
                        b"}",
                    ]))
                } else {
                    None
                }
            }
            Verdict::Deny { message } => match json::quote(&message, bound) {
                Some(message) => {
                    Some(skein_lib::bytes::concat(&[b"{\"behavior\":\"deny\",\"message\":", &message, b"}"]))
                }
                None => None,
            },
        };
        let answer = match text {
            Some(text) => Answer::Text(text),
            None => Answer::Error(Box::from(ANSWER_BOUND)),
        };
        self.answer(call, answer, below);
    }

    /// Abort unauthenticated connections whose accept-relative deadline expired (9).
    pub fn fire(&mut self, now: Time, above: &mut Queue<Up>, below: &mut Queue<Below>) {
        for pending in &mut self.pending {
            if let Some(deadline) = pending.deadline
                && now >= deadline
            {
                pending.deadline = None;
                below.push(Below::Io(io::Request::Abort { entity: pending.socket.expect("authentication socket") }));
            }
        }
        self.settle(above);
    }

    /// The earliest authentication deadline, if any (protocol/programs.md, 9).
    #[must_use]
    pub fn next_deadline(&self) -> Option<Time> {
        let mut next = None;
        for pending in &self.pending {
            if let Some(deadline) = pending.deadline {
                next = Some(next.unwrap_or(deadline).min(deadline));
            }
        }
        next
    }

    /// Close every owned entity; `Ended(Closed)` follows their settlement (9).
    pub fn close(&mut self, above: &mut Queue<Up>, below: &mut Queue<Below>) {
        self.stop(Ended::Closed, false, below);
        self.settle(above);
    }

    fn stop(&mut self, ending: Ended, abort: bool, below: &mut Queue<Below>) {
        if self.ending.is_some() {
            return;
        }
        self.ending = Some(ending);
        if let Some(listener) = self.listener {
            below.push(Below::Io(io::Request::Close { entity: listener }));
        }
        for pending in &mut self.pending {
            pending.deadline = None;
            if let Some(socket) = pending.socket {
                if abort {
                    below.push(Below::Io(io::Request::Abort { entity: socket }));
                } else {
                    below.push(Below::Io(io::Request::Close { entity: socket }));
                }
            }
        }
        self.sending = None;
        self.output.clear();
        self.layer.end(&mut self.layer_out);
        // Ended settles the server as a whole; it is not a peer's cancel.
        self.layer_out.clear();
    }

    fn settle(&mut self, above: &mut Queue<Up>) {
        if self.listening || self.told_end {
            return;
        }
        for pending in &self.pending {
            if pending.socket.is_some() {
                return;
            }
        }
        if let Some(ending) = self.ending {
            above.push(Up::Ended(ending));
            self.told_end = true;
        }
    }
}

fn tool_answer(answer: Answer) -> skein_mcp::Answer {
    let (text, error) = match answer {
        Answer::Text(text) => (text, false),
        Answer::Error(text) => (text, true),
    };
    // Openers can return opaque bytes. The layer takes UTF-8 text only.
    if skein_lib::bytes::is_utf8(&text) {
        skein_mcp::Answer { text, error, structured: None }
    } else {
        skein_mcp::Answer { text: Box::from(ANSWER_BOUND), error: true, structured: None }
    }
}

const ANSWER_BOUND: &[u8] = b"smith: the answer passed its bound";

fn cancelled() -> skein_mcp::Answer {
    skein_mcp::Answer { text: Box::new([]), error: false, structured: None }
}

/// Small listener limits for deterministic scenarios (testing-strategy.md, 1).
#[cfg(test)]
pub(crate) mod fixture {
    use super::Limits;
    use skein_lib::Time;

    /// Two calls with bounded JSON and a short authentication deadline.
    pub const SMALL: Limits = Limits {
        message_bytes: 4096,
        answer_bytes: 4096,
        schema_bytes: 4096,
        calls: 2,
        unauthenticated: Time::from_nanos(10),
    };
}
