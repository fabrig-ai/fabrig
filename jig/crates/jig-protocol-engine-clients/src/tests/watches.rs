use super::fixtures;
use crate::{Event, FromApplication, Request, ToApplication, translate::watches};
use jig_client_protocol_wire as w;
use jig_client_protocol_wire::Record as _;
use jig_domain_core_vocabulary as core;
use skein_lib::{Reader, Token};
const ENDED_WATCH: u64 = 17;
const SIBLING_WATCH: u64 = 18;
fn stream_world() -> (fixtures::Exchange, [u8; 16]) {
    let mut world = fixtures::Exchange::new();
    let stream = world.open_stream();
    (world, stream)
}
fn gone_watch(subject: w::Owned) -> (fixtures::Exchange, Token) {
    let mut env = fixtures::env();
    env.limits.streams = 1;
    let mut world = fixtures::Exchange::with_env(env);
    let stream = world.open_stream();
    world.open_record(stream, 17, subject);
    let watcher = *world.stream().watches.first().expect("watch").0;
    world.component.down(&world.env, Event::Admitted { watcher }, &mut world.out);
    let owner = *world.component.streams.first().expect("stream").0;
    world.disconnect_stream(owner);
    while world.component.up(&world.env, &mut world.out) {}
    world.out.clear();
    (world, watcher)
}
#[test]
fn a_gone_stream_releases_its_slot_without_a_core_ending() {
    let (mut world, _) = gone_watch(fixtures::owned_subject(&fixtures::task_subject()));
    assert!(world.component.streams.is_empty(), "a lost connection cannot retain stream capacity");
    world.open_stream();
    assert_eq!(world.component.streams.len(), 1);
}
#[test]
fn openings_on_unavailable_streams_conflict_without_a_watch() {
    enum Stream {
        Unissued,
        Disconnected { drain: bool },
        OtherSignIn,
    }
    const OTHER_SIGN_IN: u64 = 42;
    const OPENING_WATCH: u64 = 1;
    for (state, label) in [
        (Stream::Unissued, "never issued"),
        (Stream::Disconnected { drain: true }, "ended"),
        (Stream::Disconnected { drain: false }, "closing"),
        (Stream::OtherSignIn, "another sign-in's"),
    ] {
        let mut world = fixtures::Exchange::new();
        let name = match state {
            Stream::Unissued => fixtures::UNISSUED_STREAM,
            Stream::Disconnected { drain } => {
                let name = world.open_stream();
                let owner = *world.component.streams.first().expect("stream").0;
                world.disconnect_stream(owner);
                if drain {
                    while world.component.up(&world.env, &mut world.out) {}
                }
                name
            }
            Stream::OtherSignIn => {
                world.token = fixtures::sign_in_token(OTHER_SIGN_IN);
                world.stream_open();
                world.authenticate_sign_in_until(OTHER_SIGN_IN, fixtures::SIGN_IN_EXPIRES);
                world.token = fixtures::sign_in_token(fixtures::NUMBER);
                world.stream().name
            }
        };
        let owner = world.open_record(name, OPENING_WATCH, fixtures::owned_subject(&fixtures::task_subject()));
        let reply = &world.component.connections.get(&owner).expect("opening exchange").response;
        let Some(crate::Reply::Conflict) = reply else { panic!("{label}: expected a no-record conflict") };
        assert!(world.out.is_empty(), "{label}: no owner work");
        for (_, stream) in &world.component.streams {
            assert!(stream.watches.is_empty(), "{label}: no watch held");
        }
        assert!(world.component.pending.exchanges.is_empty(), "{label}: no pending opening");
    }
}
fn disconnect_pending_task() -> (fixtures::Exchange, Token, Token) {
    const OPENING_WATCH: u64 = 1;
    let (mut world, stream) = stream_world();
    let (exchange, watcher) = request_task(&mut world, stream, OPENING_WATCH);
    let stream_owner = *world.component.streams.first().expect("stream").0;
    world.disconnect_stream(stream_owner);
    (world, exchange, watcher)
}
fn assert_opening_conflicted(world: &mut fixtures::Exchange, exchange: Token, watcher: Token) {
    while world.component.up(&world.env, &mut world.out) {}
    assert_eq!(world.take_unwatch(), watcher);
    let Some(Request::Transport(crate::ToTransport::Reply { exchange: answered, reply: crate::Reply::Conflict })) =
        world.out.pop()
    else {
        panic!("expected a no-record opening conflict");
    };
    assert_eq!(answered, exchange);
    assert!(world.out.is_empty());
    assert!(world.component.streams.is_empty(), "the closed stream holds no watch");
    assert!(world.component.pending.exchanges.is_empty(), "no pending opening");
}
#[test]
fn a_pending_opening_conflicts_when_its_stream_disconnects() {
    let (mut world, exchange, watcher) = disconnect_pending_task();
    assert_opening_conflicted(&mut world, exchange, watcher);

    world.component.down(&world.env, Event::Admitted { watcher }, &mut world.out);
    assert!(!world.component.up(&world.env, &mut world.out));
    assert!(world.out.is_empty(), "late admission sends nothing more");
}
#[test]
fn a_core_refusal_cannot_answer_on_a_closing_stream() {
    let (mut world, exchange, watcher) = disconnect_pending_task();
    let event = Event::WatchRefused { watcher, why: core::WatchRefusal::Unknown };
    world.component.down(&world.env, event, &mut world.out);
    let reply = &world.component.connections.get(&exchange).expect("opening exchange").response;
    assert!(reply.is_none(), "core refusal must not answer an opening on a closing stream");
    assert_opening_conflicted(&mut world, exchange, watcher);
}
#[test]
fn a_late_core_document_after_stream_loss_is_acknowledged() {
    let (mut world, watcher) = gone_watch(fixtures::owned_subject(&fixtures::task_subject()));
    world.component.down(
        &world.env,
        Event::Delivery {
            watcher,
            document: Box::new(core::documents::Document::Frame(fixtures::frame_two_projects())),
        },
        &mut world.out,
    );
    let Some(Request::Party(event)) = world.out.pop() else { panic!("late delivery acknowledgement") };
    let jig_domain_core_vocabulary::engine::party::In::Delivered { watcher: got } = *event else {
        panic!("document acknowledgement")
    };
    assert_eq!(got, watcher);
    assert!(world.out.is_empty());
}
#[test]
fn a_late_application_document_after_stream_loss_is_acknowledged() {
    let (mut world, watcher) = gone_watch(fixtures::family_subject());
    world.component.down(
        &world.env,
        Event::Application(FromApplication::Delivery { watcher, family: 9, record: Box::new([77]) }),
        &mut world.out,
    );
    let Some(Request::Party(event)) = world.out.pop() else { panic!("late delivery acknowledgement") };
    let jig_domain_core_vocabulary::engine::party::In::Delivered { watcher: got } = *event else {
        panic!("document acknowledgement")
    };
    assert_eq!(got, watcher);
    assert!(world.out.is_empty());
}
#[test]
fn a_late_run_text_after_stream_loss_is_acknowledged() {
    let subject = w::Subject::Run(w::SubjectRun { task: 7, turn: None, offset: 0 });
    let (mut world, watcher) = gone_watch(fixtures::owned_subject(&subject));
    world.component.down(&world.env, run_text(watcher), &mut world.out);
    let Some(Request::Party(event)) = world.out.pop() else { panic!("late text acknowledgement") };
    let jig_domain_core_vocabulary::engine::party::In::StreamDelivered { watcher: got } = *event else {
        panic!("text acknowledgement")
    };
    assert_eq!(got, watcher);
    assert!(world.out.is_empty());
}
#[test]
fn a_delivery_for_a_name_the_component_never_issued_is_ignored() {
    let mut world = fixtures::Exchange::new();
    let watcher = Token::new(u64::MAX);
    for event in [
        Event::Delivery {
            watcher,
            document: Box::new(core::documents::Document::Frame(fixtures::frame_two_projects())),
        },
        Event::Application(FromApplication::Delivery { watcher, family: 9, record: Box::new([77]) }),
        run_text(watcher),
    ] {
        world.component.down(&world.env, event, &mut world.out);
        assert!(world.out.is_empty(), "a foreign name settles no watch");
    }
}
fn request_task(world: &mut fixtures::Exchange, stream: [u8; 16], name: u64) -> (Token, Token) {
    let owner = world.open_record(stream, name, fixtures::owned_subject(&fixtures::task_subject()));
    (owner, world.take_watch())
}
#[test]
fn a_zero_default_window_refuses_to_start() {
    let mut settings = fixtures::settings();
    settings.rows = 0;
    let mut out = skein_lib::Queue::with_capacity(4);
    assert_eq!(crate::Component::new(settings, &fixtures::env(), &mut out).err(), Some(crate::Unusable::Limits));
    assert!(out.is_empty());
}
#[test]
fn every_watch_subject_preserves_its_identity_and_window() {
    for (label, source, subject, rows) in fixtures::subject_cases() {
        let Some(jig_domain_core_vocabulary::engine::party::In::Watch { watcher, sign_in, subject: actual, window }) =
            watches::watch(Token::new(11), 41, source, 32)
        else {
            panic!("{label}: watch");
        };
        assert_eq!(
            (watcher, sign_in, actual, window.rows, window.after),
            (Token::new(11), 41, subject, rows, None),
            "{label}"
        );
    }
}
#[test]
fn an_application_watch_keeps_its_owner_and_rejects_foreign_deliveries() {
    let (mut world, stream) = stream_world();
    let owner = world.open_record(stream, 17, fixtures::family_subject());
    let Some(Request::Application(ToApplication::Watch { watcher, sign_in, family, version, record, .. })) =
        world.out.pop()
    else {
        panic!("family watch");
    };
    assert_eq!((sign_in, family, version, record), (41, 9, 2, Box::from([77])));
    world.component.down(&world.env, Event::Admitted { watcher }, &mut world.out);
    assert_eq!(
        w::OpenAnswer::decode(&fixtures::wire(), &mut Reader::new(world.response(owner).1)),
        Ok(w::OpenAnswer::Admitted)
    );
    world.component.down(
        &world.env,
        Event::Application(FromApplication::Delivery { watcher, family: 8, record: Box::new([77]) }),
        &mut world.out,
    );
    assert!(world.stream().watches.get(&watcher).expect("watch").delivery.is_none());
    world.component.down(
        &world.env,
        Event::Application(FromApplication::Delivery { watcher, family: 9, record: Box::new([88]) }),
        &mut world.out,
    );
    let packet =
        &world.stream().watches.get(&watcher).expect("watch").delivery.as_ref().expect("family delivery").event;
    let w::StreamEvent::Delivery(value) =
        w::StreamEvent::decode(&fixtures::wire(), &mut Reader::new(packet)).expect("event")
    else {
        panic!("delivery");
    };
    assert_eq!((value.watch, value.document.version, value.document.record.as_ref()), (17, 2, &[88][..]));
}
#[test]
fn a_family_watch_refuses_a_continuation_at_another_layout() {
    let (mut world, stream) = stream_world();
    let subject = fixtures::family_owned(Box::new([77]), Some(fixtures::foreign_window_cursor()));
    let owner = world.open_record(stream, 17, subject);
    assert!(world.out.is_empty(), "no application watch");
    let (status, body) = world.response(owner);
    assert_eq!(status, 200);
    let unknown = w::OpenAnswer::Refused(w::OpenAnswerRefused { why: w::WatchRefusal::Unknown });
    assert_eq!(w::OpenAnswer::decode(&fixtures::wire(), &mut Reader::new(body)), Ok(unknown));
    assert!(world.stream().watches.is_empty());
}

