use jig_client::{Ask, Asker, Handle, Key, Readable, Readout, Watchable, contract as c};
use jig_client_protocol_wire as wire;
use jig_client_protocol_world::{
    client::Story,
    fixtures::{self, PROJECT},
};
use jig_domain_core::{TurnRecord, reads};
use jig_protocol_engine_clients::translate::{activity, objects};
use skein_lib::{Duration, List, Reader, Wall, Writer, length::len_u64};
use smith_transcript::Record;
// These handles belong to this story's single read, activity page and task watch.
const TURN: Handle = Handle { asker: Asker::JIG, number: 31 };
const ACTIVITY: Handle = Handle { asker: Asker::JIG, number: 32 };
const TASK_WATCH: Handle = Handle { asker: Asker::JIG, number: 33 };
// The cancellation is independent of the message request.
const END: Key = Key { asker: Asker::JIG, number: 92 };
const WORDS: Key = Key { asker: Asker::JIG, number: 91 };
// The fixture creates its first task at 1; 9 is absent.
const ABSENT: u64 = 9;
// The worker's turn follows the run beginning and durable message at position 4.
const COMMITTED_TURN: u64 = 4;
const WAIT: Duration = Duration::from_secs(1);
// A disconnect shorter than the read deadline lets the same store reopen.
const OFFLINE: Duration = Duration::from_millis(100);

#[test]
fn an_absent_turn_is_unknown_through_the_client() {
    let mut story = Story::live(fixtures::SEED);
    assert_eq!(
        read_once(&mut story, c::Read::Turn { task: ABSENT, attempt: 1, turn: 1 }),
        Readout::Jig(c::ReadResult::None(c::ReadNone::Unknown))
    );
}

fn committed_story(mut story: Story) -> (Story, u64) {
    let task = story.running_task();
    let words = c::Text::new(Box::from(b"Please continue".as_slice()), 32).expect("bounded words");
    story.send(WORDS, Ask::Jig(Box::new(c::Ask::Message { project: PROJECT, task, words })));
    assert!(story.run_until(|s| !s.answered(WORDS).is_empty(), WAIT));
    story.watch(TASK_WATCH, Watchable::Jig(c::Subject::Task { task }));
    assert!(story.run_until(|s| s.thread_activity(TASK_WATCH, task) >= COMMITTED_TURN, WAIT));
    (story, task)
}

fn committed_turn(story: Story) -> (Story, c::ArchivedTurn) {
    let (mut story, task) = committed_story(story);
    story.read(ACTIVITY, Readable::Jig(c::Read::Activity { task, before: None, thinking: false }));
    assert!(story.run_until(|s| !s.pages(ACTIVITY).is_empty(), WAIT));
    let pages = story.pages(ACTIVITY);
    let [Readout::Jig(c::ReadResult::Value(c::ReadValue::Activity(page)))] = pages.as_slice() else {
        panic!("activity page: {pages:?}")
    };
    let archive = page
        .rows
        .iter()
        .find_map(|line| {
            if let c::DecodedActivityLine { decoded: Some(archive), .. } = line { Some(archive.clone()) } else { None }
        })
        .expect("the committed turn's archive");
    (story, archive)
}

#[test]
fn a_committed_turn_is_read_whole_through_the_client() {
    let (mut story, archive) = committed_turn(Story::reading_chat(fixtures::SEED));
    let c::TurnRead::Decoded(turn) = &archive.turn else { panic!("decoded activity turn") };
    assert!(!turn.cut);
    assert_eq!(read_archive(&mut story, &archive), archive);
}

#[test]
fn an_activity_size_marker_keeps_its_bytes_through_the_client() {
    let body = fixtures::large_turn();
    let bytes = len_u64(body.len());
    assert!(bytes > u64::from(fixtures::TURN_PAGE_BYTES));
    let story = Story::reading_chat_with(fixtures::SEED, body, fixtures::domain_limits(), fixtures::turn_page_limits());
    let (_, archive) = committed_turn(story);
    assert_eq!(archive.turn, c::TurnRead::Undecodable { why: c::TurnProblem::TooLarge { bytes } });
}

// Wait past the terminal for another exchange, and retain every Page for this handle.
fn read_once(story: &mut Story, read: c::Read) -> Readout {
    story.read(TURN, Readable::Jig(read));
    assert!(story.run_until(|s| !s.pages(TURN).is_empty(), WAIT));
    let exchanges = story.exchanges();
    assert!(!story.run_until(|_| false, WAIT));
    assert_eq!(story.exchanges(), exchanges);
    let pages = story.pages(TURN);
    let [page] = pages.as_slice() else { panic!("one terminal: {pages:?}") };
    page.clone()
}

fn archive_read(archive: &c::ArchivedTurn) -> c::Read {
    c::Read::Turn { task: archive.task, attempt: archive.name.attempt, turn: archive.name.number }
}

