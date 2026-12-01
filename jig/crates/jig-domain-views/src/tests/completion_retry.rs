use super::*;

fn name(retry: u32) -> TurnName {
    TurnName { attempt: 1, turn: 1, retry }
}
fn report(domain: &mut Domain, retry: u32, offset: u32, text: &[u8]) -> Box<[Request]> {
    drive(domain, Event::Text { run: Token::new(7), turn: name(retry), offset, text: Box::from(text), call: None })
}
fn take(domain: &mut Domain, watcher: u64) -> Box<[Request]> {
    drive(domain, Event::StreamDelivered { watcher: Token::new(watcher) })
}
fn expected(watcher: u64, (retry, revision): (u32, u64), from: u32, text: &[u8], cut: bool) -> Request {
    Request::Stream {
        writing: None,
        watcher: Token::new(watcher),
        turn: name(retry),
        revision,
        from,
        to: from.checked_add(u32::try_from(text.len()).unwrap()).unwrap(),
        text: Box::from(text),
        cut,
        call: None,
    }
}

#[test]
fn empty_retry_replaces_the_prefix_after_the_old_flight_is_taken() {
    let mut domain = Domain::new(&LIMITS);
    follow(&mut domain, 1, 7, None, 0);
    assert_eq!(report(&mut domain, 0, 0, b"earlier").as_ref(), &[expected(1, (0, 1), 0, b"earlier", false)]);
    assert!(report(&mut domain, 1, 0, b"").is_empty());
    let writing = writing(&domain, Token::new(7), 16).unwrap();
    assert_eq!(writing.turn, name(1));
    assert_eq!(writing.text.as_ref(), b"");
    assert_eq!(take(&mut domain, 1).as_ref(), &[expected(1, (1, 2), 0, b"", false)]);
    assert!(report(&mut domain, 0, 7, b"stale").is_empty());
    take(&mut domain, 1);
    assert_eq!(report(&mut domain, 1, 0, b"different").as_ref(), &[expected(1, (1, 3), 0, b"different", false)]);
}

#[test]
fn sole_follower_detaches_and_reopens_the_retained_retry() {
    let mut domain = Domain::new(&LIMITS);
    follow(&mut domain, 1, 7, None, 0);
    ready(&mut domain, 1);
    drive(&mut domain, Event::Delivered { watcher: Token::new(1) });
    report(&mut domain, 1, 0, b"retained");
    take(&mut domain, 1);
    assert_eq!(
        drive(&mut domain, Event::EndWatch { watcher: Token::new(1), end: End::Unwatched }).as_ref(),
        &[Request::Ended { watcher: Token::new(1), end: End::Unwatched }]
    );
    assert!(!domain.follows(Token::new(7)));
    assert_eq!(domain.runs(), 1);
    let opened = follow(&mut domain, 2, 7, None, 0);
    assert_eq!(opened.last(), Some(&expected(2, (1, 1), 0, b"retained", false)));
    drive(&mut domain, Event::RunEnded { run: Token::new(7) });
    assert_eq!(domain.runs(), 0);
    assert!(writing(&domain, Token::new(7), 16).is_none());
}

#[test]
fn unwatched_retry_is_kept_and_opened_with_its_actual_name() {
    let mut domain = Domain::new(&LIMITS);
    assert!(report(&mut domain, 0, 0, b"old").is_empty());
    assert!(report(&mut domain, u32::MAX, 0, b"").is_empty());
    let opened = follow(&mut domain, 1, 7, None, 0);
    assert_eq!(opened.last(), Some(&expected(1, (u32::MAX, 2), 0, b"", false)));
    take(&mut domain, 1);
    assert_eq!(
        report(&mut domain, u32::MAX, 0, b"replacement").as_ref(),
        &[expected(1, (u32::MAX, 3), 0, b"replacement", false)]
    );
}

#[test]
fn openings_resume_only_a_matching_name_and_retained_offset() {
    let mut domain = Domain::new(&LIMITS);
    report(&mut domain, 1, 0, b"abcdef");
    assert_eq!(follow(&mut domain, 1, 7, Some(name(1)), 3).last(), Some(&expected(1, (1, 1), 3, b"def", false)));
    assert_eq!(follow(&mut domain, 2, 7, Some(name(0)), 3).last(), Some(&expected(2, (1, 1), 0, b"abcdef", false)));
    assert_eq!(follow(&mut domain, 3, 7, Some(name(1)), 99).last(), Some(&expected(3, (1, 1), 0, b"abcdef", false)));
}

