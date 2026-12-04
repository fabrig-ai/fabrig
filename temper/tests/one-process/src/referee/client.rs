//! Client receipts decoded from the kernel's HTTP and SSE bytes.
use jig_client_protocol_wire::Record as _;
pub(crate) mod cache;
#[cfg(test)]
mod tests;
use jig_client::contract as client;
use jig_client_protocol_link::translate;
use jig_client_protocol_wire as wire;
use skein_io::kernel::{Complete, Done, Op};
use skein_lib::{
    Reader,
    base64::{self, Alphabet},
    bytes::find as mark,
};
use std::collections::BTreeMap;

pub(super) fn native_link_limits() -> jig_client_protocol_link::Limits {
    jig_client_protocol_link::Limits::new(
        temper_client_shell_terminal::limits::native().client.client.domain,
        temper_client_shell_terminal::limits::native().client.client.exchanges,
    )
    .expect("native bounds")
}

pub(crate) enum Received {
    SignedIn(u64),
    Answer { key: [u8; 16], answer: client::Answer },
    Delivery(client::Delivery),
    Read(client::ReadValue),
    ApplicationSent { key: [u8; 16] },
    Application { key: [u8; 16], answer: temper_client_domain::forge::Answer },
    Started { key: [u8; 16] },
}
#[derive(Default)]
struct Connection {
    sent: Vec<u8>,
    incoming: Vec<u8>,
    remaining: Option<usize>,
    chunked: bool,
    header: bool,
    body: Vec<u8>,
    answered: bool,
    request_owner: Option<wire::Owner>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Landing {
    pub(crate) task: u64,
    pub(crate) pull: u64,
    pub(crate) merge: [u8; 32],
}

#[derive(Default)]
enum LandingRead {
    #[default]
    Off,
    Watching,
    Landed(Landing),
}

#[derive(Default)]
pub(crate) struct Wire {
    connections: BTreeMap<i32, Connection>,
    capture_only: bool,
    landing: LandingRead,
    pub(crate) received: Vec<Received>,
}
impl Wire {
    pub(crate) fn capturing() -> Self {
        Self { capture_only: true, ..Self::default() }
    }
    /// A full keyed Jig request was sent, not just the command queued or its stream opened.
    pub(crate) fn sent_jig(&self) -> bool {
        self.connections.values().any(|connection| connection.request_owner.as_ref() == Some(&wire::Owner::Jig))
    }

