//! A conversation starts with its task's specification, not the cue in its first run
//! (temper/docs/design/client/ctl/tools-reads.md, 1).
use crate::{jig, root::CallStyle, tests::fixtures as f};
use jig_client::contract as c;
use jig_domain_core::test_access;
use serde_json::{Value, json};
use skein_lib::{List, Wall, bytes::find};

const REQUEST: &str = "Show me how the repository is laid out";
const CUE: &[u8] = b"Begin the work your brief describes.";
const REPLY: &[u8] = b"Hello from the local fake model.";
// Finding 20's first turn, with the person's cue and the assistant's reply.
const FIRST_TURN: c::TurnName = c::TurnName { attempt: 2, number: 1 };
const MESSAGES: u32 = 2;

fn activity(reply: &[u8], before: Option<c::Cursor>) -> c::ReadResult {
    let mut blocks = List::with_capacity(f::TURN_BLOCKS);
    blocks.push(c::Block::Text(f::document_text(reply).bytes)).expect("one reply block");
    let c::ReadResult::Value(c::ReadValue::Turn(mut archive)) = f::turn_blocks(blocks) else { panic!("turn fixture") };
    let c::TurnRead::Decoded(turn) = &mut archive.turn else { panic!("committed turn") };
    let mut cue = List::with_capacity(f::TURN_BLOCKS);
    cue.push(c::Block::Text(f::document_text(CUE).bytes)).expect("one cue block");
    let mut messages = List::with_capacity(MESSAGES);
    messages.push(c::Message { speaker: c::Speaker::Person, blocks: cue }).expect("person message");
    messages.push(turn.messages.get(0).expect("assistant message").clone()).expect("reply message");
    turn.messages = messages;

    let mut rows = List::with_capacity(f::PAGE_ROWS);
    rows.push(crate::tests::documents::turn(1, Wall::EPOCH, FIRST_TURN, archive.turn)).expect("one activity row");
    c::ReadResult::Value(c::ReadValue::Activity(Box::new(c::ActivityPage { cut: false, rows, before, after: None })))
}

fn chat(json: bool, limits: &jig::Limits, page: c::ReadResult) -> (f::Harness, u32) {
    chat_with_style(json, limits, page, CallStyle::Shell)
}

fn chat_with_style(json: bool, limits: &jig::Limits, page: c::ReadResult, style: CallStyle) -> (f::Harness, u32) {
    let argv = f::extended(f::CHAT_CALL, if json { &["--json"] } else { &[] });
    let (mut root, call) = f::read_call_with_style(argv.as_slice(), style);
    root.limits.tools = *limits;
    root.serve(call, page);
    root.deliver_chat_run(call);
    (root, call)
}

fn request(words: &[u8]) -> c::ReadResult {
    let mut task = f::goal(f::TASK, f::waiting_on_me());
    task.spec.specification.words = f::document_text(words);
    f::task_result(task)
}

fn shown(root: &mut f::Harness, call: u32) -> Box<[u8]> {
    let printed = root.answer(call).expect("one chat answer");
    assert_eq!(printed.status, 0, "{:?}", printed.stderr);
    printed.stdout
}

fn chat_with_request(json: bool, words: &[u8]) -> Box<[u8]> {
    let (mut root, call) = chat(json, &crate::limits::tools(), activity(REPLY, None));
    root.serve(call, request(words));
    shown(&mut root, call)
}

#[test]
fn chat_text_opens_with_asked_words_before_the_cue() {
    let text = chat_with_request(false, REQUEST.as_bytes());
    assert!(text.starts_with(b"asked: Show me how the repository is laid out\n"));
    let turn = find(&text, b"turn 2.1\n").expect("turn heading");
    let cue = find(&text, CUE).expect("cue kept in the turn");
    let reply = find(&text, REPLY).expect("assistant reply");
    assert!(turn < cue && cue < reply);
}

#[test]
fn chat_json_keeps_asked_words_beside_activity_and_run() {
    let text = chat_with_request(true, REQUEST.as_bytes());
    let value: Value = serde_json::from_slice(&text).expect("chat object");
    assert_eq!(value.get("asked"), Some(&json!({"words":REQUEST,"read_on":null})));
    assert!(value["activity"].is_object() && value["run"].is_object());
}

#[test]
fn a_chat_page_with_older_rows_omits_asked_words() {
    let mut limits = crate::limits::tools();
    // One row fills this window without reading the older page.
    limits.rows = f::PAGE_ROWS;
    for json in [false, true] {
        let (mut root, call) = chat(json, &limits, activity(REPLY, Some(f::cursor())));
        assert!(!root.reads.contains_key(&call), "no request read for a page with older rows");
        assert_unasked(json, &shown(&mut root, call));
    }
}

#[test]
fn a_chat_with_an_empty_specification_omits_asked_words() {
    for json in [false, true] {
        assert_unasked(json, &chat_with_request(json, b""));
    }
}

#[test]
fn a_missing_request_leaves_the_chat_page_readable() {
    for none in [c::ReadNone::Unknown, c::ReadNone::Refused] {
        for json in [false, true] {
            let (mut root, call) = chat(json, &crate::limits::tools(), activity(REPLY, None));
            root.serve(call, c::ReadResult::None(none));
            assert_unasked(json, &shown(&mut root, call));
        }
    }
}

fn assert_unasked(json: bool, stdout: &[u8]) {
    if json {
        let value: Value = serde_json::from_slice(stdout).expect("chat object");
        assert_eq!(value.get("asked"), Some(&Value::Null));
    } else {
        assert!(find(stdout, b"asked:").is_none(), "no asked line");
    }
    assert!(find(stdout, REPLY).is_some(), "the reply survives");
}

