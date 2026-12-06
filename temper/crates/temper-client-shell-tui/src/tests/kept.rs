//! Opening a kept chat (temper/docs/design/client/tui/pages/kept-chats.md, 3).

use super::{
    follow::{
        CHAT, chat_document, deliver_chat, history_page, history_reads, paragraphs, person_line, refuse_read,
        reply_line,
    },
    *,
};

const REQUEST: &str = "Review the export";
const PROMPT: &str = "What does the report include?";
const KEPT: &str = "The report includes the total.";
const NEW: &str = "It also includes a breakdown.";
const KEPT_CONTINUED: &str = "  The report includes the total.";
const CHECKING: &str = "Checking for newer turns…";
const LOADING: &str = "Loading newer turns…";
const FAILED: &str = "Couldn't load newer turns.";
const PROMPT_AT: u64 = 1;
const KEPT_AT: u64 = 2;
const NEW_AT: u64 = 3;
const FIRST_TURN: u32 = 1;
const SECOND_TURN: u32 = 2;
const BEFORE: &[u8] = b"before the kept reply";
// The reply, prompt and blank take four rows; the box and bottom bands take four more.
const FILLED: Size = Size { columns: START_SIZE.columns, rows: 8 };
const ONE_SHORT: Size = Size { columns: FILLED.columns, rows: 9 };

fn open(host: &mut Host) -> (u64, Duties) {
    let duties = give(host, Event::Act { act: Act::Go { address: Address::Chat { task: CHAT } } });
    let duties = admit_watches(host, duties);
    (watch(&duties, &w::Subject::Task(w::SubjectTask { task: CHAT })), duties)
}

fn task(host: &mut Host, watch: u64, stage: w::RunStage, position: u64) -> Duties {
    let chip = chat_chip_with_delegates(CHAT, REQUEST.as_bytes(), stage, Some(0));
    deliver_chat(host, watch, chip, REQUEST, position)
}

fn first_reply(words: &str) -> w::DecodedActivityLine {
    reply_line(KEPT_AT, FIRST_TURN, words)
}

fn start_with_page(reply: &str, before: Option<&[u8]>, size: Size) -> Host {
    let mut host = home_host(false);
    host.report(Report::Resize(size));
    let (watch, duties) = open(&mut host);
    let read = read_exchange(&duties, "activity");
    task(&mut host, watch, w::RunStage::Idle, KEPT_AT);
    history_page(&mut host, read, &[first_reply(reply), person_line(PROMPT_AT, PROMPT)], before);
    host
}

fn reopen(host: &mut Host, size: Size) -> (u64, Duties) {
    let duties = back::left(host);
    admit_watches(host, duties);
    host.report(Report::Resize(size));
    host.frame();
    open(host)
}

fn kept_chat() -> (Host, u64, Duties) {
    let mut host = start_with_page(KEPT, None, START_SIZE);
    let (watch, duties) = reopen(&mut host, START_SIZE);
    (host, watch, duties)
}

fn body(frame: &str) -> Vec<&str> {
    frame.lines().take_while(|line| !line.starts_with('─')).collect()
}

fn says_hint(host: &mut Host, label: &str) {
    let frame = text(host);
    let rows = body(&frame);
    let blank = rows
        .windows(2)
        .position(|pair| pair == ["", label])
        .unwrap_or_else(|| panic!("expected the unmarked hint below its blank:\n{frame}"));
    let hint = host.theme.styles.iter().find(|look| look.style == temper_client_tui::look::HINT).unwrap().paint;
    let row = host.frame().row(u16::try_from(blank + 1).unwrap()).unwrap();
    assert!(row.iter().take(label.chars().count()).all(|cell| cell.paint.fore == hint.fore), "{frame}");
}

fn no_catch_up(frame: &str) {
    assert!([CHECKING, LOADING, FAILED].iter().all(|label| !frame.contains(label)), "{frame}");
}

fn read_tail(duties: &Duties) -> ReplySlot {
    let reads = history_reads(duties);
    let [(read, None)] = reads.as_slice() else { panic!("expected one read at the end") };
    *read
}

fn answer_tail(host: &mut Host, read: ReplySlot) {
    history_page(host, read, &[reply_line(NEW_AT, SECOND_TURN, NEW), first_reply(KEPT)], None);
}

