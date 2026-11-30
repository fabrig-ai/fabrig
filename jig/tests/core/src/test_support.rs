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
    engine::{Engine, In, Out, Peer},
};
use skein_lib::{Env, Queue, Token};

/// Answer a connector's ask and collect its continuations alongside direct core requests.
pub fn answer_connector(engine: &mut Engine, env: &Env<core::Limits>, connector: u16, up: Up) -> Queue<core::Request> {
    let mut outputs = Queue::uncapped();
    core::engine::step(engine, env, In::Connector(Connector(connector), up), &mut outputs);
    core_requests(outputs)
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
    let input = In::Connector(connector, Up::Procedures(procedures::Up::Seed { request, ask }));
    let mut out = Queue::uncapped();
    core::engine::step(engine, env, input, &mut out);
    let Some(Out::Ask(source, Ask::Procedures(procedures::Ask::Seeded { request: answered, seed }))) = out.pop() else {
        panic!("same-step seed reply")
    };
    assert_eq!((source, answered), (connector, request));
    assert!(out.is_empty());
    seed.map(|seed| *seed)
}

/// Set up an effect as a connector, with only one owner request outstanding at a time.
pub fn request_effect_owner(engine: &mut Engine, env: &Env<core::Limits>, number: u16) -> Token {
    let request = Token::new(1);
    let mut out = Queue::uncapped();
    core::engine::step(
        engine,
        env,
        In::Connector(Connector(number), Up::Effects(effects::Up::Owner { request })),
        &mut out,
    );
    let Some(Out::Ask(Connector(connector), Ask::Effects(effects::Ask::Owner { request: echoed, owner }))) = out.pop()
    else {
        panic!("owner notification from the engine");
    };
    assert_eq!((connector, echoed), (number, request));
    assert!(out.is_empty());
    owner
}

/// Collect engine requests in the direct-core fixture vocabulary.
#[must_use]
pub fn core_requests(mut outputs: Queue<Out>) -> Queue<core::Request> {
    let mut requests = Queue::uncapped();
    while let Some(output) = outputs.pop() {
        let request = match output {
            Out::Ask(Connector(connector), ask) => core::Request::Ask { connector, ask: core::Ask::Connector(ask) },
            Out::Held(Peer::Connector(connector, released)) => {
                core::Request::Held(Box::new(core::Held::Connector(connector, released)))
            }
            Out::Held(Peer::Store(load)) => core::Request::Held(Box::new(core::Held::Store(load))),
            Out::Held(Peer::Party(value)) => core::Request::Held(Box::new(core::Held::Party(value))),
            Out::Held(Peer::Hosting(assembly)) => core::Request::Held(Box::new(core::Held::Hosting(assembly))),
            Out::Now(Peer::Hosting(assembly)) => core::Request::Now(Box::new(core::Now::Hosting(assembly))),
            Out::Write(write) => core::Request::Write(write),
            Out::Now(Peer::Application(report @ core::engine::application::Out::RequestRefused { .. })) => {
                core::Request::Now(Box::new(core::Now::Application(report)))
            }
            Out::Now(_) | Out::Held(Peer::Account(_) | Peer::Application(_) | Peer::Resume(_) | Peer::Host(..)) => {
                unreachable!("the world drives its own start")
            }
        };
        requests.push(request);
    }
    requests
}
