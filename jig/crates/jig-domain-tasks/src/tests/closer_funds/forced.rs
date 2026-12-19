//! A raised result precedes the requester's closer.
use super::{
    CLOSER, ENDED, FIRST_RUN_SPEND, LIVE, RUN_BUDGET, TASK, answer, begin, child, prepare, start, task_with_closer,
};
use crate::tests::revisions::{Harness, to};
use crate::{
    Active, Cancel, End, Ending, Event, Key, MessageKind, Party, Phase, Request, ResultKind, ResultsWake, Stored,
    TaskResult, Why, Word,
};

const WORDS: &[u8] = b"finished";
const RAISED: &[u8] = b"x";
const MESSAGE: u64 = 1;
const DELEGATE_BUDGET: u64 = 100;
const DUE: Phase = Phase::Active(Active::Due);
const IDLE: Phase = Phase::Active(Active::Idle);

fn parked_requester(results: ResultsWake) -> Harness {
    let mut h = Harness::new();
    let mut parent = task_with_closer();
    parent.wake.results = results;
    h.make([parent].into());
    child(&mut h, TASK, ENDED, DELEGATE_BUDGET);
    start(&mut h, TASK, RUN_BUDGET);
    answer(&mut h, TASK, FIRST_RUN_SPEND, End::Parked);
    assert_eq!(h.domain.task(TASK).expect("parked requester").phase, IDLE);
    assert!(!h.domain.closer_due(TASK));
    h
}

fn report(raised: &[u8]) -> End {
    End::Finished { result: TaskResult::Report { words: WORDS.into(), raised: raised.into() }, cancel_delegates: false }
}

fn settle(h: &mut Harness) -> (Ending, bool, bool) {
    h.send(Event::EffectsSettled { task: ENDED });
    let out = h.send(Event::Settled { task: ENDED });
    for request in out {
        if let Request::Ended { task: ENDED, requester: Party::Task(TASK), ending, wake, forced } = request {
            return (ending, wake, forced);
        }
    }
    panic!("the settled delegate owes its requester a result")
}

fn deliver_report(h: &mut Harness, lines: &[u8]) {
    start(h, ENDED, DELEGATE_BUDGET);
    answer(h, ENDED, 0, report(lines));
    let (ending, wake, forced) = settle(h);
    let Ending::Done(TaskResult::Report { words, raised }) = ending else { panic!("delegate done with a report") };
    // The parent routes the ended request back to the tasks child as a result word.
    h.send(Event::DelegateResult {
        task: TASK,
        wake,
        word: Word {
            forced,
            number: MESSAGE,
            from: Party::Task(ENDED),
            kind: MessageKind::Result(ResultKind::Report { raised }),
            words,
            at: h.env.wall,
            hits: 1,
            eligible: false,
            each: false,
            passed: None,
        },
    });
}

#[test]
fn a_last_raised_result_wakes_before_the_closer_is_made() {
    let mut h = parked_requester(ResultsWake::LastOrFailure);
    deliver_report(&mut h, RAISED);
    assert_eq!(h.domain.task(TASK).expect("requester after the last result").phase, DUE);

    let context = prepare(&mut h, TASK);
    begin(&mut h, TASK, RUN_BUDGET, &context);
    answer(&mut h, TASK, 0, End::Parked);
    let row = h.domain.task(TASK).expect("parked without a fence");
    assert_eq!(row.phase, DUE);
    assert_eq!(row.inbox.first().expect("unread result").raised(), RAISED);
    h.send(Event::CloserBatch { task: TASK, number: CLOSER });
    assert!(h.domain.task(CLOSER).is_none());

    start(&mut h, TASK, RUN_BUDGET);
    assert!(h.domain.task(TASK).expect("fenced result").inbox.is_empty());
    answer(&mut h, TASK, 0, End::Parked);
    h.send(Event::CloserBatch { task: TASK, number: CLOSER });
    assert_eq!(h.domain.task(TASK).expect("requester after the fence").closer, Some(CLOSER));
}

#[test]
fn a_raised_result_wakes_the_requester_while_another_delegate_is_live() {
    for results in [ResultsWake::Never, ResultsWake::LastOrFailure] {
        let mut h = parked_requester(results);
        child(&mut h, TASK, LIVE, DELEGATE_BUDGET);
        deliver_report(&mut h, RAISED);
        let row = h.domain.task(TASK).expect("requester with a live delegate");
        assert_eq!(row.phase, DUE, "{results:?}");
        assert_eq!(row.inbox.first().expect("unread result").raised(), RAISED);
        assert!(row.delegates.contains(&LIVE));
        h.send(Event::CloserBatch { task: TASK, number: CLOSER });
        assert!(h.domain.task(CLOSER).is_none(), "{results:?}: no closer while the requester has live work");
    }
}

#[test]
fn a_last_ordinary_success_makes_the_closer_without_a_run() {
    let mut h = parked_requester(ResultsWake::LastOrFailure);
    let parked_attempt = h.domain.task(TASK).expect("parked requester").attempt;
    deliver_report(&mut h, b"");

    h.send(Event::CloserBatch { task: TASK, number: CLOSER });
    let row = h.domain.task(TASK).expect("requester after the last result");
    assert_eq!((row.phase.clone(), row.attempt, row.closer), (IDLE, parked_attempt, Some(CLOSER)));
    assert_eq!(row.inbox.first().expect("unread result").raised(), []);
}

#[test]
fn an_unfenced_raised_result_wakes_an_idle_requester_on_restore() {
    let mut h = parked_requester(ResultsWake::Never);
    deliver_report(&mut h, RAISED);
    let before = h.domain.next_waiting(TASK, None).expect("unfenced raised result");
    assert!(before.forced_result());
    let Some(Stored::Live(row)) = h.stored.get_mut(&Key::Live(TASK)) else { panic!("saved requester") };
    // Restore must judge the unread result, not just resume a saved due phase.
    row.phase = IDLE;
    row.due_reason = Why::Changed;

    h.restart();
    let row = h.domain.task(TASK).expect("restored requester");
    assert_eq!((row.phase.clone(), row.due_reason), (DUE, Why::Message { message: MESSAGE }));
    assert_eq!(h.domain.next_waiting(TASK, None), Some(before));
}

#[test]
fn a_cancelled_delegates_kept_raised_result_is_not_forced() {
    let mut h = parked_requester(ResultsWake::Never);
    start(&mut h, ENDED, DELEGATE_BUDGET);
    let out = h.send(Event::Cancel {
        reply_to: to(),
        by: Party::Task(TASK),
        operation: Cancel { task: ENDED, reason: b"stop".as_slice().into(), grace: None, message: None },
    });
    assert!(out.contains(&Request::Done { reply_to: to() }), "{out:?}");
    answer(&mut h, ENDED, 0, report(RAISED));
    let (ending, wake, forced) = settle(&mut h);
    let Ending::Cancelled { result: Some(kept), .. } = ending else {
        panic!("cancellation keeps the delegate's result")
    };
    assert_eq!(kept.raised(), RAISED);
    assert!(wake, "the cancellation is judged by policy");
    assert!(!forced, "the kept result does not override the policy");
}
