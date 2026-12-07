//! Batch admission, ordered replies and cancellation (skein/docs/design/net/mcp.md, 7, 9 and 12).

use alloc::boxed::Box;

use skein_lib::{List, bytes, usize_of};

use super::{
    BOUNDS, BUSY_BODY, Bounds, CALL_1, CALL_2, CANCEL_1, OK_BODY, Out, PING, Session, answer, modern, ping,
    refusals::{self, error},
    request, response,
};

const MAR: &[u8] = b"2025-03-26";
const PING_2: &[u8] = br#"{"jsonrpc":"2.0","id":2,"method":"ping"}"#;
const PING_REPLY: &[u8] = br#"{"jsonrpc":"2.0","id":1,"result":{}}"#;
const PING_2_REPLY: &[u8] = br#"{"jsonrpc":"2.0","id":2,"result":{}}"#;
const CANCEL_2: &[u8] = br#"{"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":2}}"#;
const INITIALIZED: &[u8] = br#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#;
pub(super) const INVALID: &[u8] = br#"{"jsonrpc":"2.0","error":{"code":-32600,"message":"Invalid Request"}}"#;
const DUPLICATE: &[u8] = br#"{"jsonrpc":"2.0","id":1,"error":{"code":-32600,"message":"Invalid Request: a request with this id is in flight"}}"#;
const INITIALIZED_ERROR: &[u8] =
    br#"{"jsonrpc":"2.0","id":2,"error":{"code":-32600,"message":"Invalid Request: initialize was answered already"}}"#;

pub(super) fn array(members: &[&[u8]]) -> Box<[u8]> {
    let mut parts = List::uncapped();
    parts.push(b"[".as_slice()).expect("opening bracket");
    let mut separator = b"".as_slice();
    for &member in members {
        parts.push(separator).expect("separator");
        parts.push(member).expect("member");
        separator = b",";
    }
    parts.push(b"]").expect("closing bracket");
    bytes::concat(parts.as_slice())
}

pub(super) fn batch_write(members: &[&[u8]]) -> Out {
    Out::Write(bytes::concat(&[&array(members), b"\n"]))
}

fn bare(line: &[u8]) -> &[u8] {
    line.strip_suffix(b"\n").expect("a response line includes the LF")
}

fn session(bounds: Bounds) -> Session {
    let mut session = Session::new(bounds);
    drop(session.settle(MAR));
    session
}

#[test]
fn arrays_are_refused_outside_the_march_revision() {
    skein_rows::check(
        [
            ("before initialize", None),
            ("November 2024", Some(b"2024-11-05".as_slice())),
            ("June 2025", Some(b"2025-06-18".as_slice())),
            ("November 2025", Some(b"2025-11-25".as_slice())),
        ],
        |version| {
            let mut session = Session::new(BOUNDS);
            if let Some(version) = version {
                drop(session.settle(version));
            }
            assert_eq!(session.read_one(&array(&[PING])), refusals::array());
        },
    );
}

#[test]
fn invalid_batch_sizes_are_refused_without_admitting_members() {
    // Five members is one past BOUNDS.batch; the first would start a call.
    let too_many = array(&[CALL_1, PING, PING, PING, PING]);
    skein_rows::check(
        [
            ("empty", (b"[]".as_slice(), b"Invalid Request: an empty batch".as_slice())),
            ("one over", (&*too_many, b"Invalid Request: the batch passed its bound")),
        ],
        |(line, message)| assert_eq!(session(BOUNDS).read_one(line), error(None, b"-32600", message)),
    );
}

#[test]
fn every_member_at_the_batch_bound_is_read() {
    // Four direct members is BOUNDS.batch. Inner values do not count as extra members.
    let mut session = session(BOUNDS);
    assert_eq!(
        session.read_one(&array(&[PING, b"[1,2,3]", b"null", &request(b"2", b"initialize", b"")])),
        batch_write(&[PING_REPLY, INVALID, INVALID, INITIALIZED_ERROR]),
    );
}

