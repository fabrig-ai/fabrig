use super::{
    fixtures::{self, CREDENTIAL, Client, NEW_CREDENTIAL, SERVICE_CREDENTIAL, STOP, TASK},
    *,
};
use jig_client_protocol_wire as w;
use skein_lib::{Duration, Time};
const FIRST_BACKOFF: Duration = Duration::from_millis(10);
const LEAST_BACKOFF: Duration = Duration::from_millis(5);

#[test]
fn a_watch_asked_before_signing_in_opens_once_signed_in() {
    let mut c = Client::new();
    c.step(Event::Watch { handle: ME, subject: Watchable::Jig(contract::Subject::Me) });
    assert_eq!((c.requests()).len(), 0);
    c.step(Event::Watch { handle: TASK, subject: task() });
    assert_eq!((c.requests()).len(), 0);
    c.step(Event::SignIn { with: With::Held(fixtures::credential(&CREDENTIAL)) });
    let [
        Request::Told { told },
        Request::OpenStream { credential, version: jig_client_protocol_wire::VERSION, replaces: None },
    ] = c.requests()
    else {
        panic!("starting with held credential: {:?}", c.requests());
    };
    assert_eq!(*told, Told::Link { link: Link::Starting });
    assert_eq!(credential, &Some(fixtures::credential(&CREDENTIAL)));
    c.stream(fixtures::hello(jig_client_protocol_wire::VERSION));
    assert_eq!(c.requests.len(), 4, "implicit me also makes the link live and answers its handle");
    let mut saved = None;
    let mut opening = None;
    for request in c.requests() {
        if let Request::Save { records } = request {
            assert!(saved.replace(records).is_none());
        }
        if let Request::Exchange { credential, message: Message::Watch(bytes), .. } = request {
            assert!(opening.replace((credential, bytes)).is_none());
        }
    }
    let records = saved.expect("hello saves its stream");
    assert_eq!(records.len(), 1);
    assert_eq!(records.as_slice().first().unwrap().key.as_ref(), STREAM_KEY);
    let (credential, bytes) = opening.expect("one held task opening, me is implicit");
    let open = w::Open::decode(&w::CEILINGS, &mut skein_lib::Reader::new(bytes)).unwrap();
    assert_ne!(open.watch, 0);
    assert_eq!(credential, &Some(fixtures::credential(&CREDENTIAL)));
    assert_eq!(c.machine.link().state, Link::Live);
}

