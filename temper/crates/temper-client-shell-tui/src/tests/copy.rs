//! The copy's watches, offers and changes (temper/docs/design/client/tui/pages/copy.md, 2, 4–7 and 10).
use super::*;
use root::pages::chat::document::Mode;
use skein_ui_screen::Focus;
use temper_client_protocol_wire::{self as wire, v1 as f};

pub(super) const CHAT: u64 = 12;
const PROJECT: u32 = 3;
const ONE: &str = "An offer · Enter accepts it";
const TWO: &str = "Two offers · Enter accepts the one picked";

fn copy_host() -> (Host, u64) {
    let (host, copy, _) = copy_host_with_history(&[], Box::default());
    (host, copy)
}

#[test]
fn escape_from_a_change_restores_the_copy_composer_caret() {
    let (mut host, watch) = copy_host();
    let mut answer = copy(&[]);
    answer.change = Some(f::CopyChange { task: 15, state: b"landing".as_slice().into(), applying_repair: None });
    let duties = copy_delivery(&mut host, watch, &answer);
    admit(&mut host, duties);
    typed(&mut host, b"draft in the chat");
    host.frame();
    host.focus.caret = 5;
    let open = temper_client_tui::command_for_input(&host.root, host.state(), host.view.words(), b"/change")
        .expect("copy change");
    give(&mut host, open);
    assert!(text(&mut host).contains("Reading the change…"));
    assert_eq!(host.root.terminal_change(), Some(15));
    assert_eq!(host.event_of(&Key::Escape), Some(Event::CloseChange));
    host.report(Report::Key(Key::Escape));
    assert_eq!(host.root.terminal_change(), None);
    host.frame();
    assert_eq!(host.words(), b"draft in the chat");
    assert_eq!(host.focus.caret, 5);
    assert_eq!(host.focus.node, host.view.box_node());
}

pub(super) fn composing_copy_host() -> Host {
    composing_copy_with_files(&[])
}

pub(super) fn composing_copy_with_files(handed_files: &[f::HandedFileLine]) -> Host {
    composing_copy_with_task(handed_files).0
}

pub(super) fn composing_copy_with_task(handed_files: &[f::HandedFileLine]) -> (Host, u64) {
    let (host, _, task) = composing_copy_with_watches(handed_files);
    (host, task)
}

pub(super) fn composing_copy_with_watches(handed_files: &[f::HandedFileLine]) -> (Host, u64, u64) {
    let answer = files_answer(handed_files);
    let (mut host, _, _) = signed_host(true);
    let (copy, task) = open_composing_copy(&mut host, CHAT, &answer);
    (host, copy, task)
}

pub(super) fn files_answer(handed_files: &[f::HandedFileLine]) -> f::CopyAnswer {
    f::CopyAnswer { offer: None, handed_files: List::from_boxed(handed_files.into()), ..copy(&[]) }
}

pub(super) fn open_composing_copy(host: &mut Host, task: u64, answer: &f::CopyAnswer) -> (u64, u64) {
    let (copy, watch) = open_copy(host, task, &[], close::offers(&[w::ActKind::Message]));
    deliver_copy(host, copy, answer);
    (copy, watch)
}

fn copy_host_with_history(rows: &[w::DecodedActivityLine], acts: Box<[u8]>) -> (Host, u64, u64) {
    let (mut host, _, _) = signed_host(true);
    let (copy, watch) = open_copy(&mut host, CHAT, rows, acts);
    (host, copy, watch)
}

fn open_copy(host: &mut Host, number: u64, rows: &[w::DecodedActivityLine], acts: Box<[u8]>) -> (u64, u64) {
    let (copy, watch, opened) = open_copy_page(host, number, rows, acts);
    follow::read_activity(host, read_exchange(&opened, "activity"), rows);
    (copy, watch)
}

fn open_copy_page(
    host: &mut Host,
    number: u64,
    rows: &[w::DecodedActivityLine],
    acts: Box<[u8]>,
) -> (u64, u64, Duties) {
    let duties = go_to_copy(host, number);
    let opened = admit_watches(host, duties);
    let copy = copy_watch(&opened, number);
    let watch = deliver_copy_task(host, number, &opened, rows, acts);
    (copy, watch, opened)
}

fn go_to_copy(host: &mut Host, task: u64) -> Duties {
    give(host, Event::Act { act: Act::Go { address: Address::Chat { task } } })
}

fn deliver_copy_task(
    host: &mut Host,
    number: u64,
    opened: &Duties,
    rows: &[w::DecodedActivityLine],
    acts: Box<[u8]>,
) -> u64 {
    let watch = watch(opened, &w::Subject::Task(w::SubjectTask { task: number }));
    let mut task = records::task_record();
    task.project = PROJECT;
    task.chip = chat_chip(number, b"Try both changes");
    task.activity = rows.last().map_or(0, |row| row.source.position);
    task.result = None;
    task.delegates = Box::default();
    task.waits_on = w::WaitsOn::News;
    task.acts = acts;
    let duties = delivery(host, watch, &w::DeliveryValue::Task(Box::new(task)));
    admit(host, duties);
    host.report(Report::Resize(Size { columns: 120, rows: 24 }));
    watch
}

