use core::engine::{self, Engine, Peer as EnginePeer, party};
use jig_client_protocol_wire as w;
use jig_client_protocol_wire::Record as _;
use jig_domain_core as core;
use jig_domain_core::test_access;
use jig_engine_clients_world::fixtures::{self, Peer};
use skein_lib::{Duration, Env, List, Queue, Reader, Writer};

fn step_party(engine: &mut Engine, env: &Env<core::Limits>, input: party::In) -> Queue<core::Request> {
    let mut out = Queue::uncapped();
    engine::step(engine, env, core::Event::Party(input), &mut out);
    out
}
fn streaming() -> (Peer, [u8; 16]) {
    let mut peer = Peer::signed_in(&fixtures::settings(), fixtures::FIRST_SIGN_IN);
    let stream = peer.open_stream();
    (peer, stream)
}
fn watched() -> (Peer, [u8; 16], skein_lib::Token) {
    let (mut peer, stream) = streaming();
    let watcher = peer.open_watch(stream, &fixtures::me_subject());
    (peer, stream, watcher)
}
#[test]
fn a_late_delivery_after_stream_loss_settles_the_core() {
    let (mut peer, stream, watcher) = watched();
    peer.cut_stream(stream);
    let before = peer.stream_bytes(stream).len();
    peer.release_delivery(watcher, fixtures::me_document(7));
    assert_eq!(peer.taken(watcher), 1);
    assert_eq!(peer.stream_bytes(stream).len(), before);
}
#[test]
fn a_wait_and_three_reads_keep_independent_streams_with_four_exchanges_free() {
    let mut limits = jig_protocol_config_fixtures::small();
    for (name, value) in [
        (b"clients.streams".as_slice(), 8),
        (b"clients.exchanges", 12),
        (b"clients_http.streams", 8),
        (b"clients_http.calls", 12),
    ] {
        jig_protocol_config::overrides::apply(&mut limits, name, value).expect("stream override");
    }
    let mut server = fixtures::server_limits();
    server.connections = 12;
    let mut http = fixtures::http_limits();
    http.streams = limits.clients_http.streams;
    http.calls = limits.clients_http.calls;
    let mut peer = Peer::signed_in_with_server_bounds(
        &fixtures::settings(),
        fixtures::FIRST_SIGN_IN,
        limits.clients,
        http,
        server,
    );
    let wait = peer.open_stream();
    let waiting = peer.open_watch(wait, &fixtures::me_subject());
    let reads = [peer.open_stream(), peer.open_stream(), peer.open_stream()];
    let watches = reads.map(|stream| peer.open_watch(stream, &fixtures::me_subject()));
    for ((stream, watcher), name) in reads.into_iter().zip(watches).zip(2..=4) {
        peer.release_delivery(watcher, fixtures::me_document(7));
        assert_eq!(peer.taken(watcher), 1);
        assert_eq!(peer.events(stream), vec![hello(stream), frame(name, 7)]);
    }
    assert_eq!(peer.taken(waiting), 0, "the wait remains open beside all three reads");
    peer.release_delivery(waiting, fixtures::me_document(7));
    assert_eq!(peer.taken(waiting), 1);
}
#[test]
fn two_streams_of_one_sign_in_each_open_with_their_own_names() {
    let (mut peer, first) = streaming();
    let second = peer.open_stream();
    assert_ne!(first, second);
    assert_eq!(peer.events(first), vec![hello(first)]);
    assert_eq!(peer.events(second), vec![hello(second)]);
}
#[test]
fn a_third_stream_on_the_small_profile_is_refused_full() {
    let (mut peer, first) = streaming();
    let second = peer.open_stream();
    let third = peer.request_stream();
    let (status, body) = peer.response(third);
    assert_eq!(status, Some(409));
    let small = jig_protocol_config_fixtures::small();
    let full = w::StreamsFull::decode(&w::CEILINGS, &mut Reader::new(body)).expect("full record");
    assert_eq!((&full.bound), &w::StreamBound::Transport);
    assert_eq!(full.size, small.clients_http.streams);
    assert_eq!(full.size, 2);
    assert_eq!(peer.events(first), vec![hello(first)]);
    assert_eq!(peer.events(second), vec![hello(second)]);
}
#[test]
fn the_component_stream_bound_is_also_refused_full() {
    let mut peer = Peer::signed_in_with_bounds(
        &fixtures::settings(),
        fixtures::FIRST_SIGN_IN,
        fixtures::limits(),
        jig_protocol_engine_clients_http::Limits { streams: 3, ..fixtures::http_limits() },
    );
    let first = peer.open_stream();
    let second = peer.open_stream();
    let third = peer.request_stream();
    let (status, body) = peer.response(third);
    assert_eq!(status, Some(409));
    let full = w::StreamsFull::decode(&w::CEILINGS, &mut Reader::new(body)).expect("full record");
    assert_eq!((&full.bound), &w::StreamBound::Component);
    assert_eq!(full.size, 2);
    assert_eq!(peer.events(first), vec![hello(first)]);
    assert_eq!(peer.events(second), vec![hello(second)]);
}
#[test]
fn a_stream_opens_with_its_hello() {
    let (peer, stream) = streaming();
    assert_ne!(stream, [0; 16]);
    assert_eq!(peer.events(stream), vec![hello(stream)]);
}
#[test]
fn a_me_watch_opens_on_the_small_profile() {
    let (mut engine, env, sign_in) = fixtures::signed_small_engine();
    let settings = jig_protocol_engine_clients::Settings { rows: env.limits.documents.rows, ..fixtures::settings() };
    let mut peer = Peer::signed_in(&settings, sign_in);
    let stream = peer.open_stream();
    let (exchange, event) = peer.request_watch_event(stream, &fixtures::me_subject());
    let core::engine::party::In::Watch { watcher, window, .. } = &event else { panic!("frame watch") };
    assert_eq!(window.rows, 4, "Small");
    let watcher = *watcher;
    let mut out = step_party(&mut engine, &env, event);
    let mut delivered = false;
    while let Some(request) = out.pop() {
        if let core::Request::Held(EnginePeer::Party(party::Out::Delivery { document, .. })) = request {
            peer.event(jig_protocol_engine_clients::Event::Admitted { watcher });
            peer.event(jig_protocol_engine_clients::Event::Delivery { watcher, document });
            delivered = true;
        }
    }
    assert!(delivered, "Small core admits and constructs the frame");
    assert_eq!(
        w::OpenAnswer::decode(&fixtures::limits().wire, &mut Reader::new(peer.answered(exchange).expect("answer"))),
        Ok(w::OpenAnswer::Admitted),
        "Small"
    );
}
#[test]
fn an_equal_task_document_is_taken_without_a_stream_record() {
    use jig_core_kit::stories::instructions;
    let mut engine = instructions::world(181);
    let task = engine.assigned.as_ref().expect("assigned task").task;
    let mut document = instructions::task_document(&mut engine, task, 70_001);
    document.llm = None; // This peer has no model catalogue for the fixture task.
    let subject = w::Subject::Task(w::SubjectTask { task });
    let (mut peer, stream) = streaming();
    let watcher = peer.open_watch(stream, &subject);
    peer.release_delivery(watcher, core::documents::Document::Task(Box::new(document.clone())));
    let events = peer.events(stream);
    let [w::StreamEvent::Hello(_), w::StreamEvent::Delivery(first)] = events.as_slice() else {
        panic!("first whole document: {events:?}");
    };
    assert_eq!(first.digest, document_digest(Some(&subject), &first.document.record));
    peer.stop_reading(stream);
    peer.release_delivery(watcher, core::documents::Document::Task(Box::new(document.clone())));
    assert_eq!(peer.taken(watcher), 2, "equal counts as taken immediately, even without a reader");
    assert_eq!(peer.events(stream), events);

    let mut changed = document;
    changed.spec_revision += 1;
    peer.release_delivery(watcher, core::documents::Document::Task(Box::new(changed)));
    peer.read_all(stream);
    let events = peer.events(stream);
    let [w::StreamEvent::Hello(_), w::StreamEvent::Delivery(original), w::StreamEvent::Delivery(changed)] =
        events.as_slice()
    else {
        panic!("exactly two whole task documents");
    };
    assert_eq!(original, first);
    assert_ne!(changed.digest, first.digest);
    assert_eq!(changed.digest, document_digest(Some(&subject), &changed.document.record));
    assert_eq!(peer.taken(watcher), 3);
}

