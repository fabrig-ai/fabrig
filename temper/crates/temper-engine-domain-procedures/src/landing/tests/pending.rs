use super::{CONNECTOR, SHA1, forge, restore, two_forges};
use jig_domain_core_vocabulary::tasks;
use temper_engine_domain_forge_change as change;
use temper_engine_domain_translate::CHANGE_CODE;
use temper_engine_step_kit::{change_row::change_row, task_rows};

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one table compares each pending dependency kind against the same restored task graph"
)]
fn pending_dependencies_distinguish_changes_elsewhere_and_other_tasks() {
    let (_, env) = two_forges();
    let fixture = task_rows::live_procedure(&env, 1, CONNECTOR, CHANGE_CODE);
    let template = fixture.task(1).unwrap().clone();
    for (registered, repository, base, executor, checked, kept, expected) in [
        (
            true,
            3,
            b"main".as_slice(),
            tasks::Executor::Procedure { connector: 0, code: 2 },
            Some(SHA1),
            false,
            change::PendingKind::Change { checked: Some(SHA1), kept: false },
        ),
        (
            true,
            3,
            b"main".as_slice(),
            tasks::Executor::Procedure { connector: 0, code: 2 },
            None,
            true,
            change::PendingKind::Change { checked: None, kept: true },
        ),
        (
            true,
            1,
            b"main".as_slice(),
            tasks::Executor::Procedure { connector: 0, code: 2 },
            None,
            false,
            change::PendingKind::Elsewhere,
        ),
        (
            true,
            3,
            b"other".as_slice(),
            tasks::Executor::Procedure { connector: 0, code: 2 },
            None,
            false,
            change::PendingKind::Other,
        ),
        (
            false,
            3,
            b"main".as_slice(),
            tasks::Executor::Procedure { connector: 0, code: 1 },
            None,
            false,
            change::PendingKind::Other,
        ),
        (
            false,
            3,
            b"main".as_slice(),
            tasks::Executor::Procedure { connector: 0, code: 2 },
            None,
            false,
            change::PendingKind::Change { checked: None, kept: false },
        ),
    ] {
        let (mut forge, env) = two_forges();
        let mut row = template.clone();
        row.number = 7;
        row.dependencies = Box::new([8]);
        row.waiting_on = Box::new([8]);
        let mut upstream = template.clone();
        upstream.number = 8;
        upstream.part = tasks::ExecutorPart::new(executor);
        upstream.waiting_on = if kept { Box::new([9]) } else { Box::new([]) };
        let mut jig = task_rows::empty(&env.limits, 7);
        drop(task_rows::restore_live(&mut jig, &env, Box::new([row, upstream])));
        for row in jig.view_tasks() {
            task_rows::tell_procedure(&mut forge, &jig, CONNECTOR, row.number);
        }
        assert!(jig.task(7).is_some());
        assert!(jig.task(8).is_some());
        let mut upstream = change_row(None);
        upstream.task = 8;
        upstream.change.task = 8;
        upstream.repository.forge = repository;
        upstream.base = base.into();
        upstream.branch = b"temper/8".as_slice().into();
        upstream.change.last_checked = checked;
        if registered {
            restore(&mut forge, &env, forge::Stored::Change(Box::new(upstream.clone())));
        }
        {
            let commit = [9; 32];
            restore(
                &mut forge,
                &env,
                forge::Stored::BranchHead(forge::BranchHead {
                    name: forge::Name {
                        forge: repository,
                        repository: 1,
                        what: forge::What::Branch(Box::new([b"temper".as_slice().into(), b"8".as_slice().into()])),
                    },
                    commit,
                    owned: true,
                }),
            );
        }
        let pending = crate::landing::pending(&forge, CONNECTOR, &env, 7, change_row(None).repository, b"main");
        assert_eq!(pending.as_ref(), &[change::Pending { task: 8, kind: expected }]);
    }
}

#[test]
fn pending_dependencies_keep_the_order_the_task_names_them_in() {
    let (_, mut env) = two_forges();
    env.limits.tasks.dependencies = 2;
    let fixture = task_rows::live_procedure(&env, 1, CONNECTOR, CHANGE_CODE);
    let template = fixture.task(1).unwrap().clone();
    // Each upstream change is named by its task number, its branch and the byte its checked head repeats.
    let upstreams: [(u64, &[u8], u8); 2] = [(8, b"temper/8", 8), (9, b"temper/9", 9)];
    for names in [[8, 9], [9, 8]] {
        let (mut forge, _) = two_forges();
        let mut row = template.clone();
        row.number = 7;
        row.dependencies = Box::new(names);
        row.waiting_on = Box::new([8, 9]);
        let mut live = [row, template.clone(), template.clone()];
        for (at, (number, _, _)) in upstreams.iter().enumerate() {
            live[at + 1].number = *number;
            live[at + 1].part = tasks::ExecutorPart::new(tasks::Executor::Procedure { connector: 0, code: 2 });
            live[at + 1].waiting_on = Box::new([]);
        }
        let mut jig = task_rows::empty(&env.limits, 7);
        drop(task_rows::restore_live(&mut jig, &env, Box::new(live)));
        for row in jig.view_tasks() {
            task_rows::tell_procedure(&mut forge, &jig, CONNECTOR, row.number);
        }
        for (number, branch, byte) in upstreams {
            let mut upstream = change_row(None);
            upstream.task = number;
            upstream.change.task = number;
            upstream.repository.forge = 3;
            upstream.base = b"main".as_slice().into();
            upstream.branch = branch.into();
            upstream.change.last_checked = Some([byte; 32]);
            restore(&mut forge, &env, forge::Stored::Change(Box::new(upstream)));
        }
        let pending = crate::landing::pending(&forge, CONNECTOR, &env, 7, change_row(None).repository, b"main");
        assert_eq!(
            pending.as_ref(),
            names.map(|task| change::Pending {
                task,
                kind: change::PendingKind::Change { checked: Some([u8::try_from(task).unwrap(); 32]), kept: false }
            })
        );
    }
}
