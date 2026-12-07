//! Following the conversation (temper/docs/design/client/tui/pages/chat.md, 1, Reading back).

use super::*;
use smith_transcript as s;
use temper_client_protocol_wire::v1::Outcome;

// The task and attempt of records::turn_line.
pub(super) const CHAT: u64 = 7;
const ATTEMPT: u64 = 44;
const REPLY: &str = "Hello has no goals yet. This chat is task 1.";
const LONG_QUESTION: &str = "Give Hello a long answer";
const CALL_QUESTION: &str = "What goals does Hello have?";
const WORKED: &str = "Worked for 10 s · 00:00";
const LONG_LAST: &str = "The last line of the answer.";
// The two QA cases run at 80x24, the size supplied by home_host's start.
const JUST_OVER: u32 = 4; // Includes the completed turn's time, its blank, and the pinned row.
const LONG_PARAGRAPHS: u32 = 12;
const RESULT_LINES: usize = 24; // Each line fits on one row; together they overflow the frame.
const RUN_END: u64 = Duration::from_secs(10).as_nanos();
const FINISHED: u64 = 2; // The turn is position 1, the run's end position 2.

fn ask_from_launchpad(question: &str) -> (Host, Duties) {
    let mut host = home_host(false);
    let duties = send_words(&mut host, question);
    let duties = admit(&mut host, duties);
    let (exchange, _) = copy_start::one_start(&duties);
    let Outcome::Started(mut started) = copy_start::started() else { unreachable!("started fixture") };
    started.task = CHAT;
    let duties = copy_start::answer(&mut host, exchange, Outcome::Started(started));
    (host, duties)
}

fn first_page(host: &mut Host, duties: Duties, number: u64, question: &str, position: u64) -> (u64, ReplySlot, Duties) {
    let duties = admit_watches(host, duties);
    let watch = watch(&duties, &w::Subject::Task(w::SubjectTask { task: number }));
    let read = read_exchange(&duties, "activity");
    let arrived = deliver_task(host, watch, number, question, position);
    (watch, read, arrived)
}

fn deliver_task(host: &mut Host, watch: u64, number: u64, question: &str, position: u64) -> Duties {
    let chip = chat_chip_with_delegates(number, question.as_bytes(), w::RunStage::Idle, Some(0));
    deliver_chat(host, watch, chip, question, position)
}

pub(super) fn deliver_chat(host: &mut Host, watch: u64, chip: w::Chip, question: &str, position: u64) -> Duties {
    let arrived = delivery(host, watch, &w::DeliveryValue::Task(Box::new(chat_document(chip, question, position))));
    admit_watches(host, arrived)
}

pub(super) fn chat_document(chip: w::Chip, question: &str, position: u64) -> w::Task {
    let mut task = records::task_record();
    task.project = 3;
    task.chip = chip;
    task.spec.specification.words.bytes = question.as_bytes().into();
    task.activity = position;
    task.made = 0;
    task.result = None;
    task.delegates = Box::default();
    task.waits_on = w::WaitsOn::News;
    task.acts = message_offer();
    task
}

fn assistant_text(words: &str) -> s::Message {
    message(s::Role::Assistant, vec![s::Block::Text(s::Text { text: words.as_bytes().into(), replay: None })])
}

fn message(role: s::Role, blocks: Vec<s::Block>) -> s::Message {
    s::Message { role, blocks: List::from_boxed(blocks.into_boxed_slice()) }
}

fn turn(messages: Vec<s::Message>) -> Box<[u8]> {
    let mut turn = s::decode_archived(&s::CEILINGS, &records::full_turn()).expect("archived fixture turn");
    turn.messages = List::from_boxed(messages.into_boxed_slice());
    let mut writer = Writer::new(usize::try_from(turn.measure(&s::CEILINGS).expect("bounded turn")).unwrap());
    turn.write(&s::CEILINGS, &mut writer).expect("measured turn");
    writer.finish()
}

fn run_ended() -> w::DecodedActivityLine {
    w::DecodedActivityLine {
        source: w::ActivityLine {
            task: CHAT,
            position: FINISHED,
            at: RUN_END,
            line: w::Activity::RunEnded(w::ActivityRunEnded {
                attempt: ATTEMPT,
                end: w::RunEnd::Parked,
                spent: 0,
                bound: None,
                cut: skein_lib::List::with_capacity(0),
            }),
        },
        decoded: None,
    }
}

