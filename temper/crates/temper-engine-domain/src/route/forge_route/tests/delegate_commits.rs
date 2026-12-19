//! A change's resolution and gate delegates name the commit they pin as hexadecimal text in a task parameter.
use super::super::{forge, forge_change as change, tasks};
use super::{COMMITS, SHA1, SHA256, restore_forge_with_engine_waits, task_change_row};
use alloc::boxed::Box;

const AGENT_GATE: u64 = 1;
// The parameter names of the pinned base of a resolution and of a gate's head.
const RESOLVE_BASE: u32 = 6;
const GATE_HEAD: u32 = 8;
// The review charter the change kept when it was made: its agent gate's delegate runs by it.
const REVIEW_CHARTER: u32 = 4;

fn hexadecimal(commit: [u8; 32]) -> &'static [u8] {
    for (known, digits) in COMMITS {
        if *known == commit {
            return digits;
        }
    }
    panic!("a known commit")
}

#[test]
fn a_resolution_delegate_carries_its_base_and_a_gate_delegate_its_head_as_hexadecimal_text() {
    let (mut domain, mut env, task) =
        crate::tests::live_task(None, tasks::Executor::Procedure { connector: 0, code: super::super::CHANGE_CODE });
    env.limits.tasks.parameters = 5;
    env.limits.tasks.spec_bytes = 4096;
    let mut row = task_change_row(task, Some(7));
    row.change.last_head = Some(SHA1);
    row.review_charter = REVIEW_CHARTER;
    row.change.gates = Box::new([change::Gate {
        number: AGENT_GATE,
        kind: change::GateKind::Agent,
        blocking: true,
        freshness: change::Freshness::Clean,
        eager: true,
    }]);
    domain.forge.restore_begin(env.wall);
    restore_forge_with_engine_waits(&mut domain, &env, forge::Stored::Change(Box::new(row)));
    for (kind, name, pinned) in [
        (change::Delegate::Resolve { base: SHA256 }, RESOLVE_BASE, SHA256),
        (change::Delegate::Gate { number: AGENT_GATE, head: SHA1 }, GATE_HEAD, SHA1),
        (change::Delegate::Gate { number: AGENT_GATE, head: SHA256 }, GATE_HEAD, SHA256),
    ] {
        let Some(delegate) = super::super::change_delegate(&domain, &env, task, kind.clone(), None) else {
            panic!("delegate {kind:?}")
        };
        if let change::Delegate::Gate { .. } = kind {
            assert_eq!(delegate.executor, tasks::Executor::Agent { charter: REVIEW_CHARTER }, "{kind:?}");
        }
        let digits = tasks::Parameter::Bytes { name, value: hexadecimal(pinned).into() };
        let mut pinned_here = 0_u32;
        for parameter in &delegate.spec.parameters {
            if *parameter == digits {
                pinned_here += 1_u32;
            }
        }
        assert_eq!(pinned_here, 1_u32, "{kind:?}: {:?}", delegate.spec.parameters);
    }
}