#[test]
fn a_query_sends_an_advanced_ended_mark_with_the_same_rows() {
    let (mut peer, stream) = streaming();
    let query = w::TaskQuery {
        project: Some(1),
        requester: None,
        root: None,
        parent: None,
        label: None,
        phase: None,
        executor: None,
        tracked: None,
        work_roots: false,
        order: w::QueryOrder::Number,
        parts: List::with_capacity(0),
    };
    let watcher = peer.open_watch(stream, &w::Subject::Tasks(w::SubjectTasks { query, window: 2 }));
    let Some(core::documents::Watched::Query { query }) = peer.requested_subject().cloned() else {
        panic!("the core received a query");
    };
    for ended_mark in [1, 2] {
        peer.release_delivery(
            watcher,
            core::documents::Document::Lines(core::documents::Lines {
                query: query.clone(),
                lines: List::with_capacity(0),
                next: None,
                ended_mark,
                live_tail: None,
            }),
        );
    }
    let events = peer.events(stream);
    let [w::StreamEvent::Hello(_), w::StreamEvent::Delivery(first), w::StreamEvent::Delivery(second)] =
        events.as_slice()
    else {
        panic!("two whole query documents");
    };
    assert_ne!(first.digest, second.digest);
    for (delivery, mark) in [(first, 1), (second, 2)] {
        let w::DeliveryValue::Tasks(tasks) =
            w::DeliveryValue::decode(&w::CEILINGS, &mut Reader::new(&delivery.document.record)).expect("task query")
        else {
            panic!("task query document");
        };
        assert!(tasks.rows.is_empty());
        assert_eq!(tasks.ended_mark, mark);
    }
    assert_eq!(peer.taken(watcher), 2);
}

