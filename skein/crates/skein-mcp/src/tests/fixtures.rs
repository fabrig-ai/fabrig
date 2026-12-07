//! The published examples, with this server's capabilities and tool results (skein/docs/design/net/mcp.md, 12).

mod examples;

use alloc::boxed::Box;

use skein_json::{Document, document, tokenizer, writer};
use skein_lib::{Queue, bytes};

use super::{
    BOUNDS, CallId, Out, Session, Tool, about, answer,
    batches::{INVALID, batch_write},
    modern, request,
};
use crate::Server;

const WEATHER: &[u8] = br#""name":"get_weather","arguments":{"location":"New York"}"#;
const CLIENT: &[u8] = br#""io.modelcontextprotocol/clientCapabilities":{}"#;

// The plan's composed batch fixture (skein/docs/design/net/mcp.md, 12).
// https://modelcontextprotocol.io/specification/2025-03-26/basic, Batching.
const BATCH: &[u8] = br#"[{"jsonrpc":"2.0","id":10,"method":"tools/list"},{"jsonrpc":"2.0","method":"notifications/initialized"},{"jsonrpc":"2.0","id":"call-1","method":"tools/call","params":{"name":"get_weather","arguments":{"location":"New York"}}},{"foo":"boo"},{"jsonrpc":"2.0","id":11,"method":"ping"},{"jsonrpc":"2.0","id":12,"method":"other"}]"#;
const BATCH_LIST: &[u8] = br#"{"jsonrpc":"2.0","id":10,"result":{"tools":[{"name":"get_weather","description":"Get current weather information for a location","inputSchema":{"type":"object","properties":{"location":{"type":"string","description":"City name or zip code"}},"required":["location"]}}]}}"#;
const BATCH_PING: &[u8] = br#"{"jsonrpc":"2.0","id":11,"result":{}}"#;
const BATCH_OTHER: &[u8] = br#"{"jsonrpc":"2.0","id":12,"error":{"code":-32601,"message":"Method not found"}}"#;
const BATCH_CALL: &[u8] = r#"{"jsonrpc":"2.0","id":"call-1","result":{"content":[{"type":"text","text":"Current weather in New York:\nTemperature: 72°F\nConditions: Partly cloudy"}],"isError":false}}"#.as_bytes();
const WEATHER_TEXT: &[u8] = "Current weather in New York:\nTemperature: 72°F\nConditions: Partly cloudy".as_bytes();

fn fixture_server() -> Session {
    let mut about = about();
    about.name = b"ExampleServer".as_slice().into();
    about.version = b"1.0.0".as_slice().into();
    about.instructions = Some(b"Weather only".as_slice().into());
    let tool = Tool {
        name: b"get_weather".as_slice().into(),
        description: b"Get current weather information for a location".as_slice().into(),
        input_schema: br#"{"type":"object","properties":{"location":{"type":"string","description":"City name or zip code"}},"required":["location"]}"#.as_slice().into(),
        read_only: None, destructive: None, idempotent: None, open_world: None,
    };
    // The documented batch fixture has six members.
    let bounds = crate::Bounds { batch: 6, ..BOUNDS };
    let server = Server::new(about, Box::new([tool]), bounds).expect("the test server lists one weather tool");
    Session { server, out: Queue::uncapped() }
}

fn read(bytes: &[u8]) -> Document {
    let tokenizer = tokenizer::Limits { depth: 16, string: 1024, number: 16, chunk: 128, length: 4096 };
    let retained = document::Limits { tokens: 512, text: 4096 };
    skein_json::parse(bytes, &tokenizer, &retained).expect("the fixture or response is JSON")
}

fn compact(bytes: &[u8]) -> Box<[u8]> {
    let document = read(bytes);
    let limits = writer::Limits { depth: 16, length: 4096 };
    let mut measured = writer::Encoder::measure(&limits);
    measured.document(&document);
    let len = measured.measured().expect("compact fixture fits");
    let mut written = writer::Encoder::write(len, &limits);
    written.document(&document);
    written.finish()
}

fn wire(event: Out) -> Box<[u8]> {
    match event {
        Out::Write(line) => {
            assert_eq!(line.last(), Some(&b'\n'), "responses include the LF");
            line
        }
        Out::Call { .. } | Out::Cancel { .. } => unreachable!("expected a protocol response"),
    }
}

