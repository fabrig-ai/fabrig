//! A green head ends CI repair alone: the connector's steps over scripted facts.
#![expect(clippy::disallowed_types, reason = "ordinary step stories inspect the requests a step made")]
use super::kept::decisions;
use super::*;

const REPAIR: u64 = 52;
const NEW: [u8; 32] = [6; 32];

fn repair_state(why: change::Repair, requested: bool) -> change::State {
    change::State::Repairing { requested, why }
}

/// A repairing change at `HEAD` whose branch and CI are the facts the step is given.
fn repairing(why: change::Repair, requested: bool, live: bool) -> Domain {
    let mut d = changes_setup(repair_state(why.clone(), requested), SINCE);
    d.changes.remove(&SECOND);
    let row = d.changes.get_mut(&OWNER).unwrap();
    row.change.last_head = Some(HEAD);
    row.change.repairs = u32::from(requested);
    row.change.owns_turn = false;
    row.change.ready_since = None;
    if live {
        row.delegate = Some((REPAIR, change::Delegate::Repair(why)));
    }
    let clear = temper_dir::Tip::uncovered();
    d.temper_dir_probes.insert(OWNER, temper_dir::Probed::new(HEAD, BASE, clear, clear)).unwrap();
    d
}

/// One step, then the steps its own progress asks for: a decision of none means the state moved on.
fn step_at(d: &mut Domain, entry: u64, edit: impl Fn(&mut PendingStep)) -> Vec<change::Decision> {
    for again in 0_u64..3 {
        let mut p = pending(OWNER);
        p.entry = entry.saturating_add(again);
        edit(&mut p);
        if again > 0 {
            // The scripted root repeats the step with what the row now holds, and no new release.
            p.heard.released = false;
            p.heard.delegate = d.changes.get(&OWNER).unwrap().delegate_status;
        }
        let mut out = Queue::uncapped();
        decide_step(d, &env(), p, Budgets::On, &mut out);
        let got = decisions(&out, OWNER);
        if got != [change::Decision::None] {
            return got;
        }
    }
    panic!("the step went on without deciding");
}

fn cancelled_result(words: &[u8]) -> Event {
    Event::DelegateResult {
        review_verdict: false,
        ended_at: None,
        task: OWNER,
        child: REPAIR,
        status: change::Status::Failed,
        no_change: false,
        flake: false,
        no_test: false,
        failed: false,
        lost: false,
        cancelled: true,
        words: words.into(),
    }
}

/// Answer the step's forge reads from the scripted facts until it decides.
fn read_step(d: &mut Domain, head: skein_forge::api::Commit) -> change::Decision {
    use skein_forge::api::{Answer, Ci, Op, Read};
    outputs(d, Event::Restored { clock: skein_forge_client::RecoveryClock::Monotonic });
    outputs(d, Event::CatchUp);
    fixtures::connect(d);
    fixtures::step_change(d);
    for _ in 0_u32..30 {
        let (call, op) = fixtures::next_call(d);
        let answer = match op {
            Op::Read(Read::Branch { branch }) if branch.as_ref() == b"main" => Answer::Commit(BASE),
            Op::Read(Read::Branch { .. }) => Answer::Commit(head),
            Op::Read(Read::Pull { .. }) => {
                Answer::Pull(skein_forge::api::Pull { commit: head, ci: Ci::Passed, ..fixtures::open_pull() })
            }
            Op::Read(Read::Checks { .. }) => fixtures::checks(skein_forge::api::Check::Passed),
            Op::Read(Read::Reviews { .. }) => Answer::Reviews { reviews: Box::new([]), more: false, cut: false },
            Op::Read(Read::Compare { before, after }) => {
                Answer::Compare { base: None, before, after, ahead: 1, behind: 0, files: Box::new([]), changed: 0 }
            }
            Op::Read(Read::Commits { .. }) => Answer::Commits { commits: Box::new([]), more: false },
            other @ (Op::Read(_) | Op::Write(_)) => panic!("unexpected {other:?}"),
        };
        for request in fixtures::answer(d, call, Ok(answer)) {
            if let Request::ChangeDecision { decision, .. } = request {
                return decision;
            }
        }
    }
    panic!("the step decided");
}

fn row(d: &Domain) -> &ChangeRow {
    d.changes.get(&OWNER).unwrap()
}

/// The repair was held, with its task gone, and is released.
fn held(d: &mut Domain, cause: change::Cause) {
    let row = d.changes.get_mut(&OWNER).unwrap();
    row.change.state =
        change::State::Held { was: Box::new(row.change.state.clone()), hold: change::Hold::new(cause, Wall::EPOCH) };
    row.delegate = None;
    row.delegate_status = change::Status::Failed;
}