fn read_archive(story: &mut Story, archive: &c::ArchivedTurn) -> c::ArchivedTurn {
    let page = read_once(story, archive_read(archive));
    let Readout::Jig(c::ReadResult::Value(c::ReadValue::Turn(turn))) = page else { panic!("whole turn: {page:?}") };
    *turn
}

#[test]
fn a_page_sized_turn_is_read_whole_once() {
    let body = fixtures::callable_turn();
    let bytes = len_u64(body.len());
    let story = Story::reading_chat_with(
        fixtures::SEED,
        body.clone(),
        fixtures::domain_limits(),
        fixtures::turn_overlap_limits(),
    );
    let (mut story, mut archive) = committed_turn(story);
    let (single, activity) = story.turn_row_costs(&archive, body);
    assert!(single <= fixtures::TURN_OVERLAP_BYTES, "single row: {single}, activity: {activity}");
    assert!(fixtures::TURN_OVERLAP_BYTES < activity, "single row: {single}, activity: {activity}");
    assert_eq!(archive.turn, c::TurnRead::Undecodable { why: c::TurnProblem::TooLarge { bytes } });
    let single_turn = read_archive(&mut story, &archive);
    let c::TurnRead::Decoded(turn) = &single_turn.turn else { panic!("decoded turn") };
    assert!(!turn.cut);
    let [message] = turn.messages.as_slice() else { panic!("source message") };
    let [c::Block::Text(text), c::Block::Call(call)] = message.blocks.as_slice() else { panic!("source blocks") };
    assert_eq!(text.bytes(), fixtures::TURN_TEXT);
    assert_eq!(call.tool.bytes(), fixtures::TURN_TOOL);
    assert_eq!(call.input.bytes(), fixtures::TURN_INPUT);
    assert_eq!(call.number, fixtures::TURN_CALL_NUMBER);
    archive.turn = single_turn.turn.clone();
    assert_eq!(single_turn, archive);
}

fn restart_story(story: &mut Story) {
    story.restart_engine(OFFLINE);
    assert!(story.run_until(|s| s.client.link().state == jig_client::Link::Live, WAIT));
}

#[test]
fn a_turn_read_after_restart_keeps_its_archive() {
    let (mut story, archive) = committed_turn(Story::reading_chat(fixtures::SEED));
    restart_story(&mut story);
    assert_eq!(read_archive(&mut story, &archive), archive);
}

fn oversized_turn(client: jig_client_domain::Limits, core: &jig_test_domain::Limits) {
    let body = fixtures::large_turn();
    assert_eq!(len_u64(body.len()), fixtures::LARGE_TURN_BYTES);
    let story = Story::reading_chat_with(fixtures::SEED, body, client, *core);
    let (mut story, task) = committed_story(story);
    assert_eq!(
        read_once(&mut story, c::Read::Turn { task, attempt: 1, turn: 1 }),
        Readout::Jig(c::ReadResult::None(c::ReadNone::TooLarge { bytes: fixtures::LARGE_TURN_BYTES }))
    );
}

#[test]
fn a_single_turn_past_the_engine_bound_keeps_its_size() {
    oversized_turn(fixtures::domain_limits(), &fixtures::turn_page_limits());
}

#[test]
fn a_single_turn_past_the_client_bound_keeps_its_size() {
    let mut client = fixtures::domain_limits();
    // The body fits the engine's usual read bound, but not this client document.
    client.document_bytes = u64::from(fixtures::TURN_PAGE_BYTES);
    oversized_turn(client, &fixtures::owner_limits());
}

#[test]
fn an_invisible_turn_is_unknown_after_its_task_ends() {
    let (mut story, archive) = committed_turn(Story::reading_chat(fixtures::SEED));
    story.send(
        END,
        Ask::Jig(Box::new(c::Ask::Cancel {
            project: PROJECT,
            task: archive.task,
            reason: c::Text::new(b"done".as_slice().into(), 32).expect("bounded reason"),
            grace: None,
        })),
    );
    assert!(story.run_until(|s| s.phase(archive.task) == Some(c::Phase::Cancelled), WAIT));
    story.hide_turn_task();
    restart_story(&mut story);
    assert_eq!(read_once(&mut story, archive_read(&archive)), Readout::Jig(c::ReadResult::None(c::ReadNone::Unknown)));
}

fn activity_page(story: &mut Story, handle: Handle, read: c::Read) -> c::ActivityPage {
    story.read(handle, Readable::Jig(read));
    assert!(story.run_until(|s| !s.pages(handle).is_empty(), WAIT));
    let pages = story.pages(handle);
    let [Readout::Jig(c::ReadResult::Value(c::ReadValue::Activity(page)))] = pages.as_slice() else {
        panic!("one activity page: {pages:?}")
    };
    *page.clone()
}

