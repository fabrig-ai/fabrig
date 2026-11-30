//! A shared dependency's readiness settles before sealing a train (domain/landing-turn.md, 2).
use super::super::{Domain, Limits, Work, forge, forge_change as change, tasks};
use alloc::boxed::Box;
use skein_lib::{Env, List, Queue};

const LATCH: u64 = 7;

#[expect(
    clippy::too_many_lines,
    reason = "one root fixture couples the shared dependency, gated changes and due task steps"
)]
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
        forge::Event::Connection {
            forge: 1,
            state: forge::Connection::Connected { id: 1, login: b"bot".as_slice().into() },
        },
        &mut Queue::uncapped(),
    );
    super::fresh_procedure_forge(&mut domain, &env);
    let (fixture, _, task) = crate::tests::live_task(None, tasks::Executor::Procedure { connector: 0, code: 2 });
    let template = fixture.engine.core().tasks.task(task).unwrap();
    let mut batch = List::with_capacity(4);
    for number in core::iter::once(LATCH).chain(changes.iter().copied()) {
        batch
            .push(tasks::New {
                recipe: None,
                recipes: None,
                symbols: Box::new([]),
                charter: None,
                charter_scope: jig_domain_tasks::CharterScope::Project,
                number,
                project: 1,
                label: 0,
                flags: tasks::Flags::PLAIN,
                executor: tasks::Executor::Procedure { connector: 0, code: 2 },
                llm: None,
                spec: tasks::Spec {
                    parameters: if number == LATCH {
                        Box::new([])
                    } else {
                        Box::new([
                            tasks::Parameter::Resource { name: 1, connector: 0, resource: forge::tag(1, 1) },
                            tasks::Parameter::Bytes { name: 2, value: b"main".as_slice().into() },
                        ])
                    },
                    ..template.spec.clone()
                },
                contract: if number == LATCH {
                    tasks::Contract::Report { words: 32 }
                } else {
                    tasks::Contract::Change { connector: 0, kind: 1, words: 32, choices: Box::new([]) }
                },
                deadline: tasks::Deadline::Named,
                authority: template.authority.clone(),
                numbers: template.numbers,
                funder: tasks::Funder::Period { project: 1, period: 1 },
                dependencies: if number == LATCH { Box::new([]) } else { Box::new([LATCH]) },
                holdings: Box::new([]),
                wake: tasks::WakePolicy::DEFAULT,
                recurring: None,
                tracked: None,
            })
            .unwrap();
    }
    let mut made = Queue::uncapped();
    crate::tests::step_core_for_test(
        &mut domain.engine,
        &crate::limits::environment_core(&env),
        jig_domain_core::Event::Tasks(tasks::Event::Make {
            reads_project: false,
            maker: None,
            places: Box::new([]),
            reply_to: super::super::super::internal(u64::MAX),
            creator: tasks::Party::Deployment { project: 1 },
            batch: batch.into_boxed(),
        }),
        &mut made,
    );
    assert!(domain.engine.core().tasks.task(LATCH).is_some(), "{made:?}");
    for task in changes {
        assert_eq!(domain.engine.core().tasks.task(*task).unwrap().waiting_on.as_ref(), &[LATCH]);
        let mut row = super::change_row(Some(*task));
        row.task = *task;
        row.change.task = *task;
        let repository = super::adopted(1);
        row.repository = repository.provider;
        row.branch =
            super::super::tree_branch(&repository, *task, b'c', *task, None, env.limits.forge.name_bytes).unwrap();
        row.change.way = change::Way::Turn;
        row.change.state = change::State::Gating { head: super::SHA1, asked: Box::new([1]) };
        row.change.gates = Box::new([change::Gate {
            number: 1,
            kind: change::GateKind::Agent,
            blocking: true,
            freshness: change::Freshness::Exact,
            eager: false,
        }]);
        row.verdicts = Box::new([change::GateReport {
            revision: 0,
            number: 1,
            head: super::SHA1,
            status: change::Status::Passed,
        }]);
        row.change.last_head = Some(super::SHA1);
        super::restore_forge_with_engine_waits(&mut domain, &env, forge::Stored::Change(Box::new(row)));
    }
    super::turn_project(&mut domain);
    assert!(domain.forge.project_batch(1, 3));
    domain.work.push(Work::Tasks(tasks::Event::Procedure {
        reads_project: false,
        reply_to: super::super::super::internal(u64::MAX),
        task: LATCH,
        step: 1,
        read: None,
        decision: tasks::ProcedureDecision::new(tasks::StepEnd::Result(tasks::TaskResult::Report {
            words: b"Ready together".as_slice().into(),
        })),
    }));
    super::judge_trains(&mut domain, &env);
    let timer = jig_domain_core::Timer::Activate;
    let mut offered = List::with_capacity(env.limits.tasks.tasks);
    for _ in 0..env.limits.tasks.tasks {
        if domain.engine.core().due(env.now, env.wall) != Some(timer) {
            break;
        }
        let mut decision = crate::Decision::decide(&mut domain.journal, &env.limits.journal);
        let outputs = crate::engine::fire(&mut domain.engine, &env, timer);
        for output in &outputs {
            if let jig_domain_core::engine::Out::Ask(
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
    assert_ne!(domain.engine.core().due(env.now, env.wall), Some(timer));
    for task in changes {
        assert!(offered.as_slice().contains(task), "its readiness step has been handed off: {offered:?}");
        let row = domain.engine.core().tasks.task(*task).unwrap();
        assert!(row.waiting_on.is_empty(), "the shared non-change dependency ended");
        assert!(domain.engine.core().tasks.procedure_due(*task).is_some(), "its readiness reevaluation is due: {task}");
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
    let mut answered = Queue::uncapped();
    answered.push(forge::Request::ChangeDecision {
        task,
        decision: change::Decision::Ready,
        entry: None,
        evidence: None,
        close_at: None,
        close_refusal: None,
    });
    domain.work.push(Work::ForgeSettings(answered));
    super::judge_trains(domain, env);
    assert!(!domain.forge.change(task).unwrap().settling, "its first decision consumed the release");
    assert!(
        domain.engine.core().tasks.procedure_due(task).is_none(),
        "readiness read settled: {:?}",
        domain.engine.core().tasks.task(task)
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