#[test]
fn reopening_draws_the_kept_start_before_the_document() {
    let (mut host, _, duties) = kept_chat();
    let frame = text(&mut host);
    assert_eq!(
        body(&frame).get(..4),
        Some([format!("❯ {PROMPT}").as_str(), "", format!("✦ {KEPT}").as_str(), ""].as_slice()),
        "{frame}"
    );
    assert!(history_reads(&duties).is_empty());
    assert!(host.focus.follow);
    says_hint(&mut host, CHECKING);
}

#[test]
fn an_unchanged_document_adds_only_the_request() {
    let (mut host, watch, _) = kept_chat();
    let checking = text(&mut host);
    let duties = task(&mut host, watch, w::RunStage::Idle, KEPT_AT);
    let frame = text(&mut host);
    let rows = body(&frame);
    assert_eq!(rows.first().copied(), Some(format!("❯ {REQUEST}").as_str()), "{frame}");
    assert_eq!(rows.get(1), Some(&""));
    let kept: Vec<_> = body(&checking).into_iter().take_while(|line| *line != CHECKING).collect();
    assert_eq!(rows.get(2..2 + kept.len()), Some(kept.as_slice()), "{frame}");
    assert!(history_reads(&duties).is_empty());
    no_catch_up(&frame);
}

#[test]
fn a_newer_turn_loads_then_joins_the_kept_end() {
    let (mut host, watch, _) = kept_chat();
    let duties = task(&mut host, watch, w::RunStage::Idle, NEW_AT);
    let read = read_tail(&duties);
    says_hint(&mut host, LOADING);
    let loading = text(&mut host);
    answer_tail(&mut host, read);
    let frame = text(&mut host);
    let rows = body(&frame);
    let newer = rows.iter().position(|row| row.contains(NEW)).expect("the new reply is drawn");
    let kept: Vec<_> = body(&loading).into_iter().take_while(|line| *line != LOADING).collect();
    assert_eq!(rows.get(..newer), Some(kept.as_slice()), "{frame}");
    assert_eq!(rows.get(newer + 1), Some(&""));
    no_catch_up(&frame);
}

#[test]
fn a_lasting_tail_failure_keeps_its_hint() {
    let (mut host, watch, _) = kept_chat();
    let duties = task(&mut host, watch, w::RunStage::Idle, NEW_AT);
    let duties = refuse_read(&mut host, read_tail(&duties));
    assert!(history_reads(&duties).is_empty());
    says_hint(&mut host, FAILED);
    assert!(text(&mut host).contains(KEPT));
}

#[test]
fn the_working_row_wins_once_the_document_says_working() {
    // The prompt is dated at 10 s; 12 s is both two seconds later and on the star's first frame.
    const LOOK_AT: Duration = Duration::from_secs(12);
    const WORKING: &str = "✦ Working · 2 s";
    let (mut host, watch, _) = kept_chat();
    says_hint(&mut host, CHECKING);
    host.clocks(host.env.now, Wall::from_nanos(LOOK_AT.as_nanos()));
    let duties = task(&mut host, watch, w::RunStage::Due, NEW_AT);
    let frame = text(&mut host);
    assert!(body(&frame).contains(&WORKING), "{frame}");
    no_catch_up(&frame);
    answer_tail(&mut host, read_tail(&duties));
    let frame = text(&mut host);
    assert!(body(&frame).contains(&WORKING), "{frame}");
    no_catch_up(&frame);
}

#[test]
fn the_waiting_row_wins_over_the_tail_read() {
    const WAITING: &str = "✦ Waiting for an account";
    let (mut host, watch, _) = kept_chat();
    let mut document = chat_document(working_chip(CHAT, REQUEST.as_bytes()), REQUEST, NEW_AT);
    document.run_wait =
        Some(w::TaskRunWait::Account(w::TaskWaitAccount { account: None, source: None, why: w::TaskWaitWhy::Empty }));
    let duties = delivery(&mut host, watch, &w::DeliveryValue::Task(Box::new(document)));
    read_tail(&duties);
    let frame = text(&mut host);
    assert!(body(&frame).contains(&WAITING), "{frame}");
    no_catch_up(&frame);
}

