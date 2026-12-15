//! Contract of the kit's ports at the testing root's released boundary.
use jig_conformance::{
    Harness,
    referee::{Observed, Snapshot},
    scenarios::{Action, Scenario, ScenarioApplication},
    store_check::{self, StoreChecks},
};
use jig_conformance_world::{Config, Testing, actions, fixture, negative, traced_world};
use jig_domain_core as core;
use jig_domain_tasks as tasks;
use jig_fake_workers::Script;
use jig_test_domain::{Key, Record};

use std::{cell::Cell, rc::Rc};

#[test]
fn connector_continuation_goes_back_and_the_release_reaches_its_system() {
    let mut world = traced_world(Config::new(31, false, 2, None), 31, true);
    world.drain().expect("startup");
    assert_eq!(world.peers.assignments.len(), 1, "the kit independently played the host assignment");
    let (task, _) = world.peers.assignments[0];
    actions::effect(&mut world, 1);
    world.drain().expect("committed effect");
    let observed = world.systems.fakes[0].observed();
    assert_eq!(observed.len(), 1, "Own carried the system request to the connector's fake");
    assert_eq!(observed[0].key.task, task);
    assert!(observed[0].applied, "the connector took its released continuation");
    assert!(world.systems.fakes[1].observed().is_empty(), "no other system took the request");
}

fn ending_world(ending: Script) -> Harness<Testing> {
    let config = Config::new(31, false, 1, Some(Scenario::QueryWatchedWhileTasksEnd));
    let mut fixture = fixture(&config);
    fixture.workers[0].scripts = vec![Box::new([
        Script::ForBrief { contains: b"work".as_slice().into() },
        Script::Turn { body: b"read the task".as_slice().into(), cost: 1, read: None },
        ending,
    ])];
    Harness::with_trace(config, fixture, 31, true)
}

fn delegate_tool(input: &[u8]) -> Harness<Testing> {
    ending_world(Script::Call(jig_fake_workers::Call::Tool {
        tool: b"delegate".as_slice().into(),
        input: input.into(),
    }))
}