fn document_digest(subject: Option<&w::Subject>, record: &[u8]) -> [u8; 32] {
    let mut bytes = w::LAYOUT.to_vec();
    if let Some(subject) = subject {
        let subject = w::Owned {
            owner: w::Owner::Jig,
            version: w::VERSION,
            record: subject.encode(&w::CEILINGS).expect("subject bytes"),
        };
        bytes.extend_from_slice(&subject.encode(&w::CEILINGS).expect("subject envelope"));
    }
    bytes.extend_from_slice(record);
    skein_lib::sha256::digest(&bytes)
}

#[test]
fn a_slow_reader_gets_the_next_delivery_only_after_the_last() {
    let (mut peer, stream, watcher) = watched();
    peer.stop_reading(stream);
    peer.release_delivery(watcher, fixtures::me_document(7));
    peer.release_delivery(watcher, fixtures::me_document(8));
    peer.release_delivery(watcher, fixtures::me_document(9));
    assert_eq!(peer.taken(watcher), 0);
    assert_eq!(peer.events(stream).len(), 1);
    peer.read_all(stream);
    assert_eq!(peer.taken(watcher), 2);
    assert_eq!(peer.events(stream), vec![hello(stream), frame(1, 7), frame(1, 9)]);
}
#[test]
fn a_delivery_is_marked_taken_only_once_written() {
    let (mut peer, stream, watcher) = watched();
    peer.stop_reading(stream);
    peer.release_delivery(watcher, fixtures::me_document(7));
    assert_eq!(peer.taken(watcher), 0);
    peer.read_all(stream);
    assert_eq!(peer.taken(watcher), 1);
    peer.read_all(stream);
    assert_eq!(peer.taken(watcher), 1);
}
#[test]
fn a_stream_cut_mid_event_ends_its_watches() {
    let (mut peer, stream, watcher) = watched();
    let before = peer.stream_bytes(stream).len();
    peer.read_one_piece(stream);
    peer.release_delivery(watcher, fixtures::me_document(7));
    assert_eq!(peer.events(stream).len(), 1);
    assert_eq!(peer.taken(watcher), 0);
    let prefix = peer.stream_bytes(stream).len();
    assert!(prefix > before);
    peer.cut_stream(stream);
    assert!(peer.unwatched(watcher));
    assert_eq!(peer.stream_bytes(stream).len(), prefix);
}
#[test]
fn a_silent_stream_carries_a_heartbeat_comment() {
    let (mut peer, stream) = streaming();
    let before = peer.stream_bytes(stream).len();
    peer.advance_time(Duration::from_secs(4));
    assert_eq!(peer.stream_bytes(stream).len(), before);
    peer.advance_time(Duration::from_secs(1));
    assert_eq!(&peer.stream_bytes(stream)[before..], b":\n\n");
    assert_eq!(peer.events(stream).len(), 1);
}
#[test]
fn run_text_leaves_without_waiting_for_a_commit() {
    let (mut peer, stream) = streaming();
    let subject = w::Subject::Run(w::SubjectRun { task: 7, turn: None, offset: 0 });
    let watcher = peer.open_watch(stream, &subject);
    peer.release_text(watcher);
    assert_eq!(peer.text_taken(watcher), 1);
    assert_eq!(peer.events(stream), vec![hello(stream), text(1)]);
}
#[test]
fn a_watch_refused_in_its_step_is_answered_refused() {
    let (mut peer, stream) = streaming();
    let (exchange, watcher) = peer.request_watch(stream, &fixtures::me_subject());
    peer.refuse_watch(watcher, core::WatchRefusal::NotAllowed);
    let expected = w::OpenAnswer::Refused(w::OpenAnswerRefused { why: w::WatchRefusal::NotAllowed });
    assert_eq!(
        w::OpenAnswer::decode(&fixtures::limits().wire, &mut Reader::new(peer.answered(exchange).expect("answer"))),
        Ok(expected)
    );
    assert_eq!(peer.events(stream).len(), 1);
}

