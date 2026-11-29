//! Changed connector facts stay level-triggered through a pending step
//! (jig/docs/design/domain/tasks/lifecycle.md, 3).
use super::revisions::{Harness, task, to};
use crate::{Active, Event, Executor, Phase, ProcedureDecision, ProcedureEnd};

fn procedure() -> Harness {
    let mut h = Harness::new();
    let mut row = task(1, &[]);
    row.executor = Executor::Procedure { connector: 1, code: 1 };
    h.make([row].into());
    offer(&mut h);
    h
}

fn offer(h: &mut Harness) {
    let context = h.domain.run_context(1).expect("due procedure context");
    h.domain.offer_procedure(&context);
}

fn wait(h: &mut Harness) -> Box<[crate::Request]> {
    let (_, _, step) = h.domain.procedure_due(1).expect("due procedure");
    let read = h.domain.procedure_offered(1);
    h.send(Event::Procedure {
        reads_project: false,
        reply_to: to(),
        task: 1,
        step,
        read,
        decision: ProcedureDecision::new(ProcedureEnd::Wait),
    })
    .into_boxed_slice()
}

#[test]
fn changed_facts_during_a_step_wake_once_after_its_wait() {
    let mut h = procedure();
    for _ in 0_u8..3 {
        h.send(Event::WakeProcedure { task: 1 });
    }
    wait(&mut h);
    assert_eq!(h.domain.task(1).expect("procedure").phase, Phase::Active(Active::Due));
    offer(&mut h);
    wait(&mut h);
    assert_eq!(h.domain.task(1).expect("procedure").phase, Phase::Active(Active::Idle));
}

#[test]
fn restart_reoffers_the_due_steps_changed_facts() {
    let mut h = procedure();
    h.send(Event::WakeProcedure { task: 1 });
    h.restart();
    assert_eq!(h.domain.task(1).expect("restored procedure").phase, Phase::Active(Active::Due));
    assert_eq!(h.domain.procedure_offered(1), None);
    offer(&mut h);
    wait(&mut h);
    assert_eq!(h.domain.task(1).expect("procedure").phase, Phase::Active(Active::Idle));
}

#[test]
fn a_pending_wake_follows_the_owners_step_acknowledgment() {
    let mut h = procedure();
    h.send(Event::WakeProcedure { task: 1 });
    let out = wait(&mut h);
    let mut acknowledged = false;
    let mut activated = false;
    for request in out {
        if let crate::Request::Done { .. } = request {
            acknowledged = true;
        } else if let crate::Request::Activate { context } = request
            && context.task == 1
        {
            assert!(acknowledged, "the owner records its decision before another activation");
            activated = true;
        }
    }
    assert!(activated);
}