#[test]
fn a_late_first_report_after_restart_states_its_retained_start() {
    let mut before = Domain::new(&LIMITS);
    report(&mut before, 1, 0, b"before restart");
    let mut after = Domain::new(&LIMITS);
    assert!(writing(&after, Token::new(7), 16).is_none());
    report(&mut after, 1, 8, b"suffix");
    let opened = follow(&mut after, 1, 7, Some(name(1)), 3);
    assert_eq!(opened.last(), Some(&expected(1, (1, 1), 8, b"suffix", true)));
    let writing = writing(&after, Token::new(7), 16).unwrap();
    assert_eq!((writing.from, writing.to, writing.cut), (8, 14, true));
}

#[test]
fn an_unwatched_suffix_keeps_the_original_byte_bound_and_overlap_fence() {
    let mut domain = Domain::new(&LIMITS);
    report(&mut domain, 1, 0, b"abcdefghijklmnop");
    report(&mut domain, 1, 16, b"qrst");
    assert!(report(&mut domain, 1, 18, b"XX").is_empty());
    assert!(report(&mut domain, 1, 0, b"report beyond sixteen bytes").is_empty());
    assert_eq!(
        follow(&mut domain, 1, 7, Some(name(1)), 2).last(),
        Some(&expected(1, (1, 2), 4, b"efghijklmnopqrst", true))
    );
    assert_eq!(writing(&domain, Token::new(7), 8).unwrap().text.as_ref(), b"mnopqrst");
}

fn cut_domain() -> Domain {
    let mut domain = Domain::new(&LIMITS);
    report(&mut domain, 1, 0, b"prefix");
    report(&mut domain, 1, 9, b"gap");
    domain
}

#[test]
fn text_past_a_gap_restarts_there_and_marks_the_turn_cut() {
    let mut domain = cut_domain();
    assert_eq!(follow(&mut domain, 1, 7, None, 0).last(), Some(&expected(1, (1, 2), 9, b"gap", true)));
    take(&mut domain, 1);
    assert_eq!(report(&mut domain, 1, 12, b"more").as_ref(), &[expected(1, (1, 3), 12, b"more", true)]);
    let writing = writing(&domain, Token::new(7), 16).unwrap();
    assert_eq!((writing.from, writing.to, writing.cut), (9, 16, true));
    assert_eq!(writing.text.as_ref(), b"gapmore");
}

#[test]
fn a_new_turn_after_a_cut_one_starts_uncut() {
    let mut domain = cut_domain();
    text(&mut domain, 2, 0, b"next");
    let writing = writing(&domain, Token::new(7), 16).unwrap();
    assert_eq!(writing.turn, TurnName { attempt: 1, turn: 2, retry: 0 });
    assert_eq!((writing.from, writing.to, writing.cut), (0, 4, false));
    assert_eq!(writing.text.as_ref(), b"next");
}

#[test]
fn an_unwatched_call_is_retained_and_an_empty_retry_clears_it() {
    let mut domain = Domain::new(&LIMITS);
    let call = Call {
        identity: CallIdentity { owner: Token::new(42), sequence: 1, retry: 0, id: Box::new([]) },
        tool: Box::from(&b"tool"[..]),
        input: Box::from(&b"input"[..]),
        cut: false,
        began: Some(Wall::EPOCH),
    };
    drive(
        &mut domain,
        Event::Text { run: Token::new(7), turn: name(0), offset: 0, text: Box::new([]), call: Some(call.clone()) },
    );
    assert_eq!(writing(&domain, Token::new(7), 16).unwrap().call, Some(call));
    report(&mut domain, 1, 0, b"");
    assert!(writing(&domain, Token::new(7), 16).unwrap().call.is_none());
    assert_eq!(follow(&mut domain, 1, 7, None, 0).last(), Some(&expected(1, (1, 2), 0, b"", false)));
}

fn call(domain: &mut Domain, owner: u64, sequence: u32, retry: u32, id: &[u8], wall: Wall) {
    let mut out = Queue::uncapped();
    step(
        domain,
        &Env { now: Time::ZERO, wall, limits: LIMITS },
        Event::Called {
            attempt: 1,
            run: Token::new(7),
            call: Call {
                identity: CallIdentity { owner: Token::new(owner), sequence, retry, id: Box::from(id) },
                tool: Box::from(&b"tool"[..]),
                input: Box::from(&b"{}"[..]),
                cut: false,
                began: None,
            },
        },
        &mut out,
    );
}

