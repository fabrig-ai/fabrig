use super::{Client, Era, Frame, LONG_WAIT_SECS, Value, WAIT_MOST, chat_call, json, me_call, task_wait};
use crate::tests::fixtures::small_store;
use skein_lib::Duration;
use temper_client_tools::limits::{MCP_ACTS, MCP_LINE_BYTES, MCP_STARTS, MCP_WAITS};

const START_WINDOW: Duration = Duration::from_secs(1); // mcp.md, 9: starts in any second.
const HELP: &str = "help";
const READ: &str = "read";
const ACT: &str = "act";
type ToolCall<'a> = (&'a str, &'a Value);
type BoundCase<'a> = (&'a [ToolCall<'a>], ToolCall<'a>, &'a str);

fn assert_refusal(client: &mut Client, id: u64, line: &str) {
    let answer = client.answer(id);
    assert!(answer.is_error);
    assert_eq!(answer.text, line);
    assert_eq!(answer.structured, None);
}

fn assert_later_read(client: &mut Client, id: u64) {
    client.call(Era::Modern, id, READ, &me_call());
    let answer = client.answer(id);
    assert!(!answer.is_error, "{}", answer.text);
    assert_eq!(answer.structured.expect("me record")["party"]["number"], 7);
    assert_eq!(client.next_line(), None);
    client.end();
}

#[test]
fn full_call_classes_refuse_and_leave_the_reader_open() {
    let help = json!({"tool": "me"});
    let wait = task_wait(LONG_WAIT_SECS);
    let act = chat_call();
    let rows: &[BoundCase<'_>] = &[
        (
            &[(READ, &wait), (READ, &wait), (ACT, &act), (ACT, &act)],
            (HELP, &help),
            "at most 4 calls run at once; call again when one has answered",
        ),
        (
            &[(READ, &wait); MCP_WAITS as usize],
            (READ, &wait),
            "at most 2 waits run at once; call again when one has answered",
        ),
        (
            &[(ACT, &act); MCP_ACTS as usize],
            (ACT, &act),
            "at most 2 acts run at once; call again when one has answered",
        ),
    ];
    for (held, (tool, arguments), line) in rows {
        let mut client = Client::with_engine(Frame::act_with(small_store(&[])), WAIT_MOST);
        client.engine.hold_stores = Some(()); // The first act holds the lock; the second waits for it.
        for (number, (tool, arguments)) in (1..).zip(*held) {
            client.call(Era::Modern, number, tool, arguments);
        }
        assert_eq!(client.next_line(), None, "the calls at the bound are all live: {line}");
        let refused = u64::try_from(held.len()).expect("calls at the bound") + 1;
        client.call(Era::Modern, refused, tool, arguments);
        assert_refusal(&mut client, refused, line);

        // This legacy ping needs neither a tool slot nor a settled revision.
        client.request(Era::Legacy, refused + 1, "ping", json!({}));
        assert_eq!(client.next_line(), Some(json!({"jsonrpc": "2.0", "id": refused + 1, "result": {}})));
        for number in 1..refused {
            client.cancel(number);
        }
        client.engine.allow_store();
        client.run();
        client.advance(START_WINDOW);
        assert_later_read(&mut client, refused + 2);
    }
}

#[test]
fn a_fifth_start_is_refused_until_the_second_elapses() {
    let mut client = Client::new(WAIT_MOST);
    let help = json!({"tool": "me"});
    for id in 1..=u64::from(MCP_STARTS) {
        client.call(Era::Modern, id, HELP, &help);
        assert!(!client.answer(id).is_error);
    }
    let refused = u64::from(MCP_STARTS) + 1;
    client.call(Era::Modern, refused, HELP, &help);
    assert_refusal(&mut client, refused, "at most 4 calls start in a second; call again");
    client.advance(START_WINDOW);
    assert_later_read(&mut client, refused + 1);
}

fn padded_ping(id: u64, line_bytes: usize, input: &mut Vec<u8>) {
    let at = input.len();
    serde_json::to_writer(&mut *input, &json!({"jsonrpc": "2.0", "id": id, "method": "ping"})).expect("ping");
    input.resize(at + line_bytes, b' ');
    input.push(b'\n');
}

#[test]
fn a_line_one_byte_over_the_bound_does_not_eat_the_next() {
    let mut client = Client::new(WAIT_MOST);
    let mut input = Vec::new();
    let bound = usize::try_from(MCP_LINE_BYTES).expect("line size");
    padded_ping(1, bound, &mut input);
    padded_ping(2, bound + 1, &mut input);
    input.extend_from_slice(b"{\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"ping\"}\n");
    client.send_bytes(&input);
    assert_eq!(client.next_line(), Some(json!({"jsonrpc": "2.0", "id": 1, "result": {}})));
    assert_eq!(
        client.next_line(),
        Some(json!({
            "jsonrpc": "2.0", "error": {"code": -32600, "message": "Invalid Request: the line passed its bound"},
        }))
    );
    assert_eq!(client.next_line(), Some(json!({"jsonrpc": "2.0", "id": 3, "result": {}})));
    assert_later_read(&mut client, 4);
}