#[test]
fn me_after_restart_belongs_to_the_signed_in_party() {
    let mut peer = Peer::signed_in(&fixtures::settings(), fixtures::FIRST_SIGN_IN);
    peer.restart(&fixtures::settings());
    let stream = peer.open_stream();
    let watcher = peer.open_watch(stream, &fixtures::me_subject());
    assert_eq!(peer.requested_subject(), Some(&core::documents::Watched::Frame));
    peer.release_current_frame(watcher);
    assert_eq!(peer.events(stream), vec![hello(stream), frame(1, 7)]);
    assert_eq!(peer.taken(watcher), 1);
}
fn hello(stream: [u8; 16]) -> w::StreamEvent {
    let mut served = List::with_capacity(1);
    served
        .push(w::Served {
            owner: w::Owner::Jig,
            first: jig_client_protocol_wire::VERSION,
            last: jig_client_protocol_wire::VERSION,
        })
        .expect("one range");
    w::StreamEvent::Hello(w::Hello { stream, served, heartbeat: Duration::from_secs(5) })
}
fn frame(watch: u64, needs: u32) -> w::StreamEvent {
    let mut frame = jig_client_test_records::frame_record();
    frame.needs_total = needs;
    let value = w::DeliveryValue::Me(frame);
    let mut record = Writer::new(skein_lib::length::usize_of(
        value.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture"),
    ));
    value.write(&jig_client_protocol_wire::CEILINGS, &mut record).expect("literal frame bytes");
    let document =
        w::Owned { owner: w::Owner::Jig, version: jig_client_protocol_wire::VERSION, record: record.finish() };
    let subject = (watch != 0).then_some(w::Subject::Me);
    let digest = document_digest(subject.as_ref(), &document.record);
    w::StreamEvent::Delivery(w::Delivery { watch, document, digest })
}
fn text(watch: u64) -> w::StreamEvent {
    w::StreamEvent::Text(w::StreamText { watch, value: jig_client_test_records::run_text_record() })
}