#[test]
fn the_same_tool_and_input_with_different_ids_starts_a_new_call_clock() {
    let mut domain = Domain::new(&LIMITS);
    report(&mut domain, 0, 0, b"");
    call(&mut domain, 9, 1, 0, b"one", Wall::from_nanos(1));
    let first = writing(&domain, Token::new(7), 16).unwrap().call.unwrap();
    call(&mut domain, 9, 1, 0, b"two", Wall::from_nanos(2));
    let second = writing(&domain, Token::new(7), 16).unwrap().call.unwrap();
    assert_eq!((&first.tool, &first.input), (&second.tool, &second.input));
    assert_ne!(first.identity, second.identity);
    assert_eq!((first.began, second.began), (Some(Wall::from_nanos(1)), Some(Wall::from_nanos(2))));
}

#[test]
fn returning_to_an_earlier_call_restarts_its_current_duration_at_the_public_stream() {
    let mut domain = Domain::new(&LIMITS);
    report(&mut domain, 0, 0, b"");
    call(&mut domain, 9, 1, 0, b"A", Wall::from_nanos(1));
    let first = writing(&domain, Token::new(7), 16).unwrap().call.unwrap();
    call(&mut domain, 9, 1, 0, b"B", Wall::from_nanos(2));
    call(&mut domain, 9, 1, 0, b"A", Wall::from_nanos(3));
    let opened = follow(&mut domain, 1, 7, None, 0);
    let Request::Stream { call: Some(current), .. } = opened.last().unwrap() else { panic!("retained current call") };
    assert_eq!(current.identity, first.identity);
    assert_eq!(first.began, Some(Wall::from_nanos(1)));
    assert_eq!(current.began, Some(Wall::from_nanos(3)));
    take(&mut domain, 1);
    call(&mut domain, 9, 1, 0, b"A", Wall::from_nanos(4));
    let retained = writing(&domain, Token::new(7), 16).unwrap().call.unwrap();
    assert_eq!(retained.began, Some(Wall::from_nanos(3)));
}

#[test]
fn repeated_ids_in_one_completion_replace_payload_and_keep_the_first_seen_clock() {
    let mut domain = Domain::new(&LIMITS);
    report(&mut domain, 0, 0, b"");
    call(&mut domain, 9, 1, 0, b"same", Wall::from_nanos(1));
    let mut next = writing(&domain, Token::new(7), 16).unwrap().call.unwrap();
    next.input = Box::from(&b"new"[..]);
    next.began = None;
    let mut out = Queue::uncapped();
    step(
        &mut domain,
        &Env { now: Time::ZERO, wall: Wall::from_nanos(5), limits: LIMITS },
        Event::Called { run: Token::new(7), attempt: 1, call: next },
        &mut out,
    );
    let shown = writing(&domain, Token::new(7), 16).unwrap().call.unwrap();
    assert_eq!(shown.input.as_ref(), b"new");
    assert_eq!(shown.began, Some(Wall::from_nanos(1)));
    call(&mut domain, 9, 2, 0, b"same", Wall::from_nanos(6));
    let next_completion = writing(&domain, Token::new(7), 16).unwrap().call.unwrap();
    assert_ne!(shown.identity, next_completion.identity);
    assert_eq!(next_completion.began, Some(Wall::from_nanos(6)));
    call(&mut domain, 9, 2, 1, b"same", Wall::from_nanos(7));
    assert_eq!(writing(&domain, Token::new(7), 16).unwrap().call.unwrap().began, Some(Wall::from_nanos(7)));
    call(&mut domain, 10, 2, 1, b"same", Wall::from_nanos(8));
    assert_eq!(writing(&domain, Token::new(7), 16).unwrap().call.unwrap().identity.owner, Token::new(10));
}

#[test]
fn non_utf8_ids_stay_whole_and_an_oversized_identity_cannot_replace_a_call() {
    let mut domain = Domain::new(&LIMITS);
    report(&mut domain, 0, 0, b"");
    call(&mut domain, 9, 1, 0, &[0xff, 0, 0x80], Wall::from_nanos(1));
    let shown = writing(&domain, Token::new(7), 16).unwrap().call.unwrap();
    assert_eq!(shown.identity.id.as_ref(), &[0xff, 0, 0x80]);
    call(&mut domain, 9, 1, 0, b"identity past whole bound", Wall::from_nanos(2));
    assert_eq!(writing(&domain, Token::new(7), 16).unwrap().call, Some(shown));
}

