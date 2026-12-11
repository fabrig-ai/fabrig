use super::*;
use smith_transcript::Record;

mod answers;
mod thinking;
mod withhold;

const DIALECT: u32 = 3;
use smith::{Block as SBlock, CEILINGS};

fn limits() -> Limits {
    Limits {
        smith: CEILINGS,
        bytes: 1_048_576,
        turn: TurnLimits { messages: 64, blocks: 16, text: 65_536, outcome: 65_536 },
    }
}
fn text(value: &[u8]) -> smith::Text {
    smith::Text { text: Box::from(value), replay: None }
}
fn call(id: &[u8]) -> SBlock {
    SBlock::Call(smith::Call {
        id: Box::from(id),
        name: Box::from(&b"read"[..]),
        input: Box::from(&b"{ \"path\": \"a\" }"[..]),
        replay: None,
    })
}
fn result(id: &[u8], returned: smith::Returned) -> SBlock {
    SBlock::Result(smith::ToolResult { id: Box::from(id), returned })
}
fn owned(value: smith::Outcome) -> smith::Returned {
    smith::Returned::Outcome(smith::OwnedOutcome { value })
}
fn message(role: smith::Role, blocks: &[SBlock]) -> smith::Message {
    let mut list = List::with_capacity(u32::try_from(blocks.len()).unwrap());
    for block in blocks {
        list.push(block.clone()).unwrap();
    }
    smith::Message { role, blocks: list }
}
fn source(messages: &[smith::Message]) -> smith::Turn {
    let mut list = List::with_capacity(u32::try_from(messages.len()).unwrap());
    for message in messages {
        list.push(message.clone()).unwrap();
    }
    smith::Turn {
        context_reference: None,
        system: None,
        model: b"model".as_slice().into(),
        effort: None,
        kind: smith::TurnKind::Ordinary,
        opening: None,
        endpoint: Box::from(&b"endpoint"[..]),
        dialect: DIALECT,
        place: 1,
        usage: smith::Usage {
            input: Some(11),
            output: Some(12),
            cache_read: Some(13),
            cache_write: Some(14),
            reasoning: None,
        },
        spent: 15,
        jobs: 0,
        messages: list,
    }
}
#[test]
#[expect(clippy::manual_map, reason = "the protocol crate matches optional fields without closures")]
fn a_turn_keeps_its_model_and_effort_outside_the_text_budget() {
    for (model, effort) in [
        (b"named-model".as_slice(), Some(b"high".as_slice())),
        (b"named-model", None),
        (b"", Some(b"high".as_slice())),
        (b"", None),
    ] {
        let mut parts = source(&[message(smith::Role::Assistant, &[SBlock::Text(text(b"answer"))])]);
        parts.model = Box::from(model);
        parts.effort = match effort {
            Some(value) => Some(Box::from(value)),
            None => None,
        };
        let bytes = encode(&parts);
        for budget in [0, 4, 6] {
            let mut limits = limits();
            limits.turn.text = budget;
            let turn = decode(&limits, &bytes).unwrap();
            let expected = if model.is_empty() {
                None
            } else {
                Some(ModelEffort {
                    model: Text::new(Box::from(model), 128).unwrap(),
                    effort: match effort {
                        Some(value) => Some(Text::new(Box::from(value), 32).unwrap()),
                        None => None,
                    },
                    speed: None,
                })
            };
            assert_eq!(turn.llm, expected);
            assert_eq!(turn.cut, budget < 6);
            assert_text_budget(&turn, budget);
        }
    }
}

fn encode(turn: &smith::Turn) -> Box<[u8]> {
    turn.encode(&CEILINGS).unwrap()
}

fn said(bytes: &[u8]) -> smith::Returned {
    smith::Returned::Said(smith::Said { text: Box::from(bytes), error: false })
}

fn call_at(turn: &Turn, message: u32, block: u32) -> &Call {
    let Block::Call(call) = turn.messages.get(message).unwrap().blocks.get(block).unwrap() else {
        panic!("call expected");
    };
    call
}

fn assert_text_budget(turn: &Turn, limit: u32) {
    let mut bytes = 0_usize;
    for message in &turn.messages {
        for block in &message.blocks {
            let length = match block {
                Block::Text(text)
                | Block::Thinking(text)
                | Block::Opaque { dialect: text, .. }
                | Block::Result { summary: text, .. } => text.bytes().len(),
                Block::Call(call) => {
                    let outcome = match &call.outcome {
                        Some(text) => text.bytes().len(),
                        None => 0,
                    };
                    call.tool.bytes().len().checked_add(call.input.bytes().len()).unwrap().checked_add(outcome).unwrap()
                }
            };
            bytes = bytes.checked_add(length).unwrap();
        }
    }
    assert!(bytes <= usize::try_from(limit).unwrap(), "{bytes} bytes exceed {limit}");
}

#[test]
fn results_that_fill_the_budget_leave_every_name_whole() {
    let source = source(&[message(
        smith::Role::Assistant,
        &[
            call(b"a"),
            result(b"a", said(&[b'x'; 128])),
            call(b"b"),
            result(b"b", said(&[b'x'; 128])),
            call(b"c"),
            result(b"c", said(&[b'x'; 128])),
        ],
    )]);
    let mut limits = limits();
    limits.turn.text = 32;
    let turn = decode(&limits, &encode(&source)).unwrap();
    for block in [0, 2, 4] {
        assert_eq!(call_at(&turn, 0, block).tool.bytes(), b"read");
    }
    assert!(turn.cut);
    assert_text_budget(&turn, limits.turn.text);
}

