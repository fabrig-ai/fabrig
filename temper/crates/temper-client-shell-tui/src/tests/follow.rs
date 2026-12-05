//! Following the conversation (temper/docs/design/client/tui/pages/chat.md, 1, Reading back).

use super::*;
use smith_transcript as s;
use temper_client_protocol_wire::v1::Outcome;

// The task and attempt of records::turn_line.
const CHAT: u64 = 7;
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

fn deliver_chat(host: &mut Host, watch: u64, chip: w::Chip, question: &str, position: u64) -> Duties {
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
    let arrived = delivery(host, watch, &w::DeliveryValue::Task(Box::new(task)));
    admit_watches(host, arrived)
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
    let mut page = records::activity_rows(rows);
    page.after = None;
    page.cut = false;
    read_reply(host, read, &w::ReadValue::Activity(page));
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

fn paragraphs(count: u32, last: &str) -> String {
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

fn reply_line(position: u64, number: u32, answer: &str) -> w::DecodedActivityLine {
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
            w::DecodedActivityLine {
                source: w::ActivityLine {
                    task: CHAT,
                    position: 2,
                    at: RUN_END,
                    line: w::Activity::Words(w::ActivityWords {
                        message: 2,
                        by: w::Requester::Person(w::RequesterPerson { value: 73 }),
                        kind: w::MessageKind::Words,
                        words: prompt.as_bytes().into(),
                    }),
                },
                decoded: None,
            },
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