#[test]
fn a_gone_terminal_stream_withdraws_its_offer_and_ends_its_login() {
    use jig_domain_accounts as accounts;
    use jig_domain_people as people;
    use skein_lib::{ReplyTo, Token};
    let (mut engine, env, sign_in) = fixtures::signed_small_engine();
    let core = test_access::core_mut(&mut engine);
    let party = core.people.person(sign_in, env.now, env.wall).expect("signed party");
    core.accounts = accounts::Domain::new(
        &env.limits.accounts,
        accounts::Providers {
            providers: Box::new([accounts::Provider {
                number: 1,
                name: b"Anthropic".as_slice().into(),
                signed_in_plan: false,
                manage_usage: None,
                list: None,
                offers: accounts::Offers {
                    sign_in: false,
                    key: false,
                    programs: Box::new([b"claude_code".as_slice().into()]),
                },
            }]),
        },
    );
    let mut out = skein_lib::Queue::uncapped();
    core::engine::step(&mut engine, &env, core::Event::Account(accounts::Event::Want), &mut out);
    drop(out);
    let mut peer = Peer::signed_in(&fixtures::settings(), sign_in);
    let stream = peer.open_stream();
    let subject = w::Subject::Terminal(w::SubjectTerminal { terminal: 7 });
    let (_, event) = peer.request_watch_event(stream, &subject);
    let core::engine::party::In::Watch { watcher, .. } = &event else { panic!("terminal watch") };
    let watcher = *watcher;
    let mut out = step_party(&mut engine, &env, event);
    while let Some(request) = out.pop() {
        if let core::Request::Held(EnginePeer::Party(party::Out::Delivery { document, .. })) = request {
            peer.event(jig_protocol_engine_clients::Event::Admitted { watcher });
            peer.event(jig_protocol_engine_clients::Event::Delivery { watcher, document });
        }
    }
    assert_eq!(test_access::core(&engine).accounts.terminal_count(party), 1);
    while let Some(event) = peer.take_party() {
        drop(step_party(&mut engine, &env, event));
    }
    let ask = |key, change| core::engine::party::In::Act {
        act: Box::new(jig_domain_contract::ops::Act::one(
            jig_domain_contract::ops::Actor::Party { reply: ReplyTo::new(Token::new(77)), sign_in, key: [key; 16] },
            jig_domain_contract::requests::ApplicationScope::Own,
            jig_domain_contract::ops::Op::AccountChange { holder: people::AccountHolder::Own, change },
        )),
        carrying: None,
        models: Box::new([]),
    };
    let mut out = step_party(
        &mut engine,
        &env,
        ask(41, people::AccountChange::LoginProgram { provider: 1, name: b"work".as_slice().into() }),
    );
    assert!(out.iter().any(|request| matches!(
        request,
        core::Request::Held(EnginePeer::Party(party::Out::Reply {
            reply: people::Reply::Outcome(people::Outcome::AccountLoginAsked { number: 1 }),
            ..
        }))
    )));
    assert!(test_access::core(&engine).accounts.lending(party).is_some());
    peer.cut_stream(stream);
    let mut unwatch = false;
    while let Some(event) = peer.take_party() {
        if matches!(&event, core::engine::party::In::Unwatch { watcher: found } if *found == watcher) {
            unwatch = true;
        }
        drop(step_party(&mut engine, &env, event));
    }
    assert!(unwatch, "stream loss reaches the core even with a delivery outstanding");
    assert_eq!(test_access::core(&engine).accounts.terminal_count(party), 0);
    assert_eq!(test_access::core(&engine).accounts.lending(party), None);
    assert_eq!(
        test_access::core(&engine).accounts.lent_end(party),
        Some(accounts::LentEnd { number: 1, end: accounts::LoginEnd::NotFinished { exit: None } })
    );
    out = step_party(
        &mut engine,
        &env,
        ask(42, people::AccountChange::LoginEnded { number: 1, exit: people::LoginExit::Exited { code: 0 } }),
    );
    assert!(out.iter().any(|request| matches!(
        request,
        core::Request::Held(EnginePeer::Party(party::Out::Reply {
            reply: people::Reply::Outcome(people::Outcome::Refused(people::Refused {
                at: None,
                why: people::Why::Refusal(people::Refusal::NotLending)
            })),
            ..
        }))
    )));
}

