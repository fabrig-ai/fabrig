//! Fixtures shared by the core world's binaries (jig/docs/design/domain/testing.md, 9).

pub mod bundle;
pub mod faults;
pub mod first;
pub mod person;
pub mod run_helpers;
pub mod store_peer;
pub mod switch_step;

use jig_domain_contract::{Ask, Connector, Up, effects, procedures};
use jig_domain_core::{
    self as core,
    engine::{self, Engine},
};
use skein_lib::{Env, Queue, Token};

/// Answer a connector's ask and collect the engine's outputs in order.
pub fn answer_connector(engine: &mut Engine, env: &Env<core::Limits>, connector: u16, up: Up) -> Queue<core::Request> {
    let mut outputs = Queue::uncapped();
    engine::step(engine, env, core::Event::Connector(Connector(connector), up), &mut outputs);
    outputs
}

/// Ask for a seed without advancing the fixture world or its store.
pub fn request_seed(
    engine: &mut Engine,
    env: &Env<core::Limits>,
    connector: u16,
    ask: procedures::SeedAsk,
) -> Option<procedures::RepairSeed> {
    let connector = Connector(connector);
    let request = Token::new(1);
    let input = core::Event::Connector(connector, Up::Procedures(procedures::Up::Seed { request, ask }));
    let mut out = Queue::uncapped();
    core::engine::step(engine, env, input, &mut out);
    let Some(core::Request::Ask(source, Ask::Procedures(procedures::Ask::Seeded { request: answered, seed, .. }))) =
        out.pop()
    else {
        panic!("same-step seed reply")
    };
    assert_eq!((source, answered), (connector, request));
    assert!(out.is_empty());
    seed.map(|seed| *seed)
}

/// Set up an effect as a connector, with only one owner request outstanding at a time.
pub fn request_effect_owner(engine: &mut Engine, env: &Env<core::Limits>, number: u16) -> Token {
    let request = Token::new(1);
    let mut out = answer_connector(engine, env, number, Up::Effects(effects::Up::Owner { request }));
    let Some(core::Request::Ask(Connector(connector), Ask::Effects(effects::Ask::Owner { request: echoed, owner }))) =
        out.pop()
    else {
        panic!("owner notification from the engine");
    };
    assert_eq!((connector, echoed), (number, request));
    assert!(out.is_empty());
    owner
}
