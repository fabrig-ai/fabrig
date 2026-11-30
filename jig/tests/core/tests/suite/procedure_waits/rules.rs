//! The report rules used by both the core and worlds without a core.
use super::reported;
use jig_domain_core::{
    AtBound, Bound, Figures, ReportRefusal, Reported, ReportedBound, Thing, Unbounded, Wait, WaitKind, WaitObject,
    check_report, reported_wait,
};
use skein_lib::{Duration, Wall};

// A report holds at most four waits, and each object at most four things (engine/waits.md, 6).
const MAX_WAITS: usize = 4;
const MAX_THINGS: usize = 4;
const TASK: u64 = 7;
const TASK_AHEAD: u64 = 9;
const REPORTED_SINCE: Wall = Wall::from_nanos(80);
const SINCE: Wall = Wall::from_nanos(100);
const EARLY_DEADLINE: Wall = Wall::from_nanos(130);
const STEP_BOUND: Wall = Wall::from_nanos(150);
const THING: Thing = Thing { what: 1, number: 2, owner: None };
const FIGURES: Figures = Figures {
    question: Duration::from_nanos(10),
    party: Duration::from_nanos(20),
    news: Duration::from_nanos(30),
    host: Duration::from_nanos(40),
    account: Duration::from_nanos(45),
    step: Duration::from_nanos(50),
    room: Duration::from_nanos(60),
    sign_off: Duration::from_nanos(70),
};

fn step(things: Box<[Thing]>) -> Reported {
    reported(WaitKind::Step, REPORTED_SINCE, ReportedBound::Figure(AtBound::Hold), things)
}

#[test]
fn a_report_at_both_size_limits_is_admitted() {
    let full = step(Box::new([THING; MAX_THINGS]));
    assert_eq!(check_report(&[(); MAX_WAITS].map(|()| full.clone()), FIGURES), Ok(()));
}

#[test]
fn a_report_with_five_waits_is_refused() {
    let wait = step(Box::new([]));
    assert_eq!(check_report(&[(); MAX_WAITS + 1].map(|()| wait.clone()), FIGURES), Err(ReportRefusal::TooManyWaits));
}

#[test]
fn a_turn_with_a_procedure_object_is_refused() {
    let wait =
        reported(WaitKind::Turn, REPORTED_SINCE, ReportedBound::None(Unbounded::Behind(TASK_AHEAD)), Box::new([]));
    assert_eq!(check_report(&[wait], FIGURES), Err(ReportRefusal::WrongKindOrObject));
}

#[test]
fn a_step_with_five_things_is_refused() {
    let wait = step(Box::new([THING; MAX_THINGS + 1]));
    assert_eq!(check_report(&[wait], FIGURES), Err(ReportRefusal::TooManyThings));
}

#[test]
fn a_turn_cannot_take_a_figure_bound() {
    let wait = Reported {
        kind: WaitKind::Turn,
        object: WaitObject::Task(TASK_AHEAD),
        since: REPORTED_SINCE,
        bound: ReportedBound::Figure(AtBound::Hold),
    };
    assert_eq!(check_report(&[wait], FIGURES), Err(ReportRefusal::NoFigure));
}

#[test]
fn a_reported_figure_counts_from_the_floored_since() {
    let wait = step(Box::new([THING]));
    for (deadline, at) in [(None, STEP_BOUND), (Some(EARLY_DEADLINE), EARLY_DEADLINE)] {
        assert_eq!(
            reported_wait(TASK, &wait, SINCE, FIGURES, deadline),
            Wait {
                task: TASK,
                kind: WaitKind::Step,
                object: wait.object.clone(),
                since: SINCE,
                bound: Bound::At { at, then: AtBound::Hold },
                hears: None,
                deferral: None,
            },
            "{deadline:?}"
        );
    }
}