fn is_copy_open(open: &w::Open, task: u64) -> bool {
    if open.subject.owner != w::Owner::Family(w::Family { number: wire::FORGE }) {
        return false;
    }
    let envelope = w::FamilyRecord::decode(&w::CEILINGS, &mut Reader::new(&open.subject.record)).unwrap();
    wire::decode_watching(&envelope.record, &f::CEILINGS)
        .is_some_and(|watching| watching.watch == f::Watch::Copy(f::CopySubject { task }))
}

pub(super) fn copy_watch(duties: &Duties, task: u64) -> u64 {
    all_openings(duties).into_iter().find(|open| is_copy_open(open, task)).expect("copy watch").watch
}

fn copy_batch_member(duties: &Duties) -> (ReplySlot, w::Open) {
    playground::messages(duties)
        .into_iter()
        .find_map(|(slot, message)| {
            let Message::Watch(bytes) = message else { return None };
            let open = w::Open::decode(&w::CEILINGS, &mut Reader::new(&bytes)).unwrap();
            (slot.member.is_some() && is_copy_open(&open, CHAT)).then_some((slot, open))
        })
        .expect("copy watch in a batch")
}

fn offer(number: u32, title: &[u8], way: Option<&[u8]>) -> f::StandingOffer {
    f::StandingOffer {
        number,
        commit: [1; 32],
        title: title.into(),
        saves_after: 0,
        prompt: None,
        way: way.map(Into::into),
        documents: None,
        goals: List::with_capacity(0),
    }
}

pub(super) fn copy(offers: &[f::StandingOffer]) -> f::CopyAnswer {
    f::CopyAnswer {
        branch: b"copy".as_slice().into(),
        head: [1; 32],
        base: [0; 32],
        saved: None,
        conflicts: List::with_capacity(0),
        offer: Some(offer(2, b"Retry the write", Some(b"land"))),
        change: None,
        asks: List::with_capacity(0),
        state: f::CopyState::Pairing,
        exits: List::from_boxed(Box::new([
            f::ChatExit {
                name: b"land".as_slice().into(),
                kind: f::ExitKind::Landing,
                headline: b"Land it".as_slice().into(),
                line: None,
                takes: List::with_capacity(0),
            },
            f::ChatExit {
                name: b"read".as_slice().into(),
                kind: f::ExitKind::Delegate,
                headline: b"Hand it over".as_slice().into(),
                line: None,
                takes: List::with_capacity(0),
            },
        ])),
        offers: List::from_boxed(offers.into()),
        started: List::with_capacity(0),
        attended: false,
        repair_holding: None,
        sent_files: skein_lib::List::with_capacity(0),
        handed_files: skein_lib::List::with_capacity(0),
    }
}

pub(super) fn copy_delivery(host: &mut Host, watch: u64, copy: &f::CopyAnswer) -> Duties {
    let document = w::Owned {
        owner: w::Owner::Family(w::Family { number: wire::FORGE }),
        version: wire::CLIENT_VERSION,
        record: copy.encode(&f::CEILINGS).unwrap(),
    };
    let event = w::StreamEvent::Delivery(w::Delivery { watch, document, digest: [0; 32] });
    host.report(Report::Heard(jig_client::Event::Streamed {
        message: jig_client::Streamed::Record(stream_bytes(&event)),
    }))
}

fn deliver_copy(host: &mut Host, watch: u64, copy: &f::CopyAnswer) {
    let duties = copy_delivery(host, watch, copy);
    admit(host, duties);
}

#[test]
fn enter_accepts_the_picked_copy_offer_once() {
    let (mut host, watch) = copy_host();
    deliver_copy(&mut host, watch, &copy(&[offer(3, b"Retry the read", Some(b"read"))]));
    assert!(text(&mut host).contains(TWO));
    assert_eq!(host.event_of(&Key::Enter), Some(Event::Act { act: Act::AcceptOffer { offer: 3 } }));
    empty(&host.report(Report::Key(Key::Down)));
    assert_eq!(host.event_of(&Key::Enter), Some(Event::Act { act: Act::AcceptOffer { offer: 2 } }));
    let pressed = host.report(Report::Key(Key::Enter));
    let duties = stored(&mut host, pressed);
    let sends: Vec<_> = duties
        .asked
        .iter()
        .filter_map(|request| {
            if let Request::Exchange { exchange, message: Message::Request(bytes), .. } = request {
                Some((*exchange, bytes))
            } else {
                None
            }
        })
        .collect();
    let [(exchange, bytes)] = sends.as_slice() else { panic!("one accept request, got {}", sends.len()) };
    let keyed = w::Keyed::decode(&w::CEILINGS, &mut Reader::new(bytes)).unwrap();
    assert_eq!(keyed.owner, w::Owner::Family(w::Family { number: wire::FORGE }));
    assert_eq!(keyed.version, wire::CLIENT_VERSION);
    let envelope = w::FamilyRequest::decode(&w::CEILINGS, &mut Reader::new(&keyed.request)).unwrap();
    assert_eq!(envelope.scope, w::Scope::Project(w::ScopeProject { value: PROJECT }));
    let request = wire::decode_requesting(&envelope.record, &f::CEILINGS).unwrap().request;
    assert_eq!(
        request,
        f::Request::AcceptOffer(f::AcceptOffer {
            project: PROJECT,
            task: CHAT,
            offer: 2,
            budget: f::OpenBudget::AsAllowed
        })
    );
    empty(&host.report(Report::Key(Key::Enter)));
    let answer = f::Answer { outcome: f::Outcome::OfferLanding(f::OfferLanding { task: 15 }) };
    reply(
        &mut host,
        *exchange,
        keyed_bytes(w::Owned { owner: keyed.owner, version: wire::CLIENT_VERSION, record: wire::answer(&answer) }),
    );
    assert!(text(&mut host).contains("● You accepted it: change T15, Retry the write."));
}

