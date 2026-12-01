//! Removal cancels procedure tasks through their existing control path
//! (temper/docs/design/domain/forge/adoption-connection.md, 1).

use jig_domain_contract::{Connector, Up, procedures};
use jig_domain_core as core;
use jig_domain_core::test_access;
use jig_domain_tasks as tasks;
use skein_lib::{Env, Queue, ReplyTo, Token};
use temper_engine_domain_forge as forge;

fn procedure() -> (crate::Domain, Env<crate::Limits>, u64) {
    let (mut domain, env) = super::resume_fixture::root();
    let goal = crate::fresh(&mut test_access::core_mut(&mut domain.engine).counters, crate::Family::Task).unwrap();
    let task_env = env.with(env.limits.tasks);
    let mut out = Queue::uncapped();
    let executor = tasks::Executor::Procedure { connector: domain.config.forge_connector, code: 2 };
    let mut new = super::funded_task(goal, 1, executor, super::held_assignment().run.authority);
    new.spec.words = b"live goal".as_slice().into();
    for event in [
        tasks::Event::Restored,
        tasks::Event::OpenPeriod { reply_to: ReplyTo::new(Token::new(2)), project: 1, period: 1, budget: 100 },
        super::plain_task_batch(ReplyTo::new(Token::new(3)), tasks::Party::Deployment { project: 1 }, Box::new([new])),
    ] {
        tasks::step(&mut test_access::core_mut(&mut domain.engine).tasks, &task_env, event, &mut out);
        while out.pop().is_some() {}
    }

    (domain, env, goal)
}

#[test]
fn a_removed_changes_cancel_ends_its_procedure_even_while_held() {
    for held in [false, true] {
        let (mut domain, env, task) = procedure();
        let task_env = env.with(env.limits.tasks);
        let mut out = Queue::uncapped();
        if held {
            tasks::step(
                &mut test_access::core_mut(&mut domain.engine).tasks,
                &task_env,
                tasks::Event::HoldTask { task, why: tasks::Hold::Effects },
                &mut out,
            );
            while out.pop().is_some() {}
        }
        // Direct task-child steps bypass the Made and Held notices.
        super::fixture_procedure(&mut domain, task);
        let mut forge_out = Queue::uncapped();
        forge_out.push(forge::Request::ChangeDecision {
            task,
            decision: temper_engine_domain_forge_change::Decision::Cancel,
            entry: None,
            evidence: None,
            close_at: None,
            close_refusal: None,
        });
        let mut decision = crate::Decision::decide(&mut domain.journal, &env.limits.journal);
        crate::route::forge_route::outputs(&mut domain, &env, &mut decision, &mut forge_out);
        let Some(crate::Work::Connector(
            connector,
            up @ Up::Procedures(procedures::Up::Control { control: procedures::Control::Cancel(_), .. }),
        )) = domain.work.pop()
        else {
            panic!("task cancel routed")
        };
        assert_eq!(connector, Connector(domain.config.forge_connector));
        assert!(domain.work.is_empty());
        let mut cancelled = false;
        let mut outputs = crate::engine::step(&mut domain.engine, &env, core::Event::Connector(connector, up));
        for event in [tasks::Event::EffectsSettled { task }, tasks::Event::Settled { task }] {
            for output in super::drive_task(&mut domain, &env, event).into_boxed() {
                outputs.push(output);
            }
        }
        for output in &outputs {
            if let core::Request::Write(core::Write::Save(core::Record::Tasks(tasks::Stored::Ended(row)))) = output {
                assert_eq!(row.number, task);
                let tasks::Phase::Ended(tasks::Ending::Cancelled { .. }) = row.phase else {
                    panic!("cancel ends the procedure as cancelled");
                };
                cancelled = true;
            }
        }
        assert!(cancelled, "cancel follows the task's settlement to its terminal");
    }
}
