mod thinking;

use crate::tests::fixtures;
use jig_client::{
    Readout,
    contract::{ReadNone, ReadResult, ReadValue},
};
#[test]
fn a_turn_past_the_read_bound_exits_0() {
    let mut root = fixtures::signed_in(fixtures::PARTY);
    let call = root.submit(fixtures::TURN_CALL);
    root.serve(call, fixtures::turn_too_large(fixtures::TURN_TOO_LARGE));
    let printed = root.answer(call).expect("sized answer");
    assert_eq!(printed.status, 0);
    fixtures::check_golden("turn_limit", &printed.stdout);
}
#[test]
fn a_large_page_turn_prints_its_read_call() {
    let printed = fixtures::read_answer(fixtures::ACTIVITY_CALL, fixtures::activity_too_large());
    assert_eq!(printed.stdout, fixtures::appended(
        b"brief: task text 41 --field specification --from 0\ninstructions: task text 41 --field instructions --from 0\n",
        &fixtures::golden("activity_turn")));
}
#[test]
fn activity_calls_a_now_write_a_status_update_in_text_only() {
    use jig_client::contract as c;
    use skein_lib::{List, Wall, bytes};

    let line = c::Text::new(b"Waiting for CI".as_slice().into(), 512).expect("bounded headline");
    let page = ReadResult::Value(ReadValue::Activity(Box::new(c::ActivityPage {
        cut: false,
        rows: List::from_boxed(Box::new([c::DecodedActivityLine {
            source: Box::new(c::ActivityLine {
                task: fixtures::TASK,
                position: 1,
                at: Wall::EPOCH,
                line: c::Activity::NowWritten { attempt: 3, line },
            }),
            decoded: None,
        }])),
        before: None,
        after: None,
    })));
    let printed = fixtures::read_answer(fixtures::ACTIVITY_CALL, page.clone());
    assert_eq!(printed.status, 0);
    assert!(bytes::find(&printed.stdout, b"Updated its status: Waiting for CI\n").is_some(), "{printed:?}");
    let argv = fixtures::extended(fixtures::ACTIVITY_CALL, &["--json"]);
    let printed = fixtures::read_answer(argv.as_slice(), page);
    assert_eq!(printed.status, 0);
    assert!(bytes::find(&printed.stdout, br#""now_written":{"attempt":3,"line":"Waiting for CI"}"#).is_some());
}
#[test]
fn a_page_turn_that_fits_prints_whole() {
    // The supplied answer kind adds no words to the text form.
    let printed = fixtures::read_answer(fixtures::ACTIVITY_CALL, activity_with_turn(fixtures::turn_call(None)));
    assert_eq!(printed.status, 0);
    assert_eq!(
        printed.stdout.as_ref(),
        b"brief: task text 41 --field specification --from 0\ninstructions: task text 41 --field instructions --from 0\nturn 3.7\ncall 2 \xc2\xb7 read\nrequest\nreply\nresult 2 \xc2\xb7 failed\nsummary\nno more\n"
    );
    assert!(skein_lib::bytes::find(&printed.stdout, b"read with:").is_none());
}
#[test]
fn activity_and_chat_json_print_call_answer_kinds() {
    use jig_client::contract as c;
    use skein_lib::List;

    const BLOCKS: u32 = 3; // Two calls and one result.
    let mut blocks = List::with_capacity(BLOCKS);
    for (number, outcome, failed, answer) in
        [(1, Some(note_text(b"job missing")), true, Some(b"unknown_job".as_slice())), (2, None, false, None)]
    {
        blocks
            .push(c::Block::Call(c::Call {
                number,
                tool: note_text(b"job"),
                input: note_text(b"{}"),
                outcome,
                failed,
                answer,
                objects: List::with_capacity(0),
                parts: List::with_capacity(0),
            }))
            .expect("supplied call");
    }
    blocks
        .push(c::Block::Result { call: 1, summary: note_text(b"job missing"), failed: true })
        .expect("result of the first call");
    let page = activity_with_turn(fixtures::turn_blocks(blocks));
    let argv = fixtures::extended(fixtures::ACTIVITY_CALL, &["--json"]);
    let activity = fixtures::read_answer(argv.as_slice(), page.clone());
    let chat = chat_json(page);
    for (command, printed, answered, unanswered) in [
        (
            "task activity",
            activity,
            br#""failed":true,"answer":"unknown_job","objects":"#.as_slice(),
            br#""outcome":null,"failed":false,"answer":null,"objects":"#.as_slice(),
        ),
        (
            "chat show",
            chat,
            br#""number":1,"tool":"job","input":null,"outcome":null,"failed":true,"answer":"unknown_job""#,
            br#""number":2,"tool":"job","input":null,"outcome":null,"failed":false,"answer":null"#,
        ),
    ] {
        assert_eq!(printed.status, 0, "{command}");
        assert!(fixtures::json_has(&printed, answered), "{command}: missing the known answer kind");
        assert!(fixtures::json_has(&printed, unanswered), "{command}: missing the null answer kind");
    }
}

#[test]
fn whole_note_turns_and_activity_print_the_acknowledgments_and_replies() {
    use jig_client::contract as c;
    use skein_lib::{List, bytes};

    let cases = [
        (
            1,
            ["task", "turn", "41", "1.1"],
            b"turn 1.1\n".as_slice(),
            "Note 1 revision 1 written · 29 lines".as_bytes(),
            b"I wrote an Away mode draft with its purpose, return flow and open questions.".as_slice(),
        ),
        (
            2,
            ["task", "turn", "41", "2.1"],
            b"turn 2.1\n".as_slice(),
            "Note 1 revision 2 written · +7 −0 · line 14 · 36 lines".as_bytes(),
            b"I added how a running goal continues and waits for your decisions.".as_slice(),
        ),
    ];
    let mut rows = List::with_capacity(4); // A tool turn and a reply for each attempt.
    for (attempt, argv, header, acknowledgment, reply) in cases {
        let mut blocks = List::with_capacity(fixtures::CALL_RESULT_BLOCKS);
        blocks
            .push(c::Block::Call(c::Call {
                number: 1,
                tool: note_text(b"note"),
                input: note_text(b"{}"),
                outcome: Some(note_text(acknowledgment)),
                failed: false,
                answer: None,
                objects: List::with_capacity(0),
                parts: List::with_capacity(0),
            }))
            .expect("note call");
        blocks
            .push(c::Block::Result { call: 1, summary: note_text(acknowledgment), failed: false })
            .expect("note result");
        let ReadResult::Value(ReadValue::Turn(mut turn)) = fixtures::turn_blocks(blocks) else { panic!("note turn") };
        turn.name = c::TurnName { attempt, number: 1 };
        let printed = fixtures::read_answer(&argv, ReadResult::Value(ReadValue::Turn(turn.clone())));
        assert_eq!(printed.status, 0);
        assert!(printed.stdout.starts_with(header));
        assert!(printed.stdout.ends_with(&whole_line(acknowledgment)));
        let position = attempt.checked_mul(2).expect("two turns per attempt");
        rows.push(crate::tests::documents::turn(
            position.checked_sub(1).expect("note position"),
            turn.at,
            turn.name,
            turn.turn,
        ))
        .expect("activity's note turn");

        let mut blocks = List::with_capacity(1);
        blocks.push(c::Block::Text(note_text(reply))).expect("reply block");
        let ReadResult::Value(ReadValue::Turn(turn)) = fixtures::turn_blocks(blocks) else { panic!("reply turn") };
        rows.push(crate::tests::documents::turn(position, turn.at, c::TurnName { attempt, number: 2 }, turn.turn))
            .expect("activity's reply turn");
    }
    let printed = fixtures::read_answer(
        fixtures::ACTIVITY_CALL,
        ReadResult::Value(ReadValue::Activity(Box::new(c::ActivityPage {
            cut: false,
            rows,
            before: None,
            after: None,
        }))),
    );
    assert_eq!(printed.status, 0);
    for (_, _, _, _, reply) in cases {
        assert!(bytes::find(&printed.stdout, &whole_line(reply)).is_some());
    }
}

fn note_text(words: &[u8]) -> jig_client::contract::Text {
    jig_client::contract::Text::new(words.into(), crate::limits::CLIENT_TEXT).expect("note text")
}

fn whole_line(words: &[u8]) -> Box<[u8]> {
    fixtures::appended(&fixtures::appended(b"\n", words), b"\n")
}

#[test]
fn a_turn_part_is_cut_with_its_continuation() {
    let printed = fixtures::read_answer(fixtures::TURN_CALL, fixtures::turn_text(fixtures::LONG_PART));
    fixtures::check_golden("turn_part", &printed.stdout);
}
#[test]
fn a_turn_part_at_the_bound_is_complete() {
    let printed = fixtures::read_answer(fixtures::TURN_CALL, fixtures::turn_text(fixtures::PART_SIZE));
    fixtures::check_golden("turn_part_complete", &printed.stdout);
}
#[test]
fn a_turn_continuation_starts_at_its_byte_offset() {
    let printed = fixtures::read_answer(fixtures::TURN_NEXT_CALL, fixtures::turn_text(fixtures::LONG_PART));
    fixtures::check_golden("turn_part_next", &printed.stdout);
}
#[test]
#[expect(clippy::disallowed_methods, reason = "the step table inspects rendered UTF-8 lines")]
fn a_part_read_says_its_cut_first() {
    let mut failures = skein_lib::List::with_capacity(5); // Five part/control rows (client/ctl/testing.md, 1).
    for (argv, turn, first, last, uncut) in [
        (
            fixtures::TURN_PART_CALL,
            fixtures::turn_text(fixtures::LONG_PART),
            "part 1 page 1 of 2 holds 65536 bytes; 1 bytes left; read on with: task turn 41 3.7 --part 1 --from 65536",
            Some("1 bytes left; read on with: task turn 41 3.7 --part 1 --from 65536"),
            false,
        ),
        (
            fixtures::TURN_NEXT_CALL,
            fixtures::turn_text(fixtures::LONG_PART),
            "part 1 page 2 of 2 holds 1 bytes; no more",
            Some("no more"),
            false,
        ),
        (fixtures::TURN_PART_CALL, fixtures::turn_text(fixtures::PART_SIZE), "turn 3.7", None, true),
        (
            fixtures::TURN_OUTCOME_CALL,
            fixtures::turn_call(None),
            "part 2 page 2 of 2 holds 3 bytes; no more",
            Some("no more"),
            false,
        ),
        (fixtures::TURN_CALL, fixtures::turn_text(fixtures::LONG_PART), "turn 3.7", None, true),
    ] {
        let printed = fixtures::read_answer(argv, turn);
        let stdout = core::str::from_utf8(&printed.stdout).unwrap();
        let last_matches = match last {
            Some(line) => stdout.lines().last() == Some(line),
            None => true,
        };
        let correct = printed.status == 0
            && stdout.lines().next() == Some(first)
            && last_matches
            && (!uncut || !stdout.contains(" page "));
        if !correct {
            failures.push((argv, Box::<str>::from(stdout.lines().next().unwrap_or("")))).unwrap();
        }
    }
    assert!(failures.is_empty(), "cut part positions: {failures:?}");
}

#[test]
fn client_document_limits_exit_1() {
    for readout in [Readout::Limit, Readout::Jig(ReadResult::None(ReadNone::TooLarge { bytes: fixtures::TOO_LARGE }))] {
        let (mut root, call) = fixtures::read_call(fixtures::TASK_CALL);
        root.serve_readout(call, readout);
        assert_eq!(root.answer(call).expect("limit answered").status, 1);
    }
}
#[test]
fn chat_prints_only_the_hosts_provisional_text() {
    let (mut root, call) = fixtures::read_call(fixtures::CHAT_CALL);
    root.serve(call, fixtures::activity_too_large());
    root.deliver_chat_run(call);
    let task = fixtures::goal(fixtures::TASK, fixtures::waiting_on_me());
    root.serve(call, fixtures::task_result(task));
    assert_eq!(
        root.answer(call).expect("chat answered").stdout,
        fixtures::appended(
            b"asked: Add a /health endpoint that reports the store's state\n",
            &fixtures::golden("activity_turn"),
        ),
    );
}

#[test]
fn chat_show_json_keeps_the_committed_reply() {
    const WORDS: &[u8] = b"I have asked the work to wait for your go-ahead.";
    use jig_client::contract as c;
    let mut blocks = skein_lib::List::with_capacity(1);
    blocks.push(c::Block::Text(c::Text::new(WORDS.into(), 64).expect("reply fits"))).expect("one reply");
    let printed = chat_json(activity_with_turn(fixtures::turn_blocks(blocks)));
    assert_eq!(printed.status, 0);
    assert!(skein_lib::bytes::find(&printed.stdout, WORDS).is_some(), "JSON carries the committed reply");
}

fn activity_with_turn(value: ReadResult) -> ReadResult {
    use jig_client::contract::ActivityPage;

    let ReadResult::Value(ReadValue::Turn(turn)) = value else { panic!("decoded turn") };
    let mut rows = skein_lib::List::with_capacity(1);
    rows.push(crate::tests::documents::turn(1, turn.at, turn.name, turn.turn)).expect("one committed turn");
    ReadResult::Value(ReadValue::Activity(Box::new(ActivityPage { cut: false, rows, before: None, after: None })))
}

fn chat_json(page: ReadResult) -> crate::jig::Printed {
    let argv = fixtures::extended(fixtures::CHAT_CALL, &["--json"]);
    let (mut root, call) = fixtures::read_call(argv.as_slice());
    root.serve(call, page);
    root.deliver_chat_run(call);
    root.omit_chat_request(call);
    root.answer(call).expect("chat shown")
}

#[test]
fn a_run_closes_its_watch_at_its_first_delivery() {
    let (mut root, call) = fixtures::read_call(fixtures::RUN_CALL);
    root.deliver_run(fixtures::no_provisional());
    assert_eq!(root.closed.len(), fixtures::PAGE_ROWS);
    let _printed = root.answer(call).expect("run answered");
}

#[test]
fn a_turn_prints_its_supplied_blocks() {
    let printed = fixtures::read_answer(fixtures::TURN_CALL, fixtures::turn_call(None));
    assert_eq!(printed.stdout, fixtures::golden("turn_call"));
}
#[test]
fn a_path_is_never_cut() {
    let printed = fixtures::read_answer(fixtures::TURN_CALL, fixtures::turn_call(Some(fixtures::long_path())));
    fixtures::check_golden("turn_path", &printed.stdout);
}
#[test]
fn a_json_turn_part_carries_its_continuation() {
    let printed = fixtures::read_answer(fixtures::TURN_JSON_CALL, fixtures::turn_text(fixtures::LONG_PART));
    fixtures::check_golden("turn_part_json", &printed.stdout);
}

#[test]
fn run_prints_the_hosts_provisional_text() {
    let (mut root, call) = fixtures::read_call(fixtures::RUN_CALL);
    root.deliver_run(fixtures::provisional());
    assert_eq!(root.answer(call).expect("run answered").stdout, fixtures::golden("run_provisional"));
}

#[test]
fn a_document_sized_turn_prints_escaped_tool_names_with_the_shipped_limits() {
    use crate::limits;
    use jig_client::contract as c;
    use skein_lib::List;

    // Leave 256 bytes per call for its source framing. Each retained tool
    // name fits CLIENT_TEXT; together their six-byte NUL escapes pass ask_bytes.
    let tool_bytes = limits::CLIENT_TEXT.checked_sub(256).expect("room for call framing");
    let mut blocks = List::with_capacity(limits::ROWS);
    for number in 0..limits::ROWS {
        blocks
            .push(c::Block::Call(c::Call {
                number: u64::from(number),
                tool: c::Text::new(fixtures::maximally_escaped_json_text(tool_bytes), limits::CLIENT_TEXT)
                    .expect("tool within shipped text bound"),
                input: c::Text::new(Box::default(), limits::CLIENT_TEXT).expect("empty input"),
                outcome: None,
                failed: false,
                answer: None,
                objects: List::with_capacity(0),
                parts: List::with_capacity(0),
            }))
            .expect("calls within shipped block bound");
    }
    let printed = fixtures::read_answer(
        &["task", "turn", fixtures::TASK_CALL[2], "3.7", "--json"],
        fixtures::turn_blocks(blocks),
    );

    assert_eq!(printed.status, 0, "{:?}", printed.stderr);
    let escaped = tool_bytes.checked_mul(limits::ROWS).expect("bounded document");
    assert_eq!(fixtures::occurrences(&printed.stdout, br"\u0000"), usize::try_from(escaped).expect("count fits"));
}

#[test]
fn supplied_system_words_print_in_text_and_json() {
    use jig_client::contract as c;
    let supplied = b"Selected instructions and supplied brief";
    for (call, json) in [(fixtures::TURN_CALL, false), (fixtures::TURN_JSON_CALL, true)] {
        let mut blocks = skein_lib::List::with_capacity(1);
        blocks
            .push(c::Block::Text(c::Text::new(supplied.as_slice().into(), 128).expect("supplied words")))
            .expect("block");
        let mut value = fixtures::turn_blocks(blocks);
        let ReadResult::Value(ReadValue::Turn(turn)) = &mut value else { panic!("archived turn") };
        let c::TurnRead::Decoded(turn) = &mut turn.turn else { panic!("decoded turn") };
        turn.messages.get_mut(0).expect("supplied message").speaker = c::Speaker::System;
        let printed = fixtures::read_answer(call, value);
        assert_eq!(printed.status, 0);
        assert!(skein_lib::bytes::find(&printed.stdout, supplied).is_some());
        if json {
            assert!(skein_lib::bytes::find(&printed.stdout, br#""speaker":"system""#).is_some());
        }
    }
}

#[test]
fn invalid_run_ends_print_their_reason() {
    use jig_client::contract::{self as c, HoldFailure as Class, InvalidReason as Reason};
    use skein_lib::bytes;
    const TASK: u64 = 41;
    let json_call = fixtures::extended(fixtures::ACTIVITY_CALL, &["--json"]);
    for (class, invalid_reason, unreadable, text, failed) in [
        (
            Class::Invalid,
            Some(Reason::Form),
            None,
            b"run 3 ended: its result broke its contract (form)\n".as_slice(),
            br#""failed":{"class":"invalid","invalid_reason":"form"}"#.as_slice(),
        ),
        (
            Class::Invalid,
            Some(Reason::Verdict),
            None,
            b"run 3 ended: its result broke its contract (verdict)\n",
            br#""failed":{"class":"invalid","invalid_reason":"verdict"}"#,
        ),
        (
            Class::Invalid,
            Some(Reason::Words),
            None,
            b"run 3 ended: its result broke its contract (words)\n",
            br#""failed":{"class":"invalid","invalid_reason":"words"}"#,
        ),
        (
            Class::Invalid,
            Some(Reason::Change),
            None,
            b"run 3 ended: its result broke its contract (change)\n",
            br#""failed":{"class":"invalid","invalid_reason":"change"}"#,
        ),
        (
            Class::Invalid,
            Some(Reason::Followups),
            None,
            b"run 3 ended: its result broke its contract (followups)\n",
            br#""failed":{"class":"invalid","invalid_reason":"followups"}"#,
        ),
        (
            Class::Invalid,
            Some(Reason::UnreadableResult),
            None,
            b"run 3 ended: its result couldn't be read\n",
            br#""failed":{"class":"invalid","invalid_reason":"unreadable result"}"#,
        ),
        (
            Class::Invalid,
            Some(Reason::UnreadableResult),
            Some("WHY".into()),
            b"run 3 ended: its result couldn't be read: WHY\n",
            br#""failed":{"class":"invalid","invalid_reason":"unreadable result","unreadable":"WHY"}"#,
        ),
        (Class::Lost, None, None, b"run 3 ended\n", br#""failed":{"class":"lost"}"#),
    ] {
        let mut rows = skein_lib::List::with_capacity(1);
        rows.push(c::DecodedActivityLine {
            source: Box::new(c::ActivityLine {
                task: TASK,
                position: 1,
                at: skein_lib::Wall::EPOCH,
                line: c::Activity::RunEnded {
                    attempt: 3,
                    end: c::RunEnd::Failed { class, invalid_reason, unreadable },
                    spent: 0,
                    bound: None,
                    cut: skein_lib::List::with_capacity(0),
                },
            }),
            decoded: None,
        })
        .expect("one run end");
        let page = ReadResult::Value(ReadValue::Activity(Box::new(c::ActivityPage {
            cut: false,
            rows,
            before: None,
            after: None,
        })));
        let printed = fixtures::read_answer(fixtures::ACTIVITY_CALL, page.clone());
        assert_eq!(printed.status, 0);
        assert!(bytes::find(&printed.stdout, text).is_some(), "{invalid_reason:?}: {:?}", printed.stdout);
        let json = fixtures::read_answer(json_call.as_slice(), page);
        assert!(bytes::find(&json.stdout, failed).is_some(), "{invalid_reason:?}: {:?}", json.stdout);
    }
}

#[test]
fn a_cut_turn_part_prints_the_same_mcp_read_in_both_forms() {
    const CALL: &str = r#"read {"tool":"task turn","arguments":{"task":41,"turn":"3.7","part":1,"from":65536}}"#;
    for (json, copies) in [(false, 2), (true, 1)] {
        // Text repeats its continuation before and after the part.
        let argv = fixtures::extended(fixtures::TURN_PART_CALL, if json { &["--json"] } else { &[] });
        let (mut root, call) = fixtures::read_call_with_style(argv.as_slice(), crate::root::CallStyle::Mcp);
        root.serve(call, fixtures::turn_text(fixtures::LONG_PART));
        let answer = root.answer(call).expect("cut turn answered");
        if json {
            let record: serde_json::Value = serde_json::from_slice(&answer.stdout).expect("turn record");
            assert_eq!(record["turn"]["decoded"]["messages"][0]["blocks"][0]["text"]["read_on"], CALL);
        } else {
            let expected = fixtures::appended(b"1 bytes left; read on with: ", CALL.as_bytes());
            let expected = fixtures::appended(&expected, b"\n");
            assert!(answer.stdout.ends_with(&expected), "turn continuation");
        }
        super::mcp_calls::assert_printed_calls(&answer.stdout, copies);
    }
}

#[test]
fn activity_offers_a_large_turn_and_its_source_as_mcp_reads() {
    const CALL_COUNT: usize = 3; // Brief, instructions and standalone turn.
    const CALLS: &str = r#"brief: read {"tool":"task text","arguments":{"task":41,"field":"specification","from":0}}
instructions: read {"tool":"task text","arguments":{"task":41,"field":"instructions","from":0}}
turn 3.7 · 1025 KB · read with: read {"tool":"task turn","arguments":{"task":41,"turn":"3.7"}}
no more
"#;
    let (mut root, call) = fixtures::read_call_with_style(fixtures::ACTIVITY_CALL, crate::root::CallStyle::Mcp);
    root.serve(call, fixtures::activity_too_large());
    let answer = root.answer(call).expect("activity answered");
    assert_eq!(answer.stdout.as_ref(), CALLS.as_bytes());
    super::mcp_calls::assert_printed_calls(&answer.stdout, CALL_COUNT);
}
