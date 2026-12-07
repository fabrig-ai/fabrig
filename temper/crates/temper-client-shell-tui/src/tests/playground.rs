//! A playground started elsewhere while the front is live (client/tui/box.md, The playground).
use super::*;
use temper_client_protocol_wire::{self as wire, v1 as f};

pub(super) fn messages(duties: &Duties) -> Vec<(ReplySlot, Message)> {
    let mut messages = Vec::new();
    for request in &duties.asked {
        if let Request::Exchange { exchange, message, .. } = request {
            if let Message::Batch(bytes) = message {
                messages.extend(
                    batch_members(bytes)
                        .into_iter()
                        .map(|(member, message)| (ReplySlot { exchange: *exchange, member: Some(member) }, message)),
                );
            } else if let Message::Read(bytes) = message {
                messages.push((ReplySlot { exchange: *exchange, member: None }, Message::Read(bytes.clone())));
            } else if let Message::Watch(bytes) = message {
                messages.push((ReplySlot { exchange: *exchange, member: None }, Message::Watch(bytes.clone())));
            }
        }
    }
    messages
}

pub(super) fn forges_watch(duties: &Duties) -> u64 {
    messages(duties)
        .into_iter()
        .find_map(|(_, message)| {
            let Message::Watch(bytes) = message else { return None };
            let open = w::Open::decode(&w::CEILINGS, &mut Reader::new(&bytes)).unwrap();
            if open.subject.owner == w::Owner::Jig {
                return None;
            }
            let envelope =
                w::FamilyRecord::decode(&w::CEILINGS, &mut Reader::new(open.subject.record.as_ref())).unwrap();
            let watch = wire::decode_watching(envelope.record.as_ref(), &f::CEILINGS).unwrap();
            (watch.watch == f::Watch::Forges).then_some(open.watch)
        })
        .expect("session forges watch")
}

fn playground_read(duties: &Duties) -> ReplySlot {
    messages(duties)
        .into_iter()
        .find_map(|(slot, message)| {
            let Message::Read(bytes) = message else { return None };
            let owned = w::Owned::decode(&w::CEILINGS, &mut Reader::new(&bytes)).unwrap();
            if owned.owner == w::Owner::Jig {
                return None;
            }
            let envelope = w::FamilyRecord::decode(&w::CEILINGS, &mut Reader::new(owned.record.as_ref())).unwrap();
            let read = wire::decode_reading(envelope.record.as_ref(), &f::CEILINGS).unwrap();
            (read.read == f::Read::Playground).then_some(slot)
        })
        .expect("a first fake row refreshes the playground read")
}

#[test]
fn a_first_forges_delivery_with_the_playground_draws_it_without_reconnecting() {
    let mut host = host();
    start_local(&mut host, true, true, None, None);
    let signing = host.report(Report::Local { link: Some(local_link("127.0.0.1:8367", LOCAL_SECRET)) });
    let duties = reply(&mut host, local_exchange(&signing), sign_in_bytes(&signed_in_answer()));
    admit(&mut host, duties);
    let hello = hello_for_me(&host, launchpad_me(false));
    let duties =
        host.report(Report::Heard(jig_client::Event::Streamed { message: jig_client::Streamed::Record(hello) }));
    let duties = admit(&mut host, duties);
    let watch = forges_watch(&duties);
    assert!(host.root.forge().playground_answered());
    assert!(host.root.forge().playground().is_none(), "the initial read preceded the other client's start");
    assert!(text(&mut host).contains("Welcome. Set temper up"));

    // The stream can coalesce away the empty forges document before this first delivery.
    let event = w::StreamEvent::Delivery(w::Delivery {
        watch,
        document: goal::family(goal::forges(f::Mode::Fake)),
        digest: [0; 32],
    });
    let duties = host.report(Report::Heard(jig_client::Event::Streamed {
        message: jig_client::Streamed::Record(stream_bytes(&event)),
    }));
    let duties = admit_watches(&mut host, duties);
    let exchange = playground_read(&duties);
    let since_live = Duration::from_secs(2);
    host.clocks(Time::ZERO.saturating_add(since_live), Wall::from_nanos(since_live.as_nanos()));
    let duties = delivery(&mut host, 0, &w::DeliveryValue::Me(launchpad_me(true)));
    admit(&mut host, duties);
    assert_eq!(host.root.pages().address(), &Address::Home { project: 3 });

    deliver_playground(&mut host, exchange, Some(&widget()));
    let reading = text(&mut host);
    assert!(reading.contains("Reading Project…"), "{reading}");
    assert!(!reading.contains("This is the playground"), "{reading}");
    let end = Wall::from_nanos(START_WAIT.as_nanos());
    assert_eq!(host.view.tick(), Some(end), "the bound starts before the welcome is left");
    host.clocks(Time::ZERO.saturating_add(START_WAIT), end);
    host.report(Report::Due);
    let chats = text(&mut host);
    assert!(chats.lines().last().unwrap().contains("playground"), "the live quiet line: {chats}");
    assert!(!chats.contains("This is the playground"), "the banner belongs to the Status tab: {chats}");
    host.report(Report::Key(Key::BackTab));
    host.report(Report::Key(Key::BackTab));
    let frame = text(&mut host);
    let words = frame.lines().map(str::trim).collect::<Vec<_>>().join(" ");
    assert!(words.contains("This is the playground: a scripted model and in-memory forge."), "{frame}");
    assert!(frame.lines().last().unwrap().contains("playground"), "the live quiet line: {frame}");
    assert_eq!(host.root.client().link().state, jig_client::Link::Live);
}

