//! Focused step tests (skein/docs/design/net/mcp.md, 12).

mod batches;
mod bounds;
mod fixtures;
mod messages;
mod refusals;

use alloc::boxed::Box;

use skein_lib::{Queue, bytes};

use crate::{About, Answer, Bounds, CallId, Line, Out, Server, Splitter, Tool};

const BOUNDS: Bounds =
    Bounds { line_bytes: 4096, answer_bytes: 1024, depth: 16, name_bytes: 32, id_bytes: 16, calls: 2, batch: 4 };
const MODERN_META: &[u8] = br#""_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28","io.modelcontextprotocol/clientCapabilities":{}}"#;
const CALL_1: &[u8] = br#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"count"}}"#;
const CALL_2: &[u8] = br#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"count"}}"#;
const CANCEL_1: &[u8] = br#"{"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":1}}"#;
const PING: &[u8] = br#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#;
const OK_BODY: &[u8] = br#"{"content":[{"type":"text","text":"ok"}],"isError":false}"#;
const BUSY_BODY: &[u8] = br#"{"content":[{"type":"text","text":"test: calls in flight are at their bound; call again once one is answered"}],"isError":true}"#;

fn about() -> About {
    About { name: b"test".as_slice().into(), version: b"1".as_slice().into(), instructions: None, ttl_ms: 52 }
}

fn tool(name: &[u8]) -> Tool {
    Tool {
        name: name.into(),
        description: b"A count\nfor tests".as_slice().into(),
        input_schema: b"{\n \"properties\": {\"n\": {\"type\": \"integer\"}}, \"type\": \"object\" }".as_slice().into(),
        read_only: Some(true),
        destructive: Some(false),
        idempotent: Some(false),
        open_world: Some(true),
    }
}

fn answer(text: &[u8]) -> Answer {
    Answer { text: text.into(), error: false, structured: None }
}

