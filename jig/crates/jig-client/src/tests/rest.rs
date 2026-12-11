use super::fixtures::{self, Client, PROJECT, TASK};
use crate::{Event, Latest, Link, Request, State, Streamed, Told, Watchable, contract as c};
use jig_client_protocol_wire::{self as w, Record as _};
use jig_client_test_records as records;
use skein_lib::{Duration, List, Time};

const INBOX: crate::Handle = crate::Handle { number: 4, ..TASK };
const QUERY: crate::Handle = crate::Handle { number: 5, ..TASK };
const HANDLES: [crate::Handle; 3] = [TASK, INBOX, QUERY];

fn query() -> Watchable {
    Watchable::Jig(c::Subject::Tasks {
        query: c::TaskQuery {
            project: Some(PROJECT),
            requester: None,
            root: None,
            parent: None,
            label: None,
            phase: None,
            executor: None,
            tracked: Some(true),
            work_roots: false,
            order: c::QueryOrder::Priority,
            parts: List::with_capacity(0),
        },
        window: 2,
    })
}

fn live() -> Client {
    let mut client = Client::signed_in();
    for (handle, subject, value) in [
        (TASK, fixtures::task(), w::DeliveryValue::Task(Box::new(records::task_record()))),
        (
            INBOX,
            Watchable::Jig(c::Subject::Inbox { project: None, window: 2, parts: List::with_capacity(0) }),
            w::DeliveryValue::Inbox(records::owner_inbox_record()),
        ),
        (QUERY, query(), w::DeliveryValue::Tasks(records::tasks_record())),
    ] {
        client.step(Event::Watch { handle, subject });
        let watch = client.opened_watch();
        let exchange = client.exchange();
        let message = w::OpenAnswer::Admitted.encode(&w::CEILINGS).unwrap();
        client.step(Event::Reply { exchange, message });
        let record = value.encode(&w::CEILINGS).unwrap();
        let document = w::Owned { owner: w::Owner::Jig, version: w::VERSION, record };
        client.stream(fixtures::event(&w::StreamEvent::Delivery(w::Delivery { watch, document, digest: [8; 32] })));
        assert_eq!(client.machine.document(handle).unwrap().state, State::Live);
    }
    client
}

fn documents(client: &Client) -> [Latest; 3] {
    HANDLES.map(|handle| client.machine.document(handle).unwrap().latest.unwrap().clone())
}

fn stream_opens(client: &Client) -> usize {
    let mut opens = 0_usize;
    for request in client.requests() {
        if let Request::OpenStream { .. } = request {
            opens = opens.saturating_add(1);
        }
    }
    opens
}

#[test]
fn an_expected_restart_retries_the_stream_once_before_backoff() {
    fn retry(client: &mut Client) -> u32 {
        client.out.clear();
        client.machine.stream_gone_retry_now(
            Time::ZERO,
            skein_lib::Wall::EPOCH,
            crate::PromptRetry::Stream,
            &mut client.out,
        );
        client.machine.settle(Time::ZERO, skein_lib::Wall::EPOCH, &mut client.out);
        let mut opens = 0_u32;
        for request in &client.out {
            if let Request::OpenStream { .. } = request {
                opens = opens.checked_add(1).expect("bounded requests");
            }
        }
        opens
    }

    let mut client = live();
    assert_eq!(retry(&mut client), 1, "the first reconnect is prompt");
    assert_eq!(retry(&mut client), 0, "an unsuccessful reconnect backs off");
    assert!(client.machine.next_deadline().expect("retry is scheduled") > Time::ZERO);
}

#[test]
fn letting_go_and_firing_past_four_heartbeats_is_silent() {
    let mut client = live();
    let held = documents(&client);
    client.step(Event::StreamLetGo);
    assert_eq!(client.requests(), [], "let-go is not a drop");
    assert_eq!(client.machine.next_deadline(), None, "no silence or backoff");
    client.fire(Time::ZERO.saturating_add(Duration::from_secs(1)));
    assert_eq!(client.requests(), []);
    assert_eq!(client.machine.link().state, Link::Live);
    assert_eq!(documents(&client), held);
    for handle in HANDLES {
        assert_eq!(client.machine.document(handle).unwrap().state, State::Live);
    }
}

#[test]
fn a_resumed_stream_that_never_says_hello_drops_each_watch_and_backs_off() {
    for silence in [false, true] {
        let mut client = live();
        let held = documents(&client);
        client.step(Event::StreamLetGo);
        client.step(Event::StreamResume);
        let [Request::OpenStream { .. }] = client.requests() else {
            panic!("resume opens once: {:?}", client.requests())
        };
        assert_eq!(client.machine.link().state, Link::Live);
        let failed = if silence {
            let twice = Time::ZERO.saturating_add(Duration::from_millis(200));
            client.fire(twice);
            assert_eq!(client.requests(), [], "silence must exceed twice the heartbeat");
            let expired = twice.saturating_add(Duration::from_nanos(1));
            client.fire(expired);
            expired
        } else {
            client.step(Event::StreamGone);
            Time::ZERO
        };
        assert_eq!(client.machine.link().state, Link::Offline);
        assert_eq!(documents(&client), held);
        for handle in HANDLES {
            assert_eq!(client.machine.document(handle).unwrap().state, State::Behind);
            assert!(client.requests().contains(&Request::Told { told: Told::Changed { handle } }));
        }
        assert_eq!(stream_opens(&client), 0);
        let retry = failed.saturating_add(Duration::from_millis(10));
        client.fire(retry);
        assert_eq!(stream_opens(&client), 1);
        client.step_at(retry, Event::Streamed { message: Streamed::Record(fixtures::hello(w::VERSION)) });
        assert_eq!(client.machine.link().state, Link::Live);
        let mut batches = 0_u32;
        for request in client.requests() {
            if let Request::Exchange { message: crate::Message::Batch(_), .. } = request {
                batches = batches.saturating_add(1);
            }
        }
        assert_eq!(batches, 1);
    }
}

#[test]
fn a_resumed_hello_with_a_different_jig_layout_is_out_of_date() {
    let mut client = live();
    client.step(Event::StreamLetGo);
    client.step(Event::StreamResume);
    let bytes = fixtures::hello(w::VERSION);
    let w::StreamEvent::Opened(mut opened) =
        w::StreamEvent::decode(&w::CEILINGS, &mut skein_lib::Reader::new(&bytes)).unwrap()
    else {
        panic!("fixture hello")
    };
    opened.layouts.get_mut(0).unwrap().layout = [6; 32];
    client.stream(fixtures::event(&w::StreamEvent::Opened(opened)));
    assert_eq!(client.machine.link().state, Link::OutOfDate);
    assert!(client.machine.next_deadline().is_none());
    for handle in HANDLES {
        assert_eq!(client.machine.document(handle).unwrap().state, State::Ended);
        assert!(
            client.requests().contains(&Request::Told { told: Told::Ended { handle, why: crate::Why::NotServed } })
        );
    }
    for request in client.requests() {
        if let Request::Exchange { .. } = request {
            panic!("no watch exchange for an unsupported layout");
        }
    }
}

#[test]
fn letting_go_without_a_stream_does_not_make_one_resumable() {
    let mut client = Client::new();
    client.step(Event::StreamLetGo);
    assert_eq!(client.requests(), []);
    client.step(Event::StreamResume);
    assert_eq!(client.requests(), []);
    assert_eq!(client.machine.next_deadline(), None);
    assert_eq!(client.machine.link().state, Link::SignedOut);
}
