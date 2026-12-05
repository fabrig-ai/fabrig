use crate::*;
use alloc::boxed::Box;
use skein_lib::{Env, List, Queue, Time, Token, Wall};
const LIMITS: Limits =
    Limits { runs: 2, watchers: 4, watchers_per_party: 2, subjects_per_change: 4, text_bytes: 16, facts: 32 };
fn drive(domain: &mut Domain, event: Event) -> Box<[Request]> {
    let mut out = Queue::uncapped();
    step(domain, &Env { now: Time::ZERO, wall: Wall::EPOCH, limits: LIMITS }, event, &mut out);
    let mut requests = List::with_capacity(out.len());
    for _ in 0..out.len() {
        requests.push(out.pop().expect("output count")).expect("bounded output");
    }
    requests.into_boxed()
}
fn watch(domain: &mut Domain, watcher: u64, party: u64) -> Box<[Request]> {
    drive(
        domain,
        Event::Watch {
            watcher: Token::new(watcher),
            party: Token::new(party),
            subject: Token::new(7),
            window: Window { rows: 10, after: None },
            follow: None,
        },
    )
}
fn ready(domain: &mut Domain, watcher: u64) {
    assert_eq!(
        drive(domain, Event::Made { watcher: Token::new(watcher), outcome: Made::Ready }),
        Box::<[Request]>::from([Request::Deliver { watcher: Token::new(watcher) }])
    );
}
fn change(domain: &mut Domain) -> Box<[Request]> {
    let mut subjects = List::with_capacity(1);
    subjects.push(Token::new(7)).expect("one subject");
    drive(domain, Event::Changed { subjects })
}
#[test]
fn ten_changes_in_flight_make_one_next_delivery() {
    let mut domain = Domain::new(&LIMITS);
    assert_eq!(watch(&mut domain, 1, 1).len(), 2);
    ready(&mut domain, 1);
    for _ in 0_u32..10 {
        assert!(change(&mut domain).is_empty());
    }
    assert_eq!(drive(&mut domain, Event::Delivered { watcher: Token::new(1) }).len(), 1);
    ready(&mut domain, 1);
    assert!(drive(&mut domain, Event::Delivered { watcher: Token::new(1) }).is_empty());
}
#[test]
fn a_change_while_idle_makes_a_document_at_once() {
    let mut domain = Domain::new(&LIMITS);
    watch(&mut domain, 1, 1);
    ready(&mut domain, 1);
    drive(&mut domain, Event::Delivered { watcher: Token::new(1) });
    assert_eq!(change(&mut domain).len(), 1);
}
#[test]
fn delivered_fact_waits_for_the_delivery_terminal() {
    for changed in [false, true] {
        let mut domain = Domain::new(&LIMITS);
        watch(&mut domain, 1, 1);
        assert_eq!(domain.pop_fact(), Some(Fact::Watching));
        assert_eq!(domain.pop_fact(), Some(Fact::Making));
        assert_eq!(domain.pop_fact(), None);
        ready(&mut domain, 1);
        assert_eq!(domain.pop_fact(), None);
        if changed {
            change(&mut domain);
            assert_eq!(domain.pop_fact(), Some(Fact::Changed { watchers: 1 }));
        }
        drive(&mut domain, Event::Delivered { watcher: Token::new(1) });
        assert_eq!(domain.pop_fact(), Some(Fact::Delivered));
        if changed {
            assert_eq!(domain.pop_fact(), Some(Fact::Making));
        }
        assert_eq!(domain.pop_fact(), None);
        drive(&mut domain, Event::Delivered { watcher: Token::new(1) });
        assert_eq!(domain.pop_fact(), None, "a duplicate terminal produces no fact");
    }
}
#[test]
fn unwatch_waits_for_a_delivery_to_end() {
    let mut domain = Domain::new(&LIMITS);
    watch(&mut domain, 1, 1);
    ready(&mut domain, 1);
    assert!(drive(&mut domain, Event::EndWatch { watcher: Token::new(1), end: End::Unwatched }).is_empty());
    assert!(change(&mut domain).is_empty());
    assert_eq!(
        drive(&mut domain, Event::Delivered { watcher: Token::new(1) }),
        Box::<[Request]>::from([Request::Ended { watcher: Token::new(1), end: End::Unwatched }])
    );
}
#[test]
fn a_gone_subject_waits_and_preserves_its_reason() {
    let mut domain = Domain::new(&LIMITS);
    watch(&mut domain, 1, 1);
    ready(&mut domain, 1);
    assert!(drive(&mut domain, Event::Gone { subject: Token::new(7), why: End::NotAllowed }).is_empty());
    assert_eq!(
        drive(&mut domain, Event::Delivered { watcher: Token::new(1) }),
        Box::<[Request]>::from([Request::Ended { watcher: Token::new(1), end: End::NotAllowed }])
    );
}
#[test]
fn closing_during_construction_waits_for_the_parent() {
    let mut domain = Domain::new(&LIMITS);
    watch(&mut domain, 1, 1);
    assert!(drive(&mut domain, Event::EndWatch { watcher: Token::new(1), end: End::Unwatched }).is_empty());
    assert_eq!(
        drive(&mut domain, Event::Made { watcher: Token::new(1), outcome: Made::Ready }),
        Box::<[Request]>::from([Request::Ended { watcher: Token::new(1), end: End::Unwatched }])
    );
}
#[test]
fn changes_during_construction_are_not_lost() {
    let mut domain = Domain::new(&LIMITS);
    watch(&mut domain, 1, 1);
    change(&mut domain);
    ready(&mut domain, 1);
    assert_eq!(drive(&mut domain, Event::Delivered { watcher: Token::new(1) }).len(), 1);
}
#[test]
fn watches_past_global_and_party_bounds_are_refused_busy() {
    let mut domain = Domain::new(&LIMITS);
    watch(&mut domain, 1, 1);
    watch(&mut domain, 2, 1);
    assert_eq!(
        watch(&mut domain, 3, 1),
        Box::<[Request]>::from([Request::Refused { watcher: Token::new(3), refusal: Refusal::Busy }])
    );
    watch(&mut domain, 3, 2);
    watch(&mut domain, 4, 2);
    assert_eq!(
        watch(&mut domain, 5, 3),
        Box::<[Request]>::from([Request::Refused { watcher: Token::new(5), refusal: Refusal::Busy }])
    );
}
#[test]
fn a_missing_document_ends_without_a_delivery() {
    let mut domain = Domain::new(&LIMITS);
    watch(&mut domain, 1, 1);
    assert_eq!(
        drive(&mut domain, Event::Made { watcher: Token::new(1), outcome: Made::Gone { why: End::Gone } }),
        Box::<[Request]>::from([Request::Ended { watcher: Token::new(1), end: End::Gone }])
    );
}

