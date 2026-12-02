//! A model read enters the core through the hosting port.
use jig_core_world::world::{Setup, World};
use jig_domain_link::{LinkDown, ModelAnswer};
use jig_test_domain as root;
use skein_lib::Token;

const MODEL_CALL: &[u8] = b"model-call";
const MODEL_NAME: &[u8] = b"not-offered";
const WORKER: Token = Token::new(7);

fn model_call(world: &mut World, channel: Token, attempt: u64) {
    world.send(root::Event::Link {
        channel,
        link: root::link::Event::Model {
            run: Token::new(world.task()),
            attempt: Token::new(attempt),
            call: MODEL_CALL.into(),
            model: MODEL_NAME.into(),
        },
    });
}

fn model_given(world: &World, answer: ModelAnswer) -> (Token, LinkDown) {
    (
        WORKER,
        LinkDown::ModelGiven {
            run: Token::new(world.task()),
            attempt: Token::new(world.attempt()),
            call: MODEL_CALL.into(),
            answer,
        },
    )
}

#[test]
fn a_model_ask_is_refused_without_keeping_a_call() {
    let mut world = World::new(Setup { seed: 170, ..Setup::default() });
    let commits = world.store.applied;
    let attempt = world.attempt();
    model_call(&mut world, WORKER, attempt);
    let expected =
        ModelAnswer::Refused(b"model not-offered is not one this run may give a sub-agent".as_slice().into());
    assert_eq!(world.model_answers, [model_given(&world, expected)]);
    assert_eq!(world.store.applied, commits);
}

#[test]
fn a_model_call_from_a_stale_or_foreign_attempt_is_discarded() {
    const FOREIGN: Token = Token::new(99);
    let mut world = World::new(Setup { seed: 170, ..Setup::default() });
    let attempt = world.attempt();
    for (channel, attempt) in [(WORKER, attempt - 1), (FOREIGN, attempt)] {
        model_call(&mut world, channel, attempt);
    }
    assert_eq!(world.model_answers, []);
}

#[test]
fn a_model_call_above_the_live_call_capacity_is_busy() {
    const CALLS: u32 = 1;
    let mut setup = Setup { seed: 170, ..Setup::default() };
    setup.limits.engine.fleet.calls = CALLS;
    let mut world = World::new(setup);
    world.send_host_call(1, b"pending", b"read", b"{}", false);
    let attempt = world.attempt();
    model_call(&mut world, WORKER, attempt);
    assert_eq!(world.model_answers, [model_given(&world, ModelAnswer::Busy)]);
}
