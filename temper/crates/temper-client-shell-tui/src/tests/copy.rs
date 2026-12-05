//! The copy offer keys and their requests (temper/docs/design/client/tui/pages/copy.md, 4–7).
use super::*;
use temper_client_protocol_wire::{self as wire, v1 as f};

const CHAT: u64 = 12;
const PROJECT: u32 = 3;
const ONE: &str = "An offer · Enter accepts it";
const TWO: &str = "Two offers · Enter accepts the one picked";

fn copy_host() -> (Host, u64) {
    let (mut host, _, _) = signed_host(true);
    let duties = give(&mut host, Event::Act { act: Act::Go { address: Address::Chat { task: CHAT } } });
    let duties = admit_watches(&mut host, duties);
    let copy = all_openings(&duties)
        .into_iter()
        .find(|open| {
            if open.subject.owner != w::Owner::Family(w::Family { number: wire::FORGE }) {
                return false;
            }
            let envelope = w::FamilyRecord::decode(&w::CEILINGS, &mut Reader::new(&open.subject.record)).unwrap();
            wire::decode_watching(&envelope.record, &f::CEILINGS)
                .is_some_and(|watching| watching.watch == f::Watch::Copy(f::CopySubject { task: CHAT }))
        })
        .expect("copy watch");
    let watch = watch(&duties, &w::Subject::Task(w::SubjectTask { task: CHAT }));
    let mut task = records::task_record();
    task.project = PROJECT;
    task.chip = chat_chip(CHAT, b"Try both changes");
    task.activity = 0;
    task.result = None;
    task.delegates = Box::default();
    task.waits_on = w::WaitsOn::News;
    let duties = delivery(&mut host, watch, &w::DeliveryValue::Task(Box::new(task)));
    admit(&mut host, duties);
    host.report(Report::Resize(Size { columns: 120, rows: 24 }));
    (host, copy.watch)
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

fn copy(offers: &[f::StandingOffer]) -> f::CopyAnswer {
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
    }
}

fn deliver_copy(host: &mut Host, watch: u64, copy: &f::CopyAnswer) {
    let document = w::Owned {
        owner: w::Owner::Family(w::Family { number: wire::FORGE }),
        version: wire::CLIENT_VERSION,
        record: copy.encode(&f::CEILINGS).unwrap(),
    };
    let event = w::StreamEvent::Delivery(w::Delivery { watch, document, digest: [0; 32] });
    let duties = host.report(Report::Heard(jig_client::Event::Streamed {
        message: jig_client::Streamed::Record(stream_bytes(&event)),
    }));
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

fn base_diff_read(duties: &Duties) -> ReplySlot {
    super::playground::messages(duties)
        .into_iter()
        .find_map(|(slot, message)| {
            let Message::Read(bytes) = message else { return None };
            let owned = w::Owned::decode(&w::CEILINGS, &mut Reader::new(&bytes)).unwrap();
            if owned.owner != w::Owner::Family(w::Family { number: wire::FORGE }) {
                return None;
            }
            let family = w::FamilyRecord::decode(&w::CEILINGS, &mut Reader::new(&owned.record)).unwrap();
            let read = wire::decode_reading(&family.record, &f::CEILINGS).unwrap();
            let f::Read::CopyChanges(read) = read.read else { return None };
            (read.since == f::CopySince::Base && read.diff).then_some(slot)
        })
        .expect("half asks for the base diff")
}

fn answer_base_diff(host: &mut Host, slot: ReplySlot, copy: &f::CopyAnswer) {
    // More rows than the 24-row copy host can show, so scrolling down can hide the head.
    const ADDED: u32 = 32;
    let diff = format!(
        "--- /dev/null\n+++ b/src/io.c\n@@ -0,0 +1,{ADDED} @@\n{}",
        "+a diff line\n".repeat(usize::try_from(ADDED).unwrap())
    );
    let changes = f::CopyChanges {
        from: copy.base,
        to: copy.head,
        files: List::from_boxed(Box::new([f::CopyChangedFile {
            path: b"src/io.c".as_slice().into(),
            change: f::CopyFileChange::Added,
            lines: f::CopyLines::Counted(f::CopyLineCounts { added: ADDED, removed: 0 }),
        }])),
        cut: None,
        diff: diff.into_bytes().into_boxed_slice(),
        diff_cut: None,
    };
    let record = f::CopyChangesAnswer { result: f::CopyChangesShown::Changes(changes) }.encode(&f::CEILINGS).unwrap();
    let answer = w::ReadAnswer::Value(w::Owned {
        owner: w::Owner::Family(w::Family { number: wire::FORGE }),
        version: wire::CLIENT_VERSION,
        record,
    });
    let mut out = Writer::new(usize::try_from(answer.measure(&w::CEILINGS).unwrap()).unwrap());
    answer.write(&w::CEILINGS, &mut out).unwrap();
    let duties = reply_slot(host, slot, out.finish());
    admit(host, duties);
    if slot.member.is_some() {
        let duties = host.report(Report::Heard(jig_client::Event::Done { exchange: slot.exchange }));
        admit(host, duties);
    }
}

#[test]
fn a_copy_pane_at_all_starts_at_its_head() {
    use root::pages::chat::document::Mode;
    let (mut host, watch) = copy_host();
    let mut copy = copy(&[]);
    copy.offer = None;
    deliver_copy(&mut host, watch, &copy);
    let duties = give(&mut host, Event::Act { act: Act::Mode { mode: Mode::Split } });
    let duties = admit_watches(&mut host, duties);
    answer_base_diff(&mut host, base_diff_read(&duties), &copy);
    host.frame();
    host.focus.scroll = 10;
    host.focus.follow = true;
    host.report(Report::Key(Key::Control(b'o')));
    assert!(text(&mut host).starts_with("Its copy"));
    assert_eq!(host.focus.scroll, 0);
    assert!(!host.focus.follow);
}
