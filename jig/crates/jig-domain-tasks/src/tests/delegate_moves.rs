//! A procedure's connector hears its own delegates' phase changes.
use super::placed::{PERSON, PLACEMENT, lift, stop};
use super::revisions::{Harness, LIMITS, task, to};
use crate::{
    Active, Cancel, Domain, Event, Executor, Funder, Hold, Key, Party, Phase, Reasons, Request, RunContext, Stage,
    Stored, Was, step,
};
use jig_domain_contract::procedures::Ask;
use skein_lib::{List, Queue};

const PARENT: u64 = 1;
const CHILD: u64 = 2;
const OTHER_CHILD: u64 = 3;
const OWNER: u16 = 3;
const PROCEDURE: Executor = Executor::Procedure { connector: OWNER, code: 1 };
const DUE: Phase = Phase::Active(Active::Due);
const STOPPED: Phase =
    Phase::Held { was: Was::Active(Active::Due), why: Hold::Placed { hold: PLACEMENT }, source: None };

fn parent(executor: Executor) -> Harness {
    let mut h = Harness::new();
    let mut procedure = task(PARENT, &[]);
    procedure.executor = executor;
    h.make([procedure].into());
    h
}

fn make_children(numbers: &[u64]) -> Event {
    let mut batch = List::uncapped();
    for &number in numbers {
        let mut child = task(number, &[]);
        child.funder = Funder::Task(PARENT);
        child.numbers.budget = 10;
        child.authority.budget.spend = 10;
        batch.push(child).expect("test batch room");
    }
    Event::Make {
        reads_project: false,
        maker: None,
        places: Box::new([]),
        reply_to: to(),
        creator: Party::Task(PARENT),
        batch: batch.into_boxed(),
    }
}

fn one_child() -> Harness {
    let mut h = parent(PROCEDURE);
    h.send(make_children(&[CHILD]));
    assert_eq!(h.domain.task(CHILD).expect("delegate admitted").phase, DUE);
    h
}

fn refresh<'a>(h: &Harness, out: &'a [Request]) -> &'a RunContext {
    let mut found = None;
    for request in out {
        if let Request::ProcedureNotice { connector, ask: Ask::DelegateMoved { task, context } } = request {
            assert_eq!((*task, *connector), (PARENT, OWNER));
            assert_eq!(Some(context.as_ref()), h.domain.task_context(PARENT).as_deref());
            assert!(found.replace(context.as_ref()).is_none(), "one notice per procedure and decision");
        }
    }
    let Some(found) = found else { panic!("the procedure owner hears its moved delegate: {out:?}") };
    found
}

fn no_refresh(out: &[Request]) {
    for request in out {
        if let Request::ProcedureNotice { ask: Ask::DelegateMoved { .. }, .. } = request {
            panic!("unexpected delegate notice: {request:?}");
        }
    }
}

fn child_phase(context: &RunContext) -> &Phase {
    let [child] = context.delegates.as_ref() else { panic!("one live delegate: {:?}", context.delegates) };
    assert_eq!(child.task, CHILD);
    &child.phase
}

fn cancel(number: u64) -> Event {
    Event::Cancel {
        reply_to: to(),
        by: Party::Person(PERSON),
        operation: Cancel { task: number, reason: b"stop this work".as_slice().into(), grace: None, message: None },
    }
}

#[test]
fn a_delegate_becoming_due_tells_its_procedure() {
    let mut h = parent(PROCEDURE);
    let out = h.send(make_children(&[CHILD]));
    let mut waiting = false;
    for request in &out {
        if let Request::Save { record: Stored::Live(row) } = request
            && row.number == CHILD
            && row.phase == Phase::Waiting
        {
            waiting = true;
        }
    }
    assert!(waiting, "the delegate was waiting before readiness advanced it");
    assert_eq!(child_phase(refresh(&h, &out)), &DUE);
}

