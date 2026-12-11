//! Turn wire boundaries and the store schema (protocol/transcript.md, sections 2, 6, 7 and 12).

use crate::support::fixed_values::FixedValues;
use smith_transcript::Record;

use skein_codec::{
    Reason,
    schema::{self, DeclIx, FieldIx, Held, Shape, Type},
};
use skein_lib::Reader;
use smith_transcript::v8::{CEILINGS, Turn, paths};

#[test]
fn the_store_schema_names_its_owner_family_root_and_version() {
    assert_eq!(smith_transcript::OWNER, "smith");
    assert_eq!(smith_transcript::FAMILY, "smith-transcript");
    assert_eq!(smith_transcript::ROOT, "Turn");
    assert_eq!(smith_transcript::FRESH_WINDOWS, "fresh-windows");
    let schema = schema::parse(smith_transcript::SCHEMA.as_bytes()).expect("runtime transcript schema");
    assert_eq!(schema.spelled(schema.family()), smith_transcript::FAMILY.as_bytes());
    assert_eq!(schema.version(), 8);
    let root = schema.find(smith_transcript::ROOT.as_bytes()).expect("Turn declaration");
    assert!(matches!(schema.declaration(root).shape, Shape::Record { versioned: true, .. }));
}

#[test]
fn found_hits_holds_pieces_of_hit_read_from_the_schema() {
    let schema = schema::parse(smith_transcript::wire::TEXT.as_bytes()).expect("runtime transcript schema");
    let found = schema.find(b"Found").expect("Found declaration");
    let hit = schema.find(b"Hit").expect("Hit declaration");
    let mut held_fields = Vec::new();
    for index in 0..schema.declarations() {
        let declaration = DeclIx::new(index);
        if let Shape::Record { first, count, .. } = schema.declaration(declaration).shape {
            for offset in 0..count {
                let field = schema.field(FieldIx::new(first.index() + offset));
                let mut ty = field.ty;
                loop {
                    match schema.ty(ty) {
                        Type::Bytes { held: Held::Pieces(item), .. } => {
                            held_fields.push((declaration, schema.spelled(field.name), item));
                            break;
                        }
                        Type::Bytes { held: Held::Record { .. }, .. } => panic!("unexpected held record"),
                        Type::List { item, .. } | Type::Option(item) => ty = item,
                        _ => break,
                    }
                }
            }
        }
    }
    assert_eq!(held_fields, [(found, b"hits".as_slice(), hit)]);
}

#[test]
fn turn_fixed_values_decode_at_their_measured_length() {
    let fixed_values = FixedValues::new("transcript", 8);
    fixed_values.assert_measured("turn", |bytes| {
        Turn::decode(&CEILINGS, &mut Reader::new(bytes))
            .expect("turn decodes")
            .measure(&CEILINGS)
            .expect("bounded transcript")
    });
}

#[test]
fn turn_rejects_an_unsupported_version_before_fields() {
    let problem = Turn::decode(&CEILINGS, &mut Reader::new(&[0, 2])).expect_err("version two");
    assert_eq!((problem.path, problem.reason), (paths::TURN_VERSION, Reason::Version));
}

#[test]
fn nesting_problem_fixed_values_have_their_own_wire_tag() {
    use smith_transcript::v8::CallProblem;
    for bytes in [
        crate::support::fixed_values::fixed_value("transcript", 8, "enum_call_problem_nesting_full.bin").as_slice(),
        crate::support::fixed_values::fixed_value("transcript", 8, "enum_call_problem_nesting_smallest.bin").as_slice(),
    ] {
        let mut reader = Reader::new(bytes);
        assert_eq!(CallProblem::decode(&CEILINGS, &mut reader).expect("nesting problem"), CallProblem::Nesting);
        assert_eq!(bytes, [8], "the handwritten tag is distinct from every prior problem");
    }
}