#[test]
fn a_jig_script_tool_delegates_a_procedure_and_answers_its_run() {
    let mut world = delegate_tool(br#"{"batch":[{"executor":{"kind":"procedure","connector":1,"code":1},"spec":{"words":"procedure delegate"},"contract":{"kind":"report","words":100},"authority":{"tools":0,"grants":[],"delegation":{"kinds":[],"tasks":0,"depth":0},"budget":{"spend":1},"notes":0}}]}"#);
    world.drain().unwrap_or_else(|error| panic!("{error:?}\n{}", world.trace.join("\n")));
    let (task, attempt) = world.peers.assignments[0];
    assert!(
        world.store.rows.values().any(|row| matches!(row,
            Record::Core(core::Record::Tasks(tasks::Stored::Live(member) | tasks::Stored::Ended(member)))
                if member.requester == tasks::Party::Task(task)
                    && member.executor() == (tasks::Executor::Procedure { connector: 1, code: 1 })
        )),
        "the operation makes the requested procedure"
    );
    assert!(matches!(world.peers.calls.as_slice(), [core::CallPart::Delegated(_)]));
    assert!(matches!(world.peers.workers[0].call_answers.as_slice(), [(caller, activation, _, text)]
        if (*caller, *activation) == (task, attempt) && text.starts_with(b"Delegated")));
}

#[test]
fn a_bad_jig_script_tool_answers_the_error_without_a_decision() {
    let mut world = delegate_tool(b"{}");
    world.drain().expect("decode error settles at the worker");
    let (task, attempt) = world.peers.assignments[0];
    assert_eq!(
        world.peers.workers[0].call_answers,
        [(task, attempt, 2, b"delegate: the field batch is missing".as_slice().into())]
    );
    assert!(world.peers.calls.is_empty(), "the engine did not decide an act");
    assert!(
        !world.store.rows.values().any(|row| matches!(row,
            Record::Core(core::Record::Tasks(tasks::Stored::Live(member) | tasks::Stored::Ended(member)))
                if member.requester == tasks::Party::Task(task)
        )),
        "no member was created"
    );
}

#[test]
fn scripted_outcome_reaches_the_stand_and_ends_the_task_with_its_report() {
    let mut world = ending_world(Script::FinishOutcome { outcome: b"report:done".as_slice().into() });
    world.drain().expect("the report settles and the referee holds");
    assert_eq!(ended_report(&world), b"done");
}

#[test]
fn a_stand_can_mark_a_scripted_outcome_invalid() {
    let mut world = ending_world(Script::FinishOutcome { outcome: b"invalid:done".as_slice().into() });
    world.drain().expect("the invalid answer is handled by the engine");
    let (task, _) = world.peers.assignments[0];
    world.advance(1_000_000_000);
    world.drain().expect("the retry exhausts the invalid-answer allowance and the referee holds");
    let key = Key::Core(core::Key::Tasks(tasks::Key::Live(task)));
    let Some(Record::Core(core::Record::Tasks(tasks::Stored::Live(row)))) = world.store.rows.get(&key) else {
        panic!("an invalid scripted outcome does not finish the task");
    };
    assert!(matches!(&row.phase, tasks::Phase::Held { why: tasks::Hold::Failures(tasks::Class::Invalid), .. }));
}

#[test]
fn the_stand_can_add_a_part_to_the_kits_report_without_changing_its_result() {
    for (report, part) in [(b"plain report".as_slice(), "part: None"), (b"with part", "part: Some((Connector(1)")] {
        let mut world = ending_world(Script::Finish { report: report.into() });
        world.drain().expect("the report settles and the referee holds");
        assert_eq!(ended_report(&world), report);
        let input = world.trace.iter().find(|line| line.starts_with("input ") && line.contains("Ended(Ended {"));
        assert!(input.is_some_and(|line| line.contains(part)), "the root receives the stand's ending: {input:?}");
    }
}

fn ended_report(world: &Harness<Testing>) -> &[u8] {
    let [(task, _)] = world.peers.assignments.as_slice() else { panic!("one assignment") };
    let key = Key::Core(core::Key::Tasks(tasks::Key::Ended(*task)));
    let Some(Record::Core(core::Record::Tasks(tasks::Stored::Ended(row)))) = world.store.rows.get(&key) else {
        panic!("the protocol's reading ends the task");
    };
    let tasks::Phase::Ended(tasks::Ending::Done(tasks::TaskResult::Report { words, .. })) = &row.phase else {
        panic!("expected the report in the task's ending, found {:?}", row.phase);
    };
    words
}

#[test]
fn rehearsal_stops_before_the_store_switch() {
    let mut world = actions::world(31, false);
    let switches = Rc::new(Cell::new(0));
    world.store.watch_switch(Rc::clone(&switches));
    world.drain().expect("live startup");
    assert_eq!(switches.get(), 1, "the live start asked the store to switch");
    assert!(world.store.applied > 0, "check a committed snapshot");

    world.check_store().expect("the snapshot opens up to its switch");
    assert_eq!(switches.get(), 1, "the rehearsal asked no store to switch");
}

#[test]
fn rehearsal_names_the_refused_phase_and_record_from_the_start_report() {
    let mut world = negative::world(negative::Fault::UnlinkedTask);
    world.store_checks(StoreChecks::every());
    let finding = world.drain().expect_err("rehearsal refused the task's absent project");
    let failure = core::start::Failure::Link {
        record: core::Key::Tasks(tasks::Key::Live(1)),
        linked: core::start::Linked::Project(999),
    };
    let expected = store_check::finding(world.store.applied, "Link", &format!("{failure:?}"));
    assert_eq!(finding.why.lines().next(), Some(format!("seed 31: {expected}").as_str()));
}

#[test]
fn opening_replays_the_period_only_until_its_commit_survives() {
    let mut world = traced_world(Config::new(31, false, 2, None), 31, true);
    for _ in 0..world.referee.policy.story_steps {
        assert!(world.iterate().expect("start progress"));
        if world.peers.ready {
            break;
        }
    }
    assert!(world.peers.ready, "the first start opens admission");
    let period = Key::Core(core::Key::Tasks(tasks::Key::Ledger(tasks::Funder::Period { project: 1, period: 1 })));
    let periods = |world: &Harness<Testing>| {
        world.trace.iter().filter(|line| line.starts_with("input Event(Engine(Application(Period")).count()
    };
    world.store.fault(jig_core_kit::Fault::Fail { commit: world.store.applied + 1 });
    for _ in 0..world.referee.policy.story_steps {
        let progress = world.iterate().expect("first opening is observed");
        if periods(&world) == 1 || !progress {
            break;
        }
    }
    assert_eq!(periods(&world), 1, "the first opening supplied its period");
    assert!(!world.store.rows.contains_key(&period), "the cut loses that period");

    world.crash().expect("cold before the period commit");
    world.drain().expect("opening resupplies the period");
    assert_eq!(periods(&world), 2);
    assert!(world.store.rows.contains_key(&period));

    world.crash().expect("cold after the period commit");
    world.drain().expect("opening skips the period in the store");
    assert_eq!(periods(&world), 2);
    assert!(world.store.rows.contains_key(&period));
}

#[test]
fn drained_records_the_applied_commit_in_the_referee() {
    let mut world = actions::world(31, false);
    world.drain().expect("startup");
    actions::stop(&mut world);
    world.drain().expect("drained at the last applied commit");
    let applied = world.store.applied;
    assert_eq!(world.peers.drained, [applied]);
    let finding = world
        .referee
        .observe(world.clock().now, Observed::Durable { number: applied + 1, snapshot: Snapshot::default() })
        .expect_err("the referee saw the drain barrier");
    assert_eq!(finding.why, format!("CommitAfterDrained {{ number: {} }}", applied + 1));
}

#[test]
fn advancing_moves_time_then_due_steps_the_task_deadline_once() {
    const PAST_GRACE: u64 = 20_000_000_000;
    let mut world = traced_world(Config::new(31, false, 2, None), 31, true);
    world.drain().expect("live task waits");
    Testing::action(&mut world, Action::CancelWithGrace).expect("party requests cancellation with a grace");
    world.drain().expect("task keeps its grace deadline");
    let (task, _) = world.peers.assignments[0];
    let ended = Key::Core(core::Key::Tasks(tasks::Key::Ended(task)));
    assert!(!world.store.rows.contains_key(&ended));
    let trace_at = world.trace.len();
    world.advance(PAST_GRACE);
    assert_eq!(world.trace.len(), trace_at, "advance itself steps nothing");
    world.drain().expect("the root's due deadline ends the task");
    assert!(world.store.rows.contains_key(&ended));
    assert_eq!(world.trace[trace_at..].iter().filter(|line| line == &"input Event(Timer(Tasks))").count(), 1);
    assert!(!world.iterate().expect("nothing queued or due"));
}