#[test]
fn signed_out_ends_each_handle_once_and_parks_each_request() {
    for terminal in fixtures::SIGNING_TERMINALS {
        let mut c = Client::narrow_signed_in();
        c.step(Event::Watch { handle: TASK, subject: task() });
        let opening = c.exchange();
        let watch = c.opened_watch();
        c.step(Event::Send { name: None, key: STOP, request: fixtures::stop() });
        c.step(Event::Stored);
        let request = c.exchange();
        c.step(Event::Read { handle: ME, read: Readable::Jig(contract::Read::Project { project: PROJECT }) });
        let read = c.exchange();
        c.signed_out_by(terminal, &fixtures::SigningExchanges { request, read, opening, watch });
        assert_eq!(fixtures::ended(c.requests()).as_slice(), &[(TASK, Why::SignedOut)], "{terminal:?}");
        assert_eq!(fixtures::pages(c.requests()).as_slice(), &[(ME, signed_out_page())], "{terminal:?}");
        assert_eq!(c.machine.link().state, Link::SignedOut, "{terminal:?}");
        assert_eq!(c.machine.link().party, None, "{terminal:?}");
        assert_eq!(c.machine.link().credential, None, "{terminal:?}");
        assert_eq!(c.machine.pending(STOP).unwrap().progress, Progress::Parked, "{terminal:?}");
        assert_eq!(c.machine.document(TASK).unwrap().state, State::Ended, "{terminal:?}");
        c.step(Event::Reply { exchange: request, message: fixtures::answer(&w::KeyedAnswer::SignedOut) });
        assert!(c.requests().is_empty(), "{terminal:?}");
        c.step(Event::Reply { exchange: read, message: fixtures::unknown_read() });
        assert!(c.requests().is_empty(), "{terminal:?}");
    }
}
#[test]
fn a_lost_sign_out_keeps_the_credential_and_says_so() {
    let mut c = Client::signed_in();
    c.step(Event::Watch { handle: TASK, subject: task() });
    c.step(Event::SignOut);
    c.step(Event::Lost { exchange: c.exchange() });
    assert_eq!(c.machine.link().state, Link::Live);
    assert_eq!(c.machine.link().credential, Some(&fixtures::credential(&CREDENTIAL)));
    assert!(c.machine.link().sign_out_lost);
    assert_eq!(fixtures::ended(c.requests()).as_slice(), &[]);
    assert_eq!(c.machine.document(TASK).unwrap().state, State::Opening);
}
#[test]
fn an_earlier_sign_in_s_sign_out_answer_is_dropped() {
    let mut c = Client::signed_in();
    c.step(Event::SignOut);
    let exchange = c.exchange();
    c.step(Event::SignIn { with: With::Held(fixtures::credential(&NEW_CREDENTIAL)) });
    c.stream(fixtures::hello(jig_client_protocol_wire::VERSION));
    c.step(Event::Reply { exchange, message: fixtures::sign_out_answer(&w::SignOutAnswer::SignedOut) });
    assert_eq!(c.machine.link().state, Link::Live);
    assert_eq!(c.machine.link().credential, Some(&fixtures::credential(&NEW_CREDENTIAL)));
    assert!(!c.machine.link().sign_out_lost);
}
#[test]
fn a_service_signs_in_with_its_credential_as_the_message_s() {
    let mut c = Client::new();
    c.step(Event::SignIn { with: With::Service(fixtures::credential(&SERVICE_CREDENTIAL)) });
    let [Request::Exchange { exchange, credential, message }] = c.requests() else {
        panic!("one service sign-in: {:?}", c.requests());
    };
    assert_eq!(message, &Message::SignInService);
    assert_eq!(credential, &Some(fixtures::credential(&SERVICE_CREDENTIAL)));
    let exchange = *exchange;
    c.step(Event::Reply { exchange, message: fixtures::signed_in(&NEW_CREDENTIAL) });
    let [
        Request::Told { told },
        Request::OpenStream { credential, version: jig_client_protocol_wire::VERSION, replaces: None },
    ] = c.requests()
    else {
        panic!("starting with new credential: {:?}", c.requests());
    };
    assert_eq!(*told, Told::Link { link: Link::Starting });
    assert_eq!(credential, &Some(fixtures::credential(&NEW_CREDENTIAL)));
}
#[test]
fn under_transport_exchanges_carry_no_credential() {
    let mut c = Client::new();
    c.step(Event::SignIn { with: With::Transport });
    let [
        Request::Told { told },
        Request::OpenStream { credential, version: jig_client_protocol_wire::VERSION, replaces: None },
    ] = c.requests()
    else {
        panic!("starting with transport credential: {:?}", c.requests());
    };
    assert_eq!(*told, Told::Link { link: Link::Starting });
    assert_eq!(credential, &None);
    c.stream(fixtures::hello(jig_client_protocol_wire::VERSION));
    c.step(Event::Watch { handle: TASK, subject: task() });
    let [Request::Exchange { credential, .. }] = c.requests() else {
        panic!("one watch exchange: {:?}", c.requests());
    };
    assert_eq!(credential, &None);
    assert_eq!(c.machine.link().credential, None);
}
#[test]
fn a_held_credential_never_reaches_the_small_store() {
    let mut c = Client::signed_in();
    c.step(Event::Send { name: None, key: STOP, request: fixtures::stop() });
    let records = fixtures::saved(c.requests());
    assert_eq!(records.len(), 1);
    for record in &records {
        for bytes in record.key.windows(CREDENTIAL.len()) {
            assert_ne!(bytes, CREDENTIAL);
        }
        for bytes in record.bytes.windows(CREDENTIAL.len()) {
            assert_ne!(bytes, CREDENTIAL);
        }
    }
}
#[test]
fn signing_out_again_after_a_lost_sign_out_is_answered_signed_out() {
    let mut c = Client::signed_in();
    c.step(Event::SignOut);
    c.step(Event::Lost { exchange: c.exchange() });
    assert!(c.machine.link().sign_out_lost);
    c.step(Event::SignOut);
    assert!(!c.machine.link().sign_out_lost);
    c.step(Event::Reply { exchange: c.exchange(), message: fixtures::sign_out_answer(&w::SignOutAnswer::SignedOut) });
    assert_eq!(c.machine.link().state, Link::SignedOut);
    assert_eq!(c.machine.link().credential, None);
    assert!(!c.machine.link().sign_out_lost);
}
#[test]
fn a_sign_out_answered_not_ready_did_not_reach_the_engine() {
    let mut c = Client::signed_in();
    c.step(Event::SignOut);
    c.step(Event::Reply { exchange: c.exchange(), message: fixtures::sign_out_answer(&w::SignOutAnswer::NotReady) });
    assert_eq!(c.machine.link().state, Link::Live);
    assert_eq!(c.machine.link().credential, Some(&fixtures::credential(&CREDENTIAL)));
    assert!(c.machine.link().sign_out_lost);
}
#[test]
fn a_service_s_sign_in_answered_not_ready_is_sent_again_after_its_backoff() {
    let mut c = Client::new();
    c.step(Event::SignIn { with: With::Service(fixtures::credential(&SERVICE_CREDENTIAL)) });
    let first = c.exchange();
    c.step(Event::Reply { exchange: first, message: fixtures::sign_in_answer(&w::SignInAnswer::NotReady) });
    assert_eq!((c.requests()).len(), 0);
    let until = c.machine.next_deadline().unwrap();
    assert!(until >= Time::ZERO.saturating_add(LEAST_BACKOFF));
    assert!(until <= Time::ZERO.saturating_add(FIRST_BACKOFF));
    c.fire(until);
    let [Request::Exchange { exchange, credential, message }] = c.requests() else {
        panic!("one service retry: {:?}", c.requests());
    };
    assert_ne!(*exchange, first);
    assert_eq!(message, &Message::SignInService);
    assert_eq!(credential, &Some(fixtures::credential(&SERVICE_CREDENTIAL)));
}