#[test]
fn failure_fixed_values_keep_their_tags_and_now_require_a_resolved_path_payload() {
    use smith_transcript::{Outcome, Resolved, ResolvedFailure, WorkingPath};
    let failure = ResolvedFailure { path: Resolved::Working(WorkingPath { path: Box::new([]) }) };
    for (name, tag, expected) in [
        ("outside", 7, Outcome::Outside(failure.clone())),
        ("read_only", 8, Outcome::ReadOnly(failure.clone())),
        ("not_found", 10, Outcome::NotFound(failure.clone())),
        ("not_directory", 14, Outcome::NotDirectory(failure)),
    ] {
        let bytes =
            crate::support::fixed_values::fixed_value("transcript", 8, &format!("enum_outcome_{name}_smallest.bin"));
        assert_eq!(bytes, [tag, 0, 0, 0, 0, 0], "tag, Working descriptor, zero path length");
        let decoded = Outcome::decode(&CEILINGS, &mut Reader::new(&bytes)).expect("resolved fixed-rule value");
        assert_eq!(decoded, expected);
        assert!(Outcome::decode(&CEILINGS, &mut Reader::new(&[tag])).is_err(), "bare failure lacks its path");
    }
}

#[test]
fn indexed_edit_failure_fixed_values_keep_the_first_failure_and_matching_reason() {
    use skein_lib::{List, Writer};
    use smith_transcript::{Ambiguous, EditFailed, LineNumber, Mismatch, Outcome};
    let mut lines = List::with_capacity(2);
    for number in [3, 7] {
        lines.push(LineNumber { number }).expect("room");
    }
    let value = Outcome::EditFailed(EditFailed { edit: 2, why: Mismatch::Ambiguous(Ambiguous { count: 5, lines }) });
    let mut writer =
        Writer::new(usize::try_from(value.measure(&CEILINGS).expect("bounded transcript")).expect("bound"));
    value.write(&CEILINGS, &mut writer).expect("sized encoding");
    let bytes = writer.finish();
    assert_eq!(bytes.as_ref(), &[18, 0, 0, 0, 2, 1, 0, 0, 0, 5, 0, 0, 0, 2, 0, 0, 0, 3, 0, 0, 0, 7]);
    assert_eq!(Outcome::decode(&CEILINGS, &mut Reader::new(&bytes)).expect("decode"), value);
}

#[test]
fn a_turn_round_trips_its_highest_job_number() {
    use skein_lib::Writer;
    let smallest = &crate::support::fixed_values::fixed_value("transcript", 8, "record_turn_smallest.bin");
    let mut parts = Turn::decode(&CEILINGS, &mut Reader::new(smallest)).expect("smallest turn");
    parts.jobs = 37;
    let turn = parts;
    let mut writer =
        Writer::new(usize::try_from(turn.measure(&CEILINGS).expect("bounded transcript")).expect("turn length"));
    turn.write(&CEILINGS, &mut writer).expect("sized encoding");
    let bytes = writer.finish();
    let decoded = Turn::decode(&CEILINGS, &mut Reader::new(&bytes)).expect("turn decodes");
    assert_eq!(decoded.jobs, 37);
    assert_eq!(decoded, turn);
}

#[test]
fn a_running_result_round_trips() {
    use smith_transcript::{BytesClamp, CommandRunning, Outcome, TimeoutClamp};
    let running = CommandRunning {
        job: 12,
        head: b"before yield".as_slice().into(),
        last: b"latest".as_slice().into(),
        dropped: 19,
        timeout: TimeoutClamp::Within,
        output: BytesClamp::Within,
        after: TimeoutClamp::Within,
    };
    round_trip_outcome(&Outcome::Running(running));
}

#[test]
fn interrupted_turns_round_trip_and_render_identically_live_and_resumed() {
    use smith_domain_tools::Outcome;
    for ran in [Some(skein_lib::Duration::from_millis(42_900)), None] {
        let outcome = Outcome::Interrupted {
            ran,
            head: b"building\n".as_slice().into(),
            last: b"error: x\n".as_slice().into(),
            dropped: 10,
        };
        let turn = domain_turn(outcome.clone());
        let endpoints = endpoints();
        let bytes = smith_protocol_translate::encode_turn(&turn, &CEILINGS, &endpoints).expect("encode turn");
        let decoded =
            smith_protocol_translate::decode_turn(&bytes, turn.sequence, &CEILINGS, &endpoints).expect("decode turn");
        assert_eq!(decoded, turn);
        let smith_domain_session::llm::Block::ToolResult {
            result: smith_domain_session::llm::Returned::Owned { outcome: restored },
            ..
        } = &decoded.messages[0].content[0]
        else {
            panic!("result retained")
        };
        let render = |value| {
            smith_protocol_llm::render_outcome(value, &smith_domain_tools::Namespace::One, 1024)
                .expect("bounded result")
        };
        assert_eq!(render(restored), render(&outcome));
    }
}