const FIRST_LANDING: &str = "Retry a short write";
const FIRST_OFFER: u32 = 1;

fn first_landing() -> f::CopyAnswer {
    let mut answer = copy(&[]);
    answer.exits.get_mut(0).expect("landing exit").headline = b"Land".as_slice().into();
    answer.offer = Some(offer(FIRST_OFFER, FIRST_LANDING.as_bytes(), Some(b"land")));
    answer
}

fn first_landing_below_the_box(frame: &str) {
    let (above, below) = frame.split_once(ONE).unwrap_or_else(|| panic!("no offer list: {frame}"));
    assert!(above.lines().any(|line| line.trim() == "❯"), "no empty box above the offer list: {frame}");
    assert!(below.contains(&format!("1. Land · {FIRST_LANDING}")), "{frame}");
}

fn link_foot(host: &mut Host, expected: &str) {
    let frame = text(host);
    assert!(frame.lines().last().unwrap().contains(expected), "expected {expected}: {frame}");
}

fn await_stream_retry(host: &mut Host) {
    // Watch backoffs can expire before the stream's independently jittered backoff.
    let until = host.env.now.saturating_add(host.env.limits.client.domain.backoff.first);
    loop {
        let at = host.deadline().expect("stream retry deadline");
        assert!(at > host.env.now && at <= until, "retry within the first backoff");
        let due = retry_at(host, at);
        if due.asked.iter().any(|request| matches!(request, Request::OpenStream { .. })) {
            return;
        }
    }
}

#[test]
fn reopening_a_chat_draws_the_offer_made_while_away() {
    let (mut host, watch) = copy_host();
    deliver_copy(&mut host, watch, &files_answer(&[]));
    let before = text(&mut host);
    let left = host.report(Report::Key(Key::Control(b'b')));
    let closed = admit_watches(&mut host, left);
    assert_eq!(host.root.pages().address(), &Address::Home { project: PROJECT });
    assert!(back::closes(&closed).contains(&watch), "the copy watch is closed on leaving");

    let waiting_offer = first_landing(); // No watch to receive it while away.
    let (reopened, _) = open_copy(&mut host, CHAT, &[], Box::default());
    deliver_copy(&mut host, reopened, &waiting_offer);

    assert!(!before.contains(ONE), "{before}");
    assert_ne!(reopened, watch, "a fresh copy watch");
    first_landing_below_the_box(&text(&mut host));
}

#[test]
fn a_copy_opening_without_a_record_recovers_its_offer() {
    const REPLACEMENT: [u8; 16] = [8; 16];
    let (mut host, _, _) = signed_host(true);
    let opening = go_to_copy(&mut host, CHAT);
    let (slot, first) = copy_batch_member(&opening);
    link_foot(&mut host, "● Live");
    host.report(slot.answer(None));
    link_foot(&mut host, "● Offline");
    host.report(Report::Heard(jig_client::Event::Done { exchange: slot.exchange }));

    await_stream_retry(&mut host);
    let w::StreamEvent::Opened(mut hello) =
        w::StreamEvent::decode(&w::CEILINGS, &mut Reader::new(&hello_for_me(&host, launchpad_me(true)))).unwrap()
    else {
        panic!("fixture hello")
    };
    hello.hello.stream = REPLACEMENT;
    let duties = host.report(Report::Heard(jig_client::Event::Streamed {
        message: jig_client::Streamed::Record(stream_bytes(&w::StreamEvent::Opened(hello))),
    }));
    let (_, reopened) = copy_batch_member(&duties);
    let opened = admit_watches(&mut host, duties);
    deliver_copy_task(&mut host, CHAT, &opened, &[], Box::default());
    deliver_copy(&mut host, reopened.watch, &first_landing());

    assert_eq!(reopened.stream, REPLACEMENT);
    assert_ne!(reopened.watch, first.watch);
    first_landing_below_the_box(&text(&mut host));
    // The list stands in the quiet line's place (temper/docs/design/client/tui/pages/README.md, 1).
    empty(&host.report(Report::Key(Key::Escape)));
    link_foot(&mut host, "● Live");
}

