//! The two eras in every stream state (skein/docs/design/net/mcp.md, 4–6 and 12).

use alloc::boxed::Box;

use skein_lib::bytes;

use super::{Answer, BOUNDS, CALL_1, CANCEL_1, Out, PING, Session, modern, ping, request, write};

const LEGACY_LIST: &[u8] = br#"{"jsonrpc":"2.0","id":1,"method":"tools/list","params":{"_meta":{"extra":1}}}"#;
const OLD_TOOL: &[u8] = br#"{"name":"count","description":"A count\nfor tests","inputSchema":{"properties":{"n":{"type":"integer"}},"type":"object"}"#;
const ANNOTATIONS: &[u8] =
    br#","annotations":{"readOnlyHint":true,"destructiveHint":false,"idempotentHint":false,"openWorldHint":true}"#;
const MODERN_TAIL: &[u8] = br#""_meta":{"io.modelcontextprotocol/serverInfo":{"name":"test","version":"1"}}}"#;
const DISCOVER: &[u8] = br#"{"resultType":"complete","supportedVersions":["2026-07-28"],"capabilities":{"tools":{}},"ttlMs":52,"cacheScope":"private","_meta":{"io.modelcontextprotocol/serverInfo":{"name":"test","version":"1"}}}"#;
const INITIALIZED: &[u8] = br#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#;