#[test]
fn a_first_turn_result_part_round_trips_without_becoming_a_whole_turn() {
    use smith_protocol_translate::{
        decode_part, decode_transcript, decode_turn, encode_part, encode_turn, transcript_piece,
    };
    let mut result = domain_turn(smith_domain_tools::Outcome::Removed);
    result.sequence = 1;
    let endpoints = endpoints();
    let bytes = encode_part(&result, &CEILINGS, &endpoints).expect("first turn result part");
    assert_eq!(decode_part(&bytes, &CEILINGS, &endpoints).expect("result part"), result);
    assert!(encode_turn(&result, &CEILINGS, &endpoints).is_err(), "a whole first turn needs its opening");
    assert!(decode_turn(&bytes, 1, &CEILINGS, &endpoints).is_err());
    let piece = transcript_piece(&[bytes]).expect("one body");
    assert!(decode_transcript(&piece, 1, 1, &CEILINGS, &endpoints).is_err(), "parts never enter a transcript");
}

fn domain_turn(outcome: smith_domain_tools::Outcome) -> smith_domain_session::record::Turn {
    use smith_domain_session::{llm, record};
    record::Turn {
        context_reference: None,
        version: record::VERSION,
        kind: record::Kind::Ordinary,
        endpoint: Some(llm::Endpoint(1)),
        model: b"model".as_slice().into(),
        effort: None,
        dialect: 1,
        sequence: 2,
        usage: llm::Usage::ZERO,
        spent: 0,
        jobs: 0,
        messages: Box::new([llm::Message {
            role: llm::Role::User,
            content: Box::new([llm::Block::ToolResult {
                id: b"command".as_slice().into(),
                result: llm::Returned::Owned { outcome },
            }]),
        }]),
    }
}

fn endpoints() -> smith_protocol_translate::Endpoints {
    let mut endpoints = skein_lib::List::with_capacity(1);
    endpoints
        .push(smith_protocol_translate::Endpoint { name: b"provider".as_slice().into(), number: 1, dialect: 1 })
        .expect("endpoint");
    smith_protocol_translate::Endpoints::new(endpoints)
}

#[test]
fn a_job_result_round_trips_each_end() {
    use smith_transcript::{BytesClamp, Exit, JobEnd, JobExit, JobRead, Outcome, TimeoutClamp};
    let exited = JobExit { exit: Exit::TimedOut };
    for end in [JobEnd::Running, JobEnd::Ended(exited), JobEnd::Stopped, JobEnd::Cancelled] {
        let read = JobRead {
            job: 12,
            head: b"after yield".as_slice().into(),
            last: b"last".as_slice().into(),
            dropped: 7,
            output: BytesClamp::Within,
            wait: TimeoutClamp::Within,
            end,
        };
        round_trip_outcome(&Outcome::Job(read));
    }
}

fn round_trip_outcome(value: &smith_transcript::Outcome) {
    use skein_lib::Writer;
    let mut writer =
        Writer::new(usize::try_from(value.measure(&CEILINGS).expect("bounded transcript")).expect("result length"));
    value.write(&CEILINGS, &mut writer).expect("sized encoding");
    let bytes = writer.finish();
    let mut reader = Reader::new(&bytes);
    let decoded = smith_transcript::Outcome::decode(&CEILINGS, &mut reader).expect("result decodes");
    assert_eq!(&decoded, value, "result {value:?}");
    assert!(reader.is_empty(), "the result consumed all bytes");
}

#[test]
fn the_transcripts_effort_bound_equals_the_charters() {
    assert_eq!(smith_transcript::CEILINGS.turn_effort_some, smith_charter::CEILINGS.llm_effort_some);
}

