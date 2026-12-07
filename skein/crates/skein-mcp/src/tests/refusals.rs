//! Refusals, their exact words, precedence and duplicate fields (skein/docs/design/net/mcp.md, 8 and 12).

use alloc::boxed::Box;

use skein_lib::bytes;

use super::{BOUNDS, CALL_1, CANCEL_1, Out, Session};

pub(super) fn error(id: Option<&[u8]>, code: &[u8], message: &[u8]) -> Out {
    let id = match id {
        Some(id) => bytes::concat(&[br#","id":"#, id]),
        None => b"".as_slice().into(),
    };
    Out::Write(bytes::concat(&[
        br#"{"jsonrpc":"2.0""#,
        &id,
        br#","error":{"code":"#,
        code,
        br#","message":""#,
        message,
        b"\"}}\n",
    ]))
}

const MISSING_VERSION: &[u8] = br#"Invalid params: no params._meta[\"io.modelcontextprotocol/protocolVersion\"]; this server serves 2026-07-28 with it, and 2025-11-25, 2025-06-18, 2025-03-26 and 2024-11-05 after initialize"#;
const BATCH: &[u8] = b"Invalid Request: a batch, which only 2025-03-26 takes, after initialize";
const ID: &[u8] = b"Invalid Request: an id is a string or an integer, within its bound";
const JSONRPC: &[u8] = br#"Invalid Request: no jsonrpc \"2.0\""#;
const METHOD: &[u8] = b"Invalid Request: no method";
const FLIGHT: &[u8] = b"Invalid Request: a request with this id is in flight";
const PARAMS: &[u8] = b"Invalid params: params is not an object";
const VERSION: &[u8] = b"Invalid params: io.modelcontextprotocol/protocolVersion is not a version";
const CAPABILITIES: &[u8] = b"Invalid params: no io.modelcontextprotocol/clientCapabilities object";
const LEGACY_VERSION: &[u8] = b"Invalid params: initialize names no protocolVersion";
const CURSOR: &[u8] = b"Invalid params: this server issues no cursor";
const TOOL: &[u8] = b"Invalid params: no tool of that name";
const ARGS: &[u8] = b"Invalid params: arguments is not an object";

pub(super) fn no_protocol() -> Out {
    error(Some(b"1"), b"-32602", MISSING_VERSION)
}

pub(super) fn unknown() -> Out {
    error(Some(b"1"), b"-32601", b"Method not found")
}

pub(super) fn array() -> Out {
    error(None, b"-32600", BATCH)
}

#[derive(Clone, Copy)]
enum Setup {
    Empty,
    Legacy,
    Flight,
}

fn setup(start: Setup) -> Session {
    let mut session = Session::new(BOUNDS);
    match start {
        Setup::Empty => {}
        Setup::Legacy => drop(session.settle(b"2025-11-25")),
        Setup::Flight => {
            drop(session.settle(b"2025-11-25"));
            let _call = session.call(CALL_1, b"count", b"{}");
        }
    }
    session
}

#[test]
fn every_refusal_in_table_order() {
    let nested = bytes::concat(&[&[b'['; 17], b"null", &[b']'; 17]]);
    let oversize = [b' '; 4097];
    skein_rows::check([
        ("line", (Setup::Empty, oversize.as_slice(), None, b"-32600".as_slice(), b"Invalid Request: the line passed its bound".as_slice())),
        ("syntax", (Setup::Empty, b"{\"x\", 3}", None, b"-32700", b"Parse error")),
        ("trailing value", (Setup::Empty, b"{} {}", None, b"-32700", b"Parse error")),
        ("depth before array routing", (Setup::Empty, &nested, None, b"-32600", b"Invalid Request: nested past its bound")),
        ("array", (Setup::Empty, b"[1]", None, b"-32600", BATCH)),
        ("non-object", (Setup::Empty, b"1", None, b"-32600", b"Invalid Request")),
        ("null id before jsonrpc and method", (Setup::Empty, br#"{"id":null}"#, None, b"-32600", ID)),
        ("non-scalar id", (Setup::Empty, br#"{"jsonrpc":"2.0","id":[],"method":"ping"}"#, None, b"-32600", ID)),
        ("boolean id", (Setup::Empty, br#"{"jsonrpc":"2.0","id":true,"method":"ping"}"#, None, b"-32600", ID)),
        ("fractional id", (Setup::Empty, br#"{"jsonrpc":"2.0","id":1.5,"method":"ping"}"#, None, b"-32600", ID)),
        ("id beyond its limit", (Setup::Empty, br#"{"jsonrpc":"2.0","id":"123456789012345","method":"ping"}"#, None, b"-32600", ID)),
        ("jsonrpc before method with a readable id", (Setup::Empty, br#"{"id":1}"#, Some(b"1".as_slice()), b"-32600", JSONRPC)),
        ("method before params", (Setup::Empty, br#"{"jsonrpc":"2.0","id":1,"method":false,"params":1}"#, Some(b"1"), b"-32600", METHOD)),
        ("duplicate in flight before params", (Setup::Flight, br#"{"jsonrpc":"2.0","id":1,"method":"ping","params":null}"#, Some(b"1"), b"-32600", FLIGHT)),
        ("params before era routing", (Setup::Empty, br#"{"jsonrpc":"2.0","id":1,"method":"tools/list","params":null}"#, Some(b"1"), b"-32602", PARAMS)),
        ("modern protocol before capabilities", (Setup::Empty, br#"{"jsonrpc":"2.0","id":1,"method":"server/discover","params":{"_meta":{"io.modelcontextprotocol/protocolVersion":false}}}"#, Some(b"1"), b"-32602", VERSION)),
        ("capabilities before version support", (Setup::Empty, br#"{"jsonrpc":"2.0","id":1,"method":"server/discover","params":{"_meta":{"io.modelcontextprotocol/protocolVersion":"1900-01-01","io.modelcontextprotocol/clientCapabilities":[]}}}"#, Some(b"1"), b"-32602", CAPABILITIES)),
        ("second initialize before legacy version", (Setup::Legacy, br#"{"jsonrpc":"2.0","id":1,"method":"initialize"}"#, Some(b"1"), b"-32600", b"Invalid Request: initialize was answered already")),
        ("initialize without protocolVersion", (Setup::Empty, br#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":1}}"#, Some(b"1"), b"-32602", LEGACY_VERSION)),
        ("missing protocol before cursor", (Setup::Empty, br#"{"jsonrpc":"2.0","id":1,"method":"tools/list","params":{"cursor":null}}"#, Some(b"1"), b"-32602", MISSING_VERSION)),
        ("unknown method before method-specific fields", (Setup::Legacy, br#"{"jsonrpc":"2.0","id":1,"method":"unknown","params":{"cursor":null}}"#, Some(b"1"), b"-32601", b"Method not found")),
        ("any cursor", (Setup::Legacy, br#"{"jsonrpc":"2.0","id":1,"method":"tools/list","params":{"cursor":null}}"#, Some(b"1"), b"-32602", CURSOR)),
        ("tool before arguments", (Setup::Legacy, br#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"unknown","arguments":null}}"#, Some(b"1"), b"-32602", TOOL)),
        ("arguments not an object", (Setup::Legacy, br#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"count","arguments":[]}}"#, Some(b"1"), b"-32602", ARGS)),
    ], |(start, line, id, code, message)| assert_eq!(setup(start).read_one(line), error(id, code, message)));
}

#[test]
fn unsupported_modern_version_precedes_method() {
    let line = br#"{"jsonrpc":"2.0","id":1,"method":"unknown","params":{"_meta":{"io.modelcontextprotocol/protocolVersion":"1900-01-01","io.modelcontextprotocol/clientCapabilities":{}}}}"#;
    let mut session = Session::new(BOUNDS);
    let expected = Box::from(b"{\"jsonrpc\":\"2.0\",\"id\":1,\"error\":{\"code\":-32022,\"message\":\"Unsupported protocol version\",\"data\":{\"supported\":[\"2026-07-28\"],\"requested\":\"1900-01-01\"}}}\n".as_slice());
    assert_eq!(session.read_one(line), Out::Write(expected));
}

#[test]
fn no_read_member_may_be_given_twice() {
    skein_rows::check([
        ("id (escaped key)", (Setup::Empty, br#"{"jsonrpc":"2.0","id":1,"\u0069d":1,"method":"ping"}"#.as_slice(), None, b"-32600".as_slice(), ID)),
        ("jsonrpc", (Setup::Empty, br#"{"jsonrpc":"2.0","id":1,"jsonrpc":"2.0","method":"ping"}"#, Some(b"1".as_slice()), b"-32600", JSONRPC)),
        ("method", (Setup::Empty, br#"{"jsonrpc":"2.0","id":1,"method":"ping","method":"ping"}"#, Some(b"1"), b"-32600", METHOD)),
        ("params", (Setup::Empty, br#"{"jsonrpc":"2.0","id":1,"method":"ping","params":{},"params":{}}"#, Some(b"1"), b"-32602", PARAMS)),
        ("_meta", (Setup::Empty, br#"{"jsonrpc":"2.0","id":1,"method":"ping","params":{"_meta":{},"_meta":{}}}"#, Some(b"1"), b"-32602", VERSION)),
        ("modern protocolVersion", (Setup::Legacy, br#"{"jsonrpc":"2.0","id":1,"method":"tools/list","params":{"_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28","io.modelcontextprotocol/protocolVersion":"2026-07-28","io.modelcontextprotocol/clientCapabilities":{}}}}"#, Some(b"1"), b"-32602", VERSION)),
        ("clientCapabilities", (Setup::Empty, br#"{"jsonrpc":"2.0","id":1,"method":"tools/list","params":{"_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28","io.modelcontextprotocol/clientCapabilities":{},"io.modelcontextprotocol/clientCapabilities":{}}}}"#, Some(b"1"), b"-32602", CAPABILITIES)),
        ("legacy protocolVersion", (Setup::Empty, br#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26","protocolVersion":"2025-03-26"}}"#, Some(b"1"), b"-32602", LEGACY_VERSION)),
        ("cursor", (Setup::Legacy, br#"{"jsonrpc":"2.0","id":1,"method":"tools/list","params":{"cursor":1,"cursor":1}}"#, Some(b"1"), b"-32602", CURSOR)),
        ("name", (Setup::Legacy, br#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"count","name":"count"}}"#, Some(b"1"), b"-32602", TOOL)),
        ("arguments", (Setup::Legacy, br#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"count","arguments":{},"arguments":{}}}"#, Some(b"1"), b"-32602", ARGS)),
    ], |(start, line, id, code, message)| assert_eq!(setup(start).read_one(line), error(id, code, message)));

    let mut session = setup(Setup::Legacy);
    let call = session.call(CALL_1, b"count", b"{}");
    session.silent(br#"{"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":1,"requestId":1}}"#);
    assert_eq!(session.read_one(CANCEL_1), Out::Cancel { call }, "the ambiguous cancel left the call alive");
}