#[test]
fn texts_are_priced_after_names_and_before_the_rest() {
    let opaque = SBlock::Opaque(smith::Opaque { dialect: DIALECT, bytes: Box::new([]) });
    let source = source(&[message(
        smith::Role::Assistant,
        &[
            call(b"a"),
            result(b"a", said(&[b'x'; 128])),
            SBlock::Text(text(b"answer")),
            SBlock::Refusal(text(b"no")),
            opaque,
            call(b"b"),
        ],
    )]);
    let mut limits = limits();
    limits.turn.text = 17;
    let turn = decode(&limits, &encode(&source)).unwrap();
    assert_eq!(call_at(&turn, 0, 0).tool.bytes(), b"read");
    assert_eq!(call_at(&turn, 0, 5).tool.bytes(), b"read");
    for (block, expected) in [(2, b"answer".as_slice()), (3, b"no"), (4, b"3")] {
        match turn.messages.get(0).unwrap().blocks.get(block).unwrap() {
            Block::Text(text) | Block::Opaque { dialect: text, .. } => assert_eq!(text.bytes(), expected),
            Block::Call(_) | Block::Result { .. } | Block::Thinking(_) => panic!("text or dialect expected"),
        }
    }
    assert_eq!((call_at(&turn, 0, 0).outcome.as_ref().unwrap().bytes()).len(), 0);
    assert!(turn.cut);
    assert_text_budget(&turn, limits.turn.text);
}

#[test]
fn an_outcome_is_its_first_line_with_words_and_its_summary_stays_whole() {
    for bytes in [b"\n\r\nfirst\r\nsecond".as_slice(), b" \t\r\nfirst\r\nsecond", b"\n\r\n"] {
        let source = source(&[message(smith::Role::Assistant, &[call(b"id"), result(b"id", said(bytes))])]);
        let turn = decode(&limits(), &encode(&source)).unwrap();
        let expected = if bytes == b"\n\r\n" { b"".as_slice() } else { b"first".as_slice() };
        assert_eq!(call_at(&turn, 0, 0).outcome.as_ref().unwrap().bytes(), expected);
        let Block::Result { summary, .. } = turn.messages.get(0).unwrap().blocks.get(1).unwrap() else {
            panic!("result expected");
        };
        assert_eq!(summary.bytes(), bytes);
        assert!(!turn.cut);
        assert_text_budget(&turn, limits().turn.text);
    }
}

#[test]
fn an_outcome_line_past_its_bound_ends_in_the_mark() {
    let source = source(&[message(smith::Role::Assistant, &[call(b"id"), result(b"id", said(b"abcdef\nsecond"))])]);
    let mut limits = limits();
    limits.turn.outcome = 5;
    let turn = decode(&limits, &encode(&source)).unwrap();
    assert_eq!(call_at(&turn, 0, 0).outcome.as_ref().unwrap().bytes(), "ab…".as_bytes());
    assert!(turn.cut);
    assert_text_budget(&turn, limits.turn.text);
}

#[test]
fn a_text_cut_at_the_bound_ends_in_the_mark_on_a_character_boundary() {
    let source = source(&[message(smith::Role::User, &[SBlock::Text(text("aé日z".as_bytes()))])]);
    for (bound, expected, cut) in [(7, "aé日z", false), (6, "aé…", true), (5, "a…", true), (3, "…", true)] {
        let mut limits = limits();
        limits.turn.text = bound;
        let turn = decode(&limits, &encode(&source)).unwrap();
        let Block::Text(text) = turn.messages.get(0).unwrap().blocks.get(0).unwrap() else {
            panic!("text expected");
        };
        assert_eq!(text.bytes(), expected.as_bytes());
        assert_eq!(turn.cut, cut);
        assert_text_budget(&turn, bound);
    }
}

#[test]
fn fewer_than_three_bytes_left_leave_a_text_empty_and_unmarked() {
    let source = source(&[message(smith::Role::User, &[SBlock::Text(text(b"abc"))])]);
    for bound in [0, 1, 2] {
        let mut limits = limits();
        limits.turn.text = bound;
        let turn = decode(&limits, &encode(&source)).unwrap();
        let Block::Text(text) = turn.messages.get(0).unwrap().blocks.get(0).unwrap() else {
            panic!("text expected");
        };
        assert_eq!((text.bytes()).len(), 0);
        assert!(turn.cut);
        assert_text_budget(&turn, bound);
    }
}

#[test]
fn the_outcomes_cards_read_stay_as_written() {
    for line in [b"Delegated tasks: 1, 2".as_slice(), "Note 4 revision 2 written · 12 lines".as_bytes()] {
        let mut bytes = skein_lib::Writer::new(line.len().checked_add(b"\nmore detail".len()).unwrap());
        bytes.put(line).unwrap();
        bytes.put(b"\nmore detail").unwrap();
        let source = source(&[message(smith::Role::Assistant, &[call(b"id"), result(b"id", said(&bytes.finish()))])]);
        let turn = decode(&limits(), &encode(&source)).unwrap();
        assert_eq!(call_at(&turn, 0, 0).outcome.as_ref().unwrap().bytes(), line);
        assert!(!turn.cut);
    }
}

