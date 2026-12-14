//! Starts retain durable diagnostic answers (jig/docs/design/domain/engine/restart.md).

use jig_core_kit::fixtures::start::{Exchange, Start};
use jig_core_world::{
    fixtures,
    world::{Setup, World, fixture},
};
use jig_domain_core::test_access;
use jig_domain_core::{self as core, engine::Engine, start::Phase};
use jig_domain_people as people;
use jig_domain_tasks as tasks;
use jig_test_domain as root;
use jig_test_domain::test_support as domain_test;
use skein_lib::{Env, Queue, ReplyTo, Time, Token, Wall};

const SEED: u64 = 2901;

fn stored(world: &World) -> Start {
    let (config, limits) = fixture(SEED, false);
    let engine = jig_test_profile::new_engine(config.core, &limits.engine).expect("configured engine");
    restored(engine, world, Env { now: Time::ZERO, wall: Wall::from_nanos(10), limits: limits.engine })
}

pub(super) fn restored(engine: Engine, world: &World, env: Env<core::Limits>) -> Start {
    let mut start = Start::new(engine, env, false);
    for range in core::RestoreRange::LIVE {
        for (key, record) in &world.store.rows {
            if let root::Key::Core(key) = key
                && range.admits(key)
            {
                let root::Record::Core(record) = record else { panic!("jig live row") };
                start.record(record.clone());
                assert!(start.next.is_some(), "stored row is kept");
                assert_eq!(test_access::core(&start.engine).start_failure(), None);
            }
        }
    }
    start
}

fn linked(start: &mut Start) {
    start.link();
    assert!(matches!(start.next, Some(Exchange::Commit(_))) || start.phases.last() == Some(&Some(Phase::Sweep)));
}

