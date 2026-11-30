//! Faults the core cannot deliberately construct at a quiet point.
use jig_domain_core::{AtBound, Bound, Unbounded, Wait as Record, WaitKind, WaitObject};
use jig_inspect::Taking;
use skein_lib::{List, Time, Wall};
use skein_world::inspect::{Moment, Wait, Wake};

const TASK: u64 = 12;
const DEPENDENCY: u64 = 4;
const OTHER: u64 = 5;
const FLOOR: Wall = Wall::from_nanos(100);
const SINCE: Wall = Wall::from_nanos(200);
const WALL: Wall = Wall::from_nanos(300);
const MOMENT: Moment = Moment { seed: 29, at: Time::from_nanos(11), iteration: 7 };
const BOUND: Bound = Bound::At { at: Wall::from_nanos(250), then: AtBound::Hold };

fn record(kind: WaitKind, object: WaitObject, since: Wall, bound: Bound) -> Record {
    Record { task: TASK, kind, object, since, bound, hears: None, deferral: None }
}

fn dependency(since: Wall, bound: Bound) -> Record {
    record(WaitKind::Dependency, WaitObject::Task(DEPENDENCY), since, bound)
}

fn dependencies(numbers: &[u64]) -> Wait {
    Wait {
        waiter: format!("task {TASK}"),
        kind: "on its dependencies".into(),
        wakes: numbers.iter().map(|number| Wake::Waiter(format!("task {number}"))).collect(),
        bound: None,
    }
}

fn judge(waits: &[Wait], records: &[Record]) -> Result<(), String> {
    jig_inspect::check_records(TASK, waits, records, false, MOMENT, WALL, |kind| {
        (kind == WaitKind::Dependency).then_some(FLOOR)
    })
}

#[test]
fn each_pending_dependency_needs_its_own_record() {
    assert_eq!(
        judge(&[dependencies(&[DEPENDENCY, OTHER])], &[dependency(SINCE, BOUND)]),
        Err("seed 29: at 11 ns, iteration 7: jig task 12: on its dependencies: missing dependency record for task 5"
            .into())
    );
}

#[test]
fn a_record_cannot_start_after_the_snapshot_wall() {
    let since = Wall::from_nanos(301);
    let finding = judge(&[], &[dependency(since, Bound::None(Unbounded::NoDeadline))]).expect_err("future since");
    assert_eq!(
        finding,
        "seed 29: at 11 ns, iteration 7: jig task 12: dependency Task(4): since 301 ns is after the moment's wall time 300 ns"
    );
}

#[test]
fn a_record_cannot_start_before_its_kinds_floor() {
    let finding = judge(&[], &[dependency(Wall::from_nanos(99), BOUND)]).expect_err("since before its floor");
    assert_eq!(
        finding,
        "seed 29: at 11 ns, iteration 7: jig task 12: dependency Task(4): since 99 ns is before its floor 100 ns"
    );
}

#[test]
fn a_record_cannot_be_bound_before_it_started() {
    let bound = Bound::At { at: Wall::from_nanos(199), then: AtBound::Hold };
    let finding = judge(&[], &[dependency(SINCE, bound)]).expect_err("bound before since");
    assert_eq!(
        finding,
        "seed 29: at 11 ns, iteration 7: jig task 12: dependency Task(4): bound 199 ns is before its since 200 ns"
    );
}

#[test]
fn a_whole_record_has_a_bound_or_reason() {
    // BOUND is already in the past: wholeness does not judge the outcome.
    let records = [
        dependency(FLOOR, BOUND),
        dependency(SINCE, Bound::None(Unbounded::NoDeadline)),
        record(
            WaitKind::News,
            WaitObject::News { subscriptions: List::with_capacity(0), timer: None },
            WALL,
            Bound::None(Unbounded::Standing),
        ),
        record(WaitKind::Turn, WaitObject::Task(OTHER), WALL, Bound::None(Unbounded::Behind(OTHER))),
        record(
            WaitKind::Step,
            WaitObject::Procedure { step: 1, things: List::with_capacity(0) },
            WALL,
            Bound::None(Unbounded::OperatorHold),
        ),
    ];
    for record in records {
        assert_eq!(judge(&[], std::slice::from_ref(&record)), Ok(()), "{record:?}");
    }
}

const NEWS_TASK: u64 = 7;
const NEWS_SINCE: Wall = Wall::from_nanos(100);
const NEWS_BOUND: Wall = Wall::from_nanos(200);
const BEFORE_NEWS_BOUND: Wall = Wall::from_nanos(199);
const AFTER_NEWS_BOUND: Wall = Wall::from_nanos(201);

fn news_outcome(bound: Bound, wall: Wall, taking: Taking) -> Result<(), String> {
    let news = Record {
        task: NEWS_TASK,
        kind: WaitKind::News,
        object: WaitObject::News { subscriptions: List::with_capacity(0), timer: None },
        since: NEWS_SINCE,
        bound,
        hears: None,
        deferral: None,
    };
    jig_inspect::check_outcomes(NEWS_TASK, &[news], wall, taking, MOMENT)
}

fn news_bound(then: AtBound) -> Bound {
    Bound::At { at: NEWS_BOUND, then }
}

#[test]
fn an_untaken_outcome_past_its_bound_is_a_finding() {
    for (taking, then, outcome) in [
        (Taking::Now, AtBound::Hold, "hold"),
        (Taking::Now, AtBound::PassUp, "pass up"),
        (Taking::Now, AtBound::GiveUp, "give up"),
        (Taking::Held, AtBound::PassUp, "pass up"),
        (Taking::Held, AtBound::GiveUp, "give up"),
    ] {
        assert_eq!(
            news_outcome(news_bound(then), AFTER_NEWS_BOUND, taking),
            Err(format!(
                "seed 29: at 11 ns, iteration 7: jig task 7: news News {{ subscriptions: List {{ items: [], capacity: 0 }}, timer: None }}: passed its bound 200 ns without taking {outcome}"
            )),
            "{taking:?}, {then:?}"
        );
    }
}

#[test]
fn a_bound_at_or_after_the_wall_has_not_passed() {
    for wall in [NEWS_BOUND, BEFORE_NEWS_BOUND] {
        assert_eq!(news_outcome(news_bound(AtBound::Hold), wall, Taking::Now), Ok(()), "{wall:?}");
    }
}

#[test]
fn an_overdue_outcome_stands_past_its_bound() {
    assert_eq!(news_outcome(news_bound(AtBound::Overdue), AFTER_NEWS_BOUND, Taking::Now), Ok(()));
}

#[test]
fn an_unbounded_wait_has_no_outcome_to_take() {
    assert_eq!(news_outcome(Bound::None(Unbounded::Standing), AFTER_NEWS_BOUND, Taking::Now), Ok(()));
}

#[test]
fn a_held_tasks_hold_outcome_has_been_taken() {
    assert_eq!(news_outcome(news_bound(AtBound::Hold), AFTER_NEWS_BOUND, Taking::Held), Ok(()));
}

#[test]
fn withheld_outcomes_are_not_judged_past_their_bounds() {
    for then in [AtBound::Hold, AtBound::PassUp, AtBound::GiveUp, AtBound::Overdue] {
        assert_eq!(news_outcome(news_bound(then), AFTER_NEWS_BOUND, Taking::Withheld), Ok(()), "{then:?}");
    }
}