#[test]
fn a_not_run_why_survives_a_round_trip() {
    use skein_lib::{List, Writer};
    use smith_transcript::{AfterFailedWrite, AllowedCalls, CallName, NotRun, NotRunWhy, OutsideChoice, Returned};
    const ALLOWED_CALLS: u32 = 2;
    let mut names = List::with_capacity(ALLOWED_CALLS);
    for name in [b"finish".as_slice(), b"deliver".as_slice()] {
        names.push(CallName { name: name.into() }).expect("room");
    }
    let allowed = AllowedCalls { names };
    for why in [
        NotRunWhy::Stopped,
        NotRunWhy::OutsideChoice(OutsideChoice { only: None }),
        NotRunWhy::OutsideChoice(OutsideChoice { only: Some(allowed) }),
        NotRunWhy::AfterFailedWrite(AfterFailedWrite { call: 12 }),
    ] {
        let value = Returned::NotRun(NotRun { why });
        let mut writer =
            Writer::new(usize::try_from(value.measure(&CEILINGS).expect("bounded transcript")).expect("size"));
        value.write(&CEILINGS, &mut writer).expect("encoding");
        assert_eq!(Returned::decode(&CEILINGS, &mut Reader::new(&writer.finish())).expect("decoding"), value);
    }
}

#[test]
fn a_version_four_transcript_is_refused() {
    let problem = Turn::decode(&CEILINGS, &mut Reader::new(&[0, 4])).expect_err("version four");
    assert_eq!((problem.path, problem.reason), (paths::TURN_VERSION, Reason::Version));
}

#[test]
fn a_version_five_transcript_is_refused() {
    let problem = Turn::decode(&CEILINGS, &mut Reader::new(&[0, 5])).expect_err("version five");
    assert_eq!((problem.path, problem.reason), (paths::TURN_VERSION, Reason::Version));
}

#[test]
fn a_turn_carries_its_dialects_number() {
    let smallest = &crate::support::fixed_values::fixed_value("transcript", 8, "record_turn_smallest.bin");
    for (name, dialect) in [("openai", 3), ("anthropic", 2)] {
        let mut parts = Turn::decode(&CEILINGS, &mut Reader::new(smallest)).expect("turn");
        parts.dialect = dialect;
        let turn = parts;
        let mut writer = skein_lib::Writer::new(
            usize::try_from(turn.measure(&CEILINGS).expect("bounded transcript")).expect("length"),
        );
        turn.write(&CEILINGS, &mut writer).expect("encoding");
        let bytes = writer.finish();
        let decoded = Turn::decode(&CEILINGS, &mut Reader::new(&bytes)).expect("decode number");
        assert_eq!(decoded.dialect, dialect, "{name}");
    }
}

#[test]
fn an_opening_round_trips_each_account_and_backend() {
    use smith_transcript::{Affinity, Backend, Opening, Program};
    for (account, backend) in [
        (None, Backend::Direct),
        (Some(7), Backend::Direct),
        (None, Backend::Program(Program { name: b"claude_code".as_slice().into() })),
        (Some(7), Backend::Program(Program { name: b"claude_code".as_slice().into() })),
    ] {
        let affinity = Affinity { key: [0x42; 16], thread: 7 };
        let opening = Opening { affinity, account, backend };
        let mut writer = skein_lib::Writer::new(
            usize::try_from(opening.measure(&CEILINGS).expect("bounded transcript")).expect("length"),
        );
        opening.write(&CEILINGS, &mut writer).expect("encoding");
        let bytes = writer.finish();
        assert_eq!(Opening::decode(&CEILINGS, &mut Reader::new(&bytes)).expect("opening"), opening, "{account:?}");
    }
}