#[test]
fn a_party_stop_and_lift_tell_the_procedure_its_delegates_new_phase() {
    let mut h = one_child();
    let stopped = h.send(stop(CHILD));
    assert_eq!(child_phase(refresh(&h, &stopped)), &STOPPED);
    let lifted = h.send(lift());
    assert_eq!(child_phase(refresh(&h, &lifted)), &DUE);
}

#[test]
fn stopping_one_delegate_leaves_its_sibling_free_to_run_and_to_end_with_its_report() {
    let mut h = parent(PROCEDURE);
    h.send(make_children(&[CHILD, OTHER_CHILD]));
    h.send(stop(CHILD));
    assert_eq!(h.domain.task(CHILD).unwrap().phase, STOPPED);
    let sibling = h.domain.task(OTHER_CHILD).unwrap();
    assert_eq!((&sibling.phase, sibling.placed, sibling.revisions.hold), (&DUE, None, 0));
    // Its run goes on as any task's does, and its report ends it.
    h.send(Event::Prepare { reply_to: to(), task: OTHER_CHILD });
    h.send(Event::Claim {
        sources: None,
        fresh: None,
        session_end: None,
        offered: Reasons::ALL,
        reasons: Reasons::FIRST,
        account: None,
        reply_to: to(),
        task: OTHER_CHILD,
        attempt: 1,
        resumed: false,
        budget: 10,
        writes: Box::new([]),
    });
    h.send(Event::Started { task: OTHER_CHILD, attempt: 1 });
    let result = crate::TaskResult::Report { raised: Box::new([]), words: b"A remained free".as_slice().into() };
    h.send(Event::Activation {
        reads_project: false,
        reply_to: to(),
        task: OTHER_CHILD,
        attempt: 1,
        end: crate::End::Finished { result: result.clone(), cancel_delegates: false },
        saved: None,
        cause: crate::Cause::Unpriced,
        stopped: crate::RunStop::empty(),
    });
    h.send(Event::EffectsSettled { task: OTHER_CHILD });
    h.send(Event::Settled { task: OTHER_CHILD });
    let Stored::Ended(ended) = &h.stored[&Key::Ended(OTHER_CHILD)] else { panic!("the sibling ended") };
    assert_eq!(ended.phase, Phase::Ended(crate::Ending::Done(result)));
    assert_eq!((ended.placed, ended.hold), (None, 0));
    let lines: Vec<_> = h
        .stored
        .values()
        .filter_map(|row| match row {
            Stored::Activity(line) if line.task == OTHER_CHILD => Some(&line.line),
            _ => None,
        })
        .collect();
    assert!(!lines.iter().any(|line| matches!(line, crate::Line::Decided { .. })), "no decision was asked of it");
    assert_eq!(lines.iter().filter(|line| matches!(line, crate::Line::RunBegan { .. })).count(), 1);
    assert_eq!(h.domain.task(CHILD).unwrap().phase, STOPPED, "the stopped one stays stopped");
}

#[test]
fn a_closing_delegate_tells_its_procedure() {
    let mut h = one_child();
    let out = h.send(cancel(CHILD));
    let Phase::Closing(closing) = child_phase(refresh(&h, &out)) else { panic!("delegate did not close") };
    assert_eq!(closing.stage, Stage::Effects);
}

#[test]
fn an_ended_delegate_is_removed_from_the_refreshed_context() {
    let mut h = one_child();
    h.send(cancel(CHILD));
    let settled = h.send(Event::EffectsSettled { task: CHILD });
    no_refresh(&settled); // Moving between closing stages alone is not a phase change.
    let before = h.domain.task_context(PARENT).expect("live procedure").ended_delegates;
    let out = h.send(Event::Settled { task: CHILD });
    let context = refresh(&h, &out);
    assert!(context.delegates.is_empty());
    assert_eq!(context.ended_delegates, crate::index::with_ending(before, crate::Status::Cancelled));
}