#[test]
fn offers_can_be_set_aside_and_brought_back() {
    for (name, keys, another, words) in [
        ("escape", vec![Key::Escape], false, ""),
        ("else", vec![Key::Down, Key::Down, Key::Enter], true, ""),
        ("typed", vec![Key::Char('x')], false, "x"),
    ] {
        let (mut host, watch) = copy_host();
        let read = offer(3, b"Retry the read", Some(b"read"));
        let copy = copy(if another { core::slice::from_ref(&read) } else { &[] });
        let (head, hint) =
            if another { (TWO, "2 offers stand · ↓ shows them") } else { (ONE, "an offer stands · ↓ shows it") };
        deliver_copy(&mut host, watch, &copy);
        assert!(text(&mut host).contains(head), "{name}");
        for key in keys {
            empty(&host.report(Report::Key(key)));
        }
        assert_eq!(host.words(), words.as_bytes(), "{name}");
        assert!(text(&mut host).contains(hint), "{name}");
        deliver_copy(&mut host, watch, &copy);
        assert!(!text(&mut host).contains(head), "{name}: the same offers stay aside");
        if !words.is_empty() {
            assert_eq!(host.event_of(&Key::Down), None, "no recall behind typed words");
            empty(&host.report(Report::Key(Key::Backspace)));
        }
        assert_eq!(host.event_of(&Key::Down), Some(Event::ShowOffers { chat: CHAT }), "{name}");
        empty(&host.report(Report::Key(Key::Down)));
        assert!(text(&mut host).contains(head), "{name}: Down brings it back");
        empty(&host.report(Report::Key(Key::Escape)));
        let mut newer = copy.clone();
        newer.offers = List::from_boxed(Box::new([offer(4, b"Run it again", Some(b"read"))]));
        deliver_copy(&mut host, watch, &newer);
        assert!(text(&mut host).contains("1. Hand it over · Run it again"), "{name}: a higher number brings it back");
        deliver_copy(&mut host, watch, &copy);
        assert!(text(&mut host).contains(head), "{name}: the new offer cleared the aside");
    }
}

pub(super) fn split_copy_host() -> (Host, u64, f::CopyAnswer, Duties) {
    let (mut host, watch) = copy_host();
    let mut copy = copy(&[]);
    copy.offer = None;
    deliver_copy(&mut host, watch, &copy);
    let duties = give(&mut host, Event::Act { act: Act::Mode { mode: Mode::Split } });
    let duties = admit_watches(&mut host, duties);
    (host, watch, copy, duties)
}

fn diff_read(duties: &Duties, since: &f::CopySince) -> Option<ReplySlot> {
    changes_read(duties, since, true)
}

fn changes_read(duties: &Duties, since: &f::CopySince, diff: bool) -> Option<ReplySlot> {
    super::playground::messages(duties).into_iter().find_map(|(slot, message)| {
        let Message::Read(bytes) = message else { return None };
        let owned = w::Owned::decode(&w::CEILINGS, &mut Reader::new(&bytes)).unwrap();
        if owned.owner != w::Owner::Family(w::Family { number: wire::FORGE }) {
            return None;
        }
        let family = w::FamilyRecord::decode(&w::CEILINGS, &mut Reader::new(&owned.record)).unwrap();
        let read = wire::decode_reading(&family.record, &f::CEILINGS).unwrap();
        let f::Read::CopyChanges(read) = read.read else { return None };
        (read.task == CHAT && read.since == *since && read.diff == diff && read.path.is_none()).then_some(slot)
    })
}

fn diff_reads(duties: &Duties) -> [ReplySlot; 2] {
    [
        diff_read(duties, &f::CopySince::Base).expect("base diff"),
        diff_read(duties, &f::CopySince::Turn).expect("turn diff"),
    ]
}

fn diff_answer(copy: &f::CopyAnswer, path: &str, added: u32) -> w::ReadAnswer {
    changes_answer(copy, path, added, true)
}

fn changes_answer(copy: &f::CopyAnswer, path: &str, added: u32, diff: bool) -> w::ReadAnswer {
    let diff = if diff {
        format!(
            "--- /dev/null\n+++ b/{path}\n@@ -0,0 +1,{added} @@\n{}",
            "+a diff line\n".repeat(usize::try_from(added).unwrap())
        )
        .into_bytes()
        .into_boxed_slice()
    } else {
        Box::default()
    };
    let changes = f::CopyChanges {
        from: copy.base,
        to: copy.head,
        files: List::from_boxed(Box::new([f::CopyChangedFile {
            path: path.as_bytes().into(),
            change: f::CopyFileChange::Added,
            lines: f::CopyLines::Counted(f::CopyLineCounts { added, removed: 0 }),
        }])),
        cut: None,
        diff,
        diff_cut: None,
    };
    span_answer(changes)
}