// The source fixture projects 128-byte chunks; a two-byte character starts
// at byte 259, one byte before the chosen part bound.
const UTF8_AT: usize = 259;
const TRAILER: &[u8] = "é and the rest of the specification".as_bytes();
const PART: u32 = 260;
const CHUNKS: [u64; 2] = [128, 256];
const CONTINUATION: &str = "task text 41 --field specification --from 259";

#[test]
fn cut_chat_asked_words_fill_through_the_first_omitted_byte() {
    let prefix = [b'x'; UTF8_AT];
    for json in [false, true] {
        let stdout = cut_chat_asked(json, CallStyle::Shell);
        assert!(find(&stdout, REPLY).is_some(), "cutting the request keeps the reply");
        if json {
            let value: Value = serde_json::from_slice(&stdout).expect("chat object");
            assert_eq!(value["asked"]["words"].as_str().expect("asked words").as_bytes(), prefix);
            assert_eq!(value["asked"]["read_on"].as_str(), Some(CONTINUATION));
        } else {
            let left = skein_lib::Decimal::of(skein_lib::len_u64(TRAILER.len()));
            let expected = skein_lib::bytes::concat(&[
                b"asked: ",
                &prefix,
                b"\n",
                left.as_bytes(),
                b" bytes left; read on with: ",
                CONTINUATION.as_bytes(),
                b"\n",
            ]);
            assert!(stdout.starts_with(&expected), "{stdout:?}");
        }
    }
}

#[test]
fn chat_asked_read_on_matches_in_text_and_json() {
    const CALL_COUNT: usize = 1;
    const CALL: &str = r#"read {"tool":"task text","arguments":{"task":41,"field":"specification","from":259}}"#;
    for json in [false, true] {
        let stdout = cut_chat_asked(json, CallStyle::Mcp);
        if json {
            let record: Value = serde_json::from_slice(&stdout).expect("chat record");
            assert_eq!(record["asked"]["read_on"], CALL);
        } else {
            let line = skein_lib::bytes::concat(&[b"bytes left; read on with: ", CALL.as_bytes(), b"\n"]);
            assert!(find(&stdout, &line).is_some());
        }
        super::mcp_calls::assert_printed_calls(&stdout, CALL_COUNT);
    }
}

fn cut_chat_asked(json: bool, style: CallStyle) -> Box<[u8]> {
    let prefix = [b'x'; UTF8_AT];
    let words = skein_lib::bytes::concat(&[&prefix, TRAILER]);
    let (engine, bounds, row) = f::source_task(&words);
    let core = test_access::core(&engine);
    let mut limits = crate::limits::tools();
    limits.part = PART;
    let (mut root, call) = chat_with_style(json, &limits, activity(REPLY, None), style);
    let mut task = f::source_summary(core, &bounds, &row);
    task.chip.task = f::TASK;
    root.serve(call, f::task_result(task));
    for from in CHUNKS {
        let (_, what) = root.reads.get(&call).expect("next specification read");
        assert_eq!(*what, c::Read::TaskText { task: f::TASK, field: c::TaskTextField::Specification, from });
        let mut chunk =
            f::source_chunk(core, &bounds, &row, jig_domain_core::reads::TaskTextField::Specification, from);
        chunk.task = f::TASK;
        root.serve(call, c::ReadResult::Value(c::ReadValue::TaskText(Box::new(chunk))));
    }
    shown(&mut root, call)
}

// Leave room for the cue, reply, and the renderer's structural allowance
// for continuations, but not for the entire request.
const SHORT_TEXT: u32 = 384;
const TEXT_REQUEST_BYTES: usize = 512;

#[test]
fn chat_text_cuts_the_request_before_cutting_a_reply() {
    let mut limits = crate::limits::tools();
    limits.text = SHORT_TEXT;
    let (mut root, call) = chat(false, &limits, activity(REPLY, None));
    root.serve(call, request(&[b'x'; TEXT_REQUEST_BYTES]));
    let stdout = shown(&mut root, call);
    let asked = stdout.strip_prefix(b"asked: ").expect("asked line first");
    let shown = find(asked, b"\n").expect("end of the asked line");
    assert!(shown < TEXT_REQUEST_BYTES);
    assert!(find(&stdout, &read_on(shown)).is_some());
    assert!(find(&stdout, REPLY).is_some(), "room kept for the reply");
    assert!(skein_lib::len_u64(stdout.len()) <= u64::from(SHORT_TEXT));
}

// There is room for activity and run plus some, but not all, of the
// request's six-byte JSON escapes.
const SHORT_RESULT: u64 = 1_200;
const ESCAPED_REQUEST_BYTES: usize = 200;

#[test]
fn chat_json_cuts_the_request_at_the_result_ceiling() {
    let mut limits = crate::limits::tools();
    limits.result_bytes = SHORT_RESULT;
    let (mut root, call) = chat(true, &limits, activity(REPLY, None));
    root.serve(call, request(&[0; ESCAPED_REQUEST_BYTES]));
    let stdout = shown(&mut root, call);
    let value: Value = serde_json::from_slice(&stdout).expect("bounded chat object");
    let asked = value["asked"]["words"].as_str().expect("asked words");
    assert!(!asked.is_empty() && asked.len() < ESCAPED_REQUEST_BYTES);
    assert_eq!(value["asked"]["read_on"].as_str().expect("continuation").as_bytes(), read_on(asked.len()).as_ref(),);
    assert!(find(&stdout, REPLY).is_some(), "room kept for the reply");
    assert!(skein_lib::len_u64(stdout.len()) <= SHORT_RESULT);
}

fn read_on(from: usize) -> Box<[u8]> {
    let offset = skein_lib::Decimal::of(skein_lib::len_u64(from));
    skein_lib::bytes::concat(&[b"task text 41 --field specification --from ", offset.as_bytes()])
}
