//! Generated closer identity and the independent tally of direct ordinary delegates.
use super::*;
use crate::{CLOSER_WORDS, Cancel, SummaryEnding, TaskPurpose};
use jig_domain_contract::parts::OrdinaryDelegates;

const CANCELLED: u64 = 5;
const REPLACEMENT: u64 = 6;

fn procedure(h: &mut Harness, number: u64, words: &[u8]) {
    let mut new = task(number, &[]);
    new.executor = Executor::Procedure { connector: 1, code: 6 };
    new.spec.words = words.into();
    make_child(h, TASK, new);
}

fn result(h: &mut Harness, number: u64, result: TaskResult) {
    step(h, number, ProcedureDecision::new(StepEnd::Result(result)), &Request::Done { reply_to: to() });
}

fn cancel(h: &mut Harness, task: u64) {
    let out = h.send(Event::Cancel {
        reply_to: to(),
        by: Party::Person(OWNER),
        operation: Cancel { task, reason: Box::new([]), grace: None, message: None },
    });
    assert!(out.contains(&Request::Done { reply_to: to() }), "{out:?}");
    settle(h, task);
}

fn counts(h: &Harness) -> OrdinaryDelegates {
    h.domain.ordinary_delegates(h.domain.task(TASK).expect("live requester"))
}

fn assert_ended_closer(h: &Harness, task: u64, status: SummaryEnding) {
    let Stored::Ended(row) = &h.stored[&Key::Ended(task)] else { panic!("retained closer") };
    let Stored::Summary(summary) = &h.stored[&Key::Summary(task)] else { panic!("closer summary") };
    assert!(row.is_closer());
    assert!(summary.is_closer());
    assert_eq!(summary.ending, status);
    let mut lifecycle = 0_u32;
    for value in h.stored.values() {
        if let Stored::Timeline(fact) = value
            && fact.event.task.task == task
            && let crate::timeline::TimelineKind::Ended { .. } = fact.event.kind
        {
            assert_eq!(fact.address, fact.event.task.task);
            lifecycle = lifecycle.checked_add(1).unwrap();
        }
        if let Stored::Timeline(fact) = value
            && let crate::timeline::TimelineKind::Delegated { members, .. } = &fact.event.kind
        {
            for member in members {
                assert_ne!(member.task, task);
            }
        }
    }
    assert_eq!(lifecycle, 1);
}

#[test]
fn a_failed_closer_and_its_replacement_never_count_as_ordinary_delegates() {
    let mut h = Harness::new();
    h.make([task_with_closer()].into());
    start(&mut h, TASK, RUN_BUDGET);
    procedure(&mut h, ENDED, b"Failed work");
    procedure(&mut h, CANCELLED, b"Cancelled work");
    result(&mut h, ENDED, TaskResult::Failure { reason: b"failed".as_slice().into() });
    settle(&mut h, ENDED);
    cancel(&mut h, CANCELLED);
    answer(&mut h, TASK, FIRST_RUN_SPEND, End::Parked);
    h.send(Event::CloserBatch { task: TASK, number: CLOSER });
    let Stored::Live(row) = &h.stored[&Key::Live(CLOSER)] else { panic!("saved live closer") };
    assert!(row.is_closer());
    assert_eq!(counts(&h), OrdinaryDelegates { total: 1, ..OrdinaryDelegates::ZERO });

    result(&mut h, CLOSER, TaskResult::Failure { reason: b"try again".as_slice().into() });
    settle(&mut h, CLOSER);
    assert_eq!(h.domain.task(TASK).unwrap().closer, None);
    assert_ended_closer(&h, CLOSER, SummaryEnding::Failed);
    assert_eq!(counts(&h), OrdinaryDelegates { total: 1, ..OrdinaryDelegates::ZERO });

    start(&mut h, TASK, RUN_BUDGET);
    answer(&mut h, TASK, 0, End::Parked);
    h.send(Event::CloserBatch { task: TASK, number: REPLACEMENT });
    assert_eq!(h.domain.task(TASK).unwrap().closer, Some(REPLACEMENT));
    assert_ended_closer(&h, CLOSER, SummaryEnding::Failed);
    start(&mut h, TASK, RUN_BUDGET);
    procedure(&mut h, LIVE, CLOSER_WORDS);
    let replacement = h.domain.task(REPLACEMENT).unwrap();
    let sibling = h.domain.task(LIVE).unwrap();
    assert!(replacement.is_closer());
    assert!(!sibling.is_closer());
    assert_eq!(replacement.executor(), sibling.executor());
    assert_eq!(replacement.spec.words, sibling.spec.words);
    assert_eq!(replacement.waiting_on.as_ref(), [LIVE], "the new work still keeps its closer");
    assert_eq!(counts(&h), OrdinaryDelegates { running: 1, total: 2, ..OrdinaryDelegates::ZERO });

    result(&mut h, LIVE, TaskResult::Report { words: Box::new([]) });
    let Phase::Closing(_) = h.domain.task(LIVE).unwrap().phase else { panic!("ordinary child is closing") };
    assert_eq!(counts(&h), OrdinaryDelegates { waiting: 1, total: 2, ..OrdinaryDelegates::ZERO });
    settle(&mut h, LIVE);
    let Stored::Summary(sibling) = &h.stored[&Key::Summary(LIVE)] else { panic!("ordinary summary") };
    assert!(!sibling.is_closer());
    assert_eq!(counts(&h), OrdinaryDelegates { done: 1, total: 2, ..OrdinaryDelegates::ZERO });
}

#[test]
fn an_earlier_live_closer_is_restored_from_its_requester_link() {
    let mut h = fixture();
    let Stored::Live(saved) = h.stored.get_mut(&Key::Live(CLOSER)).unwrap() else { panic!("saved closer") };
    saved.purpose = TaskPurpose::Ordinary;
    h.restart();
    assert!(h.domain.task(CLOSER).unwrap().is_closer());
    assert_eq!(counts(&h), OrdinaryDelegates::ZERO);
    cancel(&mut h, CLOSER);
    assert_ended_closer(&h, CLOSER, SummaryEnding::Cancelled { by: Party::Person(OWNER), at: h.env.wall });
    assert_eq!(counts(&h), OrdinaryDelegates::ZERO);
}
