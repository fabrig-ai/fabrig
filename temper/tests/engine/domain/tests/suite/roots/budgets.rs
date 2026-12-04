//! Fresh and kept deployment budgets (temper/docs/design/protocol/configuration/stock.md, 5).
use super::{PROJECT, World, assigned, live_task, worker};
use jig_domain_contract::{
    ops::{Act, Actor, Op},
    requests::ApplicationScope,
};
use jig_domain_core::{documents::Document, reads, settings::Budgets};
use jig_domain_tasks as tasks;
use skein_lib::{ReplyTo, Token};
use temper_engine_domain as engine;
use temper_engine_domain_world::{direct, protocol, starting};

const SHORT_BUDGET: u64 = 1; // One unit cannot fund the stock model's completions and reserve.
const START: u8 = 220;
const SWITCH: u8 = 221;
const WAKE: u8 = 222;
const WORKER: Token = Token::new(7);

fn fresh() -> (World, u64) {
    let defaults = starting::stock_defaults();
    let cap = defaults.rules.maximum_run_spend;
    let mut world = starting::method_world(starting::unadopted_with(&defaults), starting::REPORT_GOAL);
    worker(&mut world);
    (world, cap)
}

fn me(world: &mut World) -> Budgets {
    let reads::Answer::Document(document) = world.party_read(reads::Read::Frame) else { panic!("me read") };
    let Document::Frame(frame) = *document else { panic!("me frame") };
    frame.budgets
}

fn short_goal(world: &mut World) -> u64 {
    starting::start_goal(
        world,
        START,
        starting::goal_call(
            b"goal",
            PROJECT,
            b"Read the examples",
            jig_test_profile::fixtures::Goal { budget: SHORT_BUDGET, priority: 1, deadline: None },
        ),
    )
}

fn spend_on_goal(world: &mut World, task: u64, spend: u64) -> engine::Assignment {
    let run = assigned(world, task);
    let read = run.messages.last().map(|message| message.number);
    world.send(protocol::turn(WORKER, task, run.attempt, 1, spend, read, b"I read the examples."));
    world.oracle_settle();
    run
}

fn enforce(world: &mut World) {
    world.send(engine::Event::Party(engine::PartyInput::Act {
        act: Box::new(Act::one(
            Actor::Party {
                reply: ReplyTo::new(Token::new(u64::from(SWITCH))),
                sign_in: world.signed_in.expect("deployment owner signed in"),
                key: [SWITCH; 16],
            },
            ApplicationScope::Deployment,
            Op::SetBudgets { budgets: Budgets::On },
        )),
        carrying: None,
        models: Box::new([]),
        kinds: Box::new([]),
    }));
    world.oracle_settle();
}

fn assert_budget_hold(world: &mut World, task: u64) {
    world.oracle_settle();
    assert!(matches!(live_task(world, task).phase, tasks::Phase::Held { why: tasks::Hold::Budget, .. }));
}

#[test]
fn a_fresh_deployment_runs_a_short_goal_at_the_cap() {
    let (mut world, cap) = fresh();
    assert_eq!(me(&mut world), Budgets::Off);
    let task = short_goal(&mut world);
    let run = spend_on_goal(&mut world, task, cap);
    let numbers = live_task(&world, task).numbers;
    assert_eq!((numbers.budget, numbers.spent, run.run.budget), (SHORT_BUDGET, cap, cap));
    world.close();
}

#[test]
fn a_restart_keeps_budgets_on_and_holds_a_short_goal() {
    let (mut world, _) = fresh();
    enforce(&mut world);
    world.restart_same();
    world.renew_sign_in();
    assert_eq!(me(&mut world), Budgets::On);
    worker(&mut world);
    let task = short_goal(&mut world);
    assert_budget_hold(&mut world, task);
    world.close();
}

#[test]
fn the_owner_turns_budgets_on_at_the_next_run() {
    let (mut world, cap) = fresh();
    let task = short_goal(&mut world);
    let run = spend_on_goal(&mut world, task, cap);
    enforce(&mut world);
    let answer = world.protocol.answer(WORKER, task, run.attempt, cap, tasks::End::Parked, engine::Parts::none());
    world.send(answer);
    world.oracle_settle();
    let session = world.signed_in.expect("deployment owner signed in");
    world.send(direct::say_ask(session, task, WAKE));
    assert_budget_hold(&mut world, task);
    world.close();
}