#[test]
fn a_link_sign_in_answered_not_ready_retries_until_signed_in() {
    // fixtures::domain_limits: first 10 ms, doubling to most 80 ms, then capped.
    const BACKOFF_SPANS_MS: [u64; 5] = [10, 20, 40, 80, 80];
    for held in [None, Some(fixtures::credential(&CREDENTIAL))] {
        let mut c = Client::new();
        c.step(Event::SignIn {
            with: With::Link { secret: fixtures::credential(&NEW_CREDENTIAL), held: held.clone() },
        });
        let [Request::Exchange { exchange, message, .. }] = c.requests() else {
            panic!("one link sign-in: {:?}", c.requests());
        };
        let mut previous = *exchange;
        let Message::SignInLink(bytes) = message else {
            panic!("link sign-in message: {message:?}");
        };
        let expected_message = Message::SignInLink(bytes.clone());
        let mut now = Time::ZERO;
        let mut jittered = false;
        for span_ms in BACKOFF_SPANS_MS {
            c.step_at(
                now,
                Event::Reply { exchange: previous, message: fixtures::sign_in_answer(&w::SignInAnswer::NotReady) },
            );
            assert_eq!(c.machine.link().not_signed_in, Some(NotSignedIn::NotReady));
            if now == Time::ZERO {
                assert_link_told(&c);
            } else {
                assert_eq!((c.requests()).len(), 0);
            }
            let until = c.machine.next_deadline().expect("not-ready link sign-in schedules a retry");
            let delay = until.saturating_since(now);
            assert!(delay >= Duration::from_millis(span_ms / 2));
            assert!(delay <= Duration::from_millis(span_ms));
            jittered |= delay < Duration::from_millis(span_ms);
            c.fire(Time::from_nanos(until.as_nanos() - 1));
            assert!(c.requests().is_empty(), "no sign-in before its backoff");
            c.fire(until);
            let [Request::Exchange { exchange, credential, message }] = c.requests() else {
                panic!("one link retry: {:?}", c.requests());
            };
            assert_ne!(*exchange, previous);
            assert_eq!(message, &expected_message);
            assert_eq!(credential, &held);
            previous = *exchange;
            now = until;
        }
        assert!(jittered, "the seeded backoff jitters within its span");
        c.step_at(now, Event::Reply { exchange: previous, message: fixtures::signed_in(&NEW_CREDENTIAL) });
        assert_eq!(c.machine.link().not_signed_in, None);
        assert_eq!(c.machine.link().state, Link::Starting);
        assert_eq!(c.machine.link().credential, Some(&fixtures::credential(&NEW_CREDENTIAL)));
        let mut opened = false;
        for request in c.requests() {
            if let Request::OpenStream { credential, version: jig_client_protocol_wire::VERSION, replaces: None } =
                request
            {
                assert_eq!(credential, &Some(fixtures::credential(&NEW_CREDENTIAL)));
                opened = true;
            }
        }
        assert!(opened, "successful sign-in opens its stream");
    }
}

#[test]
fn a_busy_sign_in_retries_until_the_engine_signs_in() {
    // fixtures::domain_limits: first 10 ms, doubling to most 80 ms, then capped.
    const BACKOFF_SPANS_MS: [u64; 5] = [10, 20, 40, 80, 80];
    for (with, notice) in [
        (link_attempt(), Some(NotSignedIn::Busy)),
        (
            With::Link { secret: fixtures::credential(&NEW_CREDENTIAL), held: Some(fixtures::credential(&CREDENTIAL)) },
            Some(NotSignedIn::Busy),
        ),
        (With::Service(fixtures::credential(&SERVICE_CREDENTIAL)), None),
    ] {
        let mut c = Client::new();
        c.step(Event::SignIn { with });
        let initial = core::mem::replace(&mut c.requests, skein_lib::List::with_capacity(0));
        let Some(Request::Exchange { exchange, credential, message }) = initial.into_boxed().into_iter().next() else {
            panic!("sign-in exchange");
        };
        let mut previous = exchange;
        let mut now = Time::ZERO;
        let mut jittered = false;
        for span_ms in BACKOFF_SPANS_MS {
            c.step_at(
                now,
                Event::Reply { exchange: previous, message: fixtures::sign_in_answer(&w::SignInAnswer::Busy) },
            );
            assert_eq!(c.machine.link().not_signed_in, notice);
            if now == Time::ZERO && notice.is_some() {
                assert_link_told(&c);
            } else {
                assert_eq!((c.requests()).len(), 0);
            }
            let until = c.machine.next_deadline().expect("busy sign-in schedules a retry");
            let delay = until.saturating_since(now);
            assert!(delay >= Duration::from_millis(span_ms / 2));
            assert!(delay <= Duration::from_millis(span_ms));
            jittered |= delay < Duration::from_millis(span_ms);
            c.fire(Time::from_nanos(until.as_nanos() - 1));
            assert!(c.requests().is_empty(), "busy sign-in waits for its backoff");
            c.fire(until);
            let [Request::Exchange { exchange, credential: sent_credential, message: sent_message }] = c.requests()
            else {
                panic!("one busy sign-in retry: {:?}", c.requests());
            };
            assert_ne!(*exchange, previous);
            assert_eq!(sent_credential, &credential);
            assert_eq!(sent_message, &message);
            previous = *exchange;
            now = until;
        }
        assert!(jittered, "busy sign-in uses jittered backoff");
        c.step_at(now, Event::Reply { exchange: previous, message: fixtures::signed_in(&NEW_CREDENTIAL) });
        assert_eq!(c.machine.link().not_signed_in, None);
        assert_eq!(c.machine.link().state, Link::Starting);
        assert_eq!(c.machine.link().credential, Some(&fixtures::credential(&NEW_CREDENTIAL)));
    }
}