#[test]
fn a_watch_admission_or_refusal_cannot_answer_another_exchange() {
    let (mut world, stream) = stream_world();
    let (first, watcher) = request_task(&mut world, stream, 17);
    world.component.down(&world.env, Event::Admitted { watcher: Token::new(999) }, &mut world.out);
    assert!(world.stream().watches.get(&watcher).expect("watch").opening.is_some());
    world.component.down(&world.env, Event::WatchRefused { watcher, why: core::WatchRefusal::Busy }, &mut world.out);
    let expected = w::OpenAnswer::Refused(w::OpenAnswerRefused { why: w::WatchRefusal::Busy });
    assert_eq!(w::OpenAnswer::decode(&fixtures::wire(), &mut Reader::new(world.response(first).1)), Ok(expected));
    let (second, other) = request_task(&mut world, stream, 18);
    world.component.down(&world.env, Event::Admitted { watcher }, &mut world.out);
    assert!(world.stream().watches.get(&other).expect("other watch").opening.is_some());
    assert!(
        world
            .component
            .pending
            .exchanges
            .get(&world.component.connections.get(&second).expect("second").name)
            .is_some()
    );
}
#[test]
fn waiting_for_room_keeps_one_delivery_per_watch() {
    let (mut world, stream) = stream_world();
    let (_, watcher) = request_task(&mut world, stream, 17);
    world.component.down(&world.env, Event::Admitted { watcher }, &mut world.out);
    let document = core::documents::Document::Frame(fixtures::frame_two_projects());
    for _ in 0_u8..3 {
        world.component.down(
            &world.env,
            Event::Delivery { watcher, document: Box::new(document.clone()) },
            &mut world.out,
        );
    }
    assert!(world.stream().waiting);
    assert!(world.stream().watches.get(&watcher).expect("watch").delivery.is_some());
    assert_eq!(world.stream().message.iter().count(), 1);
    assert!(world.out.is_empty());
}

