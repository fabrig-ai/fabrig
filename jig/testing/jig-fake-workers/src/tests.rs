use super::*;

fn assigned() -> Assignment {
    Assignment {
        task: 1,
        attempt: 1,
        conversation: 1,
        budget: 10,
        brief: Box::new([]),
        transcript: Box::new([]),
        messages: Box::new([]),
    }
}

#[test]
fn hello_precedes_retained_turns_and_answers_after_every_reconnection() {
    let mut worker = Worker::new(
        7,
        1,
        vec![Box::new([
            Script::Turn { body: Box::from(&b"turn"[..]), cost: 2, read: None },
            Script::Finish { report: Box::from(&b"done"[..]) },
        ])],
    );
    assert!(matches!(worker.tick(Time::ZERO).as_slice(), [Up::Hello { .. }]));
    worker.assign(assigned());
    let turn = worker.tick(Time::ZERO);
    let answer = worker.tick(Time::ZERO);
    assert!(matches!(answer.as_slice(), [Up::Answer { .. }]));
    assert_eq!(
        worker.fault(Fault::DropChannel { for_: Duration::from_millis(1) }, Time::ZERO),
        [Up::Lost { channel: 7 }]
    );
    let replay = worker.tick(Time::from_nanos(1_000_000));
    assert!(matches!(replay.first(), Some(Up::Hello { .. })));
    assert_eq!(replay[1], turn[0]);
    assert_eq!(replay[2], answer[0]);
    worker.acknowledge_turn(1, 1, 1);
    worker.acknowledge_answer(1, 1);
    assert!(worker.quiescent());
    assert_eq!(worker.turn_acks, 1);
    assert_eq!(worker.answer_acks, 1);
}

#[test]
fn a_wait_keeps_its_slot_and_a_message_resumes_the_script() {
    let mut worker = Worker::new(0, 1, vec![Box::new([Script::Wait, Script::Park])]);
    assert!(matches!(worker.tick(Time::ZERO).as_slice(), [Up::Hello { channel: 0, .. }]));
    worker.assign(assigned());
    assert_eq!(worker.tick(Time::ZERO).len(), 0);
    assert_eq!(worker.tick(Time::ZERO).len(), 0);
    worker.message(1, 1, 3, Box::from(&b"continue"[..]));
    assert!(matches!(worker.tick(Time::ZERO).as_slice(), [Up::Answer { end: End::Parked, .. }]));
    assert!(!worker.quiescent());
    worker.acknowledge_answer(1, 1);
    assert!(worker.quiescent());
}

#[test]
fn a_brief_selects_a_reusable_script_before_the_next_one_use_script() {
    let mut worker = Worker::new(
        7,
        1,
        vec![
            Box::new([
                Script::ForBrief { contains: b"role A".as_slice().into() },
                Script::FinishOutcome { outcome: b"A".as_slice().into() },
            ]),
            Box::new([Script::Finish { report: b"unnamed".as_slice().into() }]),
        ],
    );
    drop(worker.tick(Time::ZERO));
    worker.assign(Assignment { brief: b"please take role B".as_slice().into(), ..assigned() });
    assert!(matches!(worker.tick(Time::ZERO).as_slice(), [Up::Answer { end: End::Finished(words), .. }]
        if words.as_ref() == b"unnamed"));
    worker.acknowledge_answer(1, 1);
    for (attempt, transcript) in [(2, Box::default()), (3, Box::from([b"kept".as_slice().into()]) as Box<[_]>)] {
        worker.assign(Assignment {
            task: 2,
            attempt,
            brief: b"please take role A".as_slice().into(),
            transcript,
            ..assigned()
        });
        assert!(matches!(worker.tick(Time::ZERO).as_slice(), [Up::Answer { end: End::Outcome(bytes), .. }]
            if bytes.as_ref() == b"A"));
        worker.acknowledge_answer(2, attempt);
    }
    worker.assign(Assignment { attempt: 4, brief: b"role B".as_slice().into(), ..assigned() });
    assert!(worker.tick(Time::ZERO).is_empty(), "the unnamed script was already taken");
}