#[test]
fn a_lost_sign_in_is_sent_again_then_signs_in() {
    // The native test transport's exchange deadline is one second.
    const EXCHANGE_DEADLINE: Duration = Duration::from_secs(1);
    for with in [
        link_attempt(),
        With::Link { secret: fixtures::credential(&NEW_CREDENTIAL), held: Some(fixtures::credential(&CREDENTIAL)) },
        With::Service(fixtures::credential(&SERVICE_CREDENTIAL)),
    ] {
        let mut c = Client::new();
        c.machine.step(Time::ZERO, skein_lib::Wall::EPOCH, Event::SignIn { with }, &mut c.out);
        c.machine.settle(Time::ZERO, skein_lib::Wall::EPOCH, &mut c.out);
        let Some(Request::Exchange { exchange: first, credential, message }) = c.out.pop() else {
            panic!("initial sign-in exchange");
        };
        let lost_at = Time::ZERO.saturating_add(EXCHANGE_DEADLINE);
        c.step_at(lost_at, Event::Lost { exchange: first });
        assert_eq!((c.requests()).len(), 0);
        let until = c.machine.next_deadline().expect("lost sign-in schedules a retry");
        assert!(until >= lost_at.saturating_add(LEAST_BACKOFF));
        assert!(until <= lost_at.saturating_add(FIRST_BACKOFF));
        c.fire(Time::from_nanos(until.as_nanos() - 1));
        assert!(c.requests().is_empty(), "lost sign-in waits for its backoff");
        c.fire(until);
        let [Request::Exchange { exchange, credential: sent_credential, message: sent_message }] = c.requests() else {
            panic!("one lost sign-in retry: {:?}", c.requests());
        };
        assert_ne!(*exchange, first);
        assert_eq!(sent_credential, &credential);
        assert_eq!(sent_message, &message);
        let exchange = *exchange;
        c.step_at(until, Event::Reply { exchange, message: fixtures::signed_in(&NEW_CREDENTIAL) });
        assert_eq!(c.machine.link().state, Link::Starting);
        assert_eq!(c.machine.link().credential, Some(&fixtures::credential(&NEW_CREDENTIAL)));
        assert!(!c.machine.link().sign_out_lost);
    }
}

#[test]
fn a_sign_out_that_did_not_reach_the_engine_tells_the_link() {
    let mut c = Client::signed_in();
    c.step(Event::SignOut);
    c.step(Event::Lost { exchange: c.exchange() });
    let mut links = skein_lib::List::with_capacity(1);
    for request in c.requests() {
        match request {
            Request::Told { told: Told::Link { link } } => links.push(*link).unwrap(),
            Request::Exchange { .. }
            | Request::OpenStream { .. }
            | Request::AskedLink(_)
            | Request::Approval(_)
            | Request::Authorized(_)
            | Request::ServiceCredential { .. }
            | Request::CloseStream
            | Request::Save { .. }
            | Request::Erase { .. }
            | Request::Told { .. } => {}
        }
    }
    assert_eq!(links.as_slice(), &[Link::Live]);
    assert!(c.machine.link().sign_out_lost);
}

const MADE_PARTY: u64 = 7;
const CREDENTIALS_PER_REPLY: u32 = 1;
#[test]
fn the_link_s_service_credential_leaves_once_as_a_host_duty() {
    let mut c = Client::signed_in();
    c.step(Event::Send { name: None, key: STOP, request: fixtures::stop() });
    c.step(Event::Stored);
    let exchange = c.exchange();
    let reply = service_answer();
    c.step(Event::Reply { exchange, message: reply.clone() });
    let mut credentials = skein_lib::List::with_capacity(CREDENTIALS_PER_REPLY);
    for request in c.requests() {
        match request {
            Request::ServiceCredential { party, credential } => credentials.push((*party, credential.clone())).unwrap(),
            Request::Exchange { .. }
            | Request::OpenStream { .. }
            | Request::CloseStream
            | Request::Save { .. }
            | Request::Erase { .. }
            | Request::Told { .. }
            | Request::AskedLink(_)
            | Request::Approval(_)
            | Request::Authorized(_) => {}
        }
    }
    assert_eq!(credentials.as_slice(), &[(MADE_PARTY, fixtures::credential(&SERVICE_CREDENTIAL))]);
    c.step(Event::Reply { exchange, message: reply });
    assert_eq!((c.requests()).len(), 0);
}
fn service_answer() -> Box<[u8]> {
    let service = w::MadeService { party: MADE_PARTY, credential: fixtures::credential(&SERVICE_CREDENTIAL) };
    let made = w::OutcomeMade { what: w::Made::Service(service) };
    let done = w::Done { outcome: w::Outcome::Made(made) };
    let value = w::Final::Done(done);
    let mut bytes = skein_lib::Writer::new(
        usize::try_from(value.measure(&jig_client_protocol_wire::CEILINGS).expect("bounded fixture")).unwrap(),
    );
    value.write(&jig_client_protocol_wire::CEILINGS, &mut bytes).unwrap();
    let owned = w::Owned { owner: w::Owner::Jig, version: jig_client_protocol_wire::VERSION, record: bytes.finish() };
    fixtures::answer(&w::KeyedAnswer::FinalAnswer(owned))
}