#[derive(Clone, Copy)]
enum State {
    Unsettled,
    Ended,
    Legacy { revision: &'static [u8], annotations: bool, structured: bool },
}

const STATES: [(&str, State); 6] = [
    ("nothing settled", State::Unsettled),
    ("2024-11-05 settled", State::Legacy { revision: b"2024-11-05", annotations: false, structured: false }),
    ("2025-03-26 settled", State::Legacy { revision: b"2025-03-26", annotations: true, structured: false }),
    ("2025-06-18 settled", State::Legacy { revision: b"2025-06-18", annotations: true, structured: true }),
    ("2025-11-25 settled", State::Legacy { revision: b"2025-11-25", annotations: true, structured: true }),
    ("after end", State::Ended),
];

fn initialization(revision: &[u8]) -> Box<[u8]> {
    bytes::concat(&[
        br#"{"protocolVersion":""#,
        revision,
        br#"","capabilities":{"tools":{"listChanged":false}},"serverInfo":{"name":"test","version":"1"}}"#,
    ])
}

fn listed(annotated: bool, modern: bool) -> Box<[u8]> {
    let prefix: &[u8] = if modern { br#"{"resultType":"complete","tools":["# } else { br#"{"tools":["# };
    let annotations = if annotated { ANNOTATIONS } else { b"" };
    let tail: &[u8] = if modern { br#"}],"ttlMs":52,"cacheScope":"private","# } else { b"}]}" };
    let meta = if modern { MODERN_TAIL } else { b"" };
    bytes::concat(&[prefix, OLD_TOOL, annotations, tail, meta])
}

enum Expect {
    Silent,
    Event(Out),
    Answer { arguments: &'static [u8], answer: Answer, write: Out },
}

fn session(state: State) -> Session {
    let mut session = Session::new(BOUNDS);
    match state {
        State::Unsettled => {}
        State::Ended => session.end(),
        State::Legacy { revision, .. } => assert_eq!(session.settle(revision), write(b"9", &initialization(revision))),
    }
    session
}

#[test]
fn every_message_in_each_state() {
    skein_rows::check(STATES, |state| {
        let (initialize, legacy_list, legacy_other) = match state {
            State::Legacy { annotations, .. } => (
                super::refusals::error(Some(b"1"), b"-32600", b"Invalid Request: initialize was answered already"),
                write(b"1", &listed(annotations, false)),
                super::refusals::unknown(),
            ),
            State::Unsettled | State::Ended => (
                write(b"1", &initialization(b"2025-03-26")),
                super::refusals::no_protocol(),
                super::refusals::no_protocol(),
            ),
        };
        let array = match state {
            State::Legacy { revision: b"2025-03-26", .. } => super::batches::batch_write(&[super::batches::INVALID]),
            State::Legacy { .. } | State::Unsettled | State::Ended => super::refusals::array(),
        };
        let initialize_line = request(b"1", b"initialize", br#""protocolVersion":"2025-03-26""#);
        let other_line = request(b"1", b"server/discover", br#""_meta":false"#);
        let discover_line = modern(b"1", b"server/discover", b"");
        let list_line = modern(b"1", b"tools/list", b"");
        let call_line = modern(b"1", b"tools/call", br#""name":"count","arguments":{ "n" : 1 , "\u006e" : 2 }"#);
        let ping_modern_line = modern(b"1", b"ping", b"");
        let init_modern_line = modern(b"1", b"initialize", br#""protocolVersion":"2025-03-26""#);
        skein_rows::check(
            [
                ("legacy initialize", (&*initialize_line, Expect::Event(initialize))),
                ("legacy ping", (PING, Expect::Event(ping(b"1")))),
                ("legacy tools/list", (LEGACY_LIST, Expect::Event(legacy_list))),
                ("legacy tools/call, object content", (CALL_1, legacy_call(state, br#"{ "n" : 1 }"#))),
                ("legacy tools/call, non-object content", (CALL_1, legacy_call(state, b"[1]"))),
                ("legacy unknown, non-object _meta", (&*other_line, Expect::Event(legacy_other))),
                ("modern discover", (&*discover_line, Expect::Event(write(b"1", DISCOVER)))),
                ("modern tools/list", (&*list_line, Expect::Event(write(b"1", &listed(true, true))))),
                ("modern tools/call, object content", (&*call_line, modern_call(b"{ \"n\" : 1 }", br#"{"n":1}"#))),
                (
                    "modern tools/call, non-object content",
                    (&*call_line, modern_call(b"[ null , true ]", b"[null,true]")),
                ),
                ("modern ping is unknown", (&*ping_modern_line, Expect::Event(super::refusals::unknown()))),
                ("modern initialize is unknown", (&*init_modern_line, Expect::Event(super::refusals::unknown()))),
                ("empty line", (b"", Expect::Silent)),
                ("whitespace", (b" \t\r", Expect::Silent)),
                ("initialized", (INITIALIZED, Expect::Silent)),
                ("cancel without a call", (CANCEL_1, Expect::Silent)),
                (
                    "notification with bad params",
                    (br#"{"jsonrpc":"2.0","method":"unrecognized","params":null}"#, Expect::Silent),
                ),
                (
                    "notification with bad jsonrpc",
                    (
                        br#"{"jsonrpc":"garbled","method":"notifications/cancelled","params":{"requestId":1}}"#,
                        Expect::Silent,
                    ),
                ),
                ("notification with bad method", (br#"{"jsonrpc":"2.0","method":false}"#, Expect::Silent)),
                ("object without an id or envelope", (b"{}", Expect::Silent)),
                ("array", (b"[{}]", Expect::Event(array))),
            ],
            |(line, expected)| check_line(state, line, expected),
        );
    });
}

fn check_line(state: State, line: &[u8], expected: Expect) {
    let mut session = session(state);
    if let State::Ended = state {
        session.silent(line);
        return;
    }
    match expected {
        Expect::Silent => session.silent(line),
        Expect::Event(out) => assert_eq!(session.read_one(line), out),
        Expect::Answer { arguments, answer, write } => {
            let call = session.call(line, b"count", arguments);
            session.answer(call, answer);
            assert_eq!(session.one(), write);
        }
    }
}

fn legacy_call(state: State, content: &[u8]) -> Expect {
    let State::Legacy { structured, .. } = state else {
        return Expect::Event(super::refusals::no_protocol());
    };
    let body = if structured && content == br#"{ "n" : 1 }"# {
        br#"{"content":[{"type":"text","text":"ok"}],"isError":false,"structuredContent":{"n":1}}"#.as_slice()
    } else {
        super::OK_BODY
    };
    let answer = Answer { text: b"ok".as_slice().into(), error: false, structured: Some(content.into()) };
    Expect::Answer { arguments: b"{}", answer, write: write(b"1", body) }
}

fn modern_call(content: &[u8], compact: &[u8]) -> Expect {
    let answer = Answer { text: b"result\n\"".as_slice().into(), error: true, structured: Some(content.into()) };
    let expected = bytes::concat(&[br#"{"resultType":"complete","content":[{"type":"text","text":"result\n\""}],"isError":true,"structuredContent":"#, compact, b",", MODERN_TAIL]);
    Expect::Answer { arguments: br#"{"n":1,"n":2}"#, answer, write: write(b"1", &expected) }
}

#[test]
fn legacy_negotiation_uses_offered_revision_or_latest_legacy() {
    skein_rows::check(
        [
            ("2024", (b"2024-11-05".as_slice(), b"2024-11-05".as_slice())),
            ("March", (b"2025-03-26", b"2025-03-26")),
            ("June", (b"2025-06-18", b"2025-06-18")),
            ("November", (b"2025-11-25", b"2025-11-25")),
            ("unsupported", (b"1900-01-01", b"2025-11-25")),
            ("modern offered via legacy", (b"2026-07-28", b"2025-11-25")),
        ],
        |(offered, expected)| {
            let mut session = Session::new(BOUNDS);
            assert_eq!(session.settle(offered), write(b"9", &initialization(expected)));
        },
    );
}
