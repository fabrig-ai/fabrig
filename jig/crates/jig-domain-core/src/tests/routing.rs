//! Routing tests.
pub(in crate::tests) mod account_signing;
pub(in crate::tests) mod deadlines;
pub(in crate::tests) mod engine_timers;
pub(in crate::tests) mod flight;
pub(in crate::tests) mod route_orders;
pub(in crate::tests) mod sign_ins;

mod erase;
mod procedure;
mod room;

use crate::engine::application;
use crate::engine::{Peer, Request};
use crate::tests::{routing::engine_timers::timer_core, *};

#[test]
fn an_unknown_unwatch_answers_with_its_ending() {
    let (mut core, env) = timer_core(false);
    let watcher = Token::new(900);
    let mut out = step(&mut core, &env, CoreEvent::Party(crate::engine::party::In::Unwatch { watcher }));
    let Some(Output::Port(Request::Held(held))) = out.pop() else { panic!("watch ending") };
    let Peer::Party(crate::engine::party::Out::WatchEnded { watcher: got, why }) = held else { panic!("watch ending") };
    assert_eq!(got, watcher);
    assert_eq!(why, views::End::Unwatched);
    assert!(out.is_empty());
}

#[test]
fn settling_latches_even_after_stopping() {
    let (mut core, limits) = core();
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    assert!(!core.settling());
    drop(step(&mut core, &env, CoreEvent::Application(application::In::Stopping)));
    for _ in 0_u32..2 {
        let out = step(&mut core, &env, CoreEvent::Application(application::In::Settling));
        assert!(out.is_empty(), "settling after stopping adds no effect");
        assert!(core.settling(), "Settling latches even after Stopping");
        assert!(core.stopping());
    }
}
