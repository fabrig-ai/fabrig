//! Controls from a declared connector take the task entrance (jig/docs/design/domain/engine/peers.md, 5).

use crate::engine::{self, Class, Engine, Event, Peer, Request};
use crate::test_access;
use crate::tests::{make_tree, tree_core_with_write_hold};
use crate::{Limits, Record, Write};
use jig_domain_contract::{Ask, Connector, Up, procedures, resources};
use jig_domain_tasks as tasks;
use skein_lib::{Env, List, Queue, ReplyTo, Time, Token, Wall};

const CONNECTOR: Connector = Connector(2);
const PROJECT: u32 = 1;
const OWNER: tasks::Party = tasks::Party::Person(1);
const DEPLOYMENT: tasks::Party = tasks::Party::Deployment { project: PROJECT };
const ROOT: u64 = 1;
const FIRST: u64 = 2;
const HELD: u64 = 3;
const LAST: u64 = 4;
const PERIOD: u64 = 1;
const PERIOD_BUDGET: u64 = 1000; // The period opened by the tree fixture.
const REPLY: Token = Token::new(u64::MAX);
const REASON: &[u8] = b"work ended";
const MISSING_CHARTER: u32 = u32::MAX;

fn world() -> (Engine, Env<Limits>) {
    let (core, limits) = make_tree();
    (Engine::from_core(core), Env { now: Time::ZERO, wall: Wall::EPOCH, limits })
}

fn control(engine: &mut Engine, env: &Env<Limits>, by: tasks::Party, control: procedures::Control) -> Queue<Request> {
    let up = procedures::Up::Control { reply: ReplyTo::new(REPLY), by, control };
    let input = Event::Connector(CONNECTOR, Up::Procedures(up));
    assert_eq!(engine::class(&input), Class::New);
    let mut out = Queue::uncapped();
    engine::step(engine, env, input, &mut out);
    out
}

fn saved_phase(out: &Queue<Request>, task: u64) -> &tasks::Phase {
    for output in out {
        if let Request::Write(Write::Save(Record::Tasks(tasks::Stored::Live(row)))) = output
            && row.number == task
        {
            return &row.phase;
        }
    }
    panic!("no live save for {task}: {out:?}")
}

fn cancel(task: u64) -> tasks::Cancel {
    tasks::Cancel { task, reason: REASON.into(), grace: None, message: None }
}

fn release(task: u64) -> procedures::Release {
    procedures::Release { task, revision: None, again: None, message: None }
}

fn cancelled(out: &Queue<Request>, task: u64, by: tasks::Party) {
    let tasks::Phase::Closing(closing) = saved_phase(out, task) else { panic!("task {task} closes") };
    let tasks::Ending::Cancelled { reason, by: cancelled_by, .. } = &closing.ending else {
        panic!("task {task} is cancelled")
    };
    assert_eq!((*cancelled_by, reason.as_ref()), (by, REASON));
}

#[test]
fn connector_cancel_closes_the_deployments_whole_task_tree() {
    let (mut engine, env) = world();
    let out = control(&mut engine, &env, DEPLOYMENT, procedures::Control::Cancel(cancel(ROOT)));
    for task in [ROOT, FIRST, HELD, LAST] {
        cancelled(&out, task, DEPLOYMENT);
    }
}

#[test]
fn connector_fail_closes_with_the_supplied_failure_reason() {
    let (mut engine, env) = world();
    let fail = procedures::Fail { task: ROOT, reason: REASON.into() };
    let out = control(&mut engine, &env, DEPLOYMENT, procedures::Control::Fail(fail));
    let tasks::Phase::Closing(closing) = saved_phase(&out, ROOT) else { panic!("the failed task closes") };
    assert_eq!(closing.ending, tasks::Ending::Failed { reason: REASON.into() });
}

#[test]
fn connector_release_makes_the_held_task_due_again() {
    let (mut engine, env) = world();
    let out = control(&mut engine, &env, OWNER, procedures::Control::Release(release(HELD)));
    assert_eq!(*saved_phase(&out, HELD), tasks::Phase::Active(tasks::Active::Due));
}

fn compound(engine: &mut Engine, env: &Env<Limits>, then: procedures::Operation) -> Queue<Request> {
    let operations = List::from_boxed(Box::new([procedures::Operation::Cancel(cancel(FIRST)), then]));
    let control_case = procedures::Control::Compound {
        project: PROJECT,
        operations,
        period: PERIOD,
        pool_budget: 0,
        period_budget: PERIOD_BUDGET,
    };
    control(engine, env, OWNER, control_case)
}

#[test]
fn connector_compound_saves_both_controls_when_both_fit() {
    let (mut engine, env) = world();
    let out = compound(&mut engine, &env, procedures::Operation::Release(release(HELD)));
    cancelled(&out, FIRST, OWNER);
    assert_eq!(*saved_phase(&out, HELD), tasks::Phase::Active(tasks::Active::Due));
}

#[test]
fn connector_compound_saves_neither_when_a_later_control_refuses() {
    let (mut engine, env) = world();
    let before = test_access::core(&engine).tasks.task(FIRST).expect("first delegate").clone();
    let out = compound(&mut engine, &env, procedures::Operation::Release(release(LAST)));
    for output in &out {
        if let Request::Write(Write::Save(Record::Tasks(_))) = output {
            panic!("a refused compound must not write task rows: {out:?}");
        }
    }
    assert_eq!(test_access::core(&engine).tasks.task(FIRST), Some(&before));
}

#[test]
fn connector_repair_refusal_names_the_seed_to_resources() {
    let (mut core, limits) = tree_core_with_write_hold();
    let seed = core.repair_seed(PROJECT).expect("funded repair seed");
    let number = seed.number();
    let repair = procedures::Repair {
        seed,
        executor: tasks::Executor::Agent { charter: MISSING_CHARTER },
        spec: tasks::Spec {
            job: None,
            asks: false,
            words: b"repair".as_slice().into(),
            parameters: Box::new([]),
            inputs: Box::new([]),
        },
        contract: tasks::Contract::Report { words: limits.tasks.result_bytes },
        holdings: Box::new([]),
    };
    let mut engine = Engine::from_core(core);
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let input = Event::Connector(CONNECTOR, Up::Procedures(procedures::Up::Repair(Box::new(repair))));
    assert_eq!(engine::class(&input), Class::Taken);
    let mut out = Queue::uncapped();
    engine::step(&mut engine, &env, input, &mut out);
    let mut refused = None;
    for output in &out {
        if let Request::Ask(connector, Ask::Resources(resources::Ask::RepairRefused { repair, number, why })) = output {
            assert!(refused.replace((*connector, *repair, *number, why)).is_none());
        }
        if let Request::Now(Peer::Application(_)) = output {
            panic!("the refusal belongs to the resource connector, not the application: {out:?}");
        }
    }
    assert_eq!(refused, Some((CONNECTOR, Some(number), number, &tasks::Refusal::Executor)));
    assert!(test_access::core(&engine).tasks.task(number).is_none());
}
