//! A task's cleanup of its held branch and unsent effects, once run against the fake forge.
use super::*;
use jig_domain_contract as contract;
use skein_forge::api::{Answer, Op, Write};

const TASK: u64 = fixtures::CHANGE;
const ROOT: u64 = 50;

fn held() -> (Domain, Name) {
    let mut d = fixtures::adopted_domain();
    let name = run_branch(b"51");
    outputs(&mut d, Event::Hold { entry: 0, task: TASK, resource: name.clone(), from: None });
    (d, name)
}

fn released(task: u64) -> Request {
    Request::Up(contract::Up::Effects(contract::effects::Up::Released { task }))
}

fn closed(task: u64) -> Request {
    Request::Up(contract::Up::Effects(contract::effects::Up::Closed { task }))
}

/// Commit the cleanup entry and let the client delete the branch; the one provider write it makes.
fn delete_branch(d: &mut Domain, entry: u64, task: u64) -> Box<[Op]> {
    outputs(d, Event::Committed { entry });
    let mut writes = skein_lib::List::uncapped();
    let mut found = false;
    for answer in [Ok(Answer::Items { cut: false, items: Box::new([]), more: false, now: env().now }), Ok(Answer::Done)]
    {
        let (call, op) = fixtures::next_call(d);
        if matches!(op, Op::Write(_)) {
            writes.push(op).expect("uncapped writes");
        }
        let out = fixtures::answer(d, call, answer);
        found |= out.contains(&Request::ContinueRelease { task });
    }
    assert!(found, "the settled delete asks the release to go on");
    writes.into_boxed()
}

#[test]
fn closing_a_landed_change_deletes_its_branch_before_releasing_the_task() {
    let (mut d, name) = held();
    let out = outputs(
        &mut d,
        Event::Release { task: TASK, root: TASK, ending: ReleaseEnding::Done, reason: None, entry: 10 },
    );
    assert!(d.releases.contains_key(&TASK), "the release is kept");
    assert!(d.entries.contains_key(&10), "the cleanup write is kept");
    assert!(!out.contains(&released(TASK)), "the task is not released before its branch is deleted");
    let writes = delete_branch(&mut d, 10, TASK);
    assert_eq!(writes.as_ref(), [Op::Write(Write::DeleteBranch { branch: Box::from(b"temper/51".as_slice()) })]);
    let done = outputs(&mut d, Event::ContinueRelease { task: TASK, entry: 11 });
    assert!(done.contains(&released(TASK)), "{done:?}");
    assert!(d.hold(&name).is_none());
    assert!(!d.releases.contains_key(&TASK));
}

#[test]
fn a_failed_childs_branch_is_kept_for_its_root_then_deleted_when_the_root_closes() {
    let (mut d, name) = held();
    outputs(&mut d, Event::SettleEffects { task: TASK, root: ROOT, ending: ReleaseEnding::Failed });
    let out = outputs(
        &mut d,
        Event::Release { task: TASK, root: ROOT, ending: ReleaseEnding::Failed, reason: None, entry: 10 },
    );
    assert!(out.contains(&Request::Retained { task: TASK, root: ROOT, resource: name.clone() }), "{out:?}");
    assert_eq!(d.hold(&name).expect("the held branch").task, ROOT, "the root now holds the branch");
    assert!(!d.entries.contains_key(&10), "nothing is deleted while the root lives");
    outputs(&mut d, Event::SettleEffects { task: ROOT, root: ROOT, ending: ReleaseEnding::Done });
    outputs(&mut d, Event::Release { task: ROOT, root: ROOT, ending: ReleaseEnding::Done, reason: None, entry: 11 });
    assert!(d.entries.contains_key(&11), "the root's close keeps the delete");
    let writes = delete_branch(&mut d, 11, ROOT);
    assert_eq!(writes.as_ref(), [Op::Write(Write::DeleteBranch { branch: Box::from(b"temper/51".as_slice()) })]);
    outputs(&mut d, Event::ContinueRelease { task: ROOT, entry: 12 });
    assert!(d.hold(&name).is_none());
}