#[test]
fn accepted_finish_words_are_assistant_text_in_the_conversation() {
    const ID: &[u8] = b"finish-id";
    const WORDS: &[u8] = b"I checked the copy.\nIt is ready.";
    let finish = SBlock::Call(smith::Call {
        id: ID.into(),
        name: b"finish".as_slice().into(),
        input: b"{}".as_slice().into(),
        replay: None,
    });
    let bytes = encode(&source(&[
        message(smith::Role::Assistant, &[finish]),
        message(smith::Role::User, &[result(ID, said(b"accepted\nI checked the copy.\nIt is ready."))]),
    ]));
    let turn = conversation(&limits(), &bytes).unwrap();
    let reply = turn.messages.get(0).unwrap();
    let [Block::Text(text)] = reply.blocks.as_slice() else { panic!("assistant reply: {reply:?}") };
    assert_eq!(reply.speaker, Speaker::Assistant);
    assert_eq!(text.bytes(), WORDS);
    assert_eq!(call_at(&decode(&limits(), &bytes).unwrap(), 0, 0).tool.bytes(), b"finish");
}

#[test]
fn a_whole_file_read_has_its_line_count_and_no_skipped_lines() {
    let source = source(&[
        message(smith::Role::Assistant, &[call(b"read-id")]),
        message(
            smith::Role::User,
            &[result(
                b"read-id",
                owned(smith::Outcome::Read(smith::Read {
                    content: Box::from(&b"a\nb\nc\nd\ne\nf\ng\n"[..]),
                    first: 1,
                    lines: 7,
                    total: 7,
                    next: smith::Next::End,
                    cut: smith::ReadCut::Whole,
                    window: smith::BytesClamp::Within,
                })),
            )],
        ),
    ]);
    let turn = decode(&limits(), &encode(&source)).unwrap();
    let call = call_at(&turn, 0, 0);
    assert_eq!(call.outcome.as_ref().unwrap().bytes(), b"Read 7 of 7 lines; skipped 0");
    assert!(!call.failed);
}

#[test]
fn whole_turn_preserves_blocks_and_joins_results_to_calls() {
    let source = source(&[
        message(
            smith::Role::Assistant,
            &[
                SBlock::Text(text(b"hello")),
                SBlock::Refusal(text(b"cannot")),
                call(b"id"),
                SBlock::Opaque(smith::Opaque { dialect: DIALECT, bytes: Box::from(&[0xff, 0x00][..]) }),
            ],
        ),
        message(
            smith::Role::User,
            &[result(
                b"id",
                owned(smith::Outcome::Read(smith::Read {
                    content: Box::from(&b"a\nb"[..]),
                    first: 2,
                    lines: 2,
                    total: 9,
                    next: smith::Next::Line(smith::LineNumber { number: 4 }),
                    cut: smith::ReadCut::Line,
                    window: smith::BytesClamp::Within,
                })),
            )],
        ),
    ]);
    let turn = decode(&limits(), &encode(&source)).unwrap();
    assert_eq!(turn.used, Usage { input: 11, output: 12, cached: 13, cache_written: 14 });
    assert_eq!(turn.spent, 15);
    assert_eq!(turn.read_through, None);
    assert!(!turn.cut);
    assert_eq!(turn.messages.len(), 2);
    assert_eq!(turn.messages.get(0).unwrap().speaker, Speaker::Assistant);
    assert_eq!(turn.messages.get(1).unwrap().speaker, Speaker::Person);
    assert_eq!(
        turn.messages.get(0).unwrap().blocks.get(0).unwrap(),
        &Block::Text(Text::new(Box::from(&b"hello"[..]), 5).unwrap())
    );
    assert_eq!(
        turn.messages.get(0).unwrap().blocks.get(1).unwrap(),
        &Block::Text(Text::new(Box::from(&b"cannot"[..]), 6).unwrap())
    );
    match &turn.messages.get(0).unwrap().blocks.get(2).unwrap() {
        Block::Call(call) => {
            assert_eq!(call.number, 3);
            assert_eq!(call.tool.bytes(), b"read");
            assert_eq!(call.input.bytes(), b"{ \"path\": \"a\" }");
            assert_eq!(call.outcome.as_ref().unwrap().bytes(), b"Read 2 of 9 lines; skipped 1; content cut");
            assert!(!call.failed);
            assert!(call.objects.is_empty());
            assert!(call.parts.is_empty());
        }
        Block::Text(_) | Block::Thinking(_) | Block::Opaque { .. } | Block::Result { .. } => panic!("call expected"),
    }
    match &turn.messages.get(0).unwrap().blocks.get(3).unwrap() {
        Block::Opaque { dialect, size } => {
            assert_eq!(dialect.bytes(), b"3");
            assert_eq!(*size, 2);
        }
        Block::Text(_) | Block::Thinking(_) | Block::Call(_) | Block::Result { .. } => panic!("opaque expected"),
    }
    match &turn.messages.get(1).unwrap().blocks.get(0).unwrap() {
        Block::Result { call, summary, failed } => {
            assert_eq!(*call, 3);
            assert_eq!(summary.bytes(), b"Read 2 of 9 lines; skipped 1; content cut");
            assert!(!failed);
        }
        Block::Text(_) | Block::Thinking(_) | Block::Call(_) | Block::Opaque { .. } => panic!("result expected"),
    }
}