#[test]
fn a_page_beside_a_line_reads_both_ways_through_the_engine() {
    // Four durable lines fit two pages; the worker then waits without adding rows.
    const EARLIER: Handle = Handle { asker: Asker::JIG, number: 34 };
    const LATER: Handle = Handle { asker: Asker::JIG, number: 35 };
    const NEWEST: Handle = Handle { asker: Asker::JIG, number: 36 };
    let (mut story, task) = committed_story(Story::reading_chat(fixtures::SEED));
    let tail = activity_page(&mut story, ACTIVITY, c::Read::Activity { task, before: None, thinking: false });
    assert_eq!(tail.rows.iter().map(|row| row.source.position).collect::<Vec<_>>(), [4, 3]);
    assert!(tail.before.is_some());
    assert_eq!(tail.after, None);
    let earlier = activity_page(
        &mut story,
        EARLIER,
        c::Read::ActivityBeside { task, position: 3, side: c::Side::Earlier, thinking: false },
    );
    assert_eq!(earlier.rows.iter().map(|row| row.source.position).collect::<Vec<_>>(), [2, 1]);
    assert_eq!(earlier.before, None);
    assert_eq!(earlier.after, None);
    // Keep the oldest line, then read upward beside held lines to recover the end.
    let later = activity_page(
        &mut story,
        LATER,
        c::Read::ActivityBeside { task, position: 1, side: c::Side::Later, thinking: false },
    );
    assert_eq!(later.rows.iter().map(|row| row.source.position).collect::<Vec<_>>(), [2, 3]);
    assert_eq!(later.before, None);
    assert!(later.after.is_some());
    let newest = activity_page(
        &mut story,
        NEWEST,
        c::Read::ActivityBeside { task, position: 3, side: c::Side::Later, thinking: false },
    );
    assert_eq!(newest.before, None);
    assert_eq!(newest.after, None);
    let mut window = vec![earlier.rows.get(1).expect("oldest line").clone()];
    window.extend(later.rows.into_boxed().into_vec());
    window.extend(newest.rows.into_boxed().into_vec());
    assert_eq!(window.iter().map(|row| row.source.position).collect::<Vec<_>>(), [1, 2, 3, 4]);
    assert!(window.last().expect("committed turn").decoded.is_some());
    let recovered = window.get(2..).expect("recovered tail").iter().rev().cloned().collect::<Vec<_>>();
    assert_eq!(recovered, tail.rows.into_boxed().into_vec());
}

#[test]
fn a_message_past_text_reads_back_whole_through_the_engine() {
    // The fixture's people.words is 64; a 33-byte message passes its client's text of 32.
    let mut client = fixtures::domain_limits();
    client.text = 32;
    client.long_text = 128;
    let core = fixtures::owner_limits();
    let words = vec![b'w'; 33].into_boxed_slice();
    assert!(words.len() > usize::try_from(client.text).expect("text fits"));
    assert!(words.len() <= usize::try_from(client.long_text).expect("long_text fits"));
    assert!(words.len() <= usize::try_from(core.engine.people.words).expect("people.words fits"));
    let mut story = Story::reading_chat_with(fixtures::SEED, fixtures::turn_bytes(), client, core);
    let task = story.running_task();
    story.send(
        WORDS,
        Ask::Jig(Box::new(c::Ask::Message {
            project: PROJECT,
            task,
            words: c::Text::new(words.clone(), 128).expect("whole words"),
        })),
    );
    assert!(story.run_until(|s| !s.answered(WORDS).is_empty(), WAIT));
    assert!(
        story.answered(WORDS).iter().any(|answer| matches!(
            answer,
            jig_client::Outcome::Answered(jig_client::Answered::Jig(c::Answer::Done(_)))
        ))
    );
    let page = activity_page(&mut story, ACTIVITY, c::Read::Activity { task, before: None, thinking: false });
    let read = page
        .rows
        .iter()
        .find_map(|row| match &row.source.line {
            c::Activity::Words { words, by: c::Requester::Person(_), .. } => Some(words),
            _ => None,
        })
        .expect("person's activity line");
    assert_eq!(read.bytes(), words.as_ref());
}

// The component's core peer supplies the carrier; the core world checks who gets each mark.
fn private_turn() -> TurnRecord {
    use smith_transcript::v8 as s;
    let mut turn = smith_transcript::decode_archived(&s::CEILINGS, &fixtures::callable_turn()).expect("callable turn");
    turn.system = Some(Box::from(b"## Preferences\n\n1. A private preference\n\n## Work\nDo the work.\n".as_slice()));
    turn_record(&turn)
}

fn turn_record(turn: &smith_transcript::v8::Turn) -> TurnRecord {
    TurnRecord {
        opens_window: true,
        task: 1,
        attempt: 1,
        turn: 1,
        spent: 1,
        read: None,
        at: Wall::EPOCH,
        transcript: turn.encode(&smith_transcript::CEILINGS).expect("bounded fixture turn"),
    }
}