const PROJECT: u32 = 3;
const HOME: Address = Address::Home { project: PROJECT };
const PAIR: &[u8] = b"pair";
const COMMAND: &[u8] = b"/tour pair";
const TOUR_REQUEST: &[u8] = b"Snap shapes to a grid while dragging";
const REQUEST_STEP: &str = "Pair on a change, 1 of 1: Ask for it";
const FIRST_READ: u32 = 1;
const NEXT_READ: u32 = 2;

fn widget() -> f::PlaygroundAnswer {
    f::PlaygroundAnswer {
        tours: List::with_capacity(0),
        state: f::PlaygroundState::Running,
        project: Some(PROJECT),
        forge: 2,
        provider: 3,
        owner: b"playground".as_slice().into(),
        name: b"widget".as_slice().into(),
        cues: List::with_capacity(0),
    }
}

fn toured(started: bool, reached: Option<f::TourReached>) -> f::PlaygroundAnswer {
    f::PlaygroundAnswer {
        name: b"whiteboard".as_slice().into(),
        tours: List::from_boxed(Box::new([f::PlaygroundTour {
            name: PAIR.into(),
            title: b"Pair on a change".as_slice().into(),
            length: b"About two minutes".as_slice().into(),
            request: TOUR_REQUEST.into(),
            steps: List::from_boxed(Box::new([f::TourStep {
                title: b"Ask for it".as_slice().into(),
                words: b"Send the request.".as_slice().into(),
                points_at: None,
                when: f::TourWhen::Request,
                panel: None,
            }])),
            started,
            reached,
            chat: None,
            work: None,
        }])),
        ..widget()
    }
}

fn deliver_playground(host: &mut Host, slot: ReplySlot, row: Option<&f::PlaygroundAnswer>) {
    let answer = match row {
        Some(row) => w::ReadAnswer::Value(goal::family(wire::playground_answer(row))),
        None => w::ReadAnswer::None(w::ReadAnswerNone { value: w::ReadNone::Unknown }),
    };
    let mut writer = Writer::new(usize::try_from(answer.measure(&w::CEILINGS).unwrap()).unwrap());
    answer.write(&w::CEILINGS, &mut writer).unwrap();
    let duties = reply_slot(host, slot, writer.finish());
    admit(host, duties);
    if slot.member.is_some() {
        let duties = host.report(Report::Heard(jig_client::Event::Done { exchange: slot.exchange }));
        admit(host, duties);
    }
}

fn refresh(host: &mut Host, watch: u64, revision: u32, row: Option<&f::PlaygroundAnswer>) {
    let document = wire::forges(&f::Forges {
        playground_revision: revision,
        forges: List::with_capacity(0),
        full: List::with_capacity(0),
        linked: false,
    });
    let digest = skein_lib::state_digest(&document);
    let event = w::StreamEvent::Delivery(w::Delivery { watch, document: goal::family(document), digest });
    let duties = host.report(Report::Heard(jig_client::Event::Streamed {
        message: jig_client::Streamed::Record(stream_bytes(&event)),
    }));
    let duties = admit_watches(host, duties);
    deliver_playground(host, playground_read(&duties), row);
}

fn with_playground(row: Option<&f::PlaygroundAnswer>) -> (Host, u64, u64) {
    let (mut host, me, duties) = signed_host(true);
    let watch = forges_watch(&duties);
    refresh(&mut host, watch, FIRST_READ, row);
    finish_launchpad_wait(&mut host);
    (host, me, watch)
}

fn send(host: &mut Host, words: &[u8]) -> Duties {
    typed(host, words);
    host.frame();
    let duties = host.report(Report::Key(Key::Enter));
    stored(host, duties)
}

fn arm(host: &mut Host) -> skein_lib::Token {
    let duties = send(host, COMMAND);
    let writes = copy_start::forge_writes(&duties);
    let [(exchange, scope, request)] = writes.as_slice() else { panic!("one keyed write: {writes:?}") };
    assert_eq!(*scope, w::Scope::Own);
    assert_eq!(*request, f::Request::StartTour(f::StartTour { project: PROJECT, name: PAIR.into() }));
    assert_eq!(sent_ask(&duties), []);
    *exchange
}

fn answer_arm(host: &mut Host, exchange: skein_lib::Token, outcome: f::Outcome) {
    let duties = copy_start::answer(host, exchange, outcome);
    let duties = admit(host, duties);
    no_write(&duties);
}

fn no_write(duties: &Duties) {
    assert_eq!(copy_start::forge_writes(duties), []);
    assert_eq!(sent_ask(duties), []);
}

