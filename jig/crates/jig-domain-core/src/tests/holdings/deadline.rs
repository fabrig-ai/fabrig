//! A task's deadline holds it when the wall reaches it, a delegate's follows its creator's, and a span resolves at the decision.
use super::idle::{at, claim, phase, reply, task, wall};
use super::{Env, Timer, fire, fixtures, new_row, tasks, tree_core_with_write_hold};

const TASK: u64 = 1;
const OWNER: tasks::Party = tasks::Party::Person(1);
const FUNDER: tasks::Funder = tasks::Funder::Period { project: 1, period: 1 };
// The deadline and the second the run parks at.
const DEADLINE: u64 = 1_000;
const CLAIMED: u64 = 100;

/// A task of one deadline, claimed at the hundredth second: its core, limits and the wall's seconds at which it parks, if it does.
fn claimed() -> (crate::Core, crate::Limits) {
    let (mut core, limits) = tree_core_with_write_hold();
    core.lifecycle.set_opened_for_test(true);
    let mut row = new_row(&core, TASK, FUNDER, None);
    row.authority.budget.deadline = Some(wall(DEADLINE));
    fixtures::make_batch(&mut core, &limits, OWNER, Box::new([row]));
    claim(&mut core, &at(&limits, CLAIMED), 1);
    (core, limits)
}

fn park(core: &mut crate::Core, env: &Env<crate::Limits>) {
    drop(task(
        core,
        env,
        tasks::Event::Activation {
            reads_project: false,
            reply_to: reply(),
            task: TASK,
            attempt: 1,
            end: tasks::End::Parked,
            saved: None,
            cause: tasks::Cause::Unpriced,
            stopped: jig_domain_tasks::RunStop::empty(),
        },
    ));
}

fn held_by_deadline(core: &crate::Core) -> bool {
    let tasks::Phase::Held { why, .. } = phase(core) else { return false };
    *why == tasks::Hold::Deadline
}

#[test]
fn a_parked_task_is_held_when_the_wall_reaches_its_deadline_and_not_before() {
    // Parked before the deadline, and parked after it has passed: both are held once, at the first time they
    // can be, never earlier than the deadline.
    for (parks_at, fires_at, held_at) in [
        (CLAIMED + 1, DEADLINE - 1, false),
        (CLAIMED + 1, DEADLINE, true),
        (CLAIMED + 1, DEADLINE + 5, true),
        (DEADLINE + 1, DEADLINE + 1, true),
    ] {
        let (mut core, limits) = claimed();
        park(&mut core, &at(&limits, parks_at));
        fire(&mut core, &at(&limits, fires_at), Timer::WaitBounds);
        assert_eq!(held_by_deadline(&core), held_at, "parked at {parks_at}s, wall {fires_at}s: {:?}", phase(&core));
        if held_at {
            // A later firing finds it held already and holds it no more.
            let revision = core.tasks.task(TASK).unwrap().revisions.hold;
            fire(&mut core, &at(&limits, DEADLINE + 10), Timer::WaitBounds);
            assert_eq!(core.tasks.task(TASK).unwrap().revisions.hold, revision, "held once");
        }
    }
}

fn delegate(core: &crate::Core, deadline: tasks::Deadline, ends: Option<u64>) -> crate::Delegate {
    let mut member = new_row(core, 2, tasks::Funder::Task(TASK), None);
    member.authority.budget.deadline = match ends {
        Some(end) => Some(wall(end)),
        None => None,
    };
    crate::Delegate {
        wake_mark: false,
        recipe: None,
        recipes: None,
        charter: None,
        charter_scope: jig_domain_tasks::CharterScope::Project,
        executor: member.executor,
        spec: member.spec,
        contract: member.contract,
        authority: member.authority,
        deadline,
        llm: None,
        symbolic_grants: Box::new([]),
        dependencies: Box::new([]),
        wake: Some(member.wake),
        tracked: None,
        label: member.label,
        flags: member.flags,
        budget: jig_domain_people::Budget::Named,
    }
}

#[test]
fn a_delegate_naming_no_deadline_ends_with_its_creators_and_one_naming_its_own_keeps_it() {
    let span = tasks::Deadline::Span(skein_lib::Duration::from_secs(1));
    let (core, _) = claimed();
    for (deadline, own, expected) in [
        // None named: the creator's deadline.
        (tasks::Deadline::Named, None, Some(wall(DEADLINE))),
        // One named, earlier or later than its creator's: the delegate's own, the check against the creator's
        // ceiling being the admission's.
        (tasks::Deadline::Named, Some(DEADLINE - 1), Some(wall(DEADLINE - 1))),
        (tasks::Deadline::Named, Some(DEADLINE + 1), Some(wall(DEADLINE + 1))),
        // A span is resolved from the decision's wall, later.
        (span, None, None),
    ] {
        let mut batch = [delegate(&core, deadline, own)];
        core.take_deadline(TASK, &mut batch);
        assert_eq!(batch[0].authority.budget.deadline, expected, "{deadline:?} {own:?}");
    }
    // Under a creator with no deadline a delegate has none.
    let (mut core, limits) = tree_core_with_write_hold();
    core.lifecycle.set_opened_for_test(true);
    let row = new_row(&core, TASK, FUNDER, None);
    fixtures::make_batch(&mut core, &limits, OWNER, Box::new([row]));
    let mut batch = [delegate(&core, tasks::Deadline::Named, None)];
    core.take_deadline(TASK, &mut batch);
    assert_eq!(batch[0].authority.budget.deadline, None);
}

#[test]
fn a_span_becomes_the_wall_a_span_after_the_decision_and_a_named_deadline_stays() {
    let (core, _) = claimed();
    let decision = wall(10);
    for (deadline, own, expected) in [
        (tasks::Deadline::Span(skein_lib::Duration::from_secs(1)), None, Some(wall(11))),
        // The span replaces whatever the member carried, as the wall it asks for.
        (tasks::Deadline::Span(skein_lib::Duration::from_secs(5)), Some(wall(99)), Some(wall(15))),
        (tasks::Deadline::Named, Some(wall(99)), Some(wall(99))),
        (tasks::Deadline::Named, None, None),
    ] {
        let mut row = new_row(&core, 2, tasks::Funder::Task(TASK), None);
        row.deadline = deadline;
        row.authority.budget.deadline = own;
        let mut batch = [row];
        crate::admission::deadlines::resolve(&mut batch, decision);
        assert_eq!((batch[0].authority.budget.deadline, batch[0].deadline), (expected, tasks::Deadline::Named));
    }
}