const PRIVATE_MARKER: &[u8] = b"earlier private result marker";
const PUBLIC_TOOL: &[u8] = b"public_tool";
// Tool projection must fit even before the replay copy is shortened.
const RESULT: &[u8] = b"Ordinary result kept with the tool call.";

#[derive(Clone, Copy)]
pub(super) enum ReplayFixture {
    Reasoning { pad: usize, quotes: usize },
    Cleared { pad: usize },
    Malformed,
    Unrelated,
}

const REASONING: ReplayFixture = ReplayFixture::Reasoning { pad: 0, quotes: 0 };

fn clear(replay: &[ReplayFixture]) -> Vec<ReplayFixture> {
    replay
        .iter()
        .map(|fixture| match *fixture {
            ReplayFixture::Reasoning { pad, .. } => ReplayFixture::Cleared { pad },
            other => other,
        })
        .collect()
}

fn replay_block(fixture: ReplayFixture, withheld: bool) -> smith_transcript::v8::Block {
    use ReplayFixture::{Cleared, Malformed, Reasoning, Unrelated};
    use smith_transcript::v8 as s;
    let (tag, json) = match (fixture, withheld) {
        (Reasoning { pad, quotes }, false) => {
            let cipher = "x".repeat(pad);
            let quotes = r#"\""#.repeat(quotes);
            (
                3,
                format!(
                    r#"{{"type":"reasoning","id":"rs_one","encrypted_content":"cipher one{cipher}","summary":[{{"type":"summary_text","text":"earlier private result marker{quotes}"}}]}}"#
                ),
            )
        }
        (Reasoning { pad, .. }, true) | (Cleared { pad }, _) => {
            let cipher = "x".repeat(pad);
            (
                3,
                format!(
                    r#"{{"type":"reasoning","id":"rs_one","encrypted_content":"cipher one{cipher}","summary":[]}}"#
                ),
            )
        }
        (Unrelated, _) => (2, String::from(r#"{"type":"thinking","signature":"unrelated"}"#)),
        (Malformed, _) => {
            let bytes: Box<[u8]> = if withheld { Box::new([]) } else { Box::from(PRIVATE_MARKER) };
            return s::Block::Opaque(s::Opaque { dialect: 3, bytes });
        }
    };
    let mut bytes = Writer::new(7 + json.len());
    bytes.put(&[0, 1, tag]).expect("envelope header");
    bytes.put(&u32::try_from(json.len()).expect("small payload").to_be_bytes()).expect("payload length");
    bytes.put(json.as_bytes()).expect("payload");
    s::Block::Opaque(s::Opaque { dialect: u32::from(tag), bytes: bytes.finish() })
}

fn replay_turn(replay: &[ReplayFixture], private_call: bool, withheld: bool) -> TurnRecord {
    replay_turn_with_calls(replay, private_call, withheld, 1)
}

fn replay_turn_with_calls(replay: &[ReplayFixture], private_call: bool, withheld: bool, calls: u32) -> TurnRecord {
    use smith_transcript::v8 as s;
    let mut turn = smith_transcript::decode_archived(&s::CEILINGS, &fixtures::callable_turn()).expect("callable turn");
    let message = turn.messages.get(0).expect("callable message");
    let [s::Block::Text(text), s::Block::Call(call)] = message.blocks.as_slice() else { panic!("callable blocks") };
    let mut call = call.clone();
    let redacted_call = withheld && private_call;
    if !private_call {
        call.name = Box::from(PUBLIC_TOOL);
    } else if redacted_call {
        call.input = Box::from(b"{}".as_slice());
    }
    let mut blocks = List::with_capacity(u32::try_from(replay.len()).expect("small mix") + 1 + calls);
    for &fixture in replay {
        blocks.push(replay_block(fixture, withheld)).expect("one replay block per fixture");
    }
    blocks.push(s::Block::Text(text.clone())).expect("ordinary text");
    let mut results = List::with_capacity(calls);
    let result = if redacted_call { jig_protocol_transcript::WITHHELD.as_bytes() } else { RESULT };
    for index in 0..calls {
        let mut call = call.clone();
        if index > 0 {
            call.id = format!("display_call_{index}").into_bytes().into_boxed_slice();
        }
        let id = call.id.clone();
        blocks.push(s::Block::Call(call)).expect("one block per call");
        let returned = s::Returned::Said(s::Said { text: Box::from(result), error: false });
        results.push(s::Block::Result(s::ToolResult { id, returned })).expect("one result per call");
    }
    turn.messages = List::from_boxed(Box::new([
        s::Message { role: s::Role::Assistant, blocks },
        s::Message { role: s::Role::User, blocks: results },
    ]));
    turn_record(&turn)
}

fn activity_archive(
    record: &TurnRecord,
    withheld: bool,
    private: &jig_protocol_transcript::Private,
    limits: &wire::Limits,
) -> wire::ArchivedTurn {
    use jig_domain_tasks as tasks;
    let line = tasks::ActivityLine {
        task: record.task,
        position: COMMITTED_TURN,
        at: record.at,
        line: tasks::Line::Turn { reply: 1, attempt: record.attempt, turn: record.turn, read: record.read },
    };
    let turn =
        if withheld { reads::PageTurn::Withheld(record.clone()) } else { reads::PageTurn::Carried(record.clone()) };
    let row = activity::page_turn(record.task, &line, Some(&turn), private, limits).expect("activity fits");
    let bytes = row.encode(limits).expect("wire row encodes");
    wire::DecodedActivityLine::decode(limits, &mut Reader::new(&bytes))
        .expect("wire row decodes")
        .decoded
        .expect("activity carries the turn")
}

fn named_archive(
    record: &TurnRecord,
    withheld: bool,
    private: &jig_protocol_transcript::Private,
    limits: &wire::Limits,
) -> wire::ArchivedTurn {
    let value = if withheld {
        reads::EndedValue::WithheldTurn(record.clone())
    } else {
        reads::EndedValue::Turn(record.clone())
    };
    let answer = reads::Answer::Ended(Box::new(reads::Ended { value, at: Some(record.at), by: None }));
    let value = objects::document(&answer, &[], private, limits).expect("named read fits");
    let bytes = value.encode(limits).expect("wire value encodes");
    let wire::ReadValue::Turn(archive) =
        wire::ReadValue::decode(limits, &mut Reader::new(&bytes)).expect("wire value decodes")
    else {
        panic!("named read carries the turn")
    };
    archive
}

pub(super) fn check_replay_archives(
    replay: &[ReplayFixture],
    private_call: bool,
    tight: bool,
    spare: u32,
    opt_in: bool,
) {
    let record = replay_turn(replay, private_call, false);
    let ordinary = replay_turn(&clear(replay), private_call, false);
    let redacted = replay_turn(replay, private_call, true);
    let base = if tight { ordinary.transcript.len() } else { record.transcript.len() };
    let cap = u32::try_from(base.max(redacted.transcript.len())).expect("small turn") + spare;
    let limits = wire::Limits { turn_carried_bytes: cap, ..wire::CEILINGS };
    let fits = len_u64(record.transcript.len()) <= u64::from(cap);
    let carried = if fits { &record.transcript } else { &ordinary.transcript };
    let private = jig_protocol_transcript::Private {
        title: Box::new([]),
        tools: List::from_boxed(Box::new([Box::from(fixtures::TURN_TOOL)])),
    };
    for (withheld, expected, base) in
        [(false, carried, &ordinary.transcript), (true, &redacted.transcript, &redacted.transcript)]
    {
        for archive in [
            activity_archive(&record, withheld, &private, &limits),
            named_archive(&record, withheld, &private, &limits),
        ] {
            let wire::TurnBytes::Carried(carried) = archive.turn else { panic!("turn stays readable") };
            // Pin all carried bytes, including malformed opaque envelopes for authorized readers.
            assert_eq!(&carried.bytes, expected);
            if withheld {
                assert!(skein_lib::bytes::find(&carried.bytes, PRIVATE_MARKER).is_none());
            }
            let projection = jig_protocol_transcript::Limits::new(
                limits.turn_carried_bytes,
                c::TurnLimits { messages: 8, blocks: 16, text: 4096, outcome: 128 },
            );
            let mut shown = if opt_in {
                jig_protocol_transcript::conversation_with_thinking(&projection, &carried.bytes)
            } else {
                jig_protocol_transcript::conversation(&projection, &carried.bytes)
            }
            .expect("a display cannot break the ordinary projection");
            let thinking = take_thinking(&mut shown);
            let entries = if withheld || !fits || !opt_in {
                0
            } else {
                replay.iter().filter(|r| matches!(r, ReplayFixture::Reasoning { .. })).count()
            };
            if entries == 0 {
                assert_eq!(thinking.as_slice(), &[]);
            } else {
                assert_eq!(thinking.len(), 1);
                let mut lines = thinking[0].bytes().split(|byte| *byte == b'\n');
                assert_eq!(lines.clone().count(), entries);
                assert!(lines.all(|line| line.starts_with(PRIVATE_MARKER)));
            }
            assert_eq!(jig_protocol_transcript::conversation(&projection, base).expect("ordinary decode"), shown);
        }
    }
}

#[test]
fn activity_and_named_turns_strip_summary_bytes_for_withheld_readers() {
    for private_call in [true, false] {
        check_replay_archives(&[REASONING], private_call, false, 0, true);
    }
}

fn private_turn_over_wire(record: TurnRecord, person: u64, withheld: bool) -> c::ArchivedTurn {
    use jig_domain_core as core;
    use jig_engine_clients_kit::fixtures as engine;
    let mut settings = engine::settings();
    settings.private = jig_protocol_transcript::Private {
        title: Box::from(b"Preferences".as_slice()),
        tools: List::from_boxed(Box::new([Box::from(fixtures::TURN_TOOL)])),
    };
    let mut peer = engine::Peer::started(&settings);
    let exchange = peer.post_link(&peer.printed_link());
    peer.answer_signed_in(engine::FIRST_SIGN_IN, person);
    peer.answer_kept(engine::FIRST_SIGN_IN);
    let answer = peer.sign_in_answer(exchange);
    let mut bearer = Writer::new(61);
    bearer.put(b"Bearer ").expect("prefix");
    skein_lib::base64::encode(
        skein_lib::base64::Alphabet::Url,
        answer.token.as_ref().expect("fake bearer").expose(),
        &mut bearer,
    )
    .expect("bearer fits");
    let bearer = bearer.finish();
    let limits = engine::limits().wire;
    let read = c::Read::Turn { task: record.task, attempt: record.attempt, turn: record.turn };
    let owned = jig_client_protocol_link::translate::reads::owned(Readable::Jig(read.clone()), &limits)
        .expect("turn read envelope");
    let mut bytes = Writer::new(skein_lib::length::usize_of(
        owned.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture"),
    ));
    owned.write(&jig_client_protocol_wire::CEILINGS, &mut bytes).expect("measured read");
    let socket = peer.post(b"/jig/v1/read", bytes.finish(), Some(&bearer));
    let Some(core::engine::party::In::Read { reader: core::reads::Reader::Party { reply, sign_in }, read: requested }) =
        peer.take_party()
    else {
        panic!("read reaches core")
    };
    assert_eq!(sign_in, engine::FIRST_SIGN_IN);
    assert_eq!(requested, reads::Read::Turn { task: record.task, attempt: record.attempt, turn: record.turn });
    assert!(peer.answered(socket).is_none());
    peer.answer_read(
        reply,
        reads::Answer::Ended(Box::new(reads::Ended {
            value: if withheld { reads::EndedValue::WithheldTurn(record) } else { reads::EndedValue::Turn(record) },
            at: Some(skein_lib::Wall::EPOCH),
            by: None,
        })),
    );
    let wire::ReadAnswer::Value(envelope) =
        wire::ReadAnswer::decode(&limits, &mut Reader::new(peer.answered(socket).expect("wire answer")))
            .expect("read answer")
    else {
        panic!("turn value")
    };
    let limits = jig_client_protocol_link::Limits::new(fixtures::domain_limits(), 1).expect("client limits");
    let c::ReadValue::Turn(archive) =
        jig_client_protocol_link::translate::reads::value(envelope.record.as_ref(), &limits)
            .expect("client decodes turn")
    else {
        panic!("decoded archive")
    };
    *archive
}

#[test]
fn a_turns_private_parts_reach_its_person_alone_over_the_wire() {
    const P: u64 = jig_engine_clients_kit::fixtures::FIRST_PERSON;
    const Q: u64 = P + 1;
    for (person, withheld) in [(P, false), (Q, true)] {
        let record = private_turn();
        let whole = record.transcript.clone();
        let archive = private_turn_over_wire(record, person, withheld);
        assert_eq!((archive.task, archive.name.attempt, archive.name.number, archive.cumulative), (1, 1, 1, 1));
        let c::TurnRead::Decoded(turn) = archive.turn else { panic!("whole decoded turn") };
        assert!(!turn.cut);
        let expected_system = if withheld {
            format!("## Preferences\n\n{}\n\n## Work\nDo the work.\n", jig_protocol_transcript::WITHHELD).into_bytes()
        } else {
            b"## Preferences\n\n1. A private preference\n\n## Work\nDo the work.\n".to_vec()
        };
        let system = turn
            .messages
            .iter()
            .find(|message| message.speaker == c::Speaker::System)
            .expect("system text is inspected by a whole-turn read");
        let [c::Block::Text(text)] = system.blocks.as_slice() else { panic!("system block") };
        assert_eq!(text.bytes(), expected_system, "person {person}'s section");
        let message =
            turn.messages.iter().find(|message| message.speaker != c::Speaker::System).expect("source message");
        let [c::Block::Text(text), c::Block::Call(call)] = message.blocks.as_slice() else { panic!("source blocks") };
        assert_eq!(text.bytes(), fixtures::TURN_TEXT);
        assert_eq!(call.tool.bytes(), fixtures::TURN_TOOL);
        assert_eq!(call.number, fixtures::TURN_CALL_NUMBER);
        assert_eq!(call.input.bytes(), if withheld { b"{}" } else { fixtures::TURN_INPUT });
        if !withheld {
            let limits = jig_protocol_transcript::Limits::new(
                4096,
                c::TurnLimits { messages: 8, blocks: 8, text: 4096, outcome: 128 },
            );
            assert_eq!(turn, jig_protocol_transcript::decode(&limits, &whole).expect("requester's whole turn"));
        }
    }
}

pub(super) fn take_thinking(turn: &mut c::Turn) -> Vec<c::Text> {
    let mut thinking = Vec::new();
    for message in turn.messages.iter_mut() {
        let blocks = std::mem::replace(&mut message.blocks, List::with_capacity(0));
        let kept = blocks.into_boxed().into_iter().filter_map(|block| {
            if let c::Block::Thinking(text) = block {
                assert_eq!(message.speaker, c::Speaker::Assistant);
                thinking.push(text);
                None
            } else {
                Some(block)
            }
        });
        message.blocks = List::from_boxed(kept.collect::<Box<[_]>>());
    }
    thinking
}

fn activity_thinking(page: &mut c::ActivityPage) -> Vec<c::Text> {
    let mut thinking = Vec::new();
    for row in page.rows.iter_mut() {
        if let Some(c::ArchivedTurn { turn: c::TurnRead::Decoded(turn), .. }) = &mut row.decoded {
            thinking.extend(take_thinking(turn));
        }
    }
    thinking
}

fn same_wire_read(ordinary: &c::Read, display: &c::Read) {
    use jig_client_protocol_link::translate::reads::owned;
    let encoded = |read: &c::Read| {
        owned(Readable::Jig(read.clone()), &wire::CEILINGS)
            .expect("owned read")
            .encode(&wire::CEILINGS)
            .expect("wire read")
    };
    assert_eq!(encoded(ordinary), encoded(display));
}

#[test]
fn a_local_activity_selection_survives_the_tail_cursor_and_beside_reads() {
    let record = replay_turn(&[REASONING], false, false);
    let mut client = fixtures::domain_limits();
    client.rows = 8;
    client.turn_text = 4096;
    client.turn_bytes = 4096;
    let story = Story::reading_chat_with(fixtures::SEED, record.transcript, client, fixtures::owner_limits());
    let (mut story, task) = committed_story(story);
    let handle = |number| Handle { asker: Asker::JIG, number };
    let plain = c::Read::Activity { task, before: None, thinking: false };
    let selected = c::Read::Activity { task, before: None, thinking: true };
    same_wire_read(&plain, &selected);
    let base = activity_page(&mut story, handle(61), plain);
    let mut shown = activity_page(&mut story, handle(62), selected);
    assert_eq!(activity_thinking(&mut shown).iter().map(c::Text::bytes).collect::<Vec<_>>(), [PRIVATE_MARKER]);
    assert_eq!(shown, base);

    // Two later words fill the new tail; its continuation now carries the reasoning turn.
    for number in [93, 94] {
        let words = c::Text::new(Box::from(b"Later words".as_slice()), 32).expect("bounded words");
        story.send(
            Key { asker: Asker::JIG, number },
            Ask::Jig(Box::new(c::Ask::Message { project: PROJECT, task, words })),
        );
    }
    assert!(story.run_until(|s| s.thread_activity(TASK_WATCH, task) == 6, WAIT));
    let tail = activity_page(&mut story, handle(63), c::Read::Activity { task, before: None, thinking: true });
    assert_eq!(tail.rows.iter().map(|row| row.source.position).collect::<Vec<_>>(), [6, 5]);
    let before = tail.before;
    assert!(before.is_some());
    let plain = c::Read::Activity { task, before: before.clone(), thinking: false };
    let selected = c::Read::Activity { task, before, thinking: true };
    same_wire_read(&plain, &selected);
    let base = activity_page(&mut story, handle(64), plain);
    let mut shown = activity_page(&mut story, handle(65), selected);
    assert_eq!(activity_thinking(&mut shown).iter().map(c::Text::bytes).collect::<Vec<_>>(), [PRIVATE_MARKER]);
    assert_eq!(shown, base);

    let plain = c::Read::ActivityBeside { task, position: 5, side: c::Side::Earlier, thinking: false };
    let selected = c::Read::ActivityBeside { task, position: 5, side: c::Side::Earlier, thinking: true };
    same_wire_read(&plain, &selected);
    let base = activity_page(&mut story, handle(66), plain);
    let mut shown = activity_page(&mut story, handle(67), selected);
    assert_eq!(activity_thinking(&mut shown).iter().map(c::Text::bytes).collect::<Vec<_>>(), [PRIVATE_MARKER]);
    assert_eq!(shown, base);
}

#[test]
fn a_tight_turn_carrier_preserves_chat_and_the_whole_archive() {
    // The ordinary reasoning envelope (including its opaque cipher) fits one
    // document. The optional JSON quotes alone take the rich turn past it.
    let replay = [ReplayFixture::Reasoning { pad: 7400, quotes: 512 }];
    let ordinary = replay_turn(&clear(&replay), false, false);
    let rich = replay_turn(&replay, false, false);
    let carry = u32::try_from(ordinary.transcript.len()).unwrap();
    let document = fixtures::TURN_PAGE_BYTES;
    assert!(carry < document);
    assert!(len_u64(rich.transcript.len()) > u64::from(document));
    assert!(len_u64(rich.transcript.len()) < u64::from(fixtures::MESSAGE_BYTES));
    let client =
        jig_client_domain::Limits { document_bytes: u64::from(document), rows: 8, ..fixtures::domain_limits() };
    let read = |record: TurnRecord, thinking| {
        let story = Story::reading_chat_with(fixtures::SEED, record.transcript, client, fixtures::owner_limits());
        let (mut story, task) = committed_story(story);
        story.bound_archive_replies(carry, document);
        let page = activity_page(&mut story, ACTIVITY, c::Read::Activity { task, before: None, thinking });
        let turn = page.rows.iter().find_map(|row| row.decoded.as_ref()).expect("turn in activity");
        assert!(matches!(turn.turn, c::TurnRead::Decoded(_)));
        let archive = read_archive(&mut story, turn);
        (page, archive)
    };
    assert_eq!(read(rich, true), read(ordinary, false));
}

pub(super) fn check_display_window(
    replay: &[ReplayFixture],
    calls: u32,
    blocks: u32,
    text: u32,
    bytes: u64,
    positions: [u64; 4],
) {
    use jig_client::thread::{Limits, Thread};
    let record = replay_turn_with_calls(replay, false, false, calls);
    let limits = jig_protocol_transcript::Limits::new(
        u32::try_from(record.transcript.len()).expect("short transcript"),
        c::TurnLimits { messages: 2, blocks, text, outcome: 28 },
    );
    let ordinary_record = replay_turn_with_calls(&clear(replay), false, false, calls);
    let ordinary = jig_protocol_transcript::conversation(&limits, &ordinary_record.transcript).expect("ordinary turn");
    let display =
        jig_protocol_transcript::conversation_with_thinking(&limits, &record.transcript).expect("display turn");
    let mut without = display.clone();
    let thinking = take_thinking(&mut without);
    assert_eq!(without, ordinary);
    let summaries = replay.iter().filter(|r| matches!(r, ReplayFixture::Reasoning { .. })).count();
    if usize::try_from(blocks).expect("small block count")
        > replay.len() + usize::try_from(calls).expect("small call count") + 1
        && text >= 1024
        && summaries > 0
    {
        assert_eq!(thinking.len(), 1);
        assert_eq!(thinking[0].bytes().split(|byte| *byte == b'\n').count(), summaries);
    }

    let page = |turn: &c::Turn, positions: &[u64], older| {
        let rows = positions
            .iter()
            .map(|pos| {
                let number = u32::try_from(*pos).expect("small position");
                c::DecodedActivityLine {
                    source: Box::new(c::ActivityLine {
                        task: 1,
                        position: *pos,
                        at: Wall::EPOCH,
                        line: c::Activity::Turn { reply: *pos, attempt: 1, turn: number, read: None },
                    }),
                    decoded: Some(c::ArchivedTurn {
                        task: 1,
                        name: c::TurnName { attempt: 1, number },
                        cumulative: 1,
                        read: None,
                        at: Wall::EPOCH,
                        turn: c::TurnRead::Decoded(turn.clone()),
                    }),
                }
            })
            .collect::<Box<[_]>>();
        c::ActivityPage { rows: List::from_boxed(rows), before: older, after: None, cut: false }
    };
    let limits = Limits { lines: 5, bytes, text, live: text };
    let mut base = Thread::new(1, &limits);
    let mut shown = Thread::new(1, &limits).with_thinking();
    for (thread, turn) in [(&mut base, &ordinary), (&mut shown, &display)] {
        let older = c::Cursor { value: c::Bytes::new(b"fixture".as_slice().into(), 16).expect("short cursor") };
        assert!(thread.moved(positions[3]).is_some());
        assert_eq!(thread.accept(page(turn, &positions[2..], Some(older))), None);
        assert!(thread.older().is_some());
        assert_eq!(thread.accept(page(turn, &positions[..2], None)), None);
    }
    assert_eq!(shown.lines.edges, base.lines.edges);
    let mut shown = c::ActivityPage { rows: shown.lines.rows, before: None, after: None, cut: false };
    let ordinary_weight = base.lines.rows.iter().map(c::DecodedActivityLine::weight).sum::<u64>();
    let display_weight = shown.rows.iter().map(c::DecodedActivityLine::weight).sum::<u64>();
    assert!(display_weight <= bytes.max(ordinary_weight));
    activity_thinking(&mut shown);
    assert_eq!(shown.rows, base.lines.rows);
    assert!(shown.rows.as_slice().windows(2).all(|rows| rows[0].source.position > rows[1].source.position));
}
