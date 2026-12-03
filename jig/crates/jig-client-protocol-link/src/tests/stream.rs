use super::*;

#[test]
fn opening_a_stream_names_the_clients_wire_version() {
    let mut h = fixtures::Harness::new(&fixtures::limits());
    h.link.step(Time::ZERO, Event::SignIn { with: With::Transport }, &mut h.out);
    h.link.step(Time::ZERO, Event::OpenStream, &mut h.out);
    h.link.settle(&mut h.out);
    assert!(h.has(&Request::OpenStream {
        credential: None,
        version: jig_client_protocol_wire::VERSION,
        replaces: None
    }));
}

fn opened_me_digest(opened: &w::Opened) -> [u8; 32] {
    let mut input = skein_lib::Writer::new(w::LAYOUT.len().checked_add(opened.me.record.len()).unwrap());
    input.put(&w::LAYOUT).unwrap();
    input.put(&opened.me.record).unwrap();
    skein_lib::sha256::digest(&input.finish())
}

#[test]
fn the_opened_stream_delivers_me_with_its_digest_and_watch_zero_delivers_its_later_value() {
    let mut h = fixtures::Harness::new(&fixtures::limits());
    h.link.step(Time::ZERO, Event::OpenStream, &mut h.out);
    h.clear();
    let opened = fixtures::opened(fixtures::HEARTBEAT);
    let digest = opened_me_digest(&opened);
    h.stream_record(&fixtures::event_bytes(&w::StreamEvent::Opened(opened.clone())));
    assert!(h.has(&Request::Hello { family: None, served: true }));
    assert!(h.has(&Request::Watch {
        watch: Token::new(0),
        event: c::WatchEvent::Document { value: c::Delivery::Me(Box::new(fixtures::frame())), digest },
    }));
    h.assert_no_watch_exchange();
    let mut document = opened.me;
    let mut me = fixtures::frame_record();
    me.needs_total = 8;
    let value = w::DeliveryValue::Me(me);
    let mut record = skein_lib::Writer::new(
        usize::try_from(value.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture")).unwrap(),
    );
    value.write(&jig_client_protocol_wire::CEILINGS, &mut record).unwrap();
    document.record = record.finish();
    h.clear();
    h.stream_record(&fixtures::event_bytes(&w::StreamEvent::Delivery(w::Delivery {
        watch: 0,
        document,
        digest: [0; 32],
    })));
    let mut me = fixtures::frame();
    me.needs_total = 8;
    assert!(h.has(&Request::Watch {
        watch: Token::new(0),
        event: c::WatchEvent::Document { value: c::Delivery::Me(Box::new(me)), digest: [0; 32] }
    }));
    h.assert_no_watch_exchange();
}

#[test]
fn a_hello_alone_names_no_layouts_even_with_matching_ranges() {
    let mut h = fixtures::Harness::new(&fixtures::limits());
    h.link.step(Time::ZERO, Event::OpenStream, &mut h.out);
    h.clear();
    let hello = fixtures::opened(fixtures::HEARTBEAT).hello;
    h.stream_record(&fixtures::event_bytes(&w::StreamEvent::Hello(hello)));
    assert!(h.has(&Request::Hello { family: None, served: false }));
    assert!(h.has(&Request::Hello { family: Some(fixtures::OWNER.family), served: false }));
    assert!(h.has(&Request::CloseStream));
    assert!(!h.has(&Request::Fact { fact: Fact::UndecodableEvent }));
}

#[test]
fn a_second_watch_opening_uses_credit_before_the_first_admission() {
    let mut h = fixtures::Harness::streaming(fixtures::application_subject());
    let (first, _) = h.opening();
    h.clear();
    let watch = Token::new(42);
    h.open(watch, fixtures::family_subject());
    let (second, name) = h.opening();
    assert_ne!(name, 0);
    h.clear();
    h.answer(first, &fixtures::open_answer(&w::OpenAnswer::Admitted));
    h.assert_no_watch_exchange();
    assert!(!h.has(&Request::Watch { watch, event: c::WatchEvent::Opened }));
    h.clear();
    h.answer(second, &fixtures::open_answer(&w::OpenAnswer::Admitted));
    assert!(h.has(&Request::Watch { watch, event: c::WatchEvent::Opened }));
}

#[test]
fn an_engine_end_of_me_drops_the_stream_not_an_application_watch() {
    let mut h = fixtures::Harness::streaming(fixtures::application_subject());
    h.clear();
    h.stream_record(&fixtures::ending(0, w::WatchEnd::Stopping));
    assert_eq!(h.ended(fixtures::WATCH), Some(c::WatchEnd::Dropped));
    assert!(h.has(&Request::CloseStream));
    assert!(h.has(&Request::Fact { fact: Fact::StreamDropped }));
}
#[test]
fn task_deliveries_return_the_asked_parts_and_the_ended_mark() {
    let mut h =
        fixtures::Harness::streaming(Watchable::Jig(c::Subject::Tasks { query: fixtures::part_query(), window: 2 }));
    let (_, name) = h.opening();
    h.clear();
    h.stream_record(&fixtures::part_delivery(name, fixtures::row_parts()));
    let mut delivered = None;
    for request in &h.out {
        if let Request::Watch { event: c::WatchEvent::Document { value: c::Delivery::Tasks(tasks), .. }, .. } = request
        {
            delivered = Some(tasks);
        }
    }
    let tasks = delivered.expect("task delivery");
    assert_eq!(tasks.ended_mark, 61);
    assert_eq!(tasks.rows.len(), 1);
    assert_eq!(tasks.rows.get(0).unwrap().parts, fixtures::expected_row_parts());
}

#[test]
fn summary_watch_translates_its_project_and_delivers_whole_counts() {
    let subject = c::Subject::Summary { project: 17 };
    assert_eq!(translate::watches::subject(&subject), w::Subject::Summary(w::SubjectSummary { project: 17 }));
    let mut h = fixtures::Harness::streaming(Watchable::Jig(subject));
    let (_, name) = h.opening();
    h.clear();
    let value = w::ProjectSummary {
        names: skein_lib::List::from_boxed(Box::new([w::SummaryName {
            name: b"agent".as_slice().into(),
            count: 6,
            mark: 4,
        }])),
        queued: 3,
        idle: 1,
        groups: skein_lib::List::from_boxed(Box::new([w::SummaryGroup {
            held: true,
            on: w::SummaryOn::Whom(w::SummaryWhom { value: w::Whom::Role(w::WhomRole { project: 17, role: 3 }) }),
            count: 2,
            oldest: 5_000_000_007,
        }])),
    };
    h.stream_record(&fixtures::jig_delivery(&w::DeliveryValue::Summary(value), name));
    let expected = c::ProjectSummary {
        names: skein_lib::List::from_boxed(Box::new([c::SummaryName {
            name: b"agent".as_slice().into(),
            count: 6,
            mark: 4,
        }])),
        queued: 3,
        idle: 1,
        groups: skein_lib::List::from_boxed(Box::new([c::SummaryGroup {
            held: true,
            on: c::SummaryOn::Whom(c::Whom::Role { project: 17, role: 3 }),
            count: 2,
            oldest: skein_lib::Wall::from_nanos(5_000_000_007),
        }])),
    };
    let mut delivered = None;
    for request in &h.out {
        if let Request::Watch { event: c::WatchEvent::Document { value: c::Delivery::Summary(summary), .. }, .. } =
            request
        {
            delivered = Some(summary);
        }
    }
    assert_eq!(delivered, Some(&expected));
}

#[test]
fn mismatched_row_parts_drop_deliveries_as_malformed_records() {
    for (parts, asks) in fixtures::malformed_row_parts() {
        let mut query = fixtures::part_query();
        query.parts.truncate(asks);
        let mut h = fixtures::Harness::streaming(Watchable::Jig(c::Subject::Tasks { query, window: 2 }));
        let (_, name) = h.opening();
        h.clear();
        h.stream_record(&fixtures::part_delivery(name, parts));
        assert_eq!(h.ended(fixtures::WATCH), Some(c::WatchEnd::Dropped));
        assert!(h.has(&Request::Fact { fact: Fact::UndecodableEvent }));
        assert!(h.has(&Request::CloseStream));
        for request in &h.out {
            if let Request::Watch { event: c::WatchEvent::Document { .. }, .. } = request {
                panic!("malformed delivery reached the domain");
            }
        }
    }
}

#[test]
fn matching_layouts_serve_jig_and_the_family_regardless_of_hello_ranges() {
    let excluded = [
        w::Served { owner: w::Owner::Jig, first: w::VERSION + 1, last: w::VERSION + 1 },
        w::Served {
            owner: w::Owner::Family(w::Family { number: fixtures::OWNER.family }),
            first: fixtures::OWNER.version + 1,
            last: fixtures::OWNER.version + 1,
        },
    ];
    let inverted = [w::Served { owner: w::Owner::Jig, first: w::VERSION + 1, last: w::VERSION }];
    for ranges in [excluded.as_slice(), inverted.as_slice(), &[]] {
        let mut h = fixtures::Harness::new(&fixtures::limits());
        h.link.step(Time::ZERO, Event::OpenStream, &mut h.out);
        h.clear();
        let mut opened = fixtures::opened(fixtures::HEARTBEAT);
        opened.hello.served = skein_lib::List::from_boxed(Box::from(ranges));
        let digest = opened_me_digest(&opened);
        h.stream_record(&fixtures::event_bytes(&w::StreamEvent::Opened(opened)));
        assert!(h.has(&Request::Hello { family: None, served: true }), "{ranges:?}");
        assert!(h.has(&Request::Hello { family: Some(fixtures::OWNER.family), served: true }), "{ranges:?}");
        assert!(h.has(&Request::Watch {
            watch: Token::new(0),
            event: c::WatchEvent::Document { value: c::Delivery::Me(Box::new(fixtures::frame())), digest },
        }));
        assert!(!h.has(&Request::CloseStream));
    }
}

#[test]
fn another_or_missing_jig_layout_refuses_by_name() {
    for jig in [Some(w::Layout { owner: w::Owner::Jig, layout: [0; 32] }), None] {
        let mut h = fixtures::Harness::new(&fixtures::limits());
        h.link.step(Time::ZERO, Event::OpenStream, &mut h.out);
        h.clear();
        let mut opened = fixtures::opened(fixtures::HEARTBEAT);
        opened.layouts = skein_lib::List::from_boxed(Box::from(jig.as_slice()));
        // The refusal must precede any attempt to translate Me at the other layout.
        opened.me.record = Box::new([]);
        h.stream_record(&fixtures::event_bytes(&w::StreamEvent::Opened(opened)));
        assert!(h.has(&Request::Hello { family: None, served: false }), "{jig:?}");
        assert!(h.has(&Request::CloseStream));
        assert!(!h.has(&Request::Fact { fact: Fact::UndecodableEvent }));
    }
}

#[test]
fn another_or_missing_family_layout_refuses_only_its_owner() {
    for family in [Some([0; 32]), None] {
        let mut h = fixtures::Harness::new(&fixtures::limits());
        h.open(fixtures::WATCH, fixtures::family_subject());
        h.clear();
        let mut opened = fixtures::opened(fixtures::HEARTBEAT);
        if let Some(layout) = family {
            opened.layouts.get_mut(1).expect("family layout after Jig").layout = layout;
        } else {
            opened.layouts.truncate(1);
        }
        h.stream_record(&fixtures::event_bytes(&w::StreamEvent::Opened(opened)));
        assert!(h.has(&Request::Hello { family: None, served: true }));
        assert!(h.has(&Request::Hello { family: Some(fixtures::OWNER.family), served: false }));
        h.assert_no_watch_exchange();
        assert_eq!(h.ended(fixtures::WATCH), Some(c::WatchEnd::NotServed));
        assert!(!h.has(&Request::CloseStream));
    }
}

#[test]
fn a_delivery_before_its_opening_s_answer_admits_it() {
    let mut harness = fixtures::Harness::streaming(fixtures::family_subject());
    let (exchange, name) = harness.opening();
    harness.stream_record(&fixtures::family_delivery(name));
    harness.answer(exchange, &fixtures::open_answer(&w::OpenAnswer::Admitted));
    assert!(harness.has(&Request::Watch { watch: fixtures::WATCH, event: c::WatchEvent::Opened }));
    harness.expected_family();
}
#[test]
fn silence_past_twice_the_heartbeat_drops_each_watch() {
    let mut harness = fixtures::Harness::new(&fixtures::limits());
    let watch = harness.open(fixtures::WATCH, fixtures::application_subject());
    harness.stream_record(&fixtures::hello_event(fixtures::HEARTBEAT));
    harness.advance(fixtures::past_two_heartbeats());
    assert_eq!(harness.ended(watch), Some(c::WatchEnd::Dropped));
}
#[test]
fn a_second_watch_uses_the_stream_already_opened() {
    let mut harness = fixtures::Harness::streaming(fixtures::application_subject());
    harness.clear();
    harness.open(Token::new(42), fixtures::family_subject());
    assert!(!harness.has(&Request::OpenStream {
        credential: None,
        replaces: None,
        version: jig_client_protocol_wire::VERSION
    }));
}
#[test]
fn an_opening_waits_for_the_stream_s_name() {
    let mut harness = fixtures::Harness::new(&fixtures::limits());
    harness.open(fixtures::WATCH, fixtures::application_subject());
    assert_eq!(harness.out.len(), 1);
    assert!(harness.has(&Request::OpenStream {
        credential: None,
        replaces: None,
        version: jig_client_protocol_wire::VERSION
    }));
}
#[test]
fn a_watch_s_opening_answer_is_handed_up() {
    let mut harness = fixtures::Harness::streaming(fixtures::application_subject());
    let (exchange, _) = harness.opening();
    harness.answer(exchange, &fixtures::open_answer(&w::OpenAnswer::Admitted));
    assert!(harness.has(&Request::Watch { watch: fixtures::WATCH, event: c::WatchEvent::Opened }));
}
#[test]
fn each_watch_refusal_is_handed_up() {
    for (why, expected) in [
        (w::WatchRefusal::Unknown, c::WatchEnd::Unknown),
        (w::WatchRefusal::NotAllowed, c::WatchEnd::NotAllowed),
        (w::WatchRefusal::Busy, c::WatchEnd::Busy),
        (w::WatchRefusal::SignedOut, c::WatchEnd::SignedOut),
    ] {
        let mut harness = fixtures::Harness::streaming(fixtures::application_subject());
        let (exchange, _) = harness.opening();
        let value = w::OpenAnswer::Refused(w::OpenAnswerRefused { why });
        harness.answer(exchange, &fixtures::open_answer(&value));
        assert_eq!(harness.ended(fixtures::WATCH), Some(expected));
    }
}
#[test]
fn a_close_s_answer_and_stream_ending_yield_one_terminal() {
    let mut harness = fixtures::Harness::streaming(fixtures::application_subject());
    let (opening, name) = harness.opening();
    harness.answer(opening, &fixtures::open_answer(&w::OpenAnswer::Admitted));
    let close = harness.close();
    harness.answer(close, &fixtures::close_answer());
    harness.stream_record(&fixtures::ending(name, w::WatchEnd::Closed));
    assert_eq!(harness.ended(fixtures::WATCH), Some(c::WatchEnd::Closed));
    assert_eq!(harness.closed_count(), 1);
}
#[test]
fn an_opening_waits_for_a_read_reply() {
    let mut h = fixtures::Harness::admitted_stream();
    let mut reads = h.fill_reads();
    let watch = Token::new(42);
    h.open(watch, fixtures::family_subject());
    assert!(h.out.is_empty(), "local exchange pressure is not Busy");
    assert_eq!(h.link.in_flight(), fixtures::EXCHANGE_ROOM);
    h.answer(reads.pop().unwrap(), &fixtures::read_none_answer(w::ReadNone::Unknown));
    let (opening, _) = h.opening();
    assert_eq!(h.closed_count(), 0);
    assert_eq!(h.link.in_flight(), fixtures::EXCHANGE_ROOM);
    assert!(h.link.has_exchange_room(), "opening credit is independent of logical reads");
    h.clear();
    h.answer(opening, &fixtures::open_answer(&w::OpenAnswer::Admitted));
    assert!(h.has(&Request::Watch { watch, event: c::WatchEvent::Opened }));
}

#[test]
fn an_opening_waits_for_a_read_loss() {
    let mut h = fixtures::Harness::admitted_stream();
    let mut reads = h.fill_reads();
    h.open(Token::new(42), fixtures::application_subject());
    assert!(h.out.is_empty());
    h.link.step(Time::ZERO, Event::Lost { exchange: reads.pop().unwrap() }, &mut h.out);
    h.link.settle(&mut h.out);
    h.opening();
    assert_eq!(h.closed_count(), 0);
    assert_eq!(h.link.in_flight(), fixtures::EXCHANGE_ROOM);
}

#[test]
fn held_openings_leave_in_request_order_not_handle_order() {
    let mut h = fixtures::Harness::admitted_stream();
    let mut reads = h.fill_reads();
    let first = Token::new(43);
    let second = Token::new(42);
    h.open(first, fixtures::application_subject());
    h.open(second, fixtures::family_subject());
    assert!(h.out.is_empty());
    h.answer(reads.pop().unwrap(), &fixtures::read_none_answer(w::ReadNone::Unknown));
    let Some(Request::Exchange { message: Message::Batch(body), .. }) = h.out.iter().last() else {
        panic!("two openings share freed credit")
    };
    let batch = w::Batch::decode(h.link.limits.wire(), &mut Reader::new(body)).unwrap();
    let [w::Member::Open(a), w::Member::Open(b)] = batch.members.as_slice() else { panic!("two ordered openings") };
    assert!(a.watch < b.watch, "the names follow asked order");
    assert_eq!((&a.subject.owner), &w::Owner::Jig);
    assert_ne!((&b.subject.owner), &w::Owner::Jig);
    assert_eq!(h.closed_count(), 0);
}

#[test]
fn closing_a_held_opening_ends_once_without_taking_credit() {
    let mut h = fixtures::Harness::admitted_stream();
    let mut reads = h.fill_reads();
    let watch = Token::new(42);
    h.open(watch, fixtures::application_subject());
    for _ in 0_u32..2 {
        h.link.step(Time::ZERO, Event::Close { watch }, &mut h.out);
        h.link.settle(&mut h.out);
    }
    assert_eq!(h.ended(watch), Some(c::WatchEnd::Closed));
    assert_eq!(h.closed_count(), 1);
    h.answer(reads.pop().unwrap(), &fixtures::read_none_answer(w::ReadNone::Unknown));
    h.assert_no_watch_exchange();
    assert_eq!(h.closed_count(), 1);
    assert_eq!(h.link.in_flight(), fixtures::EXCHANGE_ROOM - 1);
    assert!(h.link.has_exchange_room());
}

#[test]
fn an_admitted_closing_waits_for_exchange_credit() {
    for lost in [false, true] {
        let mut h = fixtures::Harness::admitted_stream();
        let mut reads = h.fill_reads();
        h.link.step(Time::ZERO, Event::Close { watch: fixtures::WATCH }, &mut h.out);
        h.link.settle(&mut h.out);
        h.link.step(Time::ZERO, Event::Close { watch: fixtures::WATCH }, &mut h.out);
        h.link.settle(&mut h.out);
        assert!(h.out.is_empty(), "a closing waits instead of Dropped");
        let exchange = reads.pop().unwrap();
        if lost {
            h.link.step(Time::ZERO, Event::Lost { exchange }, &mut h.out);
            h.link.settle(&mut h.out);
        } else {
            h.answer(exchange, &[]);
        }
        let (close, _) = h.unwatching();
        assert_eq!(h.closed_count(), 0);
        assert_eq!(h.link.in_flight(), fixtures::EXCHANGE_ROOM);
        h.clear();
        h.answer(close, &fixtures::close_answer());
        h.answer(close, &fixtures::close_answer());
        assert_eq!(h.ended(fixtures::WATCH), Some(c::WatchEnd::Closed));
        assert_eq!(h.closed_count(), 1);
        h.assert_no_watch_exchange();
    }
}

#[test]
fn held_closings_and_openings_share_request_order() {
    let mut h = fixtures::Harness::admitted_stream();
    let mut reads = h.fill_reads();
    h.link.step(Time::ZERO, Event::Close { watch: fixtures::WATCH }, &mut h.out);
    h.link.settle(&mut h.out);
    h.open(Token::new(42), fixtures::application_subject());
    assert!(h.out.is_empty());
    h.answer(reads.pop().unwrap(), &fixtures::read_none_answer(w::ReadNone::Unknown));
    let Some(Request::Exchange { message: Message::Batch(body), .. }) = h.out.iter().last() else {
        panic!("closing and opening share freed credit")
    };
    let batch = w::Batch::decode(h.link.limits.wire(), &mut Reader::new(body)).unwrap();
    let [w::Member::Close(_), w::Member::Open(_)] = batch.members.as_slice() else {
        panic!("closing precedes opening")
    };
    assert_eq!(h.out.len(), 2);
}

#[test]
fn a_stream_end_discards_held_openings_and_closings() {
    let mut h = fixtures::Harness::admitted_stream();
    let reads = h.fill_reads();
    let held = Token::new(42);
    h.open(held, fixtures::application_subject());
    h.link.step(Time::ZERO, Event::Close { watch: fixtures::WATCH }, &mut h.out);
    h.link.settle(&mut h.out);
    h.link.step(Time::ZERO, Event::StreamGone, &mut h.out);
    h.link.settle(&mut h.out);
    assert_eq!(h.ended(held), Some(c::WatchEnd::Dropped));
    assert_eq!(h.ended(fixtures::WATCH), Some(c::WatchEnd::Dropped));
    assert_eq!(h.closed_count(), 2);
    h.clear();
    h.link.step(Time::ZERO, Event::StreamGone, &mut h.out);
    h.link.settle(&mut h.out);
    for exchange in &reads {
        h.answer(*exchange, &[]);
    }
    h.assert_no_watch_exchange();
    assert_eq!(h.closed_count(), 0, "late terminals cannot revive a held watch");
}

#[test]
fn signing_out_discards_held_openings_and_closings() {
    let mut h = fixtures::Harness::admitted_stream();
    let reads = h.fill_reads();
    let held = Token::new(42);
    h.open(held, fixtures::application_subject());
    h.link.step(Time::ZERO, Event::Close { watch: fixtures::WATCH }, &mut h.out);
    h.link.settle(&mut h.out);
    h.link.step(Time::ZERO, Event::Streamed { message: Streamed::SignedOut }, &mut h.out);
    h.link.settle(&mut h.out);
    assert_eq!(h.ended(held), Some(c::WatchEnd::SignedOut));
    assert_eq!(h.ended(fixtures::WATCH), Some(c::WatchEnd::SignedOut));
    assert_eq!(h.closed_count(), 2);
    h.clear();
    for exchange in &reads {
        h.answer(*exchange, &[]);
    }
    h.assert_no_watch_exchange();
    assert_eq!(h.closed_count(), 0);
}

#[test]
fn a_closing_waits_for_its_opening_answer_even_after_a_delivery() {
    let mut h = fixtures::Harness::streaming(fixtures::family_subject());
    let (opening, name) = h.opening();
    h.clear();
    h.link.step(Time::ZERO, Event::Close { watch: fixtures::WATCH }, &mut h.out);
    h.link.settle(&mut h.out);
    assert!(h.out.is_empty());
    h.stream_record(&fixtures::family_delivery(name));
    h.assert_no_watch_exchange();
    assert_eq!(h.link.in_flight(), 1, "the held closing takes no credit");
    h.answer(opening, &fixtures::open_answer(&w::OpenAnswer::Admitted));
    let (close, closing_name) = h.unwatching();
    assert_eq!(closing_name, name);
    h.answer(close, &fixtures::close_answer());
    assert_eq!(h.closed_count(), 1);
    assert_eq!(h.ended(fixtures::WATCH), Some(c::WatchEnd::Closed));
}

#[test]
fn a_refused_opening_never_sends_its_held_closing() {
    let mut h = fixtures::Harness::streaming(fixtures::application_subject());
    let (opening, _) = h.opening();
    h.clear();
    h.link.step(Time::ZERO, Event::Close { watch: fixtures::WATCH }, &mut h.out);
    h.link.settle(&mut h.out);
    let refused = w::OpenAnswer::Refused(w::OpenAnswerRefused { why: w::WatchRefusal::Busy });
    h.answer(opening, &fixtures::open_answer(&refused));
    assert_eq!(h.closed_count(), 1);
    assert_eq!(h.ended(fixtures::WATCH), Some(c::WatchEnd::Busy));
    h.assert_no_watch_exchange();
}

#[test]
fn held_watches_wait_for_cancelled_transport_credit() {
    for lost in [false, true] {
        let limits = Limits::new(*fixtures::limits().client(), 1).unwrap();
        let mut h = fixtures::Harness::new(&limits);
        h.open(fixtures::WATCH, fixtures::application_subject());
        h.stream_record(&fixtures::hello_event(fixtures::HEARTBEAT));
        let (exchange, name) = h.opening();
        h.clear();
        h.open(Token::new(42), fixtures::application_subject());
        h.stream_record(&fixtures::ending(name, w::WatchEnd::Closed));
        assert!(h.link.has_exchange_room(), "the logical attempt was cancelled");
        assert_eq!(h.link.in_flight(), 1, "HTTP still owns its credit");
        h.assert_no_watch_exchange();
        h.clear();
        if lost {
            h.link.step(Time::ZERO, Event::Lost { exchange }, &mut h.out);
            h.link.settle(&mut h.out);
        } else {
            h.answer(exchange, &[]);
        }
        h.opening();
        assert_eq!(h.closed_count(), 0);
        assert_eq!(h.link.in_flight(), 1);
    }
}

#[test]
fn a_lost_watch_exchange_discards_held_work_with_its_stream() {
    for closing in [false, true] {
        let limits = Limits::new(*fixtures::limits().client(), 1).unwrap();
        let mut h = fixtures::Harness::new(&limits);
        h.open(fixtures::WATCH, fixtures::application_subject());
        h.stream_record(&fixtures::hello_event(fixtures::HEARTBEAT));
        let (mut exchange, _) = h.opening();
        if closing {
            h.answer(exchange, &fixtures::open_answer(&w::OpenAnswer::Admitted));
            h.clear();
            exchange = h.close();
        }
        h.clear();
        let held = Token::new(42);
        h.open(held, fixtures::application_subject());
        h.link.step(Time::ZERO, Event::Lost { exchange }, &mut h.out);
        h.link.settle(&mut h.out);
        assert_eq!(h.ended(fixtures::WATCH), Some(c::WatchEnd::Dropped));
        assert_eq!(h.ended(held), Some(c::WatchEnd::Dropped));
        assert_eq!(h.closed_count(), 2);
        h.assert_no_watch_exchange();
        assert!(h.has(&Request::CloseStream));
    }
}

#[test]
fn a_full_watch_table_still_refuses_busy_while_openings_wait() {
    let base = fixtures::limits();
    let limits = Limits::new(jig_client_domain::Limits { watches: 1, ..*base.client() }, 8).unwrap();
    let mut h = fixtures::Harness::with_hello(&limits);
    h.fill_reads();
    h.open(fixtures::WATCH, fixtures::application_subject());
    h.clear();
    let refused = Token::new(42);
    h.open(refused, fixtures::application_subject());
    assert_eq!(h.ended(refused), Some(c::WatchEnd::Busy));
    assert_eq!(h.closed_count(), 1);
    assert_eq!(h.ended(fixtures::WATCH), None);
    h.assert_no_watch_exchange();
}

// The browser reserves one fetch beyond the link's exchange limit for cleanup.
const AUTHORIZATION_ROOM: u32 = 1;
const CLEANUP_ROOM: u32 = 1;
// The fixture's small go record fits inside the wire location allowance.
const ANSWER_BYTES: u32 = w::CEILINGS.authorize_go_location;
#[derive(Clone, Copy)]
enum FinishedExchange {
    Answered,
    Failed,
}
fn authorize_when_room(
    harness: &mut fixtures::Harness,
    fetch: &mut skein_ui_web::fetch::Fetch,
) -> Option<(Token, u64)> {
    if harness.link.in_flight() >= AUTHORIZATION_ROOM {
        return None;
    }
    harness.link.step(Time::ZERO, Event::Authorize { query: Box::from(b"client_id=app".as_slice()) }, &mut harness.out);
    harness.link.settle(&mut harness.out);
    let Some(Request::Exchange { exchange, message: Message::Authorize(_), .. }) = harness.out.pop() else {
        panic!("one authorization exchange");
    };
    match fetch.begin(u32::try_from(exchange.raw()).unwrap(), ANSWER_BYTES, &[]) {
        Some(ticket) => Some((exchange, ticket)),
        None => {
            harness.link.step(Time::ZERO, Event::Lost { exchange }, &mut harness.out);
            harness.link.settle(&mut harness.out);
            None
        }
    }
}
#[test]
fn a_stream_end_keeps_authorization_waiting_for_its_http_exchanges() {
    for finish in [FinishedExchange::Answered, FinishedExchange::Failed] {
        let base = fixtures::limits();
        let limits = Limits::new(*base.client(), AUTHORIZATION_ROOM).unwrap();
        let mut harness = fixtures::Harness::new(&limits);
        let mut fetch = skein_ui_web::fetch::Fetch::new(AUTHORIZATION_ROOM + CLEANUP_ROOM);
        harness.open(fixtures::WATCH, fixtures::application_subject());
        harness.stream_record(&fixtures::hello_event(fixtures::HEARTBEAT));
        let (opening, _) = harness.opening();
        let opened = fetch.begin(u32::try_from(opening.raw()).unwrap(), ANSWER_BYTES, &[]).unwrap();
        harness.clear();
        harness.link.step(Time::ZERO, Event::StreamGone, &mut harness.out);
        harness.link.settle(&mut harness.out);
        assert!(authorize_when_room(&mut harness, &mut fetch).is_none(), "the old HTTP opening holds credit");
        match finish {
            FinishedExchange::Answered => {
                assert!(fetch.finish(opened, 200, &[]).is_some());
                harness.answer(opening, &[]);
            }
            FinishedExchange::Failed => {
                assert!(fetch.fail(opened).is_some());
                harness.link.step(Time::ZERO, Event::Lost { exchange: opening }, &mut harness.out);
                harness.link.settle(&mut harness.out);
            }
        }
        assert_eq!(harness.closed_count(), 1, "the stream ends the watch once");
        harness.clear();
        let (exchange, ticket) =
            authorize_when_room(&mut harness, &mut fetch).expect("the opening's terminal frees credit");
        let location = b"https://app.example.com/callback?code=one";
        let answer = w::AuthorizeAnswer::Go(w::AuthorizeGo { location: Box::from(location.as_slice()) });
        let mut writer = skein_lib::Writer::new(skein_lib::usize_of(
            answer.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture"),
        ));
        answer.write(&jig_client_protocol_wire::CEILINGS, &mut writer).unwrap();
        assert!(fetch.piece(ticket, &writer.finish()).is_none());
        let Some(skein_ui_web::fetch::Report::Answered { body, .. }) = fetch.finish(ticket, 200, &[]) else {
            panic!("a whole authorization answer");
        };
        harness.answer(exchange, &body);
        assert_eq!(
            harness.out.pop(),
            Some(Request::Authorized(Authorized::Go { location: Box::from(location.as_slice()) }))
        );
        assert!(harness.out.is_empty());
    }
}
#[test]
fn a_heartbeat_keeps_each_watch_alive() {
    let mut harness = fixtures::Harness::streaming(fixtures::application_subject());
    harness.clear();
    harness.link.step(Time::from_nanos(150), Event::Streamed { message: Streamed::Heartbeat }, &mut harness.out);
    harness.link.settle(&mut harness.out);
    harness.advance(fixtures::past_two_heartbeats());
    assert_eq!(harness.ended(fixtures::WATCH), None);
    assert!(harness.has(&Request::Watch { watch: fixtures::WATCH, event: c::WatchEvent::Alive }));
}
#[test]
fn the_stream_is_live_at_exactly_twice_the_heartbeat() {
    let mut harness = fixtures::Harness::streaming(fixtures::application_subject());
    harness.advance(Time::from_nanos(200));
    assert_eq!(harness.ended(fixtures::WATCH), None);
}
#[test]
fn a_duplicate_hello_drops_the_stream() {
    let mut harness = fixtures::Harness::streaming(fixtures::application_subject());
    harness.stream_record(&fixtures::hello_event(fixtures::HEARTBEAT));
    assert_eq!(harness.ended(fixtures::WATCH), Some(c::WatchEnd::Dropped));
}
#[test]
fn a_delivery_before_the_hello_drops_the_stream() {
    let mut harness = fixtures::Harness::new(&fixtures::limits());
    harness.open(fixtures::WATCH, fixtures::family_subject());
    harness.stream_record(&fixtures::family_delivery(1));
    assert_eq!(harness.ended(fixtures::WATCH), Some(c::WatchEnd::Dropped));
}
#[test]
fn a_new_opening_never_takes_the_old_wire_name() {
    let mut harness = fixtures::Harness::streaming(fixtures::family_subject());
    let (_, old) = harness.opening();
    harness.stream_record(&fixtures::ending(old, w::WatchEnd::Closed));
    harness.clear();
    harness.open(fixtures::WATCH, fixtures::family_subject());
    let (_, new) = harness.opening();
    assert_ne!(old, new);
    harness.stream_record(&fixtures::family_delivery(old));
    assert!(!harness.has(&Request::FamilyDelivery {
        watch: fixtures::WATCH,
        record: fixtures::family_read(),
        digest: [0; 32]
    }));
}
#[test]
fn a_stream_end_drops_all_watches_once() {
    let mut harness = fixtures::Harness::streaming(fixtures::application_subject());
    harness.open(Token::new(42), fixtures::family_subject());
    harness.link.step(Time::ZERO, Event::StreamGone, &mut harness.out);
    harness.link.settle(&mut harness.out);
    harness.link.step(Time::ZERO, Event::StreamGone, &mut harness.out);
    harness.link.settle(&mut harness.out);
    assert_eq!(harness.ended(fixtures::WATCH), Some(c::WatchEnd::Dropped));
    assert_eq!(harness.ended(Token::new(42)), Some(c::WatchEnd::Dropped));
    assert_eq!(harness.closed_count(), 2);
}
#[test]
fn a_stream_refused_signed_out_ends_the_sign_in() {
    let mut harness = fixtures::Harness::new(&fixtures::limits());
    harness.open(fixtures::WATCH, fixtures::family_subject());
    harness.link.step(Time::ZERO, Event::Streamed { message: Streamed::SignedOut }, &mut harness.out);
    harness.link.settle(&mut harness.out);
    assert_eq!(harness.ended(fixtures::WATCH), Some(c::WatchEnd::SignedOut));
    assert!(harness.has(&Request::Signing { signing: Signing::SignedOut }));
    assert!(harness.has(&Request::CloseStream));
    assert!(!harness.has(&Request::Fact { fact: Fact::StreamDropped }));
}
#[test]
fn a_stream_drop_closes_without_sending_stream_gone() {
    let mut harness = fixtures::Harness::streaming(fixtures::application_subject());
    harness.clear();
    harness.link.step(Time::ZERO, Event::StreamGone, &mut harness.out);
    harness.link.settle(&mut harness.out);
    assert_eq!(harness.exchanges(), 0, "no stream gone is sent");
}
#[test]
fn a_close_before_the_hello_ends_without_an_exchange() {
    let mut harness = fixtures::Harness::new(&fixtures::limits());
    harness.open(fixtures::WATCH, fixtures::application_subject());
    harness.link.step(Time::ZERO, Event::Close { watch: fixtures::WATCH }, &mut harness.out);
    harness.link.settle(&mut harness.out);
    harness.stream_record(&fixtures::hello_event(fixtures::HEARTBEAT));
    assert_eq!(harness.closed_count(), 1);
    assert_eq!(harness.ended(fixtures::WATCH), Some(c::WatchEnd::Closed));
}
#[test]
fn a_continued_watch_has_a_fresh_name_and_retains_its_run_offset() {
    let mut harness = fixtures::Harness::streaming(fixtures::application_subject());
    let (opening, old) = harness.opening();
    harness.answer(opening, &fixtures::open_answer(&w::OpenAnswer::Admitted));
    harness.clear();
    harness.link.step(
        Time::ZERO,
        Event::Continue {
            watch: fixtures::WATCH,
            subject: c::Subject::Run {
                task: 7,
                turn: Some(c::ProvisionalTurnName { attempt: 9, number: 2, retry: 3 }),
                offset: 123,
            },
        },
        &mut harness.out,
    );
    harness.link.settle(&mut harness.out);
    let Some(Request::Exchange { message: Message::Batch(bytes), .. }) = harness.out.pop() else {
        panic!("cleanup and continued opening")
    };
    let batch = w::Batch::decode(fixtures::limits().wire(), &mut Reader::new(&bytes)).unwrap();
    let [w::Member::Close(_), w::Member::Open(open)] = batch.members.as_slice() else {
        panic!("continued watch members")
    };
    assert_ne!(old, open.watch);
    fixtures::assert_run_subject(open);
    harness.stream_record(&fixtures::ending(old, w::WatchEnd::Closed));
    assert_eq!(harness.ended(fixtures::WATCH), None);
}
#[test]
fn a_lost_opening_drops_its_watch() {
    let mut harness = fixtures::Harness::streaming(fixtures::application_subject());
    let (exchange, _) = harness.opening();
    harness.link.step(Time::ZERO, Event::Lost { exchange }, &mut harness.out);
    harness.link.settle(&mut harness.out);
    harness.answer(exchange, &fixtures::open_answer(&w::OpenAnswer::Admitted));
    assert_eq!(harness.closed_count(), 1);
    assert_eq!(harness.ended(fixtures::WATCH), Some(c::WatchEnd::Dropped));
}
#[test]
fn a_delivery_whose_owner_differs_drops_the_stream() {
    let mut harness = fixtures::Harness::streaming(fixtures::application_subject());
    let (_, name) = harness.opening();
    harness.stream_record(&fixtures::family_delivery(name));
    assert_eq!(harness.ended(fixtures::WATCH), Some(c::WatchEnd::Dropped));
    assert!(harness.has(&Request::Fact { fact: Fact::UndecodableEvent }));
}
#[test]
fn a_run_s_text_is_handed_up_with_its_offsets() {
    let mut harness = fixtures::Harness::streaming(fixtures::application_subject());
    let (_, name) = harness.opening();
    harness.stream_record(&fixtures::run_event(name));
    assert_eq!(harness.delivered(), Some(&c::Delivery::Run(Box::new(fixtures::run_text_expected()))));
}
#[test]
fn each_jig_delivery_reaches_the_domain_with_its_variant() {
    for (record, expected) in fixtures::delivery_cases().as_ref() {
        let bytes = fixtures::encoded_delivery(record);
        assert_eq!(translate::watches::delivery(&bytes, &fixtures::limits()), Ok(expected.clone()));
    }
}
#[test]
fn a_jig_delivery_before_the_opening_answer_admits_it() {
    let mut harness = fixtures::Harness::streaming(fixtures::application_subject());
    let (exchange, name) = harness.opening();
    harness.stream_record(&fixtures::jig_delivery(&w::DeliveryValue::Me(fixtures::frame_record()), name));
    harness.answer(exchange, &fixtures::open_answer(&w::OpenAnswer::Admitted));
    assert_eq!(harness.delivered(), Some(&c::Delivery::Me(Box::new(fixtures::frame()))));
}
const DIGEST: [u8; 32] = [0xD5; 32];
const SIBLING: Token = Token::new(42);

fn assert_watch_refusal(h: &fixtures::Harness, field: &'static str, bound: u64, digest: Option<[u8; 32]>) {
    assert!(
        h.has(&Request::Watch {
            watch: fixtures::WATCH,
            event: c::WatchEvent::TooLarge { refused: c::TooLarge { field, bound }, digest },
        }),
        "expected {field} at {bound}"
    );
    assert!(h.has(&Request::Watch { watch: fixtures::WATCH, event: c::WatchEvent::Opened }));
    assert_eq!(h.delivered(), None);
    for request in &h.out {
        if let Request::FamilyDelivery { .. } = request {
            panic!("a refusal is not a family delivery");
        }
    }
    assert!(!h.has(&Request::Fact { fact: Fact::StreamDropped }));
    assert!(!h.has(&Request::CloseStream));
    assert_eq!(h.link.stream_name(), Some(fixtures::STREAM));
}

fn owned_delivery(watch: u64, owner: w::Owner, version: u32, record: Box<[u8]>) -> Box<[u8]> {
    let document = w::Owned { owner, version, record };
    fixtures::event_bytes(&w::StreamEvent::Delivery(w::Delivery { watch, document, digest: DIGEST }))
}

fn repeated_text(bytes: u64) -> Box<[u8]> {
    let mut text = skein_lib::bytes::zeroed(usize::try_from(bytes).unwrap());
    text.fill(b'x');
    text
}

fn one_over(bound: u64, base: usize) -> u64 {
    bound.checked_add(1).unwrap().checked_sub(u64::try_from(base).unwrap()).unwrap()
}

fn oversized_task(bound: u64) -> Box<[u8]> {
    let mut task = fixtures::task_record();
    let base = fixtures::encoded_delivery(&w::DeliveryValue::Task(Box::new(task.clone()))).len();
    task.spec.specification.words.bytes = repeated_text(one_over(bound, base));
    fixtures::encoded_delivery(&w::DeliveryValue::Task(Box::new(task)))
}

#[test]
fn a_jig_delivery_past_document_bytes_refuses_only_its_watch() {
    let bound = fixtures::limits().client().document_bytes;
    let mut h = fixtures::Harness::streaming(fixtures::application_subject());
    let (_, name) = h.opening();
    h.clear();
    h.open(SIBLING, fixtures::family_subject());
    h.clear();
    let record = oversized_task(bound);
    assert_eq!(u64::try_from(record.len()).unwrap(), bound + 1);
    h.stream_record(&owned_delivery(name, w::Owner::Jig, w::VERSION, record));
    assert_watch_refusal(&h, "Owned.record", bound, Some(DIGEST));
    for watch in [Token::new(0), SIBLING] {
        assert!(h.has(&Request::Watch { watch, event: c::WatchEvent::Alive }));
    }
}

#[test]
fn a_jig_delivery_past_a_field_bound_names_the_field() {
    let limits = fixtures::limits();
    let bound = limits.receiving().bound(w::paths::TREE_FOLDED).unwrap();
    let mut tree = fixtures::tree_record();
    let mut folded = skein_lib::List::with_capacity(bound + 1);
    for parent in 0..=u64::from(bound) {
        let phases = w::PhaseCounts {
            waiting: 0,
            idle: 0,
            starting: 0,
            running: 0,
            backing_off: 0,
            closing: 0,
            held: 0,
            done: 0,
            failed: 0,
            cancelled: 0,
        };
        folded.push(w::TreeFold { parent, phases, held_below: 0 }).expect("fixture list room");
    }
    tree.folded = folded;
    let record = fixtures::encoded_delivery(&w::DeliveryValue::Tree(tree));
    assert!(u64::try_from(record.len()).unwrap() <= limits.client().document_bytes);
    let mut h = fixtures::Harness::streaming(Watchable::Jig(c::Subject::Tree { task: 7, window: bound }));
    let (_, name) = h.opening();
    h.clear();
    h.stream_record(&owned_delivery(name, w::Owner::Jig, w::VERSION, record));
    assert_watch_refusal(&h, "Tree.folded", u64::from(bound), Some(DIGEST));
}

#[test]
fn a_family_delivery_past_document_bytes_refuses_only_its_watch() {
    let bound = fixtures::limits().client().document_bytes;
    let mut h = fixtures::Harness::streaming(fixtures::family_subject());
    let (_, name) = h.opening();
    h.clear();
    let owner = w::Owner::Family(w::Family { number: fixtures::OWNER.family });
    let record = skein_lib::bytes::zeroed(usize::try_from(bound + 1).unwrap());
    h.stream_record(&owned_delivery(name, owner, fixtures::OWNER.version, record));
    assert_watch_refusal(&h, "Owned.record", bound, Some(DIGEST));
}

fn oversized_me(bound: u64) -> Box<[u8]> {
    let opened = fixtures::opened(fixtures::HEARTBEAT);
    let mut frame = fixtures::frame_record();
    frame.party.name.bytes = repeated_text(one_over(bound, opened.me.record.len()));
    fixtures::encoded_delivery(&w::DeliveryValue::Me(frame))
}

fn assert_bound_dropped_stream(h: &fixtures::Harness) {
    assert!(h.has(&Request::Fact { fact: Fact::StreamDropped }));
    assert!(h.has(&Request::CloseStream));
    assert_eq!(h.ended(fixtures::WATCH), Some(c::WatchEnd::Dropped));
    assert!(!h.has(&Request::Fact { fact: Fact::UndecodableEvent }));
    for request in &h.out {
        if let Request::Watch { event: c::WatchEvent::TooLarge { .. }, .. } = request {
            panic!("the stream owns this refusal");
        }
    }
}

#[test]
fn a_me_delivery_past_document_bytes_drops_the_stream() {
    let mut h = fixtures::Harness::streaming(fixtures::application_subject());
    h.clear();
    let record = oversized_me(fixtures::limits().client().document_bytes);
    h.stream_record(&owned_delivery(0, w::Owner::Jig, w::VERSION, record));
    assert_bound_dropped_stream(&h);
}

#[test]
fn opened_with_me_past_document_bytes_drops_the_stream() {
    let limits = fixtures::limits();
    let mut h = fixtures::Harness::new(&limits);
    h.open(fixtures::WATCH, fixtures::application_subject());
    h.clear();
    let mut opened = fixtures::opened(fixtures::HEARTBEAT);
    opened.me.record = oversized_me(limits.client().document_bytes);
    h.stream_record(&fixtures::event_bytes(&w::StreamEvent::Opened(opened)));
    assert_bound_dropped_stream(&h);
}

#[test]
fn an_ended_past_a_field_bound_drops_the_stream() {
    let limits = fixtures::limits();
    let mut h = fixtures::Harness::streaming(fixtures::application_subject());
    let (_, name) = h.opening();
    h.clear();
    let mut bytes = fixtures::ending(
        name,
        w::WatchEnd::NotServed(w::NotServed { owner: w::Owner::Jig, served: skein_lib::List::with_capacity(0) }),
    );
    // The encoder cannot write a count above the schema ceiling.
    let bound = limits.receiving().bound(w::paths::NOT_SERVED_SERVED).unwrap();
    *bytes.last_chunk_mut::<4>().unwrap() = (bound + 1).to_be_bytes();
    let problem = w::StreamEvent::read(limits.receiving(), &mut Reader::new(&bytes)).unwrap_err();
    assert_eq!(problem, w::paths::NOT_SERVED_SERVED.problem(skein_codec::Reason::Bound));
    h.stream_record(&bytes);
    assert_bound_dropped_stream(&h);
}

#[test]
fn a_record_rejected_by_the_transport_drops_the_stream() {
    let mut h = fixtures::Harness::streaming(fixtures::application_subject());
    h.clear();
    // The transport reports its size refusal without handing bytes to the link.
    h.link.step(Time::ZERO, Event::StreamGone, &mut h.out);
    h.link.settle(&mut h.out);
    assert_bound_dropped_stream(&h);
}

#[test]
fn a_delivery_past_a_bound_for_a_closed_watch_is_ignored() {
    let mut h = fixtures::Harness::streaming(fixtures::application_subject());
    let (_, name) = h.opening();
    h.stream_record(&fixtures::ending(name, w::WatchEnd::Closed));
    assert_eq!(h.ended(fixtures::WATCH), Some(c::WatchEnd::Closed));
    h.clear();
    let record = oversized_task(fixtures::limits().client().document_bytes);
    h.stream_record(&owned_delivery(name, w::Owner::Jig, w::VERSION, record));
    assert!(h.out.is_empty());
    assert_eq!(h.link.stream_name(), Some(fixtures::STREAM));
}

#[test]
fn a_delivery_over_the_original_document_bound_is_refused() {
    let value = w::DeliveryValue::Me(fixtures::frame_record());
    let bytes = fixtures::encoded_delivery(&value);
    let limits = Limits::new(*fixtures::limits().client(), 4).unwrap();
    let mut client = *limits.client();
    client.document_bytes =
        u64::from(value.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture")).checked_sub(1).unwrap();
    let limits = Limits::new(client, 4).unwrap();
    assert_eq!(translate::watches::delivery(&bytes, &limits), Err(Undecodable::TooLarge));
}
#[test]
fn an_owner_inbox_delivery_preserves_both_groups_and_its_next_position() {
    let bytes = fixtures::encoded_delivery(&fixtures::inbox_with_rows(1));
    assert_eq!(translate::watches::delivery(&bytes, &fixtures::limits()), Ok(fixtures::inbox_with_rows_expected()));
}
#[test]
fn an_owner_tree_delivery_preserves_its_whole_descendant() {
    let bytes = fixtures::encoded_delivery(&fixtures::tree_with_rows(1));
    assert_eq!(translate::watches::delivery(&bytes, &fixtures::limits()), Ok(fixtures::tree_with_rows_expected()));
}
#[test]
fn a_delivery_piece_that_does_not_split_is_refused() {
    for record in &fixtures::malformed_delivery_pieces() {
        let bytes = fixtures::encoded_delivery(record);
        assert_eq!(translate::watches::delivery(&bytes, &fixtures::limits()), Err(Undecodable::Malformed));
    }
}
#[test]
fn an_owner_inbox_delivery_one_row_over_the_limit_is_refused() {
    let bytes = fixtures::encoded_delivery(&fixtures::inbox_with_rows(3));
    assert_eq!(
        translate::watches::delivery(&bytes, &fixtures::limits()),
        Err(Undecodable::Bound(w::paths::OWNED_RECORD))
    );
}
#[test]
fn an_owner_tree_delivery_one_row_over_the_limit_is_refused() {
    let bytes = fixtures::encoded_delivery(&fixtures::tree_with_rows(3));
    assert_eq!(
        translate::watches::delivery(&bytes, &fixtures::limits()),
        Err(Undecodable::Bound(w::paths::OWNED_RECORD))
    );
}

#[test]
fn a_malformed_stream_record_drops_the_stream_and_is_reported() {
    let h = fixtures::Harness::streaming(fixtures::application_subject());
    let (_, name) = h.opening();
    let body = owned_delivery(name, w::Owner::Jig, w::VERSION, Box::from([255]));
    for malformed in [&[255][..], &body[..9], &body[..]] {
        let mut h = fixtures::Harness::streaming(fixtures::application_subject());
        h.clear();
        h.stream_record(malformed);
        assert_eq!(h.ended(fixtures::WATCH), Some(c::WatchEnd::Dropped));
        assert!(h.has(&Request::Fact { fact: Fact::UndecodableEvent }));
        assert!(h.has(&Request::CloseStream));
    }
}

#[test]
fn an_undecodable_opening_answer_drops_the_stream_and_is_reported() {
    let mut harness = fixtures::Harness::streaming(fixtures::application_subject());
    let (exchange, _) = harness.opening();
    harness.clear();
    harness.answer(exchange, &[255]);
    assert_eq!(harness.ended(fixtures::WATCH), Some(c::WatchEnd::Dropped));
    assert!(harness.has(&Request::CloseStream));
    assert!(harness.has(&Request::Fact { fact: Fact::UndecodableWatchAnswer }));
}

#[test]
fn an_undecodable_closing_answer_drops_the_stream_and_is_reported() {
    let mut harness = fixtures::Harness::admitted_stream();
    let exchange = harness.close();
    harness.clear();
    harness.answer(exchange, &[255]);
    assert_eq!(harness.ended(fixtures::WATCH), Some(c::WatchEnd::Dropped));
    assert!(harness.has(&Request::CloseStream));
    assert!(harness.has(&Request::Fact { fact: Fact::UndecodableWatchAnswer }));
}

#[test]
fn a_watch_ended_not_served_ends_its_handle_naming_why() {
    let mut h = fixtures::Harness::streaming(fixtures::family_subject());
    let (_, name) = h.opening();
    h.stream_record(&fixtures::ending(name, w::WatchEnd::NotServed(fixtures::not_served())));
    assert_eq!(h.ended(fixtures::WATCH), Some(c::WatchEnd::NotServed));
    assert!(h.has(&Request::Hello { family: Some(19), served: false }));
}

#[test]
fn the_stream_s_name_is_saved_at_each_hello() {
    const HELLOS: u32 = 2;
    let mut h = fixtures::Harness::new(&fixtures::limits());
    for _ in 0..HELLOS {
        h.clear();
        h.open(fixtures::WATCH, fixtures::application_subject());
        h.stream_record(&fixtures::hello_event(fixtures::HEARTBEAT));
        assert!(h.has(&Request::Save { record: fixtures::kept_stream() }));
        h.link.step(Time::ZERO, Event::StreamGone, &mut h.out);
        h.link.settle(&mut h.out);
    }
}
#[test]
fn a_kept_stream_name_is_on_the_first_open_without_waiting() {
    let mut h = fixtures::Harness::new(&fixtures::limits());
    h.start_store(fixtures::one_store_read(fixtures::kept_stream()));
    h.open(fixtures::WATCH, fixtures::application_subject());
    assert!(h.has(&Request::OpenStream {
        credential: None,
        replaces: Some(fixtures::STREAM),
        version: jig_client_protocol_wire::VERSION
    }));
    assert_eq!(h.exchanges(), 0);
    h.clear();
    h.open(fixtures::ATTEMPT, fixtures::family_subject());
    assert!(h.out.is_empty(), "the second watch waits only for the hello");
}

#[test]
fn a_full_stream_tells_the_bound_and_drops_its_watches_without_signing_out() {
    let mut harness = fixtures::Harness::streaming(fixtures::application_subject());
    harness.clear();
    let full = StreamsFull { bound: StreamBound::Component, size: 2 };
    harness.link.step(Time::ZERO, Event::Streamed { message: Streamed::Full(full) }, &mut harness.out);
    harness.link.settle(&mut harness.out);
    assert!(harness.has(&Request::StreamsFull { full }));
    assert!(harness.has(&Request::CloseStream));
    assert_eq!(harness.ended(fixtures::WATCH), Some(c::WatchEnd::Dropped));
    assert!(!harness.has(&Request::Signing { signing: Signing::SignedOut }));
}

fn run_delivery(bytes: &[u8]) -> w::RunText {
    let mut parts = fixtures::text_record();
    parts.from = 0;
    parts.through = u32::try_from(bytes.len()).unwrap();
    parts.text = Box::from(bytes);
    parts
}

#[test]
fn run_text_past_document_bytes_refuses_only_its_watch() {
    let bound = fixtures::limits().client().document_bytes;
    let mut h = fixtures::Harness::streaming(run_subject());
    let (_, name) = h.opening();
    h.clear();
    let text = repeated_text(u64::from(w::CEILINGS.run_text_text));
    let value = run_delivery(&text);
    assert!(u64::from(value.measure(&w::CEILINGS).unwrap()) > bound);
    h.stream_record(&fixtures::event_bytes(&w::StreamEvent::Text(w::StreamText { watch: name, value })));
    assert_watch_refusal(&h, "StreamText.value", bound, None);
}

fn run_subject() -> Watchable {
    Watchable::Jig(c::Subject::Run { task: 7, turn: None, offset: 0 })
}

#[test]
fn run_text_past_a_field_bound_names_the_field() {
    let limits = fixtures::limits();
    let bound = limits.receiving().bound(w::paths::CURRENT_CALL_TOOL).unwrap();
    let mut h = fixtures::Harness::streaming(run_subject());
    let (_, name) = h.opening();
    h.clear();
    let mut call = fixtures::current_call_record();
    call.tool = repeated_text(u64::from(bound + 1));
    let mut value = fixtures::text_record();
    value.call = Some(w::LiveCall::Raw(w::LiveCallRaw { value: call }));
    assert!(u64::from(value.measure(&w::CEILINGS).unwrap()) <= limits.client().document_bytes);
    h.stream_record(&fixtures::event_bytes(&w::StreamEvent::Text(w::StreamText { watch: name, value })));
    assert_watch_refusal(&h, "CurrentCall.tool", u64::from(bound), None);
}

#[test]
fn a_delivery_at_the_wire_text_ceiling_is_received_past_long_text() {
    let base = fixtures::limits();
    let client = jig_client_domain::Limits {
        long_text: 64,
        document_bytes: u64::from(w::CEILINGS.owned_record),
        ..*base.client()
    };
    let limits = Limits::new(client, base.exchanges()).unwrap();
    let mut bytes = skein_lib::bytes::zeroed(usize::try_from(w::CEILINGS.run_text_text).unwrap());
    bytes.fill(b'x');
    let mut harness = fixtures::Harness::new(&limits);
    harness.open(fixtures::WATCH, fixtures::application_subject());
    harness.stream_record(&fixtures::hello_event(fixtures::HEARTBEAT));
    let (_, name) = harness.opening();
    let event = w::StreamEvent::Text(w::StreamText { watch: name, value: run_delivery(&bytes) });
    harness.stream_record(&fixtures::event_bytes(&event));
    let Some(c::Delivery::Run(value)) = harness.delivered() else {
        panic!("run delivery within its wire ceiling");
    };
    assert_eq!(value.text.bytes(), bytes.as_ref());
    assert_eq!(limits.receiving().current_call_input, w::CEILINGS.current_call_input);
    assert_eq!(limits.receiving().call_input, w::CEILINGS.call_input);
}

#[test]
fn a_delivery_past_the_wire_text_ceiling_is_refused() {
    let base = fixtures::limits();
    let client = jig_client_domain::Limits { long_text: 64, ..*base.client() };
    let limits = Limits::new(client, base.exchanges()).unwrap();
    let bytes = skein_lib::bytes::zeroed(usize::try_from(w::CEILINGS.run_text_text + 1).unwrap());
    let record = run_delivery(&bytes);
    assert_eq!(record.encode(limits.wire()).unwrap_err().path, w::paths::RUN_TEXT_TEXT);
    assert_eq!(translate::live::run_text(record, &limits), Err(Undecodable::Bound(w::paths::RUN_TEXT_TEXT)));
}

#[test]
fn a_family_watch_past_the_envelope_bound_is_dropped() {
    let limits = fixtures::limits();
    let mut h = fixtures::Harness::new(&limits);
    let record = Family {
        family: 19,
        version: 23,
        bytes: skein_lib::bytes::zeroed(skein_lib::usize_of(limits.wire().owned_record)),
    };
    h.link.step(
        Time::ZERO,
        Event::Open {
            watch: fixtures::WATCH,
            subject: Watchable::Family { scope: c::Scope::Own, window: c::Window { rows: 2, after: None }, record },
            holds: None,
        },
        &mut h.out,
    );
    assert_eq!(h.ended(fixtures::WATCH), Some(c::WatchEnd::Dropped));
}

#[test]
fn letting_go_retires_only_the_stream_and_its_watches_without_a_deadline() {
    let mut h = fixtures::Harness::streaming(fixtures::application_subject());
    let (first, task) = h.opening();
    h.answer(first, &fixtures::open_answer(&w::OpenAnswer::Admitted));
    h.stream_record(&fixtures::jig_delivery(
        &w::DeliveryValue::Task(Box::new(jig_client_test_records::task_record())),
        task,
    ));
    h.clear();
    h.open(
        Token::new(42),
        Watchable::Jig(c::Subject::Inbox { project: None, window: 2, parts: skein_lib::List::with_capacity(0) }),
    );
    let (inbox_exchange, inbox) = h.opening();
    h.answer(inbox_exchange, &fixtures::open_answer(&w::OpenAnswer::Admitted));
    h.stream_record(&fixtures::jig_delivery(&w::DeliveryValue::Inbox(fixtures::inbox_record()), inbox));
    h.clear();
    h.open(
        Token::new(43),
        Watchable::Jig(c::Subject::Tasks {
            query: c::TaskQuery { parts: skein_lib::List::with_capacity(0), ..fixtures::part_query() },
            window: 2,
        }),
    );
    let (pending, query) = h.opening();
    h.stream_record(&fixtures::jig_delivery(&w::DeliveryValue::Tasks(jig_client_test_records::tasks_record()), query));
    let previous = h.link.stream_name().expect("named stream");
    let exchanges = h.link.in_flight();
    h.clear();
    h.link.step(Time::ZERO, Event::StreamResume, &mut h.out);
    h.link.settle(&mut h.out);
    assert!(h.out.is_empty(), "resume is inert with no rest");
    h.link.step(Time::ZERO, Event::StreamLetGo, &mut h.out);
    h.link.settle(&mut h.out);
    assert_eq!(h.out.pop(), Some(Request::Fact { fact: Fact::StreamResting }));
    assert!(h.out.is_empty(), "no transport work or watch terminals");
    assert_eq!(h.link.in_flight(), exchanges, "transport credit waits for its terminal");
    assert_eq!(h.link.next_deadline(), None);
    h.link.step(Time::ZERO, Event::Lost { exchange: pending }, &mut h.out);
    h.link.step(Time::ZERO, Event::StreamLetGo, &mut h.out);
    h.link.step(Time::ZERO, Event::StreamGone, &mut h.out);
    let later = Time::ZERO.saturating_add(fixtures::HEARTBEAT.saturating_mul(5));
    h.link.fire(later, &mut h.out);
    h.link.settle(&mut h.out);
    assert!(h.out.is_empty(), "a stale attempt and old timer have no effect");
    h.link.step(later, Event::StreamResume, &mut h.out);
    h.link.settle(&mut h.out);
    assert!(h.has(&Request::OpenStream { credential: None, version: w::VERSION, replaces: Some(previous) }));
    assert_eq!(h.out.len(), 1);
    assert!(h.link.next_deadline().unwrap() > later);
}