/// The `Op::Introduce` arm of `op_tool_kind` (`jig/crates/jig-domain-core/src/routing/run/calls.rs`) gates on the left
/// for an unknown right, letting the tasks child return `MessageRefused(Problem { task: Some(right), why: Unknown })`.
/// Start-link and replay preserve both the diagnostic and its retained rendering.
#[test]
fn unknown_introduction_target_replays_its_original_diagnostic_after_start_link() {
    let mut world = World::new(Setup { seed: SEED, ..Setup::default() });
    world.hold_procedures = true;
    world.delegate();
    world.tool_call(b"introduce", br#"{"left":2,"right":18446744073709551615}"#, true);
    let key = world.call_key(2);
    let original = domain_test::core_mut(&mut world.domain).call_record(key).expect("durable diagnostic");
    assert!(matches!(&original.part, core::CallPart::MessageRefused(problem)
        if problem.task == Some(u64::MAX) && problem.why == tasks::Refusal::Unknown));
    let answer = world.host_answers.last().expect("rendered diagnostic").1.answer.clone();
    assert_eq!(original.settled.as_ref().expect("retained rendering").answer, answer);
    let mut h = stored(&world);
    linked(&mut h);
    assert_eq!(test_access::core(&h.engine).call_record(key), Some(original.clone()));
    assert!(
        matches!(test_access::core(&h.engine).replay_call(key), Some(core::CallReplay::Core(part)) if part == original.part)
    );
    assert_eq!(
        test_access::core(&h.engine).call_record(key).expect("replayed record").settled.expect("same rendering").answer,
        answer
    );
}

#[test]
fn retained_malformed_create_keeps_and_replays_the_original_refusal() {
    let mut world = World::new(Setup { seed: SEED, ..Setup::default() });
    let mut member = jig_test_profile::fixtures::people_member(b"malformed", 1);
    member.executor = people::TaskExecutor::Procedure { connector: 0, code: 0 };
    let ask = jig_domain_people::PartyIntent::one(
        jig_domain_contract::requests::ApplicationScope::Project(1),
        jig_domain_contract::ops::Op::Create { batch: jig_domain_contract::ops::Batch::People(Box::new([member])) },
    );
    let key = people::RequestKey { person: 1, key: [91; 16] };
    let sign_in = world.sign_in.expect("owner sign-in");
    fixtures::ask_as(&mut world, sign_in, 91, ask.clone());
    let Some(people::Reply::Outcome(original @ people::Outcome::Refused(_))) = world.people_answers.last() else {
        panic!("malformed Create has a permanent refusal: {:?}", world.people_answers.last());
    };
    let original = original.clone();
    let mut h = stored(&world);
    linked(&mut h);
    h.open();
    let (stored, outcome) = test_access::core(&h.engine)
        .people
        .next_answer(Some(people::RequestKey { person: 1, key: [90; 16] }))
        .expect("retained malformed Create");
    assert_eq!(stored, key);
    assert_eq!(*outcome, original);
    let mut out = Queue::uncapped();
    people::step(
        &mut test_access::core_mut(&mut h.engine).people,
        &h.env.with(h.env.limits.people),
        people::Event::Act {
            act: Box::new({
                let intent = ask;
                jig_domain_contract::ops::Act {
                    by: jig_domain_contract::ops::Actor::Party {
                        reply: ReplyTo::new(Token::new(900)),
                        sign_in: world.sign_in.expect("owner sign-in"),
                        key: key.key,
                    },
                    scope: intent.scope,
                    ops: intent.ops,
                    compound: intent.compound,
                }
            }),
            models: Box::new([]),
        },
        &mut out,
    );
    assert_eq!(
        out.pop(),
        Some(people::Request::Reply { to: ReplyTo::new(Token::new(900)), reply: people::Reply::Outcome(original) })
    );
    assert!(out.is_empty());
}

#[test]
fn recurring_lifetime_count_past_live_capacity_survives_start_link() {
    let world = World::new(Setup { seed: SEED, ..Setup::default() });
    let mut h = stored(&world);
    let task = test_access::core(&h.engine).tasks.task(1).expect("standing root");
    let parent = task.funder;
    let funder = tasks::Funder::Recurring { project: 1, task: 1, period: 1 };
    let made = h.env.limits.tasks.tasks.checked_add(1).expect("small live capacity");
    h.record(core::Record::Tasks(tasks::Stored::Ledger(tasks::FundingRecord {
        period: None,
        funder,
        parent: Some(parent),
        numbers: tasks::Numbers { budget: 100, spent: 0, spent_below: 0, reserved: 0 },
        made,
        closed: false,
    })));
    linked(&mut h);
    assert_eq!(test_access::core(&h.engine).tasks.funding(funder).expect("retained recurring funding").made, made);
}

/// Restore the direct core through durable Wires before testing runtime inputs.
pub(super) fn reopen(engine: Engine, world: &World, env: &Env<core::Limits>) -> Engine {
    let mut start = restored(engine, world, Env { now: env.now, wall: env.wall, limits: env.limits });
    linked(&mut start);
    start.open();
    assert!(test_access::core(&start.engine).start_opened());
    start.engine
}

#[test]
fn a_store_that_fails_a_link_refuses_the_start_naming_both() {
    use core::start::{Failure, Linked};
    type Plant = fn(&mut World);
    let rows: [(&str, Plant, core::Key, Linked); 4] = [
        (
            "requester",
            |world| {
                let mut row = fixtures::live_row(world, 1).clone();
                row.number = 199;
                row.requester = tasks::Party::Person(102);
                world
                    .store
                    .seed(Box::new([root::Record::Core(core::Record::Tasks(tasks::Stored::Live(Box::new(row))))]));
            },
            core::Key::Tasks(tasks::Key::Live(199)),
            Linked::Record(core::Key::People(people::Key::Person(102))),
        ),
        (
            "project",
            |world| {
                let mut row = fixtures::live_row(world, 1).clone();
                row.project = 99;
                world
                    .store
                    .seed(Box::new([root::Record::Core(core::Record::Tasks(tasks::Stored::Live(Box::new(row))))]));
            },
            core::Key::Tasks(tasks::Key::Live(1)),
            Linked::Project(99),
        ),
        (
            "proof",
            |world| {
                world.delegate();
                let mut proof = world
                    .store
                    .rows
                    .values()
                    .find_map(|record| match record {
                        root::Record::Core(core::Record::Core(core::CoreRecord::RunProof(proof))) => {
                            Some(proof.clone())
                        }
                        _ => None,
                    })
                    .expect("delegated run proof");
                proof.task = 99;
                world.store.seed(Box::new([root::Record::Core(core::Record::Core(core::CoreRecord::RunProof(proof)))]));
            },
            core::Key::Core(core::CoreKey::RunProof(99)),
            Linked::Record(core::Key::Tasks(tasks::Key::Live(99))),
        ),
        (
            "connector",
            |world| {
                world.store.seed(Box::new([
                    root::Record::Core(core::Record::Core(core::CoreRecord::Projection(
                        core::ProjectionRecord::GoalWords { goal: 1, task: 1, words: Box::new([]) },
                    ))),
                    root::Record::Core(core::Record::Core(core::CoreRecord::Projection(
                        core::ProjectionRecord::GoalHot {
                            goal: core::ProjectionGoalHot {
                                number: 1,
                                project: 1,
                                priority: 0,
                                phase: tasks::Phase::Waiting,
                            },
                            pending: Box::new([99]),
                            changed: true,
                            fed_at: None,
                        },
                    ))),
                ]));
            },
            core::Key::Core(core::CoreKey::Projection(core::ProjectionKey::Goal(1))),
            Linked::Connector(99),
        ),
    ];
    for (name, plant, record, linked) in rows {
        let mut world = World::new(Setup { seed: SEED, ..Setup::default() });
        // The planted store deliberately violates the writer promises.
        world.observer.record();
        plant(&mut world);
        world.broken();
        let before = world.store.rows.clone();
        let commits = world.store.applied;
        world.restart(SEED, false);
        assert_eq!(
            world.domain.start_failure().map(|(_, failure)| failure),
            Some(Failure::Link { record, linked }),
            "{name}"
        );
        assert!(!world.domain.ready(), "{name}");
        assert_eq!(world.store.rows, before, "{name}");
        assert_eq!(world.store.applied, commits, "{name}");
        assert!(!world.restart_steps.contains(&Phase::Sweep), "{name}");
    }
}

pub(super) use crate::first_support::first;
