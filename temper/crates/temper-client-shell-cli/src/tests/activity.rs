use super::fixtures::{Frame, chat::TASK};
use jig_client_protocol_wire::{self as w, Record as _};
use jig_client_test_records::{activity_rows, turn_line};
use serde_json::Value;
use skein_io::kernel::Exit;
use skein_lib::{List, Reader, Wall, Writer, bytes};
use smith_transcript as s;

const ATTEMPT: u64 = 44;
const CURSOR: &str = "1122";
const SUMMARY_ONLY: &str = "Consider the next step.";
const PRIVATE_MARKER: &str = "earlier private result marker";
const WORDS: &str = "Ordinary words.";
const TOOL: &str = "public_tool";
const OUTCOME: &str = "Ordinary result.";

fn replay(summary: &str) -> s::Replay {
    // Synthetic Responses replay, not an engine or provider response.
    let payload = serde_json::to_vec(&serde_json::json!({
        "type": "reasoning", "id": "rs_one", "encrypted_content": "cipher one",
        "summary": [{"type": "summary_text", "text": summary}],
    }))
    .expect("literal replay JSON");
    let header = [0, 1, 3]; // Replay version 1, Responses.
    let length = u32::try_from(payload.len()).expect("short replay").to_be_bytes();
    let mut envelope = Writer::new(header.len() + length.len() + payload.len());
    envelope.put(&header).expect("replay header");
    envelope.put(&length).expect("replay length");
    envelope.put(&payload).expect("replay payload");
    s::Replay { dialect: 3, bytes: envelope.finish() }
}

fn transcript(summary: &str, ordinary: bool) -> Box<[u8]> {
    let mut turn = s::decode_archived(&s::CEILINGS, &jig_client_test_records::full_turn()).expect("fixture turn");
    let replay = replay(summary);
    let id = b"call_public".as_slice();
    let blocks = if ordinary {
        List::from_boxed(Box::new([
            s::Block::Text(s::Text { text: WORDS.as_bytes().into(), replay: Some(replay) }),
            s::Block::Call(s::Call {
                id: id.into(),
                name: TOOL.as_bytes().into(),
                input: b"{}".as_slice().into(),
                replay: None,
            }),
        ]))
    } else {
        List::from_boxed(Box::new([s::Block::Opaque(s::Opaque { dialect: replay.dialect, bytes: replay.bytes })]))
    };
    turn.messages = List::with_capacity(2);
    turn.messages.push(s::Message { role: s::Role::Assistant, blocks }).expect("assistant message");
    if ordinary {
        let returned = s::Returned::Said(s::Said { text: OUTCOME.as_bytes().into(), error: false });
        let blocks = List::from_boxed(Box::new([s::Block::Result(s::ToolResult { id: id.into(), returned })]));
        turn.messages.push(s::Message { role: s::Role::User, blocks }).expect("tool outcome message");
    }
    turn.encode(&s::CEILINGS).expect("bounded activity turn")
}

fn activity(private: Option<&jig_protocol_engine_clients::Private>) -> w::ActivityPage {
    let first = turn_line(10, 0, 1, &transcript(SUMMARY_ONLY, false));
    let mut second = turn_line(11, 0, 2, &[]);
    let record = jig_domain_core_vocabulary::TurnRecord {
        opens_window: false,
        task: TASK,
        attempt: ATTEMPT,
        turn: 2,
        spent: 0,
        read: None,
        at: Wall::EPOCH,
        transcript: transcript(PRIVATE_MARKER, true),
    };
    second.decoded = Some(
        jig_protocol_engine_clients::translate::activity::archive(&record, private, &w::CEILINGS)
            .expect("engine archives the activity turn"),
    );
    let mut page = activity_rows(&[first, second]);
    page.before = Some(w::Cursor { value: Box::new([0x11, 0x22]) });
    page
}

fn read(mut frame: Frame, page: w::ActivityPage) -> Frame {
    frame.script_activity(page);
    frame.sign_in_then_deliver_me();
    assert_eq!(frame.exit(), Some(Exit::Code(0)), "{}", String::from_utf8_lossy(frame.stderr()));
    frame
}