fn span_answer(changes: f::CopyChanges) -> w::ReadAnswer {
    let record = f::CopyChangesAnswer { result: f::CopyChangesShown::Changes(changes) }.encode(&f::CEILINGS).unwrap();
    w::ReadAnswer::Value(w::Owned {
        owner: w::Owner::Family(w::Family { number: wire::FORGE }),
        version: wire::CLIENT_VERSION,
        record,
    })
}

const BUSY: w::ReadAnswer = w::ReadAnswer::None(w::ReadAnswerNone { value: w::ReadNone::Busy });
const BUSY_WORDS: &str = "connector admission busy";
const BASE_PATH: &str = "src/io.c";
const NEXT_BASE_PATH: &str = "src/next.c";
const TURN_PATH: &str = "tests/retry.c";
const SHORT_DIFF: u32 = 1; // One added line fits comfortably at half.
const RETRY_FIRST: Duration = Duration::from_secs(1); // copy.md, 10, Which answer stands.
const COPY_HINT: &str = "1 file changed · Ctrl-o";
const TURN_SUMMARY: &str = "± Changed 1 file: retry.c +1 · Ctrl-o shows it";

fn copy_history() -> [w::DecodedActivityLine; 2] {
    const PROMPT_ROWS: usize = 28; // A prompt taller than the copy host's 24-row frame.
    const PROMPT: u64 = 1;
    const END: u64 = 2;
    const ATTEMPT: u64 = 1;
    [
        w::DecodedActivityLine {
            source: w::ActivityLine {
                task: CHAT,
                position: PROMPT,
                at: 0,
                line: w::Activity::Words(w::ActivityWords {
                    message: PROMPT,
                    by: w::Requester::Person(w::RequesterPerson { value: 73 }),
                    kind: w::MessageKind::Words,
                    words: "A line in the earlier prompt.\n".repeat(PROMPT_ROWS).into_bytes().into_boxed_slice(),
                }),
            },
            decoded: None,
        },
        w::DecodedActivityLine {
            source: w::ActivityLine {
                task: CHAT,
                position: END,
                at: Duration::from_secs(10).as_nanos(),
                line: w::Activity::RunEnded(w::ActivityRunEnded {
                    attempt: ATTEMPT,
                    end: w::RunEnd::Finished,
                    spent: 0,
                    bound: None,
                    cut: List::with_capacity(0),
                }),
            },
            decoded: None,
        },
    ]
}

fn folded_with_summary() -> Host {
    let (mut host, watch, _) = copy_host_with_history(&copy_history(), Box::default());
    let mut copy = copy(&[]);
    copy.offer = None;
    let duties = copy_delivery(&mut host, watch, &copy);
    let duties = admit_watches(&mut host, duties);
    let base = changes_read(&duties, &f::CopySince::Base, false).expect("folded base counts");
    let turn = changes_read(&duties, &f::CopySince::Turn, false).expect("folded turn counts");
    reply_changes(
        &mut host,
        &[
            (base, changes_answer(&copy, BASE_PATH, SHORT_DIFF, false)),
            (turn, changes_answer(&copy, TURN_PATH, SHORT_DIFF, false)),
        ],
    );
    host
}

#[test]
fn paging_back_restores_the_folded_copy_hint() {
    let mut host = folded_with_summary();
    for (key, summary, hint) in
        [(None, true, false), (Some(Key::PageUp), false, true), (Some(Key::PageDown), true, false)]
    {
        if let Some(key) = key {
            host.report(Report::Key(key));
        }
        let drawn = text(&mut host);
        assert_eq!(drawn.contains(TURN_SUMMARY), summary, "{drawn}");
        assert_eq!(drawn.contains(COPY_HINT), hint, "{drawn}");
    }
}

fn reply_changes(host: &mut Host, answers: &[(ReplySlot, w::ReadAnswer)]) {
    for (slot, answer) in answers {
        reply_span(host, *slot, answer);
    }
    for (index, (slot, _)) in answers.iter().enumerate() {
        if slot.member.is_some() && !answers.iter().take(index).any(|(earlier, _)| earlier.exchange == slot.exchange) {
            let duties = host.report(Report::Heard(jig_client::Event::Done { exchange: slot.exchange }));
            admit_watches(host, duties);
        }
    }
}

fn reply_span(host: &mut Host, slot: ReplySlot, answer: &w::ReadAnswer) {
    let mut out = Writer::new(usize::try_from(answer.measure(&w::CEILINGS).unwrap()).unwrap());
    answer.write(&w::CEILINGS, &mut out).unwrap();
    let duties = reply_slot(host, slot, out.finish());
    admit_watches(host, duties);
}

fn retry_at(host: &mut Host, at: Time) -> Duties {
    host.clocks(at, host.env.wall);
    let duties = host.report(Report::Due);
    admit_watches(host, duties)
}