#[test]
fn a_committed_turn_releases_its_bytes_but_its_live_run_keeps_admission() {
    let mut domain = Domain::new(&LIMITS);
    report(&mut domain, 1, 0, b"provisional");
    drive(&mut domain, Event::TurnCommitted { run: Token::new(7), attempt: 1, turn: 1 });
    assert_eq!(domain.runs(), 1);
    assert!(writing(&domain, Token::new(7), 16).is_none());
    assert!(report(&mut domain, 1, 0, b"stale").is_empty());
    assert!(writing(&domain, Token::new(7), 16).is_none());
    text(&mut domain, 2, 0, b"next");
    assert_eq!(writing(&domain, Token::new(7), 16).unwrap().turn.turn, 2);
    drive(&mut domain, Event::RunEnded { run: Token::new(7) });
    assert_eq!(domain.runs(), 0);
}

#[test]
fn a_call_without_text_is_retained_whole_and_fenced_by_its_actual_attempt() {
    let mut domain = Domain::new(&LIMITS);
    call(&mut domain, 9, 8, 2, &[0xff, 0, 0x80], Wall::from_nanos(1));
    assert_eq!(domain.runs(), 1);
    assert!(writing(&domain, Token::new(7), 16).is_none());
    let shown = current_call(&domain, Token::new(7), 1, 16).unwrap();
    assert_eq!(shown.identity.id.as_ref(), &[0xff, 0, 0x80]);
    assert_eq!((shown.identity.sequence, shown.identity.retry), (8, 2));
    assert_eq!(shown.began, Some(Wall::from_nanos(1)));
    assert!(current_call(&domain, Token::new(7), 2, 16).is_none());
    assert!(current_call(&domain, Token::new(7), 1, 2).is_none(), "whole identity never clipped");
    let cut = current_call(&domain, Token::new(7), 1, 5).unwrap();
    assert_eq!(cut.identity, shown.identity);
    assert!(cut.cut);
    assert_eq!(cut.tool.len().checked_add(cut.input.len()).unwrap(), 2);
    let mut stale = shown.clone();
    stale.input = Box::from(&b"stale"[..]);
    drive(&mut domain, Event::Called { run: Token::new(7), attempt: 0, call: stale });
    assert_eq!(current_call(&domain, Token::new(7), 1, 16), Some(shown));
    drive(&mut domain, Event::RunEnded { run: Token::new(7) });
    assert_eq!(domain.runs(), 0);
    assert!(current_call(&domain, Token::new(7), 1, 16).is_none());
}

#[test]
fn committing_text_preserves_the_current_call_and_its_continuous_clock() {
    let mut domain = Domain::new(&LIMITS);
    report(&mut domain, 0, 0, b"accepted text");
    call(&mut domain, 9, 1, 0, b"same", Wall::from_nanos(1));
    let first = current_call(&domain, Token::new(7), 1, 16).unwrap();
    for _ in 0_u32..2 {
        drive(&mut domain, Event::TurnCommitted { run: Token::new(7), attempt: 1, turn: 1 });
        assert!(writing(&domain, Token::new(7), 16).is_none());
        assert_eq!(current_call(&domain, Token::new(7), 1, 16), Some(first.clone()));
    }
    call(&mut domain, 9, 1, 0, b"same", Wall::from_nanos(3));
    assert_eq!(current_call(&domain, Token::new(7), 1, 16).unwrap().began, first.began);
    call(&mut domain, 10, 1, 0, b"same", Wall::from_nanos(4));
    let nested = current_call(&domain, Token::new(7), 1, 16).unwrap();
    assert_ne!(nested.identity, first.identity);
    assert_eq!(nested.began, Some(Wall::from_nanos(4)));
    assert!(writing(&domain, Token::new(7), 16).is_none());
    text(&mut domain, 2, 0, b"next");
    assert!(current_call(&domain, Token::new(7), 1, 16).is_none(), "actual next turn resets current call");
}

#[test]
fn call_only_live_runs_use_the_existing_retention_capacity_until_end() {
    let limits = Limits { runs: 1, ..LIMITS };
    let mut domain = Domain::new(&limits);
    let supplied = Call {
        identity: CallIdentity { owner: Token::new(9), sequence: 1, retry: 0, id: Box::from(&b"id"[..]) },
        tool: Box::from(&b"tool"[..]),
        input: Box::from(&b"{}"[..]),
        cut: false,
        began: None,
    };
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let mut out = Queue::uncapped();
    for run in [7, 8] {
        step(&mut domain, &env, Event::Called { run: Token::new(run), attempt: 1, call: supplied.clone() }, &mut out);
    }
    assert_eq!(domain.runs(), 1);
    assert!(current_call(&domain, Token::new(7), 1, 16).is_some());
    assert!(current_call(&domain, Token::new(8), 1, 16).is_none());
    step(&mut domain, &env, Event::RunEnded { run: Token::new(7) }, &mut out);
    step(&mut domain, &env, Event::Called { run: Token::new(8), attempt: 1, call: supplied }, &mut out);
    assert_eq!(domain.runs(), 1);
    assert!(current_call(&domain, Token::new(8), 1, 16).is_some());
    assert!(writing(&domain, Token::new(8), 16).is_none());
}