fn direct(before: Option<&str>, json: bool) -> Frame {
    let task = TASK.to_string();
    let mut words = vec!["task", "activity", &task];
    if let Some(before) = before {
        words.extend(["--before", before]);
    }
    if json {
        words.push("--json");
    }
    Frame::read(&words)
}

fn machine(file: bool, input: &'static [u8]) -> Frame {
    let mut frame = Frame::read(&["--call", if file { "call.json" } else { "-" }, "--json"]);
    if file {
        frame.link = input;
    } else {
        frame.input = input;
    }
    frame
}

fn output(frame: &Frame) -> Value {
    serde_json::from_slice(frame.stdout()).expect("activity JSON")
}

fn blocks(page: &Value, row: usize, message: usize) -> &[Value] {
    page["rows"][row]["event"]["owner"]["decoded"]["turn"]["decoded"]["messages"][message]["blocks"]
        .as_array()
        .expect("committed blocks")
}

#[test]
fn direct_activity_json_selects_thinking_without_changing_wire_reads() {
    const TAIL: &[u8] = br#"{"tool":"task activity","arguments":{"task":7}}"#;
    const EARLIER: &[u8] = br#"{"tool":"task activity","arguments":{"task":7,"before":"1122"}}"#;
    let page = activity(None);
    for (before, token, call) in [(None, None, TAIL), (Some(CURSOR), page.before.clone(), EARLIER)] {
        let shown = read(direct(before, true), page.clone());
        let printed = output(&shown);
        assert_eq!(printed["rows"].as_array().expect("whole rows").len(), 2);
        assert_eq!(blocks(&printed, 0, 0)[0]["thinking"], SUMMARY_ONLY);
        assert!(blocks(&printed, 0, 0)[1].get("opaque").is_some(), "whole turn keeps opaque metadata");
        let mixed = blocks(&printed, 1, 0);
        assert_eq!(mixed[0]["thinking"], PRIVATE_MARKER);
        assert_eq!(mixed[1]["text"]["text"], WORDS);
        assert_eq!(mixed[2]["call"]["tool"], TOOL);
        assert_eq!(mixed[2]["call"]["outcome"]["text"], OUTCOME);
        assert_eq!(blocks(&printed, 1, 1)[0]["result"]["call"], mixed[2]["call"]["number"]);
        assert_eq!(
            w::Read::decode(&w::CEILINGS, &mut Reader::new(shown.activity_request())).expect("wire read"),
            w::Read::Activity(w::ReadActivity { task: TASK, before: token }),
        );
        let plain = read(direct(before, false), page.clone());
        assert_eq!(plain.activity_request(), shown.activity_request());
        assert!(bytes::find(plain.stdout(), SUMMARY_ONLY.as_bytes()).is_none());
        assert!(bytes::find(plain.stdout(), PRIVATE_MARKER.as_bytes()).is_none());
        for file in [false, true] {
            let called = read(machine(file, call), page.clone());
            assert_eq!(called.activity_request(), shown.activity_request());
            let printed = output(&called);
            assert_eq!(blocks(&printed, 1, 0)[0]["text"]["text"], WORDS);
            assert!(bytes::find(called.stdout(), SUMMARY_ONLY.as_bytes()).is_none());
            assert!(bytes::find(called.stdout(), PRIVATE_MARKER.as_bytes()).is_none());
        }
    }
}

#[test]
fn activity_json_never_recovers_a_withheld_replay_echo() {
    let private = jig_protocol_engine_clients::Private {
        title: Box::new([]),
        tools: List::from_boxed(Box::new([b"read".as_slice().into()])),
    };
    let allowed = read(direct(None, true), activity(None));
    let withheld = read(direct(None, true), activity(Some(&private)));
    let allowed = output(&allowed);
    let scrubbed = output(&withheld);
    assert_eq!(blocks(&allowed, 1, 0)[0]["thinking"], PRIVATE_MARKER);
    assert_eq!(blocks(&scrubbed, 0, 0)[0]["thinking"], SUMMARY_ONLY, "the opt-in remains on");
    assert_eq!(blocks(&allowed, 1, 0).get(1..).expect("ordinary blocks"), blocks(&scrubbed, 1, 0));
    assert_eq!(blocks(&allowed, 1, 1), blocks(&scrubbed, 1, 1));
    assert!(bytes::find(withheld.stdout(), PRIVATE_MARKER.as_bytes()).is_none());
}