#[test]
fn a_busy_turn_read_retries_without_drawing_a_refusal() {
    let (mut host, _, copy, duties) = split_copy_host();
    let [base, turn] = diff_reads(&duties);
    reply_changes(&mut host, &[(base, diff_answer(&copy, BASE_PATH, SHORT_DIFF)), (turn, BUSY)]);

    let drawn = text(&mut host);
    assert!(drawn.lines().any(|line| line.trim_end().ends_with("The last turn")), "{drawn}");
    assert!(!drawn.contains(BUSY_WORDS), "{drawn}");
    let due = host.env.now.saturating_add(RETRY_FIRST);
    assert_eq!(host.deadline(), Some(due));
    let duties = retry_at(&mut host, due);
    let turn = diff_read(&duties, &f::CopySince::Turn).expect("turn diff retried");
    reply_changes(&mut host, &[(turn, diff_answer(&copy, TURN_PATH, SHORT_DIFF))]);

    let drawn = text(&mut host);
    assert!(drawn.lines().any(|line| line.contains(TURN_PATH) && line.contains("· line 1")), "{drawn}");
    assert!(drawn.contains("+ a diff line"), "{drawn}");
    assert!(!drawn.contains(BUSY_WORDS), "{drawn}");
}

#[test]
fn a_busy_base_read_keeps_its_held_files_until_retry() {
    let (mut host, watch, mut copy, duties) = split_copy_host();
    let [base, turn] = diff_reads(&duties);
    reply_changes(
        &mut host,
        &[(base, diff_answer(&copy, BASE_PATH, SHORT_DIFF)), (turn, diff_answer(&copy, TURN_PATH, SHORT_DIFF))],
    );

    copy.head = [2; 32];
    let duties = copy_delivery(&mut host, watch, &copy);
    let duties = admit_watches(&mut host, duties);
    let [base, turn] = diff_reads(&duties);
    reply_changes(&mut host, &[(base, BUSY), (turn, diff_answer(&copy, TURN_PATH, SHORT_DIFF))]);

    let drawn = text(&mut host);
    assert!(drawn.contains(BASE_PATH) && !drawn.contains(BUSY_WORDS), "{drawn}");
    let due = host.env.now.saturating_add(RETRY_FIRST);
    let duties = retry_at(&mut host, due);
    let base = diff_read(&duties, &f::CopySince::Base).expect("base diff retried");
    reply_changes(&mut host, &[(base, diff_answer(&copy, NEXT_BASE_PATH, SHORT_DIFF))]);
    let drawn = text(&mut host);
    assert!(drawn.contains(NEXT_BASE_PATH) && !drawn.contains(BASE_PATH), "{drawn}");
}

#[test]
fn a_copy_pane_at_all_starts_at_its_head() {
    // More rows than the 24-row copy host can show, so scrolling down can hide the head.
    const LONG_DIFF: u32 = 32;
    let (mut host, _, copy, duties) = split_copy_host();
    let [base, turn] = diff_reads(&duties);
    reply_changes(
        &mut host,
        &[(base, diff_answer(&copy, BASE_PATH, LONG_DIFF)), (turn, diff_answer(&copy, TURN_PATH, SHORT_DIFF))],
    );
    host.frame();
    host.focus.scroll = 10;
    host.focus.follow = true;
    host.report(Report::Key(Key::Control(b'o')));
    assert!(text(&mut host).starts_with("Its copy"));
    assert_eq!(host.focus.scroll, 0);
    assert!(!host.focus.follow);
}

const PANE_SIZE: Size = Size { columns: 110, rows: 32 };
const PANE_DIFF: u32 = 120; // Several pages at half and at all.

fn half_columns(host: &mut Host) -> (String, String) {
    let mut chat = String::new();
    let mut pane = String::new();
    for (left, right) in text(host).lines().filter_map(|line| line.split_once('│')) {
        chat.push_str(left);
        chat.push('\n');
        pane.push_str(right);
        pane.push('\n');
    }
    (chat, pane)
}

fn press_pane_page(host: &mut Host, key: Key) {
    assert_eq!(host.event_of(&key), None, "no event for {key:?}");
    empty(&host.report(Report::Key(key)));
}