#[test]
fn outcomes_summarize_successes_command_endings_and_tool_refusals() {
    let cases: [(smith::Outcome, &[u8], bool); 34] = [
        (
            smith::Outcome::Listed(smith::Listed { entries: List::with_capacity(0), more: 4 }),
            b"Listed 0 entries; more 4",
            false,
        ),
        (
            smith::Outcome::Found(smith::Found { hits: Box::from([]), more: 3, timed_out: true }),
            b"Found 0 hits; more 3; search timed out",
            false,
        ),
        (smith::Outcome::Written(smith::Written { created: true }), b"Created file", false),
        (smith::Outcome::Written(smith::Written { created: false }), b"Wrote file", false),
        (smith::Outcome::Edited(smith::Edited { replaced: 7 }), b"Edited 7 matches", false),
        (
            exited(smith::Exit::Code(smith::ExitCode { code: 0 })),
            b"Command ended: exit 0; output bytes 2; dropped 9",
            false,
        ),
        (
            exited(smith::Exit::Code(smith::ExitCode { code: 1 })),
            b"Command ended: exit 1; output bytes 2; dropped 9",
            true,
        ),
        (
            exited(smith::Exit::Signal(smith::ExitSignal { signal: 9 })),
            b"Command ended: signal 9; output bytes 2; dropped 9",
            true,
        ),
        (exited(smith::Exit::TimedOut), b"Command ended: timed out; output bytes 2; dropped 9", true),
        (smith::Outcome::Removed, b"Removed", false),
        (smith::Outcome::NotEmpty, b"Tool refused: directory not empty", true),
        (smith::Outcome::NotGranted, b"Tool refused: not granted", true),
        (smith::Outcome::Outside(resolved()), b"Tool refused: outside workspace", true),
        (smith::Outcome::ReadOnly(resolved()), b"Tool refused: read only", true),
        (smith::Outcome::TooLong, b"Tool refused: path too long", true),
        (smith::Outcome::NotFound(resolved()), b"Tool refused: not found", true),
        (smith::Outcome::NotFile, b"Tool refused: not a file", true),
        (smith::Outcome::Linked, b"Tool refused: linked path", true),
        (smith::Outcome::Protected, b"Tool refused: protected path", true),
        (smith::Outcome::NotDirectory(resolved()), b"Tool refused: not a directory", true),
        (
            smith::Outcome::TooLarge(smith::TooLarge { what: smith::SizePart::File, size: u64::MAX, bound: 1 }),
            b"Tool refused: too large, 18446744073709551615 bytes",
            true,
        ),
        (smith::Outcome::NotRead, b"Tool refused: not read", true),
        (smith::Outcome::Stale, b"Tool refused: stale read", true),
        (edit_failed(smith::Mismatch::NoMatch), b"Tool refused: edit 2, no match", true),
        (
            edit_failed(smith::Mismatch::Ambiguous(smith::Ambiguous { count: 2, lines: List::with_capacity(0) })),
            b"Tool refused: edit 2, ambiguous, 2 matches",
            true,
        ),
        (edit_failed(smith::Mismatch::Unchanged), b"Tool refused: edit 2, unchanged", true),
        (failed(smith::Fault::Denied), b"Tool failed: denied", true),
        (failed(smith::Fault::NoSpace), b"Tool failed: no space", true),
        (failed(smith::Fault::Other), b"Tool failed: other fault", true),
        (smith::Outcome::TimedOut, b"Tool timed out", true),
        (smith::Outcome::Cancelled, b"Tool cancelled", true),
        (smith::Outcome::Busy, b"Tool busy", true),
        (smith::Outcome::NulByte, b"Tool refused: NUL byte", true),
        (
            smith::Outcome::Read(smith::Read {
                content: Box::from(&b""[..]),
                first: 1,
                lines: 0,
                total: 0,
                next: smith::Next::End,
                cut: smith::ReadCut::Whole,
                window: smith::BytesClamp::Within,
            }),
            b"Read 0 of 0 lines; skipped 0",
            false,
        ),
    ];
    for (outcome, expected, failed) in cases {
        assert_result(owned(outcome), expected, failed);
    }
}
fn exited(exit: smith::Exit) -> smith::Outcome {
    smith::Outcome::Exited(smith::CommandEnd {
        exit,
        head: Box::from(&b"h"[..]),
        last: Box::from(&b"l"[..]),
        dropped: 9,
        timeout: smith::TimeoutClamp::Within,
        output: smith::BytesClamp::Within,
    })
}
fn resolved() -> smith::ResolvedFailure {
    let path = smith::WorkingPath { path: Box::from(&b"a"[..]) };
    smith::ResolvedFailure { path: smith::Resolved::Working(path) }
}
fn edit_failed(why: smith::Mismatch) -> smith::Outcome {
    smith::Outcome::EditFailed(smith::EditFailed { edit: 2, why })
}
fn failed(fault: smith::Fault) -> smith::Outcome {
    smith::Outcome::Failed(smith::Failed { fault })
}
fn assert_result(returned: smith::Returned, expected: &[u8], failed: bool) {
    let turn =
        decode(&limits(), &encode(&source(&[message(smith::Role::User, &[result(b"unpaired", returned)])]))).unwrap();
    match &turn.messages.get(0).unwrap().blocks.get(0).unwrap() {
        Block::Result { call, summary, failed: value } => {
            assert_eq!(*call, 1);
            assert_eq!(summary.bytes(), expected);
            assert_eq!(*value, failed);
        }
        Block::Text(_) | Block::Thinking(_) | Block::Call(_) | Block::Opaque { .. } => panic!("result expected"),
    }
}

