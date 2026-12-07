//! Limits at and past their edges (skein/docs/design/net/mcp.md, 3 and 10).

use alloc::boxed::Box;

use skein_lib::{Queue, bytes};

use crate::{Bounds, Line, Out, Refused, Server, Tool};

use super::refusals::{error, unknown};
use super::{Answer, BOUNDS, PING, Session, about, modern, ping, request, response, tool, write};

fn u32_len(bytes: &[u8]) -> u32 {
    u32::try_from(bytes.len()).expect("the test line fits a u32")
}

#[test]
fn line_and_json_depth_bounds() {
    let mut session = Session::new(Bounds { line_bytes: u32_len(PING), ..BOUNDS });
    assert_eq!(session.read_one(PING), ping(b"1"));
    let refused = error(None, b"-32600", b"Invalid Request: the line passed its bound");
    assert_eq!(session.read_one(&bytes::concat(&[PING, b" "])), refused);
    session.server.line(Line::Oversized, &mut session.out);
    assert_eq!(session.one(), refused, "the already-framed oversized line gives the same refusal");
    assert_eq!(session.read_one(PING), ping(b"1"), "an oversized message does not stop reading");

    let mut session = Session::new(Bounds { depth: 2, ..BOUNDS });
    assert_eq!(session.read_one(&request(b"1", b"ping", b"")), ping(b"1"));
    let deeper = request(b"1", b"ping", br#""ignored":{}"#);
    assert_eq!(session.read_one(&deeper), error(None, b"-32600", b"Invalid Request: nested past its bound"));
}

#[test]
fn bounded_names_include_method_tool_and_version() {
    let bounds = Bounds { name_bytes: 10, ..BOUNDS };
    let server = Server::new(about(), Box::new([tool(b"0123456789")]), bounds).expect("tool name at the bound");
    let mut session = Session { server, out: Queue::uncapped() };
    drop(session.settle(b"2025-03-26"));
    let line = modern(b"1", b"tools/call", br#""name":"0123456789""#);
    let call = session.call(&line, b"0123456789", b"{}");
    session.answer(call, super::answer(b"ok"));
    assert_eq!(session.one(), write(b"1", br#"{"resultType":"complete","content":[{"type":"text","text":"ok"}],"isError":false,"_meta":{"io.modelcontextprotocol/serverInfo":{"name":"test","version":"1"}}}"#));
    assert_eq!(session.read_one(&modern(b"1", b"tools/callX", br#""name":"0123456789""#)), unknown());
    assert_eq!(
        session.read_one(&modern(b"1", b"tools/call", br#""name":"01234567890""#)),
        error(Some(b"1"), b"-32602", b"Invalid params: no tool of that name")
    );
    let version = br#""_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28X","io.modelcontextprotocol/clientCapabilities":{}}"#;
    assert_eq!(
        session.read_one(&request(b"1", b"tools/list", version)),
        error(Some(b"1"), b"-32602", b"Invalid params: io.modelcontextprotocol/protocolVersion is not a version")
    );
    let mut discovery = Session::new(Bounds { name_bytes: 14, ..BOUNDS });
    assert_eq!(
        discovery.read_one(&modern(b"1", b"server/discover", b"")),
        unknown(),
        "a recognized method one byte past the name bound is unknown"
    );
}

#[test]
fn ids_are_bounded_by_their_written_spelling() {
    let mut session = Session::new(Bounds { id_bytes: 8, ..BOUNDS });
    let refused = error(None, b"-32600", b"Invalid Request: an id is a string or an integer, within its bound");
    skein_rows::check(
        [
            ("empty id is a string", (br#""""#.as_slice(), Some(br#""""#.as_slice()))),
            ("escaped string at bound", (br#""\u0000""#, Some(br#""\u0000""#))),
            ("escaped string past bound", (br#""\u0000x""#, None)),
            ("unnecessary escape costs only as written", (br#""\u0061\u0062""#, Some(br#""ab""#))),
            ("integer at bound", (b"-1234567", Some(b"-1234567"))),
            ("integer past bound", (b"-12345678", None)),
        ],
        |(id, accepted)| {
            let expected = match accepted {
                Some(id) => ping(id),
                None => error(None, b"-32600", b"Invalid Request: an id is a string or an integer, within its bound"),
            };
            let mut row = Session::new(Bounds { id_bytes: 8, ..BOUNDS });
            assert_eq!(row.read_one(&request(id, b"ping", b"")), expected);
        },
    );
    assert_eq!(session.read_one(&request(b"1e0", b"ping", b"")), refused);
    let mut wide = Session::new(Bounds { id_bytes: 32, ..BOUNDS });
    let large = b"12345678901234567890123456789012";
    assert_eq!(wide.read_one(&request(large, b"ping", b"")), ping(large), "integer ids need not fit a machine word");
}

#[test]
fn constructor_validates_names_and_that_each_schema_is_one_object() {
    skein_rows::check(
        [
            ("empty", (b"".as_slice(), false)),
            ("over bound", (b"01234567890", false)),
            ("duplicate", (b"0123456789", true)),
        ],
        |(name, duplicate)| {
            let tools: Box<[Tool]> =
                if duplicate { Box::new([tool(name), tool(name)]) } else { Box::new([tool(name)]) };
            let bounds = Bounds { name_bytes: 10, ..BOUNDS };
            assert_eq!(
                Server::new(about(), tools, bounds).expect_err("invalid tool name"),
                Refused::Name { tool: name.into() }
            );
        },
    );
    skein_rows::check(
        [("array", b"[]".as_slice()), ("numeric", b"1"), ("multiple values", b"{} {}"), ("broken", b"{\"x\":}")],
        |schema| {
            let mut named = tool(b"count");
            named.input_schema = schema.into();
            let refused = Server::new(about(), Box::new([named]), BOUNDS).expect_err("schema is not one object");
            assert_eq!(refused, Refused::Schema { tool: b"count".as_slice().into() });
        },
    );
}

fn large_tool(description: &[u8]) -> Tool {
    let mut large = tool(b"count");
    large.description = description.into();
    // Raw source can be larger than the answer limit; encoding compacts it, without imposing schema semantics.
    large.input_schema = bytes::concat(&[&[b' '; 1024], br#"{ "type" : "array", "x" : [ 1 ] }"#]);
    large
}

#[test]
fn startup_proves_the_tool_list_at_the_longest_id() {
    let id = br#""abcdefghijklmn""#;
    let description = [b'x'; 512];
    let result = bytes::concat(&[
        br#"{"resultType":"complete","tools":[{"name":"count","description":""#,
        &description,
        br#"","inputSchema":{"type":"array","x":[1]},"annotations":{"readOnlyHint":true,"destructiveHint":false,"idempotentHint":false,"openWorldHint":true}}],"ttlMs":52,"cacheScope":"private","_meta":{"io.modelcontextprotocol/serverInfo":{"name":"test","version":"1"}}}"#,
    ]);
    let expected = response(id, &result);
    let bound = u32_len(&expected);
    let bounds = Bounds { answer_bytes: bound, id_bytes: u32_len(id), ..BOUNDS };
    let server = Server::new(about(), Box::new([large_tool(&description)]), bounds).expect("the exact tool list fits");
    let mut session = Session { server, out: Queue::uncapped() };
    assert_eq!(session.read_one(&modern(id, b"tools/list", b"")), Out::Write(expected));
    let narrow = Bounds { answer_bytes: bound.checked_sub(1).expect("one byte less"), ..bounds };
    assert_eq!(
        Server::new(about(), Box::new([large_tool(&description)]), narrow).err(),
        Some(Refused::TooLarge),
        "the list would pass the bound by one"
    );
}

#[test]
fn startup_accounts_for_maximum_escaping_in_the_unsupported_version() {
    let id = b"12345678";
    let version = bytes::concat(&[br"\u0000".as_slice(); 64]);
    let expected = bytes::concat(&[br#"{"jsonrpc":"2.0","id":12345678,"error":{"code":-32022,"message":"Unsupported protocol version","data":{"supported":["2026-07-28"],"requested":""#, &version, b"\"}}}\n"]);
    let bounds = Bounds { answer_bytes: u32_len(&expected), name_bytes: 64, id_bytes: u32_len(id), ..BOUNDS };
    let server = Server::new(about(), Box::new([]), bounds).expect("the longest refusal fits");
    let mut session = Session { server, out: Queue::uncapped() };
    let params = bytes::concat(&[
        br#""_meta":{"io.modelcontextprotocol/protocolVersion":""#,
        &version,
        br#"","io.modelcontextprotocol/clientCapabilities":{}}"#,
    ]);
    assert_eq!(session.read_one(&request(id, b"server/discover", &params)), Out::Write(expected));
    let narrow = Bounds { answer_bytes: bounds.answer_bytes.checked_sub(1).expect("one byte less"), ..bounds };
    assert_eq!(
        Server::new(about(), Box::new([]), narrow).err(),
        Some(Refused::TooLarge),
        "the worst case would pass the bound by one"
    );
}

#[test]
fn measure_counts_the_complete_line_and_answer_refuses_one_byte_past_it() {
    let id = br#""\u0000""#;
    let long_text = [b'a'; 512];
    let text = bytes::concat(&[b"\n", &long_text]);
    let expected = bytes::concat(&[
        br#"{"resultType":"complete","content":[{"type":"text","text":"\n"#,
        &long_text,
        br#""}],"isError":false,"structuredContent":{"s":[[[["\u0000"]]]]},"_meta":{"io.modelcontextprotocol/serverInfo":{"name":"test","version":"1"}}}"#,
    ]);
    let expected = response(id, &expected);
    let bounds = Bounds { answer_bytes: u32_len(&expected), depth: 4, ..BOUNDS };
    let mut session = Session::new(bounds);
    let request = modern(id, b"tools/call", br#""name":"count""#);
    let call = session.call(&request, b"count", b"{}");
    let structured = br#"{ "s" : [ [ [ [ "\u0000" ] ] ] ] }"#;
    let answer = Answer { text: text.clone(), error: false, structured: Some(structured.as_slice().into()) };
    assert_eq!(
        session.server.measure(call, &answer),
        Some(bounds.answer_bytes),
        "measure includes id, escaping, envelope and LF"
    );
    session.answer(call, answer);
    assert_eq!(session.one(), Out::Write(expected));

    let call = session.call(&request, b"count", b"{}");
    let answer =
        Answer { text: bytes::concat(&[&text, b"!"]), error: false, structured: Some(structured.as_slice().into()) };
    assert_eq!(
        session.server.measure(call, &answer),
        bounds.answer_bytes.checked_add(1),
        "measure still counts the candidate past the bound"
    );
    session.answer(call, answer);
    assert_eq!(session.one(), write(id, br#"{"resultType":"complete","content":[{"type":"text","text":"test: the answer passed its bound"}],"isError":true,"_meta":{"io.modelcontextprotocol/serverInfo":{"name":"test","version":"1"}}}"#));
    assert_eq!(session.server.measure(call, &super::answer(b"ok")), None, "answering releases the handle");
}