#[test]
fn a_copy_pane_pages_at_half_and_at_all() {
    let (mut host, watch, _) = copy_host_with_history(&copy_history(), Box::default());
    host.report(Report::Resize(PANE_SIZE));
    let copy = f::CopyAnswer { offer: None, ..copy(&[]) };
    deliver_copy(&mut host, watch, &copy);
    host.frame();
    let duties = host.report(Report::Key(Key::Control(b'o')));
    let [base, turn] = diff_reads(&admit_watches(&mut host, duties));
    reply_changes(
        &mut host,
        &[(base, diff_answer(&copy, BASE_PATH, PANE_DIFF)), (turn, diff_answer(&copy, TURN_PATH, PANE_DIFF))],
    );
    host.frame();
    host.report(Report::Key(Key::PageUp));
    let at_head = half_columns(&mut host);
    let initial = host.focus;
    let page = u32::from(initial.side_rows - 1);
    assert_eq!(host.view.pane_mode(), Some(Mode::Split));
    assert!(at_head.1.contains("The last turn"), "{}", at_head.1);

    for down in [Key::ControlAlt(b'v'), Key::AltPageDown] {
        press_pane_page(&mut host, down);
        let now = half_columns(&mut host);
        assert_eq!(now.0, at_head.0);
        assert_ne!(now.1, at_head.1);
        assert!(now.1.contains("+ a diff line") && !now.1.contains("The last turn"), "{}", now.1);
        assert_eq!(host.focus, Focus { side_scroll: page, ..initial });
        press_pane_page(&mut host, Key::AltPageUp);
        assert_eq!(half_columns(&mut host), at_head);
    }
    press_pane_page(&mut host, Key::AltPageDown);
    let scrolled = half_columns(&mut host);
    host.report(Report::Key(Key::PageDown));
    let after_body_page = half_columns(&mut host);
    assert_ne!(after_body_page.0, scrolled.0);
    assert_eq!(after_body_page.1, scrolled.1);

    empty(&host.report(Report::Key(Key::Escape)));
    let folded = host.frame().print();
    for key in [Key::AltPageDown, Key::AltPageUp, Key::ControlAlt(b'v')] {
        press_pane_page(&mut host, key);
        assert!(host.frame().print() == folded, "other-window keys must leave the folded frame alone");
    }
    host.report(Report::Key(Key::Control(b'o')));
    assert_eq!(half_columns(&mut host).1, at_head.1);
    press_pane_page(&mut host, Key::AltPageDown);
    host.frame();
    host.report(Report::Key(Key::Control(b'o')));
    let all_head = host.frame().print();
    assert_eq!(host.view.pane_mode(), Some(Mode::Draft));
    assert_eq!((host.focus.scroll, host.focus.side_scroll, host.focus.side_rows), (0, 0, 0));
    empty(&host.report(Report::Key(Key::PageDown)));
    let all_page = host.frame().print();
    assert!(all_page != all_head, "PgDn must move the full-width pane");
    empty(&host.report(Report::Key(Key::PageUp)));
    assert!(host.frame().print() == all_head, "PgUp must return to the same full-width frame");
    for down in [Key::ControlAlt(b'v'), Key::AltPageDown] {
        press_pane_page(&mut host, down);
        assert!(host.frame().print() == all_page, "the other window's down page must match PgDn at all");
        press_pane_page(&mut host, Key::AltPageUp);
        assert!(host.frame().print() == all_head, "Alt-PgUp must match PgUp at all");
    }
}

#[test]
fn a_growing_turn_diff_keeps_its_place_at_half() {
    let (mut host, watch, mut copy, duties) = split_copy_host();
    host.report(Report::Resize(PANE_SIZE));
    let [base, turn] = diff_reads(&duties);
    reply_changes(
        &mut host,
        &[(base, diff_answer(&copy, BASE_PATH, PANE_DIFF)), (turn, diff_answer(&copy, TURN_PATH, PANE_DIFF))],
    );
    host.frame();
    press_pane_page(&mut host, Key::AltPageDown);
    let (_, before) = half_columns(&mut host);
    let start = host.focus.side_scroll;
    assert!(start > 0);
    assert!(before.contains("+ a diff line") && !before.contains(TURN_PATH), "{before}");

    copy.head = [2; 32];
    let duties = copy_delivery(&mut host, watch, &copy);
    let [base, turn] = diff_reads(&admit_watches(&mut host, duties));
    reply_changes(
        &mut host,
        &[(base, diff_answer(&copy, BASE_PATH, PANE_DIFF)), (turn, diff_answer(&copy, TURN_PATH, PANE_DIFF + 10))],
    );
    assert_eq!(half_columns(&mut host).1, before);
    assert_eq!(host.focus.side_scroll, start);
    press_pane_page(&mut host, Key::AltPageUp);
    assert!(half_columns(&mut host).1.contains("+130"), "the larger diff is now held");
}

#[test]
fn the_turn_diff_arriving_keeps_the_place_reached_while_loading() {
    let (mut host, _, copy, duties) = split_copy_host();
    host.report(Report::Resize(PANE_SIZE));
    let [base, turn] = diff_reads(&duties);
    let files = (1..=38)
        .map(|number| f::CopyChangedFile {
            path: format!("src/file-{number:02}.c").into_bytes().into(),
            change: f::CopyFileChange::Added,
            lines: f::CopyLines::Counted(f::CopyLineCounts { added: 1, removed: 0 }),
        })
        .collect::<Vec<_>>();
    let answer = span_answer(f::CopyChanges {
        from: copy.base,
        to: copy.head,
        files: List::from_boxed(files.into_boxed_slice()),
        cut: None,
        diff: Box::default(),
        diff_cut: None,
    });
    // Leave the turn read open even if base and turn share a batch.
    reply_span(&mut host, base, &answer);
    let (_, head) = half_columns(&mut host);
    assert!(!head.contains("Loading the diff") && !head.contains("file-38.c"), "{head}");
    press_pane_page(&mut host, Key::ControlAlt(b'v'));
    let (_, loading) = half_columns(&mut host);
    let start = host.focus.side_scroll;
    assert!(start > 0 && loading.contains("file-38.c"), "{loading}");
    let (before_row, _) = loading.split_once("Loading the diff").expect("the loading row is now visible");
    let (stable, _) = before_row.rsplit_once('\n').expect("rows above the loading row");

    reply_changes(&mut host, &[(turn, diff_answer(&copy, TURN_PATH, PANE_DIFF))]);
    let (_, arrived) = half_columns(&mut host);
    assert_eq!(host.focus.side_scroll, start);
    assert!(arrived.starts_with(stable), "{arrived}");
    assert!(arrived.contains(TURN_PATH) && !arrived.contains("Loading the diff"), "{arrived}");
}