#[test]
fn a_resumed_script_skips_the_kept_turn_and_can_use_a_carried_message() {
    let script: Box<[Script]> = Box::new([
        Script::Turn { body: b"first".as_slice().into(), cost: 2, read: None },
        Script::Wait,
        Script::Turn { body: b"second".as_slice().into(), cost: 3, read: None },
        Script::Finish { report: b"done".as_slice().into() },
    ]);
    let mut worker = Worker::new(7, 1, vec![script.clone(), script]);
    drop(worker.tick(Time::ZERO));
    worker.assign(assigned());
    assert!(matches!(worker.tick(Time::ZERO).as_slice(), [Up::Turn { body, spent: 2, turn: 1, .. }]
        if body.as_ref() == b"first"));
    worker.acknowledge_turn(1, 1, 1);
    assert_eq!(worker.tick(Time::ZERO), []);
    worker.message(1, 1, 3, b"continue".as_slice().into());
    assert!(matches!(worker.tick(Time::ZERO).as_slice(), [Up::Turn { body, spent: 5, turn: 2, .. }]
        if body.as_ref() == b"second"));
    assert!(matches!(worker.tick(Time::ZERO).as_slice(), [Up::Answer { end: End::Finished(_), spent: 5, .. }]));
    worker.acknowledge_turn(1, 1, 2);
    worker.acknowledge_answer(1, 1);

    worker.assign(Assignment {
        attempt: 2,
        transcript: Box::new([b"first".as_slice().into()]),
        messages: Box::new([Message { name: 3, result: false }]),
        ..assigned()
    });
    assert!(worker.tick(Time::ZERO).is_empty(), "the first tick takes the carried message at the wait");
    assert!(
        matches!(worker.tick(Time::ZERO).as_slice(), [Up::Turn { body, spent: 3, turn: 1, opens_window: false, .. }]
        if body.as_ref() == b"second")
    );
    assert!(matches!(worker.tick(Time::ZERO).as_slice(), [Up::Answer { end: End::Finished(_), spent: 3, .. }]));
}

#[test]
fn a_result_wait_ignores_ordinary_messages() {
    let mut worker = Worker::new(7, 1, vec![Box::new([Script::WaitResult, Script::Park])]);
    drop(worker.tick(Time::ZERO));
    worker.assign(assigned());
    assert_eq!(worker.tick(Time::ZERO), []);
    worker.message(1, 1, 1, b"Result from task (but just words)".as_slice().into());
    assert!(worker.tick(Time::ZERO).is_empty(), "ordinary words do not release a result wait");
    worker.message_kind(1, 1, Message { name: 2, result: true }, b"done".as_slice().into());
    assert!(matches!(worker.tick(Time::ZERO).as_slice(), [Up::Answer { end: End::Parked, read: Some(2), .. }]));
}

#[test]
fn a_resumed_result_wait_takes_one_carried_result() {
    let mut worker = Worker::new(
        7,
        1,
        vec![Box::new([
            Script::Turn { body: b"delegated".as_slice().into(), cost: 1, read: None },
            Script::WaitResult,
            Script::Turn { body: b"continued".as_slice().into(), cost: 1, read: None },
            Script::WaitResult,
            Script::Park,
        ])],
    );
    drop(worker.tick(Time::ZERO));
    worker.assign(Assignment {
        transcript: Box::new([b"delegated".as_slice().into()]),
        messages: Box::new([Message { name: 1, result: false }, Message { name: 2, result: true }]),
        ..assigned()
    });
    assert_eq!(worker.tick(Time::ZERO), []);
    assert!(matches!(worker.tick(Time::ZERO).as_slice(), [Up::Turn { read: Some(2), .. }]));
    assert_eq!(worker.tick(Time::ZERO), []);
    assert!(worker.tick(Time::ZERO).is_empty(), "the result released only one wait");
    worker.message_kind(1, 1, Message { name: 3, result: true }, b"done again".as_slice().into());
    assert!(matches!(worker.tick(Time::ZERO).as_slice(), [Up::Answer { end: End::Parked, read: Some(3), .. }]));
}

#[test]
fn an_early_result_is_reported_on_only_the_next_turn() {
    let turn = Script::Turn { body: Box::new([]), cost: 1, read: None };
    let mut worker = Worker::new(7, 1, vec![Box::new([Script::WaitResult, turn.clone(), turn])]);
    drop(worker.tick(Time::ZERO));
    worker.assign(assigned());
    worker.message_kind(1, 1, Message { name: 12, result: true }, Box::new([]));
    assert_eq!(worker.tick(Time::ZERO), []);
    assert!(matches!(worker.tick(Time::ZERO).as_slice(), [Up::Turn { read: Some(12), .. }]));
    assert!(matches!(worker.tick(Time::ZERO).as_slice(), [Up::Turn { read: None, .. }]));
}

#[test]
fn an_explicit_turn_read_wins_over_the_result_wait() {
    let mut worker = Worker::new(
        7,
        1,
        vec![Box::new([
            Script::WaitResult,
            Script::Turn { body: Box::new([]), cost: 1, read: Some(13) },
            Script::Park,
        ])],
    );
    drop(worker.tick(Time::ZERO));
    worker.assign(assigned());
    worker.message_kind(1, 1, Message { name: 12, result: true }, Box::new([]));
    assert_eq!(worker.tick(Time::ZERO), []);
    assert!(matches!(worker.tick(Time::ZERO).as_slice(), [Up::Turn { read: Some(13), .. }]));
    assert!(matches!(worker.tick(Time::ZERO).as_slice(), [Up::Answer { read: Some(13), .. }]));
}