fn signed_out_page() -> Readout {
    Readout::Jig(contract::ReadResult::None(contract::ReadNone::SignedOut))
}
fn unknown_page() -> Readout {
    Readout::Jig(contract::ReadResult::None(contract::ReadNone::Unknown))
}
fn assert_no_read_exchange(c: &Client) {
    for request in c.requests() {
        if let Request::Exchange { message: Message::Read(_) | Message::Batch(_), .. } = request {
            panic!("unexpected read replay: {request:?}");
        }
    }
}
fn assert_read_credential(c: &Client, expected: Option<&skein_lib::Secret>) {
    let [Request::Exchange { credential, message: Message::Read(_), .. }] = c.requests() else {
        panic!("one read exchange: {:?}", c.requests());
    };
    assert_eq!(credential.as_ref(), expected);
}
fn replacement_survives_old_terminals(c: &mut Client, old: &[skein_lib::Token]) {
    assert_no_read_exchange(c);
    c.stream(fixtures::hello(jig_client_protocol_wire::VERSION));
    assert_no_read_exchange(c);
    assert!(fixtures::pages(c.requests()).is_empty());

    c.step(Event::Stored);
    assert_no_read_exchange(c);
    let replacement = c.read(TASK);
    assert!(!old.contains(&replacement));
    assert_read_credential(c, c.machine.link().credential);
    for exchange in old {
        c.step(Event::Reply { exchange: *exchange, message: fixtures::unknown_read() });
        assert_eq!((c.requests()).len(), 0);
        c.step(Event::Lost { exchange: *exchange });
        assert_eq!((c.requests()).len(), 0);
    }
    c.step(Event::Reply { exchange: replacement, message: fixtures::unknown_read() });
    assert_eq!(c.requests(), &[Request::Told { told: Told::Page { handle: TASK, page: unknown_page() } }]);
    c.step(Event::Lost { exchange: replacement });
    assert_eq!((c.requests()).len(), 0);
}

#[test]
fn held_and_transport_installation_end_reads_even_before_first_sign_in() {
    for already_signed_in in [false, true] {
        for with in [With::Held(fixtures::credential(&NEW_CREDENTIAL)), With::Transport] {
            let mut c = Client::new();
            let reads: &[_] = if already_signed_in {
                c.sign_in();
                &[c.read(TASK), c.read(ME)]
            } else {
                // Before the first sign-in there is no stream to judge these reads.
                for handle in [TASK, ME] {
                    c.step(Event::Read { handle, read: Readable::Jig(contract::Read::Project { project: PROJECT }) });
                    assert_no_read_exchange(&c);
                }
                &[]
            };
            let expected_credential = match &with {
                With::Held(credential) => Some(credential.clone()),
                With::Transport => None,
                With::Approval { .. } | With::Link { .. } | With::Service(_) => unreachable!("immediate installation"),
            };
            c.step(Event::SignIn { with });
            assert_eq!(fixtures::pages(c.requests()).as_slice(), &[(TASK, signed_out_page()), (ME, signed_out_page())]);
            assert_eq!(c.machine.link().credential, expected_credential.as_ref());
            replacement_survives_old_terminals(&mut c, reads);
        }
    }
}

fn exchanging_sign_ins() -> [With; 2] {
    [
        With::Link { secret: fixtures::credential(&CREDENTIAL), held: None },
        With::Service(fixtures::credential(&SERVICE_CREDENTIAL)),
    ]
}
fn reads_across_sign_in_exchange(with: With) -> (Client, skein_lib::Token, [skein_lib::Token; 2]) {
    let mut c = Client::signed_in();
    let before = c.read(TASK);
    c.step(Event::SignIn { with });
    let signing = c.exchange();
    let during = c.read(ME);
    assert_read_credential(&c, Some(&fixtures::credential(&CREDENTIAL)));
    (c, signing, [before, during])
}

#[test]
fn successful_exchange_cancels_reads_from_before_and_during_sign_in() {
    for with in exchanging_sign_ins() {
        let (mut c, signing, reads) = reads_across_sign_in_exchange(with);
        c.step(Event::Reply { exchange: signing, message: fixtures::signed_in(&NEW_CREDENTIAL) });
        assert_eq!(fixtures::pages(c.requests()).as_slice(), &[(TASK, signed_out_page()), (ME, signed_out_page())]);
        assert_eq!(c.machine.link().credential, Some(&fixtures::credential(&NEW_CREDENTIAL)));
        replacement_survives_old_terminals(&mut c, &reads);
    }
}

