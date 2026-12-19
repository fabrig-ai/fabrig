//! A change's delegate runs only while its run is claimed or running: not between tries, nor held for its brief.

use super::{change_start_fixture, restore_forge, task_change_row};
use crate::route::forge_route::{forge, forge_change, tasks};
use alloc::boxed::Box;
use temper_engine_domain_procedures::delegates::change_delegate_running;

#[test]
fn a_repair_runs_only_while_its_run_is_going() {
    let held = |was| tasks::Phase::Held {
        was: tasks::Was::Active(was),
        why: tasks::Hold::Failures(tasks::Class::Permanent),
        source: Some(Box::new(tasks::HoldSource::Preparation {
            words: b"pull: the forge is not connected".as_slice().into(),
        })),
    };
    let rows = [
        ("running", tasks::Phase::Active(tasks::Active::Running { attempt: 1 }), true),
        ("held while running", held(tasks::Active::Running { attempt: 1 }), true),
        (
            "backing off between tries",
            tasks::Phase::Active(tasks::Active::BackingOff { until: skein_lib::Wall::from_nanos(10) }),
            false,
        ),
        ("held for its brief", held(tasks::Active::Preparing), false),
        ("preparing its brief", tasks::Phase::Active(tasks::Active::Preparing), false),
        ("due", tasks::Phase::Active(tasks::Active::Due), false),
        ("idle", tasks::Phase::Active(tasks::Active::Idle), false),
        ("waiting on its dependencies", tasks::Phase::Waiting, false),
    ];
    for (name, phase, running) in rows {
        let (mut domain, env, mut context) = change_start_fixture();
        let task = context.task;
        let child = task + 1;
        let mut row = task_change_row(task, Some(1));
        row.delegate = Some((child, forge_change::Delegate::Repair(forge_change::Repair::Ci)));
        restore_forge(&mut domain, &env, forge::Stored::Change(Box::new(row)));
        context.delegates = Box::new([tasks::DelegateState {
            task: child,
            executor: tasks::Executor::Agent { charter: 1 },
            spec: context.spec.clone(),
            contract: context.contract.clone(),
            phase,
            revisions: context.revisions,
            gathering_delegates: Box::new([]),
        }]);
        domain.forge.keep_procedure_context(context);
        assert_eq!(change_delegate_running(&domain.forge, task), running, "{name}");
    }
}