pub(super) fn read_activity(host: &mut Host, read: ReplySlot, rows: &[w::DecodedActivityLine]) {
    history_page(host, read, rows, None);
}

pub(super) fn history_page(
    host: &mut Host,
    read: ReplySlot,
    rows: &[w::DecodedActivityLine],
    before: Option<&[u8]>,
) -> Duties {
    let mut page = records::activity_rows(rows);
    page.after = None;
    page.before = before.map(|value| w::Cursor { value: value.into() });
    page.cut = false;
    read_reply(host, read, &w::ReadValue::Activity(page))
}

pub(super) fn history_reads(duties: &Duties) -> Vec<(ReplySlot, Option<w::Cursor>)> {
    playground::messages(duties)
        .into_iter()
        .filter_map(|(slot, message)| {
            let Message::Read(bytes) = message else { return None };
            let owned = w::Owned::decode(&w::CEILINGS, &mut Reader::new(&bytes)).unwrap();
            if owned.owner == w::Owner::Jig
                && let w::Read::Activity(read) = w::Read::decode(&w::CEILINGS, &mut Reader::new(&owned.record)).unwrap()
            {
                assert_eq!(read.task, CHAT);
                return Some((slot, read.before));
            }
            None
        })
        .collect()
}

pub(super) fn one_history(duties: &Duties, cursor: &[u8]) -> ReplySlot {
    let reads = history_reads(duties);
    let [(slot, Some(before))] = reads.as_slice() else {
        panic!("expected one older read for {}, got {}", str::from_utf8(cursor).unwrap(), reads.len())
    };
    assert_eq!(&*before.value, cursor);
    *slot
}

fn finished(host: &mut Host, read: ReplySlot, messages: Vec<s::Message>) {
    read_activity(host, read, &[records::turn_line(1, RUN_END, 1, &turn(messages)), run_ended()]);
}

