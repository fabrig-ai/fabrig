//! The copy's offers and changes (temper/docs/design/client/tui/pages/copy.md, 4–7 and 10).
use super::*;
use root::pages::chat::document::Mode;
use temper_client_protocol_wire::{self as wire, v1 as f};

pub(super) const CHAT: u64 = 12;
const PROJECT: u32 = 3;
const ONE: &str = "An offer · Enter accepts it";
const TWO: &str = "Two offers · Enter accepts the one picked";

fn copy_host() -> (Host, u64) {
    let (host, copy, _) = copy_host_with_history(&[], Box::default());
    (host, copy)
}

pub(super) fn composing_copy_host() -> Host {
    composing_copy_with_files(&[])
}

pub(super) fn composing_copy_with_files(handed_files: &[f::HandedFileLine]) -> Host {
    composing_copy_with_task(handed_files).0
}

pub(super) fn composing_copy_with_task(handed_files: &[f::HandedFileLine]) -> (Host, u64) {
    let (mut host, watch, task) = copy_host_with_history(&[], close::offers(&[w::ActKind::Message]));
    let answer = f::CopyAnswer { offer: None, handed_files: List::from_boxed(handed_files.into()), ..copy(&[]) };
    deliver_copy(&mut host, watch, &answer);
    (host, task)
}

fn copy_host_with_history(rows: &[w::DecodedActivityLine], acts: Box<[u8]>) -> (Host, u64, u64) {
    let (mut host, _, _) = signed_host(true);
    let duties = give(&mut host, Event::Act { act: Act::Go { address: Address::Chat { task: CHAT } } });
    let duties = admit_watches(&mut host, duties);
    let copy = copy_watch(&duties, CHAT);
    let watch = watch(&duties, &w::Subject::Task(w::SubjectTask { task: CHAT }));
    let activity = read_exchange(&duties, "activity");
    let mut task = records::task_record();
    task.project = PROJECT;
    task.chip = chat_chip(CHAT, b"Try both changes");
    task.activity = rows.last().map_or(0, |row| row.source.position);
    task.result = None;
    task.delegates = Box::default();
    task.waits_on = w::WaitsOn::News;
    task.acts = acts;
    let duties = delivery(&mut host, watch, &w::DeliveryValue::Task(Box::new(task)));
    admit(&mut host, duties);
    follow::read_activity(&mut host, activity, rows);
    host.report(Report::Resize(Size { columns: 120, rows: 24 }));
    (host, copy, watch)
}

pub(super) fn copy_watch(duties: &Duties, task: u64) -> u64 {
    all_openings(duties)
        .into_iter()
        .find(|open| {
            if open.subject.owner != w::Owner::Family(w::Family { number: wire::FORGE }) {
                return false;
            }
            let envelope = w::FamilyRecord::decode(&w::CEILINGS, &mut Reader::new(&open.subject.record)).unwrap();
            wire::decode_watching(&envelope.record, &f::CEILINGS)
                .is_some_and(|watching| watching.watch == f::Watch::Copy(f::CopySubject { task }))
        })
        .expect("copy watch")
        .watch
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
        let mut out = Writer::new(usize::try_from(answer.measure(&w::CEILINGS).unwrap()).unwrap());
        answer.write(&w::CEILINGS, &mut out).unwrap();
        let duties = reply_slot(host, *slot, out.finish());
        admit_watches(host, duties);
    }
    for (index, (slot, _)) in answers.iter().enumerate() {
        if slot.member.is_some() && !answers.iter().take(index).any(|(earlier, _)| earlier.exchange == slot.exchange) {
            let duties = host.report(Report::Heard(jig_client::Event::Done { exchange: slot.exchange }));
            admit_watches(host, duties);
        }
    }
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