#[test]
fn tool_text_and_invalid_calls_remain_distinct() {
    for error in [false, true] {
        assert_result(
            smith::Returned::Said(smith::Said { text: Box::from(&b"tool words"[..]), error }),
            b"tool words",
            error,
        );
    }
    let field = smith::FieldProblem { field: Box::from(&b"path"[..]) };
    for (problem, expected) in [
        (smith::CallProblem::UnknownTool, &b"Invalid call: unknown tool"[..]),
        (smith::CallProblem::NotAnObject, b"Invalid call: input is not an object"),
        (smith::CallProblem::Missing(field.clone()), b"Invalid call: missing path"),
        (smith::CallProblem::WrongType(field.clone()), b"Invalid call: wrong type for path"),
        (smith::CallProblem::BadValue(field), b"Invalid call: bad value for path"),
        (smith::CallProblem::TooLarge, b"Invalid call: input too large"),
        (
            smith::CallProblem::Oversize(smith::OversizeProblem { bytes: 9, bound: 8 }),
            b"Invalid call: input too large, 9 bytes over 8",
        ),
        (smith::CallProblem::CutOff(smith::CutProblem { bytes: 17 }), b"Invalid call: input cut off after 17 bytes"),
        (smith::CallProblem::Nesting, b"Invalid call: nested sub-agent"),
    ] {
        assert_result(smith::Returned::Invalid(smith::Invalid { problem }), expected, true);
    }
    assert_result(smith::Returned::Withdrawn, b"Withdrawn", true);
}

#[test]
fn admission_errors_are_explicit_and_whole_records_are_required() {
    assert_eq!(decode(&limits(), &[0, 4]), Err(Undecodable::Version { found: 4 }));
    assert_eq!(decode(&limits(), &[0]), Err(Undecodable::Malformed));
    assert_eq!(decode(&limits(), &[0, 6, 0, 0, 0, 0, 0, 65]), Err(Undecodable::TooLarge));
    let source = source(&[message(smith::Role::Assistant, &[SBlock::Text(text(b"hello"))])]);
    let mut bytes = encode(&source);
    let mut small = limits();
    small.bytes = 1;
    assert_eq!(decode(&small, &bytes), Err(Undecodable::TooLarge));
    small = limits();
    small.smith.text_text = 4;
    assert_eq!(decode(&small, &bytes), Err(Undecodable::TooLarge));
    let mut trailing = skein_lib::Writer::new(bytes.len().checked_add(1).unwrap());
    trailing.put(&bytes).unwrap();
    trailing.put(&[0]).unwrap();
    assert_eq!(decode(&limits(), &trailing.finish()), Err(Undecodable::Malformed));
    let role_at =
        bytes.len() - usize::try_from(source.messages.get(0).unwrap().measure(&CEILINGS).unwrap()).unwrap() - 2;
    bytes[role_at] = 255;
    assert_eq!(decode(&limits(), &bytes), Err(Undecodable::Unknown));
}

#[test]
fn receiving_limits_cut_without_growing_or_losing_call_outcomes() {
    let source = source(&[
        message(smith::Role::Assistant, &[call(b"id"), call(b"other")]),
        message(
            smith::Role::User,
            &[
                result(b"id", owned(smith::Outcome::NotGranted)),
                result(b"other", smith::Returned::Withdrawn),
                SBlock::Text(text(b"words")),
            ],
        ),
    ]);
    let bytes = encode(&source);
    let mut small = limits();
    small.turn.messages = 1;
    let turn = decode(&small, &bytes).unwrap();
    assert!(turn.cut);
    assert_eq!(turn.messages.len(), 1);
    let first = call_at(&turn, 0, 0);
    assert!(first.failed);
    assert_eq!(first.outcome.as_ref().unwrap().bytes(), b"Tool refused: not granted");
    assert_eq!(first.answer, Some(b"not_granted".as_slice()));
    assert_eq!(call_at(&turn, 0, 1).answer, Some(b"withdrawn".as_slice()));
    small = limits();
    small.turn.blocks = 1;
    let turn = decode(&small, &bytes).unwrap();
    assert!(turn.cut);
    assert_eq!(turn.messages.get(1).unwrap().blocks.len(), 1);
    small = limits();
    small.turn.text = 2;
    let turn = decode(&small, &bytes).unwrap();
    assert!(turn.cut);
    for (block, word) in [(0, b"not_granted".as_slice()), (1, b"withdrawn".as_slice())] {
        let call = call_at(&turn, 0, block);
        assert_eq!(call.tool.bytes(), b"");
        assert_eq!(call.input.bytes(), b"");
        assert_eq!(call.outcome.as_ref().unwrap().bytes(), b"");
        assert_eq!(call.answer, Some(word));
    }
    small.turn.messages = 0;
    let turn = decode(&small, &bytes).unwrap();
    assert!(turn.cut);
    assert!(turn.messages.is_empty());
    assert_eq!(turn.spent, 15);
}

#[test]
fn smith_smallest_fixed_value_decodes_at_its_whole_length() {
    let bytes = &smith_turn("smallest");
    assert_eq!(bytes.len(), 44);
    let value = decode(&limits(), bytes).unwrap();
    assert_eq!(
        value,
        Turn {
            context_reference: None,
            messages: List::with_capacity(0),
            kind: TurnKind::Ordinary,
            used: Usage { input: 0, output: 0, cached: 0, cache_written: 0 },
            spent: 0,
            read_through: None,
            llm: None,
            cut: false
        }
    );
}

#[test]
fn window_turns_keep_their_kind_in_the_client() {
    let mut source = source(&[]);
    source.kind = smith::TurnKind::Window;
    let bytes = encode(&source);
    assert_eq!(conversation(&limits(), &bytes).unwrap().kind, TurnKind::Window);
}