#[test]
fn a_call_blocks_script_progress_until_one_answer_reaches_it() {
    let call = Call::Opaque {
        name: Box::from(&b"one"[..]),
        tool: Box::from(&b"echo"[..]),
        input: Box::from(&b"input"[..]),
        writes: false,
    };
    let mut worker = Worker::new(0, 1, vec![Box::new([Script::Call(call.clone()), Script::Crash])]);
    assert!(matches!(worker.tick(Time::ZERO).as_slice(), [Up::Hello { channel: 0, .. }]));
    worker.assign(assigned());
    assert!(matches!(worker.tick(Time::ZERO).as_slice(), [Up::Call { call: found, .. }] if *found == call));
    assert_eq!(worker.tick(Time::ZERO).len(), 0);
    worker.call_answer(1, 1, 1, Box::from(&b"answer"[..]));
    assert!(matches!(worker.tick(Time::ZERO).as_slice(), [Up::Answer { end: End::Failed(Failure::Agent), .. }]));
}

#[test]
fn a_link_back_after_the_stop_bound_lists_a_retained_parked_answer() {
    let mut worker = Worker::new(7, 1, vec![Box::new([Script::Wait])]);
    drop(worker.tick(Time::ZERO));
    worker.assign(assigned());
    drop(worker.fault(Fault::DropChannel { for_: Duration::from_secs(1) }, Time::ZERO));
    let reports = worker.tick(Time::from_nanos(1_000_000_000));
    assert!(matches!(reports.as_slice(), [Up::Hello { .. }, Up::Answer { end: End::Parked, .. }]));
}

#[test]
fn silence_and_slowness_preserve_the_live_run_but_vanishing_loses_its_flights() {
    let mut worker = Worker::new(
        7,
        1,
        vec![Box::new([
            Script::Silence { for_: Duration::from_millis(2) },
            Script::Turn { body: Box::from(&b"turn"[..]), cost: 2, read: None },
        ])],
    );
    drop(worker.tick(Time::ZERO));
    worker.assign(assigned());
    assert_eq!(worker.tick(Time::ZERO).len(), 0);
    assert_eq!(worker.tick(Time::from_nanos(1_000_000)).len(), 0);
    drop(worker.fault(Fault::Slow { by: Duration::from_millis(3) }, Time::ZERO));
    assert_eq!(worker.tick(Time::from_nanos(2_000_000)).len(), 0);
    assert!(matches!(worker.tick(Time::from_nanos(3_000_000)).as_slice(), [Up::Turn { .. }]));
    drop(worker.fault(Fault::Vanish, Time::from_nanos(3_000_000)));
    assert!(worker.quiescent());
    assert_eq!(worker.lost_spent, 2);
    assert_eq!(worker.tick(Time::from_nanos(4_000_000)).len(), 0);
}

#[test]
fn a_vanished_workers_lost_spend_excludes_acknowledged_turns() {
    let mut worker = Worker::new(
        7,
        1,
        vec![Box::new([
            Script::Turn { body: Box::from(&b"kept"[..]), cost: 2, read: None },
            Script::Turn { body: Box::from(&b"lost"[..]), cost: 3, read: None },
        ])],
    );
    drop(worker.tick(Time::ZERO));
    worker.assign(assigned());
    drop(worker.tick(Time::ZERO));
    worker.acknowledge_turn(1, 1, 1);
    drop(worker.tick(Time::ZERO));
    drop(worker.fault(Fault::Vanish, Time::ZERO));
    assert_eq!(worker.actual_spent, 5);
    assert_eq!(worker.lost_spent, 3);
}

#[test]
fn scripted_text_names_its_turn_and_is_not_replayed_after_reconnection() {
    let mut worker = Worker::new(
        7,
        1,
        vec![Box::new([Script::Text { turn: 3, offset: 4, text: Box::from(&b"live"[..]) }, Script::Wait])],
    );
    drop(worker.tick(Time::ZERO));
    worker.assign(assigned());
    assert_eq!(
        worker.tick(Time::ZERO),
        [Up::Text { channel: 7, task: 1, attempt: 1, turn: 3, offset: 4, text: Box::from(&b"live"[..]) }]
    );
    drop(worker.fault(Fault::DropChannel { for_: Duration::from_millis(1) }, Time::ZERO));
    let replay = worker.tick(Time::from_nanos(1_000_000));
    assert!(matches!(replay.as_slice(), [Up::Hello { .. }]));
}

#[test]
fn a_scripted_refusal_rides_with_the_next_turn() {
    let mut worker = Worker::new(
        0,
        1,
        vec![Box::new([Script::Refuse { name: 3 }, Script::Turn { body: Box::new([]), cost: 1, read: None }])],
    );
    assert!(matches!(worker.tick(Time::ZERO).as_slice(), [Up::Hello { channel: 0, .. }]));
    worker.assign(assigned());
    assert_eq!(worker.tick(Time::ZERO).len(), 0);
    assert!(matches!(worker.tick(Time::ZERO).as_slice(),
        [Up::Turn { refused, .. }] if refused.as_ref() == [3]));
}