fn follow(domain: &mut Domain, watcher: u64, run: u64, turn: Option<TurnName>, offset: u32) -> Box<[Request]> {
    drive(
        domain,
        Event::Watch {
            watcher: Token::new(watcher),
            party: Token::new(watcher),
            subject: Token::new(7),
            window: Window { rows: 10, after: None },
            follow: Some(Follow { run: Token::new(run), turn, offset }),
        },
    )
}
fn text(domain: &mut Domain, turn: u32, offset: u32, text: &[u8]) -> Box<[Request]> {
    drive(
        domain,
        Event::Text {
            run: Token::new(7),
            turn: TurnName { attempt: 1, turn, retry: 0 },
            offset,
            text: Box::from(text),
            call: None,
        },
    )
}
fn stream(watcher: u64, (turn, revision): (u32, u64), from: u32, to: u32, text: &[u8], cut: bool) -> Request {
    Request::Stream {
        writing: None,
        watcher: Token::new(watcher),
        turn: TurnName { attempt: 1, turn, retry: 0 },
        revision,
        from,
        to,
        text: Box::from(text),
        cut,
        call: None,
    }
}
#[test]
fn each_watcher_reads_a_turn_from_its_own_offset() {
    let mut domain = Domain::new(&LIMITS);
    let turn = TurnName { attempt: 1, turn: 1, retry: 0 };
    follow(&mut domain, 1, 7, Some(turn), 0);
    follow(&mut domain, 2, 7, Some(turn), 3);
    assert_eq!(
        text(&mut domain, 1, 0, b"abcdef").as_ref(),
        &[stream(1, (1, 1), 0, 6, b"abcdef", false), stream(2, (1, 1), 3, 6, b"def", false)]
    );
    drive(&mut domain, Event::StreamDelivered { watcher: Token::new(2) });
    assert_eq!(text(&mut domain, 1, 6, b"ghi").as_ref(), &[stream(2, (1, 2), 6, 9, b"ghi", false)]);
    assert_eq!(
        drive(&mut domain, Event::StreamDelivered { watcher: Token::new(1) }).as_ref(),
        &[stream(1, (1, 2), 6, 9, b"ghi", false)]
    );
}
#[test]
fn a_new_turn_starts_at_zero_without_changing_an_earlier_flight() {
    let mut domain = Domain::new(&LIMITS);
    follow(&mut domain, 1, 7, None, 0);
    assert_eq!(text(&mut domain, 1, 0, b"earlier").as_ref(), &[stream(1, (1, 1), 0, 7, b"earlier", false)]);
    assert!(text(&mut domain, 2, 0, b"new").is_empty());
    assert_eq!(
        drive(&mut domain, Event::StreamDelivered { watcher: Token::new(1) }).as_ref(),
        &[stream(1, (2, 2), 0, 3, b"new", false)]
    );
    assert!(text(&mut domain, 1, 7, b"stale").is_empty());
    drive(&mut domain, Event::StreamDelivered { watcher: Token::new(1) });
    assert_eq!(text(&mut domain, 2, 3, b"er").as_ref(), &[stream(1, (2, 3), 3, 5, b"er", false)]);
}
#[test]
fn a_slow_stream_gets_a_bounded_suffix_with_its_cut_stated() {
    let mut domain = Domain::new(&LIMITS);
    follow(&mut domain, 1, 7, None, 0);
    text(&mut domain, 1, 0, b"abc");
    assert!(text(&mut domain, 1, 3, b"defghijklmnop").is_empty());
    assert!(text(&mut domain, 1, 16, b"qrstuvwxyz").is_empty());
    assert_eq!(
        drive(&mut domain, Event::StreamDelivered { watcher: Token::new(1) }).as_ref(),
        &[stream(1, (1, 3), 10, 26, b"klmnopqrstuvwxyz", true)]
    );
}
#[test]
fn closing_waits_for_both_document_and_stream_terminals() {
    let mut domain = Domain::new(&LIMITS);
    follow(&mut domain, 1, 7, None, 0);
    ready(&mut domain, 1);
    text(&mut domain, 1, 0, b"abc");
    drive(&mut domain, Event::EndWatch { watcher: Token::new(1), end: End::Unwatched });
    assert!(domain.is_closing(Token::new(1)));
    assert!(drive(&mut domain, Event::Delivered { watcher: Token::new(1) }).is_empty());
    assert!(domain.is_closing(Token::new(1)), "stream acknowledgement still outstanding");
    assert_eq!(
        drive(&mut domain, Event::StreamDelivered { watcher: Token::new(1) }).as_ref(),
        &[Request::Ended { watcher: Token::new(1), end: End::Unwatched }]
    );
    assert_eq!(domain.runs(), 1, "detaching does not end a live run");
    drive(&mut domain, Event::RunEnded { run: Token::new(7) });
    assert_eq!(domain.runs(), 0);
}
fn retained_report(run: u64, offset: u32) -> Event {
    Event::Text {
        run: Token::new(run),
        turn: TurnName { attempt: 1, turn: 1, retry: 0 },
        offset,
        text: Box::from(&b"two"[..]),
        call: None,
    }
}
#[test]
fn retained_runs_past_the_limit_start_when_a_place_frees() {
    let mut domain = Domain::new(&LIMITS);
    follow(&mut domain, 1, 7, None, 0);
    follow(&mut domain, 2, 8, None, 0);
    text(&mut domain, 1, 0, b"one");
    drive(&mut domain, retained_report(8, 0));
    assert_eq!(domain.runs(), 2);
    assert_eq!(follow(&mut domain, 3, 9, None, 0).len(), 2, "watch admission is independent of retained runs");
    assert!(drive(&mut domain, retained_report(9, 0)).is_empty());
    drive(&mut domain, Event::RunEnded { run: Token::new(8) });
    let out = drive(&mut domain, retained_report(9, 3));
    let Request::Stream { watcher, from, to, cut, .. } = &out[0] else { panic!("late retained stream") };
    assert_eq!((*watcher, *from, *to, *cut), (Token::new(3), 3, 6, true));
    assert_eq!(domain.runs(), 2);
    assert_eq!(
        follow(&mut domain, 4, 7, None, 0).as_ref(),
        &[
            Request::Watching { watcher: Token::new(4) },
            Request::Make { watcher: Token::new(4), subject: Token::new(7), window: Window { rows: 10, after: None } },
            stream(4, (1, 1), 0, 3, b"one", false),
        ]
    );
}
#[test]
fn ending_a_run_discards_text_and_a_new_attempt_can_write() {
    let mut domain = Domain::new(&LIMITS);
    follow(&mut domain, 1, 7, None, 0);
    text(&mut domain, 1, 0, b"old");
    drive(&mut domain, Event::RunEnded { run: Token::new(7) });
    assert!(drive(&mut domain, Event::StreamDelivered { watcher: Token::new(1) }).is_empty());
    assert!(text(&mut domain, 1, 0, b"old").is_empty());
    let out = drive(
        &mut domain,
        Event::Text {
            run: Token::new(7),
            turn: TurnName { attempt: 2, turn: 1, retry: 0 },
            offset: 0,
            text: Box::from(&b"new"[..]),
            call: None,
        },
    );
    assert_eq!(
        out.as_ref(),
        &[Request::Stream {
            writing: None,
            watcher: Token::new(1),
            turn: TurnName { attempt: 2, turn: 1, retry: 0 },
            from: 0,
            revision: 1,
            to: 3,
            text: Box::from(&b"new"[..]),
            cut: false,
            call: None
        }]
    );
}
#[test]
fn current_calls_are_bounded_and_paced_with_the_stream() {
    let mut domain = Domain::new(&LIMITS);
    follow(&mut domain, 1, 7, None, 0);
    let call = Call {
        identity: CallIdentity { owner: Token::new(4), sequence: 1, retry: 0, id: Box::new([]) },
        tool: Box::from(&b"tool"[..]),
        input: Box::from(&b"abcdefghijkl"[..]),
        cut: true,
        began: Some(Wall::EPOCH),
    };
    let out = drive(
        &mut domain,
        Event::Text {
            run: Token::new(7),
            turn: TurnName { attempt: 1, turn: 1, retry: 0 },
            offset: 0,
            text: Box::new([]),
            call: Some(call),
        },
    );
    assert_eq!(
        out.as_ref(),
        &[Request::Stream {
            writing: None,
            watcher: Token::new(1),
            turn: TurnName { attempt: 1, turn: 1, retry: 0 },
            revision: 1,
            from: 0,
            to: 0,
            text: Box::new([]),
            cut: false,
            call: Some(Call {
                identity: CallIdentity { owner: Token::new(4), sequence: 1, retry: 0, id: Box::new([]) },
                tool: Box::from(&b"tool"[..]),
                input: Box::from(&b"abcdefghijkl"[..]),
                cut: true,
                began: Some(Wall::EPOCH)
            })
        }]
    );
}