#[test]
fn read_responses_before_successful_installation_are_the_only_pages() {
    for with in exchanging_sign_ins() {
        let (mut c, signing, reads) = reads_across_sign_in_exchange(with);
        for (handle, exchange) in [TASK, ME].into_iter().zip(reads) {
            c.step(Event::Reply { exchange, message: fixtures::unknown_read() });
            assert_eq!(c.requests(), &[Request::Told { told: Told::Page { handle, page: unknown_page() } }]);
        }
        c.step(Event::Reply { exchange: signing, message: fixtures::signed_in(&NEW_CREDENTIAL) });
        assert!(fixtures::pages(c.requests()).is_empty());
        assert_no_read_exchange(&c);
        assert_eq!(c.machine.link().credential, Some(&fixtures::credential(&NEW_CREDENTIAL)));
    }
}

#[test]
fn sign_in_without_installation_leaves_old_reads_eligible() {
    // Malformed, refused, not ready, and lost all install no credential.
    for with in exchanging_sign_ins() {
        for result in [
            Some(Box::<[u8]>::from([])),
            Some(fixtures::sign_in_answer(&w::SignInAnswer::Refused)),
            Some(fixtures::sign_in_answer(&w::SignInAnswer::NotReady)),
            None,
        ] {
            let (mut c, signing, reads) = reads_across_sign_in_exchange(match &with {
                With::Link { secret, held } => With::Link { secret: secret.clone(), held: held.clone() },
                With::Service(credential) => With::Service(credential.clone()),
                With::Approval { secret, grant } => With::Approval { secret: secret.clone(), grant: grant.clone() },
                With::Held(_) | With::Transport => unreachable!("exchange sign-in"),
            });
            let event = match result {
                Some(message) => Event::Reply { exchange: signing, message },
                None => Event::Lost { exchange: signing },
            };
            c.step(event);
            assert!(fixtures::pages(c.requests()).is_empty());
            assert_eq!(c.machine.link().credential, Some(&fixtures::credential(&CREDENTIAL)));
            for (handle, exchange) in [TASK, ME].into_iter().zip(reads) {
                c.step(Event::Reply { exchange, message: fixtures::unknown_read() });
                assert_eq!(c.requests(), &[Request::Told { told: Told::Page { handle, page: unknown_page() } }]);
            }
        }
    }
}

#[test]
fn a_signed_out_read_visibly_ends_itself_and_other_reads_once() {
    let mut c = Client::signed_in();
    let request = c.read(TASK);
    let read = c.read(ME);
    c.step(Event::Reply { exchange: read, message: fixtures::read_none(w::ReadNone::SignedOut) });
    assert_eq!(fixtures::pages(c.requests()).as_slice(), &[(TASK, signed_out_page()), (ME, signed_out_page())]);
    assert_eq!(c.machine.link().state, Link::SignedOut);
    for exchange in [request, read] {
        c.step(Event::Reply { exchange, message: fixtures::unknown_read() });
        assert_eq!((c.requests()).len(), 0);
        c.step(Event::Lost { exchange });
        assert_eq!((c.requests()).len(), 0);
    }
}

// Exceeds the domain fixture's output allowance without a reads term, with no watch handles.
const INDEPENDENT_READS: u32 = 64;
#[test]
fn independent_reads_refuse_cancel_once_and_reuse_room() {
    let limits = Limits {
        domain: DomainLimits { handles: 0, watches: 1, reads: INDEPENDENT_READS, ..fixtures::domain_limits() },
        exchanges: INDEPENDENT_READS + 1, // Send every admitted read while reserving one credit for keyed requests.
    };
    let mut c = Client::with_limits(limits, skein_lib::List::with_capacity(0));
    c.sign_in();
    let mut exchanges = skein_lib::List::with_capacity(INDEPENDENT_READS);
    let mut expected = skein_lib::List::with_capacity(INDEPENDENT_READS);
    for number in 0..u64::from(INDEPENDENT_READS) {
        let handle = Handle { asker: Asker::JIG, number };
        let exchange = c.read(handle);
        exchanges.push(exchange).expect("bounded reads");
        expected.push((handle, signed_out_page())).unwrap();
    }
    let extra = Handle { asker: Asker::JIG, number: u64::from(INDEPENDENT_READS) };
    c.step(Event::Read { handle: extra, read: Readable::Jig(contract::Read::Project { project: PROJECT }) });
    assert_eq!(fixtures::pages(c.requests()).as_slice(), &[(extra, Readout::Limit)]);
    c.step(Event::SignIn { with: With::Held(fixtures::credential(&NEW_CREDENTIAL)) });
    assert_eq!(fixtures::pages(c.requests()).as_slice(), expected.as_slice());
    assert_no_read_exchange(&c);
    c.step(Event::Read { handle: TASK, read: Readable::Jig(contract::Read::Project { project: PROJECT }) });
    assert_no_read_exchange(&c);
    c.stream(fixtures::hello(w::VERSION));
    assert_no_read_exchange(&c);
    c.step(Event::Lost { exchange: *exchanges.as_slice().first().expect("old HTTP read") });
    assert_read_credential(&c, Some(&fixtures::credential(&NEW_CREDENTIAL)));
}