#[test]
fn saved_resumes_forward_the_same_answer_window_with_or_without_display() {
    use crate::support::replay::{ORDINARY, POPULATED, envelope};
    use smith_domain_session::{llm, record};
    use smith_local_protocol::{StoreError, decode_turns, save_turn};
    use smith_protocol_translate::{decode_resume_transcript, encode_turn, transcript_piece};

    let endpoints = endpoints();
    let mut second = domain_turn(smith_domain_tools::Outcome::Removed);
    let opener = record::Opener {
        system: Some(b"instructions".as_slice().into()),
        affinity: llm::Affinity { key: [3; 16], thread: 0 },
        account: Some(5),
        backend: record::Backend::Direct,
    };
    let mut first = record::Turn {
        kind: record::Kind::First(Box::new(opener)),
        sequence: 1,
        messages: Box::default(),
        ..second.clone()
    };
    let replay = envelope(skein_llm::Provider::OpenAi, ORDINARY);
    let limits = smith_transcript::v8::Limits {
        opaque_bytes: u32::try_from(replay.len()).expect("ordinary replay fits exactly"),
        ..CEILINGS
    };
    let call = llm::Block::ToolCall(llm::ToolCall {
        id: b"command".as_slice().into(),
        name: b"check".as_slice().into(),
        input: b"{}".as_slice().into(),
        call: llm::Decoded::Historical,
        replay: None,
    });
    let answer = second.messages[0].clone();
    let assistant =
        llm::Message { role: llm::Role::Assistant, content: Box::new([llm::Block::Opaque { bytes: replay }, call]) };
    first.messages = Box::new([assistant, answer]);
    second.messages = Box::new([llm::Message {
        role: llm::Role::Assistant,
        content: Box::new([llm::Block::Text { text: b"finished".as_slice().into(), replay: None }]),
    }]);
    let expected_turns = [first.clone(), second.clone()];
    let expected_piece = transcript_piece(&[
        encode_turn(&first, &limits, &endpoints).expect("ordinary opening"),
        encode_turn(&second, &limits, &endpoints).expect("ordinary follow-up"),
    ])
    .expect("ordinary piece");
    let offered =
        |block| Box::new([llm::DisplayReplay { block, bytes: envelope(skein_llm::Provider::OpenAi, POPULATED) }]);
    let source = &first.messages[0].content;
    assert!(record::TurnDisplay::new(0, offered(1), source).is_none(), "a call cannot be overwritten");
    let mut display = record::TurnDisplay::new(0, offered(0), source).expect("fits the opaque position");
    assert!(display.exchange(&mut first));
    assert!(encode_turn(&first, &limits, &endpoints).is_err(), "rich replay exceeds the exact ordinary codec field");
    let rich = encode_turn(&first, &CEILINGS, &endpoints).expect("rich archive fits the larger carrier");
    let archived = smith_protocol_translate::decode_turn(&rich, 1, &CEILINGS, &endpoints).expect("readable archive");
    let llm::Block::Opaque { bytes } = &archived.messages[0].content[0] else { panic!("archive replay") };
    assert_eq!(bytes, &envelope(skein_llm::Provider::OpenAi, POPULATED));
    let working =
        smith_protocol_translate::encode_resume_turn(&first, &limits, &endpoints).expect("ordinary carrier fits");
    assert_eq!(
        smith_protocol_translate::decode_turn(&working, 1, &limits, &endpoints).expect("working turn"),
        expected_turns[0]
    );
    let head = save_turn(1, None, true, &first, &CEILINGS, &endpoints).expect("archival opening");
    let last = save_turn(2, None, false, &second, &CEILINGS, &endpoints).expect("archival follow-up");
    let mut files = [head.bytes, last.bytes];
    let originals = files.clone();
    let (history, _) = decode_turns(&files, &limits, &endpoints).expect("ordinary window fits");
    let (history, forwarded) = history.expect("opened window").into_parts();
    assert_eq!(history.turns.as_ref(), &expected_turns);
    let piece = forwarded.expect("kept forwarding bytes");
    assert_eq!(piece, expected_piece);
    assert_eq!(decode_resume_transcript(&piece, 2, 1, &limits, &endpoints), Ok((Some(history), piece.len())));
    assert_eq!(files, originals);

    second.sequence = 3;
    files[1] = save_turn(3, None, false, &second, &CEILINGS, &endpoints).expect("gap is not an envelope fault").bytes;
    assert_eq!(decode_turns(&files, &limits, &endpoints), Err(StoreError::Malformed));
}
