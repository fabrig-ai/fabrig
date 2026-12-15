//! A shared dependency's readiness settles before sealing a train (domain/landing-turn.md, 2).
use super::super::{Domain, Limits, Work, forge, forge_change as change};
use alloc::boxed::Box;
use jig_domain_core::test_access;
use jig_domain_tasks as tasks;
use skein_lib::{Env, List, Queue};

const LATCH: u64 = 7;

fn kept_changes(changes: &[u64]) -> (Domain, Env<Limits>) {
    let mut limits = crate::tests::resume_fixture::limits();
    // The latch and three changes leave a fifth place for their landing task.
    limits.tasks.tasks = 5;
    limits.tasks.project_tasks = 5;
    limits.people.inbox_tasks = 10;
    limits.tasks.tree_tasks = 4;
    limits.tasks.batch = 4;
    limits.tasks.batch_bytes = 16_384;
    limits.forge.landing_members = 3;
    limits.tasks.holdings = limits.forge.landing_members;
    let (mut domain, env) = super::procedure_root_with_limits(limits);
    forge::step(
        &mut domain.forge,
        &crate::translate::environment_forge(&env),
        super::connected_forge(),
        &mut Queue::uncapped(),
    );
    super::fresh_procedure_forge(&mut domain, &env);
    let (fixture, _, task) = crate::tests::live_task(None, tasks::Executor::Procedure { connector: 0, code: 2 });
    let template = test_access::core(&fixture.engine).tasks.task(task).unwrap();
    let mut batch = List::with_capacity(4);
    for number in core::iter::once(LATCH).chain(changes.iter().copied()) {
        let mut new = super::batched_change_task(number, template, (number != LATCH).then_some(1));
        new.contract = if number == LATCH {
            tasks::Contract::Report { words: 32 }
        } else {
            tasks::Contract::Change { connector: 0, kind: 1, words: 32, choices: Box::new([]) }
        };
        new.dependencies = if number == LATCH { Box::new([]) } else { Box::new([LATCH]) };
        batch.push(new).unwrap();
    }
    let made = crate::tests::drive_task(
        &mut domain,
        &env,
        super::plain_task_batch(
            super::super::super::internal(u64::MAX),
            tasks::Party::Deployment { project: 1 },
            batch.into_boxed(),
        ),
    );
    assert!(test_access::core(&domain.engine).tasks.task(LATCH).is_some(), "{made:?}");
    for task in changes {
        assert_eq!(test_access::core(&domain.engine).tasks.task(*task).unwrap().waiting_on.as_ref(), &[LATCH]);
        let mut row = super::turn_change(*task, &env);
        super::passed_agent_gate(&mut row);
        super::restore_forge_with_engine_waits(&mut domain, &env, forge::Stored::Change(Box::new(row)));
    }
    super::turn_project(&mut domain);
    assert!(domain.forge.project_batch(1, 3));
    crate::tests::queue_task(
        &mut domain,
        tasks::Event::Procedure {
            reads_project: false,
            reply_to: super::super::super::internal(u64::MAX),
            task: LATCH,
            step: 1,
            read: None,
            decision: tasks::ProcedureDecision::new(tasks::StepEnd::Result(tasks::TaskResult::Report {
                raised: Box::new([]),
                words: b"Ready together".as_slice().into(),
            })),
        },
    );
    super::judge_trains(&mut domain, &env);
    let timer = jig_domain_core::Timer::Activate;
    let mut offered = List::with_capacity(env.limits.tasks.tasks);
    for _ in 0..env.limits.tasks.tasks {
        if test_access::core(&domain.engine).due(env.now, env.wall) != Some(timer) {
            break;
        }
        let mut decision = crate::Decision::decide(&mut domain.journal, &env.limits.journal);
        let outputs = crate::engine::fire(&mut domain.engine, &env, timer);
        for output in &outputs {
            if let jig_domain_core::Request::Ask(
                _,
                jig_domain_contract::Ask::Procedures(jig_domain_contract::procedures::Ask::Start { context, .. }),
            ) = output
            {
                offered.push(context.task).expect("bounded readiness hand-offs");
            }
        }
        crate::route::route_engine_requests(&mut domain, &env, &mut decision, outputs);
        crate::route::route_into(&mut domain, &env, &mut decision);
        crate::domain::close(&mut domain, &env, decision, &mut Queue::uncapped());
    }
    assert_ne!(test_access::core(&domain.engine).due(env.now, env.wall), Some(timer));
    for task in changes {
        assert!(offered.as_slice().contains(task), "its readiness step has been handed off: {offered:?}");
        let row = test_access::core(&domain.engine).tasks.task(*task).unwrap();
        assert!(row.waiting_on.is_empty(), "the shared non-change dependency ended");
        assert!(
            test_access::core(&domain.engine).tasks.procedure_due(*task).is_some(),
            "its readiness reevaluation is due: {task}"
        );
        assert!(domain.forge.change(*task).unwrap().settling, "the dependency release marked each change: {task}");
    }
    (domain, env)
}

/// Deliver the forge child's completed readiness read, one change at a time.
fn ready(domain: &mut Domain, env: &Env<Limits>, task: u64) {
    let mut row = domain.forge.change(task).unwrap().clone();
    row.change.state = change::State::Ready { head: super::SHA1, ready_since: env.wall };
    row.change.ready_since = Some(env.wall);
    domain.work.push(Work::Forge(forge::Event::Restore { record: forge::Stored::Change(Box::new(row)) }));
    super::queue_change_answer(domain, task, change::Decision::Ready);
    super::judge_trains(domain, env);
    assert!(!domain.forge.change(task).unwrap().settling, "its first decision consumed the release");
    assert!(
        test_access::core(&domain.engine).tasks.procedure_due(task).is_none(),
        "readiness read settled: {:?}",
        test_access::core(&domain.engine).tasks.task(task)
    );
}

#[test]
fn a_shared_dependency_forms_one_landing_after_all_three_readiness_reads_settle() {
    let changes = [8, 9, 10];
    let (mut domain, env) = kept_changes(&changes);
    for task in [10, 8] {
        ready(&mut domain, &env, task);
        assert!(domain.forge.landing_of(task).is_none(), "another readiness read is due");
    }
    ready(&mut domain, &env, 9);
    let landing = domain.forge.landing_of(8).expect("settled readiness forms at once");
    let row = domain.forge.landing(landing).unwrap();
    assert_eq!(row.landing.members.len(), changes.len());
    for (member, expected) in row.landing.members.iter().zip(changes) {
        assert_eq!(member.change, expected);
    }
    for task in changes {
        assert_eq!(domain.forge.landing_of(task), Some(landing));
    }
}

#[test]
fn a_lone_change_forms_as_soon_as_its_dependency_readiness_settles() {
    let (mut domain, env) = kept_changes(&[8]);
    ready(&mut domain, &env, 8);
    let landing = domain.forge.landing_of(8).expect("no other readiness is due");
    let row = domain.forge.landing(landing).unwrap();
    assert_eq!(row.landing.members.len(), 1);
    assert_eq!(row.landing.members[0].change, 8);
}