#[test]
fn a_green_head_ends_a_due_ci_repair() {
    for why in [change::Repair::Ci, change::Repair::Semantic] {
        let mut d = repairing(why, false, false);
        let got = step_at(&mut d, 100, |p| p.heard.delegate = change::Status::Unknown);
        assert_eq!(got, [change::Decision::Ready]);
        assert_eq!(row(&d).change.repairs, 0);
        assert!(row(&d).delegate.is_none());
    }
}

#[test]
fn a_green_head_cancels_a_repair_not_running_then_goes_on() {
    let mut d = repairing(change::Repair::Ci, true, true);
    assert_eq!(
        step_at(&mut d, 100, |p| p.heard.delegate = change::Status::Pending),
        [change::Decision::CancelRepair { head: HEAD }]
    );
    step(&mut d, &env(), cancelled_result(b"CI passed at head"), &mut Queue::uncapped());
    assert_eq!(step_at(&mut d, 101, |p| p.heard.delegate = change::Status::Unknown), [change::Decision::Ready]);
    assert!(row(&d).producer_failure.is_none());
    assert_eq!(row(&d).delegate_status, change::Status::Unknown);
    assert_eq!(row(&d).change.repairs, 1);
}

#[test]
fn a_run_in_progress_is_left_to_finish_and_its_green_push_is_recorded() {
    let mut d = repairing(change::Repair::Ci, true, true);
    let got = step_at(&mut d, 100, |p| {
        p.heard.delegate = change::Status::Pending;
        p.heard.delegate_running = true;
    });
    // The fixture's client poll is five seconds.
    assert_eq!(
        got,
        [change::Decision::Wait { until: Some(Wall::from_nanos(env().wall.as_nanos().saturating_add(5_000_000_000))) }]
    );
    assert_eq!(row(&d).delegate, Some((REPAIR, change::Delegate::Repair(change::Repair::Ci))));
    d.changes.get_mut(&OWNER).unwrap().delegate_status = change::Status::Passed;
    let name = Name {
        forge: fixtures::opening_row().repository.forge,
        repository: fixtures::opening_row().repository.repository,
        what: What::Branch(Box::new([Box::from(b"temper".as_slice()), Box::from(b"51".as_slice())])),
    };
    outputs(&mut d, Event::Hold { entry: 0, task: OWNER, resource: name.clone(), from: None });
    fixtures::admit_push(&mut d, &name, 50, 1, None, HEAD);
    outputs(&mut d, Event::Finished { task: 50, attempt: 1, lost: false });
    fixtures::admit_push(&mut d, &name, REPAIR, 1, Some(HEAD), NEW);
    assert_eq!(read_step(&mut d, NEW), change::Decision::Ready);
    assert!(matches!(row(&d).change.state, change::State::Queued { head, .. } if head == NEW));
    assert_eq!(row(&d).result.head, Some(NEW));
    assert_eq!(row(&d).change.repairs, 1);
}

#[test]
fn a_release_at_a_green_head_makes_no_fresh_repair() {
    let mut d = repairing(change::Repair::Ci, true, false);
    held(&mut d, change::Cause::Failed);
    assert_eq!(
        step_at(&mut d, 100, |p| {
            p.heard.released = true;
            p.heard.delegate = change::Status::Unknown;
        }),
        [change::Decision::Ready]
    );
    assert_eq!(row(&d).change.repairs, 1);
    assert!(row(&d).delegate.is_none());
}

#[test]
fn a_release_at_a_failing_head_still_asks_a_fresh_repair() {
    let mut d = repairing(change::Repair::Ci, true, false);
    held(&mut d, change::Cause::Failed);
    let got = step_at(&mut d, 100, |p| {
        p.heard.released = true;
        p.heard.delegate = change::Status::Unknown;
        p.ci = change::Status::Failed;
    });
    assert_eq!(got, [change::Decision::Delegate(change::Delegate::Repair(change::Repair::Ci))]);
    assert_eq!(row(&d).change.repairs, 2);
}

#[test]
fn a_review_repair_is_untouched_at_a_green_head() {
    let mut d = repairing(change::Repair::Gate(9), true, true);
    assert!(matches!(
        step_at(&mut d, 100, |p| p.heard.delegate = change::Status::Pending).as_slice(),
        [change::Decision::Wait { .. }]
    ));
    held(&mut d, change::Cause::Failed);
    let got = step_at(&mut d, 101, |p| {
        p.heard.released = true;
        p.heard.delegate = change::Status::Unknown;
    });
    assert_eq!(got, [change::Decision::Delegate(change::Delegate::Repair(change::Repair::Gate(9)))]);
}
