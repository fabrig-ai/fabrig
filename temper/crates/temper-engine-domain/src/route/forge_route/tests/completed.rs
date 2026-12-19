//! A completed change closes the delegates whose work no longer counts, saying why.
use super::super::{Work, change_decision, forge, forge_change};
use super::{change_start_fixture, restore_forge, task_change_row};
use jig_domain_contract::{
    Up,
    ops::Op,
    procedures::{self, StepEnd},
};
use jig_domain_tasks as tasks;

const PULL: u64 = 7;
const STEP: u64 = 1;
const MERGE: [u8; 32] = [9; 32];

/// What a completed change's step does when a delegate of it is live, or none is.
fn completes(choice: forge_change::Decision, live_delegate: Option<u64>) -> jig_domain_core::ProcedureStep {
    let (mut domain, env, mut context) = change_start_fixture();
    let task = context.task;
    let connector = domain.config.forge_connector;
    context.contract =
        tasks::Contract::Change { connector, kind: 1, words: env.limits.tasks.result_bytes, choices: Box::new([]) };
    context.delegates = match live_delegate {
        Some(child) => Box::new([tasks::DelegateState {
            task: child,
            executor: tasks::Executor::Agent { charter: 1 },
            spec: context.spec.clone(),
            contract: context.contract.clone(),
            phase: tasks::Phase::Active(tasks::Active::Running { attempt: 1 }),
            revisions: context.revisions,
            gathering_delegates: Box::new([]),
        }]),
        None => Box::new([]),
    };
    domain.forge.offer_procedure_step(connector, super::super::CHANGE_CODE, STEP, context.clone());
    domain.forge.keep_procedure_context(context);
    let mut row = task_change_row(task, Some(PULL));
    row.change.state = if choice == forge_change::Decision::NoChange {
        forge_change::State::NoChange { words: b"Nothing to settle.".as_slice().into() }
    } else {
        forge_change::State::Landed { since: env.wall, merge: MERGE }
    };
    restore_forge(&mut domain, &env, forge::Stored::Change(Box::new(row)));
    change_decision(&mut domain, &env, task, choice);
    while let Some(work) = domain.work.pop() {
        if let Work::Connector(_, Up::Procedures(procedures::Up::Step { task: step_task, decision, .. })) = work
            && step_task == task
        {
            return decision;
        }
    }
    panic!("the completed change's step answered nothing");
}

#[test]
fn a_completed_change_cancels_its_live_delegate_saying_why() {
    const CHILD: u64 = 90;
    for (choice, reason) in [
        (forge_change::Decision::NoChange, b"its change ended".as_slice()),
        (forge_change::Decision::Finish { merge: MERGE }, b"its change landed"),
    ] {
        let step = completes(choice.clone(), Some(CHILD));
        let [Op::Cancel { task, reason: said, grace: None }] = step.ops.as_ref() else {
            panic!("one cancel of the live delegate: {:?}", step.ops)
        };
        assert_eq!((task, said.as_ref()), (&CHILD, reason), "{choice:?}");
        let StepEnd::Wait = step.end else { panic!("the change waits for its delegate's end: {choice:?}") };
    }
}

#[test]
fn a_no_change_completion_without_a_live_delegate_ends_with_the_explanation() {
    let step = completes(forge_change::Decision::NoChange, None);
    assert!(step.ops.is_empty());
    let StepEnd::Result(tasks::TaskResult::NoChange { words, .. }) = step.end else {
        panic!("the change ends with no change: {:?}", step.end)
    };
    assert_eq!(words.as_ref(), b"Nothing to settle.");
}