fn before_worked(frame: &str) -> &str {
    let rows: Vec<_> = frame.lines().map(str::trim).collect();
    rows.windows(3)
        .find_map(|rows| match rows {
            [last, "", WORKED] => Some(*last),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no blank row above the completed turn's time:\n{frame}"))
}

pub(super) fn paragraphs(count: u32, last: &str) -> String {
    use std::fmt::Write as _;
    // The opening paragraph wraps to two rows at 80 columns.
    let mut answer = String::from(
        "Here is the long answer. Begin by asking Hello for the full explanation and then wait for the full reply.\n\n1. Ask Hello\n2. Watch it land\n\n",
    );
    for number in 1..=count {
        writeln!(answer, "Paragraph {number} of the long answer.\n").expect("string fits memory");
    }
    answer.push_str(last);
    answer
}

#[test]
fn a_reply_outgrowing_the_body_shows_its_last_line() {
    // With five numbered paragraphs, the final blank and closing line lie just below the body.
    const SHORT_PARAGRAPHS: u32 = 5;
    const LONG_SCROLL: u32 = JUST_OVER + 14; // Seven more two-row paragraphs.
    for (count, last, scroll) in
        [(LONG_PARAGRAPHS, LONG_LAST, LONG_SCROLL), (SHORT_PARAGRAPHS, "That is all for now.", JUST_OVER)]
    {
        let (mut host, duties) = ask_from_launchpad(LONG_QUESTION);
        let (_, read, _) = first_page(&mut host, duties, CHAT, LONG_QUESTION, FINISHED);
        host.frame();
        let answer = paragraphs(count, last);
        finished(&mut host, read, vec![assistant_text(&answer)]);
        let frame = text(&mut host);
        assert_eq!(before_worked(&frame), last, "{frame}");
        assert_eq!(frame.lines().next(), Some("❯ Give Hello a long answer"), "opening question pinned:\n{frame}");
        assert_eq!(host.frame().scroll(), scroll, "{frame}");
    }
}

fn call_messages(answer: &str) -> Vec<s::Message> {
    let help = format!("{}End of the help index.", "A line of the help index\n".repeat(RESULT_LINES));
    let mut calls = Vec::new();
    let mut results = Vec::new();
    for (id, input, result) in [
        ("goals", br#"{"address":"goals"}"#.as_slice(), "No goals."),
        ("task", br#"{"address":"task 1"}"#.as_slice(), "Task 1 is this chat."),
        ("help", br#"{"address":"help"}"#.as_slice(), &help),
    ] {
        calls.push(s::Block::Call(s::Call {
            id: id.as_bytes().into(),
            name: b"see".as_slice().into(),
            input: input.into(),
            replay: None,
        }));
        results.push(s::Block::Result(s::ToolResult {
            id: id.as_bytes().into(),
            returned: s::Returned::Said(s::Said { text: result.as_bytes().into(), error: false }),
        }));
    }
    vec![message(s::Role::Assistant, calls), message(s::Role::User, results), assistant_text(answer)]
}

fn chat_with_calls(answer: &str) -> (Host, u64) {
    let (mut host, duties) = ask_from_launchpad(CALL_QUESTION);
    let (watch, read, _) = first_page(&mut host, duties, CHAT, CALL_QUESTION, FINISHED);
    finished(&mut host, read, call_messages(answer));
    host.frame();
    (host, watch)
}

#[test]
fn opening_calls_keeps_the_reply_at_the_end() {
    let (mut host, _) = chat_with_calls(REPLY);
    host.report(Report::Key(Key::Control(b't')));
    let open = text(&mut host);
    assert_eq!(before_worked(&open), format!("✦ {REPLY}"), "{open}");
    let (above, _) = open.split_once(REPLY).expect("reply in view");
    assert!(above.contains("End of the help index."), "{open}");
    assert!(open.lines().last().expect("quiet line").contains("every call shown · Ctrl-t hides them"), "{open}");
    host.report(Report::Key(Key::Control(b't')));
    let folded = text(&mut host);
    assert!(folded.contains(REPLY), "{folded}");
}

fn append_reply(host: &mut Host, watch: u64, previous: w::DecodedActivityLine, next: w::DecodedActivityLine) {
    let duties = deliver_task(host, watch, CHAT, CALL_QUESTION, next.source.position);
    let read = read_exchange(&duties, "activity");
    read_activity(host, read, &[previous, next]);
}

pub(super) fn reply_line(position: u64, number: u32, answer: &str) -> w::DecodedActivityLine {
    records::turn_line(position, RUN_END, number, &turn(vec![assistant_text(answer)]))
}

pub(super) fn two_turn_chat(request: &str, prompt: &str) -> Host {
    const FIRST_PARAGRAPHS: u32 = 10;
    const SECOND_PARAGRAPHS: u32 = 16;
    let (mut host, duties) = ask_from_launchpad(request);
    let (_, read, _) = first_page(&mut host, duties, CHAT, request, 3);
    read_activity(
        &mut host,
        read,
        &[
            reply_line(1, 1, &paragraphs(FIRST_PARAGRAPHS, "That is all for the first answer.")),
            person_line(2, prompt),
            reply_line(3, 2, &paragraphs(SECOND_PARAGRAPHS, LONG_LAST)),
        ],
    );
    host
}

#[test]
fn paging_back_holds_position_until_paging_to_the_end() {
    // The folded conversation has 40 overflow rows at 80x24, plus one for the pin; PgUp moves back 20.
    const TALL_PARAGRAPHS: u32 = 22;
    const READING_BACK: u32 = 21;
    const PAGES_TO_END: u32 = 3; // Result expansion and the first added turn add fewer than two pages.
    const APPENDED: &str = "An answer while you read back.";
    const LATEST: &str = "An answer after paging to the end.";
    let (mut host, watch) = chat_with_calls(&paragraphs(TALL_PARAGRAPHS, REPLY));
    host.report(Report::Key(Key::PageUp));
    host.frame();
    let appended = reply_line(3, 2, APPENDED);
    append_reply(&mut host, watch, run_ended(), appended.clone());
    let reading_back = text(&mut host);
    assert_eq!(host.focus.scroll, READING_BACK, "growth while paged up");
    host.report(Report::Key(Key::Control(b't')));
    let expanded = text(&mut host);
    assert!(host.focus.scroll > READING_BACK, "expanded calls add rows above the reply");
    assert!(expanded.lines().take(2).eq(reading_back.lines().take(2)), "the prompt and top reply row stay put");

    for _ in 0..PAGES_TO_END {
        host.report(Report::Key(Key::PageDown));
        host.frame();
    }
    append_reply(&mut host, watch, appended, reply_line(4, 3, LATEST));
    let frame = text(&mut host);
    let last =
        frame.lines().take_while(|line| !line.starts_with('─')).map(str::trim).filter(|line| !line.is_empty()).last();
    assert_eq!(last, Some(format!("✦ {LATEST}").as_str()), "{frame}");
}

#[test]
fn emacs_paging_holds_and_resumes_follow_like_page_keys() {
    const TALL_PARAGRAPHS: u32 = 22;
    const APPENDED: &str = "An answer while you read back.";
    const LATEST: &str = "An answer after paging to the end.";
    let reply = paragraphs(TALL_PARAGRAPHS, REPLY);
    let (mut pages, pages_watch) = chat_with_calls(&reply);
    let (mut aliases, aliases_watch) = chat_with_calls(&reply);
    let end = pages.focus.scroll;
    assert!(end > 0);
    for (host, key) in [(&mut pages, Key::PageUp), (&mut aliases, Key::Alt('v'))] {
        let composer = host.focus.node;
        assert!(host.focus.follow);
        assert!(composer.is_some());
        host.report(Report::Key(key));
        host.frame();
        assert_eq!(host.focus.node, composer);
        assert!(!host.focus.follow);
        assert!(host.focus.scroll < end);
    }
    let back = pages.focus.scroll;
    assert_eq!(aliases.frame().print(), pages.frame().print());

    let appended = reply_line(3, 2, APPENDED);
    for (host, watch) in [(&mut pages, pages_watch), (&mut aliases, aliases_watch)] {
        append_reply(host, watch, run_ended(), appended.clone());
        let shown = text(host);
        assert!(!shown.contains(APPENDED), "{shown}");
        assert_eq!(host.focus.scroll, back);
    }
    assert_eq!(aliases.frame().print(), pages.frame().print());

    // One page to the former end, one more for the short turn added there.
    for _ in 0..2 {
        pages.report(Report::Key(Key::PageDown));
        aliases.report(Report::Key(Key::Control(b'v')));
        assert_eq!(aliases.frame().print(), pages.frame().print());
        assert_eq!(aliases.focus.follow, pages.focus.follow);
    }
    for (host, watch) in [(&mut pages, pages_watch), (&mut aliases, aliases_watch)] {
        assert!(host.focus.follow);
        append_reply(host, watch, appended.clone(), reply_line(4, 3, LATEST));
        let shown = text(host);
        assert!(shown.contains(LATEST), "{shown}");
        assert!(host.focus.follow);
    }
    assert_eq!(aliases.frame().print(), pages.frame().print());
}

const ECHO_CLOSED: Size = Size { columns: 100, rows: 39 };
const ECHO_OPEN: Size = Size { columns: 100, rows: 38 };
pub(super) const LOADING_EARLIER: &str = "Loading earlier turns…";
const FAILED_EARLIER: &str = "Couldn't load earlier turns.";

pub(super) fn open_chat(host: &mut Host) -> (u64, Duties) {
    let duties = give(host, Event::Act { act: Act::Go { address: Address::Chat { task: CHAT } } });
    let duties = admit_watches(host, duties);
    (watch(&duties, &w::Subject::Task(w::SubjectTask { task: CHAT })), duties)
}

fn history_chat(size: Size, newest: u64, stage: w::RunStage) -> (Host, ReplySlot) {
    let mut host = home_host(false);
    host.report(Report::Resize(size));
    let (watch, duties) = open_chat(&mut host);
    let read = read_exchange(&duties, "activity");
    let chip = chat_chip_with_delegates(CHAT, LONG_QUESTION.as_bytes(), stage, Some(0));
    deliver_chat(&mut host, watch, chip, LONG_QUESTION, newest);
    (host, read)
}

pub(super) fn body(frame: &str) -> Vec<&str> {
    frame.lines().take_while(|line| !line.starts_with('─')).collect()
}

pub(super) fn hint_paint(host: &mut Host, row: usize, label: &str) {
    let hint = host.theme.styles.iter().find(|look| look.style == temper_client_tui::look::HINT).unwrap().paint;
    let row = host.frame().row(u16::try_from(row).unwrap()).unwrap();
    assert!(row.iter().take(label.chars().count()).all(|cell| cell.paint.fore == hint.fore), "{label}");
}

fn substantial_page(newest: u32) -> [w::DecodedActivityLine; 2] {
    // A prompt and a reply of 27 two-row paragraphs, about one and a half screens at 100×39.
    use std::fmt::Write as _;
    let mut reply = String::new();
    for paragraph in 1..=27 {
        writeln!(reply, "Turn {newest}, paragraph {paragraph}.\n").unwrap();
    }
    let prompt = format!("Tell me about turn {newest}.");
    [reply_line(u64::from(newest), newest, &reply), person_line(u64::from(newest - 1), &prompt)]
}

pub(super) fn person_line(position: u64, prompt: &str) -> w::DecodedActivityLine {
    w::DecodedActivityLine {
        source: w::ActivityLine {
            task: CHAT,
            position,
            at: RUN_END,
            line: w::Activity::Words(w::ActivityWords {
                message: position,
                by: w::Requester::Person(w::RequesterPerson { value: 73 }),
                kind: w::MessageKind::Words,
                words: prompt.as_bytes().into(),
            }),
        },
        decoded: None,
    }
}

#[test]
fn a_chat_opens_at_its_laid_out_end_and_refills_its_lead_on_page_up() {
    const NEWEST: u32 = 24;
    const TAIL: &str = "The newest reply";
    let (mut host, read) = history_chat(ECHO_CLOSED, u64::from(NEWEST), w::RunStage::Idle);

    let short = [reply_line(u64::from(NEWEST), NEWEST, TAIL)];
    let duties = history_page(&mut host, read, &short, Some(b"first earlier"));
    let opened = text(&mut host);
    assert_eq!(body(&opened).last_chunk(), Some(&[LOADING_EARLIER, "✦ The newest reply", ""]), "{opened}");
    let mut read = one_history(&duties, b"first earlier");
    let mut end = None;
    for (newest, cursor) in [(23, b"second earlier".as_slice()), (21, b"third earlier"), (19, b"fourth earlier")] {
        let duties = history_page(&mut host, read, &substantial_page(newest), Some(cursor));
        let drawn = text(&mut host);
        assert!(drawn.contains(TAIL) && !drawn.contains(LONG_QUESTION), "{drawn}");
        assert!(host.focus.follow);
        if let Some(end) = &end {
            assert_eq!(&drawn, end, "prepending a page while following keeps the end");
        } else {
            end = Some(drawn);
        }
        let lead = u32::from(host.focus.rows) * 3;
        if newest == 19 {
            assert!(host.focus.scroll >= lead);
            assert!(history_reads(&duties).is_empty(), "the three-screen lead is full");
        } else {
            assert!(host.focus.scroll < lead);
            read = one_history(&duties, cursor);
        }
    }
    for size in [ECHO_OPEN, ECHO_CLOSED] {
        assert!(history_reads(&host.report(Report::Resize(size))).is_empty());
        assert!(text(&mut host).contains(TAIL), "resize keeps the end");
        assert!(host.focus.follow);
    }
    assert_eq!(text(&mut host), end.unwrap(), "the original size draws the same end");
    let duties = host.report(Report::Key(Key::PageUp));
    let read = one_history(&duties, b"fourth earlier");
    let paged = text(&mut host);
    assert!(!host.focus.follow && !paged.contains(TAIL), "{paged}");
    assert!(host.focus.scroll < u32::from(host.focus.rows) * 3);

    let duties = history_page(&mut host, read, &substantial_page(17), None);
    assert_eq!(text(&mut host), paged, "an earlier page leaves the entry on its row");
    assert!(history_reads(&duties).is_empty(), "the start ends reading");
    for size in [ECHO_OPEN, ECHO_CLOSED] {
        assert!(history_reads(&host.report(Report::Resize(size))).is_empty());
        assert_eq!(text(&mut host).lines().next(), paged.lines().next(), "resize keeps the top entry");
        assert!(!host.focus.follow);
    }
    assert_eq!(text(&mut host), paged);
}

#[test]
fn the_head_labels_a_pending_earlier_page_then_its_failure() {
    const END: u32 = 4;
    let (mut host, read) = history_chat(ECHO_CLOSED, u64::from(END), w::RunStage::Idle);
    let duties = history_page(&mut host, read, &substantial_page(END), Some(b"still waiting"));
    let read = one_history(&duties, b"still waiting");
    assert!(!text(&mut host).contains(LOADING_EARLIER), "the hint is above the first screen");
    assert!(history_reads(&host.report(Report::Key(Key::PageUp))).is_empty(), "one read is already out");
    let paged = text(&mut host);
    assert_eq!(paged.lines().next(), Some(LOADING_EARLIER), "{paged}");
    let duties = refuse_read(&mut host, read);
    assert!(history_reads(&duties).is_empty());
    let failed = text(&mut host);
    assert_eq!(failed.lines().next(), Some(FAILED_EARLIER), "{failed}");
    assert!(!failed.contains(LONG_QUESTION), "the request is not above a partial history");
    assert!(history_reads(&host.report(Report::Key(Key::PageUp))).is_empty(), "a lasting failure stops reads");
}

#[test]
fn a_folded_chat_draws_at_once_and_settles_on_resize() {
    const NEWEST: u64 = 3;
    const EARLIER_AT: u64 = 2;
    const TURN: u32 = 1;
    const EARLIER: &str = "Earlier words";
    const RESIZED: Size = Size { columns: START_SIZE.columns, rows: START_SIZE.rows - 1 };
    // The folded run and reply, their separating blank, then the working blank and label.
    const TAIL_ROWS: usize = 5;
    let (mut host, read) = history_chat(START_SIZE, NEWEST, w::RunStage::Due);
    let waiting = text(&mut host);
    let waiting_rows = body(&waiting);
    let working = *waiting_rows.last().expect("working row");
    assert!(working.contains("Working ·"), "{waiting}");
    let tail = records::turn_line(NEWEST, RUN_END, TURN, &turn(call_messages(REPLY)));
    let duties = history_page(&mut host, read, &[tail], Some(b"earlier"));
    let opened = text(&mut host);
    let rows = body(&opened);
    let tail = rows.len() - TAIL_ROWS;
    assert_eq!(rows[tail - 1], LOADING_EARLIER, "{opened}");
    assert!(rows[..tail - 1].iter().all(|row| row.is_empty()), "{opened}");
    assert!(rows[tail].starts_with("▸ Listed goals"), "{opened}");
    assert_eq!(rows[tail + 1..], ["", &format!("✦ {REPLY}"), "", working], "{opened}");
    hint_paint(&mut host, tail - 1, LOADING_EARLIER);

    let read = one_history(&duties, b"earlier");
    let duties = history_page(&mut host, read, &[person_line(EARLIER_AT, EARLIER)], Some(b"start"));
    let prepended = text(&mut host);
    let earlier = body(&prepended);
    let prompt = format!("❯ {EARLIER}");
    assert_eq!(earlier[tail - 3..tail], [LOADING_EARLIER, &prompt, ""], "{prepended}");
    assert_eq!(earlier[tail..], rows[tail..], "{prepended}");

    let read = one_history(&duties, b"start");
    let duties = history_page(&mut host, read, &[], None);
    let complete = text(&mut host);
    let settled = body(&complete);
    let request = format!("❯ {LONG_QUESTION}");
    assert_eq!(settled[tail - 4..tail - 2], [&request, ""], "{complete}");
    assert_eq!(settled[tail - 2..], earlier[tail - 2..], "{complete}");
    assert!(history_reads(&duties).is_empty());

    host.report(Report::Resize(RESIZED));
    let relaid = text(&mut host);
    assert!(body(&relaid).starts_with(&settled[tail - 4..]), "{relaid}");
}

#[test]
fn the_first_history_wait_says_its_time_then_failure() {
    const LOADING: &str = "Loading the conversation…";
    const TIMED: &str = "Loading the conversation · 2 s";
    const FAILED: &str = "Couldn't load the conversation.";
    const ELAPSED: Duration = Duration::from_secs(2);
    const NEXT: Duration = Duration::from_secs(3);
    const END: u64 = 3;
    let (mut host, read) = history_chat(START_SIZE, END, w::RunStage::Idle);
    let opening = text(&mut host);
    let rows = body(&opening);
    assert_eq!(rows.last_chunk(), Some(&[LOADING, ""]), "{opening}");
    assert!(opening.contains("Reply"), "{opening}");
    hint_paint(&mut host, rows.len() - 2, LOADING);

    let first = host.env.wall.as_nanos();
    host.clocks(host.env.now.saturating_add(ELAPSED), Wall::from_nanos(first + ELAPSED.as_nanos()));
    host.report(Report::Due);
    let timed = text(&mut host);
    assert_eq!(body(&timed).last_chunk(), Some(&[TIMED, ""]), "{timed}");
    assert_eq!(host.view.tick(), Some(Wall::from_nanos(first + NEXT.as_nanos())));

    refuse_read(&mut host, read);
    let failed = text(&mut host);
    assert_eq!(body(&failed).last_chunk(), Some(&[FAILED, ""]), "{failed}");
    assert_eq!(host.view.tick(), None);
}

#[test]
fn the_first_page_with_the_start_draws_from_the_top() {
    const END: u64 = 1;
    const TURN: u32 = 1;
    let (mut host, read) = history_chat(START_SIZE, END, w::RunStage::Idle);
    host.frame();
    history_page(&mut host, read, &[reply_line(END, TURN, REPLY)], None);
    let frame = text(&mut host);
    assert!(body(&frame).starts_with(&[&format!("❯ {LONG_QUESTION}"), "", &format!("✦ {REPLY}"), ""]), "{frame}");
}

pub(super) fn refuse_read(host: &mut Host, read: ReplySlot) -> Duties {
    let answer = w::ReadAnswer::None(w::ReadAnswerNone { value: w::ReadNone::Refused });
    let mut out = Writer::new(usize::try_from(answer.measure(&w::CEILINGS).unwrap()).unwrap());
    answer.write(&w::CEILINGS, &mut out).unwrap();
    reply_slot(host, read, out.finish())
}

pub(super) fn forge_reads(duties: &Duties) -> Vec<(ReplySlot, temper_client_protocol_wire::v1::Read)> {
    use temper_client_protocol_wire as wire;
    playground::messages(duties)
        .into_iter()
        .filter_map(|(slot, message)| {
            let Message::Read(bytes) = message else { return None };
            let owned = w::Owned::decode(&w::CEILINGS, &mut Reader::new(&bytes)).unwrap();
            if owned.owner != w::Owner::Family(w::Family { number: wire::FORGE }) {
                return None;
            }
            let family = w::FamilyRecord::decode(&w::CEILINGS, &mut Reader::new(&owned.record)).unwrap();
            Some((slot, wire::decode_reading(&family.record, &wire::v1::CEILINGS).unwrap().read))
        })
        .collect()
}

#[test]
fn a_full_tail_draws_before_copy_and_view_reads_answer_but_the_lead_waits() {
    use temper_client_protocol_wire::v1::{CopySince, Read};
    const NEWEST: u64 = 10;
    // Open directly without delivering the launchpad or Needs you documents.
    let (mut host, _, _) = signed_host(true);
    let duties = give(&mut host, Event::Act { act: Act::Go { address: Address::Chat { task: CHAT } } });
    let duties = admit_watches(&mut host, duties);
    let reads = history_reads(&duties);
    let [(tail, None)] = reads.as_slice() else { panic!("one read of the end comes first") };
    let watch = watch(&duties, &w::Subject::Task(w::SubjectTask { task: CHAT }));
    let copy_watch = copy::copy_watch(&duties, CHAT);
    let mut copy = copy::copy(&[]);
    copy.offer = None;
    let duties = copy::copy_delivery(&mut host, copy_watch, &copy);
    let reads = forge_reads(&duties);
    let [(base, Read::CopyChanges(base_read)), (turn, Read::CopyChanges(turn_read))] = reads.as_slice() else {
        panic!("folded base and turn changes reads")
    };
    assert_eq!(base_read.since, CopySince::Base);
    assert_eq!(turn_read.since, CopySince::Turn);
    deliver_task(&mut host, watch, CHAT, LONG_QUESTION, NEWEST);
    host.report(Report::Resize(ECHO_CLOSED));
    let tail_words = format!("```view\npath hello\n```\n\n{}", paragraphs(24, LONG_LAST));
    let duties = history_page(&mut host, *tail, &[reply_line(NEWEST, 1, &tail_words)], Some(b"earlier"));
    let reads = forge_reads(&duties);
    let [(view, Read::View(_))] = reads.as_slice() else { panic!("the reply's view reads before the lead") };
    let shown = text(&mut host);
    assert!(shown.contains(LONG_LAST) && host.focus.follow, "{shown}");
    assert!(history_reads(&duties).is_empty(), "the lead yields to views and copy changes");
    assert!(history_reads(&refuse_read(&mut host, *base)).is_empty(), "the view and turn still hold the lead");
    assert!(history_reads(&refuse_read(&mut host, *view)).is_empty(), "the turn still holds the lead");
    let duties = refuse_read(&mut host, *turn);
    one_history(&duties, b"earlier");
    assert_eq!(text(&mut host), shown, "reads above the viewport do not move the end");
}

fn send_words(host: &mut Host, words: &str) -> Duties {
    host.report(Report::Key(Key::Paste(words.as_bytes().into())));
    host.frame();
    let sent = host.report(Report::Key(Key::Enter));
    stored(host, sent)
}

fn say_on(host: &mut Host, task: u64, number: u64, words: &str) {
    let duties = send_words(host, words);
    let asks = sent_ask(&duties);
    let [(exchange, w::Ask::Message(_))] = asks.as_slice() else { panic!("one message: {asks:?}") };
    let value = w::DocumentOutcome::Said(w::OutcomeSaid { task, message: number });
    let outcome = w::Outcome::Document(w::OutcomeDocument { value });
    let arrived = reply(host, *exchange, final_bytes(&w::Final::Done(w::Done { outcome })));
    admit(host, arrived);
    host.frame();
}

#[test]
fn a_send_in_a_new_chat_honours_its_end_request() {
    const EARLIER: &str = "The previous chat";
    const FOLLOW_UP: &str = "Can you give an example?";
    let mut host = home_host(false);
    let duties = give(&mut host, Event::Act { act: Act::Go { address: Address::Chat { task: OLDER } } });
    let (_, read, _) = first_page(&mut host, duties, OLDER, EARLIER, 0);
    read_activity(&mut host, read, &[]);
    host.frame();
    say_on(&mut host, OLDER, 1, "First follow-up");
    say_on(&mut host, OLDER, 2, "Second follow-up");

    let duties = give(&mut host, Event::Act { act: Act::Go { address: Address::Chat { task: CHAT } } });
    let (_, read, _) = first_page(&mut host, duties, CHAT, LONG_QUESTION, FINISHED);
    finished(&mut host, read, vec![assistant_text(&paragraphs(LONG_PARAGRAPHS, LONG_LAST))]);
    let frame = text(&mut host);
    assert_eq!(before_worked(&frame), LONG_LAST, "new chat opens following:\n{frame}");
    host.report(Report::Key(Key::PageUp));
    host.frame();
    send_words(&mut host, FOLLOW_UP);
    let frame = text(&mut host);
    assert!(frame.contains(FOLLOW_UP), "send brings the end back:\n{frame}");
}

#[test]
fn opening_in_all_shows_the_draft_from_its_head() {
    use root::pages::chat::document::Mode;
    let (mut host, _, _) = signed_host(true);
    let duties = give(&mut host, Event::Act { act: Act::Go { address: Address::Chat { task: CHAT } } });
    let duties = admit_watches(&mut host, duties);
    let watch = watch(&duties, &w::Subject::Task(w::SubjectTask { task: CHAT }));
    let read = read_exchange(&duties, "activity");
    let arrived = deliver_chat(&mut host, watch, reply_chip(CHAT, LONG_QUESTION.as_bytes()), LONG_QUESTION, FINISHED);
    let notes = read_exchange(&arrived, "notes");
    read_reply(&mut host, notes, &w::ReadValue::Notes(pane_document()));
    finished(&mut host, read, vec![assistant_text(&paragraphs(LONG_PARAGRAPHS, LONG_LAST))]);
    give(&mut host, Event::Act { act: Act::Mode { mode: Mode::Draft } });
    let draft = text(&mut host);
    assert!(draft.lines().any(|row| row.trim() == "draft.md"), "all starts at the draft's head:\n{draft}");
    assert_eq!(host.frame().scroll(), 0);

    host.report(Report::Key(Key::Control(b'o')));
    let chat = text(&mut host);
    assert_eq!(before_worked(&chat), LONG_LAST, "leaving all follows the reply:\n{chat}");
}