fn input_piece(domain: &mut Domain, turn: u32, id: &[u8], offset: u32, input: &[u8]) {
    drive(
        domain,
        Event::Input {
            run: Token::new(7),
            turn: TurnName { attempt: 1, turn, retry: 0 },
            offset,
            id: Box::from(id),
            tool: Box::from(b"t".as_slice()),
            input: Box::from(input),
        },
    );
}
#[test]
fn writing_input_replaces_the_previous_call_and_tracks_gaps_and_trimming() {
    let mut domain = Domain::new(&LIMITS);
    input_piece(&mut domain, 1, b"a", 0, b"ab");
    input_piece(&mut domain, 1, b"a", 5, b"c");
    let call = writing(&domain, Token::new(7), 16).unwrap().writing.unwrap();
    assert_eq!((call.from, call.through, call.cut), (5, 6, true));
    assert_eq!(call.input.as_ref(), b"c");
    input_piece(&mut domain, 1, b"b", 0, b"01234567890123456789");
    let document = writing(&domain, Token::new(7), 16).unwrap();
    assert!(document.call.is_none());
    let call = document.writing.unwrap();
    assert_eq!(call.id.as_ref(), b"b");
    assert_eq!((call.from, call.through, call.cut), (6, 20, true));
    assert_eq!(call.input.as_ref(), b"67890123456789");
    assert_eq!(call.id.len() + call.tool.len() + call.input.len(), 16);
}
#[test]
fn a_new_turn_or_begun_call_replaces_writing_and_committed_input_is_fenced() {
    let mut domain = Domain::new(&LIMITS);
    input_piece(&mut domain, 1, b"a", 0, b"ab");
    text(&mut domain, 2, 0, b"next");
    assert!(writing(&domain, Token::new(7), 16).unwrap().writing.is_none());
    input_piece(&mut domain, 2, b"b", 0, b"cd");
    call(&mut domain, 9, 1, 0, b"made", Wall::EPOCH);
    let document = writing(&domain, Token::new(7), 16).unwrap();
    assert!(document.writing.is_none());
    assert!(document.call.is_some());
    input_piece(&mut domain, 2, b"c", 0, b"ef");
    drive(&mut domain, Event::TurnCommitted { run: Token::new(7), attempt: 1, turn: 2 });
    input_piece(&mut domain, 2, b"d", 0, b"late");
    assert!(writing(&domain, Token::new(7), 16).is_none());
    assert!(!has_current_call(&domain, Token::new(7), 1));
}

#[test]
fn a_call_end_clears_only_the_matching_made_call_of_the_same_attempt() {
    let mut domain = Domain::new(&LIMITS);
    let run = Token::new(7);
    call(&mut domain, 9, 1, 0, b"id", Wall::EPOCH);
    let made = current_call(&domain, run, 1, 16).unwrap();
    let before = revision(&domain, run).unwrap();
    let other = CallIdentity { sequence: 2, ..made.identity.clone() };
    for (attempt, identity) in [(1, other), (2, made.identity.clone())] {
        drive(&mut domain, Event::CallEnded { run, attempt, identity });
        assert_eq!(current_call(&domain, run, 1, 16).as_ref(), Some(&made));
        assert_eq!(revision(&domain, run), Some(before));
    }
    drive(&mut domain, Event::CallEnded { run, attempt: 1, identity: made.identity.clone() });
    assert!(current_call(&domain, run, 1, 16).is_none());
    assert_eq!(revision(&domain, run), Some(before + 1));

    input_piece(&mut domain, 1, b"id", 0, b"input in flight");
    let streaming = writing(&domain, run, 16).unwrap();
    assert!(streaming.writing.is_some());
    let before = revision(&domain, run);
    drive(&mut domain, Event::CallEnded { run, attempt: 1, identity: made.identity });
    assert_eq!(writing(&domain, run, 16), Some(streaming));
    assert_eq!(revision(&domain, run), before);
}