#[test]
fn each_watch_ending_preserves_its_reason() {
    use jig_domain_views::End;
    for (label, source, expected) in [
        ("Closed", End::Unwatched, w::WatchEnd::Closed),
        ("SubjectEnded", End::Gone, w::WatchEnd::SubjectEnded),
        ("NotAllowed", End::NotAllowed, w::WatchEnd::NotAllowed),
        ("SignedOut", End::SignedOut, w::WatchEnd::SignedOut),
        ("Stopping", End::Stopping, w::WatchEnd::Stopping),
    ] {
        assert_eq!(watches::ended(source), expected, "{label}");
    }
}
#[test]
fn each_watch_refusal_preserves_its_reason() {
    use core::WatchRefusal;
    for (label, source, expected) in [
        ("Unknown", WatchRefusal::Unknown, w::WatchRefusal::Unknown),
        ("NotAllowed", WatchRefusal::NotAllowed, w::WatchRefusal::NotAllowed),
        ("Busy", WatchRefusal::Busy, w::WatchRefusal::Busy),
        ("SignedOut", WatchRefusal::SignedOut, w::WatchRefusal::SignedOut),
    ] {
        assert_eq!(watches::refused(source), expected, "{label}");
    }
}
#[test]
fn unwatch_answers_only_after_its_released_ending() {
    let (mut world, stream) = stream_world();
    let (_, watcher) = request_task(&mut world, stream, 17);
    world.component.down(&world.env, Event::Admitted { watcher }, &mut world.out);
    let owner = world.unwatch(stream, 17);
    let Some(Request::Party(event)) = world.out.pop() else {
        panic!("unwatch");
    };
    let jig_domain_core_vocabulary::engine::party::In::Unwatch { watcher: actual } = *event else {
        panic!("unwatch");
    };
    assert_eq!(actual, watcher);
    let exchange = world.component.connections.get(&owner).expect("connection").name;
    world.component.down(&world.env, Event::Admitted { watcher }, &mut world.out);
    assert!(world.component.pending.exchanges.get(&exchange).is_some());
    world.component.down(
        &world.env,
        Event::WatchEnded { watcher, why: jig_domain_views::End::Unwatched },
        &mut world.out,
    );
    assert_eq!(
        w::CloseAnswer::decode(&fixtures::wire(), &mut Reader::new(world.response(owner).1)),
        Ok(w::CloseAnswer::Closed)
    );
}
fn ended_watch() -> (fixtures::Exchange, [u8; 16], Token) {
    let (mut world, stream) = stream_world();
    let (_, watcher) = request_task(&mut world, stream, ENDED_WATCH);
    world.component.down(&world.env, Event::Admitted { watcher }, &mut world.out);
    world.component.down(&world.env, Event::WatchEnded { watcher, why: jig_domain_views::End::Gone }, &mut world.out);
    let owner = *world.component.streams.first().expect("stream").0;
    (world, stream, owner)
}
fn closed_replies(world: &mut fixtures::Exchange, owner: Token) -> usize {
    let mut replies = 0_usize;
    loop {
        while let Some(request) = world.out.pop() {
            if let Request::Transport(crate::ToTransport::Reply { exchange, reply }) = request
                && exchange == owner
            {
                let crate::Reply::Record(record) = reply else { panic!("close record") };
                assert_eq!(
                    w::CloseAnswer::decode(&fixtures::wire(), &mut Reader::new(&record)),
                    Ok(w::CloseAnswer::Closed)
                );
                replies = replies.saturating_add(1);
            }
        }
        if !world.component.up(&world.env, &mut world.out) {
            return replies;
        }
    }
}
#[test]
fn an_ended_watch_closes_once_when_its_stream_goes() {
    let (mut world, stream, stream_owner) = ended_watch();
    let owner = world.unwatch(stream, ENDED_WATCH);
    world.component.down(
        &world.env,
        Event::Transport(crate::FromTransport::StreamGone { stream: stream_owner }),
        &mut world.out,
    );
    assert_eq!(closed_replies(&mut world, owner), 1);
    assert_eq!(closed_replies(&mut world, owner), 0);
}
#[test]
fn an_ended_watch_closes_once_when_its_ending_leaves() {
    let (mut world, stream, stream_owner) = ended_watch();
    let owner = world.unwatch(stream, ENDED_WATCH);
    world.component.down(
        &world.env,
        Event::Transport(crate::FromTransport::StreamTaken { stream: stream_owner }),
        &mut world.out,
    );
    let replies = closed_replies(&mut world, owner);
    world.component.down(
        &world.env,
        Event::Transport(crate::FromTransport::StreamTaken { stream: stream_owner }),
        &mut world.out,
    );
    assert_eq!(replies + closed_replies(&mut world, owner), 1);
    assert_eq!(closed_replies(&mut world, owner), 0);
}
#[test]
fn a_run_watch_keeps_the_complete_provisional_position() {
    let rows = [
        ("Absent", None, None),
        (
            "Full",
            Some(w::ProvisionalTurnName { attempt: u64::MAX, number: u32::MAX, retry: u32::MAX }),
            Some(jig_domain_views::TurnName { attempt: u64::MAX, turn: u32::MAX, retry: u32::MAX }),
        ),
    ];
    for (label, turn, expected) in rows {
        let source = w::Subject::Run(w::SubjectRun { task: u64::MAX, turn, offset: u32::MAX });
        let Some(jig_domain_core_vocabulary::engine::party::In::WatchRun { watcher, sign_in, task, turn, offset }) =
            watches::watch(Token::new(11), 41, source, 32)
        else {
            panic!("{label}: run");
        };
        assert_eq!(
            (watcher, sign_in, task, turn, offset),
            (Token::new(11), 41, u64::MAX, expected, u32::MAX),
            "{label}"
        );
    }
}