#[test]
fn an_opening_from_nothing_never_shows_catch_up() {
    let mut host = home_host(false);
    let (watch, duties) = open(&mut host);
    let read = read_tail(&duties);
    no_catch_up(&text(&mut host));
    task(&mut host, watch, w::RunStage::Idle, KEPT_AT);
    no_catch_up(&text(&mut host));
    history_page(&mut host, read, &[first_reply(KEPT)], None);
    no_catch_up(&text(&mut host));
}

#[test]
fn a_kept_tail_filling_the_body_draws_at_once() {
    let mut host = start_with_page(KEPT, Some(BEFORE), FILLED);
    reopen(&mut host, FILLED);
    let frame = text(&mut host);
    assert!(body(&frame).contains(&format!("✦ {KEPT}").as_str()), "{frame}");
    says_hint(&mut host, CHECKING);
}

#[test]
fn a_kept_tail_too_short_for_the_body_reads_earlier() {
    let mut host = start_with_page(KEPT, Some(BEFORE), FILLED);
    let (_, duties) = reopen(&mut host, ONE_SHORT);
    let reads = history_reads(&duties);
    let [(read, Some(cursor))] = reads.as_slice() else {
        panic!("expected one read of the held cursor, got {} reads", reads.len())
    };
    assert_eq!(&*cursor.value, BEFORE);
    assert!(!text(&mut host).contains(KEPT));
    history_page(&mut host, *read, &[], None);
    assert!(text(&mut host).contains(KEPT));
}

fn full_kept_chat() -> (Host, u64) {
    // One paragraph per screen row, so the reply overflows even without the request.
    let reply = paragraphs(u32::from(START_SIZE.rows), KEPT);
    let mut host = start_with_page(&reply, None, START_SIZE);
    let (watch, _) = reopen(&mut host, START_SIZE);
    (host, watch)
}

fn held_rows(before: &str, after: &str, label: &str) {
    let shown = body(before);
    let hint = shown.iter().position(|line| *line == label).expect("the hint was shown");
    let settled = body(after);
    assert_eq!(settled.get(..hint), shown.get(..hint), "before:\n{before}\nafter:\n{after}");
    assert_eq!(settled.last_chunk(), Some(&[KEPT_CONTINUED, "", ""]), "{after}");
    no_catch_up(after);
}

#[test]
fn clearing_the_hint_keeps_a_full_body_in_place() {
    for key in [Key::PageDown, Key::Control(b'v')] {
        let (mut host, watch) = full_kept_chat();
        let before = text(&mut host);
        task(&mut host, watch, w::RunStage::Idle, KEPT_AT);
        held_rows(&before, &text(&mut host), CHECKING);

        host.report(Report::Key(key.clone()));
        let paged = text(&mut host);
        assert_eq!(body(&paged).last_chunk(), Some(&[KEPT_CONTINUED, ""]), "{key:?}:\n{paged}");
    }
}

fn answer_without_a_drawn_line(host: &mut Host, read: ReplySlot) {
    // A milestone moves the committed end without adding a transcript entry.
    let milestone = w::DecodedActivityLine {
        source: w::ActivityLine {
            task: CHAT,
            position: NEW_AT,
            at: Duration::from_secs(11).as_nanos(),
            line: w::Activity::Milestone(w::ActivityMilestone { position: NEW_AT }),
        },
        decoded: None,
    };
    history_page(host, read, &[milestone, first_reply(KEPT)], None);
}

#[test]
fn a_tail_with_no_drawn_line_keeps_a_full_body_in_place() {
    let (mut host, watch) = full_kept_chat();
    let duties = task(&mut host, watch, w::RunStage::Idle, NEW_AT);
    let before = text(&mut host);
    answer_without_a_drawn_line(&mut host, read_tail(&duties));
    held_rows(&before, &text(&mut host), LOADING);
}

#[test]
fn clearing_a_failed_hint_keeps_a_full_body_in_place() {
    let (mut host, watch) = full_kept_chat();
    let duties = task(&mut host, watch, w::RunStage::Idle, NEW_AT);
    refuse_read(&mut host, read_tail(&duties));
    let before = text(&mut host);
    let duties = give(&mut host, Event::Act { act: Act::Latest });
    answer_without_a_drawn_line(&mut host, read_tail(&duties));
    held_rows(&before, &text(&mut host), FAILED);
}