#[test]
fn smith_full_fixed_value_preserves_maximum_usage_at_its_whole_length() {
    let bytes = &smith_turn("full");
    assert_eq!(bytes.len(), 159);
    let mut blocks = List::with_capacity(1);
    blocks.push(Block::Text(Text::new(Box::from(&b"abc"[..]), 3).unwrap())).unwrap();
    let mut messages = List::with_capacity(2);
    messages.push(Message { speaker: Speaker::System, blocks: blocks.clone() }).unwrap();
    messages.push(Message { speaker: Speaker::Person, blocks }).unwrap();
    assert_eq!(
        decode(&limits(), bytes).unwrap(),
        Turn {
            context_reference: Some(u32::MAX),
            messages,
            kind: TurnKind::Ordinary,
            used: Usage { input: u64::MAX, output: u64::MAX, cached: u64::MAX, cache_written: u64::MAX },
            spent: u64::MAX,
            read_through: None,
            llm: Some(ModelEffort {
                model: Text::new(Box::from(b"abc".as_slice()), 3).unwrap(),
                effort: Some(Text::new(Box::from(b"abc".as_slice()), 3).unwrap()),
                speed: None,
            }),
            cut: false
        }
    );
}

#[test]
fn jobs_read_as_call_outcomes() {
    let running = smith::Outcome::Running(smith::CommandRunning {
        job: 2,
        head: Box::from(&b"h"[..]),
        last: Box::from(&b"l"[..]),
        dropped: 9,
        timeout: smith::TimeoutClamp::Within,
        output: smith::BytesClamp::Within,
        after: smith::TimeoutClamp::Within,
    });
    let mut cases: List<(smith::Outcome, &[u8], bool)> = List::with_capacity(8);
    for row in [
        (running, &b"Started as job 2; output bytes 2; dropped 9"[..], false),
        (job(smith::JobEnd::Running), b"Job 1 answered running; output bytes 2; dropped 9", false),
        (job(smith::JobEnd::Stopped), b"Job 1 stopped; output bytes 2; dropped 9", false),
        (job(smith::JobEnd::Cancelled), b"Job 1 cancelled; output bytes 2; dropped 9", true),
    ] {
        cases.push(row).unwrap();
    }
    for (end, expected, failed) in [
        (
            exited(smith::Exit::Code(smith::ExitCode { code: 0 })),
            &b"Job 1 ended: exit 0; output bytes 2; dropped 9"[..],
            false,
        ),
        (
            exited(smith::Exit::Code(smith::ExitCode { code: 1 })),
            b"Job 1 ended: exit 1; output bytes 2; dropped 9",
            true,
        ),
        (
            exited(smith::Exit::Signal(smith::ExitSignal { signal: 9 })),
            b"Job 1 ended: signal 9; output bytes 2; dropped 9",
            true,
        ),
        (exited(smith::Exit::TimedOut), b"Job 1 ended: timed out; output bytes 2; dropped 9", true),
    ] {
        let smith::Outcome::Exited(end) = end else { panic!("command end fixture") };
        let exit = smith::JobExit { exit: end.exit };
        cases.push((job(smith::JobEnd::Ended(exit)), expected, failed)).unwrap();
    }
    for (outcome, expected, failed) in cases.as_slice() {
        assert_result(owned(outcome.clone()), expected, *failed);
    }
}
#[test]
fn interrupted_commands_read_as_restart_results_with_their_output() {
    for (ran_ms, expected) in [
        (Some(42_900), b"interrupted by a worker restart after 42 s\nbuilding\n\n... 10 bytes dropped ...\nerror: x\n\nThis call may be run again.".as_slice()),
        (None, b"interrupted by a worker restart after an unknown time\nbuilding\n\n... 10 bytes dropped ...\nerror: x\n\nThis call may be run again.".as_slice()),
    ] {
        assert_result(owned(smith::Outcome::Interrupted(smith::Interrupted {
            ran_ms, head: b"building\n".as_slice().into(), last: b"error: x\n".as_slice().into(), dropped: 10,
        })), expected, true);
    }
}

#[test]
fn long_interrupted_output_renders_in_the_transcript_and_brief() {
    let head = [b'x'; 300];
    let returned = owned(smith::Outcome::Interrupted(smith::Interrupted {
        ran_ms: Some(1000),
        head: Box::from(head.as_slice()),
        last: b"done\r\n".as_slice().into(),
        dropped: 10,
    }));
    let line = b"interrupted by a worker restart after 1 s";
    let tail = b"\n... 10 bytes dropped ...\ndone\\x0d\n\nThis call may be run again.";
    let parts = [line.as_slice(), b"\n", &head, tail];
    let mut length = 0_usize;
    for part in parts {
        length = length.checked_add(part.len()).unwrap();
    }
    let mut expected = skein_lib::Writer::new(length);
    for part in parts {
        expected.put(part).unwrap();
    }
    assert_result(returned.clone(), &expected.finish(), true);

    let bytes = encode(&source(&[
        message(smith::Role::Assistant, &[call(b"id")]),
        message(smith::Role::User, &[result(b"id", returned)]),
    ]));
    let turn = decode(&limits(), &bytes).unwrap();
    assert_eq!(call_at(&turn, 0, 0).outcome.as_ref().unwrap().bytes(), line);
    let brief = brief_text(&limits(), &bytes).unwrap();
    assert!(brief.ends_with(b"This call may be run again.\n"));

    let mut bounds = limits();
    bounds.turn.text = 128;
    let turn = decode(&bounds, &bytes).unwrap();
    assert!(turn.cut);
    assert_text_budget(&turn, 128);
}