#[test]
fn a_subtree_stop_tells_one_final_context_after_the_procedures_earlier_hold_notice() {
    let mut h = parent(PROCEDURE);
    h.send(make_children(&[CHILD, OTHER_CHILD]));
    let out = h.send(stop(PARENT));
    let mut told_held = false;
    for request in &out {
        if let Request::ProcedureNotice { connector: OWNER, ask: Ask::Held { context } } = request {
            let [first, second] = context.delegates.as_ref() else { panic!("two delegates") };
            assert_eq!((&first.phase, &second.phase), (&DUE, &DUE));
            told_held = true;
        } else if let Request::ProcedureNotice { ask: Ask::DelegateMoved { .. }, .. } = request {
            assert!(told_held, "the final notice follows the old context");
        }
    }
    let [first, second] = refresh(&h, &out).delegates.as_ref() else { panic!("two delegates") };
    assert_eq!((first.task, &first.phase, second.task, &second.phase), (CHILD, &STOPPED, OTHER_CHILD, &STOPPED));
}

#[test]
fn claiming_a_delegates_run_does_not_tell_its_procedure() {
    let mut h = one_child();
    let prepared = h.send(Event::Prepare { reply_to: to(), task: CHILD });
    no_refresh(&prepared);
    let context = h.domain.task_context(CHILD).expect("preparing delegate");
    assert_eq!(context.phase, Phase::Active(Active::Preparing));
    let claimed = h.send(Event::Claim {
        sources: None,
        fresh: None,
        reply_to: to(),
        task: CHILD,
        attempt: 1,
        budget: 10,
        session_end: None,
        resumed: false,
        account: None,
        writes: Box::new([]),
        reasons: context.reasons,
        offered: Reasons::EMPTY,
    });
    assert_eq!(h.domain.task(CHILD).expect("claimed delegate").phase, Phase::Active(Active::Claimed { attempt: 1 }));
    no_refresh(&claimed);
}

#[test]
fn an_agent_or_party_requester_does_not_tell_a_procedure() {
    let mut h = parent(Executor::Agent { charter: 1 });
    let out = h.send(make_children(&[CHILD]));
    assert_eq!(h.domain.task(CHILD).expect("agent's delegate").phase, DUE);
    no_refresh(&out);
    for number in [PARENT, CHILD] {
        let out = h.send(Event::HoldTask { task: number, why: Hold::Budget });
        let expected = Phase::Held { was: Was::Active(Active::Due), why: Hold::Budget, source: None };
        assert_eq!(h.domain.task(number).expect("held task").phase, expected);
        no_refresh(&out);
    }
}

#[test]
fn restoration_exposes_the_delegates_phase_without_telling_a_move() {
    let mut h = one_child();
    h.send(Event::HoldTask { task: CHILD, why: Hold::Budget });
    let mut restored = Domain::new(&LIMITS, super::KEPT, 91, 1, super::charters(), crate::tests::catalogue());
    let mut out = Queue::uncapped();
    for key in [Key::Live(PARENT), Key::Live(CHILD), Key::Ledger(Funder::Period { project: 1, period: 0 })] {
        let record = h.stored.get(&key).expect("saved fixture row").clone();
        step(&mut restored, &h.env, Event::Restore { record }, &mut out);
    }
    step(&mut restored, &h.env, Event::Check, &mut out);
    assert!(restored.checked());
    let contexts = restored.restored_procedures(OWNER);
    let [context] = contexts.as_ref() else { panic!("one restored procedure") };
    assert_eq!(context.task, PARENT);
    assert_eq!(child_phase(context), &Phase::Held { was: Was::Active(Active::Due), why: Hold::Budget, source: None });
    assert!(restored.restored_procedures(OWNER.checked_add(1).expect("next connector")).is_empty());
    step(&mut restored, &h.env, Event::Restored, &mut out);
    no_refresh(&out.into_boxed());
}