#[test]
fn an_absent_stream_digest_is_answered_signed_out() {
    let mut world = fixtures::Exchange::new();
    let owner = world.stream_open();
    let Some(Request::Secrets(crate::SecretsRequest::Get { owner: wanted })) = world.out.pop() else {
        panic!("digest get");
    };
    world.component.down(
        &world.env,
        Event::Secrets(crate::SecretsAnswer::Got { owner: wanted, value: None }),
        &mut world.out,
    );
    assert_eq!(world.response(owner), (401, &[][..]));
    assert!(world.component.streams.is_empty());
}

#[test]
fn an_accounts_document_is_watched_but_never_read() {
    use jig_domain_core_vocabulary::{documents as d, reads};
    use skein_lib::List;
    let document = d::Document::Accounts(Box::new(d::Accounts {
        lendable: false,
        lending: None,
        lent_end: None,
        readiness: List::with_capacity(0),
        readiness_cut: false,
        program_hosts: List::with_capacity(0),
        accounts: List::with_capacity(0),
        signing: List::with_capacity(0),
        last_end: None,
        usable: false,
        settled: true,
        cut: false,
    }));
    let limits = fixtures::wire();
    assert_eq!(
        watches::delivery(&document, 1, &[], &List::with_capacity(0), &limits),
        Ok(w::DeliveryValue::Accounts(w::Accounts {
            lendable: false,
            usable: false,
            settled: true,
            cut: false,
            readiness_cut: false,
            readiness: Box::new([]),
            accounts: Box::from([]),
            signing: Box::from([]),
            lending: None,
            lent_end: None,
            last_end: None,
            program_hosts: Box::new([]),
        }))
    );
    assert_eq!(
        crate::translate::objects::document(
            &reads::Answer::Document(Box::new(document)),
            &[],
            &crate::Private::none(),
            &limits
        ),
        Err(w::Problem { path: w::paths::READ_VALUE_TAG, reason: skein_codec::Reason::Tag })
    );
}

#[test]
fn a_summary_delivery_passes_the_cores_mark_to_wire() {
    use jig_domain_core_vocabulary::documents as d;
    use skein_lib::List;
    const NAME: &[u8] = b"guide";
    const COUNT: u32 = 3;
    const MARK: u8 = 5;
    let summary = d::Document::Summary(d::ProjectSummary {
        names: List::from_boxed(Box::new([d::SummaryName { name: NAME.into(), count: COUNT, mark: MARK }])),
        queued: 0,
        idle: 0,
        waiting: 2,
        closing: 3,
        paused: 4,
        stuck: 5,
    });
    let wire = watches::delivery(&summary, 0, &[], &List::with_capacity(0), &fixtures::wire()).unwrap();
    let w::DeliveryValue::Summary(wire) = wire else { panic!("summary delivery") };
    assert_eq!((wire.waiting, wire.closing, wire.paused, wire.stuck), (2, 3, 4, 5));
    assert_eq!(wire.names.as_slice(), [w::SummaryName { name: NAME.into(), count: COUNT, mark: MARK }]);
}