fn response(id: &[u8], body: &[u8]) -> Box<[u8]> {
    bytes::concat(&[br#"{"jsonrpc":"2.0","id":"#, id, br#","result":"#, body, b"}\n"])
}

fn write(id: &[u8], body: &[u8]) -> Out {
    Out::Write(response(id, body))
}

fn ping(id: &[u8]) -> Out {
    write(id, b"{}")
}

fn request(id: &[u8], method: &[u8], params: &[u8]) -> Box<[u8]> {
    bytes::concat(&[
        br#"{"jsonrpc":"2.0","id":"#,
        id,
        br#","method":"#,
        b"\"",
        method,
        br#"","params":{"#,
        params,
        b"}}",
    ])
}

fn modern(id: &[u8], method: &[u8], params: &[u8]) -> Box<[u8]> {
    let params = if params.is_empty() { MODERN_META.into() } else { bytes::concat(&[params, b",", MODERN_META]) };
    request(id, method, &params)
}

struct Session {
    server: Server,
    out: Queue<Out>,
}

impl Session {
    fn new(bounds: Bounds) -> Self {
        let server = Server::new(about(), Box::new([tool(b"count")]), bounds).expect("test server starts");
        Self { server, out: Queue::uncapped() }
    }

    fn read(&mut self, line: &[u8]) {
        self.server.line(Line::Message(line.into()), &mut self.out);
    }

    fn read_one(&mut self, line: &[u8]) -> Out {
        self.read(line);
        self.one()
    }

    fn one(&mut self) -> Out {
        let event = self.out.pop().expect("one event was made");
        assert_eq!(self.out.pop(), None, "no second event");
        event
    }

    fn silent(&mut self, line: &[u8]) {
        self.read(line);
        assert_eq!(self.out.pop(), None, "the line makes no event");
    }

    fn call(&mut self, line: &[u8], tool: &[u8], arguments: &[u8]) -> CallId {
        self.read(line);
        let call = self.pop_call(tool, arguments);
        assert_eq!(self.out.pop(), None, "no second event");
        call
    }

    fn pop_call(&mut self, tool: &[u8], arguments: &[u8]) -> CallId {
        let event = self.out.pop().expect("a call was made");
        match event {
            Out::Call { call, tool: called, arguments: given } => {
                assert_eq!(&*called, tool, "call names the tool");
                assert_eq!(&*given, arguments, "call carries compact arguments");
                call
            }
            Out::Write(_) | Out::Cancel { .. } => unreachable!("expected a call event"),
        }
    }

    fn settle(&mut self, version: &[u8]) -> Out {
        let params = bytes::concat(&[br#""protocolVersion":""#, version, b"\""]);
        self.read_one(&request(b"9", b"initialize", &params))
    }

    fn answer(&mut self, call: CallId, answer: Answer) {
        self.server.answer(call, answer, &mut self.out);
    }

    fn end(&mut self) {
        self.server.end(&mut self.out);
    }
}

#[test]
fn splitter_is_chunk_independent() {
    // Two encodings of the edge: exactly at eight, and one byte over. CR stays in the line.
    let input = b"{\"a\":1}\n0123456789\n{}\n12345678\n123456789\n\r\n\nunclosed";
    let expected = [
        Line::Message(b"{\"a\":1}".as_slice().into()),
        Line::Oversized,
        Line::Message(b"{}".as_slice().into()),
        Line::Message(b"12345678".as_slice().into()),
        Line::Oversized,
        Line::Message(b"\r".as_slice().into()),
        Line::Message(b"".as_slice().into()),
    ];
    skein_rows::check([("whole", input.len()), ("byte by byte", 1), ("chunks of three", 3)], |chunk| {
        let mut splitter = Splitter::new(8);
        let mut out = Queue::uncapped();
        for piece in input.chunks(chunk) {
            splitter.split(piece, &mut out);
            assert!(splitter.held() <= 8, "the unfinished line stays within its bound");
        }
        assert!(out.iter().eq(&expected), "framing emits the same lines in order");
        assert_eq!(splitter.held(), 8, "an unterminated partial line is not emitted");
    });
    // Every two-chunk cut includes the cuts just before and after each LF.
    for cut in 0..=input.len() {
        let (before, after) = input.split_at_checked(cut).expect("cut is in the input");
        let mut splitter = Splitter::new(8);
        let mut out = Queue::uncapped();
        splitter.split(before, &mut out);
        assert!(splitter.held() <= 8, "a cut never leaves too many bytes held");
        splitter.split(after, &mut out);
        assert!(out.iter().eq(&expected), "a two-chunk cut keeps the same framing: {cut}");
    }
}

#[test]
fn splitter_reports_oversized_before_lf_once() {
    let mut splitter = Splitter::new(8);
    let mut out = Queue::uncapped();
    splitter.split(b"12345678", &mut out);
    assert_eq!(out.pop(), None, "exactly at the bound, still waiting for LF");
    splitter.split(b"9", &mut out);
    assert_eq!(out.pop(), Some(Line::Oversized), "the offending byte reports the line, without waiting for LF");
    splitter.split(b"xyz\n{}\n", &mut out);
    assert_eq!(out.pop(), Some(Line::Message(b"{}".as_slice().into())), "after LF, the next line is read whole");
    assert_eq!(out.pop(), None, "just one report for the oversized line");
}

#[test]
fn cancellation_releases_id_before_slot() {
    let mut session = Session::new(Bounds { calls: 1, ..BOUNDS });
    drop(session.settle(b"2025-11-25"));
    session.silent(CANCEL_1);
    let call = session.call(CALL_1, b"count", b"{}");
    session.silent(br#"{"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":"1"}}"#);
    assert_eq!(session.read_one(CANCEL_1), Out::Cancel { call });
    session.silent(CANCEL_1);
    assert_eq!(session.read_one(PING), ping(b"1"), "the cancelled id is already reusable");
    assert_eq!(session.read_one(CALL_1), write(b"1", BUSY_BODY), "the cancelled call still occupies its slot");
    assert_eq!(session.server.measure(call, &answer(b"ok")), None, "cancelled answers have no measurement");
    session.answer(call, answer(b"late"));
    assert_eq!(session.out.pop(), None, "the answer frees the slot but is not written");
    let reused = session.call(CALL_1, b"count", b"{}");
    assert_ne!(reused, call, "a reused request id is given a new handle");
    session.answer(reused, answer(b"ok"));
    assert_eq!(session.one(), write(b"1", OK_BODY), "an answer that wins the race is written");
    session.silent(CANCEL_1);
    session.answer(reused, answer(b"duplicate"));
    assert_eq!(session.out.pop(), None, "a duplicate answer is dropped");
}

#[test]
fn end_cancels_only_active_calls_and_ignores_everything_afterwards() {
    let mut session = Session::new(Bounds { calls: 3, ..BOUNDS });
    drop(session.settle(b"2025-11-25"));
    let called = session.call(CALL_1, b"count", b"{}");
    assert_eq!(session.read_one(CANCEL_1), Out::Cancel { call: called });
    let second = session.call(CALL_2, b"count", b"{}");
    let reused = session.call(CALL_1, b"count", b"{}");
    session.end();
    assert_eq!(session.out.pop(), Some(Out::Cancel { call: second }));
    assert_eq!(session.one(), Out::Cancel { call: reused });
    session.silent(PING);
    session.silent(b"[");
    session.end();
    for call in [called, second, reused] {
        assert_eq!(session.server.measure(call, &answer(b"ok")), None);
        session.answer(call, answer(b"late"));
    }
    assert_eq!(session.out.pop(), None, "end is terminal");
}
