//! Fresh and kept deployment budgets (temper/docs/design/protocol/configuration/stock.md, 5).
use super::{PROJECT, World, live_task, worker};
use jig_domain_contract::{
    ops::{Act, Actor, Op},
    requests::ApplicationScope,
};
use jig_domain_core::{documents::Document, reads, settings::Budgets};
use jig_domain_tasks as tasks;
use skein_lib::{ReplyTo, Token};
use temper_engine_domain as engine;
use temper_engine_domain_world::starting;

const SHORT_BUDGET: u64 = 1; // One unit cannot fund the stock model's completions and reserve.
const START: u8 = 220;
const SWITCH: u8 = 221;

fn fresh() -> World {
    let defaults = starting::stock_defaults();
    let mut world = starting::method_world(starting::unadopted_with(&defaults), starting::REPORT_GOAL);
    worker(&mut world);
    world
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
fn a_restart_keeps_budgets_on_and_holds_a_short_goal() {
    let mut world = fresh();
    enforce(&mut world);
    world.restart_same();
    world.renew_sign_in();
    assert_eq!(me(&mut world), Budgets::On);
    worker(&mut world);
    let task = short_goal(&mut world);
    assert_budget_hold(&mut world, task);
    world.close();
}