// jig/docs/design/protocol/client/README.md, 5 and 10.
#[test]
fn a_web_pages_first_deliveries_fit_together() {
    const WATCHES: u32 = 26;
    const DOCUMENT_BYTES: usize = 16_384;
    let mut env = fixtures::env();
    env.limits.watches_per_stream = WATCHES;
    env.limits.exchanges = WATCHES + 1; // The stream owns a connection too.
    env.limits.wire = w::CEILINGS;
    env.limits.queued_bytes =
        crate::limits::stream_queue_bytes(WATCHES, &env.limits.wire).expect("first-delivery queue");
    let mut world = fixtures::Exchange::with_env(env);
    let stream = world.open_stream();
    for name in 1..=WATCHES {
        world.open_record(stream, u64::from(name), fixtures::family_subject());
        let Some(Request::Application(ToApplication::Watch { watcher, .. })) = world.out.pop() else {
            panic!("application watch");
        };
        world.component.down(&world.env, Event::Admitted { watcher }, &mut world.out);
        world.component.down(
            &world.env,
            Event::Application(FromApplication::Delivery {
                watcher,
                family: 9,
                record: fixtures::message_bytes(DOCUMENT_BYTES),
            }),
            &mut world.out,
        );
        assert!(!world.stream().closing(), "first delivery of watch {name}");
    }
    assert_eq!(world.stream().watches.len(), WATCHES);
    assert!(world.stream().waiting, "the hello is still in flight");
    for (_, watch) in &world.stream().watches {
        assert!(watch.delivery.is_some());
    }
}

fn application_watch(world: &mut fixtures::Exchange, stream: [u8; 16], name: u64) -> Token {
    world.open_record(stream, name, fixtures::family_subject());
    let Some(Request::Application(ToApplication::Watch { watcher, .. })) = world.out.pop() else {
        panic!("application watch");
    };
    world.component.down(&world.env, Event::Admitted { watcher }, &mut world.out);
    watcher
}
fn family_delivery(watcher: Token, bytes: usize) -> Event {
    Event::Application(FromApplication::Delivery { watcher, family: 9, record: fixtures::message_bytes(bytes) })
}
#[test]
fn an_equal_application_document_is_taken_without_another_record() {
    let (mut world, stream) = stream_world();
    let owner = *world.component.streams.first().expect("stream").0;
    let watcher = application_watch(&mut world, stream, 1);
    let taken = crate::FromTransport::StreamTaken { stream: owner };
    world.component.down(&world.env, Event::Transport(taken), &mut world.out);
    while world.component.up(&world.env, &mut world.out) {}
    world.out.clear();

    world.component.down(&world.env, family_delivery(watcher, 128), &mut world.out);
    while world.component.up(&world.env, &mut world.out) {}
    let Some(Request::Transport(crate::ToTransport::Streamed { message: crate::Streamed::Record(record), .. })) =
        world.out.pop()
    else {
        panic!("application document streamed");
    };
    let w::StreamEvent::Delivery(delivery) =
        w::StreamEvent::decode(&fixtures::wire(), &mut Reader::new(&record)).expect("stream record")
    else {
        panic!("whole application document");
    };
    let layout = crate::served::layout(&fixtures::settings(), Some(9), 2).copied().expect("application layout");
    let subject = fixtures::family_subject().encode(&fixtures::wire()).expect("encoded application subject");
    let mut hash = skein_lib::sha256::Sha256::new();
    hash.update(&layout);
    hash.update(&subject);
    hash.update(&delivery.document.record);
    assert_eq!(delivery.digest, hash.finish());
    world.component.down(
        &world.env,
        Event::Transport(crate::FromTransport::StreamTaken { stream: owner }),
        &mut world.out,
    );
    assert_delivery_taken(&mut world, watcher);

    world.component.down(&world.env, family_delivery(watcher, 128), &mut world.out);
    assert_delivery_taken(&mut world, watcher);
    while world.component.up(&world.env, &mut world.out) {}
    assert!(world.out.is_empty(), "equal application delivery produced no stream record");
}

fn assert_delivery_taken(world: &mut fixtures::Exchange, watcher: Token) {
    let Some(Request::Party(event)) = world.out.pop() else { panic!("delivery settled") };
    let core::engine::party::In::Delivered { watcher: got } = *event else { panic!("delivery acknowledgement") };
    assert_eq!(got, watcher);
}

#[test]
fn a_stream_queue_includes_the_in_flight_record_at_its_exact_bound() {
    for short in [false, true] {
        let (mut world, stream) = stream_world();
        let watcher = application_watch(&mut world, stream, 1);
        let document =
            w::Owned { owner: w::Owner::Family(w::Family { number: 9 }), version: 2, record: Box::new([77; 128]) };
        let packet = w::StreamEvent::Delivery(w::Delivery { watch: 1, document, digest: [0; 32] });
        let exact =
            world.stream().bytes + packet.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture");
        world.env.limits.queued_bytes = exact - u32::from(short);
        world.component.down(&world.env, family_delivery(watcher, 128), &mut world.out);
        assert_eq!(world.stream().closing(), short);
        if short {
            let Some(Request::StreamFailed { sign_in, why }) = world.out.pop() else { panic!("queue diagnostic") };
            assert_eq!(sign_in, fixtures::NUMBER);
            assert_eq!(why, crate::StreamFailure::QueueBound { queued_bytes: exact - 1 });
        }
        assert!(world.out.is_empty());
    }
}
fn assert_watch_failure(world: &mut fixtures::Exchange, watcher: Token, path: w::Path) {
    let Some(Request::WatchFailed { sign_in, why }) = world.out.pop() else { panic!("watch diagnostic") };
    assert_eq!(sign_in, fixtures::NUMBER);
    assert_eq!(why, path.problem(skein_codec::Reason::Bound));
    let Some(Request::Party(event)) = world.out.pop() else { panic!("failed watch is unwatched") };
    let core::engine::party::In::Unwatch { watcher: got } = *event else { panic!("unwatch before settlement") };
    assert_eq!(got, watcher);

    assert!(!world.stream().closing());
    let watch = world.stream().watches.get(&watcher).expect("ending watch");
    assert!(watch.delivery.is_none() && watch.text.is_none(), "only the ending was queued");
    let record = &watch.ended.as_ref().expect("ending queued in place of the failed record").event;
    assert_eq!(
        w::StreamEvent::decode(&world.env.limits.wire, &mut Reader::new(record)),
        Ok(w::StreamEvent::Ended(w::WatchEnded { watch: ENDED_WATCH, why: w::WatchEnd::SubjectEnded }))
    );
}