fn create_issue(number: u64) -> skein_forge_client::Entry {
    skein_forge_client::Entry {
        effect: skein_forge_client::Effect {
            write: Write::CreateIssue {
                key: Box::from(b"prior".as_slice()),
                title: Box::from(b"Prior effect".as_slice()),
                body: Box::from(b"settles first".as_slice()),
            },
            condition: skein_forge_client::Condition::None,
        },
        task: TASK,
        ..refusals::entry(number)
    }
}

#[test]
fn prior_effects_settle_before_cleanup_can_delete_a_held_resource() {
    let (mut d, name) = held();
    outputs(&mut d, Event::Enqueue { entry: create_issue(9) });
    let settling = outputs(&mut d, Event::SettleEffects { task: TASK, root: TASK, ending: ReleaseEnding::Done });
    assert!(!settling.contains(&closed(TASK)), "an effect still owed holds the close");
    assert!(d.hold(&name).is_some());
    outputs(&mut d, Event::Committed { entry: 9 });
    let mut asked = false;
    for answer in
        [Ok(Answer::Items { cut: false, items: Box::new([]), more: false, now: env().now }), Ok(Answer::Created(1))]
    {
        let (call, _) = fixtures::next_call(&mut d);
        asked |= fixtures::answer(&mut d, call, answer).contains(&Request::ContinueRelease { task: TASK });
    }
    assert!(asked, "the made effect lets the close go on");
    let out = outputs(&mut d, Event::ContinueRelease { task: TASK, entry: 10 });
    assert!(out.contains(&closed(TASK)), "{out:?}");
    assert!(d.hold(&name).is_some(), "settling deletes nothing");
    assert!(!d.entries.contains_key(&10));
    outputs(&mut d, Event::Release { task: TASK, root: TASK, ending: ReleaseEnding::Done, reason: None, entry: 11 });
    let cleanup = d.entries.get(&11).expect("cleanup entry");
    assert!(matches!(cleanup.entry.effect.write, Write::DeleteBranch { .. }));
    assert!(!cleanup.held);
}

#[test]
fn cancelling_withdraws_a_prior_effect_that_never_went_out() {
    let mut d = fixtures::adopted_domain();
    outputs(&mut d, Event::Enqueue { entry: create_issue(9) });
    let out = outputs(&mut d, Event::SettleEffects { task: TASK, root: TASK, ending: ReleaseEnding::Cancelled });
    assert!(!d.entries.contains_key(&9));
    let mut withdrawn = false;
    for request in &out {
        if let Request::Outcome { entry: 9, outcome: skein_forge_client::Outcome::Withdrawn, .. } = request {
            withdrawn = true;
        }
    }
    assert!(withdrawn, "{out:?}");
    assert!(out.contains(&closed(TASK)));
    for request in ready(&mut d) {
        assert!(!matches!(request, Request::Call { .. }), "a withdrawn effect makes no provider call");
    }
}

#[test]
fn cancellation_during_release_retargets_the_durable_cleanup() {
    let (mut d, _) = held();
    outputs(&mut d, Event::SettleEffects { task: TASK, root: TASK, ending: ReleaseEnding::Done });
    outputs(&mut d, Event::Release { task: TASK, root: TASK, ending: ReleaseEnding::Done, reason: None, entry: 11 });
    assert!(d.entries.contains_key(&11));
    outputs(&mut d, Event::SettleEffects { task: TASK, root: TASK, ending: ReleaseEnding::Cancelled });
    let out = outputs(
        &mut d,
        Event::Release { task: TASK, root: TASK, ending: ReleaseEnding::Cancelled, reason: None, entry: 12 },
    );
    assert_eq!(d.releases.get(&TASK).expect("release row").ending, ReleaseEnding::Cancelled);
    assert!(!release_failed(&out, TASK), "{out:?}");
}