fn link_attempt() -> With {
    With::Link { secret: skein_lib::Secret::new(Box::new([3; 32])), held: None }
}
fn full_sign_in_answer() -> w::SignInAnswer {
    w::SignInAnswer::Full(w::SignInsFull { sign_ins: 2, earliest: 400, link_until: 300 })
}
fn assert_link_told(c: &Client) {
    let mut told = false;
    for request in c.requests() {
        if let Request::Told { told: Told::Link { .. } } = request {
            told = true;
        }
    }
    assert!(told);
}

#[test]
fn each_link_retry_answer_is_visible_and_told_until_the_next_sign_in() {
    for (answer, why, backoff) in [
        (w::SignInAnswer::LinkUsed, NotSignedIn::LinkUsed, None),
        (w::SignInAnswer::LinkExpired, NotSignedIn::LinkExpired, None),
        (w::SignInAnswer::LinkUnknown, NotSignedIn::LinkUnknown, None),
        (w::SignInAnswer::NotReady, NotSignedIn::NotReady, Some((LEAST_BACKOFF, FIRST_BACKOFF))),
        (w::SignInAnswer::Busy, NotSignedIn::Busy, Some((LEAST_BACKOFF, FIRST_BACKOFF))),
        (
            full_sign_in_answer(),
            NotSignedIn::Full {
                sign_ins: 2,
                earliest: skein_lib::Wall::from_nanos(400),
                link_until: skein_lib::Wall::from_nanos(300),
            },
            None,
        ),
    ] {
        let mut c = Client::new();
        c.step(Event::SignIn { with: link_attempt() });
        c.step(Event::Reply { exchange: c.exchange(), message: fixtures::sign_in_answer(&answer) });
        assert_eq!(c.machine.link().not_signed_in, Some(why));
        assert!(c.machine.link().credential.is_none());
        assert_link_told(&c);
        match backoff {
            Some((least, most)) => {
                let until = c.machine.next_deadline().expect("retryable link sign-in is sent again");
                assert!(until >= Time::ZERO.saturating_add(least));
                assert!(until <= Time::ZERO.saturating_add(most));
            }
            None => assert!(c.machine.next_deadline().is_none(), "link never retries itself"),
        }
        c.step(Event::SignIn { with: link_attempt() });
        let exchange = c.exchange();
        assert!(c.machine.next_deadline().is_none(), "new sign-in cancels the scheduled send-again");
        assert_eq!(c.machine.link().not_signed_in, None);
        assert_link_told(&c);
        c.fire(Time::ZERO.saturating_add(FIRST_BACKOFF));
        assert!(c.requests().is_empty(), "the cancelled sign-in is not sent again");
        c.step(Event::Reply { exchange, message: fixtures::signed_in(&NEW_CREDENTIAL) });
        assert_eq!(c.machine.link().not_signed_in, None);
        assert_eq!(c.machine.link().credential, Some(&fixtures::credential(&NEW_CREDENTIAL)));
        assert_link_told(&c);
    }
}

#[test]
fn a_service_s_busy_sign_in_retries_and_full_does_not() {
    for (answer, backoff) in
        [(w::SignInAnswer::Busy, Some((LEAST_BACKOFF, FIRST_BACKOFF))), (full_sign_in_answer(), None)]
    {
        let mut c = Client::new();
        c.step(Event::SignIn { with: With::Service(fixtures::credential(&SERVICE_CREDENTIAL)) });
        c.step(Event::Reply { exchange: c.exchange(), message: fixtures::sign_in_answer(&answer) });
        assert_eq!(c.machine.link().not_signed_in, None);
        assert!(c.machine.link().credential.is_none());
        match backoff {
            Some((least, most)) => {
                let until = c.machine.next_deadline().expect("busy service sign-in is sent again");
                assert!(until >= Time::ZERO.saturating_add(least));
                assert!(until <= Time::ZERO.saturating_add(most));
                c.fire(until);
                let [Request::Exchange { credential, message: Message::SignInService, .. }] = c.requests() else {
                    panic!("one service sign-in retry: {:?}", c.requests());
                };
                assert_eq!(credential, &Some(fixtures::credential(&SERVICE_CREDENTIAL)));
            }
            None => {
                assert!(c.machine.next_deadline().is_none());
                c.fire(Time::from_nanos(u64::MAX));
                assert_eq!((c.requests()).len(), 0);
            }
        }
    }
}