mod completion_retry;

#[test]
fn closing_inspection_covers_each_ack_wait_and_retires_once() {
    let mut domain = Domain::new(&LIMITS);
    assert!(!domain.is_closing(Token::new(1)));
    watch(&mut domain, 1, 1);
    assert!(!domain.is_closing(Token::new(1)));
    drive(&mut domain, Event::EndWatch { watcher: Token::new(1), end: End::Stopping });
    assert!(domain.is_closing(Token::new(1)), "construction is child-held waiting state");
    assert_eq!(drive(&mut domain, Event::Made { watcher: Token::new(1), outcome: Made::Ready }).len(), 1);
    assert!(!domain.is_closing(Token::new(1)));
    domain.reclaim();
    watch(&mut domain, 2, 1);
    ready(&mut domain, 2);
    drive(&mut domain, Event::EndWatch { watcher: Token::new(2), end: End::Stopping });
    assert!(domain.is_closing(Token::new(2)), "delivery is child-held waiting state");
    assert_eq!(drive(&mut domain, Event::Delivered { watcher: Token::new(2) }).len(), 1);
    assert!(!domain.is_closing(Token::new(2)));
}

#[test]
fn retained_metadata_is_token_ordered_and_exposes_committed_without_mutation() {
    let mut domain = Domain::new(&LIMITS);
    drive(&mut domain, retained_report(9, 0));
    drive(&mut domain, retained_report(8, 0));
    let (attempt, turn, committed) = {
        let mut states = domain.retained_run_states();
        let (first, retained) = states.next().expect("first retained run");
        assert_eq!(first.raw(), 8);
        let metadata = retained.metadata();
        assert_eq!(states.next().expect("second retained run").0.raw(), 9);
        assert!(states.next().is_none());
        metadata
    };
    assert_eq!(attempt, turn.expect("writing turn").attempt);
    assert!(!committed);
    drive(&mut domain, Event::TurnCommitted { run: Token::new(8), attempt, turn: turn.expect("writing turn").turn });
    assert!(domain.retained_run_states().next().expect("retained run").1.metadata().2);
    assert_eq!(domain.runs(), 2);
}

mod background;
