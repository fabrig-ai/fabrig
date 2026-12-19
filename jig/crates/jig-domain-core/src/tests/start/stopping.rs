use super::*;
use crate::engine::application;
use crate::engine::{Peer, Request};
use crate::routing::{Work, drain_siblings, flight::Flight};
use crate::tests::new_core;
use skein_lib::Token;

fn wires() -> (Core, Env<crate::Limits>, crate::engine::Resume) {
    wires_waiting(false, limits().fleet.restart_wait)
}

/// A start at its wires, with workers in or out of the engine's process and a restart wait.
fn wires_waiting(in_process: bool, wait: skein_lib::Duration) -> (Core, Env<crate::Limits>, crate::engine::Resume) {
    let mut limits = limits();
    limits.fleet.restart_wait = wait;
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    let mut configured = config(41);
    configured.grants = Box::new([]);
    configured.workers_in_process = in_process;
    let mut core = new_core(configured, &limits).expect("core");
    let mut out = Queue::uncapped();
    core.start_begin(false, env.wall);
    through_link(&mut core, &env, &mut out);
    expect_settings_restored(&core, &mut out);
    core.start_sweep(&env, SweepInput::Finished, &mut out);
    core.start_done(&env, Phase::Switch, &mut out);
    let Action::Commit(continuation) = core.start_done(&env, Phase::Wires, &mut out) else {
        panic!("wires continuation")
    };
    assert!(out.is_empty());
    (core, env, continuation)
}

#[test]
fn stopping_a_start_drains_without_a_mark_or_restart_word() {
    for held in [false, true] {
        let (mut core, env, continuation) = wires();
        if !held {
            // The loading boundary has no runtime input and no run adopted.
            let mut configured = config(41);
            configured.grants = Box::new([]);
            core = new_core(configured, &env.limits).expect("loading core");
            core.start_begin(false, env.wall);
        }
        if held {
            core.lifecycle.script_mut().hold(Output::Port(Request::Held(Peer::Application(
                application::Out::Restarting { wait: env.limits.fleet.restart_wait },
            ))));
        }
        let mut out = crate::routing::step(&mut core, &env, crate::CoreEvent::Application(application::In::Stopping));
        assert!(core.stopping());
        assert!(!core.settling());
        assert_eq!(core.counters.deployment().restart_wait_ms, None);
        let Some(Output::Port(Request::Held(held_output))) = out.pop() else { panic!("journal-held drain") };
        let Peer::Application(application::Out::Drained) = held_output else { panic!("drained before runtime") };
        assert!(out.is_empty(), "no claims settled, mark committed, phase asked or restart word said");
        if held {
            assert!(core.lifecycle.script().held().is_empty(), "stopping drops the start's held work");
            let Action::Idle = core.start_resume(&env, continuation, &mut out) else { panic!("stale continuation") };
        } else {
            let Action::Idle = core.start_done(&env, Phase::LoadCore, &mut out) else { panic!("stopped load") };
        }
        assert!(out.is_empty());
        assert!(
            crate::routing::step(&mut core, &env, crate::CoreEvent::Application(application::In::Stopping)).is_empty(),
            "drained only once"
        );
    }
}

#[test]
fn stopping_suppresses_a_queued_conversation_seen() {
    let (mut core, limits) = crate::tests::core();
    let env = Env { now: Time::ZERO, wall: Wall::EPOCH, limits };
    drop(crate::routing::step(&mut core, &env, crate::CoreEvent::Application(application::In::Stopping)));
    assert!(core.stopping());

    // The party route queues this mark with its flight still live. Stopping
    // drops the mark without handing the flight back to the people child.
    let request = Token::new(1);
    let flight = core.flights.fly(Flight::Party { request });
    let mut work = Queue::uncapped();
    work.push(Work::People(people::Event::ConversationSeen { request: flight, project: 1, last_reply: 1 }));
    let mut out = Queue::uncapped();
    drain_siblings(&mut core, &env, &mut work, &mut out, limits.routes, true);

    assert!(out.is_empty());
    assert_eq!(
        core.flights.people_request(flight),
        Some(request),
        "the stopped mark did not route to the people child"
    );
}

#[test]
fn settling_a_marked_start_keeps_and_says_the_restart_word_before_drained() {
    let (mut core, env, continuation) = wires();
    let mut out = Queue::uncapped();
    step_phase(core.start_resume(&env, continuation, &mut out), Phase::AdoptRuns);
    assert!(crate::routing::step(&mut core, &env, crate::CoreEvent::Application(application::In::Settling)).is_empty());
    let mut out = crate::routing::step(&mut core, &env, crate::CoreEvent::Application(application::In::Stopping));
    assert_eq!(core.counters.deployment().restart_wait_ms, Some(env.limits.fleet.restart_wait.as_millis()));
    let Some(Output::Port(Request::Held(word))) = out.pop() else { panic!("restart word") };
    let Peer::Application(application::Out::Restarting { wait }) = word else { panic!("restart word before drain") };
    assert_eq!(wait, env.limits.fleet.restart_wait);
    let Some(Output::Port(Request::Held(drained))) = out.pop() else { panic!("drained") };
    let Peer::Application(application::Out::Drained) = drained else { panic!("drained after restart word") };
    assert!(out.is_empty());
}

#[test]
fn a_settled_stop_says_no_restart_for_a_zero_wait_or_for_workers_in_the_engines_process() {
    for (in_process, wait, says) in [
        (false, skein_lib::Duration::from_secs(900), true),
        (false, skein_lib::Duration::ZERO, false),
        (true, skein_lib::Duration::from_secs(900), false),
        (true, skein_lib::Duration::ZERO, false),
    ] {
        let (mut core, env, continuation) = wires_waiting(in_process, wait);
        let mut out = Queue::uncapped();
        step_phase(core.start_resume(&env, continuation, &mut out), Phase::AdoptRuns);
        assert!(
            crate::routing::step(&mut core, &env, crate::CoreEvent::Application(application::In::Settling)).is_empty()
        );
        let mut out = crate::routing::step(&mut core, &env, crate::CoreEvent::Application(application::In::Stopping));
        let kept = core.counters.deployment().restart_wait_ms;
        let (kept_words, said) = if says { (Some(wait.as_millis()), Some(wait)) } else { (None, None) };
        assert_eq!(kept, kept_words, "in process {in_process}, wait {wait:?}");
        let mut word = None;
        while let Some(output) = out.pop() {
            if let Output::Port(Request::Held(Peer::Application(application::Out::Restarting { wait }))) = output {
                word = Some(wait);
            }
        }
        assert_eq!(word, said, "in process {in_process}, wait {wait:?}");
    }
}