fn opening_me(peer: &mut Peer) -> (skein_lib::Token, skein_lib::Token) {
    let socket =
        peer.request_stream_target(format!("/jig/v1/stream?version={}", jig_client_protocol_wire::VERSION).as_bytes());
    let core::engine::party::In::Watch { watcher, sign_in, subject, .. } =
        peer.take_party().expect("stream's me watch")
    else {
        panic!("me watch");
    };
    assert_eq!(sign_in, fixtures::FIRST_SIGN_IN);
    assert_eq!(subject, core::documents::Watched::Frame);
    (socket, watcher)
}
fn opened_me(peer: &mut Peer) -> ([u8; 16], skein_lib::Token) {
    let (socket, watcher) = opening_me(peer);
    peer.event(jig_protocol_engine_clients::Event::Admitted { watcher });
    peer.release_delivery(watcher, fixtures::me_document(7));
    (peer.remember_stream(socket), watcher)
}
#[test]
fn a_served_stream_opens_with_me_and_delivers_its_later_values() {
    let mut peer = Peer::signed_in(&fixtures::settings(), fixtures::FIRST_SIGN_IN);
    let (stream, watcher) = opened_me(&mut peer);
    let events = peer.events(stream);
    let [w::StreamEvent::Opened(opened)] = events.as_slice() else {
        panic!("Opened first");
    };
    assert_eq!(w::StreamEvent::Hello(opened.hello.clone()), hello(stream));
    assert_eq!((&opened.me.owner), &w::Owner::Jig);
    assert_eq!(opened.me.version, jig_client_protocol_wire::VERSION);
    let w::DeliveryValue::Me(me) =
        w::DeliveryValue::decode(&w::CEILINGS, &mut Reader::new(opened.me.record.as_ref())).expect("me record")
    else {
        panic!("me document");
    };
    assert_eq!(me.party.number, fixtures::FIRST_PERSON);
    assert_eq!(me.needs_total, 7);
    peer.release_delivery(watcher, fixtures::me_document(7));
    assert_eq!(peer.events(stream), events, "an equal me is not sent again after Opened");
    assert_eq!(peer.taken(watcher), 2);
    peer.release_delivery(watcher, fixtures::me_document(8));
    assert_eq!(peer.events(stream).last(), Some(&frame(0, 8)));
    assert_eq!(peer.taken(watcher), 3);
}
#[test]
fn an_unserved_or_absent_version_keeps_the_hello_alone_and_watch_zero_free() {
    for target in [b"/jig/v1/stream".as_slice(), b"/jig/v1/stream?version=27"] {
        let mut peer = Peer::signed_in(&fixtures::settings(), fixtures::FIRST_SIGN_IN);
        let socket = peer.request_stream_target(target);
        let stream = peer.remember_stream(socket);
        assert_eq!(peer.stream_records(socket), vec![hello(stream)]);
        assert!(peer.take_party().is_none(), "no implicit me watch");
        let watcher = peer.open_watch(stream, &fixtures::me_subject());
        peer.release_delivery(watcher, fixtures::me_document(7));
        assert_eq!(peer.events(stream).last(), Some(&frame(1, 7)));
    }
}
#[test]
fn a_stream_query_is_exactly_one_decimal_u32_version() {
    for query in ["abc", "", "-1", "+28", "4294967296", "28&version=38", "28&other=1"] {
        let mut peer = Peer::signed_in(&fixtures::settings(), fixtures::FIRST_SIGN_IN);
        let target = format!("/jig/v1/stream?version={query}");
        let socket = peer.request_stream_target(target.as_bytes());
        assert_eq!(peer.response(socket), (Some(400), b"".as_slice()), "{query}");
        assert!(peer.take_party().is_none());
    }
    let mut peer = Peer::signed_in(&fixtures::settings(), fixtures::FIRST_SIGN_IN);
    let socket = peer.request_stream_target(b"/jig/v1/stream?other=28");
    assert_eq!(peer.response(socket), (Some(400), b"".as_slice()));
    let socket = peer.request_stream_target(b"/jig/v1/stream?version=4294967295");
    assert!(matches!(peer.stream_records(socket).as_slice(), [w::StreamEvent::Hello(_)]));
}
#[test]
fn a_served_stream_writes_nothing_until_me_and_heartbeats_start_there() {
    let mut peer = Peer::signed_in(&fixtures::settings(), fixtures::FIRST_SIGN_IN);
    let (socket, watcher) = opening_me(&mut peer);
    peer.event(jig_protocol_engine_clients::Event::Admitted { watcher });
    peer.advance_time(Duration::from_secs(10));
    assert_eq!(peer.response(socket), (None, b"".as_slice()), "not even HTTP headers before me");
    peer.release_delivery(watcher, fixtures::me_document(7));
    let stream = peer.remember_stream(socket);
    let before = peer.stream_bytes(stream).len();
    peer.advance_time(Duration::from_secs(4));
    assert_eq!(peer.stream_bytes(stream).len(), before);
    peer.advance_time(Duration::from_secs(1));
    assert_eq!(&peer.stream_bytes(stream)[before..], b":\n\n");
}
#[test]
fn a_sign_in_ended_before_opened_is_an_http_401() {
    let mut peer = Peer::signed_in(&fixtures::settings(), fixtures::FIRST_SIGN_IN);
    let (socket, watcher) = opening_me(&mut peer);
    peer.event(jig_protocol_engine_clients::Event::SignInEnded { sign_in: fixtures::FIRST_SIGN_IN });
    assert_eq!(peer.response(socket), (Some(401), b"".as_slice()));
    assert!(peer.unwatched(watcher));
}
#[test]
fn a_served_stream_takes_one_watch_of_the_small_stream_room() {
    let mut peer = Peer::signed_in(&fixtures::settings(), fixtures::FIRST_SIGN_IN);
    let (stream, _) = opened_me(&mut peer);
    while peer.take_party().is_some() {}
    for _ in 1..fixtures::limits().watches_per_stream {
        peer.open_watch(stream, &fixtures::me_subject());
    }
    // Use the public HTTP route directly: the refused opening emits no core event.
    let subject = w::Subject::Me;
    let mut record = Writer::new(
        subject
            .measure(&jig_client_protocol_wire::CEILINGS)
            .expect("bounded fixture")
            .try_into()
            .expect("literal stream record"),
    );
    subject.write(&jig_client_protocol_wire::CEILINGS, &mut record).expect("literal stream record");
    let subject =
        w::Owned { owner: w::Owner::Jig, version: jig_client_protocol_wire::VERSION, record: record.finish() };
    let open = w::Open { stream, watch: 99, subject, holds: None };
    let mut bytes = Writer::new(
        open.measure(&jig_client_protocol_wire::CEILINGS)
            .expect("bounded fixture")
            .try_into()
            .expect("literal stream record"),
    );
    open.write(&jig_client_protocol_wire::CEILINGS, &mut bytes).expect("literal stream record");
    let exchange = peer.post_signed(b"/jig/v1/watch", bytes.finish());
    let answer = w::OpenAnswer::decode(&w::CEILINGS, &mut Reader::new(peer.answered(exchange).expect("refused")))
        .expect("literal stream record");
    assert!(matches!(answer, w::OpenAnswer::Refused(why) if why.why == w::WatchRefusal::Busy));
}

#[test]
fn a_stream_refused_me_by_the_full_small_party_room_is_an_empty_409() {
    let (mut engine, env, sign_in) = fixtures::signed_small_engine();
    let small = jig_protocol_config_fixtures::small();
    for name in 0..small.core.views.watchers_per_party {
        drop(step_party(
            &mut engine,
            &env,
            party::In::Watch {
                watcher: skein_lib::Token::new(u64::from(name) + 1000),
                sign_in,
                subject: core::documents::Watched::Frame,
                window: core::documents::Window { rows: 4, after: None },
            },
        ));
    }
    let mut peer = Peer::signed_in(&fixtures::settings(), sign_in);
    let socket =
        peer.request_stream_target(format!("/jig/v1/stream?version={}", jig_client_protocol_wire::VERSION).as_bytes());
    let event = peer.take_party().expect("stream watch");
    let mut out = step_party(&mut engine, &env, event);
    let Some(core::Request::Now(EnginePeer::Party(party::Out::WatchRefused { watcher, why }))) = out.pop() else {
        panic!("party room refusal");
    };
    assert_eq!(why, core::WatchRefusal::Busy);
    peer.refuse_watch(watcher, why);
    assert_eq!(peer.response(socket), (Some(409), b"".as_slice()));
}