#[test]
fn an_untranslatable_document_names_its_path_and_closes_only_once() {
    let (mut world, stream) = stream_world();
    let first = application_watch(&mut world, stream, ENDED_WATCH);
    let sibling = application_watch(&mut world, stream, SIBLING_WATCH);
    let bound = usize::try_from(world.env.limits.wire.owned_record).expect("fixture bound");
    world.component.down(&world.env, family_delivery(first, bound + 1), &mut world.out);
    assert_watch_failure(&mut world, first, w::paths::OWNED_RECORD);
    assert_delivery_taken(&mut world, first);
    assert!(world.out.is_empty(), "one diagnostic and no stream failure");

    world.component.down(&world.env, family_delivery(first, bound + 1), &mut world.out);
    assert_delivery_taken(&mut world, first);
    assert!(world.out.is_empty(), "the ended watch's late delivery is only acknowledged");
    world.component.down(&world.env, family_delivery(sibling, bound), &mut world.out);
    assert!(world.stream().watches.get(&sibling).expect("sibling watch").delivery.is_some());
}

#[test]
fn a_jig_document_past_its_list_bound_ends_its_watch() {
    let (mut world, stream) = stream_world();
    let chip = fixtures::chip();
    let subject = w::Subject::Chips(w::SubjectChips { tasks: skein_lib::List::from_boxed(Box::new([chip.number])) });
    world.open_record(stream, ENDED_WATCH, fixtures::owned_subject(&subject));
    let watcher = world.take_watch();
    world.component.down(&world.env, Event::Admitted { watcher }, &mut world.out);
    world.env.limits.wire.chips_rows = 0;
    let document = core::documents::Document::Chips(skein_lib::List::from_boxed(Box::new([chip])));
    world.component.down(&world.env, Event::Delivery { watcher, document: Box::new(document) }, &mut world.out);
    assert_watch_failure(&mut world, watcher, w::paths::CHIPS_ROWS);
    assert_delivery_taken(&mut world, watcher);
    assert!(world.out.is_empty());
}

fn run_text(watcher: Token) -> Event {
    let writing = fixtures::writing();
    Event::RunText {
        watcher,
        turn: writing.turn,
        from: writing.from,
        to: writing.to,
        text: writing.text,
        cut: writing.cut,
        call: writing.call,
        writing: writing.writing,
    }
}

#[test]
fn run_text_past_its_wire_bound_ends_its_watch() {
    let (mut world, stream) = stream_world();
    let task = fixtures::chip().number;
    let subject = w::Subject::Run(w::SubjectRun { task, turn: None, offset: 0 });
    world.open_record(stream, ENDED_WATCH, fixtures::owned_subject(&subject));
    let watcher = world.take_watch();
    world.component.down(&world.env, Event::Admitted { watcher }, &mut world.out);
    let text_bytes = u32::try_from(fixtures::writing().text.len()).expect("fixture text length");
    world.env.limits.wire.run_text_text = text_bytes - 1;
    world.component.down(&world.env, run_text(watcher), &mut world.out);
    assert_watch_failure(&mut world, watcher, w::paths::RUN_TEXT_TEXT);
    let Some(Request::Party(event)) = world.out.pop() else { panic!("dropped text settled") };
    let core::engine::party::In::StreamDelivered { watcher: got } = *event else { panic!("text acknowledgement") };
    assert_eq!(got, watcher);
    assert!(world.out.is_empty());
}

#[test]
fn a_failed_watches_slot_is_reusable_when_its_ending_leaves() {
    const ONE_WATCH: u32 = 1;
    let mut env = fixtures::env();
    env.limits.watches_per_stream = ONE_WATCH;
    let mut world = fixtures::Exchange::with_env(env);
    let stream = world.open_stream();
    let stream_owner = *world.component.streams.first().expect("stream").0;
    let taken = crate::FromTransport::StreamTaken { stream: stream_owner };
    let watcher = application_watch(&mut world, stream, ENDED_WATCH);
    let bound = usize::try_from(world.env.limits.wire.owned_record).expect("fixture bound");
    world.component.down(&world.env, family_delivery(watcher, bound + 1), &mut world.out);
    world.out.clear();
    world.component.down(&world.env, Event::WatchEnded { watcher, why: core::views::End::Unwatched }, &mut world.out);

    let owner = world.open_record(stream, SIBLING_WATCH, fixtures::family_subject());
    assert_eq!(
        w::OpenAnswer::decode(&fixtures::wire(), &mut Reader::new(world.response(owner).1)),
        Ok(w::OpenAnswer::Refused(w::OpenAnswerRefused { why: w::WatchRefusal::Busy }))
    );
    world.component.down(&world.env, Event::Transport(taken), &mut world.out);
    while world.component.up(&world.env, &mut world.out) {}
    world.out.clear();
    world.component.down(
        &world.env,
        Event::Transport(crate::FromTransport::StreamTaken { stream: stream_owner }),
        &mut world.out,
    );

    let next = application_watch(&mut world, stream, SIBLING_WATCH);
    assert!(!world.stream().watches.contains_key(&watcher));
    assert!(world.stream().watches.contains_key(&next));
}

#[test]
fn an_untranslatable_me_document_also_names_its_sign_in() {
    let (mut world, stream) = stream_world();
    let (_, watcher) = request_task(&mut world, stream, 1);
    world.component.down(&world.env, Event::Admitted { watcher }, &mut world.out);
    world.env.limits.wire.owned_record = 1;
    world.component.down(
        &world.env,
        Event::Delivery {
            watcher,
            document: Box::new(core::documents::Document::Frame(fixtures::frame_two_projects())),
        },
        &mut world.out,
    );
    let Some(Request::StreamFailed { sign_in, why }) = world.out.pop() else { panic!("me diagnostic") };
    assert_eq!(sign_in, fixtures::NUMBER);
    assert_eq!(
        why,
        crate::StreamFailure::Translation(w::Problem {
            path: w::paths::OWNED_RECORD,
            reason: skein_codec::Reason::Bound
        })
    );
    assert!(world.stream().closing());
    assert!(world.out.is_empty());
}