#[test]
fn the_other_window_keys_page_an_ask_temper_draft_at_half() {
    let document = draft_note(format!("# Draft\n\n{}", "line\n\n".repeat(72)).into_bytes().into());
    let mut host = reply_host_with_draft(Some(document));
    host.report(Report::Resize(PANE_SIZE));
    host.frame();
    host.report(Report::Key(Key::Control(b'o')));
    let draft = half_columns(&mut host);
    assert_eq!(host.view.pane_mode(), Some(Mode::Split));
    assert!(draft.1.contains("draft.md"), "{}", draft.1);
    let initial = host.focus;
    for down in [Key::ControlAlt(b'v'), Key::AltPageDown] {
        press_pane_page(&mut host, down);
        let scrolled = half_columns(&mut host);
        assert_eq!(scrolled.0, draft.0);
        assert!(scrolled.1.contains("line") && !scrolled.1.contains("draft.md"), "{}", scrolled.1);
        assert_eq!(host.focus, Focus { side_scroll: u32::from(initial.side_rows - 1), ..initial });
        press_pane_page(&mut host, Key::AltPageUp);
        assert_eq!(half_columns(&mut host), draft);
    }
}

#[test]
fn reopening_a_chat_does_not_invent_dropped_file_history() {
    const OLDER: u64 = 1;
    const NEWER: u64 = 2;
    let mut older = super::files::handed(OLDER);
    older.name = b"older.txt".as_slice().into();
    let newer = super::files::handed(NEWER);
    let rows = copy_history();
    let (mut host, watch, _) = copy_host_with_history(&rows, Box::default());
    deliver_copy(&mut host, watch, &files_answer(&[newer.clone(), older]));
    let answer = files_answer(&[newer]);
    deliver_copy(&mut host, watch, &answer);
    let before = text(&mut host);
    typed(&mut host, b"/new");
    super::files::press(&mut host, Key::Enter);
    let (watch, _, _) = open_copy_page(&mut host, CHAT, &rows, Box::default());
    deliver_copy(&mut host, watch, &answer);
    let after = text(&mut host);
    assert!(before.contains("older.txt · 5 bytes — no longer kept"), "{before}");
    assert!(!after.contains("older.txt") && after.contains("a.txt · 5 bytes — /files to save"), "{after}");
}

#[test]
fn files_leaves_the_paged_diff_in_either_place() {
    let (mut host, watch, _) = copy_host_with_history(&copy_history(), Box::default());
    host.report(Report::Resize(PANE_SIZE));
    let answer = files_answer(&[]);
    deliver_copy(&mut host, watch, &answer);
    host.frame();
    let duties = host.report(Report::Key(Key::Control(b'o')));
    let [base, turn] = diff_reads(&admit_watches(&mut host, duties));
    reply_changes(
        &mut host,
        &[(base, diff_answer(&answer, BASE_PATH, PANE_DIFF)), (turn, diff_answer(&answer, TURN_PATH, PANE_DIFF))],
    );
    typed(&mut host, b"Keep this draft");
    for (mode, page) in [(Mode::Split, Key::AltPageDown), (Mode::Draft, Key::PageDown)] {
        host.frame();
        host.report(Report::Key(page));
        let before = text(&mut host);
        let scrolled = (host.focus.scroll, host.focus.side_scroll);
        super::files::press(&mut host, Key::Alt('/'));
        super::files::press(&mut host, Key::Down); // The only file command when no send is offered.
        super::files::press(&mut host, Key::Enter);
        let files = text(&mut host);
        empty(&super::files::press(&mut host, Key::Control(b'o')));
        empty(&super::files::press(&mut host, Key::AltPageDown));
        empty(&super::files::press(&mut host, Key::Escape));
        let after = text(&mut host);
        assert!(files.contains("No files from this chat yet") && !files.contains("+ a diff line"), "{files}");
        assert_eq!(host.view.pane_mode(), Some(mode));
        assert_eq!((host.focus.scroll, host.focus.side_scroll), scrolled);
        assert_eq!(after, before);
        host.report(Report::Key(Key::Control(b'o')));
    }
}