fn path(document: &Document, keys: &[&[u8]]) -> u32 {
    let mut at = 0;
    for key in keys {
        at = document.member(at, key).expect("the fixture or response has the member");
    }
    at
}

fn value(document: &Document, at: u32) -> Box<[u8]> {
    crate::json::raw(document, at, 4096).expect("the expected member fits")
}

fn same_members(actual: &Document, expected: &Document, path_to_object: &[&[u8]], keys: &[&[u8]]) {
    let a = path(actual, path_to_object);
    let e = path(expected, path_to_object);
    compare_objects(actual, a, expected, e, keys);
}

fn compare_objects(actual: &Document, a: u32, expected: &Document, e: u32, keys: &[&[u8]]) {
    for key in keys {
        let a = actual.member(a, key).expect("the response has the member");
        let e = expected.member(e, key).expect("the fixture has the member");
        assert_eq!(value(actual, a), value(expected, e));
    }
}

fn response_member(actual: &Document, keys: &[&[u8]], expected: &[u8]) {
    assert_eq!(&*value(actual, path(actual, keys)), expected);
}

fn session_response(session: &mut Session, input: &[u8]) -> Document {
    read(&wire(session.read_one(&compact(input))))
}

#[test]
fn published_discovery_and_unsupported_version() {
    let mut session = fixture_server();
    let actual = session_response(&mut session, examples::DISCOVER_REQUEST);
    let expected = read(examples::DISCOVER_RESULT);
    same_members(&actual, &expected, &[], &[b"jsonrpc", b"id"]);
    same_members(&actual, &expected, &[b"result"], &[b"resultType", b"supportedVersions", b"_meta"]);
    same_members(&actual, &expected, &[b"result", b"capabilities"], &[b"tools"]);
    response_member(&actual, &[b"result", b"capabilities"], br#"{"tools":{}}"#);
    cache_members(&actual);
    response_member(&actual, &[b"result", b"instructions"], br#""Weather only""#);

    assert_eq!(
        session.read_one(&compact(examples::LIST_REQUEST)),
        super::refusals::no_protocol(),
        "discovery does not settle a revision"
    );

    // The versioning page gives the error example, with id 1. Its request is discovery at the requested version.
    let params = bytes::concat(&[br#""_meta":{"io.modelcontextprotocol/protocolVersion":"1900-01-01","#, CLIENT, b"}"]);
    let line = request(b"1", b"server/discover", &params);
    let actual = session_response(&mut session, &line);
    let expected = read(examples::VERSION_ERROR);
    same_members(&actual, &expected, &[], &[b"jsonrpc", b"id"]);
    same_members(&actual, &expected, &[b"error"], &[b"code", b"message"]);
    same_members(&actual, &expected, &[b"error", b"data"], &[b"requested"]);
    response_member(&actual, &[b"error", b"data", b"supported"], br#"["2026-07-28"]"#);
}

#[test]
fn published_tool_list_with_and_without_the_protocol_field() {
    let mut session = fixture_server();
    assert_eq!(session.read_one(&compact(examples::LIST_REQUEST)), super::refusals::no_protocol());
    drop(session.settle(b"2025-11-25"));
    assert_eq!(
        session.read_one(&compact(examples::LIST_REQUEST)),
        super::refusals::error(Some(b"1"), b"-32602", b"Invalid params: this server issues no cursor")
    );

    // This server's one page needs the modern fields and no cursor.
    let actual = session_response(&mut session, &modern(b"1", b"tools/list", b""));
    let expected = read(examples::LIST_RESULT);
    same_members(&actual, &expected, &[], &[b"jsonrpc", b"id"]);
    same_members(&actual, &expected, &[b"result"], &[b"resultType"]);
    cache_members(&actual);
    let a = path(&actual, &[b"result", b"tools"]).checked_add(1).expect("first tool");
    let e = path(&expected, &[b"result", b"tools"]).checked_add(1).expect("first tool");
    compare_objects(&actual, a, &expected, e, &[b"name", b"description", b"inputSchema"]);
    for omitted in [b"title".as_slice(), b"icons", b"annotations"] {
        assert_eq!(actual.member(a, omitted), None);
    }
    assert_eq!(actual.member(path(&actual, &[b"result"]), b"nextCursor"), None);
    same_members(&actual, &read(examples::DISCOVER_RESULT), &[b"result"], &[b"_meta"]);
}

fn cache_members(actual: &Document) {
    response_member(actual, &[b"result", b"ttlMs"], b"52");
    response_member(actual, &[b"result", b"cacheScope"], br#""private""#);
}

#[test]
fn published_tool_results_and_trace_context() {
    let mut session = fixture_server();
    let actual = session_response(&mut session, examples::CALL_REQUEST);
    response_member(&actual, &[b"error", b"code"], b"-32602");
    response_member(&actual, &[b"id"], b"2");

    let unknown = modern(b"3", b"tools/call", br#""name":"invalid_tool_name""#);
    let actual = session_response(&mut session, &unknown);
    let expected = read(examples::TOOL_ERROR);
    same_members(&actual, &expected, &[], &[b"jsonrpc", b"id"]);
    same_members(&actual, &expected, &[b"error"], &[b"code"]);
    response_member(&actual, &[b"error", b"message"], br#""Invalid params: no tool of that name""#);

    let trace = compact(examples::TRACE_CALL);
    let failure = modern(b"4", b"tools/call", WEATHER);
    skein_rows::check(
        [
            ("success with trace context", (&*trace, examples::CALL_RESULT, false)),
            ("tool failure", (&*failure, examples::CALL_FAILURE, true)),
        ],
        |(line, fixture, error)| {
            let mut session = fixture_server();
            let call = session.call(line, b"get_weather", br#"{"location":"New York"}"#);
            let expected = read(fixture);
            let block = path(&expected, &[b"result", b"content"]).checked_add(1).expect("first block");
            let text = expected.member(block, b"text").expect("block has text");
            let text = crate::json::text(&expected, text).expect("block text is a string");
            session.answer(call, crate::Answer { text: text.into(), error, structured: None });
            let actual = read(&wire(session.one()));
            same_members(&actual, &expected, &[], &[b"jsonrpc", b"id"]);
            same_members(&actual, &expected, &[b"result"], &[b"resultType", b"content", b"isError"]);
            same_members(&actual, &read(examples::DISCOVER_RESULT), &[b"result"], &[b"_meta"]);
        },
    );
}

#[test]
fn published_cancellation() {
    let mut session = fixture_server();
    let line = modern(br#""123""#, b"tools/call", WEATHER);
    let call = session.call(&line, b"get_weather", br#"{"location":"New York"}"#);
    assert_eq!(session.read_one(&compact(examples::CANCEL)), Out::Cancel { call });
    session.answer(call, answer(b"late"));
    assert_eq!(session.out.pop(), None, "no answer after cancellation");
}

#[test]
fn published_legacy_handshake_and_ping() {
    let mut session = fixture_server();
    let actual = session_response(&mut session, examples::INITIALIZE);
    let expected = read(examples::INITIALIZE_RESULT);
    same_members(&actual, &expected, &[], &[b"jsonrpc", b"id"]);
    same_members(&actual, &expected, &[b"result"], &[b"protocolVersion", b"serverInfo"]);
    response_member(&actual, &[b"result", b"capabilities"], br#"{"tools":{"listChanged":false}}"#);
    response_member(&actual, &[b"result", b"instructions"], br#""Weather only""#);
    session.silent(&compact(examples::INITIALIZED));
    let actual = wire(session.read_one(&compact(examples::PING)));
    assert_eq!(actual, bytes::concat(&[&compact(examples::PING_RESULT), b"\n"]));
}

fn fixture_batch() -> (Session, CallId) {
    let mut session = fixture_server();
    drop(session.read_one(&compact(examples::INITIALIZE)));
    let call = session.call(BATCH, b"get_weather", br#"{"location":"New York"}"#);
    (session, call)
}

#[test]
fn batch_fixture_writes_ordered_results_only_after_the_answer() {
    let (mut session, call) = fixture_batch();
    session.answer(call, answer(WEATHER_TEXT));
    assert_eq!(session.one(), batch_write(&[BATCH_LIST, BATCH_CALL, INVALID, BATCH_PING, BATCH_OTHER]));
}

#[test]
fn batch_fixture_writes_remaining_results_at_the_cancel() {
    let (mut session, call) = fixture_batch();
    session.read(br#"{"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":"call-1"}}"#);
    assert_eq!(session.out.pop(), Some(Out::Cancel { call }));
    assert_eq!(session.one(), batch_write(&[BATCH_LIST, INVALID, BATCH_PING, BATCH_OTHER]));
    session.answer(call, answer(WEATHER_TEXT));
    assert_eq!(session.out.pop(), None, "no answer after cancellation");
}