fn job(end: smith::JobEnd) -> smith::Outcome {
    smith::Outcome::Job(smith::JobRead {
        job: 1,
        head: Box::from(&b"h"[..]),
        last: Box::from(&b"l"[..]),
        dropped: 9,
        output: smith::BytesClamp::Within,
        wait: smith::TimeoutClamp::Within,
        end,
    })
}

#[test]
fn job_problems_read_as_invalid_calls() {
    for (problem, expected) in [
        (
            smith::CallProblem::JobsFull(smith::JobsFullProblem { jobs: 3 }),
            &b"Invalid call: jobs full, at most 3 at once"[..],
        ),
        (smith::CallProblem::UnknownJob(smith::UnknownJobProblem { job: 7 }), b"Invalid call: unknown job 7"),
    ] {
        assert_result(smith::Returned::Invalid(smith::Invalid { problem }), expected, true);
    }
}

#[test]
fn a_call_not_run_reads_its_why() {
    for (why, expected) in [
        (smith::NotRunWhy::Stopped, &b"Not run: stopped"[..]),
        (smith::NotRunWhy::OutsideChoice(smith::OutsideChoice { only: None }), b"Not run: outside the tool choice"),
        (smith::NotRunWhy::AfterFailedWrite(smith::AfterFailedWrite { call: 9 }), b"Not run: after a failed write"),
    ] {
        assert_result(smith::Returned::NotRun(smith::NotRun { why }), expected, true);
    }
}

#[test]
fn a_turns_count_of_jobs_is_not_shown() {
    let source = source(&[message(smith::Role::Assistant, &[call(b"id")])]);
    let without_jobs = decode(&limits(), &encode(&source)).unwrap();
    let mut parts = source;
    parts.jobs = 3;
    let with_jobs = parts;
    assert_eq!(without_jobs, decode(&limits(), &encode(&with_jobs)).unwrap());
}

#[test]
fn brief_lines_render_people_agents_calls_and_results() {
    let turn = source(&[
        message(smith::Role::User, &[SBlock::Text(text(b"hello"))]),
        message(smith::Role::Assistant, &[SBlock::Text(text(b"looking")), call(b"id")]),
        message(
            smith::Role::User,
            &[
                result(b"id", owned(smith::Outcome::NotGranted)),
                result(b"other", smith::Returned::Said(smith::Said { text: b"done".as_slice().into(), error: false })),
            ],
        ),
    ]);
    assert_eq!(brief_text(&limits(), &encode(&turn)).unwrap().as_ref(),
        b"person: hello\nassistant: looking\ncall read: { \"path\": \"a\" }\nfailed: Tool refused: not granted\nresult: done\n");
}

#[test]
fn brief_opaque_blocks_show_only_their_dialect_and_size() {
    let turn = source(&[message(
        smith::Role::Assistant,
        &[SBlock::Opaque(smith::Opaque { dialect: DIALECT, bytes: Box::from(&[0xff, 0, 0x80][..]) })],
    )]);
    assert_eq!(brief_text(&limits(), &encode(&turn)).unwrap().as_ref(), b"[opaque 3 block, 3 bytes]\n");
}

#[test]
fn brief_text_refuses_broken_records_as_decode_does() {
    for bytes in [&[0][..], &[0, 4], &[0, 6, 0, 0, 0, 0, 0, 65]] {
        assert_eq!(brief_text(&limits(), bytes).unwrap_err(), decode(&limits(), bytes).unwrap_err());
    }
}

#[test]
fn brief_output_fits_its_byte_bound_and_ends_in_a_complete_utf8_line() {
    let block = SBlock::Opaque(smith::Opaque { dialect: DIALECT, bytes: Box::new([]) });
    let mut blocks = List::with_capacity(16);
    for _ in 0_u8..16 {
        blocks.push(block.clone()).unwrap();
    }
    let turn = source(&[message(smith::Role::Assistant, blocks.as_slice())]);
    let bytes = encode(&turn);
    let mut bounds = limits();
    bounds.bytes = u32::try_from(bytes.len()).unwrap();
    let rendered = brief_text(&bounds, &bytes).unwrap();
    assert!(rendered.len() <= bytes.len());
    assert_eq!(rendered.last(), Some(&b'\n'));
    assert!(rendered.is_ascii());
    // Receiving text limits can cut inside a character before brief rendering.
    bounds.turn.text = 1;
    assert_eq!(
        brief_text(&bounds, &encode(&source(&[message(smith::Role::User, &[SBlock::Text(text("é".as_bytes()))])])))
            .unwrap()
            .as_ref(),
        b"person: \n"
    );
}