#[test]
fn a_tour_arm_drafts_until_the_person_sends_it() {
    let (mut host, _, _) = with_playground(Some(&toured(false, None)));
    let exchange = arm(&mut host);
    assert_eq!(host.words(), b"");
    no_write(&host.report(Report::Key(Key::Enter)));
    answer_arm(&mut host, exchange, f::Outcome::TourStarted);
    assert_eq!(host.root.pages().address(), &HOME);
    assert_eq!(host.words(), TOUR_REQUEST);
    assert!(text(&mut host).contains(std::str::from_utf8(TOUR_REQUEST).unwrap()));

    let duties = host.report(Report::Key(Key::Enter));
    let duties = stored(&mut host, duties);
    let (_, chat) = copy_start::one_start(&duties);
    assert_eq!(chat.words.as_ref(), TOUR_REQUEST);
}

#[test]
fn tour_commands_with_no_valid_tour_never_start_work() {
    use temper_client_tui::Notice;
    let offered = toured(false, None);
    let used = toured(true, None);
    for (row, command, notice) in [
        (Some(&offered), b"/tour ".as_slice(), Notice::TourMissing),
        (Some(&offered), b"/tour unknown".as_slice(), Notice::TourUnknown),
        (Some(&used), COMMAND, Notice::TourStarted),
        (None, COMMAND, Notice::TourUnavailable),
    ] {
        let (mut host, _, _) = with_playground(row);
        no_write(&send(&mut host, command));
        assert_eq!(host.state().notice(), Some(&notice));
        assert_eq!(host.root.pages().address(), &HOME);
        assert_eq!(host.words(), b"");
    }
}

#[test]
fn a_tour_command_in_the_ask_place_never_starts_work() {
    let (mut host, _, _) = with_playground(Some(&toured(false, None)));
    send(&mut host, b"/ask");
    no_write(&send(&mut host, COMMAND));
    assert_eq!(host.state().notice(), Some(&temper_client_tui::Notice::TourUnavailable));
    assert_eq!(host.state().place(), Some(Own::Ask));
}

#[test]
fn a_refused_tour_does_not_fill_the_box() {
    let (mut host, _, _) = with_playground(Some(&toured(false, None)));
    let exchange = arm(&mut host);
    answer_arm(&mut host, exchange, f::Outcome::TourRefused);
    assert_eq!(host.state().notice(), Some(&temper_client_tui::Notice::TourRefused));
    assert_eq!(host.words(), b"");
    assert_eq!(host.root.pages().address(), &HOME);
}

#[test]
fn a_late_arm_answer_keeps_newer_box_words() {
    const NEWER: &[u8] = b"A different draft";
    let offered = toured(false, None);
    for words in [NEWER, b""] {
        let (mut host, _, _) = with_playground(Some(&offered));
        let exchange = arm(&mut host);
        typed(&mut host, NEWER);
        typed(&mut host, words);
        answer_arm(&mut host, exchange, f::Outcome::TourStarted);
        assert_eq!(host.words(), words);
        assert_eq!(host.root.pages().address(), &HOME);
    }
}

#[test]
fn a_late_arm_answer_cannot_fill_a_returning_box() {
    let (mut host, _, _) = with_playground(Some(&toured(false, None)));
    let exchange = arm(&mut host);
    host.went(Address::Chat { task: NEWEST });
    host.went(HOME);
    answer_arm(&mut host, exchange, f::Outcome::TourStarted);
    assert_eq!(host.words(), b"");
    assert_eq!(host.root.pages().address(), &HOME);
}

#[test]
fn reset_retires_a_tour_draft_even_while_visiting_a_chat() {
    let (mut host, me, forges) = with_playground(Some(&toured(false, None)));
    let exchange = arm(&mut host);
    answer_arm(&mut host, exchange, f::Outcome::TourStarted);
    host.went(Address::Chat { task: NEWEST });
    refresh(&mut host, forges, NEXT_READ, None);
    assert_eq!(host.tour_draft, None);
    let duties = delivery(&mut host, me, &w::DeliveryValue::Me(launchpad_me(false)));
    admit(&mut host, duties);
    assert_eq!(host.root.pages().address(), &Address::Inbox { filter: root::address::Filter::ALL });
    assert_eq!(host.words(), b"");
}

#[test]
fn an_arm_answer_after_reset_does_not_refill_the_box() {
    let (mut host, _, forges) = with_playground(Some(&toured(false, None)));
    let exchange = arm(&mut host);
    refresh(&mut host, forges, NEXT_READ, None);
    assert!(!host.pending_tour);
    answer_arm(&mut host, exchange, f::Outcome::TourStarted);
    assert_eq!(host.words(), b"");
    assert_eq!(host.root.pages().address(), &HOME);
}

#[test]
fn a_remote_tour_update_draws_a_step_without_filling_the_box() {
    let (mut host, _, forges) = with_playground(Some(&toured(false, None)));
    let reached = f::TourReached { step: 1, revision: NEXT_READ, focus: None, since: None };
    refresh(&mut host, forges, NEXT_READ, Some(&toured(true, Some(reached))));
    let frame = text(&mut host);
    assert!(frame.contains(REQUEST_STEP), "{frame}");
    assert_eq!(host.words(), b"");
}