fn opening_stream_me() -> (fixtures::Exchange, Token, Token) {
    let mut world = fixtures::Exchange::new();
    let owner = world.stream_open_version(Some(jig_client_protocol_wire::VERSION));
    world.authenticate();
    let watcher = world.take_watch();
    (world, owner, watcher)
}
#[test]
fn opened_keeps_hello_ranges_in_settings_order_and_names_jigs_layout_first() {
    const FIRST: u16 = 9;
    const SECOND: u16 = 2;
    const FIRST_LAYOUT: [u8; 32] = [1; 32];
    const SECOND_LAYOUT: [u8; 32] = [2; 32];
    let mut settings = fixtures::settings();
    settings.served = skein_lib::List::from_boxed(Box::new([
        crate::Served { family: Some(FIRST), version: 2, layout: FIRST_LAYOUT },
        crate::Served { family: None, version: w::VERSION, layout: w::LAYOUT },
        crate::Served { family: Some(SECOND), version: 1, layout: SECOND_LAYOUT },
    ]));
    let mut env = fixtures::env();
    env.limits.families = settings.served.len();
    let mut world = fixtures::Exchange::configured(env, settings);
    let stream = world.stream_open_version(Some(w::VERSION));
    world.authenticate();
    let watcher = world.take_watch();
    world.component.down(&world.env, Event::Admitted { watcher }, &mut world.out);
    world.component.down(
        &world.env,
        Event::Delivery {
            watcher,
            document: Box::new(core::documents::Document::Frame(fixtures::frame_two_projects())),
        },
        &mut world.out,
    );
    while world.component.up(&world.env, &mut world.out) {}
    let Some(Request::Transport(crate::ToTransport::Streamed {
        stream: owner,
        message: crate::Streamed::Record(record),
    })) = world.out.pop()
    else {
        panic!("Opened on the stream")
    };
    assert_eq!(owner, stream);
    let w::StreamEvent::Opened(opened) = w::StreamEvent::decode(&fixtures::wire(), &mut Reader::new(&record)).unwrap()
    else {
        panic!("Opened on the stream")
    };
    assert_eq!(
        opened.hello.served.as_slice(),
        &[
            w::Served { owner: w::Owner::Family(w::Family { number: FIRST }), first: 2, last: 2 },
            w::Served { owner: w::Owner::Jig, first: w::VERSION, last: w::VERSION },
            w::Served { owner: w::Owner::Family(w::Family { number: SECOND }), first: 1, last: 1 },
        ]
    );
    assert_eq!(
        opened.layouts.as_slice(),
        &[
            w::Layout { owner: w::Owner::Jig, layout: w::LAYOUT },
            w::Layout { owner: w::Owner::Family(w::Family { number: FIRST }), layout: FIRST_LAYOUT },
            w::Layout { owner: w::Owner::Family(w::Family { number: SECOND }), layout: SECOND_LAYOUT },
        ]
    );
}

#[test]
fn two_streams_for_one_party_deliver_their_own_sign_ins_saved_expiries() {
    use skein_lib::Wall;
    let mut world = fixtures::Exchange::new();
    let open = |world: &mut fixtures::Exchange, sign_in: u64, expires: Wall| {
        world.token = fixtures::sign_in_token(sign_in);
        let owner = world.stream_open_version(Some(w::VERSION));
        world.authenticate_sign_in_until(sign_in, expires);
        let Some(Request::Party(event)) = world.out.pop() else { panic!("me watch") };
        let jig_domain_core_vocabulary::engine::party::In::Watch {
            watcher,
            sign_in: checked,
            subject: core::documents::Watched::Frame,
            ..
        } = *event
        else {
            panic!("me watch")
        };
        assert_eq!(checked, sign_in);
        world.component.down(&world.env, Event::Admitted { watcher }, &mut world.out);
        (owner, watcher, expires)
    };
    let a = open(&mut world, fixtures::NUMBER, Wall::from_nanos(1_800_000_000_000_000_000));
    let b = open(&mut world, 7, Wall::from_nanos(1_900_000_000_000_000_000));
    for first in [true, false] {
        for (owner, watcher, expires) in [a, b] {
            let mut frame = fixtures::frame_two_projects();
            frame.words_bytes = frame.words_bytes.saturating_add(u32::from(!first));
            let party = frame.party;
            world.component.down(
                &world.env,
                Event::Delivery { watcher, document: Box::new(core::documents::Document::Frame(frame)) },
                &mut world.out,
            );
            while world.component.up(&world.env, &mut world.out) {}
            let Some(Request::Transport(crate::ToTransport::Streamed {
                stream,
                message: crate::Streamed::Record(record),
            })) = world.out.pop()
            else {
                panic!("me streamed")
            };
            assert_eq!(stream, owner);
            let event = w::StreamEvent::decode(&fixtures::wire(), &mut Reader::new(&record)).expect("stream event");
            let value = if first {
                let w::StreamEvent::Opened(opened) = event else { panic!("opened with me") };
                opened.me
            } else {
                let w::StreamEvent::Delivery(delivered) = event else { panic!("me delivered") };
                assert_eq!(delivered.watch, 0);
                delivered.document
            };
            let w::DeliveryValue::Me(me) =
                w::DeliveryValue::decode(&fixtures::wire(), &mut Reader::new(&value.record)).expect("delivery value")
            else {
                panic!("me")
            };
            assert_eq!(me.party.number, party);
            assert_eq!(me.sign_in_expires, expires.as_nanos());
            world.component.down(
                &world.env,
                Event::Transport(crate::FromTransport::StreamTaken { stream: owner }),
                &mut world.out,
            );
            world.out.clear();
        }
    }
}