#[test]
fn notification_only_batches_are_silent() {
    session(BOUNDS).silent(&array(&[INITIALIZED, CANCEL_1, br#"{"jsonrpc":"2.0","method":false}"#]));
}

#[test]
fn a_cancelled_only_request_leaves_no_batch_reply() {
    let mut session = session(BOUNDS);
    session.read(&array(&[CALL_1, CANCEL_1, INITIALIZED]));
    let call = session.pop_call(b"count", b"{}");
    assert_eq!(session.one(), Out::Cancel { call });
    session.answer(call, answer(b"late"));
    assert_eq!(session.out.pop(), None, "no answer after cancellation in the same line");
    assert_eq!(session.read_one(PING), ping(b"1"), "the cancelled id is free");
}

#[test]
fn a_batch_reads_past_its_own_final_cancel() {
    let mut session = session(BOUNDS);
    session.read(&array(&[CALL_1, CANCEL_1, PING]));
    let call = session.pop_call(b"count", b"{}");
    assert_eq!(session.out.pop(), Some(Out::Cancel { call }));
    assert_eq!(session.one(), batch_write(&[PING_REPLY]));
}

#[test]
fn busy_and_duplicate_members_keep_their_reply_positions() {
    let mut session = session(Bounds { calls: 1, ..BOUNDS });
    let call = session.call(&array(&[CALL_1, PING, CALL_2]), b"count", b"{}");
    session.answer(call, answer(b"ok"));
    assert_eq!(
        session.one(),
        batch_write(&[bare(&response(b"1", OK_BODY)), DUPLICATE, bare(&response(b"2", BUSY_BODY))])
    );
}

#[test]
fn a_batch_refuses_an_id_in_flight_from_an_earlier_line() {
    let mut session = session(BOUNDS);
    let _call = session.call(CALL_1, b"count", b"{}");
    assert_eq!(session.read_one(&array(&[PING])), batch_write(&[DUPLICATE]));
}

#[test]
fn a_modern_request_in_a_batch_keeps_its_shape() {
    let mut session = session(BOUNDS);
    let discover = modern(b"2", b"server/discover", b"");
    let expected = br#"{"jsonrpc":"2.0","id":2,"result":{"resultType":"complete","supportedVersions":["2026-07-28"],"capabilities":{"tools":{}},"ttlMs":52,"cacheScope":"private","_meta":{"io.modelcontextprotocol/serverInfo":{"name":"test","version":"1"}}}}"#;
    assert_eq!(session.read_one(&array(&[PING, &discover])), batch_write(&[PING_REPLY, expected]));
}

#[test]
fn batch_framing_keeps_every_byte_at_the_answer_bound() {
    // The four calls fill BOUNDS.batch. Each reply's LF is included in its budget.
    const PREFIX: &[u8] = br#"{"jsonrpc":"2.0","id":1,"result":{"content":[{"type":"text","text":""#;
    const SUFFIX: &[u8] = b"\"}],\"isError\":false}}\n";
    let limit = usize_of(BOUNDS.answer_bytes);
    let fill =
        limit.checked_sub(PREFIX.len()).expect("room after prefix").checked_sub(SUFFIX.len()).expect("room for text");
    let mut text = bytes::zeroed(fill);
    text.fill(b'x');
    let mut session = session(Bounds { calls: BOUNDS.batch, ..BOUNDS });
    let third = request(b"3", b"tools/call", br#""name":"count""#);
    let fourth = request(b"4", b"tools/call", br#""name":"count""#);
    session.read(&array(&[CALL_1, CALL_2, &third, &fourth]));
    let first = session.pop_call(b"count", b"{}");
    let second = session.pop_call(b"count", b"{}");
    let third = session.pop_call(b"count", b"{}");
    let fourth = session.pop_call(b"count", b"{}");
    for call in [fourth, third, second] {
        session.answer(call, answer(&text));
        assert_eq!(session.out.pop(), None, "wait for the last answer");
    }
    session.answer(first, answer(&text));
    let body = bytes::concat(&[br#"{"content":[{"type":"text","text":""#, &text, br#""}],"isError":false}"#]);
    let members = [response(b"1", &body), response(b"2", &body), response(b"3", &body), response(b"4", &body)];
    let expected = batch_write(&members.each_ref().map(|line| bare(line)));
    let actual = session.one();
    assert_eq!(actual, expected);
    let Out::Write(line) = actual else { unreachable!("a complete batch writes a line") };
    let bound =
        limit.checked_mul(usize_of(BOUNDS.batch)).expect("the test batch fits").checked_add(2).expect("brackets");
    assert_eq!(line.len(), bound);
}

#[test]
fn pending_batches_complete_independently_in_either_order() {
    skein_rows::check([("first batch first", [0, 1]), ("second batch first", [1, 0])], |order| {
        let mut session = session(BOUNDS);
        let first = session.call(&array(&[CALL_1]), b"count", b"{}");
        let second = session.call(&array(&[PING_2, CALL_2]), b"count", b"{}");
        // Ping is answered immediately and does not hold its id in flight.
        let pending = [
            (first, batch_write(&[bare(&response(b"1", OK_BODY))])),
            (second, batch_write(&[PING_2_REPLY, bare(&response(b"2", OK_BODY))])),
        ];
        for index in order {
            let (call, expected) = pending.get(index).expect("a pending batch");
            session.answer(*call, answer(b"ok"));
            assert_eq!(&session.one(), expected);
        }
    });
}

#[test]
fn a_batch_can_cancel_two_older_batches_in_order() {
    let mut session = session(BOUNDS);
    let first = session.call(&array(&[CALL_1, PING_2]), b"count", b"{}");
    let second = session.call(&array(&[CALL_2, br#"{"jsonrpc":"2.0","id":3,"method":"ping"}"#]), b"count", b"{}");
    session.read(&array(&[CANCEL_1, CANCEL_2, PING]));
    assert_eq!(session.out.pop(), Some(Out::Cancel { call: first }));
    assert_eq!(session.out.pop(), Some(batch_write(&[PING_2_REPLY])));
    assert_eq!(session.out.pop(), Some(Out::Cancel { call: second }));
    assert_eq!(session.out.pop(), Some(batch_write(&[br#"{"jsonrpc":"2.0","id":3,"result":{}}"#])));
    assert_eq!(session.one(), batch_write(&[PING_REPLY]));
}

#[test]
fn ending_with_a_pending_batch_discards_its_replies() {
    let mut session = session(BOUNDS);
    let call = session.call(&array(&[CALL_1, PING_2]), b"count", b"{}");
    session.end();
    assert_eq!(session.one(), Out::Cancel { call });
    session.answer(call, answer(b"late"));
    assert_eq!(session.out.pop(), None, "no pending batch reply after end");
    session.silent(&array(&[PING]));
}