#[test]
fn a_waiting_take_is_sent_again_each_second_until_it_ends() {
    use super::approval::{take_answer, taking};
    for (answer, why) in [
        (
            w::ApprovalSignInAnswer::SignedIn(w::SignedIn {
                token: Some(fixtures::credential(&NEW_CREDENTIAL)),
                party: PARTY,
                expires: 300,
            }),
            None,
        ),
        (w::ApprovalSignInAnswer::Refused, Some(NotSignedIn::Approval(Taking::Refused))),
        (w::ApprovalSignInAnswer::Expired, Some(NotSignedIn::Approval(Taking::Expired))),
        (w::ApprovalSignInAnswer::Used, Some(NotSignedIn::Approval(Taking::Used))),
        (w::ApprovalSignInAnswer::Unknown, Some(NotSignedIn::Approval(Taking::Unknown))),
        (
            w::ApprovalSignInAnswer::Full(w::ApprovalFull { sign_ins: 2, earliest: 400, until: 300 }),
            Some(NotSignedIn::Full {
                sign_ins: 2,
                earliest: skein_lib::Wall::from_nanos(400),
                link_until: skein_lib::Wall::from_nanos(300),
            }),
        ),
    ] {
        let mut c = Client::new();
        c.step(Event::SignIn { with: taking() });
        let [Request::Exchange { message: Message::SignInApproval(body), credential: None, .. }] = c.requests() else {
            panic!("take with no credential")
        };
        let body = body.clone();
        let mut now = Time::ZERO;
        for _ in 0_u8..2 {
            c.step_at(
                now,
                Event::Reply { exchange: c.exchange(), message: take_answer(&w::ApprovalSignInAnswer::Waiting) },
            );
            assert_eq!(c.machine.link().not_signed_in, Some(NotSignedIn::Approval(Taking::Waiting)));
            if now == Time::ZERO {
                assert_link_told(&c);
            }
            let until = now.saturating_add(Duration::from_secs(1));
            assert_eq!(c.machine.next_deadline(), Some(until));
            c.fire(Time::from_nanos(until.as_nanos() - 1));
            assert_eq!((c.requests()).len(), 0);
            c.fire(until);
            let [Request::Exchange { message, credential, .. }] = c.requests() else { panic!("one repeated take") };
            assert_eq!(message, &Message::SignInApproval(body.clone()));
            assert_eq!(credential, &None);
            now = until;
        }
        c.step_at(now, Event::Reply { exchange: c.exchange(), message: take_answer(&answer) });
        assert_eq!(c.machine.link().not_signed_in, why);
        assert_link_told(&c);
        if why.is_none() {
            assert_eq!(c.machine.link().credential, Some(&fixtures::credential(&NEW_CREDENTIAL)));
            assert_eq!(c.machine.link().state, Link::Starting);
        } else {
            assert_eq!(c.machine.next_deadline(), None);
            c.fire(now.saturating_add(APPROVAL_AGAIN));
            assert!(c.requests().is_empty(), "terminal answer drops the take");
        }
    }
}
#[test]
fn another_sign_in_or_sign_out_stops_a_take_and_its_late_answer() {
    use super::approval::{take_answer, taking};
    for sign_out in [false, true] {
        for waiting in [false, true] {
            for late in [
                w::ApprovalSignInAnswer::Waiting,
                w::ApprovalSignInAnswer::SignedIn(w::SignedIn {
                    token: Some(fixtures::credential(&NEW_CREDENTIAL)),
                    party: PARTY,
                    expires: 300,
                }),
            ] {
                let mut c = Client::new();
                c.step(Event::SignIn { with: taking() });
                let exchange = c.exchange();
                if waiting {
                    c.step(Event::Reply { exchange, message: take_answer(&w::ApprovalSignInAnswer::Waiting) });
                }
                c.step(if sign_out { Event::SignOut } else { Event::SignIn { with: With::Transport } });
                let state = c.machine.link().state;
                c.step(Event::Reply { exchange, message: take_answer(&late) });
                assert_eq!(c.machine.link().credential, None, "a cancelled take cannot install a late credential");
                assert_eq!(c.machine.link().state, state);
                c.fire(Time::ZERO.saturating_add(APPROVAL_AGAIN));
                for request in c.requests() {
                    if let Request::Exchange { message: Message::SignInApproval(_), .. } = request {
                        panic!("a cancelled take is not sent again");
                    }
                }
            }
        }
    }
}
#[test]
fn a_take_not_ready_busy_or_lost_uses_the_existing_backoff() {
    use super::approval::{take_answer, taking};
    for (answer, why) in [
        (Some(w::ApprovalSignInAnswer::NotReady), Some(NotSignedIn::NotReady)),
        (Some(w::ApprovalSignInAnswer::Busy), Some(NotSignedIn::Busy)),
        (None, Some(NotSignedIn::Busy)),
    ] {
        let mut c = Client::new();
        c.step(Event::SignIn { with: taking() });
        let exchange = c.exchange();
        c.step(match answer {
            Some(answer) => Event::Reply { exchange, message: take_answer(&answer) },
            None => Event::Lost { exchange },
        });
        assert_eq!(c.machine.link().not_signed_in, why);
        let until = c.machine.next_deadline().unwrap();
        assert!(until >= Time::ZERO.saturating_add(LEAST_BACKOFF));
        assert!(until <= Time::ZERO.saturating_add(FIRST_BACKOFF));
        c.fire(until);
        let [Request::Exchange { message: Message::SignInApproval(_), credential: None, .. }] = c.requests() else {
            panic!("retry take")
        };
        c.step_at(
            until,
            Event::Reply { exchange: c.exchange(), message: take_answer(&w::ApprovalSignInAnswer::Waiting) },
        );
        assert_eq!(c.machine.next_deadline(), Some(until.saturating_add(Duration::from_secs(1))));
    }
}