#[test]
fn an_input_that_fills_the_budget_leaves_its_outcomes_line() {
    let input = [b'x'; 512];
    let answer = b"Wrote note 4 revision 2";
    let note_call = SBlock::Call(smith::Call {
        id: b"note-id".as_slice().into(),
        name: b"note".as_slice().into(),
        input: input.as_slice().into(),
        replay: None,
    });
    let returned = smith::Returned::Said(smith::Said { text: answer.as_slice().into(), error: false });
    let source = source(&[
        message(smith::Role::Assistant, &[note_call, call(b"other")]),
        message(smith::Role::User, &[result(b"note-id", returned), result(b"other", said(b"done"))]),
    ]);
    let mut limits = limits();
    limits.turn.text = 128;
    let turn = decode(&limits, &encode(&source)).unwrap();
    let Block::Call(call) = turn.messages.get(0).unwrap().blocks.get(0).unwrap() else {
        panic!("note call expected");
    };
    assert_eq!(call.tool.bytes(), b"note");
    assert_eq!(call.outcome.as_ref().unwrap().bytes(), answer);
    assert!(!call.failed);
    assert_eq!(call_at(&turn, 0, 1).outcome.as_ref().unwrap().bytes(), b"done");
    let input_left =
        usize::try_from(limits.turn.text).unwrap() - b"note".len() - b"read".len() - answer.len() - b"done".len();
    assert_eq!(call.input.bytes().len(), input_left);
    assert_eq!(&call.input.bytes()[..input_left - 3], &input[..input_left - 3]);
    assert_eq!(&call.input.bytes()[input_left - 3..], "…".as_bytes());
    assert!(call.input.bytes().len() < input.len());
    assert!(turn.cut);
}

#[test]
fn the_clients_call_name_bound_matches_the_transcript_ceiling() {
    assert_eq!(jig_client_domain::contract::CALL_NAME, CEILINGS.call_name);
}

#[test]
fn a_turn_delivers_its_display_reference_with_usage() {
    let mut turn = source(&[]);
    turn.usage.input = Some(23_025);
    turn.context_reference = Some(475_000);
    let decoded = decode(&limits(), &encode(&turn)).expect("the client reads the committed turn");
    assert_eq!(decoded.used.input, 23_025);
    assert_eq!(decoded.context_reference, Some(475_000));
}

#[test]
fn supplied_system_text_survives_translation_and_missing_context() {
    let supplied = b"Selected FIRST instructions\n\n## Brief\nDocument commit: abcdef";
    let original = source(&[message(smith::Role::Assistant, &[SBlock::Text(text(b"answer"))])]);
    let mut parts = original.clone();
    parts.system = Some(Box::from(supplied.as_slice()));
    let bytes = encode(&parts);
    let decoded = decode(&limits(), &bytes).unwrap();
    assert_eq!(decoded.messages.get(0).unwrap().speaker, Speaker::System);
    assert_eq!(
        decoded.messages.get(0).unwrap().blocks.get(0),
        Some(&Block::Text(Text::new(supplied.as_slice().into(), 1024).unwrap()))
    );
    assert_eq!(decoded.messages.get(1).unwrap().speaker, Speaker::Assistant);
    let mut bounded = limits();
    bounded.turn.text = 12;
    let cut = decode(&bounded, &bytes).unwrap();
    assert!(cut.cut);
    assert_text_budget(&cut, 12);
    let current = source(&[]);
    let bytes = encode(&current);
    let (reference, body) = bytes.split_last().unwrap();
    assert_eq!(*reference, 0, "v6 has no context reference");
    let (system, body) = body.split_last().unwrap();
    assert_eq!(*system, 0, "v6 has no system context");
    let mut writer = skein_lib::Writer::new(body.len());
    writer.put(&[0, 6]).unwrap();
    writer.put(body.get(2..).unwrap()).unwrap();
    let version_six = writer.finish();
    assert_eq!(smith_transcript::decode_archived(&CEILINGS, &version_six).unwrap(), current);
    assert!(decode(&limits(), &version_six).unwrap().messages.is_empty());
    assert_eq!(decode(&limits(), &encode(&original)).unwrap().messages.len(), 1);
}

#[test]
fn archived_system_context_is_not_replayed_as_a_conversation_tail() {
    let mut parts = source(&[message(smith::Role::Assistant, &[SBlock::Text(text(b"conversation answer"))])]);
    parts.system = Some(b"supplied instructions and brief".as_slice().into());
    let bytes = encode(&parts);
    let rendered = brief_text(&limits(), &bytes).unwrap();
    assert_eq!(rendered.as_ref(), b"assistant: conversation answer\n");
}

#[test]
fn system_inspection_does_not_displace_conversation_words() {
    let mut parts = source(&[message(smith::Role::Assistant, &[SBlock::Text(text(b"answer"))])]);
    parts.system = Some(b"supplied instructions".as_slice().into());
    let bytes = encode(&parts);
    let mut small = limits();
    let page = conversation(&small, &bytes).unwrap();
    assert_eq!(page.messages.get(0).unwrap().speaker, Speaker::Assistant);
    assert!(!page.cut);
    small.turn.text = 6;
    small.turn.messages = 1;
    let turn = decode(&small, &bytes).unwrap();
    assert_eq!(turn.messages.get(0).unwrap().speaker, Speaker::Assistant);
    assert!(turn.cut);
    small.turn.messages = 2;
    let turn = decode(&small, &bytes).unwrap();
    assert_eq!(
        turn.messages.get(1).unwrap().blocks.get(0),
        Some(&Block::Text(Text::new(b"answer".as_slice().into(), 6).unwrap()))
    );
}

#[expect(clippy::disallowed_macros, reason = "the test formats its fixed-rule value name")]
fn smith_turn(shape: &str) -> Box<[u8]> {
    let values = skein_codegen::values(smith_transcript::SCHEMA);
    let name = alloc::format!("record_turn_{shape}.bin");
    for value in values.fixed.clone() {
        if value.name == name {
            return value.bytes.into_boxed_slice();
        }
    }
    panic!("turn shape")
}