    pub(crate) fn watch_landing(&mut self) {
        self.landing = LandingRead::Watching;
    }
    pub(crate) fn landing(&self) -> Option<&Landing> {
        match &self.landing {
            LandingRead::Off | LandingRead::Watching => None,
            LandingRead::Landed(landing) => Some(landing),
        }
    }
    pub(crate) fn complete(&mut self, complete: &Complete) {
        match (&complete.kind, &complete.result) {
            (Op::Send { fd, bytes, from }, Ok(Done::Count(count))) => {
                let connection = self.connections.entry(fd.raw()).or_default();
                connection.sent.extend_from_slice(&bytes[*from as usize..(*from + *count) as usize]);
                if !self.capture_only {
                    connection.request(&mut self.received);
                }
            }
            (Op::Recv { fd, buf }, Ok(Done::Count(count))) => {
                let connection = self.connections.entry(fd.raw()).or_default();
                connection.incoming.extend_from_slice(&buf[..*count as usize]);
                connection.progress(&mut self.received, self.capture_only, &mut self.landing);
            }
            (Op::Connect { .. }, Ok(Done::Fd(fd))) => {
                self.connections.insert(fd.raw(), Connection::default());
            }
            _ => {}
        }
    }
}
pub(super) fn picker(owner: &wire::Owner, request: &[u8]) -> bool {
    use temper_client_protocol_wire::{self as forge, v1 as w};
    if !matches!(owner, wire::Owner::Family(family) if family.number == forge::FORGE) {
        return false;
    }
    let Ok(envelope) = wire::FamilyRequest::decode(native_link_limits().wire(), &mut Reader::new(request)) else {
        return false;
    };
    forge::decode_requesting(envelope.record.as_ref(), &w::CEILINGS)
        .is_some_and(|request| matches!(request.request, w::Request::Reachable(_)))
}
fn copy_started(record: &jig_client::Family, limits: &temper_client_protocol_wire::v1::Limits) -> bool {
    use temper_client_protocol_wire::{
        self as forge,
        v1::{self as w, Record as _},
    };
    if record.family != forge::FORGE || record.version != forge::CLIENT_VERSION {
        return false;
    }
    let mut reader = Reader::new(&record.bytes);
    let Ok(answer) = w::Answer::decode(limits, &mut reader) else { return false };
    assert!(reader.is_empty(), "complete forge answer");
    match answer.outcome {
        w::Outcome::Started(_) | w::Outcome::OfferStarted(_) | w::Outcome::OfferLanding(_) => true,
        w::Outcome::WorkRefused(_) | w::Outcome::LandRefused(_) => panic!("copy act refused: {answer:?}"),
        _ => false,
    }
}

impl Connection {
    fn request(&mut self, received: &mut Vec<Received>) {
        if self.request_owner.is_some() {
            return;
        }
        let Some(end) = mark(&self.sent, b"\r\n\r\n") else { return };
        if self.sent.split(|byte| *byte == b' ').nth(1) != Some(b"/jig/v1/request".as_slice()) {
            return;
        }
        let header = std::str::from_utf8(&self.sent[..end]).expect("request header");
        let Some(length) = header
            .lines()
            .filter_map(|line| line.split_once(':'))
            .find(|(name, _)| name.eq_ignore_ascii_case("content-length"))
            .map(|(_, value)| value.trim().parse::<usize>().expect("request length"))
        else {
            return;
        };
        if self.sent.len() < end + 4 + length {
            return;
        }
        let limits = native_link_limits();
        let keyed =
            wire::Keyed::decode(limits.wire(), &mut Reader::new(&self.sent[end + 4..])).expect("sent keyed request");
        if matches!(&keyed.owner, wire::Owner::Family(_)) && !picker(&keyed.owner, keyed.request.as_ref()) {
            received.push(Received::ApplicationSent { key: keyed.key });
        }
        self.request_owner = Some(keyed.owner);
    }
    fn progress(&mut self, received: &mut Vec<Received>, capture_only: bool, landing: &mut LandingRead) {
        if !self.header {
            let Some(end) = mark(&self.incoming, b"\r\n\r\n") else { return };
            let header = std::str::from_utf8(&self.incoming[..end]).expect("HTTP response header");
            assert!(header.starts_with("HTTP/1.1 200 "), "client response status");
            for line in header.lines().skip(1) {
                let (name, value) = line.split_once(':').expect("HTTP header field");
                if name.eq_ignore_ascii_case("content-length") {
                    self.remaining = Some(value.trim().parse().expect("HTTP body length"));
                } else if name.eq_ignore_ascii_case("transfer-encoding") {
                    assert_eq!(value.trim(), "chunked", "HTTP streaming framing");
                    self.chunked = true;
                }
            }
            self.incoming.drain(..end + 4);
            self.header = true;
        }
        if self.chunked {
            while let Some(end) = mark(&self.incoming, b"\r\n") {
                let size = usize::from_str_radix(std::str::from_utf8(&self.incoming[..end]).expect("chunk size"), 16)
                    .expect("hex chunk size");
                if self.incoming.len() < end + size + 4 {
                    break;
                }
                self.body.extend_from_slice(&self.incoming[end + 2..end + 2 + size]);
                assert_eq!(&self.incoming[end + 2 + size..end + 4 + size], b"\r\n", "chunk ending");
                self.incoming.drain(..end + size + 4);
            }
            self.stream(received, capture_only, landing);
        } else if !self.answered && self.remaining.is_some_and(|size| self.incoming.len() >= size) {
            let size = self.remaining.expect("length-framed reply");
            crate::m15::observer::artifact("wire reply body", &self.incoming[..size]);
            if !capture_only {
                self.answer(&self.incoming[..size], received);
            }
            self.answered = true;
        }
    }
    fn answer(&self, bytes: &[u8], received: &mut Vec<Received>) {
        let end = mark(&self.sent, b"\r\n\r\n").expect("sent request header");
        let path = self.sent.split(|byte| *byte == b' ').nth(1).expect("request target");
        let limits = native_link_limits();
        match path {
            b"/jig/v1/sign-in/link" => {
                let answer =
                    wire::SignInAnswer::decode(limits.wire(), &mut Reader::new(bytes)).expect("sign-in reply bytes");
                // A startup retry or a spent link does not issue a sign-in receipt.
                if matches!(answer, wire::SignInAnswer::NotReady | wire::SignInAnswer::LinkUsed) {
                    return;
                }
                let wire::SignInAnswer::SignedIn(value) = answer else { panic!("sign-in accepted: {answer:?}") };
                received.push(Received::SignedIn(value.party));
            }
            b"/jig/v1/request" => {
                let keyed =
                    wire::Keyed::decode(limits.wire(), &mut Reader::new(&self.sent[end + 4..])).expect("request bytes");
                let value = wire::KeyedAnswer::decode(limits.wire(), &mut Reader::new(bytes)).expect("answer bytes");
                if picker(&keyed.owner, keyed.request.as_ref()) {
                    return;
                }
                if matches!(&value, wire::KeyedAnswer::FinalAnswer(document) if document.owner == wire::Owner::Jig) {
                    let answer = translate::answers::answer(value, &limits).expect("jig answer document");
                    received.push(Received::Answer { key: keyed.key, answer });
                } else if let wire::KeyedAnswer::FinalAnswer(document) = value {
                    let wire::Owner::Family(family) = &document.owner else { panic!("application family owner") };
                    let record = jig_client::Family {
                        family: family.number,
                        version: document.version,
                        bytes: document.record.as_ref().into(),
                    };
                    let bounds = temper_client_domain::forge::wire_limits(
                        &temper_client_shell_terminal::limits::native().client.forge,
                    )
                    .expect("family bounds");
                    if let Some(answer) = temper_client_domain::forge::family::answer(&record, &bounds, &limits) {
                        received.push(Received::Application { key: keyed.key, answer });
                    } else if copy_started(&record, &bounds) {
                        received.push(Received::Started { key: keyed.key });
                    } else {
                        let answer = temper_client_domain::forge::playground::answer(
                            &jig_client::Answered::Family(record),
                            &temper_client_shell_terminal::limits::native().client.forge,
                        )
                        .expect("playground start answer");
                        assert_eq!(answer, temper_client_domain::forge::playground::StartAnswer::Running);
                        received.push(Received::Started { key: keyed.key });
                    }
                }
            }
            b"/jig/v1/read" => {
                if let wire::ReadAnswer::Value(value) =
                    wire::ReadAnswer::decode(limits.wire(), &mut Reader::new(bytes)).expect("read reply bytes")
                    && value.owner == wire::Owner::Jig
                {
                    received.push(Received::Read(
                        translate::reads::value(value.record.as_ref(), &limits).expect("read document"),
                    ));
                }
            }
            b"/jig/v1/watch" | b"/jig/v1/unwatch" | b"/jig/v1/stream-gone" => {}
            _ => panic!("unobserved client request target"),
        }
    }
    fn stream(&mut self, received: &mut Vec<Received>, capture_only: bool, landing: &mut LandingRead) {
        let limits = native_link_limits();
        while let Some(end) = mark(&self.body, b"\n\n") {
            let mut data = Vec::new();
            for line in self.body[..end].split(|byte| *byte == b'\n') {
                if let Some(line) = line.strip_prefix(b"data: ").or_else(|| line.strip_prefix(b"data:")) {
                    data.extend_from_slice(line);
                }
            }
            self.body.drain(..end + 2);
            if data.is_empty() {
                continue;
            }
            let decoded = base64::decode(Alphabet::Standard, &data, 16_777_216).expect("SSE record encoding");
            crate::m15::observer::artifact("wire reply body", &decoded);
            if capture_only {
                continue;
            }
            let document = match wire::StreamEvent::decode(&wire::CEILINGS, &mut Reader::new(&decoded))
                .expect("SSE record bytes")
            {
                wire::StreamEvent::Opened(value) => Some(value.me),
                wire::StreamEvent::Delivery(value) => Some(value.document),
                wire::StreamEvent::Hello(_)
                | wire::StreamEvent::Text(_)
                | wire::StreamEvent::Ended(_)
                | wire::StreamEvent::Unchanged(_) => None,
            };
            if let Some(document) = document {
                match document.owner {
                    wire::Owner::Jig => received.push(Received::Delivery(
                        translate::watches::delivery(document.record.as_ref(), &limits).expect("delivery document"),
                    )),
                    wire::Owner::Family(family) => {
                        use temper_client_protocol_wire as forge;
                        if matches!(landing, LandingRead::Watching)
                            && family.number == forge::FORGE
                            && let Some(panel) = forge::decode_change_panel(&document.record, &forge::v1::CEILINGS)
                            && let (forge::v1::Step::Landed(at), Some(pull)) = (panel.step, panel.pull)
                        {
                            *landing =
                                LandingRead::Landed(Landing { task: panel.task, pull: pull.number, merge: at.merge });
                        }
                    }
                }
            }
        }
    }
}