#[test]
fn a_streams_zero_name_cannot_be_opened_or_closed_by_its_client() {
    let (mut world, owner, watcher) = opening_stream_me();
    let stream = world.stream().name;
    world.component.down(&world.env, Event::Admitted { watcher }, &mut world.out);
    let exchange = world.open_record(stream, 0, fixtures::owned_subject(&w::Subject::Me));
    let w::OpenAnswer::Refused(why) =
        w::OpenAnswer::decode(&fixtures::wire(), &mut Reader::new(world.response(exchange).1)).expect("refusal")
    else {
        panic!("held name refused");
    };
    assert_eq!((&why.why), &w::WatchRefusal::Busy);
    assert!(world.out.is_empty(), "held name emits no core opening");
    let exchange = world.unwatch(stream, 0);
    assert_eq!(
        w::CloseAnswer::decode(&fixtures::wire(), &mut Reader::new(world.response(exchange).1)),
        Ok(w::CloseAnswer::Closed)
    );
    assert!(world.out.is_empty(), "the client's closing emits no core Unwatch");
    world.component.down(
        &world.env,
        Event::Delivery {
            watcher,
            document: Box::new(core::documents::Document::Frame(fixtures::frame_two_projects())),
        },
        &mut world.out,
    );
    while world.component.up(&world.env, &mut world.out) {}
    let mut opened = false;
    for request in &world.out {
        if let Request::Transport(crate::ToTransport::Streamed { stream, message: crate::Streamed::Record(record) }) =
            request
        {
            assert_eq!(*stream, owner);
            let w::StreamEvent::Opened(_) =
                w::StreamEvent::decode(&fixtures::wire(), &mut Reader::new(record)).expect("record")
            else {
                panic!("opened");
            };
            opened = true;
        }
    }
    assert!(opened);
    world.out.clear();
    world.component.down(
        &world.env,
        Event::Transport(crate::FromTransport::StreamTaken { stream: owner }),
        &mut world.out,
    );
    world.out.clear();
    let mut frame = fixtures::frame_two_projects();
    frame.words_bytes = frame.words_bytes.saturating_add(1);
    world.component.down(
        &world.env,
        Event::Delivery { watcher, document: Box::new(core::documents::Document::Frame(frame)) },
        &mut world.out,
    );
    while world.component.up(&world.env, &mut world.out) {}
    let mut delivered = false;
    for request in &world.out {
        if let Request::Transport(crate::ToTransport::Streamed { message: crate::Streamed::Record(record), .. }) =
            request
        {
            let w::StreamEvent::Delivery(value) =
                w::StreamEvent::decode(&fixtures::wire(), &mut Reader::new(record)).expect("record")
            else {
                panic!("delivery");
            };
            assert_eq!(value.watch, 0);
            delivered = true;
        }
    }
    assert!(delivered);
}
#[test]
fn the_streams_me_refused_or_ended_ends_the_stream_with_its_reason() {
    for opened in [false, true] {
        for signed_out in [false, true] {
            for refused in [false, true] {
                let (mut world, owner, watcher) = opening_stream_me();
                if opened {
                    world.component.down(&world.env, Event::Admitted { watcher }, &mut world.out);
                    world.component.down(
                        &world.env,
                        Event::Delivery {
                            watcher,
                            document: Box::new(core::documents::Document::Frame(fixtures::frame_two_projects())),
                        },
                        &mut world.out,
                    );
                    while world.component.up(&world.env, &mut world.out) {}
                    world.out.clear();
                    world.component.down(
                        &world.env,
                        Event::Transport(crate::FromTransport::StreamTaken { stream: owner }),
                        &mut world.out,
                    );
                    world.out.clear();
                }
                let event = if refused {
                    Event::WatchRefused {
                        watcher,
                        why: if signed_out { core::WatchRefusal::SignedOut } else { core::WatchRefusal::Busy },
                    }
                } else {
                    Event::WatchEnded {
                        watcher,
                        why: if signed_out { jig_domain_views::End::SignedOut } else { jig_domain_views::End::Gone },
                    }
                };
                world.component.down(&world.env, event, &mut world.out);
                while world.component.up(&world.env, &mut world.out) {}
                let mut endings = 0_u32;
                for request in &world.out {
                    if let Request::Transport(crate::ToTransport::StreamEnded { stream, why }) = request {
                        assert_eq!(*stream, owner);
                        assert_eq!(*why, if signed_out { crate::Ended::SignedOut } else { crate::Ended::Busy });
                        endings = endings.saturating_add(1);
                    }
                }
                assert_eq!(endings, 1, "opened={opened}, refused={refused}");
            }
        }
    }
}
#[test]
fn watch_zero_is_an_ordinary_client_name_on_a_hello_alone_stream() {
    let (mut world, stream) = stream_world();
    let exchange = world.open_record(stream, 0, fixtures::owned_subject(&w::Subject::Me));
    let watcher = world.take_watch();
    world.component.down(&world.env, Event::Admitted { watcher }, &mut world.out);
    assert_eq!(
        w::OpenAnswer::decode(&fixtures::wire(), &mut Reader::new(world.response(exchange).1)),
        Ok(w::OpenAnswer::Admitted)
    );
    world.unwatch(stream, 0);
    let Some(Request::Party(event)) = world.out.pop() else {
        panic!("unwatch");
    };
    let jig_domain_core_vocabulary::engine::party::In::Unwatch { watcher: found } = *event else {
        panic!("unwatch");
    };
    assert_eq!(found, watcher);
}
