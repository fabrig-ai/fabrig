//! A stale change delegate is known from the procedure's own context, and its cancellation says why.

use super::{change_start_fixture, restore_forge, task_change_row};
use crate::route::forge_route::{forge, forge_change, tasks};
use alloc::boxed::Box;
use jig_domain_contract::ops::Op;
use temper_engine_domain_procedures::delegates::{cancel_change_repair, cancel_moved_change_delegate};

/// The cancelled head is `[1; 32]`: sixty-four hexadecimal digits.
const CI_PASSED: &[u8] = b"CI passed at head 0101010101010101010101010101010101010101010101010101010101010101";
const MOVED: &[u8] = b"the change's head moved to 0101010101010101010101010101010101010101010101010101010101010101";

#[test]
fn a_stale_idle_delegate_needs_no_context_of_its_own_to_be_cancelled() {
    // The words each ends the stale delegate in: a green head and a moved head differ.
    let landing_at = forge_change::Repair::LandingAt { gate: 0, candidate: [2; 32], settled: None, below: None };
    for (kind, green, said) in [
        (forge_change::Delegate::Repair(forge_change::Repair::Ci), true, CI_PASSED),
        (forge_change::Delegate::Repair(landing_at), false, MOVED),
        (forge_change::Delegate::Resolve { base: [0; 32] }, false, MOVED),
    ] {
        let (mut domain, env, mut context) = change_start_fixture();
        let task = context.task;
        let child = task + 1;
        let mut row = task_change_row(task, Some(1));
        row.delegate = Some((child, kind));
        restore_forge(&mut domain, &env, forge::Stored::Change(Box::new(row)));
        assert!(domain.forge.task_context(child).is_none());
        let delegate = tasks::DelegateState {
            task: child,
            executor: tasks::Executor::Agent { charter: 1 },
            spec: context.spec.clone(),
            contract: context.contract.clone(),
            phase: tasks::Phase::Active(tasks::Active::Due),
            revisions: context.revisions,
            gathering_delegates: Box::new([]),
        };
        context.delegates = Box::new([delegate]);
        domain.forge.keep_procedure_context(context.clone());
        let cancel = if green { cancel_change_repair } else { cancel_moved_change_delegate };
        let step = cancel(&domain.forge, task, [1; 32]);
        let [Op::Cancel { task: target, reason, .. }] = step.ops.as_ref() else {
            panic!("the stale delegate in the parent's facts must be cancelled");
        };
        assert_eq!(*target, child);
        assert_eq!(reason.as_ref(), said);
        context.delegates = Box::new([]);
        domain.forge.keep_procedure_context(context);
        assert!(cancel(&domain.forge, task, [1; 32]).ops.is_empty());
    }
}
